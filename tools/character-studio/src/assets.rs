//! Asset pack loading, validation, render-mesh construction and target cache.

use crate::animation::AnimationLibrary;
use crate::catalog::{Catalog, MeshSummary, build_catalog};
use crate::macro_model::{MacroConfig, MacroWeight, load_macro_config, resolve_macro_stack};
use crate::obj::{ParsedObj, SourceFace, parse_obj, triangulate};
use crate::parts::PartLibrary;
use crate::preset::{MPFB_PACK_LABEL, MacroProfile, SCHEMA_VERSION};
use crate::rig::Rig;
use crate::target::{SparseTarget, load_target as load_target_file};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const MATERIAL_SKIN: u8 = 0;
pub const MATERIAL_EYES: u8 = 1;
pub const MATERIAL_TEETH: u8 = 2;
pub const MATERIAL_LASHES: u8 = 3;
pub const MATERIAL_UNDERGARMENT: u8 = 4;

#[derive(Clone, Debug, Serialize)]
pub struct MaterialInfo {
    pub id: u8,
    pub key: &'static str,
    pub label: &'static str,
    pub base_color: &'static str,
    pub roughness: f32,
    pub tintable_skin: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MaterialRange {
    pub material: u8,
    pub start: usize,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct GroupInfo {
    pub name: String,
    pub faces: usize,
    pub vertices: usize,
    pub visible_in_preview: bool,
    pub role: &'static str,
}

#[derive(Clone, Debug)]
pub struct TriSource {
    pub group_id: u32,
    pub material: u8,
    pub corners: [crate::obj::Corner; 3],
}

#[derive(Clone, Debug)]
pub struct PreviewPart {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub material_id: u8,
    pub render_to_canonical: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub corners: Vec<[crate::obj::Corner; 3]>,
    pub triangle_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PreviewPartSummary {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub material_id: u8,
    pub render_vertex_count: usize,
    pub triangle_count: usize,
    pub default_visible: bool,
    pub scope: &'static str,
}

#[derive(Clone, Debug)]
pub struct RenderMesh {
    pub render_to_canonical: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material_ranges: Vec<MaterialRange>,
    pub materials: Vec<MaterialInfo>,
    pub triangle_sources: Vec<TriSource>,
    pub triangle_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct AssetHashes {
    pub base_obj_sha256: String,
    pub target_json_sha256: String,
    pub macro_json_sha256: String,
}

pub struct AssetPack {
    pub root: PathBuf,
    pub asset_pack: String,
    pub asset_label: String,
    pub topology_sha256: String,
    pub base_positions: Vec<[f32; 3]>,
    pub base_uvs: Vec<[f32; 2]>,
    pub source_faces: Vec<SourceFace>,
    pub groups: Vec<String>,
    pub group_vertices: Vec<Vec<u32>>,
    pub group_info: Vec<GroupInfo>,
    pub visible_groups: BTreeSet<String>,
    pub parsed_face_count: usize,
    pub render: RenderMesh,
    pub preview_parts: Vec<PreviewPart>,
    pub rig: Rig,
    pub animations: AnimationLibrary,
    pub parts: PartLibrary,
    pub catalog: Catalog,
    pub macro_config: MacroConfig,
    pub macro_profile: MacroProfile,
    pub macro_stack: Vec<MacroWeight>,
    pub targets_root: PathBuf,
    pub target_cache: Mutex<HashMap<String, Arc<SparseTarget>>>,
    pub custom_targets_dir: Option<PathBuf>,
    pub custom_targets_loaded: usize,
    pub hashes: AssetHashes,
    pub ground_offset_m: f32,
    pub warnings: Vec<String>,
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(hex::encode(h.finalize()))
}

fn resolve_target_in(targets_root: &Path, logical: &str) -> Result<PathBuf> {
    if logical.contains("..")
        || logical.starts_with('/')
        || logical.contains('\\')
        || logical.split('/').any(|p| p.is_empty())
    {
        bail!("unsafe target path '{logical}'");
    }
    if logical.ends_with(".target.gz") || logical.ends_with(".target") {
        let p = targets_root.join(logical);
        if p.is_file() {
            return Ok(p);
        }
        bail!("target file not found: {}", p.display());
    }
    for ext in [".target.gz", ".target"] {
        let p = targets_root.join(format!("{logical}{ext}"));
        if p.is_file() {
            return Ok(p);
        }
    }
    bail!(
        "target '{logical}' not found under {}",
        targets_root.display()
    )
}

impl AssetPack {
    pub fn load(asset_dir: &Path, custom_targets_dir: Option<&Path>) -> Result<Self> {
        let root = asset_dir
            .canonicalize()
            .with_context(|| format!("asset directory not found: {}", asset_dir.display()))?;
        let base_obj_path = root.join("3dobjs/base.obj");
        let targets_root = root.join("targets");
        let target_json_path = targets_root.join("target.json");
        let macro_json_path = targets_root.join("macrodetails/macro.json");
        for p in [&base_obj_path, &target_json_path, &macro_json_path] {
            if !p.is_file() {
                bail!("required asset file missing: {}", p.display());
            }
        }
        let base_sha = sha256_file(&base_obj_path)?;
        let target_json_sha = sha256_file(&target_json_path)?;
        let macro_json_sha = sha256_file(&macro_json_path)?;
        let asset_pack = format!("{MPFB_PACK_LABEL}-{}", &base_sha[..12]);

        let obj_text = std::fs::read_to_string(&base_obj_path)
            .with_context(|| format!("cannot read {}", base_obj_path.display()))?;
        let mut parsed = parse_obj(&obj_text)
            .with_context(|| format!("failed to parse {}", base_obj_path.display()))?;
        let parsed_face_count = parsed.faces.len();

        let macro_config = load_macro_config(&macro_json_path)?;
        let macro_profile = MacroProfile::fixed_adult_female();
        let macro_stack = resolve_macro_stack(&macro_config, &macro_profile)?;

        // Resolve and apply the fixed macro stack once to find the MPFB-style
        // feet-on-ground translation. Keep this separate from canonical target
        // application so the base mesh remains immutable afterwards.
        let mut temp = parsed.positions.clone();
        for mw in &macro_stack {
            let path = resolve_target_in(&targets_root, &mw.target)
                .with_context(|| format!("macro target {}", mw.target))?;
            let target = load_target_file(&path, temp.len())?;
            for i in 0..target.len() {
                let idx = target.indices[i] as usize;
                let d = target.deltas[i];
                let w = mw.weight as f32;
                temp[idx][0] += d[0] * w;
                temp[idx][1] += d[1] * w;
                temp[idx][2] += d[2] * w;
            }
        }
        if let Some(i) = temp
            .iter()
            .position(|p| !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite())
        {
            bail!("non-finite position after macro resolution at vertex {i}");
        }
        // MPFB feet_on_ground scans original vertex indices < 13380 (body).
        let body_min_z = temp
            .iter()
            .take(13380)
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        let ground_offset_m = -body_min_z;
        for p in &mut parsed.positions {
            p[2] += ground_offset_m;
        }

        let visible_groups: BTreeSet<String> = [
            "body",
            "helper-l-eye",
            "helper-r-eye",
            "helper-upper-teeth",
            "helper-lower-teeth",
            "helper-l-eyelashes-1",
            "helper-l-eyelashes-2",
            "helper-r-eyelashes-1",
            "helper-r-eyelashes-2",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();

        let render = build_render_mesh(&parsed, &visible_groups)?;
        let preview_parts = build_preview_parts(&parsed)?;
        let group_info = build_group_info(&parsed, &visible_groups);
        let hidden_count = group_info.iter().filter(|g| !g.visible_in_preview).count();
        let mut warnings = vec![
            "Preview starts from the unclothed hm08 base body plus built-in eye, teeth and eyelash helper meshes, matching MPFB's nude starting point so clothing can be layered later. Equip hair separately under Modular parts.".to_string(),
            "A removable opaque basic undergarment preview part can be toggled on; it is a preview layer over the untouched anatomical mesh, not fitted/skinned clothing (Phase D)."
                .to_string(),
            "Macro controls implement MPFB macro interpolation within adult bounds; ancestry controls are raw MPFB race weights.".to_string(),
        ];
        if hidden_count > 0 {
            warnings.push(format!(
                "{hidden_count} helper/joint OBJ groups are kept in canonical geometry and hidden by explicit preview masks."
            ));
        }

        let rig = Rig::load_embedded()
            .context("failed to load embedded LAS Humanoid v1 reference rig")?;
        let animations = AnimationLibrary::load_embedded(&rig.spec, &rig.weights_source_fbx_sha256)
            .context("failed to load embedded animation library")?;
        let parts_root = crate::parts::default_parts_dir();
        let mut parts = PartLibrary::load_optional(
            &rig,
            parsed.positions.len(),
            &parsed.faces,
            &parsed.groups,
            &render,
            &asset_pack,
            &parsed.topology_sha256,
            &parts_root,
        )
        .with_context(|| {
            format!(
                "failed to load modular part library {}",
                parts_root.display()
            )
        })?;
        crate::attachments::register(
            &mut parts,
            &rig,
            &parsed.positions,
            &render,
            &asset_pack,
            &parsed.topology_sha256,
        )?;
        warnings.extend(parts.warnings.iter().cloned());
        let catalog = build_catalog(
            &asset_pack,
            &parsed.topology_sha256,
            MeshSummary {
                canonical_vertices: parsed.positions.len(),
                source_faces: parsed.faces.len(),
                source_uvs: parsed.uvs.len(),
                visible_triangles: render.triangle_count,
            },
            &targets_root,
            &target_json_path,
            custom_targets_dir,
            &macro_config,
        )?;
        warnings.extend(catalog.warnings.iter().cloned());
        let custom_targets_loaded = catalog.coverage.custom_controls;

        let pack = Self {
            root,
            asset_pack,
            asset_label: MPFB_PACK_LABEL.to_string(),
            topology_sha256: parsed.topology_sha256.clone(),
            base_positions: parsed.positions.clone(),
            base_uvs: parsed.uvs.clone(),
            source_faces: parsed.faces.clone(),
            groups: parsed.groups.clone(),
            group_vertices: parsed.group_vertices.clone(),
            group_info,
            visible_groups,
            parsed_face_count,
            render,
            preview_parts,
            rig,
            animations,
            parts,
            catalog,
            macro_config,
            macro_profile,
            macro_stack,
            targets_root,
            target_cache: Mutex::new(HashMap::new()),
            custom_targets_dir: custom_targets_dir.map(Path::to_path_buf),
            custom_targets_loaded,
            hashes: AssetHashes {
                base_obj_sha256: base_sha,
                target_json_sha256: target_json_sha,
                macro_json_sha256: macro_json_sha,
            },
            ground_offset_m,
            warnings,
        };

        // Validate and preload macro targets into the cache.
        for mw in &pack.macro_stack {
            pack.load_target_cached(&mw.target)
                .with_context(|| format!("macro target {}", mw.target))?;
        }
        Ok(pack)
    }

    pub fn target_path(&self, logical: &str) -> Result<PathBuf> {
        if let Some(path) = self.catalog.target_paths.get(logical) {
            if path.is_file() {
                return Ok(path.clone());
            }
        }
        resolve_target_in(&self.targets_root, logical)
    }

    pub fn load_target_cached(&self, logical: &str) -> Result<Arc<SparseTarget>> {
        if let Some(hit) = self.target_cache.lock().unwrap().get(logical).cloned() {
            return Ok(hit);
        }
        let path = self.target_path(logical)?;
        let loaded = Arc::new(load_target_file(&path, self.base_positions.len())?);
        self.target_cache
            .lock()
            .unwrap()
            .insert(logical.to_string(), loaded.clone());
        Ok(loaded)
    }

    pub fn schema_version(&self) -> u32 {
        SCHEMA_VERSION
    }
}

fn classify_face(group: &str, _corners: &[crate::obj::Corner], _positions: &[[f32; 3]]) -> u8 {
    match group {
        "body" => MATERIAL_SKIN,
        g if g.ends_with("-eye") => MATERIAL_EYES,
        g if g.ends_with("-teeth") => MATERIAL_TEETH,
        g if g.contains("eyelashes") => MATERIAL_LASHES,
        _ => MATERIAL_SKIN,
    }
}

fn build_render_mesh(parsed: &ParsedObj, visible_groups: &BTreeSet<String>) -> Result<RenderMesh> {
    let mut records = Vec::<TriSource>::new();
    for face in &parsed.faces {
        let group = &parsed.groups[face.group_id as usize];
        if !visible_groups.contains(group) {
            continue;
        }
        let material = classify_face(group, &face.corners, &parsed.positions);
        for tri in triangulate(&face.corners) {
            records.push(TriSource {
                group_id: face.group_id,
                material,
                corners: tri,
            });
        }
    }
    // Group by material for one geometry with material ranges; deterministic
    // tie-break on group and source corner indices.
    records.sort_by(|a, b| {
        (a.material, a.group_id)
            .cmp(&(b.material, b.group_id))
            .then_with(|| {
                a.corners
                    .iter()
                    .map(|c| (c.vertex, c.uv))
                    .cmp(b.corners.iter().map(|c| (c.vertex, c.uv)))
            })
    });

    let mut vertex_lookup = HashMap::<(u32, u32), u32>::new();
    let mut render_to_canonical = Vec::<u32>::new();
    let mut uvs = Vec::<[f32; 2]>::new();
    let mut indices = Vec::<u32>::with_capacity(records.len() * 3);
    let mut ranges = Vec::<MaterialRange>::new();
    let mut current_mat: Option<u8> = None;
    let mut range_start = 0usize;

    for rec in &records {
        if current_mat != Some(rec.material) {
            if let Some(mat) = current_mat {
                ranges.push(MaterialRange {
                    material: mat,
                    start: range_start,
                    count: indices.len() - range_start,
                });
            }
            current_mat = Some(rec.material);
            range_start = indices.len();
        }
        for corner in &rec.corners {
            let key = (corner.vertex, corner.uv);
            let render_index = match vertex_lookup.get(&key) {
                Some(i) => *i,
                None => {
                    let i = render_to_canonical.len() as u32;
                    vertex_lookup.insert(key, i);
                    render_to_canonical.push(corner.vertex);
                    uvs.push(parsed.uvs[corner.uv as usize]);
                    i
                }
            };
            indices.push(render_index);
        }
    }
    if let Some(mat) = current_mat {
        ranges.push(MaterialRange {
            material: mat,
            start: range_start,
            count: indices.len() - range_start,
        });
    }

    let materials = vec![
        MaterialInfo {
            id: MATERIAL_SKIN,
            key: "skin",
            label: "Skin",
            base_color: "#c8a590",
            roughness: 0.72,
            tintable_skin: true,
        },
        MaterialInfo {
            id: MATERIAL_EYES,
            key: "eyes",
            label: "Eyes",
            base_color: "#d9d3c7",
            roughness: 0.35,
            tintable_skin: false,
        },
        MaterialInfo {
            id: MATERIAL_TEETH,
            key: "teeth",
            label: "Teeth",
            base_color: "#d8cec0",
            roughness: 0.55,
            tintable_skin: false,
        },
        MaterialInfo {
            id: MATERIAL_LASHES,
            key: "lashes",
            label: "Eyelashes",
            base_color: "#23252a",
            roughness: 0.8,
            tintable_skin: false,
        },
        MaterialInfo {
            id: MATERIAL_UNDERGARMENT,
            key: "undergarment",
            label: "Basic undergarment preview",
            base_color: "#8a909a",
            roughness: 0.9,
            tintable_skin: false,
        },
    ];

    let triangle_count = records.len();
    Ok(RenderMesh {
        render_to_canonical,
        uvs,
        indices,
        material_ranges: ranges,
        materials,
        triangle_sources: records,
        triangle_count,
    })
}

fn undergarment_face_included(corners: &[crate::obj::Corner], positions: &[[f32; 3]]) -> bool {
    // Keep whole source quads only, so the mask boundary follows topological
    // loops instead of producing split-triangle teeth. The thresholds select
    // an opaque strapless top band and shorts from the helper-tights shell;
    // arms/head/feet are excluded.
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    let mut max_abs_x = 0.0_f32;
    for corner in corners {
        let p = positions[corner.vertex as usize];
        min_z = min_z.min(p[2]);
        max_z = max_z.max(p[2]);
        max_abs_x = max_abs_x.max(p[0].abs());
    }
    let shorts = min_z >= 0.575 && max_z <= 1.005 && max_abs_x <= 0.215;
    let top = min_z >= 1.075 && max_z <= 1.305 && max_abs_x <= 0.178;
    shorts || top
}

fn build_preview_parts(parsed: &ParsedObj) -> Result<Vec<PreviewPart>> {
    let Some(tights_id) = parsed
        .groups
        .iter()
        .position(|g| g == "helper-tights")
        .map(|i| i as u32)
    else {
        return Ok(Vec::new());
    };
    let mut lookup = HashMap::<(u32, u32), u32>::new();
    let mut render_to_canonical = Vec::<u32>::new();
    let mut uvs = Vec::<[f32; 2]>::new();
    let mut indices = Vec::<u32>::new();
    let mut corners_out = Vec::<[crate::obj::Corner; 3]>::new();
    for face in &parsed.faces {
        if face.group_id != tights_id {
            continue;
        }
        if !undergarment_face_included(&face.corners, &parsed.positions) {
            continue;
        }
        for tri in triangulate(&face.corners) {
            for corner in &tri {
                let key = (corner.vertex, corner.uv);
                let ri = match lookup.get(&key) {
                    Some(i) => *i,
                    None => {
                        let i = render_to_canonical.len() as u32;
                        lookup.insert(key, i);
                        render_to_canonical.push(corner.vertex);
                        uvs.push(parsed.uvs[corner.uv as usize]);
                        i
                    }
                };
                indices.push(ri);
            }
            corners_out.push(tri);
        }
    }
    let triangle_count = corners_out.len();
    Ok(vec![PreviewPart {
        id: "basic_undergarment_preview",
        label: "Basic undergarment preview",
        description: "Removable opaque basic shorts + top preview shell on the hm08 helper-tights mesh; anatomical body mesh stays untouched and unclothed by default.",
        material_id: MATERIAL_UNDERGARMENT,
        render_to_canonical,
        uvs,
        indices,
        corners: corners_out,
        triangle_count,
    }])
}

fn build_group_info(parsed: &ParsedObj, visible_groups: &BTreeSet<String>) -> Vec<GroupInfo> {
    let mut face_counts = vec![0usize; parsed.groups.len()];
    for face in &parsed.faces {
        face_counts[face.group_id as usize] += 1;
    }
    let mut info = Vec::with_capacity(parsed.groups.len());
    for (i, name) in parsed.groups.iter().enumerate() {
        let role = if name == "body" {
            "body skin"
        } else if name == "helper-tights" {
            "hidden helper shell (not shown; clothing starts on bare body)"
        } else if name.contains("eye") && !name.contains("joint") {
            "eye/eyelash helper"
        } else if name.contains("teeth") || name.contains("tongue") {
            "mouth helper"
        } else if name.starts_with("joint") {
            "joint helper cube"
        } else if name.starts_with("helper") {
            "garment/prop helper"
        } else {
            "geometry group"
        };
        info.push(GroupInfo {
            name: name.clone(),
            faces: face_counts[i],
            vertices: parsed.group_vertices[i].len(),
            visible_in_preview: visible_groups.contains(name),
            role,
        });
    }
    info
}

#[derive(Clone, Debug, Serialize)]
pub struct AssetSummary {
    pub asset_pack: String,
    pub asset_label: String,
    pub topology_sha256: String,
    pub root: String,
    pub hashes: AssetHashes,
    pub ground_offset_m: f32,
    pub counts: BTreeMap<String, usize>,
    pub macro_profile: MacroProfile,
    pub macro_stack: Vec<MacroWeight>,
    pub warnings: Vec<String>,
}
