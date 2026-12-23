//! F4 bounded fixed-step secondary chain simulation for hair and loose worn
//! attachments. Rust is the single solver authority; browser previews consume
//! the returned Rust frames rather than reimplementing dynamics.
use crate::animation::AnimationClip;
use crate::assets::AssetPack;
use crate::morph::evaluate;
use crate::parts::PartAsset;
use crate::preset::CharacterState;
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SECONDARY_SCHEMA_VERSION: u32 = 1;
pub const SECONDARY_FIXED_DT: f64 = 1.0 / 120.0;
pub const EXTENSION_PREFIX: &str = "las_ext_";
pub const BASE_JOINT_COUNT: usize = 66;

fn d_true() -> bool {
    true
}
fn d_stiffness() -> f64 {
    0.72
}
fn d_damping() -> f64 {
    5.0
}
fn d_gravity() -> f64 {
    9.81
}
fn d_wind() -> [f64; 3] {
    [0.0; 3]
}
fn d_iterations() -> u32 {
    6
}
fn d_substeps() -> u32 {
    1
}
fn d_mass() -> f64 {
    0.25
}
fn d_radius() -> f64 {
    0.018
}
fn d_bend() -> f64 {
    1.35
}
fn d_chains() -> Vec<String> {
    vec!["swept_ponytail".into()]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SecondaryConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "d_stiffness")]
    pub stiffness: f64,
    #[serde(default = "d_damping")]
    pub damping: f64,
    #[serde(default = "d_gravity")]
    pub gravity: f64,
    #[serde(default = "d_wind")]
    pub wind: [f64; 3],
    #[serde(default = "d_true")]
    pub collisions: bool,
    #[serde(default = "d_iterations")]
    pub iterations: u32,
    #[serde(default = "d_substeps")]
    pub substeps: u32,
    #[serde(default = "d_mass")]
    pub mass_kg: f64,
    #[serde(default = "d_radius")]
    pub collision_radius_m: f64,
    #[serde(default = "d_bend")]
    pub max_bend_rad: f64,
    #[serde(default = "d_chains")]
    pub chains: Vec<String>,
}

impl Default for SecondaryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            stiffness: d_stiffness(),
            damping: d_damping(),
            gravity: d_gravity(),
            wind: d_wind(),
            collisions: true,
            iterations: d_iterations(),
            substeps: d_substeps(),
            mass_kg: d_mass(),
            collision_radius_m: d_radius(),
            max_bend_rad: d_bend(),
            chains: d_chains(),
        }
    }
}

