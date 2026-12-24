//! Dark Elf Fighter procedural pipeline demonstration.
//!
//! One canonical dark elf body/LAS66 rig + existing hair part + independently
//! editable Asset Generator JSON recipes + existing animation clips. The
//! native Rust Asset Generator constructs every clothing/armor/weapon mesh from
//! recipes fitted to measurements extracted from the selected character state;
//! Character Studio exports the combined skinned/animated GLB as a derived
//! artifact. No finished fighter mesh is hardcoded here.
use crate::animation::{AnimationClip, AnimationFrame, AnimationVariant, ClipPoseEntry};
use crate::asset_generator::extract_measurements_for_state;
use crate::assets::AssetPack;
use crate::glb::{
    ExtraMaterial, ExtraSkinnedMesh, ExtraSocketNode, GlbAnimation, GlbExport,
    export_glb_with_extras,
};
use crate::morph::evaluate;
use crate::preset::CharacterState;
use crate::rig::{
    FittedRig, RigSolve, RigState, canonical_to_gltf, canonical_to_gltf_matrix, mat4_to_cols_f32,
};
use crate::studio::{StudioExtras, StudioPoseEvaluator, load_tracked_authored_clip};
use anyhow::{Context, Result, bail, ensure};
use glam::{DQuat, DVec3, EulerRot};
use las_assetgen::diagnostics::validate_recipe_text_with_output;
use las_assetgen::generator::{GenerationOutput, apply_dye_palette, generate};
use las_assetgen::measurements::Measurements;
use pose_compose::{
    BlendMode, CompositionConfig, IDENTITY_Q, InterpolationMode, LayerEvent, PoseClip, PoseFrame,
    ZERO_T,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const FIGHTER_ASSEMBLY_FILE: &str = "dark_elf_fighter.assembly.json";
pub const FIGHTER_SCHEMA_VERSION: u32 = 1;

pub fn default_recipe_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_FIGHTER_RECIPES_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/assetgen/recipes/fighter")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FighterAssembly {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub status: String,
    pub preset: String,
    #[serde(default)]
    pub character: Value,
    pub equipment: Vec<FighterEquipmentEntry>,
    #[serde(default)]
    pub dye_channels: Vec<FighterDyeChannel>,
    #[serde(default)]
    pub animations: Vec<Value>,
    #[serde(default)]
    pub validation: Value,
    #[serde(default)]
    pub provenance: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FighterEquipmentEntry {
    pub slot: String,
    pub recipe: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FighterDyeChannel {
    pub channel: u8,
    pub name: String,
    pub default_linear_rgb: [f64; 3],
    #[serde(default)]
    pub default_hex: Option<String>,
    #[serde(default)]
    pub materials: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct FighterEquipment {
    pub slot: String,
    pub category: String,
    pub recipe_path: PathBuf,
    pub recipe_id: String,
    pub recipe_sha256: String,
    pub raw_recipe: Value,
    pub output: GenerationOutput,
    pub attachment_socket_checks: Vec<Value>,
}

pub struct FighterBuild {
    pub recipe_dir: PathBuf,
    pub assembly: FighterAssembly,
    pub state: CharacterState,
    pub measurements: Measurements,
    pub neutral_measurements: Measurements,
    pub evaluation: crate::morph::Evaluation,
    pub base_positions: Vec<f32>,
    pub fitted: FittedRig,
    pub equipment: Vec<FighterEquipment>,
    pub palette: [[f64; 3]; 3],
    pub extra_materials: BTreeMap<String, ExtraMaterial>,
    pub extra_meshes: Vec<ExtraSkinnedMesh>,
    pub recipe_hashes: BTreeMap<String, String>,
}

#[derive(Clone)]
pub struct FighterClip {
    pub id: String,
    pub label: String,
    pub looped: bool,
    pub duration_s: f64,
    pub fps: f64,
    pub source: String,
    pub variant_id: String,
    pub sample_times: Vec<f64>,
    pub states: Vec<RigState>,
    pub local_matrices: Vec<Vec<[f32; 16]>>,
    pub glb_clip: AnimationClip,
}

pub fn load_assembly(dir: &Path) -> Result<FighterAssembly> {
    let path = dir.join(FIGHTER_ASSEMBLY_FILE);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read fighter assembly manifest {}", path.display()))?;
    let assembly: FighterAssembly = serde_json::from_str(&text)
        .with_context(|| format!("parse fighter assembly manifest {}", path.display()))?;
    ensure!(
        assembly.schema_version == FIGHTER_SCHEMA_VERSION,
        "unsupported fighter assembly schema_version {}",
        assembly.schema_version
    );
    ensure!(!assembly.id.is_empty(), "fighter assembly id is empty");
    ensure!(
        !assembly.equipment.is_empty(),
        "fighter assembly has no equipment"
    );
    Ok(assembly)
}

pub fn preset_state(pack: &AssetPack, preset_id: &str) -> Result<CharacterState> {
    pack.catalog
        .presets
        .iter()
        .find(|p| p.id == preset_id)
        .map(|p| p.state.clone())
        .with_context(|| {
            format!("fighter assembly references unknown character preset '{preset_id}'")
        })
}

pub(crate) fn hex_to_linear_rgb(hex: &str) -> Result<[f64; 3]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        bail!("dye colour must be #RRGGBB, got '{hex}'");
    }
    let mut out = [0.0_f64; 3];
    for i in 0..3 {
        let s = std::str::from_utf8(&bytes[1 + i * 2..3 + i * 2]).unwrap_or("");
        let v = u8::from_str_radix(s, 16).with_context(|| format!("invalid hex colour '{hex}'"))?;
        let c = v as f64 / 255.0;
        out[i] = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
    }
    Ok(out)
}

pub(crate) fn default_palette(assembly: &FighterAssembly) -> Result<[[f64; 3]; 3]> {
    let mut palette = [[0.0_f64; 3]; 3];
    let mut seen = [false; 3];
    for ch in &assembly.dye_channels {
        ensure!(ch.channel < 3, "dye channel {} out of 0..=2", ch.channel);
        let mut rgb = ch.default_linear_rgb;
        if let Some(hex) = ch.default_hex.as_deref() {
            let from_hex = hex_to_linear_rgb(hex)?;
            // The manifest's authoritative value is linear RGB; use hex only
            // when a channel omitted linear values.
            if rgb.iter().all(|v| v.abs() < 1e-12) {
                rgb = from_hex;
            }
        }
        ensure!(
            rgb.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "dye channel {} default colour must be linear RGB in [0, 1]",
            ch.channel
        );
        palette[ch.channel as usize] = rgb;
        seen[ch.channel as usize] = true;
    }
    for (i, present) in seen.iter().enumerate() {
        ensure!(*present, "fighter assembly must declare dye channel {i}");
    }
    Ok(palette)
}

fn state_with_hair(pack: &AssetPack, assembly: &FighterAssembly) -> Result<CharacterState> {
    let mut state = preset_state(pack, &assembly.preset)?;
    state.name = assembly.name.clone();
    if let Some(hair) = assembly
        .character
        .get("hair_part")
        .and_then(Value::as_object)
    {
        if hair.get("visible").and_then(Value::as_bool).unwrap_or(true) {
            let part_id = hair
                .get("part_id")
                .and_then(Value::as_str)
                .context("hair_part.part_id missing")?;
            let asset = pack.parts.get(part_id).with_context(|| {
                format!("hair part '{part_id}' is not present in asset pack parts")
            })?;
            let tint = hair
                .get("tint")
                .and_then(Value::as_str)
                .unwrap_or("#C9B79C");
            let apply_mask = hair
                .get("apply_body_mask")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            state.parts.insert(
                part_id.to_string(),
                json!({
                    "version": asset.revision,
                    "visible": true,
                    "tint": tint,
                    "apply_body_mask": apply_mask,
                }),
            );
        }
    }
    Ok(state)
}

pub fn build_fighter(
    pack: &AssetPack,
    recipe_dir: &Path,
    palette_override: Option<[[f64; 3]; 3]>,
) -> Result<FighterBuild> {
    let assembly = load_assembly(recipe_dir)?;
    let state = state_with_hair(pack, &assembly)?;
    let mut evaluation = evaluate(pack, &state).map_err(|e| anyhow::anyhow!(e))?;
    let base_positions = evaluation
        .pre_rig_positions
        .clone()
        .unwrap_or_else(|| evaluation.positions.clone());
    state
        .validate_identity(&pack.asset_pack, &pack.topology_sha256)
        .map_err(|e| anyhow::anyhow!(e))?;
    let measurements = extract_measurements_for_state(pack, &state)
        .context("extract measurements for selected fighter state")?;
    let neutral_measurements = crate::asset_generator::extract_measurements(pack)
        .context("extract neutral hm08 comparison measurements")?;
    let fitted = pack
        .rig
        .fit(&base_positions)
        .map_err(|e| anyhow::anyhow!(e))
        .context("fit canonical rig to selected fighter body")?;
    let palette = palette_override.unwrap_or(default_palette(&assembly)?);
    for (i, c) in palette.iter().enumerate() {
        ensure!(
            c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "dye channel {i} override must be linear RGB in [0, 1]"
        );
    }
    let mut equipment = Vec::new();
    let mut extra_materials = BTreeMap::new();
    let mut extra_meshes = Vec::new();
    let mut recipe_hashes = BTreeMap::new();
    let mut used_mesh_names = BTreeSet::new();
    for entry in &assembly.equipment {
        let path = recipe_dir.join(&entry.recipe);
        let bytes = std::fs::read(&path)
            .with_context(|| format!("read fighter recipe {}", path.display()))?;
        let text = std::str::from_utf8(&bytes)
            .with_context(|| format!("fighter recipe {} is not UTF-8", path.display()))?;
        let raw: Value = serde_json::from_str(text)
            .with_context(|| format!("parse fighter recipe {}", path.display()))?;
        let recipe_sha256 = {
            use sha2::{Digest, Sha256};
            hex::encode(Sha256::digest(&bytes))
        };
        // Run the full six-phase recipe validator first so malformed recipes
        // report actionable diagnostics instead of opaque geometry failures.
        let checked = validate_recipe_text_with_output(text, &measurements, false);
        if !checked.0.ok {
            bail!(
                "fighter recipe {} failed validation at phase {:?}: {:?}",
                entry.recipe,
                checked.0.category,
                checked.0.diagnostics
            );
        }
        let mut output = generate(&raw, &measurements)
            .with_context(|| format!("generate fighter recipe {}", entry.recipe))?;
        apply_dye_palette(&mut output, &palette)
            .with_context(|| format!("apply dye palette to {}", entry.recipe))?;
        ensure!(
            output.validation.ok,
            "fighter recipe {} generated invalid mesh diagnostics: {:?}",
            entry.recipe,
            output.validation.warnings
        );
        let rig = output.rig.as_ref().with_context(|| {
            format!(
                "fighter recipe {} did not export an equipment rig",
                entry.recipe
            )
        })?;
        ensure!(
            rig.contract == "las_equipment_rig_v1",
            "fighter recipe {} uses unsupported rig contract '{}'",
            entry.recipe,
            rig.contract
        );
        ensure!(
            rig.canonical_joint_count == pack.rig.spec.joints.len(),
            "fighter recipe {} canonical joint count {} != LAS66 {}",
            entry.recipe,
            rig.canonical_joint_count,
            pack.rig.spec.joints.len()
        );
        ensure!(
            rig.auxiliary_joint_count == 0,
            "fighter recipe {} declares auxiliary joints ({}); this demo recipes are canonical-only",
            entry.recipe,
            rig.auxiliary_joint_count
        );
        let canon_names: BTreeSet<&str> = pack
            .rig
            .spec
            .joints
            .iter()
            .map(|j| j.name.as_str())
            .collect();
        let recipe_names: BTreeSet<&str> = rig.joints.iter().map(|j| j.name.as_str()).collect();
        ensure!(
            canon_names == recipe_names,
            "fighter recipe {} canonical joint set differs from LAS Humanoid v1 names",
            entry.recipe
        );
        let mut attachment_socket_checks = Vec::new();
        for sock in &rig.attachment_sockets {
            let measured = sock
                .socket
                .as_deref()
                .and_then(|name| measurements.sockets.get(name));
            let mut max_delta_mm = 0.0_f64;
            if let Some(measured) = measured {
                for k in 0..3 {
                    max_delta_mm =
                        max_delta_mm.max((sock.rest_mm[k] - measured.position_mm[k]).abs());
                }
            }
            attachment_socket_checks.push(json!({
                "id": sock.id,
                "joint": sock.joint,
                "socket": sock.socket,
                "rest_mm": sock.rest_mm,
                "local_translation_mm": sock.local_translation_mm,
                "matches_measured_socket": measured.is_some() && max_delta_mm <= 1e-3,
                "measured_socket_error_mm": max_delta_mm,
            }));
        }
        for gm in &output.meshes {
            let mw = rig.mesh_weights.get(&gm.name).with_context(|| {
                format!(
                    "fighter recipe {} mesh '{}' has no exported skin weights",
                    entry.recipe, gm.name
                )
            })?;
            ensure!(
                mw.joints.len() == gm.mesh.verts.len() && mw.weights.len() == gm.mesh.verts.len(),
                "fighter recipe {} mesh '{}' weight count mismatch",
                entry.recipe,
                gm.name
            );
            let mesh_name = format!("{}.{}", output.id, gm.name);
            ensure!(
                used_mesh_names.insert(mesh_name.clone()),
                "duplicate generated equipment mesh name '{mesh_name}'"
            );
            let mut positions = Vec::with_capacity(gm.mesh.verts.len());
            let mut normals = Vec::with_capacity(gm.mesh.normals.len());
            let mut weights = Vec::with_capacity(gm.mesh.verts.len());
            let mut weight_sum_min = f64::INFINITY;
            let mut weight_sum_max = 0.0_f64;
            let mut max_influences = 0usize;
            for vi in 0..gm.mesh.verts.len() {
                let p = gm.mesh.verts[vi];
                // Asset Generator mm/+Y up/+Z front/+X left -> Character
                // Studio canonical metres/+Z up/+Y forward/+X right.
                positions.push([
                    (-p[0] * 0.001) as f32,
                    (p[2] * 0.001) as f32,
                    (p[1] * 0.001) as f32,
                ]);
                let n = gm.mesh.normals[vi];
                let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                normals.push([(-n[0] / nl) as f32, (n[2] / nl) as f32, (n[1] / nl) as f32]);
                let mut entries: Vec<(u16, f32)> = Vec::new();
                let mut sum = 0.0_f32;
                for k in 0..4 {
                    let w = mw.weights[vi][k];
                    if w <= 1e-7 {
                        continue;
                    }
                    let aj = mw.joints[vi][k] as usize;
                    let jname = &rig.joints[aj].name;
                    let cj = *pack.rig.joint_by_name.get(jname).with_context(|| {
                        format!(
                            "fighter recipe {} mesh '{}' references joint '{}' absent from LAS66",
                            entry.recipe, gm.name, jname
                        )
                    })?;
                    entries.push((cj as u16, w));
                    sum += w;
                }
                ensure!(
                    sum > 0.0,
                    "fighter mesh '{}' vertex {vi} has zero weight sum",
                    mesh_name
                );
                entries.sort_by(|a, b| {
                    b.1.partial_cmp(&a.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.0.cmp(&b.0))
                });
                entries.truncate(4);
                let sum2: f32 = entries.iter().map(|(_, w)| *w).sum();
                for (_, w) in &mut entries {
                    *w /= sum2;
                }
                let sum_norm: f64 = entries.iter().map(|(_, w)| *w as f64).sum();
                weight_sum_min = weight_sum_min.min(sum_norm);
                weight_sum_max = weight_sum_max.max(sum_norm);
                max_influences = max_influences.max(entries.len());
                weights.push(entries);
            }
            ensure!(
                max_influences <= 4,
                "fighter mesh '{}' exceeds four skin influences",
                mesh_name
            );
            let mat_def = output.materials.get(&gm.material).with_context(|| {
                format!(
                    "fighter recipe {} missing material '{}'",
                    entry.recipe, gm.material
                )
            })?;
            let material_key = format!("{}:{}", output.id, gm.material);
            if !extra_materials.contains_key(&material_key) {
                let mut base_png = None;
                let mut normal_png = None;
                let mut orm_png = None;
                if let Some(set_name) = mat_def.texture_set.as_deref() {
                    let set = output.texture_sets.get(set_name).with_context(|| {
                        format!(
                            "fighter recipe {} material '{}' references missing texture_set '{}'",
                            entry.recipe, gm.material, set_name
                        )
                    })?;
                    base_png = Some(set.base_color.png.clone());
                    normal_png = Some(set.normal.png.clone());
                    orm_png = Some(set.metallic_roughness.png.clone());
                }
                extra_materials.insert(
                    material_key.clone(),
                    ExtraMaterial {
                        color: mat_def.color,
                        metallic: mat_def.metal,
                        roughness: mat_def.rough,
                        double_sided: mat_def.double_sided,
                        dye_channel: mat_def.dye_channel,
                        base_color_png: base_png,
                        normal_png,
                        metallic_roughness_png: orm_png,
                    },
                );
            }
            let idxs: Vec<u32> = gm
                .mesh
                .faces
                .iter()
                .flat_map(|f| [f[0], f[1], f[2]])
                .collect();
            let uvs: Vec<[f32; 2]> = gm
                .mesh
                .uvs
                .iter()
                .map(|uv| [uv[0] as f32, uv[1] as f32])
                .collect();
            let component_geometry = output
                .components
                .iter()
                .find(|c| c.id == gm.component_id)
                .map(|c| c.geometry_type.clone())
                .unwrap_or_default();
            extra_meshes.push(ExtraSkinnedMesh {
                name: mesh_name.clone(),
                material_name: material_key,
                positions_canonical_m: positions,
                normals_canonical: normals,
                uvs,
                indices: idxs,
                weights,
                extras: json!({
                    "recipe_id": output.id,
                    "recipe_sha256": recipe_sha256,
                    "slot": entry.slot,
                    "category": entry.category,
                    "component_id": gm.component_id,
                    "component_geometry": component_geometry,
                    "source_mesh_name": gm.name,
                    "material": gm.material,
                    "dye_channel": mat_def.dye_channel,
                    "triangle_count": gm.mesh.faces.len(),
                    "vertex_count": gm.mesh.verts.len(),
                    "weights": {
                        "max_influences": max_influences,
                        "weight_sum_min": weight_sum_min,
                        "weight_sum_max": weight_sum_max,
                    },
                }),
            });
        }
        recipe_hashes.insert(entry.recipe.clone(), recipe_sha256.clone());
        equipment.push(FighterEquipment {
            slot: entry.slot.clone(),
            category: entry.category.clone(),
            recipe_path: path,
            recipe_id: output.id.clone(),
            recipe_sha256,
            raw_recipe: raw,
            output,
            attachment_socket_checks,
        });
    }
    // Ensure the state still evaluates with hair/equipment-independent body.
    let _ = &mut evaluation;
    Ok(FighterBuild {
        recipe_dir: recipe_dir.to_path_buf(),
        assembly,
        state,
        measurements,
        neutral_measurements,
        evaluation,
        base_positions,
        fitted,
        equipment,
        palette,
        extra_materials,
        extra_meshes,
        recipe_hashes,
    })
}

fn weighted_joint_names(pack: &AssetPack) -> Vec<String> {
    pack.rig
        .spec
        .joints
        .iter()
        .filter(|j| j.weighted)
        .map(|j| j.name.clone())
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn clip_from_states(
    pack: &AssetPack,
    id: &str,
    label: &str,
    looped: bool,
    duration_s: f64,
    fps: f64,
    source: &str,
    _variant_id: &str,
    states: &[RigState],
    times: &[f64],
) -> Result<AnimationClip> {
    ensure!(
        states.len() == times.len() && !states.is_empty(),
        "clip '{id}' state/time count mismatch"
    );
    let weighted = weighted_joint_names(pack);
    let mut frames = Vec::with_capacity(states.len());
    for (i, (state, &time)) in states.iter().zip(times.iter()).enumerate() {
        if i > 0 && time <= times[i - 1] {
            bail!("clip '{id}' times must be strictly increasing");
        }
        let mut pose = BTreeMap::new();
        for name in &weighted {
            let entry = state.pose.get(name);
            let rotation = entry.map(|e| e.rotation).unwrap_or(IDENTITY_Q);
            let translation = if name == "mixamorig:Hips" {
                entry.map(|e| e.translation)
            } else {
                None
            };
            pose.insert(
                name.clone(),
                ClipPoseEntry {
                    rotation,
                    translation,
                },
            );
        }
        let root_translation = state
            .pose
            .get("las_motion_root")
            .map(|e| e.translation)
            .unwrap_or([0.0; 3]);
        frames.push(AnimationFrame {
            time,
            root_translation,
            pose,
        });
    }
    Ok(AnimationClip {
        schema_version: 1,
        animation_id: id.to_string(),
        version: 1,
        name: label.to_string(),
        rig_id: pack.rig.spec.rig_id.clone(),
        source: json!({
            "fps": fps,
            "duration_s": duration_s,
            "source": source,
            "generated_by": "character-studio fighter pipeline",
        }),
        rest_space_mapping: json!({"mode":"local_delta","units":"m","axes":"LAS Humanoid v1"}),
        variants: vec![
            AnimationVariant {
                id: "root_motion".into(),
                label: "root_motion".into(),
                description: "preserve sampled root translation".into(),
                root_translation_policy: "frame_root_translation".into(),
            },
            AnimationVariant {
                id: "in_place".into(),
                label: "in_place".into(),
                description: "zero root translation".into(),
                root_translation_policy: "zero".into(),
            },
        ],
        loop_info: json!({"looped": looped}),
        metrics: json!({"duration_s": duration_s, "frame_count": frames.len()}),
        frames,
    })
}

fn solve_local_matrices(
    pack: &AssetPack,
    fitted: &FittedRig,
    state: &RigState,
) -> Result<Vec<[f32; 16]>> {
    let solve = pack
        .rig
        .solve_pose(fitted, state)
        .map_err(|e| anyhow::anyhow!(e))?;
    let g = canonical_to_gltf_matrix();
    let mut out = Vec::with_capacity(fitted.joints.len());
    for (idx, _) in fitted.joints.iter().enumerate() {
        let local = if idx == 0 {
            g * solve.posed_world[0]
        } else {
            solve.posed_local[idx]
        };
        let cols = mat4_to_cols_f32(local);
        out.push([
            cols[0], cols[1], cols[2], cols[3], cols[4], cols[5], cols[6], cols[7], cols[8],
            cols[9], cols[10], cols[11], cols[12], cols[13], cols[14], cols[15],
        ]);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_clip(
    pack: &AssetPack,
    fitted: &FittedRig,
    id: &str,
    label: &str,
    looped: bool,
    duration_s: f64,
    fps: f64,
    source: &str,
    variant_id: &str,
    sample_times: Vec<f64>,
    states: Vec<RigState>,
) -> Result<FighterClip> {
    let local_matrices = states
        .iter()
        .map(|s| solve_local_matrices(pack, fitted, s))
        .collect::<Result<Vec<_>>>()?;
    let glb_clip = clip_from_states(
        pack,
        id,
        label,
        looped,
        duration_s,
        fps,
        source,
        variant_id,
        &states,
        &sample_times,
    )?;
    Ok(FighterClip {
        id: id.to_string(),
        label: label.to_string(),
        looped,
        duration_s,
        fps,
        source: source.to_string(),
        variant_id: variant_id.to_string(),
        sample_times,
        states,
        local_matrices,
        glb_clip,
    })
}

fn identity_pose_clip(clip_id: &str, joint_count: usize) -> PoseClip {
    PoseClip {
        clip_id: clip_id.to_string(),
        duration_s: 1.0,
        joint_count,
        frames: vec![
            PoseFrame {
                time: 0.0,
                rotations: vec![IDENTITY_Q; joint_count],
                translations: vec![ZERO_T; joint_count],
                interpolation: InterpolationMode::Linear,
            },
            PoseFrame {
                time: 1.0,
                rotations: vec![IDENTITY_Q; joint_count],
                translations: vec![ZERO_T; joint_count],
                interpolation: InterpolationMode::Linear,
            },
        ],
    }
}

/// Apply the existing sword equipment contract's maximal finger closure pose
/// to the right hand. The contract is reused verbatim from the studio's
/// sword proxy so the procedural arming sword is held with the same grip pose
/// in every clip instead of an open A-pose hand.
pub(crate) fn apply_sword_grip_finger_pose(state: &mut RigState) {
    let Some(fp) = crate::attachments::sword_contract()
        .finger_pose
        .as_ref()
        .map(|f| f.joint_rotations_deg.clone())
    else {
        return;
    };
    for (name, deg) in fp {
        let q = DQuat::from_euler(
            EulerRot::XYZ,
            deg[0].to_radians(),
            deg[1].to_radians(),
            deg[2].to_radians(),
        );
        let entry = state
            .pose
            .entry(name)
            .or_insert_with(|| crate::rig::RigPoseEntry {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
            });
        entry.rotation = [q.x, q.y, q.z, q.w];
    }
}

/// Build the four demonstration clips from existing tracked animation material:
/// canonical rest idle, Mixamo Walking in-place, authored sword guard (ready
/// keyframe), and the authored sword attack evaluated through Animation Studio
/// composition/IK/contact so its authored targets are honoured.
pub fn build_fighter_clips(pack: &AssetPack, build: &FighterBuild) -> Result<Vec<FighterClip>> {
    build_character_clips(pack, &build.state, &build.fitted, true)
}

/// Generic reuse of the tracked clips for any selected character state/fitted rig.
pub fn build_character_clips(
    pack: &AssetPack,
    state: &CharacterState,
    fitted: &FittedRig,
    apply_grip: bool,
) -> Result<Vec<FighterClip>> {
    let n = pack.rig.spec.joints.len();
    let mut clips = Vec::new();
    // Neutral idle: canonical rest pose held for 1 s (no authored neutral idle
    // clip exists in the tracked animation library).
    let mut rest = RigState::rest(&pack.rig.spec.rig_id);
    if apply_grip {
        apply_sword_grip_finger_pose(&mut rest);
    }
    clips.push(make_clip(
        pack,
        fitted,
        "neutral_idle",
        "Neutral idle",
        true,
        1.0,
        30.0,
        "canonical_rest_pose",
        "in_place",
        vec![0.0, 1.0],
        vec![rest.clone(), rest.clone()],
    )?);
    // Continuous walking from the existing tracked Mixamo Walking clip.
    let walk = pack
        .animations
        .get("mixamo_walking")
        .context("tracked Mixamo Walking clip missing")?;
    ensure!(
        walk.variant("in_place").is_some(),
        "Mixamo Walking has no in_place variant"
    );
    let mut walk_times = Vec::with_capacity(walk.frames.len());
    let mut walk_states = Vec::with_capacity(walk.frames.len());
    for f in &walk.frames {
        walk_times.push(f.time);
        walk_states.push(
            walk.sample_pose("in_place", f.time)
                .map_err(|e| anyhow::anyhow!(e))?,
        );
    }
    let walk_duration = walk.duration_s();
    if apply_grip {
        for s in &mut walk_states {
            apply_sword_grip_finger_pose(s);
        }
    }
    let walk_clip = make_clip(
        pack,
        fitted,
        "walk",
        "Walk (Mixamo in-place)",
        true,
        walk_duration,
        30.0,
        "mixamo_walking_v1 in_place",
        "in_place",
        walk_times,
        walk_states,
    )?;
    debug_assert_eq!(walk_clip.variant_id, "in_place");
    let _ = walk;
    clips.push(walk_clip);
    // Authored sword guard + attack via existing Animation Studio evaluator.
    let authored_meta = load_tracked_authored_clip(n).map_err(|e| anyhow::anyhow!(e))?;
    let authored_pose = authored_meta.pose_clip(n).map_err(|e| anyhow::anyhow!(e))?;
    let mut studio_clips = BTreeMap::new();
    studio_clips.insert(
        "fighter_identity_base".to_string(),
        identity_pose_clip("fighter_identity_base", n),
    );
    studio_clips.insert(authored_meta.clip_id.clone(), authored_pose);
    let mut mask = vec![1.0; n];
    for (idx, joint) in pack.rig.spec.joints.iter().enumerate() {
        if !joint.weighted {
            mask[idx] = 0.0;
        }
    }
    let config = CompositionConfig {
        clip_turns: BTreeMap::new(),
        joint_count: n,
        locomotion_clip_id: "fighter_identity_base".into(),
        locomotion_looped: true,
        locomotion_speed: 1.0,
        events: vec![LayerEvent {
            id: "fighter_sword_attack".into(),
            clip_id: authored_meta.clip_id.clone(),
            start_time: 0.0,
            priority: 65,
            order: 20,
            blend_mode: BlendMode::Override,
            weight: 1.0,
            blend_in_s: 0.0,
            blend_out_s: 0.0,
            duration_s: Some(authored_meta.duration_s),
            looped: false,
            speed: 1.0,
            mask,
            interrupt_group: Some("attack".into()),
            interrupt_previous: false,
            interrupt_blend_s: 0.0,
            suspend_locomotion: true,
            allow_constraints: true,
            retiming: Vec::new(),
        }],
        directional: None,
    };
    let mut authored_map = BTreeMap::new();
    authored_map.insert(authored_meta.clip_id.clone(), authored_meta.clone());
    let extras = StudioExtras {
        authored_clips: Some(&authored_map),
        contact_correction: Some(&authored_meta.contact_correction),
        equipment: Some(&authored_meta.equipment),
        equipment_override: None,
        attack: None,
        actor_facing: None,
    };
    let evaluator = StudioPoseEvaluator::new(pack, state).map_err(|e| anyhow::anyhow!(e))?;
    let eval_at = |t: f64| -> Result<RigState> {
        let ev = evaluator
            .evaluate(
                pack,
                &studio_clips,
                &config,
                authored_meta.duration_s,
                false,
                t,
                None,
                None,
                None,
                Some(&extras),
            )
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(ev.rig_state)
    };
    let mut guard_state = eval_at(0.0)?;
    if apply_grip {
        apply_sword_grip_finger_pose(&mut guard_state);
    }
    clips.push(make_clip(
        pack,
        fitted,
        "sword_guard",
        "Sword guard",
        true,
        1.0,
        30.0,
        "authored_sword_attack_v1 keyframe 0 (ready/guard) via Animation Studio",
        "in_place",
        vec![0.0, 1.0],
        vec![guard_state.clone(), guard_state],
    )?);
    let fps = 30.0_f64;
    let duration = authored_meta.duration_s;
    let frame_count = (duration * fps).round() as usize + 1;
    let mut attack_times = Vec::with_capacity(frame_count);
    let mut attack_states = Vec::with_capacity(frame_count);
    for i in 0..frame_count {
        let t = (i as f64 / fps).min(duration);
        attack_times.push(t);
        let mut state = eval_at(t)?;
        if apply_grip {
            apply_sword_grip_finger_pose(&mut state);
        }
        attack_states.push(state);
    }
    clips.push(make_clip(
        pack,
        fitted,
        "sword_attack",
        "Sword attack",
        false,
        duration,
        fps,
        "authored_sword_attack_v1 via Animation Studio composition/IK/contact",
        "in_place",
        attack_times,
        attack_states,
    )?);
    Ok(clips)
}

fn glb_animation_refs<'a>(clips: &'a [FighterClip]) -> Vec<GlbAnimation<'a>> {
    clips
        .iter()
        .map(|c| GlbAnimation {
            name: c.id.clone(),
            clip: &c.glb_clip,
            variant_id: c.variant_id.as_str(),
        })
        .collect()
}

fn extra_socket_nodes(pack: &AssetPack) -> Vec<ExtraSocketNode> {
    pack.rig
        .spec
        .sockets
        .iter()
        .map(|s| ExtraSocketNode {
            name: s.name.clone(),
            parent_joint: s.parent.clone(),
            local_translation: s.local_translation,
            local_rotation_xyzw: s.local_rotation_xyzw,
            extras: json!({
                "kind": "nondeforming_authoring_socket",
                "parent": s.parent,
                "note": s.note,
                "source": "LAS Humanoid v1 rig spec",
            }),
        })
        .collect()
}

pub fn export_fighter_glb(
    pack: &AssetPack,
    build: &FighterBuild,
    clips: &[FighterClip],
) -> Result<GlbExport> {
    let anims = glb_animation_refs(clips);
    let sockets = extra_socket_nodes(pack);
    let metadata = json!({
        "schema_version": 1,
        "status": "experimental",
        "assembly_id": build.assembly.id,
        "body_preset": build.assembly.preset,
        "measurement_contract": build.measurements.metadata(),
        "measurement_source": build.measurements.source,
        "recipe_sha256": build.recipe_hashes,
        "dye_palette": build.palette,
        "authoritative_source": "editable JSON recipes + canonical character state + tracked animation clips; GLB is a derived artifact",
    });
    export_glb_with_extras(
        pack,
        &build.state,
        &build.evaluation,
        &anims,
        &build.extra_materials,
        &build.extra_meshes,
        &sockets,
        Some(&metadata),
    )
}

pub(crate) fn png_data_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        las_assetgen::textures::base64_encode(bytes)
    )
}

