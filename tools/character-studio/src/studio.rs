//! Animation Studio demo scenario, manual clip adapter and Rust composition
//! evaluation endpoint support. The reusable math lives in `pose-compose`; this
//! module bridges Character Studio's named rig/animation assets to it and times
//! clip sampling, composition, FK, skinning and socket updates separately.

use crate::animation::AnimationClip;
use crate::assets::AssetPack;
use crate::collision::{
    ACTIVE_WINDOW_SEMANTICS, CollisionEvaluation, ResolvedAttackShape, SweepAccuracy,
    SweepAttackShape, SweepAttackSpec, SweepOptions, SweepTimeWindow, TargetMannequinConfig,
    TargetShapeEvaluation, default_max_time_step_s, evaluate_attack_collision,
    target_mannequin_shapes,
};
use crate::morph::evaluate;
use crate::parts::PartEvaluation;
use crate::preset::CharacterState;
use crate::rig::{FittedRig, Rig, RigPoseEntry, RigSocketEvaluation, RigSolve, RigSpec, RigState};
use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use pose_compose::{
    BlendMode, Claim, CompositionConfig, Conflict, DirectionalLocomotionConfig,
    DirectionalLocomotionResult, DirectionalSlot, DirectionalUpperOverride, IDENTITY_Q,
    InterpolationMode, LayerEvent, PoseClip, PoseFrame, Quat, RetimePoint, RetimeSample,
    SampledPose, Vec3, VelocityKey, aim_yaw_pitch, apply_claim_aware_constraint,
    apply_world_delta_to_local, collision_compose_transform, compose_timed, quat_axis_angle,
    quat_from_euler_deg_xyz, quat_inv, quat_mul, quat_normalize, quat_rotation_between, quat_slerp,
    retime_sample, source_to_retime, timeline_time, two_bone_ik, validate_retime_points,
    world_aim_quat,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Read;
use std::time::Instant;

pub const MANUAL_STUDIO_CLIPS_JSON: &str =
    include_str!("../assets/animations/manual_studio_clips_v1.json");
pub const STUDIO_DEMO_JSON: &str =
    include_str!("../assets/animations/studio_demo_walk_gesture_shield_v1.json");
pub const DIRECTIONAL_CLIPS_GZ: &[u8] =
    include_bytes!("../assets/animations/directional_locomotion_derived_v1.json.gz");
pub const COMBAT_LOCOMOTION_GZ: &[u8] =
    include_bytes!("../assets/animations/combat_locomotion_shielded_v1.json.gz");
pub const COMBAT_LOCOMOTION_FWD_CLIP: &str = "authored_combat_shielded_fwd_v1";
pub const COMBAT_LOCOMOTION_BACK_CLIP: &str = "authored_combat_shielded_back_v1";
pub const COMBAT_LOCOMOTION_RIGHT_CLIP: &str = "authored_combat_shielded_right_v1";
pub const COMBAT_LOCOMOTION_LEFT_CLIP: &str = "authored_combat_shielded_left_v1";
pub const AUTHORED_SWORD_ATTACK_JSON: &str =
    include_str!("../assets/animations/authored_sword_attack_v1.json");
pub const ATTACK_DEFINITIONS_JSON: &str =
    include_str!("../assets/animations/attack_definition_sword_slash_ca1_v1.json");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioTimeline {
    pub duration_s: f64,
    pub looped: bool,
    pub fps: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttentionConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_attention_profile")]
    pub profile: String,
    #[serde(default = "default_attention_target")]
    pub target: [f64; 3],
    #[serde(default = "default_deadzone")]
    pub deadzone_deg: f64,
    #[serde(default = "default_cone")]
    pub cone_half_angle_deg: f64,
    #[serde(default = "default_max_yaw")]
    pub max_yaw_deg: f64,
    #[serde(default = "default_max_pitch")]
    pub max_pitch_deg: f64,
    #[serde(default)]
    pub reaction_delay_s: f64,
    #[serde(default)]
    pub auto_orbit: bool,
    #[serde(default = "default_orbit_radius")]
    pub orbit_radius_m: f64,
    #[serde(default = "default_orbit_period")]
    pub orbit_period_s: f64,
    #[serde(default)]
    pub smoothing_tau_s: f64,
    #[serde(default = "default_smoothing_samples")]
    pub smoothing_samples: u32,
}

impl Default for AttentionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            profile: default_attention_profile(),
            target: default_attention_target(),
            deadzone_deg: default_deadzone(),
            cone_half_angle_deg: default_cone(),
            max_yaw_deg: default_max_yaw(),
            max_pitch_deg: default_max_pitch(),
            reaction_delay_s: 0.0,
            auto_orbit: false,
            orbit_radius_m: default_orbit_radius(),
            orbit_period_s: default_orbit_period(),
            smoothing_tau_s: 0.0,
            smoothing_samples: default_smoothing_samples(),
        }
    }
}

fn default_attention_profile() -> String {
    "upper_body".into()
}
fn default_attention_target() -> [f64; 3] {
    [0.45, 0.55, 1.62]
}
fn default_deadzone() -> f64 {
    2.0
}
fn default_cone() -> f64 {
    110.0
}
fn default_max_yaw() -> f64 {
    70.0
}
fn default_max_pitch() -> f64 {
    45.0
}
fn default_orbit_radius() -> f64 {
    0.30
}
fn default_orbit_period() -> f64 {
    4.0
}
fn default_smoothing_samples() -> u32 {
    12
}
fn default_shield_world_target() -> [f64; 3] {
    [-0.38, 0.42, 1.18]
}
fn default_shield_local_offset() -> [f64; 3] {
    [-0.34, 0.08, 0.20]
}
fn default_shield_target_mode() -> String {
    "world".into()
}
fn default_max_rotation_90() -> f64 {
    90.0
}
fn default_max_rotation_180() -> f64 {
    180.0
}
fn default_max_vertical_correction() -> f64 {
    0.15
}
fn default_max_horizontal_correction() -> f64 {
    0.25
}
fn default_sword_grip() -> EquipmentGrip {
    EquipmentGrip {
        local_translation: [0.0, 0.0, 0.0],
        local_rotation_xyzw: IDENTITY_Q,
    }
}
fn default_shield_grip() -> EquipmentGrip {
    EquipmentGrip {
        local_translation: [0.0, 0.0, 0.0],
        local_rotation_xyzw: IDENTITY_Q,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IkContactConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_ik_chain")]
    pub chain: String,
    #[serde(default = "default_ik_target_mode")]
    pub target_mode: String,
    #[serde(default = "default_ik_anchor_parent")]
    pub anchor_parent: String,
    #[serde(default = "default_ik_offset")]
    pub local_offset: [f64; 3],
    #[serde(default = "default_one")]
    pub weight: f64,
    #[serde(default)]
    pub world_target: [f64; 3],
    /// Optional world-space wrist orientation target (xyzw). Positional IK is
    /// still solved first; rotational error is reported separately.
    #[serde(default)]
    pub target_orientation_xyzw: Option<[f64; 4]>,
    #[serde(default = "default_one")]
    pub rotation_weight: f64,
    #[serde(default = "default_max_rotation_180")]
    pub max_rotation_deg: f64,
}

impl Default for IkContactConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            chain: default_ik_chain(),
            target_mode: default_ik_target_mode(),
            anchor_parent: default_ik_anchor_parent(),
            local_offset: default_ik_offset(),
            weight: 1.0,
            world_target: [0.0, 0.5, 1.5],
            target_orientation_xyzw: None,
            rotation_weight: 1.0,
            max_rotation_deg: 180.0,
        }
    }
}

fn default_ik_chain() -> String {
    "right_arm".into()
}
fn default_ik_target_mode() -> String {
    "head_relative".into()
}
fn default_ik_anchor_parent() -> String {
    "mixamorig:Head".into()
}
fn default_ik_offset() -> [f64; 3] {
    [0.085, 0.01, 0.105]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShieldTargetConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_shield_target_mode")]
    pub target_mode: String,
    #[serde(default = "default_ik_anchor_parent")]
    pub anchor_parent: String,
    #[serde(default = "default_shield_local_offset")]
    pub local_offset: [f64; 3],
    #[serde(default = "default_one")]
    pub weight: f64,
    #[serde(default = "default_shield_world_target")]
    pub world_target: [f64; 3],
    /// Optional point the shield blocking face (+socket Z) should face.
    #[serde(default)]
    pub facing_target: Option<[f64; 3]>,
    #[serde(default = "default_one")]
    pub rotation_weight: f64,
    #[serde(default = "default_max_rotation_90")]
    pub max_rotation_deg: f64,
}

impl Default for ShieldTargetConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_mode: default_shield_target_mode(),
            anchor_parent: default_ik_anchor_parent(),
            local_offset: default_shield_local_offset(),
            weight: 1.0,
            world_target: default_shield_world_target(),
            facing_target: None,
            rotation_weight: 1.0,
            max_rotation_deg: 90.0,
        }
    }
}

fn default_actor_facing_mode() -> String {
    "target_facing".into()
}
fn default_body_facing_target() -> Option<[f64; 3]> {
    Some([0.0, 1.0, 0.0])
}
fn default_actor_turn_style() -> String {
    "immediate".into()
}
fn default_actor_turn_rate_deg_s() -> f64 {
    360.0
}
fn default_actor_position() -> [f64; 3] {
    [0.0, 0.0, 0.0]
}

/// Independent actor-facing layer: rotates the whole actor about its world
/// origin/position while keeping anatomical rotations and authored root motion
/// actor-local. Targets remain world-space unless explicitly authored-local.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActorFacingConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// "gaze_only" | "target_facing" | "travel_facing"
    #[serde(default = "default_actor_facing_mode")]
    pub mode: String,
    /// World-space body-facing target point; `null` represents target loss.
    #[serde(default = "default_body_facing_target")]
    pub body_facing_target: Option<[f64; 3]>,
    /// "immediate" (player-like yaw snap) | "smooth" (rate-limited NPC turn)
    #[serde(default = "default_actor_turn_style")]
    pub turn_style: String,
    #[serde(default = "default_actor_turn_rate_deg_s")]
    pub max_turn_rate_deg_s: f64,
    /// Optional stateful turn step input for smooth NPC turning. Deterministic
    /// callers (interactive loop / export) pass the previous frame's yaw and dt.
    #[serde(default)]
    pub previous_yaw_deg: Option<f64>,
    #[serde(default)]
    pub turn_dt_s: Option<f64>,
    #[serde(default = "default_actor_position")]
    pub actor_position: [f64; 3],
    /// Manual facing yaw for gaze-only mode and invalid/coincident target fallback.
    #[serde(default)]
    pub base_yaw_deg: f64,
    /// UI convenience flag only; evaluation uses the individual target fields.
    #[serde(default)]
    pub shared_target: bool,
}

impl Default for ActorFacingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: default_actor_facing_mode(),
            body_facing_target: default_body_facing_target(),
            turn_style: default_actor_turn_style(),
            max_turn_rate_deg_s: default_actor_turn_rate_deg_s(),
            previous_yaw_deg: None,
            turn_dt_s: None,
            actor_position: default_actor_position(),
            base_yaw_deg: 0.0,
            shared_target: false,
        }
    }
}

