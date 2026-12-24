//! CS-06R offline dynamic interchange.
//!
//! * `glb_dynamic`: standard glTF 2.0 binary built on the existing canonical
//!   export, with base skin still 66 joints and normalized weights unchanged.
//!   Baked secondary chains are added as namespaced plain glTF extension joint
//!   nodes (`las_ext_*`) and TRS animation tracks parented under their base
//!   anchor joints. No glTF extension is required; standard viewers ignore or
//!   display the extra nodes while retaining the base character.
//! * `cloth_cache`: separate versioned JSON mesh/point cache with topology,
//!   UVs, pins, proxy capsules, material data, timestamps, units/space,
//!   source/clip/solver hashes and invalidation key. An offline reader
//!   validates/reconstructs geometry and smooth normals without a live solver.
//! * Pose-corrective rest clearance is already baked once into GLB bind
//!   geometry; metadata marks the profile as baked and never re-applied. Pose
//!   offsets remain studio-only and are explicitly flagged unsupported.

use crate::animation::AnimationClip;
use crate::assets::AssetPack;
use crate::cloth::{self, ClothCollider, ClothConfig, ClothResult};
use crate::glb::{GlbAnimation, GlbExport, GlbReport, export_glb_with_animations, parse_glb};
use crate::morph::Evaluation;
use crate::preset::CharacterState;
use crate::rig::FittedRig;
use crate::secondary::{SecondaryConfig, SecondaryResult};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const CLOTH_CACHE_FORMAT: &str = "las.cloth_point_cache";
pub const CLOTH_CACHE_SCHEMA_VERSION: u32 = 1;
pub const DYNAMIC_GLB_SCHEMA: &str = "las.character_studio.dynamic_glb";
pub const DYNAMIC_GLB_SCHEMA_VERSION: u32 = 1;
pub const CLOTH_SOLVER_VERSION: &str = "cloth_pbd_cs06r_v2";
pub const INTERCHANGE_DEFAULT_PREROLL_CYCLES: u32 = 2;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn json_hash<T: Serialize>(value: &T) -> Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(value)?))
}

fn file_sha256(path: &std::path::Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha256_hex(&b))
}