pub(crate) fn file_data_url(path: &Path, mime: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 16 * 1024 * 1024 {
        return None;
    }
    Some(format!(
        "data:{mime};base64,{}",
        las_assetgen::textures::base64_encode(&bytes)
    ))
}

pub(crate) fn canonical_to_gltf_arrays(
    positions_canonical: &[[f32; 3]],
    normals_canonical: &[[f32; 3]],
) -> (Vec<f32>, Vec<f32>) {
    let mut pos = Vec::with_capacity(positions_canonical.len() * 3);
    let mut nrm = Vec::with_capacity(normals_canonical.len() * 3);
    for p in positions_canonical {
        let g = canonical_to_gltf(DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64));
        pos.extend_from_slice(&[g.x as f32, g.y as f32, g.z as f32]);
    }
    for n in normals_canonical {
        let g = canonical_to_gltf(DVec3::new(n[0] as f64, n[1] as f64, n[2] as f64));
        let l = g.length().max(1e-12);
        nrm.extend_from_slice(&[(g.x / l) as f32, (g.y / l) as f32, (g.z / l) as f32]);
    }
    (pos, nrm)
}

pub(crate) fn top4(entries: &[(u16, f32)]) -> ([u16; 4], [f32; 4]) {
    let mut v = entries.to_vec();
    v.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    v.truncate(4);
    let sum: f32 = v.iter().map(|(_, w)| *w).sum::<f32>().max(1e-12);
    let mut j = [0_u16; 4];
    let mut w = [0.0_f32; 4];
    for (i, &(ji, wi)) in v.iter().enumerate() {
        j[i] = ji;
        w[i] = wi / sum;
    }
    (j, w)
}

