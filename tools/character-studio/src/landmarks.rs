//! Versioned evaluated anatomical landmark diagnostics from hm08 helper cubes.
//!
//! Every source `joint-*` group is a small cube preserved in the canonical
//! mesh and morphed with the body. We report the arithmetic centroid of its
//! evaluated vertices. These are diagnostic landmarks, not a claim that every
//! helper group is a bone pivot; Phase D fits the actual Mixamo reference
//! skeleton to these positions.

use crate::assets::AssetPack;
use crate::preset::CharacterState;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const LANDMARK_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize)]
pub struct LandmarkPoint {
    pub id: String,
    pub label: String,
    pub region: &'static str,
    pub source_group: String,
    pub helper_kind: &'static str,
    pub vertex_count: usize,
    pub canonical_vertices: Vec<u32>,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct RigCubeReference {
    pub rig_file: String,
    pub bone: String,
    pub end: &'static str,
    pub strategy: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct HelperJointMetadata {
    pub source_group: String,
    pub metadata_vertex_ranges: Vec<[u32; 2]>,
    pub canonical_vertex_count: usize,
    pub vertex_ranges_match_metadata: bool,
    pub upstream_cube_references: Vec<RigCubeReference>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HelperJointMetadataSummary {
    pub vertex_groups_file: &'static str,
    pub joint_cubes_ranges: Vec<[u32; 2]>,
    pub upstream_rig_files: Vec<String>,
    pub upstream_rig_reference_count: usize,
    pub note: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct LandmarkReport {
    pub landmark_schema_version: u32,
    pub asset_pack: String,
    pub topology_sha256: String,
    pub coordinate_system: &'static str,
    pub method: &'static str,
    pub canonical_vertex_count: usize,
    pub helper_group_count: usize,
    pub helper_vertex_count: usize,
    pub primary_landmarks: Vec<LandmarkPoint>,
    pub joint_groups: Vec<LandmarkPoint>,
    pub helper_joint_metadata: Vec<HelperJointMetadata>,
    pub helper_metadata_summary: HelperJointMetadataSummary,
    pub warnings: Vec<String>,
}

fn region_for_group(group: &str) -> &'static str {
    match group {
        "joint-ground" => "ground",
        "joint-head" | "joint-head-2" => "head",
        "joint-jaw" | "joint-mouth" => "face",
        "joint-neck" => "neck",
        "joint-pelvis" => "pelvis",
        g if g.starts_with("joint-spine") => "spine",
        g if g.starts_with("joint-tongue") => "mouth",
        g if g.contains("-eye") || g.contains("lid") => "eye",
        g if g.contains("-shoulder") || g.contains("-clavicle") || g.contains("-scapula") => {
            "shoulder_girdle"
        }
        g if g.contains("-elbow") || g.contains("-upper-leg") => "limb_proximal",
        g if g.contains("-hand") || g.contains("-finger") => "hand",
        g if g.contains("-knee") || g.contains("-lower") => "limb_mid",
        g if g.contains("-ankle") || g.contains("-foot") || g.contains("-toe") => "foot",
        _ => "other",
    }
}

fn centroid(positions: &[f32], indices: &[u32]) -> Result<[f32; 3], String> {
    if indices.is_empty() {
        return Err("helper group has no canonical vertices".to_string());
    }
    let mut sum = [0.0_f64; 3];
    for &idx in indices {
        let base = idx as usize * 3;
        if base + 2 >= positions.len() {
            return Err(format!("helper vertex index {idx} out of range"));
        }
        for k in 0..3 {
            let v = positions[base + k];
            if !v.is_finite() {
                return Err(format!("non-finite helper vertex at index {idx}"));
            }
            sum[k] += v as f64;
        }
    }
    let n = indices.len() as f64;
    Ok([
        (sum[0] / n) as f32,
        (sum[1] / n) as f32,
        (sum[2] / n) as f32,
    ])
}

fn point(
    pack: &AssetPack,
    positions: &[f32],
    source_group: &str,
    id: String,
    label: String,
) -> Result<Option<LandmarkPoint>, String> {
    let Some(gid) = pack.groups.iter().position(|g| g == source_group) else {
        return Ok(None);
    };
    let vertices = &pack.group_vertices[gid];
    let position = centroid(positions, vertices)?;
    Ok(Some(LandmarkPoint {
        id,
        label,
        region: region_for_group(source_group),
        source_group: source_group.to_string(),
        helper_kind: "joint-helper cube (8 vertices / 6 faces)",
        vertex_count: vertices.len(),
        canonical_vertices: vertices.clone(),
        position,
    }))
}

const PRIMARY_SPECS: &[(&str, &str, &str)] = &[
    ("head_base", "Head base landmark", "joint-head"),
    ("head_top", "Head top landmark", "joint-head-2"),
    ("neck", "Neck landmark", "joint-neck"),
    ("pelvis", "Pelvis landmark", "joint-pelvis"),
    ("spine_1", "Spine 1 landmark", "joint-spine-1"),
    ("spine_2", "Spine 2 landmark", "joint-spine-2"),
    ("spine_3", "Spine 3 landmark", "joint-spine-3"),
    ("spine_4", "Spine 4 landmark", "joint-spine-4"),
    ("eye_L", "Left eye landmark", "joint-l-eye"),
    ("eye_R", "Right eye landmark", "joint-r-eye"),
    ("clavicle_L", "Left clavicle landmark", "joint-l-clavicle"),
    ("clavicle_R", "Right clavicle landmark", "joint-r-clavicle"),
    ("scapula_L", "Left scapula landmark", "joint-l-scapula"),
    ("scapula_R", "Right scapula landmark", "joint-r-scapula"),
    ("shoulder_L", "Left shoulder landmark", "joint-l-shoulder"),
    ("shoulder_R", "Right shoulder landmark", "joint-r-shoulder"),
    ("elbow_L", "Left elbow landmark", "joint-l-elbow"),
    ("elbow_R", "Right elbow landmark", "joint-r-elbow"),
    ("wrist_L", "Left wrist landmark", "joint-l-hand"),
    ("wrist_R", "Right wrist landmark", "joint-r-hand"),
    ("hand_mid_L", "Left hand mid landmark", "joint-l-hand-2"),
    ("hand_mid_R", "Right hand mid landmark", "joint-r-hand-2"),
    (
        "hand_distal_L",
        "Left hand distal landmark",
        "joint-l-hand-3",
    ),
    (
        "hand_distal_R",
        "Right hand distal landmark",
        "joint-r-hand-3",
    ),
    ("hip_L", "Left hip/upper-leg landmark", "joint-l-upper-leg"),
    ("hip_R", "Right hip/upper-leg landmark", "joint-r-upper-leg"),
    ("knee_L", "Left knee landmark", "joint-l-knee"),
    ("knee_R", "Right knee landmark", "joint-r-knee"),
    ("ankle_L", "Left ankle landmark", "joint-l-ankle"),
    ("ankle_R", "Right ankle landmark", "joint-r-ankle"),
    ("foot_1_L", "Left foot helper 1", "joint-l-foot-1"),
    ("foot_1_R", "Right foot helper 1", "joint-r-foot-1"),
    ("foot_2_L", "Left foot helper 2", "joint-l-foot-2"),
    ("foot_2_R", "Right foot helper 2", "joint-r-foot-2"),
    (
        "big_toe_base_L",
        "Left big-toe base landmark",
        "joint-l-toe-1-1",
    ),
    (
        "big_toe_base_R",
        "Right big-toe base landmark",
        "joint-r-toe-1-1",
    ),
    (
        "big_toe_mid_L",
        "Left big-toe mid landmark",
        "joint-l-toe-1-2",
    ),
    (
        "big_toe_mid_R",
        "Right big-toe mid landmark",
        "joint-r-toe-1-2",
    ),
    (
        "big_toe_tip_L",
        "Left big-toe tip landmark",
        "joint-l-toe-1-3",
    ),
    (
        "big_toe_tip_R",
        "Right big-toe tip landmark",
        "joint-r-toe-1-3",
    ),
];

pub fn build_landmark_report(
    pack: &AssetPack,
    state: &CharacterState,
    positions: &[f32],
) -> Result<LandmarkReport, String> {
    let _ = state;
    let mut joint_groups = Vec::new();
    let mut helper_vertices = 0usize;
    for group in &pack.groups {
        if !group.starts_with("joint-") {
            continue;
        }
        if let Some(p) = point(pack, positions, group, group.clone(), group.clone())? {
            helper_vertices += p.vertex_count;
            joint_groups.push(p);
        }
    }
    let mut primary = Vec::new();
    for (id, label, group) in PRIMARY_SPECS {
        if let Some(p) = point(
            pack,
            positions,
            group,
            (*id).to_string(),
            (*label).to_string(),
        )? {
            primary.push(p);
        }
    }
    // Include every finger joint in the primary diagnostic list as well, so
    // finger checks do not require parsing the raw joint_groups array.
    for side in ["l", "r"] {
        for digit in 1..=5 {
            for segment in 1..=4 {
                let group = format!("joint-{side}-finger-{digit}-{segment}");
                let id = format!("finger_{digit}_{segment}_{}", side.to_uppercase());
                let label = format!(
                    "{} finger {digit} joint {segment}",
                    if side == "l" { "Left" } else { "Right" }
                );
                if let Some(p) = point(pack, positions, &group, id, label)? {
                    primary.push(p);
                }
            }
        }
    }
    for side in ["l", "r"] {
        for digit in 1..=5 {
            for segment in 1..=4 {
                let group = format!("joint-{side}-toe-{digit}-{segment}");
                let id = format!("toe_{digit}_{segment}_{}", side.to_uppercase());
                let label = format!(
                    "{} toe {digit} joint {segment}",
                    if side == "l" { "Left" } else { "Right" }
                );
                if let Some(p) = point(pack, positions, &group, id, label)? {
                    primary.push(p);
                }
            }
        }
    }
    primary.sort_by(|a, b| a.id.cmp(&b.id));
    joint_groups.sort_by(|a, b| a.source_group.cmp(&b.source_group));
    if primary.is_empty() || joint_groups.is_empty() {
        return Err("no joint-* helper landmark groups were found in the canonical mesh".into());
    }
    let mut warnings = vec![
        "Landmark positions are arithmetic centroids of evaluated canonical joint-* helper cube groups (8 vertices / 6 faces each).".to_string(),
        "Helper cubes are diagnostic anatomical references preserved through morphs; they are not an automatic skeleton and not every helper group is a bone pivot.".to_string(),
        "Phase D fits the actual owner Mixamo full-finger reference skeleton to these canonical landmarks; no fixed 60-bone skeleton is assumed here.".to_string(),
    ];
    if pack.group_info.iter().any(|g| g.name == "joint-ground") {
        warnings.push(
            "joint-ground is the ground reference helper, not an anatomical joint.".to_string(),
        );
    }
    let (helper_joint_metadata, helper_metadata_summary, metadata_warnings) =
        build_helper_metadata(pack);
    warnings.extend(metadata_warnings);
    Ok(LandmarkReport {
        landmark_schema_version: LANDMARK_SCHEMA_VERSION,
        asset_pack: pack.asset_pack.clone(),
        topology_sha256: pack.topology_sha256.clone(),
        coordinate_system: "canonical LAS metres, right-handed: +X anatomical right, +Y forward, +Z up",
        method: "centroid of evaluated canonical vertices in each named hm08 joint-* helper cube group; diagnostics only, not an automatic bone-pivot fit",
        canonical_vertex_count: pack.base_positions.len(),
        helper_group_count: joint_groups.len(),
        helper_vertex_count: helper_vertices,
        primary_landmarks: primary,
        joint_groups,
        helper_joint_metadata,
        helper_metadata_summary,
        warnings,
    })
}

fn parse_ranges(value: Option<&Value>) -> Vec<[u32; 2]> {
    let mut ranges = Vec::new();
    if let Some(items) = value.and_then(Value::as_array) {
        for item in items {
            if let Some(pair) = item.as_array() {
                if pair.len() == 2 {
                    if let (Some(a), Some(b)) = (pair[0].as_u64(), pair[1].as_u64()) {
                        ranges.push([a as u32, b as u32]);
                    }
                }
            }
        }
    }
    ranges
}

fn walk_rig_metadata(
    value: &Value,
    key_name: Option<&str>,
    rig_file: &str,
    out: &mut BTreeMap<String, Vec<RigCubeReference>>,
) {
    match value {
        Value::Object(map) => {
            let looks_like_bone = map
                .get("head")
                .and_then(Value::as_object)
                .is_some_and(|m| m.contains_key("strategy") || m.contains_key("cube_name"))
                || map
                    .get("tail")
                    .and_then(Value::as_object)
                    .is_some_and(|m| m.contains_key("strategy") || m.contains_key("cube_name"));
            if looks_like_bone {
                let bone = key_name.unwrap_or("").to_string();
                for (end, field) in [("head", "head"), ("tail", "tail")] {
                    if let Some(end_obj) = map.get(field).and_then(Value::as_object) {
                        if let Some(cube) = end_obj.get("cube_name").and_then(Value::as_str) {
                            let strategy = end_obj
                                .get("strategy")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            out.entry(cube.to_string())
                                .or_default()
                                .push(RigCubeReference {
                                    rig_file: rig_file.to_string(),
                                    bone: bone.clone(),
                                    end,
                                    strategy,
                                });
                        }
                    }
                }
            }
            for (k, v) in map {
                if k == "head" || k == "tail" {
                    continue;
                }
                walk_rig_metadata(v, Some(k.as_str()), rig_file, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_rig_metadata(item, key_name, rig_file, out);
            }
        }
        _ => {}
    }
}

const STANDARD_RIG_FILES: &[&str] = &[
    "rig.cmu_mb.json",
    "rig.default.json",
    "rig.default_no_toes.json",
    "rig.game_engine.json",
    "rig.game_engine_with_breast.json",
    "rig.mixamo.json",
    "rig.mixamo_unity.json",
    "rig.openpose.json",
];

fn build_helper_metadata(
    pack: &AssetPack,
) -> (
    Vec<HelperJointMetadata>,
    HelperJointMetadataSummary,
    Vec<String>,
) {
    let mut warnings = Vec::new();
    let vertex_groups_path = pack.root.join("mesh_metadata/basemesh_vertex_groups.json");
    let vertex_groups: Value = std::fs::read_to_string(&vertex_groups_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let joint_cubes_ranges = parse_ranges(vertex_groups.get("JointCubes"));
    if joint_cubes_ranges.is_empty() {
        warnings.push(format!(
            "mesh_metadata/basemesh_vertex_groups.json missing or has no JointCubes ranges at {}",
            vertex_groups_path.display()
        ));
    }

    let mut cube_refs = BTreeMap::<String, Vec<RigCubeReference>>::new();
    let mut upstream_rig_files = Vec::new();
    let mut upstream_rig_reference_count = 0usize;
    for file in STANDARD_RIG_FILES {
        let path = pack.root.join("rigs/standard").join(file);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            warnings.push(format!(
                "upstream rig metadata {} is not valid JSON; skipped",
                path.display()
            ));
            continue;
        };
        let before: usize = cube_refs.values().map(Vec::len).sum();
        walk_rig_metadata(&value, None, file, &mut cube_refs);
        let after: usize = cube_refs.values().map(Vec::len).sum();
        upstream_rig_reference_count += after - before;
        upstream_rig_files.push(format!("rigs/standard/{file}"));
    }
    for refs in cube_refs.values_mut() {
        refs.sort_by(|a, b| (&a.rig_file, &a.bone, a.end).cmp(&(&b.rig_file, &b.bone, b.end)));
    }

    let mut helper_joint_metadata = Vec::new();
    for group in &pack.groups {
        if !group.starts_with("joint-") {
            continue;
        }
        let Some(gid) = pack.groups.iter().position(|g| g == group) else {
            continue;
        };
        let vertices = &pack.group_vertices[gid];
        let ranges = parse_ranges(vertex_groups.get(group));
        let metadata_set: std::collections::BTreeSet<u32> =
            ranges.iter().flat_map(|[a, b]| *a..=*b).collect();
        let actual_set: std::collections::BTreeSet<u32> = vertices.iter().copied().collect();
        let ranges_match = !ranges.is_empty() && metadata_set == actual_set;
        if !ranges_match {
            warnings.push(format!(
                "helper metadata ranges for '{group}' do not match canonical group vertices"
            ));
        }
        helper_joint_metadata.push(HelperJointMetadata {
            source_group: group.clone(),
            metadata_vertex_ranges: ranges,
            canonical_vertex_count: vertices.len(),
            vertex_ranges_match_metadata: ranges_match,
            upstream_cube_references: cube_refs.get(group).cloned().unwrap_or_default(),
        });
    }
    helper_joint_metadata.sort_by(|a, b| a.source_group.cmp(&b.source_group));

    let summary = HelperJointMetadataSummary {
        vertex_groups_file: "mesh_metadata/basemesh_vertex_groups.json",
        joint_cubes_ranges,
        upstream_rig_files,
        upstream_rig_reference_count,
        note: "Upstream MPFB standard rig files are inspected only to map cube_name head/tail references; all inspected references use strategy=CUBE (cube centroid). These are informational metadata and are NOT adopted as the Phase D skeleton, which will be fitted from the owner's actual Mixamo-rigged MPFB2 female FBX.",
    };
    (helper_joint_metadata, summary, warnings)
}
