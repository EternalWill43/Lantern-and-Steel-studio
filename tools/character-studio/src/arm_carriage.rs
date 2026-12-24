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

/// Turn in radians, whether even the widest still touches, and in which pose.
type Need = (f64, bool, usize);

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
    /// Nothing within `limit` gives none.
    fn distance(&self, posed: &SignedSurface<'_>, at: DVec3, limit: f64) -> Option<f64> {
        let hit = posed.query_within(at.to_array(), limit)?;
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
            topology: SurfaceTopology::resting(faces, verts),
            skin,
        })
    })
    .collect()
}

/// Skin vertices that turn with an arm as one solid.
fn skin_points(body: &BodySurfaceContext, moves: impl Fn(&[(u16, f32)]) -> bool) -> Points {
    let mut used = vec![false; body.positions_mm.len()];
    for &v in body.skin_faces.iter().flatten() {
        used[v as usize] = true;
    }
    let ids = (0..used.len()).filter(|&v| used[v] && moves(&body.weights[v]));
    let ids: Vec<_> = ids.collect();
    Points {
        at: ids
            .iter()
            .map(|&v| DVec3::from_array(body.positions_mm[v]))
            .collect(),
        weights: ids.iter().map(|&v| body.weights[v].clone()).collect(),
        skin: true,
    }
}