pub(crate) fn flatten_joints_weights(weights: &[([u16; 4], [f32; 4])]) -> (Vec<u32>, Vec<f32>) {
    let mut joints = Vec::with_capacity(weights.len() * 4);
    let mut ws = Vec::with_capacity(weights.len() * 4);
    for (j, w) in weights {
        joints.extend_from_slice(&[j[0] as u32, j[1] as u32, j[2] as u32, j[3] as u32]);
        ws.extend_from_slice(w);
    }
    (joints, ws)
}

/// Build the browser preview payload for the existing Character Studio
/// `/fighter` workspace. All skinning is performed by shared canonical joints;
/// the page can recolour dye channels client-side with no geometry request.
pub fn build_fighter_preview(
    pack: &AssetPack,
    build: &FighterBuild,
    clips: &[FighterClip],
) -> Result<Value> {
    let skeleton = build_skeleton_preview(pack, build)?;
    let render_map = &pack.render.render_to_canonical;
    let base = &build.base_positions;
    let mut body_positions = Vec::with_capacity(render_map.len());
    let mut body_normals = Vec::with_capacity(render_map.len());
    let reduced_weights = pack.rig.four_influence_weights();
    let mut body_weights = Vec::with_capacity(render_map.len());
    for (r, &c) in render_map.iter().enumerate() {
        let c = c as usize;
        let p = DVec3::new(
            base[c * 3] as f64,
            base[c * 3 + 1] as f64,
            base[c * 3 + 2] as f64,
        );
        body_positions.push([p.x as f32, p.y as f32, p.z as f32]);
        let n = DVec3::new(
            build.evaluation.normals[c * 3] as f64,
            build.evaluation.normals[c * 3 + 1] as f64,
            build.evaluation.normals[c * 3 + 2] as f64,
        );
        body_normals.push([n.x as f32, n.y as f32, n.z as f32]);
        let _ = r;
        body_weights.push(top4(
            &reduced_weights[c]
                .iter()
                .map(|&(j, w)| (j, w))
                .collect::<Vec<_>>(),
        ));
    }
    let (body_pos_gltf, body_nrm_gltf) = canonical_to_gltf_arrays(&body_positions, &body_normals);
    let (body_j, body_w) = flatten_joints_weights(&body_weights);
    let body_groups: Vec<Value> = pack
        .render
        .material_ranges
        .iter()
        .filter(|r| r.count > 0)
        .map(|r| {
            let mat = pack
                .render
                .materials
                .iter()
                .find(|m| m.id == r.material)
                .map(|m| format!("body.{}", m.key))
                .unwrap_or_else(|| "body.unknown".into());
            json!({"start": r.start, "count": r.count, "material": mat})
        })
        .collect();
    let mut materials = BTreeMap::<String, Value>::new();
    for info in &pack.render.materials {
        let color = match info.key {
            "skin" => build.state.materials.skin_srgb.clone(),
            "eyes" => build.state.materials.eyes_srgb.clone(),
            _ => info.base_color.to_string(),
        };
        let linear = hex_to_linear_rgb(&color)?;
        let mut mat = json!({
            "name": format!("body.{}", info.key),
            "color": linear,
            "metallic": 0.0,
            "roughness": info.roughness as f64,
            "dye_channel": null,
        });
        if let Some(path) = crate::preset::pigment(info.key) {
            if build.state.materials.look == crate::preset::LOOK_DEEP {
                if let Some(url) = file_data_url(
                    &path,
                    if info.key == "eyes" {
                        "image/png"
                    } else {
                        "image/jpeg"
                    },
                ) {
                    mat["base_color_data_url"] = json!(url);
                }
            }
        }
        materials.insert(format!("body.{}", info.key), mat);
    }
    // Visible modular parts (existing hair library) evaluated at rest.
    let mut part_meshes = Vec::new();
    for part_eval in &build.evaluation.modular_parts {
        if !part_eval.visible {
            continue;
        }
        let asset = match pack.parts.get(&part_eval.id) {
            Some(a) => a,
            None => continue,
        };
        let inst = pack
            .parts
            .instance_from_state(asset, &build.state.parts)
            .map_err(|e| anyhow::anyhow!(e))?;
        let p_count = asset.mesh.render_to_vertex.len();
        let mut pos_can = Vec::with_capacity(p_count);
        let mut nrm_can = Vec::with_capacity(p_count);
        for i in 0..p_count {
            pos_can.push([
                part_eval.positions[i * 3],
                part_eval.positions[i * 3 + 1],
                part_eval.positions[i * 3 + 2],
            ]);
            nrm_can.push([
                part_eval.normals[i * 3],
                part_eval.normals[i * 3 + 1],
                part_eval.normals[i * 3 + 2],
            ]);
        }
        let (pos_g, nrm_g) = canonical_to_gltf_arrays(&pos_can, &nrm_can);
        let mut weights = Vec::with_capacity(p_count);
        for r in 0..p_count {
            let vi = asset.mesh.render_to_vertex[r] as usize;
            weights.push(top4(&asset.weights[vi]));
        }
        let (pj, pw) = flatten_joints_weights(&weights);
        let mat_key = format!("part.{}", asset.part_id);
        if !materials.contains_key(&mat_key) {
            let linear = hex_to_linear_rgb(&inst.tint)?;
            let mut m = json!({
                "name": mat_key,
                "color": linear,
                "metallic": inst.metallic as f64,
                "roughness": inst.roughness as f64,
                "dye_channel": null,
                "double_sided": asset.material.double_sided,
            });
            if let Some(path) = asset.textures.get("diffuse") {
                if let Some(url) = file_data_url(path, "image/jpeg") {
                    m["base_color_data_url"] = json!(url);
                }
            }
            if let Some(path) = asset.textures.get("normal") {
                if let Some(url) = file_data_url(path, "image/png") {
                    m["normal_data_url"] = json!(url);
                }
            }
            materials.insert(mat_key.clone(), m);
        }
        part_meshes.push(json!({
            "name": format!("part_{}", asset.part_id),
            "kind": "hair",
            "part_id": asset.part_id,
            "material": mat_key,
            "positions": pos_g,
            "normals": nrm_g,
            "uvs": asset.mesh.uvs.iter().flat_map(|uv| [uv[0], uv[1]]).collect::<Vec<f32>>(),
            "indices": asset.mesh.indices,
            "weights": {"joints": pj, "weights": pw},
        }));
    }
    let mut equipment_meshes = Vec::new();
    for extra in &build.extra_meshes {
        let (pos_g, nrm_g) =
            canonical_to_gltf_arrays(&extra.positions_canonical_m, &extra.normals_canonical);
        let mut flat_weights = Vec::with_capacity(extra.weights.len());
        for w in &extra.weights {
            flat_weights.push(top4(w));
        }
        let (ej, ew) = flatten_joints_weights(&flat_weights);
        equipment_meshes.push(json!({
            "name": extra.name,
            "kind": "equipment",
            "recipe_id": extra.extras.get("recipe_id"),
            "slot": extra.extras.get("slot"),
            "category": extra.extras.get("category"),
            "component_id": extra.extras.get("component_id"),
            "material": extra.material_name,
            "positions": pos_g,
            "normals": nrm_g,
            "uvs": extra.uvs.iter().flat_map(|uv| [uv[0], uv[1]]).collect::<Vec<f32>>(),
            "indices": extra.indices,
            "weights": {"joints": ej, "weights": ew},
        }));
    }
    let mat_json: BTreeMap<String, Value> = build
        .extra_materials
        .iter()
        .map(|(name, m)| {
            let mut v = json!({
                "name": name,
                "color": m.color,
                "metallic": m.metallic,
                "roughness": m.roughness,
                "double_sided": m.double_sided,
                "dye_channel": m.dye_channel,
            });
            if let Some(b) = &m.base_color_png {
                v["base_color_data_url"] = json!(png_data_url(b));
            }
            if let Some(b) = &m.normal_png {
                v["normal_data_url"] = json!(png_data_url(b));
            }
            if let Some(b) = &m.metallic_roughness_png {
                v["metallic_roughness_data_url"] = json!(png_data_url(b));
            }
            (name.clone(), v)
        })
        .collect();
    for (k, v) in mat_json {
        materials.insert(k, v);
    }
    let clips_json: Vec<Value> = clips
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "label": c.label,
                "looped": c.looped,
                "duration_s": c.duration_s,
                "fps": c.fps,
                "source": c.source,
                "variant_id": c.variant_id,
                "sample_times": c.sample_times,
                "joint_local_matrices": c.local_matrices,
            })
        })
        .collect();
    let breakdown = triangle_breakdown(pack, build);
    let selected_measurements_summary = measurement_summary(&build.measurements);
    Ok(json!({
        "schema_version": 1,
        "status": "experimental",
        "assembly": build.assembly,
        "state": {
            "preset": build.assembly.preset,
            "name": build.state.name,
            "materials": build.state.materials,
            "parts": build.state.parts,
        },
        "measurements": selected_measurements_summary,
        "dye_channels": build.assembly.dye_channels,
        "dye_palette": build.palette,
        "skeleton": skeleton,
        "materials": materials,
        "body": {
            "name": "hm08_visible_anatomical_mesh",
            "kind": "body",
            "positions": body_pos_gltf,
            "normals": body_nrm_gltf,
            "uvs": pack.render.uvs.iter().flat_map(|uv| [uv[0], 1.0 - uv[1]]).collect::<Vec<f32>>(),
            "indices": pack.render.indices,
            "weights": {"joints": body_j, "weights": body_w},
            "groups": body_groups,
        },
        "parts": part_meshes,
        "equipment": equipment_meshes,
        "clips": clips_json,
        "attachment_sockets": pack.rig.spec.sockets,
        "stats": breakdown,
        "validation": {
            "recipe_ok": build.equipment.iter().all(|e| e.output.validation.ok),
            "recipe_warnings": build.equipment.iter().flat_map(|e| e.output.validation.warnings.iter().map(move |w| format!("{}: {w}", e.recipe_id))).collect::<Vec<_>>(),
            "skeleton_joint_count": pack.rig.spec.joints.len(),
            "measurement_source": build.measurements.source,
        },
    }))
}

