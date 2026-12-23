//! Generic parametric mesh construction: loft, shell, sweep tube, sphere and box,
//! with per-corner UVs, seam-safe normals, transforms and exact mirroring.
use crate::math::*;
use crate::surface::{LoftSurface, ShellSurface};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct RenderMesh {
    pub name: String,
    pub material: String,
    pub verts: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<[f64; 2]>,
    pub faces: Vec<[u32; 3]>,
}

impl RenderMesh {
    pub fn triangles(&self) -> usize {
        self.faces.len()
    }

    pub fn bounds(&self) -> Option<[f64; 6]> {
        if self.verts.is_empty() {
            return None;
        }
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in &self.verts {
            for k in 0..3 {
                b[k] = b[k].min(p[k]);
                b[k + 3] = b[k + 3].max(p[k]);
            }
        }
        Some(b)
    }

    pub fn transformed(&self, mat: Option<&Mat3>, translation: Vec3) -> RenderMesh {
        let xf = |p: Vec3| {
            let q = if let Some(m) = mat { mat_vec(*m, p) } else { p };
            add(q, translation)
        };
        let xfn = |n: Vec3| {
            let q = if let Some(m) = mat { mat_vec(*m, n) } else { n };
            unit(q)
        };
        RenderMesh {
            name: self.name.clone(),
            material: self.material.clone(),
            verts: self.verts.iter().map(|p| xf(*p)).collect(),
            normals: self.normals.iter().map(|n| xfn(*n)).collect(),
            uvs: self.uvs.clone(),
            faces: self.faces.clone(),
        }
    }

    pub fn mirrored_x(&self) -> RenderMesh {
        RenderMesh {
            name: self.name.clone(),
            material: self.material.clone(),
            verts: self.verts.iter().map(|p| [-p[0], p[1], p[2]]).collect(),
            normals: self.normals.iter().map(|n| [-n[0], n[1], n[2]]).collect(),
            uvs: self.uvs.clone(),
            faces: self.faces.iter().map(|f| [f[0], f[2], f[1]]).collect(),
        }
    }
}

pub type RawFace = (u32, u32, u32, [f64; 2], [f64; 2], [f64; 2]);

pub struct MeshPart {
    pub name: String,
    pub material: String,
    logical_pos: Vec<Vec3>,
    logical_nrm: Vec<Vec3>,
    raw_faces: Vec<RawFace>,
}

impl MeshPart {
    pub fn finalize(&self, uv_repeat: [f64; 2]) -> RenderMesh {
        let (ru, rv) = (uv_repeat[0], uv_repeat[1]);
        let mut key_to_v: HashMap<(u32, i64, i64), u32> = HashMap::new();
        let mut verts = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut faces = Vec::new();
        for &(a, b, c, ua, ub, uc) in &self.raw_faces {
            let mut tri = [0u32; 3];
            for (k, (lid, uv)) in [(a, ua), (b, ub), (c, uc)].into_iter().enumerate() {
                let u = uv[0] * ru;
                let v = uv[1] * rv;
                let key = (
                    lid,
                    (round_to(u, 6) * 1e6).round() as i64,
                    (round_to(v, 6) * 1e6).round() as i64,
                );
                let idx = match key_to_v.get(&key) {
                    Some(&idx) => idx,
                    None => {
                        let idx = verts.len() as u32;
                        key_to_v.insert(key, idx);
                        verts.push(self.logical_pos[lid as usize]);
                        normals.push(self.logical_nrm[lid as usize]);
                        uvs.push([u, v]);
                        idx
                    }
                };
                tri[k] = idx;
            }
            if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
                faces.push(tri);
            }
        }
        RenderMesh {
            name: self.name.clone(),
            material: self.material.clone(),
            verts,
            normals,
            uvs,
            faces,
        }
    }
}

pub struct LoftBuildSpec {
    pub sides: u32,
    pub levels: u32,
    pub top_lip: [f64; 2],
    pub bottom_lip: [f64; 2],
    pub start_deg: f64,
    pub caps: bool,
    pub rows_t: Option<Vec<f64>>,
}

