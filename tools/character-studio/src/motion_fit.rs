//! Clip-aware fitting for flexible garments.
//!
//! A garment that clears skin at rest can still cut into it once both are
//! skinned. This module poses the evaluated skin at every stored clip
//! sample, measures how deep the cloth sits below it, and solves for the
//! smallest smooth change to the *bind* garment that clears those samples.
//! Everything runs once when a piece is fitted; the result is an ordinary
//! skinned mesh and nothing is evaluated per frame.
use crate::assets::AssetPack;
use crate::equipment_studio::{CharacterData, CompiledPiece, pattern_mesh};
use crate::fighter::FighterClip;
use crate::glb::ExtraSkinnedMesh;
use crate::motion_set::{FIT_POSES, representatives};
use crate::rig::FittedRig;
use anyhow::{Context, Result, ensure};
use glam::{DMat3, DMat4, DVec3, DVec4};
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::clearance::{SignedSurface, SurfaceTopology, face_lattice};
use las_assetgen::generator::{ComponentInfo, GeneratedMesh};
use las_assetgen::math::{dot, len, lerp, sub};
use las_assetgen::mesh::{RenderMesh, recompute_normals};
use las_assetgen::recipe::GeometrySpec;
use las_assetgen::report::count_triangle_intersections;
use las_assetgen::rigging::EquipmentRig;
use las_assetgen::tailoring::{MotionFitMode, MotionFitSpec};
use las_assetgen::validate::{ValidationReport, validate_generated};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Skinning matrices in the assetgen millimetre frame for one stored sample.
pub struct MotionSample {
    pub clip: String,
    pub time_s: f64,
    pub matrices: Vec<DMat4>,
}

/// Every stored clip sample, in clip order. Derived from the character once.
pub struct Motion {
    pub samples: Vec<MotionSample>,
}

impl Motion {
    pub fn sample(pack: &AssetPack, fitted: &FittedRig, clips: &[FighterClip]) -> Result<Self> {
        // Canonical metres (x, y, z) are assetgen millimetres (-x, z, y).
        let to_mm = DMat4::from_cols(
            DVec4::new(-1000., 0., 0., 0.),
            DVec4::new(0., 0., 1000., 0.),
            DVec4::new(0., 1000., 0., 0.),
            DVec4::W,
        );
        let from_mm = to_mm.inverse();
        let mut samples = Vec::new();
        for clip in clips {
            for (state, &time_s) in clip.states.iter().zip(&clip.sample_times) {
                let solve = pack
                    .rig
                    .solve_pose(fitted, state)
                    .map_err(|e| anyhow::anyhow!(e))?;
                samples.push(MotionSample {
                    clip: clip.id.clone(),
                    time_s,
                    matrices: crate::rigid_armor::skin_matrices(fitted, &solve)
                        .into_iter()
                        .map(|m| to_mm * m * from_mm)
                        .collect(),
                });
            }
        }
        Ok(Self { samples })
    }

    fn joints(&self) -> usize {
        self.samples.first().map_or(0, |s| s.matrices.len())
    }
}

impl MotionSample {
    pub fn blend(&self, weights: &[(u16, f32)]) -> DMat4 {
        weights.iter().fold(DMat4::ZERO, |m, &(j, w)| {
            m + self.matrices[j as usize] * w as f64
        })
    }

    pub fn pose(&self, points: &[[f64; 3]], weights: &[Vec<(u16, f32)>]) -> Vec<[f64; 3]> {
        points
            .iter()
            .zip(weights)
            .map(|(&p, w)| {
                self.blend(w)
                    .transform_point3(DVec3::from_array(p))
                    .to_array()
            })
            .collect()
    }

    pub fn skin(&self, body: &BodySurfaceContext) -> Vec<[f64; 3]> {
        self.pose(&body.positions_mm, &body.weights)
    }
}

/// Deepest point of the listed faces below another garment, in millimetres,
/// and the deepest of those that `free` accepts.
pub fn depth_between(
    under: &[[f64; 3]],
    under_faces: &[[u32; 3]],
    verts: &[[f64; 3]],
    faces: impl IntoIterator<Item = [u32; 3]>,
    free: impl Fn([u32; 3], [f64; 3]) -> bool,
) -> [f64; 2] {
    let topology = SurfaceTopology::new(under_faces.to_vec());
    let surface = SignedSurface::new(&topology, under);
    let lattice = face_lattice(6);
    let mut out = [0.; 2];
    for f in faces {
        for &b in &lattice {
            // Beside an open edge there is no inside to be deep in.
            let hit = surface.query(mix(verts, f, b)).filter(|h| !h.rim);
            let depth = hit.map_or(0., |h| -h.distance);
            out[0] = depth.max(out[0]);
            if depth > out[1] && free(f, b) {
                out[1] = depth;
            }
        }
    }
    out
}

/// Measures garment contacts against posed skin for the clip sweep.
pub struct ContactRuler<'a> {
    body: &'a BodySurfaceContext,
    topology: &'a SurfaceTopology,
    rest_skin: SignedSurface<'a>,
    /// Resting garment vertices, per mesh.
    rest: Vec<Vec<[f64; 3]>>,
}

