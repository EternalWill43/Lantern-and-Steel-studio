//! Reusable deterministic pose sampling and layered composition.
//!
//! This library is independent of Character Studio's HTTP server, browser UI,
//! renderer and asset formats. It operates on joint-indexed local pose deltas
//! (`bind_local * T * R` convention) and provides:
//! - sampling of clips by source time (shortest-path slerp + linear translation),
//! - layered override/additive composition with per-joint masks, priorities,
//!   deterministic tie-breaking, smooth envelopes and interruption fades,
//! - pure timeline evaluation (scrubbing/looping/replaying the same events
//!   produces identical output),
//! - full-body/suspending overrides that hold and resume locomotion phase,
//! - claim-aware constraint hooks for future attention/IK solvers,
//! - explicit clip-sampling vs pose-composition timing.
//!
//! Higher priority wins per claimed joint; equal priority is resolved by higher
//! `order`, then lexicographically greater layer id. Input layer order never
//! affects the result. Zero mask weight always preserves the underlying local
//! pose; parent motion still propagates when the skeleton hierarchy is solved.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

pub mod layers;

pub type Quat = [f64; 4]; // xyzw
pub type Vec3 = [f64; 3];
pub const IDENTITY_Q: Quat = [0.0, 0.0, 0.0, 1.0];
pub const ZERO_T: Vec3 = [0.0, 0.0, 0.0];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SampledPose {
    pub rotations: Vec<Quat>,
    pub translations: Vec<Vec3>,
}

