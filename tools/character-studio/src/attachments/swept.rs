//! One authored cut. All fitting is in the shared head chart, in bind space.
use super::{Anatomy, Coverage, Geometry, PartAsset, PartMesh, Report, TAU, V};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(crate) const PROFILE: &str = "short_swept.exposed.v1";
pub(crate) const ASH: &str = "ash_swept.exposed.v1";
const SIDES: usize = 32;
const INSIDE: usize = 3;
const OUTSIDE: usize = 6;
const RIM: usize = 1 + INSIDE * SIDES;
const CAP: usize = 2 + (INSIDE + OUTSIDE) * SIDES;
const SECTION: usize = 6;
const ROWS: usize = 4;
const ASH_ROWS: usize = 8;

// Angles in radians, length as a fraction of fitted coverage. Cross-section
// radii in mm at neutral head width. Ends return into the underlying waves.
struct Lock {
    root: f64,
    sweep: f64,
    length: f64,
    width: f64,
    lift: f64,
    thickness: f64,
}
const LOCKS: [Lock; 4] = [
    Lock {
        root: -0.80,
        sweep: 0.72,
        length: 0.96,
        width: 19.,
        lift: 18.,
        thickness: 8.,
    },
    Lock {
        root: -0.34,
        sweep: 0.68,
        length: 1.03,
        width: 24.,
        lift: 24.,
        thickness: 10.,
    },
    Lock {
        root: 0.16,
        sweep: 0.65,
        length: 0.99,
        width: 23.,
        lift: 21.,
        thickness: 9.,
    },
    Lock {
        root: 0.66,
        sweep: 0.47,
        length: 0.91,
        width: 18.,
        lift: 14.,
        thickness: 7.,
    },
];

// Offset layers across the ridge, a broken fringe and close-cut nape.
fn locks(ash: bool) -> Vec<Lock> {
    if !ash {
        return LOCKS.into();
    }
    [
        (-1.28, 0.31, 0.99, 13., 15., 5.),
        (-1.47, 0.31, 1.06, 8., 13., 4.),
        (0.91, 0.27, 1.06, 9., 15., 4.),
        (-1.04, 0.64, 1.04, 15., 21., 6.),
        (-0.81, 0.88, 1.09, 17., 25., 7.),
        (-0.56, 0.97, 1.05, 18., 29., 7.),
        (-0.29, 1.08, 1.02, 16., 27., 6.),
        (0.00, 0.94, 0.98, 16., 22., 6.),
        (0.28, 0.73, 0.91, 12., 16., 5.),
        (-0.65, 0.81, 1.13, 8., 30., 4.),
        (-0.40, 1.04, 1.12, 9., 32., 4.),
        (1.21, 0.25, 0.87, 14., 13., 5.),
        (1.58, 0.46, 0.90, 15., 14., 6.),
        (2.02, 0.41, 0.98, 18., 15., 7.),
        (2.39, 0.42, 1.01, 17., 16., 6.),
        (2.84, 0.22, 1.04, 19., 17., 7.),
        (-2.93, -0.18, 0.98, 17., 17., 6.),
        (-2.47, -0.13, 1.02, 21., 16., 6.),
        (-2.06, -0.18, 0.98, 15., 14., 5.),
        (-1.62, -0.23, 0.91, 14., 13., 5.),
    ]
    .into_iter()
    .map(|(root, sweep, length, width, lift, thickness)| Lock {
        root,
        sweep,
        length,
        width,
        lift,
        thickness,
    })
    .collect()
}

pub(super) fn geometry(ash: bool) -> Geometry {
    let mut g = Geometry::default();
    for (n, rows) in std::iter::once((SIDES, INSIDE + OUTSIDE)).chain(
        locks(ash)
            .iter()
            .map(|_| (SECTION, if ash { ASH_ROWS } else { ROWS })),
    ) {
        g.rings((0..=rows + 1).map(|j| vec![V::ZERO; if j == 0 || j > rows { 1 } else { n }]));
    }
    g
}

