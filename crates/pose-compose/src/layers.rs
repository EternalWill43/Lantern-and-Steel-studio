//! Data-driven combat layer model: LOCOMOTION, ACTION (torso / off hand / main
//! hand) and AIM layers over one skeleton.
//!
//! The model (`LayerModel`) is plain JSON: named bone regions, per-layer bone
//! masks, an action state graph, gait sets and the mouse-aim distribution.
//! Evaluation is split into two pure steps mirrored one-to-one by
//! `web/pose_compose.js`:
//!
//! 1. [`advance`] steps a small [`LayerRuntime`] (state graph clocks, gait
//!    phase, smoothed velocity/look/body yaw) from one input sample.
//! 2. [`LayerWork::evaluate`] turns that runtime into a pose without mutating
//!    it. Masks, aim paths and pose buffers are prepared once per model, so a
//!    frame does no allocation.
//!
//! Evaluation order: locomotion base -> arm carriage -> action layers in
//! ascending priority (cross-faded as complete poses, so a transition never dips
//! through the locomotion arms) -> aim. Nothing here moves a game actor: the integrated
//! position is a preview treadmill only.

use crate::{
    IDENTITY_Q, PoseClip, Quat, SampledPose, lerp3, quat_axis_angle, quat_inv, quat_mul,
    quat_slerp, sample_clip_into, smoothstep,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const LAYER_MODEL_SCHEMA_VERSION: u32 = 1;
/// Fixed step used for scripted sequences so replays are bit-identical.
pub const SEQUENCE_DT: f64 = 1.0 / 120.0;

fn yes() -> bool {
    true
}
fn one() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    /// Full-body gait; always evaluated first and owns pelvis, legs and root.
    Base,
    /// Fixed turns that hold the arms of the normal gaits off the body.
    Carriage,
    /// Masked replacement of the pose below it.
    Override,
    /// Masked rotation added on top of the pose below it.
    Additive,
    /// Procedural look distribution; always evaluated last.
    Aim,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerDef {
    pub id: String,
    pub label: String,
    pub kind: LayerKind,
    pub priority: i32,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "one")]
    pub weight: f64,
    /// Region id -> influence.
    #[serde(default)]
    pub regions: BTreeMap<String, f64>,
    /// Joint name -> influence, replacing the region value for that bone.
    #[serde(default)]
    pub bones: BTreeMap<String, f64>,
    #[serde(default)]
    pub notes: String,
}

/// A steady turn of one arm in its parent's frame. It does not depend on the
/// gait phase, so the timing, smoothness and loop of the swing stay as they are.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CarriageArm {
    pub joint: String,
    /// Actor-space axis at bind; a positive turn moves the arm outward.
    pub axis: [f64; 3],
    pub out_deg: f64,
    /// Added while the look is at its limits, where the bent spine takes the
    /// hands to the hips. See [`look_amount`].
    #[serde(default)]
    pub look_out_deg: f64,
}

