//! Measures how far a character has to carry their arms.
//!
//! The normal gaits swing the hands past the hips. On a wider body, or over
//! armor, the same swing passes through the thigh. The layer model answers with
//! a constant outward turn per arm (see `pose_compose::layers::CarriageArm`);
//! this module finds the smallest turn that keeps hand and forearm clear of the
//! trunk and legs in every sample of every normal gait. Source clips are only
//! read. It runs once per character and outfit, never per frame.
use crate::action_library::{action_library, carriage_joints};
use crate::motion_fit::{MotionSample, parallel, workers};
use crate::rig::FittedRig;
use anyhow::{Context, Result};
use glam::{DQuat, DVec3};
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::clearance::{SignedSurface, SurfaceTopology, face_lattice};
use pose_compose::layers::CarriageConfig;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

/// A skinned surface in the assetgen millimetre bind frame.
pub struct Worn<'a> {
    pub verts: Vec<[f64; 3]>,
    pub faces: Vec<[u32; 3]>,
    pub weights: &'a [Vec<(u16, f32)>],
}

/// Stop closing in once a point can turn no further than this, in radians.
const FINE: f64 = 0.0005;

struct Points {
    at: Vec<DVec3>,
    weights: Vec<Vec<(u16, f32)>>,
    skin: bool,
}

struct Obstacles<'a> {
    verts: &'a [[f64; 3]],
    weights: &'a [Vec<(u16, f32)>],
    topology: SurfaceTopology,
    skin: bool,
}

fn below(fitted: &FittedRig, top: usize) -> Vec<bool> {
    let mut out = vec![false; fitted.joints.len()];
    for (j, joint) in fitted.joints.iter().enumerate() {
        out[j] = j == top || joint.parent_index.is_some_and(|p| out[p]);
    }
    out
}

fn share(weights: &[(u16, f32)], of: &[bool]) -> f64 {
    weights
        .iter()
        .filter(|(j, _)| of[*j as usize])
        .map(|(_, w)| f64::from(*w))
        .sum()
}

