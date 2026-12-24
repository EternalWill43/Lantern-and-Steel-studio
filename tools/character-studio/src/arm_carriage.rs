//! Measures how far an arm has to turn to stay clear of the body.
//!
//! The normal gaits swing the hands past the hips. On a wider body, or over
//! armor, the same swing passes through the thigh. The layer model answers with
//! a constant outward turn per arm (see `pose_compose::layers::CarriageArm`);
//! [`measure`] finds the smallest turn that keeps hand and forearm clear of the
//! trunk and legs in every sample of every normal gait. [`clear_clip`] does the
//! same for one clip and one obstacle, easing the turn in and out around the
//! samples that need it. Source clips are only read. All of this runs once per
//! character and outfit, never per frame.
use crate::action_library::{action_library, carriage_joints};
use crate::motion_fit::{MotionSample, parallel, workers};
use crate::rig::FittedRig;
use anyhow::{Context, Result};
use glam::{DQuat, DVec3};
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::clearance::{SignedSurface, SurfaceTopology, face_lattice};
use las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS;
use pose_compose::layers::CarriageArm;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

/// A skinned surface in the assetgen millimetre bind frame.
pub struct Worn<'a> {
    pub verts: Vec<[f64; 3]>,
    pub faces: Vec<[u32; 3]>,
    pub weights: &'a [Vec<(u16, f32)>],
}

/// Stop closing in once a point can turn no further than this, in radians.
const FINE: f64 = 0.0005;

type Weights = Vec<(u16, f32)>;

struct Points {
    at: Vec<DVec3>,
    weights: Vec<Weights>,
    skin: bool,
}

struct Obstacle<'a> {
    verts: &'a [[f64; 3]],
    weights: &'a [Weights],
    topology: SurfaceTopology,
    skin: bool,
    /// Vertices along the edge where the patch was cut from the rest.
    rim: Vec<bool>,
}

impl Obstacle<'_> {
    /// Distance to a posed copy, negative inside the body. Worn pieces are open
    /// sheets without an inside, and past the rim a skin patch has none either.
    fn distance(&self, posed: &SignedSurface<'_>, at: DVec3) -> Option<f64> {
        let hit = posed.query(at.to_array())?;
        let f = self.topology.faces()[hit.face];
        let on_rim = (0..3).all(|k| hit.barycentric[k] <= 1e-9 || self.rim[f[k] as usize]);
        Some(if self.skin && !on_rim {
            hit.distance
        } else {
            hit.distance.abs()
        })
    }
}

fn rim(faces: &[[u32; 3]], verts: usize) -> Vec<bool> {
    let mut open = BTreeSet::new();
    for f in faces {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            if !open.remove(&(b, a)) {
                open.insert((a, b));
            }
        }
    }
    let mut out = vec![false; verts];
    for (a, b) in open {
        out[a as usize] = true;
        out[b as usize] = true;
    }
    out
}

struct Turning {
    joint: usize,
    /// Turning axis in the joint's own bind frame.
    axis: DVec3,
    points: Vec<Points>,
}

/// Skinning palette entries moved by `top`, equipment pivots included.
pub(crate) fn below(fitted: &FittedRig, top: usize) -> Vec<bool> {
    let mut out = vec![false; fitted.joints.len()];
    for (j, joint) in fitted.joints.iter().enumerate() {
        out[j] = j == top || joint.parent_index.is_some_and(|p| out[p]);
    }
    for pivot in &EQUIPMENT_PIVOTS {
        let driver = fitted.joints.iter().position(|j| j.name == pivot.driver);
        out.push(driver.is_some_and(|d| out[d]));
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

/// Skin first, then every worn piece, cut down to faces whose corners all pass.
fn obstacles<'a>(
    body: &'a BodySurfaceContext,
    worn: &'a [Worn<'a>],
    keep: impl Fn(&[(u16, f32)]) -> bool,
) -> Vec<Obstacle<'a>> {
    std::iter::once((
        &body.positions_mm,
        &body.skin_faces,
        &body.weights[..],
        true,
    ))
    .chain(worn.iter().map(|w| (&w.verts, &w.faces, w.weights, false)))
    .filter_map(|(verts, faces, weights, skin)| {
        let faces: Vec<_> = faces
            .iter()
            .filter(|f| f.iter().all(|&v| keep(&weights[v as usize])))
            .copied()
            .collect();
        (!faces.is_empty()).then(|| Obstacle {
            rim: rim(&faces, verts.len()),
            verts,
            weights,
            topology: SurfaceTopology::new(faces),
            skin,
        })
    })
    .collect()
}

