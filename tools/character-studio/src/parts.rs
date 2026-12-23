//! Phase F1 modular fitted garment library (MHCLO + OBJ + MHMAT) with
//! independent Rust fitting, weight transfer, skinning and coverage masks.

use crate::assets::{RenderMesh, TriSource};
use crate::attachments::{Adjustment, Attachment};
use crate::obj::{SourceFace, parse_obj, triangulate};
use crate::preset::PREVIEW_UNDERGARMENT_PART;
use crate::rig::{FittedRig, Rig, RigSolve};
use anyhow::{Context, Result, anyhow, bail, ensure};
use glam::{DMat4, DVec3};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub const PARTS_SCHEMA_VERSION: u32 = 1;
pub const ALLOWED_SLOTS: &[&str] = &[
    "head",
    "hair",
    "torso",
    "arms",
    "hands",
    "waist",
    "legs",
    "feet",
    "back",
    "accessory",
    "wrist.R",
    "wrist.L",
    "armor.chest",
    "armor.shoulder.L",
    "armor.shoulder.R",
    "armor.shin.L",
    "armor.shin.R",
    "gloves",
    "boot.L",
    "boot.R",
    "belt",
];
pub const COMMERCIAL_STATUS_APPROVED: &str = "commercial_approved";
pub const COMMERCIAL_STATUS_EXPERIMENTAL: &str = "experimental";
const MAX_MHCLO_BYTES: usize = 4 * 1024 * 1024;
const MAX_OBJ_BYTES: usize = 16 * 1024 * 1024;
const MAX_MHMAT_BYTES: usize = 1024 * 1024;
const MAX_PART_VERTICES: usize = 200_000;
const MAX_PART_UVS: usize = 300_000;
const MAX_PART_FACES: usize = 250_000;
const MAX_INFLUENCES: usize = 64;