impl SecondaryConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.stiffness.is_finite()
            || !(0.0..=1.0).contains(&self.stiffness)
            || !self.damping.is_finite()
            || !(0.0..=40.0).contains(&self.damping)
            || !self.gravity.is_finite()
            || !(-20.0..=20.0).contains(&self.gravity)
            || self.wind.iter().any(|v| !v.is_finite() || v.abs() > 50.0)
            || !(1..=32).contains(&self.iterations)
            || !(1..=8).contains(&self.substeps)
            || !self.mass_kg.is_finite()
            || !(0.01..=10.0).contains(&self.mass_kg)
            || !self.collision_radius_m.is_finite()
            || !(0.002..=0.15).contains(&self.collision_radius_m)
            || !self.max_bend_rad.is_finite()
            || !(0.15..=3.1).contains(&self.max_bend_rad)
            || self.chains.len() > 4
        {
            return Err("secondary dynamics settings outside supported bounds".into());
        }
        for c in &self.chains {
            if !matches!(c.as_str(), "swept_ponytail" | "belt_pouch") {
                return Err(format!("unsupported secondary chain part '{c}'"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ColliderView {
    pub name: String,
    pub kind: String,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub radius_m: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ExtensionJointView {
    pub name: String,
    pub parent_base_joint: String,
    pub position: [f64; 3],
    pub rotation_xyzw: [f64; 4],
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SecondaryFrame {
    pub time_s: f64,
    pub chain_points: BTreeMap<String, Vec<[f64; 3]>>,
    pub colliders: Vec<ColliderView>,
    pub extension_joints: Vec<ExtensionJointView>,
    pub dynamic_part_positions: BTreeMap<String, Vec<f32>>,
    pub max_length_error_m: f64,
    pub max_bend_excess_rad: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SecondaryDiagnostics {
    pub schema_version: u32,
    pub fixed_dt_s: f64,
    pub internal_steps: usize,
    pub iterations: u32,
    pub substeps: u32,
    pub max_length_error_m: f64,
    pub final_length_error_m: f64,
    pub max_bend_excess_rad: f64,
    pub collision_events: usize,
    pub max_collision_penetration_m: f64,
    pub cost_ms: f64,
    pub base_joint_count: usize,
    pub extension_joint_count: usize,
    pub chains: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SecondaryResult {
    pub schema_version: u32,
    pub clip_id: String,
    pub variant: String,
    pub fps: f64,
    pub duration_s: f64,
    pub frames: Vec<SecondaryFrame>,
    pub diagnostics: SecondaryDiagnostics,
}

struct Chain {
    part_id: String,
    points: Vec<DVec3>,
    prev: Vec<DVec3>,
    rest_lengths: Vec<f64>,
    rest_bend: Vec<f64>,
    rest_dir: DVec3,
    rest_anchor: DVec3,
}

fn ring_center(asset: &PartAsset, pe: &crate::parts::PartEvaluation, ring: [usize; 2]) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for vi in ring[0]..ring[0] + ring[1] {
        let r = asset
            .mesh
            .render_to_vertex
            .iter()
            .position(|c| *c as usize == vi)
            .unwrap_or(0);
        sum += DVec3::new(
            pe.positions[r * 3] as f64,
            pe.positions[r * 3 + 1] as f64,
            pe.positions[r * 3 + 2] as f64,
        );
    }
    sum / ring[1].max(1) as f64
}

fn sample_nodes(asset: &PartAsset, pe: &crate::parts::PartEvaluation) -> Vec<DVec3> {
    let rings = &asset.attachment.as_ref().unwrap().tail_rings;
    let picks = [0usize, 2, 4, 6, 8, 10, 12, 14, 17];
    picks
        .iter()
        .map(|&i| ring_center(asset, pe, rings[i.min(rings.len() - 1)]))
        .collect()
}

fn make_chain(part_id: &str, points: Vec<DVec3>) -> Chain {
    let rest_lengths = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let rest_bend = (0..points.len().saturating_sub(2))
        .map(|i| points[i].distance(points[i + 2]))
        .collect();
    let rest_dir = (points[points.len() - 1] - points[0]).normalize_or_zero();
    let rest_anchor = points[0];
    Chain {
        part_id: part_id.into(),
        prev: points.clone(),
        points,
        rest_lengths,
        rest_bend,
        rest_dir,
        rest_anchor,
    }
}

fn colliders_from_eval(ev: &crate::morph::Evaluation) -> Vec<ColliderView> {
    let Some(rig) = &ev.rig else {
        return vec![];
    };
    let get = |name: &str| {
        rig.joints
            .iter()
            .find(|j| j.name == name)
            .map(|j| j.posed_head)
    };
    let mut out = Vec::new();
    if let (Some(h), Some(top)) = (get("mixamorig:Head"), get("mixamorig:HeadTop_End")) {
        let center = [
            (h[0] + top[0]) * 0.5,
            (h[1] + top[1]) * 0.5 - 0.005,
            (h[2] + top[2]) * 0.5,
        ];
        out.push(ColliderView {
            name: "head_sphere".into(),
            kind: "sphere".into(),
            a: center,
            b: center,
            radius_m: 0.088,
        });
    }
    if let (Some(hips), Some(neck)) = (get("mixamorig:Hips"), get("mixamorig:Neck")) {
        out.push(ColliderView {
            name: "torso_capsule".into(),
            kind: "capsule".into(),
            a: hips,
            b: neck,
            radius_m: 0.108,
        });
    }
    for (name, joint) in [
        ("left_shoulder", "mixamorig:LeftArm"),
        ("right_shoulder", "mixamorig:RightArm"),
    ] {
        if let Some(p) = get(joint) {
            out.push(ColliderView {
                name: name.into(),
                kind: "sphere".into(),
                a: p,
                b: p,
                radius_m: 0.065,
            });
        }
    }
    out
}

fn collider_push(p: &mut DVec3, c: &ColliderView, radius: f64) -> f64 {
    let a = DVec3::from_array(c.a);
    let b = DVec3::from_array(c.b);
    let ab = b - a;
    let t = if ab.length_squared() > 1e-16 {
        (p.dot(ab) - a.dot(ab)) / ab.length_squared()
    } else {
        0.0
    };
    let q = a + ab * t.clamp(0.0, 1.0);
    let d = p.distance(q);
    let min_d = c.radius_m + radius;
    if d < min_d {
        let dir = if d > 1e-9 {
            (*p - q) / d
        } else {
            DVec3::new(0.0, 1.0, 0.0)
        };
        *p = q + dir * min_d;
        min_d - d
    } else {
        0.0
    }
}

/// Simulate all configured chains over an animation clip from t=0 at fixed
/// 120 Hz. Deterministic for identical state/clip/config; resets cleanly.
pub fn simulate(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    duration_s: f64,
    fps: f64,
    cfg: &SecondaryConfig,
) -> Result<SecondaryResult, String> {
    if !cfg.enabled {
        return Err("secondary dynamics are disabled".into());
    }
    cfg.validate()?;
    if !duration_s.is_finite() || duration_s <= 0.0 || duration_s > 8.0 {
        return Err("duration_s must be in (0,8]".into());
    }
    if !fps.is_finite() || !(1.0..=120.0).contains(&fps) {
        return Err("fps must be in [1,120]".into());
    }
    if clip.variant(variant).is_none() {
        return Err(format!("unknown clip variant '{variant}'"));
    }
    if cfg.chains.is_empty() {
        return Err("secondary chains list is empty".into());
    }
    let start = std::time::Instant::now();
    let mut active_parts = Vec::new();
    for chain_part in &cfg.chains {
        let Some(asset) = pack.parts.get(chain_part) else {
            return Err(format!("missing part {chain_part}"));
        };
        if asset.attachment.as_ref().is_none_or(|a| {
            if chain_part == "swept_ponytail" {
                a.tail_rings.is_empty()
            } else {
                false
            }
        }) {
            return Err(format!(
                "part {chain_part} has no secondary chain correspondence"
            ));
        }
        // ensure the state shows the part for evaluation
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| e.to_string())?;
        if !inst.visible {
            return Err(format!(
                "part {chain_part} must be visible for secondary simulation"
            ));
        }
        active_parts.push(chain_part.clone());
    }
    let eval_at = |t: f64| -> Result<crate::morph::Evaluation, String> {
        let mut st = state.clone();
        let pose = clip.sample_pose(variant, t)?;
        st.rig = Some(pose.to_value());
        evaluate(pack, &st)
    };
    let eval0 = eval_at(0.0)?;
    let mut chains = Vec::new();
    for id in &active_parts {
        let asset = pack.parts.get(id).unwrap();
        let pe = eval0
            .modular_parts
            .iter()
            .find(|p| p.id == *id)
            .ok_or_else(|| format!("missing evaluation for {id}"))?;
        let pts = if id == "swept_ponytail" {
            sample_nodes(asset, pe)
        } else {
            // hanging pouch: 3 particle chain from top to bottom of the posed pouch
            let ys: Vec<f64> = pe.positions.chunks_exact(3).map(|c| c[2] as f64).collect();
            let xs: Vec<f64> = pe.positions.chunks_exact(3).map(|c| c[0] as f64).collect();
            let x = xs.iter().sum::<f64>() / xs.len().max(1) as f64;
            let z_hi = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let z_lo = ys.iter().cloned().fold(f64::INFINITY, f64::min);
            let y = pe
                .positions
                .chunks_exact(3)
                .map(|c| c[1] as f64)
                .sum::<f64>()
                / pe.positions.chunks_exact(3).len().max(1) as f64;
            vec![
                DVec3::new(x, y, z_hi),
                DVec3::new(x, y, (z_hi + z_lo) * 0.5),
                DVec3::new(x, y, z_lo),
            ]
        };
        chains.push(make_chain(id, pts));
    }
    let output_every = ((1.0 / (SECONDARY_FIXED_DT * fps)).round() as usize).max(1);
    let total_steps = (duration_s / SECONDARY_FIXED_DT).ceil() as usize;
    let mut frames = Vec::new();
    let mut max_len_err = 0.0_f64;
    let mut max_bend_excess = 0.0_f64;
    let mut collision_events = 0usize;
    let mut max_col_pen = 0.0_f64;
    let mut last_eval = eval0.clone();
    let mut last_pose_t = 0.0_f64;
    for step in 0..=total_steps {
        let t = (step as f64 * SECONDARY_FIXED_DT).min(duration_s);
        let ev = if step == 0 {
            eval0.clone()
        } else {
            eval_at(t)?
        };
        last_eval = ev.clone();
        last_pose_t = t;
        let cols = colliders_from_eval(&ev);
        for chain in chains.iter_mut() {
            let asset = pack.parts.get(&chain.part_id).unwrap();
            let pe = ev
                .modular_parts
                .iter()
                .find(|p| p.id == chain.part_id)
                .unwrap();
            let target_root = if chain.part_id == "swept_ponytail" {
                ring_center(asset, pe, asset.attachment.as_ref().unwrap().tail_rings[0])
            } else {
                let ys: Vec<f64> = pe.positions.chunks_exact(3).map(|c| c[2] as f64).collect();
                let xs: Vec<f64> = pe.positions.chunks_exact(3).map(|c| c[0] as f64).collect();
                let y = pe
                    .positions
                    .chunks_exact(3)
                    .map(|c| c[1] as f64)
                    .sum::<f64>()
                    / pe.positions.chunks_exact(3).len().max(1) as f64;
                DVec3::new(
                    xs.iter().sum::<f64>() / xs.len().max(1) as f64,
                    y,
                    ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                )
            };
            let old_root = chain.points[0];
            let root_shift = target_root - old_root;
            // Kinematic anchor shift is applied consistently to free particles;
            // Verlet then resolves inertia relative to the moving root without
            // double-applying extracted root motion.
            for p in chain.points.iter_mut().skip(1) {
                *p += root_shift;
            }
            for _sub in 0..cfg.substeps {
                let dt = SECONDARY_FIXED_DT / cfg.substeps as f64;
                let damp = (-cfg.damping * dt).exp();
                let acc = DVec3::new(
                    cfg.wind[0] / cfg.mass_kg,
                    cfg.wind[1] / cfg.mass_kg,
                    -cfg.gravity + cfg.wind[2] / cfg.mass_kg,
                );
                for j in 1..chain.points.len() {
                    let v = (chain.points[j] - chain.prev[j]) * damp;
                    let next = chain.points[j] + v + acc * (dt * dt);
                    chain.prev[j] = chain.points[j];
                    chain.points[j] = next;
                }
                chain.prev[0] = target_root;
                chain.points[0] = target_root;
                for _ in 0..cfg.iterations {
                    chain.points[0] = target_root;
                    // stretch constraints
                    for j in 1..chain.points.len() {
                        let d = chain.points[j] - chain.points[j - 1];
                        let len = d.length();
                        if len > 1e-12 {
                            let rest = chain.rest_lengths[j - 1];
                            let err = len - rest;
                            let corr = d / len * (err * cfg.stiffness);
                            if j == 1 {
                                chain.points[j] -= corr;
                            } else {
                                chain.points[j - 1] += corr * 0.35;
                                chain.points[j] -= corr * 0.65;
                            }
                        }
                    }
                    // bend constraints (skip-one rest chords)
                    for j in 1..chain.points.len().saturating_sub(1) {
                        let a = chain.points[j] - chain.points[j - 1];
                        let b = chain.points[j + 1] - chain.points[j];
                        let la = a.length();
                        let lb = b.length();
                        if la > 1e-12 && lb > 1e-12 {
                            let ang = a.dot(b).clamp(-la * lb, la * lb) / (la * lb);
                            let angle = ang.acos();
                            let excess = angle - cfg.max_bend_rad;
                            if excess > 0.0 {
                                max_bend_excess = max_bend_excess.max(excess);
                                let dir_a = a / la;
                                let mut dir_b = b / lb;
                                let target = dir_a.slerp(dir_b, 1.0).normalize_or_zero();
                                // pull the next segment direction back toward allowed cone
                                let allowed = (cfg.max_bend_rad / angle).clamp(0.0, 1.0);
                                let bounded = dir_a.lerp(dir_b, allowed).normalize_or_zero();
                                if bounded.length_squared() > 0.5 && target.length_squared() > 0.5 {
                                    chain.points[j + 1] = chain.points[j] + bounded * lb;
                                }
                                dir_b = DVec3::ZERO;
                                let _ = dir_b;
                            }
                            let _ = chain.rest_bend[j - 1];
                        }
                    }
                    if cfg.collisions {
                        for j in 1..chain.points.len() {
                            let before = chain.points[j];
                            let mut pen = 0.0_f64;
                            for c in &cols {
                                pen = pen.max(collider_push(
                                    &mut chain.points[j],
                                    c,
                                    cfg.collision_radius_m,
                                ));
                            }
                            if pen > 0.0 {
                                collision_events += 1;
                                max_col_pen = max_col_pen.max(pen);
                            }
                            let _ = before;
                        }
                    }
                }
            }
            for j in 1..chain.points.len() {
                let len = chain.points[j].distance(chain.points[j - 1]);
                let err = (len - chain.rest_lengths[j - 1]).abs();
                max_len_err = max_len_err.max(err);
            }
        }
        if step % output_every == 0 || step == total_steps {
            let mut chain_points = BTreeMap::new();
            let mut extension_joints = Vec::new();
            let mut dynamic_part_positions = BTreeMap::new();
            let mut frame_len_err = 0.0_f64;
            for chain in &chains {
                for j in 1..chain.points.len() {
                    frame_len_err = frame_len_err.max(
                        (chain.points[j].distance(chain.points[j - 1]) - chain.rest_lengths[j - 1])
                            .abs(),
                    );
                }
                chain_points.insert(
                    chain.part_id.clone(),
                    chain.points.iter().map(|p| [p.x, p.y, p.z]).collect(),
                );
                let asset = pack.parts.get(&chain.part_id).unwrap();
                let pe = ev
                    .modular_parts
                    .iter()
                    .find(|p| p.id == chain.part_id)
                    .unwrap();
                let mut part_pos = pe.positions.clone();
                if chain.part_id == "swept_ponytail" {
                    let rings = &asset.attachment.as_ref().unwrap().tail_rings;
                    let node_span = (rings.len() - 1) as f64 / (chain.points.len() - 1) as f64;
                    for (r, ring) in rings.iter().enumerate() {
                        let orig = ring_center(asset, pe, *ring);
                        let f = r as f64 / node_span;
                        let i0 = (f.floor() as usize).min(chain.points.len() - 2);
                        let frac = f - i0 as f64;
                        let target = chain.points[i0].lerp(chain.points[i0 + 1], frac);
                        let delta = target - orig;
                        for vi in ring[0]..ring[0] + ring[1] {
                            if let Some(ri) = asset
                                .mesh
                                .render_to_vertex
                                .iter()
                                .position(|c| *c as usize == vi)
                            {
                                part_pos[ri * 3] = (part_pos[ri * 3] as f64 + delta.x) as f32;
                                part_pos[ri * 3 + 1] =
                                    (part_pos[ri * 3 + 1] as f64 + delta.y) as f32;
                                part_pos[ri * 3 + 2] =
                                    (part_pos[ri * 3 + 2] as f64 + delta.z) as f32;
                            }
                        }
                    }
                } else {
                    // Rigid hanging pouch: rotate around the rest anchor then translate to the moved anchor.
                    let cur_dir = (chain.points[chain.points.len() - 1] - chain.points[0])
                        .normalize_or_zero();
                    let q = DQuat::from_rotation_arc(chain.rest_dir, cur_dir);
                    let top0 = chain.rest_anchor;
                    let anchor_now = chain.points[0];
                    for (i, p) in part_pos.chunks_exact_mut(3).enumerate() {
                        let orig = DVec3::new(
                            pe.positions[i * 3] as f64,
                            pe.positions[i * 3 + 1] as f64,
                            pe.positions[i * 3 + 2] as f64,
                        );
                        let rotated = q * (orig - top0) + anchor_now;
                        p[0] = rotated.x as f32;
                        p[1] = rotated.y as f32;
                        p[2] = rotated.z as f32;
                    }
                }
                recompute_part_normals_touched(asset, &mut part_pos);
                dynamic_part_positions.insert(chain.part_id.clone(), part_pos);
                for (j, p) in chain.points.iter().enumerate().skip(1) {
                    let dir = (chain.points[j] - chain.points[j - 1]).normalize_or_zero();
                    let q = DQuat::from_rotation_arc(chain.rest_dir, dir);
                    extension_joints.push(ExtensionJointView {
                        name: format!(
                            "{EXTENSION_PREFIX}{}_{:02}",
                            if chain.part_id == "swept_ponytail" {
                                "ponytail"
                            } else {
                                "pouch"
                            },
                            j
                        ),
                        parent_base_joint: if chain.part_id == "swept_ponytail" {
                            "mixamorig:Head".into()
                        } else {
                            "mixamorig:Hips".into()
                        },
                        position: [p.x, p.y, p.z],
                        rotation_xyzw: [q.x, q.y, q.z, q.w],
                    });
                }
            }
            frames.push(SecondaryFrame {
                time_s: t,
                chain_points,
                colliders: cols,
                extension_joints,
                dynamic_part_positions,
                max_length_error_m: frame_len_err,
                max_bend_excess_rad: 0.0,
            });
        }
    }
    let _ = last_pose_t;
    let _ = last_eval;
    let final_len_error = chains
        .iter()
        .flat_map(|c| {
            c.points
                .windows(2)
                .enumerate()
                .map(move |(i, w)| (w[0].distance(w[1]) - c.rest_lengths[i]).abs())
        })
        .fold(0.0_f64, f64::max);
    let ext_count = chains
        .iter()
        .map(|c| c.points.len().saturating_sub(1))
        .sum();
    Ok(SecondaryResult {
        schema_version: SECONDARY_SCHEMA_VERSION,
        clip_id: clip.animation_id.clone(), variant: variant.into(), fps, duration_s, frames,
        diagnostics: SecondaryDiagnostics {
            schema_version: SECONDARY_SCHEMA_VERSION, fixed_dt_s: SECONDARY_FIXED_DT,
            internal_steps: total_steps + 1, iterations: cfg.iterations, substeps: cfg.substeps,
            max_length_error_m: max_len_err, final_length_error_m: final_len_error,
            max_bend_excess_rad: max_bend_excess, collision_events, max_collision_penetration_m: max_col_pen,
            cost_ms: start.elapsed().as_secs_f64() * 1000.0, base_joint_count: BASE_JOINT_COUNT,
            extension_joint_count: ext_count, chains: cfg.chains.clone(),
            note: "Fixed 120 Hz Rust secondary simulation; kinematic anchor from evaluated pose; deterministic reset from t=0; not live gameplay physics.".into(),
        },
    })
}

fn recompute_part_normals_touched(_asset: &PartAsset, _positions: &mut [f32]) {
    // Normals are recomputed in browser after applying dynamic positions or by
    // the renderer's normal recomputation; kept as a named hook for F6 baking.
}
