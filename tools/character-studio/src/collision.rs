//! Offline CA2 collision shape evaluation, adaptive sweep sampling and target
//! mannequin proxies. Pure data/geometry orchestration independent of the UI,
//! rendering, networking and body mesh skinning; callers inject a pose sampler.

use pose_compose::{
    CollisionContactGeometry, CollisionMotion, CollisionShape, CollisionTransform, RetimePoint,
    collision_compose_transform, collision_motion_between, collision_shapes_intersect,
    quat_from_euler_deg_xyz, retime_to_source,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

pub const ACTIVE_WINDOW_SEMANTICS: &str = "half_open_start_inclusive_end_exclusive";
const EPS: f64 = 1e-9;
const REFINE_ITERS: usize = 14;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TargetMannequinConfig {
    #[serde(default = "default_target_id")]
    pub id: String,
    #[serde(default = "default_target_position")]
    pub position_m: [f64; 3],
    #[serde(default = "default_target_yaw")]
    pub yaw_deg: f64,
    #[serde(default = "default_one")]
    pub height_scale: f64,
    #[serde(default = "default_one")]
    pub width_scale: f64,
    #[serde(default)]
    pub crouch: f64,
    #[serde(default)]
    pub shield_blocking: bool,
    #[serde(default)]
    pub velocity_m_s: [f64; 2],
}

fn default_target_id() -> String {
    "target_mannequin_v1".into()
}
fn default_target_position() -> [f64; 3] {
    [0.0, 1.25, 0.0]
}
fn default_target_yaw() -> f64 {
    180.0
}
fn default_one() -> f64 {
    1.0
}

impl Default for TargetMannequinConfig {
    fn default() -> Self {
        Self {
            id: default_target_id(),
            position_m: default_target_position(),
            yaw_deg: default_target_yaw(),
            height_scale: 1.0,
            width_scale: 1.0,
            crouch: 0.0,
            shield_blocking: false,
            velocity_m_s: [0.0, 0.0],
        }
    }
}

impl TargetMannequinConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() || self.id.len() > 80 {
            return Err("target mannequin id must be non-empty (<=80 chars)".into());
        }
        if !self.position_m.iter().all(|v| v.is_finite())
            || !self.velocity_m_s.iter().all(|v| v.is_finite())
            || !self.yaw_deg.is_finite()
        {
            return Err("target mannequin position/yaw/velocity must be finite".into());
        }
        if !self.height_scale.is_finite()
            || !self.width_scale.is_finite()
            || !(0.25..=3.0).contains(&self.height_scale)
            || !(0.25..=3.0).contains(&self.width_scale)
        {
            return Err("target mannequin height/width scales must be in 0.25..=3.0".into());
        }
        if !self.crouch.is_finite() || !(0.0..=1.0).contains(&self.crouch) {
            return Err("target mannequin crouch must be in 0..=1".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TargetShapeEvaluation {
    pub id: String,
    pub role: String,
    pub shape_type: String,
    pub position: [f64; 3],
    pub orientation_xyzw: [f64; 4],
    pub dimensions_m: [f64; 3],
}

impl TargetShapeEvaluation {
    pub fn to_shape(&self) -> CollisionShape {
        CollisionShape {
            id: self.id.clone(),
            shape_type: self.shape_type.clone(),
            transform: CollisionTransform {
                position: self.position,
                orientation_xyzw: self.orientation_xyzw,
            },
            dimensions_m: self.dimensions_m,
        }
    }
}

/// Procedural target mannequin proxy volumes at attack time (moving target
/// velocity is linear in attack-timeline seconds; crouch lowers torso/head and
/// shield; body proportions scale heights/widths).
pub fn target_mannequin_shapes(
    cfg: &TargetMannequinConfig,
    attack_time_s: f64,
) -> Vec<TargetShapeEvaluation> {
    let root = [
        cfg.position_m[0] + cfg.velocity_m_s[0] * attack_time_s,
        cfg.position_m[1] + cfg.velocity_m_s[1] * attack_time_s,
        cfg.position_m[2],
    ];
    let q = quat_from_euler_deg_xyz(0.0, 0.0, cfg.yaw_deg);
    let h = cfg.height_scale;
    let w = cfg.width_scale;
    let c = cfg.crouch;
    let mut out = Vec::new();
    let mut push_shape =
        |id: &str, role: &str, shape_type: &str, local: [f64; 3], dims: [f64; 3]| {
            let tf = collision_compose_transform(root, q, local, [0.0, 0.0, 0.0, 1.0]);
            out.push(TargetShapeEvaluation {
                id: id.into(),
                role: role.into(),
                shape_type: shape_type.into(),
                position: tf.position,
                orientation_xyzw: tf.orientation_xyzw,
                dimensions_m: dims,
            });
        };
    push_shape(
        "target_lower_box",
        "hurtbox",
        "box",
        [0.0, 0.0, 0.62 * h - 0.25 * c * h],
        [0.30 * w, 0.22 * w, 0.40 * h],
    );
    push_shape(
        "target_torso_box",
        "hurtbox",
        "box",
        [0.0, 0.0, 1.08 * h - 0.55 * c * h],
        [0.36 * w, 0.24 * w, 0.52 * h],
    );
    let head_r = 0.12 * w.min(h);
    push_shape(
        "target_head_sphere",
        "hurtbox",
        "sphere",
        [0.0, 0.0, 1.58 * h - 0.88 * c * h],
        [head_r, head_r * 2.0, head_r * 2.0],
    );
    if cfg.shield_blocking {
        push_shape(
            "target_shield_box",
            "block_volume",
            "box",
            [-0.18 * w, 0.30, 1.02 * h - 0.48 * c * h],
            [0.50 * w, 0.055, 0.62 * h],
        );
    }
    out
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SweepTimeWindow {
    pub id: String,
    pub attack_start_s: f64,
    pub attack_end_s: f64,
    pub source_start_s: f64,
    pub source_end_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SweepAttackShape {
    pub id: String,
    pub shape_type: String,
    pub dimensions_m: [f64; 3],
    pub event_mode: String,
    pub one_shot: bool,
    pub instant_attack_time_s: Option<f64>,
    /// Attack-time windows for this shape (empty means inherit active windows).
    pub source_windows: Vec<SweepTimeWindow>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SweepAttackSpec {
    pub attack_id: String,
    pub active_windows: Vec<SweepTimeWindow>,
    pub shapes: Vec<SweepAttackShape>,
    #[serde(default)]
    pub retime_points: Vec<RetimePoint>,
    /// Source-clip keyframe times used as mandatory sweep sample seeds.
    #[serde(default)]
    pub source_keyframe_times_s: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct SweepAccuracy {
    pub sample_spacing_m: f64,
    pub max_rotation_per_step_deg: f64,
    pub max_substeps: u32,
    #[serde(default = "default_max_time_step_s")]
    pub max_time_step_s: f64,
}

pub fn default_max_time_step_s() -> f64 {
    0.05
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepOptions {
    #[serde(default)]
    pub instance_id: String,
    #[serde(default)]
    pub already_hit_keys: Vec<String>,
    #[serde(default)]
    pub canceled: bool,
    #[serde(default)]
    pub compare_reference: bool,
    #[serde(default)]
    pub render_fps: Option<f64>,
}

impl Default for SweepOptions {
    fn default() -> Self {
        Self {
            instance_id: "attack_instance_preview".into(),
            already_hit_keys: Vec::new(),
            canceled: false,
            compare_reference: false,
            render_fps: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ResolvedAttackShape {
    pub id: String,
    pub position: [f64; 3],
    pub orientation_xyzw: [f64; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepSample {
    pub shape_id: String,
    pub window_id: String,
    pub attack_time_s: f64,
    pub source_time_s: f64,
    pub position: [f64; 3],
    pub orientation_xyzw: [f64; 4],
    pub segment_start: [f64; 3],
    pub segment_end: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepPath {
    pub shape_id: String,
    pub window_id: String,
    pub base_points: Vec<[f64; 3]>,
    pub tip_points: Vec<[f64; 3]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollisionContact {
    pub contact_key: String,
    pub shape_id: String,
    pub target_id: String,
    pub target_shape_id: String,
    pub target_role: String,
    /// "hit" or "blocked".
    pub outcome: String,
    pub event_mode: String,
    pub one_shot: bool,
    pub attack_time_s: f64,
    pub source_time_s: f64,
    pub window_id: String,
    pub position: [f64; 3],
    /// Unit normal from the attack shape toward the target shape.
    pub normal: [f64; 3],
    pub penetration_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepWindowResult {
    pub id: String,
    pub attack_start_s: f64,
    pub attack_end_s: f64,
    pub samples: u64,
    pub queries: u64,
    pub contacts: u64,
    pub budget_exhausted: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstantShapeResult {
    pub shape_id: String,
    pub instant_attack_time_s: Option<f64>,
    pub eligible: bool,
    pub status: String,
    pub overlaps: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollisionReferenceReport {
    pub accuracy: SweepAccuracy,
    pub contacts: u64,
    pub samples_evaluated: u64,
    pub queries: u64,
    pub subdivision_budget_exhausted: bool,
    pub solve_ms: f64,
    pub contact_presence_match: bool,
    pub outcome_match: bool,
    pub max_contact_time_delta_s: f64,
    pub max_contact_position_delta_m: f64,
    pub agreement: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollisionEvaluation {
    pub attack_id: String,
    pub instance_id: String,
    pub canceled: bool,
    pub collision_eligible: bool,
    pub active_window_semantics: String,
    pub target_mannequin_id: String,
    pub contacts: Vec<CollisionContact>,
    pub miss: bool,
    pub ledger_keys: Vec<String>,
    pub duplicate_contacts_suppressed: u64,
    pub previously_hit_suppressed: u64,
    pub samples_evaluated: u64,
    pub queries: u64,
    pub refinement_samples: u64,
    pub substeps_evaluated: u64,
    pub max_substeps: u32,
    pub subdivision_budget_exhausted: bool,
    pub budget_exhausted_windows: Vec<String>,
    pub windows: Vec<SweepWindowResult>,
    pub instant_shapes: Vec<InstantShapeResult>,
    pub sweep_samples: Vec<SweepSample>,
    pub sweep_paths: Vec<SweepPath>,
    pub solve_ms: f64,
    pub sampling_independent_of_render_fps: bool,
    pub presentation_fps_ignored: Option<f64>,
    pub reference: Option<CollisionReferenceReport>,
    /// "complete", "uncertain_incomplete" when a subdivision budget was
    /// exhausted, or "canceled".
    pub result_status: String,
    pub uncertain: bool,
    pub incomplete: bool,
    pub warnings: Vec<String>,
}

fn time_key(t: f64) -> i64 {
    (t * 1e9).round() as i64
}

fn window_contains_half_open(start: f64, end: f64, t: f64) -> bool {
    t >= start - EPS && t < end - EPS
}

fn shape_contact_eligible(
    shape: &SweepAttackShape,
    active_windows: &[SweepTimeWindow],
    t: f64,
) -> bool {
    if !active_windows
        .iter()
        .any(|w| window_contains_half_open(w.attack_start_s, w.attack_end_s, t))
    {
        return false;
    }
    if shape.source_windows.is_empty() {
        return true;
    }
    shape
        .source_windows
        .iter()
        .any(|w| window_contains_half_open(w.attack_start_s, w.attack_end_s, t))
}

fn shape_query_eligible_for_window(
    shape: &SweepAttackShape,
    window: &SweepTimeWindow,
    t: f64,
) -> bool {
    if t < window.attack_start_s - EPS || t > window.attack_end_s + EPS {
        return false;
    }
    if shape.source_windows.is_empty() {
        return true;
    }
    shape
        .source_windows
        .iter()
        .any(|w| t >= w.attack_start_s - EPS && t <= w.attack_end_s + EPS)
}

#[derive(Clone)]
struct Frame {
    attack_time_s: f64,
    shapes: Vec<ResolvedAttackShape>,
}

impl Frame {
    fn shape(&self, id: &str) -> Option<&ResolvedAttackShape> {
        self.shapes.iter().find(|s| s.id == id)
    }
}

#[derive(Clone)]
struct ContactCandidate {
    shape_id: String,
    target_id: String,
    target_shape_id: String,
    target_role: String,
    outcome: String,
    event_mode: String,
    one_shot: bool,
    attack_time_s: f64,
    window_id: String,
    geom: CollisionContactGeometry,
    duplicate_count: u64,
    instant_shape_index: Option<usize>,
}

struct Solver<'a, F: FnMut(f64) -> Result<Vec<ResolvedAttackShape>, String>> {
    spec: &'a SweepAttackSpec,
    target_cfg: &'a TargetMannequinConfig,
    sampler: &'a mut F,
    accuracy: SweepAccuracy,
    cache: BTreeMap<i64, Frame>,
    samples_evaluated: u64,
    queries: u64,
    refinement_samples: u64,
    candidates: Vec<ContactCandidate>,
    contacts: Vec<CollisionContact>,
    ledger_keys: Vec<String>,
    duplicate_contacts_suppressed: u64,
    previously_hit_suppressed: u64,
    hit_targets: BTreeSet<String>,
    already_hit_keys: BTreeSet<String>,
    instance_id: String,
    sweep_samples: Vec<SweepSample>,
    windows: Vec<SweepWindowResult>,
    instant_shapes: Vec<InstantShapeResult>,
    budget_exhausted: bool,
    budget_exhausted_windows: Vec<String>,
    substeps_evaluated: u64,
    uniform_time_step_s: Option<f64>,
}

impl<'a, F: FnMut(f64) -> Result<Vec<ResolvedAttackShape>, String>> Solver<'a, F> {
    fn new(
        spec: &'a SweepAttackSpec,
        target_cfg: &'a TargetMannequinConfig,
        sampler: &'a mut F,
        accuracy: SweepAccuracy,
        options: &SweepOptions,
        uniform_time_step_s: Option<f64>,
    ) -> Self {
        Self {
            spec,
            target_cfg,
            sampler,
            accuracy,
            cache: BTreeMap::new(),
            samples_evaluated: 0,
            queries: 0,
            refinement_samples: 0,
            candidates: Vec::new(),
            contacts: Vec::new(),
            ledger_keys: Vec::new(),
            duplicate_contacts_suppressed: 0,
            previously_hit_suppressed: 0,
            hit_targets: BTreeSet::new(),
            already_hit_keys: options.already_hit_keys.iter().cloned().collect(),
            instance_id: if options.instance_id.is_empty() {
                "attack_instance_preview".into()
            } else {
                options.instance_id.clone()
            },
            sweep_samples: Vec::new(),
            windows: Vec::new(),
            instant_shapes: Vec::new(),
            budget_exhausted: false,
            budget_exhausted_windows: Vec::new(),
            substeps_evaluated: 0,
            uniform_time_step_s,
        }
    }

    fn sample_cached(&mut self, t: f64) -> Result<Frame, String> {
        let key = time_key(t);
        if let Some(f) = self.cache.get(&key) {
            return Ok(Frame {
                attack_time_s: f.attack_time_s,
                shapes: f.shapes.clone(),
            });
        }
        let shapes = (self.sampler)(t)?;
        self.samples_evaluated += 1;
        let frame = Frame {
            attack_time_s: t,
            shapes,
        };
        self.cache.insert(
            key,
            Frame {
                attack_time_s: frame.attack_time_s,
                shapes: frame.shapes.clone(),
            },
        );
        Ok(frame)
    }

    fn target_shapes_at(&self, t: f64) -> Vec<TargetShapeEvaluation> {
        target_mannequin_shapes(self.target_cfg, t)
    }

    fn frame_motion(&self, t0: f64, a: &Frame, t1: f64, b: &Frame) -> CollisionMotion {
        let mut motion = CollisionMotion {
            translation_m: 0.0,
            rotation_deg: 0.0,
        };
        let targets_a = self.target_shapes_at(t0);
        let targets_b = self.target_shapes_at(t1);
        for shape in &self.spec.shapes {
            if shape.event_mode != "swept" {
                continue;
            }
            let Some(sa) = a.shape(&shape.id) else {
                continue;
            };
            let Some(sb) = b.shape(&shape.id) else {
                continue;
            };
            let ta = CollisionTransform {
                position: sa.position,
                orientation_xyzw: sa.orientation_xyzw,
            };
            let tb = CollisionTransform {
                position: sb.position,
                orientation_xyzw: sb.orientation_xyzw,
            };
            let m = collision_motion_between(&shape.shape_type, shape.dimensions_m, &ta, &tb);
            motion.translation_m = motion.translation_m.max(m.translation_m);
            motion.rotation_deg = motion.rotation_deg.max(m.rotation_deg);
            // Include relative target motion for every target shape.
            for target_a in &targets_a {
                let Some(target_b) = targets_b.iter().find(|x| x.id == target_a.id) else {
                    continue;
                };
                let rel_a = [
                    sa.position[0] - target_a.position[0],
                    sa.position[1] - target_a.position[1],
                    sa.position[2] - target_a.position[2],
                ];
                let rel_b = [
                    sb.position[0] - target_b.position[0],
                    sb.position[1] - target_b.position[1],
                    sb.position[2] - target_b.position[2],
                ];
                let dx = rel_b[0] - rel_a[0];
                let dy = rel_b[1] - rel_a[1];
                let dz = rel_b[2] - rel_a[2];
                motion.translation_m = motion
                    .translation_m
                    .max((dx * dx + dy * dy + dz * dz).sqrt());
                let tm_a = CollisionTransform {
                    position: target_a.position,
                    orientation_xyzw: target_a.orientation_xyzw,
                };
                let tm_b = CollisionTransform {
                    position: target_b.position,
                    orientation_xyzw: target_b.orientation_xyzw,
                };
                let target_motion = collision_motion_between(
                    &target_a.shape_type,
                    target_a.dimensions_m,
                    &tm_a,
                    &tm_b,
                );
                motion.rotation_deg = motion.rotation_deg.max(target_motion.rotation_deg);
            }
        }
        motion
    }

    fn window_seed_times(&self, window: &SweepTimeWindow) -> Vec<f64> {
        let start = window.attack_start_s;
        let end = window.attack_end_s;
        let mut times = Vec::new();
        push_seed_time(&mut times, start, start, end);
        push_seed_time(&mut times, end, start, end);
        for pt in &self.spec.retime_points {
            push_seed_time(&mut times, pt.attack_time_s, start, end);
        }
        for source_t in &self.spec.source_keyframe_times_s {
            let attack_t = if self.spec.retime_points.len() >= 2 {
                pose_compose::source_to_retime(&self.spec.retime_points, *source_t)
            } else {
                *source_t
            };
            push_seed_time(&mut times, attack_t, start, end);
        }
        for shape in &self.spec.shapes {
            for w in &shape.source_windows {
                push_seed_time(&mut times, w.attack_start_s, start, end);
                push_seed_time(&mut times, w.attack_end_s, start, end);
            }
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        times.dedup_by(|a, b| (*a - *b).abs() <= EPS);
        times
    }

    #[allow(clippy::too_many_arguments)]
    fn subdivide(
        &mut self,
        t0: f64,
        f0: Frame,
        t1: f64,
        f1: Frame,
        depth: u32,
        intervals_used: &mut u32,
        window_times: &mut BTreeMap<i64, f64>,
        window_exhausted: &mut bool,
    ) -> Result<(), String> {
        let motion = self.frame_motion(t0, &f0, t1, &f1);
        let needs_split = motion.translation_m > self.accuracy.sample_spacing_m + EPS
            || motion.rotation_deg > self.accuracy.max_rotation_per_step_deg + EPS
            || (t1 - t0) > self.accuracy.max_time_step_s + EPS;
        if !needs_split {
            return Ok(());
        }
        if *intervals_used < self.accuracy.max_substeps.max(1) && depth < 64 {
            let tm = (t0 + t1) * 0.5;
            let fm = self.sample_cached(tm)?;
            *intervals_used += 1;
            window_times.insert(time_key(tm), tm);
            self.subdivide(
                t0,
                f0,
                tm,
                fm.clone(),
                depth + 1,
                intervals_used,
                window_times,
                window_exhausted,
            )?;
            self.subdivide(
                tm,
                fm,
                t1,
                f1,
                depth + 1,
                intervals_used,
                window_times,
                window_exhausted,
            )?;
        } else {
            *window_exhausted = true;
        }
        Ok(())
    }

    fn attack_shape(shape: &SweepAttackShape, resolved: &ResolvedAttackShape) -> CollisionShape {
        CollisionShape {
            id: shape.id.clone(),
            shape_type: shape.shape_type.clone(),
            transform: CollisionTransform {
                position: resolved.position,
                orientation_xyzw: resolved.orientation_xyzw,
            },
            dimensions_m: shape.dimensions_m,
        }
    }

    fn overlap_at(
        &mut self,
        shape: &SweepAttackShape,
        target_shape: &TargetShapeEvaluation,
        frame: &Frame,
    ) -> Option<CollisionContactGeometry> {
        let resolved = frame.shape(&shape.id)?;
        self.queries += 1;
        let a = Self::attack_shape(shape, resolved);
        let b = target_shape.to_shape();
        collision_shapes_intersect(&a, &b)
    }

    #[allow(clippy::too_many_arguments)]
    fn refine_contact(
        &mut self,
        shape: &SweepAttackShape,
        target_shape_id: &str,
        lo_t: f64,
        hi_t: f64,
        hi_frame: &Frame,
        initial_geom: CollisionContactGeometry,
    ) -> Result<(f64, CollisionContactGeometry), String> {
        let mut lo = lo_t;
        let mut hi = hi_t;
        let mut best_geom = initial_geom;
        for _ in 0..REFINE_ITERS {
            let mid = (lo + hi) * 0.5;
            let before = self.samples_evaluated;
            let frame = self.sample_cached(mid)?;
            if self.samples_evaluated > before {
                self.refinement_samples += 1;
            }
            let target_shapes = self.target_shapes_at(mid);
            let Some(target_mid) = target_shapes.iter().find(|x| x.id == target_shape_id) else {
                lo = mid;
                continue;
            };
            match self.overlap_at(shape, target_mid, &frame) {
                Some(g) => {
                    hi = mid;
                    best_geom = g;
                }
                None => {
                    lo = mid;
                }
            }
        }
        let _ = hi_frame;
        Ok((hi, best_geom))
    }

    fn source_time(&self, attack_time_s: f64) -> f64 {
        if self.spec.retime_points.len() >= 2 {
            retime_to_source(&self.spec.retime_points, attack_time_s)
        } else {
            attack_time_s
        }
    }

    fn target_key(&self, target_id: &str) -> String {
        format!("{}|{}", self.instance_id, target_id)
    }

    fn record_swept_candidate(
        &mut self,
        shape: &SweepAttackShape,
        target_shape: &TargetShapeEvaluation,
        attack_time_s: f64,
        window_id: &str,
        geom: CollisionContactGeometry,
    ) {
        let outcome = if target_shape.role == "block_volume" {
            "blocked"
        } else {
            "hit"
        };
        self.candidates.push(ContactCandidate {
            shape_id: shape.id.clone(),
            target_id: self.target_cfg.id.clone(),
            target_shape_id: target_shape.id.clone(),
            target_role: target_shape.role.clone(),
            outcome: outcome.into(),
            event_mode: "swept".into(),
            one_shot: false,
            attack_time_s,
            window_id: window_id.into(),
            geom,
            duplicate_count: 0,
            instant_shape_index: None,
        });
    }

    fn evaluate_window(&mut self, window: &SweepTimeWindow) -> Result<(), String> {
        let window_queries_before = self.queries;
        let window_samples_before = self.samples_evaluated;
        let has_swept = self
            .spec
            .shapes
            .iter()
            .any(|shape| shape.event_mode == "swept");
        if !has_swept {
            self.windows.push(SweepWindowResult {
                id: window.id.clone(),
                attack_start_s: window.attack_start_s,
                attack_end_s: window.attack_end_s,
                samples: 0,
                queries: 0,
                contacts: 0,
                budget_exhausted: false,
            });
            return Ok(());
        }
        let seeds = self.window_seed_times(window);
        let mut window_times = BTreeMap::new();
        for &t in &seeds {
            window_times.insert(time_key(t), t);
        }
        let mut window_exhausted = false;
        if let Some(dt) = self.uniform_time_step_s {
            let mut total_intervals: usize = 0;
            for pair in seeds.windows(2) {
                let a = pair[0];
                let b = pair[1];
                if b - a <= EPS {
                    continue;
                }
                let n = ((b - a) / dt.max(1e-6)).ceil().max(1.0) as usize;
                total_intervals += n;
                for k in 1..n {
                    let t = a + (b - a) * (k as f64) / (n as f64);
                    window_times.insert(time_key(t), t);
                }
            }
            if total_intervals > self.accuracy.max_substeps as usize {
                window_exhausted = true;
            }
        } else {
            let mut intervals_used = 0u32;
            for pair in seeds.windows(2) {
                let a = pair[0];
                let b = pair[1];
                if b - a <= EPS {
                    continue;
                }
                let fa = self.sample_cached(a)?;
                let fb = self.sample_cached(b)?;
                self.subdivide(
                    a,
                    fa,
                    b,
                    fb,
                    0,
                    &mut intervals_used,
                    &mut window_times,
                    &mut window_exhausted,
                )?;
            }
        }
        let times: Vec<f64> = window_times.values().copied().collect();
        self.substeps_evaluated += times.len().saturating_sub(1) as u64;
        if window_exhausted {
            self.budget_exhausted = true;
            if !self.budget_exhausted_windows.contains(&window.id) {
                self.budget_exhausted_windows.push(window.id.clone());
            }
        }
        // Record sweep samples and paths for each active volume at each sample.
        for &t in &times {
            let frame = self.sample_cached(t)?;
            for shape in &self.spec.shapes {
                if shape.event_mode != "swept" {
                    continue;
                }
                if !shape_query_eligible_for_window(shape, window, t) {
                    continue;
                }
                let Some(resolved) = frame.shape(&shape.id) else {
                    continue;
                };
                let a = Self::attack_shape(shape, resolved);
                let pts = pose_compose::collision_shape_segment_endpoints(&a);
                self.sweep_samples.push(SweepSample {
                    shape_id: shape.id.clone(),
                    window_id: window.id.clone(),
                    attack_time_s: t,
                    source_time_s: self.source_time(t),
                    position: resolved.position,
                    orientation_xyzw: resolved.orientation_xyzw,
                    segment_start: pts[0],
                    segment_end: pts[1],
                });
            }
        }
        let mut seen_pairs: BTreeSet<(String, String)> = BTreeSet::new();
        let mut prev_sample_t = window.attack_start_s;
        for (i, &t) in times.iter().enumerate() {
            let frame = self.sample_cached(t)?;
            let target_shapes = self.target_shapes_at(t);
            let mut overlaps: Vec<(usize, usize, CollisionContactGeometry)> = Vec::new();
            for (si, shape) in self.spec.shapes.iter().enumerate() {
                if shape.event_mode != "swept" || !shape_query_eligible_for_window(shape, window, t)
                {
                    continue;
                }
                for (ti, ts) in target_shapes.iter().enumerate() {
                    if let Some(geom) = self.overlap_at(shape, ts, &frame) {
                        overlaps.push((si, ti, geom));
                    }
                }
            }
            if overlaps.is_empty() {
                prev_sample_t = t;
                continue;
            }
            for (si, ti, geom) in overlaps {
                let shape = &self.spec.shapes[si];
                let ts = &target_shapes[ti];
                let pair_key = (shape.id.clone(), ts.id.clone());
                if !seen_pairs.insert(pair_key) {
                    self.duplicate_contacts_suppressed += 1;
                    continue;
                }
                let (ct, cg) = if t <= window.attack_start_s + EPS || i == 0 {
                    (t, geom)
                } else {
                    self.refine_contact(shape, &ts.id, prev_sample_t, t, &frame, geom)?
                };
                if shape_contact_eligible(shape, &self.spec.active_windows, ct)
                    && window_contains_half_open(window.attack_start_s, window.attack_end_s, ct)
                {
                    self.record_swept_candidate(shape, ts, ct, &window.id, cg);
                }
            }
            prev_sample_t = t;
        }
        let samples = self.samples_evaluated - window_samples_before;
        let queries = self.queries - window_queries_before;
        self.windows.push(SweepWindowResult {
            id: window.id.clone(),
            attack_start_s: window.attack_start_s,
            attack_end_s: window.attack_end_s,
            samples,
            queries,
            contacts: 0,
            budget_exhausted: window_exhausted,
        });
        Ok(())
    }

    fn evaluate_instant_shapes(&mut self) -> Result<(), String> {
        let shapes: Vec<SweepAttackShape> = self
            .spec
            .shapes
            .iter()
            .filter(|s| s.event_mode == "instant")
            .cloned()
            .collect();
        for shape in shapes {
            let Some(t) = shape.instant_attack_time_s else {
                self.instant_shapes.push(InstantShapeResult {
                    shape_id: shape.id.clone(),
                    instant_attack_time_s: None,
                    eligible: false,
                    status: "missing_instant_time".into(),
                    overlaps: 0,
                });
                continue;
            };
            let def_ok = self
                .spec
                .active_windows
                .iter()
                .any(|w| window_contains_half_open(w.attack_start_s, w.attack_end_s, t));
            let shape_ok = shape.source_windows.is_empty()
                || shape
                    .source_windows
                    .iter()
                    .any(|w| window_contains_half_open(w.attack_start_s, w.attack_end_s, t));
            if !(def_ok && shape_ok) {
                self.instant_shapes.push(InstantShapeResult {
                    shape_id: shape.id.clone(),
                    instant_attack_time_s: Some(t),
                    eligible: false,
                    status: "outside_active_window".into(),
                    overlaps: 0,
                });
                continue;
            }
            let frame = self.sample_cached(t)?;
            let target_shapes = self.target_shapes_at(t);
            let mut overlaps = 0u64;
            let mut candidates: Vec<(usize, CollisionContactGeometry)> = Vec::new();
            for (ti, ts) in target_shapes.iter().enumerate() {
                if let Some(geom) = self.overlap_at(&shape, ts, &frame) {
                    overlaps += 1;
                    candidates.push((ti, geom));
                }
            }
            let idx = self.instant_shapes.len();
            if candidates.is_empty() {
                self.instant_shapes.push(InstantShapeResult {
                    shape_id: shape.id.clone(),
                    instant_attack_time_s: Some(t),
                    eligible: true,
                    status: "miss".into(),
                    overlaps,
                });
                continue;
            }
            candidates.sort_by(|a, b| {
                let ra = if target_shapes[a.0].role == "block_volume" {
                    0
                } else {
                    1
                };
                let rb = if target_shapes[b.0].role == "block_volume" {
                    0
                } else {
                    1
                };
                ra.cmp(&rb)
                    .then_with(|| target_shapes[a.0].id.cmp(&target_shapes[b.0].id))
            });
            let (ti, geom) = candidates[0].clone();
            let target_shape = &target_shapes[ti];
            let outcome = if target_shape.role == "block_volume" {
                "blocked"
            } else {
                "hit"
            };
            self.candidates.push(ContactCandidate {
                shape_id: shape.id.clone(),
                target_id: self.target_cfg.id.clone(),
                target_shape_id: target_shape.id.clone(),
                target_role: target_shape.role.clone(),
                outcome: outcome.into(),
                event_mode: "instant".into(),
                one_shot: shape.one_shot,
                attack_time_s: t,
                window_id: "instant".into(),
                geom,
                duplicate_count: (candidates.len().saturating_sub(1)) as u64,
                instant_shape_index: Some(idx),
            });
            self.instant_shapes.push(InstantShapeResult {
                shape_id: shape.id.clone(),
                instant_attack_time_s: Some(t),
                eligible: true,
                status: "pending_resolution".into(),
                overlaps,
            });
        }
        Ok(())
    }

    fn resolve_candidates(&mut self) {
        let mut candidates = std::mem::take(&mut self.candidates);
        candidates.sort_by(|a, b| {
            a.attack_time_s
                .partial_cmp(&b.attack_time_s)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    let ra = if a.target_role == "block_volume" {
                        0
                    } else {
                        1
                    };
                    let rb = if b.target_role == "block_volume" {
                        0
                    } else {
                        1
                    };
                    ra.cmp(&rb)
                })
                .then_with(|| a.shape_id.cmp(&b.shape_id))
                .then_with(|| a.target_shape_id.cmp(&b.target_shape_id))
                .then_with(|| a.event_mode.cmp(&b.event_mode))
                .then_with(|| a.window_id.cmp(&b.window_id))
        });
        for cand in candidates {
            let tkey = self.target_key(&cand.target_id);
            if self.already_hit_keys.contains(&tkey) || self.hit_targets.contains(&tkey) {
                if !self.hit_targets.contains(&tkey) {
                    self.previously_hit_suppressed += 1;
                    self.hit_targets.insert(tkey);
                } else {
                    self.duplicate_contacts_suppressed += 1 + cand.duplicate_count;
                }
                if let Some(idx) = cand.instant_shape_index {
                    if let Some(entry) = self.instant_shapes.get_mut(idx) {
                        entry.status = "already_hit".into();
                    }
                }
                continue;
            }
            let contact = CollisionContact {
                contact_key: tkey.clone(),
                shape_id: cand.shape_id.clone(),
                target_id: cand.target_id.clone(),
                target_shape_id: cand.target_shape_id.clone(),
                target_role: cand.target_role.clone(),
                outcome: cand.outcome.clone(),
                event_mode: cand.event_mode.clone(),
                one_shot: cand.one_shot,
                attack_time_s: cand.attack_time_s,
                source_time_s: self.source_time(cand.attack_time_s),
                window_id: cand.window_id.clone(),
                position: cand.geom.point,
                normal: cand.geom.normal,
                penetration_m: cand.geom.penetration_m,
            };
            self.contacts.push(contact);
            self.ledger_keys.push(tkey.clone());
            self.hit_targets.insert(tkey);
            self.duplicate_contacts_suppressed += cand.duplicate_count;
            if let Some(idx) = cand.instant_shape_index {
                if let Some(entry) = self.instant_shapes.get_mut(idx) {
                    entry.status = "contact".into();
                }
            }
        }
        for entry in &mut self.instant_shapes {
            if entry.status == "pending_resolution" {
                entry.status = "already_hit".into();
            }
        }
        let mut counts: BTreeMap<String, u64> = BTreeMap::new();
        for contact in &self.contacts {
            *counts.entry(contact.window_id.clone()).or_insert(0) += 1;
        }
        for window in &mut self.windows {
            window.contacts = *counts.get(&window.id).unwrap_or(&0);
        }
    }

    fn build_paths(&self) -> Vec<SweepPath> {
        type PathAccum = (Vec<[f64; 3]>, Vec<[f64; 3]>);
        let mut grouped: BTreeMap<(String, String), PathAccum> = BTreeMap::new();
        for s in &self.sweep_samples {
            let entry = grouped
                .entry((s.shape_id.clone(), s.window_id.clone()))
                .or_insert_with(|| (Vec::new(), Vec::new()));
            entry.0.push(s.segment_start);
            entry.1.push(s.segment_end);
        }
        grouped
            .into_iter()
            .map(
                |((shape_id, window_id), (base_points, tip_points))| SweepPath {
                    shape_id,
                    window_id,
                    base_points,
                    tip_points,
                },
            )
            .collect()
    }
}

fn push_seed_time(times: &mut Vec<f64>, t: f64, start: f64, end: f64) {
    if t.is_finite() && t >= start - EPS && t <= end + EPS {
        times.push(t.clamp(start, end));
    }
}

fn solve_core<F: FnMut(f64) -> Result<Vec<ResolvedAttackShape>, String>>(
    spec: &SweepAttackSpec,
    target_cfg: &TargetMannequinConfig,
    sampler: &mut F,
    accuracy: SweepAccuracy,
    options: &SweepOptions,
    canceled: bool,
    uniform_time_step_s: Option<f64>,
) -> Result<CollisionEvaluation, String> {
    let t0 = Instant::now();
    if canceled {
        return Ok(CollisionEvaluation {
            attack_id: spec.attack_id.clone(),
            instance_id: if options.instance_id.is_empty() {
                "attack_instance_preview".into()
            } else {
                options.instance_id.clone()
            },
            canceled: true,
            collision_eligible: false,
            active_window_semantics: ACTIVE_WINDOW_SEMANTICS.into(),
            target_mannequin_id: target_cfg.id.clone(),
            contacts: Vec::new(),
            miss: true,
            ledger_keys: Vec::new(),
            duplicate_contacts_suppressed: 0,
            previously_hit_suppressed: 0,
            samples_evaluated: 0,
            queries: 0,
            refinement_samples: 0,
            substeps_evaluated: 0,
            max_substeps: accuracy.max_substeps,
            subdivision_budget_exhausted: false,
            budget_exhausted_windows: Vec::new(),
            windows: Vec::new(),
            instant_shapes: Vec::new(),
            sweep_samples: Vec::new(),
            sweep_paths: Vec::new(),
            solve_ms: t0.elapsed().as_secs_f64() * 1000.0,
            sampling_independent_of_render_fps: true,
            presentation_fps_ignored: options.render_fps,
            reference: None,
            result_status: "canceled".into(),
            uncertain: false,
            incomplete: false,
            warnings: Vec::new(),
        });
    }
    let mut solver = Solver::new(
        spec,
        target_cfg,
        sampler,
        accuracy,
        options,
        uniform_time_step_s,
    );
    for window in &spec.active_windows {
        solver.evaluate_window(window)?;
    }
    solver.evaluate_instant_shapes()?;
    solver.resolve_candidates();
    let sweep_paths = solver.build_paths();
    let warnings: Vec<String> = solver
        .budget_exhausted_windows
        .iter()
        .map(|w| format!("subdivision_budget_exhausted:{w}"))
        .collect();
    let (result_status, uncertain, incomplete) = if solver.budget_exhausted {
        ("uncertain_incomplete", true, true)
    } else {
        ("complete", false, false)
    };
    let evaluation = CollisionEvaluation {
        attack_id: spec.attack_id.clone(),
        instance_id: solver.instance_id.clone(),
        canceled: false,
        collision_eligible: !spec.active_windows.is_empty(),
        active_window_semantics: ACTIVE_WINDOW_SEMANTICS.into(),
        target_mannequin_id: target_cfg.id.clone(),
        miss: solver.contacts.is_empty(),
        contacts: solver.contacts,
        ledger_keys: solver.ledger_keys,
        duplicate_contacts_suppressed: solver.duplicate_contacts_suppressed,
        previously_hit_suppressed: solver.previously_hit_suppressed,
        samples_evaluated: solver.samples_evaluated,
        queries: solver.queries,
        refinement_samples: solver.refinement_samples,
        substeps_evaluated: solver.substeps_evaluated,
        max_substeps: accuracy.max_substeps,
        subdivision_budget_exhausted: solver.budget_exhausted,
        budget_exhausted_windows: solver.budget_exhausted_windows,
        windows: solver.windows,
        instant_shapes: solver.instant_shapes,
        sweep_samples: solver.sweep_samples,
        sweep_paths,
        solve_ms: t0.elapsed().as_secs_f64() * 1000.0,
        sampling_independent_of_render_fps: true,
        presentation_fps_ignored: options.render_fps,
        reference: None,
        result_status: result_status.into(),
        uncertain,
        incomplete,
        warnings,
    };
    Ok(evaluation)
}

pub fn dense_reference_accuracy(base: SweepAccuracy) -> SweepAccuracy {
    SweepAccuracy {
        sample_spacing_m: (base.sample_spacing_m / 8.0).max(1e-5),
        max_rotation_per_step_deg: (base.max_rotation_per_step_deg / 4.0).max(0.05),
        max_substeps: base.max_substeps.saturating_mul(8).clamp(1024, 4096),
        max_time_step_s: (base.max_time_step_s / 8.0).max(0.001),
    }
}

fn compare_reference(
    primary: &CollisionEvaluation,
    reference: &CollisionEvaluation,
) -> CollisionReferenceReport {
    let presence_match = primary.contacts.len() == reference.contacts.len();
    let mut outcome_match = presence_match;
    let mut max_time_delta = 0.0_f64;
    let mut max_pos_delta = 0.0_f64;
    if presence_match {
        let mut pc: Vec<&CollisionContact> = primary.contacts.iter().collect();
        let mut rc: Vec<&CollisionContact> = reference.contacts.iter().collect();
        let key = |c: &CollisionContact| {
            (
                c.shape_id.clone(),
                c.target_shape_id.clone(),
                c.outcome.clone(),
            )
        };
        pc.sort_by_key(|c| key(c));
        rc.sort_by_key(|c| key(c));
        for (a, b) in pc.iter().zip(rc.iter()) {
            if a.shape_id != b.shape_id
                || a.target_shape_id != b.target_shape_id
                || a.outcome != b.outcome
            {
                outcome_match = false;
            }
            max_time_delta = max_time_delta.max((a.attack_time_s - b.attack_time_s).abs());
            for k in 0..3 {
                max_pos_delta = max_pos_delta.max((a.position[k] - b.position[k]).abs());
            }
        }
    }
    CollisionReferenceReport {
        accuracy: SweepAccuracy::default(),
        contacts: reference.contacts.len() as u64,
        samples_evaluated: reference.samples_evaluated,
        queries: reference.queries,
        subdivision_budget_exhausted: reference.subdivision_budget_exhausted,
        solve_ms: reference.solve_ms,
        contact_presence_match: presence_match,
        outcome_match,
        max_contact_time_delta_s: max_time_delta,
        max_contact_position_delta_m: max_pos_delta,
        agreement: presence_match
            && outcome_match
            && max_time_delta <= 0.02
            && max_pos_delta <= 0.02
            && !primary.subdivision_budget_exhausted
            && !primary.incomplete
            && !reference.subdivision_budget_exhausted
            && !reference.incomplete,
    }
}

/// Offline adaptive collision evaluator. The sampler is called at authored
/// attack-timeline times and returns world transforms for every enabled
/// attack-volume shape. `render_fps` is echoed only as ignored metadata; it
/// never changes sampling or outcomes.
pub fn evaluate_attack_collision<F: FnMut(f64) -> Result<Vec<ResolvedAttackShape>, String>>(
    spec: &SweepAttackSpec,
    target_cfg: &TargetMannequinConfig,
    sampler: &mut F,
    accuracy: SweepAccuracy,
    options: &SweepOptions,
) -> Result<CollisionEvaluation, String> {
    target_cfg.validate()?;
    if !accuracy.sample_spacing_m.is_finite()
        || accuracy.sample_spacing_m <= 0.0
        || !accuracy.max_rotation_per_step_deg.is_finite()
        || accuracy.max_rotation_per_step_deg <= 0.0
        || !accuracy.max_time_step_s.is_finite()
        || accuracy.max_time_step_s <= 0.0
        || accuracy.max_substeps == 0
    {
        return Err("sweep accuracy parameters must be positive finite".into());
    }
    let mut primary = solve_core(
        spec,
        target_cfg,
        sampler,
        accuracy,
        options,
        options.canceled,
        None,
    )?;
    if options.compare_reference && !options.canceled {
        let ref_accuracy = dense_reference_accuracy(accuracy);
        let ref_options = SweepOptions {
            instance_id: options.instance_id.clone(),
            already_hit_keys: Vec::new(),
            canceled: false,
            compare_reference: false,
            render_fps: options.render_fps,
        };
        let mut fresh_sampler = |t: f64| sampler(t);
        let reference = solve_core(
            spec,
            target_cfg,
            &mut fresh_sampler,
            ref_accuracy,
            &ref_options,
            false,
            Some(ref_accuracy.max_time_step_s),
        )?;
        let mut report = compare_reference(&primary, &reference);
        report.accuracy = ref_accuracy;
        primary.reference = Some(report);
    }
    Ok(primary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accuracy() -> SweepAccuracy {
        SweepAccuracy {
            sample_spacing_m: 0.025,
            max_rotation_per_step_deg: 15.0,
            max_substeps: 512,
            max_time_step_s: 0.05,
        }
    }

    fn target() -> TargetMannequinConfig {
        TargetMannequinConfig {
            id: "target_mannequin_v1".into(),
            position_m: [0.0, 0.0, 0.0],
            yaw_deg: 0.0,
            height_scale: 1.0,
            width_scale: 1.0,
            crouch: 0.0,
            shield_blocking: false,
            velocity_m_s: [0.0, 0.0],
        }
    }

    fn sphere_shape(id: &str, event_mode: &str, instant: Option<f64>) -> SweepAttackShape {
        SweepAttackShape {
            id: id.into(),
            shape_type: "sphere".into(),
            dimensions_m: [0.05, 0.05, 0.05],
            event_mode: event_mode.into(),
            one_shot: event_mode == "instant",
            instant_attack_time_s: instant,
            source_windows: Vec::new(),
        }
    }

    fn window(id: &str, start: f64, end: f64) -> SweepTimeWindow {
        SweepTimeWindow {
            id: id.into(),
            attack_start_s: start,
            attack_end_s: end,
            source_start_s: start,
            source_end_s: end,
        }
    }

    fn spec(shapes: Vec<SweepAttackShape>) -> SweepAttackSpec {
        SweepAttackSpec {
            attack_id: "attack_synthetic".into(),
            active_windows: vec![window("active", 0.0, 1.0)],
            shapes,
            retime_points: Vec::new(),
            source_keyframe_times_s: Vec::new(),
        }
    }

    fn sample_at(
        position: impl Fn(f64) -> [f64; 3],
    ) -> impl FnMut(f64) -> Result<Vec<ResolvedAttackShape>, String> {
        move |t| {
            Ok(vec![ResolvedAttackShape {
                id: "weapon".into(),
                position: position(t),
                orientation_xyzw: [0.0, 0.0, 0.0, 1.0],
            }])
        }
    }

    #[test]
    fn out_and_back_trajectory_is_seeded_by_keyframes_and_time_cap() {
        let cfg = target();
        let shape = sphere_shape("weapon", "swept", None);
        let path = |t: f64| {
            let x = if t <= 0.5 {
                -1.0 + 2.0 * t
            } else {
                -2.0 * (t - 0.5)
            };
            [x, 0.0, 1.08]
        };
        // No time cap and no keyframe seed: endpoints identical -> adaptive motion is zero.
        let mut spec_a = spec(vec![shape.clone()]);
        spec_a.source_keyframe_times_s = vec![0.5];
        let mut acc = accuracy();
        acc.sample_spacing_m = 10.0;
        acc.max_rotation_per_step_deg = 180.0;
        acc.max_time_step_s = 10.0;
        let mut sampler = sample_at(path);
        let with_keyframe =
            evaluate_attack_collision(&spec_a, &cfg, &mut sampler, acc, &SweepOptions::default())
                .unwrap();
        assert!(!with_keyframe.miss && with_keyframe.contacts[0].outcome == "hit");
        let mut spec_no_seed = spec(vec![shape.clone()]);
        spec_no_seed.source_keyframe_times_s.clear();
        let mut sampler2 = sample_at(path);
        let without_seed = evaluate_attack_collision(
            &spec_no_seed,
            &cfg,
            &mut sampler2,
            acc,
            &SweepOptions::default(),
        )
        .unwrap();
        assert!(
            without_seed.miss,
            "endpoint-only adaptive solver must miss out-and-back without seed"
        );

        // Bounded maximum time interval catches the same out-and-back without seeds.
        let mut capped = accuracy();
        capped.sample_spacing_m = 10.0;
        capped.max_rotation_per_step_deg = 180.0;
        capped.max_time_step_s = 0.05;
        let mut sampler3 = sample_at(path);
        let with_cap = evaluate_attack_collision(
            &spec_no_seed,
            &cfg,
            &mut sampler3,
            capped,
            &SweepOptions::default(),
        )
        .unwrap();
        assert!(!with_cap.miss && with_cap.contacts[0].outcome == "hit");
    }

    #[test]
    fn fast_target_crossing_stationary_weapon_uses_relative_motion() {
        let mut cfg = target();
        cfg.position_m = [-2.0, 0.0, 0.0];
        cfg.velocity_m_s = [4.0, 0.0];
        let shape = sphere_shape("weapon", "swept", None);
        let sp = spec(vec![shape]);
        let mut acc = accuracy();
        acc.sample_spacing_m = 0.5;
        acc.max_rotation_per_step_deg = 180.0;
        acc.max_time_step_s = 10.0;
        let mut sampler = sample_at(|_t| [0.0, 0.0, 1.08]);
        let eval =
            evaluate_attack_collision(&sp, &cfg, &mut sampler, acc, &SweepOptions::default())
                .unwrap();
        assert!(
            !eval.miss,
            "relative target motion must trigger subdivision"
        );
        assert!((eval.contacts[0].attack_time_s - 0.5).abs() < 0.06);
        assert!(eval.samples_evaluated > 3);
    }

    #[test]
    fn short_shape_specific_window_is_seeded_at_its_boundaries() {
        let cfg = target();
        let mut shape = sphere_shape("weapon", "swept", None);
        shape.source_windows = vec![window("short_window", 0.4, 0.45)];
        let sp = spec(vec![shape]);
        let mut acc = accuracy();
        acc.sample_spacing_m = 10.0;
        acc.max_rotation_per_step_deg = 180.0;
        acc.max_time_step_s = 10.0;
        let mut sampler = sample_at(|t| {
            if (t - 0.4).abs() < 1e-6 {
                [0.0, 0.0, 1.08]
            } else {
                [5.0, 0.0, 5.0]
            }
        });
        let eval =
            evaluate_attack_collision(&sp, &cfg, &mut sampler, acc, &SweepOptions::default())
                .unwrap();
        assert!(!eval.miss && eval.contacts[0].outcome == "hit");
        assert!(
            eval.sweep_samples
                .iter()
                .any(|s| (s.attack_time_s - 0.4).abs() < 1e-9)
        );
    }

    #[test]
    fn instant_contact_before_swept_contact_wins_chronologically() {
        let cfg = target();
        let swept = sphere_shape("weapon_swept", "swept", None);
        let instant = sphere_shape("weapon_instant", "instant", Some(0.2));
        let mut sp = spec(vec![swept, instant]);
        sp.active_windows = vec![window("active", 0.1, 0.6)];
        let mut swept = sp.shapes[0].clone();
        swept.source_windows = vec![window("swept_window", 0.3, 0.5)];
        sp.shapes[0] = swept;
        let mut sampler = |_t: f64| {
            Ok(vec![
                ResolvedAttackShape {
                    id: "weapon_swept".into(),
                    position: [0.0, 0.0, 1.08],
                    orientation_xyzw: [0.0, 0.0, 0.0, 1.0],
                },
                ResolvedAttackShape {
                    id: "weapon_instant".into(),
                    position: [0.0, 0.0, 1.08],
                    orientation_xyzw: [0.0, 0.0, 0.0, 1.0],
                },
            ])
        };
        let eval = evaluate_attack_collision(
            &sp,
            &cfg,
            &mut sampler,
            accuracy(),
            &SweepOptions::default(),
        )
        .unwrap();
        assert_eq!(eval.contacts.len(), 1);
        assert_eq!(eval.contacts[0].event_mode, "instant");
        assert_eq!(eval.contacts[0].shape_id, "weapon_instant");
        assert!((eval.contacts[0].attack_time_s - 0.2).abs() < 1e-9);
        let instant_status = eval
            .instant_shapes
            .iter()
            .find(|x| x.shape_id == "weapon_instant")
            .unwrap();
        assert_eq!(instant_status.status, "contact");
        assert!(eval.duplicate_contacts_suppressed >= 1);
    }

    #[test]
    fn exhausted_budget_marks_result_uncertain_and_incomplete() {
        let cfg = target();
        let shape = sphere_shape("weapon", "swept", None);
        let sp = spec(vec![shape]);
        let mut acc = accuracy();
        acc.sample_spacing_m = 0.001;
        acc.max_rotation_per_step_deg = 1.0;
        acc.max_substeps = 2;
        acc.max_time_step_s = 0.05;
        let mut sampler = sample_at(|t| [-(t - 0.5).abs() * 4.0, 0.0, 1.08]);
        let eval = evaluate_attack_collision(
            &sp,
            &cfg,
            &mut sampler,
            acc,
            &SweepOptions {
                compare_reference: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(eval.subdivision_budget_exhausted);
        assert_eq!(eval.result_status, "uncertain_incomplete");
        assert!(eval.uncertain && eval.incomplete);
        assert!(!eval.warnings.is_empty());
        assert!(!eval.reference.as_ref().unwrap().agreement);
    }

    #[test]
    fn dense_reference_is_independently_time_sampled() {
        let cfg = target();
        let shape = sphere_shape("weapon", "swept", None);
        let sp = spec(vec![shape]);
        let path = |t: f64| {
            let x = if t <= 0.25 {
                -1.0 + 4.0 * t
            } else {
                -(4.0 / 3.0) * (t - 0.25)
            };
            [x, 0.0, 1.08]
        };
        let mut acc = accuracy();
        acc.sample_spacing_m = 10.0;
        acc.max_rotation_per_step_deg = 180.0;
        acc.max_time_step_s = 0.5;
        acc.max_substeps = 512;
        let mut sampler = sample_at(path);
        let eval = evaluate_attack_collision(
            &sp,
            &cfg,
            &mut sampler,
            acc,
            &SweepOptions {
                compare_reference: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(eval.miss, "coarse adaptive grid misses the pulse at 0.25");
        let report = eval.reference.as_ref().unwrap();
        assert_eq!(report.contacts, 1);
        assert!(!report.contact_presence_match);
        assert!(!report.agreement);
    }
}