#[derive(Clone, Debug, Serialize)]
pub struct WearAnchorEvaluation {
    pub mode: String,
    pub parent_part: Option<String>,
    pub parent_joint: Option<String>,
    pub layer_kind: Option<String>,
    pub layer_order: Option<i32>,
    pub fallback_to_body_socket: bool,
    pub label: String,
    pub parent_surface_distance_m: Option<f64>,
    pub parent_anchor_offset_m: Option<[f32; 3]>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartEvaluation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hair_fit: Option<crate::hair_fit::Report>,
    pub id: String,
    pub revision: u32,
    pub visible: bool,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub bounds: PartBounds,
    pub skin_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correction: Option<crate::f3::CorrectiveReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wear_anchor: Option<WearAnchorEvaluation>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyMaskEvaluation {
    pub apply: bool,
    pub masked_triangles: Vec<u32>,
    pub masked_triangle_count: usize,
    pub masked_source_faces: Vec<u32>,
    pub masked_source_face_count: usize,
    pub total_body_triangles: usize,
}

#[derive(Clone, Debug)]
pub struct PartInstance {
    pub fit_profile: Option<&'static str>,
    pub attachment_mode: Option<String>,
    pub attachment_parent: Option<String>,
    pub grip_parameters: crate::equipment::GripParameters,
    pub attachment_params: crate::attachments::AttachmentParams,
    pub grip_mode: crate::equipment::GripMode,
    pub grip_manual_pose: crate::equipment::GripManualPose,
    pub preset_ref: Option<crate::equipment::EquipmentPresetRef>,
    pub finger_closure: f32,
    pub pivot_m: [f64; 3],
    pub corrections: bool,
    pub adjustment: Adjustment,
    pub opacity: f32,
    pub alpha_cutoff: f32,
    pub roughness: f32,
    pub metallic: f32,
    pub version: u32,
    pub visible: bool,
    pub tint: String,
    pub hue_shift: f64,
    pub saturation: f32,
    pub brightness: f32,
    pub wireframe: bool,
    pub apply_body_mask: bool,
}

#[derive(Clone, Debug)]
pub struct ScaleRef {
    pub min_index: usize,
    pub max_index: usize,
    pub stored: f64,
}

#[derive(Clone, Debug)]
pub struct VertexBinding {
    pub indices: [u32; 3],
    pub weights: [f64; 3],
    pub offsets: [f64; 3], // MHCLO file order: x, y(up), z(depth), raw source units
}

#[derive(Clone, Debug)]
pub struct PartMesh {
    pub vertex_count: usize,
    pub render_to_vertex: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub triangle_vertices: Vec<[u32; 3]>,
    pub triangle_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartMaterial {
    pub name: String,
    pub diffuse_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    pub ao_strength: f32,
    pub opacity: f32,
    pub double_sided: bool,
    pub default_tint: String,
    pub textures: BTreeMap<String, String>, // kind -> relative file name (if present)
    pub missing_textures: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartWeightDiagnostics {
    pub garment_vertices: usize,
    pub weighted_vertices: usize,
    pub unweighted_vertices: usize,
    pub max_influences: usize,
    pub min_influences: usize,
    pub weight_sum_min: f64,
    pub weight_sum_max: f64,
    pub helper_reference_vertices: usize,
    pub references_helper_tights: bool,
}

pub struct PartAsset {
    pub attachment: Option<Attachment>,
    pub part_id: String,
    pub revision: u32,
    pub display_name: String,
    pub category: String,
    pub slots: Vec<String>,
    pub asset_pack: String,
    pub topology_sha256: String,
    pub commercial_status: String,
    pub commercial_notes: Option<String>,
    pub rigid_joint: Option<String>,
    pub license: String,
    pub license_value: Option<String>,
    pub source: String,
    pub source_asset: Option<String>,
    pub derivation_script: Option<String>,
    pub source_hashes: BTreeMap<String, String>,
    pub notes: Vec<String>,
    pub part_dir: PathBuf,
    pub mhclo_file: String,
    pub mhclo_sha256: String,
    pub obj_sha256: String,
    pub mhmat_sha256: String,
    pub mhclo_uuid: Option<String>,
    pub mhclo_author: Option<String>,
    pub mhclo_description: Option<String>,
    pub tags: Vec<String>,
    pub z_depth: i32,
    pub basemesh: String,
    pub bindings: Vec<VertexBinding>,
    pub scale_refs: [Option<ScaleRef>; 3], // x, y(up), z(depth)
    pub fallback_scale_factor: f64,
    pub delete_verts: BTreeSet<u32>,
    pub mesh: PartMesh,
    pub weights: Vec<Vec<(u16, f32)>>,
    pub weight_diagnostics: PartWeightDiagnostics,
    pub masked_triangles: Vec<u32>,
    pub masked_source_faces: Vec<u32>,
    pub material: PartMaterial,
    pub textures: BTreeMap<String, PathBuf>,
}

pub struct PartLibrary {
    pub parts: Vec<PartAsset>,
    pub by_id: HashMap<String, usize>,
    pub warnings: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn validate_rel_path(rel: &str) -> Result<()> {
    ensure!(
        !rel.is_empty() && rel.len() <= 240,
        "invalid empty/too-long part file path"
    );
    ensure!(
        !rel.starts_with('/') && !rel.starts_with('\\') && !rel.contains('\\'),
        "part file path must be relative to the asset directory: '{rel}'"
    );
    ensure!(
        !rel.contains("..") && !rel.contains('\0'),
        "part file path traversal is not allowed: '{rel}'"
    );
    ensure!(
        !rel.split('/').any(|part| part.is_empty() || part == "."),
        "part file path contains an empty or '.' component: '{rel}'"
    );
    Ok(())
}

fn confined_path(dir: &Path, rel: &str, allowed_exts: &[&str]) -> Result<PathBuf> {
    validate_rel_path(rel)?;
    let lower = rel.to_ascii_lowercase();
    ensure!(
        allowed_exts.iter().any(|ext| lower.ends_with(ext)),
        "unsupported part file extension for '{rel}' (allowed: {allowed_exts:?})"
    );
    let path = dir.join(rel);
    ensure!(path.is_file(), "part file not found: {}", path.display());
    let canonical_dir = dir
        .canonicalize()
        .with_context(|| format!("cannot resolve part directory {}", dir.display()))?;
    let canonical_path = path
        .canonicalize()
        .with_context(|| format!("cannot resolve part file {}", path.display()))?;
    ensure!(
        canonical_path.starts_with(&canonical_dir),
        "part file path escapes asset directory: '{rel}'"
    );
    Ok(canonical_path)
}

fn parse_hex_tint(s: &str) -> Result<String, String> {
    let trimmed = s.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        Ok(trimmed.to_ascii_uppercase())
    } else {
        Err(format!("invalid tint hex '{s}' (expected #RRGGBB)"))
    }
}

fn srgb_to_linear_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn parse_hex_srgb(hex: &str) -> [f32; 3] {
    let bytes = hex.as_bytes();
    let parse = |i: usize| -> f32 {
        let s = std::str::from_utf8(&bytes[i..i + 2]).unwrap_or("00");
        u8::from_str_radix(s, 16).unwrap_or(0) as f32 / 255.0
    };
    if bytes.len() == 7 && bytes[0] == b'#' {
        [parse(1), parse(3), parse(5)]
    } else {
        [0.8, 0.8, 0.8]
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= 1e-8 {
        0.0
    } else if (max - r).abs() <= 1e-8 {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() <= 1e-8 {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    let s = if max <= 1e-8 { 0.0 } else { delta / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h6.rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h6 as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// Documented part tint colour pipeline: start from an sRGB `#RRGGBB` target
/// tint, rotate HSV hue by `hue_shift` degrees, multiply HSV saturation and
/// value by `saturation`/`brightness`, clamp to the sRGB cube, then convert to
/// linear RGB for glTF `baseColorFactor`. Alpha is the material opacity.
pub fn effective_tint_linear_rgba(
    tint: &str,
    hue_shift: f64,
    saturation: f32,
    brightness: f32,
    opacity: f32,
) -> [f32; 4] {
    let [r, g, b] = parse_hex_srgb(tint);
    let (h, s, v) = rgb_to_hsv(r, g, b);
    let h2 = (h as f64 + hue_shift / 360.0).rem_euclid(1.0) as f32;
    let s2 = (s * saturation).clamp(0.0, 1.0);
    let v2 = (v * brightness).clamp(0.0, 1.0);
    let out = hsv_to_rgb(h2, s2, v2);
    [
        srgb_to_linear_channel(out[0]),
        srgb_to_linear_channel(out[1]),
        srgb_to_linear_channel(out[2]),
        opacity.clamp(0.0, 1.0),
    ]
}

fn part_manifest(dir: &Path) -> Result<Value> {
    let path = dir.join("part.json");
    ensure!(
        path.is_file(),
        "part descriptor missing: {}",
        path.display()
    );
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))
}

fn parse_mhclo(text: &str, base_vertex_count: usize) -> Result<MhcloParsed> {
    ensure!(
        text.len() <= MAX_MHCLO_BYTES,
        "MHCLO file exceeds {MAX_MHCLO_BYTES} bytes"
    );
    let mut license_comment: Option<String> = None;
    let mut author: Option<String> = None;
    let mut description: Option<String> = None;
    let mut obj_file: Option<String> = None;
    let mut material_file: Option<String> = None;
    let mut uuid: Option<String> = None;
    let mut tags = Vec::new();
    let mut basemesh: Option<String> = None;
    let mut z_depth: i32 = 50;
    let mut scale_lines: [Option<String>; 3] = [None, None, None];
    let mut bindings = Vec::<VertexBinding>::new();
    let mut delete_verts = BTreeSet::<u32>::new();
    let mut delete_mode = false;
    let mut delete_last: Option<u32> = None;
    let mut delete_pending_dash = false;
    let mut in_verts = false;
    let mut verts_first: Option<usize> = None;
    let mut vertexboneweights: Option<String> = None;

    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            in_verts = false;
            delete_mode = false;
            delete_pending_dash = false;
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        if words[0].starts_with('#') {
            // Header metadata comments: strict explicit prefix forms.
            if words[0] == "#" && words.len() > 2 {
                let key = words[1].trim_end_matches(':').to_ascii_lowercase();
                if key == "license" {
                    let value = words[2..].join(" ");
                    let normalized = value
                        .trim()
                        .trim_start_matches(':')
                        .trim()
                        .to_ascii_uppercase();
                    if !normalized.is_empty() {
                        license_comment = Some(normalized);
                    }
                } else if key == "author" {
                    author.get_or_insert_with(|| words[2..].join(" "));
                } else if key == "description" {
                    description.get_or_insert_with(|| words[2..].join(" "));
                }
            }
            continue;
        }
        if in_verts {
            if words[0] == "material" {
                ensure!(
                    words.len() >= 2,
                    "line {}: material needs a file path",
                    line_no + 1
                );
                material_file = Some(words[1].to_string());
                continue;
            }
            if words[0].starts_with("vertexboneweights") {
                ensure!(
                    words.len() >= 2,
                    "line {}: vertexboneweights needs a file path",
                    line_no + 1
                );
                vertexboneweights = Some(words[1].to_string());
                continue;
            }
            if !words[0].chars().all(|c| c.is_ascii_digit()) {
                in_verts = false;
                // fall through to parse the terminator line if blank/comment
                continue;
            }
            ensure!(
                bindings.len() < MAX_PART_VERTICES,
                "MHCLO vertex mapping exceeds {MAX_PART_VERTICES} entries"
            );
            if words.len() == 1 {
                let v = words[0]
                    .parse::<u32>()
                    .map_err(|_| anyhow!("line {}: bad vertex index", line_no + 1))?;
                ensure!(
                    (v as usize) < base_vertex_count,
                    "line {}: base vertex index {v} out of range ({base_vertex_count})",
                    line_no + 1
                );
                bindings.push(VertexBinding {
                    indices: [v, v, v],
                    weights: [1.0, 0.0, 0.0],
                    offsets: [0.0; 3],
                });
            } else if words.len() >= 9 {
                let mut idx = [0u32; 3];
                let mut weights = [0.0_f64; 3];
                let mut offsets = [0.0_f64; 3];
                for k in 0..3 {
                    idx[k] = words[k].parse::<u32>().map_err(|_| {
                        anyhow!("line {}: bad base vertex index '{}'", line_no + 1, words[k])
                    })?;
                    ensure!(
                        (idx[k] as usize) < base_vertex_count,
                        "line {}: base vertex index {} out of range ({base_vertex_count})",
                        line_no + 1,
                        idx[k]
                    );
                    weights[k] = words[3 + k].parse::<f64>().map_err(|_| {
                        anyhow!(
                            "line {}: bad mapping weight '{}'",
                            line_no + 1,
                            words[3 + k]
                        )
                    })?;
                    offsets[k] = words[6 + k].parse::<f64>().map_err(|_| {
                        anyhow!(
                            "line {}: bad mapping offset '{}'",
                            line_no + 1,
                            words[6 + k]
                        )
                    })?;
                    ensure!(
                        weights[k].is_finite() && offsets[k].is_finite(),
                        "line {}: non-finite mapping value",
                        line_no + 1
                    );
                    ensure!(
                        (weights[k] >= -10.0) && (weights[k] <= 10.0),
                        "line {}: mapping weight {} outside sane bounds [-10,10]",
                        line_no + 1,
                        weights[k]
                    );
                    ensure!(
                        offsets[k].abs() < 10.0,
                        "line {}: mapping offset {} outside sane bounds",
                        line_no + 1,
                        offsets[k]
                    );
                }
                let sum: f64 = weights.iter().sum();
                ensure!(
                    (sum - 1.0).abs() < 1e-3,
                    "line {}: mapping weights sum to {sum} (expected 1)",
                    line_no + 1
                );
                bindings.push(VertexBinding {
                    indices: idx,
                    weights,
                    offsets,
                });
            } else {
                bail!(
                    "line {}: vertex mapping must have 1 or >=9 fields, got {}",
                    line_no + 1,
                    words.len()
                );
            }
            continue;
        }
        if delete_mode {
            if !words[0].chars().all(|c| c.is_ascii_digit()) && words[0] != "-" {
                delete_mode = false;
                delete_pending_dash = false;
                // fall through to key handling
            } else {
                for tok in words {
                    if tok == "-" {
                        ensure!(
                            !delete_pending_dash && delete_last.is_some(),
                            "line {}: malformed delete_verts range",
                            line_no + 1
                        );
                        delete_pending_dash = true;
                    } else {
                        let v = tok.parse::<u32>().map_err(|_| {
                            anyhow!("line {}: bad delete_verts index '{tok}'", line_no + 1)
                        })?;
                        ensure!(
                            (v as usize) < base_vertex_count,
                            "line {}: delete_verts index {v} out of range ({base_vertex_count})",
                            line_no + 1
                        );
                        if delete_pending_dash {
                            let start = delete_last.unwrap();
                            ensure!(
                                v >= start,
                                "line {}: reverse delete_verts range",
                                line_no + 1
                            );
                            ensure!(
                                (v as usize - start as usize) < base_vertex_count,
                                "line {}: delete_verts range too large",
                                line_no + 1
                            );
                            for x in start..=v {
                                delete_verts.insert(x);
                            }
                            delete_pending_dash = false;
                        } else {
                            delete_verts.insert(v);
                        }
                        delete_last = Some(v);
                    }
                }
                ensure!(
                    delete_verts.len() <= base_vertex_count,
                    "delete_verts exceeds base vertex count"
                );
                continue;
            }
        }
        // Key/value lines outside sections.
        let key = words[0];
        ensure!(
            !key.is_empty() && !key.starts_with('-'),
            "line {}: malformed MHCLO line",
            line_no + 1
        );
        match key {
            "name" => {
                ensure!(words.len() >= 2, "line {}: name needs a value", line_no + 1);
            }
            "uuid" => {
                ensure!(words.len() >= 2, "line {}: uuid needs a value", line_no + 1);
                uuid = Some(words[1].to_string());
            }
            "author" => {
                if words.len() >= 2 {
                    author.get_or_insert_with(|| words[1..].join(" "));
                }
            }
            "description" => {
                if words.len() >= 2 {
                    description.get_or_insert_with(|| words[1..].join(" "));
                }
            }
            "obj_file" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: obj_file needs a path",
                    line_no + 1
                );
                obj_file = Some(words[1].to_string());
            }
            "material" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: material needs a path",
                    line_no + 1
                );
                material_file = Some(words[1].to_string());
            }
            "basemesh" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: basemesh needs a value",
                    line_no + 1
                );
                basemesh = Some(words[1].to_string());
            }
            "tag" => {
                for t in &words[1..] {
                    tags.push(t.to_ascii_lowercase());
                }
            }
            "z_depth" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: z_depth needs a value",
                    line_no + 1
                );
                z_depth = words[1]
                    .parse::<i32>()
                    .map_err(|_| anyhow!("line {}: bad z_depth", line_no + 1))?;
            }
            "max_pole" | "basemesh_license" => {}
            "x_scale" | "y_scale" | "z_scale" => {
                ensure!(
                    words.len() >= 4,
                    "line {}: {key} needs min max distance",
                    line_no + 1
                );
                let slot = match key {
                    "x_scale" => 0,
                    "y_scale" => 1,
                    _ => 2,
                };
                ensure!(
                    scale_lines[slot].is_none(),
                    "line {}: duplicate {key}",
                    line_no + 1
                );
                scale_lines[slot] = Some(words[1..4].join(" "));
            }
            "verts" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: verts requires a starting index argument",
                    line_no + 1
                );
                let first = words[1].parse::<usize>().unwrap_or(0);
                ensure!(
                    first == 0 && bindings.is_empty(),
                    "line {}: only verts 0 starting from vertex zero is supported",
                    line_no + 1
                );
                verts_first = Some(first);
                in_verts = true;
            }
            "delete_verts" => {
                delete_mode = true;
                delete_last = None;
                delete_pending_dash = false;
            }
            "vertexboneweights_file" => {
                if words.len() >= 2 {
                    vertexboneweights = Some(words[1].to_string());
                }
            }
            other => bail!(
                "line {}: unsupported MHCLO key '{other}' (strict F1 parser)",
                line_no + 1
            ),
        }
    }
    ensure!(
        verts_first.is_some(),
        "MHCLO has no vertex mapping section (verts 0)"
    );
    ensure!(
        !bindings.is_empty(),
        "MHCLO vertex mapping section is empty"
    );
    ensure!(obj_file.is_some(), "MHCLO has no required obj_file key");
    ensure!(
        !delete_pending_dash,
        "MHCLO delete_verts ends with a dangling '-'"
    );
    let mut scale_refs: [Option<ScaleRef>; 3] = [None, None, None];
    for (i, line) in scale_lines.iter().enumerate() {
        if let Some(line) = line {
            let p: Vec<&str> = line.split_whitespace().collect();
            let min_index = p[0]
                .parse::<usize>()
                .map_err(|_| anyhow!("bad scale min index"))?;
            let max_index = p[1]
                .parse::<usize>()
                .map_err(|_| anyhow!("bad scale max index"))?;
            let stored = p[2]
                .parse::<f64>()
                .map_err(|_| anyhow!("bad scale distance"))?;
            ensure!(
                min_index < base_vertex_count && max_index < base_vertex_count,
                "scale reference vertex out of range"
            );
            ensure!(
                min_index != max_index,
                "scale reference vertices must differ"
            );
            ensure!(
                stored.is_finite() && stored > 1e-6 && stored < 100.0,
                "invalid stored scale distance {stored}"
            );
            scale_refs[i] = Some(ScaleRef {
                min_index,
                max_index,
                stored,
            });
        }
    }
    Ok(MhcloParsed {
        uuid: uuid.clone(),
        author,
        description,
        license: license_comment,
        obj_file: obj_file.unwrap(),
        material_file,
        tags,
        basemesh,
        z_depth,
        scale_refs,
        bindings,
        delete_verts,
        vertexboneweights,
        parsed_uuid: uuid,
    })
}

struct MhcloParsed {
    uuid: Option<String>,
    author: Option<String>,
    description: Option<String>,
    license: Option<String>,
    obj_file: String,
    material_file: Option<String>,
    tags: Vec<String>,
    basemesh: Option<String>,
    z_depth: i32,
    scale_refs: [Option<ScaleRef>; 3],
    bindings: Vec<VertexBinding>,
    delete_verts: BTreeSet<u32>,
    vertexboneweights: Option<String>,
    parsed_uuid: Option<String>,
}