// Reuse one longitudinal tile. Split only UV seams and pole fans; canonical
// indices still govern smooth normals and rigid weights. The seam of each
// lock is underneath. V runs from the top of the PNG to the bottom.
pub(super) fn unwrap(mesh: &mut PartMesh, ash: bool) {
    let mut index = BTreeMap::new();
    mesh.uvs.clear();
    mesh.indices.clear();
    mesh.render_to_vertex.clear();
    for &face in &mesh.triangle_vertices {
        let cap = (face[0] as usize) < CAP;
        let (period, n, rows) = if cap {
            (8, SIDES, INSIDE + OUTSIDE)
        } else {
            (SECTION, SECTION, if ash { ASH_ROWS } else { ROWS })
        };
        let local = face.map(|i| {
            if cap {
                i as usize
            } else {
                (i as usize - CAP) % (2 + n * rows)
            }
        });
        let wrap = local
            .iter()
            .any(|&i| (1..=n * rows).contains(&i) && i % period == 0);
        let u = local.map(|i| {
            let x = i.saturating_sub(1) % period;
            if wrap && x == 0 { period } else { x }
        });
        for j in 0..3 {
            let i = local[j];
            let row = i.div_ceil(n);
            let pole = i == 0 || i == 1 + n * rows;
            let twice = if pole {
                u[(j + 1) % 3] + u[(j + 2) % 3]
            } else {
                2 * u[j]
            };
            let v = if !cap {
                row as f32 / (rows + 1) as f32
            } else if row <= INSIDE {
                row as f32 / INSIDE as f32
            } else {
                (rows + 1 - row) as f32 / OUTSIDE as f32 * 0.94
            };
            let r = index.entry((face[j], twice)).or_insert_with(|| {
                let idx = mesh.uvs.len() as u32;
                mesh.render_to_vertex.push(face[j]);
                mesh.uvs.push([
                    (8. + 240. * twice as f32 / (2 * period) as f32) / 256.,
                    1. - (8. + 496. * v) / 512.,
                ]);
                idx
            });
            mesh.indices.push(*r);
        }
    }
}

pub(super) fn material(asset: &mut PartAsset) -> Result<()> {
    let ash = asset.part_id == "ash_swept";
    let name = if ash { "ash.png" } else { "swept.png" };
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(name);
    let hash = hex::encode(Sha256::digest(std::fs::read(&file)?));
    asset.source_hashes.insert(name.into(), hash);
    asset.derivation_script = Some("art/lab/character-studio/tools/swept_texture.py".into());
    if ash {
        asset.derivation_script = Some("art/lab/character-studio/tools/cs07_pigment.py".into());
    }
    asset.source = "tools/character-studio/src/attachments/swept.rs".into();
    asset
        .material
        .textures
        .insert("diffuse".into(), name.into());
    asset.textures.insert("diffuse".into(), file);
    Ok(())
}

// Shift the part toward the right temple; curve each meridian across the
// forehead, with displacement falling to zero at the fitted perimeter.
fn wave(head: &Anatomy, style: &Coverage, a: f64, t: f64) -> Result<crate::hair_fit::Frame> {
    let az = a - 0.29 * (1. - t) * a.cos();
    let r = style.boundary(a) * t;
    let x = r * az.sin() - 0.20 * (1. - t);
    let y = r * az.cos() + 0.08 * (1. - t);
    head.sample(x.atan2(y), x.hypot(y))
}

