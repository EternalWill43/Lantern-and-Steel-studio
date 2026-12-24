//! One open tube per arm, built from sections across the upper arm and
//! forearm. The planes turn through the elbow so no two rows cross.
use super::lower::{contour, join, vertex};
use super::*;
use crate::body_surface::SurfaceBvh;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ArmLayer {
    Sleeve,
    Bracer,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArmSpec {
    pub layer: ArmLayer,
    /// Upper and lower opening: 0 is the shoulder joint, 1 the elbow, 2 the wrist.
    pub span: [f64; 2],
    pub clearance_mm: f64,
    pub thickness_mm: f64,
    /// Upper opening, middle and lower opening.
    pub ease_mm: [f64; 3],
    /// Clip-aware correction. Omitted uses the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_fit: Option<MotionFitSpec>,
}

impl ArmSpec {
    pub fn validate(&self) -> Result<()> {
        if let Some(m) = &self.motion_fit {
            m.validate()?;
        }
        let [a, b] = self.span;
        ensure!(
            (0.15..=1.8).contains(&a) && (0.4..=1.97).contains(&b) && b - a >= 0.2,
            "invalid tailored_arm: span must run at least 0.2 between 0.15 and 1.97"
        );
        ensure!(
            (1.0..=10.0).contains(&self.clearance_mm)
                && (0.1..=8.).contains(&self.thickness_mm)
                && self.ease_mm.iter().all(|e| (0.0..=25.).contains(e)),
            "invalid tailored_arm: clearance 1–10, thickness 0.1–8, ease 0–25 mm"
        );
        Ok(())
    }
}

/// Vertices per row.
const AROUND: usize = 12;
/// Row positions between the two openings, dense where the elbow folds.
const ROWS: [f64; 13] = [
    0.32, 0.5, 0.68, 0.8, 0.88, 0.95, 1.02, 1.1, 1.2, 1.32, 1.5, 1.68, 1.84,
];

/// Points where triangles cross the plane through `at` with normal `n`.
fn cut(verts: &[Vec3], faces: &[[u32; 3]], at: Vec3, n: Vec3) -> Vec<Vec3> {
    let mut out = Vec::new();
    for f in faces {
        let p = f.map(|i| verts[i as usize]);
        let d = p.map(|p| dot(sub(p, at), n));
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (d[i] <= 0.) != (d[j] <= 0.) {
                out.push(add(p[i], mul(sub(p[j], p[i]), d[i] / (d[i] - d[j]))));
            }
        }
    }
    out
}

/// Skin faces carried by one arm, so a section never picks up the trunk.
fn arm_faces(body: &BodySurfaceIndex<'_>, side: &str) -> Vec<[u32; 3]> {
    let context = body.context;
    let own: Vec<bool> = context
        .joint_names
        .iter()
        .map(|n| {
            n.strip_prefix("mixamorig:")
                .and_then(|n| n.strip_prefix(side))
                .is_some_and(|n| n != "Shoulder" && (n.contains("Arm") || n.contains("Hand")))
        })
        .collect();
    let carried = |v: u32| {
        let ws = context.weights.get(v as usize);
        ws.is_some_and(|ws| {
            ws.iter()
                .filter(|(j, _)| own[*j as usize])
                .map(|(_, w)| w)
                .sum::<f32>()
                > 0.5
        })
    };
    let mut faces = context.skin_faces.clone();
    faces.retain(|f| f.iter().all(|&v| carried(v)));
    faces
}

