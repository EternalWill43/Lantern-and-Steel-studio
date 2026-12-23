//! Bounded experiment: import one unrigged static binary-FBX mesh and auto-fit
//! it to the same 66-joint LAS Humanoid v1 hierarchy used by Character Studio.
//! Source FBX bytes are never written; only derived render data, embedded
//! textures and fitted weights persist in the local custom-model store.

use crate::fbx::{FbxNode, FbxProp, parse_binary_fbx};
use crate::rig::RigSpec;
use anyhow::{Context, Result, anyhow, bail, ensure};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const CUSTOM_MODEL_SCHEMA_VERSION: u32 = 1;
const MAX_SOURCE_VERTICES: usize = 500_000;
const MAX_TRIANGLES: usize = 1_000_000;
const MAX_TEXTURE_BYTES: usize = 32 * 1024 * 1024;
const REFERENCE_TOP_Z: f64 = 1.796_816_83;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomJoint {
    pub index: usize,
    pub name: String,
    pub parent_index: Option<usize>,
    pub role: String,
    pub semantic_alias: String,
    pub weighted: bool,
    pub deform: bool,
    pub leaf_marker: bool,
    pub bind_head: [f32; 3],
    pub bind_tail: [f32; 3],
    /// Column-major bind-local and inverse bind-world matrices.
    pub bind_local: Vec<f32>,
    pub bind_world_inv: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomModel {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub source_filename: String,
    pub source_sha256: String,
    pub source_bytes: usize,
    pub source_vertex_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub height_m: f32,
    pub coordinate_conversion: String,
    pub autorig: Value,
    pub joints: Vec<CustomJoint>,
    /// Four strongest joint indices and weights per render vertex.
    pub weight_joints: Vec<u16>,
    pub weight_values: Vec<f32>,
    pub texture_files: BTreeMap<String, String>,
    pub texture_sha256: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    #[serde(skip)]
    pub textures: BTreeMap<String, Vec<u8>>,
}

impl CustomModel {
    pub fn summary(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "id": self.id,
            "name": self.name,
            "source_filename": self.source_filename,
            "source_sha256": self.source_sha256,
            "source_bytes": self.source_bytes,
            "source_vertex_count": self.source_vertex_count,
            "vertex_count": self.vertex_count,
            "triangle_count": self.triangle_count,
            "height_m": self.height_m,
            "bounds_min": self.bounds_min,
            "bounds_max": self.bounds_max,
            "texture_maps": self.texture_files.keys().collect::<Vec<_>>(),
            "texture_urls": self.texture_files.keys().map(|k| (k.clone(), format!("/api/custom-models/{}/texture/{k}", self.id))).collect::<BTreeMap<_,_>>(),
            "joint_count": self.joints.len(),
            "weighted_joint_count": self.joints.iter().filter(|j| j.weighted).count(),
            "autorig": self.autorig,
            "warnings": self.warnings,
        })
    }

    pub fn detail(&self) -> Value {
        let mut value = json!({
            "schema_version": self.schema_version,
            "id": self.id,
            "name": self.name,
            "source_filename": self.source_filename,
            "source_sha256": self.source_sha256,
            "source_bytes": self.source_bytes,
            "source_vertex_count": self.source_vertex_count,
            "vertex_count": self.vertex_count,
            "triangle_count": self.triangle_count,
            "positions": self.positions,
            "normals": self.normals,
            "uvs": self.uvs,
            "indices": self.indices,
            "bounds_min": self.bounds_min,
            "bounds_max": self.bounds_max,
            "height_m": self.height_m,
            "coordinate_conversion": self.coordinate_conversion,
            "autorig": self.autorig,
            "joints": self.joints,
            "weight_joints": self.weight_joints,
            "weight_values": self.weight_values,
            "texture_files": self.texture_files,
            "texture_sha256": self.texture_sha256,
            "texture_urls": self.texture_files.keys().map(|k| (k.clone(), format!("/api/custom-models/{}/texture/{k}", self.id))).collect::<BTreeMap<_,_>>(),
            "warnings": self.warnings,
        });
        if let Some(obj) = value.as_object_mut() {
            obj.insert("api_version".into(), json!(crate::preset::API_VERSION));
        }
        value
    }
}

struct RawGeometry {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    uvs: Vec<[f64; 2]>,
    norm_indices: Vec<usize>,
    uv_indices: Vec<usize>,
    has_corner_normals: bool,
    has_corner_uvs: bool,
    corners: Vec<u32>,
    triangles: Vec<[usize; 3]>,
}

