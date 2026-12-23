//! F3 reusable equipment contracts, anatomical grip solving and attachment selection.
use crate::assets::AssetPack;
use crate::parts::PartLibrary;
use crate::preset::CharacterState;
use crate::rig::{FittedRig, RigSolve, RigState};
use glam::{DMat3, DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const EQUIPMENT_CONTRACT_VERSION: u32 = 1;
pub const ANATOMICAL_GRIP_SOLVER: &str = "anatomical_handle_v1";
pub const ANATOMICAL_GRIP_VERSION: u32 = 1;

fn identity_xyzw() -> [f64; 4] {
    [0., 0., 0., 1.]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttachmentFrame {
    pub joint: String,
    #[serde(default)]
    pub local_translation: [f64; 3],
    #[serde(default = "identity_xyzw")]
    pub local_rotation_xyzw: [f64; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FingerPose {
    /// Maximal local closure rotations in hand-local Euler XYZ degrees.
    /// Legacy fallback for contracts without an anatomical grip profile.
    pub joint_rotations_deg: BTreeMap<String, [f64; 3]>,
    #[serde(default = "one")]
    pub default_closure: f32,
    #[serde(default)]
    pub hand: String,
}
fn one() -> f32 {
    1.0
}
fn one_f64() -> f64 {
    1.0
}
fn grip_version() -> u32 {
    ANATOMICAL_GRIP_VERSION
}
fn default_finger_pad() -> f64 {
    0.0085
}
fn default_thumb_pad() -> f64 {
    0.009
}
fn default_palm_indent() -> f64 {
    0.004
}

/// Versioned anatomical grip profile. Limits are expressed in each finger
/// joint's anatomical flexion plane; the solver returns local joint rotations
/// only, preserving the full-finger skeleton and animation/IK ownership.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GripProfile {
    #[serde(default = "grip_version")]
    pub version: u32,
    pub solver: String,
    #[serde(default = "default_finger_pad")]
    pub finger_pad_m: f64,
    #[serde(default = "default_thumb_pad")]
    pub thumb_pad_m: f64,
    #[serde(default = "default_palm_indent")]
    pub palm_contact_indent_m: f64,
}

/// Versioned per-part recipe grip parameters. `finger_closure` remains the
/// top-level legacy closure control and scales the solved anatomical curl.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GripParameters {
    #[serde(default = "grip_version")]
    pub version: u32,
    #[serde(default = "one_f64")]
    pub thumb_opposition: f64,
    #[serde(default)]
    pub handle_seat_offset_m: [f64; 3],
}
impl Default for GripParameters {
    fn default() -> Self {
        Self {
            version: ANATOMICAL_GRIP_VERSION,
            thumb_opposition: 1.0,
            handle_seat_offset_m: [0.; 3],
        }
    }
}
impl GripParameters {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != ANATOMICAL_GRIP_VERSION {
            return Err(format!(
                "unsupported grip_parameters version {}",
                self.version
            ));
        }
        if !self.thumb_opposition.is_finite() || !(0.0..=1.0).contains(&self.thumb_opposition) {
            return Err("thumb_opposition must be within [0,1]".into());
        }
        if self
            .handle_seat_offset_m
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 0.05)
        {
            return Err("handle_seat_offset_m must be finite and within ±0.05 m".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetRef {
    pub preset_id: String,
    pub preset_revision: u32,
}

impl EquipmentPresetRef {
    pub fn validate(&self) -> Result<(), String> {
        if self.preset_id.is_empty()
            || self.preset_id.len() > 96
            || !self
                .preset_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("preset_ref.preset_id must use [A-Za-z0-9_-] and be <=96 chars".into());
        }
        if self.preset_revision == 0 {
            return Err("preset_ref.preset_revision must be >= 1".into());
        }
        Ok(())
    }
}

pub const GRIP_AUTHORING_VERSION: u32 = 1;

fn grip_authoring_version() -> u32 {
    GRIP_AUTHORING_VERSION
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GripMode {
    #[default]
    Procedural,
    Manual,
}

impl GripMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            GripMode::Procedural => "procedural",
            GripMode::Manual => "manual",
        }
    }
}

/// Versioned manual hand override attached to an equipment instance. Joint
/// angles are local Euler XYZ degrees in the LAS Humanoid v1 skeleton, using
/// the same convention as the rig pose and procedural grip solver. Only the
/// listed joints are claimed; unlisted digits continue to follow the
/// procedural starting grip and other joints follow the animation/rig pose.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GripManualPose {
    #[serde(default = "grip_authoring_version")]
    pub version: u32,
    #[serde(default)]
    pub joint_rotations_deg: BTreeMap<String, [f64; 3]>,
}

impl Default for GripManualPose {
    fn default() -> Self {
        Self {
            version: GRIP_AUTHORING_VERSION,
            joint_rotations_deg: BTreeMap::new(),
        }
    }
}

/// Editable articulated joints for one contract hand: wrist + three phalange
/// joints per digit (joint 4 is a nondeforming leaf marker).
pub fn editable_hand_joints(hand_name: &str) -> Vec<(String, String, u8)> {
    let mut out = vec![(hand_name.to_string(), "wrist".to_string(), 0)];
    for digit in ["Index", "Middle", "Ring", "Pinky", "Thumb"] {
        for joint in 1..=3u8 {
            out.push((
                format!("{hand_name}{digit}{joint}"),
                digit.to_ascii_lowercase(),
                joint,
            ));
        }
    }
    out
}

pub fn editable_hand_joint_names(hand_name: &str) -> Vec<String> {
    editable_hand_joints(hand_name)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect()
}

pub fn is_editable_hand_joint(hand_name: &str, joint: &str) -> bool {
    if joint == hand_name {
        return true;
    }
    let Some(rest) = joint.strip_prefix(hand_name) else {
        return false;
    };
    for digit in ["Index", "Middle", "Ring", "Pinky", "Thumb"] {
        if let Some(suffix) = rest.strip_prefix(digit) {
            return matches!(suffix, "1" | "2" | "3");
        }
    }
    false
}

pub fn contract_hand_name(contract: &EquipmentContract) -> Option<String> {
    contract
        .finger_pose
        .as_ref()
        .map(|f| f.hand.clone())
        .filter(|h| !h.is_empty())
        .or_else(|| contract.hand_compatibility.first().cloned())
}

/// Report anatomical limit violations instead of silently clamping authored
/// local rotations. The bounds follow the procedural solver's joint ranges.
pub fn manual_joint_limit_warning(hand_name: &str, joint: &str, deg: [f64; 3]) -> Option<String> {
    if joint == hand_name {
        if deg[0].abs() > 90.0 || deg[1].abs() > 90.0 || deg[2].abs() > 90.0 {
            return Some(format!(
                "{joint}: wrist local rotation {:?} exceeds ±90° limit (not clamped)",
                deg
            ));
        }
        return None;
    }
    let rest = joint.strip_prefix(hand_name)?;
    if let Some(suffix) = rest.strip_prefix("Thumb") {
        let bounds = match suffix {
            "1" => (-70.0, 95.0, -60.0, 70.0),
            "2" => (-60.0, 95.0, -50.0, 50.0),
            "3" => (-30.0, 70.0, -25.0, 25.0),
            _ => return Some(format!("{joint}: unsupported thumb joint")),
        };
        if deg[0] < bounds.0
            || deg[0] > bounds.1
            || deg[2] < bounds.2
            || deg[2] > bounds.3
            || deg[1].abs() > 35.0
        {
            return Some(format!(
                "{joint}: thumb local rotation {:?} exceeds anatomical range (x [{}..{}], z [{}..{}], y ±35°; not clamped)",
                deg, bounds.0, bounds.1, bounds.2, bounds.3
            ));
        }
        return None;
    }
    for digit in ["Index", "Middle", "Ring", "Pinky"] {
        if let Some(suffix) = rest.strip_prefix(digit) {
            let (xmin, xmax) = match suffix {
                "1" => (-10.0, 90.0),
                "2" => (0.0, 110.0),
                "3" => (0.0, 80.0),
                _ => return Some(format!("{joint}: unsupported finger joint")),
            };
            if deg[0] < xmin || deg[0] > xmax || deg[1].abs() > 25.0 || deg[2].abs() > 25.0 {
                return Some(format!(
                    "{joint}: finger local rotation {:?} exceeds anatomical range (x [{}..{}], y/z ±25°; not clamped)",
                    deg, xmin, xmax
                ));
            }
            return None;
        }
    }
    Some(format!("{joint}: not an editable joint of {hand_name}"))
}

