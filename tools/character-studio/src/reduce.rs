#![allow(clippy::type_complexity, clippy::too_many_arguments)]
//! F6B offline attribute-aware clustering reduction proof. Canonical hm08,
//! part topology and rig are never modified; derived topologies store source
//! vertex members so compatible morphs and poses can reuse the same remapping.
use crate::animation::AnimationClip;
use crate::assets::{AssetPack, RenderMesh};
use crate::morph::{Evaluation, evaluate};
use crate::preset::CharacterState;
use crate::rig::{
    FittedRig, RigSolve, canonical_to_gltf, canonical_to_gltf_matrix, mat4_to_cols_f32,
};
use anyhow::{Context, Result, bail, ensure};
use glam::{DMat4, DVec3};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const REDUCTION_SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReductionAlgorithm {
    Qem,
    Clustering,
}

impl ReductionAlgorithm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Qem => "qem",
            Self::Clustering => "clustering",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "qem" | "constrained_qem" => Ok(Self::Qem),
            "clustering" | "legacy_clustering" => Ok(Self::Clustering),
            other => {
                bail!("unsupported reduction algorithm '{other}' (expected qem or clustering)")
            }
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Qem => "constrained attribute-aware QEM edge collapse (candidate)",
            Self::Clustering => "legacy spatial clustering (rejected production baseline)",
        }
    }
}
pub const TIERS: [usize; 5] = [7500, 5000, 2500, 1000, 400];
const BODY_REDUCIBLE_TRIANGLES: usize = 27596;