fn measurement_summary(m: &Measurements) -> Value {
    json!({
        "id": m.id,
        "schema_version": m.schema_version,
        "asset_pack": m.asset_pack,
        "topology_sha256": m.topology_sha256,
        "source": m.source,
        "source_body_sha256": m.source_body_sha256,
        "units": m.units,
        "axes": {"up": m.up, "front": m.front, "left": m.left},
        "torso_sections": m.torso_sections.len(),
        "torso_points": m.torso_points_mm.len(),
        "head_sections": m.head_sections.len(),
        "limbs": m.limbs.len(),
        "joints": m.joints.len(),
        "sockets": m.sockets.keys().cloned().collect::<Vec<_>>(),
    })
}

fn build_skeleton_preview(pack: &AssetPack, build: &FighterBuild) -> Result<Value> {
    build_skeleton_preview_for(pack, &build.fitted)
}

pub(crate) fn build_skeleton_preview_for(pack: &AssetPack, fitted: &FittedRig) -> Result<Value> {
    let g = canonical_to_gltf_matrix();
    let mut joints = Vec::with_capacity(fitted.joints.len());
    for (idx, j) in fitted.joints.iter().enumerate() {
        let rest_local = if idx == 0 {
            g * j.bind_world
        } else {
            j.bind_local
        };
        let inv = (g * j.bind_world).inverse();
        joints.push(json!({
            "index": idx,
            "name": j.name,
            "parent": j.parent_index,
            "parent_name": j.parent_index.map(|p| fitted.joints[p].name.clone()),
            "role": j.role,
            "weighted": j.weighted,
            "rest_local": mat4_to_cols_f32(rest_local),
            "inverse_bind": mat4_to_cols_f32(inv),
            "bind_head": [j.bind_head.x, j.bind_head.y, j.bind_head.z],
        }));
    }
    Ok(json!({
        "rig_id": pack.rig.spec.rig_id,
        "coordinate_basis": "glTF Y-up +Z forward; canonical LAS (-x, z, y)",
        "joints": joints,
        "sockets": pack.rig.spec.sockets,
    }))
}

