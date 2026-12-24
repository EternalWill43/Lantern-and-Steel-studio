//! Optional evaluated-body surface context and surface-aware operations.
//!
//! This module lets recipes construct geometry against the actual selected
//! evaluated body surface (positions/normals/skin triangles/LAS66 weights)
//! instead of only measurement approximations. Existing measurement-only
//! recipes remain unchanged; operations in this module require a supplied
//! `BodySurfaceContext`.
use crate::math::*;
use crate::measurements::Measurements;
use crate::mesh::RenderMesh;
use crate::recipe::{FittingSpec, SurfaceConformingStripSpec};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

pub const BODY_SURFACE_SCHEMA_VERSION: u32 = 1;

pub type VertexWeightList = Vec<(String, f64)>;
pub type MeshInheritedWeights = Vec<VertexWeightList>;

pub const SEMANTIC_ANCHORS: &[&str] = &[
    "left_upper_bust",
    "right_upper_bust",
    "left_shoulder_top",
    "right_shoulder_top",
    "left_upper_back",
    "right_upper_back",
    "upper_bust_L",
    "upper_bust_R",
    "shoulder_top_L",
    "shoulder_top_R",
    "upper_back_L",
    "upper_back_R",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BodySurfaceContext {
    pub schema_version: u32,
    pub asset_pack: String,
    pub topology_sha256: String,
    pub body_hash: String,
    pub source: String,
    /// Canonical evaluated body positions in assetgen mm frame.
    pub positions_mm: Vec<Vec3>,
    /// Canonical evaluated smooth outward vertex normals in assetgen frame.
    pub normals_mm: Vec<Vec3>,
    /// Visible evaluated skin surface triangles (canonical vertex indices).
    pub skin_faces: Vec<[u32; 3]>,
    /// Canonical LAS66 joint names matching weight indices.
    pub joint_names: Vec<String>,
    /// Per-canonical-vertex skin weights (top4, normalized) indexing joint_names.
    pub weights: Vec<Vec<(u16, f32)>>,
    /// Evaluated helper/surface landmarks in assetgen mm frame.
    #[serde(default)]
    pub landmarks_mm: BTreeMap<String, Vec3>,
}

impl BodySurfaceContext {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == BODY_SURFACE_SCHEMA_VERSION,
            "unsupported body surface schema version {}",
            self.schema_version
        );
        ensure!(
            !self.positions_mm.is_empty(),
            "body surface has no positions"
        );
        ensure!(
            self.positions_mm.len() == self.normals_mm.len(),
            "body surface positions/normals length mismatch"
        );
        ensure!(
            self.positions_mm
                .iter()
                .all(|p| p.iter().all(|v| v.is_finite())),
            "body surface has non-finite positions"
        );
        ensure!(
            self.normals_mm
                .iter()
                .all(|n| n.iter().all(|v| v.is_finite())),
            "body surface has non-finite normals"
        );
        ensure!(
            !self.skin_faces.is_empty(),
            "body surface has no skin triangles"
        );
        let n = self.positions_mm.len() as u32;
        for f in &self.skin_faces {
            ensure!(
                f.iter().all(|&i| i < n),
                "body surface skin face index out of range"
            );
        }
        if !self.weights.is_empty() {
            ensure!(
                self.weights.len() == self.positions_mm.len(),
                "body surface weight count mismatch"
            );
            for (vi, entries) in self.weights.iter().enumerate() {
                let mut sum = 0.0_f64;
                for &(j, w) in entries {
                    ensure!(
                        (j as usize) < self.joint_names.len(),
                        "body surface vertex {vi} weight joint index {j} out of range"
                    );
                    ensure!(
                        w.is_finite() && w >= 0.0,
                        "invalid body weight at vertex {vi}"
                    );
                    sum += w as f64;
                }
                ensure!(
                    entries.is_empty() || (sum - 1.0).abs() < 1e-3,
                    "body surface vertex {vi} weights not normalized (sum {sum})"
                );
            }
        }
        Ok(())
    }

    pub fn metadata(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "asset_pack": self.asset_pack,
            "topology_sha256": self.topology_sha256,
            "body_hash": self.body_hash,
            "source": self.source,
            "units": "mm",
            "canonical_vertex_count": self.positions_mm.len(),
            "skin_triangle_count": self.skin_faces.len(),
            "joint_count": self.joint_names.len(),
            "landmark_count": self.landmarks_mm.len(),
        })
    }
}

#[derive(Clone, Copy)]
struct Tri {
    min: Vec3,
    max: Vec3,
    centroid: Vec3,
}

impl Tri {
    fn new(p: [Vec3; 3]) -> Self {
        Self {
            min: std::array::from_fn(|k| p[0][k].min(p[1][k]).min(p[2][k])),
            max: std::array::from_fn(|k| p[0][k].max(p[1][k]).max(p[2][k])),
            centroid: std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.),
        }
    }
}

#[derive(Clone, Copy)]
struct BvhNode {
    min: Vec3,
    max: Vec3,
    left: Option<usize>,
    right: Option<usize>,
    start: usize,
    end: usize,
}

pub(crate) struct SurfaceBvh {
    faces: Arc<[[u32; 3]]>,
    /// Face at each leaf slot.
    order: Arc<[usize]>,
    /// Corners in the same order, so a leaf reads consecutive memory.
    corners: Vec<[Vec3; 3]>,
    /// Parents come before their children.
    nodes: Vec<BvhNode>,
}

fn corners(faces: &[[u32; 3]], order: &[usize], positions: &[Vec3]) -> Vec<[Vec3; 3]> {
    let corner = |&f: &usize| faces[f].map(|v| positions[v as usize]);
    order.iter().map(corner).collect()
}