/// Skin vertices and gear lattice points that turn with an arm as one solid.
fn movers<'a>(
    body: &BodySurfaceContext,
    gear: impl Iterator<Item = &'a Worn<'a>>,
    moves: impl Fn(&[(u16, f32)]) -> bool,
) -> Vec<Points> {
    let mut used = vec![false; body.positions_mm.len()];
    for &v in body.skin_faces.iter().flatten() {
        used[v as usize] = true;
    }
    let empty = |skin| Points {
        at: vec![],
        weights: vec![],
        skin,
    };
    let mut skin = empty(true);
    for (v, w) in body.weights.iter().enumerate() {
        if used[v] && moves(w) {
            skin.at.push(DVec3::from_array(body.positions_mm[v]));
            skin.weights.push(w.clone());
        }
    }
    let lattice = face_lattice(3);
    let mut worn = empty(false);
    for w in gear {
        for f in &w.faces {
            if !f.iter().all(|&v| moves(&w.weights[v as usize])) {
                continue;
            }
            for b in &lattice {
                let nearest = (0..3).fold(0, |k, i| if b[i] > b[k] { i } else { k });
                worn.at.push((0..3).fold(DVec3::ZERO, |p, k| {
                    p + DVec3::from_array(w.verts[f[k] as usize]) * b[k]
                }));
                worn.weights.push(w.weights[f[nearest] as usize].clone());
            }
        }
    }
    vec![skin, worn]
}

struct Gaps {
    skin: f64,
    gear: f64,
    widest: f64,
}

/// Least turn, in radians, for every arm in every pose, and whether even the
/// widest turn still touches. With `envelope`, a pose needing less than another
/// may report zero: only the largest is wanted.
fn least_turns(
    arms: &[Turning],
    obstacles: &[Obstacle<'_>],
    gaps: &Gaps,
    fitted: &FittedRig,
    poses: &[MotionSample],
    envelope: bool,
) -> Vec<Vec<(f64, bool)>> {
    // Shared so that a pose already covered by another is dismissed quickly.
    // Only ever pruned against, so the largest does not depend on timing.
    let least: Vec<AtomicU64> = arms.iter().map(|_| AtomicU64::new(0)).collect();
    parallel(workers().min(poses.len()), poses.len(), |i| {
        let pose = &poses[i];
        let surfaces: Vec<_> = obstacles
            .iter()
            .map(|o| {
                let posed = pose.pose(o.verts, o.weights);
                (o, SignedSurface::new(&o.topology, &posed))
            })
            .collect();
        arms.iter()
            .zip(&least)
            .map(|(arm, least)| {
                let joint = &fitted.joints[arm.joint];
                let parent = joint.parent_index.expect("arms have a parent");
                let mm = |v: DVec3| DVec3::new(-v.x, v.z, v.y);
                let pivot = pose.matrices[arm.joint]
                    .transform_point3(mm(joint.bind_world.w_axis.truncate()) * 1000.0);
                let bind = joint.bind_world.to_scale_rotation_translation().1;
                let axis = pose.matrices[parent]
                    .transform_vector3(mm(bind * arm.axis))
                    .normalize();
                let mut need = (0f64, false);
                for set in &arm.points {
                    for (p, w) in set.at.iter().zip(&set.weights) {
                        let at = pose.blend(w).transform_point3(*p) - pivot;
                        let radius = at.reject_from_normalized(axis).length().max(1.0);
                        let mut angle = gaps.widest;
                        loop {
                            let floor = if envelope {
                                f64::from_bits(least.load(Ordering::Relaxed))
                            } else {
                                need.0
                            };
                            if angle <= floor {
                                break;
                            }
                            let q = pivot + DQuat::from_axis_angle(axis, angle) * at;
                            let spare = surfaces
                                .iter()
                                .filter_map(|(o, s)| {
                                    let gap = if o.skin && set.skin {
                                        gaps.skin
                                    } else {
                                        gaps.gear
                                    };
                                    o.distance(s, q).map(|d| d - gap)
                                })
                                .fold(f64::INFINITY, f64::min);
                            // Turning on by less than this cannot touch.
                            let turn = spare / radius;
                            if turn < FINE {
                                need = (angle, angle == gaps.widest && turn < 0.0);
                                // Non-negative floats order like their bits.
                                least.fetch_max(angle.to_bits(), Ordering::Relaxed);
                                break;
                            }
                            angle -= turn;
                        }
                    }
                }
                need
            })
            .collect()
    })
}

/// One set of poses to size arms on: the uncorrected samples, and the same
/// stances at look limits, each with its look amount.
pub struct Sizing<'a> {
    pub poses: &'a [MotionSample],
    pub looks: &'a [MotionSample],
    pub look_amounts: &'a [f64],
}