fn array_f64(node: &FbxNode, key: &str) -> Result<Vec<f64>> {
    let child = node
        .child(key)
        .ok_or_else(|| anyhow!("FBX node '{}' missing '{key}'", node.name))?;
    let v = child
        .props
        .first()
        .and_then(|p| p.as_f64_values())
        .ok_or_else(|| anyhow!("FBX '{}' '{key}' is not a float array", node.name))?;
    ensure!(
        v.iter().all(|x| x.is_finite()),
        "FBX '{key}' contains non-finite values"
    );
    Ok(v)
}

fn array_i32(node: &FbxNode, key: &str) -> Result<Vec<i32>> {
    let child = node
        .child(key)
        .ok_or_else(|| anyhow!("FBX node '{}' missing '{key}'", node.name))?;
    match child.props.first() {
        Some(FbxProp::I32Array(v)) => Ok(v.clone()),
        _ => bail!("FBX '{}' '{key}' is not an int array", node.name),
    }
}

fn raw_string(node: &FbxNode, key: &str) -> String {
    node.child(key)
        .and_then(|c| c.props.first())
        .and_then(FbxProp::as_str)
        .unwrap_or("")
        .to_string()
}

fn parse_geometry(node: &FbxNode) -> Result<RawGeometry> {
    let vertices = array_f64(node, "Vertices")?;
    ensure!(
        vertices.len() % 3 == 0,
        "FBX Vertices length is not divisible by 3"
    );
    let count = vertices.len() / 3;
    ensure!(
        count > 0 && count <= MAX_SOURCE_VERTICES,
        "FBX source vertex count {count} is outside 1..={MAX_SOURCE_VERTICES}"
    );
    let positions: Vec<[f64; 3]> = vertices
        .chunks_exact(3)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let polygon = array_i32(node, "PolygonVertexIndex")?;
    let mut corners = Vec::<u32>::new();
    let mut triangles = Vec::<[usize; 3]>::new();
    let mut face = Vec::<usize>::new();
    for &raw in &polygon {
        let last = raw < 0;
        let idx = if last { -raw - 1 } else { raw } as usize;
        ensure!(
            idx < count,
            "FBX PolygonVertexIndex {idx} out of range for {count} vertices"
        );
        let corner = corners.len();
        corners.push(idx as u32);
        face.push(corner);
        if last {
            ensure!(face.len() >= 3, "FBX polygon has fewer than three corners");
            for t in 2..face.len() {
                triangles.push([face[0], face[t - 1], face[t]]);
                ensure!(
                    triangles.len() <= MAX_TRIANGLES,
                    "FBX triangle count exceeds {MAX_TRIANGLES}"
                );
            }
            face.clear();
        }
    }
    ensure!(triangles.len() >= 4, "FBX mesh has too few triangles");
    let mut normals = Vec::<[f64; 3]>::new();
    let mut norm_indices = Vec::<usize>::new();
    let mut has_corner_normals = false;
    if let Some(layer) = node.child("LayerElementNormal") {
        let mapping = raw_string(layer, "MappingInformationType");
        let reference = raw_string(layer, "ReferenceInformationType");
        if mapping == "ByPolygonVertex" && (reference == "IndexToDirect" || reference == "Direct") {
            let vals = array_f64(layer, "Normals")?;
            if vals.len() % 3 == 0 && !vals.is_empty() {
                normals = vals
                    .chunks_exact(3)
                    .map(|n| {
                        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                        if len > 1e-12 {
                            [n[0] / len, n[1] / len, n[2] / len]
                        } else {
                            [0.0, 0.0, 1.0]
                        }
                    })
                    .collect();
                norm_indices = if reference == "IndexToDirect" {
                    array_i32(layer, "NormalsIndex")?
                        .into_iter()
                        .map(|v| v.max(0) as usize)
                        .collect()
                } else {
                    (0..corners.len()).collect()
                };
                has_corner_normals = norm_indices.len() == corners.len()
                    && norm_indices.iter().all(|&i| i < normals.len());
            }
        }
    }
    if !has_corner_normals {
        normals.clear();
        norm_indices.clear();
    }
    let mut uvs = Vec::<[f64; 2]>::new();
    let mut uv_indices = Vec::<usize>::new();
    let mut has_corner_uvs = false;
    if let Some(layer) = node.child("LayerElementUV") {
        let mapping = raw_string(layer, "MappingInformationType");
        let reference = raw_string(layer, "ReferenceInformationType");
        if mapping == "ByPolygonVertex" && (reference == "IndexToDirect" || reference == "Direct") {
            let vals = array_f64(layer, "UV")?;
            if vals.len() % 2 == 0 && !vals.is_empty() {
                uvs = vals.chunks_exact(2).map(|uv| [uv[0], uv[1]]).collect();
                uv_indices = if reference == "IndexToDirect" {
                    array_i32(layer, "UVIndex")?
                        .into_iter()
                        .map(|v| v.max(0) as usize)
                        .collect()
                } else {
                    (0..corners.len()).collect()
                };
                has_corner_uvs =
                    uv_indices.len() == corners.len() && uv_indices.iter().all(|&i| i < uvs.len());
            }
        }
    }
    if !has_corner_uvs {
        uvs.clear();
        uv_indices.clear();
    }
    Ok(RawGeometry {
        positions,
        normals,
        uvs,
        norm_indices,
        uv_indices,
        has_corner_normals,
        has_corner_uvs,
        corners,
        triangles,
    })
}