pub fn mesh_loft(
    surf: &LoftSurface,
    build: &LoftBuildSpec,
    material: &str,
    name: &str,
) -> anyhow::Result<RenderMesh> {
    let top_inset = build.top_lip[0];
    let top_drop = build.top_lip[1];
    let bot_inset = build.bottom_lip[0];
    let bot_rise = build.bottom_lip[1];
    let low = bot_inset > 0.0 && bot_rise > 0.0;
    let high = top_inset > 0.0 && top_drop > 0.0;
    let levels = if let Some(rows) = &build.rows_t {
        anyhow::ensure!(rows.len() >= 2, "rows_t needs at least 2 rows");
        rows.len() as u32
    } else {
        build.levels
    };
    anyhow::ensure!(build.sides >= 3 && levels >= 2, "invalid loft sampling");
    let rings = levels + if low { 2 } else { 0 } + if high { 2 } else { 0 };
    let cols = build.sides;
    let inset = |p: Vec3, y: f64, amount: f64| -> Vec3 {
        if amount == 0.0 {
            return p;
        }
        let s = surf.base.section(y);
        let dz = p[2] - s[4];
        let ln = p[0].hypot(dz);
        let k = (ln - amount) / ln;
        [p[0] * k, y, s[4] + dz * k]
    };
    let mut pos: Vec<Vec3> = Vec::new();
    let mut nrm: Vec<Vec3> = Vec::new();
    let mut ring_centroid: Vec<Vec3> = Vec::new();
    for j in 0..rings {
        let mut acc = [0.0; 3];
        for i in 0..cols {
            let deg = wrap_deg(build.start_deg + 360.0 * i as f64 / cols as f64);
            let theta = rad(deg);
            let yb = surf.base.bottom_y(deg);
            let yt = surf.base.top_y(deg);
            let mut inner = false;
            let (y, p) = if low && j < 2 {
                inner = true;
                let y = yb + if j == 0 { bot_rise } else { bot_rise * 0.3 };
                let a = if j == 0 { bot_inset } else { bot_inset * 0.85 };
                (
                    y,
                    inset(surf.base.base(y.min(surf.base.y_max), theta), y, a),
                )
            } else if high && j >= rings - 2 {
                inner = true;
                let k = j - (rings - 2);
                let y = yt - if k == 0 { top_drop * 0.3 } else { top_drop };
                let a = if k == 0 { top_inset * 0.85 } else { top_inset };
                (
                    y,
                    inset(surf.base.base(y.max(surf.base.y_min), theta), y, a),
                )
            } else {
                let b = j - if low { 2 } else { 0 };
                let t = if let Some(rows) = &build.rows_t {
                    rows[b as usize]
                } else {
                    b as f64 / (levels - 1) as f64
                };
                let y = yb + (yt - yb) * t;
                (y, surf.base.base(y, theta))
            };
            let mut n = surf.base.normal(y, theta);
            if inner {
                n = mul(n, -1.0);
            }
            pos.push(p);
            nrm.push(n);
            acc[0] += p[0];
            acc[1] += p[1];
            acc[2] += p[2];
        }
        ring_centroid.push([
            acc[0] / cols as f64,
            acc[1] / cols as f64,
            acc[2] / cols as f64,
        ]);
    }
    let mut vring = vec![0.0];
    for j in 1..rings {
        vring.push(
            vring[j as usize - 1] + dist(ring_centroid[j as usize], ring_centroid[j as usize - 1]),
        );
    }
    let total_v = if *vring.last().unwrap() > 1e-9 {
        *vring.last().unwrap()
    } else {
        1.0
    };
    for v in &mut vring {
        *v /= total_v;
    }
    let vid = |j: u32, i: u32| ((j % rings) * cols + (i % cols)) as u32;
    let mut raw_faces = Vec::new();
    for j in 0..rings - 1 {
        let (v0, v1) = (vring[j as usize], vring[(j + 1) as usize]);
        for i in 0..cols {
            let i2 = i + 1;
            let (a, b, c, d) = (vid(j, i), vid(j, i2), vid(j + 1, i2), vid(j + 1, i));
            let (u0, u1) = (i as f64 / cols as f64, i2 as f64 / cols as f64);
            raw_faces.push((a, b, c, [u0, v0], [u1, v0], [u1, v1]));
            raw_faces.push((a, c, d, [u0, v0], [u1, v1], [u0, v1]));
        }
    }
    if build.caps {
        for (ring, upward) in [(0u32, false), (rings - 1, true)] {
            let cid = pos.len() as u32;
            let mut c = [0.0; 3];
            for i in 0..cols {
                let p = pos[(ring * cols + i) as usize];
                for k in 0..3 {
                    c[k] += p[k] / cols as f64;
                }
            }
            pos.push(c);
            nrm.push([0.0, if upward { 1.0 } else { -1.0 }, 0.0]);
            let v = if upward { 1.0 } else { 0.0 };
            for i in 0..cols {
                let a = ring * cols + i;
                let b = ring * cols + (i + 1) % cols;
                let ang_a = TAU * i as f64 / cols as f64;
                let ang_b = TAU * (i + 1) as f64 / cols as f64;
                let cu = |ang: f64| [0.5 + 0.42 * ang.cos(), v + 0.42 * ang.sin()];
                let center_uv = [0.5, v];
                if upward {
                    raw_faces.push((cid, a, b, center_uv, cu(ang_a), cu(ang_b)));
                } else {
                    raw_faces.push((cid, b, a, center_uv, cu(ang_b), cu(ang_a)));
                }
            }
        }
    }
    let part = MeshPart {
        name: name.to_string(),
        material: material.to_string(),
        logical_pos: pos,
        logical_nrm: nrm,
        raw_faces,
    };
    Ok(part.finalize([1.0, 1.0]))
}

#[allow(clippy::too_many_arguments)]
fn oriented_face(
    pos: &[Vec3],
    nrm: &[Vec3],
    faces: &mut Vec<RawFace>,
    a: u32,
    b: u32,
    c: u32,
    uva: [f64; 2],
    uvb: [f64; 2],
    uvc: [f64; 2],
) {
    let pa = pos[a as usize];
    let pb = pos[b as usize];
    let pc = pos[c as usize];
    let gn = cross(sub(pb, pa), sub(pc, pa));
    let an = add(add(nrm[a as usize], nrm[b as usize]), nrm[c as usize]);
    if dot(gn, an) < 0.0 {
        faces.push((a, c, b, uva, uvc, uvb));
    } else {
        faces.push((a, b, c, uva, uvb, uvc));
    }
}

