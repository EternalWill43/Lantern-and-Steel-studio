//! Combat action library: bakes the original, recipe-driven clips used by the
//! LOCOMOTION / ACTION / AIM layer model in `pose_compose::layers`.
//!
//! `combat_action_library_v1.json` describes poses the way an animator would
//! (wrist position, blade and edge direction, shield normal, foot stance,
//! stride) and this module solves them on the tracked reference skeleton with
//! analytical two-bone IK. Nothing here reads or changes an existing clip, and
//! no mocap or game asset is involved. Baking is offline and deterministic; the
//! result is cached for the life of the process.
//!
//! Actor frame: +X right, +Y forward, +Z up, metres. Yaw and roll are positive
//! to the right, lean is positive forward.

use anyhow::{Context, Result, anyhow, ensure};
use glam::{DMat3, DQuat, DVec3};
use pose_compose::layers::{
    AimConfig, CarriageArm, CarriageConfig, ClipDeclaration, LayerModel, LayerSkeleton,
    carriage_turn,
};
use pose_compose::{InterpolationMode, PoseClip, PoseFrame};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

use crate::fighter::{FighterClip, apply_sword_grip_finger_pose, make_clip};
use crate::rig::{FittedRig, JointFit, RIG_SPEC_JSON, RigSpec};
use crate::studio::rig_state_from_arrays;

pub const ACTION_LIBRARY_JSON: &str =
    include_str!("../assets/animations/combat_action_library_v1.json");
pub const LAYER_MODEL_JSON: &str = include_str!("../assets/animations/combat_layers_v1.json");

const PREFIX: &str = "mixamorig:";
/// Fraction of the arm or leg length the IK may extend to.
const MAX_REACH: f64 = 0.995;

