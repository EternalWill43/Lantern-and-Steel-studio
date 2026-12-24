//! Two leg openings share a saddle and one waistband. The foot and shin
//! use a single surface per side, with a closed sole and an open cuff.
use super::*;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LowerLayer {
    Trousers,
    Boots,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LowerSpec {
    pub layer: LowerLayer,
    pub clearance_mm: f64,
    pub thickness_mm: f64,
    /// Bottom, middle, top of the pattern, in millimetres.
    pub ease_mm: [f64; 3],
    /// Clip-aware correction. Omitted uses the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_fit: Option<MotionFitSpec>,
}

impl LowerSpec {
    pub fn validate(&self) -> Result<()> {
        if let Some(m) = &self.motion_fit {
            m.validate()?;
        }
        ensure!(
            (1.0..=10.0).contains(&self.clearance_mm)
                && (0.1..=6.).contains(&self.thickness_mm)
                && self.ease_mm.iter().all(|e| (0.0..=20.).contains(e)),
            "invalid tailored_lower: clearance 1–10, thickness 0.1–6, ease 0–20 mm"
        );
        Ok(())
    }
    fn margin(&self, t: f64) -> f64 {
        let [a, b, c] = self.ease_mm;
        self.clearance_mm
            + self.thickness_mm
            + if t < 0.5 {
                a + (b - a) * 2. * t
            } else {
                b + (c - b) * (2. * t - 1.)
            }
    }
}

const LEG: usize = 16;
const HIP: usize = 24;
const OUTER: usize = HIP / 2;

pub(super) fn vertex(mesh: &mut RenderMesh, p: Vec3, u: f64, v: f64) -> usize {
    mesh.verts.push(p);
    mesh.uvs.push([u, v]);
    mesh.verts.len() - 1
}

pub(super) fn join(mesh: &mut RenderMesh, bottom: &[usize], top: &[usize], reverse: bool) {
    for i in 0..bottom.len() {
        let j = (i + 1) % bottom.len();
        let (a, b) = if reverse { (j, i) } else { (i, j) };
        quad(&mut mesh.faces, bottom[a], bottom[b], top[b], top[a]);
    }
}

fn extent(points: &[Vec3], axis: usize) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[axis]), hi.max(p[axis]))
        })
}

// Sample the convex support in directions spaced around an ellipse so
// long toe boxes retain samples at both ends. Intersect radial rays with
// the supporting polygon to avoid bunching along flat panels.
pub(super) fn contour<const N: usize>(
    points: &[Vec3],
    y: f64,
    margin: f64,
    phase: f64,
) -> Result<[Vec3; N]> {
    ensure!(points.len() >= 6, "insufficient body section at {y:.1} mm");
    let (left, right) = extent(points, 0);
    let (back, front) = extent(points, 2);
    let (x, z) = ((left + right) * 0.5, (back + front) * 0.5);
    let (rx, rz) = ((right - left) * 0.5 + margin, (front - back) * 0.5 + margin);
    let support = |i: usize| {
        let theta = TAU * (i as f64 + phase + 0.5) / N as f64;
        let (a, b) = (theta.sin() / rx, theta.cos() / rz);
        let h = points
            .iter()
            .map(|p| (p[0] - x) * a + (p[2] - z) * b)
            .fold(f64::NEG_INFINITY, f64::max);
        (a, b, h + margin * a.hypot(b))
    };
    let planes: [_; N] = std::array::from_fn(support);
    Ok(std::array::from_fn(|k| {
        let theta = TAU * (k as f64 + phase) / N as f64;
        let (dx, dz) = (theta.sin() * rx, theta.cos() * rz);
        let scale = planes
            .iter()
            .filter_map(|&(a, b, c)| {
                let cos = a * dx + b * dz;
                (cos > 0.).then(|| c / cos)
            })
            .fold(f64::INFINITY, f64::min);
        [x + scale * dx, y, z + scale * dz]
    }))
}