#[allow(clippy::too_many_arguments)]
fn rim_dirs_for(
    surf: &ShellSurface,
    pos: &[Vec3],
    nrm: &[Vec3],
    loop_ids: &[u32],
    ring: bool,
    top: bool,
    sides: u32,
) -> Vec<Vec3> {
    let n = loop_ids.len();
    let p: Vec<Vec3> = loop_ids.iter().map(|&id| pos[id as usize]).collect();
    let nn: Vec<Vec3> = loop_ids.iter().map(|&id| nrm[id as usize]).collect();
    let mut tang = Vec::with_capacity(n);
    for k in 0..n {
        let prev = p[(k + n - 1) % n];
        let nxt = p[(k + 1) % n];
        let mut t = sub(nxt, prev);
        t = sub(t, mul(nn[k], dot(t, nn[k])));
        if dot(t, t) < 1e-12 {
            t = cross(nn[k], [0.0, 1.0, 0.0]);
        }
        tang.push(unit(t));
    }
    let mut w: Vec<Vec3> = (0..n).map(|k| unit(cross(nn[k], tang[k]))).collect();
    let sign = if ring {
        let mut score = 0.0;
        for k in 0..n {
            let th = surf.theta_at(k as f64 / sides as f64);
            let yb = surf.base.bottom_y(surf.deg_at(k as f64 / sides as f64));
            let yt = surf.base.top_y(surf.deg_at(k as f64 / sides as f64));
            let y0 = if top { yt } else { yb };
            let eps = 0.4;
            let mut wref = if top {
                sub(
                    surf.base.base(y0, th),
                    surf.base.base((y0 - eps).max(surf.base.y_min), th),
                )
            } else {
                sub(
                    surf.base.base(y0, th),
                    surf.base.base((y0 + eps).min(surf.base.y_max), th),
                )
            };
            wref = sub(wref, mul(nn[k], dot(wref, nn[k])));
            if dot(wref, wref) > 1e-12 {
                score += dot(w[k], unit(wref));
            }
        }
        if score >= 0.0 { 1.0 } else { -1.0 }
    } else {
        let mut cen = [0.0; 3];
        for q in &p {
            for j in 0..3 {
                cen[j] += q[j] / n as f64;
            }
        }
        let mut score = 0.0;
        for k in 0..n {
            score += dot(w[k], sub(p[k], cen));
        }
        if score >= 0.0 { 1.0 } else { -1.0 }
    };
    for out in &mut w {
        *out = mul(*out, sign);
    }
    w
}

#[allow(clippy::too_many_arguments)]
fn add_rim_for(
    pos: &mut Vec<Vec3>,
    nrm: &mut Vec<Vec3>,
    faces: &mut Vec<RawFace>,
    loop_ids: &[u32],
    dirs: &[Vec3],
    closed_loop: bool,
    thickness: f64,
    roll: f64,
    l_arc: f64,
    h_ref: f64,
) {
    let n = loop_ids.len();
    let edges = if closed_loop { n } else { n - 1 };
    let p: Vec<Vec3> = loop_ids.iter().map(|&id| pos[id as usize]).collect();
    let mut rv: Vec<Vec<u32>> = Vec::with_capacity(n);
    let mut vcum: Vec<Vec<f64>> = Vec::with_capacity(n);
    let off_n = [
        0.0,
        0.55 * roll,
        -0.5 * thickness,
        -(thickness + 0.45 * roll),
        -thickness,
    ];
    let off_d = [0.0, 0.5 * roll, roll, 0.5 * roll, 0.0];
    for k in 0..n {
        let pk = p[k];
        let nn = nrm[loop_ids[k] as usize];
        let dd = dirs[k];
        let hints = [
            unit(add(mul(nn, 0.85), mul(dd, 0.5))),
            unit(add(mul(nn, 0.55), mul(dd, 0.85))),
            dd,
            unit(add(mul(nn, -0.55), mul(dd, 0.85))),
            unit(add(mul(nn, -0.85), mul(dd, 0.5))),
        ];
        let q: Vec<Vec3> = (0..5)
            .map(|s| add(add(pk, mul(nn, off_n[s])), mul(dd, off_d[s])))
            .collect();
        let mut ids = Vec::with_capacity(5);
        for s in 0..5 {
            pos.push(q[s]);
            nrm.push(hints[s]);
            ids.push((pos.len() - 1) as u32);
        }
        rv.push(ids);
        let mut vc = vec![0.0];
        for s in 1..5 {
            vc.push(vc[s - 1] + dist(q[s], q[s - 1]));
        }
        vcum.push(vc.into_iter().map(|v| v / h_ref).collect());
    }
    let mut seg = Vec::with_capacity(edges);
    for k in 0..edges {
        seg.push(dist(p[k], p[(k + 1) % n]));
    }
    let mut ucum = vec![0.0];
    for k in 0..edges {
        ucum.push(ucum[k] + seg[k]);
    }
    let k0 = 0usize;
    let k2 = 1 % n;
    let pa = pos[rv[k0][1] as usize];
    let pb = pos[rv[k2][1] as usize];
    let pc = pos[rv[k2][2] as usize];
    let gn = cross(sub(pb, pa), sub(pc, pa));
    let an = add(
        add(nrm[rv[k0][1] as usize], nrm[rv[k2][1] as usize]),
        nrm[rv[k2][2] as usize],
    );
    let invert_v = dot(gn, an) < 0.0;
    for k in 0..edges {
        let k2 = (k + 1) % n;
        let (u0, u1) = (ucum[k] / l_arc, ucum[k + 1] / l_arc);
        for s in 0..4 {
            let (mut v0, mut v1) = (vcum[k][s], vcum[k][s + 1]);
            let (mut w0, mut w1) = (vcum[k2][s], vcum[k2][s + 1]);
            if invert_v {
                v0 = 1.0 - v0;
                v1 = 1.0 - v1;
                w0 = 1.0 - w0;
                w1 = 1.0 - w1;
            }
            let (a, b, c, d) = (rv[k][s], rv[k2][s], rv[k2][s + 1], rv[k][s + 1]);
            oriented_face(pos, nrm, faces, a, b, c, [u0, v0], [u1, w0], [u1, w1]);
            oriented_face(pos, nrm, faces, a, c, d, [u0, v0], [u1, w1], [u0, v1]);
        }
    }
}