pub struct PosedRuler<'a> {
    ruler: &'a ContactRuler<'a>,
    skin: Vec<[f64; 3]>,
    surface: SignedSurface<'a>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Contact {
    pub depth_mm: f64,
    /// Deepest point whose resting space over the skin it covers is still
    /// free: the garment sank by itself. Elsewhere the body closed that
    /// space, by folding or by bringing another limb against it.
    pub fit_mm: f64,
    /// Deepest point where the posed skin leaves room for the material itself.
    pub gear_mm: f64,
}

/// Where two triangles cross: the middle of the points their edges cut.
pub fn crossing(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [f64; 3] {
    let (a, b) = (a.map(DVec3::from_array), b.map(DVec3::from_array));
    let (mut sum, mut found) = (DVec3::ZERO, 0.);
    for (e, t) in [(a, b), (b, a)] {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        for k in 0..3 {
            let (p, q) = (e[k], e[(k + 1) % 3]);
            let (dp, dq) = ((p - t[0]).dot(n), (q - t[0]).dot(n));
            if (dp <= 0.) == (dq <= 0.) {
                continue;
            }
            let at = p + (q - p) * (dp / (dp - dq));
            if (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(at - t[i]).dot(n) >= -1e-9) {
                sum += at;
                found += 1.;
            }
        }
    }
    if found == 0. {
        // Only touching: any shared point serves.
        return ((a[0] + a[1] + a[2] + b[0] + b[1] + b[2]) / 6.).to_array();
    }
    (sum / found).to_array()
}

/// Barycentric coordinates of the point of `t`'s plane nearest `p`.
fn barycentric(t: [[f64; 3]; 3], p: [f64; 3]) -> [f64; 3] {
    let (t, p) = (t.map(DVec3::from_array), DVec3::from_array(p));
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let area = n.length_squared().max(1e-18);
    let u = (t[2] - t[1]).cross(p - t[1]).dot(n) / area;
    let v = (t[0] - t[2]).cross(p - t[2]).dot(n) / area;
    [u, v, 1. - u - v].map(|b| b.clamp(0., 1.))
}

pub fn skin_topology(body: &BodySurfaceContext) -> SurfaceTopology {
    SurfaceTopology::resting(body.skin_faces.clone(), &body.positions_mm)
}

impl<'a> ContactRuler<'a> {
    pub fn new(
        body: &'a BodySurfaceContext,
        topology: &'a SurfaceTopology,
        meshes: impl Iterator<Item = &'a ExtraSkinnedMesh>,
    ) -> Self {
        Self {
            body,
            topology,
            rest_skin: SignedSurface::new(topology, &body.positions_mm),
            rest: meshes
                .map(|m| {
                    let verts: Vec<_> = m
                        .positions_canonical_m
                        .iter()
                        .map(|p| p.map(f64::from))
                        .collect();
                    canonical_to_mm(&verts)
                })
                .collect(),
        }
    }

    pub fn pose(&'a self, sample: &MotionSample) -> PosedRuler<'a> {
        let skin = sample.skin(self.body);
        PosedRuler {
            ruler: self,
            surface: SignedSurface::new(self.topology, &skin),
            skin,
        }
    }
}

impl PosedRuler<'_> {
    /// How far a point lies below skin; zero outside it.
    pub fn depth(&self, p: [f64; 3]) -> f64 {
        self.surface.query(p).map_or(0., |h| (-h.distance).max(0.))
    }

    /// Faces with every corner below skin.
    pub fn submerged(&self, verts: &[[f64; 3]], faces: &[[u32; 3]]) -> Vec<usize> {
        let below: Vec<bool> = verts
            .iter()
            .map(|&p| self.surface.query(p).is_some_and(|h| h.distance < 0.))
            .collect();
        if !below.contains(&true) {
            return vec![];
        }
        (0..faces.len())
            .filter(|&i| faces[i].iter().all(|&v| below[v as usize]))
            .collect()
    }

    /// Whether the bare skin under this spot of a garment has `material_mm`
    /// of free space above it. Where it does not, the body touches itself, or
    /// all but, and nothing worn there can avoid a contact.
    pub fn has_space(&self, mesh: usize, f: [u32; 3], b: [f64; 3], material_mm: f64) -> bool {
        let p = mix(&self.ruler.rest[mesh], f, b);
        Anchor::new(&self.ruler.rest_skin, self.ruler.body, p)
            .is_none_or(|a| a.room(&self.surface, &self.skin, material_mm) >= material_mm)
    }

    /// The same at a posed point of face `f`.
    pub fn has_space_at(
        &self,
        mesh: usize,
        verts: &[[f64; 3]],
        f: [u32; 3],
        at: [f64; 3],
        material_mm: f64,
    ) -> bool {
        let b = barycentric(f.map(|v| verts[v as usize]), at);
        self.has_space(mesh, f, b, material_mm)
    }

    pub fn contact(
        &self,
        mesh: usize,
        verts: &[[f64; 3]],
        faces: impl IntoIterator<Item = [u32; 3]>,
        material_mm: f64,
    ) -> Contact {
        let lattice = face_lattice(6);
        let mut deep = Vec::new();
        for f in faces {
            for &b in &lattice {
                if let Some(h) = self.surface.query(mix(verts, f, b))
                    && h.distance < 0.
                {
                    deep.push((-h.distance, f, b));
                }
            }
        }
        deep.sort_by(|a, b| b.0.total_cmp(&a.0));
        // From the deepest point down, stop at the first with its space free.
        let mut out = Contact {
            depth_mm: deep.first().map_or(0., |d| d.0),
            ..Default::default()
        };
        for &(depth, f, b) in &deep {
            if self.has_space(mesh, f, b, material_mm) {
                out.gear_mm = depth;
                break;
            }
        }
        for (depth, f, b) in deep {
            let p = mix(&self.ruler.rest[mesh], f, b);
            let free = Anchor::new(&self.ruler.rest_skin, self.ruler.body, p).is_none_or(|a| {
                let gap = a.gap_mm.max(0.);
                a.room(&self.surface, &self.skin, gap) >= gap
            });
            if free {
                out.fit_mm = depth;
                break;
            }
        }
        out
    }
}

fn mix(v: &[[f64; 3]], f: [u32; 3], b: [f64; 3]) -> [f64; 3] {
    (0..3)
        .fold(DVec3::ZERO, |p, k| {
            p + DVec3::from_array(v[f[k] as usize]) * b[k]
        })
        .to_array()
}

pub fn canonical_to_mm(verts_m: &[[f64; 3]]) -> Vec<[f64; 3]> {
    verts_m
        .iter()
        .map(|p| [-p[0] * 1000., p[2] * 1000., p[1] * 1000.])
        .collect()
}

/// The skin directly under a garment point at rest.
#[derive(Clone, Copy)]
pub struct Anchor {
    face: [u32; 3],
    barycentric: [f64; 3],
    pub gap_mm: f64,
}

impl Anchor {
    pub fn new(rest: &SignedSurface<'_>, body: &BodySurfaceContext, p: [f64; 3]) -> Option<Self> {
        rest.query(p).map(|h| Self {
            face: body.skin_faces[h.face],
            barycentric: h.barycentric,
            gap_mm: h.distance,
        })
    }

    /// Free height above the posed skin, up to `limit`, before the body
    /// folds against itself or another limb covers the spot. No garment can
    /// clear a sample that has less room than cloth and clearance need.
    pub fn room(&self, posed: &SignedSurface<'_>, skin: &[[f64; 3]], limit: f64) -> f64 {
        let t = self.face.map(|i| DVec3::from_array(skin[i as usize]));
        let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        let base = (0..3).fold(DVec3::ZERO, |p, k| p + t[k] * self.barycentric[k]);
        posed.clear_height(base.to_array(), normal.to_array(), limit)
    }
}

/// One flexible garment surface to correct, in the millimetre bind frame.
pub struct Garment<'a> {
    pub verts: &'a [[f64; 3]],
    pub faces: &'a [[u32; 3]],
    pub weights: &'a [Vec<(u16, f32)>],
}