impl ActorFacingConfig {
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            mode: "gaze_only".into(),
            ..Self::default()
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(
            self.mode.as_str(),
            "gaze_only" | "target_facing" | "travel_facing"
        ) {
            return Err(format!("unknown actor facing mode '{}'", self.mode));
        }
        if !matches!(self.turn_style.as_str(), "immediate" | "smooth") {
            return Err(format!(
                "unknown actor facing turn_style '{}'",
                self.turn_style
            ));
        }
        if !self.max_turn_rate_deg_s.is_finite()
            || self.max_turn_rate_deg_s < 0.0
            || self.max_turn_rate_deg_s > 1440.0
        {
            return Err("actor max_turn_rate_deg_s must be finite in 0..1440".into());
        }
        if let Some(dt) = self.turn_dt_s {
            if !dt.is_finite() || !(0.0..=2.0).contains(&dt) {
                return Err("actor turn_dt_s must be finite in 0..2".into());
            }
        }
        if !self.base_yaw_deg.is_finite() {
            return Err("actor base_yaw_deg must be finite".into());
        }
        if let Some(prev) = self.previous_yaw_deg {
            if !prev.is_finite() {
                return Err("actor previous_yaw_deg must be finite".into());
            }
        }
        if !self.actor_position.iter().all(|v| v.is_finite()) {
            return Err("actor_position must be finite".into());
        }
        if let Some(t) = self.body_facing_target {
            if !t.iter().all(|v| v.is_finite()) {
                return Err("actor body_facing_target must be finite".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ActorFacingResult {
    pub enabled: bool,
    pub mode: String,
    pub turn_style: String,
    pub yaw_deg: f64,
    pub desired_yaw_deg: f64,
    pub yaw_delta_deg: f64,
    pub max_turn_rate_deg_s: f64,
    pub base_yaw_deg: f64,
    pub target_source: String,
    pub target_lost: bool,
    pub coincident_target: bool,
    pub movement_active: bool,
    pub movement_frame: String,
    pub movement_local_velocity: [f64; 2],
    pub movement_world_velocity: [f64; 2],
    pub movement_world_direction_deg: f64,
    pub body_facing_target: Option<[f64; 3]>,
    pub actor_position: [f64; 3],
    pub rotation_xyzw: [f64; 4],
    pub world_forward: [f64; 3],
    pub world_right: [f64; 3],
    pub note: String,
}

impl ActorFacingResult {
    pub fn identity() -> Self {
        let q = IDENTITY_Q;
        Self {
            enabled: false,
            mode: "gaze_only".into(),
            turn_style: "immediate".into(),
            yaw_deg: 0.0,
            desired_yaw_deg: 0.0,
            yaw_delta_deg: 0.0,
            max_turn_rate_deg_s: 0.0,
            base_yaw_deg: 0.0,
            target_source: "disabled".into(),
            target_lost: false,
            coincident_target: false,
            movement_active: false,
            movement_frame: "actor_local".into(),
            movement_local_velocity: [0.0, 0.0],
            movement_world_velocity: [0.0, 0.0],
            movement_world_direction_deg: 0.0,
            body_facing_target: None,
            actor_position: [0.0, 0.0, 0.0],
            rotation_xyzw: q,
            world_forward: [0.0, 1.0, 0.0],
            world_right: [1.0, 0.0, 0.0],
            note: "actor facing disabled".into(),
        }
    }
    pub fn rotation_q(&self) -> Quat {
        quat_normalize(self.rotation_xyzw)
    }
    pub fn cos_sin(&self) -> (f64, f64) {
        let a = self.yaw_deg.to_radians();
        (a.cos(), a.sin())
    }
    pub fn local_to_world_point(&self, p: [f64; 3]) -> [f64; 3] {
        let (c, s) = self.cos_sin();
        let dx = p[0] - self.actor_position[0];
        let dy = p[1] - self.actor_position[1];
        let dz = p[2] - self.actor_position[2];
        [
            self.actor_position[0] + dx * c + dy * s,
            self.actor_position[1] - dx * s + dy * c,
            self.actor_position[2] + dz,
        ]
    }
    pub fn world_to_local_point(&self, p: [f64; 3]) -> [f64; 3] {
        let (c, s) = self.cos_sin();
        let dx = p[0] - self.actor_position[0];
        let dy = p[1] - self.actor_position[1];
        let dz = p[2] - self.actor_position[2];
        [
            self.actor_position[0] + dx * c - dy * s,
            self.actor_position[1] + dx * s + dy * c,
            self.actor_position[2] + dz,
        ]
    }
    pub fn local_to_world_dir(&self, v: [f64; 3]) -> [f64; 3] {
        let (c, s) = self.cos_sin();
        [v[0] * c + v[1] * s, -v[0] * s + v[1] * c, v[2]]
    }
    pub fn world_to_local_dir(&self, v: [f64; 3]) -> [f64; 3] {
        let (c, s) = self.cos_sin();
        [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
    }
    pub fn local_to_world_quat(&self, q: Quat) -> Quat {
        quat_mul(self.rotation_q(), shortest_quat(q))
    }
    pub fn world_to_local_quat(&self, q: Quat) -> Quat {
        quat_mul(quat_inv(self.rotation_q()), shortest_quat(q))
    }
    pub fn world_delta_from_local(&self, delta: Quat) -> Quat {
        let r = self.rotation_q();
        quat_mul(quat_mul(r, shortest_quat(delta)), quat_inv(r))
    }
    pub fn local_delta_from_world(&self, delta: Quat) -> Quat {
        let r = self.rotation_q();
        quat_mul(quat_mul(quat_inv(r), shortest_quat(delta)), r)
    }
    /// Left-multiply a solved local rig pose by the actor transform.
    pub fn apply_to_solve(&self, solve: &mut RigSolve) {
        if self.yaw_deg.abs() < 1e-12 && self.actor_position.iter().all(|v| v.abs() < 1e-12) {
            return;
        }
        let (c, s) = self.cos_sin();
        // Rz(-yaw) with row-vector glm convention: columns are rotated axes.
        let rot = glam::DMat4::from_cols_array_2d(&[
            [c, -s, 0.0, 0.0],
            [s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [
                self.actor_position[0],
                self.actor_position[1],
                self.actor_position[2],
                1.0,
            ],
        ]);
        for m in &mut solve.posed_world {
            *m = rot * *m;
        }
    }
}

fn wrap_deg_360(v: f64) -> f64 {
    let r = v.rem_euclid(360.0);
    if r >= 360.0 - 1e-12 { 0.0 } else { r }
}
fn wrap_deg_180(v: f64) -> f64 {
    let r = (v + 180.0).rem_euclid(360.0) - 180.0;
    if r == -180.0 && v > 0.0 { 180.0 } else { r }
}

fn evaluate_actor_facing(
    cfg: &ActorFacingConfig,
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    time_s: f64,
) -> Result<ActorFacingResult, String> {
    cfg.validate()?;
    let base = wrap_deg_360(cfg.base_yaw_deg);
    let mode = if !cfg.enabled {
        "gaze_only".to_string()
    } else {
        cfg.mode.clone()
    };
    let mut target_lost = false;
    let mut coincident = false;
    let mut desired_yaw = base;
    let mut target_source = "base_yaw".to_string();
    let mut body_target = None;
    if cfg.enabled {
        match cfg.mode.as_str() {
            "gaze_only" => {
                desired_yaw = base;
                target_source = "gaze_only".into();
            }
            "target_facing" => {
                body_target = cfg.body_facing_target;
                if let Some(target) = cfg.body_facing_target {
                    let dx = target[0] - cfg.actor_position[0];
                    let dy = target[1] - cfg.actor_position[1];
                    let horiz = (dx * dx + dy * dy).sqrt();
                    if horiz < 1e-4 {
                        coincident = true;
                        desired_yaw = base;
                        target_source = "coincident_target".into();
                    } else {
                        desired_yaw = wrap_deg_360(dx.atan2(dy).to_degrees());
                        target_source = "body_facing_target".into();
                    }
                } else {
                    target_lost = true;
                    desired_yaw = base;
                    target_source = "target_lost".into();
                }
            }
            "travel_facing" => {
                let raw = pose_compose::directional_raw_velocity_at_time(config, clips, time_s);
                let speed = (raw[0] * raw[0] + raw[1] * raw[1]).sqrt();
                if speed > 1e-6 {
                    desired_yaw = wrap_deg_360(raw[0].atan2(raw[1]).to_degrees());
                    target_source = "movement_direction".into();
                } else {
                    desired_yaw = base;
                    target_source = "no_movement".into();
                }
            }
            other => return Err(format!("unknown actor facing mode '{other}'")),
        }
    }
    let mut yaw = desired_yaw;
    let mut note = String::new();
    if cfg.enabled && cfg.turn_style == "smooth" {
        if let Some(prev_raw) = cfg.previous_yaw_deg {
            let prev = wrap_deg_360(prev_raw);
            let dt = cfg.turn_dt_s.unwrap_or(0.0).max(0.0);
            let delta = wrap_deg_180(desired_yaw - prev);
            let max_step = cfg.max_turn_rate_deg_s.max(0.0) * dt;
            let step = if delta.abs() <= max_step + 1e-12 {
                delta
            } else {
                delta.signum() * max_step
            };
            yaw = wrap_deg_360(prev + step);
            note = if wrap_deg_180(desired_yaw - yaw).abs() > 1e-9 {
                format!(
                    "smooth NPC turn rate-limited to {:.1} deg/s",
                    cfg.max_turn_rate_deg_s
                )
            } else {
                "smooth turn settled".into()
            };
        } else {
            note = "smooth turn settled (no previous yaw supplied)".into();
        }
    }
    let yaw_delta = wrap_deg_180(desired_yaw - yaw);
    let directional_movement_frame = config
        .directional
        .as_ref()
        .map(|d| d.movement_frame.as_str())
        .unwrap_or("actor_local");
    let effective_frame = if cfg.enabled && cfg.mode == "travel_facing" {
        "world"
    } else {
        directional_movement_frame
    };
    let raw_vel = if config.directional.is_some() {
        pose_compose::directional_raw_velocity_at_time(config, clips, time_s)
    } else {
        [0.0, 0.0]
    };
    let (local_vel, world_vel) = if effective_frame == "world" {
        (pose_compose::actor_world_to_local_xy(yaw, raw_vel), raw_vel)
    } else {
        (raw_vel, pose_compose::actor_local_to_world_xy(yaw, raw_vel))
    };
    let movement_speed = (world_vel[0] * world_vel[0] + world_vel[1] * world_vel[1]).sqrt();
    let movement_active = movement_speed > 1e-6;
    let world_forward = [yaw.to_radians().sin(), yaw.to_radians().cos(), 0.0];
    let world_right = [yaw.to_radians().cos(), -yaw.to_radians().sin(), 0.0];
    if target_lost {
        note = if note.is_empty() {
            "body-facing target lost; holding base yaw".into()
        } else {
            format!("{note}; target lost")
        };
    }
    if coincident {
        note = if note.is_empty() {
            "body-facing target coincides with actor; holding base yaw".into()
        } else {
            format!("{note}; coincident target")
        };
    }
    Ok(ActorFacingResult {
        enabled: cfg.enabled,
        mode,
        turn_style: cfg.turn_style.clone(),
        yaw_deg: yaw,
        desired_yaw_deg: desired_yaw,
        yaw_delta_deg: yaw_delta,
        max_turn_rate_deg_s: cfg.max_turn_rate_deg_s,
        base_yaw_deg: base,
        target_source,
        target_lost,
        coincident_target: coincident,
        movement_active,
        movement_frame: effective_frame.into(),
        movement_local_velocity: local_vel,
        movement_world_velocity: world_vel,
        movement_world_direction_deg: if movement_speed > 1e-9 {
            wrap_deg_360(world_vel[0].atan2(world_vel[1]).to_degrees())
        } else {
            0.0
        },
        body_facing_target: body_target,
        actor_position: cfg.actor_position,
        rotation_xyzw: quat_axis_angle([0.0, 0.0, 1.0], -yaw.to_radians()),
        world_forward,
        world_right,
        note,
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct AttentionResult {
    pub enabled: bool,
    pub profile: String,
    pub available: bool,
    pub target_position: [f64; 3],
    pub source_target_position: [f64; 3],
    pub smoothing_tau_s: f64,
    pub smoothing_applied: bool,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub raw_angle_deg: f64,
    pub clamped_to_cone: bool,
    pub clamped_to_limits: bool,
    pub deadzone: bool,
    pub applied_joints: Vec<String>,
    pub skipped_claimed_joints: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct IkContactResult {
    pub enabled: bool,
    pub available: bool,
    pub chain: String,
    pub target_mode: String,
    pub anchor_parent: Option<String>,
    pub target_position: Option<[f64; 3]>,
    pub wrist_position: Option<[f64; 3]>,
    pub target_error_m: Option<f64>,
    pub reachable: Option<bool>,
    pub clamped: Option<bool>,
    pub target_orientation_xyzw: Option<[f64; 4]>,
    pub wrist_orientation_xyzw: Option<[f64; 4]>,
    pub rotational_error_deg: Option<f64>,
    pub rotation_applied: bool,
    pub rotation_clamped: Option<bool>,
    pub applied_joints: Vec<String>,
    pub skipped_claimed_joints: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ShieldTargetResult {
    pub enabled: bool,
    pub available: bool,
    pub target_mode: String,
    pub anchor_parent: Option<String>,
    pub target_position: Option<[f64; 3]>,
    pub wrist_position: Option<[f64; 3]>,
    pub target_error_m: Option<f64>,
    pub reachable: Option<bool>,
    pub clamped: Option<bool>,
    pub facing_target: Option<[f64; 3]>,
    pub blocking_normal: Option<[f64; 3]>,
    pub rotational_error_deg: Option<f64>,
    pub rotation_applied: bool,
    pub rotation_clamped: Option<bool>,
    pub equipment_orientation_delta_xyzw: Option<[f64; 4]>,
    pub applied_joints: Vec<String>,
    pub skipped_claimed_joints: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EquipmentGrip {
    #[serde(default)]
    pub local_translation: [f64; 3],
    #[serde(default = "identity_q")]
    pub local_rotation_xyzw: [f64; 4],
}

fn identity_q() -> [f64; 4] {
    IDENTITY_Q
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EquipmentConfig {
    #[serde(default = "default_sword_grip")]
    pub sword_grip: EquipmentGrip,
    #[serde(default = "default_shield_grip")]
    pub shield_grip: EquipmentGrip,
    #[serde(default)]
    pub shield_facing_target: Option<[f64; 3]>,
    #[serde(default = "default_true")]
    pub show_sword: bool,
    #[serde(default = "default_true")]
    pub show_shield: bool,
    #[serde(default)]
    pub block_rotation_target: Option<[f64; 3]>,
}

impl Default for EquipmentConfig {
    fn default() -> Self {
        Self {
            sword_grip: default_sword_grip(),
            shield_grip: default_shield_grip(),
            shield_facing_target: None,
            show_sword: false,
            show_shield: true,
            block_rotation_target: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct EquipmentProxyResult {
    pub name: String,
    pub socket: String,
    pub visible: bool,
    pub grip_local_translation: [f64; 3],
    pub grip_local_rotation_xyzw: [f64; 4],
    pub position: [f64; 3],
    pub orientation_xyzw: [f64; 4],
    pub forward: [f64; 3],
    pub tip: Option<[f64; 3]>,
    pub facing_error_deg: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EquipmentEvaluation {
    pub sword: EquipmentProxyResult,
    pub shield: EquipmentProxyResult,
    pub shield_facing_target: Option<[f64; 3]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FootContactMarker {
    pub id: String,
    pub foot: String,
    pub start_time_s: f64,
    pub end_time_s: f64,
    #[serde(default)]
    pub anchor_position: Option<[f64; 3]>,
    #[serde(default)]
    pub ground_z: f64,
    #[serde(default = "default_one")]
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ContactCorrectionConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub markers: Vec<FootContactMarker>,
    #[serde(default = "default_max_vertical_correction")]
    pub max_vertical_correction_m: f64,
    #[serde(default = "default_max_horizontal_correction")]
    pub max_horizontal_correction_m: f64,
    #[serde(default = "default_one")]
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FootContactResult {
    pub foot: String,
    pub marker_id: String,
    pub ground_z: f64,
    pub anchor_position: Option<[f64; 3]>,
    pub before_toe_position: [f64; 3],
    pub after_toe_position: [f64; 3],
    pub before_foot_position: [f64; 3],
    pub after_foot_position: [f64; 3],
    pub vertical_correction_m: f64,
    pub horizontal_correction_m: f64,
    pub clamped: bool,
    pub applied: bool,
    pub skipped_claim: Option<String>,
    pub applied_joints: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ContactCorrectionResult {
    pub enabled: bool,
    pub applied_feet: Vec<FootContactResult>,
    pub skipped_frames: Vec<String>,
    pub hips_offset_m: [f64; 3],
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthoredTargetKey {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_one")]
    pub weight: f64,
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default)]
    pub orientation_xyzw: Option<[f64; 4]>,
    #[serde(default)]
    pub facing_target: Option<[f64; 3]>,
    #[serde(default = "default_max_rotation_90")]
    pub max_rotation_deg: f64,
}

impl Default for AuthoredTargetKey {
    fn default() -> Self {
        Self {
            enabled: false,
            weight: 1.0,
            position: [0.0, 0.0, 0.0],
            orientation_xyzw: None,
            facing_target: None,
            max_rotation_deg: 90.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FootContactKey {
    #[serde(default)]
    pub planted: bool,
    #[serde(default)]
    pub anchor_position: Option<[f64; 3]>,
    #[serde(default)]
    pub ground_z: f64,
}

impl Default for FootContactKey {
    fn default() -> Self {
        Self {
            planted: false,
            anchor_position: None,
            ground_z: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AuthoredContacts {
    #[serde(default)]
    pub left: FootContactKey,
    #[serde(default)]
    pub right: FootContactKey,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthoredKeyframe {
    pub frame: u32,
    pub time_s: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub interpolation: InterpolationMode,
    pub rotations: Vec<Quat>,
    #[serde(default)]
    pub translations: Vec<Vec3>,
    #[serde(default)]
    pub targets: BTreeMap<String, AuthoredTargetKey>,
    #[serde(default)]
    pub contacts: AuthoredContacts,
}

fn default_authored_revision() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthoredClipMeta {
    pub schema_version: u32,
    #[serde(default = "default_authored_revision")]
    pub revision: u32,
    pub clip_id: String,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub source: String,
    pub fps: f64,
    pub duration_s: f64,
    #[serde(default)]
    pub looped: bool,
    #[serde(default)]
    pub default_interpolation: InterpolationMode,
    pub keyframes: Vec<AuthoredKeyframe>,
    #[serde(default)]
    pub equipment: EquipmentConfig,
    #[serde(default)]
    pub contact_correction: ContactCorrectionConfig,
    #[serde(default)]
    pub notes: String,
}

impl AuthoredClipMeta {
    pub fn validate(&self, rig_joint_count: usize) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported authored clip schema_version {}",
                self.schema_version
            ));
        }
        if self.revision == 0 {
            return Err("authored clip revision must be >= 1".into());
        }
        if !self.clip_id.starts_with("authored_") {
            return Err("original authored clip_id must start with 'authored_'".into());
        }
        if self.status != "original_authored_validation" {
            return Err("authored clip status must be 'original_authored_validation'".into());
        }
        if !self.fps.is_finite()
            || self.fps <= 0.0
            || !self.duration_s.is_finite()
            || self.duration_s <= 0.0
        {
            return Err("authored clip fps/duration must be positive finite".into());
        }
        if self.keyframes.len() < 2 {
            return Err("authored clip requires at least two keyframes".into());
        }
        let mut prev_t = -1.0;
        for (i, k) in self.keyframes.iter().enumerate() {
            if !k.time_s.is_finite() || k.time_s < 0.0 {
                return Err(format!("authored keyframe {i} invalid time"));
            }
            if k.time_s <= prev_t + 1e-12 {
                return Err("authored keyframes must have strictly increasing times".into());
            }
            prev_t = k.time_s;
            if k.rotations.len() != rig_joint_count {
                return Err(format!(
                    "authored keyframe {i} rotation count {} != {rig_joint_count}",
                    k.rotations.len()
                ));
            }
            if !k.translations.is_empty() && k.translations.len() != rig_joint_count {
                return Err(format!("authored keyframe {i} translation count mismatch"));
            }
            for q in &k.rotations {
                if !q.iter().all(|v| v.is_finite())
                    || quat_normalize(*q).iter().any(|v| !v.is_finite())
                {
                    return Err(format!("authored keyframe {i} invalid quaternion"));
                }
            }
        }
        if !self
            .equipment
            .sword_grip
            .local_rotation_xyzw
            .iter()
            .all(|v| v.is_finite())
            || !self
                .equipment
                .shield_grip
                .local_rotation_xyzw
                .iter()
                .all(|v| v.is_finite())
        {
            return Err("equipment grip rotation must be finite".into());
        }
        Ok(())
    }

    pub fn pose_clip(&self, joint_count: usize) -> Result<PoseClip, String> {
        self.validate(joint_count)?;
        let mut frames = Vec::with_capacity(self.keyframes.len());
        for k in &self.keyframes {
            let translations = if k.translations.is_empty() {
                vec![[0.0, 0.0, 0.0]; joint_count]
            } else {
                k.translations.clone()
            };
            frames.push(PoseFrame {
                time: k.time_s,
                rotations: k.rotations.iter().map(|q| quat_normalize(*q)).collect(),
                translations,
                interpolation: k.interpolation,
            });
        }
        let clip = PoseClip {
            clip_id: self.clip_id.clone(),
            duration_s: self
                .duration_s
                .max(frames.last().map(|f| f.time).unwrap_or(0.0)),
            joint_count,
            frames,
        };
        clip.validate()?;
        Ok(clip)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct AuthoredEvaluation {
    pub clip_id: String,
    pub event_id: String,
    pub local_time_s: f64,
    pub attack_time_s: f64,
    pub source_time_s: f64,
    pub attack_frame: f64,
    pub source_frame: f64,
    pub playback_speed: f64,
    pub frame: u32,
    pub nearest_keyframe_frame: u32,
    pub label: String,
    pub interpolation: InterpolationMode,
    pub right_hand: Option<IkContactResult>,
    pub left_shield: Option<ShieldTargetResult>,
    pub contacts: AuthoredContacts,
    pub keyframe_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackRetimingMarker {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// Segment role beginning at this marker: windup, strike, recovery, custom, or end.
    pub role: String,
    pub source_time_s: f64,
    pub attack_time_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackSourceWindow {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub source_start_s: f64,
    pub source_end_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackEventMarker {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// "impact" or "sound".
    pub kind: String,
    pub source_time_s: f64,
    #[serde(default = "default_true")]
    pub one_shot: bool,
    #[serde(default)]
    pub payload: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackCollisionShapeInterface {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// "attack_volume", "hurtbox", "block_volume" or "world_proxy".
    pub role: String,
    /// "sphere", "capsule" or "box".
    pub shape_type: String,
    /// "joint", "socket" or "equipment_socket" (equipment_socket uses the
    /// final equipment proxy transform including grip offsets / shield facing).
    #[serde(default = "default_attachment_kind")]
    pub attachment_kind: String,
    #[serde(default)]
    pub attachment_joint: String,
    #[serde(default)]
    pub socket: Option<String>,
    #[serde(default)]
    pub local_translation: [f64; 3],
    #[serde(default = "identity_q")]
    pub local_rotation_xyzw: [f64; 4],
    pub dimensions_m: [f64; 3],
    #[serde(default)]
    pub source_windows: Vec<AttackSourceWindow>,
    #[serde(default = "default_attack_event_mode")]
    pub event_mode: String,
    #[serde(default = "default_true")]
    pub one_shot: bool,
    #[serde(default)]
    pub instant_source_time_s: Option<f64>,
}

fn default_attack_event_mode() -> String {
    "swept".into()
}
fn default_attachment_kind() -> String {
    "joint".into()
}
fn default_source_revision() -> u32 {
    1
}
fn default_sweep_spacing() -> f64 {
    0.025
}
fn default_sweep_rotation() -> f64 {
    15.0
}
fn default_sweep_substeps() -> u32 {
    64
}
fn default_sweep_implementation_status() -> String {
    "ca2_offline_sweep".into()
}
fn collision_default_max_time_step_s() -> f64 {
    default_max_time_step_s()
}
fn default_locomotion_policy() -> String {
    "full_body_override".into()
}
fn default_root_motion_policy() -> String {
    "preserve_source".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackSweepInterface {
    #[serde(default = "default_sweep_spacing")]
    pub sample_spacing_m: f64,
    #[serde(default = "default_sweep_rotation")]
    pub max_rotation_per_step_deg: f64,
    #[serde(default = "default_sweep_substeps")]
    pub max_substeps: u32,
    #[serde(default = "collision_default_max_time_step_s")]
    pub max_time_step_s: f64,
    #[serde(default)]
    pub target_mannequins: Vec<String>,
    #[serde(default)]
    pub reference_density: String,
    #[serde(default = "default_sweep_implementation_status")]
    pub implementation_status: String,
}

impl Default for AttackSweepInterface {
    fn default() -> Self {
        Self {
            sample_spacing_m: default_sweep_spacing(),
            max_rotation_per_step_deg: default_sweep_rotation(),
            max_substeps: default_sweep_substeps(),
            max_time_step_s: collision_default_max_time_step_s(),
            target_mannequins: Vec::new(),
            reference_density: String::new(),
            implementation_status: default_sweep_implementation_status(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackDefinition {
    pub schema_version: u32,
    pub attack_id: String,
    pub name: String,
    /// Versioned definition kind; CA2 offline validation definitions use
    /// `ca2_offline_collision_validation`.
    pub status: String,
    /// Source animation clip id; never modified by attack editing.
    pub source_clip_id: String,
    /// Source clip revision and canonical content fingerprint used to reject
    /// stale references after source edits.
    #[serde(default = "default_source_revision")]
    pub source_revision: u32,
    #[serde(default)]
    pub source_content_fingerprint: String,
    pub rig_id: String,
    pub source_fps: f64,
    pub source_start_s: f64,
    pub source_end_s: f64,
    pub markers: Vec<AttackRetimingMarker>,
    #[serde(default)]
    pub active_windows: Vec<AttackSourceWindow>,
    #[serde(default)]
    pub events: Vec<AttackEventMarker>,
    #[serde(default)]
    pub cancel_windows: Vec<AttackSourceWindow>,
    #[serde(default)]
    pub recovery_windows: Vec<AttackSourceWindow>,
    /// Offline CA2 collision shapes (sphere/capsule/oriented box) attached to
    /// final composed joints, sockets or equipment proxy transforms.
    #[serde(default)]
    pub collision_shapes: Vec<AttackCollisionShapeInterface>,
    #[serde(default)]
    pub sweep_interface: AttackSweepInterface,
    #[serde(default)]
    pub target_mannequin: TargetMannequinConfig,
    /// "full_body_override" or "upper_body_with_locomotion" (CA3 movement
    /// during attacks where the authored action permits it).
    #[serde(default = "default_locomotion_policy")]
    pub locomotion_policy: String,
    /// Explicit export root policy: "preserve_source" or "in_place" (strip
    /// linear root translation while preserving other joints).
    #[serde(default = "default_root_motion_policy")]
    pub root_motion_policy: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackSegmentEvaluation {
    pub index: usize,
    pub marker_id: String,
    pub label: String,
    pub role: String,
    pub source_start_s: f64,
    pub source_end_s: f64,
    pub attack_start_s: f64,
    pub attack_end_s: f64,
    pub source_span_s: f64,
    pub attack_span_s: f64,
    pub playback_speed: f64,
    pub source_start_frame: f64,
    pub source_end_frame: f64,
    pub attack_start_frame: f64,
    pub attack_end_frame: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackWindowEvaluation {
    pub id: String,
    pub label: String,
    pub source_start_s: f64,
    pub source_end_s: f64,
    pub attack_start_s: f64,
    pub attack_end_s: f64,
    pub source_start_frame: f64,
    pub source_end_frame: f64,
    pub attack_start_frame: f64,
    pub attack_end_frame: f64,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackEventEvaluation {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub one_shot: bool,
    pub payload: String,
    pub source_time_s: f64,
    pub attack_time_s: f64,
    pub source_frame: f64,
    pub attack_frame: f64,
    /// "upcoming", "at", or "past" relative to the evaluated attack time.
    pub state: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackCollisionShapeEvaluation {
    pub id: String,
    pub enabled: bool,
    pub role: String,
    pub shape_type: String,
    pub attachment_kind: String,
    pub attachment_joint: String,
    pub socket: Option<String>,
    pub local_translation: [f64; 3],
    pub local_rotation_xyzw: [f64; 4],
    pub dimensions_m: [f64; 3],
    pub event_mode: String,
    pub one_shot: bool,
    pub instant_source_time_s: Option<f64>,
    pub instant_attack_time_s: Option<f64>,
    pub windows: Vec<AttackWindowEvaluation>,
    pub world_position: Option<[f64; 3]>,
    pub world_orientation_xyzw: Option<[f64; 4]>,
    pub solver_evaluated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackEvaluation {
    pub attack_id: String,
    pub status: String,
    pub source_clip_id: String,
    pub total_duration_s: f64,
    pub baseline_duration_s: f64,
    pub attack_time_s: f64,
    pub source_time_s: f64,
    pub attack_frame: f64,
    pub source_frame: f64,
    pub source_fps: f64,
    pub segment_index: usize,
    pub segment_label: String,
    pub segment_role: String,
    pub playback_speed: f64,
    pub in_windup: bool,
    pub in_strike: bool,
    pub in_recovery: bool,
    pub can_cancel: bool,
    pub canceled: bool,
    pub events_enabled: bool,
    pub collision_eligible: bool,
    pub active_window_semantics: String,
    pub segments: Vec<AttackSegmentEvaluation>,
    pub active_windows: Vec<AttackWindowEvaluation>,
    pub cancel_windows: Vec<AttackWindowEvaluation>,
    pub recovery_windows: Vec<AttackWindowEvaluation>,
    pub events: Vec<AttackEventEvaluation>,
    pub collision_shapes: Vec<AttackCollisionShapeEvaluation>,
    pub target_mannequin: TargetMannequinConfig,
    pub target_shapes: Vec<TargetShapeEvaluation>,
    pub sweep_interface: AttackSweepInterface,
    pub collision_evaluation_implemented: bool,
}

fn f6(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.6}")
    } else {
        "nan".into()
    }
}
fn f9(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.9}")
    } else {
        "nan".into()
    }
}
fn b01(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}
fn append3(s: &mut String, v: [f64; 3]) {
    s.push_str(&format!("{},{},{}", f6(v[0]), f6(v[1]), f6(v[2])));
}
fn append4(s: &mut String, v: [f64; 4]) {
    s.push_str(&format!(
        "{},{},{},{}",
        f9(v[0]),
        f9(v[1]),
        f9(v[2]),
        f9(v[3])
    ));
}
fn append_opt3(s: &mut String, v: Option<[f64; 3]>) {
    match v {
        Some(p) => {
            s.push_str("some:");
            append3(s, p);
        }
        None => s.push_str("none"),
    }
}
fn append_opt4(s: &mut String, v: Option<[f64; 4]>) {
    match v {
        Some(p) => {
            s.push_str("some:");
            append4(s, p);
        }
        None => s.push_str("none"),
    }
}
fn interpolation_name(mode: InterpolationMode) -> &'static str {
    match mode {
        InterpolationMode::Step => "step",
        InterpolationMode::Linear => "linear",
        InterpolationMode::Smoothstep => "smoothstep",
    }
}

/// Canonical authored-clip content string shared verbatim with the browser
/// evaluator so `source_content_fingerprint` can reject stale references.
pub fn canonical_authored_source_content(meta: &AuthoredClipMeta) -> String {
    let mut s = String::from("authored_clip_v1");
    s.push_str(&format!(
        "|id={}|fps={}|dur={}|loop={}|interp={}",
        meta.clip_id,
        f6(meta.fps),
        f6(meta.duration_s),
        b01(meta.looped),
        interpolation_name(meta.default_interpolation)
    ));
    let eq = &meta.equipment;
    s.push_str("|eq:sword=");
    append3(&mut s, eq.sword_grip.local_translation);
    s.push(':');
    append4(&mut s, eq.sword_grip.local_rotation_xyzw);
    s.push_str(";shield=");
    append3(&mut s, eq.shield_grip.local_translation);
    s.push(':');
    append4(&mut s, eq.shield_grip.local_rotation_xyzw);
    s.push_str(";sf=");
    append_opt3(&mut s, eq.shield_facing_target);
    s.push_str(";sw=");
    s.push_str(b01(eq.show_sword));
    s.push_str(";sh=");
    s.push_str(b01(eq.show_shield));
    s.push_str(";br=");
    append_opt3(&mut s, eq.block_rotation_target);
    let cc = &meta.contact_correction;
    s.push_str(&format!(
        "|cc:en={};mv={};mh={};w={};n={}",
        b01(cc.enabled),
        f6(cc.max_vertical_correction_m),
        f6(cc.max_horizontal_correction_m),
        f6(cc.weight),
        cc.markers.len()
    ));
    for m in &cc.markers {
        s.push_str(&format!(
            "|m:{}:{}:{}:{}:",
            m.id,
            m.foot,
            f6(m.start_time_s),
            f6(m.end_time_s)
        ));
        append_opt3(&mut s, m.anchor_position);
        s.push_str(&format!(":{}:{}", f6(m.ground_z), f6(m.weight)));
    }
    s.push_str(&format!("|keys={}", meta.keyframes.len()));
    for k in &meta.keyframes {
        s.push_str(&format!(
            "|k:{}:{}:{}:{}:r={}",
            k.frame,
            f6(k.time_s),
            k.label,
            interpolation_name(k.interpolation),
            k.rotations.len()
        ));
        for q in &k.rotations {
            s.push(',');
            append4(&mut s, *q);
        }
        s.push_str(&format!(":t={}", k.translations.len()));
        for t in &k.translations {
            s.push(',');
            append3(&mut s, *t);
        }
        let mut keys: Vec<&String> = k.targets.keys().collect();
        keys.sort();
        s.push_str(&format!(":targets={}", keys.len()));
        for key in keys {
            let tg = &k.targets[key];
            s.push_str(&format!(
                "|tg:{}:{}:{}:",
                key,
                b01(tg.enabled),
                f6(tg.weight)
            ));
            append3(&mut s, tg.position);
            s.push(':');
            append_opt4(&mut s, tg.orientation_xyzw);
            s.push(':');
            append_opt3(&mut s, tg.facing_target);
            s.push_str(&format!(":{}", f6(tg.max_rotation_deg)));
        }
        s.push_str("|ct:");
        for (side, c) in [("left", &k.contacts.left), ("right", &k.contacts.right)] {
            s.push_str(&format!("{}={}:", side, b01(c.planted)));
            append_opt3(&mut s, c.anchor_position);
            s.push_str(&format!(":{};", f6(c.ground_z)));
        }
    }
    s
}

pub fn canonical_pose_clip_source_content(clip: &PoseClip) -> String {
    let mut s = String::from("pose_clip_v1");
    s.push_str(&format!(
        "|id={}|dur={}|jc={}|frames={}",
        clip.clip_id,
        f6(clip.duration_s),
        clip.joint_count,
        clip.frames.len()
    ));
    for f in &clip.frames {
        s.push_str(&format!(
            "|f:{}:{}:r={}",
            f6(f.time),
            interpolation_name(f.interpolation),
            f.rotations.len()
        ));
        for q in &f.rotations {
            s.push(',');
            append4(&mut s, *q);
        }
        s.push_str(&format!(":t={}", f.translations.len()));
        for t in &f.translations {
            s.push(',');
            append3(&mut s, *t);
        }
    }
    s
}

pub fn fnv1a64_hex(content: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in content.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{hash:016x}")
}

pub fn rig_content_fingerprint(rig: &RigSpec) -> String {
    use sha2::{Digest, Sha256};
    let canonical = serde_json::to_string(rig).unwrap_or_default();
    format!(
        "sha256:{}",
        hex::encode(Sha256::digest(canonical.as_bytes()))
    )
}

pub fn attack_definition_content_fingerprint(def: &AttackDefinition) -> String {
    use sha2::{Digest, Sha256};
    let canonical = serde_json::to_string(def).unwrap_or_default();
    format!(
        "sha256:{}",
        hex::encode(Sha256::digest(canonical.as_bytes()))
    )
}

pub fn source_content_fingerprint(
    clip_id: &str,
    clips: &BTreeMap<String, PoseClip>,
    authored: &BTreeMap<String, AuthoredClipMeta>,
) -> String {
    if let Some(meta) = authored.get(clip_id) {
        fnv1a64_hex(&canonical_authored_source_content(meta))
    } else if let Some(clip) = clips.get(clip_id) {
        fnv1a64_hex(&canonical_pose_clip_source_content(clip))
    } else {
        String::new()
    }
}

pub fn source_clip_revision(clip_id: &str, authored: &BTreeMap<String, AuthoredClipMeta>) -> u32 {
    authored.get(clip_id).map(|m| m.revision).unwrap_or(1)
}

impl AttackDefinition {
    pub fn retime_points(&self) -> Vec<RetimePoint> {
        self.markers
            .iter()
            .map(|m| RetimePoint {
                attack_time_s: m.attack_time_s,
                source_time_s: m.source_time_s,
            })
            .collect()
    }

    pub fn total_duration_s(&self) -> f64 {
        self.markers.last().map(|m| m.attack_time_s).unwrap_or(0.0)
    }

    fn validate_window(
        w: &AttackSourceWindow,
        source_start: f64,
        source_end: f64,
        label: &str,
    ) -> Result<(), String> {
        if w.id.is_empty() {
            return Err(format!("{label} window id must not be empty"));
        }
        if !w.source_start_s.is_finite()
            || !w.source_end_s.is_finite()
            || w.source_start_s < source_start - 1e-9
            || w.source_end_s > source_end + 1e-9
            || w.source_end_s <= w.source_start_s + 1e-9
        {
            return Err(format!(
                "{label} window '{}' source interval is invalid or outside source range",
                w.id
            ));
        }
        Ok(())
    }

    pub fn validate(
        &self,
        rig: &RigSpec,
        clips: &BTreeMap<String, PoseClip>,
        authored: &BTreeMap<String, AuthoredClipMeta>,
    ) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported attack definition schema_version {}",
                self.schema_version
            ));
        }
        if !self.attack_id.starts_with("attack_") || self.attack_id.len() <= 7 {
            return Err("attack_id must start with 'attack_'".into());
        }
        if self.status != "ca2_offline_collision_validation" {
            return Err(
                "attack definition status must be 'ca2_offline_collision_validation'".into(),
            );
        }
        if self.source_clip_id.is_empty() || !clips.contains_key(&self.source_clip_id) {
            return Err(format!(
                "attack source clip '{}' is not available",
                self.source_clip_id
            ));
        }
        if self.rig_id != rig.rig_id {
            return Err(format!(
                "attack rig_id '{}' != rig '{}'",
                self.rig_id, rig.rig_id
            ));
        }
        let expected_revision = source_clip_revision(&self.source_clip_id, authored);
        if self.source_revision == 0 || self.source_revision != expected_revision {
            return Err(format!(
                "attack source_revision {} does not match source clip revision {}",
                self.source_revision, expected_revision
            ));
        }
        let expected_fingerprint =
            source_content_fingerprint(&self.source_clip_id, clips, authored);
        if self.source_content_fingerprint.is_empty()
            || self.source_content_fingerprint != expected_fingerprint
        {
            return Err(format!(
                "attack source_content_fingerprint mismatch for '{}': expected {}",
                self.source_clip_id, expected_fingerprint
            ));
        }
        if !self.source_fps.is_finite() || self.source_fps <= 0.0 {
            return Err("attack source_fps must be positive finite".into());
        }
        if !self.source_start_s.is_finite()
            || !self.source_end_s.is_finite()
            || self.source_start_s < 0.0
            || self.source_end_s <= self.source_start_s + 1e-9
        {
            return Err("attack source interval must be finite with end > start".into());
        }
        let source_clip = clips.get(&self.source_clip_id).unwrap();
        if self.source_end_s > source_clip.duration_s + 1e-6 {
            return Err(format!(
                "attack source_end_s {:.3} exceeds source clip duration {:.3}",
                self.source_end_s, source_clip.duration_s
            ));
        }
        if self.markers.len() < 2 {
            return Err("attack definition requires at least two retiming markers".into());
        }
        let mut marker_ids = std::collections::BTreeSet::new();
        for (i, m) in self.markers.iter().enumerate() {
            if m.id.is_empty() || !marker_ids.insert(m.id.clone()) {
                return Err(format!("attack marker id at {i} empty/duplicate"));
            }
            if !m.source_time_s.is_finite()
                || !m.attack_time_s.is_finite()
                || m.source_time_s < self.source_start_s - 1e-9
                || m.source_time_s > self.source_end_s + 1e-9
            {
                return Err(format!("attack marker '{}' invalid source time", m.id));
            }
            let role_ok = matches!(
                m.role.as_str(),
                "windup" | "strike" | "recovery" | "custom" | "end"
            );
            if !role_ok {
                return Err(format!(
                    "attack marker '{}' has unknown role '{}'",
                    m.id, m.role
                ));
            }
        }
        if (self.markers[0].source_time_s - self.source_start_s).abs() > 1e-6
            || self.markers[0].attack_time_s.abs() > 1e-9
        {
            return Err("first attack marker must map source_start_s to attack time 0".into());
        }
        let last = self.markers.last().unwrap();
        if (last.source_time_s - self.source_end_s).abs() > 1e-6 {
            return Err("last attack marker must end at source_end_s".into());
        }
        if last.attack_time_s <= 1e-6 {
            return Err("attack total duration must be positive".into());
        }
        validate_retime_points(&self.retime_points())?;
        let mut window_ids = std::collections::BTreeSet::new();
        for (kind, windows) in [
            ("active", &self.active_windows),
            ("cancel", &self.cancel_windows),
            ("recovery", &self.recovery_windows),
        ] {
            for w in windows {
                if !window_ids.insert(w.id.clone()) {
                    return Err(format!("attack window id '{}' duplicate", w.id));
                }
                Self::validate_window(w, self.source_start_s, self.source_end_s, kind)?;
            }
        }
        if self.active_windows.is_empty() {
            return Err("attack definition requires at least one active attack window".into());
        }
        let mut event_ids = std::collections::BTreeSet::new();
        for ev in &self.events {
            if ev.id.is_empty() || !event_ids.insert(ev.id.clone()) {
                return Err(format!("attack event id '{}' empty/duplicate", ev.id));
            }
            if !matches!(ev.kind.as_str(), "impact" | "sound") {
                return Err(format!(
                    "attack event '{}' unknown kind '{}'",
                    ev.id, ev.kind
                ));
            }
            if ev.kind == "impact" && !ev.one_shot {
                return Err("impact event markers must be one-shot".into());
            }
            if !ev.source_time_s.is_finite()
                || ev.source_time_s < self.source_start_s - 1e-9
                || ev.source_time_s > self.source_end_s + 1e-9
            {
                return Err(format!("attack event '{}' source time out of range", ev.id));
            }
        }
        let joint_names: Vec<&str> = rig.joints.iter().map(|j| j.name.as_str()).collect();
        let socket_names: Vec<&str> = rig.sockets.iter().map(|s| s.name.as_str()).collect();
        let mut shape_ids = std::collections::BTreeSet::new();
        for sh in &self.collision_shapes {
            if sh.id.is_empty() || !shape_ids.insert(sh.id.clone()) {
                return Err(format!("collision shape id '{}' empty/duplicate", sh.id));
            }
            if !matches!(
                sh.role.as_str(),
                "attack_volume" | "hurtbox" | "block_volume" | "world_proxy"
            ) {
                return Err(format!(
                    "collision shape '{}' unknown role '{}'",
                    sh.id, sh.role
                ));
            }
            if !matches!(sh.shape_type.as_str(), "sphere" | "capsule" | "box") {
                return Err(format!(
                    "collision shape '{}' unknown shape_type '{}'",
                    sh.id, sh.shape_type
                ));
            }
            if !matches!(
                sh.attachment_kind.as_str(),
                "joint" | "socket" | "equipment_socket"
            ) {
                return Err(format!(
                    "collision shape '{}' unknown attachment_kind '{}'",
                    sh.id, sh.attachment_kind
                ));
            }
            if sh.attachment_kind == "joint" {
                if sh.attachment_joint.is_empty()
                    || !joint_names.iter().any(|n| *n == sh.attachment_joint)
                {
                    return Err(format!(
                        "collision shape '{}' attachment joint '{}' not found",
                        sh.id, sh.attachment_joint
                    ));
                }
            } else {
                let Some(sock) = sh.socket.as_deref() else {
                    return Err(format!(
                        "collision shape '{}' {} attachment requires socket",
                        sh.id, sh.attachment_kind
                    ));
                };
                if !socket_names.contains(&sock) {
                    return Err(format!(
                        "collision shape '{}' unknown socket '{}'",
                        sh.id, sock
                    ));
                }
                if !sh.attachment_joint.is_empty()
                    && !joint_names.iter().any(|n| *n == sh.attachment_joint)
                {
                    return Err(format!(
                        "collision shape '{}' attachment joint '{}' not found",
                        sh.id, sh.attachment_joint
                    ));
                }
            }
            if !matches!(sh.event_mode.as_str(), "swept" | "instant") {
                return Err(format!("collision shape '{}' unknown event_mode", sh.id));
            }
            if !sh.local_translation.iter().all(|v| v.is_finite())
                || !sh.dimensions_m.iter().all(|v| v.is_finite() && *v > 0.0)
                || !sh.local_rotation_xyzw.iter().all(|v| v.is_finite())
                || sh.local_rotation_xyzw.iter().map(|v| v * v).sum::<f64>() < 1e-12
            {
                return Err(format!(
                    "collision shape '{}' has invalid transform/dimensions",
                    sh.id
                ));
            }
            match sh.shape_type.as_str() {
                "sphere" => {
                    if sh.dimensions_m[0] <= 0.0 {
                        return Err(format!("sphere shape '{}' requires positive radius", sh.id));
                    }
                }
                "capsule" => {
                    if sh.dimensions_m[0] <= 0.0 || sh.dimensions_m[1] <= 0.0 {
                        return Err(format!(
                            "capsule shape '{}' requires positive radius and length",
                            sh.id
                        ));
                    }
                }
                "box" if sh.dimensions_m.iter().any(|v| *v <= 0.0) => {
                    return Err(format!("box shape '{}' requires positive extents", sh.id));
                }
                _ => {}
            }
            for w in &sh.source_windows {
                if !window_ids.insert(w.id.clone()) {
                    return Err(format!("attack/shape window id '{}' duplicate", w.id));
                }
                Self::validate_window(
                    w,
                    self.source_start_s,
                    self.source_end_s,
                    "collision_shape",
                )?;
            }
            if sh.event_mode == "instant" {
                if !sh.one_shot {
                    return Err(format!("instant impact shape '{}' must be one_shot", sh.id));
                }
                let Some(t) = sh.instant_source_time_s else {
                    return Err(format!(
                        "instant shape '{}' requires instant_source_time_s",
                        sh.id
                    ));
                };
                if !t.is_finite() || t < self.source_start_s - 1e-9 || t > self.source_end_s + 1e-9
                {
                    return Err(format!(
                        "instant shape '{}' instant_source_time_s out of range",
                        sh.id
                    ));
                }
                let in_active = self
                    .active_windows
                    .iter()
                    .any(|w| t >= w.source_start_s - 1e-9 && t < w.source_end_s - 1e-9);
                if !in_active {
                    return Err(format!(
                        "instant shape '{}' time is outside active attack windows",
                        sh.id
                    ));
                }
                if !sh.source_windows.is_empty()
                    && !sh
                        .source_windows
                        .iter()
                        .any(|w| t >= w.source_start_s - 1e-9 && t < w.source_end_s - 1e-9)
                {
                    return Err(format!(
                        "instant shape '{}' time is outside its source windows",
                        sh.id
                    ));
                }
            } else if sh.role == "attack_volume" && sh.source_windows.is_empty() {
                return Err(format!(
                    "swept attack volume '{}' requires at least one active source window",
                    sh.id
                ));
            }
        }
        let sw = &self.sweep_interface;
        if !sw.sample_spacing_m.is_finite()
            || sw.sample_spacing_m <= 0.0
            || !sw.max_rotation_per_step_deg.is_finite()
            || sw.max_rotation_per_step_deg <= 0.0
            || sw.max_substeps == 0
            || !sw.max_time_step_s.is_finite()
            || sw.max_time_step_s <= 0.0
        {
            return Err("sweep_interface parameters must be positive finite".into());
        }
        if !matches!(
            self.locomotion_policy.as_str(),
            "full_body_override" | "upper_body_with_locomotion"
        ) {
            return Err(format!(
                "attack locomotion_policy '{}' must be full_body_override or upper_body_with_locomotion",
                self.locomotion_policy
            ));
        }
        if !matches!(
            self.root_motion_policy.as_str(),
            "preserve_source" | "in_place"
        ) {
            return Err(format!(
                "attack root_motion_policy '{}' must be preserve_source or in_place",
                self.root_motion_policy
            ));
        }
        if sw.implementation_status != "ca2_offline_sweep" {
            return Err(
                "CA2 attack definitions must use sweep implementation_status 'ca2_offline_sweep'"
                    .into(),
            );
        }
        self.target_mannequin.validate()?;
        Ok(())
    }

    fn evaluate_windows(
        &self,
        source_windows: &[AttackSourceWindow],
        points: &[RetimePoint],
        attack_time_s: f64,
    ) -> Vec<AttackWindowEvaluation> {
        source_windows
            .iter()
            .map(|w| {
                let attack_start = source_to_retime(points, w.source_start_s);
                let attack_end = source_to_retime(points, w.source_end_s);
                let active =
                    attack_time_s >= attack_start - 1e-9 && attack_time_s < attack_end - 1e-9;
                AttackWindowEvaluation {
                    id: w.id.clone(),
                    label: w.label.clone(),
                    source_start_s: w.source_start_s,
                    source_end_s: w.source_end_s,
                    attack_start_s: attack_start,
                    attack_end_s: attack_end,
                    source_start_frame: w.source_start_s * self.source_fps,
                    source_end_frame: w.source_end_s * self.source_fps,
                    attack_start_frame: attack_start * self.source_fps,
                    attack_end_frame: attack_end * self.source_fps,
                    active,
                }
            })
            .collect()
    }

    pub fn sample_at(&self, attack_time_raw: f64) -> AttackEvaluation {
        self.sample_at_state(attack_time_raw, false)
    }

    pub fn sample_at_state(&self, attack_time_raw: f64, canceled: bool) -> AttackEvaluation {
        let total = self.total_duration_s();
        let attack_time = if attack_time_raw.is_finite() {
            attack_time_raw.clamp(0.0, total)
        } else {
            0.0
        };
        let points = self.retime_points();
        let sample = retime_sample(&points, attack_time);
        let mut segments = Vec::new();
        for i in 0..self.markers.len().saturating_sub(1) {
            let a = &self.markers[i];
            let b = &self.markers[i + 1];
            let source_span = b.source_time_s - a.source_time_s;
            let attack_span = b.attack_time_s - a.attack_time_s;
            segments.push(AttackSegmentEvaluation {
                index: i,
                marker_id: a.id.clone(),
                label: a.label.clone(),
                role: a.role.clone(),
                source_start_s: a.source_time_s,
                source_end_s: b.source_time_s,
                attack_start_s: a.attack_time_s,
                attack_end_s: b.attack_time_s,
                source_span_s: source_span,
                attack_span_s: attack_span,
                playback_speed: source_span / attack_span.max(1e-12),
                source_start_frame: a.source_time_s * self.source_fps,
                source_end_frame: b.source_time_s * self.source_fps,
                attack_start_frame: a.attack_time_s * self.source_fps,
                attack_end_frame: b.attack_time_s * self.source_fps,
            });
        }
        let seg_idx = if attack_time >= total - 1e-9 && !segments.is_empty() {
            segments.len() - 1
        } else {
            sample.segment_index.min(segments.len().saturating_sub(1))
        };
        let seg = segments.get(seg_idx).cloned();
        let segment_label = seg.as_ref().map(|x| x.label.clone()).unwrap_or_default();
        let segment_role = seg.as_ref().map(|x| x.role.clone()).unwrap_or_default();
        let playback_speed = seg.as_ref().map(|x| x.playback_speed).unwrap_or(1.0);
        let active_windows = self.evaluate_windows(&self.active_windows, &points, attack_time);
        let cancel_windows = self.evaluate_windows(&self.cancel_windows, &points, attack_time);
        let recovery_windows = self.evaluate_windows(&self.recovery_windows, &points, attack_time);
        let mut events: Vec<AttackEventEvaluation> = self
            .events
            .iter()
            .map(|ev| {
                let at = source_to_retime(&points, ev.source_time_s);
                let state = if attack_time < at - 1e-9 {
                    "upcoming"
                } else if attack_time > at + 1e-9 {
                    "past"
                } else {
                    "at"
                };
                AttackEventEvaluation {
                    id: ev.id.clone(),
                    label: ev.label.clone(),
                    kind: ev.kind.clone(),
                    one_shot: ev.one_shot,
                    payload: ev.payload.clone(),
                    source_time_s: ev.source_time_s,
                    attack_time_s: at,
                    source_frame: ev.source_time_s * self.source_fps,
                    attack_frame: at * self.source_fps,
                    state: state.into(),
                }
            })
            .collect();
        events.sort_by(|a, b| {
            a.attack_time_s
                .partial_cmp(&b.attack_time_s)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });
        let collision_shapes = self
            .collision_shapes
            .iter()
            .map(|sh| AttackCollisionShapeEvaluation {
                id: sh.id.clone(),
                enabled: sh.enabled,
                role: sh.role.clone(),
                shape_type: sh.shape_type.clone(),
                attachment_kind: sh.attachment_kind.clone(),
                attachment_joint: sh.attachment_joint.clone(),
                socket: sh.socket.clone(),
                local_translation: sh.local_translation,
                local_rotation_xyzw: quat_normalize(sh.local_rotation_xyzw),
                dimensions_m: sh.dimensions_m,
                event_mode: sh.event_mode.clone(),
                one_shot: sh.one_shot,
                instant_source_time_s: sh.instant_source_time_s,
                instant_attack_time_s: sh
                    .instant_source_time_s
                    .map(|src| source_to_retime(&points, src)),
                windows: self.evaluate_windows(&sh.source_windows, &points, attack_time),
                world_position: None,
                world_orientation_xyzw: None,
                solver_evaluated: false,
            })
            .collect();
        let in_recovery = recovery_windows.iter().any(|w| w.active) || segment_role == "recovery";
        let any_attack_volume = self
            .collision_shapes
            .iter()
            .any(|sh| sh.enabled && sh.role == "attack_volume");
        let collision_eligible =
            !canceled && active_windows.iter().any(|w| w.active) && any_attack_volume;
        let target_shapes = target_mannequin_shapes(&self.target_mannequin, attack_time);
        AttackEvaluation {
            attack_id: self.attack_id.clone(),
            status: self.status.clone(),
            source_clip_id: self.source_clip_id.clone(),
            total_duration_s: total,
            baseline_duration_s: self.source_end_s - self.source_start_s,
            attack_time_s: attack_time,
            source_time_s: sample.source_time_s,
            attack_frame: attack_time * self.source_fps,
            source_frame: sample.source_time_s * self.source_fps,
            source_fps: self.source_fps,
            segment_index: seg_idx,
            segment_label,
            segment_role: if in_recovery {
                "recovery".into()
            } else {
                segment_role
            },
            playback_speed,
            in_windup: seg.as_ref().map(|s| s.role.as_str()) == Some("windup") && !in_recovery,
            in_strike: seg.as_ref().map(|s| s.role.as_str()) == Some("strike"),
            in_recovery,
            can_cancel: cancel_windows.iter().any(|w| w.active),
            canceled,
            events_enabled: !canceled,
            collision_eligible,
            active_window_semantics: ACTIVE_WINDOW_SEMANTICS.into(),
            segments,
            active_windows,
            cancel_windows,
            recovery_windows,
            events,
            collision_shapes,
            target_mannequin: self.target_mannequin.clone(),
            target_shapes,
            sweep_interface: self.sweep_interface.clone(),
            collision_evaluation_implemented: true,
        }
    }
}

/// One-shot event markers exactly at `attack_time_s` (within 1e-9). Used at
/// playback start so an event at attack time 0 (or exact current start)
/// fires once, while scrubbing/pausing never call the emitter.
pub fn attack_events_at_time(
    def: &AttackDefinition,
    attack_time_s: f64,
) -> Vec<AttackEventEvaluation> {
    if !attack_time_s.is_finite() {
        return Vec::new();
    }
    let points = def.retime_points();
    let mut out: Vec<AttackEventEvaluation> = def
        .events
        .iter()
        .filter_map(|ev| {
            let at = source_to_retime(&points, ev.source_time_s);
            if (at - attack_time_s).abs() <= 1e-9 {
                Some(AttackEventEvaluation {
                    id: ev.id.clone(),
                    label: ev.label.clone(),
                    kind: ev.kind.clone(),
                    one_shot: ev.one_shot,
                    payload: ev.payload.clone(),
                    source_time_s: ev.source_time_s,
                    attack_time_s: at,
                    source_frame: ev.source_time_s * def.source_fps,
                    attack_frame: at * def.source_fps,
                    state: "at".into(),
                })
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| {
        a.attack_time_s
            .partial_cmp(&b.attack_time_s)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Deterministic one-shot marker crossings over a forward step `(from, to]`.
/// The upper bound is inclusive so an event at the exact end of an attack is
/// emitted when playback reaches the end; adjacent intervals `(a,b]` and
/// `(b,c]` partition without double-firing boundary events. Use the start
/// helper for an event at exact playback start; use `AttackEventLedger` to
/// suppress duplicates across overlapping/retried intervals.
pub fn attack_events_between(
    def: &AttackDefinition,
    from_attack_time_s: f64,
    to_attack_time_s: f64,
) -> Vec<AttackEventEvaluation> {
    if !from_attack_time_s.is_finite()
        || !to_attack_time_s.is_finite()
        || to_attack_time_s <= from_attack_time_s + 1e-12
    {
        return Vec::new();
    }
    let points = def.retime_points();
    let mut out: Vec<AttackEventEvaluation> = def
        .events
        .iter()
        .filter_map(|ev| {
            let at = source_to_retime(&points, ev.source_time_s);
            if at > from_attack_time_s + 1e-9 && at <= to_attack_time_s + 1e-9 {
                Some(AttackEventEvaluation {
                    id: ev.id.clone(),
                    label: ev.label.clone(),
                    kind: ev.kind.clone(),
                    one_shot: ev.one_shot,
                    payload: ev.payload.clone(),
                    source_time_s: ev.source_time_s,
                    attack_time_s: at,
                    source_frame: ev.source_time_s * def.source_fps,
                    attack_frame: at * def.source_fps,
                    state: "at".into(),
                })
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| {
        a.attack_time_s
            .partial_cmp(&b.attack_time_s)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Stateful one-shot event scheduler for an attack playback instance. Events
/// at playback start fire from `start`; subsequent forward advances fire only
/// unfired events in `(from, to]`; cancellation permanently disables future
/// emission; backward/scrub calls emit nothing.
#[derive(Clone, Debug, Default)]
pub struct AttackEventLedger {
    pub fired_ids: Vec<String>,
    pub started: bool,
    pub canceled: bool,
}

impl AttackEventLedger {
    pub fn reset(&mut self) {
        self.fired_ids.clear();
        self.started = false;
        self.canceled = false;
    }

    pub fn start(
        &mut self,
        def: &AttackDefinition,
        start_time_s: f64,
    ) -> Vec<AttackEventEvaluation> {
        self.reset();
        self.started = true;
        self.emit_at(def, attack_events_at_time(def, start_time_s))
    }

    fn emit_at(
        &mut self,
        _def: &AttackDefinition,
        candidates: Vec<AttackEventEvaluation>,
    ) -> Vec<AttackEventEvaluation> {
        let mut out = Vec::new();
        for ev in candidates {
            if !self.fired_ids.contains(&ev.id) {
                self.fired_ids.push(ev.id.clone());
                out.push(ev);
            }
        }
        out
    }

    pub fn advance(
        &mut self,
        def: &AttackDefinition,
        from_attack_time_s: f64,
        to_attack_time_s: f64,
    ) -> Vec<AttackEventEvaluation> {
        if self.canceled || !self.started {
            return Vec::new();
        }
        if !from_attack_time_s.is_finite()
            || !to_attack_time_s.is_finite()
            || to_attack_time_s <= from_attack_time_s + 1e-12
        {
            return Vec::new();
        }
        let candidates = attack_events_between(def, from_attack_time_s, to_attack_time_s);
        self.emit_at(def, candidates)
    }

    pub fn cancel(&mut self) {
        self.canceled = true;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalTemplate {
    pub family_id: String,
    pub family_label: String,
    pub status: String,
    pub mode: String,
    pub slots: Vec<DirectionalSlot>,
    pub stride_length_m: f64,
    pub cycle_duration_s: f64,
    pub recommended_speed_m_s: f64,
    pub direction_transition_ms: f64,
    pub upper_override: Option<DirectionalUpperOverride>,
    pub proxies: Vec<String>,
    pub notes: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LocomotionFamilyInfo {
    pub family_id: String,
    pub label: String,
    pub description: String,
    pub status: String,
    pub proxies: Vec<String>,
    pub notes: String,
    pub modes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StudioClipSummary {
    pub clip_key: String,
    pub label: String,
    pub kind: String,
    pub source_animation_id: String,
    pub variant: String,
    pub duration_s: f64,
    pub frame_count: usize,
    pub fps: Option<f64>,
    pub looped: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct StudioPayload {
    pub schema_version: u32,
    pub rig_id: String,
    pub scenario_id: String,
    pub name: String,
    pub joints: Vec<String>,
    pub socket_names: Vec<String>,
    pub timeline: StudioTimeline,
    pub config: CompositionConfig,
    pub clips: BTreeMap<String, PoseClip>,
    pub clip_summaries: Vec<StudioClipSummary>,
    pub event_labels: BTreeMap<String, String>,
    pub procedural_proxy: Value,
    pub suggested_screenshot_times: Value,
    pub attention: AttentionConfig,
    pub actor_facing: ActorFacingConfig,
    pub ik_contact: IkContactConfig,
    pub shield_target: ShieldTargetConfig,
    pub equipment: EquipmentConfig,
    pub contact_correction: ContactCorrectionConfig,
    pub authored_clips: BTreeMap<String, AuthoredClipMeta>,
    pub attack_definitions: BTreeMap<String, AttackDefinition>,
    pub attack_definition_id: String,
    pub directional: DirectionalLocomotionConfig,
    pub locomotion_families: Vec<LocomotionFamilyInfo>,
    pub locomotion_templates: BTreeMap<String, BTreeMap<String, DirectionalTemplate>>,
    pub directional_clip_set: Value,
    pub combat_locomotion_clip_set: Value,
}

#[derive(Clone, Debug, Deserialize)]
struct RawManualFile {
    schema_version: u32,
    clips: Vec<RawManualClip>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawManualClip {
    clip_id: String,
    name: String,
    duration_s: f64,
    frames: Vec<RawManualFrame>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawManualFrame {
    time: f64,
    #[serde(default)]
    pose: BTreeMap<String, RawManualPose>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawManualPose {
    #[serde(default)]
    euler_deg: Option<[f64; 3]>,
    #[serde(default)]
    rotation: Option<[f64; 4]>,
    #[serde(default)]
    translation: Option<[f64; 3]>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawScenario {
    schema_version: u32,
    scenario_id: String,
    name: String,
    timeline: StudioTimeline,
    locomotion: RawLocomotion,
    events: Vec<RawEvent>,
    #[serde(default)]
    procedural_proxy: Value,
    #[serde(default)]
    suggested_screenshot_times: Value,
    #[serde(default)]
    attention: AttentionConfig,
    #[serde(default)]
    actor_facing: ActorFacingConfig,
    #[serde(default)]
    ik_contact: IkContactConfig,
    #[serde(default)]
    shield_target: ShieldTargetConfig,
    #[serde(default)]
    equipment: EquipmentConfig,
    #[serde(default)]
    contact_correction: ContactCorrectionConfig,
    #[serde(default)]
    directional_locomotion: Option<RawDirectionalScenario>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawDirectionalScenario {
    #[serde(default = "default_directional_family")]
    family_id: String,
    #[serde(default = "default_directional_mode")]
    mode: String,
    #[serde(default = "default_directional_velocity")]
    velocity: [f64; 2],
    #[serde(default)]
    phase_origin_cycles: f64,
    #[serde(default)]
    velocity_keys: Vec<VelocityKey>,
    #[serde(default = "default_directional_interpolation")]
    velocity_interpolation: String,
    #[serde(default = "default_idle_blend")]
    idle_blend_speed_m_s: f64,
    #[serde(default = "default_directional_transition_ms")]
    direction_transition_ms: f64,
}

fn default_directional_family() -> String {
    "civilian".into()
}
fn default_directional_mode() -> String {
    "eight_directional".into()
}
fn default_directional_velocity() -> [f64; 2] {
    [0.0, 1.2]
}
fn default_directional_interpolation() -> String {
    "linear".into()
}
fn default_idle_blend() -> f64 {
    0.20
}
fn default_directional_transition_ms() -> f64 {
    100.0
}

#[derive(Clone, Debug, Deserialize)]
struct RawLocomotion {
    source_clip: String,
    variant: String,
    #[serde(default = "default_true")]
    looped: bool,
    #[serde(default = "default_one")]
    speed: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct RawMask {
    #[serde(default)]
    default: f64,
    #[serde(default)]
    joints: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawEvent {
    id: String,
    #[serde(default)]
    label: Option<String>,
    clip_id: String,
    start_time: f64,
    priority: i32,
    #[serde(default)]
    order: u32,
    blend_mode: BlendMode,
    #[serde(default = "default_one")]
    weight: f64,
    #[serde(default)]
    blend_in_s: f64,
    #[serde(default)]
    blend_out_s: f64,
    #[serde(default)]
    duration_s: Option<f64>,
    #[serde(default)]
    looped: bool,
    #[serde(default = "default_one")]
    speed: f64,
    mask: RawMask,
    #[serde(default)]
    interrupt_group: Option<String>,
    #[serde(default)]
    interrupt_previous: bool,
    #[serde(default)]
    interrupt_blend_s: f64,
    #[serde(default)]
    suspend_locomotion: bool,
    #[serde(default)]
    allow_constraints: bool,
}

fn default_true() -> bool {
    true
}
fn default_one() -> f64 {
    1.0
}

fn resolve_joint(rig: &RigSpec, name: &str) -> Result<usize, String> {
    let idx = rig
        .joints
        .iter()
        .position(|j| j.name == name)
        .or_else(|| {
            rig.semantic_aliases
                .get(name)
                .and_then(|n| rig.joints.iter().position(|j| &j.name == n))
        })
        .ok_or_else(|| format!("unknown joint or alias '{name}'"))?;
    Ok(idx)
}

fn normalized_animation_clip(
    rig: &RigSpec,
    clip: &AnimationClip,
) -> Result<Vec<(PoseClip, StudioClipSummary)>> {
    let n = rig.joints.len();
    let name_to_idx: BTreeMap<&str, usize> = rig
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| (j.name.as_str(), i))
        .collect();
    let mut out = Vec::new();
    let fps = clip.source.get("fps").and_then(Value::as_f64);
    for variant in &clip.variants {
        let clip_key = format!("{}__{}", clip.animation_id, variant.id);
        let mut frames = Vec::with_capacity(clip.frames.len());
        for frame in &clip.frames {
            let rs = clip
                .sample_pose(&variant.id, frame.time)
                .map_err(|e| anyhow::anyhow!(e))?;
            let mut rotations = vec![[0.0, 0.0, 0.0, 1.0]; n];
            let mut translations = vec![[0.0, 0.0, 0.0]; n];
            for (bone, entry) in &rs.pose {
                let idx = *name_to_idx.get(bone.as_str()).ok_or_else(|| {
                    anyhow::anyhow!("clip '{}' unknown joint '{bone}'", clip.animation_id)
                })?;
                rotations[idx] = quat_normalize(entry.rotation);
                translations[idx] = entry.translation;
            }
            frames.push(PoseFrame {
                time: frame.time,
                rotations,
                translations,
                interpolation: pose_compose::InterpolationMode::Linear,
            });
        }
        let pose_clip = PoseClip {
            clip_id: clip_key.clone(),
            duration_s: clip.duration_s(),
            joint_count: n,
            frames,
        };
        pose_clip.validate().map_err(|e| anyhow::anyhow!(e))?;
        let summary = StudioClipSummary {
            clip_key,
            label: format!("{} — {}", clip.name, variant.label),
            kind: if clip.rest_space_mapping["mode"] == "las_bind_local" {
                "las_bind_local"
            } else {
                "mixamo"
            }
            .into(),
            source_animation_id: clip.animation_id.clone(),
            variant: variant.id.clone(),
            duration_s: clip.duration_s(),
            frame_count: pose_clip.frames.len(),
            fps,
            looped: clip
                .loop_info
                .get("loopable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };
        out.push((pose_clip, summary));
    }
    Ok(out)
}

/// The tracked in-place walk, unchanged, for the layer model's forward gait.
pub(crate) fn tracked_walk_clip(rig: &RigSpec) -> Result<(PoseClip, String)> {
    let clip: AnimationClip =
        serde_json::from_reader(GzDecoder::new(crate::animation::ANIMATION_GZ))
            .context("invalid embedded walk")?;
    normalized_animation_clip(rig, &clip)?
        .into_iter()
        .find(|(c, _)| c.clip_id == "mixamo_walking__in_place")
        .map(|(c, s)| (c, s.label))
        .context("tracked in-place walk clip missing")
}

fn manual_clips(rig: &RigSpec) -> Result<Vec<(PoseClip, StudioClipSummary)>> {
    let raw: RawManualFile = serde_json::from_str(MANUAL_STUDIO_CLIPS_JSON)
        .context("invalid manual studio clips JSON")?;
    if raw.schema_version != 1 {
        bail!(
            "unsupported manual studio clips schema_version {}",
            raw.schema_version
        );
    }
    let n = rig.joints.len();
    let root_idx = rig
        .joints
        .iter()
        .position(|j| matches!(j.fit, crate::rig::JointFit::FixedRoot { .. }));
    let pelvis_idx = rig
        .semantic_aliases
        .get("pelvis")
        .and_then(|name| rig.joints.iter().position(|j| &j.name == name));
    let mut out = Vec::new();
    for c in raw.clips {
        let mut frames = Vec::with_capacity(c.frames.len());
        for (fi, f) in c.frames.iter().enumerate() {
            if !f.time.is_finite() || f.time < 0.0 || (fi > 0 && f.time <= c.frames[fi - 1].time) {
                bail!("manual clip '{}' invalid frame time at {fi}", c.clip_id);
            }
            let mut rotations = vec![[0.0, 0.0, 0.0, 1.0]; n];
            let mut translations = vec![[0.0, 0.0, 0.0]; n];
            for (bone, entry) in &f.pose {
                let idx = resolve_joint(rig, bone).map_err(|e| anyhow::anyhow!(e))?;
                if let Some(e) = entry.euler_deg {
                    if !e.iter().all(|v| v.is_finite()) {
                        bail!("manual clip '{}' non-finite euler on {bone}", c.clip_id);
                    }
                    rotations[idx] = quat_from_euler_deg_xyz(e[0], e[1], e[2]);
                } else if let Some(r) = entry.rotation {
                    if !r.iter().all(|v| v.is_finite()) {
                        bail!("manual clip '{}' non-finite rotation on {bone}", c.clip_id);
                    }
                    rotations[idx] = [r[0], r[1], r[2], r[3]];
                } else {
                    bail!(
                        "manual clip '{}' pose entry {bone} needs euler_deg or rotation",
                        c.clip_id
                    );
                }
                if let Some(t) = entry.translation {
                    if !t.iter().all(|v| v.is_finite()) {
                        bail!(
                            "manual clip '{}' non-finite translation on {bone}",
                            c.clip_id
                        );
                    }
                    if Some(idx) != root_idx && Some(idx) != pelvis_idx {
                        bail!(
                            "manual clip '{}' translation only allowed on root/pelvis ({bone})",
                            c.clip_id
                        );
                    }
                    translations[idx] = t;
                }
            }
            frames.push(PoseFrame {
                time: f.time,
                rotations,
                translations,
                interpolation: pose_compose::InterpolationMode::Linear,
            });
        }
        let clip = PoseClip {
            clip_id: c.clip_id.clone(),
            duration_s: c.duration_s,
            joint_count: n,
            frames,
        };
        clip.validate().map_err(|e| anyhow::anyhow!(e))?;
        let summary = StudioClipSummary {
            clip_key: c.clip_id.clone(),
            label: c.name,
            kind: "manual".into(),
            source_animation_id: c.clip_id,
            variant: "default".into(),
            duration_s: c.duration_s,
            frame_count: clip.frames.len(),
            fps: None,
            looped: false,
        };
        out.push((clip, summary));
    }
    Ok(out)
}

#[derive(Clone, Debug, Deserialize)]
struct RawDirectionalFile {
    schema_version: u32,
    clip_set_id: String,
    status: String,
    description: String,
    source_clip: String,
    source_sha256: String,
    cycle_duration_s: f64,
    stride_length_m: f64,
    reversed_phase_offset_cycles: f64,
    clips: BTreeMap<String, RawDerivedClip>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawDerivedClip {
    clip_id: String,
    direction_deg: f64,
    derivation: String,
    phase_offset_cycles: f64,
    duration_s: f64,
    joint_count: usize,
    frames: Vec<PoseFrame>,
}

struct DirectionalClipMeta {
    clip_id: String,
    direction_deg: f64,
    phase_offset_cycles: f64,
    derivation: String,
}

type DirectionalClipBundle = (
    Vec<(PoseClip, StudioClipSummary)>,
    Vec<DirectionalClipMeta>,
    Value,
);
type FamilyTemplateBundle = (
    Vec<LocomotionFamilyInfo>,
    BTreeMap<String, BTreeMap<String, DirectionalTemplate>>,
);
type FamilySpec<'a> = (
    &'a str,
    &'a str,
    &'a str,
    Option<(&'a str, Vec<f64>)>,
    Vec<&'a str>,
    BTreeMap<u32, String>,
    &'a str,
    &'a str,
    Vec<&'a str>,
);

fn load_directional_clips(rig: &RigSpec) -> Result<DirectionalClipBundle> {
    let mut decoder = GzDecoder::new(DIRECTIONAL_CLIPS_GZ);
    let mut text = String::new();
    decoder
        .read_to_string(&mut text)
        .context("decompress directional locomotion clip set")?;
    let raw: RawDirectionalFile =
        serde_json::from_str(&text).context("parse directional locomotion clip set")?;
    if raw.schema_version != 1 {
        bail!(
            "unsupported directional clip set schema_version {}",
            raw.schema_version
        );
    }
    let rig_joint_count = rig.joints.len();
    let mut clips_out = Vec::new();
    let mut meta_out = Vec::new();
    for (key, c) in &raw.clips {
        if c.clip_id != *key {
            bail!("directional clip key '{key}' != clip_id '{}'", c.clip_id);
        }
        if c.joint_count != rig_joint_count {
            bail!(
                "directional clip '{}' joint_count {} != rig {rig_joint_count}",
                c.clip_id,
                c.joint_count
            );
        }
        let pose_clip = PoseClip {
            clip_id: c.clip_id.clone(),
            duration_s: c.duration_s,
            joint_count: c.joint_count,
            frames: c.frames.clone(),
        };
        pose_clip.validate().map_err(|e| anyhow::anyhow!(e))?;
        let summary = StudioClipSummary {
            clip_key: c.clip_id.clone(),
            label: format!(
                "{} direction ({:.0}°) — derived validation cycle",
                raw.clip_set_id, c.direction_deg
            ),
            kind: "directional_derived".into(),
            source_animation_id: raw.clip_set_id.clone(),
            variant: c.derivation.clone(),
            duration_s: c.duration_s,
            frame_count: c.frames.len(),
            fps: Some(30.0),
            looped: true,
        };
        meta_out.push(DirectionalClipMeta {
            clip_id: c.clip_id.clone(),
            direction_deg: c.direction_deg,
            phase_offset_cycles: c.phase_offset_cycles,
            derivation: c.derivation.clone(),
        });
        clips_out.push((pose_clip, summary));
    }
    let meta = json!({
        "clip_set_id": raw.clip_set_id,
        "status": raw.status,
        "description": raw.description,
        "source_clip": raw.source_clip,
        "source_sha256": raw.source_sha256,
        "cycle_duration_s": raw.cycle_duration_s,
        "stride_length_m": raw.stride_length_m,
        "reversed_phase_offset_cycles": raw.reversed_phase_offset_cycles,
        "clip_count": raw.clips.len(),
        "slot_clips": meta_out.iter().map(|m| json!({
            "clip_id": m.clip_id,
            "direction_deg": m.direction_deg,
            "phase_offset_cycles": m.phase_offset_cycles,
            "derivation": m.derivation,
        })).collect::<Vec<_>>(),
    });
    Ok((clips_out, meta_out, meta))
}

#[derive(Clone, Debug, Deserialize)]
struct RawCombatLocomotionFile {
    schema_version: u32,
    clip_set_id: String,
    family_id: String,
    status: String,
    rig_id: String,
    fps: f64,
    cycle_duration_s: f64,
    stride_length_m: f64,
    recommended_speed_m_s: f64,
    direction_convention: String,
    mirror_relationship: String,
    source_provenance: Value,
    clips: Vec<AuthoredClipMeta>,
    diagnostics: Value,
    max_ik_reach_clamp_m: f64,
    notes: String,
}

type CombatLocomotionBundle = (
    Vec<(PoseClip, StudioClipSummary)>,
    Vec<AuthoredClipMeta>,
    Value,
);

fn load_combat_locomotion_clips(rig: &RigSpec) -> Result<CombatLocomotionBundle> {
    let mut decoder = GzDecoder::new(COMBAT_LOCOMOTION_GZ);
    let mut text = String::new();
    decoder
        .read_to_string(&mut text)
        .context("decompress authored combat locomotion clip set")?;
    let raw: RawCombatLocomotionFile =
        serde_json::from_str(&text).context("parse authored combat locomotion clip set")?;
    if raw.schema_version != 1 {
        bail!(
            "unsupported combat locomotion clip set schema_version {}",
            raw.schema_version
        );
    }
    if raw.rig_id != rig.rig_id {
        bail!(
            "combat locomotion rig_id '{}' does not match rig '{}'",
            raw.rig_id,
            rig.rig_id
        );
    }
    if raw.family_id != "shielded_combat" || raw.status != "original_authored_combat_locomotion_v1"
    {
        bail!("unexpected combat locomotion family/status metadata");
    }
    let n = rig.joints.len();
    let expected = [
        ("forward", COMBAT_LOCOMOTION_FWD_CLIP, 0.0_f64),
        ("right", COMBAT_LOCOMOTION_RIGHT_CLIP, 90.0),
        ("backward", COMBAT_LOCOMOTION_BACK_CLIP, 180.0),
        ("left", COMBAT_LOCOMOTION_LEFT_CLIP, 270.0),
    ];
    let mut clips_out = Vec::new();
    let mut meta_out = Vec::new();
    let mut slot_map = Vec::new();
    for (direction, clip_id, angle) in expected {
        let found = raw
            .clips
            .iter()
            .find(|c| c.clip_id == clip_id)
            .ok_or_else(|| anyhow::anyhow!("combat locomotion missing clip '{clip_id}'"))?;
        let meta = normalize_authored_meta(found.clone(), n)
            .map_err(|e| anyhow::anyhow!("combat locomotion clip '{clip_id}' invalid: {e}"))?;
        if !meta.looped
            || (meta.fps - raw.fps).abs() > 1e-9
            || (meta.duration_s - raw.cycle_duration_s).abs() > 1e-6
        {
            bail!("combat locomotion clip '{clip_id}' timing/loop metadata mismatch");
        }
        let pose_clip = meta.pose_clip(n).map_err(|e| anyhow::anyhow!(e))?;
        let mut summary = authored_clip_summary(&meta);
        summary.kind = "authored_combat_locomotion".into();
        summary.variant = format!("authored_combat_shielded_{direction}_cycle");
        clips_out.push((pose_clip, summary));
        meta_out.push(meta);
        slot_map.push(json!({
            "direction": direction,
            "direction_deg": angle,
            "clip_id": clip_id,
            "phase_offset_cycles": 0.0,
            "derivation": found_derivation(&raw.clips, clip_id),
        }));
    }
    if raw.clips.len() != 4 {
        bail!(
            "combat locomotion set must contain exactly four authored cycles, got {}",
            raw.clips.len()
        );
    }
    let metadata = json!({
        "clip_set_id": raw.clip_set_id,
        "family_id": raw.family_id,
        "status": raw.status,
        "rig_id": raw.rig_id,
        "fps": raw.fps,
        "cycle_duration_s": raw.cycle_duration_s,
        "stride_length_m": raw.stride_length_m,
        "recommended_speed_m_s": raw.recommended_speed_m_s,
        "direction_convention": raw.direction_convention,
        "mirror_relationship": raw.mirror_relationship,
        "source_provenance": raw.source_provenance,
        "diagnostics": raw.diagnostics,
        "max_ik_reach_clamp_m": raw.max_ik_reach_clamp_m,
        "slot_clips": slot_map,
        "notes": raw.notes,
    });
    Ok((clips_out, meta_out, metadata))
}

fn found_derivation(clips: &[AuthoredClipMeta], clip_id: &str) -> String {
    // The authored schema ignores unknown optional metadata; recover derivation
    // from the clip notes/ids in a deterministic way without re-parsing JSON.
    for c in clips {
        if c.clip_id == clip_id {
            if c.name.contains("left strafe") {
                return "mirrored_from_right_strafe_trajectory".into();
            }
            return "original_authored_cycle".into();
        }
    }
    String::new()
}

fn combat_stride_length_m() -> f64 {
    0.40
}
fn combat_cycle_duration_s() -> f64 {
    0.5
}

fn mask_for_joints(rig: &RigSpec, names: &[&str]) -> Vec<f64> {
    let mut mask = vec![0.0; rig.joints.len()];
    for name in names {
        if let Some(idx) = rig.joints.iter().position(|j| j.name == *name) {
            mask[idx] = 1.0;
        }
    }
    mask
}

fn build_family_templates(
    rig: &RigSpec,
    meta: &[DirectionalClipMeta],
    stride_length_m: f64,
    cycle_duration_s: f64,
    direction_transition_ms: f64,
) -> Result<FamilyTemplateBundle> {
    let slot_for =
        |angle: f64, overrides: &BTreeMap<u32, String>| -> Result<DirectionalSlot, String> {
            let key = angle.round() as u32;
            let clip_id = if let Some(id) = overrides.get(&key) {
                id.clone()
            } else {
                let a = angle.rem_euclid(360.0);
                let m = meta
                    .iter()
                    .find(|m| {
                        let d = ((m.direction_deg.rem_euclid(360.0) - a + 540.0).rem_euclid(360.0))
                            - 180.0;
                        d.abs() < 1e-6
                    })
                    .ok_or_else(|| format!("no directional clip derived for angle {angle}"))?;
                m.clip_id.clone()
            };
            let phase_offset_cycles = meta
                .iter()
                .find(|m| m.clip_id == clip_id)
                .map(|m| m.phase_offset_cycles)
                .unwrap_or(0.0);
            Ok(DirectionalSlot {
                angle_deg: angle.rem_euclid(360.0),
                clip_id,
                phase_offset_cycles,
            })
        };
    let left_arm = [
        "mixamorig:LeftShoulder",
        "mixamorig:LeftArm",
        "mixamorig:LeftForeArm",
        "mixamorig:LeftHand",
        "mixamorig:LeftHandThumb1",
        "mixamorig:LeftHandThumb2",
        "mixamorig:LeftHandThumb3",
        "mixamorig:LeftHandIndex1",
        "mixamorig:LeftHandIndex2",
        "mixamorig:LeftHandIndex3",
        "mixamorig:LeftHandMiddle1",
        "mixamorig:LeftHandMiddle2",
        "mixamorig:LeftHandMiddle3",
        "mixamorig:LeftHandRing1",
        "mixamorig:LeftHandRing2",
        "mixamorig:LeftHandRing3",
        "mixamorig:LeftHandPinky1",
        "mixamorig:LeftHandPinky2",
        "mixamorig:LeftHandPinky3",
    ];
    let right_arm = [
        "mixamorig:RightShoulder",
        "mixamorig:RightArm",
        "mixamorig:RightForeArm",
        "mixamorig:RightHand",
        "mixamorig:RightHandThumb1",
        "mixamorig:RightHandThumb2",
        "mixamorig:RightHandThumb3",
        "mixamorig:RightHandIndex1",
        "mixamorig:RightHandIndex2",
        "mixamorig:RightHandIndex3",
        "mixamorig:RightHandMiddle1",
        "mixamorig:RightHandMiddle2",
        "mixamorig:RightHandMiddle3",
        "mixamorig:RightHandRing1",
        "mixamorig:RightHandRing2",
        "mixamorig:RightHandRing3",
        "mixamorig:RightHandPinky1",
        "mixamorig:RightHandPinky2",
        "mixamorig:RightHandPinky3",
    ];
    let mut both_arm: Vec<&str> = left_arm.to_vec();
    both_arm.extend_from_slice(&right_arm);
    let families_spec: Vec<FamilySpec> = vec![
        (
            "civilian",
            "Civilian locomotion",
            "Unencumbered full-body directional locomotion family (derived validation cycles; not finished combat animation).",
            None,
            vec![],
            BTreeMap::new(),
            "Baseline phase-aligned directional blend; upper-body actions and constraints use remaining claims freely.",
            "derived_placeholder_validation",
            vec!["four_cardinal", "eight_directional"],
        ),
        (
            "shielded",
            "Shielded locomotion",
            "Directional locomotion with a left-arm shield guard hold override and procedural shield proxy.",
            Some((
                "manual_family_shield_hold_v1",
                mask_for_joints(rig, &left_arm),
            )),
            vec!["shield_proxy"],
            BTreeMap::new(),
            "Family override claims the left arm; right-hand IK, attention and upper-body actions remain available unless conflicting.",
            "derived_placeholder_validation",
            vec!["four_cardinal", "eight_directional"],
        ),
        (
            "two_handed",
            "Two-handed weapon locomotion",
            "Directional locomotion with a two-arm hold override and procedural staff proxy (validation pose, not authored combat gait).",
            Some((
                "manual_family_two_handed_hold_v1",
                mask_for_joints(rig, &both_arm),
            )),
            vec!["staff_proxy"],
            BTreeMap::new(),
            "Both arms are claimed by the two-handed family override; action layers or allow_constraints can override.",
            "derived_placeholder_validation",
            vec!["four_cardinal", "eight_directional"],
        ),
        (
            "dual_wielding",
            "Dual-wielding locomotion",
            "Directional locomotion with a dual-arm guard hold override and procedural dagger proxies.",
            Some((
                "manual_family_dual_wield_hold_v1",
                mask_for_joints(rig, &both_arm),
            )),
            vec!["dual_dagger_proxy"],
            BTreeMap::new(),
            "Both arms are claimed by the dual-wield family override; individual directional slots can be replaced by weapon-specific clips.",
            "derived_placeholder_validation",
            vec!["four_cardinal", "eight_directional"],
        ),
        (
            "shielded_combat",
            "Shielded combat locomotion (authored)",
            "Original authored four-direction shielded combat locomotion validation set: forward advance, backward retreat, left strafe and right strafe with forward combat facing, planted-foot contacts and no pelvis yaw fakery.",
            None,
            vec!["shield_proxy"],
            BTreeMap::from([
                (0_u32, COMBAT_LOCOMOTION_FWD_CLIP.to_string()),
                (90_u32, COMBAT_LOCOMOTION_RIGHT_CLIP.to_string()),
                (180_u32, COMBAT_LOCOMOTION_BACK_CLIP.to_string()),
                (270_u32, COMBAT_LOCOMOTION_LEFT_CLIP.to_string()),
            ]),
            "Authored clips are original LAS Humanoid v1 authoring using FK/IK and keyed contact metadata; no upper-body override claims, so attention/gaze, shield-hand target and weapon-hand IK stay independent. Four-cardinal blending covers arbitrary headings; no authored diagonal cycles are included initially.",
            "original_authored_combat_locomotion_v1",
            vec!["four_cardinal"],
        ),
    ];
    let mut infos = Vec::new();
    let mut templates = BTreeMap::new();
    for (fid, label, desc, override_def, proxies, overrides, notes, status, modes) in families_spec
    {
        let mut family_modes = BTreeMap::new();
        let family_stride = if fid == "shielded_combat" {
            // Combat cycles are authored at 0.40 m / 0.5 s; use clip metadata
            // from the template list rather than the derived Mixamo stride.
            combat_stride_length_m()
        } else {
            stride_length_m
        };
        let family_cycle = if fid == "shielded_combat" {
            combat_cycle_duration_s()
        } else {
            cycle_duration_s
        };
        for mode in &modes {
            let angles: Vec<f64> = match *mode {
                "four_cardinal" => vec![0.0, 90.0, 180.0, 270.0],
                "eight_directional" => vec![0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0],
                other => bail!("unknown family mode {other}"),
            };
            let slots = angles
                .iter()
                .map(|&a| slot_for(a, &overrides).map_err(|e| anyhow::anyhow!(e)))
                .collect::<Result<Vec<_>>>()?;
            let upper_override =
                override_def
                    .as_ref()
                    .map(|(clip_id, mask)| DirectionalUpperOverride {
                        clip_id: (*clip_id).to_string(),
                        mask: mask.clone(),
                        priority: 10,
                        allow_constraints: false,
                    });
            family_modes.insert(
                (*mode).to_string(),
                DirectionalTemplate {
                    family_id: fid.to_string(),
                    family_label: label.to_string(),
                    status: status.to_string(),
                    mode: (*mode).to_string(),
                    slots,
                    stride_length_m: family_stride,
                    cycle_duration_s: family_cycle,
                    recommended_speed_m_s: if family_cycle > 1e-9 {
                        family_stride / family_cycle
                    } else {
                        0.0
                    },
                    direction_transition_ms,
                    upper_override,
                    proxies: proxies.iter().map(|x| (*x).to_string()).collect(),
                    notes: notes.to_string(),
                },
            );
        }
        infos.push(LocomotionFamilyInfo {
            family_id: fid.to_string(),
            label: label.to_string(),
            description: desc.to_string(),
            status: status.to_string(),
            proxies: proxies.iter().map(|x| (*x).to_string()).collect(),
            notes: notes.to_string(),
            modes: modes.iter().map(|m| (*m).to_string()).collect(),
        });
        templates.insert(fid.to_string(), family_modes);
    }
    Ok((infos, templates))
}

fn normalize_authored_meta(
    mut meta: AuthoredClipMeta,
    joint_count: usize,
) -> Result<AuthoredClipMeta, String> {
    for k in &mut meta.keyframes {
        k.rotations = k.rotations.iter().map(|q| quat_normalize(*q)).collect();
        if k.translations.is_empty() {
            k.translations = vec![[0.0, 0.0, 0.0]; joint_count];
        }
        for t in &k.translations {
            if !t.iter().all(|v| v.is_finite()) {
                return Err("authored keyframe non-finite translation".into());
            }
        }
        for (name, target) in &mut k.targets {
            if !target.position.iter().all(|v| v.is_finite()) {
                return Err(format!("authored target '{name}' non-finite position"));
            }
            if let Some(q) = target.orientation_xyzw {
                if !q.iter().all(|v| v.is_finite()) {
                    return Err(format!("authored target '{name}' non-finite orientation"));
                }
                target.orientation_xyzw = Some(quat_normalize(q));
            }
            if let Some(f) = target.facing_target {
                if !f.iter().all(|v| v.is_finite()) {
                    return Err(format!("authored target '{name}' non-finite facing_target"));
                }
            }
        }
        for (side, contact) in [("left", &k.contacts.left), ("right", &k.contacts.right)] {
            if !contact.ground_z.is_finite() {
                return Err(format!("authored {side} contact ground_z non-finite"));
            }
            if let Some(a) = contact.anchor_position {
                if !a.iter().all(|v| v.is_finite()) {
                    return Err(format!("authored {side} contact anchor non-finite"));
                }
            }
        }
    }
    meta.equipment.sword_grip.local_rotation_xyzw =
        quat_normalize(meta.equipment.sword_grip.local_rotation_xyzw);
    meta.equipment.shield_grip.local_rotation_xyzw =
        quat_normalize(meta.equipment.shield_grip.local_rotation_xyzw);
    if !meta
        .equipment
        .sword_grip
        .local_translation
        .iter()
        .all(|v| v.is_finite())
        || !meta
            .equipment
            .shield_grip
            .local_translation
            .iter()
            .all(|v| v.is_finite())
    {
        return Err("equipment grip translation must be finite".into());
    }
    meta.validate(joint_count)?;
    Ok(meta)
}

pub fn authored_clip_summary(meta: &AuthoredClipMeta) -> StudioClipSummary {
    StudioClipSummary {
        clip_key: meta.clip_id.clone(),
        label: format!("{} · original authored", meta.name),
        kind: "authored_original".into(),
        source_animation_id: "original_authored".into(),
        variant: "authored_keyframes".into(),
        duration_s: meta.duration_s,
        frame_count: meta.keyframes.len(),
        fps: Some(meta.fps),
        looped: meta.looped,
    }
}

pub fn merge_authored_clip_into_payload(
    payload: &mut StudioPayload,
    meta: AuthoredClipMeta,
    rig_joint_count: usize,
) -> Result<(), String> {
    let meta = normalize_authored_meta(meta, rig_joint_count)?;
    let clip = meta.pose_clip(rig_joint_count)?;
    payload.clips.insert(clip.clip_id.clone(), clip);
    let summary = authored_clip_summary(&meta);
    if let Some(existing) = payload
        .clip_summaries
        .iter_mut()
        .find(|s| s.clip_key == meta.clip_id)
    {
        *existing = summary;
    } else {
        payload.clip_summaries.push(summary);
    }
    payload.authored_clips.insert(meta.clip_id.clone(), meta);
    Ok(())
}

pub fn load_tracked_authored_clip(rig_joint_count: usize) -> Result<AuthoredClipMeta, String> {
    let meta: AuthoredClipMeta = serde_json::from_str(AUTHORED_SWORD_ATTACK_JSON)
        .map_err(|e| format!("parse tracked authored sword attack: {e}"))?;
    normalize_authored_meta(meta, rig_joint_count)
}

pub fn load_authored_clips_from_dir(
    dir: &std::path::Path,
    rig_joint_count: usize,
) -> (Vec<AuthoredClipMeta>, Vec<String>) {
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (out, warnings);
    };
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    paths.sort();
    for path in paths {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                warnings.push(format!("authored clip {} unreadable: {e}", path.display()));
                continue;
            }
        };
        let meta: AuthoredClipMeta = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                warnings.push(format!("authored clip {} invalid: {e}", path.display()));
                continue;
            }
        };
        match normalize_authored_meta(meta, rig_joint_count) {
            Ok(m) => out.push(m),
            Err(e) => warnings.push(format!("authored clip {} rejected: {e}", path.display())),
        }
    }
    (out, warnings)
}

pub fn save_authored_clip_to_dir(
    dir: &std::path::Path,
    meta: AuthoredClipMeta,
    rig_joint_count: usize,
) -> Result<AuthoredClipMeta, String> {
    let meta = normalize_authored_meta(meta, rig_joint_count)?;
    if meta.clip_id.contains('/') || meta.clip_id.contains('\\') || meta.clip_id.contains("..") {
        return Err("authored clip_id contains invalid path characters".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("create authored store failed: {e}"))?;
    let path = dir.join(format!("{}.json", meta.clip_id));
    let tmp = dir.join(format!(".{}.tmp", meta.clip_id));
    let text = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("serialize authored clip failed: {e}"))?;
    std::fs::write(&tmp, format!("{text}\n"))
        .map_err(|e| format!("write authored clip temp failed: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("publish authored clip failed: {e}"))?;
    Ok(meta)
}

pub fn load_attack_definitions(
    rig: &RigSpec,
    clips: &BTreeMap<String, PoseClip>,
    authored: &BTreeMap<String, AuthoredClipMeta>,
) -> Result<(BTreeMap<String, AttackDefinition>, String)> {
    let def: AttackDefinition = serde_json::from_str(ATTACK_DEFINITIONS_JSON)
        .map_err(|e| anyhow::anyhow!("parse tracked attack definition: {e}"))?;
    def.validate(rig, clips, authored)
        .map_err(|e| anyhow::anyhow!(e))?;
    let id = def.attack_id.clone();
    let mut map = BTreeMap::new();
    map.insert(id.clone(), def);
    Ok((map, id))
}

pub fn merge_attack_definition_into_payload(
    payload: &mut StudioPayload,
    def: AttackDefinition,
    rig: &RigSpec,
) -> Result<(), String> {
    def.validate(rig, &payload.clips, &payload.authored_clips)?;
    payload.attack_definition_id = def.attack_id.clone();
    payload
        .attack_definitions
        .insert(def.attack_id.clone(), def);
    Ok(())
}

pub fn load_attack_definitions_from_dir(
    dir: &std::path::Path,
    rig: &RigSpec,
    clips: &BTreeMap<String, PoseClip>,
    authored: &BTreeMap<String, AuthoredClipMeta>,
) -> (Vec<AttackDefinition>, Vec<String>) {
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (out, warnings);
    };
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    paths.sort();
    for path in paths {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                warnings.push(format!(
                    "attack definition {} unreadable: {e}",
                    path.display()
                ));
                continue;
            }
        };
        let def: AttackDefinition = match serde_json::from_str(&text) {
            Ok(d) => d,
            Err(e) => {
                warnings.push(format!("attack definition {} invalid: {e}", path.display()));
                continue;
            }
        };
        match def.validate(rig, clips, authored) {
            Ok(()) => out.push(def),
            Err(e) => warnings.push(format!(
                "attack definition {} rejected: {e}",
                path.display()
            )),
        }
    }
    (out, warnings)
}

pub fn save_attack_definition_to_dir(
    dir: &std::path::Path,
    def: AttackDefinition,
    rig: &RigSpec,
    clips: &BTreeMap<String, PoseClip>,
    authored: &BTreeMap<String, AuthoredClipMeta>,
) -> Result<AttackDefinition, String> {
    def.validate(rig, clips, authored)?;
    if def.attack_id.contains('/') || def.attack_id.contains('\\') || def.attack_id.contains("..") {
        return Err("attack_id contains invalid path characters".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("create attack store failed: {e}"))?;
    let path = dir.join(format!("{}.json", def.attack_id));
    let tmp = dir.join(format!(".{}.tmp", def.attack_id));
    let text = serde_json::to_string_pretty(&def)
        .map_err(|e| format!("serialize attack definition failed: {e}"))?;
    std::fs::write(&tmp, format!("{text}\n"))
        .map_err(|e| format!("write attack definition temp failed: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("publish attack definition failed: {e}"))?;
    Ok(def)
}

pub fn build_studio_payload(
    rig: &RigSpec,
    animation_clips: &[AnimationClip],
) -> Result<StudioPayload> {
    let joints: Vec<String> = rig.joints.iter().map(|j| j.name.clone()).collect();
    let n = joints.len();
    let mut clips = BTreeMap::<String, PoseClip>::new();
    let mut summaries = Vec::new();
    for clip in animation_clips {
        for (pose_clip, summary) in normalized_animation_clip(rig, clip)? {
            clips.insert(pose_clip.clip_id.clone(), pose_clip);
            summaries.push(summary);
        }
    }
    for (pose_clip, summary) in manual_clips(rig)? {
        clips.insert(pose_clip.clip_id.clone(), pose_clip);
        summaries.push(summary);
    }
    let (directional_clips, directional_meta, directional_clip_set) = load_directional_clips(rig)?;
    for (pose_clip, summary) in directional_clips {
        clips.insert(pose_clip.clip_id.clone(), pose_clip);
        summaries.push(summary);
    }
    let (combat_clips, _combat_metas, combat_locomotion_clip_set) =
        load_combat_locomotion_clips(rig)?;
    for (pose_clip, summary) in combat_clips {
        clips.insert(pose_clip.clip_id.clone(), pose_clip);
        summaries.push(summary);
    }
    let authored_meta = load_tracked_authored_clip(n).map_err(|e| anyhow::anyhow!(e))?;
    let authored_pose = authored_meta.pose_clip(n).map_err(|e| anyhow::anyhow!(e))?;
    clips.insert(authored_pose.clip_id.clone(), authored_pose);
    summaries.push(authored_clip_summary(&authored_meta));
    let mut authored_clips = BTreeMap::new();
    authored_clips.insert(authored_meta.clip_id.clone(), authored_meta);
    let (attack_definitions, attack_definition_id) =
        load_attack_definitions(rig, &clips, &authored_clips)?;
    let raw: RawScenario =
        serde_json::from_str(STUDIO_DEMO_JSON).context("invalid studio demo scenario JSON")?;
    if raw.schema_version != 1 {
        bail!(
            "unsupported studio scenario schema_version {}",
            raw.schema_version
        );
    }
    let locomotion_clip_id = format!("{}__{}", raw.locomotion.source_clip, raw.locomotion.variant);
    if !clips.contains_key(&locomotion_clip_id) {
        bail!("studio scenario locomotion clip '{locomotion_clip_id}' is not available");
    }
    let mut events = Vec::with_capacity(raw.events.len());
    let mut labels = BTreeMap::new();
    for ev in &raw.events {
        if !clips.contains_key(&ev.clip_id) {
            bail!(
                "studio event '{}' references unknown clip '{}'",
                ev.id,
                ev.clip_id
            );
        }
        let mut mask = vec![ev.mask.default; n];
        for (bone, w) in &ev.mask.joints {
            let idx = resolve_joint(rig, bone).map_err(|e| anyhow::anyhow!(e))?;
            mask[idx] = *w;
        }
        labels.insert(
            ev.id.clone(),
            ev.label.clone().unwrap_or_else(|| ev.id.clone()),
        );
        events.push(LayerEvent {
            id: ev.id.clone(),
            clip_id: ev.clip_id.clone(),
            start_time: ev.start_time,
            priority: ev.priority,
            order: ev.order,
            blend_mode: ev.blend_mode,
            weight: ev.weight,
            blend_in_s: ev.blend_in_s,
            blend_out_s: ev.blend_out_s,
            duration_s: ev.duration_s,
            looped: ev.looped,
            speed: ev.speed,
            mask,
            interrupt_group: ev.interrupt_group.clone(),
            interrupt_previous: ev.interrupt_previous,
            interrupt_blend_s: ev.interrupt_blend_s,
            suspend_locomotion: ev.suspend_locomotion,
            allow_constraints: ev.allow_constraints,
            retiming: Vec::new(),
        });
    }
    let stride_length_m = directional_clip_set
        .get("stride_length_m")
        .and_then(Value::as_f64)
        .unwrap_or(1.46370554);
    let derived_cycle_duration_s = directional_clip_set
        .get("cycle_duration_s")
        .and_then(Value::as_f64)
        .unwrap_or(29.0 / 30.0);
    let (locomotion_families, locomotion_templates) = build_family_templates(
        rig,
        &directional_meta,
        stride_length_m,
        derived_cycle_duration_s,
        default_directional_transition_ms(),
    )?;
    let raw_dir = raw
        .directional_locomotion
        .clone()
        .unwrap_or(RawDirectionalScenario {
            family_id: default_directional_family(),
            mode: default_directional_mode(),
            velocity: default_directional_velocity(),
            phase_origin_cycles: 0.0,
            velocity_keys: Vec::new(),
            velocity_interpolation: default_directional_interpolation(),
            idle_blend_speed_m_s: default_idle_blend(),
            direction_transition_ms: default_directional_transition_ms(),
        });
    let family_modes = locomotion_templates
        .get(&raw_dir.family_id)
        .ok_or_else(|| anyhow::anyhow!("unknown directional family '{}'", raw_dir.family_id))?;
    let template = family_modes
        .get(&raw_dir.mode)
        .ok_or_else(|| anyhow::anyhow!("unknown directional mode '{}'", raw_dir.mode))?;
    let directional = DirectionalLocomotionConfig {
        family_id: template.family_id.clone(),
        family_label: template.family_label.clone(),
        status: template.status.clone(),
        mode: template.mode.clone(),
        slots: template.slots.clone(),
        stride_length_m: template.stride_length_m,
        phase_origin_cycles: raw_dir.phase_origin_cycles,
        velocity: raw_dir.velocity,
        velocity_keys: raw_dir.velocity_keys,
        velocity_interpolation: raw_dir.velocity_interpolation,
        idle_blend_speed_m_s: raw_dir.idle_blend_speed_m_s,
        direction_transition_ms: raw_dir.direction_transition_ms,
        movement_frame: "actor_local".into(),
        actor_yaw_deg: 0.0,
        upper_override: template.upper_override.clone(),
        proxies: template.proxies.clone(),
        notes: template.notes.clone(),
    };
    let config = CompositionConfig {
        clip_turns: BTreeMap::new(),
        joint_count: n,
        locomotion_clip_id,
        locomotion_looped: raw.locomotion.looped,
        locomotion_speed: raw.locomotion.speed,
        events,
        directional: Some(directional.clone()),
    };
    Ok(StudioPayload {
        schema_version: 1,
        rig_id: rig.rig_id.clone(),
        scenario_id: raw.scenario_id,
        name: raw.name,
        joints,
        socket_names: rig.sockets.iter().map(|s| s.name.clone()).collect(),
        timeline: raw.timeline,
        config,
        clips,
        clip_summaries: summaries,
        event_labels: labels,
        procedural_proxy: raw.procedural_proxy,
        suggested_screenshot_times: raw.suggested_screenshot_times,
        attention: raw.attention,
        actor_facing: raw.actor_facing,
        ik_contact: raw.ik_contact,
        shield_target: raw.shield_target,
        equipment: raw.equipment,
        contact_correction: raw.contact_correction,
        authored_clips,
        attack_definitions,
        attack_definition_id,
        directional,
        locomotion_families,
        locomotion_templates,
        directional_clip_set,
        combat_locomotion_clip_set,
    })
}

pub fn validate_config(
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    n: usize,
) -> Result<(), String> {
    if config.joint_count != n {
        return Err(format!(
            "config joint_count {} != rig joint_count {n}",
            config.joint_count
        ));
    }
    if !clips.contains_key(&config.locomotion_clip_id) {
        return Err(format!(
            "unknown locomotion clip '{}'",
            config.locomotion_clip_id
        ));
    }
    for ev in &config.events {
        if !clips.contains_key(&ev.clip_id) {
            return Err(format!(
                "event '{}' references unknown clip '{}'",
                ev.id, ev.clip_id
            ));
        }
        if ev.mask.len() != n {
            return Err(format!(
                "event '{}' mask length {} != {n}",
                ev.id,
                ev.mask.len()
            ));
        }
        if !ev.start_time.is_finite() {
            return Err(format!("event '{}' non-finite start_time", ev.id));
        }
    }
    if let Some(dir) = &config.directional {
        if dir.mode != "four_cardinal" && dir.mode != "eight_directional" {
            return Err(format!("unknown directional mode '{}'", dir.mode));
        }
        let expected = if dir.mode == "four_cardinal" { 4 } else { 8 };
        if dir.slots.len() != expected {
            return Err(format!(
                "directional mode '{}' requires {expected} slots",
                dir.mode
            ));
        }
        if !dir.stride_length_m.is_finite() || dir.stride_length_m <= 1e-6 {
            return Err("directional stride_length_m must be > 0".into());
        }
        for slot in &dir.slots {
            if !clips.contains_key(&slot.clip_id) {
                return Err(format!(
                    "directional slot references unknown clip '{}'",
                    slot.clip_id
                ));
            }
        }
        if let Some(ov) = &dir.upper_override {
            if ov.mask.len() != n {
                return Err(format!(
                    "directional upper override mask length {} != {n}",
                    ov.mask.len()
                ));
            }
            if !clips.contains_key(&ov.clip_id) {
                return Err(format!(
                    "directional upper override clip '{}' unknown",
                    ov.clip_id
                ));
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct StudioTimings {
    pub clip_sampling_ms: f64,
    pub pose_composition_ms: f64,
    pub constraints_ms: f64,
    pub contact_correction_ms: f64,
    pub equipment_ms: f64,
    pub rig_fit_ms: f64,
    pub fk_ms: f64,
    pub skinning_ms: f64,
    pub socket_updates_ms: f64,
    pub total_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct StudioEvaluation {
    pub timeline_time_s: f64,
    pub locomotion_time_s: f64,
    pub composed: SampledPose,
    pub claims: Vec<Option<Claim>>,
    pub active_layers: Vec<pose_compose::ActiveLayer>,
    pub conflicts: Vec<Conflict>,
    pub rig_state: RigState,
    pub joint_heads: Vec<[f32; 3]>,
    pub sockets: Vec<RigSocketEvaluation>,
    pub positions: Vec<f32>,
    pub modular_parts: Vec<PartEvaluation>,
    pub body_mask: crate::parts::BodyMaskEvaluation,
    pub attention: AttentionResult,
    pub actor_facing: ActorFacingResult,
    pub ik_contact: IkContactResult,
    pub shield_target: ShieldTargetResult,
    pub authored: Option<AuthoredEvaluation>,
    pub attack: Option<AttackEvaluation>,
    pub contact_correction: ContactCorrectionResult,
    pub equipment: EquipmentEvaluation,
    pub directional: Option<DirectionalLocomotionResult>,
    pub timings_ms: StudioTimings,
}

#[derive(Clone, Debug, Default)]
pub struct StudioExtras<'a> {
    pub authored_clips: Option<&'a BTreeMap<String, AuthoredClipMeta>>,
    pub contact_correction: Option<&'a ContactCorrectionConfig>,
    pub equipment: Option<&'a EquipmentConfig>,
    pub equipment_override: Option<&'a EquipmentConfig>,
    pub attack: Option<&'a AttackDefinition>,
    pub actor_facing: Option<&'a ActorFacingConfig>,
}

pub(crate) fn rig_state_from_arrays(
    rig: &RigSpec,
    rotations: &[Quat],
    translations: &[Vec3],
) -> RigState {
    let mut pose = BTreeMap::new();
    for (idx, name) in rig.joints.iter().enumerate() {
        let q = rotations[idx];
        let t = translations[idx];
        let is_identity = (q[0].abs() + q[1].abs() + q[2].abs()) < 1e-12 && q[3] > 0.0;
        let has_t = t.iter().any(|v| v.abs() > 1e-12);
        if !is_identity || has_t {
            pose.insert(
                name.name.clone(),
                RigPoseEntry {
                    rotation: q,
                    translation: t,
                },
            );
        }
    }
    RigState {
        rig_id: rig.rig_id.clone(),
        pose,
    }
}

fn fk_kinematics(
    rig: &Rig,
    fitted: &FittedRig,
    rotations: &[Quat],
    translations: &[Vec3],
) -> Result<(RigSolve, Vec<glam::DMat4>), String> {
    let state = rig_state_from_arrays(&rig.spec, rotations, translations);
    let solve = rig.solve_pose(fitted, &state)?;
    let skins: Vec<glam::DMat4> = fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    Ok((solve, skins))
}

fn joint_world_head(fitted: &FittedRig, skins: &[glam::DMat4], idx: usize) -> [f64; 3] {
    let p = skins[idx].transform_point3(fitted.joints[idx].bind_head);
    [p.x, p.y, p.z]
}

fn world_rotation_q(solve: &RigSolve, idx: usize) -> Quat {
    let (_, q, _) = solve.posed_world[idx].to_scale_rotation_translation();
    quat_normalize([q.x, q.y, q.z, q.w])
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn norm3(v: [f64; 3]) -> [f64; 3] {
    let len = dist3(v, [0.0, 0.0, 0.0]);
    if len < 1e-15 {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

fn attention_target_raw(
    cfg: &AttentionConfig,
    wrapped_time: f64,
    timeline_duration_s: f64,
    timeline_looped: bool,
) -> [f64; 3] {
    let sample_t = timeline_time(
        wrapped_time - cfg.reaction_delay_s.max(0.0),
        timeline_duration_s,
        timeline_looped,
    );
    if cfg.auto_orbit && cfg.orbit_period_s.abs() > 1e-6 {
        let angle = std::f64::consts::TAU * sample_t / cfg.orbit_period_s;
        [
            cfg.target[0] + cfg.orbit_radius_m * angle.cos(),
            cfg.target[1] + cfg.orbit_radius_m * angle.sin(),
            cfg.target[2],
        ]
    } else {
        cfg.target
    }
}

/// Deterministic target-track smoothing. This is a pure function of timeline
/// time: an exponential moving average over fixed lookback samples of the raw
/// target track (delay + orbit). Static targets are unchanged, while moving
/// targets gain natural lag without stateful per-frame history.
fn attention_target_position(
    cfg: &AttentionConfig,
    wrapped_time: f64,
    timeline_duration_s: f64,
    timeline_looped: bool,
) -> ([f64; 3], [f64; 3], bool) {
    let raw = attention_target_raw(cfg, wrapped_time, timeline_duration_s, timeline_looped);
    // Static world targets are invariant under target-track smoothing.
    if !cfg.enabled || cfg.smoothing_tau_s <= 1e-9 || !cfg.auto_orbit {
        return (raw, raw, false);
    }
    let tau = cfg.smoothing_tau_s.clamp(1e-4, 4.0);
    let n = cfg.smoothing_samples.clamp(2, 64) as usize;
    let lookback = 4.0 * tau;
    let step = lookback / (n - 1) as f64;
    let mut acc = [0.0_f64; 3];
    let mut wsum = 0.0_f64;
    for k in 0..n {
        let age = k as f64 * step;
        let w = (-age / tau).exp();
        let p = attention_target_raw(
            cfg,
            wrapped_time - age,
            timeline_duration_s,
            timeline_looped,
        );
        for c in 0..3 {
            acc[c] += p[c] * w;
        }
        wsum += w;
    }
    let smoothed = [acc[0] / wsum, acc[1] / wsum, acc[2] / wsum];
    (smoothed, raw, true)
}

#[allow(clippy::too_many_arguments)]
fn apply_attention_solver(
    rig: &Rig,
    fitted: &FittedRig,
    cfg: &AttentionConfig,
    actor: &ActorFacingResult,
    claims: &[Option<Claim>],
    wrapped_time: f64,
    timeline_duration_s: f64,
    timeline_looped: bool,
    rotations: &mut [Quat],
    translations: &mut [Vec3],
) -> Result<AttentionResult, String> {
    let (target, source_target, smoothing_applied) =
        attention_target_position(cfg, wrapped_time, timeline_duration_s, timeline_looped);
    let mut result = AttentionResult {
        enabled: cfg.enabled,
        profile: cfg.profile.clone(),
        available: true,
        target_position: target,
        source_target_position: source_target,
        smoothing_tau_s: cfg.smoothing_tau_s,
        smoothing_applied,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        raw_angle_deg: 0.0,
        clamped_to_cone: false,
        clamped_to_limits: false,
        deadzone: false,
        applied_joints: Vec::new(),
        skipped_claimed_joints: Vec::new(),
        note: String::new(),
    };
    if !cfg.enabled {
        result.note = "attention disabled".into();
        return Ok(result);
    }
    let chain: &[(&str, f64)] = match cfg.profile.as_str() {
        "upper_body" => &[
            ("mixamorig:Spine1", 0.12),
            ("mixamorig:Spine2", 0.18),
            ("mixamorig:Neck", 0.25),
            ("mixamorig:Head", 0.45),
        ],
        "head_neck" => &[("mixamorig:Neck", 0.35), ("mixamorig:Head", 0.65)],
        "eyes_only" => {
            result.available = false;
            result.note = "eye-only profile unavailable: LAS Humanoid v1 has no eye bones; use head_neck or upper_body".into();
            return Ok(result);
        }
        other => return Err(format!("unknown attention profile '{other}'")),
    };
    let head_idx = *rig
        .joint_by_name
        .get("mixamorig:Head")
        .ok_or_else(|| "rig missing mixamorig:Head for attention".to_string())?;
    let (mut solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    let head_pos = joint_world_head(fitted, &skins, head_idx);
    // Aim in actor-local anatomical space; the later actor transform carries
    // the resulting head orientation into world space without double rotation.
    let local_target = actor.world_to_local_point(target);
    let direction = [
        local_target[0] - head_pos[0],
        local_target[1] - head_pos[1],
        local_target[2] - head_pos[2],
    ];
    let aim = aim_yaw_pitch(
        direction,
        cfg.deadzone_deg,
        cfg.cone_half_angle_deg,
        cfg.max_yaw_deg,
        cfg.max_pitch_deg,
    );
    result.yaw_deg = aim.yaw_rad.to_degrees();
    result.pitch_deg = aim.pitch_rad.to_degrees();
    result.raw_angle_deg = aim.raw_angle_rad.to_degrees();
    result.clamped_to_cone = aim.clamped_to_cone;
    result.clamped_to_limits = aim.clamped_to_limits;
    result.deadzone = aim.deadzone;
    if !aim.valid {
        result.note = "target coincides with head pivot; neutral".into();
        return Ok(result);
    }
    if aim.deadzone {
        result.note = "target inside dead zone; neutral".into();
        return Ok(result);
    }
    let q_total = world_aim_quat(aim.yaw_rad, aim.pitch_rad);
    for (name, weight) in chain {
        let idx = *rig
            .joint_by_name
            .get(*name)
            .ok_or_else(|| format!("rig missing attention joint {name}"))?;
        if let Some(claim) = &claims[idx] {
            if !claim.allow_constraints {
                result.skipped_claimed_joints.push((*name).to_string());
                continue;
            }
        }
        let world_q = world_rotation_q(&solve, idx);
        let world_delta = quat_slerp(IDENTITY_Q, q_total, *weight);
        rotations[idx] = apply_world_delta_to_local(rotations[idx], world_q, world_delta);
        result.applied_joints.push((*name).to_string());
        let (new_solve, _) = fk_kinematics(rig, fitted, rotations, translations)?;
        solve = new_solve;
    }
    if result.skipped_claimed_joints.is_empty() {
        result.note = if result.clamped_to_cone || result.clamped_to_limits {
            "aimed with cone/limit clamp".into()
        } else {
            "aimed".into()
        };
    } else {
        result.note = format!(
            "partial aim: {} claimed joints skipped",
            result.skipped_claimed_joints.len()
        );
    }
    Ok(result)
}

fn quat_angle_deg(a: Quat, b: Quat) -> f64 {
    let an = quat_normalize(a);
    let bn = quat_normalize(b);
    let dot = (an[0] * bn[0] + an[1] * bn[1] + an[2] * bn[2] + an[3] * bn[3])
        .abs()
        .clamp(0.0, 1.0);
    2.0 * dot.acos().to_degrees()
}

fn rotate_vec_by_quat(q: Quat, v: [f64; 3]) -> [f64; 3] {
    let qn = quat_normalize(q);
    let (ux, uy, uz, w) = (qn[0], qn[1], qn[2], qn[3]);
    let cx = uy * v[2] - uz * v[1];
    let cy = uz * v[0] - ux * v[2];
    let cz = ux * v[1] - uy * v[0];
    let ccx = uy * cz - uz * cy;
    let ccy = uz * cx - ux * cz;
    let ccz = ux * cy - uy * cx;
    [
        v[0] + 2.0 * (w * cx + ccx),
        v[1] + 2.0 * (w * cy + ccy),
        v[2] + 2.0 * (w * cz + ccz),
    ]
}

fn shortest_quat(q: Quat) -> Quat {
    let qn = quat_normalize(q);
    if qn[3] < 0.0 {
        [-qn[0], -qn[1], -qn[2], -qn[3]]
    } else {
        qn
    }
}

fn clamp_quat_angle(q: Quat, max_deg: f64) -> (Quat, bool) {
    let qs = shortest_quat(q);
    let angle = 2.0 * qs[3].clamp(-1.0, 1.0).acos();
    let max_rad = max_deg.clamp(0.0, 180.0).to_radians();
    if angle > max_rad + 1e-12 && angle > 1e-12 {
        let t = max_rad / angle;
        (quat_slerp(IDENTITY_Q, qs, t), true)
    } else {
        (qs, false)
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_ik_solver(
    rig: &Rig,
    fitted: &FittedRig,
    cfg: &IkContactConfig,
    actor: &ActorFacingResult,
    target_in_actor_local: bool,
    claims: &[Option<Claim>],
    rotations: &mut [Quat],
    translations: &mut [Vec3],
) -> Result<IkContactResult, String> {
    let mut result = IkContactResult {
        enabled: cfg.enabled,
        available: true,
        chain: cfg.chain.clone(),
        target_mode: cfg.target_mode.clone(),
        anchor_parent: None,
        target_position: None,
        wrist_position: None,
        target_error_m: None,
        reachable: None,
        clamped: None,
        target_orientation_xyzw: None,
        wrist_orientation_xyzw: None,
        rotational_error_deg: None,
        rotation_applied: false,
        rotation_clamped: None,
        applied_joints: Vec::new(),
        skipped_claimed_joints: Vec::new(),
        note: String::new(),
    };
    if !cfg.enabled {
        result.note = "IK contact disabled".into();
        return Ok(result);
    }
    let (upper_name, fore_name, hand_name) = match cfg.chain.as_str() {
        "right_arm" => (
            "mixamorig:RightArm",
            "mixamorig:RightForeArm",
            "mixamorig:RightHand",
        ),
        "left_arm" => (
            "mixamorig:LeftArm",
            "mixamorig:LeftForeArm",
            "mixamorig:LeftHand",
        ),
        other => return Err(format!("unknown IK contact chain '{other}'")),
    };
    let upper_idx = *rig
        .joint_by_name
        .get(upper_name)
        .ok_or_else(|| format!("rig missing IK joint {upper_name}"))?;
    let fore_idx = *rig
        .joint_by_name
        .get(fore_name)
        .ok_or_else(|| format!("rig missing IK joint {fore_name}"))?;
    let hand_idx = *rig
        .joint_by_name
        .get(hand_name)
        .ok_or_else(|| format!("rig missing IK joint {hand_name}"))?;
    for (name, idx) in [
        (upper_name, upper_idx),
        (fore_name, fore_idx),
        (hand_name, hand_idx),
    ] {
        if let Some(claim) = &claims[idx] {
            if !claim.allow_constraints {
                result.skipped_claimed_joints.push(name.to_string());
            }
        }
    }
    if !result.skipped_claimed_joints.is_empty() {
        result.note = "claimed action bones block IK contact".into();
        return Ok(result);
    }
    let (mut solve, mut skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    let target = if cfg.target_mode == "head_relative" {
        let parent_idx = rig.resolve_joint_query(&cfg.anchor_parent)?;
        result.anchor_parent = Some(rig.spec.joints[parent_idx].name.clone());
        let bh = fitted.joints[parent_idx].bind_head;
        let rest_point = glam::DVec3::new(
            bh.x + cfg.local_offset[0],
            bh.y + cfg.local_offset[1],
            bh.z + cfg.local_offset[2],
        );
        let p = skins[parent_idx].transform_point3(rest_point);
        [p.x, p.y, p.z]
    } else if cfg.target_mode == "world" {
        if target_in_actor_local {
            cfg.world_target
        } else {
            actor.world_to_local_point(cfg.world_target)
        }
    } else {
        return Err(format!("unknown IK target_mode '{}'", cfg.target_mode));
    };
    let root = joint_world_head(fitted, &skins, upper_idx);
    let elbow = joint_world_head(fitted, &skins, fore_idx);
    let wrist = joint_world_head(fitted, &skins, hand_idx);
    let l1 = dist3(root, elbow);
    let l2 = dist3(elbow, wrist);
    if l1 < 1e-6 || l2 < 1e-6 {
        result.available = false;
        result.note = "degenerate IK bone length".into();
        return Ok(result);
    }
    let pole = [elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]];
    let sol = two_bone_ik(root, target, pole, l1, l2);
    let weight = cfg.weight.clamp(0.0, 1.0);
    if weight > 1e-9 {
        let cur_upper = norm3([elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]]);
        let des_upper = norm3([
            sol.elbow[0] - root[0],
            sol.elbow[1] - root[1],
            sol.elbow[2] - root[2],
        ]);
        let q1 = quat_slerp(
            IDENTITY_Q,
            quat_rotation_between(cur_upper, des_upper),
            weight,
        );
        let world_q = world_rotation_q(&solve, upper_idx);
        rotations[upper_idx] = apply_world_delta_to_local(rotations[upper_idx], world_q, q1);
        result.applied_joints.push(upper_name.to_string());
        (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
        let root2 = joint_world_head(fitted, &skins, fore_idx);
        let wrist2 = joint_world_head(fitted, &skins, hand_idx);
        let cur_fore = norm3([
            wrist2[0] - root2[0],
            wrist2[1] - root2[1],
            wrist2[2] - root2[2],
        ]);
        let des_fore = norm3([
            sol.wrist[0] - sol.elbow[0],
            sol.wrist[1] - sol.elbow[1],
            sol.wrist[2] - sol.elbow[2],
        ]);
        let q2 = quat_slerp(
            IDENTITY_Q,
            quat_rotation_between(cur_fore, des_fore),
            weight,
        );
        let world_q2 = world_rotation_q(&solve, fore_idx);
        rotations[fore_idx] = apply_world_delta_to_local(rotations[fore_idx], world_q2, q2);
        result.applied_joints.push(fore_name.to_string());
        (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    }
    if let Some(target_q_raw) = cfg.target_orientation_xyzw {
        let target_q_world = shortest_quat(target_q_raw);
        let target_q = if target_in_actor_local {
            target_q_world
        } else {
            actor.world_to_local_quat(target_q_world)
        };
        result.target_orientation_xyzw = Some(if target_in_actor_local {
            actor.local_to_world_quat(target_q_world)
        } else {
            target_q_world
        });
        let rot_w = cfg.rotation_weight.clamp(0.0, 1.0);
        if rot_w > 1e-9 {
            let cur_hand_world = world_rotation_q(&solve, hand_idx);
            let raw_delta = quat_mul(target_q, quat_inv(cur_hand_world));
            let (clamped_delta, clamped_rot) = clamp_quat_angle(raw_delta, cfg.max_rotation_deg);
            let applied_delta = quat_slerp(IDENTITY_Q, clamped_delta, rot_w);
            rotations[hand_idx] =
                apply_world_delta_to_local(rotations[hand_idx], cur_hand_world, applied_delta);
            if !result.applied_joints.iter().any(|n| n == hand_name) {
                result.applied_joints.push(hand_name.to_string());
            }
            result.rotation_applied = true;
            result.rotation_clamped = Some(clamped_rot);
            (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
        }
        let final_hand_q = world_rotation_q(&solve, hand_idx);
        // Rotation angle is invariant across the rigid actor yaw transform.
        result.rotational_error_deg = Some(quat_angle_deg(final_hand_q, target_q));
        result.wrist_orientation_xyzw = Some(actor.local_to_world_quat(final_hand_q));
    } else {
        result.wrist_orientation_xyzw =
            Some(actor.local_to_world_quat(world_rotation_q(&solve, hand_idx)));
    }
    let final_wrist = joint_world_head(fitted, &skins, hand_idx);
    let err = dist3(final_wrist, target);
    result.target_position = Some(actor.local_to_world_point(target));
    result.wrist_position = Some(actor.local_to_world_point(final_wrist));
    result.target_error_m = Some(err);
    result.reachable = Some(sol.reachable);
    result.clamped = Some(sol.clamped);
    result.note = if weight <= 1e-9 {
        "IK weight is zero; no change".into()
    } else if !sol.reachable {
        "target outside arm reach; clamped to reachable ray".into()
    } else if result.rotation_clamped == Some(true) {
        "IK contact solved; wrist orientation clamped".into()
    } else if result.rotation_applied {
        "IK contact solved; wrist oriented".into()
    } else {
        "IK contact solved".into()
    };
    let _ = solve;
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn apply_shield_target_solver(
    rig: &Rig,
    fitted: &FittedRig,
    cfg: &ShieldTargetConfig,
    actor: &ActorFacingResult,
    target_in_actor_local: bool,
    claims: &[Option<Claim>],
    rotations: &mut [Quat],
    translations: &mut [Vec3],
) -> Result<ShieldTargetResult, String> {
    let mut result = ShieldTargetResult {
        enabled: cfg.enabled,
        available: true,
        target_mode: cfg.target_mode.clone(),
        anchor_parent: None,
        target_position: None,
        wrist_position: None,
        target_error_m: None,
        reachable: None,
        clamped: None,
        facing_target: cfg.facing_target,
        blocking_normal: None,
        rotational_error_deg: None,
        rotation_applied: false,
        rotation_clamped: None,
        equipment_orientation_delta_xyzw: None,
        applied_joints: Vec::new(),
        skipped_claimed_joints: Vec::new(),
        note: String::new(),
    };
    if !cfg.enabled {
        result.note = "shield target disabled".into();
        return Ok(result);
    }
    let (upper_name, fore_name, hand_name) = (
        "mixamorig:LeftArm",
        "mixamorig:LeftForeArm",
        "mixamorig:LeftHand",
    );
    let upper_idx = *rig
        .joint_by_name
        .get(upper_name)
        .ok_or_else(|| format!("rig missing shield target joint {upper_name}"))?;
    let fore_idx = *rig
        .joint_by_name
        .get(fore_name)
        .ok_or_else(|| format!("rig missing shield target joint {fore_name}"))?;
    let hand_idx = *rig
        .joint_by_name
        .get(hand_name)
        .ok_or_else(|| format!("rig missing shield target joint {hand_name}"))?;
    for (name, idx) in [
        (upper_name, upper_idx),
        (fore_name, fore_idx),
        (hand_name, hand_idx),
    ] {
        if let Some(claim) = &claims[idx] {
            if !claim.allow_constraints {
                result.skipped_claimed_joints.push(name.to_string());
            }
        }
    }
    if !result.skipped_claimed_joints.is_empty() {
        result.note = "claimed action bones block shield target".into();
        return Ok(result);
    }
    let (mut solve, mut skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    let target = match cfg.target_mode.as_str() {
        "head_relative" => {
            let parent_idx = rig.resolve_joint_query(&cfg.anchor_parent)?;
            result.anchor_parent = Some(rig.spec.joints[parent_idx].name.clone());
            let bh = fitted.joints[parent_idx].bind_head;
            let rest_point = glam::DVec3::new(
                bh.x + cfg.local_offset[0],
                bh.y + cfg.local_offset[1],
                bh.z + cfg.local_offset[2],
            );
            let p = skins[parent_idx].transform_point3(rest_point);
            [p.x, p.y, p.z]
        }
        "world" => {
            if target_in_actor_local {
                cfg.world_target
            } else {
                actor.world_to_local_point(cfg.world_target)
            }
        }
        other => return Err(format!("unknown shield target_mode '{other}'")),
    };
    let root = joint_world_head(fitted, &skins, upper_idx);
    let elbow = joint_world_head(fitted, &skins, fore_idx);
    let wrist = joint_world_head(fitted, &skins, hand_idx);
    let l1 = dist3(root, elbow);
    let l2 = dist3(elbow, wrist);
    if l1 < 1e-6 || l2 < 1e-6 {
        result.available = false;
        result.note = "degenerate shield target bone length".into();
        return Ok(result);
    }
    let pole = [elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]];
    let sol = two_bone_ik(root, target, pole, l1, l2);
    let weight = cfg.weight.clamp(0.0, 1.0);
    if weight > 1e-9 {
        let cur_upper = norm3([elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]]);
        let des_upper = norm3([
            sol.elbow[0] - root[0],
            sol.elbow[1] - root[1],
            sol.elbow[2] - root[2],
        ]);
        let q1 = quat_slerp(
            IDENTITY_Q,
            quat_rotation_between(cur_upper, des_upper),
            weight,
        );
        let world_q = world_rotation_q(&solve, upper_idx);
        rotations[upper_idx] = apply_world_delta_to_local(rotations[upper_idx], world_q, q1);
        result.applied_joints.push(upper_name.to_string());
        (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
        let root2 = joint_world_head(fitted, &skins, fore_idx);
        let wrist2 = joint_world_head(fitted, &skins, hand_idx);
        let cur_fore = norm3([
            wrist2[0] - root2[0],
            wrist2[1] - root2[1],
            wrist2[2] - root2[2],
        ]);
        let des_fore = norm3([
            sol.wrist[0] - sol.elbow[0],
            sol.wrist[1] - sol.elbow[1],
            sol.wrist[2] - sol.elbow[2],
        ]);
        let q2 = quat_slerp(
            IDENTITY_Q,
            quat_rotation_between(cur_fore, des_fore),
            weight,
        );
        let world_q2 = world_rotation_q(&solve, fore_idx);
        rotations[fore_idx] = apply_world_delta_to_local(rotations[fore_idx], world_q2, q2);
        result.applied_joints.push(fore_name.to_string());
        (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    }
    // Shield blocking face is the +Z axis of socket_shield.L (forearm mount).
    // Orientation is applied as a bounded world equipment-orientation delta so
    // positional arm IK/elbow pole stay unchanged; anatomical/action claims
    // already blocked the solver above.
    let sockets = rig.evaluate_sockets(&solve);
    if let Some(shield_sock) = sockets.iter().find(|s| s.name == "socket_shield.L") {
        let current_normal = norm3(shield_sock.axes[2]);
        if let Some(face_target) = cfg.facing_target {
            let local_face = if target_in_actor_local {
                face_target
            } else {
                actor.world_to_local_point(face_target)
            };
            let to_target = [
                local_face[0] - shield_sock.position[0],
                local_face[1] - shield_sock.position[1],
                local_face[2] - shield_sock.position[2],
            ];
            let desired = norm3(to_target);
            if dist3(desired, [0.0, 0.0, 0.0]) > 1e-6 {
                let raw_delta = quat_rotation_between(current_normal, desired);
                let (clamped_delta, clamped_rot) =
                    clamp_quat_angle(raw_delta, cfg.max_rotation_deg);
                let rot_w = cfg.rotation_weight.clamp(0.0, 1.0);
                let applied_delta = quat_slerp(IDENTITY_Q, clamped_delta, rot_w);
                let final_normal = norm3(rotate_vec_by_quat(applied_delta, current_normal));
                let dot = (final_normal[0] * desired[0]
                    + final_normal[1] * desired[1]
                    + final_normal[2] * desired[2])
                    .clamp(-1.0, 1.0);
                result.facing_target = Some(if target_in_actor_local {
                    actor.local_to_world_point(face_target)
                } else {
                    face_target
                });
                result.blocking_normal = Some(actor.local_to_world_dir(final_normal));
                result.rotational_error_deg = Some(dot.acos().to_degrees());
                result.rotation_applied = rot_w > 1e-9;
                result.rotation_clamped = Some(clamped_rot);
                result.equipment_orientation_delta_xyzw =
                    Some(actor.world_delta_from_local(applied_delta));
            } else {
                result.facing_target = Some(if target_in_actor_local {
                    actor.local_to_world_point(face_target)
                } else {
                    face_target
                });
                result.blocking_normal = Some(actor.local_to_world_dir(current_normal));
            }
        } else {
            result.blocking_normal = Some(actor.local_to_world_dir(current_normal));
        }
    }
    let final_wrist = joint_world_head(fitted, &skins, hand_idx);
    let err = dist3(final_wrist, target);
    result.target_position = Some(actor.local_to_world_point(target));
    result.wrist_position = Some(actor.local_to_world_point(final_wrist));
    result.target_error_m = Some(err);
    result.reachable = Some(sol.reachable);
    result.clamped = Some(sol.clamped);
    result.note = if weight <= 1e-9 {
        "shield target weight is zero; no change".into()
    } else if !sol.reachable {
        "shield target outside arm reach; clamped to reachable ray".into()
    } else if cfg.facing_target.is_some() {
        if result.rotation_clamped == Some(true) {
            "shield target solved; facing clamped".into()
        } else {
            "shield target solved; facing oriented".into()
        }
    } else {
        "shield target solved".into()
    };
    let _ = solve;
    Ok(result)
}

#[derive(Clone, Debug)]
struct ActiveAuthored<'a> {
    event_id: String,
    meta: &'a AuthoredClipMeta,
    /// Event-local time on the retimed timeline (seconds).
    attack_time_s: f64,
    /// Raw source time after applying the event retiming map (seconds).
    source_time_s: f64,
    /// Source time clamped/looped into the authored clip for pose/tracks.
    sample_source_time_s: f64,
    playback_speed: f64,
    has_retiming: bool,
    envelope: f64,
}

#[derive(Clone, Debug)]
struct SampledAuthoredTracks {
    frame: u32,
    nearest_keyframe_frame: u32,
    label: String,
    interpolation: InterpolationMode,
    right_hand: Option<AuthoredTargetKey>,
    left_shield: Option<AuthoredTargetKey>,
    contacts: AuthoredContacts,
}

fn active_authored<'a>(
    config: &'a CompositionConfig,
    clips: &'a BTreeMap<String, PoseClip>,
    authored: &'a BTreeMap<String, AuthoredClipMeta>,
    active_layers: &[pose_compose::ActiveLayer],
    time_s: f64,
) -> Option<ActiveAuthored<'a>> {
    let mut best: Option<ActiveAuthored<'a>> = None;
    let mut best_rank: Option<(i32, u32, String)> = None;
    for ev in &config.events {
        let Some(meta) = authored.get(&ev.clip_id) else {
            continue;
        };
        let Some(layer) = active_layers.iter().find(|l| l.id == ev.id) else {
            continue;
        };
        if layer.effective_envelope <= 1e-9 {
            continue;
        }
        let clip = clips.get(&ev.clip_id)?;
        let speed = if ev.speed.is_finite() && ev.speed.abs() > 1e-9 {
            ev.speed
        } else {
            1.0
        };
        let duration = ev
            .duration_s
            .unwrap_or(clip.duration_s / speed.abs())
            .max(0.0);
        if time_s < ev.start_time - 1e-9 || time_s > ev.start_time + duration + 1e-9 {
            continue;
        }
        let attack_time = (time_s - ev.start_time) * speed;
        let has_retiming = !ev.retiming.is_empty();
        let retime = if has_retiming {
            retime_sample(&ev.retiming, attack_time)
        } else {
            RetimeSample {
                source_time_s: attack_time,
                segment_index: 0,
                source_span_s: 0.0,
                attack_span_s: 0.0,
                playback_speed: speed,
            }
        };
        let source_time = retime.source_time_s;
        let sample_source_time = if meta.looped && meta.duration_s > 1e-9 {
            source_time.rem_euclid(meta.duration_s)
        } else {
            source_time.clamp(0.0, meta.duration_s.max(0.0))
        };
        let rank = (ev.priority, ev.order, ev.id.clone());
        let replace = match &best_rank {
            None => true,
            Some(prev) => rank > *prev,
        };
        if replace {
            best_rank = Some(rank);
            best = Some(ActiveAuthored {
                event_id: ev.id.clone(),
                meta,
                attack_time_s: attack_time,
                source_time_s: source_time,
                sample_source_time_s: sample_source_time,
                playback_speed: retime.playback_speed.max(0.0),
                has_retiming,
                envelope: layer.effective_envelope,
            });
        }
    }
    best
}

fn authored_segment(meta: &AuthoredClipMeta, local_time_s: f64) -> (usize, usize, f64) {
    let frames = &meta.keyframes;
    if frames.len() <= 1 {
        return (0, 0, 0.0);
    }
    let mut t = local_time_s.clamp(0.0, meta.duration_s.max(0.0));
    if meta.looped && meta.duration_s > 0.0 {
        t = t.rem_euclid(meta.duration_s);
    }
    if t <= frames[0].time_s + 1e-8 {
        return (0, 1.min(frames.len() - 1), 0.0);
    }
    let last = frames.len() - 1;
    if t >= frames[last].time_s - 1e-8 {
        return (last, last, 0.0);
    }
    let mut idx = 0usize;
    while idx + 1 < frames.len() && frames[idx + 1].time_s <= t + 1e-8 {
        idx += 1;
    }
    let a = &frames[idx];
    let b = if idx + 1 < frames.len() {
        &frames[idx + 1]
    } else {
        a
    };
    let span = (b.time_s - a.time_s).max(1e-8);
    let raw = ((t - a.time_s) / span).clamp(0.0, 1.0);
    (
        idx,
        if idx + 1 < frames.len() { idx + 1 } else { idx },
        a.interpolation.sample_alpha(raw),
    )
}

fn sample_authored_target(
    meta: &AuthoredClipMeta,
    name: &str,
    local_time_s: f64,
) -> Option<AuthoredTargetKey> {
    let (ia, ib, alpha) = authored_segment(meta, local_time_s);
    let a = meta.keyframes[ia].targets.get(name)?;
    let b = meta.keyframes[ib].targets.get(name);
    let mut out = if let Some(b) = b {
        AuthoredTargetKey {
            enabled: a.enabled,
            weight: a.weight + (b.weight - a.weight) * alpha,
            position: lerp3(a.position, b.position, alpha),
            orientation_xyzw: match (a.orientation_xyzw, b.orientation_xyzw) {
                (Some(qa), Some(qb)) => {
                    Some(quat_slerp(quat_normalize(qa), quat_normalize(qb), alpha))
                }
                (Some(qa), None) => Some(quat_normalize(qa)),
                (None, Some(qb)) => Some(quat_normalize(qb)),
                (None, None) => None,
            },
            facing_target: match (a.facing_target, b.facing_target) {
                (Some(fa), Some(fb)) => Some(lerp3(fa, fb, alpha)),
                (Some(fa), None) => Some(fa),
                (None, Some(fb)) => Some(fb),
                (None, None) => None,
            },
            max_rotation_deg: a.max_rotation_deg,
        }
    } else {
        a.clone()
    };
    if !out.enabled {
        out.weight = 0.0;
    }
    Some(out)
}

fn sample_authored_tracks(meta: &AuthoredClipMeta, local_time_s: f64) -> SampledAuthoredTracks {
    let (ia, _, _) = authored_segment(meta, local_time_s);
    let k = &meta.keyframes[ia];
    SampledAuthoredTracks {
        frame: k.frame,
        nearest_keyframe_frame: k.frame,
        label: k.label.clone(),
        interpolation: k.interpolation,
        right_hand: sample_authored_target(meta, "right_hand", local_time_s),
        left_shield: sample_authored_target(meta, "left_shield", local_time_s),
        contacts: k.contacts.clone(),
    }
}

fn quat_from_axes(axes: &[[f64; 3]; 3]) -> Quat {
    // axes are columns of a rotation matrix.
    let m00 = axes[0][0];
    let m01 = axes[1][0];
    let m02 = axes[2][0];
    let m10 = axes[0][1];
    let m11 = axes[1][1];
    let m12 = axes[2][1];
    let m20 = axes[0][2];
    let m21 = axes[1][2];
    let m22 = axes[2][2];
    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    quat_normalize(q)
}

#[allow(clippy::too_many_arguments)]
fn equipment_proxy_result(
    name: &str,
    socket_name: &str,
    socket: &RigSocketEvaluation,
    grip: &EquipmentGrip,
    visible: bool,
    is_shield: bool,
    shield_world_delta: Option<Quat>,
    facing_target: Option<[f64; 3]>,
) -> EquipmentProxyResult {
    let socket_q = quat_from_axes(&socket.axes);
    let local_q = quat_normalize(grip.local_rotation_xyzw);
    let mut world_q = quat_mul(socket_q, local_q);
    if is_shield {
        if let Some(delta) = shield_world_delta {
            world_q = quat_mul(shortest_quat(delta), world_q);
        }
    }
    let world_q = quat_normalize(world_q);
    let offset = rotate_vec_by_quat(socket_q, grip.local_translation);
    let position = [
        socket.position[0] + offset[0],
        socket.position[1] + offset[1],
        socket.position[2] + offset[2],
    ];
    let local_forward = if is_shield {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let forward = norm3(rotate_vec_by_quat(world_q, local_forward));
    let tip = if is_shield {
        None
    } else {
        Some([
            position[0] + forward[0] * 0.86,
            position[1] + forward[1] * 0.86,
            position[2] + forward[2] * 0.86,
        ])
    };
    let facing_error_deg = if is_shield {
        facing_target.map(|target| {
            let desired = norm3([
                target[0] - position[0],
                target[1] - position[1],
                target[2] - position[2],
            ]);
            let dot = (forward[0] * desired[0] + forward[1] * desired[1] + forward[2] * desired[2])
                .clamp(-1.0, 1.0);
            dot.acos().to_degrees()
        })
    } else {
        None
    };
    EquipmentProxyResult {
        name: name.to_string(),
        socket: socket_name.to_string(),
        visible,
        grip_local_translation: grip.local_translation,
        grip_local_rotation_xyzw: local_q,
        position,
        orientation_xyzw: world_q,
        forward,
        tip,
        facing_error_deg,
    }
}

fn evaluate_equipment(
    sockets: &[RigSocketEvaluation],
    cfg: &EquipmentConfig,
    shield_world_delta: Option<Quat>,
) -> EquipmentEvaluation {
    let facing = cfg.shield_facing_target.or(cfg.block_rotation_target);
    let sword_sock = sockets.iter().find(|s| s.name == "socket_grip.R");
    let shield_sock = sockets.iter().find(|s| s.name == "socket_shield.L");
    let sword = EquipmentProxyResult {
        name: "sword_proxy".into(),
        socket: "socket_grip.R".into(),
        visible: cfg.show_sword && sword_sock.is_some(),
        grip_local_translation: cfg.sword_grip.local_translation,
        grip_local_rotation_xyzw: quat_normalize(cfg.sword_grip.local_rotation_xyzw),
        position: [0.0; 3],
        orientation_xyzw: IDENTITY_Q,
        forward: [0.0, 1.0, 0.0],
        tip: None,
        facing_error_deg: None,
    };
    let shield = EquipmentProxyResult {
        name: "shield_proxy".into(),
        socket: "socket_shield.L".into(),
        visible: cfg.show_shield && shield_sock.is_some(),
        grip_local_translation: cfg.shield_grip.local_translation,
        grip_local_rotation_xyzw: quat_normalize(cfg.shield_grip.local_rotation_xyzw),
        position: [0.0; 3],
        orientation_xyzw: IDENTITY_Q,
        forward: [0.0, 0.0, 1.0],
        tip: None,
        facing_error_deg: None,
    };
    let sword = if let Some(sock) = sword_sock {
        equipment_proxy_result(
            "sword_proxy",
            "socket_grip.R",
            sock,
            &cfg.sword_grip,
            cfg.show_sword,
            false,
            None,
            None,
        )
    } else {
        sword
    };
    let shield = if let Some(sock) = shield_sock {
        equipment_proxy_result(
            "shield_proxy",
            "socket_shield.L",
            sock,
            &cfg.shield_grip,
            cfg.show_shield,
            true,
            shield_world_delta,
            facing,
        )
    } else {
        shield
    };
    EquipmentEvaluation {
        sword,
        shield,
        shield_facing_target: facing,
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_contact_correction_solver(
    rig: &Rig,
    fitted: &FittedRig,
    markers: &[FootContactMarker],
    cfg: &ContactCorrectionConfig,
    actor: &ActorFacingResult,
    claims: &[Option<Claim>],
    allowed_layer: Option<&str>,
    rotations: &mut [Quat],
    translations: &mut [Vec3],
) -> Result<ContactCorrectionResult, String> {
    let mut result = ContactCorrectionResult {
        enabled: cfg.enabled && !markers.is_empty(),
        applied_feet: Vec::new(),
        skipped_frames: Vec::new(),
        hips_offset_m: [0.0; 3],
        note: if !cfg.enabled {
            "contact correction disabled".into()
        } else if markers.is_empty() {
            "no active foot-contact markers".into()
        } else {
            String::new()
        },
    };
    if !cfg.enabled {
        return Ok(result);
    }
    struct ActiveContact {
        marker: FootContactMarker,
        side: String,
        up_idx: usize,
        leg_idx: usize,
        foot_idx: usize,
        toe_idx: usize,
        before_foot: [f64; 3],
        before_toe: [f64; 3],
    }
    let hips_idx = *rig
        .joint_by_name
        .get("mixamorig:Hips")
        .ok_or_else(|| "rig missing mixamorig:Hips for contact correction".to_string())?;
    let (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
    let mut active: Vec<ActiveContact> = Vec::new();
    let mut notes = Vec::new();
    for marker in markers {
        let side = marker.foot.as_str();
        let (up_name, leg_name, foot_name, toe_name) = match side {
            "left" => (
                "mixamorig:LeftUpLeg",
                "mixamorig:LeftLeg",
                "mixamorig:LeftFoot",
                "mixamorig:LeftToeBase",
            ),
            "right" => (
                "mixamorig:RightUpLeg",
                "mixamorig:RightLeg",
                "mixamorig:RightFoot",
                "mixamorig:RightToeBase",
            ),
            other => return Err(format!("unknown contact marker foot '{other}'")),
        };
        let up_idx = *rig
            .joint_by_name
            .get(up_name)
            .ok_or_else(|| format!("rig missing contact joint {up_name}"))?;
        let leg_idx = *rig
            .joint_by_name
            .get(leg_name)
            .ok_or_else(|| format!("rig missing contact joint {leg_name}"))?;
        let foot_idx = *rig
            .joint_by_name
            .get(foot_name)
            .ok_or_else(|| format!("rig missing contact joint {foot_name}"))?;
        let toe_idx = *rig
            .joint_by_name
            .get(toe_name)
            .ok_or_else(|| format!("rig missing contact joint {toe_name}"))?;
        let mut blocked_by = None;
        for idx in [up_idx, leg_idx, foot_idx] {
            if let Some(claim) = &claims[idx] {
                if !claim.allow_constraints && allowed_layer != Some(claim.layer_id.as_str()) {
                    blocked_by = Some(claim.layer_id.clone());
                    break;
                }
            }
        }
        let before_foot = joint_world_head(fitted, &skins, foot_idx);
        let before_toe = joint_world_head(fitted, &skins, toe_idx);
        if let Some(layer) = blocked_by {
            result.applied_feet.push(FootContactResult {
                foot: side.to_string(),
                marker_id: marker.id.clone(),
                ground_z: marker.ground_z,
                anchor_position: marker
                    .anchor_position
                    .map(|p| actor.local_to_world_point(p)),
                before_toe_position: actor.local_to_world_point(before_toe),
                after_toe_position: actor.local_to_world_point(before_toe),
                before_foot_position: actor.local_to_world_point(before_foot),
                after_foot_position: actor.local_to_world_point(before_foot),
                vertical_correction_m: 0.0,
                horizontal_correction_m: 0.0,
                clamped: false,
                applied: false,
                skipped_claim: Some(layer.clone()),
                applied_joints: Vec::new(),
                note: format!("claimed by {layer}; contact correction skipped"),
            });
            notes.push(format!("{side} skipped (claim {layer})"));
            continue;
        }
        active.push(ActiveContact {
            marker: marker.clone(),
            side: side.to_string(),
            up_idx,
            leg_idx,
            foot_idx,
            toe_idx,
            before_foot,
            before_toe,
        });
    }
    if active.is_empty() {
        result.note = notes.join("; ");
        return Ok(result);
    }

    // Vertical grounding is a pelvis (Hips) translation offset, not a root
    // motion change: root stays untouched, gait phase/rotations are preserved,
    // and fully extended legs cannot block the correction. The world offset is
    // converted through the fitted parent/bind rotation into the Hips local
    // translation convention.
    let mut err_sum = 0.0_f64;
    let mut w_sum = 0.0_f64;
    for a in &active {
        let w = a.marker.weight.max(0.0);
        err_sum += (a.marker.ground_z - a.before_toe[2]) * w;
        w_sum += w;
    }
    let mut dz = if w_sum > 1e-9 {
        err_sum / w_sum * cfg.weight.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let max_v = cfg.max_vertical_correction_m.max(0.0);
    let mut hips_clamped = false;
    if dz.abs() > max_v {
        dz = dz.signum() * max_v;
        hips_clamped = true;
    }
    let hips_applied = dz.abs() > 1e-9;
    if hips_applied {
        let hips_parent = fitted.joints[hips_idx].parent_index;
        let parent_q = hips_parent
            .map(|p| world_rotation_q(&solve, p))
            .unwrap_or(IDENTITY_Q);
        let (_, bind_q_raw, _) = fitted.joints[hips_idx]
            .bind_local
            .to_scale_rotation_translation();
        let bind_q = quat_normalize([bind_q_raw.x, bind_q_raw.y, bind_q_raw.z, bind_q_raw.w]);
        let total_q = quat_mul(parent_q, bind_q);
        let local_delta = rotate_vec_by_quat(quat_inv(total_q), [0.0, 0.0, dz]);
        for k in 0..3 {
            translations[hips_idx][k] += local_delta[k];
        }
        result.hips_offset_m = [0.0, 0.0, dz];
    }

    for a in active {
        let weight = (a.marker.weight * cfg.weight).clamp(0.0, 1.0);
        let mut applied_joints: Vec<String> = Vec::new();
        if hips_applied {
            applied_joints.push("mixamorig:Hips".into());
        }
        let mut clamped = hips_clamped;
        let mut after_foot = joint_world_head(fitted, &skins, a.foot_idx);
        let mut after_toe = joint_world_head(fitted, &skins, a.toe_idx);
        if let Some(anchor) = a.marker.anchor_position {
            if weight > 1e-9 {
                let (pre_solve, _) = fk_kinematics(rig, fitted, rotations, translations)?;
                let before_foot_world_q = world_rotation_q(&pre_solve, a.foot_idx);
                for _iter in 0..2 {
                    let (mut solve, mut skins) =
                        fk_kinematics(rig, fitted, rotations, translations)?;
                    let foot_pos = joint_world_head(fitted, &skins, a.foot_idx);
                    let toe_pos = joint_world_head(fitted, &skins, a.toe_idx);
                    let dx = (anchor[0] - toe_pos[0]) * weight;
                    let dy = (anchor[1] - toe_pos[1]) * weight;
                    let mag = (dx * dx + dy * dy).sqrt();
                    let max_h = cfg.max_horizontal_correction_m.max(0.0);
                    let (mut ddx, mut ddy) = (dx, dy);
                    if mag > max_h && mag > 1e-15 {
                        ddx = dx * max_h / mag;
                        ddy = dy * max_h / mag;
                        clamped = true;
                    }
                    if ddx.abs() + ddy.abs() < 1e-7 {
                        break;
                    }
                    let root = joint_world_head(fitted, &skins, a.up_idx);
                    let knee = joint_world_head(fitted, &skins, a.leg_idx);
                    let ankle = joint_world_head(fitted, &skins, a.foot_idx);
                    let l1 = dist3(root, knee);
                    let l2 = dist3(knee, ankle);
                    if l1 < 1e-6 || l2 < 1e-6 {
                        return Err("degenerate leg bone length in contact correction".into());
                    }
                    let target_ankle = [foot_pos[0] + ddx, foot_pos[1] + ddy, foot_pos[2]];
                    let pole = [knee[0] - root[0], knee[1] - root[1], knee[2] - root[2]];
                    let sol = two_bone_ik(root, target_ankle, pole, l1, l2);
                    let cur_upper =
                        norm3([knee[0] - root[0], knee[1] - root[1], knee[2] - root[2]]);
                    let des_upper = norm3([
                        sol.elbow[0] - root[0],
                        sol.elbow[1] - root[1],
                        sol.elbow[2] - root[2],
                    ]);
                    let q1 = quat_rotation_between(cur_upper, des_upper);
                    let world_q1 = world_rotation_q(&solve, a.up_idx);
                    rotations[a.up_idx] =
                        apply_world_delta_to_local(rotations[a.up_idx], world_q1, q1);
                    let up_name = rig.spec.joints[a.up_idx].name.clone();
                    if !applied_joints.iter().any(|n| n == &up_name) {
                        applied_joints.push(up_name);
                    }
                    (solve, skins) = fk_kinematics(rig, fitted, rotations, translations)?;
                    let root2 = joint_world_head(fitted, &skins, a.leg_idx);
                    let ankle2 = joint_world_head(fitted, &skins, a.foot_idx);
                    let cur_lower = norm3([
                        ankle2[0] - root2[0],
                        ankle2[1] - root2[1],
                        ankle2[2] - root2[2],
                    ]);
                    let des_lower = norm3([
                        sol.wrist[0] - sol.elbow[0],
                        sol.wrist[1] - sol.elbow[1],
                        sol.wrist[2] - sol.elbow[2],
                    ]);
                    let q2 = quat_rotation_between(cur_lower, des_lower);
                    let world_q2 = world_rotation_q(&solve, a.leg_idx);
                    rotations[a.leg_idx] =
                        apply_world_delta_to_local(rotations[a.leg_idx], world_q2, q2);
                    let leg_name = rig.spec.joints[a.leg_idx].name.clone();
                    if !applied_joints.iter().any(|n| n == &leg_name) {
                        applied_joints.push(leg_name);
                    }
                    let (post_leg_solve, _) = fk_kinematics(rig, fitted, rotations, translations)?;
                    let cur_foot_q = world_rotation_q(&post_leg_solve, a.foot_idx);
                    let restore_delta = quat_mul(before_foot_world_q, quat_inv(cur_foot_q));
                    rotations[a.foot_idx] = apply_world_delta_to_local(
                        rotations[a.foot_idx],
                        cur_foot_q,
                        restore_delta,
                    );
                    let foot_name = rig.spec.joints[a.foot_idx].name.clone();
                    if !applied_joints.iter().any(|n| n == &foot_name) {
                        applied_joints.push(foot_name);
                    }
                    let (_end_solve, end_skins) =
                        fk_kinematics(rig, fitted, rotations, translations)?;
                    after_foot = joint_world_head(fitted, &end_skins, a.foot_idx);
                    after_toe = joint_world_head(fitted, &end_skins, a.toe_idx);
                }
            }
        } else {
            let (_end_solve, end_skins) = fk_kinematics(rig, fitted, rotations, translations)?;
            after_foot = joint_world_head(fitted, &end_skins, a.foot_idx);
            after_toe = joint_world_head(fitted, &end_skins, a.toe_idx);
        }
        let vertical_correction = after_toe[2] - a.before_toe[2];
        let horizontal_correction = ((after_toe[0] - a.before_toe[0]).powi(2)
            + (after_toe[1] - a.before_toe[1]).powi(2))
        .sqrt();
        let applied = horizontal_correction > 1e-6 || vertical_correction.abs() > 1e-6;
        let note = if clamped {
            format!(
                "contact corrected/clamped; joints {}",
                applied_joints.join(", ")
            )
        } else if applied {
            format!("contact corrected; joints {}", applied_joints.join(", "))
        } else {
            "contact already on target".into()
        };
        notes.push(format!("{}: {note}", a.side));
        result.applied_feet.push(FootContactResult {
            foot: a.side.clone(),
            marker_id: a.marker.id.clone(),
            ground_z: a.marker.ground_z,
            anchor_position: a
                .marker
                .anchor_position
                .map(|p| actor.local_to_world_point(p)),
            before_toe_position: actor.local_to_world_point(a.before_toe),
            after_toe_position: actor.local_to_world_point(after_toe),
            before_foot_position: actor.local_to_world_point(a.before_foot),
            after_foot_position: actor.local_to_world_point(after_foot),
            vertical_correction_m: vertical_correction,
            horizontal_correction_m: horizontal_correction,
            clamped,
            applied,
            skipped_claim: None,
            applied_joints,
            note,
        });
    }
    if result.note.is_empty() {
        result.note = notes.join("; ");
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_studio(
    pack: &AssetPack,
    state: &CharacterState,
    clips: &BTreeMap<String, PoseClip>,
    config: &CompositionConfig,
    timeline_duration_s: f64,
    timeline_looped: bool,
    requested_time_s: f64,
    attention_override: Option<&AttentionConfig>,
    ik_override: Option<&IkContactConfig>,
    shield_override: Option<&ShieldTargetConfig>,
) -> Result<StudioEvaluation, String> {
    evaluate_studio_full(
        pack,
        state,
        clips,
        config,
        timeline_duration_s,
        timeline_looped,
        requested_time_s,
        attention_override,
        ik_override,
        shield_override,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub struct StudioPoseEvaluator {
    pub base_positions: Vec<f32>,
    pub fitted: FittedRig,
    pub rig_fit_ms: f64,
}

impl StudioPoseEvaluator {
    pub fn new(pack: &AssetPack, state: &CharacterState) -> Result<Self, String> {
        let mut base_state = state.clone();
        base_state.rig = None;
        let base_eval = evaluate(pack, &base_state)?;
        let base_positions = base_eval
            .pre_rig_positions
            .as_deref()
            .unwrap_or(&base_eval.positions)
            .to_vec();
        let t_fit = Instant::now();
        let fitted = pack.rig.fit(&base_positions)?;
        Ok(Self {
            base_positions,
            fitted,
            rig_fit_ms: t_fit.elapsed().as_secs_f64() * 1000.0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &self,
        pack: &AssetPack,
        clips: &BTreeMap<String, PoseClip>,
        config: &CompositionConfig,
        timeline_duration_s: f64,
        timeline_looped: bool,
        requested_time_s: f64,
        attention_override: Option<&AttentionConfig>,
        ik_override: Option<&IkContactConfig>,
        shield_override: Option<&ShieldTargetConfig>,
        extras: Option<&StudioExtras>,
    ) -> Result<StudioEvaluation, String> {
        let start_all = Instant::now();
        if !requested_time_s.is_finite() {
            return Err("timeline_time must be finite".into());
        }
        let n = pack.rig.spec.joints.len();
        validate_config(config, clips, n)?;
        let time_s = timeline_time(requested_time_s, timeline_duration_s, timeline_looped);
        let actor_cfg = extras.and_then(|e| e.actor_facing);
        let actor_facing = if let Some(cfg) = actor_cfg {
            evaluate_actor_facing(cfg, config, clips, time_s)?
        } else {
            ActorFacingResult::identity()
        };
        let effective_config_owned = actor_cfg.map(|cfg| {
            let mut c = config.clone();
            if let Some(dir) = c.directional.as_mut() {
                dir.actor_yaw_deg = actor_facing.yaw_deg;
                if cfg.enabled && actor_facing.mode == "travel_facing" {
                    dir.movement_frame = "world".into();
                }
            }
            c
        });
        let effective_config = effective_config_owned.as_ref().unwrap_or(config);
        let (composed, compose_timings) = compose_timed(effective_config, clips, time_s)?;
        let mut rotations = composed.pose.rotations.clone();
        let mut translations = composed.pose.translations.clone();
        let fitted = &self.fitted;
        let rig_fit_ms = self.rig_fit_ms;
        let active_authored_clip = extras
            .and_then(|e| e.authored_clips)
            .and_then(|map| active_authored(config, clips, map, &composed.active_layers, time_s));
        // Contact correction runs before IK/attention so grounded body positions are
        // used by world-space targets and equipment orientation.
        let t_contact = Instant::now();
        let base_contact = extras
            .and_then(|e| e.contact_correction)
            .cloned()
            .unwrap_or_default();
        let mut contact_cfg = base_contact.clone();
        let mut active_markers: Vec<FootContactMarker> = Vec::new();
        if base_contact.enabled {
            for m in &base_contact.markers {
                if m.start_time_s <= time_s + 1e-9 && time_s < m.end_time_s - 1e-9 {
                    active_markers.push(m.clone());
                }
            }
        }
        if let Some(active) = &active_authored_clip {
            // Authored foot-contact correction may only touch the lower body
            // when the authored layer owns it (full-body/suspending preview or
            // full-body attack). An upper-body-with-locomotion attack must not
            // overwrite hips/leg motion with its authored foot grounding.
            let owns_lower = config
                .events
                .iter()
                .find(|ev| ev.id == active.event_id)
                .is_some_and(|ev| {
                    ev.suspend_locomotion
                        || pack.rig.spec.joints.iter().enumerate().any(|(idx, j)| {
                            matches!(
                                j.name.as_str(),
                                "mixamorig:Hips"
                                    | "mixamorig:LeftUpLeg"
                                    | "mixamorig:RightUpLeg"
                                    | "mixamorig:LeftLeg"
                                    | "mixamorig:RightLeg"
                                    | "mixamorig:LeftFoot"
                                    | "mixamorig:RightFoot"
                                    | "mixamorig:LeftToeBase"
                                    | "mixamorig:RightToeBase"
                            ) && ev.mask.get(idx).is_some_and(|w| *w > 1e-9)
                        })
                });
            let contact_tracks = sample_authored_tracks(active.meta, active.sample_source_time_s);
            let meta_contact = &active.meta.contact_correction;
            if meta_contact.enabled && owns_lower {
                if base_contact.enabled {
                    contact_cfg.enabled = true;
                    contact_cfg.max_vertical_correction_m = contact_cfg
                        .max_vertical_correction_m
                        .max(meta_contact.max_vertical_correction_m);
                    contact_cfg.max_horizontal_correction_m = contact_cfg
                        .max_horizontal_correction_m
                        .max(meta_contact.max_horizontal_correction_m);
                    contact_cfg.weight = (contact_cfg.weight * meta_contact.weight).clamp(0.0, 1.0);
                } else {
                    contact_cfg = meta_contact.clone();
                }
                for (side, contact) in [
                    ("left", &contact_tracks.contacts.left),
                    ("right", &contact_tracks.contacts.right),
                ] {
                    if contact.planted {
                        active_markers.push(FootContactMarker {
                            id: format!("authored:{}:{side}", active.meta.clip_id),
                            foot: side.to_string(),
                            start_time_s: active.attack_time_s,
                            end_time_s: active.attack_time_s + 1.0,
                            anchor_position: contact.anchor_position,
                            ground_z: contact.ground_z,
                            weight: 1.0,
                        });
                    }
                }
            }
        }
        let contact_result = apply_contact_correction_solver(
            &pack.rig,
            fitted,
            &active_markers,
            &contact_cfg,
            &actor_facing,
            &composed.claims,
            active_authored_clip.as_ref().map(|a| a.event_id.as_str()),
            &mut rotations,
            &mut translations,
        )?;
        let contact_correction_ms = t_contact.elapsed().as_secs_f64() * 1000.0;
        let t_constraints = Instant::now();
        let attention_result = if let Some(cfg) = attention_override {
            apply_attention_solver(
                &pack.rig,
                fitted,
                cfg,
                &actor_facing,
                &composed.claims,
                time_s,
                timeline_duration_s,
                timeline_looped,
                &mut rotations,
                &mut translations,
            )?
        } else {
            AttentionResult {
                enabled: false,
                profile: "disabled".into(),
                available: false,
                target_position: [0.0; 3],
                source_target_position: [0.0; 3],
                smoothing_tau_s: 0.0,
                smoothing_applied: false,
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                raw_angle_deg: 0.0,
                clamped_to_cone: false,
                clamped_to_limits: false,
                deadzone: false,
                applied_joints: Vec::new(),
                skipped_claimed_joints: Vec::new(),
                note: "attention disabled".into(),
            }
        };
        let ik_result = if let Some(cfg) = ik_override {
            apply_ik_solver(
                &pack.rig,
                fitted,
                cfg,
                &actor_facing,
                false,
                &composed.claims,
                &mut rotations,
                &mut translations,
            )?
        } else {
            IkContactResult {
                enabled: false,
                available: false,
                chain: "none".into(),
                target_mode: "none".into(),
                anchor_parent: None,
                target_position: None,
                wrist_position: None,
                target_error_m: None,
                reachable: None,
                clamped: None,
                target_orientation_xyzw: None,
                wrist_orientation_xyzw: None,
                rotational_error_deg: None,
                rotation_applied: false,
                rotation_clamped: None,
                applied_joints: Vec::new(),
                skipped_claimed_joints: Vec::new(),
                note: "IK contact disabled".into(),
            }
        };
        let shield_result = if let Some(cfg) = shield_override {
            apply_shield_target_solver(
                &pack.rig,
                fitted,
                cfg,
                &actor_facing,
                false,
                &composed.claims,
                &mut rotations,
                &mut translations,
            )?
        } else {
            ShieldTargetResult {
                enabled: false,
                available: false,
                target_mode: "none".into(),
                anchor_parent: None,
                target_position: None,
                wrist_position: None,
                target_error_m: None,
                reachable: None,
                clamped: None,
                facing_target: None,
                blocking_normal: None,
                rotational_error_deg: None,
                rotation_applied: false,
                rotation_clamped: None,
                equipment_orientation_delta_xyzw: None,
                applied_joints: Vec::new(),
                skipped_claimed_joints: Vec::new(),
                note: "shield target disabled".into(),
            }
        };

        // Original authored clip constraints: the authored layer's own claims are
        // marked constraint-allowed for its internal targets, while claims from
        // other layers still block unless they allow constraints.
        let mut own_claims = composed.claims.clone();
        if let Some(active) = &active_authored_clip {
            for claim in own_claims.iter_mut().flatten() {
                if claim.layer_id == active.event_id {
                    claim.allow_constraints = true;
                }
            }
        }
        let mut authored_eval: Option<AuthoredEvaluation> = None;
        let mut authored_shield_delta: Option<Quat> = None;
        if let Some(active) = &active_authored_clip {
            let tracks = sample_authored_tracks(active.meta, active.sample_source_time_s);
            let right_hand = if let Some(target) = tracks.right_hand.as_ref() {
                let weight = target.weight * active.envelope;
                let cfg = IkContactConfig {
                    enabled: target.enabled && weight > 1e-9,
                    chain: "right_arm".into(),
                    target_mode: "world".into(),
                    anchor_parent: default_ik_anchor_parent(),
                    local_offset: default_ik_offset(),
                    weight: weight.clamp(0.0, 1.0),
                    world_target: target.position,
                    target_orientation_xyzw: target.orientation_xyzw,
                    rotation_weight: 1.0,
                    max_rotation_deg: target.max_rotation_deg,
                };
                Some(apply_ik_solver(
                    &pack.rig,
                    fitted,
                    &cfg,
                    &actor_facing,
                    true,
                    &own_claims,
                    &mut rotations,
                    &mut translations,
                )?)
            } else {
                None
            };
            let left_shield = if let Some(target) = tracks.left_shield.as_ref() {
                let weight = target.weight * active.envelope;
                let facing = target
                    .facing_target
                    .or(active.meta.equipment.shield_facing_target)
                    .or(active.meta.equipment.block_rotation_target);
                let cfg = ShieldTargetConfig {
                    enabled: target.enabled && weight > 1e-9,
                    target_mode: "world".into(),
                    anchor_parent: default_ik_anchor_parent(),
                    local_offset: default_shield_local_offset(),
                    weight: weight.clamp(0.0, 1.0),
                    world_target: target.position,
                    facing_target: facing,
                    rotation_weight: 1.0,
                    max_rotation_deg: target.max_rotation_deg,
                };
                let res = apply_shield_target_solver(
                    &pack.rig,
                    fitted,
                    &cfg,
                    &actor_facing,
                    true,
                    &own_claims,
                    &mut rotations,
                    &mut translations,
                )?;
                if res.equipment_orientation_delta_xyzw.is_some() {
                    authored_shield_delta = res.equipment_orientation_delta_xyzw;
                }
                Some(res)
            } else {
                None
            };
            pose_compose::apply_solved_turns(
                effective_config,
                &active.meta.clip_id,
                active.sample_source_time_s,
                active.envelope,
                &mut rotations,
            );
            authored_eval = Some(AuthoredEvaluation {
                clip_id: active.meta.clip_id.clone(),
                event_id: active.event_id.clone(),
                local_time_s: active.sample_source_time_s,
                attack_time_s: active.attack_time_s,
                source_time_s: active.source_time_s,
                attack_frame: active.attack_time_s * active.meta.fps,
                source_frame: active.source_time_s * active.meta.fps,
                playback_speed: active.playback_speed,
                frame: tracks.frame,
                nearest_keyframe_frame: tracks.nearest_keyframe_frame,
                label: tracks.label,
                interpolation: tracks.interpolation,
                right_hand,
                left_shield,
                contacts: tracks.contacts,
                keyframe_count: active.meta.keyframes.len(),
            });
        }
        let constraints_ms = t_constraints.elapsed().as_secs_f64() * 1000.0;
        let rig_state = rig_state_from_arrays(&pack.rig.spec, &rotations, &translations);
        let t_fk = Instant::now();
        let mut solve = pack.rig.solve_pose(fitted, &rig_state)?;
        actor_facing.apply_to_solve(&mut solve);
        let fk_ms = t_fk.elapsed().as_secs_f64() * 1000.0;
        let skin_matrices: Vec<_> = fitted
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
            .collect();
        let t_sock = Instant::now();
        let sockets = pack.rig.evaluate_sockets(&solve);
        let socket_updates_ms = t_sock.elapsed().as_secs_f64() * 1000.0;
        let equipment_cfg = if let Some(cfg) = extras.and_then(|e| e.equipment_override) {
            cfg.clone()
        } else if let Some(active) = &active_authored_clip {
            let mut cfg = active.meta.equipment.clone();
            if actor_facing.yaw_deg.abs() > 1e-12
                || actor_facing.actor_position.iter().any(|v| v.abs() > 1e-12)
            {
                if let Some(t) = cfg.shield_facing_target {
                    cfg.shield_facing_target = Some(actor_facing.local_to_world_point(t));
                }
                if let Some(t) = cfg.block_rotation_target {
                    cfg.block_rotation_target = Some(actor_facing.local_to_world_point(t));
                }
            }
            cfg
        } else if let Some(cfg) = extras.and_then(|e| e.equipment) {
            cfg.clone()
        } else {
            EquipmentConfig::default()
        };
        let t_equip = Instant::now();
        let shield_world_delta = shield_result
            .equipment_orientation_delta_xyzw
            .or(authored_shield_delta);
        let equipment = evaluate_equipment(&sockets, &equipment_cfg, shield_world_delta);
        let equipment_ms = t_equip.elapsed().as_secs_f64() * 1000.0;
        let mut joint_heads = Vec::with_capacity(fitted.joints.len());
        for (i, j) in fitted.joints.iter().enumerate() {
            let p = skin_matrices[i].transform_point3(j.bind_head);
            joint_heads.push([p.x as f32, p.y as f32, p.z as f32]);
        }
        let mut attack_eval: Option<AttackEvaluation> = None;
        // Resolve collision shape world transforms from final composed FK/IK,
        // sockets and equipment proxies (including grip offsets / shield facing).
        if let (Some(active), Some(def)) = (&active_authored_clip, extras.and_then(|e| e.attack)) {
            if active.has_retiming && def.source_clip_id == active.meta.clip_id {
                let mut attack = def.sample_at(active.attack_time_s);
                for (eval_shape, shape) in attack
                    .collision_shapes
                    .iter_mut()
                    .zip(def.collision_shapes.iter())
                {
                    let base = match shape.attachment_kind.as_str() {
                        "equipment_socket" => {
                            let sock_name = shape.socket.as_deref().unwrap_or("");
                            if sock_name == "socket_grip.R" {
                                Some((equipment.sword.position, equipment.sword.orientation_xyzw))
                            } else if sock_name == "socket_shield.L" {
                                Some((equipment.shield.position, equipment.shield.orientation_xyzw))
                            } else {
                                sockets
                                    .iter()
                                    .find(|s| s.name == sock_name)
                                    .map(|s| (s.position, quat_from_axes(&s.axes)))
                            }
                        }
                        "socket" => shape
                            .socket
                            .as_deref()
                            .and_then(|name| sockets.iter().find(|s| s.name == name))
                            .map(|s| (s.position, quat_from_axes(&s.axes))),
                        _ => pack
                            .rig
                            .spec
                            .joints
                            .iter()
                            .position(|j| j.name == shape.attachment_joint)
                            .map(|idx| {
                                let sm = solve.posed_world[idx]
                                    * fitted.joints[idx].bind_world.inverse();
                                let p = sm.transform_point3(fitted.joints[idx].bind_head);
                                let m = solve.posed_world[idx];
                                let x = m.x_axis.truncate().normalize();
                                let y = m.y_axis.truncate().normalize();
                                let z = m.z_axis.truncate().normalize();
                                let axes = [[x.x, x.y, x.z], [y.x, y.y, y.z], [z.x, z.y, z.z]];
                                ([p.x, p.y, p.z], quat_from_axes(&axes))
                            }),
                    };
                    if let Some((base_pos, base_q)) = base {
                        let tf = collision_compose_transform(
                            base_pos,
                            base_q,
                            shape.local_translation,
                            shape.local_rotation_xyzw,
                        );
                        eval_shape.world_position = Some(tf.position);
                        eval_shape.world_orientation_xyzw = Some(tf.orientation_xyzw);
                    }
                }
                attack_eval = Some(attack);
            }
        }
        let body_mask = crate::parts::BodyMaskEvaluation {
            apply: false,
            masked_triangles: Vec::new(),
            masked_triangle_count: 0,
            masked_source_faces: Vec::new(),
            masked_source_face_count: 0,
            total_body_triangles: pack.render.triangle_count,
        };
        Ok(StudioEvaluation {
            timeline_time_s: time_s,
            locomotion_time_s: composed.locomotion_time_s,
            composed: pose_compose::SampledPose {
                rotations,
                translations,
            },
            claims: composed.claims,
            active_layers: composed.active_layers,
            conflicts: composed.conflicts,
            rig_state,
            joint_heads,
            sockets,
            positions: Vec::new(),
            modular_parts: Vec::new(),
            body_mask,
            attention: attention_result,
            actor_facing: actor_facing.clone(),
            ik_contact: ik_result,
            shield_target: shield_result,
            authored: authored_eval,
            attack: attack_eval,
            contact_correction: contact_result,
            equipment,
            directional: composed.directional.clone(),
            timings_ms: StudioTimings {
                clip_sampling_ms: compose_timings.clip_sampling_ms,
                pose_composition_ms: compose_timings.pose_composition_ms,
                constraints_ms,
                contact_correction_ms,
                equipment_ms,
                rig_fit_ms,
                fk_ms,
                skinning_ms: 0.0,
                socket_updates_ms,
                total_ms: start_all.elapsed().as_secs_f64() * 1000.0,
            },
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_studio_full(
    pack: &AssetPack,
    state: &CharacterState,
    clips: &BTreeMap<String, PoseClip>,
    config: &CompositionConfig,
    timeline_duration_s: f64,
    timeline_looped: bool,
    requested_time_s: f64,
    attention_override: Option<&AttentionConfig>,
    ik_override: Option<&IkContactConfig>,
    shield_override: Option<&ShieldTargetConfig>,
    extras: Option<&StudioExtras>,
) -> Result<StudioEvaluation, String> {
    let start_all = Instant::now();
    let pose = StudioPoseEvaluator::new(pack, state)?;
    let mut evaluation = pose.evaluate(
        pack,
        clips,
        config,
        timeline_duration_s,
        timeline_looped,
        requested_time_s,
        attention_override,
        ik_override,
        shield_override,
        extras,
    )?;
    crate::equipment::apply_grip_pose(
        pack,
        state,
        &mut evaluation.rig_state,
        Some(&pose.fitted),
        Some(&pose.base_positions),
    )?;
    let mut solve = pack.rig.solve_pose(&pose.fitted, &evaluation.rig_state)?;
    evaluation.actor_facing.apply_to_solve(&mut solve);
    let skin_matrices: Vec<_> = pose
        .fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let t_skin = Instant::now();
    let positions = pack
        .rig
        .skin_with_matrices(&skin_matrices, &pose.base_positions)?;
    let skinning_ms = t_skin.elapsed().as_secs_f64() * 1000.0;
    let t_parts = Instant::now();
    let (mut modular_parts, body_mask) = pack.parts.evaluate_state(
        &state.parts,
        &pose.base_positions,
        Some(&pose.fitted),
        Some(&solve),
        pack.render.triangle_count,
        Some((&pose.base_positions, &pack.render)),
    )?;
    // FK already carried these vertices to the raw socket. Apply only
    // the remaining authored grip / aimed shield delta in world space.
    for proxy in [&evaluation.equipment.sword, &evaluation.equipment.shield] {
        let Some(part) = modular_parts.iter_mut().find(|p| p.id == proxy.name) else {
            continue;
        };
        let socket = evaluation
            .sockets
            .iter()
            .find(|s| s.name == proxy.socket)
            .ok_or("missing proxy socket")?;
        let delta = glam::DQuat::from_array(proxy.orientation_xyzw)
            * glam::DQuat::from_array(quat_from_axes(&socket.axes)).inverse();
        let mut lo = glam::DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for (p, n) in part
            .positions
            .chunks_exact_mut(3)
            .zip(part.normals.chunks_exact_mut(3))
        {
            let world = glam::DVec3::from(proxy.position)
                + delta
                    * (glam::Vec3::from_slice(p).as_dvec3() - glam::DVec3::from(socket.position));
            lo = lo.min(world);
            hi = hi.max(world);
            p.copy_from_slice(&world.as_vec3().to_array());
            n.copy_from_slice(
                &(delta * glam::Vec3::from_slice(n).as_dvec3())
                    .as_vec3()
                    .to_array(),
            );
        }
        part.bounds.min = lo.as_vec3().to_array();
        part.bounds.max = hi.as_vec3().to_array();
    }
    let parts_ms = t_parts.elapsed().as_secs_f64() * 1000.0;
    evaluation.positions = positions;
    evaluation.modular_parts = modular_parts;
    evaluation.body_mask = body_mask;
    evaluation.timings_ms.skinning_ms = skinning_ms + parts_ms;
    evaluation.timings_ms.total_ms = start_all.elapsed().as_secs_f64() * 1000.0;
    Ok(evaluation)
}

pub fn attack_preview_event(
    def: &AttackDefinition,
    joint_names: &[String],
) -> pose_compose::LayerEvent {
    let allow_locomotion = def.locomotion_policy == "upper_body_with_locomotion";
    let lower_body = [
        "las_motion_root",
        "mixamorig:Hips",
        "mixamorig:LeftUpLeg",
        "mixamorig:RightUpLeg",
        "mixamorig:LeftLeg",
        "mixamorig:RightLeg",
        "mixamorig:LeftFoot",
        "mixamorig:RightFoot",
        "mixamorig:LeftToeBase",
        "mixamorig:RightToeBase",
    ];
    let mask = joint_names
        .iter()
        .map(|name| {
            if name == "las_motion_root"
                || (allow_locomotion && lower_body.contains(&name.as_str()))
            {
                0.0
            } else {
                1.0
            }
        })
        .collect();
    pose_compose::LayerEvent {
        id: format!("attack_timeline_{}", def.attack_id),
        clip_id: def.source_clip_id.clone(),
        start_time: 0.0,
        priority: 65,
        order: 20,
        blend_mode: BlendMode::Override,
        weight: 1.0,
        blend_in_s: 0.0,
        blend_out_s: 0.0,
        duration_s: Some(def.total_duration_s()),
        looped: false,
        speed: 1.0,
        mask,
        interrupt_group: Some("attack".into()),
        interrupt_previous: false,
        interrupt_blend_s: 0.0,
        suspend_locomotion: !allow_locomotion,
        allow_constraints: false,
        retiming: def.retime_points(),
    }
}

pub fn ensure_attack_event(
    config: &CompositionConfig,
    def: &AttackDefinition,
    joint_names: &[String],
) -> CompositionConfig {
    let expected_retime = def.retime_points();
    let has_attack = config.events.iter().any(|ev| {
        ev.clip_id == def.source_clip_id
            && ev.start_time.abs() <= 1e-9
            && (ev.duration_s.unwrap_or(def.total_duration_s()) - def.total_duration_s()).abs()
                <= 1e-9
            && ev.retiming.len() == expected_retime.len()
            && ev
                .retiming
                .iter()
                .zip(expected_retime.iter())
                .all(|(a, b)| {
                    (a.attack_time_s - b.attack_time_s).abs() < 1e-9
                        && (a.source_time_s - b.source_time_s).abs() < 1e-9
                })
    });
    if has_attack {
        return config.clone();
    }
    let mut cfg = config.clone();
    cfg.events.push(attack_preview_event(def, joint_names));
    cfg
}

pub fn attack_sweep_spec(def: &AttackDefinition) -> SweepAttackSpec {
    attack_sweep_spec_with_keyframes(def, &[])
}

pub fn attack_sweep_spec_with_keyframes(
    def: &AttackDefinition,
    source_keyframe_times_s: &[f64],
) -> SweepAttackSpec {
    let points = def.retime_points();
    let map_window = |w: &AttackSourceWindow| SweepTimeWindow {
        id: w.id.clone(),
        attack_start_s: source_to_retime(&points, w.source_start_s),
        attack_end_s: source_to_retime(&points, w.source_end_s),
        source_start_s: w.source_start_s,
        source_end_s: w.source_end_s,
    };
    let active_windows: Vec<SweepTimeWindow> = def.active_windows.iter().map(map_window).collect();
    let shapes: Vec<SweepAttackShape> = def
        .collision_shapes
        .iter()
        .filter(|sh| sh.enabled && sh.role == "attack_volume")
        .map(|sh| SweepAttackShape {
            id: sh.id.clone(),
            shape_type: sh.shape_type.clone(),
            dimensions_m: sh.dimensions_m,
            event_mode: sh.event_mode.clone(),
            one_shot: sh.one_shot,
            instant_attack_time_s: sh
                .instant_source_time_s
                .map(|t| source_to_retime(&points, t)),
            source_windows: sh.source_windows.iter().map(map_window).collect(),
        })
        .collect();
    SweepAttackSpec {
        attack_id: def.attack_id.clone(),
        active_windows,
        shapes,
        retime_points: points,
        source_keyframe_times_s: source_keyframe_times_s.to_vec(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_attack_collision_for_definition(
    pack: &AssetPack,
    state: &CharacterState,
    clips: &BTreeMap<String, PoseClip>,
    config: &CompositionConfig,
    attention_override: Option<&AttentionConfig>,
    ik_override: Option<&IkContactConfig>,
    shield_override: Option<&ShieldTargetConfig>,
    extras: &StudioExtras,
    def: &AttackDefinition,
    target_cfg: &TargetMannequinConfig,
    accuracy: SweepAccuracy,
    options: &SweepOptions,
) -> Result<CollisionEvaluation, String> {
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let attack_cfg = ensure_attack_event(config, def, &joint_names);
    let total = def.total_duration_s();
    let evaluator = StudioPoseEvaluator::new(pack, state)?;
    let run_extras = StudioExtras {
        authored_clips: extras.authored_clips,
        contact_correction: extras.contact_correction,
        equipment: extras.equipment,
        equipment_override: extras.equipment_override,
        attack: Some(def),
        actor_facing: extras.actor_facing,
    };
    let source_keyframes: Vec<f64> = clips
        .get(&def.source_clip_id)
        .map(|c| c.frames.iter().map(|f| f.time).collect())
        .unwrap_or_default();
    let spec = attack_sweep_spec_with_keyframes(def, &source_keyframes);
    let mut sampler = |attack_time_s: f64| -> Result<Vec<ResolvedAttackShape>, String> {
        let ev = evaluator.evaluate(
            pack,
            clips,
            &attack_cfg,
            total,
            false,
            attack_time_s,
            attention_override,
            ik_override,
            shield_override,
            Some(&run_extras),
        )?;
        let attack = ev
            .attack
            .ok_or_else(|| "attack evaluation missing during collision sampling".to_string())?;
        let mut out = Vec::new();
        for sh in &attack.collision_shapes {
            if !sh.enabled || sh.role != "attack_volume" {
                continue;
            }
            let Some(position) = sh.world_position else {
                return Err(format!(
                    "collision shape '{}' missing world position during sampling",
                    sh.id
                ));
            };
            let Some(orientation_xyzw) = sh.world_orientation_xyzw else {
                return Err(format!(
                    "collision shape '{}' missing world orientation during sampling",
                    sh.id
                ));
            };
            out.push(ResolvedAttackShape {
                id: sh.id.clone(),
                position,
                orientation_xyzw,
            });
        }
        Ok(out)
    };
    evaluate_attack_collision(&spec, target_cfg, &mut sampler, accuracy, options)
}

/// Validate a constraint request against a composed pose (used by unit tests
/// and a future solver endpoint; no UI control is exposed in this milestone).
pub fn apply_studio_constraint(
    composed: &mut pose_compose::ComposedPose,
    request: &pose_compose::ConstraintRequest,
) -> Result<pose_compose::ConstraintReport, String> {
    apply_claim_aware_constraint(composed, request)
}

pub fn studio_payload_json(payload: &StudioPayload) -> Value {
    json!(payload)
}