fn side_points(body: &BodySurfaceIndex<'_>, y: f64, sign: f64) -> Vec<Vec3> {
    section(body, 1, y)
        .into_iter()
        .filter(|p| p[0] * sign > 0.)
        .map(|p| [sign * p[0], y, p[2]])
        .collect()
}

fn trousers(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &LowerSpec,
    mesh: &mut RenderMesh,
) -> Result<()> {
    let hip = m.joint("mixamorig:Hips")?[1];
    let width = m.joint("mixamorig:LeftUpLeg")?[0] - m.joint("mixamorig:RightUpLeg")?[0];
    let knee = m.joint("mixamorig:LeftLeg")?[1];
    let crotch = section(body, 0, 0.)
        .into_iter()
        .map(|p| p[1])
        .filter(|&y| y > knee && y < hip)
        .min_by(f64::total_cmp)
        .context("missing midline crotch section")?;
    ensure!(
        width > 50. && hip > crotch + 30. && crotch > knee + 100.,
        "unsupported pelvis landmarks"
    );
    let split = crotch - (hip - knee) * 0.065;
    let waist = hip + (hip - knee) * 0.035;
    let mut pelvis = Vec::new();
    let mut previous = Vec::new();
    for t in [0., 0.27, 0.55, 0.82, 1.] {
        let y = split + (waist - split) * t;
        let points: Vec<_> = section(body, 1, y)
            .into_iter()
            .filter(|p| p[0].abs() < width * 1.4)
            .collect();
        let mut ring = contour::<HIP>(&points, y, spec.margin(0.5 + t * 0.5), 0.)?;
        for (k, p) in ring.iter_mut().enumerate() {
            let side = (TAU * k as f64 / HIP as f64).sin().abs();
            // Leave room for pelvic rotation below the tucked waistband.
            let seat = (1. - ((t - 0.53) * 2.2).abs()).max(0.);
            p[0] *= 1. + 0.04 * seat * side.powi(3);
            p[2] += (TAU * k as f64 / HIP as f64).cos() * (1. - side).powi(2) * 12. * (1. - t);
            if (9..=15).contains(&k) {
                p[2] -= 9. * seat;
            } else {
                p[2] += 8. * seat;
            }
        }
        let row: Vec<_> = ring
            .iter()
            .enumerate()
            .map(|(k, &p)| vertex(mesh, p, k.min(HIP - k) as f64 / OUTER as f64, 0.8 + 0.2 * t))
            .collect();
        if previous.is_empty() {
            pelvis = row.clone();
        } else {
            join(mesh, &previous, &row, false);
        }
        previous = row;
    }
    let a = mesh.verts[pelvis[OUTER]];
    let b = mesh.verts[pelvis[0]];
    let saddle: Vec<_> = (1..LEG - OUTER)
        .map(|j| {
            let t = j as f64 / (LEG - OUTER) as f64;
            vertex(mesh, [0., split, a[2] + t * (b[2] - a[2])], 1. - t, 0.8)
        })
        .collect();
    for (side, sign) in [("Left", 1.), ("Right", -1.)] {
        let knee = m.joint(&format!("mixamorig:{side}Leg"))?[1];
        let ankle = m.joint(&format!("mixamorig:{side}Foot"))?[1];
        ensure!(knee > ankle + 100., "unsupported leg landmarks");
        let mut prev = Vec::new();
        let mut rows = Vec::new();
        for t in [
            -0.74, -0.6, -0.42, -0.25, -0.12, -0.05, 0., 0.07, 0.16, 0.37, 0.62, 0.82, 0.92,
        ] {
            let y = knee + t * if t < 0. { knee - ankle } else { split - knee };
            let points = side_points(body, y, sign);
            let ring = contour::<LEG>(&points, y, spec.margin((t + 0.74) / 3.48), -2.)?;
            rows.push(ring);
        }
        // A dense strip over the kneecap bends with the joint. At the rear,
        // span the hollow between calf and thigh rather than tucking the
        // same strip into the fold as the two bones close together.
        let original = rows.clone();
        for (r, row) in rows.iter_mut().enumerate() {
            let target = [
                0., 1., 1.8, 2.4, 2.9, 3.3, 3.7, 8.65, 9.1, 9.55, 10., 11., 12.,
            ][r];
            let lo = target as usize;
            let hi = (lo + 1).min(original.len() - 1);
            for (k, p) in row.iter_mut().enumerate() {
                let back = ((4. - k.abs_diff(10) as f64) * 0.5).clamp(0., 1.);
                let span = add(
                    original[lo][k],
                    mul(sub(original[hi][k], original[lo][k]), target - lo as f64),
                );
                *p = add(*p, mul(sub(span, *p), back));
                let bend = [0., 0., 0., 0., 3., 9., 16., 16., 9., 3., 0., 0., 0.][r];
                p[2] -= bend * back;
                let kneecap = (1. - k.abs_diff(2) as f64 / 3.).max(0.);
                p[2] += kneecap * (1. - r.abs_diff(5) as f64 / 3.).max(0.) * 7.;
            }
        }
        for (r, ring) in rows.iter().enumerate() {
            let row: Vec<_> = ring
                .iter()
                .enumerate()
                .map(|(k, &p)| {
                    let u = if k <= OUTER {
                        k as f64 / OUTER as f64
                    } else {
                        (LEG - k) as f64 / (LEG - OUTER) as f64
                    };
                    vertex(
                        mesh,
                        [sign * p[0], p[1], p[2]],
                        u,
                        0.8 * r as f64 / rows.len() as f64,
                    )
                })
                .collect();
            if !prev.is_empty() {
                join(mesh, &prev, &row, sign < 0.);
            }
            prev = row;
        }
        let mut top: Vec<_> = (0..=OUTER)
            .map(|i| pelvis[if sign > 0. { i } else { (HIP - i) % HIP }])
            .collect();
        top.extend_from_slice(&saddle);
        join(mesh, &prev, &top, sign < 0.);
    }
    Ok(())
}

