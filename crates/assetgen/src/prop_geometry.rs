//! Low-triangle prop primitives (`lathe`, `extrude`, `chamfer_box`) plus the
//! crease-angle shading and physically scaled UV mapping passes used by props.
//!
//! Primitives emit raw closed geometry; `shade` then assigns hard/soft normals
//! and `map_uvs` assigns UVs in units of texture tiles. As in `prop_textures`,
//! the texture's grain direction is U, which is laid along the mesh axis.
use crate::math::*;
use crate::mesh::RenderMesh;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Default crease angle for prop primitives; keeps box edges hard, rounds barrels.
pub const DEFAULT_CREASE_DEG: f64 = 50.0;

/// Profile of `[radius, y]` points revolved around Y. Trace the outside upward
/// (and any inside surface back down); the surface faces right of travel.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LatheSpec {
    pub profile: Vec<[f64; 2]>,
    #[serde(default = "default_lathe_sides")]
    pub sides: u32,
    #[serde(default)]
    pub start_deg: f64,
    /// X/Z squash of the cross-section; 4 sides at `[1, 0.2]` give a blade.
    #[serde(default = "default_squash")]
    pub squash: [f64; 2],
    #[serde(default)]
    pub pos: Vec3,
    #[serde(default)]
    pub rot: Option<Vec3>,
}

/// Simple polygon in XY extruded along Z and centred on `pos`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtrudeSpec {
    pub outline: Vec<[f64; 2]>,
    pub depth: f64,
    /// Per-outline-point depth multiplier; 0 gives a sharp cutting edge.
    #[serde(default)]
    pub taper: Vec<f64>,
    #[serde(default)]
    pub pos: Vec3,
    #[serde(default)]
    pub rot: Option<Vec3>,
}

/// Box with all twelve edges chamfered (44 triangles).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChamferBoxSpec {
    pub size: Vec3,
    pub chamfer: f64,
    #[serde(default)]
    pub pos: Vec3,
    #[serde(default)]
    pub rot: Option<Vec3>,
}

