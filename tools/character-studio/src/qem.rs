//! Deterministic, bounded constrained quadric-error edge-collapse reduction.
//!
//! Operates on a canonical indexed triangle mesh, preserving face material
//! assignments and per-corner UVs. The canonical mesh/topology is never edited;
//! callers receive new vertex source maps so compatible morphs and skinning
//! weights can be regenerated on the derivative topology.

use glam::DVec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};

#[derive(Clone, Debug)]
pub struct QemInputFace {
    pub verts: [u32; 3],
    pub uvs: [[f32; 2]; 3],
    pub material: u8,
}

#[derive(Clone, Debug)]
pub struct QemInput {
    pub positions: Vec<[f64; 3]>,
    pub importance: Vec<f64>,
    pub locked: Vec<bool>,
    pub faces: Vec<QemInputFace>,
}

#[derive(Clone, Debug)]
pub struct QemOutputFace {
    pub verts: [u32; 3],
    pub uvs: [[f32; 2]; 3],
    pub material: u8,
}

#[derive(Clone, Debug)]
pub struct QemOutput {
    /// For each output vertex: normalized linear combination of input vertex ids.
    pub vertex_sources: Vec<Vec<(u32, f32)>>,
    pub faces: Vec<QemOutputFace>,
    pub initial_triangles: usize,
    pub final_triangles: usize,
    pub collapsed_edges: usize,
    pub locked_boundary_vertices: usize,
    pub locked_material_vertices: usize,
    pub stopped_early: bool,
}

type Quadric = [f64; 10];

fn quadric_add_plane(q: &mut Quadric, n: DVec3, d: f64, w: f64) {
    let (a, b, c) = (n.x, n.y, n.z);
    q[0] += w * a * a;
    q[1] += w * a * b;
    q[2] += w * a * c;
    q[3] += w * a * d;
    q[4] += w * b * b;
    q[5] += w * b * c;
    q[6] += w * b * d;
    q[7] += w * c * c;
    q[8] += w * c * d;
    q[9] += w * d * d;
}

fn quadric_sum(a: &Quadric, b: &Quadric) -> Quadric {
    let mut out = [0.0; 10];
    for i in 0..10 {
        out[i] = a[i] + b[i];
    }
    out
}

fn quadric_eval(q: &Quadric, p: DVec3) -> f64 {
    let (x, y, z) = (p.x, p.y, p.z);
    q[0] * x * x
        + 2.0 * q[1] * x * y
        + 2.0 * q[2] * x * z
        + 2.0 * q[3] * x
        + q[4] * y * y
        + 2.0 * q[5] * y * z
        + 2.0 * q[6] * y
        + q[7] * z * z
        + 2.0 * q[8] * z
        + q[9]
}

struct Vertex {
    pos: DVec3,
    sources: Vec<(u32, f32)>,
    quadric: Quadric,
    faces: Vec<usize>,
    active: bool,
    locked: bool,
    version: u32,
}

struct Face {
    v: [usize; 3],
    uvs: [[f32; 2]; 3],
    material: u8,
    normal: DVec3,
    area: f64,
    active: bool,
}

fn face_geometry(p0: DVec3, p1: DVec3, p2: DVec3) -> (DVec3, f64) {
    let n = (p1 - p0).cross(p2 - p0);
    let len = n.length();
    if len < 1e-18 {
        (DVec3::ZERO, 0.0)
    } else {
        (n / len, len * 0.5)
    }
}

fn merge_sources(a: &[(u32, f32)], wa: f64, b: &[(u32, f32)], wb: f64) -> Vec<(u32, f32)> {
    let mut map = BTreeMap::<u32, f64>::new();
    for &(id, w) in a {
        *map.entry(id).or_insert(0.0) += w as f64 * wa;
    }
    for &(id, w) in b {
        *map.entry(id).or_insert(0.0) += w as f64 * wb;
    }
    let total: f64 = map.values().sum();
    let mut out: Vec<(u32, f32)> = map
        .into_iter()
        .filter(|(_, w)| *w > 1e-6 * total.max(1e-12))
        .map(|(id, w)| (id, (w / total.max(1e-12)) as f32))
        .collect();
    let s: f32 = out.iter().map(|x| x.1).sum();
    if s > 0.0 {
        for x in &mut out {
            x.1 /= s;
        }
    }
    out
}

