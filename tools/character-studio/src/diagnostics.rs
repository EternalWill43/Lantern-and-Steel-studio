//! Rotation-aware deformation diagnostics (Phase D follow-up).
//!
//! A posed triangle normal pointing >90 degrees from its rest-pose normal in a
//! fixed world frame is not by itself an inversion: ordinary joint rotation can
//! do that. The local-rotation metric below compares the posed triangle normal
//! to the rest normal rotated by the triangle's blended local skin rotation.
//! Severe compression, stretch, degenerate area and body self-intersections
//! are reported separately.

use crate::assets::AssetPack;
use crate::rig::{FittedRig, RigSolve};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const SEVERE_COMPRESSION_AREA_RATIO: f64 = 0.10;
pub const SEVERE_STRETCH_AREA_RATIO: f64 = 2.50;
pub const SELF_INTERSECTION_CELL_M: f64 = 0.025;

#[derive(Clone, Debug, Serialize)]
pub struct DeformationDiagnostics {
    pub visible_triangle_count: usize,
    pub degenerate_triangles: usize,
    pub max_edge_stretch_ratio: f64,
    pub min_edge_stretch_ratio: f64,
    pub min_triangle_area_ratio: f64,
    pub max_triangle_area_ratio: f64,
    pub severe_compression_triangles: usize,
    pub severe_stretch_triangles: usize,
    /// Legacy/raw diagnostic: posed normal vs rest normal in fixed world frame.
    /// Includes legitimate rigid joint rotation; informational only.
    pub rest_frame_normal_gt90_triangles: usize,
    /// Corrected artifact metric: posed triangle normal opposite to the rest
    /// normal rotated by its local blended skin rotation.
    pub local_rotation_flipped_triangles: usize,
    pub body_triangle_count: usize,
    pub body_self_intersection_pairs: usize,
    pub thresholds: DeformationThresholds,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeformationThresholds {
    pub degenerate_area_epsilon_m2: f64,
    pub severe_compression_area_ratio_below: f64,
    pub severe_stretch_area_ratio_above: f64,
    pub self_intersection_cell_m: f64,
    pub local_flip_dot_below: f64,
}

fn rot_from_skin_matrix(m: DMat4) -> DQuat {
    let x = m.x_axis.truncate();
    let y = m.y_axis.truncate();
    let z = m.z_axis.truncate();
    let r = DMat3::from_cols(
        x.normalize_or_zero(),
        y.normalize_or_zero(),
        z.normalize_or_zero(),
    );
    DQuat::from_mat3(&r).normalize()
}

fn blend_quats(a: DQuat, b: DQuat, wa: f64, wb: f64) -> DQuat {
    let mut b_adj = b;
    if a.dot(b) < 0.0 {
        b_adj = -b;
    }
    let q = DQuat::from_xyzw(
        a.x * wa + b_adj.x * wb,
        a.y * wa + b_adj.y * wb,
        a.z * wa + b_adj.z * wb,
        a.w * wa + b_adj.w * wb,
    );
    if q.length_squared() > 1e-20 {
        q.normalize()
    } else {
        DQuat::IDENTITY
    }
}

pub fn analyze_deformation(
    pack: &AssetPack,
    fitted: &FittedRig,
    solve: &RigSolve,
    rest_positions: &[f32],
    posed_positions: &[f32],
) -> Result<DeformationDiagnostics, String> {
    let n = pack.base_positions.len();
    if rest_positions.len() != n * 3 || posed_positions.len() != n * 3 {
        return Err("position count mismatch in deformation diagnostics".into());
    }
    let skin_matrices: Vec<DMat4> = fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let joint_quats: Vec<DQuat> = skin_matrices
        .iter()
        .map(|m| rot_from_skin_matrix(*m))
        .collect();

    // Per-canonical-vertex blended local rotation.
    let mut vertex_rot = vec![DQuat::IDENTITY; n];
    for (vi, entries) in pack.rig.weights.iter().enumerate() {
        let mut q = DQuat::IDENTITY;
        let mut first = true;
        for &(jidx, w) in entries {
            let jq = joint_quats[jidx as usize];
            if first {
                q = jq;
                first = false;
            } else {
                q = blend_quats(q, jq, 1.0, w as f64);
            }
        }
        vertex_rot[vi] = q;
    }

    let at = |buf: &[f32], i: usize| -> DVec3 {
        DVec3::new(
            buf[i * 3] as f64,
            buf[i * 3 + 1] as f64,
            buf[i * 3 + 2] as f64,
        )
    };

    let mut max_edge = 1.0_f64;
    let mut min_edge = 1.0_f64;
    let mut min_area_ratio = f64::INFINITY;
    let mut max_area_ratio = 0.0_f64;
    let mut degenerate = 0usize;
    let mut severe_compression = 0usize;
    let mut severe_stretch = 0usize;
    let mut raw_gt90 = 0usize;
    let mut local_flips = 0usize;

    let mut body_tris = Vec::<(usize, usize, usize)>::new();
    let body_group = pack.groups.iter().position(|g| g == "body");
    let mut visible_count = 0usize;
    for tri in &pack.render.triangle_sources {
        let a = tri.corners[0].vertex as usize;
        let b = tri.corners[1].vertex as usize;
        let c = tri.corners[2].vertex as usize;
        visible_count += 1;
        let (ra, rb, rc) = (
            at(rest_positions, a),
            at(rest_positions, b),
            at(rest_positions, c),
        );
        let (pa, pb, pc) = (
            at(posed_positions, a),
            at(posed_positions, b),
            at(posed_positions, c),
        );
        let rn = (rb - ra).cross(rc - ra);
        let pn = (pb - pa).cross(pc - pa);
        let r_area2 = rn.length();
        let p_area2 = pn.length();
        if r_area2 < 1e-12 {
            continue;
        }
        let area_ratio = p_area2 / r_area2;
        if p_area2 < 1e-12 {
            degenerate += 1;
            continue;
        }
        min_area_ratio = min_area_ratio.min(area_ratio);
        max_area_ratio = max_area_ratio.max(area_ratio);
        if area_ratio < SEVERE_COMPRESSION_AREA_RATIO {
            severe_compression += 1;
        }
        if area_ratio > SEVERE_STRETCH_AREA_RATIO {
            severe_stretch += 1;
        }
        for (r0, r1, p0, p1) in [(ra, rb, pa, pb), (rb, rc, pb, pc), (rc, ra, pc, pa)] {
            let rl = (r1 - r0).length();
            if rl > 1e-10 {
                let ratio = (p1 - p0).length() / rl;
                max_edge = max_edge.max(ratio);
                min_edge = min_edge.min(ratio);
            }
        }
        let rn_unit = rn.normalize();
        let pn_unit = pn.normalize();
        if rn_unit.dot(pn_unit) < 0.0 {
            raw_gt90 += 1;
        }
        // Local triangle rotation = normalized average of vertex blended rotations.
        let mut q = vertex_rot[a];
        q = blend_quats(q, vertex_rot[b], 1.0, 1.0);
        q = blend_quats(q, vertex_rot[c], 1.0, 1.0);
        let expected_n = (q * rn_unit).normalize_or_zero();
        if expected_n.dot(pn_unit) < 0.0 {
            local_flips += 1;
        }
        if body_group == Some(tri.group_id as usize) {
            body_tris.push((a, b, c));
        }
    }
    if !min_area_ratio.is_finite() {
        min_area_ratio = 0.0;
        max_area_ratio = 0.0;
    }

    let self_intersections = if body_tris.is_empty() {
        0
    } else {
        count_body_self_intersections(posed_positions, &body_tris)
    };

    Ok(DeformationDiagnostics {
        visible_triangle_count: visible_count,
        degenerate_triangles: degenerate,
        max_edge_stretch_ratio: max_edge,
        min_edge_stretch_ratio: min_edge,
        min_triangle_area_ratio: min_area_ratio,
        max_triangle_area_ratio: max_area_ratio,
        severe_compression_triangles: severe_compression,
        severe_stretch_triangles: severe_stretch,
        rest_frame_normal_gt90_triangles: raw_gt90,
        local_rotation_flipped_triangles: local_flips,
        body_triangle_count: body_tris.len(),
        body_self_intersection_pairs: self_intersections,
        thresholds: DeformationThresholds {
            degenerate_area_epsilon_m2: 1e-24,
            severe_compression_area_ratio_below: SEVERE_COMPRESSION_AREA_RATIO,
            severe_stretch_area_ratio_above: SEVERE_STRETCH_AREA_RATIO,
            self_intersection_cell_m: SELF_INTERSECTION_CELL_M,
            local_flip_dot_below: 0.0,
        },
    })
}

fn keys_for_bbox(
    min: DVec3,
    max: DVec3,
    cell: f64,
    map: &mut HashMap<(i32, i32, i32), Vec<usize>>,
    tri_idx: usize,
) {
    let x0 = (min.x / cell).floor() as i32;
    let x1 = (max.x / cell).floor() as i32;
    let y0 = (min.y / cell).floor() as i32;
    let y1 = (max.y / cell).floor() as i32;
    let z0 = (min.z / cell).floor() as i32;
    let z1 = (max.z / cell).floor() as i32;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                map.entry((x, y, z)).or_default().push(tri_idx);
            }
        }
    }
}

