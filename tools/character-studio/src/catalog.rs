//! Build the metadata-driven morph control catalog from MPFB target.json.

use crate::macro_model::MacroConfig;
use crate::preset::{
    CharacterState, LOOK_CLAY, LOOK_SKIN, MPFB_PACK_LABEL, MacroProfile, PREVIEW_UNDERGARMENT_PART,
    SCHEMA_VERSION, default_eye_srgb, default_skin_srgb,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct Control {
    pub id: String,
    pub section: String,
    pub section_label: String,
    pub category: String,
    pub label: String,
    pub side: Option<&'static str>,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// Actual target file relative to targets/, with extension.
    pub positive: Option<String>,
    pub negative: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SectionSummary {
    pub id: String,
    pub label: String,
    pub control_count: usize,
    pub default_open: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MissingTarget {
    pub section: String,
    pub target: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct UnsupportedCategory {
    pub section: String,
    pub category: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Coverage {
    pub sections: usize,
    pub categories: usize,
    pub metadata_targets: usize,
    pub resolved_targets: usize,
    pub missing_targets: Vec<MissingTarget>,
    pub unsupported_categories: Vec<UnsupportedCategory>,
    pub custom_controls: usize,
    pub controls: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub state: CharacterState,
}

#[derive(Clone, Debug, Serialize)]
pub struct Palette {
    pub name: String,
    pub skin_srgb: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MacroControl {
    pub id: String,
    pub label: String,
    pub group: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub note: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct MacroExposure {
    pub label: String,
    pub adjustable: bool,
    pub note: String,
    pub fixed: MacroProfile,
    pub adult_age_bounds: [f64; 2],
    pub controls: Vec<MacroControl>,
    pub unsupported_macros: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MaterialMode {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct MaterialControlsInfo {
    pub modes: Vec<MaterialMode>,
    pub skin_srgb_default: String,
    pub eyes_srgb_default: String,
    pub skin_palette: Vec<Palette>,
    pub eye_palette: Vec<Palette>,
    pub clay_srgb: &'static str,
    pub hair_available: bool,
    pub hair_note: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct PreviewPartCatalog {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_visible: bool,
    pub scope: &'static str,
    pub material_key: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct LandmarkCatalogInfo {
    pub schema_version: u32,
    pub endpoint: &'static str,
    pub export_format: &'static str,
    pub note: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct MeshSummary {
    pub canonical_vertices: usize,
    pub source_faces: usize,
    pub source_uvs: usize,
    pub visible_triangles: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Catalog {
    pub schema_version: u32,
    pub asset_pack: String,
    pub asset_label: String,
    pub topology_sha256: String,
    pub mesh: MeshSummary,
    pub sections: Vec<SectionSummary>,
    pub controls: Vec<Control>,
    pub featured_controls: Vec<String>,
    pub presets: Vec<Preset>,
    pub palette: Vec<Palette>,
    pub macro_controls: MacroExposure,
    pub material_controls: MaterialControlsInfo,
    pub preview_parts: Vec<PreviewPartCatalog>,
    pub landmarks: LandmarkCatalogInfo,
    pub coverage: Coverage,
    pub warnings: Vec<String>,
    #[serde(skip)]
    pub target_paths: BTreeMap<String, PathBuf>,
}

fn pretty_label(raw: &str) -> String {
    raw.replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn resolve_target_file(targets_root: &Path, section: &str, name: &str) -> Option<String> {
    if name.is_empty()
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || section.contains("..")
        || section.contains('/')
    {
        return None;
    }
    for ext in [".target.gz", ".target"] {
        let rel = format!("{section}/{name}{ext}");
        if targets_root.join(&rel).is_file() {
            return Some(rel);
        }
    }
    None
}

fn get_str<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

#[derive(Clone, Debug, Deserialize)]
struct CustomManifest {
    schema_version: u32,
    topology_sha256: String,
    controls: Vec<CustomControlDef>,
    targets: Vec<CustomTargetEntry>,
}

#[derive(Clone, Debug, Deserialize)]
struct CustomControlDef {
    id: String,
    section: String,
    section_label: String,
    category: String,
    label: String,
    #[serde(default)]
    side: Option<String>,
    min: f64,
    max: f64,
    #[serde(default)]
    default: f64,
    #[serde(default)]
    positive_file: Option<String>,
    #[serde(default)]
    negative_file: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct CustomTargetEntry {
    file: String,
    sha256: String,
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(hex::encode(h.finalize()))
}

struct CustomSectionInfo {
    id: String,
    label: String,
    control_count: usize,
}

struct CustomTargetsLoaded {
    controls: Vec<Control>,
    section: Option<CustomSectionInfo>,
    files: Vec<(String, PathBuf)>,
    target_count: usize,
}

fn load_custom_targets(custom_dir: &Path, topology_sha256: &str) -> Result<CustomTargetsLoaded> {
    let manifest_path = custom_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(anyhow::anyhow!(
            "custom target manifest missing: {}",
            manifest_path.display()
        ));
    }
    let manifest: CustomManifest = serde_json::from_str(&std::fs::read_to_string(&manifest_path)?)
        .with_context(|| format!("invalid custom target manifest {}", manifest_path.display()))?;
    if manifest.schema_version != 1 {
        anyhow::bail!(
            "unsupported custom target manifest schema {}",
            manifest.schema_version
        );
    }
    if manifest.topology_sha256 != topology_sha256 {
        anyhow::bail!(
            "custom target topology mismatch: manifest {} != mesh {}",
            manifest.topology_sha256,
            topology_sha256
        );
    }
    let mut expected = BTreeMap::<String, String>::new();
    for entry in &manifest.targets {
        if entry.file.is_empty()
            || entry.file.contains('/')
            || entry.file.contains('\\')
            || entry.file.contains("..")
        {
            anyhow::bail!("unsafe custom target file name '{}'", entry.file);
        }
        let p = custom_dir.join(&entry.file);
        if !p.is_file() {
            anyhow::bail!("custom target file missing: {}", p.display());
        }
        let actual = sha256_file(&p)?;
        if !actual.eq_ignore_ascii_case(&entry.sha256) {
            anyhow::bail!(
                "custom target hash mismatch for {}: expected {}, got {}",
                entry.file,
                entry.sha256,
                actual
            );
        }
        expected.insert(entry.file.clone(), actual);
    }
    let mut controls = Vec::new();
    let mut files = Vec::<(String, PathBuf)>::new();
    let mut section_info: Option<CustomSectionInfo> = None;
    for def in &manifest.controls {
        if def.id.is_empty() || def.min >= def.max || !def.min.is_finite() || !def.max.is_finite() {
            anyhow::bail!("invalid custom control definition '{}'", def.id);
        }
        if def.default < def.min || def.default > def.max || !def.default.is_finite() {
            anyhow::bail!("invalid custom control default for '{}'", def.id);
        }
        if !def.id.contains('/') || def.id.contains("..") {
            anyhow::bail!("unsafe custom control id '{}'", def.id);
        }
        let mut resolve = |opt: &Option<String>| -> Result<Option<String>> {
            if let Some(file) = opt {
                if !expected.contains_key(file) {
                    anyhow::bail!(
                        "custom control '{}' references unlisted target file '{}'",
                        def.id,
                        file
                    );
                }
                let key = format!("custom/{file}");
                files.push((key.clone(), custom_dir.join(file)));
                Ok(Some(key))
            } else {
                Ok(None)
            }
        };
        let positive = resolve(&def.positive_file)?;
        let negative = resolve(&def.negative_file)?;
        if positive.is_none() && negative.is_none() {
            anyhow::bail!("custom control '{}' has no target files", def.id);
        }
        let side = match def.side.as_deref() {
            None => None,
            Some("left") => Some("left"),
            Some("right") => Some("right"),
            Some(other) => anyhow::bail!("custom control '{}' has bad side '{other}'", def.id),
        };
        section_info = Some(CustomSectionInfo {
            id: def.section.clone(),
            label: def.section_label.clone(),
            control_count: 0,
        });
        controls.push(Control {
            id: def.id.clone(),
            section: def.section.clone(),
            section_label: def.section_label.clone(),
            category: def.category.clone(),
            label: def.label.clone(),
            side,
            min: def.min,
            max: def.max,
            default: def.default,
            positive,
            negative,
        });
        if let Some(section) = section_info.as_mut() {
            section.control_count += 1;
        }
    }
    Ok(CustomTargetsLoaded {
        controls,
        section: section_info,
        files,
        target_count: manifest.targets.len(),
    })
}

fn build_macro_controls(config: &MacroConfig) -> Result<Vec<MacroControl>> {
    let specs: [(&str, &str, &str, f64, f64, f64, &str); 8] = [
        (
            "gender",
            "Gender (female -> male)",
            "macro",
            0.0,
            1.0,
            0.0,
            "0 = female, 1 = male; MPFB blends both targets near the ends.",
        ),
        (
            "age",
            "Age (young adult -> old)",
            "macro",
            0.5,
            1.0,
            0.5,
            "Adult preset bounds: 0.5 young adult to 1.0 old; child/baby ages are outside this first tool.",
        ),
        (
            "muscle",
            "Muscularity",
            "macro",
            0.0,
            1.0,
            0.5,
            "Minimum to maximum muscle.",
        ),
        (
            "weight",
            "Weight",
            "macro",
            0.0,
            1.0,
            0.5,
            "Minimum to maximum weight.",
        ),
        (
            "proportions",
            "Proportions",
            "macro",
            0.0,
            1.0,
            0.5,
            "Midpoint is the neutral gap in macro.json; extreme values select proportion targets.",
        ),
        (
            "height",
            "Height",
            "macro",
            0.0,
            1.0,
            0.5,
            "Midpoint is average-height gap in macro.json; ends select min/max height targets.",
        ),
        (
            "cupsize",
            "Cup size",
            "macro",
            0.0,
            1.0,
            0.5,
            "Female breast targets; neutral near average.",
        ),
        (
            "firmness",
            "Breast firmness",
            "macro",
            0.0,
            1.0,
            0.5,
            "Female breast targets; neutral near average.",
        ),
    ];
    let mut controls = Vec::new();
    for (id, label, group, min, max, default, note) in specs {
        if !config.macrotargets.contains_key(id) {
            anyhow::bail!("macro metadata missing control '{id}'");
        }
        controls.push(MacroControl {
            id: id.to_string(),
            label: label.to_string(),
            group,
            min,
            max,
            default,
            note,
        });
    }
    let third = 1.0 / 3.0;
    for (id, label) in [
        ("race.asian", "Ancestry: Asian"),
        ("race.caucasian", "Ancestry: Caucasian"),
        ("race.african", "Ancestry: African"),
    ] {
        controls.push(MacroControl {
            id: id.to_string(),
            label: label.to_string(),
            group: "ancestry",
            min: 0.0,
            max: 1.0,
            default: third,
            note: "Raw MPFB race component weight; default presets use equal thirds.",
        });
    }
    Ok(controls)
}

#[allow(clippy::too_many_arguments)]
pub fn build_catalog(
    asset_pack: &str,
    topology_sha256: &str,
    mesh_summary: MeshSummary,
    targets_root: &Path,
    target_json_path: &Path,
    custom_targets_dir: Option<&Path>,
    macro_config: &MacroConfig,
) -> Result<Catalog> {
    let text = std::fs::read_to_string(target_json_path)
        .with_context(|| format!("cannot read {}", target_json_path.display()))?;
    let root: Value = serde_json::from_str(&text).context("invalid target.json metadata")?;
    let sections_val = root
        .as_object()
        .context("target.json root is not an object")?;

    let mut sections = Vec::new();
    let mut controls = Vec::new();
    let mut target_paths = BTreeMap::new();
    let mut missing_targets = Vec::new();
    let mut unsupported_categories = Vec::new();
    let mut metadata_targets = 0usize;
    let mut resolved_targets = 0usize;
    let mut category_count = 0usize;
    let mut all_control_ids = BTreeSet::new();

    for (section_id, section_val) in sections_val {
        let section_label = get_str(section_val, "label").to_string();
        let section_label = if section_label.is_empty() {
            pretty_label(section_id)
        } else {
            section_label
        };
        let cats = section_val
            .get("categories")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for cat in &cats {
            category_count += 1;
            let cat_name = get_str(cat, "name").to_string();
            let cat_label_raw = get_str(cat, "label");
            let cat_label = if cat_label_raw.is_empty() {
                pretty_label(&cat_name)
            } else {
                pretty_label(cat_label_raw)
            };
            let has_lr = cat
                .get("has_left_and_right")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let targets = cat
                .get("targets")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for t in &targets {
                if let Some(t) = t.as_str() {
                    metadata_targets += 1;
                    if resolve_target_file(targets_root, section_id, t).is_some() {
                        resolved_targets += 1;
                    } else {
                        missing_targets.push(MissingTarget {
                            section: section_id.clone(),
                            target: t.to_string(),
                        });
                    }
                }
            }
            let opposites = cat.get("opposites").and_then(Value::as_object);

            let mut add_control =
                |id: String, side: Option<&'static str>, pos: &str, neg: &str, base_label: &str| {
                    let pos_rel = if pos.is_empty() {
                        None
                    } else {
                        resolve_target_file(targets_root, section_id, pos)
                    };
                    let neg_rel = if neg.is_empty() {
                        None
                    } else {
                        resolve_target_file(targets_root, section_id, neg)
                    };
                    if pos_rel.is_none() && neg_rel.is_none() {
                        unsupported_categories.push(UnsupportedCategory {
                        section: section_id.clone(),
                        category: cat_name.clone(),
                        reason: format!(
                            "no resolvable target for side {} (positive='{pos}', negative='{neg}')",
                            side.unwrap_or("unsided")
                        ),
                    });
                        return;
                    }
                    let (min, max) = match (&pos_rel, &neg_rel) {
                        (Some(p), Some(n)) => {
                            target_paths.insert(p.clone(), targets_root.join(p));
                            target_paths.insert(n.clone(), targets_root.join(n));
                            (-1.0, 1.0)
                        }
                        (Some(p), None) => {
                            target_paths.insert(p.clone(), targets_root.join(p));
                            (0.0, 1.0)
                        }
                        (None, Some(n)) => {
                            target_paths.insert(n.clone(), targets_root.join(n));
                            (-1.0, 0.0)
                        }
                        (None, None) => unreachable!(),
                    };
                    let mut display = base_label.to_string();
                    if let Some(s) = side {
                        display.push_str(match s {
                            "left" => " (L)",
                            "right" => " (R)",
                            _ => "",
                        });
                    }
                    all_control_ids.insert(id.clone());
                    controls.push(Control {
                        id,
                        section: section_id.clone(),
                        section_label: section_label.clone(),
                        category: cat_name.clone(),
                        label: display,
                        side,
                        min,
                        max,
                        default: 0.0,
                        positive: pos_rel,
                        negative: neg_rel,
                    });
                };

            if opposites.is_some() {
                let opp_val = cat.get("opposites").unwrap();
                let mut made = false;
                if has_lr {
                    for (side, pos_key, neg_key) in [
                        ("left", "positive-left", "negative-left"),
                        ("right", "positive-right", "negative-right"),
                    ] {
                        let pos = get_str(opp_val, pos_key);
                        let neg = get_str(opp_val, neg_key);
                        if !pos.is_empty() || !neg.is_empty() {
                            add_control(
                                format!("{section_id}/{cat_name}:{side}"),
                                Some(side),
                                pos,
                                neg,
                                &cat_label,
                            );
                            made = true;
                        }
                    }
                }
                let pos_u = get_str(opp_val, "positive-unsided");
                let neg_u = get_str(opp_val, "negative-unsided");
                if !pos_u.is_empty() || !neg_u.is_empty() {
                    add_control(
                        format!("{section_id}/{cat_name}"),
                        None,
                        pos_u,
                        neg_u,
                        &cat_label,
                    );
                    made = true;
                }
                if !made {
                    unsupported_categories.push(UnsupportedCategory {
                        section: section_id.clone(),
                        category: cat_name.clone(),
                        reason: "category has opposites but no usable side/unsided targets".into(),
                    });
                }
            } else {
                // One-sided category. Prefer explicit per-side targets when present.
                let mut side_handled = false;
                if has_lr {
                    let left_name = targets
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|t| t.starts_with("l-") || t.starts_with("left-"));
                    let right_name = targets
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|t| t.starts_with("r-") || t.starts_with("right-"));
                    if left_name.is_some() || right_name.is_some() {
                        side_handled = true;
                        if let Some(t) = left_name {
                            add_control(
                                format!("{section_id}/{cat_name}:left"),
                                Some("left"),
                                t,
                                "",
                                &cat_label,
                            );
                        }
                        if let Some(t) = right_name {
                            add_control(
                                format!("{section_id}/{cat_name}:right"),
                                Some("right"),
                                t,
                                "",
                                &cat_label,
                            );
                        }
                    }
                }
                if !side_handled {
                    if let Some(t) = targets.first().and_then(Value::as_str) {
                        add_control(format!("{section_id}/{cat_name}"), None, t, "", &cat_label);
                    } else {
                        unsupported_categories.push(UnsupportedCategory {
                            section: section_id.clone(),
                            category: cat_name.clone(),
                            reason: "one-sided category has no target names".into(),
                        });
                    }
                }
            }
        }
        sections.push(SectionSummary {
            id: section_id.clone(),
            label: section_label,
            control_count: controls.iter().filter(|c| c.section == *section_id).count(),
            default_open: matches!(
                section_id.as_str(),
                "nose" | "chin" | "eyes" | "ears" | "torso"
            ),
        });
    }

    let mut custom_control_count = 0usize;
    if let Some(custom_dir) = custom_targets_dir {
        let loaded = load_custom_targets(custom_dir, topology_sha256)?;
        let _target_count = loaded.target_count;
        custom_control_count = loaded.controls.len();
        for (key, path) in loaded.files {
            target_paths.insert(key, path);
        }
        for c in &loaded.controls {
            all_control_ids.insert(c.id.clone());
        }
        controls.extend(loaded.controls);
        if let Some(section) = loaded.section {
            sections.push(SectionSummary {
                id: section.id,
                label: section.label,
                control_count: section.control_count,
                default_open: true,
            });
        }
    }

    let human = CharacterState::human_female(asset_pack, topology_sha256);
    let human_male = CharacterState::human_male(asset_pack, topology_sha256);
    let mut elf = CharacterState::dark_elf_female(asset_pack, topology_sha256);
    let mut elf_male = CharacterState::dark_elf_male(asset_pack, topology_sha256);
    if all_control_ids.contains("custom/elf-ear-point:left")
        && all_control_ids.contains("custom/elf-ear-point:right")
    {
        for state in [&mut elf, &mut elf_male] {
            state.detail.clear();
            state
                .detail
                .insert("custom/elf-ear-point:left".to_string(), 1.0);
            state
                .detail
                .insert("custom/elf-ear-point:right".to_string(), 1.0);
        }
    } else {
        // Upstream target.json defines negative as pointed and positive as triangle.
        for state in [&mut elf, &mut elf_male] {
            state.detail.clear();
            state
                .detail
                .insert("ears/ear-shape-pointed-triangle:left".to_string(), -1.0);
            state
                .detail
                .insert("ears/ear-shape-pointed-triangle:right".to_string(), -1.0);
        }
    }
    let preset = |id: &str, label: &str, description: &str, state: CharacterState| Preset {
        id: id.to_string(),
        label: label.to_string(),
        description: description.to_string(),
        state,
    };
    let mut featured_list: Vec<&str> = vec![
        "nose/nose-width1-decr-incr",
        "nose/nose-scale-vert-decr-incr",
        "chin/chin-jaw-drop-decr-incr",
        "chin/chin-prominent-decr-incr",
        "eyes/eye-trans-in-out:left",
        "eyes/eye-trans-in-out:right",
        "eyes/eye-scale-decr-incr:left",
        "eyes/eye-scale-decr-incr:right",
        "eyes/eye-height1-decr-incr:left",
        "eyes/eye-height1-decr-incr:right",
        "ears/ear-scale-decr-incr:left",
        "ears/ear-scale-decr-incr:right",
        "ears/ear-rot-backward-forward:left",
        "ears/ear-rot-backward-forward:right",
    ];
    if all_control_ids.contains("custom/elf-ear-point:left") {
        featured_list.push("custom/elf-ear-point:left");
        featured_list.push("custom/elf-ear-point:right");
    } else {
        featured_list.push("ears/ear-shape-pointed-triangle:left");
        featured_list.push("ears/ear-shape-pointed-triangle:right");
    }
    featured_list.push("torso/measure-shoulder-dist-decr-incr");
    featured_list.push("torso/measure-waist-circ-decr-incr");
    let featured_controls: Vec<String> = featured_list
        .into_iter()
        .filter(|id| all_control_ids.contains(*id))
        .map(str::to_string)
        .collect();

    let control_count = controls.len();
    let mut warnings = Vec::new();
    if !missing_targets.is_empty() {
        warnings.push(format!(
            "{} metadata targets are missing from the asset pack",
            missing_targets.len()
        ));
    }
    if control_count == 0 {
        warnings.push("no usable morph controls were resolved".to_string());
    }

    Ok(Catalog {
        schema_version: SCHEMA_VERSION,
        asset_pack: asset_pack.to_string(),
        asset_label: MPFB_PACK_LABEL.to_string(),
        topology_sha256: topology_sha256.to_string(),
        mesh: mesh_summary,
        sections,
        controls,
        featured_controls,
        presets: vec![
            preset(
                "human_female",
                "Human female",
                "Adult female hm08 profile (age 0.5 young adult, equal ancestry mix) with neutral skin and no detail targets.",
                human,
            ),
            preset(
                "human_male",
                "Human male",
                "Adult male hm08 profile from MPFB macro data with neutral skin and no detail targets.",
                human_male,
            ),
            preset(
                "dark_elf_female",
                "Dark elf female",
                "Adult female hm08 profile with same topology; pointed ear morph and blue-grey skin tint.",
                elf,
            ),
            preset(
                "dark_elf_male",
                "Dark elf male",
                "Adult male hm08 profile with same topology; pointed ear morph and blue-grey skin tint.",
                elf_male,
            ),
        ],
        palette: vec![
            Palette {
                name: "Blue-grey shadow".into(),
                skin_srgb: "#394655".into(),
            },
            Palette {
                name: "Blue-grey mid".into(),
                skin_srgb: "#566478".into(),
            },
            Palette {
                name: "Blue-grey light".into(),
                skin_srgb: "#78818A".into(),
            },
            Palette {
                name: "Human warm neutral".into(),
                skin_srgb: "#C8A590".into(),
            },
        ],
        macro_controls: MacroExposure {
            label: "MPFB macro controls (adult bounds)".into(),
            adjustable: true,
            note: "Macros resolve through the pinned MPFB macro metadata; age is limited to adult young-to-old (0.5..1.0) in this first tool.".into(),
            fixed: MacroProfile::fixed_adult_female(),
            adult_age_bounds: [0.5, 1.0],
            controls: build_macro_controls(macro_config)?,
            unsupported_macros: vec![
                "baby/child age combinations (age < 0.5) are outside the Phase C adult bounds and are rejected by the resolver".to_string(),
            ],
            notes: vec![
                "All eight macro traits plus raw MPFB ancestry weights resolve against the pinned mpfb2.0.18 target pack.".to_string(),
                "Ancestry weights are the raw MPFB race component weights (default equal thirds), not normalized automatically.".to_string(),
                "Child/baby ages below 0.5 are outside the first-tool adult bounds and rejected rather than mislabeled.".to_string(),
            ],
        },
        material_controls: MaterialControlsInfo {
            modes: vec![
                MaterialMode {
                    id: LOOK_SKIN,
                    label: "Skin / material tint",
                    description: "Tinted skin plus separate eye/teeth/lash materials.",
                },
                MaterialMode {
                    id: crate::preset::LOOK_DEEP,
                    label: "Deep folk · textured",
                    description: "Tintable skin pigment and amber irises. Eye tint multiplies the full eye.",
                },
                MaterialMode {
                    id: LOOK_CLAY,
                    label: "Neutral clay",
                    description: "Uniform matte neutral clay for morph and silhouette inspection.",
                },
            ],
            skin_srgb_default: default_skin_srgb(),
            eyes_srgb_default: default_eye_srgb(),
            skin_palette: vec![
                Palette { name: "Blue-grey shadow".into(), skin_srgb: "#394655".into() },
                Palette { name: "Blue-grey mid".into(), skin_srgb: "#566478".into() },
                Palette { name: "Blue-grey light".into(), skin_srgb: "#78818A".into() },
                Palette { name: "Human warm neutral".into(), skin_srgb: "#C8A590".into() },
            ],
            eye_palette: vec![
                Palette { name: "Neutral sclera".into(), skin_srgb: "#D9D3C7".into() },
                Palette { name: "Steel blue".into(), skin_srgb: "#5D7D99".into() },
                Palette { name: "Amber".into(), skin_srgb: "#A8783E".into() },
                Palette { name: "Deep green".into(), skin_srgb: "#4F7A63".into() },
            ],
            clay_srgb: "#B8B3A8",
            hair_available: false,
            hair_note: "The core body has no hair material. Under Modular parts, equip Swept ponytail or Short swept · sculpted and expand the selected part to edit its finish.",
        },
        preview_parts: vec![PreviewPartCatalog {
            id: PREVIEW_UNDERGARMENT_PART,
            label: "Basic undergarment preview",
            description: "Removable opaque shorts + top preview shell over the untouched anatomical body mesh; off by default.",
            default_visible: false,
            scope: "Preview-only mask shell on helper-tights; fitted/skinned modular garments belong to Phase D.",
            material_key: "undergarment",
        }],
        landmarks: LandmarkCatalogInfo {
            schema_version: 1,
            endpoint: "POST /api/landmarks",
            export_format: "landmarks",
            note: "Evaluated centroids of canonical hm08 joint-* helper cube groups, with inspected MPFB helper-to-joint metadata (basemesh_vertex_groups.json and upstream standard rig cube_name references). Diagnostic landmarks only; not an automatic skeleton or a claim that every helper is a bone pivot, and not the Phase D Mixamo skeleton.",
        },
        coverage: Coverage {
            sections: sections_val.len(),
            categories: category_count,
            metadata_targets,
            resolved_targets,
            missing_targets,
            unsupported_categories,
            custom_controls: custom_control_count,
            controls: control_count,
        },
        warnings,
        target_paths,
    })
}