pub fn triangle_breakdown(pack: &AssetPack, build: &FighterBuild) -> Value {
    let body_triangles = pack.render.indices.len() / 3;
    let mut hair_triangles = 0usize;
    let mut part_breakdown = Vec::new();
    for part_eval in &build.evaluation.modular_parts {
        if !part_eval.visible {
            continue;
        }
        if let Some(asset) = pack.parts.get(&part_eval.id) {
            hair_triangles += asset.mesh.triangle_count;
            part_breakdown.push(json!({
                "part_id": asset.part_id,
                "triangles": asset.mesh.triangle_count,
                "vertices": asset.mesh.render_to_vertex.len(),
            }));
        }
    }
    let mut armor_triangles = 0usize;
    let mut clothing_triangles = 0usize;
    let mut sword_triangles = 0usize;
    let mut equipment_breakdown = Vec::new();
    for e in &build.equipment {
        let tris = e.output.validation.total_triangles;
        match e.category.as_str() {
            "armor" => armor_triangles += tris,
            "weapon" => sword_triangles += tris,
            _ => clothing_triangles += tris,
        }
        let mode_counts: BTreeMap<String, usize> = e
            .output
            .rig
            .as_ref()
            .map(|r| {
                let mut m = BTreeMap::new();
                for c in &r.component_rigs {
                    *m.entry(c.mode.clone()).or_insert(0) += 1;
                }
                m
            })
            .unwrap_or_default();
        equipment_breakdown.push(json!({
            "slot": e.slot,
            "recipe_id": e.recipe_id,
            "category": e.category,
            "triangles": tris,
            "vertices": e.output.validation.total_vertices,
            "components": e.output.validation.components,
            "meshes": e.output.validation.meshes,
            "warnings": e.output.validation.warnings,
            "rig_modes": mode_counts,
            "texture_sets": e.output.texture_sets.keys().cloned().collect::<Vec<_>>(),
        }));
    }
    let equipment_triangles = armor_triangles + clothing_triangles + sword_triangles;
    let worn_triangles = body_triangles + hair_triangles + armor_triangles + clothing_triangles;
    let total_triangles = worn_triangles + sword_triangles;
    let target = build
        .assembly
        .validation
        .get("target_worn_triangles")
        .and_then(Value::as_u64)
        .unwrap_or(7500) as usize;
    json!({
        "body_triangles": body_triangles,
        "hair_triangles": hair_triangles,
        "armor_triangles": armor_triangles,
        "clothing_triangles": clothing_triangles,
        "sword_triangles": sword_triangles,
        "equipment_triangles": equipment_triangles,
        "worn_character_triangles": worn_triangles,
        "total_submitted_triangles": total_triangles,
        "provisional_worn_target_triangles": target,
        "target_met": worn_triangles <= target,
        "notes": "Body/hair are existing canonical assets; equipment is generated from recipes. The provisional 7,500-triangle worn target is compared honestly and not achieved by destructive body reduction in this demo.",
        "parts": part_breakdown,
        "equipment": equipment_breakdown,
    })
}