#[derive(Clone, Debug, Serialize)]
pub struct TopoRenderVertex {
    pub cluster: u32,
    pub uv: [f32; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct TopoPrimitive {
    pub material: u8,
    pub material_name: String,
    pub vertices: Vec<TopoRenderVertex>,
    pub indices: Vec<u32>,
    pub triangles: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartReducedTopology {
    pub part_id: String,
    pub source_triangle_count: usize,
    pub source_vertices: usize,
    pub clusters: Vec<Vec<u32>>,
    #[serde(default)]
    pub cluster_sources: Vec<Vec<(u32, f32)>>,
    pub cluster_weights: Vec<Vec<(u16, f32)>>,
    pub primitives: Vec<TopoPrimitive>,
    pub triangle_count: usize,
    pub render_vertex_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReducedTopology {
    pub schema_version: u32,
    pub algorithm: String,
    pub algorithm_label: String,
    pub target_triangles: usize,
    pub body_source_triangles: usize,
    pub body_triangles: usize,
    pub body_render_vertices: usize,
    pub body_clusters: Vec<Vec<u32>>,
    #[serde(default)]
    pub body_cluster_sources: Vec<Vec<(u32, f32)>>,
    pub body_cluster_weights: Vec<Vec<(u16, f32)>>,
    pub body_primitives: Vec<TopoPrimitive>,
    pub parts: Vec<PartReducedTopology>,
    pub total_humanoid_triangles: usize,
    pub total_render_vertices: usize,
    pub generation_ms: f64,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReducedMeshData {
    pub name: String,
    pub material_name: String,
    pub material: u8,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub weights: Vec<Vec<(u16, f32)>>,
    pub triangles: usize,
    pub render_vertices: usize,
}

fn normalize4(entries: &[(u16, f32)]) -> Vec<(u16, f32)> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted.truncate(4);
    let sum: f32 = sorted.iter().map(|x| x.1).sum();
    if sum <= 1e-12 {
        Vec::new()
    } else {
        sorted.into_iter().map(|(j, w)| (j, w / sum)).collect()
    }
}

fn merge_cluster_weights(weights: &[Vec<(u16, f32)>], members: &[u32]) -> Vec<(u16, f32)> {
    let mut sum = BTreeMap::<u16, f64>::new();
    for &m in members {
        if let Some(ws) = weights.get(m as usize) {
            let ws_sum: f64 = ws.iter().map(|x| x.1 as f64).sum::<f64>().max(1e-12);
            for &(j, w) in ws {
                *sum.entry(j).or_insert(0.0) += w as f64 / ws_sum;
            }
        }
    }
    let n = members.len().max(1) as f64;
    let mut v: Vec<(u16, f32)> = sum.into_iter().map(|(j, w)| (j, (w / n) as f32)).collect();
    let total: f32 = v.iter().map(|x| x.1).sum();
    if total > 1e-12 {
        for x in &mut v {
            x.1 /= total;
        }
    }
    normalize4(&v)
}

fn cluster_key(pos: [f64; 3], protected: bool, base_cell: f64) -> (i32, i32, i32, bool) {
    let cell = if protected {
        base_cell * 0.5
    } else {
        base_cell
    };
    (
        (pos[0] / cell).floor() as i32,
        (pos[1] / cell).floor() as i32,
        (pos[2] / cell).floor() as i32,
        protected,
    )
}

/// Reduce an indexed triangle mesh (render vertices already split by UV/seam)
/// by attribute-preserving spatial clustering. Returns (triangles, primitives,
/// clusters, cluster_weights, render_vert_count, source_cluster_of_vertex).
fn cluster_mesh(
    source_positions: &[[f64; 3]],
    source_triangles: &[[u32; 3]],
    source_triangle_uvs: &[[[f32; 2]; 3]],
    source_triangle_materials: &[u8],
    material_names: &BTreeMap<u8, String>,
    cluster_members: &[Vec<u32>],
    weights: &[Vec<(u16, f32)>],
    protected: &[bool],
    cell: f64,
) -> (
    usize,
    Vec<TopoPrimitive>,
    Vec<Vec<u32>>,
    Vec<Vec<(u16, f32)>>,
    usize,
) {
    // Cluster assignment uses canonical vertex positions.
    let mut key_to_cluster = BTreeMap::<(i32, i32, i32, bool), u32>::new();
    let mut clusters: Vec<Vec<u32>> = Vec::new();
    let mut vertex_cluster = vec![u32::MAX; source_positions.len()];
    for (vi, &pos) in source_positions.iter().enumerate() {
        let k = cluster_key(pos, protected.get(vi).copied().unwrap_or(false), cell);
        let ci = *key_to_cluster.entry(k).or_insert_with(|| {
            let id = clusters.len() as u32;
            clusters.push(Vec::new());
            id
        });
        vertex_cluster[vi] = ci;
        // members are original canonical/part vertex indices, not render copies
        clusters[ci as usize].push(vi as u32);
    }
    let _ = cluster_members;
    let cluster_weights: Vec<Vec<(u16, f32)>> = clusters
        .iter()
        .map(|m| merge_cluster_weights(weights, m))
        .collect();
    // Build per-material primitives preserving original UV corners.
    let mut by_mat = BTreeMap::<u8, Vec<([u32; 3], [[f32; 2]; 3])>>::new();
    for (ti, tri) in source_triangles.iter().enumerate() {
        let mapped = tri.map(|v| vertex_cluster[v as usize]);
        if mapped[0] == mapped[1] || mapped[1] == mapped[2] || mapped[0] == mapped[2] {
            continue;
        }
        by_mat
            .entry(source_triangle_materials[ti])
            .or_default()
            .push((mapped, source_triangle_uvs[ti]));
    }
    let mut primitives = Vec::new();
    let mut tri_count = 0usize;
    let mut rv_count = 0usize;
    for (mat, tris) in by_mat {
        let mut map = BTreeMap::<(u32, u32, u32), u32>::new();
        let mut vertices = Vec::new();
        let mut indices = Vec::with_capacity(tris.len() * 3);
        for (tri, uvs) in &tris {
            for (k, &c) in tri.iter().enumerate() {
                let uv = uvs[k];
                let key = (
                    c,
                    (uv[0] * 8192.0).round() as u32,
                    (uv[1] * 8192.0).round() as u32,
                );
                let idx = *map.entry(key).or_insert_with(|| {
                    let i = vertices.len() as u32;
                    vertices.push(TopoRenderVertex { cluster: c, uv });
                    i
                });
                indices.push(idx);
            }
        }
        tri_count += tris.len();
        rv_count += vertices.len();
        primitives.push(TopoPrimitive {
            material: mat,
            material_name: material_names
                .get(&mat)
                .cloned()
                .unwrap_or_else(|| format!("material_{mat}")),
            vertices,
            indices,
            triangles: tris.len(),
        });
    }
    (tri_count, primitives, clusters, cluster_weights, rv_count)
}

fn count_mapped_triangles(source_triangles: &[[u32; 3]], vertex_cluster: &[u32]) -> usize {
    source_triangles
        .iter()
        .filter(|tri| {
            let a = vertex_cluster[tri[0] as usize];
            let b = vertex_cluster[tri[1] as usize];
            let c = vertex_cluster[tri[2] as usize];
            a != b && b != c && a != c
        })
        .count()
}

fn body_triangles_for_state(
    pack: &AssetPack,
    state: &CharacterState,
    base_positions: &[f32],
) -> (
    Vec<[u32; 3]>,
    Vec<[[f32; 2]; 3]>,
    Vec<u8>,
    Vec<Vec<(u16, f32)>>,
) {
    let _ = state;
    let mut tris = Vec::new();
    let mut uvs = Vec::new();
    let mut mats = Vec::new();
    let body_group = pack.groups.iter().position(|g| g == "body");
    for (ti, tri) in pack.render.triangle_sources.iter().enumerate() {
        if body_group.is_some_and(|g| g != tri.group_id as usize) {
            continue;
        }
        let _ = ti;
        let ids = tri.corners.map(|c| c.vertex);
        let uv = tri.corners.map(|c| pack.base_uvs[c.uv as usize]);
        // Skip degenerate canonical indices? keep; cluster stage drops.
        tris.push(ids);
        uvs.push(uv);
        mats.push(tri.material);
    }
    let _ = base_positions;
    (tris, uvs, mats, pack.rig.weights.clone())
}

fn material_names(render: &RenderMesh) -> BTreeMap<u8, String> {
    render
        .materials
        .iter()
        .map(|m| (m.id, m.key.to_string()))
        .collect()
}

fn fit_protection(pack: &AssetPack, base_positions: &[f32], n: usize) -> Vec<bool> {
    let mut prot = vec![false; n];
    let mut zmax = f64::NEG_INFINITY;
    for i in 0..n.min(pack.base_positions.len()) {
        zmax = zmax.max(base_positions[i * 3 + 2] as f64);
    }
    let mut hands = Vec::new();
    let mut feet = Vec::new();
    if let Ok(f) = pack.rig.fit(base_positions) {
        for j in &f.joints {
            if matches!(
                j.name.as_str(),
                "mixamorig:LeftHand"
                    | "mixamorig:RightHand"
                    | "mixamorig:LeftHandIndex2"
                    | "mixamorig:RightHandIndex2"
            ) {
                hands.push(j.bind_head);
            }
            if matches!(
                j.name.as_str(),
                "mixamorig:LeftFoot" | "mixamorig:RightFoot"
            ) {
                feet.push(j.bind_head);
            }
        }
    }
    for i in 0..n {
        let p = DVec3::new(
            base_positions[i * 3] as f64,
            base_positions[i * 3 + 1] as f64,
            base_positions[i * 3 + 2] as f64,
        );
        // head face/ears, hands/fingers, feet are protected at finer cluster resolution
        if p.z > zmax - 0.29 && p.y > -0.07 {
            prot[i] = true;
        }
        if hands.iter().any(|h| p.distance(*h) < 0.14) {
            prot[i] = true;
        }
        if feet.iter().any(|h| p.distance(*h) < 0.11) {
            prot[i] = true;
        }
    }
    prot
}

fn part_source_positions(
    asset: &crate::parts::PartAsset,
    inst: &crate::parts::PartInstance,
    base_positions: &[f32],
    fitted: Option<&FittedRig>,
) -> Vec<[f64; 3]> {
    let mut rest = asset
        .rest_positions(inst, base_positions, fitted)
        .unwrap_or_else(|_| vec![[0.; 3]; asset.mesh.vertex_count]);
    if asset.part_id == "cc0_elegant_blouse" && inst.corrections {
        let names: Vec<String> = fitted
            .map(|f| f.joints.iter().map(|j| j.name.clone()).collect())
            .unwrap_or_default();
        let _ = crate::f3::apply_blouse_corrective(
            &mut rest,
            &asset.weights,
            fitted,
            None,
            &names,
            None,
        );
    }
    rest.into_iter()
        .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
        .collect()
}

fn part_triangle_uvs(
    asset: &crate::parts::PartAsset,
) -> (Vec<[u32; 3]>, Vec<[[f32; 2]; 3]>, Vec<u8>) {
    let mut tris = Vec::new();
    let mut uvs = Vec::new();
    let mut mats = Vec::new();
    for (t, tri) in asset.mesh.triangle_vertices.iter().enumerate() {
        let ids = *tri;
        let uv = [
            asset.mesh.uvs[asset.mesh.indices[t * 3] as usize],
            asset.mesh.uvs[asset.mesh.indices[t * 3 + 1] as usize],
            asset.mesh.uvs[asset.mesh.indices[t * 3 + 2] as usize],
        ];
        tris.push(ids);
        uvs.push(uv);
        mats.push(0);
    }
    (tris, uvs, mats)
}

fn reduce_part_to_target(
    asset: &crate::parts::PartAsset,
    inst: &crate::parts::PartInstance,
    base_positions: &[f32],
    fitted: Option<&FittedRig>,
    target: usize,
) -> (PartReducedTopology, Vec<bool>) {
    let pos = part_source_positions(asset, inst, base_positions, fitted);
    let (tris, uvs, mats) = part_triangle_uvs(asset);
    let prot = vec![false; asset.mesh.vertex_count];
    let mut names = BTreeMap::new();
    names.insert(0u8, format!("part_{}", asset.part_id));
    let mut lo = 0.004_f64;
    let mut hi = 0.35_f64;
    let mut best: Option<(
        usize,
        Vec<TopoPrimitive>,
        Vec<Vec<u32>>,
        Vec<Vec<(u16, f32)>>,
        usize,
    )> = None;
    let mut best_diff = usize::MAX;
    for _ in 0..22 {
        let mid = (lo * hi).sqrt();
        // build mapping to count quickly
        let mut keys = BTreeMap::new();
        let mut vc = vec![0u32; pos.len()];
        let mut cl = Vec::new();
        for (vi, &p) in pos.iter().enumerate() {
            let k = cluster_key(p, prot[vi], mid);
            let ci = *keys.entry(k).or_insert_with(|| {
                let id = cl.len() as u32;
                cl.push(Vec::<u32>::new());
                id
            });
            vc[vi] = ci;
            cl[ci as usize].push(vi as u32);
        }
        let count = count_mapped_triangles(&tris, &vc);
        let diff = count.abs_diff(target);
        if diff < best_diff {
            best_diff = diff;
            best = Some(cluster_mesh(
                &pos,
                &tris,
                &uvs,
                &mats,
                &names,
                &cl,
                &asset.weights,
                &prot,
                mid,
            ));
        }
        if count > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (tri_count, primitives, clusters, cw, rv) = best.unwrap();
    let topo = PartReducedTopology {
        part_id: asset.part_id.clone(),
        source_triangle_count: tris.len(),
        source_vertices: pos.len(),
        clusters,
        cluster_sources: Vec::new(),
        cluster_weights: cw,
        primitives,
        triangle_count: tri_count,
        render_vertex_count: rv,
    };
    (topo, prot)
}

fn part_budget(tier: usize, orig: usize, ratio: f64) -> usize {
    ((tier as f64 * ratio).round() as usize)
        .min(orig)
        .max(4.min(orig))
}

fn reduce_body_to_target(
    pack: &AssetPack,
    base_positions: &[f32],
    tris: &[[u32; 3]],
    uvs: &[[[f32; 2]; 3]],
    mats: &[u8],
    weights: &[Vec<(u16, f32)>],
    target: usize,
) -> (
    usize,
    Vec<TopoPrimitive>,
    Vec<Vec<u32>>,
    Vec<Vec<(u16, f32)>>,
    usize,
    Vec<bool>,
    f64,
) {
    let n = base_positions.len() / 3;
    let pos: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            [
                base_positions[i * 3] as f64,
                base_positions[i * 3 + 1] as f64,
                base_positions[i * 3 + 2] as f64,
            ]
        })
        .collect();
    let prot = fit_protection(pack, base_positions, n);
    let names = material_names(&pack.render);
    let mut lo = 0.008_f64;
    let mut hi = 0.25_f64;
    let mut best = None;
    let mut best_diff = usize::MAX;
    let mut best_cell = lo;
    for _ in 0..20 {
        let mid = (lo * hi).sqrt();
        let mut keys = BTreeMap::new();
        let mut vc = vec![0u32; n];
        let mut cl = Vec::new();
        for (vi, &p) in pos.iter().enumerate() {
            let k = cluster_key(p, prot[vi], mid);
            let ci = *keys.entry(k).or_insert_with(|| {
                let id = cl.len() as u32;
                cl.push(Vec::<u32>::new());
                id
            });
            vc[vi] = ci;
            cl[ci as usize].push(vi as u32);
        }
        let count = count_mapped_triangles(tris, &vc);
        let diff = count.abs_diff(target);
        if diff < best_diff {
            best_diff = diff;
            best_cell = mid;
            best = Some(cluster_mesh(
                &pos, tris, uvs, mats, &names, &cl, weights, &prot, mid,
            ));
        }
        if count > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (tri_count, primitives, clusters, cw, rv) = best.unwrap();
    (tri_count, primitives, clusters, cw, rv, prot, best_cell)
}

/// Build the legacy clustering derivative for comparison evidence. Canonical
/// assets are not modified.
fn build_topology_clustered(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
) -> Result<ReducedTopology> {
    let start = std::time::Instant::now();
    let mut st = state.clone();
    st.rig = None;
    st.dynamics = None;
    st.cloth = None;
    let base_eval = evaluate(pack, &st).map_err(|e| anyhow::anyhow!(e))?;
    let base = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions);
    let fitted = pack.rig.fit(base).ok();
    let (tris, uvs, mats, weights) = body_triangles_for_state(pack, state, base);
    let mut body_tris = tris;
    let mut body_uvs = uvs;
    let mut body_mats = mats;
    // Apply coverage mask omission to body reference triangles if blouse visible and mask enabled.
    let mut orig_counts = Vec::new();
    // Determine visible reducible parts and original counts; weapons/shields remain rigid untouched.
    let reducible_parts = [
        "ash_swept",
        "short_swept",
        "knee_cloak",
        "belt_pouch",
        "wrist_bracer",
        "cc0_elegant_blouse",
    ];
    let mut part_budgets = BTreeMap::<String, usize>::new();
    let mut capped_budget = 0usize;
    for id in reducible_parts {
        let Some(asset) = pack.parts.get(id) else {
            continue;
        };
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        if !inst.visible {
            continue;
        }
        let orig = asset.mesh.triangle_count;
        let ratio = match id {
            "short_swept" => 0.14,
            "cc0_elegant_blouse" => 0.22,
            "knee_cloak" => 0.05,
            "belt_pouch" => 0.055,
            "wrist_bracer" => 0.055,
            _ => 0.05,
        };
        let b = part_budget(tier, orig, ratio);
        part_budgets.insert(id.to_string(), b);
        capped_budget += b;
        orig_counts.push((id.to_string(), orig, b));
    }
    let body_target = tier
        .saturating_sub(capped_budget)
        .max(80)
        .min(body_tris.len());
    let (
        body_tri_count,
        body_primitives,
        body_clusters,
        body_cluster_weights,
        body_rv,
        _prot,
        cell,
    ) = reduce_body_to_target(
        pack,
        base,
        &body_tris,
        &body_uvs,
        &body_mats,
        &weights,
        body_target,
    );
    let _ = (&mut body_tris, &mut body_uvs, &mut body_mats);
    let mut parts = Vec::new();
    for id in reducible_parts {
        let Some(asset) = pack.parts.get(id) else {
            continue;
        };
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        if !inst.visible {
            continue;
        }
        let target = *part_budgets.get(id).unwrap_or(&asset.mesh.triangle_count);
        let (topo, _) = reduce_part_to_target(asset, &inst, base, fitted.as_ref(), target);
        parts.push(topo);
    }
    let total_tris = body_tri_count + parts.iter().map(|p| p.triangle_count).sum::<usize>();
    let total_rv = body_rv + parts.iter().map(|p| p.render_vertex_count).sum::<usize>();
    Ok(ReducedTopology {
        schema_version: REDUCTION_SCHEMA_VERSION,
        algorithm: "clustering".into(),
        algorithm_label: ReductionAlgorithm::Clustering.label().into(),
        target_triangles: tier,
        body_source_triangles: BODY_REDUCIBLE_TRIANGLES, body_triangles: body_tri_count,
        body_render_vertices: body_rv, body_clusters, body_cluster_sources: Vec::new(),
        body_cluster_weights, body_primitives, parts,
        total_humanoid_triangles: total_tris, total_render_vertices: total_rv,
        generation_ms: start.elapsed().as_secs_f64() * 1000.0,
        notes: vec![
            format!("Adaptive attribute-preserving spatial clustering; body cell {:.4} m with finer protected head/hand/foot cells.", cell),
            "Original UV corners are retained per surviving triangle via separate render vertices; canonical hm08, rig and weights remain unchanged.".into(),
            "Weapon/shield rigid proxies remain untouched and are tracked separately from the complete-humanoid tier budget.".into(),
            "Offline authored derivative only; no runtime LOD selection or renderer integration (R3D-6/F6 boundary).".into(),
            format!("Part targets (original -> target): {:?}", orig_counts),
        ],
    })
}

fn weights_from_sources(
    sources: &[Vec<(u32, f32)>],
    canonical_weights: &[Vec<(u16, f32)>],
) -> Vec<Vec<(u16, f32)>> {
    let mut out = Vec::with_capacity(sources.len());
    for map in sources {
        let mut sum = BTreeMap::<u16, f64>::new();
        for &(vi, sw) in map {
            if let Some(ws) = canonical_weights.get(vi as usize) {
                for &(j, w) in ws {
                    *sum.entry(j).or_insert(0.0) += w as f64 * sw as f64;
                }
            }
        }
        let mut vals: Vec<(u16, f32)> = sum.into_iter().map(|(j, w)| (j, w as f32)).collect();
        let total: f32 = vals.iter().map(|x| x.1).sum();
        if total > 1e-12 {
            for x in &mut vals {
                x.1 /= total;
            }
        }
        out.push(normalize4(&vals));
    }
    out
}

fn joint_region_importance(
    weights: &[(u16, f32)],
    joints: &[crate::rig::RigJoint],
    pos: [f64; 3],
    head_center: Option<DVec3>,
    rigid: bool,
) -> f64 {
    let mut hand = 0.0_f64;
    let mut finger = 0.0_f64;
    let mut head = 0.0_f64;
    let mut foot = 0.0_f64;
    let mut max_w = 0.0_f64;
    for &(j, w) in weights {
        let w = w as f64;
        max_w = max_w.max(w);
        let Some(spec) = joints.get(j as usize) else {
            continue;
        };
        let name = spec.name.as_str();
        if name.contains("Hand") {
            hand += w;
            if ["Index", "Middle", "Ring", "Pinky", "Thumb"]
                .iter()
                .any(|d| name.contains(d))
            {
                finger += w;
            }
        }
        if name.ends_with("Head") {
            head += w;
        }
        if name.contains("Foot") || name.contains("Toe") {
            foot += w;
        }
    }
    let mut imp = 1.0 + 4.0 * (1.0 - max_w.clamp(0.0, 1.0));
    if hand > 0.15 {
        imp *= 2.0;
        if finger > 0.15 {
            imp *= 6.0;
        }
    }
    if head > 0.15 {
        imp *= 8.0;
        if let Some(hc) = head_center {
            // Pointed/side ear and temple bands get an extra guard.
            if pos[0].abs() > 0.062 && pos[2] > hc.z + 0.015 && pos[2] < hc.z + 0.22 {
                imp *= 1.8;
            }
        }
    }
    if foot > 0.15 {
        imp *= 3.5;
    }
    if rigid {
        imp *= 2.5;
    }
    imp.clamp(0.05, 50.0)
}

fn body_qem_input(
    pack: &AssetPack,
    base_positions: &[f32],
    fitted: Option<&FittedRig>,
    masked_source_faces: &BTreeSet<u32>,
) -> crate::qem::QemInput {
    let n = base_positions.len() / 3;
    let positions: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            [
                base_positions[i * 3] as f64,
                base_positions[i * 3 + 1] as f64,
                base_positions[i * 3 + 2] as f64,
            ]
        })
        .collect();
    let head_center = fitted.as_ref().and_then(|f| {
        f.joints
            .iter()
            .find(|j| j.name == "mixamorig:Head")
            .map(|j| j.bind_head)
    });
    let mut faces = Vec::with_capacity(pack.render.triangle_sources.len());
    let mut vertex_material = vec![0u16; n];
    for (ti, t) in pack.render.triangle_sources.iter().enumerate() {
        if masked_source_faces.contains(&(ti as u32)) {
            continue;
        }
        let tri = t.corners.map(|c| c.vertex);
        for &v in &tri {
            if let Some(bits) = vertex_material.get_mut(v as usize) {
                *bits |= 1u16 << t.material.min(15);
            }
        }
        faces.push(crate::qem::QemInputFace {
            verts: tri,
            uvs: t.corners.map(|c| pack.base_uvs[c.uv as usize]),
            material: t.material,
        });
    }
    let importance = (0..n)
        .map(|i| {
            let mut imp = if pack.rig.weights.get(i).is_some_and(|w| !w.is_empty()) {
                joint_region_importance(
                    &pack.rig.weights[i],
                    &pack.rig.spec.joints,
                    positions[i],
                    head_center,
                    false,
                )
            } else {
                1.0
            };
            // Eyes, teeth and eyelashes are small helper shells; keep them
            // intact at close-up tiers instead of spending collapses there.
            if vertex_material[i] & !1u16 != 0 {
                imp *= 6.0;
            }
            imp.clamp(0.05, 50.0)
        })
        .collect();
    crate::qem::QemInput {
        positions,
        importance,
        locked: vec![false; n],
        faces,
    }
}

fn part_qem_input(
    asset: &crate::parts::PartAsset,
    inst: &crate::parts::PartInstance,
    base_positions: &[f32],
    fitted: Option<&FittedRig>,
    pack: &AssetPack,
) -> crate::qem::QemInput {
    let rest = part_source_positions(asset, inst, base_positions, fitted);
    let positions: Vec<[f64; 3]> = rest.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let head_center = fitted.and_then(|f| {
        f.joints
            .iter()
            .find(|j| j.name == "mixamorig:Head")
            .map(|j| j.bind_head)
    });
    let rig_weights = &asset.weights;
    let importance = (0..asset.mesh.vertex_count)
        .map(|i| {
            if rig_weights.get(i).is_some_and(|w| !w.is_empty()) {
                joint_region_importance(
                    &rig_weights[i],
                    &pack.rig.spec.joints,
                    positions[i],
                    head_center,
                    asset.rigid_joint.is_some(),
                )
            } else {
                if asset.rigid_joint.is_some() {
                    2.5
                } else {
                    1.0
                }
            }
        })
        .collect();
    let mut faces = Vec::with_capacity(asset.mesh.triangle_count);
    for (ti, tri) in asset.mesh.triangle_vertices.iter().enumerate() {
        let uv = [
            asset.mesh.uvs[asset.mesh.indices[ti * 3] as usize],
            asset.mesh.uvs[asset.mesh.indices[ti * 3 + 1] as usize],
            asset.mesh.uvs[asset.mesh.indices[ti * 3 + 2] as usize],
        ];
        faces.push(crate::qem::QemInputFace {
            verts: *tri,
            uvs: uv,
            material: 0,
        });
    }
    crate::qem::QemInput {
        positions,
        importance,
        locked: vec![false; asset.mesh.vertex_count],
        faces,
    }
}

fn primitives_from_qem_faces(
    faces: &[crate::qem::QemOutputFace],
    material_names: &BTreeMap<u8, String>,
) -> (usize, Vec<TopoPrimitive>, usize) {
    let mut by_mat = BTreeMap::<u8, Vec<&crate::qem::QemOutputFace>>::new();
    for f in faces {
        by_mat.entry(f.material).or_default().push(f);
    }
    let mut primitives = Vec::new();
    let mut tri_count = 0usize;
    let mut rv_count = 0usize;
    for (mat, tris) in by_mat {
        let mut map = BTreeMap::<(u32, u32, u32), u32>::new();
        let mut vertices = Vec::new();
        let mut indices = Vec::with_capacity(tris.len() * 3);
        for f in &tris {
            for (k, &cluster) in f.verts.iter().enumerate() {
                let uv = f.uvs[k];
                let key = (
                    cluster,
                    (uv[0] * 8192.0).round() as u32,
                    (uv[1] * 8192.0).round() as u32,
                );
                let idx = *map.entry(key).or_insert_with(|| {
                    let i = vertices.len() as u32;
                    vertices.push(TopoRenderVertex { cluster, uv });
                    i
                });
                indices.push(idx);
            }
        }
        tri_count += tris.len();
        rv_count += vertices.len();
        primitives.push(TopoPrimitive {
            material: mat,
            material_name: material_names
                .get(&mat)
                .cloned()
                .unwrap_or_else(|| format!("material_{mat}")),
            vertices,
            indices,
            triangles: tris.len(),
        });
    }
    (tri_count, primitives, rv_count)
}

/// Build the constrained QEM derivative topology for a reference state.
pub(crate) fn build_topology_qem(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    equipment_mask: &BTreeSet<u32>,
    fit_locks: &BTreeSet<u32>,
) -> Result<ReducedTopology> {
    let start = std::time::Instant::now();
    let mut st = state.clone();
    st.rig = None;
    st.dynamics = None;
    st.cloth = None;
    let base_eval = evaluate(pack, &st).map_err(|e| anyhow::anyhow!(e))?;
    let base = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions);
    let fitted = pack.rig.fit(base).ok();
    let reducible_parts = pack.parts.parts.iter().filter(|a| {
        matches!(
            a.part_id.as_str(),
            "ash_swept"
                | "short_swept"
                | "knee_cloak"
                | "belt_pouch"
                | "wrist_bracer"
                | "cc0_elegant_blouse"
        ) || (a.part_id.starts_with("watch_") && a.attachment.is_none())
    });
    let mut parts = Vec::new();
    let mut orig_counts = Vec::new();
    let mut notes = Vec::new();
    for asset in reducible_parts {
        let id = asset.part_id.as_str();
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        if !inst.visible {
            continue;
        }
        let orig = asset.mesh.triangle_count;
        let ratio = match id {
            "short_swept" | "ash_swept" => 0.08,
            "watch_gambeson" => 0.113,
            "watch_hose" => 0.078,
            "watch_gloves" => 0.09,
            "watch_cuirass" => 0.075,
            "watch_belt" => 0.044,
            _ if id.starts_with("watch_") => 0.027,
            "cc0_elegant_blouse" => 0.22,
            "knee_cloak" => 0.05,
            "belt_pouch" => 0.055,
            "wrist_bracer" => 0.055,
            _ => 0.05,
        };
        let target = part_budget(tier, orig, ratio);
        let input = part_qem_input(asset, &inst, base, fitted.as_ref(), pack);
        let out = crate::qem::simplify(&input, target, 0.05);
        let mut names = BTreeMap::new();
        names.insert(0u8, format!("part_{}", asset.part_id));
        let (tri_count, primitives, rv) = primitives_from_qem_faces(&out.faces, &names);
        let clusters: Vec<Vec<u32>> = out
            .vertex_sources
            .iter()
            .map(|s| s.iter().map(|(id, _)| *id).collect())
            .collect();
        let cw = weights_from_sources(&out.vertex_sources, &asset.weights);
        orig_counts.push((id.to_string(), orig, target, tri_count));
        if out.stopped_early {
            notes.push(format!(
                "{} QEM stopped at {} triangles (target {}) due to topology/boundary constraints.",
                asset.part_id, tri_count, target
            ));
        }
        parts.push(PartReducedTopology {
            part_id: asset.part_id.clone(),
            source_triangle_count: orig,
            source_vertices: asset.mesh.vertex_count,
            clusters,
            cluster_sources: out.vertex_sources,
            cluster_weights: cw,
            primitives,
            triangle_count: tri_count,
            render_vertex_count: rv,
        });
    }
    let part_tris: usize = parts.iter().map(|p| p.triangle_count).sum();
    // Stable equipment-specific body mask: omit canonical body triangles
    // already covered by garment masks before QEM so hidden skin never pokes
    // through a simplified garment and collapses are spent on visible surface.
    let mut masked_source_faces = equipment_mask.clone();
    for asset in &pack.parts.parts {
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        if inst.visible && inst.apply_body_mask {
            masked_source_faces.extend(asset.masked_triangles.iter().copied());
        }
    }
    let mut body_input = body_qem_input(pack, base, fitted.as_ref(), &masked_source_faces);
    for &source in fit_locks {
        body_input.locked[source as usize] = true;
    }
    let body_visible_source_triangles = body_input.faces.len();
    let body_source_triangles = pack.render.triangle_count;
    let body_target = tier
        .saturating_sub(part_tris)
        .max(80)
        .min(body_visible_source_triangles);
    let body_out = crate::qem::simplify(&body_input, body_target, 0.05);
    let names = material_names(&pack.render);
    let (body_tri_count, body_primitives, body_rv) =
        primitives_from_qem_faces(&body_out.faces, &names);
    let body_clusters: Vec<Vec<u32>> = body_out
        .vertex_sources
        .iter()
        .map(|s| s.iter().map(|(id, _)| *id).collect())
        .collect();
    let body_cluster_weights = weights_from_sources(&body_out.vertex_sources, &pack.rig.weights);
    let total_tris = body_tri_count + part_tris;
    let total_rv = body_rv + parts.iter().map(|p| p.render_vertex_count).sum::<usize>();
    if body_out.stopped_early {
        notes.push(format!(
            "Body QEM stopped at {} triangles (target {}) due to boundary/topology constraints.",
            body_tri_count, body_target
        ));
    }
    notes.insert(
        0,
        format!(
            "Constrained attribute-aware QEM edge collapse ({}); body source {} triangles ({} visible after stable garment mask; {} masked source faces omitted) -> {} triangles, locked {} exposed-boundary / {} material-boundary vertices, {} collapses.",
            ReductionAlgorithm::Qem.label(),
            body_source_triangles,
            body_visible_source_triangles,
            masked_source_faces.len(),
            body_tri_count,
            body_out.locked_boundary_vertices,
            body_out.locked_material_vertices,
            body_out.collapsed_edges
        ),
    );
    notes.push("Protected-region quadric weights: head/face 8x + ear/temple guard, fingers up to 12x, hands 2x, blended joint loops 1–5x, feet 3.5x, eyes/teeth/lashes 6x; flattened regions collapse first. Face material assignments and per-corner UVs are preserved; original hm08 vertices, source part geometry and rig remain untouched.".into());
    notes.push("Reduced vertices carry normalized linear source maps over canonical hm08 vertices so compatible morphs, weights and skinning reuse the same derivative topology. Rigid weapons/shields remain untouched and are reported separately from the humanoid tier budget.".into());
    notes.push("Offline authored derivative only; no runtime LOD selection or renderer integration (R3D-6/F6 boundary).".into());
    notes.push(format!(
        "Part targets (original -> target -> actual): {:?}",
        orig_counts
    ));
    Ok(ReducedTopology {
        schema_version: REDUCTION_SCHEMA_VERSION,
        algorithm: "qem".into(),
        algorithm_label: ReductionAlgorithm::Qem.label().into(),
        target_triangles: tier,
        body_source_triangles,
        body_triangles: body_tri_count,
        body_render_vertices: body_rv,
        body_clusters,
        body_cluster_sources: body_out.vertex_sources,
        body_cluster_weights,
        body_primitives,
        parts,
        total_humanoid_triangles: total_tris,
        total_render_vertices: total_rv,
        generation_ms: start.elapsed().as_secs_f64() * 1000.0,
        notes,
    })
}