/// Skin further than this from the garment at rest is not skin it covers.
/// Covered skin pushes cloth outward. Anything else that arrives in motion,
/// such as a hand at the hip or a raised arm over a strap, may only press
/// cloth inward: growing a garment around a passing limb would trade a
/// tailored fit for a false zero.
const COVERED_MM: f64 = 80.;
/// Gap to an inner garment. Moving out along with the layer below always
/// solves these, so they outrank a contact that may have no solution.
const LAYER_MM: f64 = 1.;
const LAYER_WEIGHT: f64 = 10.;
/// Resting room kept inside hems, cuffs and waistbands, where they have it.
const OPENING_MM: f64 = 8.;
/// Sample spacing on each face while solving; the sweep measures finer.
const LATTICE: usize = 4;
/// Distances beyond this belong to the other side of a limb or opening.
const NEAR_MM: f64 = 45.;

struct Obstacle<'a> {
    topology: SurfaceTopology,
    points: &'a [[f64; 3]],
    weights: &'a [Vec<(u16, f32)>],
    /// Clearance target at rest and in motion.
    gap: [f64; 2],
    /// Per face: belongs to a limb the garment does not cover.
    foreign: Vec<bool>,
}

impl<'a> Obstacle<'a> {
    fn new(
        points: &'a [[f64; 3]],
        weights: &'a [Vec<(u16, f32)>],
        faces: &[[u32; 3]],
        gap: [f64; 2],
        foreign: Vec<bool>,
    ) -> Self {
        Self {
            foreign,
            topology: SurfaceTopology::resting(faces.to_vec(), points),
            points,
            weights,
            gap,
        }
    }
}

pub struct Solution {
    pub verts: Vec<[f64; 3]>,
    /// The same fit before passing limbs pressed it inward.
    pub unpressed: Vec<[f64; 3]>,
    pub report: Value,
}

struct PoseState {
    /// Garment vertices at the last evaluation.
    posed: Vec<DVec3>,
    /// Lower bound on the distance of each obstacle and garment face pair.
    reach: Vec<f64>,
    /// Pairs queried by the last evaluation.
    live: usize,
}

struct PoseResult {
    /// Longest bind-space request per garment vertex.
    longest: Vec<DVec3>,
    /// Requests weighted by missing clearance, and the total weight.
    mean: Vec<(DVec3, f64)>,
    /// Sum of squared missing clearance against covered skin and the inner
    /// garment, then against passing limbs at their lower weight.
    covered: f64,
    pressed: f64,
    /// Largest missing clearance against covered skin and the inner garment.
    covered_open: f64,
    /// Largest missing clearance among samples not conceded, then overall.
    open: f64,
    worst: f64,
    /// Samples still below skin, with their missing clearance.
    deep: Vec<(usize, f64)>,
}