fn texture_extension(bytes: &[u8], filename: &str) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8])
        || filename.to_ascii_lowercase().ends_with(".jpg")
        || filename.to_ascii_lowercase().ends_with(".jpeg")
    {
        "jpg"
    } else {
        "png"
    }
}

pub fn model_id_from_filename(filename: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom_model");
    let mut id = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.ends_with('_') {
            id.push('_');
        }
    }
    let id = id.trim_matches('_').to_string();
    let id = if id.is_empty() {
        "custom_model".to_string()
    } else {
        id
    };
    id.chars().take(72).collect()
}

fn matrix_rows_to_dmat3(m: &[[f64; 4]; 4]) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(m[0][0], m[1][0], m[2][0]),
        DVec3::new(m[0][1], m[1][1], m[2][1]),
        DVec3::new(m[0][2], m[1][2], m[2][2]),
    )
}

fn align_dir(from: DVec3, to: DVec3) -> DQuat {
    let a = from.normalize_or_zero();
    let b = to.normalize_or_zero();
    if a.length_squared() < 0.5 || b.length_squared() < 0.5 {
        return DQuat::IDENTITY;
    }
    if a.dot(b) < -0.999_999 {
        let axis = if a.x.abs() < 0.8 {
            a.cross(DVec3::X)
        } else {
            a.cross(DVec3::Y)
        };
        DQuat::from_axis_angle(axis.normalize_or_zero(), std::f64::consts::PI)
    } else {
        DQuat::from_rotation_arc(a, b)
    }
}

fn is_arm_or_finger(name: &str) -> bool {
    let short = name.trim_start_matches("mixamorig:");
    ["Left", "Right"].iter().any(|side| {
        short.starts_with(&format!("{side}Shoulder"))
            || short.starts_with(&format!("{side}Arm"))
            || short.starts_with(&format!("{side}ForeArm"))
            || short.starts_with(&format!("{side}Hand"))
    })
}

/// Fit the canonical LAS Humanoid v1 hierarchy to an upright T-pose static
/// mesh. Torso, head and legs follow reference proportions scaled to imported
/// height; arm and hand joints fit the wider T-pose silhouette in the mesh.
/// This is a geometric experiment, not anatomical validation.
pub struct CustomRigFit {
    pub joints: Vec<CustomJoint>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub info: Value,
}

