//! Interactive Equipment Studio backend.
//!
//! Owns the imported character session, versioned anatomical export, per-piece
//! editable Asset Generator recipes, compilation of changed pieces and their
//! dependent outer layers, versioned outfit assembly
//! save/load, fit/clipping/rig reports, derived GLB export and offline
//! authoring bundles. Original source assets are never modified; all generated
//! geometry is derived from editable JSON recipes and the selected evaluated
//! Character Studio body/rig.
use crate::asset_generator::{extract_measurements_for_state, schema_json};
use crate::assets::AssetPack;
use crate::fighter::{
    FighterClip, build_character_clips, build_skeleton_preview_for, canonical_to_gltf_arrays,
    file_data_url, flatten_joints_weights, hex_to_linear_rgb, png_data_url, top4,
};
use crate::glb::{
    ExtraMaterial, ExtraSkinnedMesh, ExtraSocketNode, GlbAnimation, GlbExport, export_with_body,
    parse_glb,
};
use crate::morph::{Evaluation, evaluate};
use crate::motion_fit::{ContactRuler, MotionSample};
use crate::preset::CharacterState;
use crate::rig::{FittedRig, RigSolve, RigState};
use anyhow::{Context, Result, bail, ensure};
use glam::DVec3;
use las_assetgen::generator::GenerationOutput;
use las_assetgen::measurements::{
    LimbMeasurement, LimbRow, MeasurementSocket, Measurements, TorsoRow,
};
use las_assetgen::tailoring::{ArmLayer, LEVELS, Layer, LowerLayer, SIDES};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const EQUIPMENT_STUDIO_SCHEMA_VERSION: u32 = 1;
pub const DRESSED_BUDGET: usize = 7500;
pub const ARTICULATED_PLATE: &str =
    include_str!("../assets/equipment_studio/fixtures/articulated_plate.json");
/// Arm patterns, inner first.
pub const ARMS: [(&str, &str); 2] = [
    (
        "sleeves",
        include_str!("../assets/equipment_studio/fixtures/tailored_sleeves.json"),
    ),
    (
        "bracers",
        include_str!("../assets/equipment_studio/fixtures/tailored_bracers.json"),
    ),
];
/// What a new session wears: a fitted light outfit within the dressed budget.
pub fn default_outfit() -> impl Iterator<Item = (&'static str, &'static str)> {
    [TAILORED[0]]
        .into_iter()
        .chain(LOWER)
        .chain(ARMS)
        .chain(crate::rigid_armor::FITTED.into_iter().take(2))
}
pub const LOWER: [(&str, &str); 2] = [
    (
        "legs",
        include_str!("../assets/equipment_studio/fixtures/tailored_trousers.json"),
    ),
    (
        "feet",
        include_str!("../assets/equipment_studio/fixtures/tailored_boots.json"),
    ),
];
pub const TAILORED: [(&str, &str); 4] = [
    (
        "torso",
        include_str!("../assets/equipment_studio/fixtures/tailored_linen.json"),
    ),
    (
        "padding",
        include_str!("../assets/equipment_studio/fixtures/tailored_gambeson.json"),
    ),
    (
        "mail",
        include_str!("../assets/equipment_studio/fixtures/tailored_mail.json"),
    ),
    (
        "plate",
        include_str!("../assets/equipment_studio/fixtures/tailored_plate.json"),
    ),
];
pub const ANATOMY_SCHEMA: &str = "las.equipment_studio.anatomy";
pub const ANATOMY_SCHEMA_VERSION: u32 = 1;
pub const OUTFIT_ASSEMBLY_SCHEMA: &str = "las.equipment_studio.outfit_assembly";
pub const OUTFIT_ASSEMBLY_SCHEMA_VERSION: u32 = 1;

pub const OWNER_CHARACTER_TEXT: &str =
    include_str!("../assets/equipment_studio/owner_dark_elf_female.json");
pub const FIXTURE_TUNIC_TEXT: &str =
    include_str!("../assets/equipment_studio/fixtures/plain_fitted_tunic.json");
pub const DARK_ELF_LINEN_TUNIC_TEXT: &str =
    include_str!("../assets/equipment_studio/fixtures/dark_elf_linen_tunic.json");
pub const FIXTURE_BRACERS_TEXT: &str =
    include_str!("../assets/equipment_studio/fixtures/plain_fitted_bracers.json");
pub const ANATOMY_DOC_MD: &str = include_str!("../../../docs/equipment-studio-anatomy-v1.md");
pub const EQUIPMENT_STUDIO_DOC_MD: &str = include_str!("../../../docs/equipment-studio.md");
pub const ASSET_GENERATOR_DOC_MD: &str = include_str!("../../../docs/asset-generator.md");

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round_vec2(v: [f64; 3]) -> [f64; 3] {
    [round2(v[0]), round2(v[1]), round2(v[2])]
}