fn point_in_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3, eps: f64) -> bool {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    d1 >= -eps && d2 >= -eps && d3 <= eps && d4 >= -eps && d5 <= eps && d6 <= eps
}

/// Segment (p0,p1) vs triangle (a,b,c); returns true on proper/near intersection.
fn segment_triangle(p0: DVec3, p1: DVec3, a: DVec3, b: DVec3, c: DVec3) -> bool {
    let dir = p1 - p0;
    let e1 = b - a;
    let e2 = c - a;
    let h = dir.cross(e2);
    let det = e1.dot(h);
    let eps = 1e-10;
    if det.abs() > eps {
        let inv = 1.0 / det;
        let s = p0 - a;
        let u = inv * s.dot(h);
        if u < -1e-9 || u > 1.0 + 1e-9 {
            return false;
        }
        let q = s.cross(e1);
        let v = inv * dir.dot(q);
        if v < -1e-9 || u + v > 1.0 + 1e-9 {
            return false;
        }
        let t = inv * e2.dot(q);
        (-1e-9..=1.0 + 1e-9).contains(&t)
    } else {
        // Parallel/coplanar: treat only actual in-plane segment-triangle contact.
        let n = e1.cross(e2);
        if (p0 - a).dot(n).abs() > 1e-8 || dir.cross(e1).length_squared() < 1e-16 {
            return false;
        }
        point_in_triangle(p0, a, b, c, 1e-9) || point_in_triangle(p1, a, b, c, 1e-9)
    }
}