pub fn fit_custom_rig(spec: &RigSpec, positions: &[[f32; 3]]) -> Result<CustomRigFit> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for p in positions {
        let v = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    ensure!(
        lo.is_finite() && hi.is_finite(),
        "custom mesh has no finite bounds"
    );
    let height = hi.z - lo.z;
    ensure!(
        height > 0.2 && height < 5.0,
        "custom mesh height {height:.3} m outside experiment bounds"
    );
    let t = height / REFERENCE_TOP_Z;
    let half_width = (hi.x - lo.x).abs() * 0.5;
    let arm_x = (half_width * 0.22).clamp(0.145, 0.28);
    let wrist_x = (half_width - 0.145).max(arm_x + 0.28);
    let name_to_idx: HashMap<&str, usize> = spec
        .joints
        .iter()
        .map(|j| (j.name.as_str(), j.index))
        .collect();
    let joint = |needle: &str| -> Result<&crate::rig::RigJoint> {
        let full = format!("mixamorig:{needle}");
        let idx = name_to_idx
            .get(full.as_str())
            .copied()
            .ok_or_else(|| anyhow!("canonical rig missing {full}"))?;
        Ok(&spec.joints[idx])
    };
    let arm_z = joint("LeftArm")?.rest_head[2] * t;
    let arm_y = joint("LeftArm")?.rest_head[1] * t;
    let mut heads = vec![DVec3::ZERO; spec.joints.len()];
    let mut tails = vec![DVec3::ZERO; spec.joints.len()];
    let mut head_set = vec![false; spec.joints.len()];
    for j in &spec.joints {
        if j.name == "las_motion_root" {
            heads[j.index] = DVec3::from_array(j.rest_head);
            tails[j.index] = DVec3::from_array(j.rest_tail);
            head_set[j.index] = true;
        }
    }
    for (sign, label) in [(-1.0_f64, "Left"), (1.0_f64, "Right")] {
        let arm_head = DVec3::new(sign * arm_x, arm_y, arm_z);
        let elbow = DVec3::new(sign * (arm_x + (wrist_x - arm_x) * 0.53), arm_y, arm_z);
        let wrist = DVec3::new(sign * wrist_x, arm_y, arm_z);
        let shoulder = joint(&format!("{label}Shoulder"))?;
        let shoulder_head = DVec3::new(
            shoulder.rest_head[0] * t,
            shoulder.rest_head[1] * t,
            shoulder.rest_head[2] * t,
        );
        let hand_joint = joint(&format!("{label}Hand"))?;
        let ref_hand_h = DVec3::from_array(hand_joint.rest_head);
        let ref_hand_t = DVec3::from_array(hand_joint.rest_tail);
        let ref_hand_dir = (ref_hand_t - ref_hand_h).normalize_or_zero();
        let ref_hand_len = (ref_hand_t - ref_hand_h).length();
        let ref_extent = spec
            .joints
            .iter()
            .filter(|j| {
                let short = j.name.trim_start_matches("mixamorig:");
                short.starts_with(&format!("{label}Hand")) && short != format!("{label}Hand")
            })
            .map(|j| (DVec3::from_array(j.rest_head) - ref_hand_h).length())
            .fold(ref_hand_len, f64::max);
        let scale = ((half_width - wrist_x).max(0.055)) / ref_extent.max(1e-6);
        let hand_tip = wrist + DVec3::new(sign, 0.0, 0.0) * (ref_hand_len * scale);
        for (idx, h, tl) in [
            (shoulder.index, shoulder_head, arm_head),
            (joint(&format!("{label}Arm"))?.index, arm_head, elbow),
            (joint(&format!("{label}ForeArm"))?.index, elbow, wrist),
            (hand_joint.index, wrist, hand_tip),
        ] {
            heads[idx] = h;
            tails[idx] = tl;
            head_set[idx] = true;
        }
        let q = align_dir(ref_hand_dir, DVec3::new(sign, 0.0, 0.0));
        for j in &spec.joints {
            let short = j.name.trim_start_matches("mixamorig:");
            if short.starts_with(&format!("{label}Hand")) && short != format!("{label}Hand") {
                let rh = DVec3::from_array(j.rest_head);
                let rt = DVec3::from_array(j.rest_tail);
                heads[j.index] = wrist + q * ((rh - ref_hand_h) * scale);
                tails[j.index] = wrist + q * ((rt - ref_hand_h) * scale);
                head_set[j.index] = true;
            }
        }
    }
    for j in &spec.joints {
        if head_set[j.index] || is_arm_or_finger(&j.name) {
            continue;
        }
        if matches!(j.fit, crate::rig::JointFit::LeafFromParentSegment { .. }) {
            continue;
        }
        heads[j.index] = DVec3::new(j.rest_head[0] * t, j.rest_head[1] * t, j.rest_head[2] * t);
        tails[j.index] = DVec3::new(j.rest_tail[0] * t, j.rest_tail[1] * t, j.rest_tail[2] * t);
        head_set[j.index] = true;
    }
    for j in &spec.joints {
        if head_set[j.index] {
            continue;
        }
        let parent_name = j
            .parent
            .as_deref()
            .ok_or_else(|| anyhow!("leaf marker {} has no parent", j.name))?;
        let pj = &spec.joints[*name_to_idx
            .get(parent_name)
            .ok_or_else(|| anyhow!("parent {parent_name} missing"))?];
        let ref_ph = DVec3::from_array(pj.rest_head);
        let ref_pt = DVec3::from_array(pj.rest_tail);
        let fit_ph = heads[pj.index];
        let fit_pt = tails[pj.index];
        let q = align_dir(
            (ref_pt - ref_ph).normalize_or_zero(),
            (fit_pt - fit_ph).normalize_or_zero(),
        );
        let scale = (fit_pt - fit_ph).length() / (ref_pt - ref_ph).length().max(1e-6);
        heads[j.index] = fit_ph + q * ((DVec3::from_array(j.rest_head) - ref_ph) * scale);
        tails[j.index] = fit_ph + q * ((DVec3::from_array(j.rest_tail) - ref_ph) * scale);
        head_set[j.index] = true;
    }
    let mut joint_out = Vec::with_capacity(spec.joints.len());
    let mut worlds = vec![DMat4::IDENTITY; spec.joints.len()];
    for j in &spec.joints {
        let idx = j.index;
        let world = if j.name == "las_motion_root" {
            let m = j.rest_world;
            DMat4::from_cols_array(&[
                m[0][0], m[1][0], m[2][0], 0.0, m[0][1], m[1][1], m[2][1], 0.0, m[0][2], m[1][2],
                m[2][2], 0.0, m[0][3], m[1][3], m[2][3], 1.0,
            ])
        } else {
            let ref_h = DVec3::from_array(j.rest_head);
            let ref_t = DVec3::from_array(j.rest_tail);
            let align = align_dir(
                (ref_t - ref_h).normalize_or_zero(),
                (tails[idx] - heads[idx]).normalize_or_zero(),
            );
            let rot = align * DQuat::from_mat3(&matrix_rows_to_dmat3(&j.rest_world));
            DMat4::from_rotation_translation(rot, heads[idx])
        };
        worlds[idx] = world;
        let parent_index = j
            .parent
            .as_ref()
            .and_then(|p| name_to_idx.get(p.as_str()).copied());
        let bind_local = if let Some(pi) = parent_index {
            worlds[pi].inverse() * world
        } else {
            world
        };
        let p = |v: DVec3| v.as_vec3().to_array();
        joint_out.push(CustomJoint {
            index: idx,
            name: j.name.clone(),
            parent_index,
            role: j.role.clone(),
            semantic_alias: j.semantic_alias.clone(),
            weighted: j.weighted,
            deform: j.deform,
            leaf_marker: j.leaf_marker,
            bind_head: p(heads[idx]),
            bind_tail: p(tails[idx]),
            bind_local: bind_local
                .to_cols_array()
                .iter()
                .map(|v| *v as f32)
                .collect(),
            bind_world_inv: world
                .inverse()
                .to_cols_array()
                .iter()
                .map(|v| *v as f32)
                .collect(),
        });
    }
    let info = json!({
        "method": "geometric_nearest_bone_segment_v1",
        "height_scale": t,
        "arm_span_m": half_width * 2.0,
        "shoulder_x_m": arm_x,
        "wrist_x_m": wrist_x,
        "pose_assumption": "upright T-pose, +Z up after normalization",
        "notes": "Same 66-joint LAS Humanoid v1 hierarchy/names; T-pose arm/joint positions are fitted to imported extents. No anatomical landmarks or artist weight painting. Rigid armor may separate or collapse at joints.",
    });
    Ok(CustomRigFit {
        joints: joint_out,
        bounds_min: lo.as_vec3().to_array(),
        bounds_max: hi.as_vec3().to_array(),
        info,
    })
}