fn optimal_t(q: &Quadric, pu: DVec3, pv: DVec3) -> (f64, f64) {
    let e0 = quadric_eval(q, pu).max(0.0);
    let e1 = quadric_eval(q, pv).max(0.0);
    let em = quadric_eval(q, (pu + pv) * 0.5).max(0.0);
    let b = 4.0 * em - 3.0 * e0 - e1;
    let a = 2.0 * (e0 - 2.0 * em + e1);
    let mut best_t = 0.0;
    let mut best_e = e0;
    if e1 < best_e {
        best_t = 1.0;
        best_e = e1;
    }
    if a > 1e-18 {
        let t = (-b / (2.0 * a)).clamp(0.0, 1.0);
        let p = pu + (pv - pu) * t;
        let e = quadric_eval(q, p).max(0.0);
        if e < best_e {
            best_t = t;
            best_e = e;
        }
    }
    (best_t, best_e)
}

#[derive(Clone, Copy)]
struct EdgeEntry {
    cost: f64,
    u: usize,
    v: usize,
    vu: u32,
    vv: u32,
}

impl PartialEq for EdgeEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost
            && self.u == other.u
            && self.v == other.v
            && self.vu == other.vu
            && self.vv == other.vv
    }
}
impl Eq for EdgeEntry {}
impl PartialOrd for EdgeEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for EdgeEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is max-heap; reverse so smallest cost/ids pop first.
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.u.cmp(&self.u))
            .then_with(|| other.v.cmp(&self.v))
            .then_with(|| other.vu.cmp(&self.vu))
            .then_with(|| other.vv.cmp(&self.vv))
    }
}

fn quick_edge_cost(verts: &[Vertex], u: usize, v: usize) -> Option<f64> {
    if !verts[u].active || !verts[v].active {
        return None;
    }
    if verts[u].locked && verts[v].locked {
        return None;
    }
    let q = quadric_sum(&verts[u].quadric, &verts[v].quadric);
    let cost = if verts[u].locked {
        quadric_eval(&q, verts[u].pos)
    } else if verts[v].locked {
        quadric_eval(&q, verts[v].pos)
    } else {
        let (_, e) = optimal_t(&q, verts[u].pos, verts[v].pos);
        e
    };
    cost.is_finite().then_some(cost.max(0.0))
}

fn push_edge(
    heap: &mut BinaryHeap<EdgeEntry>,
    verts: &[Vertex],
    u: usize,
    v: usize,
    seen: Option<&mut BTreeSet<(usize, usize)>>,
) {
    let (a, b) = if u < v { (u, v) } else { (v, u) };
    if let Some(s) = seen {
        if !s.insert((a, b)) {
            return;
        }
    }
    if let Some(cost) = quick_edge_cost(verts, a, b) {
        heap.push(EdgeEntry {
            cost,
            u: a,
            v: b,
            vu: verts[a].version,
            vv: verts[b].version,
        });
    }
}