impl SurfaceBvh {
    pub(crate) fn build(faces: &[[u32; 3]], positions: &[Vec3]) -> Self {
        let tris: Vec<Tri> = faces
            .iter()
            .map(|f| Tri::new(f.map(|v| positions[v as usize])))
            .collect();
        let mut order: Vec<usize> = (0..tris.len()).collect();
        let mut nodes = Vec::new();
        if !tris.is_empty() {
            Self::build_node(&tris, &mut order, &mut nodes, 0);
        }
        Self {
            corners: corners(faces, &order, positions),
            faces: faces.into(),
            order: order.into(),
            nodes,
        }
    }

    /// The same tree around moved vertices. Far cheaper than a new one, and as
    /// good while neighbouring faces stay neighbours.
    pub(crate) fn refit(&self, positions: &[Vec3]) -> Self {
        let corners = corners(&self.faces, &self.order, positions);
        let mut nodes = self.nodes.clone();
        for i in (0..nodes.len()).rev() {
            let n = nodes[i];
            let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            let mut grow = |lo: &Vec3, hi: &Vec3| {
                for k in 0..3 {
                    min[k] = min[k].min(lo[k]);
                    max[k] = max[k].max(hi[k]);
                }
            };
            if let (Some(l), Some(r)) = (n.left, n.right) {
                grow(&nodes[l].min, &nodes[l].max);
                grow(&nodes[r].min, &nodes[r].max);
            } else {
                for p in corners[n.start..n.end].iter().flatten() {
                    grow(p, p);
                }
            }
            (nodes[i].min, nodes[i].max) = (min, max);
        }
        Self {
            faces: self.faces.clone(),
            order: self.order.clone(),
            corners,
            nodes,
        }
    }

    fn build_node(
        tris: &[Tri],
        order: &mut [usize],
        nodes: &mut Vec<BvhNode>,
        start: usize,
    ) -> usize {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut cmin = [f64::INFINITY; 3];
        let mut cmax = [f64::NEG_INFINITY; 3];
        for &ti in order.iter() {
            let t = &tris[ti];
            for k in 0..3 {
                min[k] = min[k].min(t.min[k]);
                max[k] = max[k].max(t.max[k]);
                cmin[k] = cmin[k].min(t.centroid[k]);
                cmax[k] = cmax[k].max(t.centroid[k]);
            }
        }
        let idx = nodes.len();
        nodes.push(BvhNode {
            min,
            max,
            left: None,
            right: None,
            start,
            end: start + order.len(),
        });
        if order.len() <= 8 {
            return idx;
        }
        let spans = [cmax[0] - cmin[0], cmax[1] - cmin[1], cmax[2] - cmin[2]];
        let axis = if spans[0] >= spans[1] && spans[0] >= spans[2] {
            0
        } else if spans[1] >= spans[2] {
            1
        } else {
            2
        };
        let mid = order.len() / 2;
        order.select_nth_unstable_by(mid, |&a, &b| {
            tris[a].centroid[axis]
                .partial_cmp(&tris[b].centroid[axis])
                .unwrap_or(Ordering::Equal)
                .then(a.cmp(&b))
        });
        let (below, above) = order.split_at_mut(mid);
        let left = Self::build_node(tris, below, nodes, start);
        let right = Self::build_node(tris, above, nodes, start + mid);
        nodes[idx].left = Some(left);
        nodes[idx].right = Some(right);
        idx
    }

    fn bbox_dist2(p: Vec3, min: Vec3, max: Vec3) -> f64 {
        let mut d = 0.0_f64;
        for k in 0..3 {
            if p[k] < min[k] {
                d += (min[k] - p[k]).powi(2);
            } else if p[k] > max[k] {
                d += (p[k] - max[k]).powi(2);
            }
        }
        d
    }

    pub(crate) fn nearest(&self, p: Vec3) -> Option<(usize, Vec3, [f64; 3], f64)> {
        self.nearest_within(p, f64::INFINITY)
    }

    /// The nearest triangle, unless all lie farther than the square root of
    /// `limit2`.
    pub(crate) fn nearest_within(
        &self,
        p: Vec3,
        limit2: f64,
    ) -> Option<(usize, Vec3, [f64; 3], f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best: Option<(usize, Vec3, [f64; 3], f64)> = None;
        // Nodes split at the median, so 64 pending ones cover any mesh.
        let mut stack = [(0usize, 0.); 64];
        stack[0].1 = Self::bbox_dist2(p, self.nodes[0].min, self.nodes[0].max);
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (ni, d2) = stack[top];
            if d2 > best.map_or(limit2, |b| b.3) {
                continue;
            }
            let node = &self.nodes[ni];
            if let (Some(l), Some(r)) = (node.left, node.right) {
                let dl = Self::bbox_dist2(p, self.nodes[l].min, self.nodes[l].max);
                let dr = Self::bbox_dist2(p, self.nodes[r].min, self.nodes[r].max);
                let pair = if dl <= dr {
                    [(r, dr), (l, dl)]
                } else {
                    [(l, dl), (r, dr)]
                };
                stack[top..top + 2].copy_from_slice(&pair);
                top += 2;
            } else {
                for i in node.start..node.end {
                    let [a, b, c] = self.corners[i];
                    let (q, bary) = closest_point_on_triangle(p, a, b, c);
                    let d2 = dot(sub(p, q), sub(p, q));
                    if best.map_or(d2 <= limit2, |b| d2 < b.3) {
                        best = Some((self.order[i], q, bary, d2));
                    }
                }
            }
        }
        best
    }

    /// Visit every triangle a ray crosses beyond `t > 0`, in no particular
    /// order, with its distance and whether the ray leaves through it.
    pub(crate) fn crossings(&self, o: Vec3, d: Vec3, mut visit: impl FnMut(f64, bool)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            let (mut near, mut far) = (0.0_f64, f64::INFINITY);
            for k in 0..3 {
                if d[k].abs() < 1e-12 {
                    if o[k] < node.min[k] || o[k] > node.max[k] {
                        far = -1.;
                    }
                    continue;
                }
                let (a, b) = ((node.min[k] - o[k]) / d[k], (node.max[k] - o[k]) / d[k]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            if near > far {
                continue;
            }
            if let (Some(l), Some(r)) = (node.left, node.right) {
                stack.extend([l, r]);
                continue;
            }
            for &[a, b, c] in &self.corners[node.start..node.end] {
                let (e, f) = (sub(b, a), sub(c, a));
                let h = cross(d, f);
                let det = dot(e, h);
                if det.abs() < 1e-12 {
                    continue;
                }
                let rel = sub(o, a);
                let u = dot(rel, h) / det;
                let q = cross(rel, e);
                let v = dot(d, q) / det;
                let t = dot(f, q) / det;
                if u >= 0. && v >= 0. && u + v <= 1. && t > 0. {
                    visit(t, dot(d, cross(e, f)) > 0.);
                }
            }
        }
    }
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, [f64; 3]) {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-18);
        return (add(a, mul(ab, v)), [1.0 - v, v, 0.0]);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-18);
        return (add(a, mul(ac, w)), [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-18);
        return (add(b, mul(sub(c, b), w)), [0.0, 1.0 - w, w]);
    }
    let denom = (va + vb + vc).max(1e-18);
    let v = vb / denom;
    let w = vc / denom;
    (
        add(add(a, mul(ab, v)), mul(ac, w)),
        [(1.0 - v - w).max(0.0), v.max(0.0), w.max(0.0)],
    )
}