// ---------------------------------------------------------------------------
// Recipe
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    schema_version: u32,
    library_id: String,
    rig_id: String,
    provenance: String,
    conventions: String,
    /// Largest rotation away from the bind pose, by joint name without the
    /// `mixamorig:` prefix and side.
    joint_limits_deg: BTreeMap<String, f64>,
    poses: BTreeMap<String, PoseDef>,
    actions: Vec<ActionDef>,
    stances: BTreeMap<String, StanceDef>,
    gaits: Vec<GaitDef>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PoseDef {
    /// Chest [yaw right, lean forward, roll right] in degrees.
    chest: [f64; 3],
    /// Head turn left over after the head has mostly held its gaze.
    #[serde(default)]
    head: [f64; 3],
    right: SwordArm,
    left: ShieldArm,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SwordArm {
    /// Wrist relative to the neutral point midway between the shoulders.
    wrist: [f64; 3],
    blade: [f64; 3],
    /// Leading (knuckle side) edge.
    edge: [f64; 3],
    /// Direction the elbow points.
    elbow: [f64; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShieldArm {
    wrist: [f64; 3],
    /// Direction the shield face looks.
    normal: [f64; 3],
    elbow: [f64; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyDef {
    t: f64,
    pose: String,
    /// Take that arm or the torso from another named pose.
    #[serde(default)]
    left: Option<String>,
    #[serde(default)]
    right: Option<String>,
    #[serde(default)]
    chest: Option<String>,
    /// Come to rest on this key.
    #[serde(default)]
    stop: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionDef {
    id: String,
    label: String,
    category: String,
    drives: Vec<String>,
    #[serde(default)]
    looped: bool,
    fps: f64,
    keys: Vec<KeyDef>,
    /// Breathing amplitude for loops: [chest lean degrees, hand lift metres].
    #[serde(default)]
    breathe: [f64; 2],
    #[serde(default)]
    notes: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FootDef {
    /// Ball of the foot on the ground, actor space.
    ball: [f64; 2],
    toe_out_deg: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StanceDef {
    /// How far the pelvis sinks below the bind pose.
    drop_m: f64,
    /// Pelvis shift [right, forward].
    pelvis_m: [f64; 2],
    /// Pelvis [yaw right, lean forward, roll right].
    pelvis_deg: [f64; 3],
    left: FootDef,
    right: FootDef,
    /// Named pose supplying chest and arms; hands ride with the chest.
    upper: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GaitDef {
    id: String,
    label: String,
    category: String,
    stance: String,
    fps: f64,
    cycle_s: f64,
    /// `null` stands still.
    #[serde(default)]
    step: Option<StepDef>,
    #[serde(default)]
    breathe: [f64; 2],
    #[serde(default)]
    notes: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepDef {
    /// 0 forward, 90 right, 180 back, 270 left.
    angle_deg: f64,
    /// Ground covered by one full cycle (two steps).
    stride_m: f64,
    /// Fraction of the cycle each foot is planted.
    duty: f64,
    lift_m: f64,
    heel_deg: f64,
    bob_m: f64,
    sway_m: f64,
    pelvis_yaw_deg: f64,
    arm_swing_m: f64,
}

// ---------------------------------------------------------------------------
// Reference skeleton
// ---------------------------------------------------------------------------

struct Skeleton {
    names: Vec<String>,
    parents: Vec<Option<usize>>,
    head: Vec<DVec3>,
    /// Bind world rotations.
    bind: Vec<DQuat>,
    index: HashMap<String, usize>,
}

fn rotation_between(a: DVec3, b: DVec3) -> DQuat {
    DQuat::from_rotation_arc(a.normalize(), b.normalize())
}

impl Skeleton {
    /// The skeleton the rig was fitted to, rebuilt from tracked rig data with
    /// the same rules as `Rig::fit`, so no MPFB download is needed.
    fn reference(spec: &RigSpec) -> Result<Self> {
        let rest = |i: usize| {
            let m = &spec.joints[i].rest_world;
            let col = |c: usize| DVec3::new(m[0][c], m[1][c], m[2][c]).normalize();
            DQuat::from_mat3(&DMat3::from_cols(col(0), col(1), col(2))).normalize()
        };
        let dir = |head: [f64; 3], tail: [f64; 3]| DVec3::from(tail) - DVec3::from(head);
        let mut out = Self {
            names: Vec::new(),
            parents: Vec::new(),
            head: Vec::new(),
            bind: Vec::new(),
            index: HashMap::new(),
        };
        for (i, j) in spec.joints.iter().enumerate() {
            let parent = match &j.parent {
                Some(p) => Some(
                    *out.index
                        .get(p)
                        .with_context(|| format!("joint {} before its parent", j.name))?,
                ),
                None => None,
            };
            let source = match &j.fit {
                JointFit::FixedRoot { .. } => None,
                JointFit::Landmarks { .. } => Some(i),
                JointFit::LeafFromParentSegment { .. } => parent,
            };
            let align = source.map_or(DQuat::IDENTITY, |s| {
                let s = &spec.joints[s];
                rotation_between(
                    dir(s.rest_head, s.rest_tail),
                    dir(s.reference_fitted_head, s.reference_fitted_tail),
                )
            });
            out.index.insert(j.name.clone(), i);
            out.names.push(j.name.clone());
            out.parents.push(parent);
            out.head.push(DVec3::from(j.reference_fitted_head));
            out.bind.push((align * rest(i)).normalize());
        }
        Ok(out)
    }

    fn at(&self, short: &str) -> usize {
        self.index[&format!("{PREFIX}{short}")]
    }

    fn local_bind(&self, j: usize) -> DQuat {
        self.parents[j].map_or(self.bind[j], |p| self.bind[p].inverse() * self.bind[j])
    }
}

/// A pose under construction. `turn[j]` is the actor-space rotation of joint
/// `j` away from its bind orientation.
struct Solver<'a> {
    sk: &'a Skeleton,
    turn: Vec<DQuat>,
    set: Vec<bool>,
    hips_offset: DVec3,
}

impl<'a> Solver<'a> {
    fn new(sk: &'a Skeleton) -> Self {
        let n = sk.names.len();
        Self {
            sk,
            turn: vec![DQuat::IDENTITY; n],
            set: vec![false; n],
            hips_offset: DVec3::ZERO,
        }
    }

    fn rot(&self, j: usize) -> DQuat {
        if self.set[j] {
            return self.turn[j];
        }
        self.sk.parents[j].map_or(DQuat::IDENTITY, |p| self.rot(p))
    }

    fn put(&mut self, j: usize, turn: DQuat) {
        self.turn[j] = turn.normalize();
        self.set[j] = true;
    }

    fn pos(&self, j: usize) -> DVec3 {
        let Some(p) = self.sk.parents[j] else {
            return self.sk.head[j];
        };
        let mut at = self.pos(p) + self.rot(p) * (self.sk.head[j] - self.sk.head[p]);
        if j == self.sk.at("Hips") {
            at += self.hips_offset;
        }
        at
    }

    fn frame(&self, time: f64) -> PoseFrame {
        let round = |v: f64| (v * 1e7).round() / 1e7 + 0.0;
        let n = self.sk.names.len();
        let mut rotations = Vec::with_capacity(n);
        let mut translations = vec![[0.0; 3]; n];
        for j in 0..n {
            let b = self.sk.bind[j];
            let parent = self.sk.parents[j].map_or(DQuat::IDENTITY, |p| self.rot(p));
            let mut d = (b.inverse() * parent.inverse() * self.rot(j) * b).normalize();
            if d.w < 0.0 {
                d = -d;
            }
            rotations.push(d.to_array().map(round));
        }
        let hips = self.sk.at("Hips");
        translations[hips] = (self.sk.bind[hips].inverse() * self.hips_offset)
            .to_array()
            .map(round);
        PoseFrame {
            time,
            rotations,
            translations,
            interpolation: InterpolationMode::Linear,
        }
    }
}

/// Yaw right, lean forward, roll right (degrees), yaw outermost.
fn body_rotation(deg: [f64; 3]) -> DQuat {
    DQuat::from_rotation_z(-deg[0].to_radians())
        * DQuat::from_rotation_x(-deg[1].to_radians())
        * DQuat::from_rotation_y(deg[2].to_radians())
}

/// Rotation taking the frame (bone, hinge) onto (bone, hinge).
fn frame_rotation(bone0: DVec3, hinge0: DVec3, bone1: DVec3, hinge1: DVec3) -> DQuat {
    let basis = |b: DVec3, h: DVec3| {
        let b = b.normalize();
        let h = (h - b * h.dot(b)).normalize();
        DMat3::from_cols(b, h, b.cross(h))
    };
    DQuat::from_mat3(&(basis(bone1, hinge1) * basis(bone0, hinge0).transpose())).normalize()
}

/// Signed twist of `q` about `axis`, in (-pi, pi].
fn twist_about(q: DQuat, axis: DVec3) -> f64 {
    let a = 2.0 * DVec3::new(q.x, q.y, q.z).dot(axis).atan2(q.w);
    (a + PI).rem_euclid(TAU) - PI
}

fn unwrap_near(angle: f64, previous: Option<f64>) -> f64 {
    previous.map_or(angle, |p| angle + ((p - angle) / TAU).round() * TAU)
}

fn limit_angle(q: DQuat, max: f64) -> DQuat {
    let q = if q.w < 0.0 { -q } else { q };
    let (axis, angle) = q.to_axis_angle();
    DQuat::from_axis_angle(axis, angle.min(max))
}

/// Rotate a two-bone limb so its end reaches `target` (clamped to reach) with
/// the middle joint towards `pole`. Rest hinge comes from `rest_pole`, so the
/// elbow and knee only ever bend about their own axis. Returns the overshoot.
fn solve_limb(
    s: &mut Solver,
    [root, mid, end]: [usize; 3],
    target: DVec3,
    pole: DVec3,
    rest_pole: DVec3,
) -> f64 {
    let h = &s.sk.head;
    let (l1, l2) = (h[mid].distance(h[root]), h[end].distance(h[mid]));
    let (upper0, lower0) = (h[mid] - h[root], h[end] - h[mid]);
    let hinge0 = rest_pole.cross(h[end] - h[root]);
    let from = s.pos(root);
    let wanted = from.distance(target);
    let d = wanted.clamp((l1 - l2).abs() + 0.02, (l1 + l2) * MAX_REACH);
    let dir = (target - from).normalize();
    let side = (pole - dir * pole.dot(dir)).normalize();
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let elbow = from + dir * a + side * (l1 * l1 - a * a).max(0.0).sqrt();
    let hinge = side.cross(dir);
    s.put(root, frame_rotation(upper0, hinge0, elbow - from, hinge));
    let end_at = from + dir * d;
    s.put(mid, frame_rotation(lower0, hinge0, end_at - elbow, hinge));
    (wanted - d).abs()
}

// ---------------------------------------------------------------------------
// Upper body
// ---------------------------------------------------------------------------

/// Flat animation channels, so one spline handles everything.
const CHANNELS: usize = 28;
type Channels = [f64; CHANNELS];

#[derive(Clone, Copy)]
struct Upper {
    chest: [f64; 3],
    head: [f64; 3],
    r_wrist: DVec3,
    r_hand: DQuat,
    r_elbow: DVec3,
    l_wrist: DVec3,
    l_normal: DVec3,
    l_elbow: DVec3,
}

/// Hand orientation in actor space with +X along the blade and +Y the edge.
fn hand_rotation(blade: [f64; 3], edge: [f64; 3]) -> DQuat {
    let x = DVec3::from(blade).normalize();
    let y = DVec3::from(edge);
    let y = (y - x * y.dot(x)).normalize();
    DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize()
}

impl Upper {
    fn from_defs(chest: &PoseDef, right: &PoseDef, left: &PoseDef) -> Self {
        Self {
            chest: chest.chest,
            head: chest.head,
            r_wrist: right.right.wrist.into(),
            r_hand: hand_rotation(right.right.blade, right.right.edge),
            r_elbow: DVec3::from(right.right.elbow).normalize(),
            l_wrist: left.left.wrist.into(),
            l_normal: DVec3::from(left.left.normal).normalize(),
            l_elbow: DVec3::from(left.left.elbow).normalize(),
        }
    }

    fn channels(&self) -> Channels {
        let mut out = [0.0; CHANNELS];
        let mut i = 0;
        let mut push = |vals: &[f64]| {
            out[i..i + vals.len()].copy_from_slice(vals);
            i += vals.len();
        };
        push(&self.chest);
        push(&self.head);
        push(&self.r_wrist.to_array());
        push(&self.r_hand.to_array());
        push(&self.r_elbow.to_array());
        push(&self.l_wrist.to_array());
        push(&self.l_normal.to_array());
        push(&self.l_elbow.to_array());
        out
    }

    fn from_channels(c: &Channels) -> Self {
        let v = |i: usize| DVec3::new(c[i], c[i + 1], c[i + 2]);
        Self {
            chest: v(0).to_array(),
            head: v(3).to_array(),
            r_wrist: v(6),
            r_hand: DQuat::from_xyzw(c[9], c[10], c[11], c[12]).normalize(),
            r_elbow: v(13),
            l_wrist: v(16),
            l_normal: v(19).normalize(),
            l_elbow: v(22),
        }
    }
}

/// Values carried between frames so twists never jump by a full turn.
#[derive(Default)]
struct ArmMemory {
    right_twist: Option<f64>,
    left_twist: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
struct Diagnostics {
    /// Furthest a hand or foot target sat outside the limb's reach.
    max_overreach_m: f64,
    /// Blade direction lost to the wrist limit.
    max_blade_error_deg: f64,
    /// Shield face away from its authored direction.
    max_shield_error_deg: f64,
}

fn curl_fingers(s: &mut Solver, side: &str, amount: f64) {
    let hand = s.sk.at(&format!("{side}Hand"));
    // The palm looks along hand +Z and fingers along +Y, so a positive turn
    // about hand +X closes them.
    let across = s.sk.bind[hand] * DVec3::X;
    let hand_turn = s.rot(hand);
    for finger in ["Index", "Middle", "Ring", "Pinky"] {
        let mut total = 0.0;
        for (n, deg) in [(1, 62.0), (2, 78.0), (3, 45.0)] {
            total += f64::to_radians(deg * amount);
            let j = s.sk.at(&format!("{side}Hand{finger}{n}"));
            s.put(j, hand_turn * DQuat::from_axis_angle(across, total));
        }
    }
    // The thumb folds over the fingers around the finger direction.
    let along = s.sk.bind[hand] * DVec3::Y;
    let sign = if side == "Right" { -1.0 } else { 1.0 };
    let mut total = 0.0;
    for (n, deg) in [(1, 18.0), (2, 28.0), (3, 24.0)] {
        total += f64::to_radians(deg * amount);
        let j = s.sk.at(&format!("{side}HandThumb{n}"));
        s.put(
            j,
            hand_turn
                * DQuat::from_axis_angle(along, sign * total * 0.6)
                * DQuat::from_axis_angle(across, total * 0.6),
        );
    }
}

/// Pose spine, head, clavicles, arms and hands. With `ride_chest` the arm
/// targets turn with the chest, as locomotion arms should; action clips aim at
/// fixed actor-space targets.
fn solve_upper(
    s: &mut Solver,
    u: &Upper,
    hips_turn: DQuat,
    ride_chest: bool,
    memory: &mut ArmMemory,
    diag: &mut Diagnostics,
) {
    let chest = body_rotation(u.chest);
    for (name, share) in [("Spine", 0.30), ("Spine1", 0.65), ("Spine2", 1.0)] {
        let j = s.sk.at(name);
        s.put(j, hips_turn.slerp(chest, share));
    }
    let head = body_rotation(u.head) * chest.slerp(DQuat::IDENTITY, 0.85);
    let (neck_j, head_j) = (s.sk.at("Neck"), s.sk.at("Head"));
    s.put(neck_j, chest.slerp(head, 0.45));
    s.put(head_j, head);

    let shoulder = |s: &Solver, side: &str| s.sk.head[s.sk.at(&format!("{side}Arm"))];
    let centre0 = (shoulder(s, "Left") + shoulder(s, "Right")) * 0.5;
    let spine2 = s.sk.at("Spine2");
    let (carry, origin) = if ride_chest {
        let at = s.pos(spine2) + chest * (centre0 - s.sk.head[spine2]);
        (chest, at)
    } else {
        (DQuat::IDENTITY, centre0)
    };
    for side in ["Right", "Left"] {
        let right = side == "Right";
        let j = |part: &str| s.sk.at(&format!("{side}{part}"));
        let (clavicle, arm, fore, hand) = (j("Shoulder"), j("Arm"), j("ForeArm"), j("Hand"));
        let (wrist, elbow) = if right {
            (u.r_wrist, u.r_elbow)
        } else {
            (u.l_wrist, u.l_elbow)
        };
        let target = origin + carry * wrist;
        let pole = carry * elbow;
        // The shoulder girdle lifts and reaches a little with the hand.
        s.put(clavicle, chest);
        let reach = chest.inverse() * (target - s.pos(arm)) / 0.44;
        let outward = if right { 1.0 } else { -1.0 };
        let lift = 14.0 * pose_compose::smoothstep((reach.z + 0.8) / 1.6);
        let forward = 10.0 * reach.y.clamp(-1.0, 1.0);
        s.put(
            clavicle,
            chest
                * DQuat::from_rotation_z(outward * forward.to_radians())
                * DQuat::from_rotation_y(-outward * lift.to_radians()),
        );
        let h = &s.sk.head;
        let line = (h[hand] - h[arm]).normalize();
        let bend = h[fore] - h[arm];
        let rest_pole = bend - line * bend.dot(line);
        let over = solve_limb(s, [arm, fore, hand], target, pole, rest_pole);
        diag.max_overreach_m = diag.max_overreach_m.max(over);

        let axis0 = (s.sk.head[hand] - s.sk.head[fore]).normalize();
        let straight = s.rot(fore);
        if right {
            let wanted = carry * u.r_hand * s.sk.bind[hand].inverse();
            let relative = straight.inverse() * wanted;
            let twist = unwrap_near(twist_about(relative, axis0), memory.right_twist);
            memory.right_twist = Some(twist);
            let limited = twist.clamp(-2.4, 2.4);
            // Radius over ulna: most of the roll happens along the forearm.
            let fore_turn = straight * DQuat::from_axis_angle(axis0, limited * 0.6);
            s.put(fore, fore_turn);
            let at_wrist = fore_turn.inverse() * wanted;
            let hand_turn = fore_turn * limit_angle(at_wrist, f64::to_radians(72.0));
            s.put(hand, hand_turn);
            let blade = (hand_turn * s.sk.bind[hand]) * DVec3::X;
            let miss = blade.angle_between(carry * u.r_hand * DVec3::X);
            diag.max_blade_error_deg = diag.max_blade_error_deg.max(miss.to_degrees());
        } else {
            // The shield is strapped to the forearm: roll the forearm until
            // its face looks as close to the authored direction as it can.
            let face0 = s.sk.bind[fore] * SHIELD_FACE_IN_FOREARM;
            let face0 = face0.normalize();
            let axis = straight * axis0;
            let flat = |v: DVec3| v - axis * v.dot(axis);
            let (a, b) = (flat(straight * face0), flat(carry * u.l_normal));
            let twist = a.cross(b).dot(axis).atan2(a.dot(b));
            let twist = unwrap_near(twist, memory.left_twist);
            memory.left_twist = Some(twist);
            let fore_turn = straight * DQuat::from_axis_angle(axis0, twist.clamp(-1.9, 1.9));
            s.put(fore, fore_turn);
            s.put(hand, fore_turn);
            let miss = (fore_turn * face0).angle_between(carry * u.l_normal);
            diag.max_shield_error_deg = diag.max_shield_error_deg.max(miss.to_degrees());
        }
        curl_fingers(s, side, 1.0);
    }
}

/// Outward face of the strapped `shield_proxy` in left-forearm axes.
const SHIELD_FACE_IN_FOREARM: DVec3 = DVec3::new(-0.609, 0.668, -0.428);

// ---------------------------------------------------------------------------
// Action clips
// ---------------------------------------------------------------------------

/// Cubic Hermite through the keys with finite-difference tangents; the ends of
/// one-shots and `stop` keys are at rest, loops wrap.
fn spline(times: &[f64], keys: &[Channels], stop: &[bool], looped: bool, t: f64) -> Channels {
    let n = keys.len();
    if n == 1 {
        return keys[0];
    }
    let duration = times[n - 1];
    let tangent = |i: usize, c: usize| -> f64 {
        if stop[i] {
            return 0.0;
        }
        let (a, b, ta, tb) = if i > 0 && i + 1 < n {
            (keys[i - 1][c], keys[i + 1][c], times[i - 1], times[i + 1])
        } else if looped {
            let (last, first) = (n - 2, 1);
            (
                keys[last][c],
                keys[first][c],
                times[last] - duration,
                times[first],
            )
        } else {
            return 0.0;
        };
        (b - a) / (tb - ta)
    };
    let i = (0..n - 2).find(|i| t < times[i + 1]).unwrap_or(n - 2);
    let span = times[i + 1] - times[i];
    let x = ((t - times[i]) / span).clamp(0.0, 1.0);
    let (x2, x3) = (x * x, x * x * x);
    let mut out = [0.0; CHANNELS];
    for (c, o) in out.iter_mut().enumerate() {
        *o = keys[i][c] * (2.0 * x3 - 3.0 * x2 + 1.0)
            + tangent(i, c) * span * (x3 - 2.0 * x2 + x)
            + keys[i + 1][c] * (3.0 * x2 - 2.0 * x3)
            + tangent(i + 1, c) * span * (x3 - x2);
    }
    out
}

fn sample_times(duration: f64, fps: f64) -> Vec<f64> {
    let n = (duration * fps).round().max(1.0) as usize;
    (0..=n).map(|i| duration * i as f64 / n as f64).collect()
}

fn bake_action(sk: &Skeleton, recipe: &Recipe, a: &ActionDef) -> Result<(PoseClip, Diagnostics)> {
    ensure!(a.keys.len() >= 2, "clip {} needs at least two keys", a.id);
    ensure!(a.keys[0].t == 0.0, "clip {} must start at t = 0", a.id);
    ensure!(
        a.keys.windows(2).all(|w| w[1].t > w[0].t),
        "clip {} keys must be in time order",
        a.id
    );
    let pose = |name: &String| {
        let p = recipe.poses.get(name);
        p.with_context(|| format!("clip {} uses unknown pose '{name}'", a.id))
    };
    let mut keys: Vec<Channels> = Vec::new();
    for k in &a.keys {
        let mut u = Upper::from_defs(
            pose(k.chest.as_ref().unwrap_or(&k.pose))?,
            pose(k.right.as_ref().unwrap_or(&k.pose))?,
            pose(k.left.as_ref().unwrap_or(&k.pose))?,
        );
        if let Some(prev) = keys.last().map(Upper::from_channels) {
            if prev.r_hand.dot(u.r_hand) < 0.0 {
                u.r_hand = -u.r_hand;
            }
        }
        keys.push(u.channels());
    }
    let times: Vec<f64> = a.keys.iter().map(|k| k.t).collect();
    let stop: Vec<bool> = a.keys.iter().map(|k| k.stop).collect();
    let duration = *times.last().expect("checked above");
    let uses = |layer: &str| a.drives.iter().any(|d| d == layer);
    let mut diag = Diagnostics::default();
    let mut memory = ArmMemory::default();
    let mut frames = Vec::new();
    for t in sample_times(duration, a.fps) {
        let mut u = Upper::from_channels(&spline(&times, &keys, &stop, a.looped, t));
        let breath = (TAU * t / duration).sin();
        u.chest[1] -= a.breathe[0] * breath;
        u.r_wrist.z += a.breathe[1] * breath;
        u.l_wrist.z += a.breathe[1] * breath;
        let mut s = Solver::new(sk);
        solve_upper(&mut s, &u, DQuat::IDENTITY, false, &mut memory, &mut diag);
        let mut frame = s.frame(t);
        // Bones outside the declared layers stay at bind, so a clip can never
        // smuggle motion into a layer it does not claim.
        for (j, name) in sk.names.iter().enumerate() {
            let driven = match region_of(name) {
                "spine" | "head" => uses("torso"),
                "left_arm" => uses("off_hand"),
                "right_arm" => uses("main_hand"),
                _ => false,
            };
            if !driven {
                frame.rotations[j] = pose_compose::IDENTITY_Q;
            }
        }
        frames.push(frame);
    }
    close_loop(&mut frames, a.looped);
    Ok((finish(&a.id, duration, sk, frames)?, diag))
}

fn close_loop(frames: &mut [PoseFrame], looped: bool) {
    if looped {
        let first = frames[0].clone();
        let last = frames.last_mut().expect("at least two frames");
        last.rotations = first.rotations;
        last.translations = first.translations;
    }
}

fn finish(id: &str, duration_s: f64, sk: &Skeleton, frames: Vec<PoseFrame>) -> Result<PoseClip> {
    let clip = PoseClip {
        clip_id: id.to_string(),
        duration_s,
        joint_count: sk.names.len(),
        frames,
    };
    clip.validate().map_err(|e| anyhow!("{id}: {e}"))?;
    Ok(clip)
}

/// Region names used by the shipped layer model.
fn region_of(joint: &str) -> &'static str {
    let short = joint.strip_prefix(PREFIX).unwrap_or(joint);
    let leg = |s: &str| {
        ["UpLeg", "Leg", "Foot", "Toe"]
            .iter()
            .any(|p| s.starts_with(p))
    };
    match short {
        "Hips" => "pelvis",
        "Spine" | "Spine1" | "Spine2" => "spine",
        "Neck" | "Head" | "HeadTop_End" => "head",
        s => match (s.strip_prefix("Left"), s.strip_prefix("Right")) {
            (Some(r), _) if leg(r) => "left_leg",
            (Some(_), _) => "left_arm",
            (_, Some(r)) if leg(r) => "right_leg",
            (_, Some(_)) => "right_arm",
            _ => "root",
        },
    }
}

// ---------------------------------------------------------------------------
// Locomotion clips
// ---------------------------------------------------------------------------

/// Travel offset, lift and heel raise of one foot at foot phase `q`, where 0 is
/// the moment it lands. While planted the ball moves back at exactly the ground
/// speed, so a body moving with the stride never drags it.
fn foot_path(step: &StepDef, q: f64) -> (f64, f64, f64) {
    let (s, duty) = (step.stride_m, step.duty);
    let front = s * duty * 0.5;
    let heel_from = duty - 0.16;
    let heel_peak = duty + (1.0 - duty) * 0.25;
    let heel = if q < heel_from {
        0.0
    } else if q < heel_peak {
        pose_compose::smoothstep((q - heel_from) / (heel_peak - heel_from))
    } else {
        1.0 - pose_compose::smoothstep((q - heel_peak) / (1.0 - heel_peak))
    };
    if q <= duty {
        return (front - s * q, 0.0, heel * step.heel_deg);
    }
    let x = (q - duty) / (1.0 - duty);
    let (x2, x3) = (x * x, x * x * x);
    let m = -s * (1.0 - duty);
    let along = -front * (2.0 * x3 - 3.0 * x2 + 1.0)
        + m * (x3 - 2.0 * x2 + x)
        + front * (3.0 * x2 - 2.0 * x3)
        + m * (x3 - x2);
    let lift = step.lift_m * (PI * x).sin().powi(2);
    (along, lift, heel * step.heel_deg)
}

fn bake_gait(sk: &Skeleton, recipe: &Recipe, g: &GaitDef) -> Result<(PoseClip, Diagnostics)> {
    let stance = recipe
        .stances
        .get(&g.stance)
        .with_context(|| format!("gait {} uses unknown stance", g.id))?;
    let upper = recipe
        .poses
        .get(&stance.upper)
        .with_context(|| format!("stance {} uses unknown pose", g.stance))?;
    if let Some(s) = &g.step {
        ensure!(
            s.duty > 0.5 && s.duty < 0.9,
            "gait {} duty must leave one foot down",
            g.id
        );
    }
    let mut diag = Diagnostics::default();
    let mut memory = ArmMemory::default();
    let mut frames = Vec::new();
    for t in sample_times(g.cycle_s, g.fps) {
        let p = t / g.cycle_s;
        let breath = (TAU * p).sin();
        let mut u = Upper::from_defs(upper, upper, upper);
        u.chest[1] -= g.breathe[0] * breath;
        let mut pelvis_deg = stance.pelvis_deg;
        let mut offset = DVec3::new(stance.pelvis_m[0], stance.pelvis_m[1], -stance.drop_m);
        offset.z += g.breathe[1] * breath;
        let mut travel = DVec3::Y;
        if let Some(step) = &g.step {
            let a = step.angle_deg.to_radians();
            travel = DVec3::new(a.sin(), a.cos(), 0.0);
            // The left foot lands at phase 0 and carries the body until the
            // right one takes over half a cycle later.
            let mid = step.duty * 0.5;
            let support = (TAU * (p - mid)).cos();
            offset.x -= step.sway_m * support;
            offset.z += step.bob_m * (2.0 * TAU * (p - mid)).cos();
            let swing = (TAU * p).cos() * a.cos();
            pelvis_deg[0] += step.pelvis_yaw_deg * swing;
            pelvis_deg[2] += 1.5 * support;
            u.chest[0] -= 0.7 * step.pelvis_yaw_deg * swing;
            u.chest[2] -= 1.0 * support;
            u.r_wrist.y += step.arm_swing_m * swing;
            u.l_wrist.y -= step.arm_swing_m * swing;
        }
        let mut s = Solver::new(sk);
        s.hips_offset = offset;
        let hips_turn = body_rotation(pelvis_deg);
        let hips = sk.at("Hips");
        s.put(hips, hips_turn);
        solve_upper(&mut s, &u, hips_turn, true, &mut memory, &mut diag);

        for (side, foot_def, lead) in [("Left", &stance.left, 0.0), ("Right", &stance.right, 0.5)] {
            let j = |part: &str| sk.at(&format!("{side}{part}"));
            let (thigh, shin, foot, toe) = (j("UpLeg"), j("Leg"), j("Foot"), j("ToeBase"));
            let (along, lift, heel) = g.step.as_ref().map_or((0.0, 0.0, 0.0), |step| {
                foot_path(step, (p + lead).rem_euclid(1.0))
            });
            let outward = if side == "Right" { 1.0 } else { -1.0 };
            let heading = DQuat::from_rotation_z(-outward * foot_def.toe_out_deg.to_radians());
            let foot_turn = heading * DQuat::from_rotation_x(-heel.to_radians());
            let ball = DVec3::new(foot_def.ball[0], foot_def.ball[1], sk.head[toe].z)
                + travel * along
                + DVec3::Z * lift;
            let ankle = ball + foot_turn * (sk.head[foot] - sk.head[toe]);
            let knee = heading * DVec3::Y;
            let over = solve_limb(&mut s, [thigh, shin, foot], ankle, knee, DVec3::Y);
            diag.max_overreach_m = diag.max_overreach_m.max(over);
            s.put(foot, foot_turn);
            s.put(toe, heading);
        }
        frames.push(s.frame(t));
    }
    close_loop(&mut frames, true);
    Ok((finish(&g.id, g.cycle_s, sk, frames)?, diag))
}

// ---------------------------------------------------------------------------
// Library
// ---------------------------------------------------------------------------

/// Baked clips, the shipped layer model and what is needed to evaluate them.
pub struct ActionLibrary {
    pub model: LayerModel,
    pub skeleton: LayerSkeleton,
    /// Bind-local joint offsets, for forward kinematics in tests and reports.
    pub bind_local_translations: Vec<[f64; 3]>,
    /// Library clips plus the tracked clips the gait sets refer to.
    pub clips: BTreeMap<String, PoseClip>,
    pub declarations: Vec<ClipDeclaration>,
    pub joint_limits_deg: Vec<f64>,
    pub info: Value,
}

/// The joint name a limit is filed under: no prefix, no side, no finger.
fn limit_key(joint: &str) -> &str {
    let short = joint.strip_prefix(PREFIX).unwrap_or(joint);
    let short = short
        .strip_prefix("Left")
        .or_else(|| short.strip_prefix("Right"))
        .unwrap_or(short);
    if short.starts_with("Hand") && short.len() > 4 {
        "Finger"
    } else {
        short
    }
}

/// Bake everything from the two JSON recipes. Prefer [`action_library`], which
/// does this once.
pub fn build_library() -> Result<ActionLibrary> {
    let recipe: Recipe =
        serde_json::from_str(ACTION_LIBRARY_JSON).context("invalid combat action library")?;
    let model: LayerModel =
        serde_json::from_str(LAYER_MODEL_JSON).context("invalid combat layer model")?;
    let spec: RigSpec = serde_json::from_str(RIG_SPEC_JSON).context("invalid rig spec")?;
    ensure!(recipe.schema_version == 1, "unsupported library schema");
    ensure!(
        recipe.rig_id == spec.rig_id && model.rig_id == spec.rig_id,
        "library, layer model and rig must share one rig_id"
    );
    let sk = Skeleton::reference(&spec)?;
    let mut clips = BTreeMap::new();
    let mut declarations = Vec::new();
    let mut diagnostics = serde_json::Map::new();
    let mut add = |clip: PoseClip, diag: Diagnostics, declaration: ClipDeclaration| {
        diagnostics.insert(clip.clip_id.clone(), json!(diag));
        clips.insert(clip.clip_id.clone(), clip);
        declarations.push(declaration);
    };
    for a in &recipe.actions {
        let (clip, diag) = bake_action(&sk, &recipe, a)?;
        let declaration = ClipDeclaration {
            clip_id: a.id.clone(),
            label: a.label.clone(),
            category: a.category.clone(),
            drives: a.drives.clone(),
            looped: a.looped,
            duration_s: clip.duration_s,
            notes: a.notes.clone(),
        };
        add(clip, diag, declaration);
    }
    for g in &recipe.gaits {
        let (clip, diag) = bake_gait(&sk, &recipe, g)?;
        let declaration = ClipDeclaration {
            clip_id: g.id.clone(),
            label: g.label.clone(),
            category: g.category.clone(),
            drives: vec!["locomotion".into()],
            looped: true,
            duration_s: clip.duration_s,
            notes: g.notes.clone(),
        };
        add(clip, diag, declaration);
    }
    // The forward walk stays the tracked clip; it is read, never rewritten.
    let (walk, label) = crate::studio::tracked_walk_clip(&spec)?;
    declarations.push(ClipDeclaration {
        clip_id: walk.clip_id.clone(),
        label,
        category: "Locomotion, normal".into(),
        drives: vec!["locomotion".into()],
        looped: true,
        duration_s: walk.duration_s,
        notes: "Existing tracked clip, used unchanged as the normal forward walk.".into(),
    });
    clips.insert(walk.clip_id.clone(), walk);

    let errors = model.validate(&sk.names, &declarations);
    ensure!(errors.is_empty(), "layer model: {}", errors.join("; "));
    let joint_limits_deg = sk
        .names
        .iter()
        .map(|n| {
            let limit = recipe.joint_limits_deg.get(limit_key(n));
            limit.copied().unwrap_or(0.0)
        })
        .collect();
    let bind_local = (0..sk.names.len()).map(|j| sk.local_bind(j).normalize().to_array());
    let offsets = (0..sk.names.len()).map(|j| {
        let at = sk.parents[j].map_or(sk.head[j], |p| {
            sk.bind[p].inverse() * (sk.head[j] - sk.head[p])
        });
        at.to_array()
    });
    Ok(ActionLibrary {
        skeleton: LayerSkeleton {
            joints: sk.names.clone(),
            parents: sk.parents.clone(),
            bind_local_rotations: bind_local.collect(),
        },
        bind_local_translations: offsets.collect(),
        info: json!({
            "library_id": recipe.library_id,
            "provenance": recipe.provenance,
            "conventions": recipe.conventions,
            "diagnostics": diagnostics,
        }),
        model,
        clips,
        declarations,
        joint_limits_deg,
    })
}

/// The baked library, built on first use.
pub fn action_library() -> Result<&'static ActionLibrary> {
    static LIBRARY: OnceLock<Result<ActionLibrary, String>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| build_library().map_err(|e| format!("{e:#}")))
        .as_ref()
        .map_err(|e| anyhow!(e.clone()))
}

/// Actor-space joint positions of a pose on the reference skeleton.
pub fn joint_positions(lib: &ActionLibrary, pose: &pose_compose::SampledPose) -> Vec<[f64; 3]> {
    let n = lib.skeleton.joints.len();
    let mut at: Vec<(DVec3, DQuat)> = Vec::with_capacity(n);
    for j in 0..n {
        let (origin, turn) =
            lib.skeleton.parents[j].map_or((DVec3::ZERO, DQuat::IDENTITY), |p| at[p]);
        let bind = turn * DQuat::from_array(lib.skeleton.bind_local_rotations[j]);
        let offset = turn * DVec3::from(lib.bind_local_translations[j]);
        let moved = bind * DVec3::from(pose.translations[j]);
        at.push((
            origin + offset + moved,
            (bind * DQuat::from_array(pose.rotations[j])).normalize(),
        ));
    }
    at.into_iter().map(|(p, _)| p.to_array()).collect()
}

/// Actor-space bind orientation of a joint of the reference skeleton.
fn bind_world(sk: &LayerSkeleton, joint: usize) -> DQuat {
    let own = DQuat::from_array(sk.bind_local_rotations[joint]);
    sk.parents[joint].map_or(own, |p| bind_world(sk, p) * own)
}

/// Joint of every arm in a carriage with its turning axis in the joint's own
/// bind frame, where the layer model applies it.
pub fn carriage_joints(sk: &LayerSkeleton, arms: &[CarriageArm]) -> Vec<(usize, DVec3)> {
    let arms = arms.iter().filter_map(|a| {
        let j = sk.joints.iter().position(|n| *n == a.joint)?;
        Some((j, bind_world(sk, j).inverse() * DVec3::from(a.axis)))
    });
    arms.collect()
}

/// Rotations that apply a carriage in full: premultiply each joint's own.
pub fn carriage_turns(
    sk: &LayerSkeleton,
    arms: &[CarriageArm],
) -> Vec<(usize, pose_compose::Quat)> {
    let arms = arms.iter().filter_map(|a| {
        let j = sk.joints.iter().position(|n| *n == a.joint)?;
        Some((j, carriage_turn(a, bind_world(sk, j).to_array(), 1.0, 0.0)))
    });
    arms.collect()
}

/// The library as full-body clips on a fitted character, for contact sweeps and
/// GLB export: every gait cycle, then every scripted sequence as composed by the
/// layer model. Between them they exercise every action clip. The gaits
/// carry the arms as `carriage` says. Same shape as
/// `fighter::build_character_clips`, whose output is unaffected.
pub fn build_combat_clips(
    pack: &crate::assets::AssetPack,
    fitted: &FittedRig,
    carriage: &CarriageConfig,
    apply_grip: bool,
) -> Result<Vec<FighterClip>> {
    use pose_compose::layers::{LayerRuntime, LayerWork, SEQUENCE_DT, advance, sequence_input};
    const STEPS_PER_FRAME: usize = 4;
    let lib = action_library()?;
    ensure!(
        pack.rig.spec.rig_id == lib.model.rig_id,
        "combat clips need rig '{}'",
        lib.model.rig_id
    );
    let state = |rotations: &[[f64; 4]], translations: &[[f64; 3]]| {
        let mut s = rig_state_from_arrays(&pack.rig.spec, rotations, translations);
        if apply_grip {
            apply_sword_grip_finger_pose(&mut s);
        }
        s
    };
    let mut out = Vec::new();
    let mut model = lib.model.clone();
    model.arm_carriage = carriage.clone();
    let held = [&carriage.arms, &carriage.guard].map(|a| carriage_turns(&lib.skeleton, a));
    let normal = &model.locomotion.normal;
    let is_normal = |id: &String| {
        *id == normal.idle_clip_id
            || *id == normal.step_clip_id
            || normal.slots.iter().any(|s| s.clip_id == *id)
    };
    for d in &lib.declarations {
        if !d.drives.iter().any(|l| l == "locomotion") {
            continue;
        }
        let clip = &lib.clips[&d.clip_id];
        let mut frames = clip.frames.clone();
        for f in &mut frames {
            for &(j, q) in &held[usize::from(!is_normal(&d.clip_id))] {
                f.rotations[j] = pose_compose::quat_mul(q, f.rotations[j]);
            }
        }
        out.push(make_clip(
            pack,
            fitted,
            &d.clip_id,
            &d.label,
            true,
            clip.duration_s,
            30.0,
            "combat_action_library_v1 gait",
            "in_place",
            frames.iter().map(|f| f.time).collect(),
            frames
                .iter()
                .map(|f| state(&f.rotations, &f.translations))
                .collect(),
        )?);
    }
    let mut work = LayerWork::new(&model, &lib.skeleton);
    for seq in &model.sequences {
        let mut rt = LayerRuntime::new(&model);
        let (mut times, mut states) = (Vec::new(), Vec::new());
        for step in 0..=(seq.duration_s / SEQUENCE_DT).round() as usize {
            if step % STEPS_PER_FRAME == 0 {
                work.evaluate(&model, &lib.skeleton, &lib.clips, &rt)
                    .map_err(|e| anyhow!(e))?;
                times.push(step as f64 * SEQUENCE_DT);
                states.push(state(&work.pose.rotations, &work.pose.translations));
            }
            let input = sequence_input(seq, step, None);
            advance(&model, &mut rt, &input, SEQUENCE_DT);
        }
        out.push(make_clip(
            pack,
            fitted,
            &format!("seq_{}", seq.id),
            &seq.label,
            false,
            *times.last().unwrap_or(&0.0),
            1.0 / (SEQUENCE_DT * STEPS_PER_FRAME as f64),
            "combat_layers_v1 sequence",
            "in_place",
            times,
            states,
        )?);
    }
    Ok(out)
}

/// Yaw and pitch of a look clip, frame by frame: once round the edge of the
/// limits, through every corner, for each of its rings.
pub fn look_path(aim: &AimConfig, look: &crate::motion_set::LookClip) -> Vec<[f64; 2]> {
    const FRAMES_PER_STOP: usize = 12;
    const STOPS: [[f64; 2]; 8] = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
    ];
    let mut out = Vec::new();
    for ring in &look.rings {
        for frame in 0..=STOPS.len() * FRAMES_PER_STOP {
            let k = frame / FRAMES_PER_STOP;
            let x = (frame % FRAMES_PER_STOP) as f64 / FRAMES_PER_STOP as f64;
            let (a, b) = (STOPS[k % STOPS.len()], STOPS[(k + 1) % STOPS.len()]);
            let [yaw, pitch] = [0, 1].map(|i| ring * (a[i] + (b[i] - a[i]) * x));
            let max_pitch = if pitch > 0.0 {
                aim.max_pitch_up_deg
            } else {
                aim.max_pitch_down_deg
            };
            out.push([yaw * aim.max_yaw_deg, pitch * max_pitch]);
        }
    }
    out
}

/// Clips that hold a stance while the look travels round the edge of its yaw
/// and pitch limits, through every corner. Settled looks, no spring lag.
pub fn build_look_clips(
    pack: &crate::assets::AssetPack,
    fitted: &FittedRig,
    carriage: &CarriageConfig,
    looks: &[crate::motion_set::LookClip],
) -> Result<Vec<FighterClip>> {
    use pose_compose::layers::{LayerInput, LayerRuntime, LayerWork, SEQUENCE_DT, advance};
    const STEPS_PER_FRAME: usize = 8;
    let lib = action_library()?;
    let mut model = lib.model.clone();
    model.arm_carriage = carriage.clone();
    let mut work = LayerWork::new(&model, &lib.skeleton);
    let mut out = Vec::new();
    for look in looks {
        let input = LayerInput {
            stance: look.stance,
            block: look.block,
            movement: look.movement,
            ..Default::default()
        };
        let mut rt = LayerRuntime::new(&model);
        for _ in 0..240 {
            advance(&model, &mut rt, &input, SEQUENCE_DT);
        }
        let (mut times, mut states) = (Vec::new(), Vec::new());
        for (frame, [yaw, pitch]) in look_path(&model.aim, look).into_iter().enumerate() {
            let mut held = rt.clone();
            held.look_yaw.x = held.body_yaw.x + yaw;
            held.look_pitch.x = pitch;
            work.evaluate(&model, &lib.skeleton, &lib.clips, &held)
                .map_err(|e| anyhow!(e))?;
            times.push((frame * STEPS_PER_FRAME) as f64 * SEQUENCE_DT);
            states.push(rig_state_from_arrays(
                &pack.rig.spec,
                &work.pose.rotations,
                &work.pose.translations,
            ));
            for _ in 0..STEPS_PER_FRAME {
                advance(&model, &mut rt, &input, SEQUENCE_DT);
            }
        }
        out.push(make_clip(
            pack,
            fitted,
            &look.id,
            &look.label,
            false,
            *times.last().expect("samples"),
            1.0 / (SEQUENCE_DT * STEPS_PER_FRAME as f64),
            "combat_layers_v1 look limits",
            "in_place",
            times,
            states,
        )?);
    }
    Ok(out)
}

/// Everything the browser needs to run the layer model locally.
pub fn layers_payload() -> Result<Value> {
    let lib = action_library()?;
    Ok(json!({
        "format": "combat-layers-v1",
        "model": lib.model,
        "clips": lib.clips,
        "declarations": lib.declarations,
        "skeleton": lib.skeleton,
        "joints": lib.skeleton.joints,
        "joint_limits_deg": lib.joint_limits_deg,
        "info": lib.info,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SimulateRequest {
    /// Defaults to the shipped model.
    #[serde(default)]
    model: Option<LayerModel>,
    sequence_id: String,
    #[serde(default, rename = "move")]
    movement: Option<[f64; 2]>,
    times_s: Vec<f64>,
}

/// Validate an edited layer model. Returns every problem found.
pub fn validate_model(value: &Value) -> Result<Vec<String>> {
    let lib = action_library()?;
    match serde_json::from_value::<LayerModel>(value.clone()) {
        Ok(m) => Ok(m.validate(&lib.skeleton.joints, &lib.declarations)),
        Err(e) => Ok(vec![e.to_string()]),
    }
}

/// Reference evaluation of a scripted sequence, used to check the browser
/// mirror against Rust. Offline tooling only; the page never calls it per frame.
pub fn simulate(value: &Value) -> Result<Value> {
    use pose_compose::layers::{LayerWork, run_sequence};
    let lib = action_library()?;
    let req: SimulateRequest = serde_json::from_value(value.clone())?;
    ensure!(req.times_s.len() <= 64, "at most 64 sample times");
    let model = req.model.as_ref().unwrap_or(&lib.model);
    let errors = model.validate(&lib.skeleton.joints, &lib.declarations);
    ensure!(errors.is_empty(), "{}", errors.join("; "));
    let seq = model
        .sequences
        .iter()
        .find(|s| s.id == req.sequence_id)
        .with_context(|| format!("unknown sequence '{}'", req.sequence_id))?;
    let mut work = LayerWork::new(model, &lib.skeleton);
    let mut samples = Vec::new();
    for t in &req.times_s {
        let rt = run_sequence(model, seq, req.movement, *t);
        work.evaluate(model, &lib.skeleton, &lib.clips, &rt)
            .map_err(|e| anyhow!(e))?;
        samples.push(json!({
            "t": t, "runtime": rt, "pose": work.pose, "claims": work.claims,
            "activity": work.activity, "aim": work.aim, "frame": work.frame,
        }));
    }
    Ok(json!({ "sequence_id": seq.id, "samples": samples }))
}