fn parse_mhmat(text: &str) -> Result<PartMaterial> {
    ensure!(
        text.len() <= MAX_MHMAT_BYTES,
        "MHMAT file exceeds {MAX_MHMAT_BYTES} bytes"
    );
    let mut name = "unnamed_part_material".to_string();
    let mut diffuse = [0.8_f32; 3];
    let mut roughness = 0.7_f32;
    let mut metallic = 0.0_f32;
    let mut normal_strength = 1.0_f32;
    let mut ao_strength = 1.0_f32;
    let mut opacity = 1.0_f32;
    let mut backface_cull = true;
    let mut textures = BTreeMap::new();
    let mut missing = Vec::new();
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let key = words[0];
        match key {
            "name" => {
                if words.len() >= 2 {
                    name = words[1..].join(" ");
                }
            }
            "description"
            | "uuid"
            | "license"
            | "author"
            | "homepage"
            | "tag"
            | "shader"
            | "shaderParam"
            | "shaderConfig"
            | "litsphereTexture"
            | "blendMaterial"
            | "diffuseIntensity"
            | "bumpmapIntensity"
            | "displacementmapIntensity"
            | "specularmapIntensity"
            | "opacitymapIntensity"
            | "emissionIntensity"
            | "subsurfaceIntensity"
            | "ambientColor"
            | "specularColor"
            | "emissiveColor"
            | "viewPortColor"
            | "shininess"
            | "translucency"
            | "alphaToCoverage"
            | "castShadows"
            | "receiveShadows"
            | "shadeless"
            | "wireframe"
            | "transparent"
            | "depthless"
            | "sssEnabled"
            | "sssRScale"
            | "sssGScale"
            | "sssBScale"
            | "bumpmapTexture"
            | "displacementmapTexture"
            | "specularmapTexture"
            | "transmissionmapTexture"
            | "roughnessmapTexture"
            | "metallicmapTexture"
            | "emissionColorMapTexture"
            | "emissionStrengthMapTexture"
            | "subsurfaceColorMapTexture"
            | "subsurfaceStrengthMapTexture" => {}
            "diffuseColor" => {
                ensure!(
                    words.len() >= 4,
                    "line {}: diffuseColor needs r g b",
                    line_no + 1
                );
                for k in 0..3 {
                    let v = words[1 + k]
                        .parse::<f32>()
                        .map_err(|_| anyhow!("line {}: bad diffuseColor", line_no + 1))?;
                    ensure!(
                        v.is_finite() && (0.0..=1.0).contains(&v),
                        "line {}: diffuseColor out of [0,1]",
                        line_no + 1
                    );
                    diffuse[k] = v;
                }
            }
            "roughness" => {
                ensure!(words.len() >= 2, "line {}: roughness missing", line_no + 1);
                roughness = words[1]
                    .parse::<f32>()
                    .map_err(|_| anyhow!("line {}: bad roughness", line_no + 1))?;
                ensure!(
                    roughness.is_finite() && (0.0..=1.0).contains(&roughness),
                    "roughness out of [0,1]"
                );
            }
            "metallic" => {
                ensure!(words.len() >= 2, "line {}: metallic missing", line_no + 1);
                metallic = words[1]
                    .parse::<f32>()
                    .map_err(|_| anyhow!("line {}: bad metallic", line_no + 1))?;
                ensure!(
                    metallic.is_finite() && (0.0..=1.0).contains(&metallic),
                    "metallic out of [0,1]"
                );
            }
            "opacity" => {
                ensure!(words.len() >= 2, "line {}: opacity missing", line_no + 1);
                opacity = words[1]
                    .parse::<f32>()
                    .map_err(|_| anyhow!("line {}: bad opacity", line_no + 1))?;
                ensure!(
                    opacity.is_finite() && (0.0..=1.0).contains(&opacity),
                    "opacity out of [0,1]"
                );
            }
            "backfaceCull" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: backfaceCull missing",
                    line_no + 1
                );
                let v = words[1].to_ascii_lowercase();
                backface_cull = matches!(v.as_str(), "true" | "t" | "1");
            }
            "diffuseTexture"
            | "diffusemapTexture"
            | "albedoTexture"
            | "albedoMapTexture"
            | "basecolorTexture"
            | "basecolorMapTexture" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: diffuse texture path missing",
                    line_no + 1
                );
                textures.insert("diffuse".to_string(), words[1].to_string());
            }
            "normalmapTexture" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: normalmapTexture missing",
                    line_no + 1
                );
                textures.insert("normal".to_string(), words[1].to_string());
            }
            "aomapTexture" => {
                ensure!(
                    words.len() >= 2,
                    "line {}: aomapTexture missing",
                    line_no + 1
                );
                textures.insert("ao".to_string(), words[1].to_string());
            }
            "normalmapIntensity" => {
                ensure!(words.len() >= 2, "line {}: intensity missing", line_no + 1);
                let v = words[1].parse::<f32>().unwrap_or(f32::NAN);
                ensure!(
                    v.is_finite() && (0.0..=4.0).contains(&v),
                    "line {}: normalmapIntensity out of [0,4]",
                    line_no + 1
                );
                normal_strength = v;
            }
            "aomapIntensity" => {
                ensure!(words.len() >= 2, "line {}: intensity missing", line_no + 1);
                let v = words[1].parse::<f32>().unwrap_or(f32::NAN);
                ensure!(
                    v.is_finite() && (0.0..=4.0).contains(&v),
                    "line {}: aomapIntensity out of [0,4]",
                    line_no + 1
                );
                ao_strength = v;
            }
            other => {
                // Unknown material keys are explicit warnings rather than silent CC0 assumptions.
                if other.contains("Texture") || other.contains("texture") {
                    missing.push(format!("unsupported material key {other}"));
                }
            }
        }
    }
    Ok(PartMaterial {
        name,
        diffuse_color: diffuse,
        roughness,
        metallic,
        normal_strength,
        ao_strength,
        opacity,
        double_sided: !backface_cull,
        default_tint: "#FFFFFF".to_string(),
        textures,
        missing_textures: missing,
    })
}

impl PartAsset {
    pub fn rest_positions(
        &self,
        inst: &PartInstance,
        base: &[f32],
        fitted: Option<&FittedRig>,
    ) -> Result<Vec<[f32; 3]>> {
        if let Some(a) = &self.attachment {
            if a.fit_profile.is_some() {
                return Ok(a.hair_bind(base, inst.fit_profile)?.0);
            }
            return a.positions(
                base,
                fitted.context("attachment requires a fitted rig")?,
                crate::attachments::ItemPlacement {
                    mode: inst.attachment_mode.as_deref(),
                    adjustment: inst.adjustment,
                    pivot_m: inst.pivot_m,
                    seat_offset_m: inst.grip_parameters.handle_seat_offset_m,
                    params: Some(&inst.attachment_params),
                },
            );
        }
        fit_vertex_positions(
            &self.bindings,
            &self.scale_refs,
            self.fallback_scale_factor,
            base,
        )
    }

    /// Named-mode rigid equipment (shield) follows the active mode's support
    /// joint (hand or forearm) while retaining the shared LAS skeleton. Other
    /// parts keep their transferred weights unchanged.
    pub fn mode_support_joint_index(&self, rig: &FittedRig, inst: &PartInstance) -> Option<usize> {
        let attachment = self.attachment.as_ref()?;
        if !attachment.is_rigid_single_joint() {
            return None;
        }
        if !self.weights.iter().all(|w| w.len() == 1 && w[0].1 == 1.0) {
            return None;
        }
        let mode = inst.attachment_mode.as_deref()?;
        let idx = attachment.support_joint_index(rig, Some(mode));
        Some(idx)
    }

    pub fn evaluate(
        &self,
        inst: &PartInstance,
        base_positions: &[f32],
        fitted: Option<&FittedRig>,
        solve: Option<&RigSolve>,
        body_mesh: Option<(&[f32], &RenderMesh)>,
    ) -> Result<PartEvaluation> {
        let start = std::time::Instant::now();
        let vertex_count = self.mesh.vertex_count;
        let (mut rest_positions, hair_fit) =
            if let Some(a) = self.attachment.as_ref().filter(|a| a.fit_profile.is_some()) {
                let (points, report) = a.hair_bind(base_positions, inst.fit_profile)?;
                (points, Some(report))
            } else {
                (self.rest_positions(inst, base_positions, fitted)?, None)
            };
        ensure!(
            rest_positions.len() == vertex_count,
            "part fitted vertex count mismatch"
        );
        let mut correction = None;
        if inst.visible && inst.corrections && self.part_id == "cc0_elegant_blouse" {
            let names: Vec<String> = fitted
                .map(|f| f.joints.iter().map(|j| j.name.clone()).collect())
                .unwrap_or_default();
            correction = crate::f3::apply_blouse_corrective(
                &mut rest_positions,
                &self.weights,
                fitted,
                solve,
                &names,
                body_mesh,
            )
            .map_err(|e| anyhow::anyhow!(e))?;
        }
        let mut skinned = Vec::<[f32; 3]>::new();
        if let (Some(fitted), Some(solve)) = (fitted, solve) {
            let skin_matrices: Vec<DMat4> = fitted
                .joints
                .iter()
                .enumerate()
                .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
                .collect();
            skinned.reserve(vertex_count);
            let mode_joint = self.mode_support_joint_index(fitted, inst);
            for (vi, entries) in self.weights.iter().enumerate() {
                let p = DVec3::new(
                    rest_positions[vi][0] as f64,
                    rest_positions[vi][1] as f64,
                    rest_positions[vi][2] as f64,
                );
                let q = if let Some(jidx) = mode_joint {
                    skin_matrices[jidx].transform_point3(p)
                } else {
                    let mut q = DVec3::ZERO;
                    for &(jidx, w) in entries {
                        let m = skin_matrices[jidx as usize];
                        q += m.transform_point3(p) * w as f64;
                    }
                    q
                };
                ensure!(
                    q.is_finite(),
                    "non-finite skinned part position for '{}' vertex {vi}",
                    self.part_id
                );
                skinned.push([q.x as f32, q.y as f32, q.z as f32]);
            }
            rest_positions = skinned;
        }
        let normals_by_vertex = part_smooth_normals(&self.mesh, &rest_positions)?;
        let mut positions = Vec::with_capacity(self.mesh.render_to_vertex.len() * 3);
        let mut normals = Vec::with_capacity(self.mesh.render_to_vertex.len() * 3);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for &vi in &self.mesh.render_to_vertex {
            let p = rest_positions[vi as usize];
            let n = normals_by_vertex[vi as usize];
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
            positions.extend_from_slice(&p);
            normals.extend_from_slice(&n);
        }
        let skin_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok(PartEvaluation {
            hair_fit,
            id: self.part_id.clone(),
            revision: self.revision,
            visible: inst.visible,
            positions,
            normals,
            bounds: PartBounds { min, max },
            skin_ms,
            correction,
            wear_anchor: None,
        })
    }

    pub fn manifest_info(&self) -> Value {
        json!({
            "attachment": self.attachment,
            "part_id": self.part_id,
            "revision": self.revision,
            "display_name": self.display_name,
            "category": self.category,
            "slots": self.slots,
            "asset_pack": self.asset_pack,
            "topology_sha256": self.topology_sha256,
            "commercial_status": self.commercial_status,
            "commercial_notes": self.commercial_notes,
            "rigid_joint": self.rigid_joint,
            "license": self.license,
            "license_declared": self.license_value,
            "source": self.source,
            "source_asset": self.source_asset,
            "derivation_script": self.derivation_script,
            "source_hashes": self.source_hashes,
            "z_depth": self.z_depth,
            "basemesh": self.basemesh,
            "hashes": {
                "mhclo_sha256": self.mhclo_sha256,
                "obj_sha256": self.obj_sha256,
                "mhmat_sha256": self.mhmat_sha256,
            },
            "mesh": {
                "vertex_count": self.mesh.vertex_count,
                "render_vertex_count": self.mesh.render_to_vertex.len(),
                "triangle_count": self.mesh.triangle_count,
            },
            "mapping": {
                "mapping_count": self.bindings.len(),
                "direct_bindings": self.bindings.iter().filter(|b| b.indices[0] == b.indices[1] && b.indices[1] == b.indices[2]).count(),
                "weighted_bindings": self.bindings.iter().filter(|b| !(b.indices[0] == b.indices[1] && b.indices[1] == b.indices[2])).count(),
                "scaffold_scale_refs": self.scale_refs.iter().map(|r| r.as_ref().map(|x| json!({"min": x.min_index, "max": x.max_index, "stored": x.stored})).unwrap_or(Value::Null)).collect::<Vec<Value>>(),
            },
            "weights": self.weight_diagnostics,
            "mask": {
                "delete_vert_count": self.delete_verts.len(),
                "masked_body_triangles": self.masked_triangles.len(),
                "masked_source_faces": self.masked_source_faces.len(),
                "policy": "visible body triangle hidden only when all 3 canonical vertices are in MHCLO delete_verts",
            },
            "material": {
                "name": self.material.name,
                "roughness": self.material.roughness,
                "metallic": self.material.metallic,
                "normal_strength": self.material.normal_strength,
                "ao_strength": self.material.ao_strength,
                "opacity": self.material.opacity,
                "double_sided": self.material.double_sided,
                "default_tint": self.material.default_tint,
                "textures_present": self.textures.keys().collect::<Vec<_>>(),
                "missing_textures": self.material.missing_textures,
            },
            "files": {
                "mhclo": self.mhclo_file,
                "asset_dir": self.part_dir.display().to_string(),
            },
        })
    }