/// How far the arms are carried from the body. The shipped angles suit the
/// reference body; `arm_carriage` in character-studio measures them for a
/// particular character and outfit with the limits kept here.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CarriageConfig {
    /// Gap wanted between hand or forearm and skin.
    pub skin_clearance_mm: f64,
    /// Gap wanted where either side is worn equipment.
    pub gear_clearance_mm: f64,
    /// Skin gap in the poses garments are fitted to, leaving room for layers.
    pub fit_clearance_mm: f64,
    pub max_out_deg: f64,
    pub arms: Vec<CarriageArm>,
    /// Largest turn of a guard arm.
    #[serde(default)]
    pub max_guard_deg: f64,
    /// Turns that hold a guarding arm off the chest. The guarded gaits take
    /// them in full, action tracks by their `guard_carry`.
    #[serde(default)]
    pub guard: Vec<CarriageArm>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AimBone {
    pub joint: String,
    /// Share of the look yaw this bone adds to its parent chain.
    pub yaw: f64,
    pub pitch: f64,
    /// Share of a downward look, where it differs. Negative holds back up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_down: Option<f64>,
    pub max_yaw_deg: f64,
    pub max_pitch_deg: f64,
    /// Contribution is scaled by how much this action layer is driving.
    #[serde(default)]
    pub scale_by_layer: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AimConfig {
    pub sensitivity_deg_per_px: f64,
    #[serde(default)]
    pub invert_pitch: bool,
    /// Largest look yaw away from the body that the bones may absorb.
    pub max_yaw_deg: f64,
    pub max_pitch_up_deg: f64,
    pub max_pitch_down_deg: f64,
    /// Critically damped spring rate (1/s) from raw mouse look to applied look.
    pub look_rate: f64,
    /// Standing still, the feet stay planted until the look leaves this cone.
    pub turn_start_deg: f64,
    pub turn_stop_deg: f64,
    pub turn_rate: f64,
    pub bones: Vec<AimBone>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GaitSlot {
    /// 0 forward, 90 right, 180 back, 270 left (body-local travel).
    pub angle_deg: f64,
    pub clip_id: String,
    pub stride_m: f64,
    pub speed_m_s: f64,
    #[serde(default)]
    pub phase_offset_cycles: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GaitSet {
    pub label: String,
    pub idle_clip_id: String,
    /// In-place stepping used while turning on the spot or changing stance.
    pub step_clip_id: String,
    pub slots: Vec<GaitSlot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocomotionModel {
    pub normal: GaitSet,
    pub guarded: GaitSet,
    pub velocity_rate: f64,
    pub stance_rate: f64,
    pub step_cadence_hz: f64,
    /// Gait phase a stationary character restarts from.
    pub start_phase_cycles: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionTrack {
    pub clip_id: String,
    #[serde(default = "one")]
    pub weight: f64,
    /// Share of the guard carriage this arm takes while the track plays.
    #[serde(default)]
    pub guard_carry: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transition {
    /// `block_held`, `block_released`, `stance_on`, `stance_off`, `always`, or
    /// the id of a buffered press such as `attack_light`.
    pub when: String,
    pub to: String,
    /// Earliest state-local time this may fire.
    #[serde(default)]
    pub from_s: f64,
    /// Overrides the target state's `blend_in_s`.
    #[serde(default)]
    pub blend_s: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionState {
    pub label: String,
    /// Action layer id -> clip.
    #[serde(default)]
    pub tracks: BTreeMap<String, ActionTrack>,
    /// `None` loops until an `on` transition fires.
    #[serde(default)]
    pub duration_s: Option<f64>,
    #[serde(default)]
    pub blend_in_s: f64,
    /// Locomotion stance: 0 = normal gait set, 1 = guarded gait set.
    #[serde(default)]
    pub stance: f64,
    #[serde(default = "one")]
    pub move_scale: f64,
    #[serde(default = "one")]
    pub aim_weight: f64,
    /// Turn the feet toward the look even when standing still.
    #[serde(default)]
    pub face_look: bool,
    /// Interrupts, first match wins.
    #[serde(default)]
    pub on: Vec<Transition>,
    /// Followed when `duration_s` elapses, first match wins.
    #[serde(default)]
    pub next: Vec<Transition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SequenceKey {
    pub t: f64,
    #[serde(default)]
    pub press: Option<String>,
    #[serde(default)]
    pub block: Option<bool>,
    #[serde(default)]
    pub stance: Option<bool>,
    #[serde(default, rename = "move")]
    pub movement: Option<[f64; 2]>,
    #[serde(default)]
    pub look: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sequence {
    pub id: String,
    pub label: String,
    pub duration_s: f64,
    pub keys: Vec<SequenceKey>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerModel {
    pub schema_version: u32,
    pub model_id: String,
    pub rig_id: String,
    /// Region id -> joint names. Regions partition the skeleton.
    pub regions: BTreeMap<String, Vec<String>>,
    pub layers: Vec<LayerDef>,
    #[serde(default)]
    pub arm_carriage: CarriageConfig,
    pub aim: AimConfig,
    pub locomotion: LocomotionModel,
    pub input_buffer_s: f64,
    pub initial_state: String,
    pub states: BTreeMap<String, ActionState>,
    #[serde(default)]
    pub sequences: Vec<Sequence>,
}

/// Which layers a clip is authored to drive; states may only use it there.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipDeclaration {
    pub clip_id: String,
    pub label: String,
    pub category: String,
    pub drives: Vec<String>,
    pub looped: bool,
    pub duration_s: f64,
    #[serde(default)]
    pub notes: String,
}

/// Rest hierarchy needed to turn actor-space aim into local rotations.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerSkeleton {
    pub joints: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub bind_local_rotations: Vec<Quat>,
}

impl LayerModel {
    pub fn layer(&self, id: &str) -> Option<&LayerDef> {
        self.layers.iter().find(|l| l.id == id)
    }

    /// Per-joint influence of one layer: region value, then bone override.
    pub fn mask(&self, layer: &LayerDef, joints: &[String]) -> Vec<f64> {
        joints
            .iter()
            .map(|name| {
                if let Some(w) = layer.bones.get(name) {
                    return w.clamp(0.0, 1.0);
                }
                self.regions
                    .iter()
                    .find(|(_, members)| members.contains(name))
                    .and_then(|(region, _)| layer.regions.get(region))
                    .map_or(0.0, |w| w.clamp(0.0, 1.0))
            })
            .collect()
    }

    /// Every problem found, so the Studio can show them together.
    pub fn validate(&self, joints: &[String], clips: &[ClipDeclaration]) -> Vec<String> {
        let mut errors = Vec::new();
        if self.schema_version != LAYER_MODEL_SCHEMA_VERSION {
            errors.push(format!(
                "unsupported schema_version {}",
                self.schema_version
            ));
        }
        let known: BTreeSet<&str> = joints.iter().map(String::as_str).collect();
        let mut seen = BTreeMap::<&str, &str>::new();
        for (region, members) in &self.regions {
            for name in members {
                if !known.contains(name.as_str()) {
                    errors.push(format!("region '{region}' names unknown joint '{name}'"));
                }
                if let Some(other) = seen.insert(name, region) {
                    errors.push(format!(
                        "joint '{name}' is in both '{other}' and '{region}'"
                    ));
                }
            }
        }
        for name in joints {
            if !seen.contains_key(name.as_str()) {
                errors.push(format!("joint '{name}' is in no region"));
            }
        }
        let mut ids = BTreeSet::new();
        for layer in &self.layers {
            let id = &layer.id;
            if !ids.insert(id.as_str()) {
                errors.push(format!("duplicate layer '{id}'"));
            }
            if !(0.0..=1.0).contains(&layer.weight) {
                errors.push(format!("layer '{id}' weight must be 0..1"));
            }
            for (region, w) in &layer.regions {
                if !self.regions.contains_key(region) {
                    errors.push(format!("layer '{id}' uses unknown region '{region}'"));
                }
                if !(0.0..=1.0).contains(w) {
                    errors.push(format!("layer '{id}' region '{region}' must be 0..1"));
                }
            }
            for (bone, w) in &layer.bones {
                if !known.contains(bone.as_str()) {
                    errors.push(format!("layer '{id}' uses unknown joint '{bone}'"));
                }
                if !(0.0..=1.0).contains(w) {
                    errors.push(format!("layer '{id}' joint '{bone}' must be 0..1"));
                }
            }
        }
        for (kind, name) in [(LayerKind::Base, "base"), (LayerKind::Aim, "aim")] {
            if self.layers.iter().filter(|l| l.kind == kind).count() != 1 {
                errors.push(format!("exactly one '{name}' layer is required"));
            }
        }
        if self
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Carriage)
            .count()
            > 1
        {
            errors.push("at most one 'carriage' layer is allowed".into());
        }
        let c = &self.arm_carriage;
        let normal = c.arms.iter().map(|a| (a, c.max_out_deg));
        for (arm, max) in normal.chain(c.guard.iter().map(|a| (a, c.max_guard_deg))) {
            if !known.contains(arm.joint.as_str()) {
                errors.push(format!("arm_carriage uses unknown joint '{}'", arm.joint));
            }
            let len = arm.axis.iter().map(|v| v * v).sum::<f64>().sqrt();
            if len.is_nan() || (len - 1.0).abs() >= 1e-3 {
                errors.push(format!("arm_carriage axis of '{}' must be unit", arm.joint));
            }
            let widest = arm.out_deg + arm.look_out_deg;
            if !(arm.out_deg >= 0.0 && arm.look_out_deg >= 0.0 && widest <= max) {
                errors.push(format!(
                    "arm_carriage angles of '{}' must add up to 0..{max}",
                    arm.joint
                ));
            }
        }
        let a = &self.aim;
        for (name, v) in [
            ("skin_clearance_mm", c.skin_clearance_mm),
            ("gear_clearance_mm", c.gear_clearance_mm),
            ("fit_clearance_mm", c.fit_clearance_mm),
            ("max_out_deg", c.max_out_deg),
            ("max_guard_deg", c.max_guard_deg),
            ("sensitivity_deg_per_px", a.sensitivity_deg_per_px),
            ("max_yaw_deg", a.max_yaw_deg),
            ("max_pitch_up_deg", a.max_pitch_up_deg),
            ("max_pitch_down_deg", a.max_pitch_down_deg),
            ("look_rate", a.look_rate),
            ("turn_start_deg", a.turn_start_deg),
            ("turn_stop_deg", a.turn_stop_deg),
            ("turn_rate", a.turn_rate),
            ("velocity_rate", self.locomotion.velocity_rate),
            ("stance_rate", self.locomotion.stance_rate),
            ("step_cadence_hz", self.locomotion.step_cadence_hz),
            ("input_buffer_s", self.input_buffer_s),
        ] {
            if !v.is_finite() || v < 0.0 {
                errors.push(format!("{name} must be a non-negative number"));
            }
        }
        for b in &a.bones {
            if !known.contains(b.joint.as_str()) {
                errors.push(format!("aim uses unknown joint '{}'", b.joint));
            }
            if [b.yaw, b.pitch, b.max_yaw_deg, b.max_pitch_deg]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0)
            {
                errors.push(format!("aim bone '{}' needs non-negative values", b.joint));
            }
            if let Some(l) = &b.scale_by_layer {
                if !ids.contains(l.as_str()) {
                    errors.push(format!(
                        "aim bone '{}' scales by unknown layer '{l}'",
                        b.joint
                    ));
                }
            }
        }
        let drives = |clip: &str, layer: &str| {
            clips
                .iter()
                .find(|c| c.clip_id == clip)
                .map(|c| c.drives.iter().any(|d| d == layer))
        };
        let base = self.layers.iter().find(|l| l.kind == LayerKind::Base);
        let base = base.map_or("", |l| l.id.as_str());
        for set in [&self.locomotion.normal, &self.locomotion.guarded] {
            if set.slots.len() < 3 {
                errors.push(format!(
                    "gait set '{}' needs at least 3 directions",
                    set.label
                ));
            }
            for s in &set.slots {
                // Written so NaN also fails.
                if !(s.stride_m > 0.0 && s.speed_m_s > 0.0) {
                    errors.push(format!(
                        "gait '{}' needs positive stride and speed",
                        s.clip_id
                    ));
                }
            }
            for clip in set
                .slots
                .iter()
                .map(|s| &s.clip_id)
                .chain([&set.idle_clip_id, &set.step_clip_id])
            {
                if drives(clip, base) != Some(true) {
                    errors.push(format!("'{clip}' is not a locomotion clip"));
                }
            }
        }
        if !self.states.contains_key(&self.initial_state) {
            errors.push(format!("unknown initial_state '{}'", self.initial_state));
        }
        for (id, s) in &self.states {
            for (layer, track) in &s.tracks {
                if !(0.0..=1.0).contains(&track.guard_carry) {
                    errors.push(format!(
                        "state '{id}' track '{layer}' guard_carry must be 0..1"
                    ));
                }
                match self.layer(layer).map(|l| l.kind) {
                    Some(LayerKind::Override | LayerKind::Additive) => {}
                    _ => errors.push(format!(
                        "state '{id}' track '{layer}' is not an action layer"
                    )),
                }
                match drives(&track.clip_id, layer) {
                    None => errors.push(format!(
                        "state '{id}' uses unknown clip '{}'",
                        track.clip_id
                    )),
                    Some(false) => errors.push(format!(
                        "clip '{}' does not declare layer '{layer}' (state '{id}')",
                        track.clip_id
                    )),
                    Some(true) => {}
                }
            }
            for t in s.on.iter().chain(&s.next) {
                if !self.states.contains_key(&t.to) {
                    errors.push(format!("state '{id}' transitions to unknown '{}'", t.to));
                }
            }
            match s.duration_s {
                Some(d) if !(d.is_finite() && d >= 0.02) => {
                    errors.push(format!("state '{id}' duration_s must be at least 0.02"));
                }
                Some(_) if !s.next.iter().any(|t| t.when == "always") => {
                    errors.push(format!("state '{id}' needs a final 'always' next"));
                }
                _ => {}
            }
        }
        errors
    }
}

/// Critically damped spring, integrated exactly so any step size is stable.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Spring {
    pub x: f64,
    pub v: f64,
}

impl Spring {
    pub fn at(x: f64) -> Self {
        Self { x, v: 0.0 }
    }
    pub fn step(&mut self, target: f64, rate: f64, dt: f64) {
        if rate <= 0.0 {
            *self = Self::at(target);
            return;
        }
        let y = self.x - target;
        let j = self.v + y * rate;
        let e = (-rate * dt).exp();
        self.x = target + (y + j * dt) * e;
        self.v = (self.v - j * rate * dt) * e;
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LayerInput {
    /// Travel intent relative to the look direction: [right, forward].
    #[serde(default, rename = "move")]
    pub movement: [f64; 2],
    /// Raw look [yaw right, pitch up] in degrees; yaw is unwrapped.
    #[serde(default)]
    pub look: [f64; 2],
    #[serde(default)]
    pub block: bool,
    #[serde(default)]
    pub stance: bool,
    #[serde(default)]
    pub press: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EnteredState {
    pub state: String,
    pub enter_s: f64,
    pub blend_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LayerRuntime {
    pub time_s: f64,
    /// Oldest first; everything before a completed blend is dropped.
    pub history: Vec<EnteredState>,
    pub buffered: Option<(String, f64)>,
    pub phase_cycles: f64,
    pub velocity: [Spring; 2],
    pub stance: Spring,
    pub step: Spring,
    pub look_yaw: Spring,
    pub look_pitch: Spring,
    pub body_yaw: Spring,
    pub turning: bool,
    pub position: [f64; 2],
}

impl LayerRuntime {
    pub fn new(model: &LayerModel) -> Self {
        Self {
            time_s: 0.0,
            history: vec![EnteredState {
                state: model.initial_state.clone(),
                enter_s: 0.0,
                blend_s: 0.0,
            }],
            buffered: None,
            phase_cycles: model.locomotion.start_phase_cycles,
            velocity: [Spring::default(); 2],
            stance: Spring::at(model.states[&model.initial_state].stance),
            step: Spring::default(),
            look_yaw: Spring::default(),
            look_pitch: Spring::default(),
            body_yaw: Spring::default(),
            turning: false,
            position: [0.0, 0.0],
        }
    }
    pub fn state(&self) -> &EnteredState {
        self.history.last().expect("runtime always has a state")
    }
}

/// Rotate a [right, forward] vector by a yaw to the right.
fn rotate_yaw(v: [f64; 2], yaw_deg: f64) -> [f64; 2] {
    let (s, c) = yaw_deg.to_radians().sin_cos();
    [v[0] * c + v[1] * s, v[1] * c - v[0] * s]
}

/// The two slots either side of a travel direction, weighted so the blended
/// stride vector points exactly along it, plus that stride and speed.
struct GaitMix {
    slots: [(usize, f64); 2],
    stride_m: f64,
    speed_m_s: f64,
}

fn gait_mix(set: &GaitSet, dir_deg: f64) -> GaitMix {
    let slots = &set.slots;
    // Nearest slot at or before the direction, then the next one after it.
    let (mut ia, mut off) = (0, f64::INFINITY);
    for (i, s) in slots.iter().enumerate() {
        let d = (dir_deg - s.angle_deg).rem_euclid(360.0);
        if d < off {
            (ia, off) = (i, d);
        }
    }
    let a = &slots[ia];
    let (mut ib, mut span) = (ia, f64::INFINITY);
    for (i, s) in slots.iter().enumerate() {
        let d = (s.angle_deg - a.angle_deg).rem_euclid(360.0);
        if i != ia && d > 0.0 && d < span {
            (ib, span) = (i, d);
        }
    }
    if span >= 180.0 {
        return GaitMix {
            slots: [(ia, 1.0), (ia, 0.0)],
            stride_m: a.stride_m,
            speed_m_s: a.speed_m_s,
        };
    }
    let b = &slots[ib];
    let (off, span) = (off.to_radians(), span.to_radians());
    let ca = (span - off).sin() / span.sin();
    let cb = off.sin() / span.sin();
    let (wa, wb) = (ca / a.stride_m, cb / b.stride_m);
    let total = wa + wb;
    GaitMix {
        slots: [(ia, wa / total), (ib, wb / total)],
        stride_m: 1.0 / total,
        speed_m_s: 1.0 / (ca / a.speed_m_s + cb / b.speed_m_s),
    }
}

struct GaitState {
    direction_deg: f64,
    stride_m: f64,
    nominal_m_s: f64,
    /// 0 standing, 1 full stride.
    weight: f64,
}

fn gait_state(model: &LayerModel, rt: &LayerRuntime) -> GaitState {
    let world = [rt.velocity[0].x, rt.velocity[1].x];
    let local = rotate_yaw(world, -rt.body_yaw.x);
    let speed = local[0].hypot(local[1]);
    let direction_deg = if speed > 1e-6 {
        local[0].atan2(local[1]).to_degrees()
    } else {
        0.0
    };
    let g = rt.stance.x.clamp(0.0, 1.0);
    let normal = gait_mix(&model.locomotion.normal, direction_deg);
    let guarded = gait_mix(&model.locomotion.guarded, direction_deg);
    let nominal_m_s = normal.speed_m_s + (guarded.speed_m_s - normal.speed_m_s) * g;
    let x = (speed / nominal_m_s).clamp(0.0, 1.0);
    GaitState {
        direction_deg,
        stride_m: normal.stride_m + (guarded.stride_m - normal.stride_m) * g,
        nominal_m_s,
        // Below the nominal speed strides shorten; `advance` lowers cadence to
        // match, so the planted foot still tracks the ground.
        weight: x * (2.0 - x),
    }
}

fn condition(when: &str, input: &LayerInput, buffered: &Option<(String, f64)>) -> bool {
    match when {
        "always" => true,
        "block_held" => input.block,
        "block_released" => !input.block,
        "stance_on" => input.stance,
        "stance_off" => !input.stance,
        press => buffered.as_ref().is_some_and(|(id, _)| id == press),
    }
}

/// Step the runtime by `dt` seconds. Deterministic: the same inputs always give
/// the same runtime.
pub fn advance(model: &LayerModel, rt: &mut LayerRuntime, input: &LayerInput, dt: f64) {
    let dt = if dt.is_finite() {
        dt.clamp(0.0, 0.1)
    } else {
        0.0
    };
    rt.time_s += dt;
    if let Some(id) = &input.press {
        rt.buffered = Some((id.clone(), rt.time_s));
    }
    if rt
        .buffered
        .as_ref()
        .is_some_and(|(_, t)| rt.time_s - t > model.input_buffer_s)
    {
        rt.buffered = None;
    }
    // Action graph. Bounded so a cyclic graph cannot hang a frame.
    for _ in 0..4 {
        let cur = rt.state();
        let (state, entered_s) = (&model.states[&cur.state], cur.enter_s);
        let local = rt.time_s - entered_s;
        let mut enter_s = rt.time_s;
        let mut hit = state
            .on
            .iter()
            .find(|t| local >= t.from_s && condition(&t.when, input, &rt.buffered));
        if hit.is_none() && state.duration_s.is_some_and(|d| local >= d) {
            hit = state
                .next
                .iter()
                .find(|t| condition(&t.when, input, &rt.buffered));
            enter_s = entered_s + state.duration_s.unwrap_or(0.0);
        }
        let Some(t) = hit else { break };
        if rt.buffered.as_ref().is_some_and(|(id, _)| *id == t.when) {
            rt.buffered = None;
        }
        rt.history.push(EnteredState {
            state: t.to.clone(),
            enter_s,
            blend_s: t.blend_s.unwrap_or(model.states[&t.to].blend_in_s).max(0.0),
        });
    }
    if let Some(done) = rt
        .history
        .iter()
        .rposition(|h| rt.time_s - h.enter_s >= h.blend_s)
    {
        rt.history.drain(..done);
    }
    let state = &model.states[&rt.state().state];

    // Look and travel.
    let aim = &model.aim;
    let pitch = input.look[1].clamp(-aim.max_pitch_down_deg, aim.max_pitch_up_deg);
    rt.look_yaw.step(input.look[0], aim.look_rate, dt);
    rt.look_pitch.step(pitch, aim.look_rate, dt);
    let g = rt.stance.x.clamp(0.0, 1.0);
    let len = input.movement[0].hypot(input.movement[1]);
    let mut want = [0.0, 0.0];
    if len > 1e-6 {
        let dir = input.movement[0].atan2(input.movement[1]).to_degrees();
        let vn = gait_mix(&model.locomotion.normal, dir).speed_m_s;
        let vg = gait_mix(&model.locomotion.guarded, dir).speed_m_s;
        let speed = (vn + (vg - vn) * g) * len.min(1.0) * state.move_scale / len;
        let local = [input.movement[0] * speed, input.movement[1] * speed];
        want = rotate_yaw(local, rt.look_yaw.x);
    }
    for k in 0..2 {
        rt.velocity[k].step(want[k], model.locomotion.velocity_rate, dt);
        rt.position[k] += rt.velocity[k].x * dt;
    }
    rt.stance
        .step(state.stance, model.locomotion.stance_rate, dt);

    // Body yaw: travelling and attacking face the look; standing waits for the
    // look to leave the cone, then turns until it is nearly aligned.
    let off = (rt.look_yaw.x - rt.body_yaw.x).abs();
    if off > aim.turn_start_deg {
        rt.turning = true;
    } else if off < aim.turn_stop_deg {
        rt.turning = false;
    }
    let target = if rt.turning || state.face_look || len > 1e-6 {
        rt.look_yaw.x
    } else {
        // Coast to rest without overshoot.
        rt.body_yaw.x + rt.body_yaw.v / aim.turn_rate.max(1e-6)
    };
    rt.body_yaw.step(target, aim.turn_rate, dt);

    // Gait clock.
    let gait = gait_state(model, rt);
    let speed = rt.velocity[0].x.hypot(rt.velocity[1].x);
    let shuffle = (rt.body_yaw.v.abs() / 60.0)
        .max(rt.stance.v.abs() * 0.5)
        .min(1.0);
    rt.step.step(shuffle * (1.0 - gait.weight), 14.0, dt);
    let cadence = if speed <= 1e-4 {
        0.0
    } else if speed < gait.nominal_m_s {
        gait.nominal_m_s / gait.stride_m / (2.0 - speed / gait.nominal_m_s)
    } else {
        speed / gait.stride_m
    };
    let step_cadence = model.locomotion.step_cadence_hz * rt.step.x.clamp(0.0, 1.0);
    rt.phase_cycles = (rt.phase_cycles + cadence.max(step_cadence) * dt).rem_euclid(1.0);
    if gait.weight < 1e-3 && rt.step.x < 1e-3 {
        rt.phase_cycles = model.locomotion.start_phase_cycles;
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct AimContribution {
    pub joint: usize,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// Accumulated aim at this bone, i.e. how far it turned in actor space.
    pub total_yaw_deg: f64,
    pub total_pitch_deg: f64,
    pub clamped: bool,
}

/// Scalars describing the last evaluated frame.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct LayerFrame {
    /// Look relative to the feet, before shares and limits per bone.
    pub aim_yaw_deg: f64,
    pub aim_pitch_deg: f64,
    pub aim_weight: f64,
    pub state_time_s: f64,
    pub travel_direction_deg: f64,
    pub stride_m: f64,
    pub stride_weight: f64,
}

/// One action layer ready to apply: only the joints it touches.
struct PreparedLayer {
    /// Index into `LayerModel::layers`.
    layer: usize,
    additive: bool,
    mask: Vec<(usize, f64)>,
}

/// How far a look has gone towards its limits: 0 ahead, 1 at any edge, and
/// flat around straight ahead so nothing kinks there.
pub fn look_amount(aim: &AimConfig, yaw_deg: f64, pitch_deg: f64) -> f64 {
    let max_pitch = if pitch_deg > 0.0 {
        aim.max_pitch_up_deg
    } else {
        aim.max_pitch_down_deg
    };
    let part = |v: f64, max: f64| if max > 0.0 { v / max } else { 0.0 };
    let (y, p) = (part(yaw_deg, aim.max_yaw_deg), part(pitch_deg, max_pitch));
    (y * y + p * p).min(1.0)
}

/// Local rotation that applies a carriage turn: premultiply the joint's own.
/// `bind` is the joint's bind orientation in actor space, `look` a
/// [`look_amount`].
pub fn carriage_turn(arm: &CarriageArm, bind: Quat, weight: f64, look: f64) -> Quat {
    let out = arm.out_deg + arm.look_out_deg * look;
    let turn = quat_axis_angle(arm.axis, (out * weight).to_radians());
    quat_mul(quat_inv(bind), quat_mul(turn, bind))
}

/// One joint on the way from the root to an aim bone.
struct AimStep {
    joint: usize,
    /// Position of the parent in the path.
    parent: Option<usize>,
    /// Index into `AimConfig::bones`.
    bone: Option<usize>,
    /// Action layer whose activity scales the bone.
    scale: Option<usize>,
}

#[derive(Clone, Copy)]
struct AimScratch {
    before: Quat,
    after: Quat,
    total: [f64; 2],
}

/// Prepared masks and reusable buffers for one model and skeleton. Rebuild it
/// after editing masks, layer order or aim bones; weights are read live.
pub struct LayerWork {
    order: Vec<PreparedLayer>,
    /// Joint and actor-space bind orientation per entry of the carriage.
    carriage: Vec<(usize, Quat)>,
    guard: Vec<(usize, Quat)>,
    aim_path: Vec<AimStep>,
    aim_scratch: Vec<AimScratch>,
    base: SampledPose,
    target: SampledPose,
    sample: SampledPose,
    travel: SampledPose,
    /// Results of the last `evaluate`.
    pub pose: SampledPose,
    /// Index into `LayerModel::layers` of the action layer driving each joint,
    /// or -1 where locomotion shows.
    pub claims: Vec<i32>,
    /// How strongly each entry of `LayerModel::layers` is driving, 0..1.
    pub activity: Vec<f64>,
    pub aim: Vec<AimContribution>,
    pub frame: LayerFrame,
}

fn blend_pose(into: &mut SampledPose, other: &SampledPose, w: f64) {
    for (a, b) in into.rotations.iter_mut().zip(&other.rotations) {
        *a = quat_slerp(*a, *b, w);
    }
    for (a, b) in into.translations.iter_mut().zip(&other.translations) {
        *a = lerp3(*a, *b, w);
    }
}

fn copy_pose(into: &mut SampledPose, from: &SampledPose) {
    into.rotations.copy_from_slice(&from.rotations);
    into.translations.copy_from_slice(&from.translations);
}

fn find_clip<'a>(
    clips: &'a BTreeMap<String, PoseClip>,
    id: &str,
    joints: usize,
) -> Result<&'a PoseClip, String> {
    let clip = clips
        .get(id)
        .ok_or_else(|| format!("missing clip '{id}'"))?;
    if clip.joint_count != joints {
        return Err(format!("clip '{id}' joint_count mismatch"));
    }
    Ok(clip)
}

fn sample_gait_set(
    set: &GaitSet,
    clips: &BTreeMap<String, PoseClip>,
    rt: &LayerRuntime,
    gait: &GaitState,
    out: &mut SampledPose,
    [sample, travel]: [&mut SampledPose; 2],
) -> Result<(), String> {
    let n = out.rotations.len();
    let at = |id: &str, offset: f64, into: &mut SampledPose| -> Result<(), String> {
        let c = find_clip(clips, id, n)?;
        let phase = (rt.phase_cycles + offset).rem_euclid(1.0);
        sample_clip_into(c, phase * c.duration_s, true, into);
        Ok(())
    };
    let idle = find_clip(clips, &set.idle_clip_id, n)?;
    sample_clip_into(idle, rt.time_s, true, out);
    let step_w = rt.step.x.clamp(0.0, 1.0);
    if step_w > 1e-6 {
        at(&set.step_clip_id, 0.0, sample)?;
        blend_pose(out, sample, step_w);
    }
    if gait.weight > 1e-6 {
        let [(ia, _), (ib, wb)] = gait_mix(set, gait.direction_deg).slots;
        let (a, b) = (&set.slots[ia], &set.slots[ib]);
        at(&a.clip_id, a.phase_offset_cycles, travel)?;
        if wb > 1e-9 {
            at(&b.clip_id, b.phase_offset_cycles, sample)?;
            blend_pose(travel, sample, wb);
        }
        blend_pose(out, travel, gait.weight);
    }
    Ok(())
}

impl LayerWork {
    pub fn new(model: &LayerModel, skeleton: &LayerSkeleton) -> Self {
        let n = skeleton.joints.len();
        let mut order: Vec<PreparedLayer> = Vec::new();
        for (i, l) in model.layers.iter().enumerate() {
            if matches!(l.kind, LayerKind::Override | LayerKind::Additive) {
                let mask = model.mask(l, &skeleton.joints).into_iter().enumerate();
                order.push(PreparedLayer {
                    layer: i,
                    additive: l.kind == LayerKind::Additive,
                    mask: mask.filter(|(_, w)| *w > 0.0).collect(),
                });
            }
        }
        order.sort_by_key(|p| {
            let l = &model.layers[p.layer];
            (l.priority, l.id.clone())
        });
        let bind_world = |mut j: usize| {
            let mut q = skeleton.bind_local_rotations[j];
            while let Some(p) = skeleton.parents[j] {
                q = quat_mul(skeleton.bind_local_rotations[p], q);
                j = p;
            }
            q
        };
        let prepare = |arms: &[CarriageArm]| -> Vec<(usize, Quat)> {
            arms.iter()
                .filter_map(|a| {
                    let j = skeleton.joints.iter().position(|n| *n == a.joint)?;
                    Some((j, bind_world(j)))
                })
                .collect()
        };
        let carriage = prepare(&model.arm_carriage.arms);
        let guard = prepare(&model.arm_carriage.guard);
        // Aim only has to walk its bones and their ancestors.
        let bone_of = |j: usize| {
            let name = &skeleton.joints[j];
            model.aim.bones.iter().position(|b| b.joint == *name)
        };
        let mut wanted = vec![false; n];
        for j in 0..n {
            if bone_of(j).is_some() {
                let mut at = Some(j);
                while let Some(k) = at.filter(|k| !wanted[*k]) {
                    wanted[k] = true;
                    at = skeleton.parents[k];
                }
            }
        }
        let mut aim_path: Vec<AimStep> = Vec::new();
        for j in (0..n).filter(|j| wanted[*j]) {
            let bone = bone_of(j);
            let scale = bone.and_then(|b| model.aim.bones[b].scale_by_layer.as_ref());
            let parent = skeleton.parents[j];
            aim_path.push(AimStep {
                joint: j,
                parent: parent.and_then(|p| aim_path.iter().position(|s| s.joint == p)),
                bone,
                scale: scale.and_then(|id| model.layers.iter().position(|l| l.id == *id)),
            });
        }
        let rest = AimScratch {
            before: IDENTITY_Q,
            after: IDENTITY_Q,
            total: [0.0; 2],
        };
        let pose = SampledPose::identity(n);
        Self {
            aim: Vec::with_capacity(model.aim.bones.len()),
            aim_scratch: vec![rest; aim_path.len()],
            aim_path,
            carriage,
            guard,
            order,
            base: pose.clone(),
            target: pose.clone(),
            sample: pose.clone(),
            travel: pose.clone(),
            pose,
            claims: vec![-1; n],
            activity: vec![0.0; model.layers.len()],
            frame: LayerFrame::default(),
        }
    }

    /// Evaluate `rt` into `self`. Does not mutate the runtime.
    pub fn evaluate(
        &mut self,
        model: &LayerModel,
        skeleton: &LayerSkeleton,
        clips: &BTreeMap<String, PoseClip>,
        rt: &LayerRuntime,
    ) -> Result<(), String> {
        let n = self.pose.rotations.len();
        // 1. LOCOMOTION. Settled in one stance, only that gait set is sampled.
        let gait = gait_state(model, rt);
        let g = rt.stance.x.clamp(0.0, 1.0);
        let loco = &model.locomotion;
        let spare = [&mut self.sample, &mut self.travel];
        if g <= 1.0 - 1e-6 {
            sample_gait_set(&loco.normal, clips, rt, &gait, &mut self.base, spare)?;
            if g > 1e-6 {
                let spare = [&mut self.sample, &mut self.travel];
                sample_gait_set(&loco.guarded, clips, rt, &gait, &mut self.target, spare)?;
                blend_pose(&mut self.base, &self.target, g);
            }
        } else {
            sample_gait_set(&loco.guarded, clips, rt, &gait, &mut self.base, spare)?;
        }

        let limit = model.aim.max_yaw_deg;
        let yaw = (rt.look_yaw.x - rt.body_yaw.x).clamp(-limit, limit);
        let pitch = rt.look_pitch.x;
        self.claims.fill(-1);
        self.activity.fill(0.0);
        // Normal gaits hold the hands off the hips, guarded ones off the chest.
        let look = look_amount(&model.aim, yaw, pitch);
        let mut carry = 0.0;
        if let Some(i) = model
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Carriage && l.enabled)
        {
            carry = model.layers[i].weight.clamp(0.0, 1.0);
            self.activity[i] = carry * (1.0 - g);
            let c = &model.arm_carriage;
            let q = &mut self.base.rotations;
            carry_arms(&c.arms, &self.carriage, carry * (1.0 - g), look, q);
            carry_arms(&c.guard, &self.guard, carry * g, look, q);
        }

        // 2. ACTION: each entered state is a complete pose over the same base.
        let mut aim_weight = 0.0;
        for (k, entered) in rt.history.iter().enumerate() {
            let state = &model.states[&entered.state];
            let local = (rt.time_s - entered.enter_s).max(0.0);
            let alpha = if k == 0 || entered.blend_s <= 0.0 {
                1.0
            } else {
                smoothstep(local / entered.blend_s)
            };
            let newest = k + 1 == rt.history.len();
            copy_pose(&mut self.target, &self.base);
            for prepared in &self.order {
                let layer = &model.layers[prepared.layer];
                let track = state.tracks.get(&layer.id).filter(|_| layer.enabled);
                let w = track.map_or(0.0, |t| (t.weight * layer.weight).clamp(0.0, 1.0));
                let activity = &mut self.activity[prepared.layer];
                *activity += (w - *activity) * alpha;
                let Some(track) = track.filter(|_| w > 1e-9) else {
                    continue;
                };
                let clip = find_clip(clips, &track.clip_id, n)?;
                sample_clip_into(clip, local, state.duration_s.is_none(), &mut self.sample);
                if !prepared.additive {
                    // Arms outside the mask are never read from the sample.
                    let arms = &model.arm_carriage.guard;
                    let (w, q) = (carry * track.guard_carry, &mut self.sample.rotations);
                    carry_arms(arms, &self.guard, w, look, q);
                }
                let (out, s) = (&mut self.target, &self.sample);
                for &(j, mask) in &prepared.mask {
                    let mw = mask * w;
                    if prepared.additive {
                        let add = quat_slerp(IDENTITY_Q, s.rotations[j], mw);
                        out.rotations[j] = quat_mul(out.rotations[j], add);
                    } else {
                        out.rotations[j] = quat_slerp(out.rotations[j], s.rotations[j], mw);
                        out.translations[j] = lerp3(out.translations[j], s.translations[j], mw);
                    }
                    if newest {
                        self.claims[j] = prepared.layer as i32;
                    }
                }
            }
            aim_weight += (state.aim_weight - aim_weight) * alpha;
            if alpha >= 1.0 {
                std::mem::swap(&mut self.pose, &mut self.target);
            } else {
                blend_pose(&mut self.pose, &self.target, alpha);
            }
        }

        // 3. AIM
        for (i, l) in model.layers.iter().enumerate() {
            match l.kind {
                LayerKind::Base => self.activity[i] = 1.0,
                LayerKind::Aim => {
                    aim_weight *= if l.enabled { l.weight } else { 0.0 };
                    self.activity[i] = aim_weight;
                }
                _ => {}
            }
        }
        self.apply_aim(&model.aim, skeleton, yaw * aim_weight, pitch * aim_weight);
        self.frame = LayerFrame {
            aim_yaw_deg: yaw,
            aim_pitch_deg: pitch,
            aim_weight,
            state_time_s: rt.time_s - rt.state().enter_s,
            travel_direction_deg: gait.direction_deg,
            stride_m: gait.stride_m,
            stride_weight: gait.weight,
        };
        Ok(())
    }

    /// Distribute a look yaw (right) / pitch (up) over the configured bones as
    /// actor-space rotations accumulated down the hierarchy, on `self.pose`.
    /// Bones that are not listed keep their local pose, so hands and props
    /// follow their parents. A zero look leaves the pose bit-identical.
    pub fn apply_aim(
        &mut self,
        cfg: &AimConfig,
        skeleton: &LayerSkeleton,
        yaw_deg: f64,
        pitch_deg: f64,
    ) {
        self.aim.clear();
        if yaw_deg.abs() < 1e-9 && pitch_deg.abs() < 1e-9 {
            return;
        }
        for (i, step) in self.aim_path.iter().enumerate() {
            let bind = skeleton.bind_local_rotations[step.joint];
            let rotation = &mut self.pose.rotations[step.joint];
            let local = quat_mul(bind, *rotation);
            let parent = step.parent.map_or(
                AimScratch {
                    before: IDENTITY_Q,
                    after: IDENTITY_Q,
                    total: [0.0; 2],
                },
                |p| self.aim_scratch[p],
            );
            let before = quat_mul(parent.before, local);
            let Some(bone) = step.bone.map(|b| &cfg.bones[b]) else {
                self.aim_scratch[i] = AimScratch {
                    before,
                    after: quat_mul(parent.after, local),
                    total: parent.total,
                };
                continue;
            };
            let k = step.scale.map_or(1.0, |l| self.activity[l]);
            let pitch = match bone.pitch_down {
                Some(down) if pitch_deg < 0.0 => down,
                _ => bone.pitch,
            };
            let raw = [yaw_deg * bone.yaw * k, pitch_deg * pitch * k];
            let add = [
                raw[0].clamp(-bone.max_yaw_deg, bone.max_yaw_deg),
                raw[1].clamp(-bone.max_pitch_deg, bone.max_pitch_deg),
            ];
            let total = [parent.total[0] + add[0], parent.total[1] + add[1]];
            let turn = quat_mul(
                quat_axis_angle([0.0, 0.0, 1.0], -total[0].to_radians()),
                quat_axis_angle([1.0, 0.0, 0.0], total[1].to_radians()),
            );
            let after = quat_mul(turn, before);
            *rotation = quat_mul(quat_inv(bind), quat_mul(quat_inv(parent.after), after));
            self.aim_scratch[i] = AimScratch {
                before,
                after,
                total,
            };
            self.aim.push(AimContribution {
                joint: step.joint,
                yaw_deg: add[0],
                pitch_deg: add[1],
                total_yaw_deg: total[0],
                total_pitch_deg: total[1],
                clamped: add != raw,
            });
        }
    }
}

fn carry_arms(
    turns: &[CarriageArm],
    arms: &[(usize, Quat)],
    weight: f64,
    look: f64,
    rotations: &mut [Quat],
) {
    if weight <= 0.0 {
        return;
    }
    for (arm, &(j, bind)) in turns.iter().zip(arms) {
        rotations[j] = quat_mul(carriage_turn(arm, bind, weight, look), rotations[j]);
    }
}

/// Input of a scripted sequence during fixed step `step` (levels hold, presses
/// fire once). `movement` replaces the scripted travel when given.
pub fn sequence_input(seq: &Sequence, step: usize, movement: Option<[f64; 2]>) -> LayerInput {
    let mut input = LayerInput::default();
    for key in &seq.keys {
        let at = (key.t / SEQUENCE_DT).round() as usize;
        if at > step {
            continue;
        }
        input.block = key.block.unwrap_or(input.block);
        input.stance = key.stance.unwrap_or(input.stance);
        input.movement = key.movement.unwrap_or(input.movement);
        input.look = key.look.unwrap_or(input.look);
        if at == step && key.press.is_some() {
            input.press = key.press.clone();
        }
    }
    if let Some(m) = movement {
        input.movement = m;
    }
    input
}

/// Replay a scripted sequence from its start to `time_s`.
pub fn run_sequence(
    model: &LayerModel,
    seq: &Sequence,
    movement: Option<[f64; 2]>,
    time_s: f64,
) -> LayerRuntime {
    let mut rt = LayerRuntime::new(model);
    let steps = (time_s.clamp(0.0, seq.duration_s) / SEQUENCE_DT).round() as usize;
    for step in 0..steps {
        let input = sequence_input(seq, step, movement);
        advance(model, &mut rt, &input, SEQUENCE_DT);
    }
    rt
}