pub(super) fn fit(
    head: &Anatomy,
    style: &Coverage,
    g: &Geometry,
) -> Result<(Vec<[f32; 3]>, Report)> {
    let mm = head.scale * 0.001;
    let mut pts = vec![V::ZERO; g.points.len()];
    let mut rim = Vec::with_capacity(SIDES);
    let mut offset = vec![0.; CAP];
    for i in 0..SIDES {
        let a = TAU * i as f64 / SIDES as f64;
        for row in 0..=OUTSIDE {
            let t = row as f64 / OUTSIDE as f64;
            let f = wave(head, style, a, t)?;
            let band = (8. * a).cos() * 3.1 + (5. * a + 0.7).sin() * 1.5;
            let rise = ((1. - t) * 4.).min(1.);
            let rear = (-a.cos()).max(0.);
            let depth =
                mm * (4. + 2. * rear + rise * (7. + 4. * a.cos() * t + band * (t * 3.).min(1.)));
            let outer = if row == 0 {
                CAP - 1
            } else {
                RIM + (OUTSIDE - row) * SIDES + i
            };
            pts[outer] = f.origin + f.normal * depth;
            offset[outer] = depth;
            if row % 2 == 0 {
                let inner = if row == 0 {
                    0
                } else {
                    1 + (row / 2 - 1) * SIDES + i
                };
                // Keep the sparse buried return radial. Following the visible
                // sweep here would skew long chords across the temple.
                // Shorten the final buried span to balance area-weighted
                // normals on the narrow closing strip.
                let inner_t = [0., 0.42, 0.81, 1.][row / 2];
                let r = head.sample(a, inner_t * style.boundary(a))?;
                pts[inner] = r.origin - r.normal * mm * 4.;
            }
            if row == OUTSIDE {
                rim.push(f.origin);
            }
        }
    }
    let mut cursor = CAP;
    let ash = style.profile == ASH;
    let rows = if ash { ASH_ROWS } else { ROWS };
    for lock in locks(ash) {
        let mut path = Vec::new();
        for j in 0..=rows + 1 {
            let t = j as f64 / (rows + 1) as f64;
            let a = lock.root + lock.sweep * t;
            let start = if ash { 0.06 } else { 0.18 };
            let f = wave(head, style, a, start + (lock.length - start) * t)?;
            let arch = (t * std::f64::consts::PI).sin();
            let depth = (7. + (lock.lift - 7.) * arch + 1.5 * t) * mm;
            path.push((f.origin + f.normal * depth, f.normal));
        }
        for (j, &(p, normal)) in path.iter().enumerate() {
            if j == 0 || j == rows + 1 {
                pts[cursor] = p;
                cursor += 1;
                continue;
            }
            let along = (path[j + 1].0 - path[j - 1].0).normalize();
            let down = -normal.reject_from_normalized(along).normalize();
            let across = along.cross(down);
            let taper = if ash {
                [0.56, 0.84, 0.99, 1., 0.97, 0.84, 0.65, 0.38][j - 1]
            } else {
                [0.78, 1., 0.93, 0.64][j - 1]
            };
            for k in 0..SECTION {
                let (s, c) = (TAU * k as f64 / SECTION as f64).sin_cos();
                pts[cursor] =
                    p + (down * lock.thickness * c + across * lock.width * s) * mm * taper;
                cursor += 1;
            }
        }
    }
    ensure!(
        pts.iter().all(|p| p.is_finite()),
        "invalid short swept frame"
    );
    let points: Vec<_> = pts.iter().map(|p| p.as_vec3().to_array()).collect();
    let mut report = head.inspect(&points, &g.faces, style, &rim);
    for face in &g.faces {
        let ids = face.map(|i| i as usize);
        let inside = ids.iter().all(|&i| i < RIM);
        if !inside && ids.iter().any(|&i| i < RIM) {
            continue;
        }
        let center = ids.map(|i| pts[i]).into_iter().sum::<V>() / 3.;
        let limit = if ids[0] >= CAP {
            36. * mm
        } else {
            ids.map(|i| offset[i]).into_iter().sum::<f64>() / 3. + mm
        };
        head.check_scalp(&mut report, center, inside, limit);
    }
    for i in 0..SIDES {
        let (a, b) = (pts[RIM + i], pts[RIM + (i + 1) % SIDES]);
        for p in [a, (a + b) * 0.5] {
            head.check_scalp(
                &mut report,
                p,
                false,
                offset[RIM + i].max(offset[RIM + (i + 1) % SIDES]) + mm,
            );
        }
    }
    Ok((points, report))
}