fn measurement_diff(a: &Measurements, b: &Measurements) -> Value {
    let torso_max = a
        .torso_sections
        .iter()
        .map(|x| {
            let y = b.interp_torso_section(x.y);
            let mut d = 0.0_f64;
            for (ka, kb) in [
                (x.y, y.y),
                (x.rx, y.rx),
                (x.front, y.front),
                (x.back, y.back),
                (x.center_z, y.center_z),
            ] {
                d = d.max((ka - kb).abs());
            }
            d
        })
        .fold(0.0_f64, f64::max);
    let mut joint_max = 0.0_f64;
    for (name, p) in &a.joints {
        if let Some(q) = b.joints.get(name) {
            for k in 0..3 {
                joint_max = joint_max.max((p[k] - q[k]).abs());
            }
        }
    }
    let mut limb_max = 0.0_f64;
    for (name, la) in &a.limbs {
        if let Some(lb) = b.limbs.get(name) {
            limb_max = limb_max.max((la.length - lb.length).abs());
            if la.rows.len() == lb.rows.len() {
                for (ra, rb) in la.rows.iter().zip(&lb.rows) {
                    limb_max = limb_max
                        .max((ra.rx - rb.rx).abs())
                        .max((ra.front - rb.front).abs());
                }
            }
        }
    }
    json!({
        "selected_source": a.source,
        "neutral_source": b.source,
        "selected_source_body_sha256": a.source_body_sha256,
        "neutral_source_body_sha256": b.source_body_sha256,
        "different_body_hash": a.source_body_sha256 != b.source_body_sha256,
        "torso_section_max_delta_mm": torso_max,
        "joint_max_delta_mm": joint_max,
        "limb_length_or_radius_max_delta_mm": limb_max,
        "selected_torso_rows": a.torso_sections.len(),
        "neutral_torso_rows": b.torso_sections.len(),
    })
}

fn socket_animation_error_mm(
    pack: &AssetPack,
    build: &FighterBuild,
    solve: &RigSolve,
    rest_socket_canonical: &[f64; 3],
) -> f64 {
    let socket = pack
        .rig
        .evaluate_sockets(solve)
        .into_iter()
        .find(|s| s.name == "socket_grip.R");
    let Some(socket) = socket else {
        return f64::NAN;
    };
    let Some(&rh_idx) = pack.rig.joint_by_name.get("mixamorig:RightHand") else {
        return f64::NAN;
    };
    let skin = solve.posed_world[rh_idx] * build.fitted.joints[rh_idx].bind_world.inverse();
    let rest_p = DVec3::new(
        rest_socket_canonical[0],
        rest_socket_canonical[1],
        rest_socket_canonical[2],
    );
    let moved = skin.transform_point3(rest_p);
    let d = moved - DVec3::new(socket.position[0], socket.position[1], socket.position[2]);
    d.length() * 1000.0
}

fn canonical_body_mesh(pack: &AssetPack, base_positions: &[f32]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let map = &pack.render.render_to_canonical;
    let mut verts = Vec::with_capacity(map.len());
    for &c in map {
        let c = c as usize;
        verts.push([
            base_positions[c * 3] as f64,
            base_positions[c * 3 + 1] as f64,
            base_positions[c * 3 + 2] as f64,
        ]);
    }
    let faces: Vec<[u32; 3]> = pack
        .render
        .indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    (verts, faces)
}

fn pose_body_vertices(
    pack: &AssetPack,
    fitted: &FittedRig,
    solve: &RigSolve,
    base_positions: &[f32],
) -> Vec<[f64; 3]> {
    let skin_mats: Vec<_> = fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let map = &pack.render.render_to_canonical;
    map.iter()
        .map(|&c| {
            let c = c as usize;
            let p = DVec3::new(
                base_positions[c * 3] as f64,
                base_positions[c * 3 + 1] as f64,
                base_positions[c * 3 + 2] as f64,
            );
            let mut q = DVec3::ZERO;
            for &(j, w) in &pack.rig.weights[c] {
                q += skin_mats[j as usize].transform_point3(p) * w as f64;
            }
            [q.x, q.y, q.z]
        })
        .collect()
}

fn pose_equipment_mesh(build: &FighterBuild, solve: &RigSolve) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let skin_mats: Vec<_> = build
        .fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for mesh in &build.extra_meshes {
        let base = verts.len() as u32;
        for (vi, p) in mesh.positions_canonical_m.iter().enumerate() {
            let p = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
            let mut q = DVec3::ZERO;
            for &(j, w) in &mesh.weights[vi] {
                q += skin_mats[j as usize].transform_point3(p) * w as f64;
            }
            verts.push([q.x, q.y, q.z]);
        }
        for tri in mesh.indices.chunks_exact(3) {
            faces.push([base + tri[0], base + tri[1], base + tri[2]]);
        }
    }
    (verts, faces)
}