pub fn mesh_shell(
    surf: &ShellSurface,
    sides: u32,
    levels: u32,
    rows_t: Option<&[f64]>,
    material: &str,
    name: &str,
) -> anyhow::Result<RenderMesh> {
    let levels = if let Some(rows) = rows_t {
        anyhow::ensure!(rows.len() >= 2, "rows_t needs at least 2 rows");
        rows.len() as u32
    } else {
        levels
    };
    anyhow::ensure!(sides >= 3 && levels >= 2, "invalid shell sampling");
    let closed = surf.closed;
    let cols = if closed { sides } else { sides + 1 };
    let thickness = surf.thickness;
    let roll = surf.roll;
    let mut pos: Vec<Vec3> = Vec::new();
    let mut nrm: Vec<Vec3> = Vec::new();
    let add_vertex = |pos: &mut Vec<Vec3>, nrm: &mut Vec<Vec3>, p: Vec3, n: Vec3| -> u32 {
        pos.push(p);
        nrm.push(n);
        (pos.len() - 1) as u32
    };
    let t_at = |j: u32| -> f64 {
        if let Some(rows) = rows_t {
            rows[j as usize]
        } else {
            j as f64 / (levels - 1) as f64
        }
    };
    let mut outer = vec![vec![0u32; cols as usize]; levels as usize];
    let mut inner = vec![vec![0u32; cols as usize]; levels as usize];
    for j in 0..levels {
        let t = t_at(j);
        for i in 0..cols {
            let cf = i as f64 / sides as f64;
            let theta = surf.theta_at(cf);
            let y = surf.boundary_at(cf, t);
            let p = surf.base.base(y, theta);
            let n = surf.base.normal(y, theta);
            outer[j as usize][i as usize] = add_vertex(&mut pos, &mut nrm, p, n);
            inner[j as usize][i as usize] =
                add_vertex(&mut pos, &mut nrm, sub(p, mul(n, thickness)), mul(n, -1.0));
        }
    }
    let cell_cols = if closed { cols } else { cols - 1 };
    let mid_row = levels / 2;
    let mut l_arc = 0.0;
    for i in 0..cell_cols {
        let i2 = (i + 1) % cols;
        l_arc += dist(
            pos[outer[mid_row as usize][i as usize] as usize],
            pos[outer[mid_row as usize][i2 as usize] as usize],
        );
    }
    let l_arc = l_arc.max(1.0);
    let mid_col = cols / 2;
    let mut h_ref = 0.0;
    for j in 0..levels - 1 {
        h_ref += dist(
            pos[outer[j as usize][mid_col as usize] as usize],
            pos[outer[(j + 1) as usize][mid_col as usize] as usize],
        );
    }
    let h_ref = h_ref.max(1.0);
    let mut faces: Vec<RawFace> = Vec::new();
    for j in 0..levels - 1 {
        let (v0, v1) = (t_at(j), t_at(j + 1));
        for i in 0..cell_cols {
            let i2 = if closed { (i + 1) % cols } else { i + 1 };
            let u0 = i as f64 / sides as f64;
            let u1 = (i + 1) as f64 / sides as f64;
            let a = outer[j as usize][i as usize];
            let b = outer[j as usize][i2 as usize];
            let c = outer[(j + 1) as usize][i2 as usize];
            let d = outer[(j + 1) as usize][i as usize];
            faces.push((a, b, c, [u0, v0], [u1, v0], [u1, v1]));
            faces.push((a, c, d, [u0, v0], [u1, v1], [u0, v1]));
            let ai = inner[j as usize][i as usize];
            let bi = inner[j as usize][i2 as usize];
            let ci = inner[(j + 1) as usize][i2 as usize];
            let di = inner[(j + 1) as usize][i as usize];
            let (u0i, u1i) = (1.0 - u0, 1.0 - u1);
            faces.push((ai, di, ci, [u0i, v0], [u0i, v1], [u1i, v1]));
            faces.push((ai, ci, bi, [u0i, v0], [u1i, v1], [u1i, v0]));
        }
    }

    if closed {
        let lo: Vec<u32> = (0..cols).map(|i| outer[0][i as usize]).collect();
        let hi: Vec<u32> = (0..cols)
            .map(|i| outer[(levels - 1) as usize][i as usize])
            .collect();
        let d_lo = rim_dirs_for(surf, &pos, &nrm, &lo, true, false, sides);
        add_rim_for(
            &mut pos, &mut nrm, &mut faces, &lo, &d_lo, true, thickness, roll, l_arc, h_ref,
        );
        if surf.base.top_cap {
            let top_pts: Vec<Vec3> = hi.iter().map(|&id| pos[id as usize]).collect();
            let mut c = [0.0; 3];
            for p in &top_pts {
                for k in 0..3 {
                    c[k] += p[k] / cols as f64;
                }
            }
            let apex = [
                c[0],
                c[1] + (7.0f64).min((3.0f64).max(thickness * 2.5)),
                c[2],
            ];
            let co = add_vertex(&mut pos, &mut nrm, apex, [0.0, 1.0, 0.0]);
            let ci = add_vertex(
                &mut pos,
                &mut nrm,
                [c[0], c[1] - 0.3, c[2]],
                [0.0, -1.0, 0.0],
            );
            for i in 0..cols {
                let i2 = (i + 1) % cols;
                let a0 = TAU * i as f64 / cols as f64;
                let a1 = TAU * (i + 1) as f64 / cols as f64;
                let uvc = [0.5, 0.5];
                let uva = [0.5 + 0.45 * a0.cos(), 0.5 + 0.45 * a0.sin()];
                let uvb = [0.5 + 0.45 * a1.cos(), 0.5 + 0.45 * a1.sin()];
                faces.push((co, hi[i as usize], hi[i2 as usize], uvc, uva, uvb));
                faces.push((
                    ci,
                    inner[(levels - 1) as usize][i2 as usize],
                    inner[(levels - 1) as usize][i as usize],
                    uvc,
                    uva,
                    uvb,
                ));
            }
        } else {
            let d_hi = rim_dirs_for(surf, &pos, &nrm, &hi, true, true, sides);
            add_rim_for(
                &mut pos, &mut nrm, &mut faces, &hi, &d_hi, true, thickness, roll, l_arc, h_ref,
            );
        }
    } else {
        let mut loop_ids: Vec<u32> = Vec::new();
        for i in 0..cols {
            loop_ids.push(outer[0][i as usize]);
        }
        for j in 1..levels {
            loop_ids.push(outer[j as usize][(cols - 1) as usize]);
        }
        for i in (0..cols - 1).rev() {
            loop_ids.push(outer[(levels - 1) as usize][i as usize]);
        }
        for j in (1..levels - 1).rev() {
            loop_ids.push(outer[j as usize][0]);
        }
        let dirs = rim_dirs_for(surf, &pos, &nrm, &loop_ids, false, false, sides);
        add_rim_for(
            &mut pos, &mut nrm, &mut faces, &loop_ids, &dirs, false, thickness, roll, l_arc, h_ref,
        );
    }
    let part = MeshPart {
        name: name.to_string(),
        material: material.to_string(),
        logical_pos: pos,
        logical_nrm: nrm,
        raw_faces: faces,
    };
    Ok(part.finalize([1.0, 1.0]))
}