fn assign_weights(positions: &[[f32; 3]], joints: &[CustomJoint]) -> (Vec<u16>, Vec<f32>, Value) {
    let candidates: Vec<&CustomJoint> = joints
        .iter()
        .filter(|j| j.weighted && j.role != "root")
        .collect();
    assert!(
        !candidates.is_empty(),
        "canonical rig has no weighted joints"
    );
    let mut weight_joints = vec![0u16; positions.len() * 4];
    let mut weight_values = vec![0.0f32; positions.len() * 4];
    let mut used = vec![0usize; joints.len()];
    let mut min_sum = f64::INFINITY;
    let mut max_sum = 0.0f64;
    let mut max_influences = 0usize;
    let mut hist = BTreeMap::<String, usize>::new();
    for (vi, p) in positions.iter().enumerate() {
        let p = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let mut scored = Vec::<(f64, usize)>::new();
        for j in &candidates {
            let a = DVec3::from_array(j.bind_head.map(|v| v as f64));
            let b = DVec3::from_array(j.bind_tail.map(|v| v as f64));
            let ab = b - a;
            let len2 = ab.length_squared();
            let t = if len2 > 1e-12 {
                ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (p - (a + ab * t)).length();
            scored.push((1.0 / (d + 0.018).powi(4), j.index));
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.truncate(4);
        let sum: f64 = scored.iter().map(|(w, _)| *w).sum();
        max_influences = max_influences.max(scored.len());
        *hist.entry(scored.len().to_string()).or_default() += 1;
        let mut psum = 0.0f64;
        for (k, (w, j)) in scored.iter().enumerate() {
            let nw = (w / sum) as f32;
            weight_joints[vi * 4 + k] = *j as u16;
            weight_values[vi * 4 + k] = nw;
            psum += nw as f64;
            if nw > 1e-6 {
                used[*j] += 1;
            }
        }
        min_sum = min_sum.min(psum);
        max_sum = max_sum.max(psum);
    }
    let weighted_joints = used.iter().filter(|n| **n > 0).count();
    let info = json!({
        "vertices": positions.len(),
        "unweighted": 0,
        "weighted_joints": weighted_joints,
        "max_influences": max_influences,
        "influence_histogram": hist,
        "weight_sum_min": min_sum,
        "weight_sum_max": max_sum,
        "per_joint_vertices": joints.iter().filter(|j| used[j.index] > 0)
            .map(|j| (j.name.clone(), used[j.index])).collect::<BTreeMap<_,_>>(),
    });
    (weight_joints, weight_values, info)
}

/// Parse one static binary-FBX mesh, normalize it to LAS metres/+Z up, fit the
/// canonical rig hierarchy and compute geometric weights.
pub fn import_custom_fbx(rig: &RigSpec, bytes: &[u8], filename: &str) -> Result<CustomModel> {
    ensure!(!bytes.is_empty(), "FBX upload is empty");
    let top = parse_binary_fbx(bytes)?;
    let objects = top
        .iter()
        .find(|n| n.name == "Objects")
        .ok_or_else(|| anyhow!("FBX has no Objects node"))?;
    let connections = top.iter().find(|n| n.name == "Connections");
    let geometries: Vec<&FbxNode> = objects.children_named("Geometry").collect();
    ensure!(!geometries.is_empty(), "FBX has no Geometry nodes");
    if geometries.len() > 1 {
        bail!(
            "FBX has {} geometries; custom-model autorig experiment expects one static mesh",
            geometries.len()
        );
    }
    let raw = parse_geometry(geometries[0])?;
    let mut warnings = Vec::new();
    let mut rlo = [f64::INFINITY; 3];
    let mut rhi = [f64::NEG_INFINITY; 3];
    for p in &raw.positions {
        for k in 0..3 {
            rlo[k] = rlo[k].min(p[k]);
            rhi[k] = rhi[k].max(p[k]);
        }
    }
    let ext = [rhi[0] - rlo[0], rhi[1] - rlo[1], rhi[2] - rlo[2]];
    let height_axis = if ext[2] >= ext[1] && ext[2] >= ext[0] {
        2
    } else if ext[1] >= ext[0] {
        1
    } else {
        0
    };
    let width_axis = if height_axis == 0 { 1 } else { 0 };
    let depth_axis = 3 - height_axis - width_axis;
    let centers = [
        (rlo[0] + rhi[0]) * 0.5,
        (rlo[1] + rhi[1]) * 0.5,
        (rlo[2] + rhi[2]) * 0.5,
    ];
    let convert = |p: [f64; 3]| -> DVec3 {
        DVec3::new(
            -(p[width_axis] - centers[width_axis]),
            -(p[depth_axis] - centers[depth_axis]),
            p[height_axis] - rlo[height_axis],
        )
    };
    let source_canonical: Vec<DVec3> = raw.positions.iter().map(|&p| convert(p)).collect();
    let convert_normal = |n: [f64; 3]| -> DVec3 {
        DVec3::new(-n[width_axis], -n[depth_axis], n[height_axis]).normalize_or_zero()
    };
    let mut smooth_normals = vec![DVec3::ZERO; source_canonical.len()];
    for &tri in &raw.triangles {
        let (ia, ib, ic) = (
            raw.corners[tri[0]] as usize,
            raw.corners[tri[1]] as usize,
            raw.corners[tri[2]] as usize,
        );
        let n = (source_canonical[ib] - source_canonical[ia])
            .cross(source_canonical[ic] - source_canonical[ia]);
        smooth_normals[ia] += n;
        smooth_normals[ib] += n;
        smooth_normals[ic] += n;
    }
    for n in &mut smooth_normals {
        *n = if n.length_squared() > 1e-20 {
            n.normalize()
        } else {
            DVec3::Z
        };
    }
    let mut key_to_render = HashMap::<(u32, u32, u32), u32>::new();
    let mut render_positions = Vec::<[f32; 3]>::new();
    let mut render_normals = Vec::<[f32; 3]>::new();
    let mut render_uvs = Vec::<[f32; 2]>::new();
    let mut indices = Vec::<u32>::new();
    for &tri in &raw.triangles {
        for &corner in &tri {
            let src = raw.corners[corner];
            let ni = if raw.has_corner_normals {
                raw.norm_indices[corner] as u32
            } else {
                src
            };
            let ui = if raw.has_corner_uvs {
                raw.uv_indices[corner] as u32
            } else {
                0
            };
            let render_idx = *key_to_render.entry((src, ni, ui)).or_insert_with(|| {
                let idx = render_positions.len() as u32;
                render_positions.push(source_canonical[src as usize].as_vec3().to_array());
                let n = if raw.has_corner_normals {
                    convert_normal(raw.normals[ni as usize])
                        .normalize_or(smooth_normals[src as usize])
                } else {
                    smooth_normals[src as usize]
                };
                render_normals.push(n.as_vec3().to_array());
                let uv = if raw.has_corner_uvs {
                    raw.uvs[ui as usize]
                } else {
                    [0.0, 0.0]
                };
                render_uvs.push([uv[0] as f32, uv[1] as f32]);
                idx
            });
            indices.push(render_idx);
        }
    }
    ensure!(
        render_positions.len() <= MAX_SOURCE_VERTICES * 8,
        "FBX expanded render vertex count is too large"
    );

    let mut videos = HashMap::<i64, (String, Vec<u8>)>::new();
    for v in objects.children_named("Video") {
        let Some(uid) = v.props.first().and_then(FbxProp::as_i64) else {
            continue;
        };
        let a = raw_string(v, "RelativeFilename");
        let fname = if a.is_empty() {
            raw_string(v, "Filename")
        } else {
            a
        };
        let content = v
            .child("Content")
            .and_then(|c| c.props.first())
            .and_then(|p| match p {
                FbxProp::Raw(b) => Some(b.clone()),
                _ => None,
            })
            .unwrap_or_default();
        if content.len() > MAX_TEXTURE_BYTES {
            warnings.push(format!("embedded texture {fname} exceeds 32 MiB; skipped"));
            continue;
        }
        videos.insert(uid, (fname, content));
    }
    let mut textures = BTreeMap::<String, Vec<u8>>::new();
    let mut texture_sources = BTreeMap::<String, String>::new();
    if let Some(conns) = connections {
        let texture_uids: Vec<i64> = objects
            .children_named("Texture")
            .filter_map(|n| n.props.first().and_then(FbxProp::as_i64))
            .collect();
        let mut tex_to_video = HashMap::<i64, i64>::new();
        let mut tex_props = Vec::<(i64, String)>::new();
        for c in &conns.children {
            let kind = c.props.first().and_then(FbxProp::as_str).unwrap_or("");
            let (Some(src), Some(dst)) = (
                c.props.get(1).and_then(FbxProp::as_i64),
                c.props.get(2).and_then(FbxProp::as_i64),
            ) else {
                continue;
            };
            if kind == "OO" && texture_uids.contains(&dst) {
                tex_to_video.insert(dst, src);
            } else if kind == "OP" {
                if let Some(prop) = c.props.get(3).and_then(FbxProp::as_str) {
                    tex_props.push((src, prop.to_string()));
                }
            }
        }
        for (tex_uid, prop) in tex_props {
            let map = match prop.as_str() {
                "DiffuseColor" | "BaseColor" | "Diffuse" => "base",
                "NormalMap" | "Normal" => "normal",
                "ShininessExponent" | "Roughness" => "roughness",
                "ReflectionFactor" | "Metalness" | "Metallic" => "metallic",
                _ => continue,
            };
            let Some(video_uid) = tex_to_video.get(&tex_uid) else {
                continue;
            };
            let Some((fname, content)) = videos.get(video_uid) else {
                continue;
            };
            if content.is_empty() {
                warnings.push(format!(
                    "texture slot {map} ({fname}) has no embedded content"
                ));
                continue;
            }
            if textures.insert(map.to_string(), content.clone()).is_none() {
                texture_sources.insert(map.to_string(), fname.clone());
            }
        }
    } else {
        warnings.push("FBX has no Connections node; embedded textures were not mapped".to_string());
    }
    ensure!(
        !textures.is_empty(),
        "FBX has no extractable embedded textures (use a self-contained FBX)"
    );

    let CustomRigFit {
        joints,
        bounds_min,
        bounds_max,
        info: autorig,
    } = fit_custom_rig(rig, &render_positions)?;
    let (weight_joints, weight_values, weight_info) = assign_weights(&render_positions, &joints);
    let mut autorig = autorig;
    if let Some(obj) = autorig.as_object_mut() {
        obj.insert("weights".into(), weight_info);
        obj.insert(
            "texture_sources".into(),
            serde_json::to_value(&texture_sources).unwrap_or(Value::Null),
        );
    }
    let mut h = Sha256::new();
    h.update(bytes);
    let source_sha256 = hex::encode(h.finalize());
    let id = model_id_from_filename(filename);
    let name = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&id)
        .replace('_', " ");
    let conversion = format!(
        "extent-selected source axes width={width_axis}, depth={depth_axis}, height={height_axis}; canonical x=-(width-center), y=-(depth-center), z=height-min; re-centered to ground"
    );
    let mut texture_files = BTreeMap::new();
    let mut texture_sha256 = BTreeMap::new();
    for (map, data) in &textures {
        let fname = texture_sources.get(map).cloned().unwrap_or_default();
        let ext = texture_extension(data, &fname);
        texture_files.insert(map.clone(), format!("{id}__{map}.{ext}"));
        let mut h = Sha256::new();
        h.update(data);
        texture_sha256.insert(map.clone(), hex::encode(h.finalize()));
    }
    warnings.push("Auto-rig experiment: geometric T-pose fitting and nearest-segment weights only. Armor and clothing are not artist-painted; inspect shoulders, skirt, knees and collision artifacts.".to_string());
    Ok(CustomModel {
        schema_version: CUSTOM_MODEL_SCHEMA_VERSION,
        id,
        name,
        source_filename: filename.to_string(),
        source_sha256,
        source_bytes: bytes.len(),
        source_vertex_count: raw.positions.len(),
        vertex_count: render_positions.len(),
        triangle_count: raw.triangles.len(),
        positions: render_positions.iter().flatten().copied().collect(),
        normals: render_normals.iter().flatten().copied().collect(),
        uvs: render_uvs.iter().flatten().copied().collect(),
        indices,
        bounds_min,
        bounds_max,
        height_m: bounds_max[2] - bounds_min[2],
        coordinate_conversion: conversion,
        autorig,
        joints,
        weight_joints,
        weight_values,
        texture_files,
        texture_sha256,
        warnings,
        textures,
    })
}

pub fn default_custom_models_dir(animation_dir: &Path) -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_CUSTOM_MODELS_DIR") {
        return PathBuf::from(dir);
    }
    animation_dir
        .parent()
        .map(|p| p.join("custom_models"))
        .unwrap_or_else(|| animation_dir.join("custom_models"))
}