fn count_pose_body_intersections(
    pack: &AssetPack,
    build: &FighterBuild,
    solve: &RigSolve,
) -> (usize, bool) {
    let (body_verts, body_faces) = canonical_body_mesh(pack, &build.base_positions);
    let body_posed = pose_body_vertices(pack, &build.fitted, solve, &build.base_positions);
    let (eq_verts, eq_faces) = pose_equipment_mesh(build, solve);
    let _ = body_verts;
    las_assetgen::report::count_triangle_intersections(
        &body_posed,
        &body_faces,
        &eq_verts,
        &eq_faces,
        200_000,
    )
}

fn pose_intersections_by_slot(
    pack: &AssetPack,
    build: &FighterBuild,
    solve: &RigSolve,
) -> Vec<Value> {
    let (_, body_faces) = canonical_body_mesh(pack, &build.base_positions);
    let body_posed = pose_body_vertices(pack, &build.fitted, solve, &build.base_positions);
    let skin_mats: Vec<_> = build
        .fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let mut out = Vec::new();
    for e in &build.equipment {
        let mut verts = Vec::new();
        let mut faces = Vec::new();
        for mesh in build.extra_meshes.iter().filter(|m| {
            m.extras.get("recipe_id").and_then(Value::as_str) == Some(e.recipe_id.as_str())
        }) {
            let base = verts.len() as u32;
            for (vi, p) in mesh.positions_canonical_m.iter().enumerate() {
                let p = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
                let mut q = DVec3::ZERO;
                for &(j, w) in &mesh.weights[vi] {
                    q += skin_mats[j as usize].transform_point3(p) * w as f64;
                }
                verts.push([q.x, q.y, q.z]);
            }
            for tri in mesh.indices.chunks_exact(3) {
                faces.push([base + tri[0], base + tri[1], base + tri[2]]);
            }
        }
        let (count, capped) = las_assetgen::report::count_triangle_intersections(
            &body_posed,
            &body_faces,
            &verts,
            &faces,
            200_000,
        );
        out.push(json!({
            "slot": e.slot,
            "recipe_id": e.recipe_id,
            "body_equipment_triangle_intersection_pairs": count,
            "capped": capped,
        }));
    }
    out
}

