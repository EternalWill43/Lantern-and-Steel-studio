//! Deterministic validation, interference, clearance, rig and GLB reports.
//!
//! Reports are generated from the actual generated meshes, exported GLB bytes
//! and rig data. Triangle interference uses a BVH of exact triangle-triangle
//! tests; clearance metrics include coarse component AABB gaps and nearest
//! distances from torso-band component samples to the shared hm08 measurement
//! sample cloud. These are engineering diagnostics, not production acceptance.
use crate::generator::GenerationOutput;
use crate::math::*;
use crate::mesh::RenderMesh;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const INTERSECTION_CAP: usize = 200_000;
const EPS: f64 = 1e-6;

#[derive(Clone, Copy)]
struct Tri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    min: Vec3,
    max: Vec3,
    centroid: Vec3,
}

impl Tri {
    fn new(a: Vec3, b: Vec3, c: Vec3) -> Self {
        let min = [
            a[0].min(b[0]).min(c[0]),
            a[1].min(b[1]).min(c[1]),
            a[2].min(b[2]).min(c[2]),
        ];
        let max = [
            a[0].max(b[0]).max(c[0]),
            a[1].max(b[1]).max(c[1]),
            a[2].max(b[2]).max(c[2]),
        ];
        let centroid = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        Self {
            a,
            b,
            c,
            min,
            max,
            centroid,
        }
    }
    fn from_face(mesh: &RenderMesh, f: [u32; 3]) -> Self {
        Self::new(
            mesh.verts[f[0] as usize],
            mesh.verts[f[1] as usize],
            mesh.verts[f[2] as usize],
        )
    }
}

struct BvhNode {
    min: Vec3,
    max: Vec3,
    left: Option<usize>,
    right: Option<usize>,
    start: usize,
    end: usize,
}

struct MeshBvh {
    tris: Vec<Tri>,
    order: Vec<usize>,
    nodes: Vec<BvhNode>,
}

fn bbox_overlap(a_min: Vec3, a_max: Vec3, b_min: Vec3, b_max: Vec3) -> bool {
    a_min[0] <= b_max[0] + EPS
        && a_max[0] + EPS >= b_min[0]
        && a_min[1] <= b_max[1] + EPS
        && a_max[1] + EPS >= b_min[1]
        && a_min[2] <= b_max[2] + EPS
        && a_max[2] + EPS >= b_min[2]
}

impl MeshBvh {
    fn build(mesh: &RenderMesh) -> Self {
        let tris = mesh.faces.iter().map(|f| Tri::from_face(mesh, *f));
        Self::over(tris.collect())
    }

    fn over(tris: Vec<Tri>) -> Self {
        let order: Vec<usize> = (0..tris.len()).collect();
        let mut bvh = Self {
            tris,
            order,
            nodes: Vec::new(),
        };
        if !bvh.tris.is_empty() {
            let n = bvh.tris.len();
            bvh.build_node(0, n);
        }
        bvh
    }