fn boots(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &LowerSpec,
    mesh: &mut RenderMesh,
    inner: Option<&RenderMesh>,
) -> Result<()> {
    for (side, sign) in [("Left", 1.), ("Right", -1.)] {
        let knee = m.joint(&format!("mixamorig:{side}Leg"))?[1];
        let ankle = m.joint(&format!("mixamorig:{side}Foot"))?[1];
        let side: Vec<_> = body
            .context
            .skin_faces
            .iter()
            .flatten()
            .map(|&v| body.context.positions_mm[v as usize])
            .filter(|p| p[0] * sign > 0.)
            .map(|p| [sign * p[0], p[1], p[2]])
            .collect();
        let floor = extent(&side, 1).0;
        let foot: Vec<_> = side
            .into_iter()
            .filter(|p| p[1] < floor + (ankle - floor) * 0.52)
            .collect();
        ensure!(
            ankle > floor + 20. && knee > ankle + 100.,
            "unsupported foot landmarks"
        );
        let mut prev = Vec::new();
        for (row, t) in [
            -0.1, 0.08, 0.32, 0.52, 0.72, 1., 1.32, 1.7, 2.1, 2.5, 2.9, 3.,
        ]
        .into_iter()
        .enumerate()
        {
            let y = if row == 0 {
                floor - spec.clearance_mm - spec.thickness_mm
            } else if t <= 1. {
                floor + (ankle - floor) * t
            } else {
                ankle + (t - 1.) * 0.23 * (knee - ankle)
            };
            let mut points = if row <= 2 {
                foot.clone()
            } else {
                side_points(body, y, sign)
            };
            let mut margin = spec.margin((t / 3.).max(0.));
            if let Some(lower) = inner
                && t >= 2.1
            {
                for f in &lower.faces {
                    let tri = f.map(|i| lower.verts[i as usize]);
                    for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                        if a[1] <= y && y < b[1] && a[0] * sign > 0. {
                            let p = add(a, mul(sub(b, a), (y - a[1]) / (b[1] - a[1])));
                            points.push([p[0] * sign, y, p[2]]);
                        }
                    }
                }
            }
            if row == 11 {
                margin += 2.;
            }
            let ring = contour::<LEG>(&points, y, margin, 0.)?;
            let ids: Vec<_> = ring
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    let u = (k + LEG / 4) % LEG;
                    vertex(
                        mesh,
                        [sign * p[0], y, p[2]],
                        u.min(LEG - u) as f64 / 8.,
                        if row == 0 {
                            -0.08 + 0.06 * (k as f64 * TAU / LEG as f64).cos()
                        } else {
                            row as f64 / 11.
                        },
                    )
                })
                .collect();
            if prev.is_empty() {
                // Span across the foot instead of fanning from the arch.
                // Short transverse strips follow the toe hinge.
                for k in 0..LEG / 2 {
                    let [a, b, c, d] =
                        [k, (LEG - k) % LEG, LEG - k - 1, k + 1].map(|i| ids[i] as u32);
                    for mut f in [[a, b, c], [a, c, d]] {
                        if f[0] == f[1] || f[1] == f[2] {
                            continue;
                        }
                        if sign < 0. {
                            f.swap(1, 2);
                        }
                        mesh.faces.push(f);
                    }
                }
            } else {
                join(mesh, &prev, &ids, sign < 0.);
            }
            prev = ids;
        }
    }
    Ok(())
}