/// Lattice points of the gear faces that turn with an arm.
fn gear_points(gear: &[Worn<'_>], moves: impl Fn(&[(u16, f32)]) -> bool) -> Points {
    let lattice = face_lattice(3);
    let mut out = Points {
        at: vec![],
        weights: vec![],
        skin: false,
    };
    for w in gear {
        for f in &w.faces {
            if !f.iter().all(|&v| moves(&w.weights[v as usize])) {
                continue;
            }
            for b in &lattice {
                let nearest = (0..3).fold(0, |k, i| if b[i] > b[k] { i } else { k });
                out.at.push((0..3).fold(DVec3::ZERO, |p, k| {
                    p + DVec3::from_array(w.verts[f[k] as usize]) * b[k]
                }));
                out.weights.push(w.weights[f[nearest] as usize].clone());
            }
        }
    }
    out
}

struct Gaps {
    skin: f64,
    gear: f64,
    widest: f64,
}

/// Least turn, in radians, for every arm in every pose, and whether even the
/// widest turn still touches.
///
/// With an `envelope`, a base angle per arm and a share per pose, only the
/// least `x` that covers every pose with `base + share * x` is wanted. A pose
/// that needs no more than the largest `x` found so far may report less than
/// its need, and is dismissed much sooner.
fn least_turns(
    arms: &[Turning],
    obstacles: &[Obstacle<'_>],
    gaps: &Gaps,
    fitted: &FittedRig,
    poses: &[MotionSample],
    envelope: Option<(&[f64], &[f64])>,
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
            .enumerate()
            .map(|(a, (arm, least))| {
                let share = envelope.map(|(base, shares)| (base[a], shares[i]));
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
                            let floor = share.map_or(need.0, |(base, share)| {
                                base + share * f64::from_bits(least.load(Ordering::Relaxed))
                            });
                            let floor = floor.max(need.0);
                            if angle <= floor {
                                break;
                            }
                            let q = pivot + DQuat::from_axis_angle(axis, angle) * at;
                            // With this much to spare the point is done, so
                            // nothing farther away matters. Only the first
                            // look may start inside skin and has to see all.
                            let enough = (angle - floor) * radius;
                            let mut spare = f64::INFINITY;
                            for (o, s) in &surfaces {
                                let gap = if o.skin && set.skin {
                                    gaps.skin
                                } else {
                                    gaps.gear
                                };
                                let limit = if o.skin && angle == gaps.widest {
                                    f64::INFINITY
                                } else {
                                    spare.clamp(0.0, enough) + gap
                                };
                                if let Some(d) = o.distance(s, q, limit) {
                                    spare = spare.min(d - gap);
                                }
                            }
                            if spare >= enough {
                                break;
                            }
                            // Turning on by less than this cannot touch.
                            let turn = spare / radius;
                            if turn < FINE {
                                need = (angle, angle == gaps.widest && turn < 0.0);
                                if let Some((base, share)) = share {
                                    let x = ((angle - base) / share).max(0.0);
                                    // Non-negative floats order like their bits.
                                    least.fetch_max(x.to_bits(), Ordering::Relaxed);
                                }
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

/// Arms with their new angles, and one report per arm naming the deciding pose.
#[derive(Clone)]
pub struct Sized {
    pub arms: Vec<CarriageArm>,
    pub report: Vec<Value>,
}

/// Smallest turn per arm. The `poses` decide the steady angle, the `looks`
/// what is added there. The second result also carries what is held: it turns
/// the arms at least as far, but adds no more for a look than empty hands do,
/// for a sword would ask for far more than looks natural while glancing round.
pub fn measure(
    arms: &[CarriageArm],
    max_deg: f64,
    [skin, gear]: [f64; 2],
    dress: &Dress<'_>,
    sizing: &Sizing<'_>,
) -> Result<[Sized; 2]> {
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
    let (mut empty, mut full) = (vec![], vec![]);
    for (&(joint, axis), tree) in joints.iter().zip(&trees) {
        let fore = fitted
            .joints
            .iter()
            .position(|j| j.parent_index == Some(joint) && j.name.ends_with("ForeArm"))
            .context("arm has no forearm")?;
        let fore = below(fitted, fore);
        let moves = |w: &[(u16, f32)]| share(w, tree) > 0.999 && share(w, &fore) >= 0.5;
        let turning = |points| Turning {
            joint,
            axis,
            points,
        };
        empty.push(turning(vec![
            skin_points(body, moves),
            gear_points(worn, moves),
        ]));
        full.push(turning(vec![gear_points(held, moves)]));
    }
    let gaps = Gaps {
        skin,
        gear,
        widest: max_deg.to_radians(),
    };
    // Round up so a stored number never gives clearance away.
    let up = |deg: f64, max: f64| ((deg * 100.0).ceil() / 100.0).min(max);
    let steady = |turning: &[Turning], from: &[Need]| -> Vec<Need> {
        let base: Vec<_> = from.iter().map(|n| n.0).collect();
        let ones = vec![1.0; sizing.poses.len()];
        let envelope = Some((&base[..], &ones[..]));
        let found = least_turns(turning, &still, &gaps, fitted, sizing.poses, envelope);
        let mut worst = from.to_vec();
        for (i, needs) in found.iter().enumerate() {
            for (w, n) in worst.iter_mut().zip(needs) {
                if n.0 > w.0 {
                    *w = (n.0, n.1, i);
                }
            }
        }
        worst
    };
    let bare = steady(&empty, &vec![(0.0, false, 0); empty.len()]);
    let loaded = if held.is_empty() {
        bare.clone()
    } else {
        steady(&full, &bare)
    };

    let base: Vec<_> = bare
        .iter()
        .map(|n| up(n.0.to_degrees(), max_deg).to_radians())
        .collect();
    let shares: Vec<_> = sizing.look_amounts.iter().map(|a| a.max(0.05)).collect();
    let added = Some((&base[..], &shares[..]));
    let looked = least_turns(&empty, &still, &gaps, fitted, sizing.looks, added);
    let looks: Vec<(f64, bool)> = (0..empty.len())
        .map(|a| {
            // Every look has to be covered by its own share of the addition.
            let more = looked
                .iter()
                .zip(&shares)
                .map(|(n, s)| (n[a].0 - base[a]) / s);
            let more = more.fold(0f64, f64::max).to_degrees();
            let deg = base[a].to_degrees();
            (up(more, max_deg - deg), looked.iter().any(|n| n[a].1))
        })
        .collect();
    Ok([bare, loaded].map(|steady| {
        let mut out = Sized {
            arms: arms.to_vec(),
            report: vec![],
        };
        for (a, &(turn, blocked, pose)) in steady.iter().enumerate() {
            let deg = up(turn.to_degrees(), max_deg);
            let more = looks[a].0.min(max_deg - deg);
            (out.arms[a].out_deg, out.arms[a].look_out_deg) = (deg, more);
            out.report.push(json!({
                "joint": fitted.joints[joints[a].0].name,
                "out_deg": deg,
                "look_out_deg": more,
                "decided_by": sizing.poses.get(pose).filter(|_| turn > 0.0)
                    .map(|g| json!({"clip": g.clip, "time_s": g.time_s})),
                // Even the widest carriage touches: the body leaves no room.
                "blocked": blocked || looks[a].1,
            }));
        }
        out
    }))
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
        points: vec![
            skin_points(body, |w| share(w, &arm) > 0.999),
            gear_points(worn, |w| share(w, &arm) > 0.999),
        ],
    };
    let found = least_turns(
        &[turning],
        &obstacles(body, worn, |w| share(w, &target) > 0.5),
        &gaps,
        fitted,
        clip,
        None,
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
