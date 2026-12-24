//! Skinned binary glTF 2.0 (GLB) export for Character Studio Phase D.
//!
//! Exports the visible canonical anatomical render mesh bound to the fitted
//! LAS Humanoid v1 reference skeleton. Authoring weights (up to 7 influences)
//! remain authoritative in Rust; the GLB carries a normalized four-influence
//! variant and reports the measured vertex error in metadata.

use crate::animation::AnimationClip;
use crate::assets::AssetPack;
use crate::morph::Evaluation;
use crate::parts::effective_tint_linear_rgba;
use crate::preset::CharacterState;
use crate::rig::{RigState, canonical_to_gltf, canonical_to_gltf_matrix, mat4_to_cols_f32};
use anyhow::{Context, Result, bail};
use glam::{DMat4, DVec3};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct PartGlbReport {
    pub part_id: String,
    pub revision: u32,
    pub render_vertex_count: usize,
    pub triangle_count: usize,
    pub four_influence_max_error_m: f64,
    pub material_index: usize,
    pub mesh_index: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct GlbAnimationReport {
    pub name: String,
    pub animation_id: String,
    pub variant: String,
    pub duration_s: f64,
    pub frame_count: usize,
    pub sampler_count: usize,
    pub channel_count: usize,
    pub root_translation_policy: String,
}

#[derive(Clone, Debug)]
pub struct GlbAnimation<'a> {
    pub name: String,
    pub clip: &'a AnimationClip,
    pub variant_id: &'a str,
}

/// Optional generated-equipment material supplied by the Asset Generator bridge.
#[derive(Clone, Debug)]
pub struct ExtraMaterial {
    pub color: [f64; 3],
    pub metallic: f64,
    pub roughness: f64,
    pub double_sided: bool,
    pub dye_channel: Option<u8>,
    pub base_color_png: Option<Vec<u8>>,
    pub normal_png: Option<Vec<u8>>,
    pub metallic_roughness_png: Option<Vec<u8>>,
}

/// Optional generated-equipment skinned mesh in canonical LAS bind-pose metres.
#[derive(Clone, Debug)]
pub struct ExtraSkinnedMesh {
    pub name: String,
    pub material_name: String,
    pub positions_canonical_m: Vec<[f32; 3]>,
    pub normals_canonical: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub weights: Vec<Vec<(u16, f32)>>,
    pub extras: Value,
}

/// Optional nondeforming attachment socket node parented to a canonical joint.
#[derive(Clone, Debug)]
pub struct ExtraSocketNode {
    pub name: String,
    pub parent_joint: String,
    pub local_translation: [f64; 3],
    pub local_rotation_xyzw: [f64; 4],
    pub extras: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExtraGlbMeshReport {
    pub name: String,
    pub recipe_id: Option<String>,
    pub triangle_count: usize,
    pub vertex_count: usize,
    pub material_index: usize,
    pub mesh_index: usize,
    pub max_influences: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct GlbReport {
    pub rig_id: String,
    pub pose_active: bool,
    pub render_vertex_count: usize,
    pub triangle_count: usize,
    pub primitive_count: usize,
    pub material_count: usize,
    pub skin_joint_count: usize,
    pub four_influence_max_error_m: f64,
    pub file_bytes: usize,
    pub body_triangle_count: usize,
    pub masked_body_triangles: usize,
    pub modular_part_count: usize,
    pub modular_parts: Vec<PartGlbReport>,
    pub part_four_influence_max_error_m: f64,
    pub generated_equipment_count: usize,
    pub generated_equipment_triangle_count: usize,
    pub generated_equipment_meshes: Vec<ExtraGlbMeshReport>,
    pub attachment_socket_nodes: usize,
    pub animation_count: usize,
    pub animations: Vec<GlbAnimationReport>,
    pub corrective_profiles: Vec<String>,
    pub cloth_parts: Vec<String>,
    pub secondary_extension_joint_count: usize,
    pub unsupported_effects: Vec<String>,
    pub coordinate_conversion: &'static str,
    pub uv_conversion: &'static str,
}

pub struct GlbExport {
    pub bytes: Vec<u8>,
    pub report: GlbReport,
}

struct BinBuilder {
    data: Vec<u8>,
    views: Vec<Value>,
}

impl BinBuilder {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            views: Vec::new(),
        }
    }

    fn align(&mut self, alignment: usize) {
        while self.data.len() % alignment != 0 {
            self.data.push(0);
        }
    }

    fn add_view(
        &mut self,
        bytes: &[u8],
        target: Option<u32>,
        byte_stride: Option<usize>,
        alignment: usize,
    ) -> usize {
        self.align(alignment);
        let offset = self.data.len();
        self.data.extend_from_slice(bytes);
        let mut view = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
        });
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        if let Some(stride) = byte_stride {
            view["byteStride"] = json!(stride);
        }
        self.views.push(view);
        self.views.len() - 1
    }
}

fn hex_to_linear_rgba(hex: &str) -> [f32; 4] {
    let bytes = hex.as_bytes();
    let parse = |i: usize| -> f32 {
        let s = std::str::from_utf8(&bytes[i..i + 2]).unwrap_or("00");
        u8::from_str_radix(s, 16).unwrap_or(0) as f32 / 255.0
    };
    let conv = |c: f32| -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    if bytes.len() == 7 && bytes[0] == b'#' {
        [conv(parse(1)), conv(parse(3)), conv(parse(5)), 1.0]
    } else {
        [0.8, 0.8, 0.8, 1.0]
    }
}

pub(crate) fn eye_uv([u, v]: [f32; 2]) -> [f32; 2] {
    [16. * u - 12., 16. * v - 14.5]
}

pub(crate) fn body_material(
    state: &CharacterState,
    info: &crate::assets::MaterialInfo,
    mut embed: impl FnMut(&Path) -> Result<usize>,
) -> Result<Value> {
    let m = &state.materials;
    let color = match info.key {
        _ if m.look == crate::preset::LOOK_CLAY => "#B8B3A8",
        "skin" => &m.skin_srgb,
        "eyes" => &m.eyes_srgb,
        _ => info.base_color,
    };
    let mut pbr = json!({"baseColorFactor":hex_to_linear_rgba(color),
        "metallicFactor":0., "roughnessFactor":info.roughness});
    if m.look == crate::preset::LOOK_DEEP
        && let Some(path) = crate::preset::pigment(info.key)
    {
        pbr["baseColorTexture"] = json!({"index":embed(&path)?});
    }
    Ok(json!({"name":info.key,"pbrMetallicRoughness":pbr,"alphaMode":"OPAQUE","doubleSided":false}))
}

fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

const MAX_GLB_TEXTURE_BYTES: usize = 64 * 1024 * 1024;

struct GlbTextureArena {
    images: Vec<Value>,
    textures: Vec<Value>,
    image_by_path: BTreeMap<PathBuf, usize>,
    texture_by_path: BTreeMap<PathBuf, usize>,
}

impl GlbTextureArena {
    fn new() -> Self {
        Self {
            images: Vec::new(),
            textures: Vec::new(),
            image_by_path: BTreeMap::new(),
            texture_by_path: BTreeMap::new(),
        }
    }

    fn add_png_bytes(&mut self, bin: &mut BinBuilder, bytes: &[u8], name: &str) -> Result<usize> {
        if bytes.is_empty()
            || bytes.len() > MAX_GLB_TEXTURE_BYTES
            || &bytes[..8.min(bytes.len())] != b"\x89PNG\r\n\x1a\n"
        {
            bail!(
                "generated texture '{name}' is not a valid bounded PNG ({} bytes)",
                bytes.len()
            );
        }
        let view = bin.add_view(bytes, None, None, 4);
        let image_idx = self.images.len();
        self.images.push(json!({
            "name": name,
            "mimeType": "image/png",
            "bufferView": view,
        }));
        let tex_idx = self.textures.len();
        self.textures.push(json!({
            "name": name,
            "sampler": 0,
            "source": image_idx,
        }));
        Ok(tex_idx)
    }