#[derive(Clone, Debug)]
pub struct SurfaceHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub triangle: usize,
    pub barycentric: [f64; 3],
    pub face_vertices: [u32; 3],
    pub distance: f64,
}

pub struct BodySurfaceIndex<'a> {
    pub context: &'a BodySurfaceContext,
    bvh: SurfaceBvh,
    compact_of_canonical: BTreeMap<u32, usize>,
    compact_positions: Vec<Vec3>,
    adjacency: Vec<Vec<(usize, f64)>>,
    prepared_anchors: BTreeMap<String, Vec3>,
}

struct HeapState {
    dist: f64,
    node: usize,
}
impl PartialEq for HeapState {
    fn eq(&self, other: &Self) -> bool {
        self.dist.total_cmp(&other.dist) == Ordering::Equal && self.node == other.node
    }
}
impl Eq for HeapState {}
impl Ord for HeapState {
    fn cmp(&self, other: &Self) -> Ordering {
        // min-heap by distance
        other
            .dist
            .total_cmp(&self.dist)
            .then_with(|| other.node.cmp(&self.node))
    }
}
impl PartialOrd for HeapState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> BodySurfaceIndex<'a> {
    pub fn new(context: &'a BodySurfaceContext, measurements: &Measurements) -> Result<Self> {
        context.validate()?;
        let bvh = SurfaceBvh::build(&context.skin_faces, &context.positions_mm);
        let mut compact_of_canonical = BTreeMap::new();
        let mut compact_canonical = Vec::new();
        for f in &context.skin_faces {
            for &cv in f {
                compact_of_canonical.entry(cv).or_insert_with(|| {
                    let idx = compact_canonical.len();
                    compact_canonical.push(cv);
                    idx
                });
            }
        }
        let compact_positions: Vec<Vec3> = compact_canonical
            .iter()
            .map(|&cv| context.positions_mm[cv as usize])
            .collect();
        let mut adjacency: Vec<Vec<(usize, f64)>> = vec![Vec::new(); compact_canonical.len()];
        for f in &context.skin_faces {
            let ids = [
                compact_of_canonical[&f[0]],
                compact_of_canonical[&f[1]],
                compact_of_canonical[&f[2]],
            ];
            for (a, b) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
                if a == b {
                    continue;
                }
                let w = dist(compact_positions[a], compact_positions[b]);
                adjacency[a].push((b, w));
                adjacency[b].push((a, w));
            }
        }
        for list in &mut adjacency {
            list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            list.dedup_by(|a, b| a.0 == b.0);
        }
        let mut prepared_anchors = BTreeMap::new();
        let mut index = Self {
            context,
            bvh,
            compact_of_canonical,
            compact_positions,
            adjacency,
            prepared_anchors: BTreeMap::new(),
        };
        // Precompute semantic anchors for deterministic validation/reporting.
        for name in SEMANTIC_ANCHORS {
            if let Ok(target) = index.semantic_target(name, measurements) {
                if let Some(hit) = index.nearest_hit(target) {
                    prepared_anchors.insert((*name).to_string(), hit.point);
                }
            }
        }
        index.prepared_anchors = prepared_anchors;
        Ok(index)
    }

    pub fn nearest_hit(&self, p: Vec3) -> Option<SurfaceHit> {
        self.hit_in(&self.bvh, p)
    }

    /// As `nearest_hit`, restricted to a subset of this body's skin.
    pub(crate) fn hit_in(&self, bvh: &SurfaceBvh, p: Vec3) -> Option<SurfaceHit> {
        let (ti, point, bary, d2) = bvh.nearest(p)?;
        let face_vertices = bvh.faces[ti];
        let mut n = [0.0_f64; 3];
        for k in 0..3 {
            let cv = face_vertices[k] as usize;
            let vn = self
                .context
                .normals_mm
                .get(cv)
                .copied()
                .unwrap_or([0.0, 1.0, 0.0]);
            n = add(n, mul(vn, bary[k]));
        }
        let mut normal = if len(n) > 1e-9 {
            unit(n)
        } else {
            let p = face_vertices.map(|v| self.context.positions_mm[v as usize]);
            let fnrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            unit(fnrm)
        };
        // Orient the normal consistently with the stored body vertex normals.
        if len(n) > 1e-9 && dot(normal, n) < 0.0 {
            normal = mul(normal, -1.0);
        }
        Some(SurfaceHit {
            point,
            normal,
            triangle: ti,
            barycentric: bary,
            face_vertices,
            distance: d2.sqrt(),
        })
    }

    pub fn nearest_point(&self, target: Vec3) -> Option<Vec3> {
        self.nearest_hit(target).map(|h| h.point)
    }

    fn anchor_target(&self, name: &str, measurements: &Measurements) -> Result<Vec3> {
        let lower = name.trim().to_ascii_lowercase();
        if let Some(p) = self.context.landmarks_mm.get(name) {
            return Ok(*p);
        }
        if let Some(p) = self
            .context
            .landmarks_mm
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| *v)
        {
            return Ok(p);
        }
        if let Some(p) = self.prepared_anchors.get(&lower) {
            return Ok(*p);
        }
        self.semantic_target(&lower, measurements)
    }

    fn semantic_target(&self, name: &str, measurements: &Measurements) -> Result<Vec3> {
        let left_joint = measurements
            .joints
            .get("mixamorig:LeftArm")
            .copied()
            .or_else(|| self.context.landmarks_mm.get("shoulder_L").copied())
            .context("cannot resolve left shoulder joint/anchor")?;
        let right_joint = measurements
            .joints
            .get("mixamorig:RightArm")
            .copied()
            .or_else(|| self.context.landmarks_mm.get("shoulder_R").copied())
            .context("cannot resolve right shoulder joint/anchor")?;
        let width = (left_joint[0] - right_joint[0]).abs().max(100.0);
        let shoulder_y = 0.5 * (left_joint[1] + right_joint[1]);
        let (kind, sign) = match name {
            "left_upper_bust" | "upper_bust_L" => ("upper_bust", 1.0),
            "right_upper_bust" | "upper_bust_R" => ("upper_bust", -1.0),
            "left_shoulder_top" | "shoulder_top_L" => ("shoulder_top", 1.0),
            "right_shoulder_top" | "shoulder_top_R" => ("shoulder_top", -1.0),
            "left_upper_back" | "upper_back_L" => ("upper_back", 1.0),
            "right_upper_back" | "upper_back_R" => ("upper_back", -1.0),
            _ => {
                bail!(
                    "unknown surface anchor '{name}'; supported semantic anchors: {} or canonical helper landmarks supplied by the body context",
                    SEMANTIC_ANCHORS.join(", ")
                );
            }
        };
        Ok(match kind {
            "upper_bust" => [sign * width * 0.26, shoulder_y - 25.0, 600.0],
            "upper_back" => [sign * width * 0.28, shoulder_y - 15.0, -600.0],
            "shoulder_top" => {
                let base = if sign > 0.0 {
                    self.context
                        .landmarks_mm
                        .get("shoulder_L")
                        .copied()
                        .unwrap_or(left_joint)
                } else {
                    self.context
                        .landmarks_mm
                        .get("shoulder_R")
                        .copied()
                        .unwrap_or(right_joint)
                };
                [base[0], base[1] + 62.0, base[2]]
            }
            _ => unreachable!(),
        })
    }

    pub fn resolve_anchor(
        &self,
        name: &str,
        measurements: &Measurements,
    ) -> Result<(Vec3, SurfaceHit)> {
        ensure!(
            !name.trim().is_empty(),
            "surface anchor name must not be empty"
        );
        let target = self.anchor_target(name, measurements)?;
        let hit = self
            .nearest_hit(target)
            .with_context(|| format!("cannot find evaluated body surface near anchor '{name}'"))?;
        Ok((hit.point, hit))
    }

    fn dijkstra(&self, start: usize, goal: usize) -> Result<Vec<usize>> {
        if start == goal {
            return Ok(vec![start]);
        }
        let n = self.compact_positions.len();
        let mut dists = vec![f64::INFINITY; n];
        let mut prev = vec![usize::MAX; n];
        let mut heap = BinaryHeap::new();
        dists[start] = 0.0;
        heap.push(HeapState {
            dist: 0.0,
            node: start,
        });
        while let Some(HeapState { dist: d, node }) = heap.pop() {
            if d > dists[node] + 1e-12 {
                continue;
            }
            if node == goal {
                break;
            }
            for &(next, weight) in &self.adjacency[node] {
                let nd = d + weight;
                if nd < dists[next] {
                    dists[next] = nd;
                    prev[next] = node;
                    heap.push(HeapState {
                        dist: nd,
                        node: next,
                    });
                }
            }
        }
        ensure!(
            dists[goal].is_finite(),
            "surface path between anchors is disconnected on the evaluated skin mesh"
        );
        let mut path = Vec::new();
        let mut cur = goal;
        while cur != usize::MAX {
            path.push(cur);
            if cur == start {
                break;
            }
            cur = prev[cur];
        }
        path.reverse();
        Ok(path)
    }

    fn nearest_compact_vertex(&self, hit: &SurfaceHit) -> usize {
        hit.face_vertices
            .iter()
            .filter_map(|cv| self.compact_of_canonical.get(cv).copied())
            .min_by(|&a, &b| {
                dist(self.compact_positions[a], hit.point)
                    .total_cmp(&dist(self.compact_positions[b], hit.point))
            })
            .unwrap_or(0)
    }

    pub(crate) fn weights_for_hit(&self, hit: &SurfaceHit) -> Vec<(String, f64)> {
        let mut acc: BTreeMap<String, f64> = BTreeMap::new();
        if !self.context.weights.is_empty() {
            for k in 0..3 {
                let cv = hit.face_vertices[k] as usize;
                let b = hit.barycentric[k].max(0.0);
                if b <= 1e-12 {
                    continue;
                }
                if let Some(entries) = self.context.weights.get(cv) {
                    for &(j, w) in entries {
                        if let Some(name) = self.context.joint_names.get(j as usize) {
                            *acc.entry(name.clone()).or_insert(0.0) += b * w as f64;
                        }
                    }
                }
            }
        }
        if acc.is_empty() {
            if let Some(name) = self.context.joint_names.first() {
                return vec![(name.clone(), 1.0)];
            }
            return Vec::new();
        }
        let mut entries: Vec<(String, f64)> = acc.into_iter().collect();
        entries.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        entries.truncate(4);
        let sum: f64 = entries.iter().map(|e| e.1).sum();
        for e in &mut entries {
            e.1 /= sum.max(1e-12);
        }
        entries
    }

    fn surface_path(
        &self,
        anchors: &[String],
        measurements: &Measurements,
        rows: usize,
    ) -> Result<Vec<(Vec3, Vec3)>> {
        ensure!(
            anchors.len() >= 2,
            "surface_conforming_strip needs at least 2 landmarks"
        );
        let mut resolved = Vec::with_capacity(anchors.len());
        for name in anchors {
            let (_, hit) = self.resolve_anchor(name, measurements)?;
            let vid = self.nearest_compact_vertex(&hit);
            resolved.push((hit.point, vid));
        }
        let mut polyline: Vec<Vec3> = Vec::new();
        let push_point = |poly: &mut Vec<Vec3>, p: Vec3| {
            if poly.last().is_none_or(|q| dist(*q, p) > 0.05) {
                poly.push(p);
            }
        };
        push_point(&mut polyline, resolved[0].0);
        for seg in 0..resolved.len() - 1 {
            let path = self.dijkstra(resolved[seg].1, resolved[seg + 1].1)?;
            for &vid in &path {
                push_point(&mut polyline, self.compact_positions[vid]);
            }
            push_point(&mut polyline, resolved[seg + 1].0);
        }
        ensure!(
            polyline.len() >= 2,
            "surface path collapsed to a single point; choose distinct anchors"
        );
        // Resample, smooth while projecting back to the skin surface, then
        // resample the final rows.
        let pre_count = (rows * 3).clamp(48, 256);
        let mut samples = resample_polyline(&polyline, pre_count)?;
        for _ in 0..4 {
            let mut next = samples.clone();
            for i in 1..samples.len() - 1 {
                let avg = [
                    0.25 * samples[i - 1][0] + 0.5 * samples[i][0] + 0.25 * samples[i + 1][0],
                    0.25 * samples[i - 1][1] + 0.5 * samples[i][1] + 0.25 * samples[i + 1][1],
                    0.25 * samples[i - 1][2] + 0.5 * samples[i][2] + 0.25 * samples[i + 1][2],
                ];
                if let Some(hit) = self.nearest_hit(avg) {
                    next[i] = hit.point;
                }
            }
            samples = next;
        }
        let mut rows_pts = resample_polyline(&samples, rows)?;
        let mut out = Vec::with_capacity(rows);
        for p in &mut rows_pts {
            if let Some(hit) = self.nearest_hit(*p) {
                *p = hit.point;
                out.push((hit.point, hit.normal));
            } else {
                return Err(anyhow::anyhow!(
                    "failed to project strip path onto body surface"
                ));
            }
        }
        Ok(out)
    }

    pub fn build_strip(
        &self,
        spec: &SurfaceConformingStripSpec,
        measurements: &Measurements,
        material: &str,
        name: &str,
    ) -> Result<(RenderMesh, MeshInheritedWeights, Value)> {
        ensure!(
            spec.landmarks.len() >= 2,
            "surface_conforming_strip needs at least two landmarks"
        );
        ensure!(
            spec.width_mm.is_finite() && spec.width_mm > 0.0,
            "surface_conforming_strip width_mm must be > 0"
        );
        ensure!(
            spec.clearance_mm.is_finite() && spec.clearance_mm >= 0.0,
            "surface_conforming_strip clearance_mm must be >= 0"
        );
        ensure!(
            spec.thickness_mm.is_finite() && spec.thickness_mm >= 0.0,
            "surface_conforming_strip thickness_mm must be >= 0"
        );
        ensure!(
            spec.columns >= 2 && spec.columns <= 256,
            "surface_conforming_strip columns must be 2..=256"
        );
        ensure!(
            spec.rows >= 2 && spec.rows <= 512,
            "surface_conforming_strip rows must be 2..=512"
        );
        ensure!(
            spec.target.is_empty() || spec.target == "evaluated_body",
            "surface_conforming_strip target '{}' is unsupported (expected 'evaluated_body')",
            spec.target
        );
        let path = self.surface_path(&spec.landmarks, measurements, spec.rows)?;
        let rows = path.len();
        let cols = spec.columns;
        let us: Vec<f64> = (0..cols).map(|i| i as f64 / (cols - 1) as f64).collect();
        let total_len: f64 = path
            .windows(2)
            .map(|w| dist(w[0].0, w[1].0))
            .sum::<f64>()
            .max(1e-6);
        let mut cum_len = vec![0.0_f64; rows];
        for j in 1..rows {
            cum_len[j] = cum_len[j - 1] + dist(path[j - 1].0, path[j].0);
        }
        let vs: Vec<f64> = cum_len.iter().map(|s| s / total_len).collect();

        let mut base_grid: Vec<Vec<Vec3>> = vec![vec![[0.0; 3]; cols]; rows];
        let mut normal_grid: Vec<Vec<Vec3>> = vec![vec![[0.0; 3]; cols]; rows];
        let mut weight_grid: Vec<Vec<Vec<(String, f64)>>> = vec![vec![Vec::new(); cols]; rows];
        for j in 0..rows {
            let (q_j, n_j) = path[j];
            let t_raw = if j == 0 {
                sub(path[1].0, path[0].0)
            } else if j == rows - 1 {
                sub(path[rows - 1].0, path[rows - 2].0)
            } else {
                sub(path[j + 1].0, path[j - 1].0)
            };
            let t_proj = sub(t_raw, mul(n_j, dot(t_raw, n_j)));
            let t = if len(t_proj) > 1e-9 {
                unit(t_proj)
            } else {
                let fallback = if j + 1 < rows {
                    sub(path[j + 1].0, path[j].0)
                } else {
                    sub(path[j].0, path[j - 1].0)
                };
                if len(fallback) > 1e-9 {
                    unit(fallback)
                } else {
                    [1.0, 0.0, 0.0]
                }
            };
            // Choose b = cross(t, n) so cross(b, t) = +n (outward grid winding).
            let mut b = cross(t, n_j);
            if len(b) < 1e-9 {
                b = cross(n_j, [1.0, 0.0, 0.0]);
            }
            let b = unit(b);
            for i in 0..cols {
                let u = us[i] - 0.5;
                let target = add(q_j, mul(b, u * spec.width_mm));
                let hit = self.nearest_hit(target).with_context(|| {
                    format!(
                        "cannot project strip cross-section column {i} at row {j} to body surface"
                    )
                })?;
                base_grid[j][i] = hit.point;
                normal_grid[j][i] = hit.normal;
                weight_grid[j][i] = self.weights_for_hit(&hit);
            }
        }

        // Smooth the sampled cross-section grid over the surface to remove
        // per-triangle nearest-projection jitter at shoulders/edges while
        // keeping every sample on the evaluated skin surface.
        for _ in 0..4 {
            let old_pts = base_grid.clone();
            let old_nrm = normal_grid.clone();
            let mut next_pts = old_pts.clone();
            let mut next_nrm = old_nrm.clone();
            let mut next_w = weight_grid.clone();
            for j in 0..rows {
                for i in 0..cols {
                    let mut avg = [0.0_f64; 3];
                    let mut count = 0usize;
                    if j > 0 {
                        avg = add(avg, old_pts[j - 1][i]);
                        count += 1;
                    }
                    if j + 1 < rows {
                        avg = add(avg, old_pts[j + 1][i]);
                        count += 1;
                    }
                    if i > 0 {
                        avg = add(avg, old_pts[j][i - 1]);
                        count += 1;
                    }
                    if i + 1 < cols {
                        avg = add(avg, old_pts[j][i + 1]);
                        count += 1;
                    }
                    if count > 0 {
                        let target = lerp(old_pts[j][i], mul(avg, 1.0 / count as f64), 0.5);
                        if let Some(hit) = self.nearest_hit(target) {
                            next_pts[j][i] = hit.point;
                            next_nrm[j][i] = hit.normal;
                            next_w[j][i] = self.weights_for_hit(&hit);
                        }
                    }
                }
            }
            base_grid = next_pts;
            normal_grid = next_nrm;
            weight_grid = next_w;
        }

        let thick = spec.thickness_mm;
        let mut verts: Vec<Vec3> = Vec::new();
        let mut normals: Vec<Vec3> = Vec::new();
        let mut uvs: Vec<[f64; 2]> = Vec::new();
        let mut faces: Vec<[u32; 3]> = Vec::new();
        let mut weights: Vec<Vec<(String, f64)>> = Vec::new();
        let outer_offset = spec.clearance_mm + thick;
        let inner_offset = spec.clearance_mm;
        let outer_base = 0u32;
        for j in 0..rows {
            for i in 0..cols {
                verts.push(add(base_grid[j][i], mul(normal_grid[j][i], outer_offset)));
                normals.push(normal_grid[j][i]);
                uvs.push([us[i], vs[j]]);
                weights.push(weight_grid[j][i].clone());
            }
        }
        let outer_id = |j: usize, i: usize| outer_base + (j * cols + i) as u32;
        for j in 0..rows - 1 {
            for i in 0..cols - 1 {
                let a = outer_id(j, i);
                let b = outer_id(j, i + 1);
                let c = outer_id(j + 1, i + 1);
                let d = outer_id(j + 1, i);
                faces.push([a, b, c]);
                faces.push([a, c, d]);
            }
        }
        if thick > 1e-9 {
            let inner_base = verts.len() as u32;
            for j in 0..rows {
                for i in 0..cols {
                    verts.push(add(base_grid[j][i], mul(normal_grid[j][i], inner_offset)));
                    normals.push(mul(normal_grid[j][i], -1.0));
                    uvs.push([us[i], vs[j]]);
                    weights.push(weight_grid[j][i].clone());
                }
            }
            let inner_id = |j: usize, i: usize| inner_base + (j * cols + i) as u32;
            for j in 0..rows - 1 {
                for i in 0..cols - 1 {
                    let a = inner_id(j, i);
                    let b = inner_id(j, i + 1);
                    let c = inner_id(j + 1, i + 1);
                    let d = inner_id(j + 1, i);
                    faces.push([a, c, b]);
                    faces.push([a, d, c]);
                }
            }
            // Rim strips around all four boundaries with outward facing normals.
            let outer_pts: Vec<Vec<Vec3>> = (0..rows)
                .map(|j| (0..cols).map(|i| verts[outer_id(j, i) as usize]).collect())
                .collect();
            let inner_pts: Vec<Vec<Vec3>> = (0..rows)
                .map(|j| (0..cols).map(|i| verts[inner_id(j, i) as usize]).collect())
                .collect();
            let mut add_rim_quad = |p0o: Vec3,
                                    p1o: Vec3,
                                    p0i: Vec3,
                                    p1i: Vec3,
                                    w0: &Vec<(String, f64)>,
                                    w1: &Vec<(String, f64)>| {
                let tangent = sub(p1o, p0o);
                let down = sub(p0i, p0o);
                let mut n = cross(down, tangent);
                if len(n) < 1e-12 {
                    n = [0.0, 1.0, 0.0];
                } else {
                    n = unit(n);
                }
                // Check winding against desired normal for this quad.
                let cross_first = cross(sub(p1o, p0o), sub(p0i, p0o));
                let flip = dot(cross_first, n) < 0.0;
                let base = verts.len() as u32;
                let (pts, wts) = if flip {
                    ([p1o, p0o, p0i, p1i], [w1, w0, w0, w1])
                } else {
                    ([p0o, p1o, p1i, p0i], [w0, w1, w1, w0])
                };
                for (k, p) in pts.iter().enumerate() {
                    verts.push(*p);
                    normals.push(n);
                    uvs.push([k as f64 / 3.0, 0.0]);
                    weights.push(wts[k].clone());
                }
                faces.push([base, base + 1, base + 2]);
                faces.push([base, base + 2, base + 3]);
            };
            for i in 0..cols - 1 {
                add_rim_quad(
                    outer_pts[0][i],
                    outer_pts[0][i + 1],
                    inner_pts[0][i],
                    inner_pts[0][i + 1],
                    &weight_grid[0][i],
                    &weight_grid[0][i + 1],
                );
                add_rim_quad(
                    outer_pts[rows - 1][i],
                    outer_pts[rows - 1][i + 1],
                    inner_pts[rows - 1][i],
                    inner_pts[rows - 1][i + 1],
                    &weight_grid[rows - 1][i],
                    &weight_grid[rows - 1][i + 1],
                );
            }
            for j in 0..rows - 1 {
                add_rim_quad(
                    outer_pts[j][0],
                    outer_pts[j + 1][0],
                    inner_pts[j][0],
                    inner_pts[j + 1][0],
                    &weight_grid[j][0],
                    &weight_grid[j + 1][0],
                );
                add_rim_quad(
                    outer_pts[j][cols - 1],
                    outer_pts[j + 1][cols - 1],
                    inner_pts[j][cols - 1],
                    inner_pts[j + 1][cols - 1],
                    &weight_grid[j][cols - 1],
                    &weight_grid[j + 1][cols - 1],
                );
            }
        }
        let mesh = RenderMesh {
            name: name.to_string(),
            material: material.to_string(),
            verts,
            normals,
            uvs,
            faces,
        };
        let resolved_anchors: Vec<Value> = spec
            .landmarks
            .iter()
            .map(|name| {
                let (p, _) = self.resolve_anchor(name, measurements).ok().unzip();
                json!({
                    "name": name,
                    "resolved_mm": p.map(round_vec3),
                })
            })
            .collect();
        let info = json!({
            "operation": "surface_conforming_strip",
            "target": "evaluated_body",
            "body_hash": self.context.body_hash,
            "body_topology_sha256": self.context.topology_sha256,
            "landmarks": spec.landmarks,
            "resolved_anchors": resolved_anchors,
            "width_mm": spec.width_mm,
            "clearance_mm": spec.clearance_mm,
            "thickness_mm": spec.thickness_mm,
            "columns": spec.columns,
            "rows": rows,
            "route_length_mm": round_to(total_len, 2),
            "inherit_skin_weights": spec.inherit_skin_weights,
            "skin_surface_triangles": self.context.skin_faces.len(),
            "note": "Constructed against the evaluated selected-character skin surface: geodesic surface route, surface-projected width, outward normal offset and inherited LAS66 body skin weights.",
        });
        Ok((mesh, weights, info))
    }
}