    pub fn summary(&self) -> Value {
        let material = &self.material;
        let textures: BTreeMap<String, Value> = self
            .textures
            .keys()
            .map(|kind| {
                (
                    kind.clone(),
                    json!({
                        "url": format!("/api/parts/{}/texture/{}", self.part_id, kind),
                        "available": true,
                    }),
                )
            })
            .collect();
        json!({
            "schema_version": PARTS_SCHEMA_VERSION,
            "attachment": self.attachment,
            "part_id": self.part_id,
            "revision": self.revision,
            "display_name": self.display_name,
            "category": self.category,
            "slots": self.slots,
            "asset_pack": self.asset_pack,
            "topology_sha256": self.topology_sha256,
            "commercial_status": self.commercial_status,
            "commercial_notes": self.commercial_notes,
            "rigid_joint": self.rigid_joint,
            "license": self.license,
            "license_declared": self.license_value,
            "source": self.source,
            "source_asset": self.source_asset,
            "derivation_script": self.derivation_script,
            "source_hashes": self.source_hashes,
            "notes": self.notes,
            "z_depth": self.z_depth,
            "basemesh": self.basemesh,
            "hashes": {
                "mhclo_sha256": self.mhclo_sha256,
                "obj_sha256": self.obj_sha256,
                "mhmat_sha256": self.mhmat_sha256,
            },
            "mesh": {
                "vertex_count": self.mesh.vertex_count,
                "render_vertex_count": self.mesh.render_to_vertex.len(),
                "triangle_count": self.mesh.triangle_count,
                "render_to_vertex": self.mesh.render_to_vertex,
                "uvs": self.mesh.uvs.iter().flatten().copied().collect::<Vec<f32>>(),
                "indices": self.mesh.indices,
                "triangle_vertices": self.mesh.triangle_vertices,
            },
            "weights": self.weights.iter().map(|entries| {
                entries.iter().map(|(j, w)| json!([j, w])).collect::<Vec<Value>>()
            }).collect::<Vec<Vec<Value>>>(),
            "weight_diagnostics": self.weight_diagnostics,
            "mask": {
                "delete_vert_count": self.delete_verts.len(),
                "masked_body_triangles": self.masked_triangles,
                "masked_triangle_count": self.masked_triangles.len(),
                "masked_source_faces": self.masked_source_faces,
                "masked_source_face_count": self.masked_source_faces.len(),
                "face_inclusion_policy": "hide visible body triangle iff all 3 canonical vertices are in MHCLO delete_verts; source faces use same all-corners rule in body group",
                "diagnostics_work_when_masks_disabled": true,
            },
            "material": {
                "name": material.name,
                "diffuse_color": material.diffuse_color,
                "roughness": material.roughness,
                "metallic": material.metallic,
                "normal_strength": material.normal_strength,
                "ao_strength": material.ao_strength,
                "opacity": material.opacity,
                "double_sided": material.double_sided,
                "default_tint": material.default_tint,
                "textures": textures,
                "missing_textures": material.missing_textures,
                "texture_url_pattern": "/api/parts/<part_id>/texture/<diffuse|normal|ao>",
            },
            "fit": {
                "mapping_count": self.bindings.len(),
                "direct_bindings": self.bindings.iter().filter(|b| b.indices[0] == b.indices[1] && b.indices[1] == b.indices[2]).count(),
                "weighted_bindings": self.bindings.iter().filter(|b| !(b.indices[0] == b.indices[1] && b.indices[1] == b.indices[2])).count(),
                "scale_refs": self.scale_refs.iter().map(|r| r.as_ref().map(|x| json!({"min": x.min_index, "max": x.max_index, "stored": x.stored})).unwrap_or(Value::Null)).collect::<Vec<Value>>(),
                "fallback_scale_factor": self.fallback_scale_factor,
                "formula": if self.attachment.is_some() {"fit in LAS bind space, then posed_parent * inverse_bind"} else {"fitted = sum(mapping.weight * morphed_canonical_position) + canonical_offset; canonical_offset = (-dx*x_size, dz*z_size, dy*y_size), x_size=|Δx|/x_scale, y_size=|Δz|/y_scale, z_size=|Δy|/z_scale (MHCLO y=up/z=depth map to canonical z/y)"},
            },
        })
    }
}

fn fit_vertex_positions(
    bindings: &[VertexBinding],
    scale_refs: &[Option<ScaleRef>; 3],
    fallback_scale_factor: f64,
    base_positions: &[f32],
) -> Result<Vec<[f32; 3]>> {
    let vertex_count = base_positions.len() / 3;
    let base = |i: usize| -> [f64; 3] {
        [
            base_positions[i * 3] as f64,
            base_positions[i * 3 + 1] as f64,
            base_positions[i * 3 + 2] as f64,
        ]
    };
    let mut size = [fallback_scale_factor; 3];
    // MHCLO axes: x -> canonical x, y(up) -> canonical z, z(depth) -> canonical y.
    for (slot, ref_opt) in scale_refs.iter().enumerate() {
        if let Some(r) = ref_opt {
            let a = base(r.min_index);
            let b = base(r.max_index);
            let diff = match slot {
                0 => (a[0] - b[0]).abs(),
                1 => (a[2] - b[2]).abs(),
                _ => (a[1] - b[1]).abs(),
            };
            size[slot] = diff / r.stored;
            ensure!(
                size[slot].is_finite() && size[slot] > 0.0,
                "invalid computed part scale size {size:?}"
            );
        }
    }
    let x_size = size[0];
    let y_size = size[1];
    let z_size = size[2];
    let mut out = Vec::with_capacity(bindings.len());
    for b in bindings {
        ensure!(
            (b.indices[0] as usize) < vertex_count
                && (b.indices[1] as usize) < vertex_count
                && (b.indices[2] as usize) < vertex_count,
            "part mapping base index out of range"
        );
        let p0 = base(b.indices[0] as usize);
        let p1 = base(b.indices[1] as usize);
        let p2 = base(b.indices[2] as usize);
        let mut p = [0.0_f64; 3];
        for k in 0..3 {
            p[k] = b.weights[0] * p0[k] + b.weights[1] * p1[k] + b.weights[2] * p2[k];
        }
        // Raw file offsets (dx, dy_up, dz_depth) -> canonical offset:
        // (-dx*x_size, dz*z_size, dy*y_size).
        let dx = b.offsets[0];
        let dy = b.offsets[1];
        let dz = b.offsets[2];
        p[0] += -dx * x_size;
        p[1] += dz * z_size;
        p[2] += dy * y_size;
        ensure!(
            p.iter().all(|v| v.is_finite()),
            "non-finite fitted part vertex"
        );
        out.push([p[0] as f32, p[1] as f32, p[2] as f32]);
    }
    Ok(out)
}

fn part_smooth_normals(mesh: &PartMesh, positions: &[[f32; 3]]) -> Result<Vec<[f32; 3]>> {
    let mut accum = vec![[0.0_f64; 3]; mesh.vertex_count];
    for tri in &mesh.triangle_vertices {
        let p0 = positions[tri[0] as usize];
        let p1 = positions[tri[1] as usize];
        let p2 = positions[tri[2] as usize];
        let e1 = [
            p1[0] as f64 - p0[0] as f64,
            p1[1] as f64 - p0[1] as f64,
            p1[2] as f64 - p0[2] as f64,
        ];
        let e2 = [
            p2[0] as f64 - p0[0] as f64,
            p2[1] as f64 - p0[1] as f64,
            p2[2] as f64 - p0[2] as f64,
        ];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        if n[0] * n[0] + n[1] * n[1] + n[2] * n[2] < 1e-20 {
            continue;
        }
        for &vi in tri {
            let a = &mut accum[vi as usize];
            a[0] += n[0];
            a[1] += n[1];
            a[2] += n[2];
        }
    }
    let mut out = Vec::with_capacity(mesh.vertex_count);
    for a in accum {
        let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if len > 1e-12 {
            out.push([
                (a[0] / len) as f32,
                (a[1] / len) as f32,
                (a[2] / len) as f32,
            ]);
        } else {
            out.push([0.0, 0.0, 0.0]);
        }
    }
    Ok(out)
}

impl PartLibrary {
    #[allow(clippy::too_many_arguments)]
    pub fn load(
        rig: &Rig,
        base_vertex_count: usize,
        source_faces: &[SourceFace],
        groups: &[String],
        render: &RenderMesh,
        asset_pack: &str,
        topology_sha256: &str,
        parts_root: &Path,
    ) -> Result<Self> {
        Self::load_internal(
            rig,
            base_vertex_count,
            source_faces,
            groups,
            render,
            asset_pack,
            topology_sha256,
            parts_root,
            true,
        )
    }

