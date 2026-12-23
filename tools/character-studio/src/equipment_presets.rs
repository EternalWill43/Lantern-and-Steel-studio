//! Versioned reusable equipment grip/attachment presets (CS-06U).
//!
//! A preset is a shared item-level contract (equipment ID/revision, mode,
//! local item transform, support-anchor offsets, wrist/finger overrides and
//! constraints). Character-specific changes (tint, visibility, later edits)
//! remain in the character recipe and never mutate the stored preset.
use crate::assets::AssetPack;
use crate::attachments::{Adjustment, AttachmentParams};
use crate::equipment::{
    EquipmentPresetRef, GripManualPose, GripMode, GripParameters, contract_hand_name,
    editable_hand_joint_names, is_editable_hand_joint, manual_joint_limit_warning,
};
use crate::parts::PartAsset;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const EQUIPMENT_PRESET_SCHEMA_VERSION: u32 = 1;
pub const EQUIPMENT_PRESET_OFFSET_LIMIT_M: f64 = 0.10;
pub const EQUIPMENT_PRESET_ROTATION_LIMIT_DEG: f64 = 180.0;
pub const EQUIPMENT_PRESET_SUPPORT_OFFSET_LIMIT_M: f64 = 0.20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetItemRef {
    pub equipment_id: String,
    pub revision: u32,
    pub contract_version: u32,
    pub semantic: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetCompatibility {
    pub rig_id: String,
    pub attachment_mode: String,
    pub attachment_types: Vec<String>,
    #[serde(default)]
    pub hand: Option<String>,
    pub hand_compatibility: Vec<String>,
    pub required_joints: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetAttachment {
    pub adjustment: Adjustment,
    #[serde(default)]
    pub attachment_params: AttachmentParams,
    pub grip_parameters: GripParameters,
    pub finger_closure: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetConstraints {
    pub offset_limit_m: f64,
    pub rotation_limit_deg: f64,
    pub support_offset_limit_m: f64,
    pub finger_closure_range: [f64; 2],
    #[serde(default)]
    pub hand: Option<String>,
    pub allowed_joints: Vec<String>,
    pub policy: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPresetGrip {
    pub mode: GripMode,
    #[serde(default)]
    pub manual_pose: GripManualPose,
    pub constraints: EquipmentPresetConstraints,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPreset {
    pub schema_version: u32,
    pub preset_id: String,
    pub preset_revision: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub item: EquipmentPresetItemRef,
    pub compatibility: EquipmentPresetCompatibility,
    pub attachment: EquipmentPresetAttachment,
    pub grip: EquipmentPresetGrip,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct EquipmentPresetPatch {
    pub attachment_mode: String,
    pub adjustment: Adjustment,
    pub attachment_params: AttachmentParams,
    pub grip_parameters: GripParameters,
    pub finger_closure: f32,
    pub grip_mode: GripMode,
    pub grip_manual_pose: GripManualPose,
    pub preset_ref: EquipmentPresetRef,
}

pub fn validate_preset_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 96
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("preset_id must be 1..=96 characters of [A-Za-z0-9_-]".into());
    }
    Ok(())
}

pub fn validate_equipment_preset(pack: &AssetPack, preset: &EquipmentPreset) -> Result<(), String> {
    if preset.schema_version != EQUIPMENT_PRESET_SCHEMA_VERSION {
        return Err(format!(
            "unsupported equipment preset schema_version {} (expected {EQUIPMENT_PRESET_SCHEMA_VERSION})",
            preset.schema_version
        ));
    }
    validate_preset_id(&preset.preset_id)?;
    if preset.preset_revision == 0 {
        return Err("preset_revision must be >= 1".into());
    }
    if preset.name.trim().is_empty() || preset.name.len() > 120 {
        return Err("preset name must be 1..=120 characters".into());
    }
    if preset.description.len() > 600 || preset.source.len() > 120 {
        return Err("preset description/source exceeds limits".into());
    }
    let asset = pack.parts.get(&preset.item.equipment_id).ok_or_else(|| {
        format!(
            "incompatible equipment: unknown equipment '{}'",
            preset.item.equipment_id
        )
    })?;
    if asset.revision != preset.item.revision {
        return Err(format!(
            "incompatible equipment revision: preset expects {} v{}, loaded v{}",
            asset.part_id, preset.item.revision, asset.revision
        ));
    }
    let contract = asset
        .attachment
        .as_ref()
        .and_then(|a| a.equipment.as_ref())
        .ok_or_else(|| {
            format!(
                "incompatible equipment: '{}' has no EquipmentContract",
                asset.part_id
            )
        })?;
    if contract.contract_version != preset.item.contract_version {
        return Err(format!(
            "incompatible equipment contract version: preset {} vs loaded {}",
            preset.item.contract_version, contract.contract_version
        ));
    }
    if contract.semantic != preset.item.semantic {
        return Err(format!(
            "incompatible equipment semantic: preset '{}' vs loaded '{}'",
            preset.item.semantic, contract.semantic
        ));
    }
    if preset.compatibility.rig_id != pack.rig.spec.rig_id {
        return Err(format!(
            "incompatible rig '{}' (preset expects '{}')",
            pack.rig.spec.rig_id, preset.compatibility.rig_id
        ));
    }
    if !contract
        .attachment_types
        .iter()
        .any(|m| m == &preset.compatibility.attachment_mode)
    {
        return Err(format!(
            "unsupported attachment_mode '{}' for '{}'",
            preset.compatibility.attachment_mode, asset.part_id
        ));
    }
    let mut compat_types = preset.compatibility.attachment_types.clone();
    compat_types.sort();
    let mut contract_types = contract.attachment_types.clone();
    contract_types.sort();
    if compat_types != contract_types {
        return Err("preset compatibility attachment_types do not match equipment contract".into());
    }
    let mut compat_hands = preset.compatibility.hand_compatibility.clone();
    compat_hands.sort();
    let mut contract_hands = contract.hand_compatibility.clone();
    contract_hands.sort();
    if compat_hands != contract_hands {
        return Err(
            "preset compatibility hand_compatibility does not match equipment contract".into(),
        );
    }
    let contract_hand = contract_hand_name(contract);
    if preset.compatibility.hand != contract_hand {
        return Err(format!(
            "preset hand {:?} does not match contract hand {:?}",
            preset.compatibility.hand, contract_hand
        ));
    }
    if let Some(hand) = &contract_hand {
        if !contract.hand_compatibility.is_empty()
            && !contract.hand_compatibility.iter().any(|h| h == hand)
        {
            return Err(format!(
                "contract finger hand '{hand}' is not listed in hand_compatibility"
            ));
        }
    }
    let rig_joints: BTreeSet<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let mut seen_required = BTreeSet::new();
    for joint in &preset.compatibility.required_joints {
        if !seen_required.insert(joint.clone()) {
            return Err(format!("duplicate required joint '{joint}'"));
        }
        if !rig_joints.contains(joint) {
            return Err(format!(
                "missing joint '{joint}': required_joints references a joint absent from rig '{}'",
                pack.rig.spec.rig_id
            ));
        }
    }
    if let Some(hand) = &contract_hand {
        if !seen_required.contains(hand) {
            return Err(format!(
                "missing joint '{hand}': required_joints must include the contract hand/wrist joint"
            ));
        }
    }
    preset.attachment.adjustment.validate().map_err(|e| {
        format!(
            "preset adjustment outside limits (±{} m, ±{}°, scale 0.75..1.25): {e}",
            EQUIPMENT_PRESET_OFFSET_LIMIT_M, EQUIPMENT_PRESET_ROTATION_LIMIT_DEG
        )
    })?;
    preset
        .attachment
        .attachment_params
        .validate(Some(contract))
        .map_err(|e| format!("preset attachment_params: {e:#}"))?;
    // Per-mode support offsets must stay inside declared compatibility mode set.
    for (mode, offset) in &preset.attachment.attachment_params.mode_offsets {
        if !preset
            .compatibility
            .attachment_types
            .iter()
            .any(|m| m == mode)
        {
            return Err(format!(
                "attachment_params references incompatible mode '{mode}'"
            ));
        }
        if offset
            .offset_m
            .iter()
            .any(|v| v.abs() > EQUIPMENT_PRESET_SUPPORT_OFFSET_LIMIT_M)
        {
            return Err(format!(
                "attachment_params[{mode}] offset exceeds ±{EQUIPMENT_PRESET_SUPPORT_OFFSET_LIMIT_M} m"
            ));
        }
    }
    preset
        .attachment
        .grip_parameters
        .validate()
        .map_err(|e| format!("preset grip_parameters: {e}"))?;
    if !preset.attachment.finger_closure.is_finite()
        || !(0.0..=1.0).contains(&preset.attachment.finger_closure)
    {
        return Err("preset finger_closure must be finite within [0,1]".into());
    }
    let manual = &preset.grip.manual_pose;
    if preset.grip.mode == GripMode::Procedural && !manual.is_empty() {
        return Err("procedural grip preset cannot carry manual joint overrides".into());
    }
    if preset.grip.mode == GripMode::Manual {
        manual
            .validate_contract(contract, Some(&rig_joints))
            .map_err(|e| format!("preset manual_pose: {e}"))?;
    }
    let constraints = &preset.grip.constraints;
    if !constraints.offset_limit_m.is_finite()
        || constraints.offset_limit_m <= 0.0
        || constraints.offset_limit_m > EQUIPMENT_PRESET_OFFSET_LIMIT_M + 1e-12
    {
        return Err(format!(
            "constraints.offset_limit_m must be finite within (0,{EQUIPMENT_PRESET_OFFSET_LIMIT_M}]"
        ));
    }
    if !constraints.rotation_limit_deg.is_finite()
        || constraints.rotation_limit_deg <= 0.0
        || constraints.rotation_limit_deg > EQUIPMENT_PRESET_ROTATION_LIMIT_DEG + 1e-12
    {
        return Err(format!(
            "constraints.rotation_limit_deg must be finite within (0,{EQUIPMENT_PRESET_ROTATION_LIMIT_DEG}]"
        ));
    }
    if !constraints.support_offset_limit_m.is_finite()
        || constraints.support_offset_limit_m <= 0.0
        || constraints.support_offset_limit_m > EQUIPMENT_PRESET_SUPPORT_OFFSET_LIMIT_M + 1e-12
    {
        return Err(format!(
            "constraints.support_offset_limit_m must be finite within (0,{EQUIPMENT_PRESET_SUPPORT_OFFSET_LIMIT_M}]"
        ));
    }
    let [lo, hi] = constraints.finger_closure_range;
    if !lo.is_finite()
        || !hi.is_finite()
        || lo < 0.0
        || hi > 1.0
        || lo > hi
        || !(lo..=hi).contains(&(preset.attachment.finger_closure as f64))
    {
        return Err(
            "constraints.finger_closure_range must contain preset finger_closure within [0,1]"
                .into(),
        );
    }
    if constraints.hand != preset.compatibility.hand {
        return Err("constraints.hand must match compatibility.hand".into());
    }
    let allowed: BTreeSet<String> = constraints.allowed_joints.iter().cloned().collect();
    if allowed.len() != constraints.allowed_joints.len() {
        return Err("constraints.allowed_joints contains duplicates".into());
    }
    if let Some(hand) = &contract_hand {
        let expected_editable: BTreeSet<String> =
            editable_hand_joint_names(hand).into_iter().collect();
        for joint in &constraints.allowed_joints {
            if !is_editable_hand_joint(hand, joint) || !rig_joints.contains(joint) {
                return Err(format!(
                    "constraints.allowed_joints contains unsupported or missing joint '{joint}'"
                ));
            }
        }
        // All applicable articulated joints are listed so presets document the
        // full editable set; hand must be editable.
        if allowed != expected_editable {
            let missing: Vec<String> = expected_editable.difference(&allowed).cloned().collect();
            return Err(format!(
                "constraints.allowed_joints must list the full editable hand set; missing {missing:?}"
            ));
        }
    } else if !allowed.is_empty() {
        return Err("constraints.allowed_joints must be empty without an articulated hand".into());
    }
    for joint in manual.joint_rotations_deg.keys() {
        if !allowed.contains(joint) {
            return Err(format!(
                "manual_pose joint '{joint}' is not listed in constraints.allowed_joints"
            ));
        }
        let deg = manual.joint_rotations_deg[joint];
        if let Some(hand) = &contract_hand {
            if let Some(w) = manual_joint_limit_warning(hand, joint, deg) {
                // Unreachable authored poses are not silently clamped; keep the
                // warning as an explicit validation failure for reusable presets.
                return Err(format!("unsupported pose in preset: {w}"));
            }
        }
    }
    if constraints.policy.trim().is_empty() {
        return Err("constraints.policy must not be empty".into());
    }
    Ok(())
}

pub fn apply_equipment_preset(
    pack: &AssetPack,
    preset: &EquipmentPreset,
    target_equipment_id: &str,
) -> Result<EquipmentPresetPatch, String> {
    validate_equipment_preset(pack, preset)?;
    if preset.item.equipment_id != target_equipment_id {
        return Err(format!(
            "incompatible equipment: preset '{}' is for '{}', not '{}'",
            preset.preset_id, preset.item.equipment_id, target_equipment_id
        ));
    }
    Ok(EquipmentPresetPatch {
        attachment_mode: preset.compatibility.attachment_mode.clone(),
        adjustment: preset.attachment.adjustment,
        attachment_params: preset.attachment.attachment_params.clone(),
        grip_parameters: preset.attachment.grip_parameters.clone(),
        finger_closure: preset.attachment.finger_closure,
        grip_mode: preset.grip.mode,
        grip_manual_pose: preset.grip.manual_pose.clone(),
        preset_ref: EquipmentPresetRef {
            preset_id: preset.preset_id.clone(),
            preset_revision: preset.preset_revision,
        },
    })
}

pub fn apply_patch_to_part_value(
    existing: Option<&Value>,
    asset: &PartAsset,
    patch: &EquipmentPresetPatch,
) -> Result<Value, String> {
    let mut obj = match existing {
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Err(format!("part '{}' state must be an object", asset.part_id)),
        None => {
            let mut m = serde_json::Map::new();
            m.insert("version".into(), serde_json::json!(asset.revision));
            m.insert("visible".into(), serde_json::json!(false));
            m.insert(
                "tint".into(),
                serde_json::json!(asset.material.default_tint.to_uppercase()),
            );
            m
        }
    };
    obj.insert("version".into(), serde_json::json!(asset.revision));
    obj.insert(
        "attachment_mode".into(),
        serde_json::json!(patch.attachment_mode),
    );
    obj.insert(
        "adjustment".into(),
        serde_json::to_value(patch.adjustment).unwrap(),
    );
    obj.insert(
        "attachment_params".into(),
        serde_json::to_value(&patch.attachment_params).unwrap(),
    );
    obj.insert(
        "grip_parameters".into(),
        serde_json::to_value(&patch.grip_parameters).unwrap(),
    );
    obj.insert(
        "finger_closure".into(),
        serde_json::json!(patch.finger_closure),
    );
    obj.insert(
        "grip_mode".into(),
        serde_json::to_value(patch.grip_mode).unwrap(),
    );
    obj.insert(
        "grip_manual_pose".into(),
        serde_json::to_value(&patch.grip_manual_pose).unwrap(),
    );
    obj.insert(
        "preset_ref".into(),
        serde_json::to_value(&patch.preset_ref).unwrap(),
    );
    Ok(Value::Object(obj))
}

pub fn default_presets_dir(store_dir: &Path) -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_EQUIPMENT_PRESETS_DIR") {
        return PathBuf::from(dir);
    }
    store_dir
        .parent()
        .map(|p| p.join("equipment_presets"))
        .unwrap_or_else(|| store_dir.join("equipment_presets"))
}

pub fn load_equipment_presets_from_dir(
    dir: &Path,
    pack: &AssetPack,
) -> (Vec<EquipmentPreset>, Vec<String>) {
    let mut presets = Vec::new();
    let mut warnings = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (presets, warnings);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| format!("read {}: {e}", path.display()))
            .and_then(|text| {
                serde_json::from_str::<EquipmentPreset>(&text)
                    .map_err(|e| format!("parse {}: {e}", path.display()))
            });
        match parsed {
            Ok(preset) => match validate_equipment_preset(pack, &preset) {
                Ok(()) => presets.push(preset),
                Err(e) => warnings.push(format!(
                    "skipped invalid equipment preset {}: {e}",
                    path.display()
                )),
            },
            Err(e) => warnings.push(format!("skipped invalid equipment preset: {e}")),
        }
    }
    presets.sort_by(|a, b| a.preset_id.cmp(&b.preset_id));
    (presets, warnings)
}