/// A passing limb often has nowhere to leave room. Let it shape the cloth
/// only while that costs the covered skin next to nothing.
const MINOR_WEIGHT: f64 = 0.05;
/// Resists offsets that differ between neighbours, so a corner is not
/// dragged across the panel for a marginal gain.
const STRAIN_WEIGHT: f64 = 0.05;

fn keep_longer(slot: &mut DVec3, v: DVec3) {
    if v.length_squared() > slot.length_squared() {
        *slot = v;
    }
}

/// Solve bind-pose offsets that keep a garment outside `body` (and outside
/// an optional inner garment) in every selected sample.
///
/// Each violating surface sample asks for the shortest posed displacement
/// out of the skin. That push is pulled back through the sample's blended
/// skinning matrix and shared by its three corners, so the correction is
/// expressed once in bind space. The strongest request wins per vertex and
/// spreads to its neighbours to keep the panel fair.
pub fn solve(
    garment: &Garment<'_>,
    body: &BodySurfaceContext,
    motion: &Motion,
    inner: Option<&Garment<'_>>,
    spec: &MotionFitSpec,
    rest_clearance: f64,
) -> Result<Solution> {
    let rest_topology = SurfaceTopology::new(garment.faces.to_vec());
    let rest_surface = SignedSurface::new(&rest_topology, garment.verts);
    let near: Vec<bool> = body
        .positions_mm
        .iter()
        .map(|&p| {
            rest_surface
                .query_within(p, COVERED_MM)
                .is_some()
        })
        .collect();
    let mut obstacles = vec![Obstacle::new(
        &body.positions_mm,
        &body.weights,
        &body.skin_faces,
        [rest_clearance, spec.clearance_mm],
        body.skin_faces
            .iter()
            .map(|f| !f.iter().any(|&v| near[v as usize]))
            .collect(),
    )];
    if let Some(g) = inner {
        obstacles.push(Obstacle::new(
            g.verts,
            g.weights,
            g.faces,
            [LAYER_MM, LAYER_MM],
            vec![false; g.faces.len()],
        ));
    }
    ensure!(
        obstacles[0].foreign.contains(&false),
        "motion fit found no skin beneath the garment"
    );
    let selected: Vec<&MotionSample> = motion
        .samples
        .iter()
        .filter(|s| spec.clips.is_empty() || spec.clips.contains(&s.clip))
        .collect();
    ensure!(!selected.is_empty(), "motion fit matched no stored clips");
    let is_rest = |s: &MotionSample| {
        s.matrices
            .iter()
            .all(|m| m.abs_diff_eq(DMat4::IDENTITY, 1e-6))
    };
    let selected: Vec<_> = selected.into_iter().filter(|s| !is_rest(s)).collect();
    let considered = selected.len();
    let mut poses: Vec<&MotionSample> =
        representatives(&selected, garment.verts, garment.weights, FIT_POSES)
            .into_iter()
            .map(|i| selected[i])
            .collect();
    // Rest is always a constraint, whichever clips were chosen.
    let rest = MotionSample {
        clip: "rest".into(),
        time_s: 0.,
        matrices: vec![DMat4::IDENTITY; motion.joints()],
    };
    poses.insert(0, &rest);

    let lattice = face_lattice(LATTICE);
    let blends: Vec<Vec<DMat4>> = poses
        .iter()
        .map(|s| garment.weights.iter().map(|w| s.blend(w)).collect())
        .collect();
    let threads = workers().min(poses.len());
    // Posed obstacles never change while the garment moves: build them once.
    let surfaces: Vec<Vec<SignedSurface<'_>>> = parallel(threads, poses.len(), |i| {
        obstacles
            .iter()
            .map(|o| SignedSurface::new(&o.topology, &poses[i].pose(o.points, o.weights)))
            .collect()
    });
    let n = garment.verts.len();
    let base: Vec<DVec3> = garment
        .verts
        .iter()
        .map(|&p| DVec3::from_array(p))
        .collect();
    let mut neighbours = vec![BTreeSet::new(); n];
    for f in garment.faces {
        for k in 0..3 {
            neighbours[f[k] as usize].insert(f[(k + 1) % 3] as usize);
            neighbours[f[(k + 1) % 3] as usize].insert(f[k] as usize);
        }
    }
    let level = level_openings(garment);
    // The resting fit is already accepted. Never ask rest for more room than
    // it has, or a garment that clears every sample would still move.
    let sample = |verts: &[DVec3], pose: usize, f: &[u32; 3], b: &[f64; 3]| {
        (0..3).fold(DVec3::ZERO, |p, k| {
            let v = f[k] as usize;
            p + blends[pose][v].transform_point3(verts[v]) * b[k]
        })
    };
    let rest_gap: Vec<Vec<f64>> = obstacles
        .iter()
        .enumerate()
        .map(|(o, obstacle)| {
            garment
                .faces
                .iter()
                .flat_map(|f| lattice.iter().map(move |b| (f, b)))
                .map(|(f, b)| {
                    // A shirt hem takes a waistband and a boot takes a
                    // trouser leg. Keep room for them at the openings.
                    let opening = o == 0 && f.iter().any(|&v| level[v as usize]);
                    let gap = obstacle.gap[0].max(if opening { OPENING_MM } else { 0. });
                    surfaces[0][o]
                        .query(sample(&base, 0, f, b).to_array())
                        .map_or(0., |h| h.distance.clamp(0., gap))
                })
                .collect()
        })
        .collect();
    let per_face = lattice.len();
    let faces = garment.faces.len();
    let largest_gap: Vec<f64> = obstacles
        .iter()
        .zip(&rest_gap)
        .map(|(o, g)| g.iter().copied().fold(o.gap[1], f64::max))
        .collect();
    // Distance to a surface changes by at most the distance moved. Remember
    // how far each face was from every obstacle and query it again only
    // once it could have come within reach. Nearly all of the cloth is
    // skipped after the first pass.
    let states: Vec<Mutex<PoseState>> = blends
        .iter()
        .map(|_| {
            Mutex::new(PoseState {
                posed: vec![],
                reach: vec![f64::NEG_INFINITY; obstacles.len() * faces],
                live: obstacles.len() * faces,
            })
        })
        .collect();
    let evaluate = |offsets: &[DVec3], conceded: &[Vec<bool>], press: bool| -> Vec<PoseResult> {
        let verts: Vec<_> = base.iter().zip(offsets).map(|(b, u)| *b + *u).collect();
        // A later pass can touch so few faces that starting threads costs
        // more. Size the crew to the faces still in play.
        let live: usize = states.iter().map(|s| s.lock().expect("idle").live).sum();
        parallel(threads.min(live / 300 + 1), poses.len(), |pose| {
            let mut out = PoseResult {
                longest: vec![DVec3::ZERO; n],
                mean: vec![(DVec3::ZERO, 0.); n],
                covered: 0.,
                pressed: 0.,
                covered_open: 0.,
                open: 0.,
                worst: 0.,
                deep: vec![],
            };
            let posed: Vec<DVec3> = verts
                .iter()
                .zip(&blends[pose])
                .map(|(&v, m)| m.transform_point3(v))
                .collect();
            let mut state = states[pose].lock().expect("one worker per pose");
            let state = &mut *state;
            let moved: Vec<f64> = if state.posed.is_empty() {
                vec![0.; n]
            } else {
                posed
                    .iter()
                    .zip(&state.posed)
                    .map(|(a, b)| a.distance(*b))
                    .collect()
            };
            state.live = 0;
            for (o, surface) in surfaces[pose].iter().enumerate() {
                // Only rest keeps the larger room at openings.
                let widest = if pose == 0 {
                    largest_gap[o]
                } else {
                    obstacles[o].gap[1]
                };
                for (fi, f) in garment.faces.iter().enumerate() {
                    let reach = &mut state.reach[o * faces + fi];
                    *reach -= f.iter().map(|&v| moved[v as usize]).fold(0., f64::max);
                    if *reach > widest {
                        continue;
                    }
                    state.live += 1;
                    *reach = f64::INFINITY;
                    let corner = f.map(|v| posed[v as usize]);
                    let normal = (corner[1] - corner[0]).cross(corner[2] - corner[0]);
                    for (li, b) in lattice.iter().enumerate() {
                        let p = corner[0] * b[0] + corner[1] * b[1] + corner[2] * b[2];
                        // Farther than this, outside or in, changes nothing.
                        let Some(h) = surface.query_within(p.to_array(), NEAR_MM) else {
                            *reach = reach.min(NEAR_MM);
                            continue;
                        };
                        *reach = reach.min(h.distance);
                        let index = fi * per_face + li;
                        let gap = if pose == 0 {
                            rest_gap[o][index]
                        } else {
                            obstacles[o].gap[1]
                        };
                        let short = gap - h.distance;
                        if short <= 0.01 || h.distance < -NEAR_MM {
                            continue;
                        }
                        out.worst = out.worst.max(short);
                        // Layer order and the resting fit are never conceded.
                        if o == 0 && pose > 0 {
                            if conceded[pose][index] || !press && obstacles[o].foreign[h.face] {
                                continue;
                            }
                            if h.distance < 0. {
                                out.deep.push((index, short));
                            }
                        }
                        let weight = if obstacles[o].foreign[h.face] {
                            MINOR_WEIGHT
                        } else if o > 0 {
                            LAYER_WEIGHT
                        } else {
                            1.
                        };
                        out.open = out.open.max(short);
                        if weight == MINOR_WEIGHT {
                            out.pressed += weight * short * short;
                        } else {
                            out.covered += weight * short * short;
                            out.covered_open = out.covered_open.max(short);
                        }
                        // Step out until the point clears this surface
                        // everywhere: leaving a raised arm must not end
                        // inside the shoulder it folds against.
                        let mut free = p;
                        let mut hit = h;
                        let mut clear = false;
                        for _ in 0..8 {
                            let missing = gap - hit.distance;
                            if missing <= 0.1 {
                                clear = true;
                                break;
                            }
                            let out = DVec3::from_array(hit.outward);
                            if obstacles[o].foreign[hit.face] && out.dot(normal) > 0. {
                                break;
                            }
                            free += out * (missing + 0.05);
                            let Some(next) = surface.query(free.to_array()) else {
                                break;
                            };
                            hit = next;
                        }
                        let push = free - p;
                        if !clear || push.length() > spec.max_offset_mm {
                            continue;
                        }
                        let mut jacobian = DMat3::ZERO;
                        for k in 0..3 {
                            jacobian += DMat3::from_mat4(blends[pose][f[k] as usize]) * b[k];
                        }
                        if jacobian.determinant().abs() < 0.05 {
                            continue;
                        }
                        let push = jacobian.inverse() * push / b.iter().map(|x| x * x).sum::<f64>();
                        for k in 0..3 {
                            let i = f[k] as usize;
                            let r = push * b[k];
                            let w = weight * short * b[k];
                            keep_longer(&mut out.longest[i], r);
                            out.mean[i].0 += r * w;
                            out.mean[i].1 += w;
                        }
                    }
                }
            }
            state.posed = posed;
            out
        })
    };
    let energy = |results: &[PoseResult], offsets: &[DVec3]| {
        let strain: f64 = neighbours
            .iter()
            .enumerate()
            .flat_map(|(i, js)| js.iter().map(move |&j| (i, j)))
            .map(|(i, j)| offsets[i].distance_squared(offsets[j]))
            .sum();
        results.iter().map(|r| r.covered + r.pressed).sum::<f64>() + STRAIN_WEIGHT * 0.5 * strain
    };
    let covered_open = |r: &[PoseResult]| r.iter().map(|r| r.covered_open).fold(0., f64::max);
    let mut offsets = vec![DVec3::ZERO; n];
    // Concede samples where the bare body already leaves no room for cloth.
    let mut conceded = vec![vec![false; faces * per_face]; poses.len()];
    let mut results = evaluate(&offsets, &conceded, true);
    let contacts = results.iter().map(|r| r.deep.len()).sum::<usize>();
    let mut no_room = 0;
    if contacts > 0 {
        let skin = &obstacles[0];
        let rest_skin = SignedSurface::new(&skin.topology, &body.positions_mm);
        let found = parallel(threads, poses.len(), |pose| -> Vec<usize> {
            if results[pose].deep.is_empty() {
                return vec![];
            }
            let posed = poses[pose].skin(body);
            results[pose]
                .deep
                .iter()
                .map(|d| d.0)
                .filter(|&id| {
                    let f = &garment.faces[id / per_face];
                    let p = sample(&base, 0, f, &lattice[id % per_face]);
                    // Loose cloth can still be drawn in to a snug fit, so
                    // only room for less than that is a lost cause.
                    let need = rest_gap[0][id].min(spec.clearance_mm) + spec.clearance_mm;
                    Anchor::new(&rest_skin, body, p.to_array())
                        .is_some_and(|a| a.room(&surfaces[pose][0], &posed, need) < need)
                })
                .collect()
        });
        for (c, ids) in conceded.iter_mut().zip(&found) {
            no_room += ids.len();
            for &id in ids {
                c[id] = true;
            }
        }
    }
    let within_reach = conceded.clone();
    let before = results.iter().map(|r| r.worst).collect::<Vec<_>>();
    // The gap is a margin: spending a little of it is not a contact.
    let tolerance = (0.25 * spec.clearance_mm).max(0.05);
    let mut stalled = 0;
    let mut steps = 0;
    let mut covered = offsets.clone();
    // First the skin this garment covers and the layer below it. Then let
    // passing limbs press the result inward, within the recipe's limit.
    for press in [false, true] {
        if press && spec.press_mm == 0. {
            break;
        }
        results = evaluate(&offsets, &conceded, press);
        let mut current = energy(&results, &offsets);
        // Pressing must not reopen what the first pass closed.
        let covered_limit = covered_open(&results).max(0.6 * spec.clearance_mm);
        let mut rounds = 0;
        // The longest request per vertex resolves separable contacts in a
        // few steps. Where samples disagree it overshoots, so fall back to
        // their weighted mean at shrinking length. Keep only improvements.
        let mut trial = 0;
        let mut streak = 0;
        let mut budget = spec.iterations;
        while budget > 0 && results.iter().any(|r| r.open > tolerance) {
            if trial == 4 {
                // Stalled: some samples contradict the rest. Concede the
                // deepest half so they stop blocking contacts that do have
                // a solution, then carry on from the same offsets.
                let limit = 0.5
                    * results
                        .iter()
                        .flat_map(|r| &r.deep)
                        .map(|d| d.1)
                        .fold(0., f64::max);
                if rounds == if press { 2 } else { 4 } || limit == 0. {
                    break;
                }
                for (c, r) in conceded.iter_mut().zip(&results) {
                    for d in r.deep.iter().filter(|d| d.1 >= limit) {
                        c[d.0] = true;
                        stalled += 1;
                    }
                }
                rounds += 1;
                trial = 0;
                results = evaluate(&offsets, &conceded, press);
                current = energy(&results, &offsets);
            }
            budget -= 1;
            steps += 1;
            let mut next = offsets.clone();
            for (i, u) in next.iter_mut().enumerate() {
                if trial == 0 {
                    let mut step = DVec3::ZERO;
                    for r in &results {
                        keep_longer(&mut step, r.longest[i]);
                    }
                    *u += step * 0.8;
                } else {
                    let (sum, weight) = results.iter().fold((DVec3::ZERO, 0.), |a, r| {
                        (a.0 + r.mean[i].0, a.1 + r.mean[i].1)
                    });
                    if weight > 0. {
                        *u += sum / weight * [1., 0.4, 0.15][trial - 1];
                    }
                }
            }
            // Let neighbours follow. Only raise, so contacts stay resolved.
            let old = next.clone();
            for (i, u) in next.iter_mut().enumerate() {
                let mean = neighbours[i].iter().map(|&j| old[j]).sum::<DVec3>()
                    / neighbours[i].len().max(1) as f64;
                if mean.length_squared() > u.length_squared() {
                    *u = u.lerp(mean, spec.falloff);
                }
                if level[i] {
                    u.y = 0.;
                }
                *u = u.clamp_length_max(spec.max_offset_mm);
                if press {
                    *u = covered[i] + (*u - covered[i]).clamp_length_max(spec.press_mm);
                }
            }
            let found = evaluate(&next, &conceded, press);
            let e = energy(&found, &next);
            let kept = !press || covered_open(&found) <= covered_limit;
            if kept && e < current * 0.99 {
                (offsets, results, current) = (next, found, e);
                streak += 1;
                if streak == 3 {
                    trial = trial.saturating_sub(1);
                    streak = 0;
                }
            } else {
                trial += 1;
                streak = 0;
            }
        }
        if !press {
            covered.clone_from(&offsets);
            continue;
        }
        // Denting cloth for a hand that stays inside it anyway only costs
        // shape. Keep the dents if they remove a real share of the contact,
        // counting the samples conceded along the way.
        let depth = |offsets: &[DVec3]| {
            evaluate(offsets, &within_reach, true)
                .iter()
                .map(|r| r.pressed)
                .sum::<f64>()
        };
        if depth(&offsets) > 0.75 * depth(&covered) {
            offsets.clone_from(&covered);
            results = evaluate(&offsets, &conceded, true);
        }
    }
    let after = results.iter().map(|r| r.worst).collect::<Vec<_>>();
    let worst = |shortfall: &[f64]| {
        shortfall
            .iter()
            .zip(&poses)
            .max_by(|a, b| a.0.total_cmp(b.0))
            .map(
                |(&v, p)| json!({"shortfall_mm":round3(v),"clip":p.clip,"time_s":round3(p.time_s)}),
            )
    };
    let report = json!({
        "status": if steps == 0 {"clear"} else {"corrected"},
        "samples": poses.len(),
        "chosen_from": considered + 1,
        "iterations": steps,
        "moved_vertices": offsets.iter().filter(|u| u.length() > 0.01).count(),
        "max_offset_mm": round3(offsets.iter().map(|u| u.length()).fold(0., f64::max)),
        "samples_below_skin": contacts,
        "without_room": no_room,
        "conceded": stalled,
        "open_shortfall_mm": round3(results.iter().map(|r| r.open).fold(0., f64::max)),
        "before": worst(&before),
        "after": worst(&after),
    });
    let placed = |offsets: &[DVec3]| {
        base.iter()
            .zip(offsets)
            .map(|(b, u)| (*b + *u).to_array())
            .collect()
    };
    Ok(Solution {
        verts: placed(&offsets),
        unpressed: placed(&covered),
        report,
    })
}