/// Optional per-component UV mapping control.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UvSpec {
    #[serde(default)]
    pub projection: Projection,
    /// Axis the texture grain follows; defaults to a lathe's revolve axis,
    /// otherwise the longest extent.
    #[serde(default)]
    pub axis: Option<Axis>,
    /// UV offset in tiles; by default U is shifted per component for variety.
    #[serde(default)]
    pub offset: Option<[f64; 2]>,
    /// Turn the texture 90 degrees, e.g. to course masonry around a lathe.
    #[serde(default)]
    pub quarter_turn: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    /// Cylinder for lathe/loft/shell/sphere, along-path for sweeps, else box.
    #[default]
    Auto,
    Box,
    Cylinder,
    /// Whole texture stretched once over the axis-facing silhouette.
    Fit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Construction family, used to resolve `Projection::Auto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Around the given axis, or the longest extent when unknown.
    Revolved(Option<Axis>),
    Path,
    Flat,
}

impl LatheSpec {
    /// Principal axis nearest the (possibly rotated) revolve axis.
    pub fn axis(&self) -> Axis {
        let up = [0.0, 1.0, 0.0];
        let up = self.rot.map_or(up, |r| mat_vec(euler_matrix(r), up));
        [Axis::X, Axis::Y, Axis::Z][longest_abs(up)]
    }
}

fn default_lathe_sides() -> u32 {
    12
}
fn default_squash() -> [f64; 2] {
    [1.0, 1.0]
}

fn assemble(
    name: &str,
    material: &str,
    pos: Vec<Vec3>,
    faces: Vec<[u32; 3]>,
    at: Vec3,
    rot: Option<Vec3>,
) -> RenderMesh {
    let m = rot.map(euler_matrix);
    let verts: Vec<Vec3> = pos
        .into_iter()
        .map(|p| add(m.map_or(p, |m| mat_vec(m, p)), at))
        .collect();
    let n = verts.len();
    let mut mesh = RenderMesh {
        name: name.into(),
        material: material.into(),
        verts,
        normals: vec![[0.0, 1.0, 0.0]; n],
        uvs: vec![[0.0; 2]; n],
        faces,
    };
    shade(&mut mesh, DEFAULT_CREASE_DEG);
    // Construction-order UVs keep untextured or legacy-`repeat` materials valid.
    map_uvs(
        &mut mesh,
        Shape::Flat,
        &UvSpec::default(),
        None,
        [1.0; 3],
        "",
    );
    mesh
}

pub fn lathe(spec: &LatheSpec, name: &str, material: &str) -> Result<RenderMesh> {
    ensure!(
        spec.profile.len() >= 2 && spec.profile.len() <= 64,
        "lathe profile needs 2..=64 [radius, y] points"
    );
    ensure!((3..=64).contains(&spec.sides), "lathe sides must be 3..=64");
    ensure!(
        spec.profile.iter().all(|p| p[0] >= 0.0),
        "lathe profile radii must be >= 0"
    );
    ensure!(
        spec.squash.iter().all(|v| *v > 0.0),
        "lathe squash must be positive"
    );
    let n = spec.sides;
    let mut pos = Vec::new();
    let mut rows = Vec::new();
    for p in &spec.profile {
        let start = pos.len() as u32;
        if p[0] < 1e-6 {
            pos.push([0.0, p[1], 0.0]);
            rows.push((start, true));
            continue;
        }
        for i in 0..n {
            let a = rad(spec.start_deg) + TAU * i as f64 / n as f64;
            pos.push([
                p[0] * a.sin() * spec.squash[0],
                p[1],
                p[0] * a.cos() * spec.squash[1],
            ]);
        }
        rows.push((start, false));
    }
    let mut faces = Vec::new();
    for w in rows.windows(2) {
        let ((lo, lo_tip), (hi, hi_tip)) = (w[0], w[1]);
        ensure!(!(lo_tip && hi_tip), "lathe profile runs along the axis");
        for i in 0..n {
            let j = (i + 1) % n;
            match (lo_tip, hi_tip) {
                (true, _) => faces.push([lo, hi + j, hi + i]),
                (_, true) => faces.push([lo + i, lo + j, hi]),
                _ => {
                    faces.push([lo + i, lo + j, hi + j]);
                    faces.push([lo + i, hi + j, hi + i]);
                }
            }
        }
    }
    Ok(assemble(name, material, pos, faces, spec.pos, spec.rot))
}

fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn segments_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (d1, d2) = (cross2(c, d, a), cross2(c, d, b));
    let (d3, d4) = (cross2(a, b, c), cross2(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Ear clipping over a counter-clockwise simple polygon, best-shaped ear first.
fn triangulate(poly: &[[f64; 2]]) -> Result<Vec<[usize; 3]>> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let n = idx.len();
        let mut best: Option<(f64, usize)> = None;
        for k in 0..n {
            let (ia, ib, ic) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            let area = cross2(a, b, c);
            if area <= 1e-9 {
                continue;
            }
            let blocked = idx.iter().any(|&i| {
                i != ia && i != ib && i != ic && {
                    let p = poly[i];
                    cross2(a, b, p) >= -1e-9 && cross2(b, c, p) >= -1e-9 && cross2(c, a, p) >= -1e-9
                }
            });
            if blocked {
                continue;
            }
            let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
            let quality = area / (d(a, b) + d(b, c) + d(c, a));
            if best.is_none_or(|(q, _)| quality > q + 1e-12) {
                best = Some((quality, k));
            }
        }
        let Some((_, k)) = best else {
            anyhow::bail!(
                "extrude outline could not be triangulated; check for overlapping points"
            );
        };
        out.push([idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]]);
        idx.remove(k);
    }
    out.push([idx[0], idx[1], idx[2]]);
    Ok(out)
}

pub fn extrude(spec: &ExtrudeSpec, name: &str, material: &str) -> Result<RenderMesh> {
    let n = spec.outline.len();
    ensure!((3..=64).contains(&n), "extrude outline needs 3..=64 points");
    ensure!(spec.depth > 0.0, "extrude depth must be positive");
    ensure!(
        spec.taper.is_empty() || spec.taper.len() == n,
        "extrude taper needs one value per outline point ({n}), got {}",
        spec.taper.len()
    );
    ensure!(
        spec.taper.iter().all(|t| (0.0..=1.0).contains(t)),
        "extrude taper values must be in 0..=1"
    );
    let mut order: Vec<usize> = (0..n).collect();
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (spec.outline[i], spec.outline[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    ensure!(area.abs() > 1e-6, "extrude outline has zero area");
    if area < 0.0 {
        order.reverse();
    }
    let poly: Vec<[f64; 2]> = order.iter().map(|&i| spec.outline[i]).collect();
    for i in 0..n {
        for j in i + 2..n {
            if (i, j) != (0, n - 1) {
                ensure!(
                    !segments_cross(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]),
                    "extrude outline crosses itself"
                );
            }
        }
    }
    // Zero-taper points share one vertex so the sharp edge stays closed.
    let (mut pos, mut front, mut back) = (Vec::new(), Vec::new(), Vec::new());
    for (p, &src) in poly.iter().zip(&order) {
        let half = spec.depth * 0.5 * spec.taper.get(src).copied().unwrap_or(1.0);
        front.push(pos.len() as u32);
        pos.push([p[0], p[1], half]);
        if half > 1e-6 {
            back.push(pos.len() as u32);
            pos.push([p[0], p[1], -half]);
        } else {
            back.push(front[front.len() - 1]);
        }
    }
    let mut faces = Vec::new();
    for [a, b, c] in triangulate(&poly)? {
        ensure!(
            [a, b, c].iter().any(|&i| front[i] != back[i]),
            "extrude taper collapses a whole face; keep a non-zero point inside it"
        );
        faces.push([front[a], front[b], front[c]]);
        faces.push([back[a], back[c], back[b]]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        for f in [[front[i], back[i], back[j]], [front[i], back[j], front[j]]] {
            if f[0] != f[1] && f[1] != f[2] && f[0] != f[2] {
                faces.push(f);
            }
        }
    }
    Ok(assemble(name, material, pos, faces, spec.pos, spec.rot))
}

pub fn chamfer_box(spec: &ChamferBoxSpec, name: &str, material: &str) -> Result<RenderMesh> {
    let c = spec.chamfer;
    ensure!(
        spec.size.iter().all(|s| *s > 0.0),
        "chamfer_box size must be positive"
    );
    ensure!(
        c > 0.0 && spec.size.iter().all(|s| 2.0 * c < *s),
        "chamfer_box chamfer must be positive and below half of every side"
    );
    let h = mul(spec.size, 0.5);
    // Corner k (sign bits) has one vertex per adjacent face axis.
    let sign = |k: usize, a: usize| if k >> a & 1 == 1 { 1.0 } else { -1.0 };
    let mut pos = Vec::new();
    for k in 0..8 {
        for a in 0..3 {
            let p: Vec<f64> = (0..3)
                .map(|b| sign(k, b) * if a == b { h[b] } else { h[b] - c })
                .collect();
            pos.push([p[0], p[1], p[2]]);
        }
    }
    let id = |k: usize, a: usize| (k * 3 + a) as u32;
    let mut faces: Vec<[u32; 3]> = Vec::new();
    // All pieces are convex around the origin, so orient by centroid direction.
    let mut push = |quad: &[u32]| {
        for w in 1..quad.len() - 1 {
            let (a, b, c) = (quad[0], quad[w], quad[w + 1]);
            let (pa, pb, pc) = (pos[a as usize], pos[b as usize], pos[c as usize]);
            let nrm = cross(sub(pb, pa), sub(pc, pa));
            let out = dot(nrm, add(add(pa, pb), pc)) > 0.0;
            faces.push(if out { [a, b, c] } else { [a, c, b] });
        }
    };
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        for s in 0..2 {
            let k = |x: usize, y: usize| s << a | x << b | y << c;
            push(&[
                id(k(0, 0), a),
                id(k(1, 0), a),
                id(k(1, 1), a),
                id(k(0, 1), a),
            ]);
        }
        // Edges parallel to axis `a` bridge the `b` and `c` faces.
        for x in 0..2 {
            for y in 0..2 {
                let k = |t: usize| t << a | x << b | y << c;
                push(&[id(k(0), b), id(k(1), b), id(k(1), c), id(k(0), c)]);
            }
        }
    }
    for k in 0..8 {
        push(&[id(k, 0), id(k, 1), id(k, 2)]);
    }
    Ok(assemble(name, material, pos, faces, spec.pos, spec.rot))
}

/// Rebuild vertices from per-corner normals/UVs, sharing identical corners.
fn rebuild(mesh: &mut RenderMesh, corners: Vec<[(Vec3, Vec3, [f64; 2]); 3]>) {
    let q = |v: f64, s: f64| (v * s).round() as i64;
    let mut seen: HashMap<[i64; 8], u32> = HashMap::new();
    let (mut verts, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let faces = corners
        .iter()
        .map(|tri| {
            tri.map(|(p, n, t)| {
                let key = [
                    q(p[0], 1e3),
                    q(p[1], 1e3),
                    q(p[2], 1e3),
                    q(n[0], 1e3),
                    q(n[1], 1e3),
                    q(n[2], 1e3),
                    q(t[0], 1e6),
                    q(t[1], 1e6),
                ];
                *seen.entry(key).or_insert_with(|| {
                    verts.push(p);
                    normals.push(n);
                    uvs.push(t);
                    verts.len() as u32 - 1
                })
            })
        })
        .collect();
    mesh.verts = verts;
    mesh.normals = normals;
    mesh.uvs = uvs;
    mesh.faces = faces;
}

/// Area-weighted normals split wherever adjacent faces exceed `crease_deg`.
/// Zero-area triangles are dropped.
pub fn shade(mesh: &mut RenderMesh, crease_deg: f64) {
    let key = |p: Vec3| p.map(|v| (v * 1e3).round() as i64);
    let area_normal = |f: &[u32; 3]| {
        let [a, b, c] = f.map(|i| mesh.verts[i as usize]);
        cross(sub(b, a), sub(c, a))
    };
    let faces: Vec<([u32; 3], Vec3)> = mesh
        .faces
        .iter()
        .map(|f| (*f, area_normal(f)))
        .filter(|(_, n)| len(*n) > 1e-6)
        .collect();
    let mut around: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, (f, _)) in faces.iter().enumerate() {
        for v in f {
            around
                .entry(key(mesh.verts[*v as usize]))
                .or_default()
                .push(i);
        }
    }
    let limit = rad(crease_deg).cos() - 1e-9;
    let corners = faces
        .iter()
        .map(|(f, n)| {
            let own = unit(*n);
            f.map(|v| {
                let p = mesh.verts[v as usize];
                let sum = around[&key(p)]
                    .iter()
                    .map(|&i| faces[i].1)
                    .filter(|m| dot(unit(*m), own) >= limit)
                    .fold([0.0; 3], add);
                (p, unit(sum), mesh.uvs[v as usize])
            })
        })
        .collect();
    rebuild(mesh, corners);
}

fn longest(size: Vec3) -> usize {
    // Ties resolve to Y, then X, so upright pieces keep vertical grain.
    [1, 0, 2].into_iter().fold(
        1,
        |best, a| if size[a] > size[best] + 1e-6 { a } else { best },
    )
}

/// Assign UVs in texture-tile units. `tile_mm` is the physical size of one tile;
/// without it one tile covers the mesh's longest extent. `scale` is the
/// component transform scale, so density stays physical after resizing.
pub fn map_uvs(
    mesh: &mut RenderMesh,
    shape: Shape,
    spec: &UvSpec,
    tile_mm: Option<[f64; 2]>,
    scale: Vec3,
    id: &str,
) {
    let Some(b) = mesh.bounds() else { return };
    let size: Vec3 = std::array::from_fn(|k| (b[k + 3] - b[k]) * scale[k]);
    let at = |p: Vec3| -> Vec3 { std::array::from_fn(|k| (p[k] - b[k]) * scale[k]) };
    let revolved = match shape {
        Shape::Revolved(axis) => axis,
        _ => None,
    };
    let axis = match spec.axis.or(revolved) {
        Some(Axis::X) => 0,
        Some(Axis::Y) => 1,
        Some(Axis::Z) => 2,
        None => longest(size),
    };
    let offset = spec.offset.unwrap_or_else(|| {
        // FNV-1a of the component id, quantised to sixteenths of a tile.
        let h = id.bytes().fold(0x811c_9dc5_u32, |h, c| {
            (h ^ c as u32).wrapping_mul(0x0100_0193)
        });
        [((h ^ h >> 15) % 16) as f64 / 16.0, 0.0]
    });
    let mut tile = tile_mm.unwrap_or([size[longest(size)].max(1e-6); 2]);
    if spec.quarter_turn {
        tile.swap(0, 1);
    }
    let place = |[u, v]: [f64; 2]| {
        let [u, v] = if spec.quarter_turn { [v, -u] } else { [u, v] };
        [u + offset[0], v + offset[1]]
    };
    let projection = match (spec.projection, shape) {
        (Projection::Auto, Shape::Revolved(_)) => Projection::Cylinder,
        (Projection::Auto, Shape::Path) => {
            // Native UVs are already arc-length U and angular V in 0..1.
            let (mut along, mut around) = (0.0_f64, 0.0_f64);
            for f in &mesh.faces {
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    let (a, b) = (f[i] as usize, f[j] as usize);
                    let d = dist(at(mesh.verts[a]), at(mesh.verts[b]));
                    let (du, dv) = (
                        (mesh.uvs[a][0] - mesh.uvs[b][0]).abs(),
                        (mesh.uvs[a][1] - mesh.uvs[b][1]).abs(),
                    );
                    if du > 1e-6 && dv < 1e-6 {
                        along = along.max(d / du);
                    } else if dv > 1e-6 && du < 1e-6 {
                        around = around.max(d / dv);
                    }
                }
            }
            let (su, sv) = (along / tile[0], (around / tile[1]).round().max(1.0));
            for t in &mut mesh.uvs {
                *t = place([t[0] * su, t[1] * sv]);
            }
            return;
        }
        (Projection::Auto, Shape::Flat) => Projection::Box,
        (p, _) => p,
    };
    // Right-handed planar frame for faces looking along +/- `n`: the texture
    // reads unmirrored, with V running down on vertical faces.
    let planar = |p: Vec3, n: usize, positive: bool, grain: usize| -> [f64; 2] {
        let q = at(p);
        let other = 3 - n - grain;
        // Sign that makes (U, up-image, normal) right handed.
        let even = (grain + 1) % 3 == other;
        let flip = even == positive;
        let v = if flip {
            size[other] - q[other]
        } else {
            q[other]
        };
        [q[grain], v]
    };
    let corners = mesh
        .faces
        .iter()
        .map(|f| {
            let [p0, p1, p2] = f.map(|i| at(mesh.verts[i as usize]));
            let n = cross(sub(p1, p0), sub(p2, p0));
            let facing = longest_abs(n);
            let mid = mul(add(add(p0, p1), p2), 1.0 / 3.0);
            let (c1, c2) = ((axis + 1) % 3, (axis + 2) % 3);
            let angle = |q: Vec3| (q[c1] - size[c1] * 0.5).atan2(q[c2] - size[c2] * 0.5);
            let mid_angle = angle(mid);
            let wrap = projection == Projection::Cylinder && unit(n)[axis].abs() < 0.8;
            f.map(|i| {
                let (p, nrm) = (mesh.verts[i as usize], mesh.normals[i as usize]);
                let q = at(p);
                let uv = if projection == Projection::Fit {
                    // Seen along the axis from its positive side, upright.
                    let r: Vec3 = std::array::from_fn(|k| q[k] / size[k].max(1e-6));
                    // Edge walls would project to a line; slide them by depth instead.
                    let slide = if unit(n)[axis].abs() < 0.05 {
                        q[axis] / size[longest(size)].max(1e-6)
                    } else {
                        0.0
                    };
                    let [u, v] = match axis {
                        0 => [1.0 - r[2], 1.0 - r[1]],
                        1 => [r[0], r[2]],
                        _ => [r[0], 1.0 - r[1]],
                    };
                    return (p, nrm, [u + slide, v + 0.37 * slide]);
                } else if wrap {
                    let r = [size[c1] * 0.5, size[c2] * 0.5];
                    let circumference = TAU * ((r[0] * r[0] + r[1] * r[1]) * 0.5).sqrt();
                    let turns = (circumference / tile[1]).round().max(1.0);
                    let radial = (q[c1] - size[c1] * 0.5).hypot(q[c2] - size[c2] * 0.5);
                    // Unwrap relative to the triangle centre; axis points inherit it.
                    let a = if radial < 1e-6 {
                        mid_angle
                    } else {
                        let d = angle(q) - mid_angle;
                        mid_angle + d - TAU * (d / TAU).round()
                    };
                    // Negated so the outside reads unmirrored.
                    [q[axis] / tile[0], -a / TAU * turns]
                } else {
                    let grain = if facing == axis {
                        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                        if size[b] > size[a] { b } else { a }
                    } else {
                        axis
                    };
                    let [u, v] = planar(p, facing, n[facing] > 0.0, grain);
                    [u / tile[0], v / tile[1]]
                };
                (p, nrm, place(uv))
            })
        })
        .collect();
    rebuild(mesh, corners);
}

fn longest_abs(n: Vec3) -> usize {
    let a = n.map(f64::abs);
    // Slight bias keeps 45-degree chamfers on one consistent side.
    [1, 0, 2]
        .into_iter()
        .fold(1, |best, k| if a[k] > a[best] * 1.0001 { k } else { best })
}

/// Area-weighted texel density in pixels per metre, given the UV repeat.
pub fn texel_density(mesh: &RenderMesh, size_px: u32, repeat: [f64; 2]) -> f64 {
    let (mut uv, mut area) = (0.0, 0.0);
    for f in &mesh.faces {
        let [a, b, c] = f.map(|i| mesh.verts[i as usize]);
        area += len(cross(sub(b, a), sub(c, a)));
        let [a, b, c] = f.map(|i| mesh.uvs[i as usize]);
        uv += cross2(a, b, c).abs() * repeat[0] * repeat[1];
    }
    if area <= 0.0 {
        return 0.0;
    }
    (uv / area).sqrt() * size_px as f64 * 1000.0
}
