//! Fixed-topology garment patterns. All lengths are in the evaluated mm frame.
use crate::body_surface::{BodySurfaceIndex, MeshInheritedWeights};
use crate::math::*;
use crate::measurements::Measurements;
use crate::mesh::{RenderMesh, recompute_normals};
use crate::report::count_triangle_intersections;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

mod arm;
mod lower;
mod motion;
pub(crate) use arm::build_arm;
pub use arm::{ArmLayer, ArmSpec, arm_covers};
pub(crate) use lower::build_lower;
pub use lower::{LowerLayer, LowerSpec};
pub use motion::{MotionFitMode, MotionFitSpec};

/// Horizontal ray parity for points within a closed band of a garment.
/// Callers must exclude openings. Use half-open intervals at shared edges.
pub fn enclosed(mesh: &RenderMesh, [x, y, z]: Vec3) -> bool {
    let mut inside = false;
    for f in &mesh.faces {
        let tri = f.map(|i| mesh.verts[i as usize]);
        let mut segment = [[0.; 2]; 2];
        let mut n = 0;
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            if (a[1] > y) != (b[1] > y) {
                let t = (y - a[1]) / (b[1] - a[1]);
                segment[n] = [a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])];
                n += 1;
            }
        }
        let [a, b] = segment;
        if n == 2
            && (a[1] > z) != (b[1] > z)
            && x < a[0] + (z - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        {
            inside = !inside;
        }
    }
    inside
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Linen,
    Gambeson,
    Mail,
    Plate,
}