pub fn build_topology_with_algorithm(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    algorithm: ReductionAlgorithm,
) -> Result<ReducedTopology> {
    ensure!(
        TIERS.contains(&tier),
        "target must be one of 5000, 2500, 1000, 400"
    );
    match algorithm {
        ReductionAlgorithm::Qem => {
            build_topology_qem(pack, state, tier, &BTreeSet::new(), &BTreeSet::new())
        }
        ReductionAlgorithm::Clustering => build_topology_clustered(pack, state, tier),
    }
}

/// Build a derived topology (default quality QEM candidate) for a reference
/// state. Canonical assets are not modified.
pub fn build_topology(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
) -> Result<ReducedTopology> {
    build_topology_with_algorithm(pack, state, tier, ReductionAlgorithm::Qem)
}

fn instance_primitive(
    prim: &TopoPrimitive,
    cluster_positions: &[DVec3],
    cluster_normals: &[DVec3],
    cluster_weights: &[Vec<(u16, f32)>],
    solve: Option<(&FittedRig, &RigSolve)>,
) -> ReducedMeshData {
    let mut positions = Vec::with_capacity(prim.vertices.len());
    let mut normals = Vec::with_capacity(prim.vertices.len());
    let mut weights_out = Vec::with_capacity(prim.vertices.len());
    let uvs = prim.vertices.iter().map(|v| v.uv).collect();
    for v in &prim.vertices {
        let c = v.cluster as usize;
        let mut p = cluster_positions[c];
        let n = cluster_normals[c];
        if let Some((fitted, solve)) = solve {
            let mut sk = DVec3::ZERO;
            for &(j, w) in &cluster_weights[c] {
                let m =
                    solve.posed_world[j as usize] * fitted.joints[j as usize].bind_world.inverse();
                sk += m.transform_point3(p) * w as f64;
            }
            p = sk;
        }
        positions.push(p.as_vec3().to_array());
        normals.push(n.as_vec3().to_array());
        weights_out.push(cluster_weights[c].clone());
    }
    ReducedMeshData {
        name: prim.material_name.clone(),
        material_name: prim.material_name.clone(),
        material: prim.material,
        positions,
        normals,
        uvs,
        indices: prim.indices.clone(),
        weights: weights_out,
        triangles: prim.triangles,
        render_vertices: prim.vertices.len(),
    }
}

fn compute_cluster_geometry(
    clusters: &[Vec<u32>],
    cluster_sources: &[Vec<(u32, f32)>],
    source_positions: &[DVec3],
    primitives: &[TopoPrimitive],
) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut positions = vec![DVec3::ZERO; clusters.len()];
    let use_sources = cluster_sources.len() == clusters.len() && !cluster_sources.is_empty();
    for (ci, members) in clusters.iter().enumerate() {
        let mut sum = DVec3::ZERO;
        if use_sources {
            let mut wsum = 0.0_f64;
            for &(m, w) in &cluster_sources[ci] {
                if let Some(p) = source_positions.get(m as usize) {
                    let w = w as f64;
                    sum += *p * w;
                    wsum += w;
                }
            }
            positions[ci] = if wsum > 1e-12 {
                sum / wsum
            } else {
                DVec3::ZERO
            };
        } else {
            for &m in members {
                sum += source_positions[m as usize];
            }
            positions[ci] = sum / members.len().max(1) as f64;
        }
    }
    let mut normals = vec![DVec3::ZERO; clusters.len()];
    for prim in primitives {
        for tri in prim.indices.chunks_exact(3) {
            let a = prim.vertices[tri[0] as usize].cluster as usize;
            let b = prim.vertices[tri[1] as usize].cluster as usize;
            let c = prim.vertices[tri[2] as usize].cluster as usize;
            let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
            normals[a] += n;
            normals[b] += n;
            normals[c] += n;
        }
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    (positions, normals)
}

/// Instantiate a reduced topology at a state/morph (positions from source
/// members) with optional pose skinning.
pub fn instantiate(
    pack: &AssetPack,
    topo: &ReducedTopology,
    state: &CharacterState,
    posed: bool,
) -> Result<(
    BTreeMap<String, Vec<ReducedMeshData>>,
    Option<(FittedRig, RigSolve)>,
)> {
    let mut st = state.clone();
    st.rig = None;
    st.dynamics = None;
    st.cloth = None;
    let base_eval = evaluate(pack, &st).map_err(|e| anyhow::anyhow!(e))?;
    let base = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions);
    let fitted = pack.rig.fit(base).ok();
    let solve = if posed {
        let rs = state
            .rig
            .as_ref()
            .and_then(|v| pack.rig.parse_state(v).ok());
        match (fitted.as_ref(), rs) {
            (Some(f), Some(mut rs)) => {
                // Match evaluate(): grip-pose digit overrides are part of the
                // posed derivative as well as the canonical body.
                crate::equipment::apply_grip_pose(pack, state, &mut rs, Some(f), Some(base))
                    .map_err(|e| anyhow::anyhow!(e))?;
                Some(
                    pack.rig
                        .solve_pose(f, &rs)
                        .map_err(|e| anyhow::anyhow!(e))?,
                )
            }
            _ => None,
        }
    } else {
        None
    };
    let source_pos: Vec<DVec3> = (0..base.len() / 3)
        .map(|i| {
            DVec3::new(
                base[i * 3] as f64,
                base[i * 3 + 1] as f64,
                base[i * 3 + 2] as f64,
            )
        })
        .collect();
    let (body_cp, body_cn) = compute_cluster_geometry(
        &topo.body_clusters,
        &topo.body_cluster_sources,
        &source_pos,
        &topo.body_primitives,
    );
    let pose_ref = match (&fitted, &solve) {
        (Some(f), Some(s)) => Some((f, s)),
        _ => None,
    };
    let mut out = BTreeMap::new();
    let mut body = Vec::new();
    for prim in &topo.body_primitives {
        body.push(instance_primitive(
            prim,
            &body_cp,
            &body_cn,
            &topo.body_cluster_weights,
            pose_ref,
        ));
    }
    out.insert("body".into(), body);
    for ptopo in &topo.parts {
        let Some(asset) = pack.parts.get(&ptopo.part_id) else {
            continue;
        };
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        let rest = part_source_positions(asset, &inst, base, fitted.as_ref());
        let spos: Vec<DVec3> = rest.iter().map(|p| DVec3::new(p[0], p[1], p[2])).collect();
        let (cp, cn) = compute_cluster_geometry(
            &ptopo.clusters,
            &ptopo.cluster_sources,
            &spos,
            &ptopo.primitives,
        );
        let meshes: Vec<_> = ptopo
            .primitives
            .iter()
            .map(|prim| instance_primitive(prim, &cp, &cn, &ptopo.cluster_weights, pose_ref))
            .collect();
        out.insert(ptopo.part_id.clone(), meshes);
    }
    Ok((out, fitted.zip(solve)))
}