pub fn save_custom_model(dir: &Path, model: &CustomModel) -> Result<()> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("cannot create custom model store {}", dir.display()))?;
    for (map, data) in &model.textures {
        let Some(fname) = model.texture_files.get(map) else {
            continue;
        };
        let path = dir.join(fname);
        let tmp = dir.join(format!(".{fname}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, data)
            .with_context(|| format!("write custom texture {}", tmp.display()))?;
        std::fs::rename(&tmp, &path)
            .with_context(|| format!("commit custom texture {}", path.display()))?;
    }
    let path = dir.join(format!("{}.json", model.id));
    let tmp = dir.join(format!(".{}.{}.tmp", model.id, std::process::id()));
    let mut clone = model.clone();
    clone.textures.clear();
    let text = serde_json::to_vec(&clone).context("serialize custom model")?;
    std::fs::write(&tmp, &text).with_context(|| format!("write custom model {}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .with_context(|| format!("commit custom model {}", path.display()))?;
    Ok(())
}

pub fn load_custom_models(dir: &Path) -> (BTreeMap<String, CustomModel>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut warnings = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (out, warnings);
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|s| s.to_str()) == Some("json")
                && !p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with('.'))
        })
        .collect();
    files.sort();
    for path in files {
        let Ok(text) = std::fs::read(&path) else {
            warnings.push(format!("custom model store unreadable: {}", path.display()));
            continue;
        };
        let mut model: CustomModel = match serde_json::from_slice(&text) {
            Ok(m) => m,
            Err(e) => {
                warnings.push(format!("invalid custom model {}: {e}", path.display()));
                continue;
            }
        };
        for (map, fname) in &model.texture_files {
            match std::fs::read(dir.join(fname)) {
                Ok(bytes) => {
                    model.textures.insert(map.clone(), bytes);
                }
                Err(e) => warnings.push(format!(
                    "custom model {} missing texture {map} ({fname}): {e}",
                    model.id
                )),
            }
        }
        out.insert(model.id.clone(), model);
    }
    (out, warnings)
}