    /// Optional/relaxed part-library loader: malformed optional part
    /// directories are skipped with explicit warnings instead of making the
    /// whole optional library unavailable. Strict `load` remains available
    /// for tests/tools that want hard failure on invalid part data.
    #[allow(clippy::too_many_arguments)]
    pub fn load_optional(
        rig: &Rig,
        base_vertex_count: usize,
        source_faces: &[SourceFace],
        groups: &[String],
        render: &RenderMesh,
        asset_pack: &str,
        topology_sha256: &str,
        parts_root: &Path,
    ) -> Result<Self> {
        Self::load_internal(
            rig,
            base_vertex_count,
            source_faces,
            groups,
            render,
            asset_pack,
            topology_sha256,
            parts_root,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn load_internal(
        rig: &Rig,
        base_vertex_count: usize,
        source_faces: &[SourceFace],
        groups: &[String],
        render: &RenderMesh,
        asset_pack: &str,
        topology_sha256: &str,
        parts_root: &Path,
        strict: bool,
    ) -> Result<Self> {
        let mut parts = Vec::new();
        let mut by_id = HashMap::new();
        let mut warnings = Vec::new();
        if parts_root.is_dir() {
            let canonical_root = parts_root.canonicalize().with_context(|| {
                format!("cannot resolve parts directory {}", parts_root.display())
            })?;
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(&canonical_root)
                .with_context(|| format!("cannot read parts directory {}", parts_root.display()))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.join("part.json").is_file())
                .collect();
            dirs.sort();
            for dir in dirs {
                let canonical_dir = match dir.canonicalize() {
                    Ok(p) if p.starts_with(&canonical_root) => p,
                    Ok(_) => {
                        let msg = format!(
                            "skipped optional part directory escaping parts root: {}",
                            dir.display()
                        );
                        if strict {
                            bail!("part directory path escapes parts root: {}", dir.display());
                        }
                        warnings.push(msg);
                        continue;
                    }
                    Err(e) => {
                        if strict {
                            return Err(e).with_context(|| {
                                format!("cannot resolve part directory {}", dir.display())
                            });
                        }
                        warnings.push(format!(
                            "skipped unresolvable optional part directory {}: {e}",
                            dir.display()
                        ));
                        continue;
                    }
                };
                let loaded = part_manifest(&canonical_dir).and_then(|manifest| {
                    load_one_part(
                        &canonical_dir,
                        &manifest,
                        rig,
                        base_vertex_count,
                        source_faces,
                        groups,
                        render,
                        asset_pack,
                        topology_sha256,
                    )
                });
                match loaded {
                    Ok(mut part) => {
                        if by_id.contains_key(&part.part_id) {
                            let msg = format!("duplicate part_id '{}'", part.part_id);
                            if strict {
                                bail!("{msg}");
                            }
                            warnings.push(format!(
                                "skipped optional part {}: {msg}",
                                canonical_dir.display()
                            ));
                            continue;
                        }
                        warnings.extend(
                            part.material
                                .missing_textures
                                .iter()
                                .map(|w| format!("{}: {w}", part.part_id)),
                        );
                        // Portable Watch folders carry identical 1024² atlases.
                        // Share one verified source in the browser and both GLBs.
                        if part.part_id.starts_with("watch_")
                            && let Some(path) = part.textures.get_mut("diffuse")
                        {
                            let digest = sha256_hex(&std::fs::read(&*path)?);
                            if let Some(first) = parts
                                .iter()
                                .find(|p: &&PartAsset| {
                                    p.part_id.starts_with("watch_")
                                        && p.source_hashes.get("atlas_sha256") == Some(&digest)
                                })
                                .and_then(|p| p.textures.get("diffuse"))
                            {
                                *path = first.clone();
                            }
                            part.source_hashes.insert("atlas_sha256".into(), digest);
                        }
                        let idx = parts.len();
                        by_id.insert(part.part_id.clone(), idx);
                        parts.push(part);
                    }
                    Err(e) => {
                        if strict {
                            return Err(e).with_context(|| {
                                format!("failed to load part {}", canonical_dir.display())
                            });
                        }
                        warnings.push(format!(
                            "skipped invalid optional part {}: {e:#}",
                            canonical_dir.display()
                        ));
                    }
                }
            }
        }
        Ok(Self {
            parts,
            by_id,
            warnings,
        })
    }

    pub fn get(&self, id: &str) -> Option<&PartAsset> {
        self.by_id.get(id).map(|&i| &self.parts[i])
    }

    pub fn summaries(&self) -> Vec<Value> {
        self.parts.iter().map(PartAsset::summary).collect()
    }

    pub fn texture_path(&self, id: &str, kind: &str) -> Option<&PathBuf> {
        self.get(id)?.textures.get(kind)
    }

    pub fn validate_state_parts(&self, parts: &BTreeMap<String, Value>) -> Result<(), String> {
        let mut occupied_slots = BTreeMap::<&str, String>::new();
        let mut parsed = BTreeMap::<String, (PartInstance, bool)>::new();
        for (id, value) in parts {
            if id == PREVIEW_UNDERGARMENT_PART {
                if value.as_bool().is_none() {
                    return Err(format!(
                        "part '{id}' must be a boolean visibility flag (legacy preview part)"
                    ));
                }
                continue;
            }
            let Some(asset) = self.get(id) else {
                return Err(format!(
                    "unknown modular part '{id}'; available: {:?}",
                    self.parts.iter().map(|p| &p.part_id).collect::<Vec<_>>()
                ));
            };
            let inst = self.parse_instance(asset, value)?;
            parsed.insert(id.clone(), (inst.clone(), inst.visible));
            if inst.visible {
                for slot in &asset.slots {
                    if let Some(other) = occupied_slots.insert(slot.as_str(), asset.part_id.clone())
                    {
                        return Err(format!(
                            "equipment slot conflict on '{slot}': parts '{other}' and '{}' cannot both be visible",
                            asset.part_id
                        ));
                    }
                }
            }
        }
        // Attachment parent/layer validation: missing/hidden parent, invalid
        // cycles, and incompatible layer conflicts are explicit errors rather
        // than silently hiding a child or falling back to bare anatomy.
        for (id, (inst, visible)) in &parsed {
            if !*visible {
                continue;
            }
            let asset = self.get(id).unwrap();
            let contract = asset.attachment.as_ref().and_then(|a| a.equipment.as_ref());
            let mode = inst
                .attachment_mode
                .as_deref()
                .or_else(|| contract.map(|c| c.default_attachment_type.as_str()))
                .unwrap_or("");
            let anchor_mode =
                matches!(mode, "garment_anchor" | "armor_anchor" | "equipment_anchor");
            if let Some(parent_id) = &inst.attachment_parent {
                if parent_id == id {
                    return Err(format!("part '{id}' cannot be its own attachment parent"));
                }
                let Some(parent_asset) = self.get(parent_id) else {
                    return Err(format!(
                        "attachment parent '{parent_id}' for part '{id}' does not exist"
                    ));
                };
                if !parsed.get(parent_id).is_some_and(|(_, v)| *v) {
                    return Err(format!(
                        "attachment parent '{parent_id}' for part '{id}' must be equipped and visible"
                    ));
                }
                if let Some(c) = contract {
                    if !c.parent_slots.is_empty()
                        && !parent_asset
                            .slots
                            .iter()
                            .any(|s| c.parent_slots.iter().any(|p| p == s))
                    {
                        return Err(format!(
                            "attachment layer conflict: part '{id}' cannot anchor to '{parent_id}' slots {:?} (requires one of {:?})",
                            parent_asset.slots, c.parent_slots
                        ));
                    }
                }
                let mut seen = BTreeSet::new();
                let mut cursor = Some(id.clone());
                while let Some(cur) = cursor {
                    if !seen.insert(cur.clone()) {
                        return Err(format!("attachment parent cycle involving part '{cur}'"));
                    }
                    cursor = parsed
                        .get(&cur)
                        .and_then(|(inst, _)| inst.attachment_parent.clone());
                }
            } else if anchor_mode {
                return Err(format!(
                    "part '{id}' attachment_mode '{mode}' requires attachment_parent pointing to a visible garment/armor/equipment part"
                ));
            }
        }
        Ok(())
    }

    pub fn parse_instance(&self, asset: &PartAsset, value: &Value) -> Result<PartInstance, String> {
        let Some(obj) = value.as_object() else {
            return Err(format!(
                "part '{}' must be an object with visible/version/tint/wireframe/apply_body_mask fields",
                asset.part_id
            ));
        };
        for key in obj.keys() {
            if !matches!(
                key.as_str(),
                "version"
                    | "fit_profile"
                    | "visible"
                    | "tint"
                    | "hue_shift"
                    | "saturation"
                    | "brightness"
                    | "wireframe"
                    | "adjustment"
                    | "opacity"
                    | "alpha_cutoff"
                    | "roughness"
                    | "metallic"
                    | "apply_body_mask"
                    | "attachment_mode"
                    | "finger_closure"
                    | "pivot_m"
                    | "corrections"
                    | "grip_parameters"
                    | "attachment_params"
                    | "grip_mode"
                    | "grip_manual_pose"
                    | "preset_ref"
                    | "attachment_parent"
            ) {
                return Err(format!(
                    "part '{}' has unknown field '{key}'",
                    asset.part_id
                ));
            }
        }
        let mut fit_profile = asset.attachment.as_ref().and_then(|a| a.fit_profile);
        if let Some(profile) = obj.get("fit_profile") {
            if fit_profile == Some(crate::hair_fit::PROFILE) && profile == crate::hair_fit::LEGACY {
                fit_profile = Some(crate::hair_fit::LEGACY);
            } else if fit_profile.is_none() || profile.as_str() != fit_profile {
                return Err(format!("unsupported fit profile for '{}'", asset.part_id));
            }
        }
        let version = match obj.get("version") {
            Some(v) => v
                .as_u64()
                .ok_or_else(|| format!("part '{}'.version must be an integer", asset.part_id))?
                as u32,
            None => asset.revision,
        };
        if version != asset.revision {
            return Err(format!(
                "part '{}' version {} does not match asset revision {}",
                asset.part_id, version, asset.revision
            ));
        }
        let attachment_mode = match obj.get("attachment_mode") {
            Some(v) => {
                let m = v.as_str().ok_or_else(|| {
                    format!("part '{}'.attachment_mode must be a string", asset.part_id)
                })?;
                let allowed = asset
                    .attachment
                    .as_ref()
                    .and_then(|a| a.equipment.as_ref())
                    .map(|c| c.attachment_types.iter().any(|t| t == m))
                    .unwrap_or(false);
                if !allowed {
                    return Err(format!(
                        "part '{}'.attachment_mode '{}' is unsupported",
                        asset.part_id, m
                    ));
                }
                Some(m.to_string())
            }
            None => asset
                .attachment
                .as_ref()
                .and_then(|a| a.equipment.as_ref())
                .map(|c| c.default_attachment_type.clone()),
        };
        let attachment_parent = match obj.get("attachment_parent") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let parent = v.as_str().ok_or_else(|| {
                    format!(
                        "part '{}'.attachment_parent must be a string",
                        asset.part_id
                    )
                })?;
                if parent.is_empty() || parent.len() > 128 || parent.trim() != parent {
                    return Err(format!(
                        "part '{}'.attachment_parent is invalid",
                        asset.part_id
                    ));
                }
                if parent == asset.part_id {
                    return Err(format!(
                        "part '{}' cannot be its own attachment parent",
                        asset.part_id
                    ));
                }
                if self.get(parent).is_none() {
                    return Err(format!(
                        "part '{}'.attachment_parent '{}' does not exist",
                        asset.part_id, parent
                    ));
                }
                Some(parent.to_string())
            }
        };
        let grip_parameters = match obj.get("grip_parameters") {
            None | Some(Value::Null) => crate::equipment::GripParameters::default(),
            Some(v) => {
                let g: crate::equipment::GripParameters = serde_json::from_value(v.clone())
                    .map_err(|e| format!("part '{}'.grip_parameters: {e}", asset.part_id))?;
                g.validate()
                    .map_err(|e| format!("part '{}'.grip_parameters: {e}", asset.part_id))?;
                g
            }
        };
        let contract = asset.attachment.as_ref().and_then(|a| a.equipment.as_ref());
        let attachment_params = match obj.get("attachment_params") {
            None | Some(Value::Null) => crate::attachments::AttachmentParams::default(),
            Some(v) => {
                let p: crate::attachments::AttachmentParams = serde_json::from_value(v.clone())
                    .map_err(|e| format!("part '{}'.attachment_params: {e}", asset.part_id))?;
                p.validate(contract)
                    .map_err(|e| format!("part '{}'.attachment_params: {e:#}", asset.part_id))?;
                p
            }
        };
        let grip_mode: crate::equipment::GripMode = match obj.get("grip_mode") {
            None | Some(Value::Null) => crate::equipment::GripMode::default(),
            Some(v) => serde_json::from_value(v.clone())
                .map_err(|e| format!("part '{}'.grip_mode: {e}", asset.part_id))?,
        };
        let grip_manual_pose = match obj.get("grip_manual_pose") {
            None | Some(Value::Null) => crate::equipment::GripManualPose::default(),
            Some(v) => {
                let p: crate::equipment::GripManualPose = serde_json::from_value(v.clone())
                    .map_err(|e| format!("part '{}'.grip_manual_pose: {e}", asset.part_id))?;
                let Some(contract) = contract else {
                    return Err(format!(
                        "part '{}'.grip_manual_pose requires an equipment contract",
                        asset.part_id
                    ));
                };
                p.validate_contract(contract, None)
                    .map_err(|e| format!("part '{}'.grip_manual_pose: {e}", asset.part_id))?;
                p
            }
        };
        if grip_mode == crate::equipment::GripMode::Procedural && !grip_manual_pose.is_empty() {
            return Err(format!(
                "part '{}'.grip_manual_pose is only active with grip_mode 'manual'",
                asset.part_id
            ));
        }
        let preset_ref = match obj.get("preset_ref") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let r: crate::equipment::EquipmentPresetRef = serde_json::from_value(v.clone())
                    .map_err(|e| format!("part '{}'.preset_ref: {e}", asset.part_id))?;
                r.validate()
                    .map_err(|e| format!("part '{}'.preset_ref: {e}", asset.part_id))?;
                Some(r)
            }
        };
        let finger_closure = match obj.get("finger_closure") {
            Some(v) => v
                .as_f64()
                .filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
                .map(|x| x as f32)
                .ok_or_else(|| {
                    format!(
                        "part '{}'.finger_closure must be within [0,1]",
                        asset.part_id
                    )
                })?,
            None => 1.0,
        };
        let pivot_m = match obj.get("pivot_m") {
            Some(v) => {
                let arr = v
                    .as_array()
                    .and_then(|a| {
                        if a.len() == 3 {
                            Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
                        } else {
                            None
                        }
                    })
                    .ok_or_else(|| {
                        format!("part '{}'.pivot_m must be 3 finite numbers", asset.part_id)
                    })?;
                if arr.iter().any(|x| x.abs() > 0.2) {
                    return Err(format!("part '{}'.pivot_m outside ±0.2 m", asset.part_id));
                }
                arr
            }
            None => [0.0; 3],
        };
        let corrections = match obj.get("corrections") {
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("part '{}'.corrections must be a boolean", asset.part_id))?,
            None => true,
        };
        let visible = obj
            .get("visible")
            .and_then(Value::as_bool)
            .ok_or_else(|| format!("part '{}'.visible must be a boolean", asset.part_id))?;
        let tint = match obj.get("tint") {
            Some(v) => parse_hex_tint(
                v.as_str()
                    .ok_or_else(|| format!("part '{}'.tint must be a string", asset.part_id))?,
            )?,
            None => asset.material.default_tint.clone(),
        };
        let hue_shift = match obj.get("hue_shift") {
            Some(v) => {
                let x = v.as_f64().ok_or_else(|| {
                    format!("part '{}'.hue_shift must be a number", asset.part_id)
                })?;
                if !x.is_finite() || !(-180.0..=180.0).contains(&x) {
                    return Err(format!(
                        "part '{}'.hue_shift must be within [-180,180]",
                        asset.part_id
                    ));
                }
                x
            }
            None => 0.0,
        };
        let saturation = match obj.get("saturation") {
            Some(v) => {
                let x = v.as_f64().ok_or_else(|| {
                    format!("part '{}'.saturation must be a number", asset.part_id)
                })?;
                if !x.is_finite() || !(0.0..=2.0).contains(&x) {
                    return Err(format!(
                        "part '{}'.saturation must be within [0,2]",
                        asset.part_id
                    ));
                }
                x as f32
            }
            None => 1.0,
        };
        let brightness = match obj.get("brightness") {
            Some(v) => {
                let x = v.as_f64().ok_or_else(|| {
                    format!("part '{}'.brightness must be a number", asset.part_id)
                })?;
                if !x.is_finite() || !(0.0..=2.0).contains(&x) {
                    return Err(format!(
                        "part '{}'.brightness must be within [0,2]",
                        asset.part_id
                    ));
                }
                x as f32
            }
            None => 1.0,
        };
        let wireframe = match obj.get("wireframe") {
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("part '{}'.wireframe must be a boolean", asset.part_id))?,
            None => false,
        };
        let apply_body_mask = match obj.get("apply_body_mask") {
            Some(v) => v.as_bool().ok_or_else(|| {
                format!("part '{}'.apply_body_mask must be a boolean", asset.part_id)
            })?,
            None => true,
        };
        let adjustment = match obj.get("adjustment") {
            Some(v)
                if asset
                    .attachment
                    .as_ref()
                    .is_some_and(Attachment::adjustable) =>
            {
                let a: Adjustment = serde_json::from_value(v.clone())
                    .map_err(|e| format!("invalid attachment: {e}"))?;
                a.validate().map_err(|e| e.to_string())?;
                a
            }
            Some(_) => return Err("this part has no local adjustment".into()),
            None => Adjustment::default(),
        };
        let unit = |key: &str, default: f32| match obj.get(key) {
            None => Ok(default),
            Some(v) => v
                .as_f64()
                .filter(|x| (0.0..=1.0).contains(x))
                .map(|x| x as f32)
                .ok_or_else(|| format!("invalid {}.{key}", asset.part_id)),
        };
        let opacity = unit("opacity", asset.material.opacity)?;
        let alpha_cutoff = unit("alpha_cutoff", 0.)?;
        if (obj.contains_key("opacity") || obj.contains_key("alpha_cutoff"))
            && asset.category != "hair"
        {
            return Err("alpha overrides are for hair only".into());
        }
        Ok(PartInstance {
            fit_profile,
            attachment_mode,
            attachment_parent,
            grip_parameters,
            attachment_params,
            grip_mode,
            grip_manual_pose,
            preset_ref,
            finger_closure,
            pivot_m,
            corrections,
            adjustment,
            opacity,
            alpha_cutoff,
            roughness: unit("roughness", asset.material.roughness)?,
            metallic: unit("metallic", asset.material.metallic)?,
            version,
            visible,
            tint,
            hue_shift,
            saturation,
            brightness,
            wireframe,
            apply_body_mask,
        })
    }

    pub fn instance_from_state(
        &self,
        asset: &PartAsset,
        parts: &BTreeMap<String, Value>,
    ) -> Result<PartInstance, String> {
        match parts.get(&asset.part_id) {
            Some(value) => self.parse_instance(asset, value),
            None => Ok(PartInstance {
                fit_profile: asset.attachment.as_ref().and_then(|a| a.fit_profile),
                attachment_mode: asset
                    .attachment
                    .as_ref()
                    .and_then(|a| a.equipment.as_ref())
                    .map(|c| c.default_attachment_type.clone()),
                attachment_parent: None,
                grip_parameters: crate::equipment::GripParameters::default(),
                attachment_params: crate::attachments::AttachmentParams::default(),
                grip_mode: crate::equipment::GripMode::default(),
                grip_manual_pose: crate::equipment::GripManualPose::default(),
                preset_ref: None,
                finger_closure: 1.0,
                pivot_m: [0.0; 3],
                corrections: true,
                adjustment: Adjustment::default(),
                opacity: asset.material.opacity,
                alpha_cutoff: 0.,
                roughness: asset.material.roughness,
                metallic: asset.material.metallic,
                version: asset.revision,
                visible: false,
                tint: asset.material.default_tint.clone(),
                hue_shift: 0.0,
                saturation: 1.0,
                brightness: 1.0,
                wireframe: false,
                apply_body_mask: true,
            }),
        }
    }

    pub fn evaluate_state(
        &self,
        parts: &BTreeMap<String, Value>,
        base_positions: &[f32],
        fitted: Option<&FittedRig>,
        solve: Option<&RigSolve>,
        body_triangle_count: usize,
        body_mesh: Option<(&[f32], &RenderMesh)>,
    ) -> Result<(Vec<PartEvaluation>, BodyMaskEvaluation), String> {
        self.validate_state_parts(parts)?;
        let mut evaluations = Vec::with_capacity(self.parts.len());
        let mut masked_tris = BTreeSet::<u32>::new();
        let mut masked_src_faces = BTreeSet::<u32>::new();
        let mut apply_mask = false;
        for asset in &self.parts {
            let inst = self.instance_from_state(asset, parts)?;
            if (asset.attachment.is_some() || asset.part_id.starts_with("watch_")) && !inst.visible
            {
                continue;
            }
            let mut eval = asset
                .evaluate(&inst, base_positions, fitted, solve, body_mesh)
                .map_err(|e| format!("part '{}' failed: {e:#}", asset.part_id))?;
            if inst.visible {
                if let Some(contract) = asset.attachment.as_ref().and_then(|a| a.equipment.as_ref())
                {
                    eval.wear_anchor =
                        Some(self.wear_anchor_for(asset, contract, &inst, base_positions, fitted));
                }
            }
            if inst.visible && inst.apply_body_mask {
                apply_mask = true;
                masked_tris.extend(asset.masked_triangles.iter().copied());
                masked_src_faces.extend(asset.masked_source_faces.iter().copied());
            }
            evaluations.push(eval);
        }
        let masked_triangles: Vec<u32> = masked_tris.into_iter().collect();
        let masked_source_faces: Vec<u32> = masked_src_faces.into_iter().collect();
        let body_mask = BodyMaskEvaluation {
            apply: apply_mask && !masked_triangles.is_empty(),
            masked_triangle_count: masked_triangles.len(),
            masked_triangles,
            masked_source_face_count: masked_source_faces.len(),
            masked_source_faces,
            total_body_triangles: body_triangle_count,
        };
        Ok((evaluations, body_mask))
    }

    fn wear_anchor_for(
        &self,
        asset: &PartAsset,
        contract: &crate::equipment::EquipmentContract,
        inst: &PartInstance,
        base_positions: &[f32],
        fitted: Option<&FittedRig>,
    ) -> WearAnchorEvaluation {
        let mode = inst
            .attachment_mode
            .clone()
            .unwrap_or_else(|| contract.default_attachment_type.clone());
        let layer_kind = contract.wear_layer.as_ref().map(|w| w.kind.clone());
        let layer_order = contract.wear_layer.as_ref().map(|w| w.layer_order);
        let fallback_label = contract
            .wear_layer
            .as_ref()
            .map(|w| w.fallback_label.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "body-socket fallback test".into());
        let is_anchor_mode = matches!(
            mode.as_str(),
            "garment_anchor" | "armor_anchor" | "equipment_anchor"
        );
        if let Some(parent_id) = &inst.attachment_parent {
            if let (Some(parent_asset), Some(rig)) = (self.get(parent_id), fitted) {
                // Stable parent anchor: nearest parent surface point to the
                // child's unposed placement, resolved onto a parent joint and
                // expressed as a local offset in that parent joint frame.
                let child_rest = asset
                    .rest_positions(inst, base_positions, Some(rig))
                    .unwrap_or_default();
                let child_center = if child_rest.is_empty() {
                    [0.0; 3]
                } else {
                    let mut c = [0.0_f64; 3];
                    for p in &child_rest {
                        c[0] += p[0] as f64;
                        c[1] += p[1] as f64;
                        c[2] += p[2] as f64;
                    }
                    let n = child_rest.len() as f64;
                    [(c[0] / n) as f32, (c[1] / n) as f32, (c[2] / n) as f32]
                };
                let parent_rest = self
                    .instance_from_state(parent_asset, &BTreeMap::new())
                    .ok()
                    .and_then(|mut pinst| {
                        pinst.visible = true;
                        parent_asset
                            .rest_positions(&pinst, base_positions, Some(rig))
                            .ok()
                    });
                if let Some(parent_rest) = parent_rest {
                    if !parent_rest.is_empty() {
                        let mut nearest = 0usize;
                        let mut best = f64::INFINITY;
                        for (i, p) in parent_rest.iter().enumerate() {
                            let d = ((p[0] - child_center[0]).powi(2)
                                + (p[1] - child_center[1]).powi(2)
                                + (p[2] - child_center[2]).powi(2))
                                as f64;
                            if d < best {
                                best = d;
                                nearest = i;
                            }
                        }
                        let mut weights = BTreeMap::<u16, f64>::new();
                        // Aggregate parent weights in a 2 cm neighbourhood of
                        // the nearest surface point.
                        for (i, p) in parent_rest.iter().enumerate() {
                            let d2 = ((p[0] - child_center[0]).powi(2)
                                + (p[1] - child_center[1]).powi(2)
                                + (p[2] - child_center[2]).powi(2))
                                as f64;
                            if d2 <= best + 0.02 * 0.02 {
                                if let Some(ws) = parent_asset.weights.get(i) {
                                    for &(j, w) in ws {
                                        *weights.entry(j).or_insert(0.0) += w as f64;
                                    }
                                }
                            }
                        }
                        let parent_joint_idx = weights
                            .iter()
                            .max_by(|a, b| a.1.total_cmp(b.1))
                            .map(|(j, _)| *j as usize);
                        if let Some(pj) = parent_joint_idx {
                            if let Some(joint) = rig.joints.get(pj) {
                                let inv = joint.bind_world.inverse();
                                let local = inv
                                    .transform_point3(DVec3::new(
                                        child_center[0] as f64,
                                        child_center[1] as f64,
                                        child_center[2] as f64,
                                    ))
                                    .as_vec3()
                                    .to_array();
                                let p = parent_rest[nearest];
                                let dist = ((p[0] - child_center[0]).powi(2)
                                    + (p[1] - child_center[1]).powi(2)
                                    + (p[2] - child_center[2]).powi(2))
                                .sqrt() as f64;
                                return WearAnchorEvaluation {
                                    mode: mode.clone(),
                                    parent_part: Some(parent_id.clone()),
                                    parent_joint: Some(joint.name.clone()),
                                    layer_kind: layer_kind.clone(),
                                    layer_order,
                                    fallback_to_body_socket: false,
                                    label: format!(
                                        "anchored to {} ({}) via {}",
                                        parent_id,
                                        layer_kind.as_deref().unwrap_or("exterior"),
                                        joint.name
                                    ),
                                    parent_surface_distance_m: Some(dist),
                                    parent_anchor_offset_m: Some(local),
                                    note: format!(
                                        "{} ({}) uses exterior parent '{}' with {} local anchor; rigid child frame unchanged",
                                        asset.part_id, mode, parent_id, joint.name
                                    ),
                                };
                            }
                        }
                    }
                }
            }
            return WearAnchorEvaluation {
                mode: mode.clone(),
                parent_part: Some(parent_id.clone()),
                parent_joint: None,
                layer_kind,
                layer_order,
                fallback_to_body_socket: false,
                label: format!("anchored to missing parent {parent_id}"),
                parent_surface_distance_m: None,
                parent_anchor_offset_m: None,
                note: "attachment parent could not be resolved".into(),
            };
        }
        WearAnchorEvaluation {
            mode: mode.clone(),
            parent_part: None,
            parent_joint: None,
            layer_kind,
            layer_order,
            fallback_to_body_socket: !is_anchor_mode,
            label: fallback_label,
            parent_surface_distance_m: None,
            parent_anchor_offset_m: None,
            note: if is_anchor_mode {
                "explicit exterior anchor requires parent part".into()
            } else {
                format!(
                    "{} uses legacy {} body-socket fallback (labelled test; equip an exterior parent for production)",
                    asset.part_id, mode
                )
            },
        }
    }

    /// Fitted unposed garment vertex positions for local playback bind updates.
    pub fn fit_part_rest_positions(
        &self,
        asset: &PartAsset,
        state: &BTreeMap<String, Value>,
        base_positions: &[f32],
        rig: &FittedRig,
        body_mesh: Option<&RenderMesh>,
    ) -> Result<Vec<f32>, String> {
        let inst = self.instance_from_state(asset, state)?;
        let mut rest = asset
            .rest_positions(&inst, base_positions, Some(rig))
            .map_err(|e| e.to_string())?;
        if inst.visible && inst.corrections && asset.part_id == "cc0_elegant_blouse" {
            let names: Vec<String> = rig.joints.iter().map(|j| j.name.clone()).collect();
            crate::f3::apply_blouse_corrective(
                &mut rest,
                &asset.weights,
                Some(rig),
                None,
                &names,
                body_mesh.map(|m| (base_positions, m)),
            )?;
        }
        Ok(rest.into_flattened())
    }

    pub fn state_uses_masks(&self, parts: &BTreeMap<String, Value>) -> Result<bool, String> {
        self.validate_state_parts(parts)?;
        let mut any = false;
        for asset in &self.parts {
            let inst = self.instance_from_state(asset, parts)?;
            if inst.visible && inst.apply_body_mask && !asset.masked_triangles.is_empty() {
                any = true;
            }
        }
        Ok(any)
    }
}