    fn add_texture(&mut self, bin: &mut BinBuilder, path: &Path, name: &str) -> Result<usize> {
        let key = path.to_path_buf();
        if let Some(&tex) = self.texture_by_path.get(&key) {
            return Ok(tex);
        }
        let image_idx = if let Some(&img) = self.image_by_path.get(&key) {
            img
        } else {
            let bytes = std::fs::read(path)
                .with_context(|| format!("cannot read texture {}", path.display()))?;
            if bytes.is_empty() || bytes.len() > MAX_GLB_TEXTURE_BYTES {
                bail!(
                    "texture {} has invalid byte size {} (max {})",
                    path.display(),
                    bytes.len(),
                    MAX_GLB_TEXTURE_BYTES
                );
            }
            let lower = path.to_string_lossy().to_ascii_lowercase();
            let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                "image/jpeg"
            } else if lower.ends_with(".png") {
                "image/png"
            } else {
                bail!("unsupported GLB texture extension for {}", path.display());
            };
            let view = bin.add_view(&bytes, None, None, 4);
            let idx = self.images.len();
            self.images.push(json!({
                "name": path.file_name().and_then(|n| n.to_str()).unwrap_or(name),
                "mimeType": mime,
                "bufferView": view,
            }));
            self.image_by_path.insert(key.clone(), idx);
            idx
        };
        let tex_idx = self.textures.len();
        self.textures.push(json!({
            "name": name,
            "sampler": 0,
            "source": image_idx,
        }));
        self.texture_by_path.insert(key, tex_idx);
        Ok(tex_idx)
    }
}

fn compute_bind_normals(pack: &AssetPack, positions: &[f32]) -> Vec<f32> {
    let n = pack.base_positions.len();
    let mut accum = vec![0.0_f64; n * 3];
    let at = |idx: usize| -> [f64; 3] {
        [
            positions[idx * 3] as f64,
            positions[idx * 3 + 1] as f64,
            positions[idx * 3 + 2] as f64,
        ]
    };
    for tri in &pack.render.triangle_sources {
        let a = tri.corners[0].vertex as usize;
        let b = tri.corners[1].vertex as usize;
        let c = tri.corners[2].vertex as usize;
        let p0 = at(a);
        let p1 = at(b);
        let p2 = at(c);
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        for &idx in &[a, b, c] {
            accum[idx * 3] += nx;
            accum[idx * 3 + 1] += ny;
            accum[idx * 3 + 2] += nz;
        }
    }
    let mut out = vec![0.0_f32; n * 3];
    for i in 0..n {
        let x = accum[i * 3];
        let y = accum[i * 3 + 1];
        let z = accum[i * 3 + 2];
        let len = (x * x + y * y + z * z).sqrt();
        if len > 1e-12 {
            out[i * 3] = (x / len) as f32;
            out[i * 3 + 1] = (y / len) as f32;
            out[i * 3 + 2] = (z / len) as f32;
        }
    }
    out
}

pub fn export_glb(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
) -> Result<GlbExport> {
    export_glb_with_animations(pack, state, evaluation, &[])
}