/// Build an offscreen visualization payload for matched renders.
fn recompute_mesh_normals(m: &mut ReducedMeshData) {
    let n = m.positions.len();
    let mut accum = vec![DVec3::ZERO; n];
    for tri in m.indices.chunks_exact(3) {
        let ia = tri[0] as usize;
        let ib = tri[1] as usize;
        let ic = tri[2] as usize;
        if ia >= n || ib >= n || ic >= n {
            continue;
        }
        let p = |i: usize| {
            DVec3::new(
                m.positions[i][0] as f64,
                m.positions[i][1] as f64,
                m.positions[i][2] as f64,
            )
        };
        let nn = (p(ib) - p(ia)).cross(p(ic) - p(ia));
        accum[ia] += nn;
        accum[ib] += nn;
        accum[ic] += nn;
    }
    for i in 0..n {
        let v = accum[i].normalize_or_zero();
        m.normals[i] = [v.x as f32, v.y as f32, v.z as f32];
    }
}

fn part_rest_render_geometry(
    pack: &AssetPack,
    asset: &crate::parts::PartAsset,
    state: &CharacterState,
    base_rest: &[f32],
    fitted_rest: &FittedRig,
) -> Result<(
    Vec<[f32; 3]>,
    Vec<[f32; 3]>,
    Vec<[f32; 3]>,
    Vec<Vec<(u16, f32)>>,
)> {
    let rest_flat = pack
        .parts
        .fit_part_rest_positions(
            asset,
            &state.parts,
            base_rest,
            fitted_rest,
            Some(&pack.render),
        )
        .map_err(|e| anyhow::anyhow!(e))?;
    let vc = asset.mesh.vertex_count;
    let mut rest_canon = Vec::with_capacity(vc);
    for i in 0..vc {
        rest_canon.push(DVec3::new(
            rest_flat[i * 3] as f64,
            rest_flat[i * 3 + 1] as f64,
            rest_flat[i * 3 + 2] as f64,
        ));
    }
    let mut nrm_canon = vec![DVec3::ZERO; vc];
    for tri in &asset.mesh.triangle_vertices {
        let a = tri[0] as usize;
        let b = tri[1] as usize;
        let c = tri[2] as usize;
        if a >= vc || b >= vc || c >= vc {
            continue;
        }
        let nn = (rest_canon[b] - rest_canon[a]).cross(rest_canon[c] - rest_canon[a]);
        nrm_canon[a] += nn;
        nrm_canon[b] += nn;
        nrm_canon[c] += nn;
    }
    for v in &mut nrm_canon {
        *v = v.normalize_or_zero();
    }
    let rv = asset.mesh.render_to_vertex.len();
    let mut positions = Vec::with_capacity(rv);
    let mut normals = Vec::with_capacity(rv);
    let mut weights = Vec::with_capacity(rv);
    for ri in 0..rv {
        let vi = asset.mesh.render_to_vertex[ri] as usize;
        let p = rest_canon.get(vi).copied().unwrap_or(DVec3::ZERO);
        let nr = nrm_canon.get(vi).copied().unwrap_or(DVec3::ZERO);
        positions.push([p.x as f32, p.y as f32, p.z as f32]);
        normals.push([nr.x as f32, nr.y as f32, nr.z as f32]);
        let w = asset
            .weights
            .get(vi)
            .map(|x| normalize4(x))
            .unwrap_or_default();
        weights.push(w);
    }
    Ok((
        positions,
        normals,
        rest_canon
            .iter()
            .map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect(),
        weights,
    ))
}

fn flat_to_triples(flat: &[f32]) -> Vec<[f32; 3]> {
    flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

pub fn reduced_visual_payload_with_algorithm(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    algorithm: ReductionAlgorithm,
) -> Result<Value> {
    let topo = build_topology_with_algorithm(pack, state, tier, algorithm)?;
    reduced_visual_payload_for_topology(pack, state, tier, algorithm, &topo)
}

fn reduced_visual_payload_for_topology(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    algorithm: ReductionAlgorithm,
    topo: &ReducedTopology,
) -> Result<Value> {
    let (meshes, _) = instantiate(pack, topo, state, true)?;
    let mut base_state = state.clone();
    base_state.rig = None;
    base_state.dynamics = None;
    base_state.cloth = None;
    let base_eval = evaluate(pack, &base_state).map_err(|e| anyhow::anyhow!(e))?;
    let base_rest = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions);
    let fitted_rest = pack.rig.fit(base_rest).ok();
    let (rest_meshes, _) = instantiate(pack, topo, &base_state, false)?;
    let full = evaluate(pack, state).map_err(|e| anyhow::anyhow!(e))?;
    let mut canonical = Vec::new();
    let r = &pack.render;
    let body_pos: Vec<[f32; 3]> = r
        .render_to_canonical
        .iter()
        .map(|&c| {
            [
                full.positions[c as usize * 3],
                full.positions[c as usize * 3 + 1],
                full.positions[c as usize * 3 + 2],
            ]
        })
        .collect();
    let body_nrm: Vec<[f32; 3]> = r
        .render_to_canonical
        .iter()
        .map(|&c| {
            [
                full.normals[c as usize * 3],
                full.normals[c as usize * 3 + 1],
                full.normals[c as usize * 3 + 2],
            ]
        })
        .collect();
    let mut by_mat: BTreeMap<u8, (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>)> =
        BTreeMap::new();
    for sub in &r.material_ranges {
        let (mat_id, start, count) = (sub.material, sub.start, sub.count);
        let mut pos = Vec::new();
        let mut nrm = Vec::new();
        let mut uv = Vec::new();
        let mut idx = Vec::new();
        let mut map = BTreeMap::<u32, u32>::new();
        for i in 0..count {
            let ri = r.indices[start + i];
            let e = map.entry(ri).or_insert_with(|| {
                let k = pos.len() as u32;
                pos.push(body_pos[ri as usize]);
                nrm.push(body_nrm[ri as usize]);
                uv.push(r.uvs[ri as usize]);
                k
            });
            idx.push(*e);
        }
        by_mat.insert(mat_id, (pos, nrm, uv, idx));
    }
    for (mat_id, (pos, nrm, uv, idx)) in by_mat {
        let name = material_names(r)
            .get(&mat_id)
            .cloned()
            .unwrap_or_else(|| format!("material_{mat_id}"));
        canonical.push(json!({"name": format!("canonical_body_{name}"), "kind": "body", "material": mat_id, "material_name": name,
            "positions": pos, "normals": nrm, "uvs": uv, "indices": idx, "color": color_for_body_mat(&pack.render, mat_id), "texture": Value::Null}));
    }
    for pe in &full.modular_parts {
        if !pe.visible {
            continue;
        }
        let Some(asset) = pack.parts.get(&pe.id) else {
            continue;
        };
        let mat = &asset.material;
        canonical.push(json!({"name": format!("canonical_{}", pe.id), "kind": "part", "part_id": pe.id,
            "positions": pe.positions, "normals": pe.normals,
            "uvs": asset.mesh.uvs, "indices": asset.mesh.indices, "color": mat.default_tint,
            "texture": asset.textures.get("diffuse").map(|_| Value::String(format!("/api/parts/{}/texture/diffuse", pe.id))).unwrap_or(Value::Null), "roughness": mat.roughness, "metallic": mat.metallic,
            "double_sided": mat.double_sided, "opacity": mat.opacity}));
    }
    let mut reduced = Vec::new();
    for (id, prims) in &meshes {
        let rest_prims = rest_meshes.get(id);
        for (i, m) in prims.iter().enumerate() {
            let mut posed = m.clone();
            recompute_mesh_normals(&mut posed);
            let rest_positions = rest_prims
                .and_then(|v| v.get(i))
                .map(|r| r.positions.clone())
                .unwrap_or_else(|| posed.positions.clone());
            let rest_normals = rest_prims
                .and_then(|v| v.get(i))
                .map(|r| r.normals.clone())
                .unwrap_or_else(|| posed.normals.clone());
            let mat_color = if id == "body" {
                color_for_body_mat(&pack.render, m.material)
            } else {
                pack.parts
                    .get(id)
                    .map(|a| a.material.default_tint.clone())
                    .unwrap_or_else(|| "#B0B0B0".into())
            };
            let tex = if id == "body" {
                Value::Null
            } else {
                pack.parts
                    .get(id)
                    .and_then(|a| a.textures.get("diffuse"))
                    .map(|_| Value::String(format!("/api/parts/{id}/texture/diffuse")))
                    .unwrap_or(Value::Null)
            };
            let asset = pack.parts.get(id);
            let inst = asset.and_then(|a| pack.parts.instance_from_state(a, &state.parts).ok());
            reduced.push(json!({
                "name": format!("{id}_{i}"),
                "kind": if id == "body" { "body" } else { "part" },
                "part_id": if id == "body" { Value::Null } else { Value::String(id.clone()) },
                "material_id": m.material,
                "material_name": m.material_name,
                "positions": posed.positions,
                "normals": posed.normals,
                "uvs": m.uvs,
                "indices": m.indices,
                "weights": m.weights,
                "rest_positions": rest_positions,
                "rest_normals": rest_normals,
                "triangle_count": m.triangles,
                "render_vertex_count": m.render_vertices,
                "color": mat_color,
                "texture": tex,
                "roughness": asset.map(|a| a.material.roughness).unwrap_or(0.7),
                "metallic": asset.map(|a| a.material.metallic).unwrap_or(0.0),
                "double_sided": asset.map(|a| a.material.double_sided).unwrap_or(false),
                "opacity": inst.as_ref().map(|v| v.opacity).unwrap_or(1.0),
                "wireframe": inst.as_ref().map(|v| v.wireframe).unwrap_or(false),
            }));
        }
    }
    let topo_part_ids: BTreeSet<&str> = topo.parts.iter().map(|p| p.part_id.as_str()).collect();
    for pe in &full.modular_parts {
        if !pe.visible {
            continue;
        }
        let Some(asset) = pack.parts.get(&pe.id) else {
            continue;
        };
        if topo_part_ids.contains(asset.part_id.as_str()) {
            continue;
        }
        let fit = fitted_rest
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("rig fit unavailable"))?;
        let (rest_pos, rest_nrm, _, weights) =
            part_rest_render_geometry(pack, asset, state, base_rest, fit)?;
        let posed_pos = flat_to_triples(&pe.positions);
        let posed_nrm = flat_to_triples(&pe.normals);
        let mat = &asset.material;
        reduced.push(json!({
            "name": format!("untouched_{}", pe.id),
            "kind": "untouched_part",
            "part_id": pe.id,
            "category": part_category(asset),
            "material_id": 0,
            "material_name": mat.name,
            "positions": posed_pos,
            "normals": posed_nrm,
            "uvs": asset.mesh.uvs,
            "indices": asset.mesh.indices,
            "weights": weights,
            "rest_positions": rest_pos,
            "rest_normals": rest_nrm,
            "triangle_count": asset.mesh.triangle_count,
            "render_vertex_count": asset.mesh.render_to_vertex.len(),
            "color": mat.default_tint,
            "texture": asset.textures.get("diffuse").map(|_| Value::String(format!("/api/parts/{}/texture/diffuse", pe.id))).unwrap_or(Value::Null),
            "roughness": mat.roughness,
            "metallic": mat.metallic,
            "double_sided": mat.double_sided,
            "opacity": mat.opacity,
        }));
    }
    // Explicit count and mask/hidden-surface accounting.
    let mask = &full.body_mask;
    let masked_body = if mask.apply {
        mask.masked_triangle_count
    } else {
        0
    };
    let body_source = pack.render.triangle_count;
    let body_submitted = body_source.saturating_sub(masked_body);
    let mut vis_parts = Vec::new();
    let mut hidden_parts = Vec::new();
    let mut hidden_triangle_count = 0usize;
    let (mut c_hair, mut c_cloth, mut c_armor, mut c_weapon, mut c_shield, mut c_parts) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for asset in &pack.parts.parts {
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        let has_state = state.parts.contains_key(&asset.part_id);
        if !inst.visible {
            if has_state {
                hidden_parts.push(asset.part_id.clone());
                hidden_triangle_count += asset.mesh.triangle_count;
            }
            continue;
        }
        let cat = part_category(asset);
        match cat {
            "hair" => c_hair += asset.mesh.triangle_count,
            "clothing" => c_cloth += asset.mesh.triangle_count,
            "armor_worn" => c_armor += asset.mesh.triangle_count,
            "weapon" => c_weapon += asset.mesh.triangle_count,
            "shield" => c_shield += asset.mesh.triangle_count,
            _ => {}
        }
        c_parts += asset.mesh.triangle_count;
        vis_parts.push(json!({"part_id": asset.part_id, "category": cat, "triangles": asset.mesh.triangle_count, "render_vertices": asset.mesh.render_to_vertex.len()}));
    }
    let (mut r_hair, mut r_cloth, mut r_armor, mut r_weapon, mut r_shield) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for p in &topo.parts {
        let cat = pack
            .parts
            .get(&p.part_id)
            .map(part_category)
            .unwrap_or("clothing");
        match cat {
            "hair" => r_hair += p.triangle_count,
            "clothing" => r_cloth += p.triangle_count,
            "armor_worn" => r_armor += p.triangle_count,
            "weapon" => r_weapon += p.triangle_count,
            "shield" => r_shield += p.triangle_count,
            _ => {}
        }
    }
    let mut untouched_triangles = 0usize;
    let mut untouched_rv = 0usize;
    let mut untouched_ids = Vec::new();
    for id in pack.parts.parts.iter().map(|a| a.part_id.clone()) {
        let Some(asset) = pack.parts.get(&id) else {
            continue;
        };
        let inst = match pack.parts.instance_from_state(asset, &state.parts) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !inst.visible || topo_part_ids.contains(id.as_str()) {
            continue;
        }
        untouched_triangles += asset.mesh.triangle_count;
        untouched_rv += asset.mesh.render_to_vertex.len();
        untouched_ids.push(id.clone());
        match part_category(asset) {
            "hair" => r_hair += asset.mesh.triangle_count,
            "clothing" => r_cloth += asset.mesh.triangle_count,
            "armor_worn" => r_armor += asset.mesh.triangle_count,
            "weapon" => r_weapon += asset.mesh.triangle_count,
            "shield" => r_shield += asset.mesh.triangle_count,
            _ => {}
        }
    }
    let canonical_submitted = body_submitted + c_parts;
    let reduced_submitted = topo.body_triangles + r_hair + r_cloth + r_armor + r_weapon + r_shield;
    let canonical_humanoid = body_source + c_parts - c_weapon - c_shield;
    let reduced_humanoid = topo.body_triangles + r_hair + r_cloth + r_armor;
    let counts = json!({
        "algorithm": algorithm.as_str(),
        "algorithm_label": algorithm.label(),
        "target": tier,
        "canonical": {
            "body_source_triangles": body_source,
            "body_submitted_triangles": body_submitted,
            "body_masked_triangles": masked_body,
            "body_render_vertices": r.render_to_canonical.len(),
            "visible_submitted_triangles": canonical_submitted,
            "humanoid_triangles_excl_weapons": canonical_humanoid,
            "hair_triangles": c_hair,
            "clothing_triangles": c_cloth,
            "armor_worn_triangles": c_armor,
            "weapon_triangles": c_weapon,
            "shield_triangles": c_shield,
            "hidden_parts": hidden_parts,
            "hidden_part_triangles": hidden_triangle_count,
            "visible_parts": vis_parts,
        },
        "reduced": {
            "body_triangles": topo.body_triangles,
            "body_render_vertices": topo.body_render_vertices,
            "reduced_part_triangles": topo.parts.iter().map(|p| p.triangle_count).sum::<usize>(),
            "untouched_parts": untouched_ids,
            "untouched_triangles": untouched_triangles,
            "untouched_render_vertices": untouched_rv,
            "hair_triangles": r_hair,
            "clothing_triangles": r_cloth,
            "armor_worn_triangles": r_armor,
            "weapon_triangles": r_weapon,
            "shield_triangles": r_shield,
            "humanoid_triangles_excl_weapons": reduced_humanoid,
            "visible_submitted_triangles": reduced_submitted,
            "render_vertices": topo.total_render_vertices + untouched_rv,
        },
    });
    Ok(json!({
        "tier": tier,
        "algorithm": algorithm.as_str(),
        "algorithm_label": algorithm.label(),
        "canonical": canonical,
        "reduced": reduced,
        "counts": counts,
        "topology": topo,
    }))
}