/// Vertices on an opening that is horizontal at rest: hems, cuffs and
/// waistbands. They may widen but stay level, so overlapping garments keep
/// their overlap and no hem turns ragged.
fn level_openings(garment: &Garment<'_>) -> Vec<bool> {
    let mut next = std::collections::BTreeMap::new();
    for f in garment.faces {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            if next.remove(&(b, a)).is_none() {
                next.insert((a, b), ());
            }
        }
    }
    let mut next: std::collections::BTreeMap<u32, u32> = next.into_keys().collect();
    let mut level = vec![false; garment.verts.len()];
    while let Some((start, mut at)) = next.pop_first() {
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            let Some(after) = next.remove(&at) else { break };
            at = after;
        }
        let y = |&v: &u32| garment.verts[v as usize][1];
        let low = ring.iter().map(y).fold(f64::INFINITY, f64::min);
        let high = ring.iter().map(y).fold(f64::NEG_INFINITY, f64::max);
        // Outer layers offset along sloping normals, so allow a little.
        if high - low < 15. {
            for v in ring {
                level[v as usize] = true;
            }
        }
    }
    level
}

fn round3(v: f64) -> f64 {
    (v * 1000.).round() / 1000.
}

pub(crate) fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Evaluate `0..count` on scoped threads and return results in index order.
pub(crate) fn parallel<T: Send>(
    threads: usize,
    count: usize,
    f: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= count {
                            return done;
                        }
                        done.push((i, f(i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("motion fit worker panicked"))
            .collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, v)| v).collect()
}