impl SampledPose {
    pub fn identity(joint_count: usize) -> Self {
        Self {
            rotations: vec![IDENTITY_Q; joint_count],
            translations: vec![ZERO_T; joint_count],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum InterpolationMode {
    Step,
    #[default]
    Linear,
    Smoothstep,
}

impl InterpolationMode {
    pub fn sample_alpha(self, raw: f64) -> f64 {
        let t = raw.clamp(0.0, 1.0);
        match self {
            InterpolationMode::Step => 0.0,
            InterpolationMode::Linear => t,
            InterpolationMode::Smoothstep => smoothstep(t),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PoseFrame {
    pub time: f64,
    pub rotations: Vec<Quat>,
    pub translations: Vec<Vec3>,
    /// Interpolation governing the segment leaving this frame toward the next.
    #[serde(default)]
    pub interpolation: InterpolationMode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PoseClip {
    pub clip_id: String,
    pub duration_s: f64,
    pub joint_count: usize,
    pub frames: Vec<PoseFrame>,
}

impl PoseClip {
    pub fn validate(&self) -> Result<(), String> {
        if self.clip_id.is_empty() {
            return Err("clip_id must not be empty".into());
        }
        if !self.duration_s.is_finite() || self.duration_s < 0.0 {
            return Err(format!("clip '{}' has invalid duration", self.clip_id));
        }
        if self.frames.is_empty() {
            return Err(format!("clip '{}' has no frames", self.clip_id));
        }
        let mut prev = -1.0;
        for (fi, f) in self.frames.iter().enumerate() {
            if !f.time.is_finite() || f.time < 0.0 || (fi > 0 && f.time <= prev) {
                return Err(format!(
                    "clip '{}' invalid frame time at {fi}",
                    self.clip_id
                ));
            }
            prev = f.time;
            if f.rotations.len() != self.joint_count || f.translations.len() != self.joint_count {
                return Err(format!(
                    "clip '{}' frame {fi} joint count mismatch (expected {})",
                    self.clip_id, self.joint_count
                ));
            }
            for q in &f.rotations {
                if !q.iter().all(|v| v.is_finite()) || qnorm(*q) < 1e-8 {
                    return Err(format!(
                        "clip '{}' frame {fi} invalid quaternion",
                        self.clip_id
                    ));
                }
            }
            for t in &f.translations {
                if !t.iter().all(|v| v.is_finite()) {
                    return Err(format!(
                        "clip '{}' frame {fi} invalid translation",
                        self.clip_id
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    Override,
    Additive,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RetimePoint {
    /// Time on the retimed timeline (seconds).
    pub attack_time_s: f64,
    /// Corresponding time in the source clip (seconds).
    pub source_time_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RetimeSample {
    pub source_time_s: f64,
    pub segment_index: usize,
    pub source_span_s: f64,
    pub attack_span_s: f64,
    pub playback_speed: f64,
}

pub fn validate_retime_points(points: &[RetimePoint]) -> Result<(), String> {
    if points.len() < 2 {
        return Err("retiming requires at least two points".into());
    }
    let mut prev_a = -1.0_f64;
    let mut prev_s = -1.0_f64;
    for (i, p) in points.iter().enumerate() {
        if !p.attack_time_s.is_finite() || !p.source_time_s.is_finite() {
            return Err(format!("retiming point {i} is non-finite"));
        }
        if p.attack_time_s < 0.0 || p.source_time_s < 0.0 {
            return Err(format!("retiming point {i} must be non-negative"));
        }
        if i > 0 {
            if p.attack_time_s <= prev_a + 1e-9 {
                return Err("retiming attack times must be strictly increasing".into());
            }
            if p.source_time_s <= prev_s + 1e-9 {
                return Err("retiming source times must be strictly increasing".into());
            }
        }
        prev_a = p.attack_time_s;
        prev_s = p.source_time_s;
    }
    Ok(())
}

pub fn retime_sample(points: &[RetimePoint], attack_time_s: f64) -> RetimeSample {
    if points.is_empty() {
        return RetimeSample {
            source_time_s: attack_time_s,
            segment_index: 0,
            source_span_s: 1.0,
            attack_span_s: 1.0,
            playback_speed: 1.0,
        };
    }
    if points.len() == 1 || attack_time_s <= points[0].attack_time_s {
        return RetimeSample {
            source_time_s: points[0].source_time_s,
            segment_index: 0,
            source_span_s: 0.0,
            attack_span_s: 0.0,
            playback_speed: 1.0,
        };
    }
    let last = points.len() - 1;
    if attack_time_s >= points[last].attack_time_s {
        return RetimeSample {
            source_time_s: points[last].source_time_s,
            segment_index: last,
            source_span_s: 0.0,
            attack_span_s: 0.0,
            playback_speed: 1.0,
        };
    }
    let mut idx = 0usize;
    while idx + 1 < points.len() && points[idx + 1].attack_time_s <= attack_time_s {
        idx += 1;
    }
    let a = &points[idx];
    let b = &points[(idx + 1).min(last)];
    let attack_span = (b.attack_time_s - a.attack_time_s).max(1e-12);
    let source_span = b.source_time_s - a.source_time_s;
    let frac = ((attack_time_s - a.attack_time_s) / attack_span).clamp(0.0, 1.0);
    RetimeSample {
        source_time_s: a.source_time_s + source_span * frac,
        segment_index: idx,
        source_span_s: source_span,
        attack_span_s: attack_span,
        playback_speed: source_span / attack_span,
    }
}

pub fn retime_to_source(points: &[RetimePoint], attack_time_s: f64) -> f64 {
    retime_sample(points, attack_time_s).source_time_s
}

pub fn source_to_retime(points: &[RetimePoint], source_time_s: f64) -> f64 {
    if points.is_empty() {
        return source_time_s;
    }
    if points.len() == 1 || source_time_s <= points[0].source_time_s {
        return points[0].attack_time_s;
    }
    let last = points.len() - 1;
    if source_time_s >= points[last].source_time_s {
        return points[last].attack_time_s;
    }
    let mut idx = 0usize;
    while idx + 1 < points.len() && points[idx + 1].source_time_s <= source_time_s {
        idx += 1;
    }
    let a = &points[idx];
    let b = &points[(idx + 1).min(last)];
    let span = (b.source_time_s - a.source_time_s).max(1e-12);
    let frac = ((source_time_s - a.source_time_s) / span).clamp(0.0, 1.0);
    a.attack_time_s + (b.attack_time_s - a.attack_time_s) * frac
}

// ---------------------------------------------------------------------------
// Offline collision geometry primitives (pure math; no UI/renderer/skinning)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CollisionTransform {
    pub position: Vec3,
    pub orientation_xyzw: Quat,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CollisionShape {
    pub id: String,
    /// "sphere", "capsule" or "box".
    pub shape_type: String,
    pub transform: CollisionTransform,
    /// sphere: radius in [0]; capsule: radius [0] and length along local Y [1];
    /// box: full local extents [0..3].
    pub dimensions_m: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CollisionContactGeometry {
    /// World-space point between the two surfaces.
    pub point: Vec3,
    /// Unit normal from shape A toward shape B.
    pub normal: Vec3,
    pub penetration_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CollisionMotion {
    /// Maximum displacement of representative shape points between transforms.
    pub translation_m: f64,
    /// Quaternion rotation angle in degrees.
    pub rotation_deg: f64,
}

fn cv_add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn cv_sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cv_scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn cv_dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cv_cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn cv_len(a: Vec3) -> f64 {
    cv_dot(a, a).sqrt()
}
pub fn collision_rotate_vec(q: Quat, v: Vec3) -> Vec3 {
    let q = quat_normalize(q);
    let u = [q[0], q[1], q[2]];
    let uv = cv_cross(u, v);
    let uuv = cv_cross(u, uv);
    [
        v[0] + 2.0 * (q[3] * uv[0] + uuv[0]),
        v[1] + 2.0 * (q[3] * uv[1] + uuv[1]),
        v[2] + 2.0 * (q[3] * uv[2] + uuv[2]),
    ]
}

pub fn collision_compose_transform(
    parent_position: Vec3,
    parent_orientation_xyzw: Quat,
    local_translation: Vec3,
    local_orientation_xyzw: Quat,
) -> CollisionTransform {
    let parent_q = quat_normalize(parent_orientation_xyzw);
    let local = collision_rotate_vec(parent_q, local_translation);
    CollisionTransform {
        position: cv_add(parent_position, local),
        orientation_xyzw: quat_mul(parent_q, quat_normalize(local_orientation_xyzw)),
    }
}

pub fn collision_transform_point(tf: &CollisionTransform, local: Vec3) -> Vec3 {
    cv_add(
        tf.position,
        collision_rotate_vec(tf.orientation_xyzw, local),
    )
}

fn collision_axes(q: Quat) -> [Vec3; 3] {
    [
        collision_rotate_vec(q, [1.0, 0.0, 0.0]),
        collision_rotate_vec(q, [0.0, 1.0, 0.0]),
        collision_rotate_vec(q, [0.0, 0.0, 1.0]),
    ]
}

#[derive(Clone, Copy, Debug)]
enum CollisionPrim {
    Sphere {
        center: Vec3,
        radius: f64,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f64,
    },
    Box {
        center: Vec3,
        axes: [Vec3; 3],
        half: Vec3,
    },
}

fn collision_prim(shape: &CollisionShape) -> CollisionPrim {
    let tf = &shape.transform;
    match shape.shape_type.as_str() {
        "sphere" => CollisionPrim::Sphere {
            center: tf.position,
            radius: shape.dimensions_m[0].max(0.0),
        },
        "capsule" => {
            let half_len = shape.dimensions_m[1].max(0.0) * 0.5;
            CollisionPrim::Capsule {
                a: collision_transform_point(tf, [0.0, -half_len, 0.0]),
                b: collision_transform_point(tf, [0.0, half_len, 0.0]),
                radius: shape.dimensions_m[0].max(0.0),
            }
        }
        _ => CollisionPrim::Box {
            center: tf.position,
            axes: collision_axes(tf.orientation_xyzw),
            half: [
                shape.dimensions_m[0].abs() * 0.5,
                shape.dimensions_m[1].abs() * 0.5,
                shape.dimensions_m[2].abs() * 0.5,
            ],
        },
    }
}

fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = cv_sub(b, a);
    let denom = cv_dot(ab, ab);
    if denom <= 1e-18 {
        return a;
    }
    let t = (cv_dot(cv_sub(p, a), ab) / denom).clamp(0.0, 1.0);
    cv_add(a, cv_scale(ab, t))
}

fn closest_points_between_segments(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = cv_sub(q1, p1);
    let d2 = cv_sub(q2, p2);
    let r = cv_sub(p1, p2);
    let a = cv_dot(d1, d1);
    let e = cv_dot(d2, d2);
    let f = cv_dot(d2, r);
    if a <= 1e-18 && e <= 1e-18 {
        return (p1, p2);
    }
    if a <= 1e-18 {
        let s = (f / e).clamp(0.0, 1.0);
        return (p1, cv_add(p2, cv_scale(d2, s)));
    }
    let c = cv_dot(d1, r);
    if e <= 1e-18 {
        let t = (c / a).clamp(0.0, 1.0);
        return (cv_add(p1, cv_scale(d1, t)), p2);
    }
    let b = cv_dot(d1, d2);
    let denom = a * e - b * b;
    let s = if denom > 1e-15 {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    let mut s = s;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (cv_add(p1, cv_scale(d1, s)), cv_add(p2, cv_scale(d2, t)))
}

fn point_box_closest_local(local: Vec3, half: Vec3) -> Vec3 {
    [
        local[0].clamp(-half[0], half[0]),
        local[1].clamp(-half[1], half[1]),
        local[2].clamp(-half[2], half[2]),
    ]
}

fn box_local_point(center: Vec3, axes: [Vec3; 3], p: Vec3) -> Vec3 {
    let d = cv_sub(p, center);
    [cv_dot(d, axes[0]), cv_dot(d, axes[1]), cv_dot(d, axes[2])]
}

fn box_world_point(center: Vec3, axes: [Vec3; 3], local: Vec3) -> Vec3 {
    cv_add(
        center,
        cv_add(
            cv_scale(axes[0], local[0]),
            cv_add(cv_scale(axes[1], local[1]), cv_scale(axes[2], local[2])),
        ),
    )
}

fn point_box_distance_sq(p: Vec3, center: Vec3, axes: [Vec3; 3], half: Vec3) -> f64 {
    let local = box_local_point(center, axes, p);
    let clamped = point_box_closest_local(local, half);
    let dx = local[0] - clamped[0];
    let dy = local[1] - clamped[1];
    let dz = local[2] - clamped[2];
    dx * dx + dy * dy + dz * dz
}

fn sphere_sphere(ca: Vec3, ra: f64, cb: Vec3, rb: f64) -> Option<CollisionContactGeometry> {
    let delta = cv_sub(cb, ca);
    let dist = cv_len(delta);
    if dist > ra + rb + 1e-9 {
        return None;
    }
    let normal = if dist > 1e-12 {
        cv_scale(delta, 1.0 / dist)
    } else {
        [1.0, 0.0, 0.0]
    };
    let point = cv_scale(
        cv_add(
            cv_add(ca, cv_scale(normal, ra)),
            cv_sub(cb, cv_scale(normal, rb)),
        ),
        0.5,
    );
    Some(CollisionContactGeometry {
        point,
        normal,
        penetration_m: (ra + rb - dist).max(0.0),
    })
}

fn sphere_capsule(
    center: Vec3,
    radius: f64,
    a: Vec3,
    b: Vec3,
    cap_radius: f64,
) -> Option<CollisionContactGeometry> {
    let closest = closest_point_on_segment(center, a, b);
    let delta = cv_sub(closest, center);
    let dist = cv_len(delta);
    if dist > radius + cap_radius + 1e-9 {
        return None;
    }
    let normal = if dist > 1e-12 {
        cv_scale(delta, 1.0 / dist)
    } else {
        [1.0, 0.0, 0.0]
    };
    let point = cv_scale(
        cv_add(
            cv_add(center, cv_scale(normal, radius)),
            cv_sub(closest, cv_scale(normal, cap_radius)),
        ),
        0.5,
    );
    Some(CollisionContactGeometry {
        point,
        normal,
        penetration_m: (radius + cap_radius - dist).max(0.0),
    })
}

fn sphere_box(
    center: Vec3,
    radius: f64,
    box_center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
) -> Option<CollisionContactGeometry> {
    let local = box_local_point(box_center, axes, center);
    let clamped = point_box_closest_local(local, half);
    let outside = local[0] != clamped[0] || local[1] != clamped[1] || local[2] != clamped[2];
    if outside {
        let closest = box_world_point(box_center, axes, clamped);
        let delta = cv_sub(closest, center);
        let dist = cv_len(delta);
        if dist > radius + 1e-9 {
            return None;
        }
        let normal = if dist > 1e-12 {
            cv_scale(delta, 1.0 / dist)
        } else {
            [1.0, 0.0, 0.0]
        };
        let point = cv_scale(
            cv_add(cv_add(center, cv_scale(normal, radius)), closest),
            0.5,
        );
        Some(CollisionContactGeometry {
            point,
            normal,
            penetration_m: (radius - dist).max(0.0),
        })
    } else {
        let mut best_axis = 0usize;
        let mut best_face = f64::INFINITY;
        for i in 0..3 {
            let face = half[i] - local[i].abs();
            if face < best_face {
                best_face = face;
                best_axis = i;
            }
        }
        let sign = if local[best_axis] >= 0.0 { 1.0 } else { -1.0 };
        Some(CollisionContactGeometry {
            point: center,
            normal: cv_scale(axes[best_axis], sign),
            penetration_m: (radius + best_face.max(0.0)).max(0.0),
        })
    }
}

fn capsule_capsule(
    a0: Vec3,
    a1: Vec3,
    ra: f64,
    b0: Vec3,
    b1: Vec3,
    rb: f64,
) -> Option<CollisionContactGeometry> {
    let (qa, qb) = closest_points_between_segments(a0, a1, b0, b1);
    let delta = cv_sub(qb, qa);
    let dist = cv_len(delta);
    if dist > ra + rb + 1e-9 {
        return None;
    }
    let normal = if dist > 1e-12 {
        cv_scale(delta, 1.0 / dist)
    } else {
        [1.0, 0.0, 0.0]
    };
    let point = cv_scale(
        cv_add(
            cv_add(qa, cv_scale(normal, ra)),
            cv_sub(qb, cv_scale(normal, rb)),
        ),
        0.5,
    );
    Some(CollisionContactGeometry {
        point,
        normal,
        penetration_m: (ra + rb - dist).max(0.0),
    })
}

fn capsule_box(
    a: Vec3,
    b: Vec3,
    radius: f64,
    box_center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
) -> Option<CollisionContactGeometry> {
    let seg_dir = cv_sub(b, a);
    let dist_at = |t: f64| {
        let p = cv_add(a, cv_scale(seg_dir, t));
        point_box_distance_sq(p, box_center, axes, half)
    };
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..48 {
        let m1 = lo + (hi - lo) / 3.0;
        let m2 = hi - (hi - lo) / 3.0;
        if dist_at(m1) <= dist_at(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let t = (lo + hi) * 0.5;
    let q = cv_add(a, cv_scale(seg_dir, t));
    let local = box_local_point(box_center, axes, q);
    let clamped = point_box_closest_local(local, half);
    let inside = local[0] == clamped[0] && local[1] == clamped[1] && local[2] == clamped[2];
    if inside {
        let mut best_axis = 0usize;
        let mut best_face = f64::INFINITY;
        for i in 0..3 {
            let face = half[i] - local[i].abs();
            if face < best_face {
                best_face = face;
                best_axis = i;
            }
        }
        let sign = if local[best_axis] >= 0.0 { 1.0 } else { -1.0 };
        Some(CollisionContactGeometry {
            point: q,
            normal: cv_scale(axes[best_axis], sign),
            penetration_m: (radius + best_face.max(0.0)).max(0.0),
        })
    } else {
        let closest = box_world_point(box_center, axes, clamped);
        let delta = cv_sub(closest, q);
        let dist = cv_len(delta);
        if dist > radius + 1e-9 {
            return None;
        }
        let normal = if dist > 1e-12 {
            cv_scale(delta, 1.0 / dist)
        } else {
            [1.0, 0.0, 0.0]
        };
        let point = cv_scale(cv_add(cv_add(q, cv_scale(normal, radius)), closest), 0.5);
        Some(CollisionContactGeometry {
            point,
            normal,
            penetration_m: (radius - dist).max(0.0),
        })
    }
}

fn box_box(
    ca: Vec3,
    aa: [Vec3; 3],
    ha: Vec3,
    cb: Vec3,
    ab: [Vec3; 3],
    hb: Vec3,
) -> Option<CollisionContactGeometry> {
    let mut axes: Vec<Vec3> = Vec::with_capacity(15);
    for ax in aa.iter().chain(ab.iter()) {
        axes.push(*ax);
    }
    for &ax_a in &aa {
        for &ax_b in &ab {
            let c = cv_cross(ax_a, ax_b);
            let l = cv_len(c);
            if l > 1e-9 {
                axes.push(cv_scale(c, 1.0 / l));
            }
        }
    }
    let delta = cv_sub(cb, ca);
    let mut min_overlap = f64::INFINITY;
    let mut best_axis = [1.0, 0.0, 0.0];
    for n in axes {
        let ra = ha[0] * cv_dot(n, aa[0]).abs()
            + ha[1] * cv_dot(n, aa[1]).abs()
            + ha[2] * cv_dot(n, aa[2]).abs();
        let rb = hb[0] * cv_dot(n, ab[0]).abs()
            + hb[1] * cv_dot(n, ab[1]).abs()
            + hb[2] * cv_dot(n, ab[2]).abs();
        let d = cv_dot(delta, n);
        let overlap = ra + rb - d.abs();
        if overlap < -1e-9 {
            return None;
        }
        if overlap < min_overlap {
            min_overlap = overlap;
            best_axis = if d >= 0.0 { n } else { cv_scale(n, -1.0) };
        }
    }
    let support_a = cv_add(
        cv_add(
            cv_scale(aa[0], ha[0] * cv_dot(best_axis, aa[0]).signum()),
            cv_scale(aa[1], ha[1] * cv_dot(best_axis, aa[1]).signum()),
        ),
        cv_scale(aa[2], ha[2] * cv_dot(best_axis, aa[2]).signum()),
    );
    let support_b = cv_add(
        cv_add(
            cv_scale(ab[0], hb[0] * cv_dot(best_axis, ab[0]).signum()),
            cv_scale(ab[1], hb[1] * cv_dot(best_axis, ab[1]).signum()),
        ),
        cv_scale(ab[2], hb[2] * cv_dot(best_axis, ab[2]).signum()),
    );
    let point = cv_scale(cv_add(cv_add(ca, support_a), cv_sub(cb, support_b)), 0.5);
    Some(CollisionContactGeometry {
        point,
        normal: best_axis,
        penetration_m: min_overlap.max(0.0),
    })
}

/// Intersect two world-space collision shapes using exact primitive tests for
/// sphere/capsule/box pairs. The returned normal points from `a` to `b`.
pub fn collision_shapes_intersect(
    a: &CollisionShape,
    b: &CollisionShape,
) -> Option<CollisionContactGeometry> {
    let pa = collision_prim(a);
    let pb = collision_prim(b);
    match (pa, pb) {
        (
            CollisionPrim::Sphere {
                center: ca,
                radius: ra,
            },
            CollisionPrim::Sphere {
                center: cb,
                radius: rb,
            },
        ) => sphere_sphere(ca, ra, cb, rb),
        (CollisionPrim::Sphere { center, radius }, CollisionPrim::Capsule { a, b, radius: rb }) => {
            sphere_capsule(center, radius, a, b, rb)
        }
        (CollisionPrim::Capsule { a, b, radius: ra }, CollisionPrim::Sphere { center, radius }) => {
            sphere_capsule(center, radius, a, b, ra).map(|mut c| {
                c.normal = cv_scale(c.normal, -1.0);
                c
            })
        }
        (
            CollisionPrim::Sphere { center, radius },
            CollisionPrim::Box {
                center: bc,
                axes,
                half,
            },
        ) => sphere_box(center, radius, bc, axes, half),
        (
            CollisionPrim::Box {
                center: bc,
                axes,
                half,
            },
            CollisionPrim::Sphere { center, radius },
        ) => sphere_box(center, radius, bc, axes, half).map(|mut c| {
            c.normal = cv_scale(c.normal, -1.0);
            c
        }),
        (
            CollisionPrim::Capsule {
                a: a0,
                b: a1,
                radius: ra,
            },
            CollisionPrim::Capsule {
                a: b0,
                b: b1,
                radius: rb,
            },
        ) => capsule_capsule(a0, a1, ra, b0, b1, rb),
        (
            CollisionPrim::Capsule {
                a: a0,
                b: a1,
                radius,
            },
            CollisionPrim::Box { center, axes, half },
        ) => capsule_box(a0, a1, radius, center, axes, half),
        (
            CollisionPrim::Box { center, axes, half },
            CollisionPrim::Capsule {
                a: a0,
                b: a1,
                radius,
            },
        ) => capsule_box(a0, a1, radius, center, axes, half).map(|mut c| {
            c.normal = cv_scale(c.normal, -1.0);
            c
        }),
        (
            CollisionPrim::Box {
                center: ca,
                axes: aa,
                half: ha,
            },
            CollisionPrim::Box {
                center: cb,
                axes: ab,
                half: hb,
            },
        ) => box_box(ca, aa, ha, cb, ab, hb),
    }
}

/// Local representative points for motion/sweep bounds.
pub fn collision_shape_local_points(shape_type: &str, dimensions_m: Vec3) -> Vec<Vec3> {
    match shape_type {
        "sphere" => vec![[0.0, 0.0, 0.0]],
        "capsule" => {
            let h = dimensions_m[1].abs() * 0.5;
            vec![[0.0, -h, 0.0], [0.0, h, 0.0]]
        }
        _ => {
            let hx = dimensions_m[0].abs() * 0.5;
            let hy = dimensions_m[1].abs() * 0.5;
            let hz = dimensions_m[2].abs() * 0.5;
            vec![
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [-hx, hy, -hz],
                [hx, hy, -hz],
                [-hx, -hy, hz],
                [hx, -hy, hz],
                [-hx, hy, hz],
                [hx, hy, hz],
            ]
        }
    }
}

/// Geometry segment endpoints used for sweep-path rendering: capsule base/tip
/// endpoints, sphere center twice, or box center plus local-Y extent.
pub fn collision_shape_segment_endpoints(shape: &CollisionShape) -> [Vec3; 2] {
    match shape.shape_type.as_str() {
        "sphere" => [shape.transform.position, shape.transform.position],
        "capsule" => {
            let h = shape.dimensions_m[1].abs() * 0.5;
            [
                collision_transform_point(&shape.transform, [0.0, -h, 0.0]),
                collision_transform_point(&shape.transform, [0.0, h, 0.0]),
            ]
        }
        _ => {
            let h = shape.dimensions_m[2].abs() * 0.5;
            [
                collision_transform_point(&shape.transform, [0.0, 0.0, -h]),
                collision_transform_point(&shape.transform, [0.0, 0.0, h]),
            ]
        }
    }
}

pub fn collision_motion_between(
    shape_type: &str,
    dimensions_m: Vec3,
    a: &CollisionTransform,
    b: &CollisionTransform,
) -> CollisionMotion {
    let points = collision_shape_local_points(shape_type, dimensions_m);
    let mut max_translation = 0.0_f64;
    for p in points {
        let pa = collision_transform_point(a, p);
        let pb = collision_transform_point(b, p);
        max_translation = max_translation.max(cv_len(cv_sub(pb, pa)));
    }
    let qa = quat_normalize(a.orientation_xyzw);
    let qb = quat_normalize(b.orientation_xyzw);
    let dot = (qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3])
        .abs()
        .clamp(0.0, 1.0);
    CollisionMotion {
        translation_m: max_translation,
        rotation_deg: 2.0 * dot.acos().to_degrees(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerEvent {
    pub id: String,
    pub clip_id: String,
    pub start_time: f64,
    pub priority: i32,
    #[serde(default)]
    pub order: u32,
    pub blend_mode: BlendMode,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default)]
    pub blend_in_s: f64,
    #[serde(default)]
    pub blend_out_s: f64,
    /// Optional explicit active-window duration; defaults to clip duration / speed.
    #[serde(default)]
    pub duration_s: Option<f64>,
    #[serde(default)]
    pub looped: bool,
    #[serde(default = "one")]
    pub speed: f64,
    #[serde(default)]
    pub mask: Vec<f64>,
    #[serde(default)]
    pub interrupt_group: Option<String>,
    #[serde(default)]
    pub interrupt_previous: bool,
    #[serde(default)]
    pub interrupt_blend_s: f64,
    /// Full-body override: while active, the locomotion clock is held (phase
    /// resumes without reset after the override ends).
    #[serde(default)]
    pub suspend_locomotion: bool,
    /// If false, procedural constraints may not modify joints claimed by this layer.
    #[serde(default)]
    pub allow_constraints: bool,
    /// Optional piecewise-linear retiming map from event-local timeline time to
    /// source-clip time. Empty preserves legacy speed-only sampling.
    #[serde(default)]
    pub retiming: Vec<RetimePoint>,
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompositionConfig {
    pub joint_count: usize,
    pub locomotion_clip_id: String,
    #[serde(default = "one_bool")]
    pub locomotion_looped: bool,
    #[serde(default = "one")]
    pub locomotion_speed: f64,
    #[serde(default)]
    pub events: Vec<LayerEvent>,
    /// Optional continuous directional locomotion base. When present it
    /// replaces the single-clip locomotion sample; existing single-clip
    /// configs remain compatible when this is absent.
    #[serde(default)]
    pub directional: Option<DirectionalLocomotionConfig>,
    /// Joints turned on top of a clip each time it is sampled, by clip id.
    /// Keeps arms clear of a particular body without touching the clip.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clip_turns: BTreeMap<String, Vec<ClipTurn>>,
}

/// An extra turn of one joint over the length of a clip.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipTurn {
    pub joint: usize,
    /// Unit axis in the joint's own bind frame.
    pub axis: [f64; 3],
    /// `[clip time in seconds, degrees]`, in order; linear in between.
    pub keys: Vec<[f64; 2]>,
    /// The clip's own hand targets are solved first, so the evaluator adds this
    /// turn with [`apply_solved_turns`] and [`compose`] leaves it out.
    #[serde(default)]
    pub after_ik: bool,
}

impl ClipTurn {
    fn degrees(&self, t: f64) -> f64 {
        let next = self.keys.partition_point(|k| k[0] <= t);
        match (
            next.checked_sub(1).map(|i| self.keys[i]),
            self.keys.get(next),
        ) {
            (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]),
            (Some(k), None) => k[1],
            (None, k) => k.map_or(0.0, |k| k[1]),
        }
    }
}

impl ClipTurn {
    fn apply(&self, t: f64, weight: f64, rotations: &mut [Quat]) {
        let q = quat_axis_angle(self.axis, (self.degrees(t) * weight).to_radians());
        rotations[self.joint] = quat_mul(q, rotations[self.joint]);
    }
}

type ClipTurns = BTreeMap<String, Vec<ClipTurn>>;

/// [`sample_clip`] with the turns listed for that clip added.
fn sample_turned(turns: &ClipTurns, clip: &PoseClip, time_s: f64, looped: bool) -> SampledPose {
    let mut out = sample_clip(clip, time_s, looped);
    let Some(turns) = turns.get(&clip.clip_id) else {
        return out;
    };
    let duration = clip
        .duration_s
        .max(clip.frames.last().map_or(0.0, |f| f.time));
    let t = timeline_time(time_s, duration, looped);
    for turn in turns.iter().filter(|t| !t.after_ik) {
        turn.apply(t, 1.0, &mut out.rotations);
    }
    out
}

/// Turns left for after a clip's own hand targets are solved. `weight` is how
/// far the clip is blended in.
pub fn apply_solved_turns(
    config: &CompositionConfig,
    clip_id: &str,
    clip_time_s: f64,
    weight: f64,
    rotations: &mut [Quat],
) {
    let turns = config.clip_turns.get(clip_id).into_iter().flatten();
    for turn in turns.filter(|t| t.after_ik) {
        turn.apply(clip_time_s, weight, rotations);
    }
}

fn validate_clip_turns(turns: &ClipTurns, n: usize) -> Result<(), String> {
    for (id, turn) in turns
        .iter()
        .flat_map(|(id, t)| t.iter().map(move |t| (id, t)))
    {
        let unit = (turn.axis.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-6;
        let ordered = turn.keys.windows(2).all(|k| k[0][0] < k[1][0]);
        let finite = turn.keys.iter().flatten().all(|v| v.is_finite());
        if turn.joint >= n || !unit || !ordered || !finite {
            return Err(format!("clip_turns of '{id}' are invalid"));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalSlot {
    pub angle_deg: f64,
    pub clip_id: String,
    #[serde(default)]
    pub phase_offset_cycles: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VelocityKey {
    pub time_s: f64,
    pub vx: f64,
    pub vy: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalUpperOverride {
    pub clip_id: String,
    pub mask: Vec<f64>,
    #[serde(default = "default_override_priority")]
    pub priority: i32,
    #[serde(default)]
    pub allow_constraints: bool,
}

fn default_override_priority() -> i32 {
    10
}
fn default_velocity_interpolation() -> String {
    "linear".into()
}
fn default_idle_blend_speed() -> f64 {
    0.20
}
fn default_direction_transition_ms() -> f64 {
    100.0
}
fn default_movement_frame() -> String {
    "actor_local".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalLocomotionConfig {
    #[serde(default)]
    pub family_id: String,
    #[serde(default)]
    pub family_label: String,
    #[serde(default)]
    pub status: String,
    #[serde(default = "default_direction_mode")]
    pub mode: String,
    pub slots: Vec<DirectionalSlot>,
    pub stride_length_m: f64,
    #[serde(default)]
    pub phase_origin_cycles: f64,
    pub velocity: [f64; 2],
    #[serde(default)]
    pub velocity_keys: Vec<VelocityKey>,
    #[serde(default = "default_velocity_interpolation")]
    pub velocity_interpolation: String,
    #[serde(default = "default_idle_blend_speed")]
    pub idle_blend_speed_m_s: f64,
    /// Animation-only crossfade/history window for direction/speed changes in
    /// milliseconds. Phase is always integrated from the unchanged velocity
    /// track; this only smooths the sampled directional pose blend.
    #[serde(default = "default_direction_transition_ms")]
    pub direction_transition_ms: f64,
    /// "actor_local" (default; velocity is relative to actor facing) or
    /// "world" (velocity is world/stage movement input, converted to
    /// actor-local for gait blending using `actor_yaw_deg`).
    #[serde(default = "default_movement_frame")]
    pub movement_frame: String,
    /// Current actor facing yaw in degrees (0 = canonical +Y, 90 = +X).
    #[serde(default)]
    pub actor_yaw_deg: f64,
    #[serde(default)]
    pub upper_override: Option<DirectionalUpperOverride>,
    #[serde(default)]
    pub proxies: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

fn default_direction_mode() -> String {
    "eight_directional".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DirectionalWeight {
    pub angle_deg: f64,
    pub clip_id: String,
    pub weight: f64,
    pub phase_offset_cycles: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectionalLocomotionResult {
    pub family_id: String,
    pub family_label: String,
    pub status: String,
    pub mode: String,
    pub phase_cycles: f64,
    pub phase_origin_cycles: f64,
    pub distance_m: f64,
    pub speed_m_s: f64,
    pub direction_deg: f64,
    pub velocity: [f64; 2],
    pub stride_length_m: f64,
    pub locomotion_weight: f64,
    pub smoothed_speed_m_s: f64,
    pub direction_transition_ms: f64,
    pub movement_frame: String,
    pub actor_yaw_deg: f64,
    pub world_velocity: [f64; 2],
    pub world_direction_deg: f64,
    pub weights: Vec<DirectionalWeight>,
    pub upper_override_clip: Option<String>,
    pub upper_override_applied: bool,
}

fn one_bool() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Claim {
    pub layer_id: String,
    pub priority: i32,
    pub order: u32,
    pub allow_constraints: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conflict {
    pub joint: usize,
    pub existing_layer: String,
    pub incoming_layer: String,
    pub winner_layer: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveLayer {
    pub id: String,
    pub effective_envelope: f64,
    pub priority: i32,
    pub order: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComposedPose {
    pub time_s: f64,
    pub locomotion_time_s: f64,
    pub pose: SampledPose,
    pub claims: Vec<Option<Claim>>,
    pub active_layers: Vec<ActiveLayer>,
    pub conflicts: Vec<Conflict>,
    #[serde(default)]
    pub directional: Option<DirectionalLocomotionResult>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ComposeTimings {
    pub clip_sampling_ms: f64,
    pub pose_composition_ms: f64,
    pub total_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstraintRequest {
    pub id: String,
    pub weights: Vec<f64>,
    pub rotations: Vec<Option<Quat>>,
    pub translations: Vec<Option<Vec3>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstraintReport {
    pub constrained_joints: Vec<usize>,
    pub skipped_claimed_joints: Vec<usize>,
}

// ---------------------------------------------------------------------------
// Math (f64, explicit to match the browser reference evaluator)
// ---------------------------------------------------------------------------

fn qnorm(q: Quat) -> f64 {
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt()
}

pub fn quat_normalize(q: Quat) -> Quat {
    let n = qnorm(q);
    if n > 1e-20 {
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    } else {
        IDENTITY_Q
    }
}

pub fn quat_mul(a: Quat, b: Quat) -> Quat {
    let ax = a[0];
    let ay = a[1];
    let az = a[2];
    let aw = a[3];
    let bx = b[0];
    let by = b[1];
    let bz = b[2];
    let bw = b[3];
    quat_normalize([
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ])
}

pub fn quat_slerp(a: Quat, b: Quat, t: f64) -> Quat {
    let t = t.clamp(0.0, 1.0);
    let mut b = b;
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    if dot > 0.9995 {
        return quat_normalize([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_t = theta.sin();
    let w0 = ((1.0 - t) * theta).sin() / sin_t;
    let w1 = (t * theta).sin() / sin_t;
    quat_normalize([
        a[0] * w0 + b[0] * w1,
        a[1] * w0 + b[1] * w1,
        a[2] * w0 + b[2] * w1,
        a[3] * w0 + b[3] * w1,
    ])
}

fn lerp3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn smoothstep(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Quaternion conjugate/inverse for a unit quaternion (normalizes first).
pub fn quat_inv(q: Quat) -> Quat {
    let q = quat_normalize(q);
    [-q[0], -q[1], -q[2], q[3]]
}

/// Rotation quaternion from an axis (any non-zero length) and angle radians.
pub fn quat_axis_angle(axis: Vec3, angle: f64) -> Quat {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if len < 1e-15 || !angle.is_finite() {
        return IDENTITY_Q;
    }
    let s = (angle * 0.5).sin() / len;
    quat_normalize([axis[0] * s, axis[1] * s, axis[2] * s, (angle * 0.5).cos()])
}

/// Shortest-arc quaternion rotating unit direction `from` to unit direction `to`.
pub fn quat_rotation_between(from: Vec3, to: Vec3) -> Quat {
    let a = normalize3(from);
    let b = normalize3(to);
    if a == ZERO_T || b == ZERO_T {
        return IDENTITY_Q;
    }
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    if dot > 0.9999995 {
        return IDENTITY_Q;
    }
    if dot < -0.9999995 {
        // Pick a deterministic perpendicular axis for an exactly opposite pair.
        let axis = if a[2].abs() < 0.9 {
            normalize3(cross3(a, [0.0, 0.0, 1.0]))
        } else {
            normalize3(cross3(a, [1.0, 0.0, 0.0]))
        };
        return quat_axis_angle(axis, std::f64::consts::PI);
    }
    let c = cross3(a, b);
    quat_normalize([c[0], c[1], c[2], 1.0 + dot])
}

fn cross3(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: Vec3) -> Vec3 {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-15 {
        ZERO_T
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

/// Apply an actor/world-axis rotation on top of a joint's current world
/// orientation by updating its rest-local pose delta. Local convention:
/// world = parent_world * bind_local * delta. Formula:
/// delta' = delta * conj(world) * world_delta * world.
pub fn apply_world_delta_to_local(delta: Quat, world: Quat, world_delta: Quat) -> Quat {
    let w = quat_normalize(world);
    let d = quat_normalize(world_delta);
    let relative = quat_mul(quat_mul(quat_inv(w), d), w);
    quat_mul(delta, relative)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AimSolution {
    pub valid: bool,
    pub yaw_rad: f64,
    pub pitch_rad: f64,
    pub raw_angle_rad: f64,
    pub deadzone: bool,
    pub clamped_to_cone: bool,
    pub clamped_to_limits: bool,
}

/// Compute yaw (about +Z; positive turns canonical +Y toward -X / character's
/// left/right convention) and pitch (about +X; positive raises toward +Z) to aim
/// canonical forward (+Y) at `direction`. Applies dead zone, cone half-angle
/// and per-axis max limits. Zero/degenerate direction returns invalid neutral.
pub fn aim_yaw_pitch(
    direction: Vec3,
    deadzone_deg: f64,
    cone_half_angle_deg: f64,
    max_yaw_deg: f64,
    max_pitch_deg: f64,
) -> AimSolution {
    let len =
        (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2])
            .sqrt();
    if !len.is_finite() || len < 1e-6 {
        return AimSolution {
            valid: false,
            yaw_rad: 0.0,
            pitch_rad: 0.0,
            raw_angle_rad: 0.0,
            deadzone: false,
            clamped_to_cone: false,
            clamped_to_limits: false,
        };
    }
    let d = [direction[0] / len, direction[1] / len, direction[2] / len];
    let raw_angle = d[1].clamp(-1.0, 1.0).acos();
    let deadzone = raw_angle <= deadzone_deg.to_radians();
    if deadzone {
        return AimSolution {
            valid: true,
            yaw_rad: 0.0,
            pitch_rad: 0.0,
            raw_angle_rad: raw_angle,
            deadzone: true,
            clamped_to_cone: false,
            clamped_to_limits: false,
        };
    }
    let mut yaw = (-d[0]).atan2(d[1]);
    let mut pitch = d[2].atan2(d[0].hypot(d[1]));
    let mut clamped_cone = false;
    let mut clamped_limits = false;
    let cone = cone_half_angle_deg
        .to_radians()
        .clamp(0.0, std::f64::consts::PI - 1e-6);
    if raw_angle > cone {
        let s = cone / raw_angle;
        yaw *= s;
        pitch *= s;
        clamped_cone = true;
    }
    let max_yaw = max_yaw_deg.to_radians().max(0.0);
    let max_pitch = max_pitch_deg.to_radians().max(0.0);
    if yaw.abs() > max_yaw {
        yaw = yaw.signum() * max_yaw;
        clamped_limits = true;
    }
    if pitch.abs() > max_pitch {
        pitch = pitch.signum() * max_pitch;
        clamped_limits = true;
    }
    AimSolution {
        valid: true,
        yaw_rad: yaw,
        pitch_rad: pitch,
        raw_angle_rad: raw_angle,
        deadzone: false,
        clamped_to_cone: clamped_cone,
        clamped_to_limits: clamped_limits,
    }
}

/// World rotation Rz(yaw) * Rx(pitch) that maps canonical +Y to the aimed
/// direction when applied to a joint's current world orientation.
pub fn world_aim_quat(yaw_rad: f64, pitch_rad: f64) -> Quat {
    let qz = quat_axis_angle([0.0, 0.0, 1.0], yaw_rad);
    let qx = quat_axis_angle([1.0, 0.0, 0.0], pitch_rad);
    quat_mul(qz, qx)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TwoBoneIk {
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub clamped: bool,
    pub reachable: bool,
    pub requested_distance: f64,
    pub solved_distance: f64,
}

/// Analytical two-bone IK positions in one coordinate frame. `pole` is a
/// direction/point hint for the elbow side (typically current elbow - root).
/// The returned wrist lies on the root->target ray clamped to reachable range.
pub fn two_bone_ik(root: Vec3, target: Vec3, pole: Vec3, l1: f64, l2: f64) -> TwoBoneIk {
    let to_t = [
        target[0] + (-root[0]),
        target[1] + (-root[1]),
        target[2] + (-root[2]),
    ];
    let requested = (to_t[0] * to_t[0] + to_t[1] * to_t[1] + to_t[2] * to_t[2]).sqrt();
    let min_d = (l1 - l2).abs() + 1e-6;
    let max_d = (l1 + l2) - 1e-6;
    let solved = requested.clamp(min_d.min(max_d), max_d);
    let clamped = (solved - requested).abs() > 1e-9;
    let mut dir = normalize3(to_t);
    if dir == ZERO_T {
        dir = [0.0, 1.0, 0.0];
    }
    let wrist = [
        root[0] + dir[0] * solved,
        root[1] + dir[1] * solved,
        root[2] + dir[2] * solved,
    ];
    // Project the pole hint perpendicular to root->target.
    let dot = pole[0] * dir[0] + pole[1] * dir[1] + pole[2] * dir[2];
    let mut perp = [
        pole[0] - dir[0] * dot,
        pole[1] - dir[1] * dot,
        pole[2] - dir[2] * dot,
    ];
    if (perp[0] * perp[0] + perp[1] * perp[1] + perp[2] * perp[2]).sqrt() < 1e-7 {
        let fallback = if dir[2].abs() < 0.9 {
            [0.0, 0.0, -1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let d2 = fallback[0] * dir[0] + fallback[1] * dir[1] + fallback[2] * dir[2];
        perp = [
            fallback[0] - dir[0] * d2,
            fallback[1] - dir[1] * d2,
            fallback[2] - dir[2] * d2,
        ];
    }
    let perp = normalize3(perp);
    let l1c = l1.max(1e-9);
    let l2c = l2.max(1e-9);
    let a = (l1c * l1c - l2c * l2c + solved * solved) / (2.0 * solved.max(1e-9));
    let h = (l1c * l1c - a * a).max(0.0).sqrt();
    let elbow = [
        root[0] + dir[0] * a + perp[0] * h,
        root[1] + dir[1] * a + perp[1] * h,
        root[2] + dir[2] * a + perp[2] * h,
    ];
    TwoBoneIk {
        elbow,
        wrist,
        clamped,
        reachable: !clamped,
        requested_distance: requested,
        solved_distance: solved,
    }
}

/// Wrap a timeline time into `[0, duration)` when looping; otherwise clamp.
pub fn timeline_time(time_s: f64, duration_s: f64, looped: bool) -> f64 {
    if !time_s.is_finite() {
        return 0.0;
    }
    if looped && duration_s > 0.0 {
        time_s.rem_euclid(duration_s)
    } else {
        time_s.clamp(0.0, duration_s.max(0.0))
    }
}

pub fn sample_clip(clip: &PoseClip, time_s: f64, looped: bool) -> SampledPose {
    let mut out = SampledPose::identity(clip.joint_count);
    sample_clip_into(clip, time_s, looped, &mut out);
    out
}

/// [`sample_clip`] into an existing pose of the same joint count.
pub fn sample_clip_into(clip: &PoseClip, time_s: f64, looped: bool, out: &mut SampledPose) {
    let frames = &clip.frames;
    let Some(last) = frames.last() else {
        out.rotations.fill(IDENTITY_Q);
        out.translations.fill(ZERO_T);
        return;
    };
    let duration = clip.duration_s.max(last.time);
    let t = if looped && duration > 0.0 {
        time_s.rem_euclid(duration)
    } else {
        time_s.clamp(0.0, duration)
    };
    let hold = if frames.len() == 1 || t <= frames[0].time + 1e-12 {
        Some(&frames[0])
    } else if t >= last.time - 1e-12 {
        Some(last)
    } else {
        None
    };
    if let Some(f) = hold {
        out.rotations.copy_from_slice(&f.rotations);
        out.translations.copy_from_slice(&f.translations);
        return;
    }
    let next = frames.partition_point(|f| f.time <= t + 1e-12);
    let (a, b) = (&frames[next - 1], &frames[next]);
    let span = (b.time - a.time).max(1e-12);
    let alpha = a
        .interpolation
        .sample_alpha(((t - a.time) / span).clamp(0.0, 1.0));
    for j in 0..clip.joint_count {
        out.rotations[j] = quat_slerp(a.rotations[j], b.rotations[j], alpha);
        out.translations[j] = lerp3(a.translations[j], b.translations[j], alpha);
    }
}

fn event_window(
    event: &LayerEvent,
    clips: &BTreeMap<String, PoseClip>,
) -> Result<(f64, f64), String> {
    let clip = clips.get(&event.clip_id).ok_or_else(|| {
        format!(
            "layer '{}' references unknown clip '{}'",
            event.id, event.clip_id
        )
    })?;
    let speed = if event.speed.is_finite() && event.speed.abs() > 1e-9 {
        event.speed
    } else {
        1.0
    };
    let duration = event
        .duration_s
        .unwrap_or(clip.duration_s / speed.abs())
        .max(0.0);
    Ok((event.start_time, event.start_time + duration))
}

fn raw_envelope(t: f64, start: f64, end: f64, blend_in: f64, blend_out: f64) -> f64 {
    if t < start - 1e-12 || t > end + 1e-12 {
        return 0.0;
    }
    let win = if blend_in > 1e-12 {
        smoothstep((t - start) / blend_in)
    } else {
        1.0
    };
    let wout = if blend_out > 1e-12 {
        smoothstep((end - t) / blend_out)
    } else {
        1.0
    };
    win.min(wout).clamp(0.0, 1.0)
}

fn interruption_fade(event: &LayerEvent, all: &[LayerEvent], t: f64) -> f64 {
    let Some(group) = event.interrupt_group.as_deref() else {
        return 1.0;
    };
    let mut fade = 1.0_f64;
    for other in all {
        if other.id == event.id
            || !other.interrupt_previous
            || other.interrupt_group.as_deref() != Some(group)
            || other.start_time < event.start_time - 1e-12
            || t < other.start_time
        {
            continue;
        }
        let span = other.interrupt_blend_s.max(0.0);
        let f = if span <= 1e-12 {
            0.0
        } else {
            1.0 - smoothstep((t - other.start_time) / span)
        };
        fade = fade.min(f);
    }
    fade.clamp(0.0, 1.0)
}

/// Time removed from the locomotion clock by active/past suspending overrides.
fn suspended_time_before(t: f64, events: &[LayerEvent], clips: &BTreeMap<String, PoseClip>) -> f64 {
    let mut intervals = Vec::<(f64, f64)>::new();
    for ev in events {
        if !ev.suspend_locomotion {
            continue;
        }
        if let Ok((start, end)) = event_window(ev, clips) {
            let a = start.max(0.0);
            let b = end.min(t);
            if b > a {
                intervals.push((a, b));
            }
        }
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut total = 0.0;
    let mut cur_start: Option<f64> = None;
    let mut cur_end = 0.0;
    for (a, b) in intervals {
        if let Some(s) = cur_start {
            if a <= cur_end + 1e-12 {
                cur_end = cur_end.max(b);
            } else {
                total += cur_end - s;
                cur_start = Some(a);
                cur_end = b;
            }
        } else {
            cur_start = Some(a);
            cur_end = b;
        }
    }
    if let Some(s) = cur_start {
        total += cur_end - s;
    }
    total
}

fn speed2(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

fn lerp2(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn integrate_speed(a: [f64; 2], b: [f64; 2], dt: f64, linear: bool) -> f64 {
    if dt <= 0.0 {
        return 0.0;
    }
    if !linear {
        return speed2(a) * dt;
    }
    // Deterministic 16-subinterval Simpson integration of |lerp(a,b,s)|.
    const N: usize = 16;
    let h = dt / N as f64;
    let mut sum = speed2(a) + speed2(b);
    for i in 1..N {
        let s = i as f64 / N as f64;
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        sum += w * speed2(lerp2(a, b, s));
    }
    sum * h / 3.0
}

fn directional_input_velocity_at(cfg: &DirectionalLocomotionConfig, t: f64) -> [f64; 2] {
    if cfg.velocity_keys.is_empty() {
        return cfg.velocity;
    }
    let keys = &cfg.velocity_keys;
    let linear = cfg.velocity_interpolation != "step";
    if t <= keys[0].time_s {
        return [keys[0].vx, keys[0].vy];
    }
    let last = keys.last().unwrap();
    if t >= last.time_s {
        return [last.vx, last.vy];
    }
    for i in 0..keys.len() - 1 {
        let a = &keys[i];
        let b = &keys[i + 1];
        if t >= a.time_s && t <= b.time_s {
            let va = [a.vx, a.vy];
            let vb = [b.vx, b.vy];
            if !linear {
                return va;
            }
            let span = (b.time_s - a.time_s).max(1e-12);
            return lerp2(va, vb, (t - a.time_s) / span);
        }
    }
    [last.vx, last.vy]
}

/// Rotate actor-local horizontal vector to world using actor yaw
/// (actor world rotation is Rz(-yaw): local +Y forward -> (sin yaw, cos yaw)).
pub fn actor_local_to_world_xy(yaw_deg: f64, v: [f64; 2]) -> [f64; 2] {
    let a = yaw_deg.to_radians();
    let (s, c) = a.sin_cos();
    [v[0] * c + v[1] * s, -v[0] * s + v[1] * c]
}

/// Rotate a world horizontal vector into actor-local coordinates.
pub fn actor_world_to_local_xy(yaw_deg: f64, v: [f64; 2]) -> [f64; 2] {
    let a = yaw_deg.to_radians();
    let (s, c) = a.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

fn directional_velocity_at(cfg: &DirectionalLocomotionConfig, t: f64) -> [f64; 2] {
    let raw = directional_input_velocity_at(cfg, t);
    if cfg.movement_frame == "world" {
        actor_world_to_local_xy(cfg.actor_yaw_deg, raw)
    } else {
        raw
    }
}

pub fn directional_raw_velocity_at(cfg: &DirectionalLocomotionConfig, t: f64) -> [f64; 2] {
    directional_input_velocity_at(cfg, t)
}

/// Raw movement input velocity at an unclamped timeline time, resolving the
/// same locomotion clock used by `compose` (including full-body suspend holds).
pub fn directional_raw_velocity_at_time(
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    time_s: f64,
) -> [f64; 2] {
    let Some(cfg) = &config.directional else {
        return [0.0, 0.0];
    };
    let suspended = suspended_time_before(time_s, &config.events, clips);
    let loco_time = (time_s - suspended).max(0.0);
    directional_input_velocity_at(cfg, loco_time)
}

fn directional_distance_at(cfg: &DirectionalLocomotionConfig, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if cfg.velocity_keys.is_empty() {
        return speed2(cfg.velocity) * t;
    }
    let keys = &cfg.velocity_keys;
    let linear = cfg.velocity_interpolation != "step";
    let mut total = 0.0;
    let mut prev_t = 0.0;
    let mut prev_v = [keys[0].vx, keys[0].vy];
    for k in keys.iter().skip(1) {
        let next_v = [k.vx, k.vy];
        let seg_end = k.time_s;
        if t > prev_t {
            let eval_t = t.min(seg_end);
            let dt = eval_t - prev_t;
            if dt > 0.0 {
                let span = (seg_end - prev_t).max(1e-12);
                let frac = dt / span;
                let end_v = if linear {
                    lerp2(prev_v, next_v, frac)
                } else {
                    prev_v
                };
                total += integrate_speed(prev_v, end_v, dt, linear);
            }
        }
        if t <= seg_end {
            return total;
        }
        prev_t = seg_end;
        prev_v = next_v;
    }
    if t > prev_t {
        total += speed2(prev_v) * (t - prev_t);
    }
    total
}

fn directional_weights_from_slots(
    slots: &[DirectionalSlot],
    direction_deg: f64,
) -> Vec<DirectionalWeight> {
    let mut sorted: Vec<&DirectionalSlot> = slots.iter().collect();
    sorted.sort_by(|a, b| {
        let aa = a.angle_deg.rem_euclid(360.0);
        let bb = b.angle_deg.rem_euclid(360.0);
        aa.total_cmp(&bb)
    });
    let dir = direction_deg.rem_euclid(360.0);
    let n = sorted.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        let s = sorted[0];
        return vec![DirectionalWeight {
            angle_deg: s.angle_deg.rem_euclid(360.0),
            clip_id: s.clip_id.clone(),
            weight: 1.0,
            phase_offset_cycles: s.phase_offset_cycles,
        }];
    }
    // Exact slot match (within tiny angular tolerance).
    for s in &sorted {
        let a = s.angle_deg.rem_euclid(360.0);
        let diff = ((dir - a + 540.0).rem_euclid(360.0)) - 180.0;
        if diff.abs() < 1e-9 {
            return vec![DirectionalWeight {
                angle_deg: a,
                clip_id: s.clip_id.clone(),
                weight: 1.0,
                phase_offset_cycles: s.phase_offset_cycles,
            }];
        }
    }
    let mut prev_i = n - 1;
    let mut next_i = 0;
    for i in 0..n {
        let a = sorted[i].angle_deg.rem_euclid(360.0);
        let next = if i + 1 < n {
            sorted[i + 1].angle_deg.rem_euclid(360.0)
        } else {
            sorted[0].angle_deg.rem_euclid(360.0) + 360.0
        };
        if dir >= a && dir < next {
            prev_i = i;
            next_i = (i + 1) % n;
            break;
        }
    }
    let a_prev = if prev_i == n - 1 && dir < sorted[0].angle_deg.rem_euclid(360.0) {
        sorted[n - 1].angle_deg.rem_euclid(360.0) - 360.0
    } else {
        sorted[prev_i].angle_deg.rem_euclid(360.0)
    };
    let a_next_raw = sorted[next_i].angle_deg.rem_euclid(360.0);
    let a_next = if a_next_raw <= a_prev {
        a_next_raw + 360.0
    } else {
        a_next_raw
    };
    let span = (a_next - a_prev).max(1e-12);
    let t = ((dir - a_prev) / span).clamp(0.0, 1.0);
    let w_next = smoothstep(t);
    let p = sorted[prev_i];
    let q = sorted[next_i];
    let mut out = Vec::new();
    if 1.0 - w_next > 1e-12 {
        out.push(DirectionalWeight {
            angle_deg: p.angle_deg.rem_euclid(360.0),
            clip_id: p.clip_id.clone(),
            weight: 1.0 - w_next,
            phase_offset_cycles: p.phase_offset_cycles,
        });
    }
    if w_next > 1e-12 {
        out.push(DirectionalWeight {
            angle_deg: q.angle_deg.rem_euclid(360.0),
            clip_id: q.clip_id.clone(),
            weight: w_next,
            phase_offset_cycles: q.phase_offset_cycles,
        });
    }
    out
}

fn directional_loco_weight(cfg: &DirectionalLocomotionConfig, speed: f64) -> f64 {
    let idle_speed = if cfg.idle_blend_speed_m_s.is_finite() && cfg.idle_blend_speed_m_s > 0.0 {
        cfg.idle_blend_speed_m_s
    } else {
        0.0
    };
    if idle_speed > 0.0 {
        smoothstep((speed / idle_speed).clamp(0.0, 1.0))
    } else if speed > 1e-9 {
        1.0
    } else {
        0.0
    }
}

fn directional_transition_sample(
    cfg: &DirectionalLocomotionConfig,
    loco_clock_time: f64,
) -> (Vec<DirectionalWeight>, f64, f64) {
    let transition_s = (cfg.direction_transition_ms / 1000.0).max(0.0);
    let current_vel = directional_velocity_at(cfg, loco_clock_time);
    let current_speed = speed2(current_vel);
    if transition_s <= 1e-9 || loco_clock_time <= 1e-12 {
        let weights = if current_speed > 1e-9 {
            let dir = current_vel[0]
                .atan2(current_vel[1])
                .to_degrees()
                .rem_euclid(360.0);
            directional_weights_from_slots(&cfg.slots, dir)
        } else {
            Vec::new()
        };
        return (
            weights,
            current_speed,
            directional_loco_weight(cfg, current_speed),
        );
    }
    let start = (loco_clock_time - transition_s).max(0.0);
    let span = loco_clock_time - start;
    if span <= 1e-12 {
        let weights = if current_speed > 1e-9 {
            let dir = current_vel[0]
                .atan2(current_vel[1])
                .to_degrees()
                .rem_euclid(360.0);
            directional_weights_from_slots(&cfg.slots, dir)
        } else {
            Vec::new()
        };
        return (
            weights,
            current_speed,
            directional_loco_weight(cfg, current_speed),
        );
    }
    const N: usize = 64;
    let mut acc: Vec<DirectionalWeight> = Vec::new();
    let mut smoothed_speed = 0.0;
    let mut smoothed_loco_weight = 0.0;
    for i in 0..N {
        let u = (i as f64 + 0.5) / N as f64;
        let sample_t = start + u * span;
        let v = directional_velocity_at(cfg, sample_t);
        let sp = speed2(v);
        smoothed_speed += sp / N as f64;
        smoothed_loco_weight += directional_loco_weight(cfg, sp) / N as f64;
        if sp <= 1e-9 {
            continue;
        }
        let dir = v[0].atan2(v[1]).to_degrees().rem_euclid(360.0);
        for raw in directional_weights_from_slots(&cfg.slots, dir) {
            let w = raw.weight / N as f64;
            if let Some(existing) = acc
                .iter_mut()
                .find(|x| (x.angle_deg - raw.angle_deg).abs() < 1e-7 && x.clip_id == raw.clip_id)
            {
                existing.weight += w;
            } else {
                acc.push(DirectionalWeight {
                    angle_deg: raw.angle_deg,
                    clip_id: raw.clip_id,
                    weight: w,
                    phase_offset_cycles: raw.phase_offset_cycles,
                });
            }
        }
    }
    let total: f64 = acc.iter().map(|w| w.weight).sum();
    if total > 1e-12 {
        for w in &mut acc {
            w.weight /= total;
        }
        acc.retain(|w| w.weight > 1e-12);
    } else {
        acc.clear();
    }
    (acc, smoothed_speed, smoothed_loco_weight)
}

fn validate_directional(
    cfg: &DirectionalLocomotionConfig,
    clips: &BTreeMap<String, PoseClip>,
    n: usize,
) -> Result<(), String> {
    if cfg.mode != "four_cardinal" && cfg.mode != "eight_directional" {
        return Err(format!(
            "unknown directional locomotion mode '{}'",
            cfg.mode
        ));
    }
    let expected_slots = if cfg.mode == "four_cardinal" { 4 } else { 8 };
    if cfg.slots.len() != expected_slots {
        return Err(format!(
            "directional mode '{}' requires {expected_slots} slots, got {}",
            cfg.mode,
            cfg.slots.len()
        ));
    }
    if !cfg.stride_length_m.is_finite() || cfg.stride_length_m <= 1e-6 {
        return Err("directional stride_length_m must be finite and > 0".into());
    }
    if !cfg.velocity.iter().all(|v| v.is_finite()) {
        return Err("directional velocity must be finite".into());
    }
    if !cfg.phase_origin_cycles.is_finite() {
        return Err("directional phase_origin_cycles must be finite".into());
    }
    if !cfg.direction_transition_ms.is_finite()
        || cfg.direction_transition_ms < 0.0
        || cfg.direction_transition_ms > 2000.0
    {
        return Err("directional direction_transition_ms must be finite in 0..2000".into());
    }
    if cfg.movement_frame != "actor_local" && cfg.movement_frame != "world" {
        return Err(format!(
            "unknown directional movement_frame '{}'",
            cfg.movement_frame
        ));
    }
    if !cfg.actor_yaw_deg.is_finite() {
        return Err("directional actor_yaw_deg must be finite".into());
    }
    if cfg.velocity_interpolation != "linear" && cfg.velocity_interpolation != "step" {
        return Err(format!(
            "unknown velocity_interpolation '{}'",
            cfg.velocity_interpolation
        ));
    }
    if cfg.velocity_keys.is_empty() {
        // constant velocity uses cfg.velocity validated above
    } else {
        let mut prev = -1.0;
        for (i, k) in cfg.velocity_keys.iter().enumerate() {
            if !k.time_s.is_finite() || !k.vx.is_finite() || !k.vy.is_finite() {
                return Err(format!("directional velocity key {i} is non-finite"));
            }
            if i == 0 && k.time_s.abs() > 1e-9 {
                return Err("directional velocity_keys must start at time_s=0".into());
            }
            if i > 0 && k.time_s <= prev {
                return Err("directional velocity_keys must be strictly increasing".into());
            }
            prev = k.time_s;
        }
    }
    let mut angles = Vec::new();
    for s in &cfg.slots {
        let a = s.angle_deg.rem_euclid(360.0);
        if angles.iter().any(|x: &f64| (x - a).abs() < 1e-6) {
            return Err(format!("duplicate directional slot angle {a}"));
        }
        angles.push(a);
        let clip = clips
            .get(&s.clip_id)
            .ok_or_else(|| format!("directional slot references unknown clip '{}'", s.clip_id))?;
        if clip.joint_count != n {
            return Err(format!(
                "directional slot clip '{}' joint_count mismatch",
                s.clip_id
            ));
        }
        if !s.phase_offset_cycles.is_finite() || clip.duration_s <= 1e-9 {
            return Err(format!(
                "directional slot '{}' invalid phase_offset or duration",
                s.clip_id
            ));
        }
    }
    if let Some(ov) = &cfg.upper_override {
        if ov.mask.len() != n {
            return Err(format!(
                "directional upper override mask length {} != {n}",
                ov.mask.len()
            ));
        }
        let clip = clips.get(&ov.clip_id).ok_or_else(|| {
            format!(
                "directional upper override references unknown clip '{}'",
                ov.clip_id
            )
        })?;
        if clip.joint_count != n {
            return Err("directional upper override clip joint_count mismatch".into());
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn sample_directional_base(
    cfg: &DirectionalLocomotionConfig,
    turns: &ClipTurns,
    clips: &BTreeMap<String, PoseClip>,
    loco_clock_time: f64,
    timeline_time: f64,
    joint_count: usize,
    claims: &mut [Option<Claim>],
    active_layers: &mut Vec<ActiveLayer>,
    conflicts: &mut Vec<Conflict>,
    mut timings: Option<&mut ComposeTimings>,
) -> Result<(SampledPose, DirectionalLocomotionResult), String> {
    let vel = directional_velocity_at(cfg, loco_clock_time);
    let speed = speed2(vel);
    let distance = directional_distance_at(cfg, loco_clock_time);
    let phase = (cfg.phase_origin_cycles + distance / cfg.stride_length_m).rem_euclid(1.0);
    let direction_deg = if speed > 1e-9 {
        vel[0].atan2(vel[1]).to_degrees().rem_euclid(360.0)
    } else {
        0.0
    };
    let (mut weights, smoothed_speed, locomotion_weight) =
        directional_transition_sample(cfg, loco_clock_time);
    let mut pose = SampledPose::identity(joint_count);
    if !weights.is_empty() {
        let t_sample = Instant::now();
        let mut blended: Option<SampledPose> = None;
        let mut cumulative = 0.0;
        for w in &weights {
            let clip = clips
                .get(&w.clip_id)
                .ok_or_else(|| format!("directional clip '{}' missing", w.clip_id))?;
            let p = (phase + w.phase_offset_cycles).rem_euclid(1.0);
            let sample = sample_turned(turns, clip, p * clip.duration_s, true);
            if let Some(acc) = blended.as_mut() {
                cumulative += w.weight;
                let alpha = if cumulative > 1e-12 {
                    w.weight / cumulative
                } else {
                    0.0
                };
                for j in 0..joint_count {
                    acc.rotations[j] = quat_slerp(acc.rotations[j], sample.rotations[j], alpha);
                    acc.translations[j] = lerp3(acc.translations[j], sample.translations[j], alpha);
                }
            } else {
                cumulative = w.weight;
                blended = Some(sample);
            }
        }
        if let Some(tm) = timings.as_mut() {
            tm.clip_sampling_ms += t_sample.elapsed().as_secs_f64() * 1000.0;
        }
        pose = blended.unwrap_or_else(|| SampledPose::identity(joint_count));
        if locomotion_weight < 1.0 - 1e-12 {
            for j in 0..joint_count {
                pose.rotations[j] = quat_slerp(IDENTITY_Q, pose.rotations[j], locomotion_weight);
                for v in &mut pose.translations[j] {
                    *v *= locomotion_weight;
                }
            }
        }
    }
    // Normalize weight list after idle blend? Weights describe direction blend
    // even at low speed; keep them (empty when fully stopped).
    weights.retain(|w| w.weight > 1e-12);
    let mut upper_override_clip = None;
    let mut upper_override_applied = false;
    if let Some(ov) = &cfg.upper_override {
        upper_override_clip = Some(ov.clip_id.clone());
        let clip = clips
            .get(&ov.clip_id)
            .ok_or_else(|| format!("directional upper override clip '{}' missing", ov.clip_id))?;
        let t_sample = Instant::now();
        let local_t = timeline_time.rem_euclid(clip.duration_s.max(1e-9));
        let sample = sample_turned(turns, clip, local_t, true);
        if let Some(tm) = timings.as_mut() {
            tm.clip_sampling_ms += t_sample.elapsed().as_secs_f64() * 1000.0;
        }
        let layer_id = format!(
            "family:{}",
            if cfg.family_id.is_empty() {
                "locomotion"
            } else {
                &cfg.family_id
            }
        );
        let t_apply = Instant::now();
        for j in 0..joint_count {
            let w = ov.mask[j].clamp(0.0, 1.0);
            if w <= 1e-12 {
                continue;
            }
            pose.rotations[j] = quat_slerp(pose.rotations[j], sample.rotations[j], w);
            pose.translations[j] = lerp3(pose.translations[j], sample.translations[j], w);
            if let Some(existing) = &claims[j] {
                if existing.layer_id != layer_id {
                    conflicts.push(Conflict {
                        joint: j,
                        existing_layer: existing.layer_id.clone(),
                        incoming_layer: layer_id.clone(),
                        winner_layer: layer_id.clone(),
                    });
                }
            }
            claims[j] = Some(Claim {
                layer_id: layer_id.clone(),
                priority: ov.priority,
                order: 0,
                allow_constraints: ov.allow_constraints,
            });
            upper_override_applied = true;
        }
        if upper_override_applied {
            active_layers.insert(
                0,
                ActiveLayer {
                    id: layer_id,
                    effective_envelope: 1.0,
                    priority: ov.priority,
                    order: 0,
                },
            );
        }
        if let Some(tm) = timings.as_mut() {
            tm.pose_composition_ms += t_apply.elapsed().as_secs_f64() * 1000.0;
        }
    }
    let world_velocity = if cfg.movement_frame == "world" {
        directional_input_velocity_at(cfg, loco_clock_time)
    } else {
        actor_local_to_world_xy(cfg.actor_yaw_deg, vel)
    };
    let world_direction_deg = if speed2(world_velocity) > 1e-9 {
        world_velocity[0]
            .atan2(world_velocity[1])
            .to_degrees()
            .rem_euclid(360.0)
    } else {
        0.0
    };
    let result = DirectionalLocomotionResult {
        family_id: cfg.family_id.clone(),
        family_label: cfg.family_label.clone(),
        status: cfg.status.clone(),
        mode: cfg.mode.clone(),
        phase_cycles: phase,
        phase_origin_cycles: cfg.phase_origin_cycles,
        distance_m: distance,
        speed_m_s: speed,
        direction_deg,
        velocity: vel,
        stride_length_m: cfg.stride_length_m,
        locomotion_weight,
        smoothed_speed_m_s: smoothed_speed,
        direction_transition_ms: cfg.direction_transition_ms,
        movement_frame: cfg.movement_frame.clone(),
        actor_yaw_deg: cfg.actor_yaw_deg,
        world_velocity,
        world_direction_deg,
        weights,
        upper_override_clip,
        upper_override_applied,
    };
    Ok((pose, result))
}

pub fn compose(
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    time_s: f64,
) -> Result<ComposedPose, String> {
    compose_impl(config, clips, time_s, None)
}

pub fn compose_timed(
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    time_s: f64,
) -> Result<(ComposedPose, ComposeTimings), String> {
    let mut timings = ComposeTimings::default();
    let start_all = Instant::now();
    let result = compose_impl(config, clips, time_s, Some(&mut timings))?;
    timings.total_ms = start_all.elapsed().as_secs_f64() * 1000.0;
    Ok((result, timings))
}

fn compose_impl(
    config: &CompositionConfig,
    clips: &BTreeMap<String, PoseClip>,
    time_s: f64,
    mut timings: Option<&mut ComposeTimings>,
) -> Result<ComposedPose, String> {
    if !time_s.is_finite() {
        return Err("timeline time must be finite".into());
    }
    let n = config.joint_count;
    let loco_clip = clips.get(&config.locomotion_clip_id).ok_or_else(|| {
        format!(
            "locomotion references unknown clip '{}'",
            config.locomotion_clip_id
        )
    })?;
    if loco_clip.joint_count != n {
        return Err("locomotion clip joint_count mismatch".into());
    }
    for ev in &config.events {
        if !ev.start_time.is_finite() {
            return Err(format!("layer '{}' has non-finite start_time", ev.id));
        }
        if ev.mask.len() != n {
            return Err(format!(
                "layer '{}' mask length {} != joint_count {n}",
                ev.id,
                ev.mask.len()
            ));
        }
        let (_, _) = event_window(ev, clips)?;
        if !ev.retiming.is_empty() {
            validate_retime_points(&ev.retiming)?;
        }
    }
    if let Some(dir) = &config.directional {
        validate_directional(dir, clips, n)?;
    }
    validate_clip_turns(&config.clip_turns, n)?;
    // 1. Locomotion sampling, holding phase across full-body suspending overrides.
    let suspended = suspended_time_before(time_s, &config.events, clips);
    let loco_time_raw = (time_s - suspended).max(0.0);
    let loco_speed = if config.locomotion_speed.is_finite() && config.locomotion_speed.abs() > 1e-9
    {
        config.locomotion_speed
    } else {
        1.0
    };
    let loco_time = loco_time_raw * loco_speed;
    let mut claims: Vec<Option<Claim>> = vec![None; n];
    let mut conflicts = Vec::<Conflict>::new();
    let mut active_layers = Vec::<ActiveLayer>::new();
    let (mut pose, locomotion_time_out, directional_result) = if let Some(dir) = &config.directional
    {
        let (pose, result) = sample_directional_base(
            dir,
            &config.clip_turns,
            clips,
            loco_time_raw,
            time_s,
            n,
            &mut claims,
            &mut active_layers,
            &mut conflicts,
            timings.as_deref_mut(),
        )?;
        let loco_out = loco_time_raw;
        (pose, loco_out, Some(result))
    } else {
        let t0 = Instant::now();
        let p = sample_turned(
            &config.clip_turns,
            loco_clip,
            loco_time,
            config.locomotion_looped,
        );
        if let Some(tm) = timings.as_mut() {
            tm.clip_sampling_ms += t0.elapsed().as_secs_f64() * 1000.0;
        }
        (p, loco_time, None)
    };

    // 2. Deterministic layer ordering: ascending (priority, order, id) so later
    // applications are higher priority/tie-broken winner.
    let mut sorted: Vec<&LayerEvent> = config.events.iter().collect();
    sorted.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| a.id.cmp(&b.id))
    });

    for ev in sorted {
        let clip = clips
            .get(&ev.clip_id)
            .ok_or_else(|| format!("layer '{}' references unknown clip '{}'", ev.id, ev.clip_id))?;
        if clip.joint_count != n {
            return Err(format!("layer '{}' clip joint_count mismatch", ev.id));
        }
        let (start, end) = event_window(ev, clips)?;
        if time_s < start - 1e-12 || time_s > end + 1e-12 {
            continue;
        }
        let env = raw_envelope(time_s, start, end, ev.blend_in_s, ev.blend_out_s);
        let fade = interruption_fade(ev, &config.events, time_s);
        let envelope = env * fade;
        let layer_weight = if ev.weight.is_finite() {
            ev.weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let effective_envelope = envelope * layer_weight;
        if effective_envelope <= 1e-12 {
            continue;
        }
        let speed = if ev.speed.is_finite() && ev.speed.abs() > 1e-9 {
            ev.speed
        } else {
            1.0
        };
        let local_time = (time_s - start) * speed;
        let source_time = if ev.retiming.is_empty() {
            local_time
        } else {
            retime_to_source(&ev.retiming, local_time)
        };
        let t_sample = Instant::now();
        let layer_pose = sample_turned(&config.clip_turns, clip, source_time, ev.looped);
        if let Some(tm) = timings.as_mut() {
            tm.clip_sampling_ms += t_sample.elapsed().as_secs_f64() * 1000.0;
        }
        let t_apply = Instant::now();
        active_layers.push(ActiveLayer {
            id: ev.id.clone(),
            effective_envelope,
            priority: ev.priority,
            order: ev.order,
        });
        for j in 0..n {
            let mw = ev.mask[j].clamp(0.0, 1.0) * effective_envelope;
            if mw <= 1e-12 {
                continue;
            }
            match ev.blend_mode {
                BlendMode::Override => {
                    pose.rotations[j] = quat_slerp(pose.rotations[j], layer_pose.rotations[j], mw);
                    pose.translations[j] =
                        lerp3(pose.translations[j], layer_pose.translations[j], mw);
                }
                BlendMode::Additive => {
                    let add_q = quat_slerp(IDENTITY_Q, layer_pose.rotations[j], mw);
                    pose.rotations[j] = quat_mul(add_q, pose.rotations[j]);
                    for k in 0..3 {
                        pose.translations[j][k] += layer_pose.translations[j][k] * mw;
                    }
                }
            }
            if let Some(existing) = &claims[j] {
                if existing.layer_id != ev.id {
                    conflicts.push(Conflict {
                        joint: j,
                        existing_layer: existing.layer_id.clone(),
                        incoming_layer: ev.id.clone(),
                        winner_layer: ev.id.clone(),
                    });
                }
            }
            claims[j] = Some(Claim {
                layer_id: ev.id.clone(),
                priority: ev.priority,
                order: ev.order,
                allow_constraints: ev.allow_constraints,
            });
        }
        if let Some(tm) = timings.as_mut() {
            tm.pose_composition_ms += t_apply.elapsed().as_secs_f64() * 1000.0;
        }
    }
    // Include base sampling/composition overhead in pose_composition_ms? The
    // library reports explicit sampling and layer/claim composition separately.
    Ok(ComposedPose {
        time_s,
        locomotion_time_s: locomotion_time_out,
        pose,
        claims,
        active_layers,
        conflicts,
        directional: directional_result,
    })
}

/// Apply a procedural constraint only to unclaimed joints or joints whose
/// claiming layer explicitly allows constraints. Returns which joints changed
/// and which were skipped due to active claims.
pub fn apply_claim_aware_constraint(
    composed: &mut ComposedPose,
    request: &ConstraintRequest,
) -> Result<ConstraintReport, String> {
    let n = composed.pose.rotations.len();
    if request.weights.len() != n || request.rotations.len() != n || request.translations.len() != n
    {
        return Err(format!(
            "constraint '{}' length mismatch (expected {n} joints)",
            request.id
        ));
    }
    let mut constrained = Vec::new();
    let mut skipped = Vec::new();
    for j in 0..n {
        let claimed_blocking = composed.claims[j]
            .as_ref()
            .is_some_and(|claim| !claim.allow_constraints);
        if claimed_blocking {
            if request.weights[j].abs() > 1e-12
                || request.rotations[j].is_some()
                || request.translations[j].is_some()
            {
                skipped.push(j);
            }
            continue;
        }
        let w = request.weights[j].clamp(0.0, 1.0);
        if !w.is_finite() || w <= 1e-12 {
            continue;
        }
        let mut changed = false;
        if let Some(q) = request.rotations[j] {
            if !q.iter().all(|v| v.is_finite()) || qnorm(q) < 1e-8 {
                return Err(format!(
                    "constraint '{}' invalid rotation at joint {j}",
                    request.id
                ));
            }
            composed.pose.rotations[j] = quat_slerp(composed.pose.rotations[j], q, w);
            changed = true;
        }
        if let Some(t) = request.translations[j] {
            if !t.iter().all(|v| v.is_finite()) {
                return Err(format!(
                    "constraint '{}' invalid translation at joint {j}",
                    request.id
                ));
            }
            composed.pose.translations[j] = lerp3(composed.pose.translations[j], t, w);
            changed = true;
        }
        if changed {
            constrained.push(j);
        }
    }
    Ok(ConstraintReport {
        constrained_joints: constrained,
        skipped_claimed_joints: skipped,
    })
}

/// Convert Euler degrees (Three.js-compatible intrinsic XYZ order) to xyzw.
pub fn quat_from_euler_deg_xyz(x_deg: f64, y_deg: f64, z_deg: f64) -> Quat {
    let (x, y, z) = (
        x_deg.to_radians() * 0.5,
        y_deg.to_radians() * 0.5,
        z_deg.to_radians() * 0.5,
    );
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    // q = qx * qy * qz, matching THREE.Quaternion.setFromEuler('XYZ').
    quat_normalize([
        sx * cy * cz + cx * sy * sz,
        cx * sy * cz - sx * cy * sz,
        cx * cy * sz + sx * sy * cz,
        cx * cy * cz - sx * sy * sz,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q_axis_x(deg: f64) -> Quat {
        quat_from_euler_deg_xyz(deg, 0.0, 0.0)
    }

    fn clip(
        id: &str,
        n: usize,
        duration: f64,
        frames: Vec<(f64, Vec<Quat>, Vec<Vec3>)>,
    ) -> PoseClip {
        PoseClip {
            clip_id: id.into(),
            duration_s: duration,
            joint_count: n,
            frames: frames
                .into_iter()
                .map(|(t, rotations, translations)| PoseFrame {
                    time: t,
                    rotations,
                    translations,
                    interpolation: InterpolationMode::Linear,
                })
                .collect(),
        }
    }

    fn base_clip(n: usize) -> PoseClip {
        let r0 = vec![IDENTITY_Q; n];
        let mut r1 = r0.clone();
        r1[0] = q_axis_x(30.0);
        clip(
            "base",
            n,
            1.0,
            vec![
                (0.0, r0.clone(), vec![ZERO_T; n]),
                (1.0, r1, vec![ZERO_T; n]),
            ],
        )
    }

    fn action_clip(id: &str, joint: usize, deg: f64, n: usize) -> PoseClip {
        let mut r = vec![IDENTITY_Q; n];
        r[joint] = q_axis_x(deg);
        clip(
            id,
            n,
            1.0,
            vec![(0.0, r.clone(), vec![ZERO_T; n]), (1.0, r, vec![ZERO_T; n])],
        )
    }

    fn ev(id: &str, clip_id: &str, mask: Vec<f64>) -> LayerEvent {
        LayerEvent {
            id: id.into(),
            clip_id: clip_id.into(),
            start_time: 0.0,
            priority: 10,
            order: 0,
            blend_mode: BlendMode::Override,
            weight: 1.0,
            blend_in_s: 0.0,
            blend_out_s: 0.0,
            duration_s: None,
            looped: false,
            speed: 1.0,
            mask,
            interrupt_group: None,
            interrupt_previous: false,
            interrupt_blend_s: 0.0,
            suspend_locomotion: false,
            allow_constraints: false,
            retiming: Vec::new(),
        }
    }

    #[test]
    fn sample_clip_slerp_wrap_and_clamp() {
        let c = base_clip(2);
        let p0 = sample_clip(&c, 0.0, false);
        assert_eq!(p0.rotations[0], IDENTITY_Q);
        let p_mid = sample_clip(&c, 0.5, false);
        let expected = q_axis_x(15.0);
        let d: f64 = (0..4)
            .map(|k| p_mid.rotations[0][k] * expected[k])
            .sum::<f64>()
            .abs();
        assert!(d > 0.9999, "slerp mismatch {d}");
        assert_eq!(sample_clip(&c, 1.0, true).rotations[0], IDENTITY_Q);
        assert_eq!(sample_clip(&c, 2.0, false).rotations[0], q_axis_x(30.0));
        assert_eq!(timeline_time(-0.1, 2.0, true), 1.9);
        assert_eq!(timeline_time(2.0, 2.0, false), 2.0);
    }

    #[test]
    fn zero_mask_preserves_base_and_masked_joint_overrides() {
        let n = 3;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), base_clip(n));
        clips.insert("act".into(), action_clip("act", 1, 60.0, n));
        let mut mask = vec![0.0; n];
        mask[1] = 1.0;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![ev("act", "act", mask)],
            directional: None,
        };
        let out = compose(&cfg, &clips, 0.5).unwrap();
        let base = sample_clip(clips.get("base").unwrap(), 0.5, false);
        assert_eq!(out.pose.rotations[0], base.rotations[0]);
        assert_eq!(out.pose.rotations[2], base.rotations[2]);
        assert_eq!(out.pose.rotations[1], q_axis_x(60.0));
        assert!(out.claims[0].is_none());
        assert!(out.claims[1].is_some());
    }

    #[test]
    fn priority_and_tie_break_are_input_order_independent() {
        let n = 2;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), base_clip(n));
        clips.insert("low".into(), action_clip("low", 1, 20.0, n));
        clips.insert("high".into(), action_clip("high", 1, 80.0, n));
        let mut low = ev("low", "low", vec![0.0, 1.0]);
        low.priority = 20;
        let mut high = ev("high", "high", vec![0.0, 1.0]);
        high.priority = 40;
        let cfg_a = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![low.clone(), high.clone()],
            directional: None,
        };
        let cfg_b = CompositionConfig {
            clip_turns: BTreeMap::new(),
            events: vec![high.clone(), low.clone()],
            ..cfg_a.clone()
        };
        let a = compose(&cfg_a, &clips, 0.5).unwrap();
        let b = compose(&cfg_b, &clips, 0.5).unwrap();
        assert_eq!(a.pose.rotations[1], b.pose.rotations[1]);
        assert_eq!(a.pose.rotations[1], q_axis_x(80.0));
        assert_eq!(a.claims[1].as_ref().unwrap().layer_id, "high");
        assert!(!a.conflicts.is_empty());
        // equal priority -> higher order wins, then lexicographic id
        let mut low2 = low.clone();
        low2.priority = high.priority;
        low2.order = 5;
        high.order = 2;
        let cfg_tie = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![high.clone(), low2],
            directional: None,
        };
        let tie = compose(&cfg_tie, &clips, 0.5).unwrap();
        assert_eq!(tie.claims[1].as_ref().unwrap().layer_id, "low");
        assert_eq!(tie.pose.rotations[1], q_axis_x(20.0));
    }

    #[test]
    fn override_and_additive_blending() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert(
            "base".into(),
            clip("base", n, 1.0, vec![(0.0, vec![IDENTITY_Q], vec![ZERO_T])]),
        );
        clips.insert("act".into(), action_clip("act", 0, 40.0, n));
        let mut e = ev("act", "act", vec![1.0]);
        e.blend_mode = BlendMode::Additive;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![e],
            directional: None,
        };
        let out = compose(&cfg, &clips, 0.0).unwrap();
        assert_eq!(out.pose.rotations[0], q_axis_x(40.0));
        // additive on top of 30deg base yields 70deg
        clips.insert(
            "base30".into(),
            clip(
                "base30",
                n,
                1.0,
                vec![(0.0, vec![q_axis_x(30.0)], vec![ZERO_T])],
            ),
        );
        let cfg2 = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base30".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![cfg.events[0].clone()],
            directional: None,
        };
        let out2 = compose(&cfg2, &clips, 0.0).unwrap();
        let expected = q_axis_x(70.0);
        let d: f64 = (0..4)
            .map(|k| out2.pose.rotations[0][k] * expected[k])
            .sum::<f64>()
            .abs();
        assert!(d > 0.9999, "additive composition mismatch {d}");
    }

    #[test]
    fn envelopes_and_interruption_are_smooth_and_deterministic() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert(
            "base".into(),
            clip("base", n, 4.0, vec![(0.0, vec![IDENTITY_Q], vec![ZERO_T])]),
        );
        let mut act = action_clip("act", 0, 50.0, n);
        act.duration_s = 2.0;
        clips.insert("act".into(), act);
        let mut a = ev("gesture", "act", vec![1.0]);
        a.start_time = 0.5;
        a.blend_in_s = 0.25;
        a.blend_out_s = 0.25;
        a.priority = 20;
        a.interrupt_group = Some("upper".into());
        let mut b = ev("shield", "act", vec![1.0]);
        b.start_time = 1.0;
        b.priority = 40;
        b.interrupt_group = Some("upper".into());
        b.interrupt_previous = true;
        b.interrupt_blend_s = 0.2;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![a, b],
            directional: None,
        };
        let before = compose(&cfg, &clips, 0.49).unwrap();
        let start = compose(&cfg, &clips, 0.5).unwrap();
        assert_eq!(before.pose.rotations[0], IDENTITY_Q);
        assert_eq!(start.pose.rotations[0], IDENTITY_Q);
        let mid_blend = compose(&cfg, &clips, 0.625).unwrap();
        assert!(mid_blend.active_layers.iter().any(|l| l.id == "gesture"
            && l.effective_envelope > 0.0
            && l.effective_envelope < 1.0));
        // interruption fades gesture to zero by 1.2; shield is active
        let after_interrupt = compose(&cfg, &clips, 1.25).unwrap();
        assert!(
            after_interrupt
                .active_layers
                .iter()
                .all(|l| l.id != "gesture")
        );
        assert!(after_interrupt.claims[0].as_ref().unwrap().layer_id == "shield");
        // scrubbing backward returns identical result
        let mid_again = compose(&cfg, &clips, 0.625).unwrap();
        assert_eq!(mid_blend.pose.rotations, mid_again.pose.rotations);
        assert_eq!(mid_blend.claims, mid_again.claims);
    }

    #[test]
    fn full_body_override_suspends_and_resumes_locomotion_phase() {
        let n = 2;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), base_clip(n));
        let mut full = clip(
            "full",
            n,
            1.0,
            vec![(0.0, vec![IDENTITY_Q; n], vec![ZERO_T; n])],
        );
        let mut r = vec![IDENTITY_Q; n];
        r[0] = q_axis_x(90.0);
        full.frames[0].rotations = r;
        clips.insert("full".into(), full);
        let mut e = ev("finisher", "full", vec![1.0, 1.0]);
        e.start_time = 0.25;
        e.duration_s = Some(0.5);
        e.suspend_locomotion = true;
        e.priority = 60;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![e],
            directional: None,
        };
        let before = compose(&cfg, &clips, 0.2).unwrap();
        let during = compose(&cfg, &clips, 0.5).unwrap();
        let after = compose(&cfg, &clips, 1.0).unwrap();
        assert!((before.locomotion_time_s - 0.2).abs() < 1e-9);
        assert!((during.locomotion_time_s - 0.25).abs() < 1e-9);
        assert!((after.locomotion_time_s - 0.5).abs() < 1e-9);
        let base = sample_clip(clips.get("base").unwrap(), 0.5, false);
        assert_eq!(after.pose.rotations[0], base.rotations[0]);
        assert_eq!(during.pose.rotations[0], q_axis_x(90.0));
        assert!(
            during
                .claims
                .iter()
                .all(|c| c.as_ref().is_some_and(|x| x.layer_id == "finisher"))
        );
    }

    #[test]
    fn constraints_respect_claims_and_explicit_permission() {
        let n = 3;
        let mut clips = BTreeMap::new();
        clips.insert(
            "base".into(),
            clip(
                "base",
                n,
                1.0,
                vec![(0.0, vec![IDENTITY_Q; n], vec![ZERO_T; n])],
            ),
        );
        let mut mask = vec![0.0; n];
        mask[1] = 1.0;
        mask[2] = 1.0;
        let mut e = ev("guard", "base", mask);
        e.id = "guard".into();
        e.clip_id = "base".into();
        let mut e2 = e.clone();
        e2.mask = vec![0.0, 0.0, 1.0];
        e2.allow_constraints = true;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: false,
            locomotion_speed: 1.0,
            events: vec![e, e2],
            directional: None,
        };
        let mut out = compose(&cfg, &clips, 0.0).unwrap();
        let req = ConstraintRequest {
            id: "aim".into(),
            weights: vec![1.0, 1.0, 1.0],
            rotations: vec![
                Some(q_axis_x(30.0)),
                Some(q_axis_x(30.0)),
                Some(q_axis_x(30.0)),
            ],
            translations: vec![None; n],
        };
        let rep = apply_claim_aware_constraint(&mut out, &req).unwrap();
        assert_eq!(rep.constrained_joints, vec![0, 2]);
        assert_eq!(rep.skipped_claimed_joints, vec![1]);
        assert_eq!(out.pose.rotations[0], q_axis_x(30.0));
        assert_eq!(out.pose.rotations[1], IDENTITY_Q);
        assert_eq!(out.pose.rotations[2], q_axis_x(30.0));
    }

    #[test]
    fn world_delta_and_aim_math() {
        // A world-axis rotation applied to local delta must yield R_world * W.
        let pb = quat_from_euler_deg_xyz(20.0, 35.0, -10.0);
        let d0 = quat_from_euler_deg_xyz(10.0, -15.0, 5.0);
        let w = quat_mul(pb, d0);
        let r = quat_axis_angle([0.0, 0.0, 1.0], 0.4);
        let d1 = apply_world_delta_to_local(d0, w, r);
        let got = quat_mul(pb, d1);
        let want = quat_mul(r, w);
        let dot: f64 = (0..4).map(|k| got[k] * want[k]).sum::<f64>().abs();
        assert!(dot > 0.999999, "world delta mismatch {dot}");
        // Forward target gives neutral aim; +X target requires positive/negative yaw
        // that rotates canonical +Y onto the target direction; limits clamp.
        let straight = aim_yaw_pitch([0.0, 1.0, 0.0], 2.0, 100.0, 70.0, 45.0);
        assert!(
            straight.valid
                && straight.deadzone
                && straight.yaw_rad == 0.0
                && straight.pitch_rad == 0.0
        );
        let side = aim_yaw_pitch([1.0, 0.0, 0.0], 2.0, 180.0, 180.0, 45.0);
        assert!(side.valid && !side.deadzone && side.yaw_rad.abs() > 1.5);
        let q = world_aim_quat(side.yaw_rad, side.pitch_rad);
        // Active rotation q * (0,v) * q^-1; use raw Hamilton product to avoid
        // normalization dropping magnitude (q is unit so quat_mul is fine).
        let fwd = quat_mul(quat_mul(q, [0.0, 1.0, 0.0, 0.0]), quat_inv(q));
        let fwd_v = [fwd[0], fwd[1], fwd[2]];
        assert!(
            fwd_v[0] > 0.99 && fwd_v[1].abs() < 0.02 && fwd_v[2].abs() < 0.02,
            "{fwd_v:?}"
        );
        let behind = aim_yaw_pitch([0.0, -1.0, 0.0], 2.0, 100.0, 70.0, 45.0);
        assert!(
            behind.clamped_to_cone
                && behind.clamped_to_limits
                && behind.yaw_rad.abs() <= 70.0_f64.to_radians() + 1e-9
        );
        let invalid = aim_yaw_pitch([0.0, 0.0, 0.0], 2.0, 100.0, 70.0, 45.0);
        assert!(!invalid.valid && invalid.yaw_rad == 0.0);
    }

    #[test]
    fn two_bone_ik_reaches_clamps_and_preserves_lengths() {
        // Root at origin, target 0.5m forward, 0.5m+0.5m limbs: elbow bends, wrist=target.
        let sol = two_bone_ik([0.0, 0.0, 0.0], [0.0, 0.5, 0.0], [1.0, 0.0, 0.0], 0.5, 0.5);
        assert!(sol.reachable && !sol.clamped);
        assert!((distance3([0.0, 0.0, 0.0], sol.elbow) - 0.5).abs() < 1e-6);
        assert!((distance3(sol.elbow, sol.wrist) - 0.5).abs() < 1e-6);
        assert!((distance3(sol.wrist, [0.0, 0.5, 0.0])) < 1e-6);
        // Out-of-reach target clamps wrist to max reach along the target ray.
        let far = two_bone_ik([0.0, 0.0, 0.0], [0.0, 5.0, 0.0], [1.0, 0.0, 0.0], 0.4, 0.3);
        assert!(far.clamped && !far.reachable && far.solved_distance < 0.70001);
        assert!(distance3([0.0, 0.0, 0.0], far.wrist) <= 0.70001);
        assert!((distance3(far.elbow, far.wrist) - 0.3).abs() < 1e-5);
        // Pole side flips the elbow side deterministically.
        let up = two_bone_ik([0.0, 0.0, 0.0], [0.4, 0.3, 0.0], [0.0, 0.0, 1.0], 0.4, 0.4);
        let down = two_bone_ik([0.0, 0.0, 0.0], [0.4, 0.3, 0.0], [0.0, 0.0, -1.0], 0.4, 0.4);
        assert!(up.elbow[2] > 0.0 && down.elbow[2] < 0.0);
    }

    fn distance3(a: Vec3, b: Vec3) -> f64 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn slot(angle: f64, clip_id: &str) -> DirectionalSlot {
        DirectionalSlot {
            angle_deg: angle,
            clip_id: clip_id.into(),
            phase_offset_cycles: 0.0,
        }
    }

    fn direction_clip(id: &str, deg: f64, n: usize) -> PoseClip {
        let mut r = vec![IDENTITY_Q; n];
        r[0] = q_axis_x(deg);
        let f = PoseFrame {
            time: 0.0,
            rotations: r.clone(),
            translations: vec![ZERO_T; n],
            interpolation: InterpolationMode::Linear,
        };
        // Two identical frames make this a constant pose while preserving clip duration 1.
        PoseClip {
            clip_id: id.into(),
            duration_s: 1.0,
            joint_count: n,
            frames: vec![f.clone(), PoseFrame { time: 1.0, ..f }],
        }
    }

    fn directional_config(
        slots: Vec<DirectionalSlot>,
        velocity: [f64; 2],
    ) -> DirectionalLocomotionConfig {
        DirectionalLocomotionConfig {
            family_id: "test".into(),
            family_label: "Test".into(),
            status: "test".into(),
            mode: if slots.len() == 4 {
                "four_cardinal".into()
            } else {
                "eight_directional".into()
            },
            slots,
            stride_length_m: 1.0,
            phase_origin_cycles: 0.0,
            velocity,
            velocity_keys: Vec::new(),
            velocity_interpolation: "linear".into(),
            idle_blend_speed_m_s: 0.01,
            direction_transition_ms: 100.0,
            movement_frame: "actor_local".into(),
            actor_yaw_deg: 0.0,
            upper_override: None,
            proxies: Vec::new(),
            notes: String::new(),
        }
    }

    #[test]
    fn directional_weights_full_360_wrap_and_phase_sync() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), direction_clip("base", 0.0, n));
        for a in [0.0, 90.0, 180.0, 270.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), a, n));
        }
        let slots = vec![
            slot(0.0, "d0"),
            slot(90.0, "d90"),
            slot(180.0, "d180"),
            slot(270.0, "d270"),
        ];
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: Vec::new(),
            directional: Some(directional_config(slots, [0.0, 1.0])),
        };
        let mid = compose(&cfg, &clips, 0.0).unwrap();
        assert_eq!(mid.directional.as_ref().unwrap().weights.len(), 1);
        assert!((mid.directional.as_ref().unwrap().weights[0].weight - 1.0).abs() < 1e-12);
        // 45 deg between 0 and 90 gives smoothstep(.5)=0.5 / 0.5 -> 45 deg.
        let mut cfg45 = cfg.clone();
        cfg45.directional.as_mut().unwrap().velocity = [math_sin(45.0), math_cos(45.0)];
        let p45 = compose(&cfg45, &clips, 0.0).unwrap();
        let w45 = &p45.directional.as_ref().unwrap().weights;
        assert_eq!(w45.len(), 2);
        assert!((w45.iter().map(|x| x.weight).sum::<f64>() - 1.0).abs() < 1e-12);
        let d45: f64 = (0..4)
            .map(|k| p45.pose.rotations[0][k] * q_axis_x(45.0)[k])
            .sum::<f64>()
            .abs();
        assert!(d45 > 0.9999, "mid blend mismatch {d45}");
        // Full wrap: 350 blends 270..0 (via 360) with weights summing to 1 and
        // no discontinuity across 0/360.
        let mut cfg350 = cfg.clone();
        cfg350.directional.as_mut().unwrap().velocity = [math_sin(350.0), math_cos(350.0)];
        let p350 = compose(&cfg350, &clips, 0.0).unwrap();
        let w350 = &p350.directional.as_ref().unwrap().weights;
        assert!(w350.iter().any(|x| (x.angle_deg - 270.0).abs() < 1e-6));
        assert!(w350.iter().any(|x| x.angle_deg.abs() < 1e-6));
        assert!((w350.iter().map(|x| x.weight).sum::<f64>() - 1.0).abs() < 1e-12);
        let mut cfg10 = cfg.clone();
        cfg10.directional.as_mut().unwrap().velocity = [math_sin(10.0), math_cos(10.0)];
        let p10 = compose(&cfg10, &clips, 0.0).unwrap();
        let mut w10 = cfg10.directional.clone().unwrap();
        w10.velocity = [math_sin(10.0), math_cos(10.0)];
        assert!(p10.directional.is_some());
        // Direction does not change gait phase at constant speed.
        assert!(
            (p350.directional.unwrap().phase_cycles - p10.directional.unwrap().phase_cycles).abs()
                < 1e-12
        );
    }

    #[test]
    fn directional_velocity_track_keeps_phase_continuous_and_speed_scales() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert(
            "base".into(),
            clip("base", n, 1.0, vec![(0.0, vec![IDENTITY_Q], vec![ZERO_T])]),
        );
        for a in [0.0, 90.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), a, n));
        }
        let base_cfg = directional_config(
            vec![
                slot(0.0, "d0"),
                slot(90.0, "d90"),
                slot(180.0, "d0"),
                slot(270.0, "d0"),
            ],
            [0.0, 1.0],
        );
        let mut d = base_cfg;
        d.stride_length_m = 1.0;
        d.velocity_keys = vec![
            VelocityKey {
                time_s: 0.0,
                vx: 0.0,
                vy: 1.0,
            },
            VelocityKey {
                time_s: 1.0,
                vx: 0.0,
                vy: 2.0,
            },
            VelocityKey {
                time_s: 2.0,
                vx: 1.0,
                vy: 2.0,
            },
        ];
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: Vec::new(),
            directional: Some(d),
        };
        let a = compose(&cfg, &clips, 0.999).unwrap();
        let b = compose(&cfg, &clips, 1.001).unwrap();
        let da = a.directional.as_ref().unwrap();
        let db = b.directional.as_ref().unwrap();
        // Phase advances continuously across the speed key transition.
        let speed_at_1 = 2.0;
        let phase_delta = (db.phase_cycles - da.phase_cycles + 1.0) % 1.0;
        assert!(
            (phase_delta - speed_at_1 * 0.002).abs() < 0.004,
            "phase jump {phase_delta}"
        );
        assert!((da.speed_m_s - 2.0).abs() < 0.01 && (db.speed_m_s - 2.0).abs() < 0.01);
        let mid = compose(&cfg, &clips, 1.5).unwrap();
        let dm = mid.directional.as_ref().unwrap();
        assert!(
            dm.direction_deg > 10.0 && dm.direction_deg < 20.0,
            "dir {}",
            dm.direction_deg
        );
        assert!(dm.speed_m_s > 2.0);
        assert!((dm.weights.iter().map(|w| w.weight).sum::<f64>() - 1.0).abs() < 1e-12);
        // Stopping blends toward rest pose cleanly at speed 0.
        let mut zero = cfg.clone();
        zero.directional.as_mut().unwrap().velocity_keys.clear();
        zero.directional.as_mut().unwrap().velocity = [0.0, 0.0];
        let stopped = compose(&zero, &clips, 0.5).unwrap();
        let dz = stopped.directional.unwrap();
        assert_eq!(dz.speed_m_s, 0.0);
        assert_eq!(dz.locomotion_weight, 0.0);
        assert_eq!(stopped.pose.rotations[0], IDENTITY_Q);
    }

    #[test]
    fn directional_transition_window_smooths_pose_and_stop_without_phase_reset() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), direction_clip("base", 0.0, n));
        for a in [0.0, 90.0, 180.0, 270.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), a, n));
        }
        let slots = vec![
            slot(0.0, "d0"),
            slot(90.0, "d90"),
            slot(180.0, "d180"),
            slot(270.0, "d270"),
        ];
        let keys = vec![
            VelocityKey {
                time_s: 0.0,
                vx: 1.0,
                vy: 0.0,
            },
            VelocityKey {
                time_s: 0.4,
                vx: -1.0,
                vy: 0.0,
            },
            VelocityKey {
                time_s: 0.8,
                vx: 0.0,
                vy: 0.0,
            },
        ];
        let make_cfg = |ms: f64| {
            let mut d = directional_config(slots.clone(), [1.0, 0.0]);
            d.velocity_keys = keys.clone();
            d.velocity_interpolation = "step".into();
            d.direction_transition_ms = ms;
            CompositionConfig {
                clip_turns: BTreeMap::new(),
                joint_count: n,
                locomotion_clip_id: "base".into(),
                locomotion_looped: true,
                locomotion_speed: 1.0,
                events: Vec::new(),
                directional: Some(d),
            }
        };
        let cfg100 = make_cfg(100.0);
        let cfg0 = make_cfg(0.0);
        let max_step = |cfg: &CompositionConfig| {
            let mut prev: Option<Quat> = None;
            let mut max_step = 0.0_f64;
            for i in 0..=80 {
                let t = i as f64 * 0.0125;
                let p = compose(cfg, &clips, t).unwrap();
                let q = p.pose.rotations[0];
                assert!(q.iter().all(|v| v.is_finite()));
                if let Some(prev) = prev {
                    let dot = (0..4).map(|k| prev[k] * q[k]).sum::<f64>().abs();
                    max_step = max_step.max(dot.min(1.0).acos() * 2.0);
                }
                prev = Some(q);
            }
            max_step
        };
        let smooth_step = max_step(&cfg100);
        let instant_step = max_step(&cfg0);
        assert!(
            smooth_step < instant_step * 0.75,
            "transition did not smooth: {smooth_step} vs {instant_step}"
        );
        // Raw direction intent updates immediately; weights crossfade over the
        // transition window and phase is always analytic velocity integration.
        let early = compose(&cfg100, &clips, 0.401)
            .unwrap()
            .directional
            .unwrap();
        assert!((early.direction_deg - 270.0).abs() < 1e-6);
        assert!((early.phase_cycles - 0.401).abs() < 1e-9);
        assert!(
            early
                .weights
                .iter()
                .any(|w| (w.angle_deg - 90.0).abs() < 1e-6)
        );
        assert!(
            early
                .weights
                .iter()
                .any(|w| (w.angle_deg - 270.0).abs() < 1e-6)
        );
        let mid = compose(&cfg100, &clips, 0.45).unwrap().directional.unwrap();
        assert!(
            mid.weights
                .iter()
                .any(|w| (w.angle_deg - 90.0).abs() < 1e-6)
        );
        assert!(
            mid.weights
                .iter()
                .any(|w| (w.angle_deg - 270.0).abs() < 1e-6)
        );
        assert!((mid.weights.iter().map(|w| w.weight).sum::<f64>() - 1.0).abs() < 1e-12);
        assert!((mid.phase_cycles - 0.45).abs() < 1e-9);
        let done = compose(&cfg100, &clips, 0.5).unwrap().directional.unwrap();
        assert!((done.phase_cycles - 0.5).abs() < 1e-9);
        assert_eq!(done.weights.len(), 1);
        assert!((done.weights[0].angle_deg - 270.0).abs() < 1e-6);
        // Stopping holds the accumulated phase while pose/loco weight fades.
        let before_stop = compose(&cfg100, &clips, 0.8).unwrap();
        let stop_mid = compose(&cfg100, &clips, 0.84).unwrap();
        let after_stop = compose(&cfg100, &clips, 0.91).unwrap();
        assert!((before_stop.directional.as_ref().unwrap().phase_cycles - 0.8).abs() < 1e-9);
        assert!((stop_mid.directional.as_ref().unwrap().phase_cycles - 0.8).abs() < 1e-9);
        assert!((after_stop.directional.as_ref().unwrap().phase_cycles - 0.8).abs() < 1e-9);
        let sm = stop_mid.directional.as_ref().unwrap();
        assert!(sm.smoothed_speed_m_s > 0.05 && sm.smoothed_speed_m_s < 0.95);
        assert!(sm.locomotion_weight > 0.05 && sm.locomotion_weight < 0.95);
        let end = after_stop.directional.as_ref().unwrap();
        assert_eq!(end.locomotion_weight, 0.0);
        assert_eq!(after_stop.pose.rotations[0], IDENTITY_Q);
        // Invalid transition ranges are rejected.
        let mut bad = cfg100.clone();
        bad.directional.as_mut().unwrap().direction_transition_ms = -1.0;
        assert!(compose(&bad, &clips, 0.1).is_err());
        let mut bad2 = cfg100;
        bad2.directional.as_mut().unwrap().direction_transition_ms = 2500.0;
        assert!(compose(&bad2, &clips, 0.1).is_err());
    }

    #[test]
    fn directional_family_override_claims_and_events() {
        let n = 3;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), direction_clip("base", 0.0, n));
        for a in [0.0, 90.0, 180.0, 270.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), 0.0, n));
        }
        clips.insert("hold".into(), direction_clip("hold", 60.0, n));
        clips.insert("act".into(), action_clip("act", 0, 30.0, n));
        let mut dir = directional_config(
            vec![
                slot(0.0, "d0"),
                slot(90.0, "d90"),
                slot(180.0, "d180"),
                slot(270.0, "d270"),
            ],
            [0.0, 1.0],
        );
        dir.upper_override = Some(DirectionalUpperOverride {
            clip_id: "hold".into(),
            mask: vec![1.0, 0.0, 0.0],
            priority: 10,
            allow_constraints: false,
        });
        let low_event = ev("act", "act", vec![1.0, 0.0, 0.0]);
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: vec![low_event],
            directional: Some(dir),
        };
        // At t=0.0 event is active (blend 0, duration 1) and priority 20 overrides family priority 10.
        let out = compose(&cfg, &clips, 0.0).unwrap();
        assert_eq!(out.claims[0].as_ref().unwrap().layer_id, "act");
        assert!(
            out.conflicts
                .iter()
                .any(|c| c.existing_layer.starts_with("family:"))
        );
        assert!(
            out.active_layers
                .iter()
                .any(|l| l.id.starts_with("family:"))
        );
        // Outside event window (t=2), family hold stays claimed and applied.
        let hold = compose(&cfg, &clips, 2.0).unwrap();
        assert!(
            hold.claims[0]
                .as_ref()
                .unwrap()
                .layer_id
                .starts_with("family:")
        );
        let d: f64 = (0..4)
            .map(|k| hold.pose.rotations[0][k] * q_axis_x(60.0)[k])
            .sum::<f64>()
            .abs();
        assert!(d > 0.9999);
    }

    fn math_sin(deg: f64) -> f64 {
        (deg.to_radians()).sin()
    }
    fn math_cos(deg: f64) -> f64 {
        (deg.to_radians()).cos()
    }

    #[test]
    fn authored_interpolation_modes_step_linear_smoothstep() {
        let n = 1;
        let make = |mode: InterpolationMode| PoseClip {
            clip_id: format!("interp-{mode:?}"),
            duration_s: 1.0,
            joint_count: n,
            frames: vec![
                PoseFrame {
                    time: 0.0,
                    rotations: vec![IDENTITY_Q],
                    translations: vec![ZERO_T],
                    interpolation: mode,
                },
                PoseFrame {
                    time: 1.0,
                    rotations: vec![q_axis_x(90.0)],
                    translations: vec![ZERO_T],
                    interpolation: InterpolationMode::Linear,
                },
            ],
        };
        let angle = |p: &SampledPose| -> f64 {
            let q = p.rotations[0];
            2.0 * q[3].clamp(-1.0, 1.0).acos().to_degrees()
        };
        let step = sample_clip(&make(InterpolationMode::Step), 0.75, false);
        assert!(
            angle(&step).abs() < 1e-9,
            "step must hold previous key: {}",
            angle(&step)
        );
        let linear = sample_clip(&make(InterpolationMode::Linear), 0.25, false);
        assert!((angle(&linear) - 22.5).abs() < 1e-6);
        let smooth = sample_clip(&make(InterpolationMode::Smoothstep), 0.25, false);
        assert!((angle(&smooth) - 90.0 * smoothstep(0.25)).abs() < 1e-6);
        let mid = sample_clip(&make(InterpolationMode::Smoothstep), 0.5, false);
        assert!((angle(&mid) - 45.0).abs() < 1e-6);
    }

    #[test]
    fn retiming_piecewise_linear_map_and_layer_sampling() {
        let points = vec![
            RetimePoint {
                attack_time_s: 0.0,
                source_time_s: 0.0,
            },
            RetimePoint {
                attack_time_s: 0.7,
                source_time_s: 0.7,
            },
            RetimePoint {
                attack_time_s: 1.0,
                source_time_s: 1.1,
            },
        ];
        validate_retime_points(&points).unwrap();
        let s = retime_sample(&points, 0.85);
        assert!((s.source_time_s - 0.9).abs() < 1e-9);
        assert!((s.playback_speed - (0.4 / 0.3)).abs() < 1e-9);
        assert_eq!(s.segment_index, 1);
        assert!((source_to_retime(&points, 0.9) - 0.85).abs() < 1e-9);
        assert!((retime_to_source(&points, 1.0) - 1.1).abs() < 1e-9);
        let bad = vec![
            RetimePoint {
                attack_time_s: 0.0,
                source_time_s: 0.0,
            },
            RetimePoint {
                attack_time_s: 0.5,
                source_time_s: 0.2,
            },
            RetimePoint {
                attack_time_s: 0.5,
                source_time_s: 0.4,
            },
        ];
        assert!(validate_retime_points(&bad).is_err());
        // Layer sampling at retimed attack time 0.85 reads source 0.9,
        // while source clip keyframes remain untouched.
        let n = 1;
        let clip = PoseClip {
            clip_id: "retime".into(),
            duration_s: 2.0,
            joint_count: n,
            frames: vec![
                PoseFrame {
                    time: 0.0,
                    rotations: vec![IDENTITY_Q],
                    translations: vec![ZERO_T],
                    interpolation: InterpolationMode::Linear,
                },
                PoseFrame {
                    time: 2.0,
                    rotations: vec![q_axis_x(180.0)],
                    translations: vec![ZERO_T],
                    interpolation: InterpolationMode::Linear,
                },
            ],
        };
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), {
            let mut c = clip.clone();
            c.clip_id = "base".into();
            c
        });
        clips.insert("retime".into(), clip);
        let mut event = ev("attack", "retime", vec![1.0]);
        event.start_time = 0.0;
        event.duration_s = Some(1.0);
        event.retiming = points;
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: vec![event],
            directional: None,
        };
        let composed = compose(&cfg, &clips, 0.85).unwrap();
        let q = composed.pose.rotations[0];
        let expected = q_axis_x(0.9 / 2.0 * 180.0);
        let dot: f64 = (0..4).map(|k| q[k] * expected[k]).sum::<f64>().abs();
        assert!(2.0 * dot.min(1.0).acos() < 1e-6);
    }

    #[test]
    fn collision_primitives_contacts_and_motion() {
        let sphere = |id: &str, pos: Vec3, r: f64| CollisionShape {
            id: id.into(),
            shape_type: "sphere".into(),
            transform: CollisionTransform {
                position: pos,
                orientation_xyzw: IDENTITY_Q,
            },
            dimensions_m: [r, r * 2.0, r * 2.0],
        };
        let capsule = |id: &str, pos: Vec3, r: f64, len: f64, q: Quat| CollisionShape {
            id: id.into(),
            shape_type: "capsule".into(),
            transform: CollisionTransform {
                position: pos,
                orientation_xyzw: q,
            },
            dimensions_m: [r, len, r],
        };
        let boxs = |id: &str, pos: Vec3, dims: Vec3, q: Quat| CollisionShape {
            id: id.into(),
            shape_type: "box".into(),
            transform: CollisionTransform {
                position: pos,
                orientation_xyzw: q,
            },
            dimensions_m: dims,
        };
        // sphere-sphere
        assert!(
            collision_shapes_intersect(
                &sphere("a", [0.0, 0.0, 0.0], 0.5),
                &sphere("b", [0.8, 0.0, 0.0], 0.5)
            )
            .is_some()
        );
        assert!(
            collision_shapes_intersect(
                &sphere("a", [0.0, 0.0, 0.0], 0.5),
                &sphere("b", [1.2, 0.0, 0.0], 0.5)
            )
            .is_none()
        );
        // capsule-sphere and capsule-box
        let cap = capsule("blade", [0.0, 0.0, 1.0], 0.05, 1.0, IDENTITY_Q);
        assert!(collision_shapes_intersect(&cap, &sphere("head", [0.0, 0.3, 1.0], 0.12)).is_some());
        let target = boxs("torso", [0.0, 0.3, 1.0], [0.4, 0.3, 0.5], IDENTITY_Q);
        let hit = collision_shapes_intersect(&cap, &target).expect("capsule through box");
        assert!(hit.penetration_m >= 0.0);
        assert!(
            collision_shapes_intersect(
                &cap,
                &boxs("far", [2.0, 0.0, 1.0], [0.4, 0.3, 0.5], IDENTITY_Q)
            )
            .is_none()
        );
        // capsule-capsule
        assert!(
            collision_shapes_intersect(
                &cap,
                &capsule("other", [0.1, 0.0, 1.0], 0.05, 1.0, IDENTITY_Q)
            )
            .is_some()
        );
        assert!(
            collision_shapes_intersect(
                &cap,
                &capsule("far", [0.2, 0.0, 1.0], 0.05, 1.0, IDENTITY_Q)
            )
            .is_none()
        );
        // box-box with 45 degree rotation (SAT)
        let q45 = quat_from_euler_deg_xyz(0.0, 0.0, 45.0);
        let b1 = boxs("b1", [0.0, 0.0, 0.0], [1.0, 0.4, 0.4], IDENTITY_Q);
        let b2 = boxs("b2", [0.6, 0.0, 0.0], [0.4, 0.4, 0.4], q45);
        assert!(collision_shapes_intersect(&b1, &b2).is_some());
        assert!(
            collision_shapes_intersect(&b1, &boxs("b3", [0.9, 0.0, 0.0], [0.4, 0.4, 0.4], q45))
                .is_none()
        );
        // motion accounts for rotation of capsule endpoints
        let t0 = CollisionTransform {
            position: [0.0, 0.0, 0.0],
            orientation_xyzw: IDENTITY_Q,
        };
        let t1 = CollisionTransform {
            position: [0.0, 0.0, 0.0],
            orientation_xyzw: quat_from_euler_deg_xyz(0.0, 0.0, 90.0),
        };
        let motion = collision_motion_between("capsule", [0.05, 1.0, 0.05], &t0, &t1);
        assert!(motion.rotation_deg > 89.9 && motion.rotation_deg < 90.1);
        assert!(motion.translation_m > 0.7);
    }

    #[test]
    fn timings_are_reported_separately() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), base_clip(n));
        clips.insert("act".into(), action_clip("act", 0, 10.0, n));
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: vec![ev("act", "act", vec![1.0])],
            directional: None,
        };
        let (out, timings) = compose_timed(&cfg, &clips, 0.5).unwrap();
        assert_eq!(out.claims.len(), 1);
        assert!(timings.clip_sampling_ms >= 0.0);
        assert!(timings.pose_composition_ms >= 0.0);
        assert!(timings.total_ms >= timings.clip_sampling_ms);
    }

    #[test]
    fn actor_local_world_roundtrip_and_yaw_convention() {
        for yaw in [0.0, 37.5, 90.0, 180.0, 270.0, 359.25] {
            let local = [0.42, 1.17];
            let world = actor_local_to_world_xy(yaw, local);
            let back = actor_world_to_local_xy(yaw, world);
            assert!((back[0] - local[0]).abs() < 1e-12);
            assert!((back[1] - local[1]).abs() < 1e-12);
            let fwd = actor_local_to_world_xy(yaw, [0.0, 1.0]);
            let yaw_rad = yaw.to_radians();
            assert!((fwd[0] - yaw_rad.sin()).abs() < 1e-12);
            assert!((fwd[1] - yaw_rad.cos()).abs() < 1e-12);
        }
    }

    #[test]
    fn directional_world_frame_converts_to_local_forward_for_actor_yaw() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), direction_clip("base", 0.0, n));
        for a in [0.0, 90.0, 180.0, 270.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), a, n));
        }
        let slots = vec![
            slot(0.0, "d0"),
            slot(90.0, "d90"),
            slot(180.0, "d180"),
            slot(270.0, "d270"),
        ];
        let base = directional_config(slots, [0.0, 1.0]);
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: Vec::new(),
            directional: Some(DirectionalLocomotionConfig {
                movement_frame: "world".into(),
                actor_yaw_deg: 90.0,
                velocity: [1.0, 0.0],
                ..base.clone()
            }),
        };
        let p = compose(&cfg, &clips, 0.25).unwrap();
        let d = p.directional.unwrap();
        assert!((d.direction_deg).abs() < 1e-9);
        assert!((d.velocity[0]).abs() < 1e-9 && (d.velocity[1] - 1.0).abs() < 1e-9);
        assert!((d.world_velocity[0] - 1.0).abs() < 1e-9 && d.world_velocity[1].abs() < 1e-9);
        assert!((d.world_direction_deg - 90.0).abs() < 1e-9);
        assert!((d.speed_m_s - 1.0).abs() < 1e-9);
    }

    #[test]
    fn directional_actor_local_world_velocity_rotates_with_actor_yaw() {
        let n = 1;
        let mut clips = BTreeMap::new();
        clips.insert("base".into(), direction_clip("base", 0.0, n));
        for a in [0.0, 90.0, 180.0, 270.0] {
            clips.insert(format!("d{a}"), direction_clip(&format!("d{a}"), a, n));
        }
        let slots = vec![
            slot(0.0, "d0"),
            slot(90.0, "d90"),
            slot(180.0, "d180"),
            slot(270.0, "d270"),
        ];
        let base = directional_config(slots, [0.0, 1.0]);
        let cfg = CompositionConfig {
            clip_turns: BTreeMap::new(),
            joint_count: n,
            locomotion_clip_id: "base".into(),
            locomotion_looped: true,
            locomotion_speed: 1.0,
            events: Vec::new(),
            directional: Some(DirectionalLocomotionConfig {
                movement_frame: "actor_local".into(),
                actor_yaw_deg: 90.0,
                velocity: [0.0, 1.0],
                ..base
            }),
        };
        let p = compose(&cfg, &clips, 0.25).unwrap();
        let d = p.directional.unwrap();
        assert!((d.direction_deg).abs() < 1e-9);
        assert!((d.world_velocity[0] - 1.0).abs() < 1e-9 && d.world_velocity[1].abs() < 1e-9);
        assert!((d.world_direction_deg - 90.0).abs() < 1e-9);
    }
}