/// Everything that decides how wide an arm is held.
pub struct Dress<'a> {
    pub fitted: &'a FittedRig,
    pub body: &'a BodySurfaceContext,
    pub worn: &'a [Worn<'a>],
    /// Moves with the arms like a vambrace does but never stands in their way.
    pub held: &'a [Worn<'a>],
}

/// Smallest turn per arm. The `poses` decide the steady angle, the `looks`
/// what is added there. Returns `arms` with new angles, plus a report naming
/// the deciding poses.
pub fn measure(
    arms: &[CarriageArm],
    max_deg: f64,
    [skin, gear]: [f64; 2],
    dress: &Dress<'_>,
    sizing: &Sizing<'_>,
) -> Result<(Vec<CarriageArm>, Vec<Value>)> {
    let &Dress {
        fitted,
        body,
        worn,
        held,
    } = dress;
    let lib = action_library()?;
    let joints = carriage_joints(&lib.skeleton, arms);
    // What the arms must miss is everything neither arm moves.
    let trees: Vec<_> = joints.iter().map(|a| below(fitted, a.0)).collect();
    let still = obstacles(body, worn, |w| trees.iter().all(|t| share(w, t) < 1e-3));
    let turning = joints
        .iter()
        .zip(&trees)
        .map(|(&(joint, axis), tree)| {
            let fore = fitted
                .joints
                .iter()
                .position(|j| j.parent_index == Some(joint) && j.name.ends_with("ForeArm"))
                .context("arm has no forearm")?;
            let fore = below(fitted, fore);
            let moves = |w: &[(u16, f32)]| share(w, tree) > 0.999 && share(w, &fore) >= 0.5;
            Ok(Turning {
                joint,
                axis,
                points: movers(body, worn.iter().chain(held), moves),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let gaps = Gaps {
        skin,
        gear,
        widest: max_deg.to_radians(),
    };
    let found = least_turns(&turning, &still, &gaps, fitted, sizing.poses, true);
    let looked = least_turns(&turning, &still, &gaps, fitted, sizing.looks, false);
    let mut out = arms.to_vec();
    let mut report = Vec::new();
    for (a, arm) in turning.iter().enumerate() {
        let mut worst = (0f64, false, 0);
        for (i, need) in found.iter().enumerate() {
            if need[a].0 > worst.0 {
                worst = (need[a].0, need[a].1, i);
            }
        }
        // Round up so the stored number never gives clearance away.
        let deg = ((worst.0.to_degrees() * 100.0).ceil() / 100.0).min(max_deg);
        // Every look has to be covered by its own share of the addition.
        let more = looked
            .iter()
            .zip(sizing.look_amounts)
            .map(|(need, amount)| ((need[a].0.to_degrees() - deg) / amount.max(0.05)).max(0.0))
            .fold(0f64, f64::max);
        let more = ((more * 100.0).ceil() / 100.0).min(max_deg - deg);
        out[a].out_deg = deg;
        out[a].look_out_deg = more;
        report.push(json!({
            "joint": fitted.joints[arm.joint].name,
            "out_deg": deg,
            "look_out_deg": more,
            "decided_by": sizing.poses.get(worst.2).filter(|_| worst.0 > 0.0)
                .map(|g| json!({"clip": g.clip, "time_s": g.time_s})),
            // Even the widest carriage touches: the body leaves no room.
            "blocked": worst.1 || looked.iter().any(|n| n[a].1),
        }));
    }
    Ok((out, report))
}

/// Turn one arm of one clip away from part of the body, only while it is near.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clearance {
    pub clip: String,
    /// The stored clip Animation Studio plays for it.
    pub timeline_clip: String,
    /// The arm that turns, and its actor-space axis at bind.
    pub joint: String,
    pub axis: [f64; 3],
    /// Topmost joint of what it must miss; everything riding on it counts.
    pub against: String,
    pub skin_clearance_mm: f64,
    pub gear_clearance_mm: f64,
    /// Skin gap in the poses garments are fitted to.
    pub fit_clearance_mm: f64,
    pub max_deg: f64,
    /// Time taken to turn out and back, either side of the need.
    pub ease_s: f64,
}

/// Turn in degrees for every sample of a clip.
pub fn clear_clip(
    spec: &Clearance,
    skin_gap_mm: f64,
    axis: DVec3,
    fitted: &FittedRig,
    body: &BodySurfaceContext,
    worn: &[Worn<'_>],
    clip: &[MotionSample],
) -> Result<(Vec<f64>, Value)> {
    let find = |name: &str| {
        let at = fitted.joints.iter().position(|j| j.name == name);
        at.with_context(|| format!("clearance uses unknown joint '{name}'"))
    };
    let (joint, top) = (find(&spec.joint)?, find(&spec.against)?);
    let (arm, target) = (below(fitted, joint), below(fitted, top));
    let gaps = Gaps {
        skin: skin_gap_mm,
        gear: spec.gear_clearance_mm,
        widest: spec.max_deg.to_radians(),
    };
    let turning = Turning {
        joint,
        axis,
        points: movers(body, worn.iter(), |w| share(w, &arm) > 0.999),
    };
    let found = least_turns(
        &[turning],
        &obstacles(body, worn, |w| share(w, &target) > 0.5),
        &gaps,
        fitted,
        clip,
        false,
    );
    let need: Vec<f64> = found.iter().map(|n| n[0].0.to_degrees()).collect();
    let times: Vec<f64> = clip.iter().map(|s| s.time_s).collect();
    let turn = ease(&need, &times, spec.ease_s);
    let peak = (0..need.len()).fold(0, |a, b| if need[b] > need[a] { b } else { a });
    let report = json!({"clip": spec.clip, "joint": spec.joint, "against": spec.against,
        "peak_deg": turn.iter().copied().fold(0., f64::max), "needed_deg": need[peak],
        "at_s": times[peak], "blocked": found.iter().any(|n| n[0].1)});
    Ok((turn, report))
}

/// A smooth curve that never drops below `need`: a cosine bump around every
/// sample, then a short blur over a curve widened by as much.
fn ease(need: &[f64], times: &[f64], ease_s: f64) -> Vec<f64> {
    let n = need.len();
    let bumps: Vec<f64> = times
        .iter()
        .map(|t| {
            need.iter().zip(times).fold(0f64, |m, (v, s)| {
                let x = ((t - s).abs() / ease_s).min(1.0);
                m.max(v * 0.5 * (1.0 + (std::f64::consts::PI * x).cos()))
            })
        })
        .collect();
    let around = |i: usize| i.saturating_sub(2)..(i + 3).min(n);
    let wide: Vec<f64> = (0..n)
        .map(|i| bumps[around(i)].iter().copied().fold(0., f64::max))
        .collect();
    let blur = [1., 4., 6., 4., 1.];
    (0..n)
        .map(|i| {
            let (sum, weight) = around(i).fold((0., 0.), |a, j| {
                let w = blur[j + 2 - i];
                (a.0 + wide[j] * w, a.1 + w)
            });
            sum / weight
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::ease;

    #[test]
    fn easing_covers_the_need_without_steps() {
        let times: Vec<f64> = (0..31).map(|i| f64::from(i) / 30.0).collect();
        let mut need = vec![0.0; 31];
        (need[14], need[15], need[17]) = (12.0, 20.0, 9.0);
        let turn = ease(&need, &times, 0.3);
        assert!(turn.iter().zip(&need).all(|(t, n)| t >= n));
        assert_eq!((turn[0], turn[30]), (0.0, 0.0));
        assert!(turn.windows(2).all(|w| (w[1] - w[0]).abs() < 4.0));
    }
}