fn triangle_triangle_intersect(a: DVec3, b: DVec3, c: DVec3, d: DVec3, e: DVec3, f: DVec3) -> bool {
    // Any proper edge crossing of either triangle through the other.
    for (p0, p1) in [(a, b), (b, c), (c, a)] {
        if segment_triangle(p0, p1, d, e, f) {
            return true;
        }
    }
    for (p0, p1) in [(d, e), (e, f), (f, d)] {
        if segment_triangle(p0, p1, a, b, c) {
            return true;
        }
    }
    false
}

fn count_body_self_intersections(positions: &[f32], tris: &[(usize, usize, usize)]) -> usize {
    let at = |i: usize| -> DVec3 {
        DVec3::new(
            positions[i * 3] as f64,
            positions[i * 3 + 1] as f64,
            positions[i * 3 + 2] as f64,
        )
    };
    let pts: Vec<[DVec3; 3]> = tris
        .iter()
        .map(|&(a, b, c)| [at(a), at(b), at(c)])
        .collect();
    let mut grid = HashMap::<(i32, i32, i32), Vec<usize>>::new();
    for (ti, p) in pts.iter().enumerate() {
        let min = p[0].min(p[1]).min(p[2]);
        let max = p[0].max(p[1]).max(p[2]);
        keys_for_bbox(min, max, SELF_INTERSECTION_CELL_M, &mut grid, ti);
    }
    let mut checked = HashSet::<(usize, usize)>::new();
    let mut count = 0usize;
    for cell_tris in grid.values() {
        if cell_tris.len() < 2 {
            continue;
        }
        for i in 0..cell_tris.len() {
            for j in (i + 1)..cell_tris.len() {
                let a_idx = cell_tris[i].min(cell_tris[j]);
                let b_idx = cell_tris[i].max(cell_tris[j]);
                if !checked.insert((a_idx, b_idx)) {
                    continue;
                }
                let ta = tris[a_idx];
                let tb = tris[b_idx];
                // Adjacent triangles sharing any vertex are expected to meet at edges.
                if ta.0 == tb.0
                    || ta.0 == tb.1
                    || ta.0 == tb.2
                    || ta.1 == tb.0
                    || ta.1 == tb.1
                    || ta.1 == tb.2
                    || ta.2 == tb.0
                    || ta.2 == tb.1
                    || ta.2 == tb.2
                {
                    continue;
                }
                let pa = pts[a_idx];
                let pb = pts[b_idx];
                let amin = pa[0].min(pa[1]).min(pa[2]);
                let amax = pa[0].max(pa[1]).max(pa[2]);
                let bmin = pb[0].min(pb[1]).min(pb[2]);
                let bmax = pb[0].max(pb[1]).max(pb[2]);
                if amin.x > bmax.x
                    || bmin.x > amax.x
                    || amin.y > bmax.y
                    || bmin.y > amax.y
                    || amin.z > bmax.z
                    || bmin.z > amax.z
                {
                    continue;
                }
                if triangle_triangle_intersect(pa[0], pa[1], pa[2], pb[0], pb[1], pb[2]) {
                    count += 1;
                }
            }
        }
    }
    count
}
