//! Generic localized surface deformation fields applied after mesh creation.
use crate::math::*;
use crate::mesh::{RenderMesh, recompute_normals};
use crate::recipe::DeformationSpec;

fn falloff(distance: f64, radius: f64) -> f64 {
    if radius <= 1e-9 || distance >= radius {
        return 0.0;
    }
    let t = (1.0 - (distance / radius).powi(2)).max(0.0);
    t * t
}

fn dist_point_segment(p: Vec3, a: Vec3, b: Vec3) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 1e-12 {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (dist(p, add(a, mul(ab, t))), t)
}

/// Apply component-local deformation fields in order and refresh normals.
pub fn apply_deformations(mesh: &mut RenderMesh, defs: &[DeformationSpec]) {
    if defs.is_empty() {
        return;
    }
    for def in defs {
        let orig_verts = mesh.verts.clone();
        let orig_normals = mesh.normals.clone();
        match def {
            DeformationSpec::Bulge {
                center,
                radius,
                height,
                direction,
            } => {
                for (p, n) in mesh.verts.iter_mut().zip(mesh.normals.iter()) {
                    let w = falloff(dist(*p, *center), *radius);
                    if w > 0.0 {
                        let dir = direction.as_ref().map(|d| unit(*d)).unwrap_or(*n);
                        *p = add(*p, mul(dir, *height * w));
                    }
                }
            }
            DeformationSpec::Crease {
                start,
                end,
                radius,
                depth,
                direction,
            } => {
                for (i, p) in mesh.verts.iter_mut().enumerate() {
                    let (d, _t) = dist_point_segment(orig_verts[i], *start, *end);
                    let w = falloff(d, *radius);
                    if w > 0.0 {
                        let dir = direction
                            .as_ref()
                            .map(|v| unit(*v))
                            .unwrap_or_else(|| unit(orig_normals[i]));
                        *p = add(*p, mul(dir, *depth * w));
                    }
                }
            }
            DeformationSpec::Fold {
                y_min,
                y_max,
                frequency,
                amplitude,
                phase_deg,
                direction,
            } => {
                let span = (*y_max - *y_min).abs().max(1e-6);
                for (i, p) in mesh.verts.iter_mut().enumerate() {
                    let y = orig_verts[i][1];
                    if y < *y_min || y > *y_max {
                        continue;
                    }
                    let t = (y - *y_min) / span;
                    let env = (std::f64::consts::PI * t).sin().powi(2);
                    let wave = (rad(*phase_deg) + TAU * frequency * t).sin();
                    let dir = direction
                        .as_ref()
                        .map(|v| unit(*v))
                        .unwrap_or_else(|| unit(orig_normals[i]));
                    *p = add(*p, mul(dir, amplitude * wave * env));
                }
            }
            DeformationSpec::Sag {
                center,
                radius,
                drop,
            } => {
                for p in mesh.verts.iter_mut() {
                    let w = falloff(dist(*p, *center), *radius);
                    if w > 0.0 {
                        *p = add(*p, mul(*drop, w));
                    }
                }
            }
        }
    }
    recompute_normals(mesh);
}

/// Metadata summary for deterministic reports.
pub fn deformation_kinds(defs: &[DeformationSpec]) -> Vec<String> {
    defs.iter()
        .map(|d| {
            match d {
                DeformationSpec::Bulge { .. } => "bulge",
                DeformationSpec::Crease { .. } => "crease",
                DeformationSpec::Fold { .. } => "fold",
                DeformationSpec::Sag { .. } => "sag",
            }
            .to_string()
        })
        .collect()
}