impl GripManualPose {
    pub fn validate_contract(
        &self,
        contract: &EquipmentContract,
        rig_joint_names: Option<&BTreeSet<String>>,
    ) -> Result<(), String> {
        if self.version != GRIP_AUTHORING_VERSION {
            return Err(format!(
                "unsupported grip_manual_pose version {}",
                self.version
            ));
        }
        let Some(hand) = contract_hand_name(contract) else {
            if self.joint_rotations_deg.is_empty() {
                return Ok(());
            }
            return Err("manual grip overrides require an articulated hand contract".into());
        };
        for (joint, deg) in &self.joint_rotations_deg {
            if !is_editable_hand_joint(&hand, joint) {
                return Err(format!(
                    "manual grip joint '{joint}' is not an editable joint of contract hand '{hand}'"
                ));
            }
            if deg.iter().any(|v| !v.is_finite() || v.abs() > 180.0) {
                return Err(format!(
                    "manual grip joint '{joint}' angles must be finite and within ±180°"
                ));
            }
            if let Some(names) = rig_joint_names {
                if !names.contains(joint) {
                    return Err(format!(
                        "manual grip joint '{joint}' is missing from the LAS rig skeleton"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.joint_rotations_deg.is_empty()
    }
}

/// Explicit layer semantics for worn items. A garment/armor/equipment anchor
/// requires a named visible parent part; the legacy body-socket modes remain
/// available only as an explicitly labelled fallback test.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WearLayer {
    pub kind: String,
    #[serde(default)]
    pub layer_order: i32,
    #[serde(default)]
    pub fallback_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollisionProxy {
    pub kind: String,
    pub center_m: [f64; 3],
    pub half_extents_m: [f64; 3],
    #[serde(default)]
    pub radius_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EquipmentContract {
    pub contract_version: u32,
    pub semantic: String,
    pub attachment_types: Vec<String>,
    pub default_attachment_type: String,
    pub primary_socket: String,
    #[serde(default)]
    pub modes: BTreeMap<String, AttachmentFrame>,
    pub grip_anchor_m: [f64; 3],
    pub grip_axes: [[f64; 3]; 3],
    pub handle_length_m: f64,
    pub handle_radius_m: f64,
    pub hand_compatibility: Vec<String>,
    #[serde(default)]
    pub two_handed: bool,
    #[serde(default)]
    pub secondary_hand_anchor: Option<[f64; 3]>,
    #[serde(default)]
    pub finger_pose: Option<FingerPose>,
    #[serde(default)]
    pub fit_restrictions: Vec<String>,
    #[serde(default)]
    pub collision_proxy: Option<CollisionProxy>,
    #[serde(default)]
    pub intended_contact: bool,
    #[serde(default)]
    pub incompatible_parts: Vec<String>,
    #[serde(default)]
    pub articulated: bool,
    #[serde(default)]
    pub grip_profile: Option<GripProfile>,
    #[serde(default)]
    pub wear_layer: Option<WearLayer>,
    #[serde(default)]
    pub parent_slots: Vec<String>,
}

impl EquipmentContract {
    pub fn validate(&self) -> Result<(), String> {
        if self.contract_version != EQUIPMENT_CONTRACT_VERSION {
            return Err(format!(
                "unsupported equipment contract version {}",
                self.contract_version
            ));
        }
        if !self
            .attachment_types
            .contains(&self.default_attachment_type)
        {
            return Err("default_attachment_type is not listed in attachment_types".into());
        }
        if self.grip_anchor_m.iter().any(|v| !v.is_finite())
            || !self.handle_length_m.is_finite()
            || self.handle_length_m <= 0.0
            || !self.handle_radius_m.is_finite()
            || self.handle_radius_m <= 0.0
        {
            return Err("invalid equipment grip dimensions".into());
        }
        if let Some(p) = &self.grip_profile {
            if p.version != ANATOMICAL_GRIP_VERSION || p.solver != ANATOMICAL_GRIP_SOLVER {
                return Err(format!(
                    "unsupported grip profile version/solver '{}'",
                    p.solver
                ));
            }
            if !p.finger_pad_m.is_finite()
                || !(0.001..=0.03).contains(&p.finger_pad_m)
                || !p.thumb_pad_m.is_finite()
                || !(0.001..=0.03).contains(&p.thumb_pad_m)
                || !p.palm_contact_indent_m.is_finite()
                || !(0.0..=0.02).contains(&p.palm_contact_indent_m)
            {
                return Err("invalid grip profile pad/clearance values".into());
            }
        }
        if let Some(p) = &self.finger_pose {
            for (j, r) in &p.joint_rotations_deg {
                if !j.starts_with("mixamorig:")
                    || r.iter().any(|v| !v.is_finite() || v.abs() > 120.0)
                {
                    return Err(format!("invalid finger pose joint {j}"));
                }
            }
            if !(0.0..=1.0).contains(&p.default_closure) {
                return Err("finger default_closure outside [0,1]".into());
            }
        }
        for mode in ["garment_anchor", "armor_anchor", "equipment_anchor"] {
            if self.attachment_types.iter().any(|m| m == mode) && self.parent_slots.is_empty() {
                return Err(format!(
                    "attachment mode '{mode}' requires declared parent_slots"
                ));
            }
        }
        Ok(())
    }
}

pub fn validate_library_contracts(lib: &PartLibrary) -> Result<(), String> {
    for part in &lib.parts {
        if let Some(c) = part.attachment.as_ref().and_then(|a| a.equipment.as_ref()) {
            c.validate().map_err(|e| format!("{}: {e}", part.part_id))?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct GripFingerReport {
    pub finger: String,
    pub angles_deg: [f64; 3],
    pub joint_distances_m: Vec<f64>,
    pub contact_joints: usize,
    pub penetrating_joints: usize,
    pub reachable: bool,
    pub cumulative_flexion_deg: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct GripThumbReport {
    pub angles_deg: [f64; 5], // x1, z1, x2, z2, x3 opposition/flexion
    pub joint_distances_m: Vec<f64>,
    pub contact_joints: usize,
    pub penetrating_joints: usize,
    pub reachable: bool,
    pub opposition: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct HandJointReport {
    pub name: String,
    pub digit: String,
    pub joint: u8,
    pub rotation_xyzw: [f64; 4],
    pub owner: String,
    pub clip_claimed: bool,
    pub manual_deg: Option<[f64; 3]>,
    pub procedural_deg: Option<[f64; 3]>,
    pub constraint_warning: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EquipmentAuthoringReport {
    pub part_id: String,
    pub revision: u32,
    pub semantic: String,
    pub contract_version: u32,
    pub attachment_mode: String,
    pub allowed_modes: Vec<String>,
    pub grip_mode: String,
    pub solver: String,
    pub finger_closure: f32,
    pub hand: Option<String>,
    pub support_joint: String,
    pub support_joint_index: Option<usize>,
    pub anchor_joint: String,
    pub anchor_local_translation: [f64; 3],
    pub anchor_local_rotation_xyzw: [f64; 4],
    pub anchor_kind: String,
    pub support_offset: crate::attachments::ModeOffset,
    pub adjustment_offset_m: [f64; 3],
    pub adjustment_rotation_deg: [f64; 3],
    pub adjustment_scale: f64,
    pub grip_anchor_m: [f64; 3],
    pub grip_axes: [[f64; 3]; 3],
    pub handle_length_m: f64,
    pub handle_radius_m: f64,
    pub item_local_matrix_cols: Option<[f64; 16]>,
    pub transform_local_matrix_cols: Option<[f64; 16]>,
    pub item_world_matrix_cols: Option<[f64; 16]>,
    pub handle_center_world_m: Option<[f64; 3]>,
    pub handle_axis_world: Option<[f64; 3]>,
    pub handle_axes_world: Option<[[f64; 3]; 3]>,
    pub support_world_m: Option<[f64; 3]>,
    pub support_axes_world: Option<[[f64; 3]; 3]>,
    pub hand_world_m: Option<[f64; 3]>,
    pub hand_axes_world: Option<[[f64; 3]; 3]>,
    pub handle_to_support_segment_m: Option<f64>,
    pub hand_to_handle_m: Option<f64>,
    pub support_axis_angle_deg: Option<f64>,
    pub manual_joints: Vec<String>,
    pub procedural_joints: Vec<String>,
    pub manual_constraints: Vec<String>,
    pub reachable: bool,
    pub hand_joints: Vec<HandJointReport>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GripPoseReport {
    pub applied: bool,
    pub part_id: Option<String>,
    pub hand: Option<String>,
    pub closure: f32,
    pub joints: Vec<String>,
    pub note: String,
    #[serde(default)]
    pub solver: String,
    #[serde(default)]
    pub joint_rotations_xyzw: BTreeMap<String, [f64; 4]>,
    #[serde(default)]
    pub handle_center_hand_m: Option<[f64; 3]>,
    #[serde(default)]
    pub handle_axis_hand: Option<[f64; 3]>,
    #[serde(default)]
    pub handle_radius_m: Option<f64>,
    #[serde(default)]
    pub handle_length_m: Option<f64>,
    #[serde(default)]
    pub fingers: Vec<GripFingerReport>,
    #[serde(default)]
    pub thumb: Option<GripThumbReport>,
    #[serde(default)]
    pub thumb_opposition: f64,
    #[serde(default)]
    pub guard_pommel_clearance_m: Option<[f64; 2]>,
    #[serde(default)]
    pub reachable: bool,
    #[serde(default)]
    pub unresolved: Vec<String>,
    #[serde(default)]
    pub grip_mode: String,
    #[serde(default)]
    pub manual_joints: Vec<String>,
    #[serde(default)]
    pub procedural_joints: Vec<String>,
    #[serde(default)]
    pub manual_constraints: Vec<String>,
    #[serde(default)]
    pub support_offset_m: [f64; 3],
    #[serde(default)]
    pub support_rotation_deg: [f64; 3],
    #[serde(default)]
    pub hand_joints: Vec<HandJointReport>,
}

fn q_from_deg(r: [f64; 3]) -> DQuat {
    DQuat::from_euler(
        EulerRot::XYZ,
        r[0].to_radians(),
        r[1].to_radians(),
        r[2].to_radians(),
    )
}

fn rot_x_deg(deg: f64) -> DQuat {
    DQuat::from_rotation_x(deg.to_radians())
}
fn rot_z_deg(deg: f64) -> DQuat {
    DQuat::from_rotation_z(deg.to_radians())
}
fn mat_from_q(q: DQuat) -> DMat4 {
    DMat4::from_quat(q)
}

fn joint_local_relative(rig: &FittedRig, parent: usize, child: usize) -> DMat4 {
    rig.joints[parent].bind_world.inverse() * rig.joints[child].bind_world
}

/// Distance from a point to a finite handle cylinder centreline segment.
fn handle_distance(p: DVec3, center: DVec3, axis: DVec3, half_len: f64) -> (f64, f64) {
    let along = (p - center).dot(axis);
    let clamped = along.clamp(-half_len, half_len);
    let q = center + axis * clamped;
    (p.distance(q), along)
}

fn finger_points(rel: &[DMat4; 4], angles: [f64; 3]) -> [DVec3; 4] {
    let w1 = rel[0] * mat_from_q(rot_x_deg(angles[0]));
    let w2 = w1 * rel[1] * mat_from_q(rot_x_deg(angles[1]));
    let w3 = w2 * rel[2] * mat_from_q(rot_x_deg(angles[2]));
    let w4 = w3 * rel[3];
    [
        w1.w_axis.truncate(),
        w2.w_axis.truncate(),
        w3.w_axis.truncate(),
        w4.w_axis.truncate(),
    ]
}

fn finger_cost(
    rel: &[DMat4; 4],
    angles: [f64; 3],
    center: DVec3,
    axis: DVec3,
    half_len: f64,
    radius: f64,
    pad: f64,
) -> f64 {
    let pts = finger_points(rel, angles);
    let target = radius + pad;
    let pen = radius + (pad * 0.25).min(0.003);
    let weights = [0.10, 1.0, 1.5];
    let mut total = 0.0;
    for si in 0..3 {
        let a = pts[si];
        let b = pts[si + 1];
        for t in [0.25, 0.5, 0.75, 1.0] {
            let p = a.lerp(b, t);
            let (d, _) = handle_distance(p, center, axis, half_len);
            if d < pen {
                total += 4000.0 * (pen - d).powi(2);
            }
            total += weights[si] * 80.0 * (d - target).powi(2);
        }
    }
    total + 0.000004 * (angles[0].powi(2) + angles[1].powi(2) + angles[2].powi(2))
}

fn solve_finger(
    rel: &[DMat4; 4],
    center: DVec3,
    axis: DVec3,
    half_len: f64,
    radius: f64,
    pad: f64,
) -> ([f64; 3], [DVec3; 4]) {
    let limits = [(-10.0_f64, 90.0_f64), (0.0, 110.0), (0.0, 80.0)];
    let mut best = (f64::INFINITY, [0.0; 3]);
    let mut a1 = -10.0;
    while a1 <= 90.0001 {
        let mut a2 = 0.0;
        while a2 <= 110.0001 {
            let mut a3 = 0.0;
            while a3 <= 80.0001 {
                let ang = [a1, a2, a3];
                let c = finger_cost(rel, ang, center, axis, half_len, radius, pad);
                if c < best.0 {
                    best = (c, ang);
                }
                a3 += 20.0;
            }
            a2 += 20.0;
        }
        a1 += 20.0;
    }
    let mut ang = best.1;
    for _ in 0..80 {
        let mut improved = false;
        for j in 0..3 {
            for delta in [8.0, 4.0, 2.0, 1.0, -1.0, -2.0, -4.0, -8.0] {
                let mut cand = ang;
                cand[j] = (cand[j] + delta).clamp(limits[j].0, limits[j].1);
                let c = finger_cost(rel, cand, center, axis, half_len, radius, pad);
                if c < best.0 - 1e-12 {
                    best = (c, cand);
                    ang = cand;
                    improved = true;
                    break;
                }
            }
        }
        if !improved {
            break;
        }
    }
    (ang, finger_points(rel, ang))
}

fn thumb_points(rel: &[DMat4; 4], angles: [f64; 5]) -> [DVec3; 4] {
    let q1 = rot_z_deg(angles[1]) * rot_x_deg(angles[0]);
    let q2 = rot_z_deg(angles[3]) * rot_x_deg(angles[2]);
    let q3 = rot_x_deg(angles[4]);
    let w1 = rel[0] * mat_from_q(q1);
    let w2 = w1 * rel[1] * mat_from_q(q2);
    let w3 = w2 * rel[2] * mat_from_q(q3);
    let w4 = w3 * rel[3];
    [
        w1.w_axis.truncate(),
        w2.w_axis.truncate(),
        w3.w_axis.truncate(),
        w4.w_axis.truncate(),
    ]
}

fn thumb_cost(
    rel: &[DMat4; 4],
    angles: [f64; 5],
    center: DVec3,
    axis: DVec3,
    half_len: f64,
    radius: f64,
    pad: f64,
) -> f64 {
    let pts = thumb_points(rel, angles);
    let target = radius + pad;
    let pen = radius + 0.004;
    let weights = [0.15, 1.0, 1.4];
    let mut total = 0.0;
    for si in 0..3 {
        let a = pts[si];
        let b = pts[si + 1];
        for t in [0.3, 0.6, 1.0] {
            let p = a.lerp(b, t);
            let (d, _along) = handle_distance(p, center, axis, half_len);
            if d < pen {
                total += 4000.0 * (pen - d).powi(2);
            }
            total += weights[si] * 100.0 * (d - target).powi(2);
        }
    }
    let aa = angles;
    total +=
        0.000008 * (aa[0].powi(2) + aa[1].powi(2) + aa[2].powi(2) + aa[3].powi(2) + aa[4].powi(2));
    for p in pts.iter().skip(1) {
        let (d, along) = handle_distance(*p, center, axis, half_len);
        let over = (along.abs() - half_len).max(0.0);
        total += 0.5 * over.powi(2) + 0.05 * (d * 0.0);
    }
    total
}

fn solve_thumb(
    rel: &[DMat4; 4],
    center: DVec3,
    axis: DVec3,
    half_len: f64,
    radius: f64,
    pad: f64,
) -> ([f64; 5], [DVec3; 4]) {
    let limits = [
        (-70.0_f64, 95.0_f64),
        (-60.0, 70.0),
        (-60.0, 95.0),
        (-50.0, 50.0),
        (-30.0, 70.0),
    ];
    let mut best = (f64::INFINITY, [0.0; 5]);
    let mut x1 = -30.0;
    while x1 <= 70.0001 {
        let mut z1 = -45.0;
        while z1 <= 45.0001 {
            let mut x2 = -30.0;
            while x2 <= 70.0001 {
                let mut z2 = -30.0;
                while z2 <= 30.0001 {
                    let mut x3 = -15.0;
                    while x3 <= 45.0001 {
                        let ang = [x1, z1, x2, z2, x3];
                        let c = thumb_cost(rel, ang, center, axis, half_len, radius, pad);
                        if c < best.0 {
                            best = (c, ang);
                        }
                        x3 += 30.0;
                    }
                    z2 += 30.0;
                }
                x2 += 25.0;
            }
            z1 += 30.0;
        }
        x1 += 25.0;
    }
    let mut ang = best.1;
    for _ in 0..120 {
        let mut improved = false;
        for j in 0..5 {
            for delta in [8.0, 4.0, 2.0, 1.0, -1.0, -2.0, -4.0, -8.0] {
                let mut cand = ang;
                cand[j] = (cand[j] + delta).clamp(limits[j].0, limits[j].1);
                let c = thumb_cost(rel, cand, center, axis, half_len, radius, pad);
                if c < best.0 - 1e-12 {
                    best = (c, cand);
                    ang = cand;
                    improved = true;
                    break;
                }
            }
        }
        if !improved {
            break;
        }
    }
    (ang, thumb_points(rel, ang))
}

#[derive(Clone)]
struct CachedAnatomicalGrip {
    key: u64,
    joint_rotations_xyzw: BTreeMap<String, [f64; 4]>,
    joint_names: Vec<String>,
    fingers: Vec<GripFingerReport>,
    thumb: Option<GripThumbReport>,
    guard_pommel: [f64; 2],
    reachable: bool,
    unresolved: Vec<String>,
}

fn hash_bytes(key: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *key ^= b as u64;
        *key = key.wrapping_mul(0x100000001b3);
    }
}
fn hash_f64(key: &mut u64, v: f64) {
    hash_bytes(key, &v.to_bits().to_le_bytes());
}
fn hash_matrix(key: &mut u64, m: DMat4) {
    for v in m.to_cols_array() {
        hash_f64(key, v);
    }
}

fn anatomical_grip_cached(
    rig: &FittedRig,
    attachment: &crate::attachments::Attachment,
    base: &[f32],
    contract: &EquipmentContract,
    instance: &crate::parts::PartInstance,
    profile: &GripProfile,
) -> Result<CachedAnatomicalGrip, String> {
    let hand_name = contract
        .finger_pose
        .as_ref()
        .map(|f| f.hand.clone())
        .filter(|h| !h.is_empty())
        .or_else(|| contract.hand_compatibility.first().cloned())
        .unwrap_or_else(|| rig.joints[attachment.parent_index].name.clone());
    let hand_idx = rig
        .joints
        .iter()
        .position(|j| j.name == hand_name)
        .ok_or_else(|| format!("missing grip hand joint '{hand_name}'"))?;
    let mode = instance
        .attachment_mode
        .clone()
        .unwrap_or_else(|| contract.default_attachment_type.clone());
    // Compose the exact same item frame used for fitted geometry: contract
    // mode anchor -> per-mode support offset -> default -> item adjustment.
    // The handle frame is then derived once from the contract anchor/axes.
    let frame = attachment
        .item_frame_with(
            rig,
            Some(base),
            crate::attachments::ItemPlacement {
                mode: Some(&mode),
                adjustment: instance.adjustment,
                pivot_m: instance.pivot_m,
                seat_offset_m: instance.grip_parameters.handle_seat_offset_m,
                params: Some(&instance.attachment_params),
            },
        )
        .ok_or_else(|| format!("missing attachment frame for {mode}"))?;
    let hand_inv = rig.joints[hand_idx].bind_world.inverse();
    let frame_hand = hand_inv * frame;
    let center = frame_hand.transform_point3(DVec3::from_array(contract.grip_anchor_m));
    let axis = frame_hand
        .transform_vector3(DVec3::from_array(contract.grip_axes[1]))
        .normalize_or_zero();
    if axis.length_squared() < 0.5 {
        return Err("degenerate equipment handle axis".into());
    }
    let radius = contract.handle_radius_m;
    let half_len = contract.handle_length_m * 0.5;
    let closure = instance.finger_closure.clamp(0.0, 1.0) as f64;
    let thumb_opp = instance.grip_parameters.thumb_opposition.clamp(0.0, 1.0);
    // Cache key: fitted hand/finger bind matrices, handle frame, contract dims,
    // recipe grip parameters. Pose/animation does not affect solved angles.
    let mut key: u64 = 0xcbf29ce484222325;
    hash_matrix(&mut key, rig.joints[hand_idx].bind_world);
    for name in ["Index", "Middle", "Ring", "Pinky", "Thumb"] {
        for i in 1..=4 {
            let jname = format!("{hand_name}{name}{i}");
            if let Some(j) = rig.joints.iter().find(|j| j.name == jname) {
                hash_matrix(&mut key, j.bind_world);
            }
        }
    }
    hash_matrix(&mut key, frame_hand);
    hash_f64(&mut key, radius);
    hash_f64(&mut key, half_len);
    hash_f64(&mut key, closure);
    hash_f64(&mut key, thumb_opp);
    hash_f64(&mut key, profile.finger_pad_m);
    hash_f64(&mut key, profile.thumb_pad_m);
    hash_f64(&mut key, instance.grip_parameters.handle_seat_offset_m[0]);
    hash_f64(&mut key, instance.grip_parameters.handle_seat_offset_m[1]);
    hash_f64(&mut key, instance.grip_parameters.handle_seat_offset_m[2]);
    if let Some(profile) = &contract.grip_profile {
        hash_bytes(&mut key, profile.solver.as_bytes());
    }
    // Include a cheap hash of the canonical base near the hand so morph changes
    // update the palm seat and cache entry together.
    for (i, chunk) in base.chunks_exact(3).enumerate() {
        if i < 13380 {
            let p = DVec3::new(chunk[0] as f64, chunk[1] as f64, chunk[2] as f64);
            if p.distance(rig.joints[hand_idx].bind_head) < 0.21 {
                for &v in chunk {
                    hash_bytes(&mut key, &v.to_le_bytes());
                }
            }
        }
    }
    static GRIP_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<CachedAnatomicalGrip>>> =
        std::sync::OnceLock::new();
    let cache = GRIP_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Some(hit) = cache
        .lock()
        .map_err(|_| "grip cache poisoned".to_string())?
        .as_ref()
        .filter(|c| c.key == key)
    {
        return Ok(hit.clone());
    }
    let mut quats = BTreeMap::<String, [f64; 4]>::new();
    let mut joint_names = Vec::new();
    let mut fingers = Vec::new();
    let mut unresolved = Vec::new();
    let mut reachable = closure > 1e-6;
    let mut min_along = f64::INFINITY;
    let mut max_along = f64::NEG_INFINITY;
    for finger in ["Index", "Middle", "Ring", "Pinky"] {
        let mut indices = [0usize; 4];
        let mut ok = true;
        for i in 1..=4usize {
            let name = format!("{hand_name}{finger}{i}");
            match rig.joints.iter().position(|j| j.name == name) {
                Some(idx) => indices[i - 1] = idx,
                None => {
                    ok = false;
                    unresolved.push(format!("missing joint {name}"));
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let rel = [
            joint_local_relative(rig, hand_idx, indices[0]),
            joint_local_relative(rig, indices[0], indices[1]),
            joint_local_relative(rig, indices[1], indices[2]),
            joint_local_relative(rig, indices[2], indices[3]),
        ];
        let (full_angles, _) =
            solve_finger(&rel, center, axis, half_len, radius, profile.finger_pad_m);
        let angles = [
            full_angles[0] * closure,
            full_angles[1] * closure,
            full_angles[2] * closure,
        ];
        let pts = finger_points(&rel, angles);
        let target = radius + profile.finger_pad_m;
        let mut distances = Vec::new();
        let mut contact = 0usize;
        let mut penetrating = 0usize;
        for p in pts.iter().skip(1) {
            let (d, along) = handle_distance(*p, center, axis, half_len);
            distances.push(d);
            if d <= target + 0.004 {
                contact += 1;
            }
            if d < radius {
                penetrating += 1;
            }
            min_along = min_along.min(along);
            max_along = max_along.max(along);
        }
        let finger_reachable = closure < 0.999 || distances.iter().any(|d| *d <= target + 0.02);
        if !finger_reachable {
            reachable = false;
            unresolved.push(format!(
                "{finger} cannot reach handle at closure {closure:.2}"
            ));
        }
        if closure > 1e-6 {
            for (i, angle) in angles.iter().enumerate() {
                let name = format!("{hand_name}{finger}{}", i + 1);
                let q = rot_x_deg(*angle);
                quats.insert(name.clone(), [q.x, q.y, q.z, q.w]);
                joint_names.push(name);
            }
        }
        fingers.push(GripFingerReport {
            finger: finger.into(),
            angles_deg: angles,
            joint_distances_m: distances,
            contact_joints: contact,
            penetrating_joints: penetrating,
            reachable: finger_reachable,
            cumulative_flexion_deg: angles.iter().sum(),
        });
    }
    // Thumb opposition/flexion around the same handle.
    let mut thumb_report = None;
    {
        let mut indices = [0usize; 4];
        let mut ok = true;
        for i in 1..=4usize {
            let name = format!("{hand_name}Thumb{i}");
            match rig.joints.iter().position(|j| j.name == name) {
                Some(idx) => indices[i - 1] = idx,
                None => {
                    ok = false;
                    unresolved.push(format!("missing joint {name}"));
                    break;
                }
            }
        }
        if ok {
            let rel = [
                joint_local_relative(rig, hand_idx, indices[0]),
                joint_local_relative(rig, indices[0], indices[1]),
                joint_local_relative(rig, indices[1], indices[2]),
                joint_local_relative(rig, indices[2], indices[3]),
            ];
            let (full_angles, _) =
                solve_thumb(&rel, center, axis, half_len, radius, profile.thumb_pad_m);
            let scale = closure * thumb_opp;
            let angles = full_angles.map(|v| v * scale);
            let pts = thumb_points(&rel, angles);
            let target = radius + profile.thumb_pad_m;
            let mut distances = Vec::new();
            let mut contact = 0usize;
            let mut penetrating = 0usize;
            for p in pts.iter().skip(1) {
                let (d, along) = handle_distance(*p, center, axis, half_len);
                distances.push(d);
                if d <= target + 0.006 {
                    contact += 1;
                }
                if d < radius {
                    penetrating += 1;
                }
                min_along = min_along.min(along);
                max_along = max_along.max(along);
            }
            let thumb_reachable = closure < 0.999
                || thumb_opp < 0.999
                || distances.iter().any(|d| *d <= target + 0.02);
            if !thumb_reachable {
                reachable = false;
                unresolved.push(format!(
                    "thumb cannot oppose handle at opposition {thumb_opp:.2}"
                ));
            }
            if closure > 1e-6 && thumb_opp > 1e-6 {
                let q1 = rot_z_deg(angles[1]) * rot_x_deg(angles[0]);
                let q2 = rot_z_deg(angles[3]) * rot_x_deg(angles[2]);
                let q3 = rot_x_deg(angles[4]);
                for (n, q) in [("Thumb1", q1), ("Thumb2", q2), ("Thumb3", q3)] {
                    let name = format!("{hand_name}{n}");
                    quats.insert(name.clone(), [q.x, q.y, q.z, q.w]);
                    joint_names.push(name);
                }
            }
            thumb_report = Some(GripThumbReport {
                angles_deg: angles,
                joint_distances_m: distances,
                contact_joints: contact,
                penetrating_joints: penetrating,
                reachable: thumb_reachable,
                opposition: thumb_opp,
            });
        }
    }
    let guard_pommel = if min_along.is_finite() {
        [
            (min_along + half_len).max(0.0),
            (half_len - max_along).max(0.0),
        ]
    } else {
        [half_len, half_len]
    };
    let cached = CachedAnatomicalGrip {
        key,
        joint_rotations_xyzw: quats,
        joint_names,
        fingers,
        thumb: thumb_report,
        guard_pommel,
        reachable,
        unresolved,
    };
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(cached.clone());
    }
    Ok(cached)
}

fn quat_to_xyzw(q: DQuat) -> [f64; 4] {
    [q.x, q.y, q.z, q.w]
}

fn quat_from_xyzw(q: [f64; 4]) -> DQuat {
    DQuat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}

fn quat_to_euler_deg(q: DQuat) -> [f64; 3] {
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

struct HandJointPoseContext<'a> {
    original_keys: &'a BTreeSet<String>,
    manual_map: &'a BTreeMap<String, [f64; 4]>,
    procedural_map: &'a BTreeMap<String, [f64; 4]>,
    procedural_applied: bool,
    procedural_is_anatomical: bool,
}

fn hand_joint_reports_for_item(
    contract: &EquipmentContract,
    inst: &crate::parts::PartInstance,
    rig_state: &RigState,
    ctx: HandJointPoseContext<'_>,
) -> Result<(Vec<HandJointReport>, Vec<String>), String> {
    let Some(hand) = contract_hand_name(contract) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut out = Vec::new();
    let mut constraints = Vec::new();
    for (name, digit, joint) in editable_hand_joints(&hand) {
        let manual_deg = inst
            .grip_manual_pose
            .joint_rotations_deg
            .get(&name)
            .copied();
        let manual_q = ctx.manual_map.get(&name).copied();
        let procedural_q = if ctx.procedural_applied {
            ctx.procedural_map.get(&name).copied()
        } else {
            None
        };
        let owner = if manual_q.is_some() {
            "manual_override"
        } else if procedural_q.is_some() {
            "procedural_grip"
        } else if ctx.original_keys.contains(&name) {
            "animation_pose"
        } else {
            "rest"
        };
        let warning = manual_deg.and_then(|d| manual_joint_limit_warning(&hand, &name, d));
        if let Some(w) = &warning {
            constraints.push(w.clone());
        }
        let effective = if let Some(q) = manual_q.or(procedural_q) {
            if manual_q.is_some() || ctx.procedural_is_anatomical {
                q
            } else {
                // Legacy fixed-pose contracts stack curls on the current pose.
                let base = rig_state
                    .pose
                    .get(&name)
                    .map(|e| quat_from_xyzw(e.rotation))
                    .unwrap_or(DQuat::IDENTITY);
                let add = quat_from_xyzw(q);
                // rig_state already has the legacy curl applied; undo one
                // multiply to recover the base pose for the report.
                let inv = add.inverse();
                let base_q = (base * inv).normalize();
                quat_to_xyzw((base_q * add).normalize())
            }
        } else {
            rig_state
                .pose
                .get(&name)
                .map(|e| e.rotation)
                .unwrap_or([0., 0., 0., 1.])
        };
        let procedural_deg = procedural_q.map(|q| quat_to_euler_deg(quat_from_xyzw(q)));
        out.push(HandJointReport {
            name: name.clone(),
            digit,
            joint,
            rotation_xyzw: effective,
            owner: owner.into(),
            clip_claimed: ctx.original_keys.contains(&name),
            manual_deg,
            procedural_deg,
            constraint_warning: warning,
        });
    }
    Ok((out, constraints))
}

fn pose_entry_mut<'a>(rig_state: &'a mut RigState, name: &str) -> &'a mut crate::rig::RigPoseEntry {
    rig_state
        .pose
        .entry(name.to_string())
        .or_insert_with(|| crate::rig::RigPoseEntry {
            rotation: [0., 0., 0., 1.],
            translation: [0.; 3],
        })
}

fn empty_grip_report() -> GripPoseReport {
    GripPoseReport {
        applied: false,
        part_id: None,
        hand: None,
        closure: 0.0,
        joints: vec![],
        note: "no visible equipment with a finger pose contract".into(),
        solver: "none".into(),
        joint_rotations_xyzw: BTreeMap::new(),
        handle_center_hand_m: None,
        handle_axis_hand: None,
        handle_radius_m: None,
        handle_length_m: None,
        fingers: Vec::new(),
        thumb: None,
        thumb_opposition: 1.0,
        guard_pommel_clearance_m: None,
        reachable: true,
        unresolved: Vec::new(),
        grip_mode: "procedural".into(),
        manual_joints: Vec::new(),
        procedural_joints: Vec::new(),
        manual_constraints: Vec::new(),
        support_offset_m: [0.; 3],
        support_rotation_deg: [0.; 3],
        hand_joints: Vec::new(),
    }
}

/// Apply all visible equipment grips/manual hand overrides to the sampled rig
/// state before FK, and return both the primary grip report and per-item
/// authoring reports. Manual overrides always replace procedural/animation
/// values for the joints they explicitly claim.
pub fn apply_grip_pose_with_authoring(
    pack: &AssetPack,
    state: &CharacterState,
    rig_state: &mut RigState,
    fitted: Option<&FittedRig>,
    base_positions: Option<&[f32]>,
) -> Result<(GripPoseReport, Vec<EquipmentAuthoringReport>), String> {
    let original_keys: BTreeSet<String> = rig_state.pose.keys().cloned().collect();
    let rig_joint_names: Option<BTreeSet<String>> = fitted.map(|f| {
        f.joints
            .iter()
            .map(|j| j.name.clone())
            .collect::<BTreeSet<_>>()
    });
    let mut report = empty_grip_report();
    let mut report_set = false;
    let mut manual_claims: BTreeMap<String, String> = BTreeMap::new();
    let mut authoring_reports = Vec::<EquipmentAuthoringReport>::new();
    for asset in &pack.parts.parts {
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| e.to_string())?;
        if !inst.visible {
            continue;
        }
        let Some(attachment) = asset.attachment.as_ref() else {
            continue;
        };
        let Some(contract) = attachment.equipment.as_ref() else {
            continue;
        };
        let mode = inst
            .attachment_mode
            .clone()
            .unwrap_or_else(|| contract.default_attachment_type.clone());
        if !contract.attachment_types.iter().any(|m| m == &mode) {
            return Err(format!(
                "part '{}' attachment_mode '{mode}' is unsupported",
                asset.part_id
            ));
        }
        let manual_pose = &inst.grip_manual_pose;
        if inst.grip_mode == GripMode::Manual && !manual_pose.is_empty() {
            manual_pose
                .validate_contract(contract, rig_joint_names.as_ref())
                .map_err(|e| format!("part '{}': {e}", asset.part_id))?;
        }
        let hand_name = contract_hand_name(contract);
        let hand_idx = hand_name
            .as_deref()
            .and_then(|h| fitted.and_then(|f| f.joints.iter().position(|j| j.name == h)));
        let support_offset = inst
            .attachment_params
            .mode_offsets
            .get(&mode)
            .copied()
            .unwrap_or_default();
        let (anchor_kind, anchor_joint, anchor_t, anchor_r) =
            if let Some(frame) = contract.modes.get(&mode) {
                (
                    "contract_mode_frame".to_string(),
                    frame.joint.clone(),
                    frame.local_translation,
                    frame.local_rotation_xyzw,
                )
            } else {
                let anchor_joint = hand_name
                    .clone()
                    .or_else(|| fitted.map(|f| f.joints[attachment.parent_index].name.clone()))
                    .unwrap_or_else(|| contract.primary_socket.clone());
                let socket = pack
                    .rig
                    .spec
                    .sockets
                    .iter()
                    .find(|s| s.name == contract.primary_socket);
                (
                    "named_socket_palm_mount".to_string(),
                    anchor_joint,
                    socket.map(|s| s.local_translation).unwrap_or([0.; 3]),
                    socket
                        .map(|s| s.local_rotation_xyzw)
                        .unwrap_or([0., 0., 0., 1.]),
                )
            };
        let mut procedural_map = BTreeMap::<String, [f64; 4]>::new();
        let mut procedural_names = Vec::<String>::new();
        let mut manual_map = BTreeMap::<String, [f64; 4]>::new();
        let mut procedural_applied = false;
        let mut procedural_is_anatomical = false;
        let mut solved_anatomical: Option<CachedAnatomicalGrip> = None;
        let mut legacy_report = None;
        let mut procedural_unresolved = Vec::new();
        let mut procedural_reachable = true;
        let closure = contract
            .finger_pose
            .as_ref()
            .map(|fp| (inst.finger_closure * fp.default_closure).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let procedural_eligible = contract.finger_pose.is_some()
            && !(contract.semantic == "shield" && mode != "hand_gripped");
        let mut solver_name = "none".to_string();

        if procedural_eligible {
            if let (Some(profile), Some(fitted), Some(base), Some(fp)) = (
                contract.grip_profile.as_ref(),
                fitted,
                base_positions,
                contract.finger_pose.as_ref(),
            ) {
                solver_name = profile.solver.clone();
                if profile.solver != ANATOMICAL_GRIP_SOLVER {
                    return Err(format!("unsupported grip solver '{}'", profile.solver));
                }
                let solved =
                    anatomical_grip_cached(fitted, attachment, base, contract, &inst, profile)?;
                procedural_reachable = solved.reachable;
                procedural_unresolved = solved.unresolved.clone();
                procedural_map = solved.joint_rotations_xyzw.clone();
                procedural_names = solved.joint_names.clone();
                procedural_applied = closure > 1e-6;
                procedural_is_anatomical = true;
                if procedural_applied {
                    for (name, qv) in &procedural_map {
                        let q = quat_from_xyzw(*qv);
                        pose_entry_mut(rig_state, name).rotation = quat_to_xyzw(q);
                    }
                }
                solved_anatomical = Some(solved);
                let _ = fp;
            } else if let Some(fp) = contract.finger_pose.as_ref() {
                solver_name = "legacy_fixed_pose".into();
                procedural_applied = closure > 1e-6 && !fp.joint_rotations_deg.is_empty();
                if procedural_applied {
                    for (name, deg) in &fp.joint_rotations_deg {
                        let q = q_from_deg(deg.map(|v| v * closure as f64));
                        procedural_map.insert(name.clone(), quat_to_xyzw(q));
                        procedural_names.push(name.clone());
                        let entry = pose_entry_mut(rig_state, name);
                        let authored = quat_from_xyzw(entry.rotation);
                        entry.rotation = quat_to_xyzw((authored * q).normalize());
                    }
                }
                legacy_report = Some((closure, fp.hand.clone()));
            }
        }

        // Manual overrides are always applied after the procedural base and
        // replace the claimed joints explicitly (no hidden solver overwrite).
        let mut manual_constraints = Vec::new();
        if inst.grip_mode == GripMode::Manual && !manual_pose.is_empty() {
            for (name, deg) in &manual_pose.joint_rotations_deg {
                if let Some(other) = manual_claims.insert(name.clone(), asset.part_id.clone()) {
                    if other != asset.part_id {
                        return Err(format!(
                            "conflicting manual grip claim on joint '{name}' between '{other}' and '{}'",
                            asset.part_id
                        ));
                    }
                }
                if let Some(fitted) = fitted {
                    if !fitted.joints.iter().any(|j| j.name == *name) {
                        return Err(format!(
                            "manual grip joint '{name}' is missing from the fitted LAS rig"
                        ));
                    }
                }
                if let Some(hand) = &hand_name {
                    if !is_editable_hand_joint(hand, name) {
                        return Err(format!(
                            "manual grip joint '{name}' is not editable for hand '{hand}'"
                        ));
                    }
                    if let Some(w) = manual_joint_limit_warning(hand, name, *deg) {
                        manual_constraints.push(w);
                    }
                }
                let q = q_from_deg(*deg);
                manual_map.insert(name.clone(), quat_to_xyzw(q));
                pose_entry_mut(rig_state, name).rotation = quat_to_xyzw(q);
            }
        }
        let manual_applied = !manual_map.is_empty();
        let effective_map: BTreeMap<String, [f64; 4]> = {
            let mut m = procedural_map.clone();
            for (k, v) in &manual_map {
                m.insert(k.clone(), *v);
            }
            m
        };
        let effective_names: Vec<String> = effective_map.keys().cloned().collect();
        let item_applied = procedural_applied || manual_applied;

        let (hand_joints, more_constraints) = if contract.finger_pose.is_some() {
            hand_joint_reports_for_item(
                contract,
                &inst,
                rig_state,
                HandJointPoseContext {
                    original_keys: &original_keys,
                    manual_map: &manual_map,
                    procedural_map: &procedural_map,
                    procedural_applied,
                    procedural_is_anatomical,
                },
            )?
        } else {
            (Vec::new(), Vec::new())
        };
        for c in more_constraints {
            if !manual_constraints.contains(&c) {
                manual_constraints.push(c);
            }
        }

        let mut handle_center_hand = None;
        let mut handle_axis_hand = None;
        if let (Some(fitted), Some(base), Some(hand_idx)) = (fitted, base_positions, hand_idx) {
            if let Some(frame) = attachment.item_frame_with(
                fitted,
                Some(base),
                crate::attachments::ItemPlacement {
                    mode: Some(&mode),
                    adjustment: inst.adjustment,
                    pivot_m: inst.pivot_m,
                    seat_offset_m: inst.grip_parameters.handle_seat_offset_m,
                    params: Some(&inst.attachment_params),
                },
            ) {
                let hand_inv = fitted.joints[hand_idx].bind_world.inverse();
                let frame_hand = hand_inv * frame;
                let center = frame_hand.transform_point3(DVec3::from_array(contract.grip_anchor_m));
                let axis = frame_hand
                    .transform_vector3(DVec3::from_array(contract.grip_axes[1]))
                    .normalize_or_zero();
                handle_center_hand = Some(center.to_array());
                handle_axis_hand = Some(axis.to_array());
            }
        }

        // Build per-item authoring report (world fields populated after solve).
        let support_idx = fitted.map(|f| attachment.support_joint_index(f, Some(&mode)));
        let item_local_matrix_cols = if let (Some(f), Some(base)) = (fitted, base_positions) {
            attachment
                .item_frame_with(
                    f,
                    Some(base),
                    crate::attachments::ItemPlacement {
                        mode: Some(&mode),
                        adjustment: inst.adjustment,
                        pivot_m: inst.pivot_m,
                        seat_offset_m: inst.grip_parameters.handle_seat_offset_m,
                        params: Some(&inst.attachment_params),
                    },
                )
                .map(|frame| {
                    let sidx = attachment.support_joint_index(f, Some(&mode));
                    let bind_world = f.joints[sidx].bind_world;
                    (bind_world.inverse() * frame).to_cols_array()
                })
        } else {
            None
        };
        let transform_local_matrix_cols = if let (Some(f), Some(base)) = (fitted, base_positions) {
            attachment
                .item_frame_with(
                    f,
                    Some(base),
                    crate::attachments::ItemPlacement {
                        mode: Some(&mode),
                        adjustment: crate::attachments::Adjustment::default(),
                        pivot_m: inst.pivot_m,
                        seat_offset_m: inst.grip_parameters.handle_seat_offset_m,
                        params: Some(&inst.attachment_params),
                    },
                )
                .map(|frame| {
                    let sidx = attachment.support_joint_index(f, Some(&mode));
                    let bind_world = f.joints[sidx].bind_world;
                    (bind_world.inverse() * frame).to_cols_array()
                })
        } else {
            None
        };
        authoring_reports.push(EquipmentAuthoringReport {
            part_id: asset.part_id.clone(),
            revision: asset.revision,
            semantic: contract.semantic.clone(),
            contract_version: contract.contract_version,
            attachment_mode: mode.clone(),
            allowed_modes: contract.attachment_types.clone(),
            grip_mode: inst.grip_mode.as_str().into(),
            solver: solver_name.clone(),
            finger_closure: inst.finger_closure,
            hand: hand_name.clone(),
            support_joint: fitted
                .and_then(|f| support_idx.map(|i| f.joints[i].name.clone()))
                .unwrap_or_else(|| anchor_joint.clone()),
            support_joint_index: support_idx,
            anchor_joint: anchor_joint.clone(),
            anchor_local_translation: anchor_t,
            anchor_local_rotation_xyzw: anchor_r,
            anchor_kind: anchor_kind.clone(),
            support_offset,
            adjustment_offset_m: inst.adjustment.offset_m,
            adjustment_rotation_deg: inst.adjustment.rotation_deg,
            adjustment_scale: inst.adjustment.scale,
            grip_anchor_m: contract.grip_anchor_m,
            grip_axes: contract.grip_axes,
            handle_length_m: contract.handle_length_m,
            handle_radius_m: contract.handle_radius_m,
            item_local_matrix_cols,
            transform_local_matrix_cols,
            item_world_matrix_cols: None,
            handle_center_world_m: None,
            handle_axis_world: None,
            handle_axes_world: None,
            support_world_m: None,
            support_axes_world: None,
            hand_world_m: None,
            hand_axes_world: None,
            handle_to_support_segment_m: None,
            hand_to_handle_m: None,
            support_axis_angle_deg: None,
            manual_joints: manual_map.keys().cloned().collect(),
            procedural_joints: if procedural_applied {
                procedural_names.clone()
            } else {
                Vec::new()
            },
            manual_constraints: manual_constraints.clone(),
            reachable: procedural_reachable && manual_constraints.is_empty(),
            hand_joints,
        });

        let report_eligible = procedural_eligible || manual_applied;
        if !report_set && report_eligible && contract.finger_pose.is_some() {
            report_set = true;
            report.part_id = Some(asset.part_id.clone());
            report.hand = hand_name.clone();
            report.closure = closure;
            report.thumb_opposition = inst.grip_parameters.thumb_opposition;
            report.grip_mode = inst.grip_mode.as_str().into();
            report.solver = solver_name.clone();
            report.joint_rotations_xyzw = effective_map.clone();
            report.joints = effective_names.clone();
            report.manual_joints = manual_map.keys().cloned().collect();
            report.procedural_joints = if procedural_applied {
                procedural_names.clone()
            } else {
                Vec::new()
            };
            report.manual_constraints = manual_constraints.clone();
            report.manual_constraints.sort();
            report.unresolved = procedural_unresolved.clone();
            for c in &manual_constraints {
                report.unresolved.push(c.clone());
            }
            report.reachable = procedural_reachable && manual_constraints.is_empty();
            report.applied = item_applied;
            report.support_offset_m = support_offset.offset_m;
            report.support_rotation_deg = support_offset.rotation_deg;
            report.handle_radius_m = Some(contract.handle_radius_m);
            report.handle_length_m = Some(contract.handle_length_m);
            if let Some(solved) = &solved_anatomical {
                report.fingers = solved.fingers.clone();
                report.thumb = solved.thumb.clone();
                report.guard_pommel_clearance_m = Some(solved.guard_pommel);
            }
            report.handle_center_hand_m = handle_center_hand;
            report.handle_axis_hand = handle_axis_hand;
            if let Some((legacy_closure, legacy_hand)) = legacy_report.clone() {
                report.closure = legacy_closure;
                report.hand = Some(legacy_hand);
            }
            report.hand_joints = authoring_reports
                .last()
                .map(|r| r.hand_joints.clone())
                .unwrap_or_default();
            let mut notes = Vec::new();
            if procedural_applied {
                if let (Some(profile), Some(fitted), Some(base)) =
                    (contract.grip_profile.as_ref(), fitted, base_positions)
                {
                    let _ = (profile, fitted, base);
                    let closure_note = if closure < 0.999 {
                        "partial closure (intentionally open from solved grip)"
                    } else if procedural_reachable {
                        "all digits in reach"
                    } else {
                        "unreachable digits reported"
                    };
                    notes.push(format!(
                        "{} anatomical grip {}, closure {:.2}, thumb opposition {:.2}, handle Ø{:.1} mm × {:.0} mm; {}",
                        asset.part_id,
                        solver_name,
                        closure,
                        inst.grip_parameters.thumb_opposition,
                        contract.handle_radius_m * 2000.0,
                        contract.handle_length_m * 1000.0,
                        closure_note
                    ));
                } else if legacy_report.is_some() {
                    notes.push(format!(
                        "{} finger closure {:.2}, bound to {}",
                        asset.part_id,
                        closure,
                        hand_name.clone().unwrap_or_default()
                    ));
                }
            } else if closure <= 1e-6 && solver_name != "none" && manual_map.is_empty() {
                notes.push(format!(
                    "{0} anatomical grip disabled (closure 0)",
                    asset.part_id
                ));
            }
            if manual_applied {
                notes.push(format!(
                    "{} manual override: {} joint(s) win over procedural/animation claims{}",
                    asset.part_id,
                    manual_map.len(),
                    if manual_constraints.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "; {} constraint warning(s) (not clamped)",
                            manual_constraints.len()
                        )
                    }
                ));
            }
            if !notes.is_empty() {
                report.note = notes.join("; ");
            }
        }
    }
    Ok((report, authoring_reports))
}

/// Apply all visible equipment grips/manual hand overrides to the sampled rig state.
/// Called once before FK; callers must not re-apply this to the same state.
pub fn apply_grip_pose(
    pack: &AssetPack,
    state: &CharacterState,
    rig_state: &mut RigState,
    fitted: Option<&FittedRig>,
    base_positions: Option<&[f32]>,
) -> Result<GripPoseReport, String> {
    apply_grip_pose_with_authoring(pack, state, rig_state, fitted, base_positions)
        .map(|(report, _)| report)
}

/// Populate world-space frames/diagnostics on authoring reports once the
/// fitted rig has been solved. Bind-space local matrices are always present.
pub fn fill_equipment_report_world(
    reports: &mut [EquipmentAuthoringReport],
    fitted: Option<&FittedRig>,
    solve: Option<&crate::rig::RigSolve>,
) {
    let (Some(fitted), Some(solve)) = (fitted, solve) else {
        return;
    };
    for r in reports.iter_mut() {
        let Some(support_idx) = r.support_joint_index else {
            continue;
        };
        let (Some(local_cols), Some(contract_anchor)) =
            (r.item_local_matrix_cols, Some(r.grip_anchor_m))
        else {
            continue;
        };
        let local = DMat4::from_cols_array(&local_cols);
        let support_posed = solve.posed_world[support_idx];
        let item_world = support_posed * local;
        let cols = item_world.to_cols_array();
        r.item_world_matrix_cols = Some(cols);
        let axes = item_world_basis_axes(item_world);
        // Handle frame comes from the contract anchor/axes in item space.
        let handle_local = item_world
            * DMat4::from_mat3_translation(
                DMat3::from_cols(
                    DVec3::from_array(r.grip_axes[0]),
                    DVec3::from_array(r.grip_axes[1]),
                    DVec3::from_array(r.grip_axes[2]),
                ),
                DVec3::from_array(contract_anchor),
            );
        let h_axes = item_world_basis_axes(handle_local);
        let h_center = handle_local.w_axis.truncate();
        r.handle_center_world_m = Some(h_center.to_array());
        r.handle_axis_world = Some(h_axes[1]);
        r.handle_axes_world = Some(h_axes);
        let s_head = support_posed.w_axis.truncate();
        let s_axes = item_world_basis_axes(support_posed);
        r.support_world_m = Some(s_head.to_array());
        r.support_axes_world = Some(s_axes);
        // Support bone segment head -> tail in posed world.
        let joint = &fitted.joints[support_idx];
        let local_tail = joint.bind_world.inverse().transform_point3(joint.bind_tail);
        let s_tail = support_posed.transform_point3(local_tail);
        let seg = s_tail - s_head;
        let seg_len2 = seg.length_squared();
        let t = if seg_len2 > 1e-18 {
            ((h_center - s_head).dot(seg) / seg_len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = s_head + seg * t;
        r.handle_to_support_segment_m = Some(h_center.distance(closest));
        if let Some(hand) = &r.hand {
            if let Some(hi) = fitted.joints.iter().position(|j| &j.name == hand) {
                let hand_posed = solve.posed_world[hi];
                r.hand_world_m = Some(hand_posed.w_axis.truncate().to_array());
                r.hand_axes_world = Some(item_world_basis_axes(hand_posed));
                r.hand_to_handle_m = Some(hand_posed.w_axis.truncate().distance(h_center));
            }
        }
        if seg.length_squared() > 1e-18 {
            let axis = DVec3::from_array(r.handle_axis_world.unwrap_or([0., 1., 0.]));
            let dot = axis.dot(seg.normalize()).clamp(-1.0, 1.0);
            r.support_axis_angle_deg = Some(dot.abs().acos().to_degrees());
        }
        let _ = &axes;
    }
}

fn item_world_basis_axes(m: DMat4) -> [[f64; 3]; 3] {
    let x = m.x_axis.truncate().normalize_or_zero();
    let y = m.y_axis.truncate().normalize_or_zero();
    let z = m.z_axis.truncate().normalize_or_zero();
    [x.to_array(), y.to_array(), z.to_array()]
}

/// Compute a report of grip accuracy from posed hand/joint positions and the
/// contract's handle segment. Positive distance is metres from the handle axis.
pub fn grip_diagnostics(
    rig: &FittedRig,
    solve: &RigSolve,
    contract: &EquipmentContract,
    attachment: &crate::attachments::Attachment,
) -> Value {
    let hand_name = contract
        .finger_pose
        .as_ref()
        .map(|f| f.hand.as_str())
        .unwrap_or("mixamorig:RightHand");
    let Some(hand_idx) = rig.joints.iter().position(|j| j.name == hand_name) else {
        return Value::Null;
    };
    let Some(frame) = attachment.bind_frame(rig, contract.default_attachment_type.as_str()) else {
        return Value::Null;
    };
    let _skin = solve.posed_world[attachment.parent_index]
        * rig.joints[attachment.parent_index].bind_world.inverse();
    let inv = frame.inverse();
    let grip_local = inv.transform_point3(DVec3::from_array(contract.grip_anchor_m));
    let axis = DVec3::from_array(contract.grip_axes[1]).normalize_or_zero();
    let p_local = inv.transform_point3(rig.joints[hand_idx].bind_head);
    let delta = p_local - grip_local;
    let lateral = delta - axis * delta.dot(axis);
    let d = lateral.length();
    serde_json::json!({
        "contract_version": contract.contract_version,
        "semantic": contract.semantic,
        "attachment_type": contract.default_attachment_type,
        "hand": hand_name,
        "handle_axis_distance_m": d,
        "handle_radius_m": contract.handle_radius_m,
        "handle_length_m": contract.handle_length_m,
        "within_handle_radius": d <= contract.handle_radius_m + 0.008,
        "two_handed": contract.two_handed,
        "min_distance_m": d, "max_distance_m": d,
    })
}