fn round_f32(v: f32) -> f32 {
    // Preserve exact simulation floats in the cache; helper retained for
    // deterministic hash formatting.
    v
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedCollider {
    pub name: String,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub radius_m: f64,
}

impl From<&ClothCollider> for CachedCollider {
    fn from(c: &ClothCollider) -> Self {
        Self {
            name: c.name.clone(),
            a: c.a,
            b: c.b,
            radius_m: c.radius_m,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheTopology {
    pub part_id: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub vertices_uv: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub pinned_indices: Vec<u32>,
    pub columns: usize,
    pub rows: usize,
    pub topology_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheMaterial {
    pub part_id: String,
    pub revision: u32,
    pub material_name: String,
    pub diffuse_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub opacity: f32,
    pub double_sided: bool,
    pub tint_srgb: String,
    pub hue_shift: f64,
    pub saturation: f32,
    pub brightness: f32,
    pub texture_file: Option<String>,
    pub texture_sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheSource {
    pub format: String,
    pub schema_version: u32,
    pub asset_pack: String,
    pub topology_sha256: String,
    pub recipe_sha256: String,
    pub clip_id: String,
    pub variant: String,
    pub clip_sha256: String,
    pub units: String,
    pub space: String,
    pub root_motion_policy: String,
    pub frame_rate: f64,
    pub duration_s: f64,
    pub preroll_cycles: u32,
    pub solver_name: String,
    pub solver_version: String,
    pub fixed_dt_s: f64,
    pub solver_config: ClothConfig,
    pub solver_config_sha256: String,
    pub cache_key: String,
    pub invalidate_on: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheProxies {
    pub kind: String,
    pub particle_count: usize,
    pub pinned_indices: Vec<u32>,
    pub collider_count: usize,
    pub frame_colliders: Vec<Vec<CachedCollider>>,
    pub collision_radius_policy: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheFrame {
    pub time_s: f64,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCacheDiagnostics {
    pub profile: String,
    pub internal_steps: usize,
    pub iterations: u32,
    pub substeps: u32,
    pub particle_count: usize,
    pub triangle_count: usize,
    pub pinned_count: usize,
    pub total_mass_kg: f64,
    pub max_stretch_ratio: f64,
    pub max_compression_ratio: f64,
    pub max_constraint_error_m: f64,
    pub collision_events: usize,
    pub max_collision_penetration_m: f64,
    pub max_final_proxy_penetration_m: f64,
    pub frames_with_visible_penetration: usize,
    pub max_visible_body_penetration_m: f64,
    pub visible_penetration_duration_s: f64,
    pub preroll_cycles: u32,
    pub static_pose: bool,
    pub cost_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClothCache {
    pub format: String,
    pub schema_version: u32,
    pub source: ClothCacheSource,
    pub topology: ClothCacheTopology,
    pub material: ClothCacheMaterial,
    pub proxies: ClothCacheProxies,
    pub diagnostics: ClothCacheDiagnostics,
    pub frames: Vec<ClothCacheFrame>,
    pub checksum_sha256: String,
}

fn cloth_pinned_indices() -> Vec<u32> {
    let mut out = Vec::new();
    for r in 0..cloth::CLOAK_ROWS {
        for c in 0..cloth::CLOAK_COLS {
            if r == 0 || (r == 1 && (c == 0 || c == cloth::CLOAK_COLS - 1)) {
                out.push((r * cloth::CLOAK_COLS + c) as u32);
            }
        }
    }
    out
}

/// Deterministic cache identity for a cloth configuration/clip/state. This is
/// reusable by GLB metadata without running the solver.
#[allow(clippy::too_many_arguments)]
pub fn cloth_source_identity(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    duration_s: f64,
    fps: f64,
    preroll_cycles: u32,
    cfg: &ClothConfig,
) -> Result<ClothCacheSource> {
    let recipe_sha = json_hash(state)?;
    let clip_sha = json_hash(clip)?;
    let cfg_sha = json_hash(cfg)?;
    let policy = clip
        .variant(variant)
        .map(|v| v.root_translation_policy.clone())
        .ok_or_else(|| anyhow!("unknown clip variant '{variant}'"))?;
    let key_input = format!(
        "{CLOTH_CACHE_FORMAT}|v{CLOTH_CACHE_SCHEMA_VERSION}|solver={CLOTH_SOLVER_VERSION}|dt={:.9}|asset={}|recipe={recipe_sha}|clip={clip_sha}|variant={variant}|config={cfg_sha}|duration={duration_s:.9}|fps={fps:.6}|preroll={preroll_cycles}",
        cloth::CLOTH_FIXED_DT,
        pack.topology_sha256
    );
    let cache_key = sha256_hex(key_input.as_bytes());
    Ok(ClothCacheSource {
        format: CLOTH_CACHE_FORMAT.into(),
        schema_version: CLOTH_CACHE_SCHEMA_VERSION,
        asset_pack: pack.asset_pack.clone(),
        topology_sha256: pack.topology_sha256.clone(),
        recipe_sha256: recipe_sha,
        clip_id: clip.animation_id.clone(),
        variant: variant.to_string(),
        clip_sha256: clip_sha,
        units: "metres".into(),
        space: "canonical_las_right_handed_+X_anatomical_right,+Y_forward,+Z_up (same as Character Studio evaluation; glTF Y-up conversion is applied separately by GLB export)".into(),
        root_motion_policy: policy,
        frame_rate: fps,
        duration_s,
        preroll_cycles,
        solver_name: "rust_pbd_knee_cloak".into(),
        solver_version: CLOTH_SOLVER_VERSION.into(),
        fixed_dt_s: cloth::CLOTH_FIXED_DT,
        solver_config: cfg.clone(),
        solver_config_sha256: cfg_sha,
        cache_key,
        invalidate_on: vec![
            "recipe state (morphology, macro/detail, equipment parts, material/tint)".into(),
            "clip identity/data and variant root-motion policy".into(),
            "cloth configuration (profile/density/stiffness/damping/gravity/wind/friction/thickness/iterations/substeps/collisions)".into(),
            "duration/fps/preroll_cycles/solver version or fixed_dt".into(),
            "asset pack/topology identity".into(),
        ],
        note: "Versioned offline point cache; no live cloth solver is embedded or implied in standard GLB. Cache key changes whenever any source identity field changes.".into(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn export_cloth_cache(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    duration_s: f64,
    fps: f64,
    preroll_cycles: u32,
    cfg: &ClothConfig,
) -> Result<ClothCache> {
    let result: ClothResult = cloth::simulate_cloth_looped(
        pack,
        state,
        clip,
        variant,
        duration_s,
        fps,
        cfg,
        preroll_cycles,
    )
    .map_err(|e| anyhow!(e))?;
    let source = cloth_source_identity(
        pack,
        state,
        clip,
        variant,
        duration_s,
        fps,
        preroll_cycles,
        cfg,
    )?;
    let asset = pack
        .parts
        .get("knee_cloak")
        .ok_or_else(|| anyhow!("missing knee_cloak part"))?;
    let inst = pack
        .parts
        .instance_from_state(asset, &state.parts)
        .map_err(|e| anyhow!(e))?;
    ensure!(
        asset.mesh.uvs.len() == cloth::CLOAK_VERTICES,
        "knee_cloak UV count {} != particle count {}",
        asset.mesh.uvs.len(),
        cloth::CLOAK_VERTICES
    );
    let tris: Vec<[u32; 3]> = cloth::cloth_triangles()
        .into_iter()
        .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
        .collect();
    let pinned = cloth_pinned_indices();
    let topo_payload = serde_json::to_vec(&json!({
        "part_id":"knee_cloak","uvs":asset.mesh.uvs,"triangles":tris,"pinned":pinned,
        "cols":cloth::CLOAK_COLS,"rows":cloth::CLOAK_ROWS,
    }))?;
    let topology = ClothCacheTopology {
        part_id: "knee_cloak".into(),
        vertex_count: cloth::CLOAK_VERTICES,
        triangle_count: cloth::CLOAK_TRIANGLES,
        vertices_uv: asset.mesh.uvs.clone(),
        triangles: tris,
        pinned_indices: pinned.clone(),
        columns: cloth::CLOAK_COLS,
        rows: cloth::CLOAK_ROWS,
        topology_sha256: sha256_hex(&topo_payload),
    };
    let (texture_file, texture_sha256) = asset
        .textures
        .get("diffuse")
        .map(|p| {
            (
                Some(
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("diffuse")
                        .to_string(),
                ),
                file_sha256(p),
            )
        })
        .unwrap_or((None, None));
    let material = ClothCacheMaterial {
        part_id: asset.part_id.clone(),
        revision: asset.revision,
        material_name: asset.material.name.clone(),
        diffuse_color: asset.material.diffuse_color,
        roughness: inst.roughness,
        metallic: inst.metallic,
        opacity: inst.opacity,
        double_sided: asset.material.double_sided,
        tint_srgb: inst.tint.clone(),
        hue_shift: inst.hue_shift,
        saturation: inst.saturation,
        brightness: inst.brightness,
        texture_file,
        texture_sha256,
    };
    let frames: Vec<ClothCacheFrame> = result
        .frames
        .iter()
        .map(|f| ClothCacheFrame {
            time_s: f.time_s,
            positions: f.positions.iter().map(|v| round_f32(*v)).collect(),
            normals: f.normals.iter().map(|v| round_f32(*v)).collect(),
        })
        .collect();
    ensure!(!frames.is_empty(), "cloth cache has no frames");
    for (i, f) in frames.iter().enumerate() {
        ensure!(
            f.positions.len() == cloth::CLOAK_VERTICES * 3
                && f.normals.len() == cloth::CLOAK_VERTICES * 3,
            "cloth cache frame {i} size mismatch"
        );
        if i > 0 {
            ensure!(
                f.time_s > frames[i - 1].time_s + 1e-9,
                "cloth cache timestamps must be strictly increasing"
            );
        }
    }
    let proxies = ClothCacheProxies {
        kind: "posed_skinned_body_multi_capsule_proxy".into(),
        particle_count: cloth::CLOAK_VERTICES,
        pinned_indices: pinned,
        collider_count: result
            .frames
            .first()
            .map(|f| f.colliders.len())
            .unwrap_or(0),
        frame_colliders: result
            .frames
            .iter()
            .map(|f| f.colliders.iter().map(CachedCollider::from).collect())
            .collect(),
        collision_radius_policy: "per-capsule radius_m + cloth thickness_m + 0.006 m solver margin; see solver_config".into(),
        note: "Collider proxies recorded per frame for offline reconstruction/diagnostics; they are not a runtime collision asset.".into(),
    };
    let d = &result.diagnostics;
    let diagnostics = ClothCacheDiagnostics {
        profile: d.profile.clone(),
        internal_steps: d.internal_steps,
        iterations: d.iterations,
        substeps: d.substeps,
        particle_count: d.particle_count,
        triangle_count: d.triangle_count,
        pinned_count: d.pinned_count,
        total_mass_kg: d.total_mass_kg,
        max_stretch_ratio: d.max_stretch_ratio,
        max_compression_ratio: d.max_compression_ratio,
        max_constraint_error_m: d.max_constraint_error_m,
        collision_events: d.collision_events,
        max_collision_penetration_m: d.max_collision_penetration_m,
        max_final_proxy_penetration_m: d.max_final_proxy_penetration_m,
        frames_with_visible_penetration: d.frames_with_visible_penetration,
        max_visible_body_penetration_m: d.max_visible_body_penetration_m,
        visible_penetration_duration_s: d.visible_penetration_duration_s,
        preroll_cycles: d.preroll_cycles,
        static_pose: d.static_pose,
        cost_ms: d.cost_ms,
    };
    let mut cache = ClothCache {
        format: CLOTH_CACHE_FORMAT.into(),
        schema_version: CLOTH_CACHE_SCHEMA_VERSION,
        source,
        topology,
        material,
        proxies,
        diagnostics,
        frames,
        checksum_sha256: String::new(),
    };
    cache.checksum_sha256 = cloth_cache_checksum(&cache);
    Ok(cache)
}

fn cloth_cache_checksum(cache: &ClothCache) -> String {
    let mut h = Sha256::new();
    fn u64b(h: &mut Sha256, v: u64) {
        h.update(v.to_le_bytes());
    }
    fn qi(h: &mut Sha256, v: f64, scale: f64) {
        let q = (v * scale).round() as i64;
        h.update(q.to_le_bytes());
    }
    fn text(h: &mut Sha256, t: &str) {
        h.update((t.len() as u64).to_le_bytes());
        h.update(t.as_bytes());
    }
    text(&mut h, &cache.format);
    u64b(&mut h, cache.schema_version as u64);
    let src = &cache.source;
    for t in [
        &src.format,
        &src.asset_pack,
        &src.topology_sha256,
        &src.recipe_sha256,
        &src.clip_id,
        &src.variant,
        &src.clip_sha256,
        &src.units,
        &src.space,
        &src.root_motion_policy,
        &src.solver_name,
        &src.solver_version,
        &src.solver_config_sha256,
        &src.cache_key,
        &src.note,
    ] {
        text(&mut h, t);
    }
    u64b(&mut h, src.schema_version as u64);
    qi(&mut h, src.frame_rate, 1e6);
    qi(&mut h, src.duration_s, 1e9);
    u64b(&mut h, src.preroll_cycles as u64);
    qi(&mut h, src.fixed_dt_s, 1e9);
    for t in &src.invalidate_on {
        text(&mut h, t);
    }
    let topo = &cache.topology;
    text(&mut h, &topo.part_id);
    u64b(&mut h, topo.vertex_count as u64);
    u64b(&mut h, topo.triangle_count as u64);
    u64b(&mut h, topo.columns as u64);
    u64b(&mut h, topo.rows as u64);
    text(&mut h, &topo.topology_sha256);
    for uv in &topo.vertices_uv {
        qi(&mut h, uv[0] as f64, 1e6);
        qi(&mut h, uv[1] as f64, 1e6);
    }
    for tri in &topo.triangles {
        for v in tri {
            u64b(&mut h, *v as u64);
        }
    }
    for p in &topo.pinned_indices {
        u64b(&mut h, *p as u64);
    }
    let mat = &cache.material;
    text(&mut h, &mat.part_id);
    u64b(&mut h, mat.revision as u64);
    text(&mut h, &mat.material_name);
    for v in mat.diffuse_color {
        qi(&mut h, v as f64, 1e6);
    }
    qi(&mut h, mat.roughness as f64, 1e6);
    qi(&mut h, mat.metallic as f64, 1e6);
    qi(&mut h, mat.opacity as f64, 1e6);
    u64b(&mut h, mat.double_sided as u64);
    text(&mut h, &mat.tint_srgb);
    qi(&mut h, mat.hue_shift, 1e6);
    qi(&mut h, mat.saturation as f64, 1e6);
    qi(&mut h, mat.brightness as f64, 1e6);
    text(&mut h, mat.texture_file.as_deref().unwrap_or(""));
    text(&mut h, mat.texture_sha256.as_deref().unwrap_or(""));
    let pr = &cache.proxies;
    text(&mut h, &pr.kind);
    u64b(&mut h, pr.particle_count as u64);
    u64b(&mut h, pr.collider_count as u64);
    text(&mut h, &pr.collision_radius_policy);
    text(&mut h, &pr.note);
    for c in &pr.frame_colliders {
        u64b(&mut h, c.len() as u64);
        for col in c {
            text(&mut h, &col.name);
            for v in col.a.iter().chain(col.b.iter()) {
                qi(&mut h, *v, 1e6);
            }
            qi(&mut h, col.radius_m, 1e6);
        }
    }
    let d = &cache.diagnostics;
    text(&mut h, &d.profile);
    u64b(&mut h, d.internal_steps as u64);
    u64b(&mut h, d.iterations as u64);
    u64b(&mut h, d.substeps as u64);
    u64b(&mut h, d.particle_count as u64);
    u64b(&mut h, d.triangle_count as u64);
    u64b(&mut h, d.pinned_count as u64);
    for v in [
        d.total_mass_kg,
        d.max_stretch_ratio,
        d.max_compression_ratio,
        d.max_constraint_error_m,
        d.max_collision_penetration_m,
        d.max_final_proxy_penetration_m,
        d.max_visible_body_penetration_m,
        d.visible_penetration_duration_s,
    ] {
        qi(&mut h, v, 1e6);
    }
    // `cost_ms` is wall-clock time and stays out of the content hash.
    for v in [
        d.collision_events as u64,
        d.frames_with_visible_penetration as u64,
        d.preroll_cycles as u64,
        d.static_pose as u64,
    ] {
        u64b(&mut h, v);
    }
    u64b(&mut h, cache.frames.len() as u64);
    for f in &cache.frames {
        qi(&mut h, f.time_s, 1e9);
        u64b(&mut h, f.positions.len() as u64);
        for v in &f.positions {
            qi(&mut h, *v as f64, 1e6);
        }
        u64b(&mut h, f.normals.len() as u64);
        for v in &f.normals {
            qi(&mut h, *v as f64, 1e6);
        }
    }
    hex::encode(h.finalize())
}

#[derive(Clone, Debug, Serialize)]
pub struct ReconstructedClothFrame {
    pub time_s: f64,
    pub positions: Vec<f32>,
    pub stored_normals: Vec<f32>,
    pub reconstructed_normals: Vec<f32>,
    pub max_normal_diff: f32,
    pub uvs: Vec<[f32; 2]>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClothCacheReconstruction {
    pub cache_key: String,
    pub checksum_valid: bool,
    pub frame_count: usize,
    pub particle_count: usize,
    pub triangle_count: usize,
    pub pinned_count: usize,
    pub frames: Vec<ReconstructedClothFrame>,
    pub max_normal_diff: f32,
    pub uvs_match_vertex_count: bool,
    pub timestamps_strictly_increasing: bool,
}

fn normals_from_positions_and_triangles(
    positions: &[f32],
    triangles: &[[u32; 3]],
    vertex_count: usize,
) -> Vec<f32> {
    let mut acc = vec![DVec3::ZERO; vertex_count];
    for &[a, b, c] in triangles {
        let (a, b, c) = (a as usize, b as usize, c as usize);
        if a >= vertex_count || b >= vertex_count || c >= vertex_count {
            continue;
        }
        let p = |i: usize| {
            DVec3::new(
                positions[i * 3] as f64,
                positions[i * 3 + 1] as f64,
                positions[i * 3 + 2] as f64,
            )
        };
        let n = (p(b) - p(a)).cross(p(c) - p(a));
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    let mut out = Vec::with_capacity(vertex_count * 3);
    for n in acc {
        let v = n.normalize_or_zero();
        out.extend_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
    }
    out
}

/// Offline rider/reconstructor: validates schema/checksum/topology/timestamps,
/// reconstructs smooth normals from positions+triangles and returns geometry
/// with UV mapping; does not depend on the live studio solver.
pub fn parse_and_reconstruct_cloth_cache(bytes: &[u8]) -> Result<ClothCacheReconstruction> {
    let cache: ClothCache = serde_json::from_slice(bytes).context("invalid cloth cache JSON")?;
    ensure!(
        cache.format == CLOTH_CACHE_FORMAT,
        "unsupported cache format '{}'",
        cache.format
    );
    ensure!(
        cache.schema_version == CLOTH_CACHE_SCHEMA_VERSION,
        "unsupported cloth cache schema_version {}",
        cache.schema_version
    );
    ensure!(
        cache.topology.part_id == "knee_cloak",
        "unexpected cloth cache part_id"
    );
    ensure!(
        cache.topology.vertex_count == cloth::CLOAK_VERTICES
            && cache.topology.triangle_count == cloth::CLOAK_TRIANGLES
            && cache.topology.triangles.len() == cache.topology.triangle_count,
        "cloth cache topology count mismatch"
    );
    ensure!(
        cache.topology.vertices_uv.len() == cache.topology.vertex_count,
        "cloth cache UV count mismatch"
    );
    ensure!(
        cache.topology.pinned_indices.len() == cache.diagnostics.pinned_count,
        "cloth cache pinned count mismatch"
    );
    ensure!(
        cache.proxies.frame_colliders.len() == cache.frames.len(),
        "cloth cache proxy frame count mismatch"
    );
    ensure!(!cache.frames.is_empty(), "cloth cache has no frames");
    let stored_checksum = cache.checksum_sha256.clone();
    let computed = cloth_cache_checksum(&cache);
    let checksum_valid = computed == stored_checksum;
    ensure!(
        checksum_valid,
        "cloth cache checksum mismatch (expected {stored_checksum}, computed {computed})"
    );
    let mut frames = Vec::with_capacity(cache.frames.len());
    let mut max_normal = 0.0_f32;
    let mut last_t = f64::NEG_INFINITY;
    let mut strictly_increasing = true;
    for (i, f) in cache.frames.iter().enumerate() {
        if i > 0 && f.time_s <= last_t + 1e-9 {
            strictly_increasing = false;
        }
        ensure!(
            f.time_s.is_finite() && f.time_s >= 0.0,
            "invalid frame time"
        );
        last_t = f.time_s;
        ensure!(
            f.positions.len() == cache.topology.vertex_count * 3
                && f.normals.len() == cache.topology.vertex_count * 3,
            "cloth cache frame {i} vertex data length mismatch"
        );
        ensure!(
            f.positions.iter().all(|v| v.is_finite()) && f.normals.iter().all(|v| v.is_finite()),
            "cloth cache frame {i} contains non-finite data"
        );
        let reconstructed = normals_from_positions_and_triangles(
            &f.positions,
            &cache.topology.triangles,
            cache.topology.vertex_count,
        );
        let mut frame_diff = 0.0_f32;
        for (a, b) in f.normals.iter().zip(&reconstructed) {
            frame_diff = frame_diff.max((a - b).abs());
        }
        max_normal = max_normal.max(frame_diff);
        frames.push(ReconstructedClothFrame {
            time_s: f.time_s,
            positions: f.positions.clone(),
            stored_normals: f.normals.clone(),
            reconstructed_normals: reconstructed,
            max_normal_diff: frame_diff,
            uvs: cache.topology.vertices_uv.clone(),
        });
    }
    ensure!(
        strictly_increasing,
        "cloth cache timestamps are not strictly increasing"
    );
    Ok(ClothCacheReconstruction {
        cache_key: cache.source.cache_key,
        checksum_valid,
        frame_count: frames.len(),
        particle_count: cache.topology.vertex_count,
        triangle_count: cache.topology.triangle_count,
        pinned_count: cache.topology.pinned_indices.len(),
        frames,
        max_normal_diff: max_normal,
        uvs_match_vertex_count: cache.topology.vertices_uv.len() == cache.topology.vertex_count,
        timestamps_strictly_increasing: strictly_increasing,
    })
}

fn append_view(json: &mut Value, bin: &mut Vec<u8>, bytes: &[u8]) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let offset = bin.len();
    bin.extend_from_slice(bytes);
    let views = json["bufferViews"]
        .as_array_mut()
        .expect("bufferViews array");
    let index = views.len();
    views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bytes.len()}));
    json["buffers"][0]["byteLength"] = json!(bin.len());
    index
}

fn append_accessor(json: &mut Value, accessor: Value) -> usize {
    let acc = json["accessors"].as_array_mut().expect("accessors array");
    let index = acc.len();
    acc.push(accessor);
    index
}

fn push_f32(bytes: &mut Vec<u8>, v: f32) {
    bytes.extend_from_slice(&v.to_le_bytes());
}

fn build_glb(json: &Value, bin: &[u8]) -> Result<Vec<u8>> {
    let mut json_bytes = serde_json::to_vec(json)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin.to_vec();
    while bin_bytes.len() % 4 != 0 {
        bin_bytes.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin_bytes);
    Ok(out)
}

fn fitted_rest(pack: &AssetPack, state: &CharacterState) -> Result<(Vec<f32>, FittedRig)> {
    let mut st = state.clone();
    st.rig = None;
    st.dynamics = None;
    st.cloth = None;
    let base_eval = crate::morph::evaluate(pack, &st).map_err(|e| anyhow!(e))?;
    let base = base_eval
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&base_eval.positions)
        .to_vec();
    let fitted = pack.rig.fit(&base).map_err(|e| anyhow!(e))?;
    Ok((base, fitted))
}

type ExtensionSample = (DVec3, DQuat);
type ExtensionTracks = BTreeMap<String, Vec<ExtensionSample>>;
type VariantExtensionTracks = (String, Vec<f64>, ExtensionTracks);

struct ExtensionNodeDef {
    name: String,
    parent_base_joint: String,
}

fn variant_tracks(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    result: &SecondaryResult,
    base: &[f32],
    fitted: &FittedRig,
) -> Result<(Vec<f64>, ExtensionTracks)> {
    // Secondary simulation can emit duplicate terminal timestamps; glTF
    // requires strictly increasing sampler inputs, so keep first occurrence.
    let mut unique: Vec<&crate::secondary::SecondaryFrame> = Vec::new();
    let mut last_t = f64::NEG_INFINITY;
    for f in &result.frames {
        if f.time_s <= last_t + 1e-9 {
            continue;
        }
        last_t = f.time_s;
        unique.push(f);
    }
    ensure!(!unique.is_empty(), "secondary bake has no frames");
    let mut tracks = ExtensionTracks::new();
    for f in &unique {
        let mut rs = clip
            .sample_pose(variant, f.time_s)
            .map_err(|e| anyhow!(e))?;
        crate::equipment::apply_grip_pose(pack, state, &mut rs, Some(fitted), Some(base))
            .map_err(|e| anyhow!(e))?;
        let solve = pack.rig.solve_pose(fitted, &rs).map_err(|e| anyhow!(e))?;
        for ej in &f.extension_joints {
            let pidx = *pack
                .rig
                .joint_by_name
                .get(&ej.parent_base_joint)
                .ok_or_else(|| {
                    anyhow!(
                        "unknown extension parent base joint {}",
                        ej.parent_base_joint
                    )
                })?;
            let parent_world = solve.posed_world[pidx];
            let q = DQuat::from_xyzw(
                ej.rotation_xyzw[0],
                ej.rotation_xyzw[1],
                ej.rotation_xyzw[2],
                ej.rotation_xyzw[3],
            )
            .normalize();
            let world = DMat4::from_rotation_translation(q, DVec3::from_array(ej.position));
            let local = parent_world.inverse() * world;
            let (scale, rot, trans) = local.to_scale_rotation_translation();
            ensure!(
                scale.is_finite() && rot.is_finite() && trans.is_finite(),
                "non-finite extension joint transform for {}",
                ej.name
            );
            tracks
                .entry(ej.name.clone())
                .or_default()
                .push((trans, rot.normalize()));
        }
    }
    let n = tracks.values().next().map(Vec::len).unwrap_or(0);
    ensure!(
        tracks.values().all(|v| v.len() == n) && n == unique.len(),
        "extension track frame count mismatch"
    );
    Ok((unique.iter().map(|f| f.time_s).collect(), tracks))
}

pub struct DynamicGlbExport {
    pub bytes: Vec<u8>,
    pub report: GlbReport,
    pub summary: Value,
}

/// Export a standard-compatible GLB plus baked secondary extension nodes and
/// tracks, cloth-cache references and explicit corrective/unsupported metadata.
pub fn export_glb_dynamic<'a>(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
    animations: &[GlbAnimation<'a>],
    secondary_cfg: &SecondaryConfig,
) -> Result<DynamicGlbExport> {
    ensure!(!animations.is_empty(), "glb_dynamic requires an animation");
    secondary_cfg.validate().map_err(|e| anyhow!(e))?;
    let base: GlbExport = export_glb_with_animations(pack, state, evaluation, animations)?;
    let parsed = parse_glb(&base.bytes)?;
    let mut json = parsed.json.clone();
    let mut bin = parsed.bin.clone();
    let (base_positions, fitted) = fitted_rest(pack, state)?;
    let secondary_results: Vec<(&str, SecondaryResult)> = animations
        .iter()
        .map(|anim| {
            let res = crate::secondary::simulate(
                pack,
                state,
                anim.clip,
                anim.variant_id,
                anim.clip.duration_s(),
                30.0,
                secondary_cfg,
            )
            .map_err(|e| anyhow!(e))?;
            Ok((anim.variant_id, res))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut node_defs = Vec::<ExtensionNodeDef>::new();
    for (_, res) in &secondary_results {
        for ej in res
            .frames
            .first()
            .map(|f| f.extension_joints.as_slice())
            .unwrap_or(&[])
        {
            if !node_defs.iter().any(|d| d.name == ej.name) {
                node_defs.push(ExtensionNodeDef {
                    name: ej.name.clone(),
                    parent_base_joint: ej.parent_base_joint.clone(),
                });
            }
        }
    }
    let tracks_by_variant: Vec<VariantExtensionTracks> = secondary_results
        .iter()
        .map(|(variant, res)| {
            let (times, tracks) = variant_tracks(
                pack,
                state,
                animations
                    .iter()
                    .find(|a| a.variant_id == *variant)
                    .map(|a| a.clip)
                    .ok_or_else(|| anyhow!("missing animation clip for variant {variant}"))?,
                variant,
                res,
                &base_positions,
                &fitted,
            )?;
            Ok((variant.to_string(), times, tracks))
        })
        .collect::<Result<Vec<_>>>()?;
    // Add extension nodes as children of base attachment joints; base skin
    // joints array stays exactly the original 66.
    let mut ext_nodes = BTreeMap::<String, usize>::new();
    for def in &node_defs {
        let initial = tracks_by_variant
            .first()
            .and_then(|(_, _, tracks)| tracks.get(&def.name))
            .and_then(|v| v.first().copied())
            .ok_or_else(|| anyhow!("missing initial transform for {}", def.name))?;
        let nodes = json["nodes"].as_array().unwrap();
        let parent_idx = nodes
            .iter()
            .position(|n| n["name"].as_str() == Some(def.parent_base_joint.as_str()))
            .ok_or_else(|| anyhow!("missing base joint node {}", def.parent_base_joint))?;
        let node_idx = nodes.len();
        let q = initial.1;
        let mut node = json!({
            "name": def.name,
            "translation": [initial.0.x, initial.0.y, initial.0.z],
            "rotation": [q.x, q.y, q.z, q.w],
            "scale": [1.0, 1.0, 1.0],
            "extras": {
                "extension": true,
                "namespaced_extension_joint": true,
                "parent_base_joint": def.parent_base_joint,
                "base_joint_contract_count": 66,
                "note": "Baked secondary chain joint; not added to skin.joints; no live physics",
            },
        });
        let _ = &mut node;
        json["nodes"].as_array_mut().unwrap().push(node);
        let parent = &mut json["nodes"][parent_idx];
        if parent.get("children").is_none() {
            parent["children"] = json!([]);
        }
        parent["children"]
            .as_array_mut()
            .unwrap()
            .push(json!(node_idx));
        ext_nodes.insert(def.name.clone(), node_idx);
    }
    let mut animation_track_reports = Vec::new();
    for (variant, times, tracks) in &tracks_by_variant {
        let anim_idx = json["animations"]
            .as_array()
            .and_then(|anims| {
                anims.iter().position(|a| {
                    a["extras"]["variant"].as_str() == Some(variant.as_str())
                        || a["name"]
                            .as_str()
                            .is_some_and(|n| n.ends_with(&format!("__{variant}")))
                })
            })
            .ok_or_else(|| anyhow!("missing GLB animation for variant {variant}"))?;
        let mut time_bytes = Vec::with_capacity(times.len() * 4);
        for t in times {
            push_f32(&mut time_bytes, *t as f32);
        }
        let time_view = append_view(&mut json, &mut bin, &time_bytes);
        let time_acc = append_accessor(
            &mut json,
            json!({
                "bufferView": time_view,
                "componentType": 5126,
                "count": times.len(),
                "type": "SCALAR",
                "min": [times[0] as f32],
                "max": [times[times.len()-1] as f32],
            }),
        );
        let mut added_channels = 0usize;
        for def in &node_defs {
            let node_idx = *ext_nodes.get(&def.name).unwrap();
            let seq = tracks
                .get(&def.name)
                .ok_or_else(|| anyhow!("missing track {} for variant {variant}", def.name))?;
            let mut trans_bytes = Vec::with_capacity(seq.len() * 12);
            let mut rot_bytes = Vec::with_capacity(seq.len() * 16);
            let mut prev_q: Option<[f64; 4]> = None;
            for (trans, rot) in seq {
                push_f32(&mut trans_bytes, trans.x as f32);
                push_f32(&mut trans_bytes, trans.y as f32);
                push_f32(&mut trans_bytes, trans.z as f32);
                let mut q = [rot.x, rot.y, rot.z, rot.w];
                let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                ensure!(n.is_finite() && n > 1e-9, "degenerate extension quaternion");
                for v in &mut q {
                    *v /= n;
                }
                if let Some(prev) = prev_q {
                    if prev[0] * q[0] + prev[1] * q[1] + prev[2] * q[2] + prev[3] * q[3] < 0.0 {
                        for v in &mut q {
                            *v = -*v;
                        }
                    }
                }
                prev_q = Some(q);
                for v in q {
                    push_f32(&mut rot_bytes, v as f32);
                }
            }
            let tv = append_view(&mut json, &mut bin, &trans_bytes);
            let ta = append_accessor(
                &mut json,
                json!({"bufferView":tv,"componentType":5126,"count":seq.len(),"type":"VEC3"}),
            );
            let rv = append_view(&mut json, &mut bin, &rot_bytes);
            let ra = append_accessor(
                &mut json,
                json!({"bufferView":rv,"componentType":5126,"count":seq.len(),"type":"VEC4"}),
            );
            let anim = &mut json["animations"][anim_idx];
            let s_t = anim["samplers"].as_array().unwrap().len();
            anim["samplers"]
                .as_array_mut()
                .unwrap()
                .push(json!({"input":time_acc,"output":ta,"interpolation":"LINEAR"}));
            anim["channels"]
                .as_array_mut()
                .unwrap()
                .push(json!({"sampler":s_t,"target":{"node":node_idx,"path":"translation"}}));
            let s_r = anim["samplers"].as_array().unwrap().len();
            anim["samplers"]
                .as_array_mut()
                .unwrap()
                .push(json!({"input":time_acc,"output":ra,"interpolation":"LINEAR"}));
            anim["channels"]
                .as_array_mut()
                .unwrap()
                .push(json!({"sampler":s_r,"target":{"node":node_idx,"path":"rotation"}}));
            added_channels += 2;
        }
        animation_track_reports.push(json!({
            "variant": variant,
            "frame_count": times.len(),
            "duration_s": times[times.len()-1],
            "extension_channels_added": added_channels,
            "extension_joint_count": node_defs.len(),
        }));
    }
    // Cloth cache identity references (cache itself is a separate file).
    let mut cloth_entries = Vec::new();
    if let Some(cfg) = &state.cloth {
        if cfg.enabled {
            for anim in animations {
                let ident = cloth_source_identity(
                    pack,
                    state,
                    anim.clip,
                    anim.variant_id,
                    anim.clip.duration_s(),
                    30.0,
                    INTERCHANGE_DEFAULT_PREROLL_CYCLES,
                    cfg,
                )
                .ok();
                if let Some(ident) = ident {
                    cloth_entries.push(json!({
                        "clip_id": ident.clip_id,
                        "variant": ident.variant,
                        "format": ident.format,
                        "schema_version": ident.schema_version,
                        "separate_file": true,
                        "cache_key": ident.cache_key,
                        "recipe_sha256": ident.recipe_sha256,
                        "clip_sha256": ident.clip_sha256,
                        "solver_config_sha256": ident.solver_config_sha256,
                        "solver_version": ident.solver_version,
                    }));
                }
            }
        }
    }
    let corrective_profiles: Vec<String> = state
        .parts
        .iter()
        .filter_map(|(id, inst)| {
            let asset_known = pack.parts.get(id).is_some();
            let visible = inst["visible"] == true;
            (asset_known && visible && id == "cc0_elegant_blouse" && inst["corrections"] != false)
                .then_some(crate::f3::BLOUSE_CORRECTION_PROFILE.to_string())
        })
        .collect();
    let unsupported = vec![
        "live_cloth_solver_not_embedded: knee_cloak remains static/skinned in GLB; use separate las.cloth_point_cache export".to_string(),
        format!(
            "live_secondary_solver_not_embedded: {} chains are baked as {} namespaced extension joint nodes and TRS tracks (no live physics)",
            secondary_cfg.chains.len(),
            node_defs.len()
        ),
        "pose_driven_corrective_offsets_studio_only: blouse rest clearance is baked once into bind geometry and must never be re-applied; pose-driven offsets are not a portable glTF morph driver and are omitted".to_string(),
        "runtime_consumer_and_r3d6_lod_not_included".to_string(),
    ];
    let summary = json!({
        "schema": DYNAMIC_GLB_SCHEMA,
        "schema_version": DYNAMIC_GLB_SCHEMA_VERSION,
        "standard_glb_compatible": true,
        "base_joint_count": 66,
        "skin_joint_count": json["skins"][0]["joints"].as_array().map(|a| a.len()).unwrap_or(0),
        "extension_joint_count": node_defs.len(),
        "extension_nodes": node_defs.iter().map(|d| json!({"name": d.name, "parent_base_joint": d.parent_base_joint, "node_index": ext_nodes.get(&d.name)})).collect::<Vec<_>>(),
        "secondary_chains": secondary_cfg.chains,
        "secondary_solver_config": serde_json::to_value(secondary_cfg).unwrap_or(Value::Null),
        "secondary_solver_config_sha256": json_hash(secondary_cfg).unwrap_or_default(),
        "baked_not_live_physics": true,
        "animation_tracks": animation_track_reports,
        "cloth_caches": cloth_entries,
        "correctives": {
            "profiles": corrective_profiles,
            "state": "baked_into_bind_once",
            "rest_clearance_baked": true,
            "pose_offsets_included": false,
            "pose_offsets_studio_only": true,
            "double_apply_guard": "never_reapply_on_load_or_export",
            "note": "Blouse rest clearance is already present in GLB bind positions; applying the studio corrective again on load would double-offset. Pose-driven offsets remain studio-authored only and are explicitly unsupported in GLB.",
        },
        "units": "metres",
        "space": "glTF 2.0 Y-up; baked from canonical LAS metres via existing GLB conversion",
        "unsupported_effects": unsupported,
    });
    if json["asset"].get("extras").is_none() {
        json["asset"]["extras"] = json!({});
    }
    let extras = json["asset"]["extras"].as_object_mut().unwrap();
    extras.insert("dynamic_interchange".into(), summary.clone());
    extras.insert(
        "secondary_extension_joint_count".into(),
        json!(node_defs.len()),
    );
    extras.insert("unsupported_effects".into(), json!(unsupported));
    extras.insert(
        "secondary_export".into(),
        json!(
            "baked namespaced extension joint nodes/tracks in glb_dynamic; standard glb omits them"
        ),
    );
    let bytes = build_glb(&json, &bin)?;
    let mut report = base.report;
    report.secondary_extension_joint_count = node_defs.len();
    report.unsupported_effects = unsupported;
    Ok(DynamicGlbExport {
        bytes,
        report,
        summary,
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct DynamicGlbSummary {
    pub base_joint_count: usize,
    pub skin_joint_count: usize,
    pub extension_joint_count: usize,
    pub extension_nodes: Vec<Value>,
    pub animations: Vec<Value>,
    pub cloth_cache_entries: Vec<Value>,
    pub corrective_policy: Option<String>,
    pub unsupported_effects: Vec<String>,
    pub schema: Option<String>,
}

/// Offline structural reader for `glb_dynamic`: verifies base 66-joint skin
/// contract, namespaced extension nodes/children/tracks and explicit metadata.
pub fn parse_dynamic_glb_summary(bytes: &[u8]) -> Result<DynamicGlbSummary> {
    let parsed = parse_glb(bytes)?;
    let json = &parsed.json;
    let skins = json["skins"]
        .as_array()
        .ok_or_else(|| anyhow!("GLB missing skins"))?;
    ensure!(
        skins.len() == 1,
        "expected one base skin, got {}",
        skins.len()
    );
    let skin_joints = skins[0]["joints"]
        .as_array()
        .ok_or_else(|| anyhow!("GLB skin missing joints"))?;
    ensure!(
        skin_joints.len() == 66,
        "base skin joint count {} != 66",
        skin_joints.len()
    );
    let nodes = json["nodes"]
        .as_array()
        .ok_or_else(|| anyhow!("missing nodes"))?;
    let mut extension_nodes = Vec::new();
    for (idx, n) in nodes.iter().enumerate() {
        if n["extras"]["namespaced_extension_joint"].as_bool() == Some(true) {
            let name = n["name"].as_str().unwrap_or("");
            ensure!(
                name.starts_with(crate::secondary::EXTENSION_PREFIX),
                "extension node '{name}' is not namespaced"
            );
            extension_nodes.push(json!({"node_index": idx, "name": name, "parent_base_joint": n["extras"]["parent_base_joint"]}));
        }
    }
    let ext_indices: BTreeSet<u64> = extension_nodes
        .iter()
        .filter_map(|v| v["node_index"].as_u64())
        .collect();
    let mut animations_summary = Vec::new();
    for anim in json["animations"].as_array().into_iter().flatten() {
        let ext_channels = anim["channels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| {
                c["target"]["node"]
                    .as_u64()
                    .is_some_and(|i| ext_indices.contains(&i))
            })
            .count();
        animations_summary.push(json!({
            "name": anim["name"],
            "variant": anim["extras"]["variant"],
            "channels": anim["channels"].as_array().map(|a| a.len()).unwrap_or(0),
            "extension_channels": ext_channels,
        }));
    }
    let extras = &json["asset"]["extras"];
    let dyn_extras = &extras["dynamic_interchange"];
    ensure!(
        dyn_extras["schema"] == DYNAMIC_GLB_SCHEMA,
        "missing dynamic interchange schema metadata"
    );
    ensure!(
        dyn_extras["base_joint_count"] == 66 && dyn_extras["skin_joint_count"] == 66,
        "dynamic metadata base/skin joint contract mismatch"
    );
    ensure!(
        dyn_extras["extension_joint_count"]
            .as_u64()
            .is_some_and(|n| n as usize == extension_nodes.len()),
        "extension joint count metadata mismatch"
    );
    Ok(DynamicGlbSummary {
        base_joint_count: 66,
        skin_joint_count: skin_joints.len(),
        extension_joint_count: extension_nodes.len(),
        extension_nodes,
        animations: animations_summary,
        cloth_cache_entries: extras["dynamic_interchange"]["cloth_caches"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
        corrective_policy: dyn_extras["correctives"]["double_apply_guard"]
            .as_str()
            .map(str::to_string),
        unsupported_effects: extras["dynamic_interchange"]["unsupported_effects"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        schema: dyn_extras["schema"].as_str().map(str::to_string),
    })
}