    fn build_node(&mut self, start: usize, end: usize) -> usize {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut cmin = [f64::INFINITY; 3];
        let mut cmax = [f64::NEG_INFINITY; 3];
        for &ti in &self.order[start..end] {
            let t = &self.tris[ti];
            for k in 0..3 {
                min[k] = min[k].min(t.min[k]);
                max[k] = max[k].max(t.max[k]);
                cmin[k] = cmin[k].min(t.centroid[k]);
                cmax[k] = cmax[k].max(t.centroid[k]);
            }
        }
        let idx = self.nodes.len();
        self.nodes.push(BvhNode {
            min,
            max,
            left: None,
            right: None,
            start,
            end,
        });
        if end - start <= 8 {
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
        let mid = start + (end - start) / 2;
        let tris = &self.tris;
        self.order[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            tris[a].centroid[axis]
                .partial_cmp(&tris[b].centroid[axis])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        let left = self.build_node(start, mid);
        let right = self.build_node(mid, end);
        self.nodes[idx].left = Some(left);
        self.nodes[idx].right = Some(right);
        idx
    }

    fn root(&self) -> Option<usize> {
        if self.nodes.is_empty() { None } else { Some(0) }
    }
}

fn plane_side(p: Vec3, a: Vec3, n: Vec3) -> f64 {
    dot(sub(p, a), n)
}

fn point_in_tri_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let sign = |p1: [f64; 2], p2: [f64; 2], p3: [f64; 2]| {
        (p1[0] - p3[0]) * (p2[1] - p3[1]) - (p2[0] - p3[0]) * (p1[1] - p3[1])
    };
    let d1 = sign(p, a, b);
    let d2 = sign(p, b, c);
    let d3 = sign(p, c, a);
    let neg = (d1 < -EPS) || (d2 < -EPS) || (d3 < -EPS);
    let pos = (d1 > EPS) || (d2 > EPS) || (d3 > EPS);
    !(neg && pos)
}

fn seg_tri(p0: Vec3, p1: Vec3, a: Vec3, b: Vec3, c: Vec3) -> bool {
    let dir = sub(p1, p0);
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let h = cross(dir, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(p0, a);
    let u = inv * dot(s, h);
    if u < -EPS || u > 1.0 + EPS {
        return false;
    }
    let q = cross(s, e1);
    let v = inv * dot(dir, q);
    if v < -EPS || u + v > 1.0 + EPS {
        return false;
    }
    let t = inv * dot(e2, q);
    (-EPS..=1.0 + EPS).contains(&t)
}

fn tri_tri_intersect(t1: &Tri, t2: &Tri) -> bool {
    let n1 = cross(sub(t1.b, t1.a), sub(t1.c, t1.a));
    let n2 = cross(sub(t2.b, t2.a), sub(t2.c, t2.a));
    let l1 = len(n1);
    let l2 = len(n2);
    if l1 < 1e-12 || l2 < 1e-12 {
        return false;
    }
    let un1 = mul(n1, 1.0 / l1);
    let un2 = mul(n2, 1.0 / l2);
    let parallel = len(cross(un1, un2)) < 1e-9;
    if parallel {
        let d = plane_side(t2.a, t1.a, un1);
        if d.abs() > 1e-5 {
            return false;
        }
        // Coplanar 2D SAT in the coordinate plane of the largest normal axis.
        let mut pts = [t1.a, t1.b, t1.c, t2.a, t2.b, t2.c];
        let mut ax0 = 0usize;
        for k in 1..3 {
            if un1[k].abs() > un1[ax0].abs() {
                ax0 = k;
            }
        }
        let ax1 = (ax0 + 1) % 3;
        let ax2 = (ax0 + 2) % 3;
        let p2 = |p: &Vec3| [p[ax1], p[ax2]];
        let a2 = [p2(&mut pts[0]), p2(&mut pts[1]), p2(&mut pts[2])];
        let b2 = [p2(&mut pts[3]), p2(&mut pts[4]), p2(&mut pts[5])];
        let mut axes = Vec::with_capacity(6);
        for tri in [&a2, &b2] {
            for i in 0..3 {
                let e = [
                    tri[(i + 1) % 3][0] - tri[i][0],
                    tri[(i + 1) % 3][1] - tri[i][1],
                ];
                axes.push([-e[1], e[0]]);
            }
        }
        for ax in axes {
            let l = (ax[0] * ax[0] + ax[1] * ax[1]).sqrt();
            if l < 1e-12 {
                continue;
            }
            let nx = [ax[0] / l, ax[1] / l];
            let project = |tri: &[[f64; 2]; 3]| {
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                for p in tri {
                    let v = p[0] * nx[0] + p[1] * nx[1];
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
                (mn, mx)
            };
            let (amin, amax) = project(&a2);
            let (bmin, bmax) = project(&b2);
            if amax < bmin - EPS || bmax < amin - EPS {
                return false;
            }
        }
        return true;
    }
    // Edge crossings in both directions.
    let edges1 = [(t1.a, t1.b), (t1.b, t1.c), (t1.c, t1.a)];
    let edges2 = [(t2.a, t2.b), (t2.b, t2.c), (t2.c, t2.a)];
    for (p0, p1) in edges1 {
        if seg_tri(p0, p1, t2.a, t2.b, t2.c) {
            return true;
        }
    }
    for (p0, p1) in edges2 {
        if seg_tri(p0, p1, t1.a, t1.b, t1.c) {
            return true;
        }
    }
    // Vertex lying on the other triangle's plane inside it.
    for (v, other, n) in [
        (t1.a, t2, un2),
        (t1.b, t2, un2),
        (t1.c, t2, un2),
        (t2.a, t1, un1),
        (t2.b, t1, un1),
        (t2.c, t1, un1),
    ] {
        if plane_side(v, other.a, n).abs() <= 1e-5 {
            let mut ax0 = 0usize;
            for k in 1..3 {
                if n[k].abs() > n[ax0].abs() {
                    ax0 = k;
                }
            }
            let ax1 = (ax0 + 1) % 3;
            let ax2 = (ax0 + 2) % 3;
            if point_in_tri_2d(
                [v[ax1], v[ax2]],
                [other.a[ax1], other.a[ax2]],
                [other.b[ax1], other.b[ax2]],
                [other.c[ax1], other.c[ax2]],
            ) {
                return true;
            }
        }
    }
    false
}

fn count_bvh_intersections(
    a: &MeshBvh,
    ai: usize,
    b: &MeshBvh,
    bi: usize,
    cap: usize,
    visit: &mut impl FnMut(usize, usize),
) -> (usize, bool) {
    let na = &a.nodes[ai];
    let nb = &b.nodes[bi];
    if !bbox_overlap(na.min, na.max, nb.min, nb.max) {
        return (0, false);
    }
    match (na.left, nb.left) {
        (None, None) => {
            let mut count = 0usize;
            for &ta in &a.order[na.start..na.end] {
                for &tb in &b.order[nb.start..nb.end] {
                    let tr_a = &a.tris[ta];
                    let tr_b = &b.tris[tb];
                    if bbox_overlap(tr_a.min, tr_a.max, tr_b.min, tr_b.max)
                        && tri_tri_intersect(tr_a, tr_b)
                    {
                        visit(ta, tb);
                        count += 1;
                        if count >= cap {
                            return (count, true);
                        }
                    }
                }
            }
            (count, false)
        }
        _ => {
            let mut count = 0usize;
            let children_a: Vec<usize> = match na.left {
                Some(l) => vec![l, na.right.unwrap()],
                None => vec![ai],
            };
            let children_b: Vec<usize> = match nb.left {
                Some(l) => vec![l, nb.right.unwrap()],
                None => vec![bi],
            };
            let mut capped = false;
            for ca in children_a {
                for &cb in &children_b {
                    let (c, cap_hit) = count_bvh_intersections(a, ca, b, cb, cap - count, visit);
                    count += c;
                    if cap_hit {
                        capped = true;
                    }
                    if count >= cap {
                        return (count, true);
                    }
                }
            }
            (count, capped)
        }
    }
}

fn aabb_gap(a: [f64; 6], b: [f64; 6]) -> f64 {
    let mut sq = 0.0;
    for k in 0..3 {
        let gap = if a[k + 3] < b[k] {
            b[k] - a[k + 3]
        } else if b[k + 3] < a[k] {
            a[k] - b[k + 3]
        } else {
            0.0
        };
        sq += gap * gap;
    }
    sq.sqrt()
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

fn parse_glb(doc_bytes: &[u8]) -> Result<(Value, &[u8])> {
    ensure!(doc_bytes.len() >= 20, "GLB too short");
    ensure!(&doc_bytes[..4] == b"glTF", "GLB magic mismatch");
    let version = u32::from_le_bytes(doc_bytes[4..8].try_into().unwrap());
    let total = u32::from_le_bytes(doc_bytes[8..12].try_into().unwrap()) as usize;
    ensure!(version == 2, "GLB version must be 2");
    ensure!(total == doc_bytes.len(), "GLB total length field mismatch");
    let mut off = 12usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;
    while off + 8 <= doc_bytes.len() {
        let len = u32::from_le_bytes(doc_bytes[off..off + 4].try_into().unwrap()) as usize;
        let kind = &doc_bytes[off + 4..off + 8];
        let start = off + 8;
        let end = start + len;
        ensure!(end <= doc_bytes.len(), "GLB chunk exceeds file length");
        if kind == b"JSON" && json_chunk.is_none() {
            json_chunk = Some(&doc_bytes[start..end]);
        } else if kind == b"BIN\0" && bin_chunk.is_none() {
            bin_chunk = Some(&doc_bytes[start..end]);
        }
        off = end;
    }
    let json_bytes = json_chunk.context("GLB missing JSON chunk")?;
    let doc: Value = serde_json::from_slice(json_bytes).context("GLB JSON parse")?;
    let bin = bin_chunk.context("GLB missing BIN chunk")?;
    Ok((doc, bin))
}

fn validate_glb(output: &GenerationOutput, glb: &[u8]) -> Result<Value> {
    let (doc, bin) = parse_glb(glb)?;
    let mut checks = BTreeMap::new();
    let asset_version = doc["asset"]["version"].as_str().unwrap_or("");
    checks.insert("asset_version_2", json!(asset_version == "2.0"));
    checks.insert(
        "recipe_sha_matches",
        json!(
            doc["extras"]["assetGenerator"]["recipe_sha256"].as_str()
                == Some(output.recipe_sha256.as_str())
        ),
    );
    let meshes = doc["meshes"].as_array().cloned().unwrap_or_default();
    let nodes = doc["nodes"].as_array().cloned().unwrap_or_default();
    let accessors = doc["accessors"].as_array().cloned().unwrap_or_default();
    let views = doc["bufferViews"].as_array().cloned().unwrap_or_default();
    let skins = doc["skins"].as_array().cloned().unwrap_or_default();
    let materials = doc["materials"].as_array().cloned().unwrap_or_default();
    let images = doc["images"].as_array().cloned().unwrap_or_default();
    let textures = doc["textures"].as_array().cloned().unwrap_or_default();
    checks.insert(
        "mesh_count_matches",
        json!(meshes.len() == output.meshes.len()),
    );
    let used_materials = output
        .meshes
        .iter()
        .map(|gm| gm.material.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    checks.insert(
        "material_count_matches",
        json!(materials.len() == used_materials),
    );
    let rig = output.rig.as_ref();
    let skin_joint_count = skins
        .first()
        .and_then(|s| s["joints"].as_array().map(|j| j.len()))
        .unwrap_or(0);
    let expected_joints = rig.map(|r| r.joints.len()).unwrap_or(0);
    checks.insert(
        "skin_joint_count_matches",
        json!(skin_joint_count == expected_joints),
    );
    checks.insert(
        "skin_presence_matches",
        json!((!skins.is_empty()) == rig.is_some()),
    );
    // Validate accessors/bufferViews fit inside the binary chunk.
    let mut views_in_range = true;
    for v in &views {
        let off = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = v["byteLength"].as_u64().unwrap_or(0) as usize;
        if off + len > bin.len() {
            views_in_range = false;
        }
    }
    checks.insert("buffer_views_in_range", json!(views_in_range));
    let mut accessors_in_range = true;
    for a in &accessors {
        let Some(vi) = a["bufferView"].as_u64() else {
            continue;
        };
        if vi as usize >= views.len() {
            accessors_in_range = false;
        }
    }
    checks.insert("accessors_in_range", json!(accessors_in_range));
    // Validate every skinned primitive's binary weights/joints and vertex data.
    let mut max_weight_sum_error = 0.0_f64;
    let mut weights_invalid = 0usize;
    let mut joint_indices_invalid = 0usize;
    let mut verts_checked = 0usize;
    let mut skinned_primitives = 0usize;
    let mut textured_materials = 0usize;
    for m in &materials {
        if m["pbrMetallicRoughness"]["baseColorTexture"]["index"].is_number()
            && m["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"].is_number()
            && m["normalTexture"]["index"].is_number()
        {
            textured_materials += 1;
        }
    }
    let read_f32 =
        |off: usize| -> f32 { f32::from_le_bytes(bin[off..off + 4].try_into().unwrap()) };
    let read_u16 =
        |off: usize| -> u16 { u16::from_le_bytes(bin[off..off + 2].try_into().unwrap()) };
    for mesh in &meshes {
        let prims = mesh["primitives"].as_array().cloned().unwrap_or_default();
        for prim in prims {
            let attrs = &prim["attributes"];
            let pos_a = attrs["POSITION"].as_u64().unwrap_or(u64::MAX) as usize;
            let nr_a = attrs["NORMAL"].as_u64().unwrap_or(u64::MAX) as usize;
            let uv_a = attrs["TEXCOORD_0"].as_u64().unwrap_or(u64::MAX) as usize;
            if pos_a >= accessors.len() || nr_a >= accessors.len() || uv_a >= accessors.len() {
                weights_invalid += 1;
                continue;
            }
            let pos_count = accessors[pos_a]["count"].as_u64().unwrap_or(0) as usize;
            let nr_count = accessors[nr_a]["count"].as_u64().unwrap_or(0) as usize;
            let uv_count = accessors[uv_a]["count"].as_u64().unwrap_or(0) as usize;
            if pos_count != nr_count || pos_count != uv_count {
                weights_invalid += 1;
            }
            verts_checked += pos_count;
            if let Some(ja) = attrs["JOINTS_0"].as_u64() {
                let wa = attrs["WEIGHTS_0"].as_u64().unwrap_or(u64::MAX);
                if ja as usize >= accessors.len() || wa as usize >= accessors.len() {
                    weights_invalid += 1;
                    continue;
                }
                skinned_primitives += 1;
                let jav = &accessors[ja as usize];
                let wav = &accessors[wa as usize];
                let jbv = jav["bufferView"].as_u64().unwrap() as usize;
                let wbv = wav["bufferView"].as_u64().unwrap() as usize;
                let jo = views[jbv]["byteOffset"].as_u64().unwrap_or(0) as usize
                    + jav["byteOffset"].as_u64().unwrap_or(0) as usize;
                let wo = views[wbv]["byteOffset"].as_u64().unwrap_or(0) as usize
                    + wav["byteOffset"].as_u64().unwrap_or(0) as usize;
                let count = jav["count"].as_u64().unwrap_or(0) as usize;
                if wav["count"].as_u64().unwrap_or(0) as usize != count {
                    weights_invalid += 1;
                }
                for i in 0..count {
                    let mut sum = 0.0_f64;
                    for k in 0..4 {
                        let w = read_f32(wo + (i * 4 + k) * 4) as f64;
                        let j = read_u16(jo + (i * 4 + k) * 2) as usize;
                        if !w.is_finite() || w < -1e-5 || w > 1.0 + 1e-4 {
                            weights_invalid += 1;
                        }
                        if j >= expected_joints.max(1) {
                            joint_indices_invalid += 1;
                        }
                        sum += w;
                    }
                    max_weight_sum_error = max_weight_sum_error.max((sum - 1.0).abs());
                    if (sum - 1.0).abs() > 1e-3 {
                        weights_invalid += 1;
                    }
                }
            }
            // Check positions/normals/uvs finite in binary.
            for (ai, comps) in [(pos_a, 3usize), (nr_a, 3usize), (uv_a, 2usize)] {
                let av = &accessors[ai];
                let Some(bv) = av["bufferView"].as_u64() else {
                    continue;
                };
                let off = views[bv as usize]["byteOffset"].as_u64().unwrap_or(0) as usize
                    + av["byteOffset"].as_u64().unwrap_or(0) as usize;
                let cnt = av["count"].as_u64().unwrap_or(0) as usize;
                let mut nonfinite = false;
                for i in 0..cnt * comps {
                    if !read_f32(off + i * 4).is_finite() {
                        nonfinite = true;
                        break;
                    }
                }
                if nonfinite {
                    weights_invalid += 1;
                }
            }
        }
    }
    checks.insert("binary_weights_valid", json!(weights_invalid == 0));
    checks.insert(
        "binary_joint_indices_valid",
        json!(joint_indices_invalid == 0),
    );
    checks.insert(
        "all_meshes_skinned_when_rig_present",
        json!(rig.is_none() || skinned_primitives == meshes.len()),
    );
    let used_texture_sets = output
        .meshes
        .iter()
        .filter_map(|gm| output.materials.get(&gm.material)?.texture_set.as_deref())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    checks.insert(
        "texture_image_count_matches",
        json!(images.len() == used_texture_sets * 3 && textures.len() == used_texture_sets * 3),
    );
    checks.insert(
        "texture_png_signatures",
        json!(
            images
                .iter()
                .all(|i| i["mimeType"] == "image/png" && i["bufferView"].is_number())
        ),
    );
    let ibm_count = skins
        .first()
        .and_then(|s| s["inverseBindMatrices"].as_u64())
        .and_then(|a| accessors.get(a as usize))
        .and_then(|a| a["count"].as_u64())
        .unwrap_or(0) as usize;
    checks.insert(
        "inverse_bind_count_matches",
        json!(ibm_count == expected_joints),
    );
    let node_names: Vec<&str> = nodes.iter().filter_map(|n| n["name"].as_str()).collect();
    checks.insert(
        "mesh_nodes_present",
        json!(node_names.len() >= meshes.len()),
    );
    let all_ok = checks.values().all(|v| v.as_bool().unwrap_or(false));
    Ok(json!({
        "ok": all_ok,
        "bytes": glb.len(),
        "sha256": sha256_hex(glb),
        "checks": checks,
        "counts": {
            "nodes": nodes.len(),
            "meshes": meshes.len(),
            "materials": materials.len(),
            "textured_materials": textured_materials,
            "images": images.len(),
            "textures": textures.len(),
            "skins": skins.len(),
            "skin_joints": skin_joint_count,
            "skinned_primitives": skinned_primitives,
            "vertices_checked": verts_checked,
            "inverse_bind_matrices": ibm_count,
        },
        "binary_weight_sum_max_error": max_weight_sum_error,
        "extensions_used": doc["extensionsUsed"].clone(),
    }))
}

fn point_distance(a: Vec3, b: Vec3) -> f64 {
    dist(a, b)
}

fn report_interference(output: &GenerationOutput) -> Result<Value> {
    let bvhs: Vec<MeshBvh> = output
        .meshes
        .iter()
        .map(|gm| MeshBvh::build(&gm.mesh))
        .collect();
    let mut pairs = Vec::new();
    let mut total_intersections = 0usize;
    let mut tested_mesh_pairs = 0usize;
    let mut bounds_overlap_pairs = 0usize;
    let comp_layer: BTreeMap<&str, &str> = output
        .components
        .iter()
        .filter_map(|c| {
            c.anchor
                .as_ref()
                .and_then(|a| a.get("layer"))
                .and_then(Value::as_str)
                .map(|l| (c.id.as_str(), l))
        })
        .collect();
    let comp_rig: BTreeMap<&str, &crate::rigging::ComponentRigOutput> = output
        .rig
        .as_ref()
        .map(|r| {
            r.component_rigs
                .iter()
                .map(|c| (c.component_id.as_str(), c))
                .collect()
        })
        .unwrap_or_default();
    for i in 0..output.meshes.len() {
        let Some(root_i) = bvhs[i].root() else {
            continue;
        };
        let mi = &output.meshes[i];
        for j in (i + 1)..output.meshes.len() {
            let mj = &output.meshes[j];
            if mi.component_id == mj.component_id {
                continue;
            }
            let Some(root_j) = bvhs[j].root() else {
                continue;
            };
            tested_mesh_pairs += 1;
            let ni = &bvhs[i].nodes[root_i];
            let nj = &bvhs[j].nodes[root_j];
            if !bbox_overlap(ni.min, ni.max, nj.min, nj.max) {
                continue;
            }
            bounds_overlap_pairs += 1;
            let (count, capped) = count_bvh_intersections(
                &bvhs[i],
                root_i,
                &bvhs[j],
                root_j,
                INTERSECTION_CAP,
                &mut |_, _| {},
            );
            if count > 0 {
                total_intersections += count;
                let ci = &mi.component_id;
                let cj = &mj.component_id;
                let declared_overlap = comp_rig.get(ci.as_str()).is_some_and(|c| {
                    c.parent_component.as_deref() == Some(cj.as_str())
                        || c.overlap_band_mm.is_some()
                        || matches!(c.mode.as_str(), "articulated_rigid" | "auxiliary_chain")
                }) || comp_rig.get(cj.as_str()).is_some_and(|c| {
                    c.parent_component.as_deref() == Some(ci.as_str())
                        || c.overlap_band_mm.is_some()
                        || matches!(c.mode.as_str(), "articulated_rigid" | "auxiliary_chain")
                }) || comp_layer.get(ci.as_str())
                    != comp_layer.get(cj.as_str())
                    || comp_layer.get(ci.as_str()) == Some(&"underlayer")
                    || comp_layer.get(cj.as_str()) == Some(&"underlayer");
                pairs.push(json!({
                    "mesh_a": mi.name,
                    "mesh_b": mj.name,
                    "component_a": ci,
                    "component_b": cj,
                    "material_a": mi.material,
                    "material_b": mj.material,
                    "triangle_intersection_pairs": count,
                    "capped": capped,
                    "declared_overlap_contract": declared_overlap,
                }));
            }
        }
    }
    pairs.sort_by(|a, b| {
        b["triangle_intersection_pairs"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["triangle_intersection_pairs"].as_u64().unwrap_or(0))
    });
    let undeclared_count = pairs
        .iter()
        .filter(|p| p["declared_overlap_contract"] == false)
        .count();
    Ok(json!({
        "method": "BVH-accelerated triangle-triangle intersection between distinct components (Moller-style edge/plane tests plus coplanar 2D SAT); overlapping armor lames/layers are reported, not auto-repaired",
        "tested_mesh_pairs": tested_mesh_pairs,
        "bounds_overlapping_mesh_pairs": bounds_overlap_pairs,
        "total_triangle_intersection_pairs": total_intersections,
        "mesh_pairs_with_intersections": pairs.len(),
        "mesh_pairs_without_declared_overlap_metadata": undeclared_count,
        "intersection_cap_per_pair": INTERSECTION_CAP,
        "pairs": pairs,
    }))
}

fn report_clearance(output: &GenerationOutput, torso_points: &[Vec3]) -> Value {
    let comps: Vec<&crate::generator::ComponentInfo> = output.components.iter().collect();
    let mut all_gaps = Vec::new();
    let mut overlapping_bounds = 0usize;
    for i in 0..comps.len() {
        let Some(a) = comps[i].bounds_mm else {
            continue;
        };
        for j in (i + 1)..comps.len() {
            let Some(b) = comps[j].bounds_mm else {
                continue;
            };
            let gap = aabb_gap(a, b);
            if gap <= 1e-9 {
                overlapping_bounds += 1;
            }
            all_gaps.push((gap, comps[i].id.clone(), comps[j].id.clone()));
        }
    }
    all_gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let closest: Vec<Value> = all_gaps
        .iter()
        .filter(|(g, _, _)| *g > 1e-9)
        .take(20)
        .map(|(gap, a, b)| json!({"component_a": a, "component_b": b, "aabb_gap_mm": gap}))
        .collect();
    // Distance from torso-band component vertices to the shared hm08 torso
    // measurement sample cloud (nearest sample, subsampled deterministically).
    let mut proxy = Vec::new();
    for comp in &comps {
        let Some(bounds) = comp.bounds_mm else {
            continue;
        };
        if bounds[4] < 850.0 || bounds[1] > 1400.0 {
            continue;
        }
        let mut best = f64::INFINITY;
        let mut samples_used = 0usize;
        for gm in output.meshes.iter().filter(|m| m.component_id == comp.id) {
            let step = (gm.mesh.verts.len() / 800).max(1);
            for p in gm.mesh.verts.iter().step_by(step) {
                samples_used += 1;
                for q in torso_points {
                    let d = point_distance(*p, *q);
                    if d < best {
                        best = d;
                    }
                }
            }
        }
        if samples_used > 0 && best.is_finite() {
            proxy.push(json!({
                "component": comp.id,
                "min_distance_to_torso_sample_mm": best,
                "sampled_vertices": samples_used,
            }));
        }
    }
    proxy.sort_by(|a, b| {
        a["min_distance_to_torso_sample_mm"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["min_distance_to_torso_sample_mm"].as_f64().unwrap_or(0.0))
    });
    json!({
        "method": "coarse component AABB gaps and nearest-vertex distance from torso-band components to the shared hm08 torso measurement point cloud; not a full body-mesh collision guarantee",
        "component_pairs": all_gaps.len(),
        "component_pairs_with_overlapping_aabb": overlapping_bounds,
        "closest_non_overlapping_component_pairs": closest,
        "torso_proxy_clearance": proxy,
    })
}

fn rss_peak_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next().and_then(|v| v.parse().ok());
        }
    }
    None
}

/// Build the complete machine-readable M2 evidence report for one generated asset.
pub fn build_report(
    output: &GenerationOutput,
    glb: &[u8],
    wall_ms: f64,
    peak_rss_kib: Option<u64>,
) -> Result<Value> {
    ensure!(
        output.validation.ok,
        "cannot report invalid generation output"
    );
    let glb_report = validate_glb(output, glb).context("GLB validation")?;
    ensure!(
        glb_report["ok"] == true,
        "GLB validation failed: {glb_report:#}"
    );
    let interference = report_interference(output)?;
    let rig = output.rig.as_ref();
    // Measurements are carried in metadata, not sample vertices; callers
    // needing torso-proxy clearance use build_report_with_proxy.
    let clearance = report_clearance(output, &[]);
    let mode_counts: BTreeMap<String, usize> = rig
        .map(|r| {
            let mut m = BTreeMap::new();
            for c in &r.component_rigs {
                *m.entry(c.mode.clone()).or_insert(0) += 1;
            }
            m
        })
        .unwrap_or_default();
    let rig_summary = rig.map(|r| {
        json!({
            "contract": r.contract,
            "schema_version": r.schema_version,
            "base_rig": r.base_rig,
            "canonical_joint_count": r.canonical_joint_count,
            "auxiliary_joint_count": r.auxiliary_joint_count,
            "total_joints": r.joints.len(),
            "component_rigs": r.component_rigs.len(),
            "component_modes": mode_counts,
            "skinned_meshes": r.mesh_weights.len(),
            "max_influences": r.mesh_weights.values().map(|m| m.max_influences).max().unwrap_or(0),
            "weights_normalized": r.validation["weights_normalized"],
            "rest_transforms_valid": r.validation["rest_transforms_valid"],
            "inverse_bind_validated": r.validation["inverse_bind_validated"],
            "isolated_deformation_tested": r.validation["isolated_deformation_tested"],
            "isolated_deformation_passed": r.validation["isolated_deformation_passed"],
            "isolated_meshes_tested": r.validation["isolated_meshes_tested"],
            "isolated_meshes_moved": r.validation["isolated_meshes_moved"],
            "isolated_unexpected_component_moves": r.validation["isolated_unexpected_component_moves"],
            "rest_skinning_identity_max_error_mm": r.validation["rest_skinning_identity_max_error_mm"],
            "rigid_distance_max_error_mm": r.validation["rigid_distance_max_error_mm"],
            "auxiliary_chains": r.auxiliary_chains.iter().map(|c| json!({
                "id": c.id,
                "parent": c.parent,
                "component": c.component,
                "spokes": c.spokes,
                "levels": c.levels,
                "bone_count": c.bone_names.len(),
            })).collect::<Vec<_>>(),
            "pivot_consistency": "explicit rigid/articulated pivots validated against actual LAS66 rest joints (<= 0.5 mm)",
        })
    });
    let textures: Vec<Value> = output
        .texture_sets
        .iter()
        .map(|(name, t)| {
            json!({
                "name": name,
                "pattern": t.pattern,
                "size": t.size,
                "repeat": t.repeat,
                "base_color_sha256": t.base_color_sha256,
                "normal_sha256": t.normal_sha256,
                "metallic_roughness_sha256": t.metallic_roughness_sha256,
                "base_color_png_bytes": t.base_color.png.len(),
                "normal_png_bytes": t.normal.png.len(),
                "metallic_roughness_png_bytes": t.metallic_roughness.png.len(),
            })
        })
        .collect();
    let comp_texture_usage: BTreeMap<String, Vec<String>> = {
        let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for gm in &output.meshes {
            if let Some(set) = output
                .materials
                .get(&gm.material)
                .and_then(|mat| mat.texture_set.clone())
            {
                let e = m.entry(set).or_default();
                if !e.contains(&gm.component_id) {
                    e.push(gm.component_id.clone());
                }
            }
        }
        m
    };
    // Torso proxy clearance needs measurements; resolved metadata stores only
    // contract summary. Callers needing torso proximity use build_report_with_proxy.
    Ok(json!({
        "schema_version": 1,
        "status": "experimental",
        "recipe_id": output.id,
        "recipe_name": output.name,
        "recipe_revision": output.revision,
        "recipe_sha256": output.recipe_sha256,
        "generator_version": output.generator_version,
        "measurement_contract": output.measurements["id"],
        "gates": output.gates,
        "validation": {
            "ok": output.validation.ok,
            "triangles": output.validation.total_triangles,
            "vertices": output.validation.total_vertices,
            "components": output.validation.components,
            "meshes": output.validation.meshes,
            "materials": output.validation.materials,
            "bounds_mm": output.validation.bounds_mm,
            "degenerate_triangles": output.validation.total_degenerate_triangles,
            "nonmanifold_edges": output.validation.total_nonmanifold_edges,
            "boundary_edges": output.validation.total_boundary_edges,
            "winding_conflicts": output.validation.total_winding_conflicts,
            "uv_zero_area_triangles": output.validation.total_uv_zero_area_triangles,
            "nonfinite": output.validation.total_nonfinite,
            "warnings": output.validation.warnings,
            "component_triangles": output.components.iter().map(|c| json!({
                "id": c.id,
                "geometry_type": c.geometry_type,
                "material": c.material,
                "triangles": c.triangles,
                "vertices": c.vertices,
                "bounds_mm": c.bounds_mm,
                "mirrored_from": c.mirrored_from,
                "layer": c.anchor.as_ref().and_then(|a| a.get("layer")).and_then(Value::as_str),
                "region": c.anchor.as_ref().and_then(|a| a.get("region")).and_then(Value::as_str),
            })).collect::<Vec<_>>(),
        },
        "textures": {
            "sets": textures,
            "component_usage": comp_texture_usage,
        },
        "interference": interference,
        "clearance": clearance,
        "rigging": rig_summary,
        "glb": glb_report,
        "performance": {
            "generation_and_export_wall_ms": wall_ms,
            "peak_rss_kib_vmhwm": peak_rss_kib.or_else(rss_peak_kib),
            "timing_scope": "single CLI process: load measurements, resolve/generate mesh/textures/rig, encode GLB, write report",
        },
        "limits": [
            "Standalone garment/armor output only; no body mesh, full character equipping, cloth solver, animation runtime or MEC fit/mask/bind acceptance.",
            "Triangle/timing comparisons are for standalone equipment components and are not a complete-character render budget.",
            "Torso proxy clearance uses shared hm08 measurement sample points, not a full collision mesh; interference reports raw triangle crosses including intentional armor overlaps.",
            "Owner visual acceptance, animation compatibility and production promotion remain separate gates."
        ],
    }))
}

pub fn build_report_with_proxy(
    output: &GenerationOutput,
    glb: &[u8],
    wall_ms: f64,
    peak_rss_kib: Option<u64>,
    torso_points: &[Vec3],
) -> Result<Value> {
    let mut report = build_report(output, glb, wall_ms, peak_rss_kib)?;
    if !torso_points.is_empty() {
        report["clearance"] = report_clearance(output, torso_points);
    }
    Ok(report)
}

/// Count triangle-triangle intersections between two arbitrary indexed meshes.
/// Used by the Character Studio fighter pipeline to report equipment-to-body
/// clipping without duplicating the BVH implementation. Coordinates must share
/// one frame/unit; returns `(count, capped)`.
pub fn count_triangle_intersections(
    verts_a: &[Vec3],
    faces_a: &[[u32; 3]],
    verts_b: &[Vec3],
    faces_b: &[[u32; 3]],
    cap: usize,
) -> (usize, bool) {
    visit_intersections(verts_a, faces_a, verts_b, faces_b, cap, |_, _| {})
}

/// As `count_triangle_intersections`, with source face indices for diagnostics.
pub fn visit_intersections(
    verts_a: &[Vec3],
    faces_a: &[[u32; 3]],
    verts_b: &[Vec3],
    faces_b: &[[u32; 3]],
    cap: usize,
    mut visit: impl FnMut(usize, usize),
) -> (usize, bool) {
    if faces_a.is_empty() || faces_b.is_empty() || cap == 0 {
        return (0, false);
    }
    // Two surfaces usually meet in a small part of either. Search only faces
    // within the box both reach into.
    let bounds = |verts: &[Vec3], faces: &[[u32; 3]]| {
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &v in faces.iter().flatten() {
            let p = verts[v as usize];
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    };
    let (a, b) = (bounds(verts_a, faces_a), bounds(verts_b, faces_b));
    let min: Vec3 = std::array::from_fn(|k| a.0[k].max(b.0[k]));
    let max: Vec3 = std::array::from_fn(|k| a.1[k].min(b.1[k]));
    let near = |verts: &[Vec3], faces: &[[u32; 3]]| -> (Vec<usize>, Vec<Tri>) {
        let tri = |f: &[u32; 3]| {
            let [a, b, c] = f.map(|v| verts[v as usize]);
            Tri::new(a, b, c)
        };
        (faces.iter().map(tri).enumerate())
            .filter(|(_, t)| bbox_overlap(t.min, t.max, min, max))
            .unzip()
    };
    let (ids_a, a) = near(verts_a, faces_a);
    let (ids_b, b) = near(verts_b, faces_b);
    let (a, b) = (MeshBvh::over(a), MeshBvh::over(b));
    let mut visit = |x: usize, y: usize| visit(ids_a[x], ids_b[y]);
    match (a.root(), b.root()) {
        (Some(ra), Some(rb)) => count_bvh_intersections(&a, ra, &b, rb, cap, &mut visit),
        _ => (0, false),
    }
}