pub fn tube(
    name: &str,
    material: &str,
    path: &[Vec3],
    radius: f64,
    sides: u32,
) -> anyhow::Result<Option<RenderMesh>> {
    let sides = sides.max(3);
    let mut pts: Vec<Vec3> = Vec::new();
    for p in path {
        if pts.last().is_none_or(|q| dist(*q, *p) > 1e-5) {
            pts.push(*p);
        }
    }
    let n = pts.len();
    if n < 2 {
        return Ok(None);
    }
    let mut tang = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            sub(pts[1], pts[0])
        } else if i == n - 1 {
            sub(pts[n - 1], pts[n - 2])
        } else {
            sub(pts[i + 1], pts[i - 1])
        };
        tang.push(unit(t));
    }
    let reference = if tang[0][1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = unit(cross(tang[0], reference));
    let v = unit(cross(tang[0], u));
    let mut frames = vec![(u, v)];
    for i in 1..n {
        let (tprev, tcur) = (tang[i - 1], tang[i]);
        let axis = cross(tprev, tcur);
        let s = dot(axis, axis).sqrt();
        let c = dot(tprev, tcur);
        let (mut up, vp) = frames[i - 1];
        let _ = vp;
        if s > 1e-8 {
            let k = mul(axis, 1.0 / s);
            let ang = s.atan2(c);
            up = add(
                add(mul(up, ang.cos()), mul(cross(k, up), ang.sin())),
                mul(k, dot(k, up) * (1.0 - ang.cos())),
            );
        }
        up = unit(sub(up, mul(tcur, dot(up, tcur))));
        let vp = unit(cross(tcur, up));
        frames.push((up, vp));
    }
    let mut cum = vec![0.0];
    for i in 1..n {
        cum.push(cum[i - 1] + dist(pts[i], pts[i - 1]));
    }
    let total = cum[n - 1].max(1e-9);
    let mut verts = Vec::new();
    let mut norms = Vec::new();
    let mut raw_faces = Vec::new();
    for i in 0..n {
        let (up, vp) = frames[i];
        for j in 0..sides + 1 {
            let a = TAU * (j % sides) as f64 / sides as f64;
            let d = add(mul(up, a.cos()), mul(vp, a.sin()));
            verts.push(add(pts[i], mul(d, radius)));
            norms.push(d);
        }
    }
    let vid = |i: usize, j: usize| (i * (sides as usize + 1) + j) as u32;
    let uv = |i: usize, j: usize| [cum[i] / total, j as f64 / sides as f64];
    for i in 0..n - 1 {
        for j in 0..sides as usize {
            let (a, b, c, d) = (vid(i, j), vid(i, j + 1), vid(i + 1, j + 1), vid(i + 1, j));
            raw_faces.push((a, b, c, uv(i, j), uv(i, j + 1), uv(i + 1, j + 1)));
            raw_faces.push((a, c, d, uv(i, j), uv(i + 1, j + 1), uv(i + 1, j)));
        }
    }
    let part = MeshPart {
        name: name.to_string(),
        material: material.to_string(),
        logical_pos: verts,
        logical_nrm: norms,
        raw_faces,
    };
    Ok(Some(part.finalize([1.0, 1.0])))
}