fn active_incident_faces(verts: &[Vertex], faces: &[Face], v: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for &fi in &verts[v].faces {
        if faces[fi].active {
            out.push(fi);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn neighbors(verts: &[Vertex], faces: &[Face], v: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for fi in active_incident_faces(verts, faces, v) {
        for &w in &faces[fi].v {
            if w != v {
                out.push(w);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

struct Candidate {
    survivor: usize,
    victim: usize,
    t: f64,
    pos: DVec3,
    affected: Vec<usize>,
    removed: Vec<usize>,
}

fn build_candidate(
    verts: &[Vertex],
    faces: &[Face],
    u: usize,
    v: usize,
    min_normal_dot: f64,
) -> Option<Candidate> {
    if u == v || !verts[u].active || !verts[v].active {
        return None;
    }
    if verts[u].locked && verts[v].locked {
        return None;
    }
    let fu = active_incident_faces(verts, faces, u);
    let fv = active_incident_faces(verts, faces, v);
    let mut shared = Vec::new();
    for &fi in &fu {
        if faces[fi].v.contains(&v) {
            shared.push(fi);
        }
    }
    if shared.is_empty() || shared.len() > 2 {
        return None;
    }
    // Manifold link condition: one-ring intersection must be exactly the
    // opposite vertices of the faces shared by the edge.
    let nu: BTreeSet<usize> = neighbors(verts, faces, u).into_iter().collect();
    let nv: BTreeSet<usize> = neighbors(verts, faces, v).into_iter().collect();
    let mut expected = BTreeSet::new();
    for &fi in &shared {
        for &w in &faces[fi].v {
            if w != u && w != v {
                expected.insert(w);
            }
        }
    }
    if expected.len() != shared.len() {
        return None;
    }
    let common: BTreeSet<usize> = nu.intersection(&nv).copied().collect();
    if common != expected {
        return None;
    }
    let q = quadric_sum(&verts[u].quadric, &verts[v].quadric);
    let (survivor, victim, t, pos) = if verts[u].locked {
        (u, v, 0.0, verts[u].pos)
    } else if verts[v].locked {
        (v, u, 1.0, verts[v].pos)
    } else {
        let (t, _) = optimal_t(&q, verts[u].pos, verts[v].pos);
        (u, v, t, verts[u].pos + (verts[v].pos - verts[u].pos) * t)
    };
    if !pos.is_finite() {
        return None;
    }
    let shared_set: BTreeSet<usize> = shared.iter().copied().collect();
    let mut affected_set = BTreeSet::new();
    for &fi in fu.iter().chain(fv.iter()) {
        if !shared_set.contains(&fi) {
            affected_set.insert(fi);
        }
    }
    let affected: Vec<usize> = affected_set.into_iter().collect();
    // Reject collapses that flip, fold or degenerate any affected triangle.
    for &fi in &affected {
        let f = &faces[fi];
        let mut p = [DVec3::ZERO; 3];
        for k in 0..3 {
            let vid = f.v[k];
            p[k] = if vid == survivor || vid == victim {
                pos
            } else {
                verts[vid].pos
            };
        }
        let (n, area) = face_geometry(p[0], p[1], p[2]);
        if area < 1e-12 {
            return None;
        }
        if f.area > 1e-16 && n.dot(f.normal) < min_normal_dot {
            return None;
        }
    }
    Some(Candidate {
        survivor,
        victim,
        t,
        pos,
        affected,
        removed: shared,
    })
}

/// Simplify a mesh to approximately `target_triangles` using constrained QEM
/// edge collapse. Locked boundary/material vertices remain fixed; UVs are
/// kept per surviving face corner; no collapse may invert or fold a face.
pub fn simplify(input: &QemInput, target_triangles: usize, min_normal_dot: f64) -> QemOutput {
    let n = input.positions.len();
    let mut verts: Vec<Vertex> = input
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex {
            pos: DVec3::new(p[0], p[1], p[2]),
            sources: vec![(i as u32, 1.0)],
            quadric: [0.0; 10],
            faces: Vec::new(),
            active: false,
            locked: input.locked.get(i).copied().unwrap_or(false),
            version: 0,
        })
        .collect();
    let mut faces: Vec<Face> = Vec::with_capacity(input.faces.len());
    let mut used = vec![false; n];
    let mut edge_counts = HashMap::<(usize, usize), usize>::new();
    let mut vertex_mats = vec![BTreeSet::<u8>::new(); n];
    for f in &input.faces {
        let ids = [
            f.verts[0] as usize,
            f.verts[1] as usize,
            f.verts[2] as usize,
        ];
        if ids.iter().any(|&i| i >= n) {
            continue;
        }
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }
        for &i in &ids {
            used[i] = true;
            vertex_mats[i].insert(f.material);
        }
        for k in 0..3 {
            let a = ids[k];
            let b = ids[(k + 1) % 3];
            let e = if a < b { (a, b) } else { (b, a) };
            *edge_counts.entry(e).or_insert(0) += 1;
        }
        let p0 = verts[ids[0]].pos;
        let p1 = verts[ids[1]].pos;
        let p2 = verts[ids[2]].pos;
        let (normal, area) = face_geometry(p0, p1, p2);
        let fi = faces.len();
        faces.push(Face {
            v: ids,
            uvs: f.uvs,
            material: f.material,
            normal,
            area,
            active: true,
        });
        for &i in &ids {
            verts[i].faces.push(fi);
        }
        if area > 1e-18 {
            let d = -normal.dot(p0);
            for &i in &ids {
                let imp = input
                    .importance
                    .get(i)
                    .copied()
                    .unwrap_or(1.0)
                    .clamp(0.05, 50.0);
                quadric_add_plane(&mut verts[i].quadric, normal, d, area * imp);
            }
        }
    }
    let mut locked_boundary_vertices = 0usize;
    let mut locked_material_vertices = 0usize;
    for i in 0..n {
        verts[i].active = used[i];
        if !used[i] {
            continue;
        }
        let mut boundary = false;
        for (&(a, b), &count) in &edge_counts {
            if count != 2 && (a == i || b == i) {
                boundary = true;
                break;
            }
        }
        if boundary {
            if !verts[i].locked {
                locked_boundary_vertices += 1;
            }
            verts[i].locked = true;
        }
        if vertex_mats[i].len() > 1 {
            if !verts[i].locked {
                locked_material_vertices += 1;
            }
            verts[i].locked = true;
        }
    }
    let mut active_faces = faces.len();
    let initial_triangles = active_faces;
    let mut heap = BinaryHeap::<EdgeEntry>::new();
    {
        let mut seen = BTreeSet::new();
        for f in &faces {
            for k in 0..3 {
                push_edge(&mut heap, &verts, f.v[k], f.v[(k + 1) % 3], Some(&mut seen));
            }
        }
    }
    let mut collapsed_edges = 0usize;
    let mut rebuilds = 0usize;
    while active_faces > target_triangles {
        let Some(entry) = heap.pop() else {
            if rebuilds >= 2 {
                break;
            }
            rebuilds += 1;
            let mut seen = BTreeSet::new();
            for f in &faces {
                if !f.active {
                    continue;
                }
                for k in 0..3 {
                    push_edge(&mut heap, &verts, f.v[k], f.v[(k + 1) % 3], Some(&mut seen));
                }
            }
            if heap.is_empty() {
                break;
            }
            continue;
        };
        let (u, v) = (entry.u, entry.v);
        if !verts[u].active
            || !verts[v].active
            || verts[u].version != entry.vu
            || verts[v].version != entry.vv
        {
            continue;
        }
        let Some(cand) = build_candidate(&verts, &faces, u, v, min_normal_dot) else {
            continue;
        };
        let survivor = cand.survivor;
        let victim = cand.victim;
        let old_survivor_sources = verts[survivor].sources.clone();
        let q = quadric_sum(&verts[survivor].quadric, &verts[victim].quadric);
        let new_sources = if verts[survivor].locked {
            old_survivor_sources
        } else if survivor == u {
            merge_sources(&verts[u].sources, 1.0 - cand.t, &verts[v].sources, cand.t)
        } else {
            merge_sources(&verts[v].sources, cand.t, &verts[u].sources, 1.0 - cand.t)
        };
        // Remove the shared faces.
        for &fi in &cand.removed {
            if faces[fi].active {
                faces[fi].active = false;
                active_faces -= 1;
            }
        }
        // Remap any other victim faces onto the survivor.
        for &fi in &cand.affected {
            let f = &mut faces[fi];
            if !f.active {
                continue;
            }
            for slot in &mut f.v {
                if *slot == victim {
                    *slot = survivor;
                }
            }
            if !verts[survivor].faces.contains(&fi) {
                verts[survivor].faces.push(fi);
            }
        }
        verts[survivor].pos = cand.pos;
        verts[survivor].sources = new_sources;
        verts[survivor].quadric = q;
        verts[survivor].version = verts[survivor].version.wrapping_add(1);
        verts[victim].active = false;
        verts[victim].version = verts[victim].version.wrapping_add(1);
        // Refresh cached normals/areas on affected surviving faces.
        for &fi in &cand.affected {
            let f = &mut faces[fi];
            if !f.active {
                continue;
            }
            let p0 = verts[f.v[0]].pos;
            let p1 = verts[f.v[1]].pos;
            let p2 = verts[f.v[2]].pos;
            let (normal, area) = face_geometry(p0, p1, p2);
            f.normal = normal;
            f.area = area;
        }
        collapsed_edges += 1;
        let nbrs = neighbors(&verts, &faces, survivor);
        for w in nbrs {
            if w != survivor && verts[w].active {
                push_edge(&mut heap, &verts, survivor, w, None);
            }
        }
    }
    // Compact surviving vertices referenced by active faces.
    let mut alive = BTreeMap::<usize, u32>::new();
    for f in &faces {
        if !f.active {
            continue;
        }
        for &vid in &f.v {
            alive.entry(vid).or_insert(0);
        }
    }
    let mut vertex_sources = Vec::with_capacity(alive.len());
    for (next, (vid, slot)) in alive.iter_mut().enumerate() {
        *slot = next as u32;
        let mut src = verts[*vid].sources.clone();
        let total: f32 = src.iter().map(|x| x.1).sum();
        if total > 1e-12 {
            for x in &mut src {
                x.1 /= total;
            }
        }
        vertex_sources.push(src);
    }
    let mut out_faces = Vec::with_capacity(active_faces);
    for f in &faces {
        if !f.active {
            continue;
        }
        let Some(&a) = alive.get(&f.v[0]) else {
            continue;
        };
        let Some(&b) = alive.get(&f.v[1]) else {
            continue;
        };
        let Some(&c) = alive.get(&f.v[2]) else {
            continue;
        };
        if a == b || b == c || a == c {
            continue;
        }
        out_faces.push(QemOutputFace {
            verts: [a, b, c],
            uvs: f.uvs,
            material: f.material,
        });
    }
    let final_triangles = out_faces.len();
    QemOutput {
        vertex_sources,
        faces: out_faces,
        initial_triangles,
        final_triangles,
        collapsed_edges,
        locked_boundary_vertices,
        locked_material_vertices,
        stopped_early: final_triangles > target_triangles,
    }
}