/// Single-topology interactive preview: builds the derivative once and returns
/// actual reduced geometry plus quality/count measurements (no GLB export).
pub fn reduction_preview(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    algorithm: ReductionAlgorithm,
) -> Result<Value> {
    let start = std::time::Instant::now();
    let topo = build_topology_with_algorithm(pack, state, tier, algorithm)?;
    let clip = pack.animations.get("mixamo_walking");
    let measure = measure_reduction_for_topology(pack, state, tier, clip, algorithm, &topo, false)?;
    let mut value = reduced_visual_payload_for_topology(pack, state, tier, algorithm, &topo)?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "measurement".into(),
            serde_json::to_value(&measure).unwrap_or(Value::Null),
        );
        obj.insert(
            "preview_total_ms".into(),
            json!(start.elapsed().as_secs_f64() * 1000.0),
        );
    }
    Ok(value)
}

/// Compatibility wrapper: default constrained QEM candidate preview.
pub fn reduced_visual_payload(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
) -> Result<Value> {
    reduced_visual_payload_with_algorithm(pack, state, tier, ReductionAlgorithm::Qem)
}

fn color_for_body_mat(r: &RenderMesh, id: u8) -> String {
    r.materials
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.base_color.to_string())
        .unwrap_or_else(|| "#C8A590".into())
}

// -------- Reduced surface comparison metrics --------

fn tri_grid(
    tris: &[[DVec3; 3]],
    cell: f64,
) -> std::collections::HashMap<(i32, i32, i32), Vec<usize>> {
    let mut g = std::collections::HashMap::<(i32, i32, i32), Vec<usize>>::new();
    for (i, t) in tris.iter().enumerate() {
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        for x in (lo.x / cell).floor() as i32..=(hi.x / cell).floor() as i32 {
            for y in (lo.y / cell).floor() as i32..=(hi.y / cell).floor() as i32 {
                for z in (lo.z / cell).floor() as i32..=(hi.z / cell).floor() as i32 {
                    g.entry((x, y, z)).or_default().push(i);
                }
            }
        }
    }
    g
}