pub fn sphere(
    name: &str,
    material: &str,
    center: Vec3,
    radius: f64,
    seg: u32,
    rings: u32,
) -> RenderMesh {
    let seg = seg.max(3);
    let rings = rings.max(2);
    let mut verts = Vec::new();
    let mut norms = Vec::new();
    let mut raw_faces = Vec::new();
    for r in 0..=rings {
        let phi = std::f64::consts::PI * r as f64 / rings as f64;
        for s in 0..=seg {
            let a = TAU * s as f64 / seg as f64;
            let nx = phi.sin() * a.sin();
            let ny = phi.cos();
            let nz = phi.sin() * a.cos();
            verts.push([
                center[0] + nx * radius,
                center[1] + ny * radius,
                center[2] + nz * radius,
            ]);
            norms.push([nx, ny, nz]);
        }
    }
    let vid = |r: u32, s: u32| r * (seg + 1) + s;
    let uv = |r: u32, s: u32| [s as f64 / seg as f64, 1.0 - r as f64 / rings as f64];
    for r in 0..rings {
        for s in 0..seg {
            let (a, b, c, d) = (vid(r, s), vid(r, s + 1), vid(r + 1, s + 1), vid(r + 1, s));
            // Counter-clockwise outward winding for the (y-up, x=sin, z=cos)
            // sphere parametrization; normals are radial outward.
            if r == 0 {
                raw_faces.push((a, d, c, uv(r, s), uv(r + 1, s), uv(r + 1, s + 1)));
            } else if r == rings - 1 {
                raw_faces.push((a, c, b, uv(r, s), uv(r + 1, s + 1), uv(r, s + 1)));
            } else {
                raw_faces.push((a, c, b, uv(r, s), uv(r + 1, s + 1), uv(r, s + 1)));
                raw_faces.push((a, d, c, uv(r, s), uv(r + 1, s), uv(r + 1, s + 1)));
            }
        }
    }
    let part = MeshPart {
        name: name.to_string(),
        material: material.to_string(),
        logical_pos: verts,
        logical_nrm: norms,
        raw_faces,
    };
    let mut rm = part.finalize([1.0, 1.0]);
    let v = rm.verts.clone();
    rm.faces.retain(|f| {
        let cr = cross(
            sub(v[f[1] as usize], v[f[0] as usize]),
            sub(v[f[2] as usize], v[f[0] as usize]),
        );
        dot(cr, cr) > 1e-12
    });
    rm
}

pub fn box_mesh(
    name: &str,
    material: &str,
    center: Vec3,
    size: Vec3,
    rot_deg: Option<Vec3>,
) -> RenderMesh {
    let (sx, sy, sz) = (size[0] * 0.5, size[1] * 0.5, size[2] * 0.5);
    let faces_def: [[[f64; 3]; 4]; 6] = [
        [
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
        ],
        [
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ],
        [
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
        ],
        [
            [-1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
            [-1.0, -1.0, 1.0],
        ],
        [
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
        ],
        [
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
        ],
    ];
    let rmat = rot_deg.map(euler_matrix);
    let mut verts = Vec::new();
    let mut norms = Vec::new();
    let mut raw_faces = Vec::new();
    for corners in faces_def {
        let base = verts.len() as u32;
        let p0 = [corners[0][0] * sx, corners[0][1] * sy, corners[0][2] * sz];
        let p1 = [corners[1][0] * sx, corners[1][1] * sy, corners[1][2] * sz];
        let p2 = [corners[2][0] * sx, corners[2][1] * sy, corners[2][2] * sz];
        let n = unit(cross(sub(p1, p0), sub(p2, p0)));
        for co in corners {
            let mut p = [co[0] * sx, co[1] * sy, co[2] * sz];
            let mut nn = n;
            if let Some(m) = rmat {
                p = mat_vec(m, p);
                nn = mat_vec(m, n);
            }
            verts.push(add(center, p));
            norms.push(nn);
        }
        raw_faces.push((base, base + 1, base + 2, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]));
        raw_faces.push((base, base + 2, base + 3, [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]));
    }
    let part = MeshPart {
        name: name.to_string(),
        material: material.to_string(),
        logical_pos: verts,
        logical_nrm: norms,
        raw_faces,
    };
    part.finalize([1.0, 1.0])
}

/// Resample a 3D polyline by arc length into `count` points (inclusive ends).
fn resample_curve(points: &[Vec3], count: usize) -> anyhow::Result<Vec<Vec3>> {
    anyhow::ensure!(points.len() >= 2, "boundary curve needs at least 2 points");
    anyhow::ensure!(count >= 2, "boundary sampling needs at least 2 samples");
    let mut cum = vec![0.0_f64; points.len()];
    for i in 1..points.len() {
        cum[i] = cum[i - 1] + dist(points[i], points[i - 1]);
    }
    let total = *cum.last().unwrap_or(&0.0);
    anyhow::ensure!(total > 1e-9, "boundary curve has zero length");
    let mut out = Vec::with_capacity(count);
    let mut seg = 0usize;
    for i in 0..count {
        let target = total * i as f64 / (count - 1) as f64;
        while seg + 1 < points.len() - 1 && cum[seg + 1] < target {
            seg += 1;
        }
        let span = (cum[seg + 1] - cum[seg]).max(1e-12);
        let t = ((target - cum[seg]) / span).clamp(0.0, 1.0);
        out.push(lerp(points[seg], points[seg + 1], t));
    }
    Ok(out)
}