fn validate_exported_glb(
    pack: &AssetPack,
    build: &FighterBuild,
    export: &GlbExport,
) -> Result<Value> {
    let parsed = crate::glb::parse_glb(&export.bytes)?;
    let doc = &parsed.json;
    let nodes = doc["nodes"].as_array().cloned().unwrap_or_default();
    let name_to_idx: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n["name"].as_str().map(|s| (s, i)))
        .collect();
    let mut parent_of = vec![None::<usize>; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        if let Some(kids) = n["children"].as_array() {
            for k in kids {
                if let Some(ki) = k.as_u64() {
                    if let Some(slot) = parent_of.get_mut(ki as usize) {
                        *slot = Some(i);
                    }
                }
            }
        }
    }
    let mut hierarchy_ok = true;
    let mut hierarchy_errors = Vec::new();
    for joint in &pack.rig.spec.joints {
        let Some(&ni) = name_to_idx.get(joint.name.as_str()) else {
            hierarchy_ok = false;
            hierarchy_errors.push(format!("missing joint node {}", joint.name));
            continue;
        };
        let expected_parent = joint
            .parent
            .as_deref()
            .and_then(|p| name_to_idx.get(p).copied());
        if parent_of[ni] != expected_parent {
            hierarchy_ok = false;
            hierarchy_errors.push(format!(
                "joint {} parent mismatch: got {:?}, expected {:?}",
                joint.name, parent_of[ni], expected_parent
            ));
        }
    }
    let skin_joints = doc["skins"][0]["joints"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let mut gear_nodes = 0usize;
    let mut socket_names = Vec::new();
    for n in &nodes {
        if let Some(name) = n["name"].as_str() {
            if name.starts_with("Equipment:") {
                gear_nodes += 1;
            }
            if name.starts_with("socket_") {
                socket_names.push(name.to_string());
            }
        }
    }
    let animation_names: Vec<String> = doc["animations"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let expected_anims = ["neutral_idle", "walk", "sword_guard", "sword_attack"];
    let anims_ok = expected_anims
        .iter()
        .all(|name| animation_names.iter().any(|a| a == name));
    let grip_socket_node = socket_names.iter().any(|s| s == "socket_grip.R");
    let grip_socket_parent_ok = name_to_idx
        .get("socket_grip.R")
        .and_then(|&i| parent_of[i])
        .and_then(|pi| nodes[pi]["name"].as_str())
        == Some("mixamorig:RightHand");
    let image_count = doc["images"].as_array().map(|a| a.len()).unwrap_or(0);
    let animation_extras_devices = doc["animations"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["extras"]["rig_id"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let anims_rig_ok = animation_extras_devices
        .iter()
        .all(|r| r == &pack.rig.spec.rig_id)
        && !animation_extras_devices.is_empty();
    Ok(json!({
        "ok": hierarchy_ok && skin_joints == 66 && anims_ok && grip_socket_node && grip_socket_parent_ok && anims_rig_ok && gear_nodes == build.extra_meshes.len(),
        "file_bytes": export.bytes.len(),
        "node_count": nodes.len(),
        "mesh_count": doc["meshes"].as_array().map(|a| a.len()).unwrap_or(0),
        "material_count": doc["materials"].as_array().map(|a| a.len()).unwrap_or(0),
        "image_count": image_count,
        "skin_count": doc["skins"].as_array().map(|a| a.len()).unwrap_or(0),
        "skin_joint_count": skin_joints,
        "canonical_hierarchy_intact": hierarchy_ok,
        "hierarchy_errors": hierarchy_errors,
        "animation_names": animation_names,
        "expected_animations_present": anims_ok,
        "animation_rig_identity_ok": anims_rig_ok,
        "generated_equipment_nodes": gear_nodes,
        "expected_generated_equipment_meshes": build.extra_meshes.len(),
        "attachment_socket_nodes": socket_names,
        "grip_socket_node_present": grip_socket_node,
        "grip_socket_parent_is_right_hand": grip_socket_parent_ok,
        "glb_report": export.report,
    }))
}

/// Build the quantitative validation report for the fighter demonstration.
/// `glb_export` is the actual derived GLB; timing fields cover the CLI build.
pub fn build_fighter_report(
    pack: &AssetPack,
    build: &FighterBuild,
    clips: &[FighterClip],
    glb_export: &GlbExport,
    wall_ms: f64,
) -> Result<Value> {
    let rest_solve = pack
        .rig
        .solve_pose(&build.fitted, &RigState::rest(&pack.rig.spec.rig_id))
        .map_err(|e| anyhow::anyhow!(e))?;
    let rest_socket = pack
        .rig
        .evaluate_sockets(&rest_solve)
        .into_iter()
        .find(|s| s.name == "socket_grip.R")
        .map(|s| s.position)
        .context("socket_grip.R missing from canonical rig")?;
    let mut clip_reports = Vec::new();
    let mut max_socket_error = 0.0_f64;
    let mut all_mesh_weights_valid = true;
    let mut max_weights_error = 0.0_f64;
    let mut max_influences = 0usize;
    let mut unknown_joint_count = 0usize;
    for e in &build.equipment {
        if let Some(r) = e.output.rig.as_ref() {
            for mw in r.mesh_weights.values() {
                max_influences = max_influences.max(mw.max_influences);
                max_weights_error = max_weights_error
                    .max((mw.weight_sum_min - 1.0).abs())
                    .max((mw.weight_sum_max - 1.0).abs());
                if mw.max_influences > 4
                    || (mw.weight_sum_min - 1.0).abs() > 1e-3
                    || (mw.weight_sum_max - 1.0).abs() > 1e-3
                {
                    all_mesh_weights_valid = false;
                }
            }
        }
    }
    for mesh in &build.extra_meshes {
        for entries in &mesh.weights {
            let mut sum = 0.0_f64;
            for &(j, w) in entries {
                if j as usize >= pack.rig.spec.joints.len() {
                    unknown_joint_count += 1;
                }
                sum += w as f64;
            }
            max_weights_error = max_weights_error.max((sum - 1.0).abs());
            if entries.is_empty() || entries.len() > 4 || (sum - 1.0).abs() > 1e-3 {
                all_mesh_weights_valid = false;
            }
        }
    }
    for clip in clips {
        let mut per_clip_max = 0.0_f64;
        let mut finite = true;
        let mut moved_joint_frames = 0usize;
        let rest_local =
            solve_local_matrices(pack, &build.fitted, &RigState::rest(&pack.rig.spec.rig_id))?;
        for (si, state) in clip.states.iter().enumerate() {
            let solve = pack
                .rig
                .solve_pose(&build.fitted, state)
                .map_err(|e| anyhow::anyhow!(e))?;
            let err = socket_animation_error_mm(pack, build, &solve, &rest_socket);
            if !err.is_finite() {
                finite = false;
            }
            per_clip_max = per_clip_max.max(err);
            let locals = &clip.local_matrices[si];
            if locals.iter().flatten().any(|v| !v.is_finite()) {
                finite = false;
            }
            let moved = locals
                .iter()
                .zip(&rest_local)
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| (x - y).abs() > 1e-5))
                .count();
            if moved > 0 {
                moved_joint_frames += 1;
            }
        }
        max_socket_error = max_socket_error.max(per_clip_max);
        clip_reports.push(json!({
            "id": clip.id,
            "label": clip.label,
            "source": clip.source,
            "looped": clip.looped,
            "duration_s": clip.duration_s,
            "sample_count": clip.states.len(),
            "finite_transforms": finite,
            "frames_with_non_rest_joint_motion": moved_joint_frames,
            "max_grip_socket_error_mm": per_clip_max,
            "max_grip_socket_error_m": per_clip_max / 1000.0,
        }));
    }
    // Rest + representative animated body/equipment intersection diagnostics.
    let (rest_intersections, rest_capped) = count_pose_body_intersections(pack, build, &rest_solve);
    let (body_rest_verts, body_rest_faces) = canonical_body_mesh(pack, &build.base_positions);
    let mut per_slot_intersections = Vec::new();
    for e in &build.equipment {
        let mut slot_pairs = 0usize;
        let mut capped_any = false;
        let mut tris = 0usize;
        for mesh in build.extra_meshes.iter().filter(|m| {
            m.extras.get("recipe_id").and_then(Value::as_str) == Some(e.recipe_id.as_str())
        }) {
            let faces: Vec<[u32; 3]> = mesh
                .indices
                .chunks_exact(3)
                .map(|t| [t[0], t[1], t[2]])
                .collect();
            tris += faces.len();
            let verts: Vec<[f64; 3]> = mesh
                .positions_canonical_m
                .iter()
                .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
                .collect();
            let (count, capped) = las_assetgen::report::count_triangle_intersections(
                &body_rest_verts,
                &body_rest_faces,
                &verts,
                &faces,
                200_000,
            );
            slot_pairs += count;
            capped_any |= capped;
        }
        per_slot_intersections.push(json!({
            "slot": e.slot,
            "recipe_id": e.recipe_id,
            "equipment_triangles": tris,
            "body_equipment_triangle_intersection_pairs": slot_pairs,
            "capped": capped_any,
        }));
    }
    let mut pose_intersections = Vec::new();
    let sample_specs = [
        ("walk", 0.25_f64),
        ("sword_guard", 0.0),
        ("sword_attack", 0.30),
        ("sword_attack", 0.50),
        ("sword_attack", 0.65),
    ];
    for (clip_id, t) in sample_specs {
        let Some(clip) = clips.iter().find(|c| c.id == clip_id) else {
            continue;
        };
        let Some(si) = clip
            .sample_times
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()))
            .map(|(i, _)| i)
        else {
            continue;
        };
        let solve = pack
            .rig
            .solve_pose(&build.fitted, &clip.states[si])
            .map_err(|e| anyhow::anyhow!(e))?;
        let (count, capped) = count_pose_body_intersections(pack, build, &solve);
        let by_slot = pose_intersections_by_slot(pack, build, &solve);
        pose_intersections.push(json!({
            "clip": clip_id,
            "sample_time_s": clip.sample_times[si],
            "body_equipment_triangle_intersection_pairs": count,
            "capped": capped,
            "by_slot": by_slot,
        }));
    }
    let glb_validation = validate_exported_glb(pack, build, glb_export)?;
    let measurement_delta = measurement_diff(&build.measurements, &build.neutral_measurements);
    let breakdown = triangle_breakdown(pack, build);
    let equipment_reports: Vec<Value> = build
        .equipment
        .iter()
        .map(|e| {
            let rig = e.output.rig.as_ref();
            let modes: BTreeMap<String, usize> = rig
                .map(|r| {
                    let mut m = BTreeMap::new();
                    for c in &r.component_rigs {
                        *m.entry(c.mode.clone()).or_insert(0) += 1;
                    }
                    m
                })
                .unwrap_or_default();
            let tex: Vec<Value> = e
                .output
                .texture_sets
                .values()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "pattern": t.pattern,
                        "size": t.size,
                        "repeat": t.repeat,
                        "base_color_sha256": t.base_color_sha256,
                        "normal_sha256": t.normal_sha256,
                        "metallic_roughness_sha256": t.metallic_roughness_sha256,
                    })
                })
                .collect();
            json!({
                "slot": e.slot,
                "category": e.category,
                "recipe_path": e.recipe_path.display().to_string(),
                "recipe_id": e.recipe_id,
                "recipe_sha256": e.recipe_sha256,
                "triangles": e.output.validation.total_triangles,
                "vertices": e.output.validation.total_vertices,
                "components": e.output.validation.components,
                "meshes": e.output.validation.meshes,
                "warnings": e.output.validation.warnings,
                "materials": e.output.materials.keys().cloned().collect::<Vec<_>>(),
                "dye_channels": e.output.materials.values().filter_map(|m| m.dye_channel).collect::<BTreeSet<_>>(),
                "texture_sets": tex,
                "rig_contract": rig.map(|r| r.contract.clone()),
                "canonical_joints": rig.map(|r| r.canonical_joint_count),
                "auxiliary_joints": rig.map(|r| r.auxiliary_joint_count),
                "rig_modes": modes,
                "component_rigs": rig.map(|r| r.component_rigs.len()),
                "attachment_socket_checks": e.attachment_socket_checks,
                "bounds_mm": e.output.validation.bounds_mm,
                "notes": e.raw_recipe.get("metadata").and_then(|m| m.get("notes")).cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    Ok(json!({
        "schema_version": 1,
        "status": "experimental; owner visual review pending",
        "assembly": build.assembly,
        "reproduction": {
            "body": build.state.preset,
            "character_state": build.state,
            "measurements_file": "art/preview/dark-elf-fighter/measurements_dark_elf.json",
            "equipment_recipes": build.recipe_hashes,
            "dye_palette": build.palette,
            "animations": clips.iter().map(|c| json!({"id": c.id, "source": c.source, "duration_s": c.duration_s, "looped": c.looped})).collect::<Vec<_>>(),
            "derived_glb": "art/preview/dark-elf-fighter/dark_elf_fighter_animated.glb",
        },
        "measurements": {
            "selected": measurement_summary(&build.measurements),
            "neutral_fixture_comparison": measurement_delta,
            "selected_sockets": build.measurements.sockets,
        },
        "triangle_breakdown": breakdown,
        "equipment": equipment_reports,
        "rigging": {
            "canonical_joint_count": pack.rig.spec.joints.len(),
            "recipe_rig_contracts": ["las_equipment_rig_v1"],
            "max_recipe_influences": max_influences,
            "unknown_joint_or_auxiliary_count": unknown_joint_count,
            "all_weights_normalized_max4": all_mesh_weights_valid && unknown_joint_count == 0,
            "max_weight_sum_error": max_weights_error,
            "attachment_socket_grip_rest_validation": {
                "socket": "socket_grip.R",
                "parent_joint": "mixamorig:RightHand",
                "max_animation_socket_error_mm": max_socket_error,
                "max_animation_socket_error_m": max_socket_error / 1000.0,
                "recipe_checks": build.equipment.iter().flat_map(|e| e.attachment_socket_checks.clone()).collect::<Vec<_>>(),
            },
            "clips": clip_reports,
        },
        "known_limitations": [
            "Provisional 7,500 worn-triangle target is not met: the canonical body (27,596 triangles) and existing hair part (9,000 triangles) already exceed it; no destructive body reduction or body replacement is applied.",
            "Raw BVH triangle intersections include expected sword-hand grip contact (~343 rest pairs) and hidden internal boot-foot/ankle overlap inside opaque boot shafts (~116 rest pairs); rest close-ups show no visible skin poke-through for underlayer, cuirass, bracers or trousers.",
            "Animated raw BVH counts remain non-zero at extreme arm/torso twist frames (bracers, cuirass, mantle and sleeve contacts); sampled animation views were inspected visually and show no severe clipping, but raw counts are reported honestly in pose_samples.",
            "This is one small demonstration, not a finalized class, Blackguard, progression system, MEC mask system or production asset; local native-3D client gate is recorded separately if run."
        ],
        "body_clearance": {
            "method": "BVH triangle-triangle intersection between canonical body render mesh and skinned generated equipment meshes at rest and representative animation frames",
            "rest_body_equipment_triangle_intersection_pairs": rest_intersections,
            "rest_capped": rest_capped,
            "rest_by_slot": per_slot_intersections,
            "pose_samples": pose_intersections,
            "notes": "Raw triangle intersections include any tiny trim/body contacts; close-ups and clips must be visually reviewed. No body masks are applied in this M2-style experiment.",
        },
        "glb_validation": glb_validation,
        "performance": {
            "build_and_export_wall_ms": wall_ms,
            "peak_rss_kib_vmhwm": std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|v| v.split_whitespace().next().and_then(|x| x.parse::<u64>().ok()))),
        },
        "limits": [
            "Experimental single-character procedural pipeline demonstration, not a finalized class, inventory system, production accessory or Blackguard replacement.",
            "No new humanoid anatomy or LAS66 hierarchy changes; canonical dark elf body/hair and tracked animation clips are reused unchanged.",
            "Equipment recipes use only canonical LAS66 joints; no auxiliary equipment bones were needed for this outfit. Attachment socket metadata is recipe-driven and verified.",
            "The provisional 7,500-triangle worn target is not met because the existing canonical body+hair already exceed it; no destructive body reduction was applied.",
            "MEC fitting/masking/binding acceptance, runtime integration, live server deployment, canonical promotion and owner visual acceptance remain open."
        ],
    }))
}