pub fn get_equipment_preset_from_dir(
    dir: &Path,
    pack: &AssetPack,
    preset_id: &str,
) -> Result<EquipmentPreset, String> {
    validate_preset_id(preset_id)?;
    let path = dir.join(format!("{preset_id}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("unknown equipment preset '{preset_id}'"))?;
    let preset: EquipmentPreset = serde_json::from_str(&text)
        .map_err(|e| format!("invalid equipment preset '{preset_id}': {e}"))?;
    if preset.preset_id != preset_id {
        return Err(format!(
            "equipment preset id mismatch: file '{preset_id}' contains '{}'",
            preset.preset_id
        ));
    }
    validate_equipment_preset(pack, &preset)?;
    Ok(preset)
}

pub fn save_equipment_preset_to_dir(
    dir: &Path,
    pack: &AssetPack,
    mut preset: EquipmentPreset,
) -> Result<EquipmentPreset, String> {
    validate_equipment_preset(pack, &preset)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create preset dir: {e}"))?;
    let path = dir.join(format!("{}.json", preset.preset_id));
    // Existing same-id presets increment revision instead of silently
    // overwriting history; callers can also submit an explicit revision.
    if let Ok(existing) = get_equipment_preset_from_dir(dir, pack, &preset.preset_id) {
        preset.preset_revision = existing.preset_revision.saturating_add(1);
    } else if preset.preset_revision == 0 {
        preset.preset_revision = 1;
    }
    validate_equipment_preset(pack, &preset)?;
    if preset.source.trim().is_empty() {
        preset.source = "character_studio_ui".into();
    }
    let bytes = serde_json::to_vec_pretty(&preset)
        .map_err(|e| format!("serialize equipment preset: {e}"))?;
    let tmp = dir.join(format!(".{}.json.tmp", preset.preset_id));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("write preset temp: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("commit preset: {e}"))?;
    Ok(preset)
}

pub fn delete_equipment_preset_from_dir(dir: &Path, preset_id: &str) -> Result<bool, String> {
    validate_preset_id(preset_id)?;
    let path = dir.join(format!("{preset_id}.json"));
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("delete equipment preset: {e}")),
    }
}