/// Correct every flexible tailored mesh of a freshly generated piece.
/// `joints` maps recipe rig joints to LAS66. Any step that would break the
/// resting checks is scaled back, so an accepted fit never gets worse.
pub fn fit_piece(
    character: &CharacterData,
    raw: &Value,
    meshes: &mut [GeneratedMesh],
    rig: &EquipmentRig,
    joints: &[Option<usize>],
    inner: Option<&CompiledPiece>,
) -> Result<Value> {
    let (recipe, _) = las_assetgen::recipe::resolve_recipe_value(raw)?;
    let mut reports = serde_json::Map::new();
    for c in recipe.components.iter().filter(|c| c.enabled) {
        let (spec, clearance) = match &c.geometry {
            GeometrySpec::TailoredTorso(t) if !t.layer.rigid() => (&t.motion_fit, t.clearance_mm),
            GeometrySpec::TailoredLower(t) => (&t.motion_fit, t.clearance_mm),
            GeometrySpec::TailoredArm(t) => (&t.motion_fit, t.clearance_mm),
            _ => continue,
        };
        let spec = spec.clone().unwrap_or_default();
        if spec.mode == MotionFitMode::Off {
            reports.insert(c.id.clone(), json!({"status":"off"}));
            continue;
        }
        for gm in meshes.iter_mut().filter(|m| m.component_id == c.id) {
            let mw = rig
                .mesh_weights
                .get(&gm.name)
                .context("missing garment weights")?;
            let weights = mw
                .joints
                .iter()
                .zip(&mw.weights)
                .map(|(js, ws)| {
                    js.iter()
                        .zip(ws)
                        .filter(|(_, w)| **w > 0.)
                        .map(|(&j, &w)| {
                            let j = joints
                                .get(j as usize)
                                .copied()
                                .flatten()
                                .context("unmapped garment joint")?;
                            Ok((j as u16, w))
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?;
            let under = inner
                .map(|p| -> Result<_> {
                    let mesh = pattern_mesh(p)?;
                    let skinned = p
                        .extra_meshes
                        .iter()
                        .find(|m| m.weights.len() == mesh.verts.len())
                        .context("missing inner garment weights")?;
                    Ok((mesh, &skinned.weights))
                })
                .transpose()?;
            let inner_garment = under.map(|(m, w)| Garment {
                verts: &m.verts,
                faces: &m.faces,
                weights: w,
            });
            let mut solution = solve(
                &Garment {
                    verts: &gm.mesh.verts,
                    faces: &gm.mesh.faces,
                    weights: &weights,
                },
                &character.body_surface,
                &character.motion,
                inner_garment.as_ref(),
                &spec,
                clearance,
            )
            .with_context(|| format!("motion fit of '{}'", gm.name))?;
            let mut applied = 0.;
            let mut rejected = Vec::new();
            for (target, scale) in [
                (&solution.verts, 1.),
                (&solution.unpressed, 1.),
                (&solution.unpressed, 0.75),
                (&solution.unpressed, 0.5),
                (&solution.unpressed, 0.25),
            ] {
                let mut mesh = gm.mesh.clone();
                for (v, target) in mesh.verts.iter_mut().zip(target) {
                    *v = lerp(*v, *target, scale);
                }
                recompute_normals(&mut mesh);
                match resting_checks(character, &gm.mesh, &mesh, under.map(|u| u.0), &c.geometry) {
                    Ok(()) => {
                        gm.mesh = mesh;
                        applied = scale;
                        break;
                    }
                    Err(e) => rejected.push(format!("{scale}: {e:#}")),
                }
            }
            solution.report["applied_scale"] = json!(applied);
            if !rejected.is_empty() {
                solution.report["scaled_back"] = json!(rejected);
            }
            reports.insert(gm.name.clone(), solution.report);
        }
    }
    Ok(Value::Object(reports))
}

fn resting_checks(
    character: &CharacterData,
    before: &RenderMesh,
    after: &RenderMesh,
    inner: Option<&RenderMesh>,
    geometry: &GeometrySpec,
) -> Result<()> {
    let cross = |a: &RenderMesh, f: &[u32; 3]| {
        let p = f.map(|i| a.verts[i as usize]);
        las_assetgen::math::cross(sub(p[1], p[0]), sub(p[2], p[0]))
    };
    for (i, f) in after.faces.iter().enumerate() {
        let (a, b) = (cross(before, f), cross(after, f));
        ensure!(dot(a, b) > 0., "panel {i} folds over");
        ensure!(len(b) > 0.2 * len(a), "panel {i} collapses");
    }
    let body = &character.body_surface;
    let hits = count_triangle_intersections(
        &body.positions_mm,
        &body.skin_faces,
        &after.verts,
        &after.faces,
        1,
    );
    ensure!(hits == (0, false), "resting skin contact");
    let Some(inner) = inner else { return Ok(()) };
    if let GeometrySpec::TailoredTorso(t) = geometry {
        return las_assetgen::tailoring::check_layers(inner, after, t.plate_section);
    }
    let hits =
        count_triangle_intersections(&inner.verts, &inner.faces, &after.verts, &after.faces, 1);
    ensure!(hits == (0, false), "resting contact with the inner garment");
    if matches!(geometry, GeometrySpec::TailoredArm(_)) {
        return Ok(());
    }
    let cuff = after.bounds().context("missing boot cuff")?[4];
    ensure!(
        inner
            .verts
            .iter()
            .filter(|p| p[1] < cuff)
            .all(|&p| las_assetgen::tailoring::enclosed(after, p)),
        "trouser hem leaves the boot"
    );
    Ok(())
}

/// Recompute everything the generator derived from vertex positions.
pub fn refresh_validation(
    validation: &mut ValidationReport,
    components: &mut [ComponentInfo],
    generated: &[GeneratedMesh],
) {
    let meshes: Vec<_> = generated.iter().map(|m| m.mesh.clone()).collect();
    let old = std::mem::take(validation);
    *validation = ValidationReport {
        materials: old.materials,
        components: old.components,
        gates: old.gates,
        warnings: old.warnings,
        status: old.status,
        ..validate_generated(&meshes)
    };
    for c in components {
        c.bounds_mm = generated
            .iter()
            .filter(|m| m.component_id == c.id)
            .filter_map(|m| m.mesh.bounds())
            .reduce(|a, b| {
                std::array::from_fn(|i| {
                    if i < 3 {
                        a[i].min(b[i])
                    } else {
                        a[i].max(b[i])
                    }
                })
            });
    }
}