fn normalized_ts(count: usize, custom: Option<&[f64]>, what: &str) -> anyhow::Result<Vec<f64>> {
    let ts = match custom {
        Some(v) => {
            anyhow::ensure!(v.len() >= 2, "{what} needs at least 2 entries");
            anyhow::ensure!(v.iter().all(|t| t.is_finite()), "{what} must be finite");
            let mut out = v.to_vec();
            out[0] = 0.0;
            let last = out.len() - 1;
            out[last] = 1.0;
            anyhow::ensure!(
                out.windows(2).all(|w| w[1] > w[0]),
                "{what} must be strictly increasing"
            );
            out
        }
        None => (0..count)
            .map(|i| i as f64 / (count - 1).max(1) as f64)
            .collect(),
    };
    Ok(ts)
}

fn grid_surface_mesh(
    name: &str,
    material: &str,
    grid: &[Vec<Vec3>],
    us: &[f64],
    vs: &[f64],
    thickness: f64,
    normal_offset: f64,
) -> anyhow::Result<RenderMesh> {
    let rows = grid.len();
    anyhow::ensure!(rows >= 2, "surface grid needs at least 2 rows");
    let cols = grid[0].len();
    anyhow::ensure!(
        cols >= 2 && grid.iter().all(|r| r.len() == cols),
        "surface grid must be rectangular"
    );
    let mut normals = vec![vec![[0.0, 1.0, 0.0]; cols]; rows];
    for j in 0..rows {
        for i in 0..cols {
            let du = sub(grid[j][(i + 1).min(cols - 1)], grid[j][i.saturating_sub(1)]);
            let dv = sub(grid[(j + 1).min(rows - 1)][i], grid[j.saturating_sub(1)][i]);
            let n = cross(du, dv);
            normals[j][i] = if len(n) > 1e-12 {
                unit(n)
            } else {
                [0.0, 1.0, 0.0]
            };
        }
    }
    let thick = thickness.max(0.0);
    let mut verts = Vec::new();
    let mut nrms = Vec::new();
    let mut uvs = Vec::new();
    let mut faces = Vec::new();
    let outer_count = (rows * cols) as u32;
    for j in 0..rows {
        for i in 0..cols {
            verts.push(add(grid[j][i], mul(normals[j][i], normal_offset)));
            nrms.push(normals[j][i]);
            uvs.push([us[i], vs[j]]);
        }
    }
    let vid = |j: usize, i: usize| (j * cols + i) as u32;
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let a = vid(j, i);
            let b = vid(j, i + 1);
            let c = vid(j + 1, i + 1);
            let d = vid(j + 1, i);
            faces.push([a, b, c]);
            faces.push([a, c, d]);
        }
    }
    if thick > 1e-9 {
        for j in 0..rows {
            for i in 0..cols {
                let p = add(
                    sub(grid[j][i], mul(normals[j][i], thick)),
                    mul(normals[j][i], normal_offset),
                );
                verts.push(p);
                nrms.push(mul(normals[j][i], -1.0));
                uvs.push([us[i], vs[j]]);
            }
        }
        let inner = |j: usize, i: usize| outer_count + (j * cols + i) as u32;
        for j in 0..rows - 1 {
            for i in 0..cols - 1 {
                let a = inner(j, i);
                let b = inner(j, i + 1);
                let c = inner(j + 1, i + 1);
                let d = inner(j + 1, i);
                faces.push([a, c, b]);
                faces.push([a, d, c]);
            }
        }
        // Rim strips with dedicated non-degenerate UVs close the thickened panel.
        let mut add_quad_rim = |p0o: Vec3, p1o: Vec3, p0i: Vec3, p1i: Vec3| {
            let tangent = sub(p1o, p0o);
            let thick_vec = sub(p0i, p0o);
            let mut n = cross(tangent, thick_vec);
            n = if len(n) > 1e-12 {
                unit(n)
            } else {
                [0.0, 1.0, 0.0]
            };
            let base = verts.len() as u32;
            for (p, uv) in [
                (p0o, [0.0, 0.0]),
                (p1o, [1.0, 0.0]),
                (p1i, [1.0, 1.0]),
                (p0i, [0.0, 1.0]),
            ] {
                verts.push(p);
                nrms.push(n);
                uvs.push(uv);
            }
            faces.push([base, base + 1, base + 2]);
            faces.push([base, base + 2, base + 3]);
        };
        let po = |j: usize, i: usize| add(grid[j][i], mul(normals[j][i], normal_offset));
        let pi = |j: usize, i: usize| {
            add(
                sub(grid[j][i], mul(normals[j][i], thick)),
                mul(normals[j][i], normal_offset),
            )
        };
        for i in 0..cols - 1 {
            add_quad_rim(po(0, i), po(0, i + 1), pi(0, i), pi(0, i + 1));
            add_quad_rim(
                po(rows - 1, i),
                po(rows - 1, i + 1),
                pi(rows - 1, i),
                pi(rows - 1, i + 1),
            );
        }
        for j in 0..rows - 1 {
            add_quad_rim(po(j, 0), po(j + 1, 0), pi(j, 0), pi(j + 1, 0));
            add_quad_rim(
                po(j, cols - 1),
                po(j + 1, cols - 1),
                pi(j, cols - 1),
                pi(j + 1, cols - 1),
            );
        }
    }
    Ok(RenderMesh {
        name: name.to_string(),
        material: material.to_string(),
        verts,
        normals: nrms,
        uvs,
        faces,
    })
}