fn finite_vec3(v: &[f64; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn join_side(role: &str, name: &str) -> String {
    if name.contains("Left") {
        format!("{role}.L")
    } else if name.contains("Right") {
        format!("{role}.R")
    } else {
        role.to_string()
    }
}

fn canonical_point_to_assetgen_mm(p: DVec3) -> [f64; 3] {
    // canonical LAS: +X right, +Y forward, +Z up (metres)
    // assetgen construction frame: +X anatomical left, +Y up, +Z front (mm)
    [-p.x * 1000.0, p.z * 1000.0, p.y * 1000.0]
}

fn canonical_dir_to_assetgen(v: DVec3) -> [f64; 3] {
    [-v.x, v.z, v.y]
}

fn canonical_eval_mm(config: &CharacterState, p: &[f32]) -> [f64; 3] {
    let _ = config;
    [
        -p[0] as f64 * 1000.0,
        p[2] as f64 * 1000.0,
        p[1] as f64 * 1000.0,
    ]
}

pub fn default_store_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_EQUIPMENT_STUDIO_DIR") {
        return PathBuf::from(dir);
    }
    let relative = PathBuf::from("art/lab/character-studio/out/equipment_studio");
    if Path::new("tools/character-studio").is_dir() || Path::new("crates/assetgen").is_dir() {
        return relative;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../art/lab/character-studio/out/equipment_studio")
}

pub fn safe_id_public(id: &str) -> Result<String> {
    safe_id(id)
}

fn safe_id(id: &str) -> Result<String> {
    let trimmed = id.trim();
    ensure!(!trimmed.is_empty(), "assembly id must not be empty");
    let mut out = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    let out = out.trim_matches('.').to_string();
    ensure!(
        !out.is_empty() && out.len() <= 96,
        "assembly id '{id}' is not a valid slug (1..=96 of a-z 0-9 _ - .)"
    );
    ensure!(
        !out.contains("..") && !out.starts_with('.'),
        "assembly id '{id}' is invalid"
    );
    Ok(out)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaterialOverride {
    #[serde(default)]
    pub color: Option<[f64; 3]>,
    #[serde(default)]
    pub metallic: Option<f64>,
    #[serde(default)]
    pub roughness: Option<f64>,
}

impl MaterialOverride {
    fn validate(&self) -> Result<()> {
        if let Some(c) = self.color {
            ensure!(
                finite_vec3(&c) && c.iter().all(|v| (0.0..=1.0).contains(v)),
                "material override colour must be finite linear RGB in [0, 1]"
            );
        }
        if let Some(m) = self.metallic {
            ensure!(
                m.is_finite() && (0.0..=1.0).contains(&m),
                "material override metallic must be in [0, 1]"
            );
        }
        if let Some(r) = self.roughness {
            ensure!(
                r.is_finite() && (0.0..=1.0).contains(&r),
                "material override roughness must be in [0, 1]"
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PieceRecord {
    pub slot: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub attachment: Value,
    #[serde(default)]
    pub rigging_mode: Option<String>,
    #[serde(default)]
    pub recipe_file: Option<String>,
    pub recipe_id: String,
    #[serde(default = "one_u32")]
    pub recipe_revision: u32,
    /// Exact user-authored recipe text preserved byte-for-byte for downloads
    /// and authoring bundles.
    pub recipe_text: String,
    pub recipe_sha256: String,
    #[serde(default = "default_true")]
    pub equipped: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub material_overrides: BTreeMap<String, MaterialOverride>,
    #[serde(default)]
    pub metadata: Value,
}

fn one_u32() -> u32 {
    1
}
fn default_true() -> bool {
    true
}

impl PieceRecord {
    fn from_recipe_text(
        slot: &str,
        name: Option<&str>,
        layer: Option<&str>,
        recipe_file: Option<&str>,
        recipe_text: &str,
    ) -> Result<Self> {
        let slot = slot.trim();
        ensure!(
            !slot.is_empty() && slot.len() <= 64,
            "piece slot must be 1..=64 characters"
        );
        let raw: Value = serde_json::from_str(recipe_text).context("recipe text is not JSON")?;
        let recipe_id = raw
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        ensure!(!recipe_id.is_empty(), "recipe has no non-empty 'id'");
        let revision = raw.get("revision").and_then(Value::as_u64).unwrap_or(1) as u32;
        let derived_name = raw
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| recipe_id.clone());
        let derived_layer = layer
            .map(str::to_string)
            .or_else(|| {
                raw.get("components")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|c| c.get("anchor"))
                    .and_then(|a| a.get("layer"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "unspecified".to_string());
        let attachment = raw
            .get("equipment_rig")
            .and_then(|r| r.get("attachment_sockets"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        let rigging_mode = raw
            .get("components")
            .and_then(Value::as_array)
            .map(|arr| {
                let mut modes = BTreeSet::new();
                for c in arr {
                    if let Some(mode) = c
                        .get("rig")
                        .and_then(|r| r.get("mode"))
                        .and_then(Value::as_str)
                    {
                        modes.insert(mode.to_string());
                    }
                }
                if modes.is_empty() {
                    None
                } else {
                    Some(modes.into_iter().collect::<Vec<_>>().join(","))
                }
            })
            .unwrap_or(None);
        Ok(Self {
            slot: slot.to_string(),
            name: name
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or(derived_name),
            layer: derived_layer,
            attachment,
            rigging_mode,
            recipe_file: recipe_file.map(str::to_string),
            recipe_id,
            recipe_revision: revision,
            recipe_text: recipe_text.to_string(),
            recipe_sha256: sha256_hex(recipe_text.as_bytes()),
            equipped: true,
            hidden: false,
            material_overrides: BTreeMap::new(),
            metadata: json!({}),
        })
    }
}

pub struct CharacterData {
    pub raw_config_text: String,
    pub raw_config_sha256: String,
    pub source_label: String,
    pub config: CharacterState,
    pub fit_state: CharacterState,
    pub evaluation: Evaluation,
    pub base_positions: Vec<f32>,
    pub measurements: Measurements,
    pub body_surface: las_assetgen::body_surface::BodySurfaceContext,
    pub fitted: FittedRig,
    pub rig_joint_names: Vec<String>,
    pub clips: Vec<FighterClip>,
    pub swept: las_assetgen::rigid_armor::SweptPoses,
    pub motion: crate::motion_fit::Motion,
    pub anatomy: Value,
    pub config_hash: String,
    pub body_hash: String,
    pub ignored_parts: Vec<String>,
    pub rig_config_preserved: bool,
}

pub struct CompiledPiece {
    pub slot: String,
    pub recipe_id: String,
    pub raw_recipe: Value,
    pub output: GenerationOutput,
    pub extra_meshes: Vec<ExtraSkinnedMesh>,
    pub base_materials: BTreeMap<String, ExtraMaterial>,
    pub layers: Vec<Value>,
    pub component_reports: Vec<Value>,
    pub bounds_mm: Option<[f64; 6]>,
    pub rigging: Value,
    pub validation: Value,
    pub auxiliary_remapped: Vec<String>,
    pub warnings: Vec<String>,
}

pub struct EquipmentSession {
    pub character: CharacterData,
    pub pieces: Vec<PieceRecord>,
    pub compiled: BTreeMap<String, CompiledPiece>,
    pub store_dir: PathBuf,
    pub revision: u64,
}

pub struct EquipmentStudioState {
    pub session: Option<EquipmentSession>,
    pub store_dir: PathBuf,
}

impl EquipmentStudioState {
    pub fn new(store_dir: PathBuf) -> Self {
        Self {
            session: None,
            store_dir,
        }
    }

    pub fn ensure(&mut self, pack: &AssetPack) -> Result<&mut EquipmentSession> {
        if self.session.is_none() {
            let session = EquipmentSession::default_for_pack(pack, self.store_dir.clone())?;
            self.session = Some(session);
        }
        Ok(self.session.as_mut().expect("initialized"))
    }
}

// ---------------------------------------------------------------------------
// Character evaluation + anatomical export v1
// ---------------------------------------------------------------------------

pub fn build_character_data(
    pack: &AssetPack,
    raw_config_text: &str,
    source_label: &str,
) -> Result<CharacterData> {
    let config: CharacterState =
        serde_json::from_str(raw_config_text).context("parse CharacterState config JSON")?;
    config
        .validate_identity(&pack.asset_pack, &pack.topology_sha256)
        .map_err(|e| anyhow::anyhow!("character config identity mismatch: {e}"))?;
    let rig_config_preserved = config.rig.is_some();
    if let Some(rig_value) = &config.rig {
        pack.rig
            .parse_state(rig_value)
            .map_err(|e| anyhow::anyhow!("character rig config invalid: {e}"))?;
    }
    let ignored_parts: Vec<String> = config.parts.keys().cloned().collect();
    let mut fit_state = config.clone();
    fit_state.parts.clear();
    // Evaluate unposed anatomy for fit/anatomical export; the preserved rig
    // config stays in the stored character config and is validated above.
    fit_state.rig = None;
    let evaluation = evaluate(pack, &fit_state)
        .map_err(|e| anyhow::anyhow!("character evaluation failed: {e}"))?;
    let base_positions = evaluation
        .pre_rig_positions
        .clone()
        .unwrap_or_else(|| evaluation.positions.clone());
    let measurements = extract_measurements_for_state(pack, &fit_state)
        .context("extract selected-character anatomical measurements")?;
    let fitted = pack
        .rig
        .fit(&base_positions)
        .map_err(|e| anyhow::anyhow!(e))
        .context("fit canonical LAS rig to selected character")?;
    let clips = build_character_clips(pack, &fit_state, &fitted, false)
        .context("build reusable character animation clips")?;
    let swept = crate::rigid_armor::swept_poses(pack, &fitted, &clips)?;
    let raw_config_sha256 = sha256_hex(raw_config_text.as_bytes());
    let mut body_hasher = Sha256::new();
    body_hasher.update(b"las-equipment-body-v1\n");
    body_hasher.update(pack.asset_pack.as_bytes());
    body_hasher.update(b"\n");
    body_hasher.update(pack.topology_sha256.as_bytes());
    body_hasher.update(b"\n");
    for v in &base_positions {
        body_hasher.update(v.to_le_bytes());
    }
    let body_hash = hex::encode(body_hasher.finalize());
    let body_surface = crate::asset_generator::build_body_surface_context_from_evaluation(
        pack,
        &fit_state,
        &evaluation,
        &base_positions,
    )
    .context("build evaluated body surface context")?;
    debug_assert_eq!(body_surface.body_hash, body_hash);
    let config_hash = raw_config_sha256.clone();
    let mut anatomy = build_anatomy_document(
        pack,
        &config,
        &fit_state,
        &evaluation,
        &base_positions,
        &measurements,
        &fitted,
        raw_config_text,
        &raw_config_sha256,
        &config_hash,
        &body_hash,
        &ignored_parts,
        rig_config_preserved,
    )?;
    if let Some(obj) = anatomy
        .get_mut("authoritative_runtime")
        .and_then(Value::as_object_mut)
    {
        obj.insert(
            "evaluated_body_surface_context".to_string(),
            json!({
                "schema_version": body_surface.schema_version,
                "body_hash": body_surface.body_hash,
                "canonical_vertex_count": body_surface.positions_mm.len(),
                "skin_triangle_count": body_surface.skin_faces.len(),
                "joint_count": body_surface.joint_names.len(),
                "note": "Surface-conforming construction (surface_conforming_strip) and component clearance fitting consume the live evaluated body-surface context (positions/normals/skin triangles/LAS66 weights). This anatomical JSON remains the versioned measurement/landmark summary; it is not a replacement for the body surface context."
            }),
        );
    }
    let motion = crate::motion_fit::Motion::sample(pack, &fitted, &clips)?;
    Ok(CharacterData {
        raw_config_text: raw_config_text.to_string(),
        raw_config_sha256,
        source_label: source_label.to_string(),
        config,
        fit_state,
        evaluation,
        base_positions,
        measurements,
        body_surface,
        fitted,
        rig_joint_names: crate::rigid_armor::palette(pack),
        clips,
        swept,
        motion,
        anatomy,
        config_hash,
        body_hash,
        ignored_parts,
        rig_config_preserved,
    })
}

fn section_ring_points_torso(row: &TorsoRow, sides: usize) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(sides);
    let p = row.power.max(1.5);
    for i in 0..sides {
        let th = std::f64::consts::TAU * i as f64 / sides as f64;
        let s = th.sin();
        let c = th.cos();
        let e = 2.0 / p;
        let x = row.center_x + row.rx * s.signum() * s.abs().powf(e);
        let z = row.center_z
            + if c >= 0.0 { row.front } else { row.back } * c.signum() * c.abs().powf(e);
        out.push([round2(x), round2(row.y), round2(z)]);
    }
    out
}

fn section_ring_points_limb(limb: &LimbMeasurement, row: &LimbRow, sides: usize) -> Vec<[f64; 3]> {
    let ex = DVec3::from_array(limb.ex);
    let ez = DVec3::from_array(limb.ez);
    let axis = DVec3::from_array(limb.axis);
    let prox = DVec3::from_array(limb.prox);
    let local_y = row.y_local - limb.length * 0.5;
    let p = row.power.max(1.5);
    let mut out = Vec::with_capacity(sides);
    for i in 0..sides {
        let th = std::f64::consts::TAU * i as f64 / sides as f64;
        let s = th.sin();
        let c = th.cos();
        let e = 2.0 / p;
        let x = row.center_x + row.rx * s.signum() * s.abs().powf(e);
        let z = row.center_z
            + if c >= 0.0 { row.front } else { row.back } * c.signum() * c.abs().powf(e);
        // limb_frame: origin proximal, ey = -axis, local y = y_local - length/2
        let pos = prox + ex * x + (-axis) * local_y + ez * z;
        out.push(round_vec2([pos.x, pos.y, pos.z]));
    }
    out
}

fn limb_json(limb: &LimbMeasurement) -> Value {
    let mut rows = Vec::new();
    for r in &limb.rows {
        let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
        if let Some(obj) = v.as_object_mut() {
            obj.insert(
                "contour_ring_mm".to_string(),
                json!(section_ring_points_limb(limb, r, 12)),
            );
        }
        rows.push(v);
    }
    json!({
        "length_mm": limb.length,
        "axis": limb.axis,
        "ez": limb.ez,
        "ex": limb.ex,
        "proximal_mm": limb.prox,
        "distal_mm": limb.dist,
        "rows": rows,
    })
}

fn named_torso_landmark(rows: &[TorsoRow], row: &TorsoRow, method: &str) -> Value {
    json!({
        "y_mm": row.y,
        "center_x_mm": row.center_x,
        "center_z_mm": row.center_z,
        "rx_mm": row.rx,
        "front_mm": row.front,
        "back_mm": row.back,
        "power": row.power,
        "width_mm": row.rx * 2.0,
        "depth_mm": row.front + row.back,
        "circumference_approx_mm": std::f64::consts::PI * (3.0 * (row.rx + 0.5 * (row.front + row.back)) - ((3.0 * row.rx + 0.5 * (row.front + row.back)) * (row.rx + 1.5 * (row.front + row.back))).sqrt()),
        "sampled_ring_mm": section_ring_points_torso(row, 16),
        "source_row_index": rows.iter().position(|r| (r.y - row.y).abs() < 1e-9).unwrap_or(0),
        "method": method,
    })
}

/// The viewer's skeleton with the equipment pivots after the LAS66 joints.
fn preview_skeleton(pack: &AssetPack, character: &CharacterData) -> Result<Value> {
    let mut skeleton = build_skeleton_preview_for(pack, &character.fitted)?;
    let joints = skeleton["joints"].as_array_mut().context("joint list")?;
    let fitted = &character.fitted.joints;
    let pivots = las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS;
    for p in &pivots {
        let find = |name: &str| fitted.iter().position(|j| j.name == name);
        let (base, driver) = (
            find(p.base).context("pivot base")?,
            find(p.driver).context("pivot driver")?,
        );
        // Shares the driver's bind frame, so its bone starts at the same place.
        let mut joint = joints[driver].clone();
        let local = fitted[base].bind_world.inverse() * fitted[driver].bind_world;
        joint["index"] = json!(joints.len());
        joint["name"] = json!(p.name);
        joint["parent"] = json!(base);
        joint["parent_name"] = json!(p.base);
        joint["role"] = json!("equipment_pivot");
        joint["weighted"] = json!(false);
        joint["rest_local"] = json!(local.as_mat4().to_cols_array());
        joints.push(joint);
    }
    Ok(skeleton)
}

fn pose_clip_entry(pack: &AssetPack, character: &CharacterData) -> Result<Vec<Value>> {
    let clips = &character.clips;
    clips
        .iter()
        .map(|c| {
            let mut locals = c.local_matrices.clone();
            for (frame, state) in locals.iter_mut().zip(&c.states) {
                let solve = pack
                    .rig
                    .solve_pose(&character.fitted, state)
                    .map_err(|e| anyhow::anyhow!(e))?;
                let pivots = crate::rigid_armor::pivot_locals(&character.fitted, &solve);
                frame.extend(pivots.map(|(_, _, m)| m.as_mat4().to_cols_array()));
            }
            Ok(json!({
                "id": c.id,
                "label": c.label,
                "looped": c.looped,
                "duration_s": c.duration_s,
                "fps": c.fps,
                "source": c.source,
                "variant_id": c.variant_id,
                "sample_times": c.sample_times,
                "joint_local_matrices": locals,
            }))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn build_anatomy_document(
    pack: &AssetPack,
    config: &CharacterState,
    fit_state: &CharacterState,
    _evaluation: &Evaluation,
    base_positions: &[f32],
    measurements: &Measurements,
    fitted: &FittedRig,
    raw_config_text: &str,
    _raw_config_sha256: &str,
    config_hash: &str,
    body_hash: &str,
    ignored_parts: &[String],
    rig_config_preserved: bool,
) -> Result<Value> {
    let mut skin_vertices: Vec<[f64; 3]> = Vec::new();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut render_to_mm: Vec<[f64; 3]> = Vec::with_capacity(pack.render.render_to_canonical.len());
    for &c in &pack.render.render_to_canonical {
        let ci = c as usize;
        let p = canonical_eval_mm(
            fit_state,
            &[
                base_positions[ci * 3],
                base_positions[ci * 3 + 1],
                base_positions[ci * 3 + 2],
            ],
        );
        render_to_mm.push(p);
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    // Skin vertices from canonical evaluated positions (visible render verts).
    for p in &render_to_mm {
        skin_vertices.push(*p);
    }
    let height = max[1] - min[1];

    let landmark_report = crate::landmarks::build_landmark_report(pack, fit_state, base_positions)
        .map_err(|e| anyhow::anyhow!(e))?;
    let mut surface_landmarks = Vec::new();
    for p in landmark_report
        .primary_landmarks
        .iter()
        .chain(landmark_report.joint_groups.iter())
    {
        let mm = [
            -p.position[0] as f64 * 1000.0,
            p.position[2] as f64 * 1000.0,
            p.position[1] as f64 * 1000.0,
        ];
        surface_landmarks.push(json!({
            "id": p.id,
            "label": p.label,
            "region": p.region,
            "source_group": p.source_group,
            "position_mm": round_vec2(mm),
        }));
    }
    let landmark_map: BTreeMap<String, [f64; 3]> = surface_landmarks
        .iter()
        .filter_map(|v| {
            Some((
                v["id"].as_str()?.to_string(),
                [
                    v["position_mm"][0].as_f64()?,
                    v["position_mm"][1].as_f64()?,
                    v["position_mm"][2].as_f64()?,
                ],
            ))
        })
        .collect();

    let torso_rows = &measurements.torso_sections;
    let shoulder_y = {
        let l = measurements.joints.get("mixamorig:LeftArm").copied();
        let r = measurements.joints.get("mixamorig:RightArm").copied();
        match (l, r) {
            (Some(l), Some(r)) => Some((l[1] + r[1]) * 0.5),
            _ => None,
        }
    };
    let shoulder_width = match (
        measurements.joints.get("mixamorig:LeftArm"),
        measurements.joints.get("mixamorig:RightArm"),
    ) {
        (Some(l), Some(r)) => (l[0] - r[0]).abs(),
        _ => 0.0,
    };
    let shoulders_row = shoulder_y
        .and_then(|y| {
            torso_rows
                .iter()
                .min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()))
        })
        .unwrap_or(&torso_rows[torso_rows.len() - 1]);
    let bust_row = torso_rows
        .iter()
        .filter(|r| r.y >= 1150.0 && r.y <= 1380.0)
        .max_by(|a, b| a.front.total_cmp(&b.front))
        .unwrap_or(shoulders_row);
    let waist_row = torso_rows
        .iter()
        .filter(|r| r.y >= 1010.0 && r.y <= 1210.0)
        .min_by(|a, b| a.rx.total_cmp(&b.rx))
        .unwrap_or(&torso_rows[torso_rows.len() / 3]);
    let hips_row = torso_rows
        .iter()
        .filter(|r| r.y >= 820.0 && r.y <= 1050.0)
        .max_by(|a, b| a.rx.total_cmp(&b.rx))
        .unwrap_or(&torso_rows[0]);
    let abdomen_row = torso_rows
        .iter()
        .min_by(|a, b| {
            (a.y - 0.5 * (waist_row.y + hips_row.y))
                .abs()
                .total_cmp(&(b.y - 0.5 * (waist_row.y + hips_row.y)).abs())
        })
        .unwrap_or(waist_row);
    let underbust_row = torso_rows
        .iter()
        .min_by(|a, b| {
            (a.y - (bust_row.y - 55.0))
                .abs()
                .total_cmp(&(b.y - (bust_row.y - 55.0)).abs())
        })
        .unwrap_or(waist_row);

    let torso_contours: Vec<Value> = torso_rows
        .iter()
        .map(|r| {
            json!({
                "y_mm": r.y,
                "center_x_mm": r.center_x,
                "center_z_mm": r.center_z,
                "rx_mm": r.rx,
                "front_mm": r.front,
                "back_mm": r.back,
                "power": r.power,
                "sample_count": r.n,
                "points_mm": section_ring_points_torso(r, 16),
            })
        })
        .collect();

    // Head/ears: evaluate the widest head skin vertices at the ear band.
    let role_of_vertex = |vi: usize| -> String {
        let entries = &pack.rig.weights[vi];
        let Some((jidx, _)) = entries
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        else {
            return String::new();
        };
        let joint = &pack.rig.spec.joints[*jidx as usize];
        join_side(&joint.role, &joint.name)
    };
    let mut head_pts: Vec<[f64; 3]> = Vec::new();
    let mut foot_pts: BTreeMap<String, Vec<[f64; 3]>> = BTreeMap::new();
    let mut hand_pts: BTreeMap<String, Vec<[f64; 3]>> = BTreeMap::new();
    let mut skin_seen = BTreeSet::new();
    for &c in &pack.render.render_to_canonical {
        let ci = c as usize;
        if !skin_seen.insert(ci) {
            continue;
        }
        let role = role_of_vertex(ci);
        let p = canonical_eval_mm(
            fit_state,
            &[
                base_positions[ci * 3],
                base_positions[ci * 3 + 1],
                base_positions[ci * 3 + 2],
            ],
        );
        if role == "head" {
            head_pts.push(p);
        }
        if role == "foot.L" || role == "toe.L" {
            foot_pts.entry("L".into()).or_default().push(p);
        }
        if role == "foot.R" || role == "toe.R" {
            foot_pts.entry("R".into()).or_default().push(p);
        }
        if role == "hand.L" || role.starts_with("finger.L") || role.starts_with("thumb.L") {
            hand_pts.entry("L".into()).or_default().push(p);
        }
        if role == "hand.R" || role.starts_with("finger.R") || role.starts_with("thumb.R") {
            hand_pts.entry("R".into()).or_default().push(p);
        }
    }
    // Adaptive head section fallback if the fixed measurement extraction sampled
    // fewer than six rows for a short/stylized selected character.
    let mut head_rows = measurements.head_sections.clone();
    if head_rows.len() < 6 && head_pts.len() >= 30 {
        let hmin_y = head_pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let hmax_y = head_pts
            .iter()
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let levels = 14usize;
        let bin = ((hmax_y - hmin_y) / levels as f64 * 0.65).max(4.0);
        let mut fallback = Vec::new();
        for i in 0..levels {
            let y = hmin_y + (hmax_y - hmin_y) * (i as f64 + 0.5) / levels as f64;
            let pts: Vec<[f64; 3]> = head_pts
                .iter()
                .copied()
                .filter(|p| (p[1] - y).abs() <= bin)
                .collect();
            if pts.len() < 8 {
                continue;
            }
            let xmin = pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let xmax = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            let zmin = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
            let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
            let cx = 0.5 * (xmax + xmin);
            let cz = 0.5 * (zmax + zmin);
            fallback.push(TorsoRow {
                y: round2(y),
                rx: round2(0.5 * (xmax - xmin)),
                front: round2(zmax - cz),
                back: round2(cz - zmin),
                center_z: round2(cz),
                center_x: round2(cx),
                power: 2.2,
                n: pts.len(),
                xmin: round2(xmin),
                xmax: round2(xmax),
                zmin: round2(zmin),
                zmax: round2(zmax),
            });
        }
        if fallback.len() >= 6 {
            head_rows = fallback;
        }
    }
    let head_contours: Vec<Value> = head_rows
        .iter()
        .map(|r| {
            json!({
                "y_mm": r.y,
                "center_x_mm": r.center_x,
                "center_z_mm": r.center_z,
                "rx_mm": r.rx,
                "front_mm": r.front,
                "back_mm": r.back,
                "power": r.power,
                "sample_count": r.n,
                "points_mm": section_ring_points_torso(r, 16),
            })
        })
        .collect();
    let head_joint_y = measurements
        .joints
        .get("mixamorig:Head")
        .map(|p| p[1])
        .unwrap_or(1550.0);
    let ear_band: Vec<[f64; 3]> = head_pts
        .iter()
        .copied()
        .filter(|p| p[1] >= head_joint_y - 40.0 && p[1] <= head_joint_y + 140.0)
        .collect();
    let ear_side = |sign: f64| -> Value {
        let pts: Vec<[f64; 3]> = ear_band
            .iter()
            .copied()
            .filter(|p| p[0] * sign > 0.0)
            .collect();
        let widest = pts
            .iter()
            .copied()
            .max_by(|a, b| (a[0] * sign).total_cmp(&(b[0] * sign)));
        match widest {
            Some(p) => {
                let band_pts: Vec<[f64; 3]> = pts
                    .iter()
                    .copied()
                    .filter(|q| (q[0] * sign) >= (p[0] * sign) - 35.0)
                    .collect();
                let mut bmin = [f64::INFINITY; 3];
                let mut bmax = [f64::NEG_INFINITY; 3];
                for q in &band_pts {
                    for k in 0..3 {
                        bmin[k] = bmin[k].min(q[k]);
                        bmax[k] = bmax[k].max(q[k]);
                    }
                }
                json!({
                    "available": true,
                    "max_lateral_point_mm": round_vec2(p),
                    "lateral_extent_mm": p[0].abs(),
                    "ear_band_bounds_mm": {"min": round_vec2(bmin), "max": round_vec2(bmax)},
                    "ear_band_vertex_count": band_pts.len(),
                    "note": "Derived from evaluated head skin surface in the ear band; pointed elf ear detail is preserved in character_config.detail."
                })
            }
            None => {
                json!({"available": false, "note": "No evaluated head skin vertices in ear band."})
            }
        }
    };
    let mut fingers = BTreeMap::new();
    let mut finger_joint_chains = BTreeMap::new();
    let mut toes = BTreeMap::new();
    for (id, p) in &landmark_map {
        if id.contains("-finger-") || id.contains("-hand") {
            fingers.insert(id.clone(), round_vec2(*p));
        }
        if id.contains("-toe-") || id.contains("-foot") {
            toes.insert(id.clone(), round_vec2(*p));
        }
    }
    for (side, sfx) in [("L", "Left"), ("R", "Right")] {
        for finger in ["Thumb", "Index", "Middle", "Ring", "Pinky"] {
            let mut chain = Vec::new();
            for k in 1..=4 {
                let name = format!("mixamorig:{sfx}Hand{finger}{k}");
                if let Some(p) = measurements.joints.get(&name) {
                    chain.push(json!({"joint": name, "position_mm": round_vec2(*p)}));
                }
            }
            finger_joint_chains.insert(format!("{side}.{finger}"), chain);
        }
    }
    let mut foot_sole = BTreeMap::new();
    for side in ["L", "R"] {
        let pts = foot_pts.get(side).cloned().unwrap_or_default();
        if pts.is_empty() {
            foot_sole.insert(side.to_string(), json!({"available": false}));
            continue;
        }
        let min_y = pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let sole_pts: Vec<[f64; 3]> = pts
            .iter()
            .copied()
            .filter(|p| p[1] <= min_y + 8.0)
            .collect();
        let cx = sole_pts.iter().map(|p| p[0]).sum::<f64>() / sole_pts.len() as f64;
        let cz = sole_pts.iter().map(|p| p[2]).sum::<f64>() / sole_pts.len() as f64;
        let mut bins = vec![(0.0, [0.0_f64; 2]); 12];
        for p in &sole_pts {
            let ang = (p[0] - cx).atan2(p[2] - cz);
            let mut bi =
                ((ang + std::f64::consts::PI) / std::f64::consts::TAU * 12.0).floor() as i32 % 12;
            if bi < 0 {
                bi += 12;
            }
            let bi = bi as usize;
            let r = ((p[0] - cx).powi(2) + (p[2] - cz).powi(2)).sqrt();
            if bins[bi].0 == 0.0 || r > bins[bi].0 {
                bins[bi] = (r, [p[0], p[2]]);
            }
        }
        let contour: Vec<[f64; 2]> = bins
            .into_iter()
            .filter(|(r, _)| *r > 0.0)
            .map(|(_, p)| [round2(p[0]), round2(p[1])])
            .collect();
        foot_sole.insert(
            side.to_string(),
            json!({
                "available": true,
                "sole_plane_y_mm": round2(min_y),
                "centroid_xz_mm": [round2(cx), round2(cz)],
                "sole_vertex_count": sole_pts.len(),
                "contour_xz_mm": contour,
                "bounds_mm": {
                    "min": [round2(sole_pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min)), round2(min_y), round2(sole_pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min))],
                    "max": [round2(sole_pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max)), round2(min_y + 8.0), round2(sole_pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max))],
                }
            }),
        );
    }
    let hand_bounds = |side: &str| -> Value {
        let pts = hand_pts.get(side).cloned().unwrap_or_default();
        if pts.is_empty() {
            return json!({"available": false});
        }
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for p in &pts {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
        }
        json!({
            "available": true,
            "bounds_mm": {"min": round_vec2(mn), "max": round_vec2(mx)},
            "size_mm": round_vec2([mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]]),
            "vertex_count": pts.len(),
        })
    };

    let joint_frames: Vec<Value> = fitted
        .joints
        .iter()
        .map(|j| {
            let head_mm = canonical_point_to_assetgen_mm(j.bind_head);
            let tail_mm = canonical_point_to_assetgen_mm(j.bind_tail);
            let axes = [
                canonical_dir_to_assetgen(j.bind_rotation * DVec3::X),
                canonical_dir_to_assetgen(j.bind_rotation * DVec3::Y),
                canonical_dir_to_assetgen(j.bind_rotation * DVec3::Z),
            ];
            let mut world_cols = Vec::with_capacity(16);
            let cols = crate::rig::mat4_to_cols_f32(j.bind_world);
            world_cols.extend_from_slice(&cols);
            json!({
                "index": j.index,
                "name": j.name,
                "parent": j.parent_index.map(|p| fitted.joints[p].name.clone()),
                "role": j.role,
                "semantic_alias": j.semantic_alias,
                "weighted": j.weighted,
                "deform": j.deform,
                "leaf_marker": j.leaf_marker,
                "mirror": j.mirror,
                "head_mm": round_vec2(head_mm),
                "tail_mm": round_vec2(tail_mm),
                "length_mm": round2(j.length * 1000.0),
                "head_canonical_m": [j.bind_head.x, j.bind_head.y, j.bind_head.z],
                "tail_canonical_m": [j.bind_tail.x, j.bind_tail.y, j.bind_tail.z],
                "orientation_quat_xyzw": [j.bind_rotation.x, j.bind_rotation.y, j.bind_rotation.z, j.bind_rotation.w],
                "axes_columns_mm_frame": axes,
                "bind_world_canonical_m_col_major": world_cols,
            })
        })
        .collect();

    let mut limb_contours = BTreeMap::new();
    for (name, limb) in &measurements.limbs {
        let rows: Vec<Value> = limb
            .rows
            .iter()
            .map(|r| {
                json!({
                    "t": r.t,
                    "y_local_mm": r.y_local,
                    "rx_mm": r.rx,
                    "front_mm": r.front,
                    "back_mm": r.back,
                    "center_z_mm": r.center_z,
                    "center_x_mm": r.center_x,
                    "power": r.power,
                    "sample_count": r.n,
                    "points_mm": section_ring_points_limb(limb, r, 12),
                })
            })
            .collect();
        limb_contours.insert(name.clone(), rows);
    }

    let detail_config: BTreeMap<String, f64> =
        config.detail.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let sockets: BTreeMap<String, MeasurementSocket> = measurements.sockets.clone();
    let rigid_identity_hash = sha256_hex(
        format!(
            "{}|{}|{}|{}|{}",
            pack.asset_pack,
            pack.topology_sha256,
            pack.rig.spec.rig_id,
            pack.rig.spec_sha256,
            pack.rig.weights_gz_sha256
        )
        .as_bytes(),
    );
    Ok(json!({
        "schema": ANATOMY_SCHEMA,
        "schema_version": ANATOMY_SCHEMA_VERSION,
        "generated_by": "las-character-studio equipment-studio anatomy export v1",
        "units": "mm",
        "coordinate_systems": {
            "anatomical_measurements": {
                "units": "mm",
                "axes": {"up": "+Y", "front": "+Z", "left": "+X"},
                "note": "Asset Generator construction frame used by all recipe fitting ops and anatomical measurements."
            },
            "studio_canonical": {
                "units": "m",
                "axes": {"right": "+X", "forward": "+Y", "up": "+Z"},
                "note": "Character Studio LAS66 body/rig canonical frame."
            },
            "gltf_export": {
                "units": "m",
                "axes": {"right": "+X", "up": "+Y", "front": "+Z"},
                "note": "Derived GLB frame; canonical -> glTF is (-x, z, y)."
            },
            "conversions": {
                "assetgen_mm_to_canonical_m": "canonical = [-x/1000, z/1000, y/1000]",
                "canonical_m_to_assetgen_mm": "assetgen = [-x*1000, z*1000, y*1000]",
                "canonical_m_to_gltf_m": "gltf = [-x, z, y]",
                "assetgen_mm_to_gltf_m": "gltf = [x/1000, y/1000, z/1000]"
            }
        },
        "identity": {
            "asset_pack": pack.asset_pack,
            "asset_label": pack.asset_label,
            "topology_sha256": pack.topology_sha256,
            "rig_id": pack.rig.spec.rig_id,
            "rig_name": pack.rig.spec.name,
            "rig_schema_version": pack.rig.spec.schema_version,
            "joint_count": pack.rig.spec.joints.len(),
            "weighted_joint_count": pack.rig.spec.joints.iter().filter(|j| j.weighted).count(),
            "rig_spec_sha256": pack.rig.spec_sha256,
            "rig_weights_gz_sha256": pack.rig.weights_gz_sha256,
            "rig_weights_source_fbx_sha256": pack.rig.weights_source_fbx_sha256,
            "rig_identity_hash": rigid_identity_hash,
            "measurement_schema_version": measurements.schema_version,
            "measurement_contract_id": measurements.id,
            "measurement_source": measurements.source,
            "measurement_source_body_sha256": measurements.source_body_sha256,
            "config_hash": config_hash,
            "config_sha256": sha256_hex(raw_config_text.as_bytes()),
            "body_hash": body_hash,
            "body_hash_definition": "SHA-256 over asset pack id, topology hash and evaluated unposed canonical base position bytes",
            "character_name": config.name,
            "source_label": config.preset.clone().unwrap_or_else(|| config.name.clone()),
        },
        "character_config": {
            "schema_version": config.schema_version,
            "name": config.name,
            "preset": config.preset,
            "asset_pack": config.asset_pack,
            "topology_sha256": config.topology_sha256,
            "macro_profile": config.macro_profile,
            "detail": detail_config,
            "materials": config.materials,
            "ignored_parts": ignored_parts,
            "rig_config_preserved": rig_config_preserved,
            "rig_config_joint_pose_count": config.rig.as_ref().and_then(|r| r.get("pose")).and_then(Value::as_object).map(|m| m.len()).unwrap_or(0),
            "unposed_body": "Anatomy and fitting evaluate the selected character state with optional parts ignored and without applying rig pose; animation clips are applied afterward.",
        },
        "body_dimensions": {
            "units": "mm",
            "bounds_mm": {"min": round_vec2(min), "max": round_vec2(max)},
            "size_mm": round_vec2([max[0] - min[0], max[1] - min[1], max[2] - min[2]]),
            "height_mm": round2(height),
            "ground_y_mm": round2(min[1]),
            "head_top_y_mm": round2(max[1]),
            "shoulder_width_mm": round2(shoulder_width),
            "hip_width_mm": round2(hips_row.rx * 2.0),
            "waist_width_mm": round2(waist_row.rx * 2.0),
            "bust_depth_mm": round2(bust_row.front + bust_row.back),
            "evaluated_skin_vertex_count": skin_seen.len(),
            "render_vertex_count": pack.render.render_to_canonical.len(),
        },
        "torso": {
            "sections": torso_rows,
            "landmarks": {
                "shoulders": named_torso_landmark(torso_rows, shoulders_row, "torso section at the average LeftArm/RightArm joint height"),
                "bust": named_torso_landmark(torso_rows, bust_row, "maximum front extent torso section in y 1150..1380 mm"),
                "underbust": named_torso_landmark(torso_rows, underbust_row, "torso section at bust.y - 55 mm"),
                "waist": named_torso_landmark(torso_rows, waist_row, "minimum rx torso section in y 1010..1210 mm"),
                "abdomen": named_torso_landmark(torso_rows, abdomen_row, "midpoint torso section between waist and hips"),
                "hips": named_torso_landmark(torso_rows, hips_row, "maximum rx torso section in y 820..1050 mm"),
            },
            "torso_sample_points_mm": measurements.torso_points_mm,
        },
        "neck_head_ears": {
            "neck_joint_mm": measurements.joints.get("mixamorig:Neck"),
            "head_joint_mm": measurements.joints.get("mixamorig:Head"),
            "head_top_joint_mm": measurements.joints.get("mixamorig:HeadTop_End"),
            "head_sections": head_rows,
            "head_landmarks": {
                "head_base": landmark_map.get("head_base"),
                "head_top": landmark_map.get("head_top"),
                "neck": landmark_map.get("neck"),
                "jaw": landmark_map.get("joint-jaw"),
                "eye_L": landmark_map.get("eye_L"),
                "eye_R": landmark_map.get("eye_R"),
            },
            "ears": {
                "left": ear_side(1.0),
                "right": ear_side(-1.0),
                "elf_ear_point_detail": {
                    "left": config.detail.get("custom/elf-ear-point:left"),
                    "right": config.detail.get("custom/elf-ear-point:right"),
                },
                "note": "Ear landmarks are conservative surface measurements from the evaluated head mesh; separate ear geometry is not part of the hm08 base body."
            },
        },
        "arms": {
            "upper_arm_L": measurements.limbs.get("upper_arm_L").map(limb_json),
            "upper_arm_R": measurements.limbs.get("upper_arm_R").map(limb_json),
            "forearm_L": measurements.limbs.get("forearm_L").map(limb_json),
            "forearm_R": measurements.limbs.get("forearm_R").map(limb_json),
            "wrist_L": {"joint_mm": measurements.joints.get("mixamorig:LeftHand"), "landmark_mm": landmark_map.get("wrist_L")},
            "wrist_R": {"joint_mm": measurements.joints.get("mixamorig:RightHand"), "landmark_mm": landmark_map.get("wrist_R")},
            "hand_L": {"joint_mm": measurements.joints.get("mixamorig:LeftHand"), "bounds": hand_bounds("L"), "finger_landmarks": fingers.iter().filter(|(k, _)| k.contains("-l-finger") || k.contains("_L")).collect::<BTreeMap<_, _>>()},
            "hand_R": {"joint_mm": measurements.joints.get("mixamorig:RightHand"), "bounds": hand_bounds("R"), "finger_landmarks": fingers.iter().filter(|(k, _)| k.contains("-r-finger") || k.contains("_R")).collect::<BTreeMap<_, _>>()},
            "finger_joint_chains": finger_joint_chains,
            "wrist_hand_finger_landmarks": fingers,
        },
        "legs": {
            "thigh_L": measurements.limbs.get("thigh_L").map(limb_json),
            "thigh_R": measurements.limbs.get("thigh_R").map(limb_json),
            "shin_L": measurements.limbs.get("shin_L").map(limb_json),
            "shin_R": measurements.limbs.get("shin_R").map(limb_json),
            "knee_L": {"joint_mm": measurements.joints.get("mixamorig:LeftLeg"), "landmark_mm": landmark_map.get("knee_L")},
            "knee_R": {"joint_mm": measurements.joints.get("mixamorig:RightLeg"), "landmark_mm": landmark_map.get("knee_R")},
            "ankle_L": {"joint_mm": measurements.joints.get("mixamorig:LeftFoot"), "landmark_mm": landmark_map.get("ankle_L")},
            "ankle_R": {"joint_mm": measurements.joints.get("mixamorig:RightFoot"), "landmark_mm": landmark_map.get("ankle_R")},
            "foot_L": measurements.limbs.get("foot_L").map(limb_json),
            "foot_R": measurements.limbs.get("foot_R").map(limb_json),
            "foot_sole_landmarks": foot_sole,
            "toe_foot_landmarks": toes,
        },
        "joints": {
            "positions_mm": measurements.joints,
            "roles": measurements.joint_roles,
            "frames": joint_frames,
            "sockets": sockets,
        },
        "surface_landmarks": surface_landmarks,
        "sampled_contours": {
            "torso": torso_contours,
            "head": head_contours,
            "limbs": limb_contours,
            "torso_surface_points_mm": measurements.torso_points_mm,
        },
        "authoritative_runtime": {
            "body_mesh": "The evaluated hm08/selected character body mesh in Character Studio remains authoritative for live collision/fit diagnostics; this JSON is the versioned authoring/reference summary.",
            "recipe_schema": "Asset Generator schema v1 via /api/asset-generator/schema",
            "measurements_contract": measurements,
        },
        "limitations": [
            "Anatomical export is a derived measurement summary of the selected evaluated body; it does not replace the evaluated body mesh for collision tests.",
            "Ear landmarks are surface estimates; hm08 is a human base mesh with custom ear detail parameters, not a separate ear topology.",
            "Hand/finger and foot helper-cube landmarks come from canonical hm08 joint-helper groups; they are anatomical references, not additional deform bones."
        ]
    }))
}

pub fn anatomy_schema_json() -> Value {
    json!({
        "schema": ANATOMY_SCHEMA,
        "schema_version": ANATOMY_SCHEMA_VERSION,
        "title": "Equipment Studio Anatomical Export v1",
        "units": "mm",
        "coordinates": {
            "anatomical_measurements": "+X anatomical left, +Y up, +Z front (assetgen construction frame)",
            "studio_canonical": "+X right, +Y forward, +Z up (metres)",
            "gltf": "+X right, +Y up, +Z forward (metres)"
        },
        "required_top_level": [
            "schema", "schema_version", "units", "coordinate_systems", "identity",
            "character_config", "body_dimensions", "torso", "neck_head_ears",
            "arms", "legs", "joints", "surface_landmarks", "sampled_contours",
            "authoritative_runtime", "limitations"
        ],
        "identity_fields": [
            "asset_pack", "topology_sha256", "rig_id", "joint_count",
            "rig_identity_hash", "config_hash", "body_hash",
            "measurement_contract_id", "measurement_source"
        ],
        "section_notes": {
            "torso.landmarks": "shoulders, bust, underbust, waist, abdomen and hips section metrics plus sampled 16-point rings",
            "neck_head_ears": "head sections, head/neck landmarks, conservative ear surface landmarks and preserved elf-ear detail controls",
            "arms": "upper arm/forearm limb rows, wrist/hand landmarks, finger helper landmarks and canonical finger joint chains",
            "legs": "thigh/shin/foot rows, knee/ankle landmarks, toe helper landmarks and sole contour",
            "joints": "joint positions in mm, role map, fitted joint frames (head/tail/orientation/axes/bind_world) and nondeforming sockets",
            "surface_landmarks": "canonical hm08 helper-group landmarks converted to mm construction frame",
            "sampled_contours": "16-point torso/head rings and 12-point limb rings for offline authoring",
            "authoritative_runtime": "embedded measurement contract plus note that evaluated body mesh stays authoritative for live diagnostics"
        },
        "docs": "docs/equipment-studio-anatomy-v1.md",
        "example_path": "art/lab/character-studio/out/equipment_studio/examples/anatomical_export.dark_elf_female.json",
        "generated_by": "GET /api/equipment-studio/anatomy"
    })
}

// ---------------------------------------------------------------------------
// Piece compilation + preview
// ---------------------------------------------------------------------------

fn map_recipe_material_key(slot: &str, material: &str) -> String {
    format!("piece.{slot}:{material}")
}

fn effective_extra_material(base: &ExtraMaterial, ov: Option<&MaterialOverride>) -> ExtraMaterial {
    let mut m = base.clone();
    if let Some(ov) = ov {
        if let Some(c) = ov.color {
            m.color = c;
        }
        if let Some(metal) = ov.metallic {
            m.metallic = metal;
        }
        if let Some(rough) = ov.roughness {
            m.roughness = rough;
        }
        if ov.metallic.is_some() || ov.roughness.is_some() {
            // Factor overrides replace the packed ORM map so the independent
            // metallic/roughness controls are honoured in preview and GLB.
            m.metallic_roughness_png = None;
        }
    }
    m
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FitLayer {
    Torso(Layer),
    Lower(LowerLayer),
    Arm(ArmLayer),
}

impl FitLayer {
    fn same_region(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Torso(_), Self::Torso(_))
                | (Self::Lower(_), Self::Lower(_))
                | (Self::Arm(_), Self::Arm(_))
        )
    }
}

fn pattern_layer(record: &PieceRecord) -> Result<Option<FitLayer>> {
    let raw: Value = serde_json::from_str(&record.recipe_text)?;
    let (resolved, _) = las_assetgen::recipe::resolve_recipe_value(&raw)?;
    let mut layer = None;
    let mut segmented = false;
    for c in resolved.components.into_iter().filter(|c| c.enabled) {
        let (next, section) = match c.geometry {
            las_assetgen::recipe::GeometrySpec::TailoredTorso(spec) => {
                (FitLayer::Torso(spec.layer), spec.plate_section.is_some())
            }
            las_assetgen::recipe::GeometrySpec::TailoredLower(spec) => {
                (FitLayer::Lower(spec.layer), false)
            }
            las_assetgen::recipe::GeometrySpec::TailoredArm(spec) => {
                (FitLayer::Arm(spec.layer), false)
            }
            _ => continue,
        };
        ensure!(
            layer.is_none() || (segmented && section),
            "use one tailored pattern or distinct plate sections per equipment piece"
        );
        segmented = section;
        layer = Some(next);
    }
    Ok(layer)
}

pub(crate) fn pattern_mesh(cp: &CompiledPiece) -> Result<&las_assetgen::mesh::RenderMesh> {
    let component = cp
        .output
        .components
        .iter()
        .find(|c| {
            matches!(
                c.geometry_type.as_str(),
                "tailored_torso" | "tailored_lower" | "tailored_arm"
            )
        })
        .context("missing tailored component")?;
    Ok(&cp
        .output
        .meshes
        .iter()
        .find(|m| m.component_id == component.id)
        .context("missing tailored mesh")?
        .mesh)
}

// Stage the complete change before touching the live session. A changed layer
// invalidates just the active outer pattern suffix; labels are display-only.
fn stage_fit(
    character: &CharacterData,
    records: &[PieceRecord],
    previous: &BTreeMap<String, CompiledPiece>,
    changed: Option<(&str, Option<FitLayer>)>,
) -> Result<BTreeMap<String, CompiledPiece>> {
    let mut layers = BTreeMap::new();
    let mut staged = BTreeMap::new();
    let mut invalidated = BTreeSet::new();
    invalidated.extend(changed.and_then(|(_, old)| old));
    for r in records {
        if crate::rigid_armor::is_plate(r)? {
            continue;
        }
        let layer = pattern_layer(r)?;
        let dirty = changed.is_none_or(|(slot, _)| slot == r.slot);
        if let Some(l) = layer.filter(|_| r.equipped) {
            ensure!(
                layers.insert(l, r).is_none(),
                "duplicate equipped tailored layer {l:?}"
            );
            if dirty {
                invalidated.insert(l);
            }
        } else if dirty {
            let cp = compile_piece(character, r, None)
                .with_context(|| format!("compile slot '{}'", r.slot))?;
            staged.insert(r.slot.clone(), cp);
        }
    }
    for (&layer, &record) in &layers {
        if changed.is_none()
            || invalidated
                .iter()
                .any(|&l| layer.same_region(l) && layer >= l)
        {
            let inner = layers
                .range(..layer)
                .filter(|(l, _)| layer.same_region(**l))
                .map(|(_, r)| r.slot.as_str())
                .map(|s| {
                    staged
                        .get(s)
                        .or_else(|| previous.get(s))
                        .context("missing fitted underlayer")
                        .and_then(pattern_mesh)
                })
                .collect::<Result<Vec<_>>>()?;
            let under = layers
                .range(..layer)
                .rfind(|(l, _)| layer.same_region(**l))
                .and_then(|(_, r)| staged.get(&r.slot).or_else(|| previous.get(&r.slot)));
            let cp = compile_piece(character, record, under)
                .with_context(|| format!("fit {layer:?} slot '{}'", record.slot))?;
            // The generator has already checked the adjacent layer.
            for m in inner.iter().rev().skip(1) {
                for component in cp
                    .output
                    .components
                    .iter()
                    .filter(|c| c.geometry_type == "tailored_torso")
                {
                    let upper = cp
                        .output
                        .meshes
                        .iter()
                        .find(|g| g.component_id == component.id)
                        .context("missing torso mesh")?;
                    las_assetgen::tailoring::check_layers(m, &upper.mesh, upper.plate_section)?;
                }
            }
            staged.insert(record.slot.clone(), cp);
        }
    }
    crate::rigid_armor::refit_plates(
        character,
        records,
        previous,
        changed.map(|c| c.0),
        &mut staged,
    )?;
    // At the waist the trouser top sits inside the shirt. Neither pattern
    // drives the other, but edits must preserve the overlap without crossing.
    if let Some(legs) = layers.get(&FitLayer::Lower(LowerLayer::Trousers)) {
        let fitted = |r: &PieceRecord| {
            staged
                .get(&r.slot)
                .or_else(|| previous.get(&r.slot))
                .context("missing fitted piece")
        };
        let pants = pattern_mesh(fitted(legs)?)?;
        for (&layer, &r) in &layers {
            if matches!(layer, FitLayer::Torso(_))
                && (staged.contains_key(&legs.slot) || staged.contains_key(&r.slot))
            {
                if matches!(layer,FitLayer::Torso(l) if !l.rigid()) {
                    let shirt = pattern_mesh(fitted(r)?)?;
                    // Outer hems slope a little. Test above the whole opening.
                    ensure!(shirt.verts.len() > SIDES, "missing shirt hem");
                    let hem = shirt.verts[..SIDES]
                        .iter()
                        .map(|p| p[1])
                        .fold(f64::NEG_INFINITY, f64::max);
                    let mut overlap = pants.verts.iter().filter(|p| p[1] > hem).peekable();
                    ensure!(
                        overlap.peek().is_some()
                            && overlap.all(|&p| las_assetgen::tailoring::enclosed(shirt, p)),
                        "trouser waist must fit inside {}",
                        shirt.name
                    );
                }
                for g in &fitted(r)?.output.meshes {
                    ensure!(
                        las_assetgen::report::count_triangle_intersections(
                            &pants.verts,
                            &pants.faces,
                            &g.mesh.verts,
                            &g.mesh.faces,
                            1
                        ) == (0, false),
                        "trousers intersect {} at rest",
                        g.name
                    );
                }
            }
        }
    }
    Ok(staged)
}

fn compile_piece(
    character: &CharacterData,
    record: &PieceRecord,
    inner_piece: Option<&CompiledPiece>,
) -> Result<CompiledPiece> {
    compile_piece_within(character, record, inner_piece, None)
}

pub(crate) fn compile_piece_within(
    character: &CharacterData,
    record: &PieceRecord,
    inner_piece: Option<&CompiledPiece>,
    world: Option<&las_assetgen::rigid_armor::FitWorld>,
) -> Result<CompiledPiece> {
    let inner = inner_piece.map(pattern_mesh).transpose()?;
    let raw: Value =
        serde_json::from_str(&record.recipe_text).context("recipe text is not valid JSON")?;
    let checked = las_assetgen::diagnostics::validate_within(
        &raw,
        &character.measurements,
        Some(&character.body_surface),
        Some(&record.recipe_text),
        false,
        inner,
        world,
    );
    if !checked.0.ok {
        bail!(
            "recipe validation failed at phase {:?}: {}",
            checked.0.category,
            serde_json::to_string(&checked.0.diagnostics).unwrap_or_else(|_| "[]".into())
        );
    }
    let mut output = checked.1.context("validated recipe produced no geometry")?;
    ensure!(
        output.validation.ok,
        "generated mesh diagnostics failed: {:?}",
        output.validation.warnings
    );
    let rig = output.rig.as_ref().with_context(|| {
        format!(
            "recipe '{}' is a static model without an equipment_rig, so it cannot follow a character. Add equipment_rig and bind its components, or start from a tailored or fitted_plate recipe (did not export las_equipment_rig_v1)",
            record.recipe_id
        )
    })?;
    ensure!(
        rig.contract == "las_equipment_rig_v1",
        "recipe '{}' uses unsupported equipment rig contract '{}'",
        record.recipe_id,
        rig.contract
    );
    ensure!(
        rig.canonical_joint_count == 66,
        "recipe '{}' canonical joint count {} != LAS66 66",
        record.recipe_id,
        rig.canonical_joint_count
    );
    // Build mapping from recipe rig joint index -> canonical LAS66 joint index.
    // Canonical joints map directly. Auxiliary chain joints (if present) are
    // conservatively remapped to their nearest canonical ancestor for preview
    // and GLB skinning; this unsupported auxiliary deformation is reported.
    let recipe_joint_parent: BTreeMap<&str, Option<&str>> = rig
        .joints
        .iter()
        .map(|j| (j.name.as_str(), j.parent.as_deref()))
        .collect();
    let mut joint_map: Vec<Option<usize>> = Vec::with_capacity(rig.joints.len());
    let mut auxiliary_remapped = Vec::new();
    for j in &rig.joints {
        if let Some(ci) = character_rig_joint_index(character, &j.name) {
            joint_map.push(Some(ci));
            continue;
        }
        let mut cur = j.parent.as_deref();
        let mut found = None;
        let mut hops = 0;
        while let Some(name) = cur {
            if let Some(ci) = character_rig_joint_index(character, name) {
                found = Some(ci);
                break;
            }
            cur = recipe_joint_parent.get(name).copied().flatten();
            hops += 1;
            if hops > 16 {
                break;
            }
        }
        match found {
            Some(ci) => {
                auxiliary_remapped.push(format!(
                    "{} -> {}",
                    j.name,
                    character
                        .rig_joint_names
                        .get(ci)
                        .cloned()
                        .unwrap_or_else(|| format!("#{ci}"))
                ));
                joint_map.push(Some(ci));
            }
            None => bail!(
                "recipe '{}' references joint '{}' that has no canonical LAS66 ancestor",
                record.recipe_id,
                j.name
            ),
        }
    }
    let motion_fit = crate::motion_fit::fit_piece(
        character,
        &raw,
        &mut output.meshes,
        rig,
        &joint_map,
        inner_piece,
    )?;
    crate::motion_fit::refresh_validation(
        &mut output.validation,
        &mut output.components,
        &output.meshes,
    );
    let mut extra_meshes = Vec::new();
    let mut used_mesh_names = BTreeSet::new();
    let mut weight_validation_ok = true;
    let mut max_influences = 0usize;
    let mut max_weight_error = 0.0_f64;
    let mut mesh_weight_reports = Vec::new();
    let mut material_names_used = BTreeSet::new();
    let recipe_components: Vec<Value> = raw
        .get("components")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let component_layer: BTreeMap<String, (String, String, String)> = recipe_components
        .iter()
        .filter_map(|c| {
            let id = c.get("id")?.as_str()?.to_string();
            let anchor = c.get("anchor").cloned().unwrap_or_else(|| json!({}));
            let layer = anchor
                .get("layer")
                .and_then(Value::as_str)
                .unwrap_or("unspecified")
                .to_string();
            let region = anchor
                .get("region")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let geom = c
                .get("geometry")
                .and_then(|g| g.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some((id, (layer, region, geom)))
        })
        .collect();
    for gm in &output.meshes {
        let mw = rig.mesh_weights.get(&gm.name).with_context(|| {
            format!(
                "recipe '{}' mesh '{}' has no exported skin weights",
                record.recipe_id, gm.name
            )
        })?;
        ensure!(
            mw.joints.len() == gm.mesh.verts.len() && mw.weights.len() == gm.mesh.verts.len(),
            "recipe '{}' mesh '{}' weight count mismatch",
            record.recipe_id,
            gm.name
        );
        let mesh_name = format!("{}.{}.{}", record.slot, output.id, gm.name);
        ensure!(
            used_mesh_names.insert(mesh_name.clone()),
            "duplicate generated mesh name '{mesh_name}'"
        );
        let mut positions = Vec::with_capacity(gm.mesh.verts.len());
        let mut normals = Vec::with_capacity(gm.mesh.verts.len());
        let mut weights = Vec::with_capacity(gm.mesh.verts.len());
        let mut mesh_min = [f64::INFINITY; 3];
        let mut mesh_max = [f64::NEG_INFINITY; 3];
        for vi in 0..gm.mesh.verts.len() {
            let p = gm.mesh.verts[vi];
            for k in 0..3 {
                mesh_min[k] = mesh_min[k].min(p[k]);
                mesh_max[k] = mesh_max[k].max(p[k]);
            }
            positions.push([
                (-p[0] * 0.001) as f32,
                (p[2] * 0.001) as f32,
                (p[1] * 0.001) as f32,
            ]);
            let n = gm.mesh.normals[vi];
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            normals.push([(-n[0] / nl) as f32, (n[2] / nl) as f32, (n[1] / nl) as f32]);
            let mut merged: BTreeMap<usize, f64> = BTreeMap::new();
            for k in 0..4 {
                let w = mw.weights[vi][k] as f64;
                if w <= 1e-9 {
                    continue;
                }
                let rj = mw.joints[vi][k] as usize;
                let Some(Some(ci)) = joint_map.get(rj) else {
                    bail!(
                        "recipe '{}' mesh '{}' references unknown recipe joint index {}",
                        record.recipe_id,
                        gm.name,
                        rj
                    );
                };
                *merged.entry(*ci).or_insert(0.0) += w;
            }
            let sum: f64 = merged.values().sum();
            let mut entries: Vec<(u16, f32)> = merged
                .into_iter()
                .map(|(j, w)| (j as u16, (w / sum.max(1e-12)) as f32))
                .collect();
            entries.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            entries.truncate(4);
            let norm: f64 = entries.iter().map(|(_, w)| *w as f64).sum();
            if entries.is_empty() || entries.len() > 4 || (norm - 1.0).abs() > 1e-3 || sum <= 1e-9 {
                weight_validation_ok = false;
            }
            max_weight_error = max_weight_error.max((norm - 1.0).abs());
            max_influences = max_influences.max(entries.len());
            for (_, w) in &mut entries {
                *w /= norm as f32;
            }
            weights.push(entries);
        }
        let mat_def = output.materials.get(&gm.material).with_context(|| {
            format!(
                "recipe '{}' missing material '{}'",
                record.recipe_id, gm.material
            )
        })?;
        material_names_used.insert(gm.material.clone());
        let material_key = map_recipe_material_key(&record.slot, &gm.material);
        let layer_info = component_layer.get(&gm.component_id).cloned();
        let component = output.components.iter().find(|c| c.id == gm.component_id);
        let geom_type = component
            .map(|c| c.geometry_type.as_str())
            .unwrap_or_default();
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
        mesh_weight_reports.push(json!({
            "mesh": gm.name,
            "component_id": gm.component_id,
            "vertices": gm.mesh.verts.len(),
            "triangles": gm.mesh.faces.len(),
            "max_influences": entries_len_max(&weights),
            "bounds_mm": {"min": round_vec2(mesh_min), "max": round_vec2(mesh_max)},
            "recipe_rig_mode": recipe_components.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(gm.component_id.as_str())).and_then(|c| c.get("rig")).and_then(|r| r.get("mode")).and_then(Value::as_str),
        }));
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
                "recipe_sha256": record.recipe_sha256,
                "slot": record.slot,
                "category": output.category,
                "layer": layer_info.as_ref().map(|l| l.0.clone()),
                "region": layer_info.as_ref().map(|l| l.1.clone()),
                "component_id": gm.component_id,
                "component_geometry": geom_type,
                "physical_layer": component.and_then(|c| c.body_aware.as_ref()).and_then(|info|info.get("layer")),
                "plate_section": gm.plate_section,
                "source_mesh_name": gm.name,
                "material": gm.material,
                "material_name": gm.material,
                "dye_channel": mat_def.dye_channel,
                "triangle_count": gm.mesh.faces.len(),
                "vertex_count": gm.mesh.verts.len(),
            }),
        });
    }
    let mut base_materials = BTreeMap::new();
    for mat_name in material_names_used {
        let mat_def = output.materials.get(&mat_name).with_context(|| {
            format!(
                "recipe '{}' missing material '{mat_name}'",
                record.recipe_id
            )
        })?;
        let mut base_png = None;
        let mut normal_png = None;
        let mut orm_png = None;
        if let Some(set_name) = mat_def.texture_set.as_deref() {
            let set = output.texture_sets.get(set_name).with_context(|| {
                format!(
                    "recipe '{}' material '{}' references missing texture_set '{}'",
                    record.recipe_id, mat_name, set_name
                )
            })?;
            base_png = Some(set.base_color.png.clone());
            normal_png = Some(set.normal.png.clone());
            orm_png = Some(set.metallic_roughness.png.clone());
        }
        let material_key = map_recipe_material_key(&record.slot, &mat_name);
        base_materials.insert(
            material_key,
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
    let mut component_reports = Vec::new();
    for comp in &output.components {
        let layer_info = component_layer.get(&comp.id).cloned();
        component_reports.push(json!({
            "id": comp.id,
            "geometry_type": comp.geometry_type,
            "material": comp.material,
            "layer": layer_info.as_ref().map(|l| l.0.clone()),
            "region": layer_info.as_ref().map(|l| l.1.clone()),
            "anchor": comp.anchor,
            "triangles": comp.triangles,
            "vertices": comp.vertices,
            "bounds_mm": comp.bounds_mm,
            "meshes": comp.meshes,
            "tags": comp.tags,
            "mirrored_from": comp.mirrored_from,
            "warnings": comp.warnings,
            "body_aware": comp.body_aware,
            "fitting": comp.fitting,
        }));
    }
    let layer_names: BTreeSet<String> = component_reports
        .iter()
        .filter_map(|c| c["layer"].as_str().map(str::to_string))
        .collect();
    let mut layers: Vec<Value> = Vec::new();
    for layer in layer_names {
        let comps: Vec<&Value> = component_reports
            .iter()
            .filter(|c| c["layer"].as_str() == Some(layer.as_str()))
            .collect();
        layers.push(json!({
            "layer": layer,
            "components": comps.len(),
            "geometry_types": comps.iter().filter_map(|c| c["geometry_type"].as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>(),
            "envelope_supported": comps.iter().any(|c| c["geometry_type"].as_str().is_some_and(|g| g.contains("shell") || g.contains("loft") || matches!(g,"tailored_torso"|"tailored_lower"|"tailored_arm"|"fitted_plate"))),
            "components_detail": comps,
        }));
    }
    let mut attachment_socket_checks = Vec::new();
    for sock in &rig.attachment_sockets {
        let measured = sock
            .socket
            .as_deref()
            .and_then(|name| character.measurements.sockets.get(name));
        let mut max_delta_mm = 0.0_f64;
        if let Some(measured) = measured {
            for k in 0..3 {
                max_delta_mm = max_delta_mm.max((sock.rest_mm[k] - measured.position_mm[k]).abs());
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
    let modes: BTreeMap<String, usize> =
        rig.component_rigs.iter().fold(BTreeMap::new(), |mut m, c| {
            *m.entry(c.mode.clone()).or_insert(0) += 1;
            m
        });
    let bounds_mm = output.validation.bounds_mm;
    let validation = json!({
        "ok": output.validation.ok,
        "status": output.validation.status,
        "warnings": output.validation.warnings,
        "triangles": output.validation.total_triangles,
        "vertices": output.validation.total_vertices,
        "components": output.validation.components,
        "meshes": output.validation.meshes,
        "materials": output.validation.materials,
        "bounds_mm": bounds_mm,
        "degenerate_triangles": output.validation.total_degenerate_triangles,
        "nonmanifold_edges": output.validation.total_nonmanifold_edges,
        "boundary_edges": output.validation.total_boundary_edges,
        "winding_conflicts": output.validation.total_winding_conflicts,
        "uv_zero_area_triangles": output.validation.total_uv_zero_area_triangles,
        "nonfinite": output.validation.total_nonfinite,
        "gates": output.validation.gates,
        "diagnostics_phase": checked.0.category,
        "diagnostics": checked.0.diagnostics,
        "recipe_id": output.id,
        "recipe_revision": output.revision,
        "recipe_sha256": output.recipe_sha256,
        "source_recipe_sha256": record.recipe_sha256,
        "generator_version": output.generator_version,
        "texture_sets": output.texture_sets.values().map(|t| json!({
            "name": t.name,
            "pattern": t.pattern,
            "size": t.size,
            "repeat": t.repeat,
            "base_color_sha256": t.base_color_sha256,
            "normal_sha256": t.normal_sha256,
            "metallic_roughness_sha256": t.metallic_roughness_sha256,
        })).collect::<Vec<_>>(),
        "component_outputs": component_reports,
        "motion_fit": motion_fit,
        "body_context": output.metadata.get("body_context").cloned().unwrap_or(Value::Null),
        "fitting": output.metadata.get("fitting").cloned().unwrap_or(Value::Null),
        "inherited_body_weight_meshes": output.metadata.get("inherited_body_weight_meshes").cloned().unwrap_or(Value::Null),
    });
    let rigging = json!({
        "contract": rig.contract,
        "schema_version": rig.schema_version,
        "base_rig": rig.base_rig,
        "canonical_joint_count": rig.canonical_joint_count,
        "canonical_las66_joint_count": 66,
        "auxiliary_joint_count": rig.auxiliary_joint_count,
        "rig_modes": modes,
        "component_rigs": rig.component_rigs,
        "auxiliary_chains": rig.auxiliary_chains,
        "auxiliary_deformation_supported": false,
        "auxiliary_deformation_remapped_to_canonical_parent": auxiliary_remapped,
        "attachment_socket_checks": attachment_socket_checks,
        "mesh_weights": mesh_weight_reports,
        "all_weights_normalized_max4": weight_validation_ok,
        "max_influences": max_influences,
        "max_weight_sum_error": max_weight_error,
        "validation": rig.validation,
        "notes": if auxiliary_remapped.is_empty() {
            "Canonical LAS66 weights only; no auxiliary equipment joints in this recipe.".to_string()
        } else {
            "Recipe declares auxiliary equipment joints. Preview and GLB conservatively remap auxiliary joint weights to nearest canonical LAS66 parent; secondary auxiliary-chain deformation is unsupported and reported here.".to_string()
        }
    });
    let mut warnings = output.validation.warnings.clone();
    warnings.extend(crate::rigid_armor::stretch_warnings(&output));
    if !auxiliary_remapped.is_empty() {
        warnings.push(format!(
            "auxiliary joint deformation remapped to canonical parent ({} joints); not a full auxiliary-chain simulation",
            auxiliary_remapped.len()
        ));
    }
    Ok(CompiledPiece {
        slot: record.slot.clone(),
        recipe_id: output.id.clone(),
        raw_recipe: raw,
        output,
        extra_meshes,
        base_materials,
        layers,
        component_reports,
        bounds_mm,
        rigging,
        validation,
        auxiliary_remapped,
        warnings,
    })
}

fn entries_len_max(weights: &[Vec<(u16, f32)>]) -> usize {
    weights.iter().map(Vec::len).max().unwrap_or(0)
}

fn character_rig_joint_index(character: &CharacterData, name: &str) -> Option<usize> {
    // Canonical LAS66 joint order matches measurement joints order only by
    // coincidence; we resolve names against the fitted rig joints which are
    // in the same canonical order as the pack rig.
    character.rig_joint_names.iter().position(|n| n == name)
}

fn preview_material_json(key: &str, mat_name: &str, m: &ExtraMaterial) -> Value {
    let mut v = json!({
        "name": key,
        "material_name": mat_name,
        "key": key,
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
    v
}

fn piece_materials_for_record(
    compiled: &CompiledPiece,
    record: &PieceRecord,
) -> BTreeMap<String, ExtraMaterial> {
    let mut out = BTreeMap::new();
    for (key, base) in &compiled.base_materials {
        let mat_name = key.split_once(':').map(|(_, m)| m).unwrap_or(key.as_str());
        let ov = record.material_overrides.get(mat_name);
        out.insert(key.clone(), effective_extra_material(base, ov));
    }
    out
}

fn piece_preview_json(
    pack: &AssetPack,
    character: &CharacterData,
    record: &PieceRecord,
    compiled: &CompiledPiece,
) -> Value {
    let materials = piece_materials_for_record(compiled, record);
    let mut mat_json = BTreeMap::new();
    for (key, m) in &materials {
        let mat_name = key.split_once(':').map(|(_, x)| x).unwrap_or(key);
        mat_json.insert(key.clone(), preview_material_json(key, mat_name, m));
    }
    let mut meshes = Vec::new();
    if record.equipped {
        for extra in &compiled.extra_meshes {
            let (pos_g, nrm_g) =
                canonical_to_gltf_arrays(&extra.positions_canonical_m, &extra.normals_canonical);
            let mut flat_weights = Vec::with_capacity(extra.weights.len());
            for w in &extra.weights {
                flat_weights.push(top4(w));
            }
            let (ej, ew) = flatten_joints_weights(&flat_weights);
            meshes.push(json!({
                "name": extra.name,
                "kind": "equipment",
                "slot": record.slot,
                "recipe_id": record.recipe_id,
                "category": compiled.output.category,
                "layer": record.layer,
                "component_id": extra.extras.get("component_id"),
                "region": extra.extras.get("region"),
                "material": extra.material_name,
                "material_name": extra.extras.get("material_name"),
                "positions": pos_g,
                "normals": nrm_g,
                "uvs": extra.uvs.iter().flat_map(|uv| [uv[0], uv[1]]).collect::<Vec<f32>>(),
                "indices": extra.indices,
                "weights": {"joints": ej, "weights": ew},
                "hidden": record.hidden,
                "triangle_count": extra.indices.len() / 3,
            }));
        }
    }
    let focus = compiled.bounds_mm.map(|b| {
        let c = [
            (b[0] + b[3]) * 0.5 * 0.001,
            (b[1] + b[4]) * 0.5 * 0.001,
            (b[2] + b[5]) * 0.5 * 0.001,
        ];
        let radius = (((b[3] - b[0]).powi(2) + (b[4] - b[1]).powi(2) + (b[5] - b[2]).powi(2))
            .sqrt()
            * 0.5
            * 0.001)
            .max(0.12);
        json!({"target_gltf": c, "radius_m": round2(radius)})
    });
    let rest_pairs = if record.equipped {
        let (body_v, body_f) = canonical_body_mesh(pack, &character.base_positions);
        let (eq_v, eq_f) = mesh_arrays_canonical(&compiled.extra_meshes);
        let (count, capped) = count_intersections(&body_v, &body_f, &eq_v, &eq_f);
        json!({"body_equipment_triangle_intersection_pairs": count, "capped": capped})
    } else {
        json!({"body_equipment_triangle_intersection_pairs": null, "capped": false})
    };
    json!({
        "slot": record.slot,
        "name": record.name,
        "layer": record.layer,
        "attachment": record.attachment,
        "rigging_mode": record.rigging_mode,
        "recipe_id": record.recipe_id,
        "recipe_revision": record.recipe_revision,
        "recipe_sha256": record.recipe_sha256,
        "recipe_file": record.recipe_file,
        "equipped": record.equipped,
        "hidden": record.hidden,
        "material_overrides": record.material_overrides,
        "metadata": record.metadata,
        "validation": compiled.validation,
        "rigging": compiled.rigging,
        "layers": compiled.layers,
        "component_reports": compiled.component_reports,
        "bounds_mm": compiled.bounds_mm,
        "focus": focus,
        "materials": mat_json,
        "meshes": meshes,
        "rest_clearance": rest_pairs,
        "warnings": compiled.warnings,
        "auxiliary_deformation_unsupported": !compiled.auxiliary_remapped.is_empty(),
        "slot_compatibility_note": "Slot assignment is organizational and does not establish fit/rig compatibility; use per-piece validation, rigging, rest/pose clearance and visual checks.",
        "reproducibility": {
            "recipe_text": record.recipe_text,
            "recipe_sha256": record.recipe_sha256,
        }
    })
}

// ---------------------------------------------------------------------------
// Session lifecycle
// ---------------------------------------------------------------------------

impl EquipmentSession {
    pub fn default_for_pack(pack: &AssetPack, store_dir: PathBuf) -> Result<Self> {
        let mut session = Self::from_character(
            pack,
            OWNER_CHARACTER_TEXT,
            "bundled owner config (dark_elf_female.json)",
            store_dir,
        )?;
        for (slot, text) in default_outfit() {
            session
                .pieces
                .push(PieceRecord::from_recipe_text(slot, None, None, None, text)?);
        }
        session.compiled = stage_fit(&session.character, &session.pieces, &BTreeMap::new(), None)?;
        Ok(session)
    }

    pub fn from_character(
        pack: &AssetPack,
        raw_config_text: &str,
        source_label: &str,
        store_dir: PathBuf,
    ) -> Result<Self> {
        let character = build_character_data(pack, raw_config_text, source_label)?;
        Ok(Self {
            character,
            pieces: Vec::new(),
            compiled: BTreeMap::new(),
            store_dir,
            revision: 1,
        })
    }

    /// Pieces outside the fitted patterns keep whatever shape their recipe
    /// gives them. Name what each one cuts through at rest.
    pub fn note_contacts(&mut self) {
        const NOTE: &str = "not fitted: ";
        let fitted = |cp: &CompiledPiece| {
            cp.output.components.iter().any(|c| {
                c.geometry_type.starts_with("tailored_") || c.geometry_type == "fitted_plate"
            })
        };
        let worn: Vec<&str> = self
            .pieces
            .iter()
            .filter(|p| p.equipped)
            .map(|p| p.slot.as_str())
            .collect();
        let mut notes = BTreeMap::new();
        for (slot, cp) in self.compiled.iter().filter(|(_, cp)| !fitted(cp)) {
            let mut hits = Vec::new();
            if worn.contains(&slot.as_str()) {
                let mut against = |name: &str, verts: &[[f64; 3]], faces: &[[u32; 3]]| {
                    let pairs: usize = cp
                        .output
                        .meshes
                        .iter()
                        .map(|m| {
                            let m = &m.mesh;
                            las_assetgen::report::count_triangle_intersections(
                                verts, faces, &m.verts, &m.faces, 10_000,
                            )
                            .0
                        })
                        .sum();
                    if pairs > 0 {
                        hits.push(format!("{name} ({pairs} triangle pairs)"));
                    }
                };
                let body = &self.character.body_surface;
                against("the body", &body.positions_mm, &body.skin_faces);
                for other in worn.iter().filter(|o| *o != slot) {
                    for m in &self.compiled[*other].output.meshes {
                        against(&format!("'{other}'"), &m.mesh.verts, &m.mesh.faces);
                    }
                }
            }
            notes.insert(slot.clone(), hits);
        }
        for (slot, hits) in notes {
            let warnings = &mut self.compiled.get_mut(&slot).expect("listed").warnings;
            warnings.retain(|w| !w.starts_with(NOTE));
            if !hits.is_empty() {
                warnings.push(format!(
                    "{NOTE}'{slot}' cuts through {} at rest and is not refitted to the body or layers; use a tailored_torso, tailored_lower, tailored_arm or fitted_plate recipe",
                    hits.join(", ")
                ));
            }
        }
    }

    pub fn set_piece(&mut self, pack: &AssetPack, req: SetPieceRequest) -> Result<Value> {
        let slot = req.slot.trim().to_string();
        ensure!(!slot.is_empty(), "slot must not be empty");
        for ov in req.material_overrides.values() {
            ov.validate()?;
        }
        let mut record = PieceRecord::from_recipe_text(
            &slot,
            req.name.as_deref(),
            req.layer.as_deref(),
            req.recipe_file.as_deref(),
            &req.recipe_text,
        )?;
        record.equipped = req.equipped;
        record.hidden = req.hidden;
        record.material_overrides = req.material_overrides;
        record.metadata = json!({
            "authoritative": "editable Asset Generator JSON recipe",
            "derived_glb": true,
            "regeneration_scope": "selected piece and dependent fitted layers",
        });
        let mut records = self.pieces.clone();
        let mut old = None;
        if let Some(prev) = records.iter_mut().find(|p| p.slot == slot) {
            if prev.equipped {
                old = pattern_layer(prev)?;
            }
            *prev = record.clone();
        } else {
            records.push(record.clone());
        }
        let staged = stage_fit(
            &self.character,
            &records,
            &self.compiled,
            Some((&slot, old)),
        )?;
        let rebuilt: Vec<_> = staged.keys().cloned().collect();
        self.pieces = records;
        self.compiled.extend(staged);
        self.note_contacts();
        self.revision += 1;
        let cp = self.compiled.get(&slot).expect("inserted");
        let piece = piece_preview_json(pack, &self.character, &record, cp);
        Ok(json!({
            "ok": true,
            "scope": if rebuilt.len()>1 {"dependent_layers"} else {"single_piece"},
            "rebuilt_slots":rebuilt,
            "slot": slot,
            "piece": piece,
            "assembly_summary": self.assembly_summary(),
            "revision": self.revision,
        }))
    }

    pub fn set_piece_state(
        &mut self,
        pack: &AssetPack,
        req: SetPieceStateRequest,
    ) -> Result<Value> {
        let slot = req.slot.trim().to_string();
        let Some(idx) = self.pieces.iter().position(|p| p.slot == slot) else {
            bail!("slot '{slot}' does not exist");
        };
        let mut records = self.pieces.clone();
        if let Some(eq) = req.equipped {
            records[idx].equipped = eq;
        }
        if let Some(h) = req.hidden {
            records[idx].hidden = h;
        }
        if let Some(layer) = &req.layer {
            if !layer.trim().is_empty() {
                records[idx].layer = layer.trim().to_string();
            }
        }
        if let Some(overrides) = &req.material_overrides {
            for ov in overrides.values() {
                ov.validate()?;
            }
            records[idx].material_overrides = overrides.clone();
        }
        let mut rebuilt = Vec::new();
        let layer = pattern_layer(&records[idx])?;
        if records[idx].equipped != self.pieces[idx].equipped
            && (layer.is_some() || crate::rigid_armor::any_plates(&records)?)
        {
            let staged = stage_fit(
                &self.character,
                &records,
                &self.compiled,
                Some((&slot, layer)),
            )?;
            rebuilt.extend(staged.keys().cloned());
            self.compiled.extend(staged);
        }
        self.pieces = records;
        self.note_contacts();
        self.revision += 1;
        let record = self.pieces[idx].clone();
        let cp = self
            .compiled
            .get(&slot)
            .with_context(|| format!("compiled piece missing for slot '{slot}'"))?;
        let piece = piece_preview_json(pack, &self.character, &record, cp);
        Ok(json!({
            "ok": true,
            "scope": if rebuilt.is_empty() {"single_piece_state_only"} else {"dependent_layers"},
            "geometry_regenerated": !rebuilt.is_empty(),
            "rebuilt_slots":rebuilt,
            "slot": slot,
            "piece": piece,
            "assembly_summary": self.assembly_summary(),
            "revision": self.revision,
        }))
    }

    pub fn remove_piece(&mut self, slot: &str) -> Result<Value> {
        let slot = slot.trim();
        let Some(idx) = self.pieces.iter().position(|p| p.slot == slot) else {
            bail!("slot '{slot}' does not exist");
        };
        let mut records = self.pieces.clone();
        let old = records.remove(idx);
        let layer = if old.equipped {
            pattern_layer(&old)?
        } else {
            None
        };
        let staged = stage_fit(
            &self.character,
            &records,
            &self.compiled,
            Some((slot, layer)),
        )?;
        let rebuilt: Vec<_> = staged.keys().cloned().collect();
        self.pieces = records;
        self.compiled.extend(staged);
        self.compiled.remove(slot);
        self.note_contacts();
        self.revision += 1;
        Ok(json!({
            "ok": true,
            "removed_slot": slot,
            "rebuilt_slots":rebuilt,
            "assembly_summary": self.assembly_summary(),
            "revision": self.revision,
        }))
    }

    pub fn import_character(
        &mut self,
        pack: &AssetPack,
        raw_config_text: &str,
        source_label: &str,
    ) -> Result<Value> {
        ensure!(
            !raw_config_text.trim().is_empty(),
            "character config body is empty"
        );
        let new_character = build_character_data(pack, raw_config_text, source_label)?;
        let records = self.pieces.clone();
        let compiled = stage_fit(&new_character, &records, &BTreeMap::new(), None)
            .context("refit to imported character failed; previous session preserved")?;
        self.character = new_character;
        self.pieces = records;
        self.compiled = compiled;
        self.note_contacts();
        self.revision += 1;
        Ok(json!({
            "ok": true,
            "character": self.character_summary(),
            "assembly_summary": self.assembly_summary(),
            "ignored_parts": self.character.ignored_parts,
            "revision": self.revision,
        }))
    }

    pub fn character_summary(&self) -> Value {
        let ch = &self.character;
        json!({
            "name": ch.config.name,
            "preset": ch.config.preset,
            "source_label": ch.source_label,
            "asset_pack": ch.config.asset_pack,
            "topology_sha256": ch.config.topology_sha256,
            "config_hash": ch.config_hash,
            "config_sha256": ch.raw_config_sha256,
            "body_hash": ch.body_hash,
            "macros": ch.config.macro_profile,
            "detail": ch.config.detail,
            "materials": ch.config.materials,
            "ignored_parts": ch.ignored_parts,
            "rig_config_preserved": ch.rig_config_preserved,
            "measurement_source": ch.measurements.source,
            "measurement_metadata": ch.measurements.metadata(),
            "body_surface_context": ch.body_surface.metadata(),
            "body_dimensions": ch.anatomy.get("body_dimensions").cloned().unwrap_or(Value::Null),
            "torso_landmarks": ch.anatomy.pointer("/torso/landmarks").cloned().unwrap_or(Value::Null),
            "anatomy_identity": ch.anatomy.get("identity").cloned().unwrap_or(Value::Null),
            "skin_vertex_count": ch.measurements.torso_points_mm.len(),
            "clips": ch.clips.iter().map(|c| json!({"id": c.id, "label": c.label, "duration_s": c.duration_s, "looped": c.looped, "source": c.source})).collect::<Vec<_>>(),
        })
    }

    pub fn assembly_summary(&self) -> Value {
        let equipped: Vec<&PieceRecord> = self.pieces.iter().filter(|p| p.equipped).collect();
        let visible: Vec<&PieceRecord> = self
            .pieces
            .iter()
            .filter(|p| p.equipped && !p.hidden)
            .collect();
        let mut bounds: Option<[f64; 6]> = None;
        for p in &visible {
            if let Some(b) = self.compiled.get(&p.slot).and_then(|c| c.bounds_mm) {
                bounds = Some(match bounds {
                    None => b,
                    Some(cur) => [
                        cur[0].min(b[0]),
                        cur[1].min(b[1]),
                        cur[2].min(b[2]),
                        cur[3].max(b[3]),
                        cur[4].max(b[4]),
                        cur[5].max(b[5]),
                    ],
                });
            }
        }
        json!({
            "schema": OUTFIT_ASSEMBLY_SCHEMA,
            "schema_version": OUTFIT_ASSEMBLY_SCHEMA_VERSION,
            "character": {
                "name": self.character.config.name,
                "config_hash": self.character.config_hash,
                "body_hash": self.character.body_hash,
            },
            "piece_count": self.pieces.len(),
            "equipped_count": equipped.len(),
            "visible_count": visible.len(),
            "pieces": self.pieces.iter().map(|p| json!({
                "slot": p.slot,
                "name": p.name,
                "layer": p.layer,
                "recipe_id": p.recipe_id,
                "recipe_revision": p.recipe_revision,
                "recipe_sha256": p.recipe_sha256,
                "equipped": p.equipped,
                "hidden": p.hidden,
                "material_override_count": p.material_overrides.len(),
                "rigging_mode": p.rigging_mode,
                "attachment": p.attachment,
            })).collect::<Vec<_>>(),
            "assembly_measured_outer_bounds_mm": bounds,
            "slot_compatibility_note": "Slot assignment is organizational and does not establish compatibility; each piece is validated independently against the selected character/rig/anatomy.",
            "revision": self.revision,
        })
    }

    pub fn piece_preview_by_slot(&self, pack: &AssetPack, slot: &str) -> Option<Value> {
        let record = self.pieces.iter().find(|p| p.slot == slot)?;
        let cp = self.compiled.get(slot)?;
        Some(piece_preview_json(pack, &self.character, record, cp))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SetPieceRequest {
    pub slot: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub recipe_file: Option<String>,
    #[serde(default)]
    pub recipe_text: String,
    #[serde(default)]
    pub recipe: Option<Value>,
    #[serde(default = "default_true")]
    pub equipped: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub material_overrides: BTreeMap<String, MaterialOverride>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SetPieceStateRequest {
    pub slot: String,
    #[serde(default)]
    pub equipped: Option<bool>,
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub material_overrides: Option<BTreeMap<String, MaterialOverride>>,
}

impl SetPieceRequest {
    pub fn normalized(mut self) -> Result<Self> {
        if self.recipe_text.trim().is_empty() {
            if let Some(recipe) = self.recipe.take() {
                self.recipe_text = serde_json::to_string_pretty(&recipe)?;
            }
        }
        ensure!(
            !self.recipe_text.trim().is_empty(),
            "request must include recipe_text (exact raw JSON text) or recipe object"
        );
        Ok(self)
    }
}

// ---------------------------------------------------------------------------
// Preview payload
// ---------------------------------------------------------------------------

fn build_body_preview(pack: &AssetPack, character: &CharacterData) -> Result<Value> {
    let render_map = &pack.render.render_to_canonical;
    let base = &character.base_positions;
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
            character.evaluation.normals[c * 3] as f64,
            character.evaluation.normals[c * 3 + 1] as f64,
            character.evaluation.normals[c * 3 + 2] as f64,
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
            "skin" => character.fit_state.materials.skin_srgb.clone(),
            "eyes" => character.fit_state.materials.eyes_srgb.clone(),
            _ => info.base_color.to_string(),
        };
        let linear = hex_to_linear_rgb(&color)?;
        let mut mat = json!({
            "name": format!("body.{}", info.key),
            "material_name": info.key,
            "key": format!("body.{}", info.key),
            "color": linear,
            "metallic": 0.0,
            "roughness": info.roughness as f64,
            "dye_channel": null,
        });
        if let Some(path) = crate::preset::pigment(info.key) {
            if character.fit_state.materials.look == crate::preset::LOOK_DEEP {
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
    Ok(json!({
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
        "materials": materials,
    }))
}

pub fn build_preview_json(pack: &AssetPack, session: &EquipmentSession) -> Result<Value> {
    let skeleton = preview_skeleton(pack, &session.character)?;
    let body_part = build_body_preview(pack, &session.character)?;
    let mut materials: BTreeMap<String, Value> = body_part["materials"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let mut equipment_meshes = Vec::new();
    let mut pieces_json = Vec::new();
    for rec in &session.pieces {
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        let piece = piece_preview_json(pack, &session.character, rec, cp);
        if let Some(ms) = piece["materials"].as_object() {
            for (k, v) in ms {
                materials.insert(k.clone(), v.clone());
            }
        }
        if let Some(arr) = piece["meshes"].as_array() {
            equipment_meshes.extend(arr.iter().cloned());
        }
        pieces_json.push(piece);
    }
    let rest_clearance: Vec<Value> = pieces_json
        .iter()
        .filter(|p| p["equipped"].as_bool() == Some(true))
        .map(|p| {
            json!({
                "slot": p["slot"],
                "recipe_id": p["recipe_id"],
                "rest": p["rest_clearance"],
            })
        })
        .collect();
    let mask = compute_body_mask(pack, session);
    let layers = assembly_layers_json(session);
    let clips_json = pose_clip_entry(pack, &session.character)?;
    let validation_summary = json!({
        "all_piece_recipes_valid": session.compiled.values().all(|c| c.validation["ok"] == true),
        "all_weights_normalized_max4": session.compiled.values().all(|c| c.rigging["all_weights_normalized_max4"] == true),
        "unsupported_auxiliary_deformation_slots": session.pieces.iter().filter(|r| session.compiled.get(&r.slot).is_some_and(|c| !c.auxiliary_remapped.is_empty())).map(|r| r.slot.clone()).collect::<Vec<_>>(),
        "skeleton_joint_count": pack.rig.spec.joints.len(),
        "rig_id": pack.rig.spec.rig_id,
        "recipe_warnings": session.compiled.values().flat_map(|c| c.warnings.iter().map(|w| format!("{}: {w}", c.recipe_id))).collect::<Vec<_>>(),
    });
    let body_mask_summary = json!({
        "apply": false,
        "toggle": "Reversible preview; standard GLB retains the full body. The budgeted GLB applies its own coverage mask.",
        "method": mask.method,
        "masked_triangles": mask.masked_triangles,
        "masked_triangle_count": mask.masked_triangles.len(),
        "total_body_triangles": pack.render.indices.len() / 3,
        "covered_regions": mask.regions,
        "notes": mask.notes,
    });
    Ok(json!({
        "schema": "las.equipment_studio.preview",
        "dressed_budget": DRESSED_BUDGET,
        "schema_version": EQUIPMENT_STUDIO_SCHEMA_VERSION,
        "status": "experimental; authoring tooling only — not artistic acceptance",
        "revision": session.revision,
        "character": session.character_summary(),
        "assembly_summary": session.assembly_summary(),
        "assembly_layers": layers,
        "skeleton": skeleton,
        "materials": materials,
        "body": body_part["body"],
        "body_mask": body_mask_summary,
        "equipment": equipment_meshes,
        "pieces": pieces_json,
        "clips": clips_json,
        "attachment_sockets": pack.rig.spec.sockets,
        "validation": validation_summary,
        "diagnostics": {
            "rest_clearance_by_piece": rest_clearance,
            "rest_body_equipment_intersection_pairs": rest_clearance.iter().filter_map(|v| v["rest"]["body_equipment_triangle_intersection_pairs"].as_u64()).sum::<u64>(),
            "unsupported_deformation": validation_summary["unsupported_auxiliary_deformation_slots"],
            "slot_compatibility_note": "Slots/layers organize the assembly; they do not establish compatibility. Fit is recipe-driven and validated per piece against the selected character anatomy/rig.",
            "layers_outer_surfaces": layers,
        },
        "fixtures": {
            "tailored": TAILORED.into_iter().chain([("plate",ARTICULATED_PLATE)]).chain(LOWER).chain(crate::rigid_armor::FITTED).chain(ARMS).map(|(slot,text)|json!({"suggested_slot":slot,"recipe_text":text})).collect::<Vec<_>>(),
            "dark_elf_linen_tunic": {
                "label": "Dark elf linen tunic (surface-conforming straps demonstration)",
                "suggested_slot": "torso",
                "recipe_text": DARK_ELF_LINEN_TUNIC_TEXT
            },
            "plain_fitted_tunic": {
                "label": "Plain fitted tunic (engineering fixture)",
                "suggested_slot": "torso",
                "recipe_text": FIXTURE_TUNIC_TEXT
            },
            "plain_fitted_bracers": {
                "label": "Plain fitted bracers (engineering fixture)",
                "suggested_slot": "forearms",
                "recipe_text": FIXTURE_BRACERS_TEXT
            }
        },
        "endpoints": {
            "preview": "GET /api/equipment-studio/preview",
            "character_import": "POST /api/equipment-studio/character/import (raw CharacterState JSON body)",
            "anatomy": "GET /api/equipment-studio/anatomy",
            "anatomy_schema": "GET /api/equipment-studio/anatomy/schema",
            "piece_apply": "POST /api/equipment-studio/pieces/apply",
            "piece_state": "POST /api/equipment-studio/pieces/state",
            "piece_remove": "POST /api/equipment-studio/pieces/remove",
            "assembly": "GET /api/equipment-studio/assembly",
            "assembly_save": "POST /api/equipment-studio/assembly/save",
            "assembly_load": "POST /api/equipment-studio/assembly/load",
            "assemblies": "GET /api/equipment-studio/assemblies",
            "report": "GET /api/equipment-studio/report",
            "export_glb": "GET /api/equipment-studio/export",
            "bundle": "GET /api/equipment-studio/bundle"
        },
        "known_limitations": [
            "Authoring/visual-fidelity tool only; generated fixtures are plain engineering demonstrations, not finished art.",
            "Optional hair/other parts in an imported character config are ignored initially; the full base body and preserved config are retained.",
            "Auxiliary equipment-joint deformation is not simulated; auxiliary chains are conservatively remapped to canonical LAS66 parent joints and reported as unsupported.",
            "Body mask is a reversible conservative client-side toggle derived only from recognized enclosing torso_enclosing/limb_shell fit ops; it never destructively edits the body mesh.",
            "Slots and layers are organizational metadata and do not assert compatibility; validation/clearance/rig diagnostics and owner visual review remain required.",
            "No new animation or cloth simulation system is introduced; idle/walk/guard/attack reuse existing tracked clips and las_equipment_rig_v1 skinning."
        ]
    }))
}

fn assembly_layers_json(session: &EquipmentSession) -> Value {
    let mut map: BTreeMap<String, Value> = BTreeMap::new();
    for rec in &session.pieces {
        if !rec.equipped {
            continue;
        }
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        let entry = map.entry(rec.layer.clone()).or_insert_with(|| {
            json!({
                "layer": rec.layer,
                "pieces": [],
                "component_count": 0,
                "geometry_types": [],
                "triangle_count": 0,
                "bounds_mm": null,
                "envelope_supported": false,
            })
        });
        if let Some(obj) = entry.as_object_mut() {
            if let Some(arr) = obj.get_mut("pieces").and_then(Value::as_array_mut) {
                arr.push(
                    json!({"slot": rec.slot, "recipe_id": rec.recipe_id, "hidden": rec.hidden}),
                );
            }
            let cc = obj
                .get("component_count")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                + cp.component_reports.len() as u64;
            obj.insert("component_count".to_string(), json!(cc));
            let tris = obj
                .get("triangle_count")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                + cp.output.validation.total_triangles as u64;
            obj.insert("triangle_count".to_string(), json!(tris));
            if let Some(b) = cp.bounds_mm {
                let cur = obj.get("bounds_mm").and_then(Value::as_array).map(|a| {
                    [
                        a[0].as_f64().unwrap_or(0.0),
                        a[1].as_f64().unwrap_or(0.0),
                        a[2].as_f64().unwrap_or(0.0),
                        a[3].as_f64().unwrap_or(0.0),
                        a[4].as_f64().unwrap_or(0.0),
                        a[5].as_f64().unwrap_or(0.0),
                    ]
                });
                let merged = match cur {
                    None => b,
                    Some(c) => [
                        c[0].min(b[0]),
                        c[1].min(b[1]),
                        c[2].min(b[2]),
                        c[3].max(b[3]),
                        c[4].max(b[4]),
                        c[5].max(b[5]),
                    ],
                };
                obj.insert("bounds_mm".to_string(), json!(merged));
            }
            let mut types: BTreeSet<String> = obj
                .get("geometry_types")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            for c in &cp.component_reports {
                if let Some(t) = c["geometry_type"].as_str() {
                    types.insert(t.to_string());
                }
            }
            obj.insert(
                "geometry_types".to_string(),
                json!(types.into_iter().collect::<Vec<_>>()),
            );
            obj.insert(
                "envelope_supported".to_string(),
                json!(cp.component_reports.iter().any(|c| {
                    c["geometry_type"].as_str().is_some_and(|g| {
                        g.contains("shell")
                            || g.contains("loft")
                            || matches!(
                                g,
                                "tailored_torso"
                                    | "tailored_lower"
                                    | "tailored_arm"
                                    | "fitted_plate"
                            )
                    })
                })),
            );
        }
    }
    Value::Array(map.into_values().collect())
}

struct BodyMaskData {
    method: String,
    masked_triangles: Vec<u32>,
    regions: Vec<Value>,
    notes: Vec<String>,
}

// Cast horizontally so the test cannot escape through the waist or cuffs.
// Exclude a band near every opening, also when the two garments overlap.
fn lower_coverage(
    mesh: &las_assetgen::mesh::RenderMesh,
    layer: LowerLayer,
    positions: &[[f64; 3]],
) -> Vec<bool> {
    let mut edges = BTreeSet::new();
    for &[a, b, c] in &mesh.faces {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if !edges.remove(&(j, i)) {
                edges.insert((i, j));
            }
        }
    }
    let mut bottom = f64::NEG_INFINITY;
    let mut top = f64::INFINITY;
    let mid = mesh
        .bounds()
        .map(|b| (b[1] + b[4]) * 0.5)
        .unwrap_or_default();
    for (i, _) in edges {
        let y = mesh.verts[i as usize][1];
        if layer == LowerLayer::Trousers && y < mid {
            bottom = bottom.max(y + 20.);
        } else {
            top = top.min(y - 20.);
        }
    }
    positions
        .iter()
        .map(|&p| p[1] > bottom && p[1] < top && las_assetgen::tailoring::enclosed(mesh, p))
        .collect()
}

// Only the central closed band of a flexible tailored torso is eligible.
// Leave two complete rows at both openings. Every vertex must be interior
// to both adjacent section polygons, with a margin at each edge.
fn pattern_mask(pack: &AssetPack, session: &EquipmentSession) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    for rec in session.pieces.iter().filter(|p| p.equipped && !p.hidden) {
        let cp = &session.compiled[&rec.slot];
        let Ok(mesh) = pattern_mesh(cp) else { continue };
        let Ok(Some(layer)) = pattern_layer(rec) else {
            continue;
        };
        let positions = &session.character.body_surface.positions_mm;
        let covered: Vec<_> = if let FitLayer::Lower(l) = layer {
            lower_coverage(mesh, l, positions)
        } else if let FitLayer::Arm(_) = layer {
            las_assetgen::tailoring::arm_covers(mesh, positions)
        } else {
            if matches!(layer, FitLayer::Torso(Layer::Plate)) {
                continue;
            }
            let rings: Vec<_> = mesh.verts.chunks_exact(SIDES).take(LEVELS + 1).collect();
            // The upper rows slope down towards the armpits. Use the lowest
            // edge around the entire ring so lowered sides cannot expose holes.
            let bottom = rings[2]
                .iter()
                .map(|v| v[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let top = rings[LEVELS - 2]
                .iter()
                .map(|v| v[1])
                .fold(f64::INFINITY, f64::min);
            let inside = |p: [f64; 3]| {
                if p[1] < bottom || p[1] > top {
                    return false;
                }
                let Some(rows) = rings[2..=LEVELS - 2]
                    .windows(2)
                    .find(|r| r[0][0][1] <= p[1] && p[1] <= r[1][0][1])
                else {
                    return false;
                };
                rows.iter().all(|row| {
                    (0..SIDES).all(|k| {
                        let a = row[k];
                        let b = row[(k + 1) % SIDES];
                        let dx = b[0] - a[0];
                        let dz = b[2] - a[2];
                        (p[0] - a[0]) * dz - (p[2] - a[2]) * dx > 2. * dx.hypot(dz)
                    })
                })
            };
            positions.iter().copied().map(inside).collect()
        };
        for (i, t) in pack.render.triangle_sources.iter().enumerate() {
            if t.material == crate::assets::MATERIAL_SKIN
                && t.corners.iter().all(|v| covered[v.vertex as usize])
            {
                out.insert(i as u32);
            }
        }
    }
    out
}

fn compute_body_mask(pack: &AssetPack, session: &EquipmentSession) -> BodyMaskData {
    let character = &session.character;
    let map = &pack.render.render_to_canonical;
    let mut vertex_covered = vec![false; map.len()];
    let mut regions: BTreeMap<String, usize> = BTreeMap::new();
    let mut notes = Vec::new();
    for rec in &session.pieces {
        if !rec.equipped || rec.hidden {
            continue;
        }
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        let Some(components) = cp.raw_recipe.get("components").and_then(Value::as_array) else {
            continue;
        };
        for comp in components {
            let Some(geo) = comp.get("geometry") else {
                continue;
            };
            let Some(sections) = geo.get("sections") else {
                continue;
            };
            let op = sections.get("op").and_then(Value::as_str).unwrap_or("");
            match op {
                "torso_enclosing" => {
                    let ys: Vec<f64> = sections
                        .get("ys")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_f64).collect())
                        .unwrap_or_default();
                    if ys.len() < 2 {
                        continue;
                    }
                    let band = sections.get("band").and_then(Value::as_f64).unwrap_or(0.0);
                    let margin = sections
                        .get("margin")
                        .and_then(Value::as_f64)
                        .or_else(|| {
                            sections
                                .get("margin")
                                .and_then(Value::as_str)
                                .and_then(|s| {
                                    let name = s.trim_start_matches('$');
                                    cp.raw_recipe
                                        .get("parameter_values")
                                        .and_then(|p| p.get(name))
                                        .and_then(Value::as_f64)
                                        .or_else(|| {
                                            cp.raw_recipe
                                                .get("parameters")
                                                .and_then(|p| p.get(name))
                                                .and_then(|d| d.get("default"))
                                                .and_then(Value::as_f64)
                                        })
                                })
                        })
                        .unwrap_or(0.0);
                    let ylo = ys.iter().copied().fold(f64::INFINITY, f64::min) + band + 4.0;
                    let yhi = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) - band - 4.0;
                    if yhi <= ylo {
                        continue;
                    }
                    let mut count = 0usize;
                    for (ri, &ci) in map.iter().enumerate() {
                        let ci = ci as usize;
                        let role = dominant_role(pack, ci);
                        let base = &role[..role.len().min(role.len())];
                        let core = base.split('.').next().unwrap_or("");
                        if !["pelvis", "spine_01", "spine_02", "chest"].contains(&core) {
                            continue;
                        }
                        let p = canonical_eval_mm(
                            &character.fit_state,
                            &[
                                character.base_positions[ci * 3],
                                character.base_positions[ci * 3 + 1],
                                character.base_positions[ci * 3 + 2],
                            ],
                        );
                        if p[1] < ylo || p[1] > yhi {
                            continue;
                        }
                        let row = character.measurements.interp_torso_section(p[1]);
                        let norm =
                            ((p[0] - row.center_x).abs() / (row.rx + margin + 2.0).max(1e-3)).max(
                                (p[2] - row.center_z).abs()
                                    / (if p[2] >= row.center_z {
                                        row.front
                                    } else {
                                        row.back
                                    } + margin
                                        + 2.0)
                                        .max(1e-3),
                            );
                        if norm <= 0.98 {
                            vertex_covered[ri] = true;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        *regions
                            .entry(format!("{}:torso_enclosing", rec.slot))
                            .or_insert(0) += count;
                    }
                }
                "limb_shell" => {
                    let Some(limb_name) = sections.get("limb").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(limb) = character.measurements.limbs.get(limb_name) else {
                        continue;
                    };
                    let t_min = sections.get("t_min").and_then(Value::as_f64).unwrap_or(0.0) + 0.03;
                    let t_max = sections.get("t_max").and_then(Value::as_f64).unwrap_or(1.0) - 0.03;
                    if t_max <= t_min {
                        continue;
                    }
                    let role_base = match limb_name.split('_').next().unwrap_or("") {
                        "upper_arm" => "upper_arm",
                        "forearm" => "forearm",
                        "thigh" => "thigh",
                        "shin" => "shin",
                        "foot" => "foot",
                        _ => "",
                    };
                    let side = if limb_name.ends_with("_L") { "L" } else { "R" };
                    let want_role = format!("{role_base}.{side}");
                    let prox = DVec3::from_array(limb.prox);
                    let axis = DVec3::from_array(limb.axis);
                    let l = limb.length.max(1e-6);
                    let mut count = 0usize;
                    for (ri, &ci) in map.iter().enumerate() {
                        let ci = ci as usize;
                        let role = dominant_role(pack, ci);
                        if role != want_role {
                            continue;
                        }
                        let p = canonical_eval_mm(
                            &character.fit_state,
                            &[
                                character.base_positions[ci * 3],
                                character.base_positions[ci * 3 + 1],
                                character.base_positions[ci * 3 + 2],
                            ],
                        );
                        let rel = DVec3::from_array(p) - prox;
                        let s = rel.dot(axis);
                        let t = s / l;
                        if t >= t_min && t <= t_max {
                            vertex_covered[ri] = true;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        *regions
                            .entry(format!("{}:limb_shell:{}", rec.slot, limb_name))
                            .or_insert(0) += count;
                    }
                }
                _ => {}
            }
        }
    }
    let tailored = pattern_mask(pack, session);
    let mut masked = Vec::new();
    for (ti, tri) in pack.render.indices.chunks_exact(3).enumerate() {
        if tailored.contains(&(ti as u32))
            || vertex_covered[tri[0] as usize]
                && vertex_covered[tri[1] as usize]
                && vertex_covered[tri[2] as usize]
        {
            masked.push(ti as u32);
        }
    }
    if masked.is_empty() {
        notes.push("No recognized coverage regions; mask is empty.".into());
    } else {
        notes.push("Only triangles whose three render vertices are conservatively covered by recognized opaque enclosing fit ops are listed; geometry/body mesh stays complete, and applying the mask is a reversible preview toggle.".into());
    }
    BodyMaskData {
        method: "Conservative torso_enclosing, limb_shell, flexible torso and lower garment coverage. All three vertices must be covered.".into(),
        masked_triangles: masked,
        regions: regions
            .into_iter()
            .map(|(k, v)| json!({"region": k, "covered_vertices": v}))
            .collect(),
        notes,
    }
}

fn dominant_role(pack: &AssetPack, canonical_vertex: usize) -> String {
    let entries = &pack.rig.weights[canonical_vertex];
    let Some((jidx, _)) = entries
        .iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    else {
        return String::new();
    };
    let joint = &pack.rig.spec.joints[*jidx as usize];
    join_side(&joint.role, &joint.name)
}

// ---------------------------------------------------------------------------
// Clipping/rigging report helpers
// ---------------------------------------------------------------------------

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

fn mesh_arrays_canonical(meshes: &[ExtraSkinnedMesh]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for mesh in meshes {
        let base = verts.len() as u32;
        for p in &mesh.positions_canonical_m {
            verts.push([p[0] as f64, p[1] as f64, p[2] as f64]);
        }
        for tri in mesh.indices.chunks_exact(3) {
            faces.push([base + tri[0], base + tri[1], base + tri[2]]);
        }
    }
    (verts, faces)
}

fn count_intersections(
    body_v: &[[f64; 3]],
    body_f: &[[u32; 3]],
    eq_v: &[[f64; 3]],
    eq_f: &[[u32; 3]],
) -> (usize, bool) {
    if eq_f.is_empty() {
        return (0, false);
    }
    las_assetgen::report::count_triangle_intersections(body_v, body_f, eq_v, eq_f, 200_000)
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

fn pose_mesh_arrays(
    fitted: &FittedRig,
    solve: &RigSolve,
    meshes: &[ExtraSkinnedMesh],
) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let skin_mats = crate::rigid_armor::skin_matrices(fitted, solve);
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for mesh in meshes {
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

/// Explicit offline diagnostic, independent of interactive preview and export.
pub fn sweep_clips(pack: &AssetPack, session: &EquipmentSession) -> Result<Value> {
    let ch = &session.character;
    let (_, faces) = canonical_body_mesh(pack, &ch.base_positions);
    // Report source motion separately. An intersecting hand cannot clear
    // a close-fitting trouser shell while it passes through the thigh.
    let roles: Vec<_> = pack
        .render
        .render_to_canonical
        .iter()
        .map(|&v| dominant_role(pack, v as usize))
        .collect();
    let mut hands = vec![];
    let mut hips = vec![];
    for &face in &faces {
        let groups = face.map(|i| {
            roles[i as usize]
                .split(['.', '_'])
                .next()
                .unwrap_or_default()
        });
        if groups
            .iter()
            .all(|r| matches!(*r, "hand" | "thumb" | "index" | "middle" | "ring" | "pinky"))
        {
            hands.push(face);
        } else if groups.iter().all(|r| matches!(*r, "pelvis" | "thigh")) {
            hips.push(face);
        }
    }
    let pieces: Vec<_> = session
        .pieces
        .iter()
        .filter(|p| p.equipped && !p.hidden)
        .map(|p| (&p.slot, &session.compiled[&p.slot].extra_meshes))
        .collect();
    let meshes: Vec<(&String, &ExtraSkinnedMesh)> = pieces
        .iter()
        .flat_map(|&(slot, meshes)| meshes.iter().map(move |mesh| (slot, mesh)))
        .collect();
    let topology = crate::motion_fit::skin_topology(&ch.body_surface);
    let ruler = ContactRuler::new(&ch.body_surface, &topology, meshes.iter().map(|m| m.1));
    let measure = |state: &RigState,
                   sample: &MotionSample|
     -> Result<(Value, crate::rigid_armor::Rigidity)> {
        let solve = pack
            .rig
            .solve_pose(&ch.fitted, state)
            .map_err(|e| anyhow::anyhow!(e))?;
        let body = pose_body_vertices(pack, &ch.fitted, &solve, &ch.base_positions);
        let (hand_pairs, capped) = count_intersections(&body, &hips, &body, &hands);
        ensure!(!capped, "hand/hip diagnostic exceeded contact limit");
        let posed: Vec<_> = meshes
            .iter()
            .map(|(_, mesh)| pose_mesh_arrays(&ch.fitted, &solve, std::slice::from_ref(mesh)))
            .collect();
        let mut rigidity = crate::rigid_armor::Rigidity::default();
        for ((_, mesh), (v, f)) in meshes.iter().zip(&posed) {
            rigidity.record(mesh, v, f);
        }
        let skin = ruler.pose(sample);
        let mut contacts = vec![];
        let mut total = 0;
        for (idx, ((slot, mesh), (v, f))) in meshes.iter().zip(&posed).enumerate() {
            let hits = |ov: &[[f64; 3]], of: &[[u32; 3]]| {
                let mut affected = BTreeSet::new();
                let mut roles = BTreeSet::new();
                let (pairs, capped) = las_assetgen::report::visit_intersections(
                    ov,
                    of,
                    v,
                    f,
                    200_000,
                    |hit, face| {
                        roles.insert(of[hit][0]);
                        affected.insert(face);
                    },
                );
                (pairs, capped, affected, roles)
            };
            let mm = crate::motion_fit::canonical_to_mm(v);
            let (pairs, capped, mut affected, touched) = hits(&body, &faces);
            // A panel wholly below skin crosses nothing and has no pairs.
            let submerged = skin.submerged(&mm, f);
            affected.extend(&submerged);
            total += pairs;
            if !affected.is_empty() || capped {
                let c = skin.contact(idx, &mm, affected.iter().map(|&i| f[i]));
                let roles: BTreeSet<_> = touched
                    .iter()
                    .map(|&v| {
                        dominant_role(pack, pack.render.render_to_canonical[v as usize] as usize)
                    })
                    .collect();
                contacts.push(json!({"mesh":mesh.name,"against":"body","pairs":pairs,"capped":capped,
                    "max_depth_mm":round2(c.depth_mm),"fit_depth_mm":round2(c.fit_mm),
                    "submerged_faces":submerged.len(),"body_roles":roles,
                    "mesh_faces":affected.iter().take(64).collect::<Vec<_>>(),"affected_faces":affected.len()}));
            }
            for ((other_slot, other), (ov, of)) in meshes.iter().zip(&posed).take(idx) {
                if other_slot == slot
                    && !(mesh.extras["plate_section"].is_string()
                        && other.extras["plate_section"].is_string())
                    && !(mesh.extras["component_geometry"] == "fitted_plate"
                        && other.extras["component_geometry"] == "fitted_plate")
                {
                    continue;
                }
                let (pairs, capped, affected, _) = hits(ov, of);
                total += pairs;
                if pairs > 0 || capped {
                    let depth = crate::motion_fit::depth_between(
                        &crate::motion_fit::canonical_to_mm(ov),
                        of,
                        &mm,
                        affected.iter().map(|&i| f[i]),
                    );
                    contacts.push(json!({"mesh":mesh.name,"against":other.name,"pairs":pairs,"capped":capped,
                        "max_depth_mm":round2(depth),"fit_depth_mm":round2(depth),"body_roles":[],
                        "mesh_faces":affected.iter().take(64).collect::<Vec<_>>(),"affected_faces":affected.len()}));
                }
            }
        }
        let deepest = |key: &str| {
            contacts
                .iter()
                .filter_map(|c| c[key].as_f64())
                .fold(0., f64::max)
        };
        Ok((
            json!({"time_s":sample.time_s,"total":total,"max_depth_mm":deepest("max_depth_mm"),
            "fit_depth_mm":deepest("fit_depth_mm"),"contacts":contacts,"hand_hip_pairs":hand_pairs}),
            rigidity,
        ))
    };
    for clip in &ch.clips {
        ensure!(
            !clip.states.is_empty() && clip.states.len() == clip.sample_times.len(),
            "invalid clip samples"
        );
    }
    let states: Vec<&RigState> = ch.clips.iter().flat_map(|c| &c.states).collect();
    ensure!(
        states.len() == ch.motion.samples.len(),
        "clip samples out of date"
    );
    let mut frames = crate::motion_fit::parallel(
        crate::motion_fit::workers().min(states.len()),
        states.len(),
        |i| measure(states[i], &ch.motion.samples[i]),
    )
    .into_iter();
    let mut clips = Vec::new();
    for clip in &ch.clips {
        let frames = frames
            .by_ref()
            .take(clip.states.len())
            .collect::<Result<Vec<_>>>()?;
        let mut rigidity = crate::rigid_armor::Rigidity::default();
        let frames: Vec<Value> = frames
            .into_iter()
            .map(|(frame, bend)| {
                rigidity.merge(bend);
                frame
            })
            .collect();
        // First of equal peaks, as a reader scanning the clip would find it.
        let peak = |key: &str| {
            frames
                .iter()
                .map(|f| f[key].as_f64().unwrap_or_default())
                .enumerate()
                .fold((0, 0.), |a, b| if b.1 > a.1 { b } else { a })
        };
        let (worst, pairs) = peak("total");
        let (deepest, depth) = peak("max_depth_mm");
        let (fit_at, fit_depth) = peak("fit_depth_mm");
        clips.push(
            json!({"id":clip.id,"samples":frames.len(),"peak_pairs":pairs as usize,
            "peak_hand_hip_pairs":peak("hand_hip_pairs").1 as usize,
            "max_depth_mm":depth,"deepest_time_s":clip.sample_times[deepest],
            "fit_depth_mm":fit_depth,"fit_time_s":clip.sample_times[fit_at],
            "worst_sample":worst,"worst_time_s":clip.sample_times[worst],"rigidity":rigidity.report(),"frames":frames}),
        );
    }
    Ok(
        json!({"body_hash":ch.body_hash,"assembly":session.assembly_summary(),"clips":clips,
        "scope":"Stored samples; full body vs gear, cross-slot and plate section pairs. Separate hand/fingers vs pelvis/thigh counts use dominant roles and are excluded from gear totals. No subframe, general self-collision or visibility guarantee.",
        "depth":"max_depth_mm is the deepest sampled gear point below posed skin or an inner layer. fit_depth_mm counts only points whose resting space over the covered skin is still free in that pose, so the garment itself is at fault. The rest is the bare body folding, or another limb pressing, into the space the garment occupies."}),
    )
}

fn clipping_snapshot(pack: &AssetPack, session: &EquipmentSession) -> Result<Value> {
    let character = &session.character;
    let rest_state = RigState::rest(&pack.rig.spec.rig_id);
    let rest_solve = pack
        .rig
        .solve_pose(&character.fitted, &rest_state)
        .map_err(|e| anyhow::anyhow!(e))?;
    let (_, body_faces) = canonical_body_mesh(pack, &character.base_positions);
    let body_rest = pose_body_vertices(
        pack,
        &character.fitted,
        &rest_solve,
        &character.base_positions,
    );
    let mut rest_by_slot = Vec::new();
    let mut rest_total = 0usize;
    for rec in session.pieces.iter().filter(|p| p.equipped && !p.hidden) {
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        let mut components: BTreeMap<String, Vec<ExtraSkinnedMesh>> = BTreeMap::new();
        for mesh in &cp.extra_meshes {
            let comp_id = mesh
                .extras
                .get("component_id")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            components.entry(comp_id).or_default().push(mesh.clone());
        }
        let mut by_component = Vec::new();
        let mut count_total = 0usize;
        let mut capped_any = false;
        let mut tri_total = 0usize;
        for (comp_id, meshes) in &components {
            let (eq_v, eq_f) = mesh_arrays_canonical(meshes);
            let (count, capped) = count_intersections(&body_rest, &body_faces, &eq_v, &eq_f);
            count_total += count;
            capped_any |= capped;
            tri_total += eq_f.len();
            by_component.push(json!({
                "component_id": comp_id,
                "body_equipment_triangle_intersection_pairs": count,
                "capped": capped,
                "equipment_triangles": eq_f.len(),
            }));
        }
        rest_total += count_total;
        rest_by_slot.push(json!({
            "slot": rec.slot,
            "recipe_id": rec.recipe_id,
            "body_equipment_triangle_intersection_pairs": count_total,
            "capped": capped_any,
            "equipment_triangles": tri_total,
            "by_component": by_component,
        }));
    }
    let mut pose_samples = Vec::new();
    let sample_specs = [
        ("neutral_idle", 0.0_f64),
        ("walk", 0.25_f64),
        ("sword_guard", 0.0_f64),
        ("sword_attack", 0.40_f64),
    ];
    for (clip_id, t) in sample_specs {
        let Some(clip) = character.clips.iter().find(|c| c.id == clip_id) else {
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
            .solve_pose(&character.fitted, &clip.states[si])
            .map_err(|e| anyhow::anyhow!(e))?;
        let body_posed =
            pose_body_vertices(pack, &character.fitted, &solve, &character.base_positions);
        let mut by_slot = Vec::new();
        let mut total = 0usize;
        for rec in session.pieces.iter().filter(|p| p.equipped && !p.hidden) {
            let Some(cp) = session.compiled.get(&rec.slot) else {
                continue;
            };
            let mut components: BTreeMap<String, Vec<ExtraSkinnedMesh>> = BTreeMap::new();
            for mesh in &cp.extra_meshes {
                let comp_id = mesh
                    .extras
                    .get("component_id")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                components.entry(comp_id).or_default().push(mesh.clone());
            }
            let mut by_component = Vec::new();
            let mut count_total = 0usize;
            let mut capped_any = false;
            for (comp_id, meshes) in &components {
                let (eq_v, eq_f) = pose_mesh_arrays(&character.fitted, &solve, meshes);
                let (count, capped) = count_intersections(&body_posed, &body_faces, &eq_v, &eq_f);
                count_total += count;
                capped_any |= capped;
                by_component.push(json!({
                    "component_id": comp_id,
                    "body_equipment_triangle_intersection_pairs": count,
                    "capped": capped,
                }));
            }
            total += count_total;
            by_slot.push(json!({
                "slot": rec.slot,
                "recipe_id": rec.recipe_id,
                "body_equipment_triangle_intersection_pairs": count_total,
                "capped": capped_any,
                "by_component": by_component,
            }));
        }
        pose_samples.push(json!({
            "clip": clip_id,
            "sample_time_s": clip.sample_times[si],
            "body_equipment_triangle_intersection_pairs": total,
            "capped": false,
            "by_slot": by_slot,
        }));
    }
    Ok(json!({
        "method": "BVH triangle-triangle intersection between canonical body render mesh and skinned generated equipment meshes at rest and representative clipped animation samples",
        "rest_body_equipment_triangle_intersection_pairs": rest_total,
        "rest_by_slot": rest_by_slot,
        "pose_samples": pose_samples,
        "notes": "Raw triangle intersections include expected internal overlap/contact and are reported honestly; visual inspection and owner review are required. Body mask is preview-only/reversible and does not alter these raw measurements.",
    }))
}

// ---------------------------------------------------------------------------
// Outfit assembly + bundle + GLB
// ---------------------------------------------------------------------------

pub fn build_assembly_document(
    session: &EquipmentSession,
    id: Option<&str>,
    name: Option<&str>,
) -> Value {
    let id = id
        .map(str::to_string)
        .unwrap_or_else(|| format!("outfit_{}", &session.character.config_hash[..12]));
    let layer_summary = assembly_layers_json(session);
    json!({
        "schema": OUTFIT_ASSEMBLY_SCHEMA,
        "schema_version": OUTFIT_ASSEMBLY_SCHEMA_VERSION,
        "id": id,
        "name": name.unwrap_or("Equipment Studio outfit assembly"),
        "status": "experimental; authoring assembly, not production acceptance",
        "character": {
            "config_text": session.character.raw_config_text,
            "config_sha256": session.character.raw_config_sha256,
            "config_hash": session.character.config_hash,
            "source_label": session.character.source_label,
            "asset_pack": session.character.config.asset_pack,
            "topology_sha256": session.character.config.topology_sha256,
            "name": session.character.config.name,
            "body_hash": session.character.body_hash,
            "ignored_parts": session.character.ignored_parts,
            "rig_config_preserved": session.character.rig_config_preserved,
        },
        "anatomical_reference": {
            "schema": ANATOMY_SCHEMA,
            "schema_version": ANATOMY_SCHEMA_VERSION,
            "measurement_contract_id": session.character.measurements.id,
            "measurement_schema_version": session.character.measurements.schema_version,
            "measurement_source": session.character.measurements.source,
            "measurement_source_body_sha256": session.character.measurements.source_body_sha256,
            "export_endpoint": "GET /api/equipment-studio/anatomy"
        },
        "slots_vs_geometry_vs_layers": {
            "slots": "Organizational assembly keys (e.g. torso, forearms); independent per-slot replacement; slot assignment does not establish compatibility.",
            "geometry_components": "Each recipe may contain multiple geometry components; exposed per piece in component_reports/layers.",
            "layers": "Recipe anchor.layer (e.g. underlayer, outer) and layer envelope/outer bounds are exposed; rendered geometry stays independent.",
            "assembly_layers": layer_summary,
        },
        "pieces": session.pieces.iter().map(|p| {
            let cp = session.compiled.get(&p.slot);
            json!({
                "slot": p.slot,
                "name": p.name,
                "layer": p.layer,
                "attachment": p.attachment,
                "rigging_mode": p.rigging_mode,
                "recipe_file": p.recipe_file,
                "recipe_id": p.recipe_id,
                "recipe_revision": p.recipe_revision,
                "recipe_sha256": p.recipe_sha256,
                "recipe_text": p.recipe_text,
                "equipped": p.equipped,
                "hidden": p.hidden,
                "material_overrides": p.material_overrides,
                "metadata": p.metadata,
                "provenance": {
                    "recipe_text_preserved": true,
                    "recipe_sha256": p.recipe_sha256,
                    "source_recipe_sha256": cp.map(|c| c.output.recipe_sha256.clone()),
                    "generator_version": cp.map(|c| c.output.generator_version.clone()),
                },
                "derived_glb": {"included": p.equipped && !p.hidden, "authoritative": false},
                "validation_report": cp.map(|c| c.validation.clone()),
                "rigging_report": cp.map(|c| c.rigging.clone()),
            })
        }).collect::<Vec<_>>(),
        "derived_artifacts": {
            "glb_endpoint": "GET /api/equipment-studio/export",
            "authoritative_source": "character config + editable recipe_text + material/dye overrides + equipped/hidden/layer/attachment/rigging settings; GLB is derived"
        },
        "reproducibility_notes": [
            "Exact character config text and exact recipe_text strings are embedded.",
            "Material overrides are stored per piece and per material base name.",
            "Loading this assembly recompiles every piece independently on the selected character anatomy; failure preserves the previous successful session.",
            "Slot assignment is organizational and does not establish fit/rig compatibility."
        ]
    })
}

pub fn save_assembly(
    session: &EquipmentSession,
    store_dir: &Path,
    req_id: Option<&str>,
    req_name: Option<&str>,
) -> Result<Value> {
    let raw_id = req_id
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            req_name
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("outfit_{}", &session.character.config_hash[..12]))
        });
    let id = safe_id(&raw_id)?;
    let doc = build_assembly_document(session, Some(&id), req_name);
    let dir = store_dir.join("assemblies");
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let path = dir.join(format!("{id}.json"));
    let bytes = serde_json::to_vec_pretty(&doc)?;
    let tmp = dir.join(format!(".{id}.json.tmp"));
    std::fs::write(&tmp, &bytes).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("rename {}", path.display()))?;
    Ok(json!({
        "ok": true,
        "id": id,
        "name": doc["name"],
        "saved_path": path.display().to_string(),
        "sha256": sha256_hex(&bytes),
        "bytes": bytes.len(),
        "assembly": doc,
    }))
}

pub fn list_assemblies(store_dir: &Path) -> Value {
    let dir = store_dir.join("assemblies");
    let mut items = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        paths.sort();
        for path in paths {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(doc) = serde_json::from_str::<Value>(&text) {
                    items.push(json!({
                        "id": doc["id"].as_str().or_else(|| path.file_stem().and_then(|s| s.to_str())),
                        "name": doc["name"],
                        "schema": doc["schema"],
                        "schema_version": doc["schema_version"],
                        "character_name": doc.pointer("/character/name"),
                        "config_hash": doc.pointer("/character/config_hash"),
                        "piece_count": doc["pieces"].as_array().map(|a| a.len()).unwrap_or(0),
                        "file": path.file_name().and_then(|s| s.to_str()),
                        "sha256": sha256_hex(text.as_bytes()),
                    }));
                }
            }
        }
    }
    json!({
        "schema": "las.equipment_studio.assembly_list",
        "schema_version": 1,
        "store_dir": dir.display().to_string(),
        "count": items.len(),
        "assemblies": items,
    })
}

pub fn load_assembly_document(
    pack: &AssetPack,
    store_dir: &Path,
    body: &Value,
) -> Result<(EquipmentSession, Value)> {
    let doc = body
        .get("assembly")
        .cloned()
        .unwrap_or_else(|| body.clone());
    let schema = doc.get("schema").and_then(Value::as_str).unwrap_or("");
    ensure!(
        schema == OUTFIT_ASSEMBLY_SCHEMA,
        "expected assembly schema '{OUTFIT_ASSEMBLY_SCHEMA}', got '{schema}'"
    );
    let version = doc
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    ensure!(
        version == OUTFIT_ASSEMBLY_SCHEMA_VERSION as u64,
        "unsupported outfit assembly schema_version {version}"
    );
    let config_text = doc
        .pointer("/character/config_text")
        .and_then(Value::as_str)
        .context("assembly.character.config_text missing")?;
    let source_label = doc
        .pointer("/character/source_label")
        .and_then(Value::as_str)
        .unwrap_or("imported outfit assembly");
    let mut session =
        EquipmentSession::from_character(pack, config_text, source_label, store_dir.to_path_buf())?;
    let pieces = doc
        .get("pieces")
        .and_then(Value::as_array)
        .context("assembly.pieces missing")?;
    let mut records = Vec::new();
    let mut seen_slots = BTreeSet::new();
    for p in pieces {
        let slot = p
            .get("slot")
            .and_then(Value::as_str)
            .context("piece.slot missing")?;
        ensure!(
            seen_slots.insert(slot.trim().to_string()),
            "duplicate slot '{slot}' in assembly"
        );
        let recipe_text = p.get("recipe_text").and_then(Value::as_str).context(
            "assembly piece.recipe_text missing (assembly must embed exact recipe text)",
        )?;
        let mut record = PieceRecord::from_recipe_text(
            slot,
            p.get("name").and_then(Value::as_str),
            p.get("layer").and_then(Value::as_str),
            p.get("recipe_file").and_then(Value::as_str),
            recipe_text,
        )?;
        if let Some(eq) = p.get("equipped").and_then(Value::as_bool) {
            record.equipped = eq;
        }
        if let Some(h) = p.get("hidden").and_then(Value::as_bool) {
            record.hidden = h;
        }
        if let Some(att) = p.get("attachment") {
            record.attachment = att.clone();
        }
        if let Some(mo) = p.get("material_overrides") {
            let parsed: BTreeMap<String, MaterialOverride> = serde_json::from_value(mo.clone())?;
            for ov in parsed.values() {
                ov.validate()?;
            }
            record.material_overrides = parsed;
        }
        if let Some(meta) = p.get("metadata") {
            record.metadata = meta.clone();
        }
        records.push(record);
    }
    session.pieces = records;
    session.compiled = stage_fit(&session.character, &session.pieces, &BTreeMap::new(), None)?;
    session.note_contacts();
    session.store_dir = store_dir.to_path_buf();
    session.revision = 1;
    let summary = session.assembly_summary();
    Ok((session, summary))
}

pub fn load_assembly_by_id(
    pack: &AssetPack,
    store_dir: &Path,
    id: &str,
) -> Result<(EquipmentSession, Value)> {
    let id = safe_id(id)?;
    let path = store_dir.join("assemblies").join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read saved assembly {}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).context("parse saved assembly JSON")?;
    load_assembly_document(pack, store_dir, &doc)
}

pub fn export_session_glb(pack: &AssetPack, session: &EquipmentSession) -> Result<GlbExport> {
    export_outfit(pack, session, None)
}

pub fn export_budget_glb(
    pack: &AssetPack,
    session: &EquipmentSession,
    limit: usize,
) -> Result<GlbExport> {
    ensure!(
        [DRESSED_BUDGET, 5000, 4000].contains(&limit),
        "unsupported dressed triangle budget"
    );
    export_outfit(pack, session, Some(limit))
}

// Cull only the interior bands of flexible patterns covered by a second
// flexible pattern. Never rely on a moving rigid plate to hide the cloth.
fn omit_covered_panels(
    session: &EquipmentSession,
    meshes: &mut [ExtraSkinnedMesh],
) -> Result<usize> {
    let mut active = BTreeMap::new();
    for record in session.pieces.iter().filter(|p| p.equipped && !p.hidden) {
        if let Some(FitLayer::Torso(layer)) = pattern_layer(record)?
            && !layer.rigid()
        {
            active.insert(layer, record.slot.as_str());
        }
    }
    active.pop_last();
    let mut removed = 0;
    for m in meshes {
        if m.extras["component_geometry"] != "tailored_torso"
            || !active.values().any(|&s| m.extras["slot"] == s)
        {
            continue;
        }
        // Every row has two triangles per side. Keep the hem, upper bust
        // and shoulders in full. Source indices are never mutated.
        let start = 2 * SIDES * 2 * 3;
        let end = (LEVELS - 3) * SIDES * 2 * 3;
        ensure!(m.indices.len() >= end, "incomplete tailored pattern");
        m.indices.drain(start..end);
        let count = (end - start) / 3;
        removed += count;
        m.extras["masked_triangles"] = json!(count);
        m.extras["triangle_count"] = json!(m.indices.len() / 3);
    }
    Ok(removed)
}

#[derive(Default)]
struct ReducedMotion {
    clips: Vec<Value>,
    flexible_pairs: usize,
    all_pairs: usize,
    affected_vertices: BTreeSet<u32>,
}

fn reduced_motion_report(
    pack: &AssetPack,
    ch: &CharacterData,
    body: &[crate::reduce::ReducedMeshData],
    equipment: &[ExtraSkinnedMesh],
) -> Result<ReducedMotion> {
    let mut report = ReducedMotion::default();
    // pose_mesh_arrays concatenates the index streams in this order.
    let face_mesh: Vec<_> = equipment
        .iter()
        .flat_map(|m| std::iter::repeat_n(m, m.indices.len() / 3))
        .collect();
    let body_meshes: Vec<_> = body
        .iter()
        .map(|part| ExtraSkinnedMesh {
            name: part.name.clone(),
            material_name: part.material_name.clone(),
            positions_canonical_m: part.positions.clone(),
            normals_canonical: vec![],
            uvs: vec![],
            indices: part.indices.clone(),
            weights: part.weights.clone(),
            extras: Value::Null,
        })
        .collect();
    // Preserve source skin locally. Locking fingers against a moving
    // trouser leg spends detail on an unrelated skeleton branch and
    // cannot repair the underlying walk. Still count every intersection.
    let lower_skin: Vec<_> = body
        .iter()
        .flat_map(|part| &part.weights)
        .map(|weights| {
            weights.iter().any(|&(j, _)| {
                matches!(
                    pack.rig.spec.joints[j as usize].role.as_str(),
                    "pelvis" | "thigh" | "shin" | "foot" | "toe"
                )
            })
        })
        .collect();
    for clip in &ch.clips {
        let mut peak = 0;
        let mut worst = 0;
        let mut any_capped = false;
        let mut by_mesh = BTreeMap::new();
        for (i, state) in clip.states.iter().enumerate() {
            let solve = pack
                .rig
                .solve_pose(&ch.fitted, state)
                .map_err(|e| anyhow::anyhow!(e))?;
            let (bv, bf) = pose_mesh_arrays(&ch.fitted, &solve, &body_meshes);
            let (ev, ef) = pose_mesh_arrays(&ch.fitted, &solve, equipment);
            let (pairs, capped) = las_assetgen::report::visit_intersections(
                &bv,
                &bf,
                &ev,
                &ef,
                200_000,
                |skin, gear| {
                    let mesh = face_mesh[gear];
                    *by_mesh.entry(&mesh.name).or_insert(0usize) += 1;
                    let lower = mesh.extras["component_geometry"] == "tailored_lower";
                    if lower
                        || mesh.extras["component_geometry"] == "tailored_arm"
                        || (mesh.extras["component_geometry"] == "tailored_torso"
                            && mesh.extras["physical_layer"] != "plate")
                    {
                        report.flexible_pairs += 1;
                        report.affected_vertices.extend(
                            bf[skin]
                                .into_iter()
                                .filter(|&v| !lower || lower_skin[v as usize]),
                        );
                    }
                },
            );
            report.all_pairs += pairs;
            any_capped |= capped;
            if pairs > peak {
                peak = pairs;
                worst = i;
            }
        }
        report.clips.push(
            json!({"clip":clip.id,"samples":clip.states.len(),"peak_body_equipment_pairs":peak,
            "worst_time_s":clip.sample_times.get(worst),"capped":any_capped,"cumulative_pairs_by_mesh":by_mesh}),
        );
    }
    Ok(report)
}

fn export_outfit(
    pack: &AssetPack,
    session: &EquipmentSession,
    limit: Option<usize>,
) -> Result<GlbExport> {
    let character = &session.character;
    let mut extra_meshes = Vec::new();
    let mut extra_materials = BTreeMap::new();
    let mut recipe_hashes = BTreeMap::new();
    for rec in session.pieces.iter().filter(|p| p.equipped && !p.hidden) {
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        extra_meshes.extend(cp.extra_meshes.clone());
        for (k, m) in piece_materials_for_record(cp, rec) {
            extra_materials.insert(k, m);
        }
        recipe_hashes.insert(
            format!("{}:{}", rec.slot, rec.recipe_id),
            rec.recipe_sha256.clone(),
        );
    }
    let anims: Vec<GlbAnimation> = character
        .clips
        .iter()
        .map(|c| GlbAnimation {
            name: c.id.clone(),
            clip: &c.glb_clip,
            variant_id: c.variant_id.as_str(),
        })
        .collect();
    let sockets: Vec<ExtraSocketNode> = pack
        .rig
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
        .collect();
    let mut metadata = json!({
        "schema": "las.equipment_studio.derived_glb",
        "schema_version": 1,
        "status": "experimental derived artifact",
        "assembly": session.assembly_summary(),
        "character_config_sha256": character.raw_config_sha256,
        "character_config_hash": character.config_hash,
        "body_hash": character.body_hash,
        "measurement_contract": character.measurements.metadata(),
        "measurement_source": character.measurements.source,
        "recipe_sha256": recipe_hashes,
        "authoritative_source": "editable character config + Asset Generator JSON recipes + material/dye overrides + assembly settings; GLB is derived",
        "body_mask": "full canonical body preserved in GLB; interactive conservative mask is preview-only/reversible",
    });
    let mut state = character.fit_state.clone();
    let mut body = Vec::new();
    let mut mask = BTreeSet::new();
    if let Some(limit) = limit {
        // Modular parts (including hair) keep their authored mesh. Reserve
        // their real triangle cost before deriving the remaining body.
        state.parts = character.config.parts.clone();
        let omitted = omit_covered_panels(session, &mut extra_meshes)?;
        let mut reserved = extra_meshes
            .iter()
            .map(|m| m.indices.len() / 3)
            .sum::<usize>();
        for key in state.parts.keys() {
            ensure!(
                pack.parts.get(key).is_some(),
                "unknown configured part {key}"
            );
        }
        for asset in &pack.parts.parts {
            let inst = pack
                .parts
                .instance_from_state(asset, &state.parts)
                .map_err(|e| anyhow::anyhow!(e))?;
            if inst.visible {
                reserved += asset.mesh.triangle_count;
                if inst.apply_body_mask {
                    mask.extend(&asset.masked_triangles);
                }
            }
        }
        ensure!(
            reserved < limit,
            "equipment and parts alone cost {reserved} triangles; budget {limit}"
        );
        mask.extend(pattern_mask(pack, session));
        let (gear_vertices, gear_faces) = mesh_arrays_canonical(&extra_meshes);
        let derive = |locks: &BTreeSet<u32>| -> Result<_> {
            let topo = crate::reduce::build_topology_qem(
                pack,
                &character.fit_state,
                limit - reserved,
                &mask,
                locks,
            )?;
            ensure!(
                topo.body_triangles + reserved <= limit,
                "protected body {} + equipment/parts {reserved} exceeds {limit}",
                topo.body_triangles
            );
            let meshes = crate::reduce::instantiate(pack, &topo, &character.fit_state, false)?
                .0
                .remove("body")
                .context("missing reduced body")?;
            let mut vertices = vec![];
            let mut faces = vec![];
            for part in &meshes {
                let offset = vertices.len() as u32;
                vertices.extend(part.positions.iter().map(|p| p.map(f64::from)));
                faces.extend(
                    part.indices
                        .chunks_exact(3)
                        .map(|t| [t[0] + offset, t[1] + offset, t[2] + offset]),
                );
            }
            let rest = count_intersections(&vertices, &faces, &gear_vertices, &gear_faces);
            if rest != (0, false) {
                for m in extra_meshes.iter().filter(|m| {
                    m.extras["component_geometry"] == "tailored_torso"
                        || m.extras["component_geometry"] == "tailored_lower"
                        || m.extras["component_geometry"] == "tailored_arm"
                }) {
                    let (v, f) = mesh_arrays_canonical(std::slice::from_ref(m));
                    ensure!(
                        count_intersections(&vertices, &faces, &v, &f) == (0, false),
                        "reduction intersects {}; use a higher budget or revise fit",
                        m.name
                    );
                }
            }
            let motion = reduced_motion_report(pack, character, &meshes, &extra_meshes)?;
            Ok((topo, meshes, motion, rest))
        };
        let mut candidate = derive(&BTreeSet::new())?;
        let mut locked = 0;
        let (topo, _, motion, rest) = &candidate;
        let initial_pairs = motion.flexible_pairs;
        if !motion.affected_vertices.is_empty() {
            // Trace reduced skin contacts back through the QEM source map.
            // Retry once at the same budget, preserving those source points.
            let locks: BTreeSet<u32> = topo
                .body_primitives
                .iter()
                .flat_map(|p| &p.vertices)
                .enumerate()
                .filter(|(i, _)| motion.affected_vertices.contains(&(*i as u32)))
                .flat_map(|(_, v)| topo.body_clusters[v.cluster as usize].iter().copied())
                .collect();
            if let Ok(retry) = derive(&locks)
                && retry.2.flexible_pairs < motion.flexible_pairs
                && retry.2.all_pairs <= motion.all_pairs
                && retry.3 <= *rest
            {
                locked = locks.len();
                candidate = retry;
            }
        }
        let (topo, meshes, motion, (pairs, capped)) = candidate;
        body = meshes;
        metadata["body_mask"] = json!({"method":"tailored torso bands, enclosed lower skin and configured part masks","faces":mask.len()});
        metadata["budget"] = json!({"limit":limit,"reserved":reserved,"body":topo.body_triangles,
            "covered_equipment_triangles_omitted":omitted,
            "sampled_body_vs_generated_equipment":motion.clips,
            "locked_source_vertices":locked,"initial_flexible_pairs":initial_pairs,"final_flexible_pairs":motion.flexible_pairs,
            "total":topo.body_triangles+reserved,"body_render_vertices":topo.body_render_vertices,
            "reduction":"qem","rest_body_equipment_pairs":pairs,"capped":capped,
            "review":"Inspect reduced fit in motion before promotion."});
    }
    let glb = export_with_body(
        pack,
        &state,
        &character.evaluation,
        &anims,
        &extra_materials,
        &extra_meshes,
        &sockets,
        Some(&metadata),
        limit.map(|_| (body.as_slice(), &mask)),
    )?;
    if let Some(limit) = limit {
        ensure!(
            glb.report.triangle_count <= limit,
            "actual export {} exceeds {limit}",
            glb.report.triangle_count
        );
    }
    Ok(glb)
}

pub fn build_full_report(pack: &AssetPack, session: &EquipmentSession) -> Result<Value> {
    let clipping = clipping_snapshot(pack, session)?;
    let glb = export_session_glb(pack, session)?;
    let parsed = parse_glb(&glb.bytes).ok();
    let parsed_summary = parsed.map(|p| {
        let doc = &p.json;
        json!({
            "node_count": doc["nodes"].as_array().map(|a| a.len()).unwrap_or(0),
            "mesh_count": doc["meshes"].as_array().map(|a| a.len()).unwrap_or(0),
            "material_count": doc["materials"].as_array().map(|a| a.len()).unwrap_or(0),
            "skin_count": doc["skins"].as_array().map(|a| a.len()).unwrap_or(0),
            "skin_joint_count": doc["skins"][0]["joints"].as_array().map(|a| a.len()).unwrap_or(0),
            "animation_count": doc["animations"].as_array().map(|a| a.len()).unwrap_or(0),
            "animation_names": doc["animations"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default(),
        })
    });
    let mask = compute_body_mask(pack, session);
    let layers = assembly_layers_json(session);
    let mut piece_reports = Vec::new();
    for rec in &session.pieces {
        let Some(cp) = session.compiled.get(&rec.slot) else {
            continue;
        };
        piece_reports.push(json!({
            "slot": rec.slot,
            "name": rec.name,
            "layer": rec.layer,
            "equipped": rec.equipped,
            "hidden": rec.hidden,
            "recipe_id": rec.recipe_id,
            "recipe_revision": rec.recipe_revision,
            "recipe_sha256": rec.recipe_sha256,
            "recipe_file": rec.recipe_file,
            "material_overrides": rec.material_overrides,
            "validation": cp.validation,
            "rigging": cp.rigging,
            "layers": cp.layers,
            "component_reports": cp.component_reports,
            "bounds_mm": cp.bounds_mm,
            "warnings": cp.warnings,
            "auxiliary_deformation_unsupported": !cp.auxiliary_remapped.is_empty(),
            "exact_recipe_text_preserved": true,
        }));
    }
    let rig_summary = json!({
        "rig_id": pack.rig.spec.rig_id,
        "canonical_joint_count": pack.rig.spec.joints.len(),
        "recipe_contract": "las_equipment_rig_v1",
        "all_piece_weights_normalized_max4": session.compiled.values().all(|c| c.rigging["all_weights_normalized_max4"] == true),
        "unsupported_auxiliary_deformation_slots": session.pieces.iter().filter(|r| session.compiled.get(&r.slot).is_some_and(|c| !c.auxiliary_remapped.is_empty())).map(|r| r.slot.clone()).collect::<Vec<_>>(),
        "clips": session.character.clips.iter().map(|c| json!({
            "id": c.id, "label": c.label, "source": c.source, "looped": c.looped,
            "duration_s": c.duration_s, "sample_count": c.states.len(),
            "finite_transforms": c.local_matrices.iter().flatten().flatten().all(|v| v.is_finite()),
        })).collect::<Vec<_>>(),
        "deformation_modes_supported": ["rigid_single_joint", "flexible_weighted", "inherited_body_weights", "rigid_weighted", "articulated_rigid / articulated as declared by recipe rig modes"],
        "notes": "Selected character evaluated rig, existing idle/walk/guard/attack clips and las_equipment_rig_v1 skinning are reused. Auxiliary chains are not simulated; they are conservatively remapped to canonical parent joints and reported."
    });
    Ok(json!({
        "schema": "las.equipment_studio.fit_validation_report",
        "dressed_budget":{"limit":DRESSED_BUDGET,"authoring_triangles":glb.report.triangle_count,
            "check":"/api/equipment-studio/export?budget=7500","sweep":"/api/equipment-studio/sweep"},
        "schema_version": 1,
        "status": "experimental machine-readable authoring diagnostics",
        "generated_at_note": "deterministic report; no wall-clock timestamp",
        "character": session.character_summary(),
        "body_surface_context": session.character.body_surface.metadata(),
        "assembly": session.assembly_summary(),
        "assembly_measured_outer_surfaces": {
            "layers": layers,
            "assembly_outer_bounds_mm": session.assembly_summary()["assembly_measured_outer_bounds_mm"],
            "note": "Outer bounds/layer metadata are derived from generated piece geometry and recipe anchors; they report measured surfaces, not slot-compatibility claims."
        },
        "pieces": piece_reports,
        "rigging": rig_summary,
        "clipping": clipping,
        "body_mask": {
            "method": mask.method,
            "reversible_preview_toggle": true,
            "full_body_preserved": true,
            "masked_triangle_count": mask.masked_triangles.len(),
            "total_body_triangles": pack.render.indices.len() / 3,
            "masked_triangles": mask.masked_triangles,
            "covered_regions": mask.regions,
            "notes": mask.notes,
        },
        "derived_glb": {
            "format": "glb",
            "bytes": glb.bytes.len(),
            "sha256": sha256_hex(&glb.bytes),
            "authoritative": false,
            "validation": parsed_summary,
        },
        "glb_report": glb.report,
        "limitations": [
            "Authoring/fitting/diagnostics tool; plain recipes are engineering fixtures, not artistic acceptance.",
            "Saved/loaded assemblies preserve exact recipe/config text; GLB is derived and can be regenerated.",
            "Slot assignment, layer labels and measured outer surfaces do not establish garment compatibility or production readiness.",
            "Auxiliary equipment chains are remapped for conservative preview; full auxiliary deformation and cloth simulation are unsupported.",
            "Conservative body mask is reversible preview-only and never edits the canonical body.",
        ],
    }))
}

// ---------------------------------------------------------------------------
// Minimal stored ZIP writer + authoring bundle
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn zip_store(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    // Fixed DOS timestamp: 2026-12-22 00:00:00
    let dos_time: u16 = 0;
    let dos_date: u16 = ((2026 - 1980) << 9) | (12 << 5) | 22;
    for (name, data) in files {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let offset = out.len() as u32;
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&dos_time.to_le_bytes());
        central.extend_from_slice(&dos_date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

pub fn build_authoring_bundle(pack: &AssetPack, session: &EquipmentSession) -> Result<Vec<u8>> {
    let assembly = build_assembly_document(
        session,
        None,
        Some("Equipment Studio authoring bundle outfit"),
    );
    let report = build_full_report(pack, session)?;
    let evaluated_state = serde_json::to_vec_pretty(&session.character.fit_state)?;
    let schema_value = schema_json();
    let anatomy_schema = anatomy_schema_json();
    let readme = format!(
        "# Equipment Studio Authoring Bundle\n\n\
Offline authoring package for the selected character `{}` (config hash `{}`, body hash `{}`).\n\n\
## Contents\n\
- `character_config.json` — exact imported Character Studio config text (owner config, byte-for-byte).\n\
- `character_evaluated.json` — evaluated state used for unposed fit (parts ignored, rig pose not applied); rig config remains in `character_config.json`.\n\
- `anatomical_measurements.json` — versioned anatomical export v1 (mm; full torso/head/limb sections, named landmarks, ears, hands/fingers, feet/soles, joint frames, sockets, sampled contours).\n\
- `anatomical_schema.json` and `docs/equipment-studio-anatomy-v1.md` — anatomical contract docs.\n\
- `asset_generator_schema.json` — current Asset Generator recipe schema.\n\
- `outfit_assembly.json` — versioned outfit assembly referencing exact config/recipes/material overrides/layers/attachment/rigging settings.\n\
- `recipes/<slot>.json` — exact editable recipe JSON text per piece.\n\
- `reports/fit_validation_report.json` — machine-readable validation, rigging, clearance/clipping and derived GLB report.\n\
- `docs/equipment-studio.md` — Equipment Studio guide. See `docs/procedural-tailoring.md` for the tailored torso, layer order and 7,500 triangle export.\n\n\
## Offline workflow\n\
1. Read `anatomical_measurements.json`, `anatomical_schema.json` and `docs/equipment-studio-anatomy-v1.md` for the evaluated character's coordinates, landmarks, sections, joint frames and measured surfaces.\n\
2. Edit an individual `recipes/<slot>.json` against `asset_generator_schema.json`, preserving recipe schema v1 and `equipment_rig.contract = las_equipment_rig_v1`.\n\
3. Return the edited recipe JSON / `outfit_assembly.json` to Equipment Studio (`/equipment-studio`) for validation, per-piece regeneration and visual/animation diagnostics.\n\
4. Slots/layers are organizational only and do not establish compatibility; validation/rigging/clearance reports and owner visual review remain authoritative gates.\n\n\
Derived GLB is not included here; regenerate via Equipment Studio export. Generated fixture geometry is experimental engineering demonstration, not finished art.\n",
        session.character.config.name, session.character.config_hash, session.character.body_hash
    );
    let manifest = json!({
        "schema": "las.equipment_studio.authoring_bundle",
        "schema_version": 1,
        "generated_by": "Character Studio Equipment Studio",
        "character": {
            "name": session.character.config.name,
            "config_hash": session.character.config_hash,
            "config_sha256": session.character.raw_config_sha256,
            "body_hash": session.character.body_hash,
            "asset_pack": pack.asset_pack,
            "topology_sha256": pack.topology_sha256,
            "rig_id": pack.rig.spec.rig_id,
        },
        "body_surface_context": session.character.body_surface.metadata(),
        "schema_versions": {
            "anatomy": ANATOMY_SCHEMA_VERSION,
            "outfit_assembly": OUTFIT_ASSEMBLY_SCHEMA_VERSION,
            "asset_generator_recipe": las_assetgen::recipe::RECIPE_SCHEMA_VERSION,
            "fit_validation_report": 1,
        },
        "files": [
            "README.md", "manifest.json", "character_config.json", "character_evaluated.json",
            "anatomical_measurements.json", "anatomical_schema.json", "asset_generator_schema.json",
            "outfit_assembly.json", "reports/fit_validation_report.json",
            "docs/equipment-studio-anatomy-v1.md", "docs/equipment-studio.md", "docs/asset-generator.md", "docs/procedural-tailoring.md"
        ],
        "recipes": session.pieces.iter().map(|p| json!({
            "slot": p.slot, "file": format!("recipes/{}.json", safe_id(&p.slot).unwrap_or_else(|_| "piece".into())),
            "recipe_id": p.recipe_id, "recipe_sha256": p.recipe_sha256, "recipe_revision": p.recipe_revision,
            "equipped": p.equipped, "hidden": p.hidden, "layer": p.layer,
        })).collect::<Vec<_>>(),
        "authoritative_source": "character config + editable recipes + assembly; anatomical export/documentation/schema/reports are offline references; GLB is derived",
    });
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("README.md".into(), readme.into_bytes()),
        (
            "manifest.json".into(),
            serde_json::to_vec_pretty(&manifest)?,
        ),
        (
            "character_config.json".into(),
            session.character.raw_config_text.as_bytes().to_vec(),
        ),
        ("character_evaluated.json".into(), evaluated_state),
        (
            "anatomical_measurements.json".into(),
            serde_json::to_vec_pretty(&session.character.anatomy)?,
        ),
        (
            "anatomical_schema.json".into(),
            serde_json::to_vec_pretty(&anatomy_schema)?,
        ),
        (
            "asset_generator_schema.json".into(),
            serde_json::to_vec_pretty(&schema_value)?,
        ),
        (
            "outfit_assembly.json".into(),
            serde_json::to_vec_pretty(&assembly)?,
        ),
        (
            "reports/fit_validation_report.json".into(),
            serde_json::to_vec_pretty(&report)?,
        ),
        (
            "docs/equipment-studio-anatomy-v1.md".into(),
            ANATOMY_DOC_MD.as_bytes().to_vec(),
        ),
        (
            "docs/equipment-studio.md".into(),
            EQUIPMENT_STUDIO_DOC_MD.as_bytes().to_vec(),
        ),
        (
            "docs/asset-generator.md".into(),
            ASSET_GENERATOR_DOC_MD.as_bytes().to_vec(),
        ),
        (
            "docs/procedural-tailoring.md".into(),
            include_bytes!("../../../docs/procedural-tailoring.md").to_vec(),
        ),
    ];
    for rec in &session.pieces {
        let fname = format!(
            "recipes/{}.json",
            safe_id(&rec.slot).unwrap_or_else(|_| "piece".into())
        );
        files.push((fname, rec.recipe_text.as_bytes().to_vec()));
    }
    Ok(zip_store(&files))
}

pub fn index_json(session: &EquipmentSession, store_dir: &Path) -> Value {
    json!({
        "schema": "las.equipment_studio.index",
        "schema_version": EQUIPMENT_STUDIO_SCHEMA_VERSION,
        "status": "experimental authoring tooling",
        "character": session.character_summary(),
        "assembly_summary": session.assembly_summary(),
        "anatomy_schema": anatomy_schema_json(),
        "fixtures": {
            "plain_fitted_tunic": {"label": "Plain fitted tunic (engineering fixture)", "suggested_slot": "torso"},
            "plain_fitted_bracers": {"label": "Plain fitted bracers (engineering fixture)", "suggested_slot": "forearms"},
        },
        "endpoints": {
            "page": "/equipment-studio",
            "preview": "GET /api/equipment-studio/preview",
            "character_import": "POST /api/equipment-studio/character/import",
            "anatomy": "GET /api/equipment-studio/anatomy",
            "anatomy_schema": "GET /api/equipment-studio/anatomy/schema",
            "pieces_apply": "POST /api/equipment-studio/pieces/apply",
            "pieces_state": "POST /api/equipment-studio/pieces/state",
            "pieces_remove": "POST /api/equipment-studio/pieces/remove",
            "assembly": "GET /api/equipment-studio/assembly",
            "assembly_save": "POST /api/equipment-studio/assembly/save",
            "assembly_load": "POST /api/equipment-studio/assembly/load",
            "assemblies": "GET /api/equipment-studio/assemblies",
            "report": "GET /api/equipment-studio/report",
            "sweep": "GET /api/equipment-studio/sweep",
            "budgeted_glb": "GET /api/equipment-studio/export?budget=7500",
            "export_glb": "GET /api/equipment-studio/export",
            "bundle": "GET /api/equipment-studio/bundle"
        },
        "authoring_bundle_contents": [
            "character_config.json", "character_evaluated.json", "anatomical_measurements.json",
            "anatomical_schema.json", "asset_generator_schema.json", "outfit_assembly.json",
            "recipes/<slot>.json", "reports/fit_validation_report.json", "docs/equipment-studio-anatomy-v1.md",
            "docs/equipment-studio.md", "docs/asset-generator.md", "docs/procedural-tailoring.md", "README.md", "manifest.json"
        ],
        "store_dir": store_dir.display().to_string(),
    })
}

// ---------------------------------------------------------------------------
// Small unit tests for hashing/zip helpers (full integration tests live in tests/)
// ---------------------------------------------------------------------------

pub fn anatomy_doc_markdown() -> &'static str {
    ANATOMY_DOC_MD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_store_has_local_and_central_headers() {
        let bytes = zip_store(&[("a.txt".into(), b"hello".to_vec())]);
        assert_eq!(&bytes[..4], &[0x50, 0x4b, 0x03, 0x04]);
        assert!(bytes.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]));
        assert_eq!(crc32(b"hello"), 0x3610a686);
    }
}