pub fn serve_texture_bytes<'a>(
    model: &'a CustomModel,
    map: &str,
) -> Option<(&'a [u8], &'static str)> {
    let data = model.textures.get(map)?;
    let mime = match model
        .texture_files
        .get(map)
        .and_then(|f| f.rsplit('.').next())
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        _ => "image/png",
    };
    Some((data.as_slice(), mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_fit_matches_shared_hierarchy_and_weights_normalize() {
        let rig = crate::rig::Rig::load_embedded().unwrap();
        let mesh = vec![
            [-0.94, 0.0, 1.40],
            [-0.2, 0.0, 1.40],
            [0.0, 0.0, 0.0],
            [0.2, 0.0, 0.0],
            [0.0, 0.0, 1.90],
            [0.94, 0.0, 1.40],
        ];
        let fit = fit_custom_rig(&rig.spec, &mesh).unwrap();
        let joints = fit.joints;
        let info = fit.info;
        assert_eq!(joints.len(), 66);
        for (a, b) in joints.iter().zip(&rig.spec.joints) {
            assert_eq!(a.name, b.name);
            assert_eq!(
                a.parent_index.map(|i| rig.spec.joints[i].name.clone()),
                b.parent
            );
            assert_eq!(a.bind_local.len(), 16);
            assert_eq!(a.bind_world_inv.len(), 16);
        }
        let (wi, wv, stats) = assign_weights(&mesh, &joints);
        assert_eq!(wi.len(), mesh.len() * 4);
        for v in wv.chunks_exact(4) {
            let sum: f32 = v.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "sum {sum}");
            assert!(v.iter().all(|x| *x >= 0.0));
        }
        assert_eq!(stats["unweighted"], 0);
        assert!(stats["weighted_joints"].as_u64().unwrap() > 0);
        assert!(info["arm_span_m"].as_f64().unwrap() > 1.8);
    }
}