#[allow(clippy::too_many_arguments)]
fn load_one_part(
    dir: &Path,
    manifest: &Value,
    rig: &Rig,
    base_vertex_count: usize,
    source_faces: &[SourceFace],
    groups: &[String],
    render: &RenderMesh,
    asset_pack: &str,
    topology_sha256: &str,
) -> Result<PartAsset> {
    ensure!(
        manifest["schema_version"].as_u64() == Some(PARTS_SCHEMA_VERSION as u64),
        "unsupported part.json schema_version (expected {PARTS_SCHEMA_VERSION})"
    );
    let part_asset_pack = manifest["asset_pack"]
        .as_str()
        .context("part.json missing asset_pack topology fingerprint")?;
    ensure!(
        part_asset_pack == asset_pack,
        "part.json asset_pack '{part_asset_pack}' does not match canonical asset pack '{asset_pack}'"
    );
    let part_topology = manifest["topology_sha256"]
        .as_str()
        .context("part.json missing topology_sha256 fingerprint")?;
    ensure!(
        part_topology.len() == 64 && part_topology.chars().all(|c| c.is_ascii_hexdigit()),
        "part.json topology_sha256 must be a 64-character hex digest"
    );
    ensure!(
        part_topology.eq_ignore_ascii_case(topology_sha256),
        "part.json topology_sha256 '{part_topology}' does not match canonical topology '{topology_sha256}'"
    );
    let part_id = manifest["part_id"]
        .as_str()
        .context("part.json missing part_id")?
        .to_string();
    ensure!(
        !part_id.is_empty()
            && part_id.len() <= 64
            && part_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        "invalid part_id '{part_id}'"
    );
    let revision = manifest["revision"]
        .as_u64()
        .context("part.json missing revision")? as u32;
    let display_name = manifest["display_name"]
        .as_str()
        .context("part.json missing display_name")?
        .to_string();
    let category = manifest["category"]
        .as_str()
        .unwrap_or("clothing")
        .to_string();
    let slots: Vec<String> = manifest["slots"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    ensure!(
        !slots.is_empty() && slots.len() <= ALLOWED_SLOTS.len(),
        "part.json slots must list 1..{} equipment slots",
        ALLOWED_SLOTS.len()
    );
    let mut seen_slots = BTreeSet::new();
    for slot in &slots {
        ensure!(
            ALLOWED_SLOTS.contains(&slot.as_str()),
            "unsupported part slot '{slot}' (allowed: {ALLOWED_SLOTS:?})"
        );
        ensure!(
            seen_slots.insert(slot.as_str()),
            "duplicate part slot '{slot}'"
        );
    }
    let commercial_status = manifest["commercial_status"]
        .as_str()
        .context("part.json missing commercial_status (expected 'commercial_approved' or 'experimental')")?
        .to_string();
    ensure!(
        matches!(
            commercial_status.as_str(),
            COMMERCIAL_STATUS_APPROVED | COMMERCIAL_STATUS_EXPERIMENTAL
        ),
        "unsupported commercial_status '{commercial_status}' (expected 'commercial_approved' or 'experimental')"
    );
    let commercial_notes = manifest["commercial_notes"].as_str().map(str::to_string);
    let rigid_joint = manifest["rigid_joint"].as_str().map(str::to_string);
    let rigid_joint_index = if let Some(joint_name) = &rigid_joint {
        let Some(&jidx) = rig.joint_by_name.get(joint_name) else {
            bail!("rigid_joint '{joint_name}' is not a canonical rig joint");
        };
        let joint = &rig.spec.joints[jidx];
        ensure!(
            joint.weighted && !joint.leaf_marker && joint.parent.is_some(),
            "rigid_joint '{joint_name}' must be a weighted deforming joint"
        );
        Some(jidx as u16)
    } else {
        None
    };
    let license = manifest["license"]
        .as_str()
        .context("part.json missing license")?
        .to_string();
    ensure!(
        matches!(
            license.to_ascii_uppercase().as_str(),
            "CC0"
                | "CC-BY"
                | "CC-BY-SA"
                | "CC-BY-NC"
                | "CC-BY-NC-SA"
                | "LOCAL-EVALUATION-ONLY"
                | "ORIGINAL LAS"
        ),
        "unsupported or missing part license '{license}' (must be explicit CC0/CC-BY* or LOCAL-EVALUATION-ONLY experimental; never defaulted)"
    );
    ensure!(
        !(license.eq_ignore_ascii_case("LOCAL-EVALUATION-ONLY")
            && commercial_status != COMMERCIAL_STATUS_EXPERIMENTAL),
        "license LOCAL-EVALUATION-ONLY is only valid with commercial_status 'experimental' (not commercial_approved)"
    );
    let source = manifest["source"].as_str().unwrap_or("unknown").to_string();
    let source_asset = manifest["source_asset"].as_str().map(str::to_string);
    let derivation_script = manifest["derivation_script"].as_str().map(str::to_string);
    let source_hashes: BTreeMap<String, String> = manifest["source_hashes"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let mut notes: Vec<String> = manifest["notes"]
        .as_str()
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    let default_tint = manifest["default_tint"]
        .as_str()
        .map(parse_hex_tint)
        .transpose()
        .map_err(|e| anyhow!(e))?
        .unwrap_or_else(|| "#FFFFFF".to_string());
    let mhclo_rel = manifest["mhclo"]
        .as_str()
        .context("part.json missing mhclo path")?;
    let mhclo_path = confined_path(dir, mhclo_rel, &[".mhclo"])?;
    ensure!(
        metadata_len_ok(&mhclo_path, MAX_MHCLO_BYTES)?,
        "MHCLO file too large"
    );
    let mhclo_bytes = std::fs::read(&mhclo_path)?;
    let mhclo_text = std::str::from_utf8(&mhclo_bytes).context("MHCLO is not UTF-8")?;
    let parsed = parse_mhclo(mhclo_text, base_vertex_count)?;
    if let Some(bm) = &parsed.basemesh {
        ensure!(bm == "hm08", "incompatible basemesh '{bm}' (expected hm08)");
    }
    let declared_license = parsed.license.clone();
    if let Some(l) = &declared_license {
        let norm = l.to_ascii_uppercase();
        let recognized = if norm == "ORIGINAL LAS" {
            "ORIGINAL LAS"
        } else if norm.contains("LOCAL-EVALUATION-ONLY") {
            "LOCAL-EVALUATION-ONLY"
        } else if norm.contains("CC0") || norm.contains("CC-0") {
            "CC0"
        } else if norm.contains("BY-NC-SA") {
            "CC-BY-NC-SA"
        } else if norm.contains("BY-NC") {
            "CC-BY-NC"
        } else if norm.contains("BY-SA") {
            "CC-BY-SA"
        } else if norm.contains("BY") {
            "CC-BY"
        } else {
            bail!("unrecognized MHCLO license comment '{l}' (rejecting instead of assuming CC0)");
        };
        ensure!(
            recognized == license.to_ascii_uppercase(),
            "part.json license '{license}' disagrees with MHCLO header license '{l}'"
        );
    } else if license != "CC0" {
        bail!("MHCLO has no explicit license comment but part.json claims {license}");
    }
    let obj_path = confined_path(dir, &parsed.obj_file, &[".obj"])?;
    ensure!(
        metadata_len_ok(&obj_path, MAX_OBJ_BYTES)?,
        "part OBJ too large"
    );
    let obj_bytes = std::fs::read(&obj_path)?;
    let obj_text = std::str::from_utf8(&obj_bytes).context("part OBJ is not UTF-8")?;
    let parsed_obj = parse_obj(obj_text).context("invalid part OBJ")?;
    let garment_vertex_count = parsed_obj.positions.len();
    ensure!(
        garment_vertex_count == parsed.bindings.len(),
        "MHCLO mapping count {} does not match OBJ vertex count {}",
        parsed.bindings.len(),
        garment_vertex_count
    );
    ensure!(
        garment_vertex_count <= MAX_PART_VERTICES
            && parsed_obj.uvs.len() <= MAX_PART_UVS
            && parsed_obj.faces.len() <= MAX_PART_FACES,
        "part OBJ exceeds configured bounds"
    );
    // Build explicit render-vertex map (position vertex, UV) and triangle list.
    let mut render_lookup = HashMap::<(u32, u32), u32>::new();
    let mut render_to_vertex = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let mut triangle_vertices = Vec::new();
    for face in &parsed_obj.faces {
        for tri in triangulate(&face.corners) {
            let mut verts = [0u32; 3];
            for (ci, corner) in tri.iter().enumerate() {
                ensure!(
                    (corner.vertex as usize) < garment_vertex_count
                        && (corner.uv as usize) < parsed_obj.uvs.len(),
                    "part OBJ corner out of range"
                );
                let key = (corner.vertex, corner.uv);
                let ri = *render_lookup.entry(key).or_insert_with(|| {
                    let i = render_to_vertex.len() as u32;
                    render_to_vertex.push(corner.vertex);
                    uvs.push(parsed_obj.uvs[corner.uv as usize]);
                    i
                });
                indices.push(ri);
                verts[ci] = corner.vertex;
            }
            triangle_vertices.push(verts);
        }
    }
    ensure!(
        !indices.is_empty() && indices.len() % 3 == 0,
        "part OBJ produced no triangles"
    );
    // Material.
    let material_rel_opt = manifest["material"]
        .as_str()
        .map(str::to_string)
        .or(parsed.material_file.clone());
    let (material, mhmat_sha256, textures) = if let Some(mat_rel) = material_rel_opt {
        let mat_path = confined_path(dir, &mat_rel, &[".mhmat"])?;
        ensure!(
            metadata_len_ok(&mat_path, MAX_MHMAT_BYTES)?,
            "part MHMAT too large"
        );
        let mat_bytes = std::fs::read(&mat_path)?;
        let mat_text = std::str::from_utf8(&mat_bytes).context("MHMAT is not UTF-8")?;
        let mut material = parse_mhmat(mat_text).context("invalid part MHMAT")?;
        material.default_tint = default_tint;
        let mut textures = BTreeMap::new();
        let tex_names = material.textures.clone();
        for (kind, rel) in tex_names {
            // Lexically unsafe/symlink-escaping paths are invalid part data,
            // never silently downgraded to a missing texture. A well-formed
            // relative texture path whose optional file is absent is reported
            // explicitly in missing_textures.
            validate_rel_path(&rel)
                .with_context(|| format!("invalid {kind} texture path '{rel}'"))?;
            if !dir.join(&rel).is_file() {
                material.missing_textures.push(format!(
                    "missing {kind} texture '{rel}' (optional file not present)"
                ));
                continue;
            }
            let path = confined_path(dir, &rel, &[".png", ".jpg", ".jpeg"])
                .with_context(|| format!("invalid {kind} texture path '{rel}'"))?;
            textures.insert(kind, path);
        }
        material.textures = textures
            .iter()
            .map(|(k, p)| {
                (
                    k.clone(),
                    p.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("texture")
                        .to_string(),
                )
            })
            .collect();
        (material, sha256_hex(&mat_bytes), textures)
    } else {
        (
            PartMaterial {
                name: format!("{part_id}_material"),
                diffuse_color: [0.8, 0.8, 0.8],
                roughness: 0.7,
                metallic: 0.0,
                normal_strength: 1.0,
                ao_strength: 1.0,
                opacity: 1.0,
                double_sided: false,
                default_tint,
                textures: BTreeMap::new(),
                missing_textures: vec!["no MHMAT material file declared".to_string()],
            },
            String::new(),
            BTreeMap::new(),
        )
    };
    if let Some(sidecar) = &parsed.vertexboneweights {
        // Optional weight sidecar: unsafe/symlink-escaping paths are rejected
        // as invalid asset data; a well-formed but absent optional file is
        // reported explicitly and correspondence transfer continues.
        validate_rel_path(sidecar)
            .with_context(|| format!("invalid optional weight sidecar path '{sidecar}'"))?;
        if dir.join(sidecar).is_file() {
            let _ = confined_path(dir, sidecar, &[".mhw"])
                .with_context(|| format!("invalid optional weight sidecar path '{sidecar}'"))?;
        } else {
            notes_push_unique(
                &mut notes,
                format!(
                    "optional weight sidecar '{sidecar}' missing; using MHCLO correspondence weight transfer"
                ),
            );
        }
    }
    // Weight transfer from canonical body/helper rig weights through mapping.
    ensure!(
        rig.weights.len() == base_vertex_count,
        "rig weight count does not match canonical base vertex count"
    );
    let mut weights = Vec::with_capacity(garment_vertex_count);
    let mut weighted_vertices = 0usize;
    let mut unweighted_vertices = 0usize;
    let mut max_influences = 0usize;
    let mut min_influences = usize::MAX;
    let mut weight_sum_min = f64::INFINITY;
    let mut weight_sum_max = f64::NEG_INFINITY;
    let mut helper_reference_vertices = 0usize;
    let mut references_helper_tights = false;
    if let Some(jidx) = rigid_joint_index {
        for _ in 0..garment_vertex_count {
            weights.push(vec![(jidx, 1.0)]);
        }
        weighted_vertices = garment_vertex_count;
        max_influences = 1;
        min_influences = 1;
        weight_sum_min = 1.0;
        weight_sum_max = 1.0;
    }
    for (vi, b) in parsed.bindings.iter().enumerate() {
        if rigid_joint_index.is_some() {
            break;
        }
        let mut acc = BTreeMap::<u16, f64>::new();
        let mut saw_body = false;
        let mut saw_helper = false;
        for k in 0..3 {
            let mw = b.weights[k];
            if mw <= 1e-12 {
                continue;
            }
            let idx = b.indices[k] as usize;
            if idx < 13380 {
                saw_body = true;
            } else {
                saw_helper = true;
            }
            for &(jidx, bw) in &rig.weights[idx] {
                *acc.entry(jidx).or_insert(0.0) += mw * bw as f64;
            }
        }
        if saw_helper {
            helper_reference_vertices += 1;
            references_helper_tights = true;
        }
        let _ = saw_body;
        let mut entries: Vec<(u16, f32)> = acc
            .into_iter()
            .filter(|(_, w)| *w > 1e-6)
            .map(|(j, w)| (j, w as f32))
            .collect();
        entries.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        entries.truncate(MAX_INFLUENCES);
        let sum: f64 = entries.iter().map(|(_, w)| *w as f64).sum();
        ensure!(
            sum > 1e-9,
            "garment vertex {vi} ('{part_id}') has zero transferred weight sum"
        );
        for (_, w) in &mut entries {
            *w = (*w as f64 / sum) as f32;
        }
        entries.retain(|(_, w)| *w > 1e-7);
        let final_sum: f64 = entries.iter().map(|(_, w)| *w as f64).sum();
        for (j, _) in &entries {
            let joint = &rig.spec.joints[*j as usize];
            ensure!(
                joint.weighted && !joint.leaf_marker && joint.parent.is_some(),
                "garment vertex {vi} transferred weight onto nondeforming joint '{}'",
                joint.name
            );
        }
        if entries.is_empty() {
            unweighted_vertices += 1;
        } else {
            weighted_vertices += 1;
        }
        let n = entries.len();
        max_influences = max_influences.max(n);
        min_influences = min_influences.min(n);
        weight_sum_min = weight_sum_min.min(final_sum);
        weight_sum_max = weight_sum_max.max(final_sum);
        weights.push(entries);
    }
    ensure!(
        unweighted_vertices == 0,
        "part '{part_id}' has {unweighted_vertices} unweighted garment vertices after transfer"
    );
    if helper_reference_vertices > 0 {
        notes_push_unique(
            &mut notes,
            format!(
                "mapping references helper vertices on {helper_reference_vertices} garment vertices (canonical helper-tights nearest-body rig weights retained)"
            ),
        );
    }
    // Coverage mask from delete_verts using documented all-corners policy.
    let deleted = &parsed.delete_verts;
    let mut masked_source_faces = Vec::new();
    for (fi, face) in source_faces.iter().enumerate() {
        let group = groups
            .get(face.group_id as usize)
            .map(String::as_str)
            .unwrap_or("");
        if group != "body" {
            continue;
        }
        if face.corners.iter().all(|c| deleted.contains(&c.vertex)) {
            masked_source_faces.push(fi as u32);
        }
    }
    let mut masked_triangles = Vec::new();
    for (ti, tri) in render.triangle_sources.iter().enumerate() {
        let _: &TriSource = tri;
        if tri.corners.iter().all(|c| deleted.contains(&c.vertex)) {
            masked_triangles.push(ti as u32);
        }
    }
    Ok(PartAsset {
        attachment: None,
        part_id,
        revision,
        display_name,
        category,
        slots,
        asset_pack: part_asset_pack.to_string(),
        topology_sha256: part_topology.to_ascii_lowercase(),
        commercial_status,
        commercial_notes,
        rigid_joint,
        license,
        license_value: declared_license,
        source,
        source_asset,
        derivation_script,
        source_hashes,
        notes,
        part_dir: dir.to_path_buf(),
        mhclo_file: mhclo_rel.to_string(),
        mhclo_sha256: sha256_hex(&mhclo_bytes),
        obj_sha256: sha256_hex(&obj_bytes),
        mhmat_sha256,
        mhclo_uuid: parsed.uuid.or(parsed.parsed_uuid),
        mhclo_author: parsed.author,
        mhclo_description: parsed.description,
        tags: parsed.tags,
        z_depth: parsed.z_depth,
        basemesh: parsed.basemesh.unwrap_or_else(|| "hm08".to_string()),
        bindings: parsed.bindings,
        scale_refs: parsed.scale_refs,
        fallback_scale_factor: 1.0,
        delete_verts: parsed.delete_verts,
        mesh: PartMesh {
            vertex_count: garment_vertex_count,
            render_to_vertex,
            uvs,
            indices,
            triangle_count: triangle_vertices.len(),
            triangle_vertices,
        },
        weights,
        weight_diagnostics: PartWeightDiagnostics {
            garment_vertices: garment_vertex_count,
            weighted_vertices,
            unweighted_vertices,
            max_influences,
            min_influences: if min_influences == usize::MAX {
                0
            } else {
                min_influences
            },
            weight_sum_min,
            weight_sum_max,
            helper_reference_vertices,
            references_helper_tights,
        },
        masked_triangles,
        masked_source_faces,
        material,
        textures,
    })
}

fn notes_push_unique(list: &mut Vec<String>, msg: String) {
    if !list.contains(&msg) {
        list.push(msg);
    }
}

fn metadata_len_ok(path: &Path, max: usize) -> Result<bool> {
    let len = std::fs::metadata(path)?.len() as usize;
    Ok(len <= max)
}

pub fn default_parts_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_PARTS_DIR") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/parts")
}