fn resample_polyline(points: &[Vec3], count: usize) -> Result<Vec<Vec3>> {
    ensure!(points.len() >= 2, "polyline needs at least 2 points");
    ensure!(count >= 2, "polyline resample needs at least 2 points");
    let mut cum = vec![0.0_f64; points.len()];
    for i in 1..points.len() {
        cum[i] = cum[i - 1] + dist(points[i], points[i - 1]);
    }
    let total = *cum.last().unwrap_or(&0.0);
    ensure!(total > 1e-6, "polyline has zero length");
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

fn round_vec3(v: Vec3) -> Vec3 {
    round_vec(v, 2)
}

pub struct FittingOutcome {
    pub report: Value,
    pub unresolved_body_intersections: usize,
    pub vertices_below_clearance: usize,
    pub rejected: bool,
}

/// Apply optional body-clearance fitting to a generated component mesh.
/// `mode` values: `off`, `detect`, `conform_clearance`.
pub fn apply_fitting_pass(
    index: &BodySurfaceIndex<'_>,
    mesh: &mut RenderMesh,
    spec: &FittingSpec,
) -> Result<FittingOutcome> {
    let mode = spec.mode.as_str();
    ensure!(
        matches!(mode, "off" | "detect" | "conform_clearance"),
        "unsupported fitting mode '{mode}'"
    );
    let clearance = spec.clearance_mm.unwrap_or(2.0);
    ensure!(
        clearance.is_finite() && clearance >= 0.0,
        "fitting clearance_mm must be >= 0"
    );
    let max_iterations = spec.max_iterations.unwrap_or(4) as usize;
    let smoothing_iterations = spec.smoothing_iterations.unwrap_or(2) as usize;
    ensure!(
        (1..=64).contains(&max_iterations),
        "fitting max_iterations must be 1..=64"
    );
    ensure!(
        smoothing_iterations <= 16,
        "fitting smoothing_iterations must be 0..=16"
    );
    if mode == "off" {
        return Ok(FittingOutcome {
            report: json!({"mode": "off"}),
            unresolved_body_intersections: 0,
            vertices_below_clearance: 0,
            rejected: false,
        });
    }
    let body_verts = &index.context.positions_mm;
    let body_faces = &index.context.skin_faces;
    let (before_pairs, before_capped) = crate::report::count_triangle_intersections(
        body_verts,
        body_faces,
        &mesh.verts,
        &mesh.faces,
        100_000,
    );
    let clearance_stats = |verts: &[Vec3]| -> (usize, f64) {
        let mut below = 0usize;
        let mut min_signed = f64::INFINITY;
        for &p in verts {
            if let Some(hit) = index.nearest_hit(p) {
                let signed = if dot(sub(p, hit.point), hit.normal) >= 0.0 {
                    hit.distance
                } else {
                    -hit.distance
                };
                min_signed = min_signed.min(signed);
                if signed < clearance - 1e-4 {
                    below += 1;
                }
            }
        }
        (below, min_signed)
    };
    let (below_before, min_before) = clearance_stats(&mesh.verts);
    if mode == "detect" {
        let report = json!({
            "mode": "detect",
            "clearance_mm": clearance,
            "body_intersection_pairs_before": before_pairs,
            "body_intersection_pairs_after": before_pairs,
            "before_capped": before_capped,
            "vertices_below_clearance_before": below_before,
            "vertices_below_clearance_after": below_before,
            "min_signed_clearance_before_mm": round_to(min_before, 3),
            "min_signed_clearance_after_mm": round_to(min_before, 3),
            "vertices_moved": 0,
            "max_correction_mm": 0.0,
            "iterations_used": 0,
            "smoothing_iterations": 0,
            "rejected": false,
            "note": "detect mode reports body clearance/intersections without modifying geometry",
        });
        return Ok(FittingOutcome {
            report,
            unresolved_body_intersections: before_pairs,
            vertices_below_clearance: below_before,
            rejected: false,
        });
    }
    let mut iterations_used = 0usize;
    let mut vertices_moved_total = 0usize;
    let mut max_correction = 0.0_f64;
    let project_vertex = |p: Vec3, clearance: f64| -> Option<(Vec3, f64)> {
        let hit = index.nearest_hit(p)?;
        let rel = sub(p, hit.point);
        let outside = dot(rel, hit.normal) >= 0.0;
        let signed = if outside { hit.distance } else { -hit.distance };
        if signed < clearance - 1e-4 {
            // Move along the radial direction from the closest surface point
            // (rather than a smoothed vertex normal with a tangential
            // component) so the Euclidean clearance to that body surface is
            // achieved directly and does not chatter across curvature.
            let dir = if len(rel) > 1e-6 {
                if outside {
                    unit(rel)
                } else {
                    unit(mul(rel, -1.0))
                }
            } else {
                hit.normal
            };
            let target = add(hit.point, mul(dir, clearance));
            let moved = dist(p, target);
            Some((target, moved))
        } else {
            None
        }
    };
    for iter in 0..max_iterations {
        let mut moved_this = 0usize;
        for vi in 0..mesh.verts.len() {
            if let Some((p_new, m)) = project_vertex(mesh.verts[vi], clearance) {
                mesh.verts[vi] = p_new;
                vertices_moved_total += 1;
                max_correction = max_correction.max(m);
                moved_this += 1;
            }
        }
        iterations_used = iter + 1;
        if moved_this == 0 {
            break;
        }
    }
    if smoothing_iterations > 0 {
        let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); mesh.verts.len()];
        for f in &mesh.faces {
            for (a, b) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
                adjacency[a as usize].push(b as usize);
                adjacency[b as usize].push(a as usize);
            }
        }
        for list in &mut adjacency {
            list.sort_unstable();
            list.dedup();
        }
        for _ in 0..smoothing_iterations {
            let old = mesh.verts.clone();
            let mut next = old.clone();
            for vi in 0..old.len() {
                let nbrs = &adjacency[vi];
                if nbrs.is_empty() {
                    continue;
                }
                let mut avg = [0.0_f64; 3];
                for &ni in nbrs {
                    let p = old[ni];
                    avg[0] += p[0];
                    avg[1] += p[1];
                    avg[2] += p[2];
                }
                let inv = 1.0 / nbrs.len() as f64;
                avg = [avg[0] * inv, avg[1] * inv, avg[2] * inv];
                let candidate = add(old[vi], mul(sub(avg, old[vi]), 0.35));
                let safe = if let Some((p_new, _)) = project_vertex(candidate, clearance) {
                    p_new
                } else {
                    candidate
                };
                next[vi] = safe;
            }
            mesh.verts = next;
        }
        // Clearance re-projection after smoothing.
        for _ in 0..2 {
            let mut moved = 0usize;
            for vi in 0..mesh.verts.len() {
                if let Some((p_new, m)) = project_vertex(mesh.verts[vi], clearance) {
                    mesh.verts[vi] = p_new;
                    vertices_moved_total += 1;
                    max_correction = max_correction.max(m);
                    moved += 1;
                }
            }
            if moved == 0 {
                break;
            }
        }
    }
    if vertices_moved_total > 0 {
        crate::mesh::recompute_normals(mesh);
    }
    let (after_pairs, after_capped) = crate::report::count_triangle_intersections(
        body_verts,
        body_faces,
        &mesh.verts,
        &mesh.faces,
        100_000,
    );
    let (below_after, min_after) = clearance_stats(&mesh.verts);
    let rejected = after_pairs > 0 || below_after > 0;
    let report = json!({
        "mode": mode,
        "clearance_mm": clearance,
        "body_intersection_pairs_before": before_pairs,
        "body_intersection_pairs_after": after_pairs,
        "before_capped": before_capped,
        "after_capped": after_capped,
        "vertices_below_clearance_before": below_before,
        "vertices_below_clearance_after": below_after,
        "min_signed_clearance_before_mm": round_to(min_before, 3),
        "min_signed_clearance_after_mm": round_to(min_after, 3),
        "vertices_moved": vertices_moved_total,
        "max_correction_mm": round_to(max_correction, 3),
        "iterations_used": iterations_used,
        "smoothing_iterations": smoothing_iterations,
        "rejected": rejected,
        "note": "Opt-in per-component body-clearance fitting: nearest body surface signed clearance projection, constrained smoothing with clearance re-projection, and post-pass BVH body/equipment intersection validation. Unresolved body intersections/below-clearance vertices fail generation for conform_clearance components.",
    });
    Ok(FittingOutcome {
        report,
        unresolved_body_intersections: after_pairs,
        vertices_below_clearance: below_after,
        rejected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_point_triangle_regions_are_deterministic() {
        let a = [0.0, 0.0, 0.0];
        let b = [10.0, 0.0, 0.0];
        let c = [0.0, 10.0, 0.0];
        let (q, bary) = closest_point_on_triangle([2.0, 2.0, 5.0], a, b, c);
        assert!((q[0] - 2.0).abs() < 1e-9 && (q[1] - 2.0).abs() < 1e-9 && q[2].abs() < 1e-9);
        assert!((bary.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        let (q, _) = closest_point_on_triangle([-5.0, -5.0, 0.0], a, b, c);
        assert_eq!(q, a);
    }
}