/// Smallest outward turn per arm. `held` moves with the arms like a vambrace
/// does but never stands in their way. `gaits` are the uncorrected samples; the
/// result is `config` with new angles, plus a report naming the deciding pose.
pub fn measure(
    config: &CarriageConfig,
    skin_gap_mm: f64,
    fitted: &FittedRig,
    body: &BodySurfaceContext,
    worn: &[Worn<'_>],
    held: &[Worn<'_>],
    gaits: &[MotionSample],
) -> Result<(CarriageConfig, Value)> {
    let lib = action_library()?;
    let mut out = config.clone();
    let mut report = Vec::new();
    let arms: Vec<_> = carriage_joints(&lib.skeleton, config);
    let trees: Vec<_> = arms.iter().map(|a| below(fitted, a.0)).collect();
    // What the arms must miss is everything neither arm moves.
    let still = |w: &[(u16, f32)]| trees.iter().all(|t| share(w, t) < 1e-3);
    let mut obstacles = Vec::new();
    for (verts, faces, weights, skin) in
        std::iter::once((&body.positions_mm, &body.skin_faces, &body.weights[..], true))
            .chain(worn.iter().map(|w| (&w.verts, &w.faces, w.weights, false)))
    {
        let faces: Vec<_> = faces
            .iter()
            .filter(|f| f.iter().all(|&v| still(&weights[v as usize])))
            .copied()
            .collect();
        if !faces.is_empty() {
            obstacles.push(Obstacles {
                verts,
                weights,
                topology: SurfaceTopology::new(faces),
                skin,
            });
        }
    }
    let mut movers = Vec::new();
    for ((arm, _), tree) in arms.iter().zip(&trees) {
        let fore = (0..fitted.joints.len())
            .find(|&j| {
                fitted.joints[j].parent_index == Some(*arm)
                    && fitted.joints[j].name.ends_with("ForeArm")
            })
            .context("arm has no forearm")?;
        let fore = below(fitted, fore);
        // Only points that turn with the arm as one solid.
        let moves = |w: &[(u16, f32)]| share(w, tree) > 0.999 && share(w, &fore) >= 0.5;
        let mut used = vec![false; body.positions_mm.len()];
        for &v in body.skin_faces.iter().flatten() {
            used[v as usize] = true;
        }
        let mut sets = vec![Points {
            at: vec![],
            weights: vec![],
            skin: true,
        }];
        for (v, w) in body.weights.iter().enumerate() {
            if used[v] && moves(w) {
                sets[0].at.push(DVec3::from_array(body.positions_mm[v]));
                sets[0].weights.push(w.clone());
            }
        }
        let lattice = face_lattice(3);
        let mut gear = Points {
            at: vec![],
            weights: vec![],
            skin: false,
        };
        for w in worn.iter().chain(held) {
            for f in &w.faces {
                if !f.iter().all(|&v| moves(&w.weights[v as usize])) {
                    continue;
                }
                for b in &lattice {
                    let k = (0..3).max_by(|&i, &j| b[i].total_cmp(&b[j])).unwrap();
                    gear.at.push((0..3).fold(DVec3::ZERO, |p, k| {
                        p + DVec3::from_array(w.verts[f[k] as usize]) * b[k]
                    }));
                    gear.weights.push(w.weights[f[k] as usize].clone());
                }
            }
        }
        sets.push(gear);
        movers.push(sets);
    }

    let widest = config.max_out_deg.to_radians();
    // Shared so that a pose already covered by another is dismissed quickly.
    // Only ever pruned against, so the result does not depend on timing.
    let least: Vec<AtomicU64> = arms
        .iter()
        .map(|_| AtomicU64::new(0f64.to_bits()))
        .collect();
    let found = parallel(workers().min(gaits.len()), gaits.len(), |i| {
        let pose = &gaits[i];
        let surfaces: Vec<_> = obstacles
            .iter()
            .map(|o| {
                let posed = pose.pose(o.verts, o.weights);
                (SignedSurface::new(&o.topology, &posed), o.skin)
            })
            .collect();
        let mut need = vec![(0f64, false); arms.len()];
        for (a, (arm, axis)) in arms.iter().enumerate() {
            let joint = &fitted.joints[*arm];
            let parent = joint.parent_index.expect("arms have a parent");
            let c = joint.bind_world.w_axis.truncate();
            let pivot =
                pose.matrices[*arm].transform_point3(DVec3::new(-c.x, c.z, c.y) * 1000.0);
            let bind = joint.bind_world.to_scale_rotation_translation().1;
            let axis = bind * *axis;
            let axis = pose.matrices[parent]
                .transform_vector3(DVec3::new(-axis.x, axis.z, axis.y))
                .normalize();
            for set in &movers[a] {
                for (p, w) in set.at.iter().zip(&set.weights) {
                    let arm_at = pose.blend(w).transform_point3(*p) - pivot;
                    let radius = arm_at.reject_from_normalized(axis).length().max(1.0);
                    let mut angle = widest;
                    loop {
                        let floor = f64::from_bits(least[a].load(Ordering::Relaxed));
                        if angle <= floor {
                            break;
                        }
                        let q = pivot + DQuat::from_axis_angle(axis, angle) * arm_at;
                        let spare = surfaces
                            .iter()
                            .filter_map(|(s, skin)| {
                                let gap = if *skin && set.skin {
                                    skin_gap_mm
                                } else {
                                    config.gear_clearance_mm
                                };
                                s.query(q.to_array()).map(|h| {
                                    // Behind skin is inside it. Worn pieces are
                                    // open sheets without an inside.
                                    let d = if *skin { h.distance } else { h.distance.abs() };
                                    d - gap
                                })
                            })
                            .fold(f64::INFINITY, f64::min);
                        let turn = spare / radius;
                        if turn < FINE {
                            let blocked = angle == widest && turn < 0.0;
                            if angle > need[a].0 {
                                need[a] = (angle, blocked);
                            }
                            least[a].fetch_max_f64(angle);
                            break;
                        }
                        angle -= turn;
                    }
                }
            }
        }
        need
    });
    for (a, (arm, _)) in arms.iter().enumerate() {
        let mut worst = (0f64, false, 0);
        for (i, need) in found.iter().enumerate() {
            if need[a].0 > worst.0 {
                worst = (need[a].0, need[a].1, i);
            }
        }
        // Round up so the stored number never gives clearance away.
        let deg = ((worst.0.to_degrees() * 100.0).ceil() / 100.0).min(config.max_out_deg);
        out.arms[a].out_deg = deg;
        report.push(json!({
            "joint": fitted.joints[*arm].name,
            "out_deg": deg,
            "decided_by": gaits.get(worst.2).filter(|_| worst.0 > 0.0)
                .map(|g| json!({"clip": g.clip, "time_s": g.time_s})),
            // Even the widest carriage touches: the body leaves no room.
            "blocked": worst.1,
        }));
    }
    Ok((
        out,
        json!({"arms": report, "skin_gap_mm": skin_gap_mm,
            "gear_gap_mm": config.gear_clearance_mm, "worn_pieces": worn.len(), "held_items": held.len(), "samples": gaits.len()}),
    ))
}

trait FetchMax {
    fn fetch_max_f64(&self, v: f64);
}

impl FetchMax for AtomicU64 {
    /// Non-negative floats order like their bits.
    fn fetch_max_f64(&self, v: f64) {
        self.fetch_max(v.to_bits(), Ordering::Relaxed);
    }
}