impl Layer {
    pub fn rigid(self) -> bool {
        self == Self::Plate
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum PlateSection {
    Chest,
    Abdomen,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TorsoSpec {
    pub layer: Layer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate_section: Option<PlateSection>,
    pub clearance_mm: f64,
    pub thickness_mm: f64,
    /// Hem, waist, bust.
    pub ease_mm: [f64; 3],
    pub strap_width_mm: f64,
    /// Clip-aware correction of flexible layers. Omitted uses the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_fit: Option<MotionFitSpec>,
}

impl TorsoSpec {
    pub fn validate(&self) -> Result<()> {
        if let Some(m) = &self.motion_fit {
            ensure!(
                !self.layer.rigid(),
                "motion_fit reshapes flexible layers; a rigid plate follows its joint"
            );
            m.validate()?;
        }
        ensure!(
            self.plate_section.is_none() || self.layer.rigid(),
            "plate_section requires the plate layer"
        );
        ensure!(
            (1.0..=15.0).contains(&self.clearance_mm)
                && (0.1..=20.0).contains(&self.thickness_mm)
                && (18.0..=42.0).contains(&self.strap_width_mm)
                && self.ease_mm.iter().all(|v| (0.0..=30.0).contains(v)),
            "invalid tailored_torso: clearance 1–15, thickness 0.1–20, strap width 18–42, ease 0–30 mm"
        );
        Ok(())
    }
}

pub const SIDES: usize = 32;
pub const LEVELS: usize = 11;
const ARCH: usize = 18;

// Intersect a ray with the convex section expanded by `margin`. Support
// planes bridge depressions, with the contact point free to slide along skin.
fn reach(points: &[[f64; 2]], angle: f64, margin: f64) -> f64 {
    let mut radius = f64::INFINITY;
    for i in -15..=15 {
        let delta = PI * i as f64 / 32.;
        let (u, v) = (angle + delta).sin_cos();
        let support = points
            .iter()
            .map(|p| u * p[0] + v * p[1])
            .fold(f64::NEG_INFINITY, f64::max);
        radius = radius.min((support + margin) / delta.cos());
    }
    radius
}

fn quad(faces: &mut Vec<[u32; 3]>, a: usize, b: usize, c: usize, d: usize) {
    faces.push([a as u32, b as u32, c as u32]);
    faces.push([a as u32, c as u32, d as u32]);
}

fn section(body: &BodySurfaceIndex<'_>, axis: usize, value: f64) -> Vec<Vec3> {
    let mut out = Vec::new();
    for f in &body.context.skin_faces {
        let p = f.map(|i| body.context.positions_mm[i as usize]);
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            if a[axis] <= value && value < b[axis] {
                out.push(add(
                    a,
                    mul(sub(b, a), (value - a[axis]) / (b[axis] - a[axis])),
                ));
            }
        }
    }
    out
}

fn pattern(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &TorsoSpec,
    mesh: &mut RenderMesh,
) -> Result<()> {
    let hip = m.joint("mixamorig:Hips")?[1];
    let left = m.joint("mixamorig:LeftArm")?;
    let right = m.joint("mixamorig:RightArm")?;
    let shoulder = (left[1] + right[1]) * 0.5;
    let height = shoulder - hip;
    let width = left[0] - right[0];
    ensure!(height > 100. && width > 100., "unsupported torso landmarks");
    let hem = hip - height * 0.025;
    let top = shoulder - height * 0.23;
    let margin = spec.clearance_mm + spec.thickness_mm;
    let mut rings = Vec::new();
    for row in 0..=LEVELS {
        // Hold a separate loop at the bust prominence before turning the
        // neckline up to the strap seams.
        let t = (row as f64 / (LEVELS - 1) as f64).min(1.);
        let y = hem + t * (top - hem);
        let center = m.interp_torso_section(y).center_z;
        let cut = width * (0.58 - 0.065 * t);
        let points: Vec<_> = section(body, 1, y)
            .into_iter()
            .filter(|p| p[0].abs() < cut)
            .map(|p| [p[0], p[2] - center])
            .collect();
        ensure!(
            points.len() >= 12,
            "insufficient torso section at {y:.1} mm"
        );
        let [a, b, c] = spec.ease_mm;
        let ease = if t < 0.5 {
            a + (b - a) * t * 2.
        } else {
            b + (c - b) * (2. * t - 1.)
        };
        let mut ring = [[0.; 3]; SIDES];
        for (k, p) in ring.iter_mut().enumerate() {
            let theta = TAU * k as f64 / SIDES as f64;
            let r = reach(&points, theta, margin + ease + 3.0);
            ensure!(r.is_finite() && r > 0., "invalid torso section");
            *p = [r * theta.sin(), y, center + r * theta.cos()];
        }
        rings.push(ring);
    }
    // Relax vertical contour changes under tension, retaining each ring as
    // an outward constraint. Hem and seam stay pinned.
    for _ in 0..3 {
        let prev = rings.clone();
        for j in 1..LEVELS {
            for k in 0..SIDES {
                let p = prev[j][k];
                let d = sub(mul(add(prev[j - 1][k], prev[j + 1][k]), 0.5), p);
                let (x, z) = (TAU * k as f64 / SIDES as f64).sin_cos();
                let dir = [x, 0., z];
                rings[j][k] = add(p, mul(dir, 0.55 * dot(d, dir).max(0.)));
            }
        }
    }
    for (j, ring) in rings.iter().enumerate() {
        for (k, &p) in ring.iter().enumerate() {
            // Lower both of the last two loops together under the arm.
            // Spread the drop across four rows to avoid folding a panel.
            let x = (TAU * k as f64 / SIDES as f64).sin();
            let upper = (j as f64 - 8.).max(0.) / 3.;
            let armhole = ((x.abs() - 0.72) / 0.28).max(0.);
            let drop = ((j as f64 - 6.) / 4.).clamp(0., 1.) * 0.075 * armhole.sqrt();
            let rise = 0.026 + 0.05 * (x.abs() / 0.55).min(1.);
            let edge = (j == LEVELS) as u8 as f64;
            let mut point = [
                p[0],
                p[1] + height * (rise * edge - 0.14 * armhole * upper - drop),
                p[2],
            ];
            // Taper the armhole to the rib cage to leave room for arm swing.
            if upper > 0.
                && let Some(hit) = body.nearest_hit(point)
            {
                let target = margin + (1.5 + spec.ease_mm[2]) * (1. - armhole);
                let excess = (dot(sub(point, hit.point), hit.normal) - target).max(0.);
                point = sub(
                    point,
                    mul(
                        hit.normal,
                        upper.sqrt() * excess * armhole.sqrt().max(edge * 0.6),
                    ),
                );
            }
            mesh.verts.push(point);
            // Mirror the swatch across the side seams. Opposite ends of
            // each strap have identical U, including the closing quad.
            let side = (k + SIDES / 4) % SIDES;
            let u = side.min(SIDES - side) as f64 / (SIDES / 2) as f64;
            mesh.uvs.push([u, 0.65 * j as f64 / LEVELS as f64]);
            if j > 0 {
                let a = (j - 1) * SIDES + k;
                let b = (j - 1) * SIDES + (k + 1) % SIDES;
                quad(&mut mesh.faces, a, b, b + SIDES, a + SIDES);
            }
        }
    }
    // Use two sagittal cross-sections per shoulder. A common crest and
    // fixed lateral band avoid following zigzags in triangulated skin.
    for sign in [1isize, -1] {
        let seam = |k: isize| LEVELS * SIDES + (k * sign).rem_euclid(SIDES as isize) as usize;
        let front = [seam(3), seam(4)];
        let back = [seam(13), seam(12)];
        let mut prev = front;
        let center_z = (left[2] + right[2]) * 0.5;
        // Cross near the neck. Further out the raised upper arm of the stored
        // attack passes through bare trapezius, and through any strap there.
        let xs = [-0.5, 0.5].map(|s| sign as f64 * (width * 0.19 + s * spec.strap_width_mm));
        let seam_y = mesh.verts[front[0]][1];
        let slices = xs.map(|x| {
            section(body, 0, x)
                .into_iter()
                .filter(|p| p[1] >= seam_y && p[1] < shoulder + height * 0.3)
                .map(|p| [p[1] - seam_y, p[2] - center_z])
                .collect::<Vec<_>>()
        });
        for step in 1..=ARCH {
            let mut next = back;
            if step < ARCH {
                let t = step as f64 / ARCH as f64;
                for e in 0..2 {
                    ensure!(slices[e].len() >= 6, "unsupported shoulder section");
                    let mut points = slices[e].clone();
                    for id in [front[e], back[e]] {
                        points.push([0., mesh.verts[id][2] - center_z]);
                    }
                    let angle = t * PI;
                    // Preserve ease above the shoulder when the clavicle rotates.
                    let r = reach(&points, angle, margin + 2.);
                    let start = mesh.verts[front[e]][0];
                    let end = mesh.verts[back[e]][0];
                    let x = xs[e] + (start - xs[e]) * (1. - t).powi(5) + (end - xs[e]) * t.powi(5);
                    next[e] = mesh.verts.len();
                    let mut p = [x, seam_y + r * angle.sin(), center_z + r * angle.cos()];
                    if let Some(hit) = body.nearest_hit(p) {
                        let excess = (dot(sub(p, hit.point), hit.normal) - margin - 1.5).max(0.);
                        p = sub(p, mul(hit.normal, excess * 0.85));
                    }
                    mesh.verts.push(p);
                    let u = mesh.uvs[front[e]][0];
                    mesh.uvs.push([u, 0.65 + 0.7 * t.min(1. - t)]);
                }
            }
            if sign > 0 {
                quad(&mut mesh.faces, prev[0], prev[1], next[1], next[0]);
            } else {
                quad(&mut mesh.faces, prev[1], prev[0], next[0], next[1]);
            }
            prev = next;
        }
    }
    Ok(())
}

// Sparse triangles can cut inside a convex shoulder even with three valid
// corners. Sample the face and edges, sharing the strongest correction at
// each pattern vertex. A tight curve can slip between those samples, so go
// on with a finer grid while any panel still crosses skin. Final BVH
// validation remains mandatory.
fn support_panels(
    body: &BodySurfaceIndex<'_>,
    mesh: &mut RenderMesh,
    clearance: f64,
) -> Result<()> {
    const COARSE: [Vec3; 4] = [
        [0.5, 0.5, 0.],
        [0., 0.5, 0.5],
        [0.5, 0., 0.5],
        [1. / 3., 1. / 3., 1. / 3.],
    ];
    support_pass(body, mesh, clearance, &COARSE)?;
    let fine = crate::clearance::face_lattice(6);
    for _ in 0..3 {
        let hits = crate::report::count_triangle_intersections(
            &body.context.positions_mm,
            &body.context.skin_faces,
            &mesh.verts,
            &mesh.faces,
            1,
        );
        if hits == (0, false) {
            break;
        }
        support_pass(body, mesh, clearance, &fine)?;
    }
    Ok(())
}

fn support_pass(
    body: &BodySurfaceIndex<'_>,
    mesh: &mut RenderMesh,
    clearance: f64,
    samples: &[Vec3],
) -> Result<()> {
    for _ in 0..5 {
        let mut shifts = vec![[0.; 3]; mesh.verts.len()];
        let mut touched = false;
        for face in &mesh.faces {
            let ids = face.map(|v| v as usize);
            let [a, b, c] = ids.map(|i| mesh.verts[i]);
            for s in samples {
                let p = add(add(mul(a, s[0]), mul(b, s[1])), mul(c, s[2]));
                let h = body.nearest_hit(p).context("missing panel support")?;
                let d = clearance - dot(sub(p, h.point), h.normal);
                if d > 0.01 {
                    ensure!(
                        d < 20.,
                        "unsupported morphology: panel correction {d:.1} mm"
                    );
                    for id in ids {
                        if d > len(shifts[id]) {
                            shifts[id] = mul(h.normal, d + 0.1);
                        }
                    }
                    touched = true;
                }
            }
        }
        if !touched {
            break;
        }
        for (v, s) in mesh.verts.iter_mut().zip(shifts) {
            *v = add(*v, s);
        }
    }
    Ok(())
}

const WAIST: usize = 6;

fn chest_half_width(row: usize) -> usize {
    (LEVELS + 2 - row).clamp(3, 5)
}

// Pattern vertex indices are stable across materials. Cut the breast and
// back plates together, leaving the moving arm and axilla over flexible mail.
fn plate_sources(section: Option<PlateSection>) -> Vec<usize> {
    let rows = match section {
        None => 5..=LEVELS,
        Some(PlateSection::Abdomen) => 4..=WAIST,
        Some(PlateSection::Chest) => WAIST..=LEVELS,
    };
    rows.flat_map(|row| {
        (0..SIDES)
            .filter(move |&k| {
                let front = k.min(SIDES - k);
                let back = k.abs_diff(SIDES / 2);
                match section {
                    None => true,
                    Some(PlateSection::Abdomen) => front.min(back) <= 5,
                    Some(PlateSection::Chest) => {
                        let limit = chest_half_width(row);
                        front <= limit || back <= limit.max(4)
                    }
                }
            })
            .map(move |k| row * SIDES + k)
    })
    .collect()
}

// Each exposed edge has just one incident face. Retain its winding to
// attach a short inward return, shared at corners. The back stays open.
fn boundary(faces: &[[u32; 3]]) -> BTreeMap<u32, u32> {
    let mut edges = std::collections::BTreeSet::new();
    for &[a, b, c] in faces {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if !edges.remove(&(j, i)) {
                edges.insert((i, j));
            }
        }
    }
    edges.into_iter().collect()
}

fn plate_faces(sources: &[usize]) -> Vec<[u32; 3]> {
    let mut remap = [u32::MAX; SIDES * (LEVELS + 1)];
    for (i, &source) in sources.iter().enumerate() {
        remap[source] = i as u32;
    }
    // Clip each torso quad as a unit. Where a cut removes one corner,
    // retaining the other three gives matching diagonals on both sides.
    let mut faces = Vec::new();
    for a in 0..LEVELS * SIDES {
        let b = a / SIDES * SIDES + (a + 1) % SIDES;
        let mut kept = [0; 4];
        let mut count = 0;
        for v in [a, b, b + SIDES, a + SIDES] {
            let i = remap[v];
            if i != u32::MAX {
                kept[count] = i;
                count += 1;
            }
        }
        let [a, b, c, d] = kept;
        if count >= 3 {
            faces.push([a, b, c]);
        }
        if count == 4 {
            faces.push([a, c, d]);
        }
    }
    faces
}

fn cut_plate(mesh: &mut RenderMesh, spec: &TorsoSpec) {
    let sources = plate_sources(spec.plate_section);
    mesh.verts = sources.iter().map(|&i| mesh.verts[i]).collect();
    mesh.uvs = sources.iter().map(|&i| mesh.uvs[i]).collect();
    mesh.faces = plate_faces(&sources);
    if spec.plate_section.is_none() {
        return;
    }
    mesh.normals.resize(mesh.verts.len(), [0.; 3]);
    recompute_normals(mesh);
    let edges = boundary(&mesh.faces);
    let incoming: BTreeMap<_, _> = edges.iter().map(|(&a, &b)| (b, a)).collect();
    let mut rim = BTreeMap::new();
    for (&a, &b) in &edges {
        let i = a as usize;
        rim.insert(a, mesh.verts.len() as u32);
        mesh.verts
            .push(sub(mesh.verts[i], mul(mesh.normals[i], spec.thickness_mm)));
        // Continue the mirrored swatch out from the perimeter. Average
        // incoming and outgoing directions in UV space at each corner.
        let [u, v] = mesh.uvs[i];
        let [x, y] = mesh.uvs[b as usize];
        let [s, t] = mesh.uvs[incoming[&a] as usize];
        let sign = if sources[i] % SIDES > SIDES / 4 && sources[i] % SIDES < 3 * SIDES / 4 {
            -1.
        } else {
            1.
        };
        let scale = sign * spec.thickness_mm / (600. * (x - s).hypot(y - t));
        mesh.uvs.push([u + (y - t) * scale, v - (x - s) * scale]);
    }
    for (a, b) in edges {
        mesh.faces.push([b, a, rim[&a]]);
        mesh.faces.push([b, rim[&a], rim[&b]]);
    }
}

fn shape_chest(mesh: &mut RenderMesh) {
    // Extend over the abdominal rim and flare locally for twist.
    // Keep the middle close to the ribs. Leave additional clearance
    // at the shoulder blades as they move under the back plate.
    mesh.normals.resize(mesh.verts.len(), [0.; 3]);
    recompute_normals(mesh);
    for k in 0..SIDES {
        let i = WAIST * SIDES + k;
        let back = k.abs_diff(SIDES / 2) <= SIDES / 4;
        let edge = sub(mesh.verts[i - SIDES], mesh.verts[i]);
        mesh.verts[i] = add(mesh.verts[i], mul(edge, 0.45));
        for (row, flare) in [
            (WAIST, if back { 31. } else { 19. }),
            (WAIST + 1, if back { 24. } else { 12. }),
            (WAIST + 2, if back { 15. } else { 5. }),
            (LEVELS - 2, if back { 8. } else { 0. }),
            (LEVELS - 1, if back { 14. } else { 2. }),
            (LEVELS, if back { 20. } else { 4. }),
        ] {
            let j = row * SIDES + k;
            mesh.verts[j] = add(mesh.verts[j], mul(mesh.normals[j], flare));
        }
        // Terminate below the shoulder straps, where their rotating
        // seam normals cease to describe the rigid chest contour.
        let top = LEVELS * SIDES + k;
        let drop = sub(mesh.verts[top - SIDES], mesh.verts[top]);
        mesh.verts[top] = add(mesh.verts[top], mul(drop, if back { 0.65 } else { 0.4 }));
    }
    // Round the back corners away from the swinging upper arms. Interpolate
    // along each fitted section so the relief scales with shoulder width.
    for row in WAIST..=LEVELS {
        let mid = row * SIDES + SIDES / 2;
        let half = chest_half_width(row).max(4);
        for (i, next) in [(mid - half, mid - half + 1), (mid + half, mid + half - 1)] {
            let inward = sub(mesh.verts[next], mesh.verts[i]);
            let relief = if row >= LEVELS - 1 { 0.75 } else { 0.5 };
            mesh.verts[i] = add(mesh.verts[i], mul(inward, relief));
        }
        if row >= LEVELS - 1 {
            // Follow the back below the strap attachment, avoiding the
            // large change in the surface normal at the shoulder seam.
            for p in &mut mesh.verts[mid - half..=mid + half] {
                p[2] -= 6.;
            }
        }
    }
}

fn inherit(body: &BodySurfaceIndex<'_>, mesh: &RenderMesh) -> Result<MeshInheritedWeights> {
    mesh.verts
        .iter()
        .map(|&p| {
            let hit = body.nearest_hit(p).context("missing garment surface")?;
            ensure!(
                hit.face_vertices.iter().all(|&v| body
                    .context
                    .weights
                    .get(v as usize)
                    .is_some_and(|ws| !ws.is_empty())),
                "tailoring requires evaluated skin weights"
            );
            Ok(body.weights_for_hit(&hit))
        })
        .collect()
}

pub(crate) fn build(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &TorsoSpec,
    material: &str,
    name: &str,
    inner: Option<&RenderMesh>,
) -> Result<(RenderMesh, MeshInheritedWeights, Value)> {
    let mut mesh = RenderMesh {
        name: name.into(),
        material: material.into(),
        verts: vec![],
        faces: vec![],
        uvs: vec![],
        normals: vec![],
    };
    pattern(body, m, spec, &mut mesh)?;
    support_panels(body, &mut mesh, spec.clearance_mm)?;
    let weights = if spec.layer.rigid() {
        Vec::new()
    } else {
        inherit(body, &mesh)?
    };
    if let Some(lower) = inner {
        ensure!(
            lower.faces == mesh.faces
                && lower.verts.len() == mesh.verts.len()
                && lower.normals.len() == mesh.verts.len(),
            "underlying layer has incompatible pattern topology"
        );
        // Correspondence is by pattern vertex, including the sewn armholes.
        for (i, p) in mesh.verts.iter_mut().enumerate() {
            let n = lower.normals[i];
            // Bind the edge of padded fabric and mail with a narrow facing.
            // Reserve the full clearance; taper bulk, not skin clearance.
            let row = i / SIDES;
            let side = (TAU * (i % SIDES) as f64 / SIDES as f64).sin().abs();
            let taper = if !spec.layer.rigid() && row <= LEVELS {
                ((side - 0.71) / 0.12).clamp(0., 1.) * ((row as f64 - 7.) / 2.).clamp(0., 1.)
            } else {
                0.
            };
            let gap = spec.clearance_mm + spec.thickness_mm * (1. - 0.9 * taper);
            let distance = gap + (dot(sub(*p, lower.verts[i]), n) - gap).max(0.) * (1. - taper);
            *p = add(lower.verts[i], mul(n, distance));
        }
    }
    if spec.layer.rigid() {
        if spec.plate_section == Some(PlateSection::Chest) {
            shape_chest(&mut mesh);
        } else if spec.plate_section == Some(PlateSection::Abdomen) {
            // Taper the overlap towards the sides of the back where the
            // waist moves furthest relative to the twisting chest.
            let mid = WAIST * SIDES + SIDES / 2;
            for i in mid - 5..=mid + 5 {
                let t = i.abs_diff(mid) as f64 / 5.;
                let down = sub(mesh.verts[i - SIDES], mesh.verts[i]);
                mesh.verts[i] = add(mesh.verts[i], mul(down, 0.25 * t));
                mesh.verts[i][2] -= 7.;
            }
            for (i, next) in [(mid - 5, mid - 4), (mid + 5, mid + 4)] {
                let inward = sub(mesh.verts[next], mesh.verts[i]);
                mesh.verts[i] = add(mesh.verts[i], mul(inward, 0.5));
            }
        }
        cut_plate(&mut mesh, spec);
    }
    mesh.normals.resize(mesh.verts.len(), [0.; 3]);
    recompute_normals(&mut mesh);
    let info = json!({"operation":"tailored_torso","layer":spec.layer,"body_hash":body.context.body_hash,
        "plate_section":spec.plate_section,
        "underlying_mesh":inner.map(|m| &m.name),"strap_width_mm":spec.strap_width_mm,
        "ease_mm":spec.ease_mm,"clearance_mm":spec.clearance_mm,"thickness_mm":spec.thickness_mm,
        "seam":"shared_vertices","inherit_skin_weights":!spec.layer.rigid()});
    Ok((mesh, weights, info))
}

pub fn check_layers(
    lower: &RenderMesh,
    upper: &RenderMesh,
    section: Option<PlateSection>,
) -> Result<()> {
    let mut sources = if section.is_some() || upper.verts.len() == SIDES * (LEVELS + 1 - 5) {
        plate_sources(section)
    } else {
        ensure!(lower.faces == upper.faces, "incompatible torso topology");
        (0..lower.verts.len()).collect()
    };
    if section.is_some() {
        for &i in boundary(&plate_faces(&sources)).keys() {
            sources.push(sources[i as usize]);
        }
    }
    ensure!(
        lower.verts.len() == SIDES * (LEVELS + 1) + 4 * (ARCH - 1)
            && lower.normals.len() == lower.verts.len()
            && sources.len() == upper.verts.len(),
        "incompatible torso pattern"
    );
    let (pairs, capped) = count_triangle_intersections(
        &lower.verts,
        &lower.faces,
        &upper.verts,
        &upper.faces,
        1_000,
    );
    ensure!(
        pairs == 0 && !capped,
        "{} intersects {}: {pairs} triangle pairs",
        upper.name,
        lower.name
    );
    for (i, &p) in sources.into_iter().zip(&upper.verts) {
        ensure!(
            dot(sub(p, lower.verts[i]), lower.normals[i]) > 0.,
            "layer order inversion at {i}"
        );
    }
    Ok(())
}