pub(crate) fn build_arm(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &ArmSpec,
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
    let [start, end] = spec.span;
    let rows: Vec<f64> = std::iter::once(start)
        .chain(
            ROWS.into_iter()
                .filter(|s| (start + 0.05..=end - 0.05).contains(s)),
        )
        .chain([end])
        .collect();
    let mut skins = Vec::new();
    for side in ["Left", "Right"] {
        let [shoulder, elbow, wrist] = [
            m.joint(&format!("mixamorig:{side}Arm"))?,
            m.joint(&format!("mixamorig:{side}ForeArm"))?,
            m.joint(&format!("mixamorig:{side}Hand"))?,
        ];
        ensure!(
            dist(shoulder, elbow) > 80. && dist(elbow, wrist) > 80.,
            "unsupported arm landmarks"
        );
        let (upper, fore) = (unit(sub(elbow, shoulder)), unit(sub(wrist, elbow)));
        let faces = arm_faces(body, side);
        let mut previous = Vec::new();
        for &s in &rows {
            let at = if s < 1. {
                add(shoulder, mul(sub(elbow, shoulder), s))
            } else {
                add(elbow, mul(sub(wrist, elbow), s - 1.))
            };
            let bend = ((s - 0.7) / 0.6).clamp(0., 1.);
            let along = unit(add(mul(upper, 1. - bend), mul(fore, bend)));
            let front = [0., 0., 1.];
            let v = unit(sub(front, mul(along, dot(front, along))));
            let u = cross(along, v);
            let mut points = cut(&body.context.positions_mm, &faces, at, along);
            if let Some(lower) = inner {
                points.extend(
                    cut(&lower.verts, &lower.faces, at, along)
                        .into_iter()
                        .filter(|&p| dist(p, at) < 160.),
                );
            }
            let flat: Vec<Vec3> = points
                .into_iter()
                .map(|p| sub(p, at))
                .map(|p| [dot(p, u), 0., dot(p, v)])
                .collect();
            let t = (s - start) / (end - start);
            let [a, b, c] = spec.ease_mm;
            let ease = if t < 0.5 {
                a + (b - a) * 2. * t
            } else {
                b + (c - b) * (2. * t - 1.)
            };
            let margin = spec.clearance_mm + spec.thickness_mm + ease;
            let ring = contour::<AROUND>(&flat, 0., margin, 0.)
                .with_context(|| format!("{side} arm at {s:.2}"))?;
            let ids: Vec<_> = ring
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    let p = add(at, add(mul(u, p[0]), mul(v, p[2])));
                    let around = k.min(AROUND - k) as f64 / (AROUND / 2) as f64;
                    vertex(&mut mesh, p, around, 1. - s / 2.)
                })
                .collect();
            if !previous.is_empty() {
                join(&mut mesh, &previous, &ids, false);
            }
            previous = ids;
        }
        skins.push(SurfaceBvh::build(&faces, &body.context.positions_mm));
    }
    support_panels(body, &mut mesh, spec.clearance_mm)?;
    // Each tube follows the arm it wraps, even where that arm hangs closer to
    // the ribs than to its own skin.
    let half = mesh.verts.len() / 2;
    let weights = mesh
        .verts
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let hit = body
                .hit_in(&skins[i / half], p)
                .context("missing arm surface")?;
            Ok(body.weights_for_hit(&hit))
        })
        .collect::<Result<_>>()?;
    mesh.normals.resize(mesh.verts.len(), [0.; 3]);
    recompute_normals(&mut mesh);
    let info = json!({"operation":"tailored_arm","layer":spec.layer,"body_hash":body.context.body_hash,
        "underlying_mesh":inner.map(|m|&m.name),"span":spec.span,"ease_mm":spec.ease_mm,
        "clearance_mm":spec.clearance_mm,"thickness_mm":spec.thickness_mm,
        "inherit_skin_weights":true,"seam":"shared_vertices"});
    Ok((mesh, weights, info))
}

/// Points well inside an arm tube and at least one row from its openings.
pub fn arm_covers(mesh: &RenderMesh, points: &[Vec3]) -> Vec<bool> {
    const SKIN_GAP_MM: f64 = 1.;
    let rings: Vec<&[Vec3]> = mesh.verts.chunks_exact(AROUND).collect();
    let mut covered = vec![false; points.len()];
    for arm in rings.chunks_exact((rings.len() / 2).max(1)) {
        for r in 1..arm.len().saturating_sub(2) {
            let [a, b] = [arm[r], arm[r + 1]];
            let mid = |ring: &[Vec3]| {
                mul(
                    ring.iter().fold([0.; 3], |s, &p| add(s, p)),
                    1. / AROUND as f64,
                )
            };
            let (lo, hi) = (mid(a), mid(b));
            let axis = sub(hi, lo);
            let walls: Vec<(Vec3, Vec3)> = (0..AROUND)
                .map(|k| {
                    let j = (k + 1) % AROUND;
                    let n = unit(cross(sub(b[j], a[k]), sub(b[k], a[j])));
                    (n, a[k])
                })
                .collect();
            for (&p, c) in points.iter().zip(&mut covered) {
                let t = dot(sub(p, lo), axis) / dot(axis, axis);
                *c |= (0.0..=1.0).contains(&t)
                    && walls.iter().all(|&(n, w)| dot(sub(p, w), n) < -SKIN_GAP_MM);
            }
        }
    }
    covered
}