pub(crate) fn build_lower(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &LowerSpec,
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
    match spec.layer {
        LowerLayer::Trousers => trousers(body, m, spec, &mut mesh)?,
        LowerLayer::Boots => boots(body, m, spec, &mut mesh, inner)?,
    }
    support_panels(body, &mut mesh, spec.clearance_mm)?;
    let mut weights = inherit(body, &mesh)?;
    // Close-set thighs can put the other leg nearest to an inseam panel.
    // Follow the skin a panel wraps, not the skin it happens to face.
    let mut faces: [Vec<[u32; 3]>; 2] = Default::default();
    for f in &body.context.skin_faces {
        let x: f64 = f
            .iter()
            .map(|&v| body.context.positions_mm[v as usize][0])
            .sum();
        faces[(x < 0.) as usize].push(*f);
    }
    let own = faces.map(|f| crate::body_surface::SurfaceBvh::build(&f, &body.context.positions_mm));
    let legs = match spec.layer {
        LowerLayer::Boots => 0..mesh.verts.len(),
        LowerLayer::Trousers => 5 * HIP + LEG - OUTER - 1..mesh.verts.len(),
    };
    for i in legs {
        let p = mesh.verts[i];
        let hit = body
            .hit_in(&own[(p[0] < 0.) as usize], p)
            .context("missing leg surface")?;
        weights[i] = body.weights_for_hit(&hit);
    }
    if spec.layer == LowerLayer::Trousers {
        // A nearest hit in the gap can come from either thigh. Share the
        // combined thigh influence equally across the welded inseam.
        for entries in &mut weights[5 * HIP..5 * HIP + LEG - OUTER - 1] {
            let mut legs = 0.;
            entries.retain(|(name, w)| {
                let leg = name.ends_with("UpLeg");
                if leg {
                    legs += w;
                }
                !leg
            });
            if legs > 0. {
                entries.push(("mixamorig:LeftUpLeg".into(), legs / 2.));
                entries.push(("mixamorig:RightUpLeg".into(), legs / 2.));
                entries.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                entries.truncate(4);
                let sum = entries.iter().map(|e| e.1).sum::<f64>();
                for (_, w) in entries {
                    *w /= sum;
                }
            }
        }
    }
    mesh.normals.resize(mesh.verts.len(), [0.; 3]);
    recompute_normals(&mut mesh);
    let info = json!({"operation":"tailored_lower","layer":spec.layer,"body_hash":body.context.body_hash,
        "underlying_mesh":inner.map(|m|&m.name),"ease_mm":spec.ease_mm,"clearance_mm":spec.clearance_mm,
        "thickness_mm":spec.thickness_mm,"inherit_skin_weights":true,"seam":"shared_vertices"});
    Ok((mesh, weights, info))
}