/// Boundary-controlled Coons patch from four independently defined 3D curves.
/// `bottom`/`top` run u=0..1; `left`/`right` run v=0..1.
pub struct CoonsBuildSpec<'a> {
    pub bottom: &'a [Vec3],
    pub top: &'a [Vec3],
    pub left: &'a [Vec3],
    pub right: &'a [Vec3],
    pub columns: usize,
    pub rows: usize,
    pub u_samples: Option<&'a [f64]>,
    pub v_samples: Option<&'a [f64]>,
    pub thickness: f64,
    pub offset: f64,
}

pub fn mesh_coons(spec: &CoonsBuildSpec, material: &str, name: &str) -> anyhow::Result<RenderMesh> {
    let us = normalized_ts(spec.columns, spec.u_samples, "coons u_samples")?;
    let vs = normalized_ts(spec.rows, spec.v_samples, "coons v_samples")?;
    let cols = us.len();
    let rows = vs.len();
    let bottom = resample_curve(spec.bottom, cols)?;
    let top = resample_curve(spec.top, cols)?;
    let left = resample_curve(spec.left, rows)?;
    let right = resample_curve(spec.right, rows)?;
    let p00 = left[0];
    let p10 = right[0];
    let p01 = left[rows - 1];
    let p11 = right[rows - 1];
    anyhow::ensure!(
        dist(bottom[0], p00) < 1e-3 && dist(bottom[cols - 1], p10) < 1e-3,
        "coons bottom curve must meet left/right at (0,0)/(1,0)"
    );
    anyhow::ensure!(
        dist(top[0], p01) < 1e-3 && dist(top[cols - 1], p11) < 1e-3,
        "coons top curve must meet left/right at (0,1)/(1,1)"
    );
    let mut grid = vec![vec![[0.0; 3]; cols]; rows];
    for j in 0..rows {
        let v = vs[j];
        for i in 0..cols {
            let u = us[i];
            let bl = lerp(bottom[i], top[i], v);
            let lr = lerp(left[j], right[j], u);
            let bil = add(
                add(mul(p00, (1.0 - u) * (1.0 - v)), mul(p10, u * (1.0 - v))),
                add(mul(p01, (1.0 - u) * v), mul(p11, u * v)),
            );
            grid[j][i] = sub(add(bl, lr), bil);
        }
    }
    grid_surface_mesh(name, material, &grid, &us, &vs, spec.thickness, spec.offset)
}

/// Irregular panel with independently shaped left/right longitudinal rails
/// (each rail runs from its top/waist end to its bottom/hem end).
pub struct RailPanelBuildSpec<'a> {
    pub left_edge: &'a [Vec3],
    pub right_edge: &'a [Vec3],
    pub columns: usize,
    pub rows: usize,
    pub u_samples: Option<&'a [f64]>,
    pub v_samples: Option<&'a [f64]>,
    pub thickness: f64,
    pub offset: f64,
    pub center_bulge: f64,
}

pub fn mesh_rail_panel(
    spec: &RailPanelBuildSpec,
    material: &str,
    name: &str,
) -> anyhow::Result<RenderMesh> {
    let us = normalized_ts(spec.columns, spec.u_samples, "rail_panel u_samples")?;
    let vs = normalized_ts(spec.rows, spec.v_samples, "rail_panel v_samples")?;
    let cols = us.len();
    let rows = vs.len();
    let left = resample_curve(spec.left_edge, rows)?;
    let right = resample_curve(spec.right_edge, rows)?;
    let mut grid = vec![vec![[0.0; 3]; cols]; rows];
    for j in 0..rows {
        let span = sub(right[j], left[j]);
        let along = unit(sub(
            if j == 0 {
                sub(left[1], left[0])
            } else if j == rows - 1 {
                sub(left[j], left[j - 1])
            } else {
                sub(left[j + 1], left[j - 1])
            },
            [0.0; 3],
        ));
        let across = unit(span);
        let mut normal = cross(along, across);
        if len(normal) < 1e-9 {
            normal = [0.0, 0.0, 1.0];
        } else {
            normal = unit(normal);
        }
        for i in 0..cols {
            let u = us[i];
            let mut p = lerp(left[j], right[j], u);
            if spec.center_bulge != 0.0 {
                let arch = (std::f64::consts::PI * u).sin();
                // center_bulge is an absolute millimetre offset at mid-span.
                p = add(p, mul(normal, spec.center_bulge * arch));
            }
            grid[j][i] = p;
        }
    }
    grid_surface_mesh(name, material, &grid, &us, &vs, spec.thickness, spec.offset)
}

/// Recompute smooth vertex normals from face winding.
pub fn recompute_normals(mesh: &mut RenderMesh) {
    let mut acc = vec![[0.0_f64; 3]; mesh.verts.len()];
    for f in &mesh.faces {
        let a = mesh.verts[f[0] as usize];
        let b = mesh.verts[f[1] as usize];
        let c = mesh.verts[f[2] as usize];
        let n = cross(sub(b, a), sub(c, a));
        for &idx in f {
            let p = &mut acc[idx as usize];
            p[0] += n[0];
            p[1] += n[1];
            p[2] += n[2];
        }
    }
    for (i, n) in acc.into_iter().enumerate() {
        mesh.normals[i] = unit(n);
    }
}