pub fn export_glb_with_animations<'a>(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
    animations: &[GlbAnimation<'a>],
) -> Result<GlbExport> {
    export_glb_with_extras(
        pack,
        state,
        evaluation,
        animations,
        &BTreeMap::new(),
        &[],
        &[],
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn export_glb_with_extras<'a>(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
    animations: &[GlbAnimation<'a>],
    extra_materials: &BTreeMap<String, ExtraMaterial>,
    extra_meshes: &[ExtraSkinnedMesh],
    extra_sockets: &[ExtraSocketNode],
    extra_metadata: Option<&Value>,
) -> Result<GlbExport> {
    export_with_body(
        pack,
        state,
        evaluation,
        animations,
        extra_materials,
        extra_meshes,
        extra_sockets,
        extra_metadata,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn export_with_body(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
    animations: &[GlbAnimation<'_>],
    extra_materials: &BTreeMap<String, ExtraMaterial>,
    extra_meshes: &[ExtraSkinnedMesh],
    extra_sockets: &[ExtraSocketNode],
    extra_metadata: Option<&Value>,
    reduced: Option<(&[crate::reduce::ReducedMeshData], &BTreeSet<u32>)>,
) -> Result<GlbExport> {
    let rig = &pack.rig;
    let animated = !animations.is_empty();
    let mut rig_state = match &state.rig {
        Some(value) => rig
            .parse_state(value)
            .map_err(|e| anyhow::anyhow!(e))
            .context("GLB export requires a valid rig state")?,
        None => RigState::rest(&rig.spec.rig_id),
    };
    let base_positions: &[f32] = match &evaluation.pre_rig_positions {
        Some(p) => p,
        None => &evaluation.positions,
    };
    if base_positions.len() != rig.weights.len() * 3 {
        bail!("canonical position count mismatch for GLB export");
    }
    let fitted_grip = rig.fit(base_positions).map_err(|e| anyhow::anyhow!(e))?;
    let base_grip_report = crate::equipment::apply_grip_pose(
        pack,
        state,
        &mut rig_state,
        Some(&fitted_grip),
        Some(base_positions),
    )
    .map_err(|e| anyhow::anyhow!(e))?;
    let mut visible_parts = Vec::new();
    let mut masked_body_triangles = BTreeSet::<u32>::new();
    for asset in &pack.parts.parts {
        let inst = pack
            .parts
            .instance_from_state(asset, &state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        if inst.visible {
            if inst.apply_body_mask {
                masked_body_triangles.extend(asset.masked_triangles.iter().copied());
            }
            visible_parts.push((asset, inst));
        }
    }
    let (fitted, solve) = rig
        .prepare_export_rig(&rig_state, base_positions)
        .map_err(|e| anyhow::anyhow!(e))?;
    // Animated exports must keep a rest-pose node base: animation channels
    // override animated joints, while uncovered leaf/root joints stay at rest.
    let rest_rig_state = RigState::rest(&rig.spec.rig_id);
    let rest_solve = if animated {
        Some(
            rig.solve_pose(&fitted, &rest_rig_state)
                .map_err(|e| anyhow::anyhow!(e))?,
        )
    } else {
        None
    };
    let base_solve = rest_solve.as_ref().unwrap_or(&solve);
    let four_err = rig
        .four_influence_error(&fitted, &solve, base_positions)
        .map_err(|e| anyhow::anyhow!(e))?;
    let reduced_weights = rig.four_influence_weights();

    let g = canonical_to_gltf_matrix();
    let render_map = &pack.render.render_to_canonical;
    let r_count = reduced.map_or(render_map.len(), |(parts, _)| {
        parts.iter().map(|m| m.positions.len()).sum()
    });
    let mut uv = pack.render.uvs.clone();
    if state.materials.look == crate::preset::LOOK_DEEP {
        for sub in pack
            .render
            .material_ranges
            .iter()
            .filter(|s| s.material == crate::assets::MATERIAL_EYES)
        {
            for &i in &pack.render.indices[sub.start..sub.start + sub.count] {
                uv[i as usize] = eye_uv(pack.render.uvs[i as usize]);
            }
        }
    }
    if uv.len() != render_map.len() {
        bail!("render UV count mismatch");
    }

    // Vertex attribute buffers (shared by all primitives). POSITION/NORMAL are
    // the bind-pose canonical morph mesh; glTF skinning (node transforms *
    // inverseBindMatrices) produces the current/posed result, matching the
    // standard skinned glTF contract rather than double-deforming vertices.
    let bind_normals = compute_bind_normals(pack, base_positions);
    let mut pos_bytes = Vec::with_capacity(r_count * 12);
    let mut nrm_bytes = Vec::with_capacity(r_count * 12);
    let mut uv_bytes = Vec::with_capacity(r_count * 8);
    let mut joints_bytes = Vec::with_capacity(r_count * 8);
    let mut weights_bytes = Vec::with_capacity(r_count * 16);
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    let full = (0..if reduced.is_some() { 0 } else { r_count }).map(|r| {
        let c = render_map[r] as usize;
        (
            DVec3::new(
                base_positions[c * 3] as f64,
                base_positions[c * 3 + 1] as f64,
                base_positions[c * 3 + 2] as f64,
            ),
            DVec3::new(
                bind_normals[c * 3] as f64,
                bind_normals[c * 3 + 1] as f64,
                bind_normals[c * 3 + 2] as f64,
            ),
            uv[r],
            reduced_weights[c].as_slice(),
        )
    });
    let derivative = reduced
        .into_iter()
        .flat_map(|(parts, _)| parts)
        .flat_map(|m| {
            let eye = m.material == crate::assets::MATERIAL_EYES
                && state.materials.look == crate::preset::LOOK_DEEP;
            (0..m.positions.len()).map(move |i| {
                (
                    DVec3::from_array(m.positions[i].map(f64::from)),
                    DVec3::from_array(m.normals[i].map(f64::from)),
                    if eye { eye_uv(m.uvs[i]) } else { m.uvs[i] },
                    m.weights[i].as_slice(),
                )
            })
        });
    for (r, (p, normal, tex, entries)) in full.chain(derivative).enumerate() {
        let pg = canonical_to_gltf(p);
        let pf = [pg.x as f32, pg.y as f32, pg.z as f32];
        for k in 0..3 {
            min_p[k] = min_p[k].min(pf[k]);
            max_p[k] = max_p[k].max(pf[k]);
            push_f32(&mut pos_bytes, pf[k]);
        }
        let n = canonical_to_gltf(normal);
        let nl = n.length();
        let nf = if nl > 1e-12 {
            [n.x / nl, n.y / nl, n.z / nl]
        } else {
            [0.0, 1.0, 0.0]
        };
        for v in nf {
            push_f32(&mut nrm_bytes, v as f32);
        }
        // Raw OBJ/Blender v (origin bottom-left) -> glTF v (origin top-left).
        let u_gl = tex[0];
        let v_gl = 1.0 - tex[1];
        push_f32(&mut uv_bytes, u_gl);
        push_f32(&mut uv_bytes, v_gl);

        let mut w = [0.0_f32; 4];
        let mut j = [0_u16; 4];
        let mut sum = 0.0_f32;
        for (slot, &(jidx, weight)) in entries.iter().take(4).enumerate() {
            j[slot] = jidx;
            w[slot] = weight;
            sum += weight;
        }
        if sum > 0.0 {
            for weight in &mut w {
                *weight /= sum;
            }
        } else {
            // Should never happen; keep deterministic error instead of silent bind.
            bail!("render vertex {r} has zero GLB weight sum");
        }
        for slot in 0..4 {
            push_u16(&mut joints_bytes, j[slot]);
            push_f32(&mut weights_bytes, w[slot]);
        }
    }

    // Body index buffer with optional non-destructive coverage mask applied by
    // filtering fully covered triangles while preserving material groups.
    let mut body_indices = Vec::with_capacity(pack.render.indices.len());
    let mut body_subs = Vec::<(u8, usize, usize)>::new();
    if let Some((parts, mask)) = reduced {
        masked_body_triangles.extend(mask);
        let mut base = 0;
        for part in parts {
            body_subs.push((part.material, body_indices.len(), part.indices.len()));
            body_indices.extend(part.indices.iter().map(|i| i + base));
            base += part.positions.len() as u32;
        }
    } else if masked_body_triangles.is_empty() {
        body_indices.extend_from_slice(&pack.render.indices);
        for sub in &pack.render.material_ranges {
            body_subs.push((sub.material, sub.start, sub.count));
        }
    } else {
        for sub in &pack.render.material_ranges {
            let tri_start = sub.start / 3;
            let tri_count = sub.count / 3;
            let start = body_indices.len();
            for t in 0..tri_count {
                let tri = (tri_start + t) as u32;
                if masked_body_triangles.contains(&tri) {
                    continue;
                }
                let base = tri_start * 3 + t * 3;
                body_indices.extend_from_slice(&pack.render.indices[base..base + 3]);
            }
            let added = body_indices.len() - start;
            if added > 0 {
                body_subs.push((sub.material, start, added));
            }
        }
    }
    let use_u16 = r_count <= u16::MAX as usize;
    let mut index_bytes = Vec::with_capacity(body_indices.len() * if use_u16 { 2 } else { 4 });
    for &idx in &body_indices {
        if use_u16 {
            push_u16(&mut index_bytes, idx as u16);
        } else {
            index_bytes.extend_from_slice(&idx.to_le_bytes());
        }
    }
    let index_component = if use_u16 { 5123_u32 } else { 5125_u32 };
    let index_size = if use_u16 { 2usize } else { 4usize };

    // Inverse bind matrices in glTF world basis G * bind_world_canonical.
    let mut ibm_bytes = Vec::with_capacity(fitted.joints.len() * 64);
    for joint in &fitted.joints {
        let world_gltf = g * joint.bind_world;
        let inv = world_gltf.inverse();
        let cols = mat4_to_cols_f32(inv);
        for v in cols {
            push_f32(&mut ibm_bytes, v);
        }
    }

    // Build binary buffer first so texture/image bufferViews can be appended
    // alongside mesh geometry views.
    let mut bin = BinBuilder::new();
    let mut texture_arena = GlbTextureArena::new();

    // Materials only for visible submeshes.
    let mut material_id_to_gltf = BTreeMap::<u8, usize>::new();
    let mut materials = Vec::<Value>::new();
    for (mat_id, _, _) in &body_subs {
        if material_id_to_gltf.contains_key(mat_id) {
            continue;
        }
        let info = pack
            .render
            .materials
            .iter()
            .find(|m| m.id == *mat_id)
            .with_context(|| format!("missing render material {mat_id}"))?;
        let gltf_idx = materials.len();
        material_id_to_gltf.insert(*mat_id, gltf_idx);
        materials.push(body_material(state, info, |path| {
            texture_arena.add_texture(&mut bin, path, info.key)
        })?);
    }
    let mut part_materials = Vec::<(String, usize)>::new();
    for (asset, inst) in &visible_parts {
        let gltf_idx = materials.len();
        part_materials.push((asset.part_id.clone(), gltf_idx));
        let opacity = inst.opacity;
        let mut material = json!({
            "name": format!("part_{}", asset.part_id),
            "pbrMetallicRoughness": {
                "baseColorFactor": effective_tint_linear_rgba(
                    &inst.tint,
                    inst.hue_shift,
                    inst.saturation,
                    inst.brightness,
                    opacity,
                ),
                "metallicFactor": inst.metallic,
                "roughnessFactor": inst.roughness,
            },
            "alphaMode": if inst.alpha_cutoff>0. {"MASK"} else if opacity < 1. { "BLEND" } else { "OPAQUE" },
            "doubleSided": asset.material.double_sided,
        });
        if inst.alpha_cutoff > 0. {
            material["alphaCutoff"] = json!(inst.alpha_cutoff);
        }
        if let Some(path) = asset.textures.get("diffuse") {
            let tex =
                texture_arena.add_texture(&mut bin, path, &format!("{}_diffuse", asset.part_id))?;
            material["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": tex});
        }
        if let Some(path) = asset.textures.get("normal") {
            let tex =
                texture_arena.add_texture(&mut bin, path, &format!("{}_normal", asset.part_id))?;
            material["normalTexture"] = json!({
                "index": tex,
                "scale": asset.material.normal_strength,
            });
        }
        if let Some(path) = asset.textures.get("ao") {
            let tex =
                texture_arena.add_texture(&mut bin, path, &format!("{}_ao", asset.part_id))?;
            material["occlusionTexture"] = json!({
                "index": tex,
                "strength": asset.material.ao_strength,
            });
        }
        materials.push(material);
    }
    let mut extra_material_indices = BTreeMap::<String, usize>::new();
    for (name, mat) in extra_materials {
        let gltf_idx = materials.len();
        extra_material_indices.insert(name.clone(), gltf_idx);
        let mut pbr = json!({
            "baseColorFactor": [
                mat.color[0],
                mat.color[1],
                mat.color[2],
                1.0
            ],
            "metallicFactor": if mat.metallic_roughness_png.is_some() { 1.0 } else { mat.metallic },
            "roughnessFactor": if mat.metallic_roughness_png.is_some() { 1.0 } else { mat.roughness },
        });
        if let Some(bytes) = mat.base_color_png.as_ref() {
            let tex =
                texture_arena.add_png_bytes(&mut bin, bytes, &format!("{name}_base_color"))?;
            pbr["baseColorTexture"] = json!({"index": tex});
            if mat.dye_channel.is_none() {
                // Non-dyed generated maps bake their colour into the PNG.
                pbr["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
            }
        }
        if let Some(bytes) = mat.metallic_roughness_png.as_ref() {
            let tex = texture_arena.add_png_bytes(
                &mut bin,
                bytes,
                &format!("{name}_metallic_roughness"),
            )?;
            pbr["metallicRoughnessTexture"] = json!({"index": tex});
        }
        let mut doc = json!({
            "name": format!("equipment_{name}"),
            "doubleSided": mat.double_sided,
            "pbrMetallicRoughness": pbr,
            "extras": {
                "generated_by": "las-assetgen",
                "dye_channel": mat.dye_channel,
            },
        });
        if let Some(bytes) = mat.normal_png.as_ref() {
            let tex = texture_arena.add_png_bytes(&mut bin, bytes, &format!("{name}_normal"))?;
            doc["normalTexture"] = json!({"index": tex, "scale": 1.0});
        }
        materials.push(doc);
    }
    let v_pos = bin.add_view(&pos_bytes, Some(34962), None, 4);
    let v_nrm = bin.add_view(&nrm_bytes, Some(34962), None, 4);
    let v_uv = bin.add_view(&uv_bytes, Some(34962), None, 4);
    let v_joints = bin.add_view(&joints_bytes, Some(34962), None, 4);
    let v_weights = bin.add_view(&weights_bytes, Some(34962), None, 4);
    let v_indices = bin.add_view(&index_bytes, Some(34963), None, 4);
    let v_ibm = bin.add_view(&ibm_bytes, None, None, 4);

    // Accessors.
    let mut accessors = Vec::<Value>::new();
    let add_acc = |accessors: &mut Vec<Value>, value: Value| -> usize {
        accessors.push(value);
        accessors.len() - 1
    };
    let a_pos = add_acc(
        &mut accessors,
        json!({
            "bufferView": v_pos, "componentType": 5126, "count": r_count,
            "type": "VEC3", "min": min_p, "max": max_p,
        }),
    );
    let a_nrm = add_acc(
        &mut accessors,
        json!({"bufferView": v_nrm, "componentType": 5126, "count": r_count, "type": "VEC3"}),
    );
    let a_uv = add_acc(
        &mut accessors,
        json!({"bufferView": v_uv, "componentType": 5126, "count": r_count, "type": "VEC2"}),
    );
    let a_joints = add_acc(
        &mut accessors,
        json!({"bufferView": v_joints, "componentType": 5123, "count": r_count, "type": "VEC4"}),
    );
    let a_weights = add_acc(
        &mut accessors,
        json!({"bufferView": v_weights, "componentType": 5126, "count": r_count, "type": "VEC4"}),
    );
    let a_ibm = add_acc(
        &mut accessors,
        json!({"bufferView": v_ibm, "componentType": 5126, "count": fitted.joints.len(), "type": "MAT4"}),
    );

    let mut primitives = Vec::<Value>::new();
    let mut body_triangle_count = 0usize;
    for (mat_id, start, count) in &body_subs {
        if *count == 0 {
            continue;
        }
        let acc = add_acc(
            &mut accessors,
            json!({
                "bufferView": v_indices,
                "byteOffset": start * index_size,
                "componentType": index_component,
                "count": count,
                "type": "SCALAR",
            }),
        );
        let mat_idx = material_id_to_gltf[mat_id];
        primitives.push(json!({
            "attributes": {
                "POSITION": a_pos,
                "NORMAL": a_nrm,
                "TEXCOORD_0": a_uv,
                "JOINTS_0": a_joints,
                "WEIGHTS_0": a_weights,
            },
            "indices": acc,
            "material": mat_idx,
            "mode": 4,
        }));
        body_triangle_count += count / 3;
    }
    if primitives.is_empty() {
        bail!("no GLB primitives to export");
    }
    // Modular skinned part meshes share the same joint hierarchy and skin.
    let mut meshes =
        vec![json!({"name": "hm08_visible_anatomical_mesh", "primitives": primitives})];
    let mut part_reports = Vec::<PartGlbReport>::new();
    let mut part_nodes = Vec::<Value>::new();
    let mut max_part_four_err = 0.0_f64;
    // Skin matrices for full-vs-four-influence error measurements.
    let skin_matrices: Vec<DMat4> = fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    for ((asset, inst), (_, mat_idx)) in visible_parts.iter().zip(part_materials.iter()) {
        let mode_support_joint = asset.mode_support_joint_index(&fitted, inst);
        let rest_eval = asset
            .evaluate(
                inst,
                base_positions,
                Some(&fitted),
                None,
                Some((base_positions, &pack.render)),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
        let p_count = asset.mesh.render_to_vertex.len();
        if rest_eval.positions.len() != p_count * 3 || rest_eval.normals.len() != p_count * 3 {
            bail!(
                "part '{}' render position/normal count mismatch",
                asset.part_id
            );
        }
        let mut p_pos_bytes = Vec::with_capacity(p_count * 12);
        let mut p_nrm_bytes = Vec::with_capacity(p_count * 12);
        let mut p_uv_bytes = Vec::with_capacity(p_count * 8);
        let mut p_joints_bytes = Vec::with_capacity(p_count * 8);
        let mut p_weights_bytes = Vec::with_capacity(p_count * 16);
        let mut p_min = [f32::INFINITY; 3];
        let mut p_max = [f32::NEG_INFINITY; 3];
        for r in 0..p_count {
            let vi = asset.mesh.render_to_vertex[r] as usize;
            let p = DVec3::new(
                rest_eval.positions[r * 3] as f64,
                rest_eval.positions[r * 3 + 1] as f64,
                rest_eval.positions[r * 3 + 2] as f64,
            );
            let pg = canonical_to_gltf(p);
            let pf = [pg.x as f32, pg.y as f32, pg.z as f32];
            for k in 0..3 {
                p_min[k] = p_min[k].min(pf[k]);
                p_max[k] = p_max[k].max(pf[k]);
                push_f32(&mut p_pos_bytes, pf[k]);
            }
            let n = canonical_to_gltf(DVec3::new(
                rest_eval.normals[r * 3] as f64,
                rest_eval.normals[r * 3 + 1] as f64,
                rest_eval.normals[r * 3 + 2] as f64,
            ));
            let nl = n.length();
            let nf = if nl > 1e-12 {
                [n.x / nl, n.y / nl, n.z / nl]
            } else {
                [0.0, 1.0, 0.0]
            };
            for v in nf {
                push_f32(&mut p_nrm_bytes, v as f32);
            }
            let uv = asset.mesh.uvs[r];
            push_f32(&mut p_uv_bytes, uv[0]);
            push_f32(&mut p_uv_bytes, 1.0 - uv[1]);
            let entries = &asset.weights[vi];
            let mut w = [0.0_f32; 4];
            let mut j = [0_u16; 4];
            if let Some(jidx) = mode_support_joint {
                // Named-mode rigid equipment follows the active support joint
                // (LeftHand hand_gripped / LeftForeArm forearm_strapped).
                j[0] = jidx as u16;
                w[0] = 1.0;
            } else {
                let mut sum = 0.0_f32;
                for (slot, &(jidx, weight)) in entries.iter().take(4).enumerate() {
                    j[slot] = jidx;
                    w[slot] = weight;
                    sum += weight;
                }
                if sum <= 0.0 {
                    bail!(
                        "part '{}' render vertex {r} has zero weight sum",
                        asset.part_id
                    );
                }
                for weight in &mut w {
                    *weight /= sum;
                }
            }
            for slot in 0..4 {
                push_u16(&mut p_joints_bytes, j[slot]);
                push_f32(&mut p_weights_bytes, w[slot]);
            }
        }
        // Four-influence error for this part at the evaluated pose.
        let base_part_all = asset
            .rest_positions(inst, base_positions, Some(&fitted))?
            .into_flattened();
        let mut part_err = 0.0_f64;
        if mode_support_joint.is_none() {
            for (vi, entries) in asset.weights.iter().enumerate() {
                let p = DVec3::new(
                    base_part_all[vi * 3] as f64,
                    base_part_all[vi * 3 + 1] as f64,
                    base_part_all[vi * 3 + 2] as f64,
                );
                let mut full = DVec3::ZERO;
                for &(jidx, w) in entries {
                    full += skin_matrices[jidx as usize].transform_point3(p) * w as f64;
                }
                let mut reduced = DVec3::ZERO;
                let mut sum = 0.0_f64;
                let mut top: Vec<(u16, f32)> = entries.clone();
                top.sort_by(|a, b| {
                    b.1.partial_cmp(&a.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.0.cmp(&b.0))
                });
                top.truncate(4);
                for &(_, w) in &top {
                    sum += w as f64;
                }
                for &(jidx, w) in &top {
                    reduced += skin_matrices[jidx as usize].transform_point3(p) * (w as f64 / sum);
                }
                part_err = part_err.max((full - reduced).length());
            }
        }
        max_part_four_err = max_part_four_err.max(part_err);
        // Part indices.
        let p_use_u16 = p_count <= u16::MAX as usize;
        let mut p_index_bytes =
            Vec::with_capacity(asset.mesh.indices.len() * if p_use_u16 { 2 } else { 4 });
        for &idx in &asset.mesh.indices {
            if p_use_u16 {
                push_u16(&mut p_index_bytes, idx as u16);
            } else {
                p_index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
        let p_index_component = if p_use_u16 { 5123_u32 } else { 5125_u32 };
        let pv_pos = bin.add_view(&p_pos_bytes, Some(34962), None, 4);
        let pv_nrm = bin.add_view(&p_nrm_bytes, Some(34962), None, 4);
        let pv_uv = bin.add_view(&p_uv_bytes, Some(34962), None, 4);
        let pv_joints = bin.add_view(&p_joints_bytes, Some(34962), None, 4);
        let pv_weights = bin.add_view(&p_weights_bytes, Some(34962), None, 4);
        let pv_indices = bin.add_view(&p_index_bytes, Some(34963), None, 4);
        let pa_pos = add_acc(
            &mut accessors,
            json!({"bufferView": pv_pos, "componentType": 5126, "count": p_count, "type": "VEC3", "min": p_min, "max": p_max}),
        );
        let pa_nrm = add_acc(
            &mut accessors,
            json!({"bufferView": pv_nrm, "componentType": 5126, "count": p_count, "type": "VEC3"}),
        );
        let pa_uv = add_acc(
            &mut accessors,
            json!({"bufferView": pv_uv, "componentType": 5126, "count": p_count, "type": "VEC2"}),
        );
        let pa_joints = add_acc(
            &mut accessors,
            json!({"bufferView": pv_joints, "componentType": 5123, "count": p_count, "type": "VEC4"}),
        );
        let pa_weights = add_acc(
            &mut accessors,
            json!({"bufferView": pv_weights, "componentType": 5126, "count": p_count, "type": "VEC4"}),
        );
        let pa_indices = add_acc(
            &mut accessors,
            json!({"bufferView": pv_indices, "componentType": p_index_component, "count": asset.mesh.indices.len(), "type": "SCALAR"}),
        );
        let mesh_index = meshes.len();
        meshes.push(json!({
            "name": format!("part_{}", asset.part_id),
            "primitives": [{
                "attributes": {
                    "POSITION": pa_pos,
                    "NORMAL": pa_nrm,
                    "TEXCOORD_0": pa_uv,
                    "JOINTS_0": pa_joints,
                    "WEIGHTS_0": pa_weights,
                },
                "indices": pa_indices,
                "material": mat_idx,
                "mode": 4,
            }],
        }));
        let mut attachment = json!(asset.attachment);
        if let Some(profile) = inst.fit_profile {
            attachment["fit_profile"] = profile.into();
        }
        part_nodes.push(json!({
            "name": format!("Part:{}", asset.part_id),
            "mesh": mesh_index,
            "skin": 0,
            "extras": {
                "part_id": asset.part_id,
                "part_revision": asset.revision,
                "attachment": attachment,
                "instance": state.parts.get(&asset.part_id),
                "support_joint": mode_support_joint
                    .or_else(|| asset.attachment.as_ref().map(|a| a.support_joint_index(&fitted, inst.attachment_mode.as_deref())))
                    .and_then(|i| fitted.joints.get(i))
                    .map(|j| j.name.clone()),
                "attachment_basis": "LAS metres, +Z up, +Y forward; baked into bind vertices; named-mode rigid parts follow active support joint",
                "license": asset.license,
                "apply_body_mask": inst.apply_body_mask && !asset.masked_triangles.is_empty(),
            },
        }));
        part_reports.push(PartGlbReport {
            part_id: asset.part_id.clone(),
            revision: asset.revision,
            render_vertex_count: p_count,
            triangle_count: asset.mesh.triangle_count,
            four_influence_max_error_m: part_err,
            material_index: *mat_idx,
            mesh_index,
        });
    }
    // Generated Asset Generator equipment meshes share the same canonical skin.
    let mut extra_reports = Vec::<ExtraGlbMeshReport>::new();
    let mut extra_nodes = Vec::<Value>::new();
    // Meshes on an equipment pivot use a second skin. The LAS66 skin of the
    // body, hair and every other garment stays exactly as it was.
    let palette = crate::rigid_armor::palette(pack);
    let pivoted = |m: &ExtraSkinnedMesh| {
        let mut joints = m.weights.iter().flatten().map(|w| w.0 as usize);
        joints.any(|j| j >= rig.spec.joints.len())
    };
    let any_pivot = extra_meshes.iter().any(pivoted);
    for extra in extra_meshes {
        let v_count = extra.positions_canonical_m.len();
        if v_count == 0
            || extra.normals_canonical.len() != v_count
            || extra.uvs.len() != v_count
            || extra.weights.len() != v_count
        {
            bail!(
                "generated equipment mesh '{}' vertex attribute count mismatch",
                extra.name
            );
        }
        if extra.indices.is_empty() || extra.indices.len() % 3 != 0 {
            bail!(
                "generated equipment mesh '{}' has invalid index buffer",
                extra.name
            );
        }
        let mat_idx = *extra_material_indices
            .get(&extra.material_name)
            .with_context(|| {
                format!(
                    "generated equipment mesh '{}' references missing material '{}'",
                    extra.name, extra.material_name
                )
            })?;
        let mut ex_pos = Vec::with_capacity(v_count * 12);
        let mut ex_nrm = Vec::with_capacity(v_count * 12);
        let mut ex_uv = Vec::with_capacity(v_count * 8);
        let mut ex_joints = Vec::with_capacity(v_count * 8);
        let mut ex_weights = Vec::with_capacity(v_count * 16);
        let mut ex_min = [f32::INFINITY; 3];
        let mut ex_max = [f32::NEG_INFINITY; 3];
        let mut max_infl = 0usize;
        for vi in 0..v_count {
            let pg = canonical_to_gltf(DVec3::from_array(
                extra.positions_canonical_m[vi].map(f64::from),
            ));
            let pf = [pg.x as f32, pg.y as f32, pg.z as f32];
            for k in 0..3 {
                ex_min[k] = ex_min[k].min(pf[k]);
                ex_max[k] = ex_max[k].max(pf[k]);
                push_f32(&mut ex_pos, pf[k]);
            }
            let ng = canonical_to_gltf(DVec3::from_array(
                extra.normals_canonical[vi].map(f64::from),
            ));
            let nl = ng.length();
            let nf = if nl > 1e-12 {
                [(ng.x / nl) as f32, (ng.y / nl) as f32, (ng.z / nl) as f32]
            } else {
                [0.0, 1.0, 0.0]
            };
            for v in nf {
                push_f32(&mut ex_nrm, v);
            }
            push_f32(&mut ex_uv, extra.uvs[vi][0]);
            push_f32(&mut ex_uv, extra.uvs[vi][1]);
            let mut entries = extra.weights[vi].clone();
            for (j, _) in &entries {
                if *j as usize >= palette.len() {
                    bail!(
                        "generated equipment mesh '{}' references invalid joint index {j}",
                        extra.name
                    );
                }
            }
            entries.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            entries.truncate(4);
            let sum: f32 = entries.iter().map(|(_, w)| *w).sum();
            if !sum.is_finite() || sum <= 0.0 {
                bail!(
                    "generated equipment mesh '{}' vertex {vi} has zero weight sum",
                    extra.name
                );
            }
            let mut j = [0_u16; 4];
            let mut w = [0.0_f32; 4];
            for (slot, &(jidx, weight)) in entries.iter().enumerate() {
                j[slot] = jidx;
                w[slot] = weight / sum;
            }
            max_infl = max_infl.max(entries.len());
            for slot in 0..4 {
                push_u16(&mut ex_joints, j[slot]);
                push_f32(&mut ex_weights, w[slot]);
            }
        }
        let ex_use_u16 = v_count <= u16::MAX as usize;
        let mut ex_idx = Vec::with_capacity(extra.indices.len() * if ex_use_u16 { 2 } else { 4 });
        for &idx in &extra.indices {
            if idx as usize >= v_count {
                bail!(
                    "generated equipment mesh '{}' index {idx} out of range",
                    extra.name
                );
            }
            if ex_use_u16 {
                push_u16(&mut ex_idx, idx as u16);
            } else {
                ex_idx.extend_from_slice(&idx.to_le_bytes());
            }
        }
        let ex_idx_component = if ex_use_u16 { 5123_u32 } else { 5125_u32 };
        let ev_pos = bin.add_view(&ex_pos, Some(34962), None, 4);
        let ev_nrm = bin.add_view(&ex_nrm, Some(34962), None, 4);
        let ev_uv = bin.add_view(&ex_uv, Some(34962), None, 4);
        let ev_j = bin.add_view(&ex_joints, Some(34962), None, 4);
        let ev_w = bin.add_view(&ex_weights, Some(34962), None, 4);
        let ev_i = bin.add_view(&ex_idx, Some(34963), None, 4);
        let ea_pos = add_acc(
            &mut accessors,
            json!({"bufferView": ev_pos, "componentType": 5126, "count": v_count, "type": "VEC3", "min": ex_min, "max": ex_max}),
        );
        let ea_nrm = add_acc(
            &mut accessors,
            json!({"bufferView": ev_nrm, "componentType": 5126, "count": v_count, "type": "VEC3"}),
        );
        let ea_uv = add_acc(
            &mut accessors,
            json!({"bufferView": ev_uv, "componentType": 5126, "count": v_count, "type": "VEC2"}),
        );
        let ea_j = add_acc(
            &mut accessors,
            json!({"bufferView": ev_j, "componentType": 5123, "count": v_count, "type": "VEC4"}),
        );
        let ea_w = add_acc(
            &mut accessors,
            json!({"bufferView": ev_w, "componentType": 5126, "count": v_count, "type": "VEC4"}),
        );
        let ea_i = add_acc(
            &mut accessors,
            json!({"bufferView": ev_i, "componentType": ex_idx_component, "count": extra.indices.len(), "type": "SCALAR"}),
        );
        let mesh_index = meshes.len();
        meshes.push(json!({
            "name": extra.name,
            "primitives": [{
                "attributes": {
                    "POSITION": ea_pos,
                    "NORMAL": ea_nrm,
                    "TEXCOORD_0": ea_uv,
                    "JOINTS_0": ea_j,
                    "WEIGHTS_0": ea_w,
                },
                "indices": ea_i,
                "material": mat_idx,
                "mode": 4,
            }],
        }));
        let mut node_extras = extra.extras.clone();
        if let Some(obj) = node_extras.as_object_mut() {
            obj.insert("generated_equipment".into(), json!(true));
            obj.insert("material".into(), json!(extra.material_name));
        }
        extra_nodes.push(json!({
            "name": format!("Equipment:{}", extra.name),
            "mesh": mesh_index,
            "skin": usize::from(pivoted(extra)),
            "extras": node_extras,
        }));
        extra_reports.push(ExtraGlbMeshReport {
            name: extra.name.clone(),
            recipe_id: extra
                .extras
                .get("recipe_id")
                .and_then(Value::as_str)
                .map(str::to_string),
            triangle_count: extra.indices.len() / 3,
            vertex_count: v_count,
            material_index: mat_idx,
            mesh_index,
            max_influences: max_infl,
        });
    }
    let generated_equipment_triangle_count = extra_reports
        .iter()
        .map(|r| r.triangle_count)
        .sum::<usize>();
    let total_triangles = body_triangle_count
        + part_reports.iter().map(|p| p.triangle_count).sum::<usize>()
        + generated_equipment_triangle_count;

    // Joint hierarchy nodes: root + source bones in schema order.
    let joint_nodes: Vec<usize> = (0..rig.spec.joints.len()).collect();
    let mut children = vec![Vec::<usize>::new(); rig.spec.joints.len()];
    for (idx, joint) in rig.spec.joints.iter().enumerate() {
        if let Some(parent) = &joint.parent {
            let pidx = *rig.joint_by_name.get(parent).unwrap();
            children[pidx].push(idx);
        }
    }
    let mut nodes = Vec::<Value>::new();
    for (idx, joint) in rig.spec.joints.iter().enumerate() {
        let local = if idx == 0 {
            // Root world transform must be expressed in glTF Y-up world.
            g * base_solve.posed_world[0]
        } else {
            base_solve.posed_local[idx]
        };
        let mut node = json!({
            "name": joint.name,
            "extras": {
                "joint_index": idx,
                "role": joint.role,
                "semantic_alias": joint.semantic_alias,
                "weighted": joint.weighted,
                "deform": joint.deform,
                "leaf_marker": joint.leaf_marker,
            },
        });
        if animated {
            // glTF animation channels target TRS properties; a node with
            // `matrix` cannot be driven portably by animation samplers.
            let (scale, rotation, translation) = local.to_scale_rotation_translation();
            if !scale.is_finite() || !rotation.is_finite() || !translation.is_finite() {
                bail!("non-finite TRS transform for GLB joint {}", joint.name);
            }
            node["translation"] = json!([translation.x, translation.y, translation.z]);
            node["rotation"] = json!([rotation.x, rotation.y, rotation.z, rotation.w]);
            node["scale"] = json!([scale.x, scale.y, scale.z]);
        } else {
            node["matrix"] = json!(mat4_to_cols_f32(local));
        }
        if !children[idx].is_empty() {
            node["children"] = json!(children[idx]);
        }
        nodes.push(node);
    }
    let body_node_index = nodes.len();
    nodes.push(json!({
        "name": "CharacterMesh",
        "mesh": 0,
        "skin": 0,
        "extras": {
            "body_mask_applied": !masked_body_triangles.is_empty(),
            "masked_body_triangles": masked_body_triangles.len(),
        },
    }));
    let part_node_start = nodes.len();
    nodes.extend(part_nodes);
    let extra_node_start = nodes.len();
    nodes.extend(extra_nodes);
    let socket_node_start = nodes.len();
    let mut attachment_socket_nodes = 0usize;
    for sock in extra_sockets {
        let Some(&parent_idx) = rig.joint_by_name.get(&sock.parent_joint) else {
            bail!(
                "attachment socket '{}' references unknown parent joint '{}'",
                sock.name,
                sock.parent_joint
            );
        };
        let node_idx = nodes.len();
        nodes.push(json!({
            "name": sock.name,
            "translation": sock.local_translation,
            "rotation": sock.local_rotation_xyzw,
            "extras": sock.extras,
        }));
        if let Some(Value::Array(kids)) = nodes[parent_idx].get_mut("children") {
            kids.push(json!(node_idx));
        } else {
            nodes[parent_idx]["children"] = json!([node_idx]);
        }
        attachment_socket_nodes += 1;
    }
    let pivot_node_start = nodes.len();
    if any_pivot {
        let pivots = las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS;
        let locals = crate::rigid_armor::pivot_locals(&fitted, base_solve);
        for (p, (base, _, local)) in pivots.iter().zip(locals) {
            let idx = nodes.len();
            let mut node = json!({
                "name": p.name,
                "extras": {"kind": "equipment_pivot", "base": p.base, "driver": p.driver, "share": p.share},
            });
            if animated {
                let (_, r, t) = local.to_scale_rotation_translation();
                node["translation"] = json!([t.x, t.y, t.z]);
                node["rotation"] = json!([r.x, r.y, r.z, r.w]);
            } else {
                node["matrix"] = json!(mat4_to_cols_f32(local));
            }
            nodes.push(node);
            if let Some(Value::Array(kids)) = nodes[base].get_mut("children") {
                kids.push(json!(idx));
            } else {
                nodes[base]["children"] = json!([idx]);
            }
        }
    }
    let pivot_ibm = any_pivot.then(|| {
        let drivers = crate::rigid_armor::pivot_locals(&fitted, base_solve).map(|p| p.1);
        let mut bytes = Vec::new();
        for i in (0..joint_nodes.len()).chain(drivers) {
            for v in mat4_to_cols_f32((g * fitted.joints[i].bind_world).inverse()) {
                push_f32(&mut bytes, v);
            }
        }
        let view = bin.add_view(&bytes, None, None, 4);
        add_acc(
            &mut accessors,
            json!({"bufferView": view, "componentType": 5126, "count": bytes.len() / 64, "type": "MAT4"}),
        )
    });
    let mut scene_nodes = vec![0usize, body_node_index];
    scene_nodes.extend(part_node_start..extra_node_start);
    scene_nodes.extend(extra_node_start..socket_node_start);

    // glTF 2.0 animation samplers: source timestamps are preserved exactly;
    // rotations are normalized and sign-continuous per channel; root-motion
    // translation targets las_motion_root in glTF world/parent axes; pelvis
    // translation targets the fitted Hips local node. All animated nodes carry
    // explicit TRS (no matrix) above.
    let joint_node_local = |solve: &crate::rig::RigSolve, idx: usize| -> DMat4 {
        if idx == 0 {
            g * solve.posed_world[0]
        } else {
            solve.posed_local[idx]
        }
    };
    let pivot_count = las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS.len();
    let mut animations_json = Vec::<Value>::new();
    let mut animation_reports = Vec::<GlbAnimationReport>::new();
    let pelvis_idx = rig.pelvis_joint_index();
    for anim in animations {
        let clip = anim.clip;
        if clip.rig_id != rig.spec.rig_id {
            bail!(
                "animation '{}' rig_id '{}' does not match GLB rig '{}'",
                clip.animation_id,
                clip.rig_id,
                rig.spec.rig_id
            );
        }
        let variant = clip.variant(anim.variant_id).ok_or_else(|| {
            anyhow::anyhow!(
                "animation '{}' has no variant '{}'",
                clip.animation_id,
                anim.variant_id
            )
        })?;
        if clip.frames.is_empty() {
            bail!("animation '{}' has no frames", clip.animation_id);
        }
        let mut prev_time = -1.0_f64;
        for (fi, frame) in clip.frames.iter().enumerate() {
            if !frame.time.is_finite() || frame.time < 0.0 || (fi > 0 && frame.time <= prev_time) {
                bail!(
                    "animation '{}' has invalid/non-increasing frame time at {fi}",
                    anim.name
                );
            }
            prev_time = frame.time;
        }
        let mut frame_states = Vec::with_capacity(clip.frames.len());
        for frame in &clip.frames {
            let mut rig_frame = clip
                .sample_pose(anim.variant_id, frame.time)
                .map_err(|e| anyhow::anyhow!("sample animation '{}': {e}", anim.name))?;
            crate::equipment::apply_grip_pose(
                pack,
                state,
                &mut rig_frame,
                Some(&fitted),
                Some(base_positions),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            let solve = rig
                .solve_pose(&fitted, &rig_frame)
                .map_err(|e| anyhow::anyhow!("solve animation '{}': {e}", anim.name))?;
            frame_states.push(solve);
        }
        let mut rotating_joints = BTreeSet::<usize>::new();
        for frame in &clip.frames {
            for name in frame.pose.keys() {
                let idx = *rig.joint_by_name.get(name).ok_or_else(|| {
                    anyhow::anyhow!(
                        "animation '{}' references unknown joint '{name}'",
                        anim.name
                    )
                })?;
                rotating_joints.insert(idx);
            }
        }
        let mut grip_template = RigState::rest(&rig.spec.rig_id);
        crate::equipment::apply_grip_pose(
            pack,
            state,
            &mut grip_template,
            Some(&fitted),
            Some(base_positions),
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        for name in grip_template.pose.keys() {
            if let Some(&idx) = rig.joint_by_name.get(name) {
                rotating_joints.insert(idx);
            }
        }
        // Shared time accessor for all channels in this animation.
        let mut time_bytes = Vec::with_capacity(clip.frames.len() * 4);
        for frame in &clip.frames {
            push_f32(&mut time_bytes, frame.time as f32);
        }
        let time_view = bin.add_view(&time_bytes, None, None, 4);
        let time_min = clip.frames[0].time as f32;
        let time_max = clip.frames[clip.frames.len() - 1].time as f32;
        let time_acc = add_acc(
            &mut accessors,
            json!({
                "bufferView": time_view,
                "componentType": 5126,
                "count": clip.frames.len(),
                "type": "SCALAR",
                "min": [time_min],
                "max": [time_max],
            }),
        );

        let mut samplers = Vec::<Value>::new();
        let mut channels = Vec::<Value>::new();
        let add_sampler = |samplers: &mut Vec<Value>,
                           channels: &mut Vec<Value>,
                           input_acc: usize,
                           bin: &mut BinBuilder,
                           accessors: &mut Vec<Value>,
                           bytes: &[u8],
                           value_type: &str,
                           component_count: usize,
                           node: usize,
                           path: &str| {
            let view = bin.add_view(bytes, None, None, 4);
            let out_acc = add_acc(
                accessors,
                json!({
                    "bufferView": view,
                    "componentType": 5126,
                    "count": component_count,
                    "type": value_type,
                }),
            );
            let sampler_index = samplers.len();
            samplers.push(json!({
                "input": input_acc,
                "output": out_acc,
                "interpolation": "LINEAR",
            }));
            channels.push(json!({
                "sampler": sampler_index,
                "target": {"node": node, "path": path},
            }));
        };
        for idx in rotating_joints {
            let mut bytes = Vec::with_capacity(clip.frames.len() * 16);
            let mut prev_q: Option<[f64; 4]> = None;
            for solve in &frame_states {
                let (_, q, _) = joint_node_local(solve, idx).to_scale_rotation_translation();
                let mut qv = [q.x, q.y, q.z, q.w];
                let n = (qv[0] * qv[0] + qv[1] * qv[1] + qv[2] * qv[2] + qv[3] * qv[3]).sqrt();
                if !n.is_finite() || n < 1e-12 {
                    bail!(
                        "animation '{}' produced degenerate quaternion at joint {}",
                        anim.name,
                        rig.spec.joints[idx].name
                    );
                }
                for v in &mut qv {
                    *v /= n;
                }
                if let Some(prev) = prev_q {
                    let dot = prev[0] * qv[0] + prev[1] * qv[1] + prev[2] * qv[2] + prev[3] * qv[3];
                    if dot < 0.0 {
                        for v in &mut qv {
                            *v = -*v;
                        }
                    }
                }
                prev_q = Some(qv);
                for v in qv {
                    push_f32(&mut bytes, v as f32);
                }
            }
            add_sampler(
                &mut samplers,
                &mut channels,
                time_acc,
                &mut bin,
                &mut accessors,
                &bytes,
                "VEC4",
                clip.frames.len(),
                idx,
                "rotation",
            );
        }
        // A pivot sits at a fixed offset from its base joint: rotation only.
        for k in 0..if any_pivot { pivot_count } else { 0 } {
            let mut bytes = Vec::with_capacity(clip.frames.len() * 16);
            let mut prev = glam::DQuat::IDENTITY;
            for (i, solve) in frame_states.iter().enumerate() {
                let local = crate::rigid_armor::pivot_locals(&fitted, solve)[k].2;
                let mut q = local.to_scale_rotation_translation().1.normalize();
                if i > 0 && prev.dot(q) < 0. {
                    q = -q;
                }
                prev = q;
                for v in q.to_array() {
                    push_f32(&mut bytes, v as f32);
                }
            }
            add_sampler(
                &mut samplers,
                &mut channels,
                time_acc,
                &mut bin,
                &mut accessors,
                &bytes,
                "VEC4",
                clip.frames.len(),
                pivot_node_start + k,
                "rotation",
            );
        }
        // Translation channels: root for root-motion variant and pelvis/Hips.
        // Always export root translation: root_motion carries source travel;
        // in_place explicitly keys zero so switching animations cannot inherit
        // a previous clip's root transform in engines/importers that retain
        // unanimated pose properties.
        let mut translation_joints = BTreeSet::<usize>::new();
        if let Some(root_idx) = rig.root_joint_index() {
            translation_joints.insert(root_idx);
        }
        if let Some(pidx) = pelvis_idx {
            // Export Hips translation whenever its local translation varies
            // (including the vertical bob in both variants).
            let varies = frame_states.iter().any(|solve| {
                let local_t = joint_node_local(solve, pidx).w_axis.truncate();
                let rest_t = joint_node_local(base_solve, pidx).w_axis.truncate();
                (local_t - rest_t).length() > 1e-9
            });
            if varies {
                translation_joints.insert(pidx);
            }
        }
        for idx in translation_joints {
            let mut bytes = Vec::with_capacity(clip.frames.len() * 12);
            for solve in &frame_states {
                let (_, _, t) = joint_node_local(solve, idx).to_scale_rotation_translation();
                push_f32(&mut bytes, t.x as f32);
                push_f32(&mut bytes, t.y as f32);
                push_f32(&mut bytes, t.z as f32);
            }
            add_sampler(
                &mut samplers,
                &mut channels,
                time_acc,
                &mut bin,
                &mut accessors,
                &bytes,
                "VEC3",
                clip.frames.len(),
                idx,
                "translation",
            );
        }
        let duration_s = clip.duration_s();
        let frame_count = clip.frames.len();
        let channel_count = channels.len();
        let sampler_count = samplers.len();
        animations_json.push(json!({
            "name": anim.name,
            "samplers": samplers,
            "channels": channels,
            "extras": {
                "animation_id": clip.animation_id,
                "variant": anim.variant_id,
                "root_translation_policy": variant.root_translation_policy,
                "source_fps": clip.source.get("fps"),
                "source_frame_start": clip.source.get("frame_start"),
                "source_frame_end": clip.source.get("frame_end"),
                "duration_s": duration_s,
                "frame_count": frame_count,
                "loop": clip.loop_info,
                "source": clip.source,
                "rig_id": clip.rig_id,
            },
        }));
        animation_reports.push(GlbAnimationReport {
            name: anim.name.clone(),
            animation_id: clip.animation_id.clone(),
            variant: anim.variant_id.to_string(),
            duration_s,
            frame_count,
            sampler_count,
            channel_count,
            root_translation_policy: variant.root_translation_policy.clone(),
        });
    }

    let corrective_profiles: Vec<String> = visible_parts
        .iter()
        .filter(|(a, i)| a.part_id == "cc0_elegant_blouse" && i.corrections)
        .map(|_| "blouse.fit.v1".to_string())
        .collect();
    let cloth_parts: Vec<String> = visible_parts
        .iter()
        .filter(|(a, _)| a.part_id == "knee_cloak")
        .map(|(a, _)| a.part_id.clone())
        .collect();
    let secondary_extension_joint_count = state
        .dynamics
        .as_ref()
        .filter(|d| d.enabled)
        .map(|d| {
            d.chains
                .iter()
                .map(|c| if c == "swept_ponytail" { 8 } else { 2 })
                .sum()
        })
        .unwrap_or(0);
    let mut unsupported_effects = Vec::new();
    if !cloth_parts.is_empty() {
        unsupported_effects.push("live_cloth_solver_not_exported: knee_cloak exported as static skinned geometry; use Character Studio offline cloth frames/cache".to_string());
    }
    if let Some(d) = state.dynamics.as_ref().filter(|d| d.enabled) {
        unsupported_effects.push(format!("live_secondary_solver_not_exported: {} chains ({} optional extension joints) are lab/baked API data, not live glTF physics", d.chains.len(), secondary_extension_joint_count));
    }
    if !corrective_profiles.is_empty() {
        unsupported_effects.push("pose_driven_corrective_offsets_are_studio_only: blouse.fit.v1 rest clearance is baked into bind positions; pose-driven offsets are not a portable glTF morph driver".to_string());
    }
    let mut gltf = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("Character Studio {} (LAS Humanoid v1 skinned GLB)", env!("CARGO_PKG_VERSION")),
            "extras": {
                "rig_id": rig.spec.rig_id,
                "rig_schema_version": rig.spec.schema_version,
                "source_fbx_sha256": rig.weights_source_fbx_sha256,
                "canonical_to_gltf": "(-x, z, y): proper rotation, glTF Y-up +Z forward; canonical right maps -X",
                "uv_conversion": "v_gltf = 1 - v_obj",
                "authoring_weights": "full up-to-7-influence weights retained in Rust; GLB carries normalized strongest 4 influences",
                "four_influence_max_error_m": four_err,
                "pose_active": !animated && !rig_state.pose.is_empty(),
                "animated_export": animated,
                "animation_base_pose": if animated { "rest" } else { "current_or_rest" },
                "bind_vertex_contract": "POSITION/NORMAL are bind-pose canonical morph geometry; node transforms + inverseBindMatrices produce the current/animated pose at runtime",
                "canonical_state_not_included": "authoritative morph state remains Character JSON; GLB carries evaluated skinned geometry via skin semantics",
                "corrective_profiles": corrective_profiles.clone(),
                "equipment_grip_authoring": {
                    "solver": base_grip_report.solver,
                    "applied": base_grip_report.applied,
                    "grip_mode": base_grip_report.grip_mode,
                    "part_id": base_grip_report.part_id,
                    "manual_joints": base_grip_report.manual_joints,
                    "procedural_joints": base_grip_report.procedural_joints,
                    "reachable": base_grip_report.reachable,
                    "unresolved": base_grip_report.unresolved,
                    "manual_constraints": base_grip_report.manual_constraints,
                },
                "cloth_representation": if cloth_parts.is_empty() { json!("none") } else { json!("static skinned bind/posed geometry; live solver omitted") },
                "secondary_extension_joint_count": secondary_extension_joint_count,
                "unsupported_effects": unsupported_effects.clone(),
            },
        },
        "scene": 0,
        "scenes": [{"name": "Character Studio rigged export", "nodes": scene_nodes}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "skins": [{
            "name": rig.spec.rig_id,
            "joints": joint_nodes,
            "skeleton": 0,
            "inverseBindMatrices": a_ibm,
        }],
        "accessors": accessors,
        "bufferViews": bin.views,
        "buffers": [{"byteLength": bin.data.len()}],
    });
    if let Some(ibm) = pivot_ibm {
        let joints = (0..joint_nodes.len()).chain(pivot_node_start..pivot_node_start + pivot_count);
        let skins = gltf["skins"].as_array_mut().context("skin list")?;
        skins.push(json!({
            "name": format!("{} with equipment pivots", rig.spec.rig_id),
            "joints": joints.collect::<Vec<_>>(),
            "skeleton": 0,
            "inverseBindMatrices": ibm,
        }));
    }
    if let Some(meta) = extra_metadata {
        gltf["asset"]["extras"]["generated_equipment_bridge"] = meta.clone();
    }
    if !texture_arena.images.is_empty() {
        gltf["samplers"] = json!([{
            "name": "default_linear_repeat",
            "magFilter": 9729,
            "minFilter": 9987,
            "wrapS": 10497,
            "wrapT": 10497,
        }]);
        gltf["images"] = json!(texture_arena.images);
        gltf["textures"] = json!(texture_arena.textures);
    }
    gltf["asset"]["extras"]["material_export"] = json!({
        "supported_texture_maps": ["diffuse/baseColor", "normal", "ao/occlusion"],
        "texture_mode": "embedded PNG/JPEG bufferViews",
        "part_tint": "sRGB HSV hue_shift/saturation/brightness -> linear baseColorFactor alpha=opacity",
        "body_materials": state.materials,
        "opacity_mode": "BLEND when opacity < 0.999; alpha stored in baseColorFactor[3]",
        "unsupported_material_maps": "optional maps other than diffuse/normal/ao are reported by loader, not silently substituted",
    });
    if !animations_json.is_empty() {
        gltf["animations"] = json!(animations_json);
        gltf["asset"]["extras"]["animation_export"] = json!({
            "format": "glTF 2.0 animation samplers (LINEAR; source timestamps preserved)",
            "variant_policy": "root_motion and in_place exported as separate named animations",
            "quaternion_order": "xyzw",
            "channels": "rotation for source-animated weighted joints; translation for root (root_motion) and Hips bob",
            "root_motion_node": rig.root_joint_index().map(|i| rig.spec.joints[i].name.clone()),
            "rest_base_pose": "joint node TRS is rest pose; animations override weighted joints at runtime",
        });
    }

    let mut json_bytes = serde_json::to_vec(&gltf).context("serialize GLB JSON")?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    while bin.data.len() % 4 != 0 {
        bin.data.push(0);
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.data.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.data.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin.data);

    let report = GlbReport {
        rig_id: rig.spec.rig_id.clone(),
        pose_active: !animated && !rig_state.pose.is_empty(),
        render_vertex_count: r_count,
        triangle_count: total_triangles,
        primitive_count: body_subs.len() + part_reports.len() + extra_reports.len(),
        material_count: materials.len(),
        skin_joint_count: fitted.joints.len(),
        four_influence_max_error_m: four_err,
        file_bytes: out.len(),
        body_triangle_count,
        masked_body_triangles: masked_body_triangles.len(),
        modular_part_count: part_reports.len(),
        modular_parts: part_reports,
        part_four_influence_max_error_m: max_part_four_err,
        generated_equipment_count: extra_reports.len(),
        generated_equipment_triangle_count,
        generated_equipment_meshes: extra_reports,
        attachment_socket_nodes,
        animation_count: animation_reports.len(),
        animations: animation_reports,
        corrective_profiles,
        cloth_parts,
        secondary_extension_joint_count,
        unsupported_effects,
        coordinate_conversion: "canonical LAS (-x, z, y) -> glTF Y-up; right-handed proper rotation",
        uv_conversion: "v_gltf = 1 - v_obj",
    };
    Ok(GlbExport { bytes: out, report })
}

/// Minimal GLB parser for tests and offline verification.
pub struct ParsedGlb {
    pub json: Value,
    pub bin: Vec<u8>,
}

pub fn parse_glb(bytes: &[u8]) -> Result<ParsedGlb> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        bail!("not a GLB file");
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        bail!("unsupported GLB version {version}");
    }
    let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if total != bytes.len() {
        bail!("GLB length header mismatch");
    }
    let mut offset = 12usize;
    let json_len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
    offset += 4;
    let json_type = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    offset += 4;
    if json_type != 0x4E4F534A {
        bail!("first GLB chunk is not JSON");
    }
    let json: Value = serde_json::from_slice(&bytes[offset..offset + json_len])?;
    offset += json_len;
    if offset + 8 > bytes.len() {
        return Ok(ParsedGlb {
            json,
            bin: Vec::new(),
        });
    }
    let bin_len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
    offset += 4;
    let bin_type = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    offset += 4;
    if bin_type != 0x004E4942 || offset + bin_len > bytes.len() {
        bail!("invalid GLB BIN chunk");
    }
    Ok(ParsedGlb {
        json,
        bin: bytes[offset..offset + bin_len].to_vec(),
    })
}

/// Accessor reader for matrix/vector float or index/u16 data used in tests.
pub fn read_accessor_f32(parsed: &ParsedGlb, accessor_idx: usize) -> Result<Vec<f32>> {
    let acc = &parsed.json["accessors"][accessor_idx];
    let bv_idx = acc["bufferView"].as_u64().unwrap() as usize;
    let bv = &parsed.json["bufferViews"][bv_idx];
    let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
        + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    if acc["componentType"] != 5126 {
        bail!("accessor is not float");
    }
    let comps = match acc["type"].as_str().unwrap_or("") {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        other => bail!("unsupported accessor type {other}"),
    };
    let count = acc["count"].as_u64().unwrap() as usize * comps;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let pos = base + i * 4;
        out.push(f32::from_le_bytes(
            parsed.bin[pos..pos + 4].try_into().unwrap(),
        ));
    }
    Ok(out)
}

pub fn make_node_matrix(m: DMat4) -> [f32; 16] {
    mat4_to_cols_f32(m)
}