fn point_tri_dist(p: DVec3, t: [DVec3; 3]) -> f64 {
    let [a, b, c] = t;
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0. && d2 <= 0. {
        return p.distance(a);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0. && d4 <= d3 {
        return p.distance(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return p.distance(a + ab * v);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0. && d5 <= d6 {
        return p.distance(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return p.distance(a + ac * w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return p.distance(b + (c - b) * w);
    }
    let den = 1. / (va + vb + vc);
    let v = vb * den;
    let w = vc * den;
    p.distance(a + ab * v + ac * w)
}

fn surface_error(
    samples: &[DVec3],
    tris: &[[DVec3; 3]],
    grid: &std::collections::HashMap<(i32, i32, i32), Vec<usize>>,
    cell: f64,
) -> (f64, f64, f64, f64) {
    let mut ds = Vec::with_capacity(samples.len());
    for &p in samples {
        let c = (
            (p.x / cell).floor() as i32,
            (p.y / cell).floor() as i32,
            (p.z / cell).floor() as i32,
        );
        let mut best = f64::INFINITY;
        for rad in 0..=4i32 {
            for dx in -rad..=rad {
                for dy in -rad..=rad {
                    for dz in -rad..=rad {
                        if rad > 0 && dx.abs() < rad && dy.abs() < rad && dz.abs() < rad {
                            continue;
                        }
                        if let Some(list) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                            for &ti in list {
                                best = best.min(point_tri_dist(p, tris[ti]));
                            }
                        }
                    }
                }
            }
            if best.is_finite() && rad >= 1 {
                break;
            }
        }
        if best.is_finite() {
            ds.push(best);
        }
    }
    ds.sort_by(f64::total_cmp);
    let mean = if ds.is_empty() {
        0.
    } else {
        ds.iter().sum::<f64>() / ds.len() as f64
    };
    let p95 = ds
        .get((ds.len() as f64 * 0.95) as usize % ds.len().max(1))
        .copied()
        .unwrap_or(0.0);
    let max = ds.last().copied().unwrap_or(0.0);
    (
        mean,
        p95,
        max,
        ds.len() as f64 / samples.len().max(1) as f64,
    )
}

#[derive(Clone, Debug, Serialize)]
pub struct ReductionMeasurement {
    pub tier: usize,
    pub algorithm: String,
    pub algorithm_label: String,
    pub topology_summary: Value,
    pub neutral_body_surface_error_m: [f64; 3],
    pub walking_body_surface_error_m: [f64; 3],
    pub neutral_part_surface_error_m: BTreeMap<String, [f64; 3]>,
    pub canonical_triangles_excl_weapons: usize,
    pub reduced_triangles_excl_weapons: usize,
    pub canonical_render_vertices: usize,
    pub reduced_render_vertices: usize,
    pub material_count: usize,
    pub draw_primitives: usize,
    pub texture_bytes: usize,
    pub all_weights_normalized: bool,
    pub max_weight_sum_error: f64,
    pub unweighted_vertices: usize,
    pub min_area_ratio: f64,
    pub min_triangle_area_m2: f64,
    pub degenerate_triangles: usize,
    pub nonmanifold_edges: usize,
    pub folded_edge_pairs: usize,
    pub flipped_triangles: usize,
    pub neutral_region_surface_error_m: BTreeMap<String, [f64; 3]>,
    pub neutral_normal_error_deg: [f64; 3],
    pub uv_degenerate_triangles: usize,
    pub canonical_uv_degenerate_triangles: usize,
    pub uv_min_triangle_area: f64,
    pub uv_seam_clusters: usize,
    pub uv_nonfinite_components: usize,
    pub topology_memory_bytes: usize,
    pub canonical_visible_submitted_triangles: usize,
    pub canonical_hidden_parts: Vec<String>,
    pub canonical_hidden_part_triangles: usize,
    pub canonical_masked_body_triangles: usize,
    pub canonical_humanoid_triangles_excl_weapons: usize,
    pub canonical_weapon_triangles: usize,
    pub canonical_shield_triangles: usize,
    pub canonical_hair_triangles: usize,
    pub canonical_clothing_triangles: usize,
    pub canonical_armor_worn_triangles: usize,
    pub reduced_untouched_triangles: usize,
    pub reduced_untouched_parts: Vec<String>,
    pub reduced_visible_submitted_triangles: usize,
    pub reduced_submitted_render_vertices: usize,
    pub generation_ms: f64,
    pub glb_static_bytes: usize,
    pub glb_animated_bytes: usize,
    pub notes: Vec<String>,
}

fn canonical_body_tris(
    eval: &Evaluation,
    pack: &AssetPack,
    masked_source_faces: &BTreeSet<u32>,
) -> Vec<[DVec3; 3]> {
    let at = |i: u32| {
        DVec3::new(
            eval.positions[i as usize * 3] as f64,
            eval.positions[i as usize * 3 + 1] as f64,
            eval.positions[i as usize * 3 + 2] as f64,
        )
    };
    pack.render
        .triangle_sources
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| {
            if masked_source_faces.contains(&(ti as u32)) {
                return None;
            }
            let ids = t.corners.map(|c| c.vertex);
            let tri = [at(ids[0]), at(ids[1]), at(ids[2])];
            ((tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() > 1e-24).then_some(tri)
        })
        .collect()
}

fn part_category(asset: &crate::parts::PartAsset) -> &'static str {
    let id = asset.part_id.as_str();
    let slots = asset.slots.join(" ").to_lowercase();
    if id.contains("sword")
        || slots.contains("weapon")
        || slots.contains("hand") && id.contains("proxy") && !id.contains("shield")
    {
        "weapon"
    } else if id.contains("shield")
        || slots.contains("shield")
        || slots.contains("accessory") && id.contains("shield")
    {
        "shield"
    } else if id.contains("cloak") || slots.contains("torso") || id.contains("blouse") {
        "clothing"
    } else if id.contains("bracer")
        || id.contains("pouch")
        || slots.contains("armor")
        || slots.contains("waist")
        || slots.contains("wrist")
    {
        "armor_worn"
    } else if slots.contains("hair")
        || id.contains("hair")
        || id.contains("swept")
        || id.contains("ponytail")
    {
        "hair"
    } else {
        "clothing"
    }
}

fn cluster_positions_weighted(
    clusters: &[Vec<u32>],
    sources: &[Vec<(u32, f32)>],
    source_positions: &[DVec3],
) -> Vec<DVec3> {
    let use_sources = sources.len() == clusters.len() && !sources.is_empty();
    let mut out = Vec::with_capacity(clusters.len());
    for (ci, members) in clusters.iter().enumerate() {
        let mut sum = DVec3::ZERO;
        if use_sources {
            let mut wsum = 0.0_f64;
            for &(m, w) in &sources[ci] {
                if let Some(p) = source_positions.get(m as usize) {
                    sum += *p * w as f64;
                    wsum += w as f64;
                }
            }
            out.push(if wsum > 1e-12 {
                sum / wsum
            } else {
                DVec3::ZERO
            });
        } else {
            for &m in members {
                sum += source_positions[m as usize];
            }
            out.push(sum / members.len().max(1) as f64);
        }
    }
    out
}

fn topology_geometry_quality(
    primitives: &[TopoPrimitive],
    clusters: &[Vec<u32>],
    sources: &[Vec<(u32, f32)>],
    source_positions: &[DVec3],
) -> (f64, usize, usize, usize) {
    let pos = cluster_positions_weighted(clusters, sources, source_positions);
    let mut min_area = f64::INFINITY;
    let mut degenerate = 0usize;
    let mut edge_faces = std::collections::HashMap::<(u32, u32), Vec<usize>>::new();
    let mut tri_normals = Vec::<DVec3>::new();
    for prim in primitives {
        for tri in prim.indices.chunks_exact(3) {
            let a = prim.vertices[tri[0] as usize].cluster;
            let b = prim.vertices[tri[1] as usize].cluster;
            let c = prim.vertices[tri[2] as usize].cluster;
            if a == b || b == c || a == c {
                degenerate += 1;
                continue;
            }
            let pa = pos.get(a as usize).copied().unwrap_or(DVec3::ZERO);
            let pb = pos.get(b as usize).copied().unwrap_or(DVec3::ZERO);
            let pc = pos.get(c as usize).copied().unwrap_or(DVec3::ZERO);
            let n = (pb - pa).cross(pc - pa);
            let area = n.length() * 0.5;
            min_area = min_area.min(area);
            if area < 1e-12 {
                degenerate += 1;
                continue;
            }
            let ti = tri_normals.len();
            tri_normals.push(n.normalize_or_zero());
            for k in 0..3 {
                let x = key_edge(a, b, c, k);
                edge_faces.entry(x).or_default().push(ti);
            }
        }
    }
    let mut nonmanifold = 0usize;
    let mut folded = 0usize;
    for faces in edge_faces.values() {
        if faces.len() > 2 {
            nonmanifold += 1;
        }
        if faces.len() == 2 {
            let dot = tri_normals[faces[0]].dot(tri_normals[faces[1]]);
            if dot < -0.5 {
                folded += 1;
            }
        }
    }
    let min_area = if min_area.is_finite() { min_area } else { 0.0 };
    (min_area, degenerate, nonmanifold, folded)
}

fn key_edge(a: u32, b: u32, c: u32, k: usize) -> (u32, u32) {
    let (x, y) = match k {
        0 => (a, b),
        1 => (b, c),
        _ => (c, a),
    };
    if x < y { (x, y) } else { (y, x) }
}

fn region_of_vertex(
    weights: &[(u16, f32)],
    joints: &[crate::rig::RigJoint],
    pos: [f32; 3],
    head_center: Option<DVec3>,
) -> &'static str {
    let mut head = 0.0_f64;
    let mut hand = 0.0_f64;
    let mut foot = 0.0_f64;
    for &(j, w) in weights {
        let Some(spec) = joints.get(j as usize) else {
            continue;
        };
        let name = spec.name.as_str();
        if name.ends_with("Head") {
            head += w as f64;
        }
        if name.contains("Hand") {
            hand += w as f64;
        }
        if name.contains("Foot") || name.contains("Toe") {
            foot += w as f64;
        }
    }
    if head > 0.2 {
        if let Some(hc) = head_center {
            let p = DVec3::new(pos[0] as f64, pos[1] as f64, pos[2] as f64);
            if p.x.abs() > 0.062 && p.z > hc.z + 0.015 && p.z < hc.z + 0.22 {
                return "ears_temples";
            }
        }
        return "head_face";
    }
    if hand > 0.2 {
        return "hands_fingers";
    }
    if foot > 0.2 {
        return "feet";
    }
    "torso_limbs"
}

fn body_surface_tris(meshes: &[ReducedMeshData], material_filter: Option<u8>) -> Vec<[DVec3; 3]> {
    let mut out = Vec::new();
    for m in meshes {
        if material_filter.is_some_and(|mat| mat != m.material) {
            continue;
        }
        for c in m.indices.chunks_exact(3) {
            let p = |i: u32| {
                let q = m.positions[i as usize];
                DVec3::new(q[0] as f64, q[1] as f64, q[2] as f64)
            };
            let tri = [p(c[0]), p(c[1]), p(c[2])];
            if (tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() > 1e-24 {
                out.push(tri);
            }
        }
    }
    out
}

fn normal_angle_error(
    samples: &[(DVec3, DVec3)],
    tris: &[[DVec3; 3]],
    grid: &std::collections::HashMap<(i32, i32, i32), Vec<usize>>,
    cell: f64,
) -> [f64; 3] {
    let mut angles = Vec::with_capacity(samples.len());
    for &(p, n) in samples {
        let c = (
            (p.x / cell).floor() as i32,
            (p.y / cell).floor() as i32,
            (p.z / cell).floor() as i32,
        );
        let mut best = f64::INFINITY;
        let mut best_tri = None;
        for rad in 0..=4i32 {
            for dx in -rad..=rad {
                for dy in -rad..=rad {
                    for dz in -rad..=rad {
                        if rad > 0 && dx.abs() < rad && dy.abs() < rad && dz.abs() < rad {
                            continue;
                        }
                        if let Some(list) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                            for &ti in list {
                                let d = point_tri_dist(p, tris[ti]);
                                if d < best {
                                    best = d;
                                    best_tri = Some(ti);
                                }
                            }
                        }
                    }
                }
            }
            if best.is_finite() && rad >= 1 {
                break;
            }
        }
        if let Some(ti) = best_tri {
            let t = tris[ti];
            let tn = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            let nn = n.normalize_or_zero();
            if tn.length_squared() > 0.5 && nn.length_squared() > 0.5 {
                // Unsigned comparison: on thin ears/toes the nearest reduced
                // face may lie on the opposite shell; orientation defects are
                // tracked separately by folded_edge_pairs.
                let deg = nn.dot(tn).abs().clamp(0.0, 1.0).acos().to_degrees();
                angles.push(deg);
            }
        }
    }
    angles.sort_by(f64::total_cmp);
    if angles.is_empty() {
        return [0.0; 3];
    }
    let mean = angles.iter().sum::<f64>() / angles.len() as f64;
    let p95 = angles[((angles.len() as f64 * 0.95) as usize).min(angles.len() - 1)];
    let max = *angles.last().unwrap_or(&0.0);
    [mean, p95, max]
}

pub fn measure_reduction_with_algorithm(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    clip: Option<&AnimationClip>,
    algorithm: ReductionAlgorithm,
) -> Result<ReductionMeasurement> {
    let topo = build_topology_with_algorithm(pack, state, tier, algorithm)?;
    measure_reduction_for_topology(pack, state, tier, clip, algorithm, &topo, true)
}

fn measure_reduction_for_topology(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    clip: Option<&AnimationClip>,
    algorithm: ReductionAlgorithm,
    topo: &ReducedTopology,
    include_exports: bool,
) -> Result<ReductionMeasurement> {
    let topo_bytes = serde_json::to_vec(topo).map(|v| v.len()).unwrap_or(0);
    let rest_state = {
        let mut s = state.clone();
        s.rig = Some(crate::rig::RigState::rest(&pack.rig.spec.rig_id).to_value());
        s
    };
    let (rest_reduced, _) = instantiate(pack, topo, &rest_state, true)?;
    let rest_full = evaluate(pack, &rest_state).map_err(|e| anyhow::anyhow!(e))?;
    let masked_source_faces: BTreeSet<u32> = if rest_full.body_mask.apply {
        rest_full
            .body_mask
            .masked_triangles
            .iter()
            .copied()
            .collect()
    } else {
        BTreeSet::new()
    };
    let rest_base_pos: Vec<DVec3> = rest_full
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&rest_full.positions)
        .chunks_exact(3)
        .map(|c| DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64))
        .collect();
    let fitted = pack.rig.fit(&rest_full.positions).ok();
    let head_center = fitted.as_ref().and_then(|f| {
        f.joints
            .iter()
            .find(|j| j.name == "mixamorig:Head")
            .map(|j| j.bind_head)
    });
    let body_reduced_rest: Vec<DVec3> = rest_reduced["body"]
        .iter()
        .flat_map(|m| {
            m.positions
                .iter()
                .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
        })
        .collect();
    let full_body_tris = canonical_body_tris(&rest_full, pack, &masked_source_faces);
    let grid = tri_grid(&full_body_tris, 0.06);
    let (mean, p95, max, _) = surface_error(&body_reduced_rest, &full_body_tris, &grid, 0.06);
    let reduced_body_tris = body_surface_tris(&rest_reduced["body"], None);
    let reduced_skin_tris = body_surface_tris(&rest_reduced["body"], Some(0));
    let reduced_skin_grid = tri_grid(&reduced_skin_tris, 0.06);
    let reduced_grid = tri_grid(&reduced_body_tris, 0.06);
    // Canonical source -> reduced derivative surface error by anatomical region.
    let mut region_errors = BTreeMap::<String, [f64; 3]>::new();
    let mut region_samples = BTreeMap::<&'static str, Vec<DVec3>>::new();
    let mut normal_samples = Vec::<(DVec3, DVec3)>::new();
    let mut seen_canonical = BTreeSet::new();
    for (ti, tri) in pack.render.triangle_sources.iter().enumerate() {
        if masked_source_faces.contains(&(ti as u32)) || tri.material != 0 {
            continue;
        }
        for corner in tri.corners {
            let vid = corner.vertex as usize;
            if !seen_canonical.insert(vid) {
                continue;
            }
            let pos = [
                rest_full.positions[vid * 3],
                rest_full.positions[vid * 3 + 1],
                rest_full.positions[vid * 3 + 2],
            ];
            let region = if let Some(ws) = pack.rig.weights.get(vid) {
                region_of_vertex(ws, &pack.rig.spec.joints, pos, head_center)
            } else {
                "torso_limbs"
            };
            region_samples.entry(region).or_default().push(DVec3::new(
                pos[0] as f64,
                pos[1] as f64,
                pos[2] as f64,
            ));
            normal_samples.push((
                DVec3::new(pos[0] as f64, pos[1] as f64, pos[2] as f64),
                DVec3::new(
                    rest_full.normals[vid * 3] as f64,
                    rest_full.normals[vid * 3 + 1] as f64,
                    rest_full.normals[vid * 3 + 2] as f64,
                ),
            ));
        }
    }
    for (region, samples) in region_samples {
        let (m, p, x, cov) = surface_error(&samples, &reduced_body_tris, &reduced_grid, 0.06);
        let _ = cov;
        region_errors.insert(region.to_string(), [m, p, x]);
    }
    // Canonical / reduced completeness accounting.
    let mask = &rest_full.body_mask;
    let masked_body = if mask.apply {
        mask.masked_triangle_count
    } else {
        0
    };
    let body_source = pack.render.triangle_count;
    let body_submitted = body_source.saturating_sub(masked_body);
    let mut canonical_hidden_parts = Vec::new();
    let mut canonical_hidden_part_triangles = 0usize;
    let mut canonical_weapon_triangles = 0usize;
    let mut canonical_shield_triangles = 0usize;
    let mut canonical_hair_triangles = 0usize;
    let mut canonical_clothing_triangles = 0usize;
    let mut canonical_armor_worn_triangles = 0usize;
    let mut canonical_parts_triangles = 0usize;
    let mut reduced_untouched_parts = Vec::new();
    let mut reduced_untouched_triangles = 0usize;
    let mut reduced_untouched_rv = 0usize;
    let topo_part_ids: BTreeSet<&str> = topo.parts.iter().map(|p| p.part_id.as_str()).collect();
    for asset in &pack.parts.parts {
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        let asset_has_state = state.parts.contains_key(&asset.part_id);
        if !inst.visible {
            if asset_has_state {
                canonical_hidden_parts.push(asset.part_id.clone());
                canonical_hidden_part_triangles += asset.mesh.triangle_count;
            }
            continue;
        }
        canonical_parts_triangles += asset.mesh.triangle_count;
        match part_category(asset) {
            "weapon" => canonical_weapon_triangles += asset.mesh.triangle_count,
            "shield" => canonical_shield_triangles += asset.mesh.triangle_count,
            "hair" => canonical_hair_triangles += asset.mesh.triangle_count,
            "clothing" => canonical_clothing_triangles += asset.mesh.triangle_count,
            "armor_worn" => canonical_armor_worn_triangles += asset.mesh.triangle_count,
            _ => canonical_clothing_triangles += asset.mesh.triangle_count,
        }
        if !topo_part_ids.contains(asset.part_id.as_str()) {
            reduced_untouched_parts.push(asset.part_id.clone());
            reduced_untouched_triangles += asset.mesh.triangle_count;
            reduced_untouched_rv += asset.mesh.render_to_vertex.len();
        }
    }
    let canonical_visible_submitted = body_submitted + canonical_parts_triangles;
    let canonical_humanoid_excl_weapons = body_source + canonical_parts_triangles
        - canonical_weapon_triangles
        - canonical_shield_triangles;
    let untouched_humanoid_triangles = reduced_untouched_parts
        .iter()
        .filter_map(|id| pack.parts.get(id))
        .filter(|a| !matches!(part_category(a), "weapon" | "shield"))
        .map(|a| a.mesh.triangle_count)
        .sum::<usize>();
    let untouched_weapon_triangles = reduced_untouched_parts
        .iter()
        .filter_map(|id| pack.parts.get(id))
        .filter(|a| part_category(a) == "weapon")
        .map(|a| a.mesh.triangle_count)
        .sum::<usize>();
    let untouched_shield_triangles = reduced_untouched_parts
        .iter()
        .filter_map(|id| pack.parts.get(id))
        .filter(|a| part_category(a) == "shield")
        .map(|a| a.mesh.triangle_count)
        .sum::<usize>();
    let reduced_humanoid = topo.total_humanoid_triangles + untouched_humanoid_triangles;
    let reduced_submitted =
        reduced_humanoid + untouched_weapon_triangles + untouched_shield_triangles;
    let mut measurement = ReductionMeasurement {
        tier,
        algorithm: algorithm.as_str().into(),
        algorithm_label: algorithm.label().into(),
        topology_summary: serde_json::to_value(topo).unwrap_or_default(),
        neutral_body_surface_error_m: [mean, p95, max],
        walking_body_surface_error_m: [0.; 3],
        neutral_part_surface_error_m: BTreeMap::new(),
        canonical_triangles_excl_weapons: canonical_humanoid_excl_weapons,
        reduced_triangles_excl_weapons: reduced_humanoid,
        canonical_render_vertices: pack.render.render_to_canonical.len()
            + pack
                .parts
                .parts
                .iter()
                .filter(|a| {
                    state
                        .parts
                        .get(&a.part_id)
                        .is_some_and(|v| v["visible"] == true)
                })
                .map(|a| a.mesh.render_to_vertex.len())
                .sum::<usize>(),
        reduced_render_vertices: topo.total_render_vertices + reduced_untouched_rv,
        material_count: topo.body_primitives.len()
            + topo.parts.iter().map(|p| p.primitives.len()).sum::<usize>()
            + reduced_untouched_parts.len(),
        draw_primitives: topo.body_primitives.len()
            + topo.parts.iter().map(|p| p.primitives.len()).sum::<usize>()
            + reduced_untouched_parts.len(),
        texture_bytes: {
            let mut paths = BTreeSet::new();
            for asset in &pack.parts.parts {
                if state
                    .parts
                    .get(&asset.part_id)
                    .is_some_and(|v| v["visible"] == true)
                    && let Some(path) = asset.textures.get("diffuse")
                {
                    paths.insert(path.clone());
                }
            }
            if state.materials.look == crate::preset::LOOK_DEEP {
                paths.extend(
                    ["skin", "eyes"]
                        .into_iter()
                        .filter_map(crate::preset::pigment),
                );
            }
            paths
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len() as usize)
                .sum()
        },
        all_weights_normalized: true,
        max_weight_sum_error: 0.0,
        unweighted_vertices: 0,
        min_area_ratio: 1.0,
        min_triangle_area_m2: 0.0,
        degenerate_triangles: 0,
        nonmanifold_edges: 0,
        folded_edge_pairs: 0,
        flipped_triangles: 0,
        neutral_region_surface_error_m: region_errors,
        neutral_normal_error_deg: normal_angle_error(
            &normal_samples,
            &reduced_skin_tris,
            &reduced_skin_grid,
            0.06,
        ),
        uv_degenerate_triangles: 0,
        canonical_uv_degenerate_triangles: 0,
        uv_min_triangle_area: 0.0,
        uv_seam_clusters: 0,
        uv_nonfinite_components: 0,
        topology_memory_bytes: topo_bytes,
        canonical_visible_submitted_triangles: canonical_visible_submitted,
        canonical_hidden_parts,
        canonical_hidden_part_triangles,
        canonical_masked_body_triangles: masked_body,
        canonical_humanoid_triangles_excl_weapons: canonical_humanoid_excl_weapons,
        canonical_weapon_triangles,
        canonical_shield_triangles,
        canonical_hair_triangles,
        canonical_clothing_triangles,
        canonical_armor_worn_triangles,
        reduced_untouched_triangles,
        reduced_untouched_parts,
        reduced_visible_submitted_triangles: reduced_submitted,
        reduced_submitted_render_vertices: topo.total_render_vertices + reduced_untouched_rv,
        generation_ms: topo.generation_ms,
        glb_static_bytes: 0,
        glb_animated_bytes: 0,
        notes: topo.notes.clone(),
    };
    // Weight normalization and topology geometry quality.
    let mut max_weight_err = 0.0_f64;
    for p in topo
        .body_cluster_weights
        .iter()
        .chain(topo.parts.iter().flat_map(|p| p.cluster_weights.iter()))
    {
        let sum: f32 = p.iter().map(|x| x.1).sum();
        if p.is_empty() {
            measurement.unweighted_vertices += 1;
        } else {
            max_weight_err = max_weight_err.max((sum - 1.0).abs() as f64);
            if (sum - 1.0).abs() > 1e-4 {
                measurement.all_weights_normalized = false;
            }
        }
    }
    measurement.max_weight_sum_error = max_weight_err;
    let mut min_area = f64::INFINITY;
    let mut degenerate = 0usize;
    let mut nonmanifold = 0usize;
    let mut folded = 0usize;
    // Use canonical morph positions by cluster source ids directly.
    let (ma, dg, nm, fd) = topology_geometry_quality(
        &topo.body_primitives,
        &topo.body_clusters,
        &topo.body_cluster_sources,
        &rest_base_pos,
    );
    min_area = min_area.min(ma);
    degenerate += dg;
    nonmanifold += nm;
    folded += fd;
    for ptopo in &topo.parts {
        let Some(asset) = pack.parts.get(&ptopo.part_id) else {
            continue;
        };
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        let rest = part_source_positions(asset, &inst, &rest_full.positions, fitted.as_ref());
        let spos: Vec<DVec3> = rest.iter().map(|p| DVec3::new(p[0], p[1], p[2])).collect();
        let (pma, pdg, pnm, pfd) = topology_geometry_quality(
            &ptopo.primitives,
            &ptopo.clusters,
            &ptopo.cluster_sources,
            &spos,
        );
        min_area = min_area.min(pma);
        degenerate += pdg;
        nonmanifold += pnm;
        folded += pfd;
    }
    measurement.min_area_ratio = if min_area.is_finite() { min_area } else { 0.0 };
    measurement.min_triangle_area_m2 = measurement.min_area_ratio;
    measurement.degenerate_triangles = degenerate;
    measurement.nonmanifold_edges = nonmanifold;
    measurement.folded_edge_pairs = folded;
    // UV attribute integrity: every surviving face keeps original per-corner UVs;
    // count degenerate UV triangles, seam clusters (one geometric cluster with
    // multiple retained UVs), and non-finite components.
    let mut uv_min = f64::INFINITY;
    let mut uv_deg = 0usize;
    let mut uv_bad = 0usize;
    let mut cluster_uvs = BTreeMap::<u32, BTreeSet<(i32, i32)>>::new();
    let mut visit_prim = |prim: &TopoPrimitive| {
        for v in &prim.vertices {
            if !v.uv[0].is_finite() || !v.uv[1].is_finite() {
                uv_bad += 1;
            }
            cluster_uvs.entry(v.cluster).or_default().insert((
                (v.uv[0] * 8192.0).round() as i32,
                (v.uv[1] * 8192.0).round() as i32,
            ));
        }
        for tri in prim.indices.chunks_exact(3) {
            let a = prim.vertices[tri[0] as usize].uv;
            let b = prim.vertices[tri[1] as usize].uv;
            let c = prim.vertices[tri[2] as usize].uv;
            let area = ((b[0] - a[0]) as f64 * (c[1] - a[1]) as f64
                - (b[1] - a[1]) as f64 * (c[0] - a[0]) as f64)
                .abs()
                * 0.5;
            if !area.is_finite() {
                uv_bad += 1;
            } else {
                uv_min = uv_min.min(area);
                if area <= 1e-12 {
                    uv_deg += 1;
                }
            }
        }
    };
    for p in &topo.body_primitives {
        visit_prim(p);
    }
    for ptopo in &topo.parts {
        for p in &ptopo.primitives {
            visit_prim(p);
        }
    }
    // Source UV degeneracy (some prototype rigid accessories ship zero UVs;
    // report so preserved source UV degeneracy is not mistaken for new seams).
    let uv_area2 = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        (((b[0] - a[0]) as f64) * ((c[1] - a[1]) as f64)
            - ((b[1] - a[1]) as f64) * ((c[0] - a[0]) as f64))
            .abs()
            * 0.5
    };
    let mut source_uv_deg = 0usize;
    for tri in pack.render.indices.chunks_exact(3) {
        let a = pack.render.uvs[tri[0] as usize];
        let b = pack.render.uvs[tri[1] as usize];
        let c = pack.render.uvs[tri[2] as usize];
        if uv_area2(a, b, c) <= 1e-12 {
            source_uv_deg += 1;
        }
    }
    for asset in &pack.parts.parts {
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        if !inst.visible {
            continue;
        }
        for tri in asset.mesh.indices.chunks_exact(3) {
            let a = asset.mesh.uvs[tri[0] as usize];
            let b = asset.mesh.uvs[tri[1] as usize];
            let c = asset.mesh.uvs[tri[2] as usize];
            if uv_area2(a, b, c) <= 1e-12 {
                source_uv_deg += 1;
            }
        }
    }
    measurement.uv_degenerate_triangles = uv_deg;
    measurement.canonical_uv_degenerate_triangles = source_uv_deg;
    measurement.uv_min_triangle_area = if uv_min.is_finite() { uv_min } else { 0.0 };
    measurement.uv_seam_clusters = cluster_uvs.values().filter(|s| s.len() > 1).count();
    measurement.uv_nonfinite_components = uv_bad;
    // Part neutral errors using original part triangles.
    for ptopo in &topo.parts {
        let Some(asset) = pack.parts.get(&ptopo.part_id) else {
            continue;
        };
        let pe = rest_full
            .modular_parts
            .iter()
            .find(|p| p.id == ptopo.part_id)
            .unwrap();
        let at = |i: u32| {
            DVec3::new(
                pe.positions[i as usize * 3] as f64,
                pe.positions[i as usize * 3 + 1] as f64,
                pe.positions[i as usize * 3 + 2] as f64,
            )
        };
        let orig_tris: Vec<[DVec3; 3]> = asset
            .mesh
            .triangle_vertices
            .iter()
            .filter_map(|t| {
                let tri = [at(t[0]), at(t[1]), at(t[2])];
                ((tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() > 1e-24).then_some(tri)
            })
            .collect();
        let g = tri_grid(&orig_tris, 0.06);
        let rpts: Vec<DVec3> = rest_reduced
            .get(&ptopo.part_id)
            .into_iter()
            .flatten()
            .flat_map(|m| {
                m.positions
                    .iter()
                    .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
            })
            .collect();
        let (m, p, x, _) = surface_error(&rpts, &orig_tris, &g, 0.06);
        measurement
            .neutral_part_surface_error_m
            .insert(ptopo.part_id.clone(), [m, p, x]);
    }
    if let Some(clip) = clip {
        let mut wstate = state.clone();
        let pose = clip
            .sample_pose(
                "in_place",
                0.25f64.min(clip.frames.last().map(|f| f.time).unwrap_or(0.25)),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
        wstate.rig = Some(pose.to_value());
        let (wred, _) = instantiate(pack, topo, &wstate, true)?;
        let wfull = evaluate(pack, &wstate).map_err(|e| anyhow::anyhow!(e))?;
        let wtris = canonical_body_tris(&wfull, pack, &masked_source_faces);
        let wg = tri_grid(&wtris, 0.06);
        let wpts: Vec<DVec3> = wred["body"]
            .iter()
            .flat_map(|m| {
                m.positions
                    .iter()
                    .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
            })
            .collect();
        let (m, p, x, _) = surface_error(&wpts, &wtris, &wg, 0.06);
        measurement.walking_body_surface_error_m = [m, p, x];
    }
    // GLB export for bytes metric (skipped for interactive preview latency).
    if include_exports {
        if let Ok(g) = export_reduced_glb(pack, state, topo, &[]) {
            measurement.glb_static_bytes = g.bytes.len();
        }
        if let Some(clip) = clip {
            if let Ok(g) = export_reduced_glb(
                pack,
                state,
                topo,
                &[ReducedAnimation {
                    name: "walking_in_place",
                    clip,
                    variant_id: "in_place",
                }],
            ) {
                measurement.glb_animated_bytes = g.bytes.len();
            }
        }
    }
    Ok(measurement)
}

pub fn measure_reduction(
    pack: &AssetPack,
    state: &CharacterState,
    tier: usize,
    clip: Option<&AnimationClip>,
) -> Result<ReductionMeasurement> {
    measure_reduction_with_algorithm(pack, state, tier, clip, ReductionAlgorithm::Qem)
}

// -------- Reduced GLB export --------

#[derive(Clone, Debug)]
pub struct ReducedAnimation<'a> {
    pub name: &'a str,
    pub clip: &'a AnimationClip,
    pub variant_id: &'a str,
}
pub struct ReducedGlb {
    pub bytes: Vec<u8>,
    pub report: Value,
}

struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
}
impl Bin {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            views: Vec::new(),
        }
    }
    fn align(&mut self, a: usize) {
        while self.data.len() % a != 0 {
            self.data.push(0);
        }
    }
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.align(4);
        let off = self.data.len();
        self.data.extend_from_slice(bytes);
        let mut v = json!({"buffer":0,"byteOffset":off,"byteLength":bytes.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.views.push(v);
        self.views.len() - 1
    }
}
fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn add_acc(acc: &mut Vec<Value>, v: Value) -> usize {
    acc.push(v);
    acc.len() - 1
}

pub fn export_reduced_glb<'a>(
    pack: &AssetPack,
    state: &CharacterState,
    topo: &ReducedTopology,
    animations: &[ReducedAnimation<'a>],
) -> Result<ReducedGlb> {
    let rig = &pack.rig;
    let mut st = state.clone();
    st.rig = None;
    st.dynamics = None;
    st.cloth = None;
    let base_eval = evaluate(pack, &st).map_err(|e| anyhow::anyhow!(e))?;
    let base = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions);
    let fitted = rig.fit(base).map_err(|e| anyhow::anyhow!(e))?;
    let mut rig_state = match &state.rig {
        Some(v) => rig.parse_state(v).map_err(|e| anyhow::anyhow!(e))?,
        None => crate::rig::RigState::rest(&rig.spec.rig_id),
    };
    crate::equipment::apply_grip_pose(pack, state, &mut rig_state, Some(&fitted), Some(base))
        .map_err(|e| anyhow::anyhow!(e))?;
    let solve = rig
        .solve_pose(&fitted, &rig_state)
        .map_err(|e| anyhow::anyhow!(e))?;
    let (meshes, _) = instantiate(pack, topo, state, false)?;
    let mut bin = Bin::new();
    let mut materials = Vec::new();
    let mut meshes_json = Vec::new();
    let mut nodes = Vec::new();
    let mut accessors = Vec::new();
    let g = canonical_to_gltf_matrix();
    // Match the canonical skin: only the motion root changes coordinate
    // basis. Children inherit that basis and store parent-local transforms.
    let joint_nodes: Vec<usize> = (0..rig.spec.joints.len()).collect();
    let mut children = vec![Vec::<usize>::new(); rig.spec.joints.len()];
    for (idx, j) in rig.spec.joints.iter().enumerate() {
        if let Some(p) = &j.parent {
            if let Some(&pi) = rig.joint_by_name.get(p) {
                children[pi].push(idx);
            }
        }
    }
    for (idx, j) in rig.spec.joints.iter().enumerate() {
        let local = if animations.is_empty() {
            solve.posed_local[idx]
        } else {
            fitted.joints[idx].bind_local
        };
        let gl = if j.parent.is_none() { g * local } else { local };
        let (_, q, t) = gl.to_scale_rotation_translation();
        let mut node = json!({"name":j.name,"rotation":[q.x,q.y,q.z,q.w],"translation":[t.x,t.y,t.z],"scale":[1.0,1.0,1.0],"children":children[idx]});
        if children[idx].is_empty() {
            node.as_object_mut().unwrap().remove("children");
        }
        nodes.push(node);
    }
    let mut ibm_bytes = Vec::new();
    for j in &fitted.joints {
        let inv = (g * j.bind_world).inverse();
        for v in mat4_to_cols_f32(inv) {
            push_f32(&mut ibm_bytes, v);
        }
    }
    let v_ibm = bin.view(&ibm_bytes, None);
    let a_ibm = add_acc(
        &mut accessors,
        json!({"bufferView":v_ibm,"componentType":5126,"count":fitted.joints.len(),"type":"MAT4"}),
    );
    let mut total_tris = 0;
    let mut total_rv = 0;
    let mut mat_map = BTreeMap::<(String, String), usize>::new();
    // textures embedded
    let mut images = Vec::new();
    let mut textures = Vec::new();
    let mut tex_cache = BTreeMap::<PathBuf, usize>::new();
    let add_tex = |bin: &mut Bin,
                   images: &mut Vec<Value>,
                   textures: &mut Vec<Value>,
                   cache: &mut BTreeMap<PathBuf, usize>,
                   path: &Path,
                   name: &str|
     -> Result<usize> {
        if let Some(&t) = cache.get(path) {
            return Ok(t);
        }
        let bytes = std::fs::read(path)?;
        let lower = path.to_string_lossy().to_lowercase();
        let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else {
            "image/png"
        };
        let v = bin.view(&bytes, None);
        let img = images.len();
        images.push(json!({"name":path.file_name().and_then(|n|n.to_str()).unwrap_or(name),"mimeType":mime,"bufferView":v}));
        let t = textures.len();
        textures.push(json!({"source":img,"sampler":0}));
        cache.insert(path.to_path_buf(), t);
        Ok(t)
    };
    let mut make_primitive = |per: &ReducedMeshData,
                              mesh_name: &str,
                              is_part: bool,
                              asset: Option<&crate::parts::PartAsset>,
                              inst: Option<&crate::parts::PartInstance>|
     -> Result<usize> {
        let pcount = per.positions.len();
        total_rv += pcount;
        total_tris += per.triangles;
        let mut posb = Vec::with_capacity(pcount * 12);
        let mut nrmb = Vec::with_capacity(pcount * 12);
        let mut uvb = Vec::with_capacity(pcount * 8);
        let mut jb = Vec::with_capacity(pcount * 8);
        let mut wb = Vec::with_capacity(pcount * 16);
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for i in 0..pcount {
            let p = DVec3::new(
                per.positions[i][0] as f64,
                per.positions[i][1] as f64,
                per.positions[i][2] as f64,
            );
            let pg = canonical_to_gltf(p);
            let pf = [pg.x as f32, pg.y as f32, pg.z as f32];
            for k in 0..3 {
                pmin[k] = pmin[k].min(pf[k]);
                pmax[k] = pmax[k].max(pf[k]);
                push_f32(&mut posb, pf[k]);
            }
            let n = canonical_to_gltf(DVec3::new(
                per.normals[i][0] as f64,
                per.normals[i][1] as f64,
                per.normals[i][2] as f64,
            ))
            .normalize_or_zero();
            for v in [n.x as f32, n.y as f32, n.z as f32] {
                push_f32(&mut nrmb, v);
            }
            let [u, v] = if !is_part
                && per.material == crate::assets::MATERIAL_EYES
                && state.materials.look == crate::preset::LOOK_DEEP
            {
                crate::glb::eye_uv(per.uvs[i])
            } else {
                per.uvs[i]
            };
            push_f32(&mut uvb, u);
            push_f32(&mut uvb, 1.0 - v);
            let ws = &per.weights[i];
            let mut w = [0f32; 4];
            let mut jj = [0u16; 4];
            let mut sum = 0f32;
            for (slot, &(ji, ww)) in ws.iter().take(4).enumerate() {
                jj[slot] = ji;
                w[slot] = ww;
                sum += ww;
            }
            if sum > 0. {
                for x in &mut w {
                    *x /= sum;
                }
            } else {
                bail!("unweighted reduced vertex");
            }
            for slot in 0..4 {
                push_u16(&mut jb, jj[slot]);
                push_f32(&mut wb, w[slot]);
            }
        }
        let idxb: Vec<u8> = per
            .indices
            .iter()
            .map(|i| *i as u16)
            .flat_map(|i| i.to_le_bytes())
            .collect();
        // if >65535 vertices not expected; enforce
        ensure!(pcount <= u16::MAX as usize, "reduced primitive too large");
        let vp = bin.view(&posb, Some(34962));
        let vn = bin.view(&nrmb, Some(34962));
        let vu = bin.view(&uvb, Some(34962));
        let vj = bin.view(&jb, Some(34962));
        let vw = bin.view(&wb, Some(34962));
        let vi = bin.view(&idxb, Some(34963));
        let ap = add_acc(
            &mut accessors,
            json!({"bufferView":vp,"componentType":5126,"count":pcount,"type":"VEC3","min":pmin,"max":pmax}),
        );
        let an = add_acc(
            &mut accessors,
            json!({"bufferView":vn,"componentType":5126,"count":pcount,"type":"VEC3"}),
        );
        let au = add_acc(
            &mut accessors,
            json!({"bufferView":vu,"componentType":5126,"count":pcount,"type":"VEC2"}),
        );
        let aj = add_acc(
            &mut accessors,
            json!({"bufferView":vj,"componentType":5123,"count":pcount,"type":"VEC4"}),
        );
        let aw = add_acc(
            &mut accessors,
            json!({"bufferView":vw,"componentType":5126,"count":pcount,"type":"VEC4"}),
        );
        let ai = add_acc(
            &mut accessors,
            json!({"bufferView":vi,"componentType":5123,"count":per.indices.len(),"type":"SCALAR"}),
        );
        // material
        let mat_key = (
            if is_part {
                format!("part_{}", per.name)
            } else {
                format!("body_{}", per.material_name)
            },
            format!("{is_part}"),
        );
        let mat_idx = if let Some(&idx) = mat_map.get(&mat_key) {
            idx
        } else {
            let idx = materials.len();
            if is_part {
                let a = asset.unwrap();
                let ins = inst.unwrap();
                let opacity = ins.opacity;
                let mut material = json!({"name":format!("part_{}",a.part_id),"pbrMetallicRoughness":{"baseColorFactor":crate::parts::effective_tint_linear_rgba(&ins.tint,ins.hue_shift,ins.saturation,ins.brightness,opacity),"metallicFactor":ins.metallic,"roughnessFactor":ins.roughness},"alphaMode":if opacity<1.{"BLEND"}else{"OPAQUE"},"doubleSided":a.material.double_sided});
                if let Some(path) = a.textures.get("diffuse") {
                    let t = add_tex(
                        &mut bin,
                        &mut images,
                        &mut textures,
                        &mut tex_cache,
                        path,
                        &a.part_id,
                    )?;
                    material["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":t});
                }
                materials.push(material);
            } else {
                let info = pack
                    .render
                    .materials
                    .iter()
                    .find(|m| m.id == per.material)
                    .context("missing body material")?;
                let mut material = crate::glb::body_material(state, info, |path| {
                    add_tex(
                        &mut bin,
                        &mut images,
                        &mut textures,
                        &mut tex_cache,
                        path,
                        info.key,
                    )
                })?;
                material["name"] = json!(format!("body_{}", per.material_name));
                materials.push(material);
            }
            mat_map.insert(mat_key, idx);
            idx
        };
        let prim = json!({"attributes":{"POSITION":ap,"NORMAL":an,"TEXCOORD_0":au,"JOINTS_0":aj,"WEIGHTS_0":aw},"indices":ai,"material":mat_idx,"mode":4});
        let mesh_idx = meshes_json.len();
        meshes_json.push(json!({"name":mesh_name,"primitives":[prim]}));
        let node_idx = nodes.len();
        nodes.push(json!({"name":format!("ReducedMesh:{mesh_name}"),"mesh":mesh_idx,"skin":0}));
        Ok(node_idx)
    };
    let mut scene_nodes = vec![0];
    // body primitives
    for (i, m) in meshes.get("body").into_iter().flatten().enumerate() {
        let n = make_primitive(m, &format!("reduced_body_{i}"), false, None, None)?;
        scene_nodes.push(n);
    }
    for ptopo in &topo.parts {
        if let Some(prims) = meshes.get(&ptopo.part_id) {
            let Some(asset) = pack.parts.get(&ptopo.part_id) else {
                continue;
            };
            let inst = pack
                .parts
                .instance_from_state(asset, &state.parts)
                .map_err(|e| anyhow::anyhow!(e))?;
            for (i, m) in prims.iter().enumerate() {
                let n = make_primitive(
                    m,
                    &format!("{}_{}", ptopo.part_id, i),
                    true,
                    Some(asset),
                    Some(&inst),
                )?;
                scene_nodes.push(n);
            }
        }
    }
    // Untouched rigid/weapon/shield/other visible parts keep original geometry
    // and normalized weights so preview and export show the same complete rig.
    let topo_part_ids: BTreeSet<&str> = topo.parts.iter().map(|p| p.part_id.as_str()).collect();
    let mut untouched_parts = Vec::new();
    let mut untouched_triangles = 0usize;
    for asset in &pack.parts.parts {
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        if !inst.visible || topo_part_ids.contains(asset.part_id.as_str()) {
            continue;
        }
        let (rest_pos, rest_nrm, _, rest_w) =
            part_rest_render_geometry(pack, asset, state, base, &fitted)?;
        let mut weights = rest_w;
        for w in &mut weights {
            *w = normalize4(w);
        }
        let mesh_data = ReducedMeshData {
            name: asset.part_id.clone(),
            material_name: asset.material.name.clone(),
            material: 0,
            positions: rest_pos,
            normals: rest_nrm,
            uvs: asset.mesh.uvs.clone(),
            indices: asset.mesh.indices.clone(),
            weights,
            triangles: asset.mesh.triangle_count,
            render_vertices: asset.mesh.render_to_vertex.len(),
        };
        let n = make_primitive(
            &mesh_data,
            &format!("untouched_{}", asset.part_id),
            true,
            Some(asset),
            Some(&inst),
        )?;
        scene_nodes.push(n);
        untouched_parts.push(asset.part_id.clone());
        untouched_triangles += asset.mesh.triangle_count;
    }
    // animations (copy channel export logic)
    let joint_node_local = |solve_f: &RigSolve, idx: usize| -> DMat4 {
        if idx == 0 {
            g * solve_f.posed_world[0]
        } else {
            solve_f.posed_local[idx]
        }
    };
    let mut animations_json = Vec::new();
    if !animations.is_empty() {
        let mut anim_reports = Vec::new();
        for anim in animations {
            let clip = anim.clip;
            let variant = clip
                .variant(anim.variant_id)
                .ok_or_else(|| anyhow::anyhow!("missing variant"))?;
            let mut time_bytes = Vec::new();
            let mut frame_solves = Vec::new();
            for f in &clip.frames {
                push_f32(&mut time_bytes, f.time as f32);
                let mut rs = clip
                    .sample_pose(anim.variant_id, f.time)
                    .map_err(|e| anyhow::anyhow!(e))?;
                crate::equipment::apply_grip_pose(pack, state, &mut rs, Some(&fitted), Some(base))
                    .map_err(|e| anyhow::anyhow!(e))?;
                frame_solves.push(
                    rig.solve_pose(&fitted, &rs)
                        .map_err(|e| anyhow::anyhow!(e))?,
                );
            }
            let tv = bin.view(&time_bytes, None);
            let ta = add_acc(
                &mut accessors,
                json!({"bufferView":tv,"componentType":5126,"count":clip.frames.len(),"type":"SCALAR","min":[clip.frames[0].time as f32],"max":[clip.frames.last().unwrap().time as f32]}),
            );
            let mut rot_joints = BTreeSet::new();
            for f in &clip.frames {
                for n in f.pose.keys() {
                    if let Some(&i) = rig.joint_by_name.get(n) {
                        rot_joints.insert(i);
                    }
                }
            }
            let mut gtmp = rig_state.clone();
            if let Ok(rp) =
                crate::equipment::apply_grip_pose(pack, state, &mut gtmp, Some(&fitted), Some(base))
            {
                for n in rp.joints {
                    if let Some(&i) = rig.joint_by_name.get(&n) {
                        rot_joints.insert(i);
                    }
                }
            }
            let mut samplers = Vec::new();
            let mut channels = Vec::new();
            for idx in rot_joints {
                let mut bytes = Vec::new();
                let mut prev: Option<[f64; 4]> = None;
                for solve_f in &frame_solves {
                    let m = if idx == 0 {
                        g * solve_f.posed_world[0]
                    } else {
                        solve_f.posed_local[idx]
                    };
                    let (_, q, _) = m.to_scale_rotation_translation();
                    let mut qv = [q.x, q.y, q.z, q.w];
                    if let Some(p) = prev {
                        if p[0] * qv[0] + p[1] * qv[1] + p[2] * qv[2] + p[3] * qv[3] < 0. {
                            qv = qv.map(|v| -v);
                        }
                    }
                    prev = Some(qv);
                    for v in qv {
                        push_f32(&mut bytes, v as f32);
                    }
                }
                let vb = bin.view(&bytes, None);
                let oa = add_acc(
                    &mut accessors,
                    json!({"bufferView":vb,"componentType":5126,"count":clip.frames.len(),"type":"VEC4"}),
                );
                samplers.push(json!({"input":ta,"output":oa,"interpolation":"LINEAR"}));
                channels.push(
                    json!({"sampler":samplers.len()-1,"target":{"node":idx,"path":"rotation"}}),
                );
            }
            // root/pelvis translation
            let mut tjoints = BTreeSet::new();
            if let Some(r) = rig.root_joint_index() {
                tjoints.insert(r);
            }
            if let Some(p) = rig.pelvis_joint_index() {
                tjoints.insert(p);
            }
            for idx in tjoints {
                let mut bytes = Vec::new();
                for solve_f in &frame_solves {
                    let m = joint_node_local(solve_f, idx);
                    let (_, _, t) = m.to_scale_rotation_translation();
                    push_f32(&mut bytes, t.x as f32);
                    push_f32(&mut bytes, t.y as f32);
                    push_f32(&mut bytes, t.z as f32);
                }
                let vb = bin.view(&bytes, None);
                let oa = add_acc(
                    &mut accessors,
                    json!({"bufferView":vb,"componentType":5126,"count":clip.frames.len(),"type":"VEC3"}),
                );
                samplers.push(json!({"input":ta,"output":oa,"interpolation":"LINEAR"}));
                channels.push(
                    json!({"sampler":samplers.len()-1,"target":{"node":idx,"path":"translation"}}),
                );
            }
            animations_json.push(json!({"name":anim.name,"samplers":samplers,"channels":channels}));
            anim_reports.push(json!({"name":anim.name,"root_translation_policy":variant.root_translation_policy,"frame_count":clip.frames.len()}));
        }
    }
    let mut gltf = json!({
        "asset":{"version":"2.0","generator":"Character Studio CS-06R reduced export","extras":{
            "canonical_topology_preserved":true,
            "reduction_algorithm":topo.algorithm,
            "reduction_algorithm_label":topo.algorithm_label,
            "reduction_target":topo.target_triangles,
            "reduced_triangles_humanoid":topo.total_humanoid_triangles,
            "untouched_parts":untouched_parts,
            "untouched_triangles":untouched_triangles,
            "visible_submitted_triangles":topo.total_humanoid_triangles + untouched_triangles,
            "source":"/api/phase-f/reduction",
            "notes":topo.notes,"unsupported_effects":["live cloth/secondary solvers omitted; see Character Studio"]}},
        "scene":0,"scenes":[{"nodes":scene_nodes}],"nodes":nodes,"meshes":meshes_json,"materials":materials,
        "skins":[{"name":rig.spec.rig_id,"joints":joint_nodes,"skeleton":0,"inverseBindMatrices":a_ibm}],
        "accessors":accessors,"bufferViews":bin.views,"buffers":[{"byteLength":bin.data.len()}]
    });
    if !images.is_empty() {
        gltf["samplers"] = json!([{"magFilter":9729,"minFilter":9987,"wrapS":10497,"wrapT":10497}]);
        gltf["images"] = json!(images);
        gltf["textures"] = json!(textures);
    }
    if !animations_json.is_empty() {
        gltf["animations"] = json!(animations_json);
    }
    let jb = serde_json::to_vec(&gltf)?;
    let mut json_bytes = jb.clone();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    while bin.data.len() % 4 != 0 {
        bin.data.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.data.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.data.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin.data);
    Ok(ReducedGlb {
        bytes: out,
        report: json!({
            "bytes": total,
            "algorithm": topo.algorithm,
            "target": topo.target_triangles,
            "reduced_triangles": topo.total_humanoid_triangles,
            "untouched_triangles": untouched_triangles,
            "untouched_parts": untouched_parts,
            "submitted_triangles": topo.total_humanoid_triangles + untouched_triangles,
            "render_vertices": total_rv,
            "primitives": total_tris,
            "materials_requested": materials.len(),
            "textures": textures.len(),
        }),
    })
}
