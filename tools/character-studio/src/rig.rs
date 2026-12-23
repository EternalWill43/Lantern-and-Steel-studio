//! Data-driven LAS Humanoid v1 rig extracted from the owner's Mixamo-rigged
//! MPFB2 female reference FBX. Fits the preserved reference skeleton to the
//! canonical morphed hm08 mesh via explicit anatomical landmarks and performs
//! Rust-side FK and linear-blend skinning.

use anyhow::{Context, Result, anyhow, bail};
use flate2::read::GzDecoder;
use glam::{DMat3, DMat4, DQuat, DVec3, DVec4};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

pub const RIG_SCHEMA_VERSION: u32 = 1;
pub const RIG_SPEC_JSON: &str = include_str!("../assets/rig/las_mixamo_female_v1.json");
pub const RIG_WEIGHTS_GZ: &[u8] =
    include_bytes!("../assets/rig/las_mixamo_female_v1_weights.json.gz");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RigSpec {
    pub schema_version: u32,
    pub rig_id: String,
    pub name: String,
    pub units: String,
    pub basis: Value,
    pub provenance: Value,
    pub coordinate_conversion: Value,
    pub joints: Vec<RigJoint>,
    pub semantic_aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub v2bm_aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub control_aliases: BTreeMap<String, String>,
    pub mirror_map: BTreeMap<String, String>,
    pub sockets: Vec<RigSocket>,
    #[serde(default)]
    pub twist_helpers: Vec<Value>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RigJoint {
    pub index: usize,
    pub name: String,
    #[serde(default)]
    pub source_name: Option<String>,
    pub parent: Option<String>,
    pub role: String,
    pub semantic_alias: String,
    pub deform: bool,
    pub weighted: bool,
    pub leaf_marker: bool,
    #[serde(default)]
    pub mirror: Option<String>,
    pub rest_world: [[f64; 4]; 4],
    pub rest_local: [[f64; 4]; 4],
    pub rest_head: [f64; 3],
    pub rest_tail: [f64; 3],
    pub rest_orientation_xyzw: [f64; 4],
    pub length: f64,
    pub fit: JointFit,
    #[serde(default)]
    pub limits: Value,
    pub reference_fitted_head: [f64; 3],
    pub reference_fitted_tail: [f64; 3],
    pub reference_fitted_length: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JointFit {
    FixedRoot {
        #[serde(default)]
        note: String,
    },
    Landmarks {
        head: LandmarkDef,
        tail: LandmarkDef,
    },
    LeafFromParentSegment {
        parent: String,
        #[serde(default)]
        note: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LandmarkDef {
    CubeCentroid {
        source_group: String,
        #[serde(default)]
        source_metadata: String,
        #[serde(default)]
        canonical_vertex_ids: Option<Vec<u32>>,
    },
    VertexMean {
        indices: Vec<usize>,
        #[serde(default)]
        source_metadata: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RigSocket {
    pub name: String,
    pub parent: String,
    pub kind: String,
    pub local_translation: [f64; 3],
    pub local_rotation_xyzw: [f64; 4],
    pub reference_world_position: [f64; 3],
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
struct WeightsFile {
    schema_version: u32,
    rig_id: String,
    source_fbx_sha256: String,
    canonical_vertex_count: usize,
    joint_order: Vec<String>,
    weighted_joint_count: usize,
    max_influences: usize,
    #[serde(default)]
    influence_histogram: BTreeMap<String, usize>,
    #[serde(default)]
    note: String,
    weights: Vec<Vec<(usize, f64)>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WeightDiagnostics {
    pub canonical_vertices: usize,
    pub joint_count: usize,
    pub weighted_joints: usize,
    pub leaf_marker_joints: usize,
    pub max_influences: usize,
    pub influence_histogram: BTreeMap<String, usize>,
    pub weight_sum_min: f64,
    pub weight_sum_max: f64,
    pub unweighted_vertices: usize,
    pub weights_on_root_controls_or_leaf_markers: usize,
    pub body_exact_vertices: usize,
    pub visible_nonbody_to_head_vertices: usize,
    pub hidden_helper_nearest_body_vertices: usize,
    pub note: String,
}

pub struct Rig {
    pub spec: RigSpec,
    /// Canonical vertex -> (joint index in spec.joints, normalized weight).
    pub weights: Vec<Vec<(u16, f32)>>,
    pub joint_by_name: HashMap<String, usize>,
    pub alias_to_joint: HashMap<String, usize>,
    pub spec_sha256: String,
    pub weights_gz_sha256: String,
    pub weights_source_fbx_sha256: String,
    pub diagnostics: WeightDiagnostics,
}

impl Rig {
    pub fn load_embedded() -> Result<Self> {
        let spec: RigSpec = serde_json::from_str(RIG_SPEC_JSON)
            .context("invalid embedded Character Studio rig spec")?;
        if spec.schema_version != RIG_SCHEMA_VERSION {
            bail!(
                "unsupported rig schema_version {}; expected {RIG_SCHEMA_VERSION}",
                spec.schema_version
            );
        }
        let mut decoder = GzDecoder::new(RIG_WEIGHTS_GZ);
        let mut weights_text = String::new();
        decoder
            .read_to_string(&mut weights_text)
            .context("failed to decompress embedded rig weights")?;
        let wf: WeightsFile =
            serde_json::from_str(&weights_text).context("invalid embedded rig weights JSON")?;
        if wf.schema_version != RIG_SCHEMA_VERSION || wf.rig_id != spec.rig_id {
            bail!(
                "rig weights identity mismatch: {} / {}",
                wf.rig_id,
                wf.schema_version
            );
        }
        if wf.joint_order
            != spec
                .joints
                .iter()
                .map(|j| j.name.clone())
                .collect::<Vec<_>>()
        {
            bail!("rig weights joint_order does not match spec joint order");
        }
        if wf.canonical_vertex_count != 19158 || wf.weights.len() != wf.canonical_vertex_count {
            bail!("rig weights vertex count mismatch");
        }
        let expected_fbx = spec
            .provenance
            .get("source_fbx_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        if expected_fbx != wf.source_fbx_sha256 || expected_fbx.is_empty() {
            bail!("rig spec/weights source FBX hash mismatch");
        }
        let expected_weights_sha = spec
            .provenance
            .get("weights_file_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        let mut wh = Sha256::new();
        wh.update(RIG_WEIGHTS_GZ);
        let weights_gz_sha256 = hex::encode(wh.finalize());
        if !expected_weights_sha.eq_ignore_ascii_case(&weights_gz_sha256) {
            bail!(
                "embedded rig weights SHA-256 mismatch: spec {expected_weights_sha}, actual {weights_gz_sha256}"
            );
        }

        let mut joint_by_name = HashMap::new();
        let mut parent_seen = HashMap::<String, usize>::new();
        for (idx, j) in spec.joints.iter().enumerate() {
            if j.index != idx {
                bail!("rig joint index mismatch at {}: {}", j.name, j.index);
            }
            if joint_by_name.insert(j.name.clone(), idx).is_some() {
                bail!("duplicate rig joint name {}", j.name);
            }
            if let Some(parent) = &j.parent {
                let Some(&p_idx) = parent_seen.get(parent) else {
                    bail!(
                        "rig joint {} parent {} is not ordered before child",
                        j.name,
                        parent
                    );
                };
                if j.name.as_str() == parent.as_str() {
                    bail!("rig joint {} is its own parent", j.name);
                }
                let _ = p_idx;
            }
            parent_seen.insert(j.name.clone(), idx);
            for row in j.rest_world.iter().chain(j.rest_local.iter()) {
                if !row.iter().all(|v| v.is_finite()) {
                    bail!("non-finite rest matrix for joint {}", j.name);
                }
            }
        }
        if spec.joints.len() != 66 {
            bail!(
                "expected reference-derived 66 joints (65 source + root), got {}",
                spec.joints.len()
            );
        }
        let weighted_joint_count = spec.joints.iter().filter(|j| j.weighted).count();
        let leaf_marker_joints = spec.joints.iter().filter(|j| j.leaf_marker).count();
        if weighted_joint_count != 52 || leaf_marker_joints != 13 {
            bail!("unexpected weighted/leaf joint counts in rig spec");
        }
        let body_exact_vertices = spec
            .provenance
            .get("weights_diagnostics")
            .and_then(|v| v.get("body_exact_vertices"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let visible_nonbody_to_head_vertices = spec
            .provenance
            .get("weights_diagnostics")
            .and_then(|v| v.get("visible_nonbody_to_head_vertices"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let hidden_helper_nearest_body_vertices = spec
            .provenance
            .get("weights_diagnostics")
            .and_then(|v| v.get("hidden_helper_nearest_body_vertices"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let mut alias_to_joint = HashMap::new();
        for (alias, joint) in &spec.semantic_aliases {
            let idx = *joint_by_name
                .get(joint)
                .ok_or_else(|| anyhow!("semantic alias {alias} points to unknown joint {joint}"))?;
            alias_to_joint.insert(alias.clone(), idx);
        }
        for (alias, joint) in &spec.control_aliases {
            let idx = *joint_by_name
                .get(joint)
                .ok_or_else(|| anyhow!("control alias {alias} points to unknown joint {joint}"))?;
            alias_to_joint.insert(alias.clone(), idx);
        }

        let mut weights = Vec::with_capacity(wf.weights.len());
        let mut min_sum = f64::INFINITY;
        let mut max_sum = f64::NEG_INFINITY;
        let mut max_infl = 0usize;
        let mut hist = BTreeMap::<String, usize>::new();
        let mut unweighted = 0usize;
        let mut bad_weight_targets = 0usize;
        for (vi, entries) in wf.weights.iter().enumerate() {
            if entries.is_empty() {
                unweighted += 1;
                weights.push(Vec::new());
                continue;
            }
            let mut cleaned = Vec::<(u16, f64)>::new();
            for &(jidx, w) in entries {
                if jidx >= spec.joints.len() || !w.is_finite() || w < 0.0 {
                    return Err(anyhow!("invalid weight at canonical vertex {vi}"));
                }
                if !spec.joints[jidx].weighted {
                    bad_weight_targets += 1;
                }
                if w > 1e-9 {
                    if let Some(existing) = cleaned.iter_mut().find(|(idx, _)| *idx == jidx as u16)
                    {
                        existing.1 += w;
                    } else {
                        cleaned.push((jidx as u16, w));
                    }
                }
            }
            let sum: f64 = cleaned.iter().map(|(_, w)| *w).sum();
            if sum <= 0.0 {
                return Err(anyhow!("zero weight sum at canonical vertex {vi}"));
            }
            min_sum = min_sum.min(sum);
            max_sum = max_sum.max(sum);
            max_infl = max_infl.max(cleaned.len());
            *hist.entry(cleaned.len().to_string()).or_insert(0) += 1;
            weights.push(
                cleaned
                    .into_iter()
                    .map(|(idx, w)| (idx, (w / sum) as f32))
                    .collect(),
            );
        }
        if unweighted > 0 || bad_weight_targets > 0 {
            bail!(
                "rig weights invalid: unweighted={unweighted}, weights on root/controls/leaf={bad_weight_targets}"
            );
        }
        if max_infl != wf.max_influences || max_infl != 7 {
            bail!(
                "unexpected max influences {max_infl} vs file {}",
                wf.max_influences
            );
        }
        if wf.weighted_joint_count != weighted_joint_count {
            bail!("rig weights weighted_joint_count mismatch");
        }
        let _ = wf.influence_histogram;

        let mut sh = Sha256::new();
        sh.update(RIG_SPEC_JSON.as_bytes());
        let spec_sha256 = hex::encode(sh.finalize());
        let diagnostics = WeightDiagnostics {
            canonical_vertices: weights.len(),
            joint_count: spec.joints.len(),
            weighted_joints: weighted_joint_count,
            leaf_marker_joints,
            max_influences: max_infl,
            influence_histogram: hist,
            weight_sum_min: min_sum,
            weight_sum_max: max_sum,
            unweighted_vertices: unweighted,
            weights_on_root_controls_or_leaf_markers: bad_weight_targets,
            body_exact_vertices,
            visible_nonbody_to_head_vertices,
            hidden_helper_nearest_body_vertices,
            note: wf.note,
        };
        Ok(Self {
            spec,
            weights,
            joint_by_name,
            alias_to_joint,
            spec_sha256,
            weights_gz_sha256,
            weights_source_fbx_sha256: wf.source_fbx_sha256,
            diagnostics,
        })
    }

    pub fn joint_index(&self, index: usize) -> Result<&RigJoint> {
        self.spec
            .joints
            .get(index)
            .ok_or_else(|| anyhow!("rig joint index {index} out of range"))
    }

    pub fn resolve_joint_query(&self, query: &str) -> Result<usize, String> {
        if let Some(&idx) = self.joint_by_name.get(query) {
            return Ok(idx);
        }
        if let Some(&idx) = self.alias_to_joint.get(query) {
            return Ok(idx);
        }
        if let Some(jidx) = self.root_joint_index() {
            let _ = jidx;
        }
        Err(format!("unknown rig joint or alias '{query}'"))
    }

    pub fn pelvis_joint_index(&self) -> Option<usize> {
        self.alias_to_joint.get("pelvis").copied()
    }

    pub fn root_joint_index(&self) -> Option<usize> {
        self.spec
            .joints
            .iter()
            .position(|j| matches!(j.fit, JointFit::FixedRoot { .. }))
    }

    pub fn summary(&self) -> Value {
        let joints: Vec<Value> = self
            .spec
            .joints
            .iter()
            .map(|j| {
                json!({
                    "index": j.index,
                    "name": j.name,
                    "source_name": j.source_name,
                    "parent": j.parent,
                    "role": j.role,
                    "semantic_alias": j.semantic_alias,
                    "deform": j.deform,
                    "weighted": j.weighted,
                    "leaf_marker": j.leaf_marker,
                    "mirror": j.mirror,
                    "rest_head": j.rest_head,
                    "rest_tail": j.rest_tail,
                    "rest_orientation_xyzw": j.rest_orientation_xyzw,
                    "reference_fitted_head": j.reference_fitted_head,
                    "reference_fitted_tail": j.reference_fitted_tail,
                    "reference_fitted_length": j.reference_fitted_length,
                    "fit_kind": match &j.fit {
                        JointFit::FixedRoot { .. } => "fixed_root",
                        JointFit::Landmarks { .. } => "landmarks",
                        JointFit::LeafFromParentSegment { .. } => "leaf_from_parent_segment",
                    },
                    "limits": j.limits,
                })
            })
            .collect();
        json!({
            "schema_version": self.spec.schema_version,
            "rig_id": self.spec.rig_id,
            "name": self.spec.name,
            "units": self.spec.units,
            "basis": self.spec.basis,
            "provenance": self.spec.provenance,
            "coordinate_conversion": self.spec.coordinate_conversion,
            "joint_count": self.spec.joints.len(),
            "weighted_joint_count": self.diagnostics.weighted_joints,
            "leaf_marker_joint_count": self.diagnostics.leaf_marker_joints,
            "motion_root": self.root_joint_index().map(|i| self.spec.joints[i].name.clone()),
            "joints": joints,
            "semantic_aliases": self.spec.semantic_aliases,
            "v2bm_aliases": self.spec.v2bm_aliases,
            "control_aliases": self.spec.control_aliases,
            "mirror_map": self.spec.mirror_map,
            "sockets": self.spec.sockets,
            "twist_helpers": self.spec.twist_helpers,
            "weights_diagnostics": self.diagnostics,
            "embedded_spec_sha256": self.spec_sha256,
            "embedded_weights_gz_sha256": self.weights_gz_sha256,
            "source_fbx_sha256": self.weights_source_fbx_sha256,
            "warnings": self.spec.notes,
        })
    }

    pub fn parse_state(&self, value: &Value) -> Result<RigState, String> {
        let mut state: RigState =
            serde_json::from_value(value.clone()).map_err(|e| format!("invalid rig state: {e}"))?;
        if state.rig_id != self.spec.rig_id {
            return Err(format!(
                "rig.rig_id '{}' does not match loaded rig '{}'",
                state.rig_id, self.spec.rig_id
            ));
        }
        let root_idx = self.root_joint_index();
        let pelvis_idx = self.pelvis_joint_index();
        let mut normalized_pose = BTreeMap::new();
        for (name, entry) in state.pose {
            let Some(&idx) = self.joint_by_name.get(&name) else {
                return Err(format!("rig.pose references unknown joint '{name}'"));
            };
            if !entry.rotation.iter().all(|v| v.is_finite()) {
                return Err(format!("rig.pose.{name}.rotation must be finite"));
            }
            let q = DQuat::from_xyzw(
                entry.rotation[0],
                entry.rotation[1],
                entry.rotation[2],
                entry.rotation[3],
            );
            let norm = q.length();
            if !norm.is_finite() || (norm - 1.0).abs() > 1e-3 {
                return Err(format!(
                    "rig.pose.{name}.rotation must be a unit quaternion (norm {norm})"
                ));
            }
            let q = q.normalize();
            if !entry.translation.iter().all(|v| v.is_finite()) {
                return Err(format!("rig.pose.{name}.translation must be finite"));
            }
            let has_translation = entry.translation.iter().any(|v| v.abs() > 1e-12);
            if has_translation && Some(idx) != root_idx && Some(idx) != pelvis_idx {
                return Err(format!(
                    "rig.pose.{name}.translation is unsupported; only motion root and pelvis may translate in D3"
                ));
            }
            if has_translation && entry.translation.iter().any(|v| v.abs() > 2.0) {
                return Err(format!(
                    "rig.pose.{name}.translation magnitude is outside prototype safety bounds"
                ));
            }
            let is_identity_rot = (q.x.abs() + q.y.abs() + q.z.abs()) < 1e-12 && q.w > 0.0;
            if is_identity_rot && !has_translation {
                continue;
            }
            normalized_pose.insert(
                name,
                RigPoseEntry {
                    rotation: [q.x, q.y, q.z, q.w],
                    translation: if has_translation {
                        entry.translation
                    } else {
                        [0.0; 3]
                    },
                },
            );
        }
        state.pose = normalized_pose;
        Ok(state)
    }

    pub fn bone_weights(&self, query: &str) -> Result<BoneWeightMap, String> {
        let idx = self.resolve_joint_query(query)?;
        let joint = &self.spec.joints[idx];
        let mut weights = vec![0.0_f32; self.weights.len()];
        let mut nonzero = 0usize;
        let mut max_weight = 0.0_f32;
        for (vi, entries) in self.weights.iter().enumerate() {
            for &(j, w) in entries {
                if j as usize == idx {
                    weights[vi] = w;
                    nonzero += 1;
                    max_weight = max_weight.max(w);
                    break;
                }
            }
        }
        Ok(BoneWeightMap {
            bone: joint.name.clone(),
            joint_index: idx,
            role: joint.role.clone(),
            semantic_alias: joint.semantic_alias.clone(),
            weighted: joint.weighted,
            vertex_count: weights.len(),
            nonzero_vertex_count: nonzero,
            max_weight,
            weights,
        })
    }

    pub fn fit(&self, positions: &[f32]) -> Result<FittedRig, String> {
        if positions.len() != self.weights.len() * 3 {
            return Err(format!(
                "canonical positions length {} does not match rig vertex count {}",
                positions.len(),
                self.weights.len()
            ));
        }
        if !positions.iter().all(|v| v.is_finite()) {
            return Err("cannot fit rig to non-finite canonical positions".to_string());
        }
        let mut fitted = Vec::with_capacity(self.spec.joints.len());
        // First pass in topological schema order.
        for (idx, joint) in self.spec.joints.iter().enumerate() {
            let rest_r = mat3_from_rows(&joint.rest_world);
            match &joint.fit {
                JointFit::FixedRoot { .. } => {
                    let head = dvec3(joint.rest_head);
                    let tail = dvec3(joint.rest_tail);
                    let world = mat4_from_rest_rows(&joint.rest_world);
                    let _ = rest_r;
                    fitted.push(FittedJointBuild {
                        head,
                        tail,
                        rotation: mat3_to_quat(rest_r),
                        world,
                        length: (tail - head).length(),
                    });
                }
                JointFit::Landmarks { head, tail } => {
                    let fit_head = eval_landmark(head, positions)?;
                    let fit_tail = eval_landmark(tail, positions)?;
                    let d = fit_tail - fit_head;
                    let length = d.length();
                    if !length.is_finite() || length < 1e-6 {
                        return Err(format!(
                            "degenerate fitted bone {} length {length}",
                            joint.name
                        ));
                    }
                    let ref_head = dvec3(joint.rest_head);
                    let ref_tail = dvec3(joint.rest_tail);
                    let ref_dir = (ref_tail - ref_head).normalize_or_zero();
                    let fit_dir = d / length;
                    let align = rotation_between(ref_dir, fit_dir);
                    let rest_r = mat3_from_rows(&joint.rest_world);
                    let fit_q = align * mat3_to_quat(rest_r);
                    let world = DMat4::from_rotation_translation(fit_q, fit_head);
                    // Trust exact fitted tail landmark over reconstructed tail;
                    // both are identical mathematically up to rounding.
                    fitted.push(FittedJointBuild {
                        head: fit_head,
                        tail: fit_tail,
                        rotation: fit_q,
                        world,
                        length,
                    });
                }
                JointFit::LeafFromParentSegment { parent, .. } => {
                    let Some(parent_name) = joint.parent.as_deref() else {
                        return Err(format!("leaf joint {} has no parent", joint.name));
                    };
                    if parent_name != parent {
                        return Err(format!(
                            "leaf joint {} fit parent {parent} != schema parent {parent_name}",
                            joint.name
                        ));
                    }
                    let parent_idx = *self
                        .joint_by_name
                        .get(parent)
                        .ok_or_else(|| format!("leaf joint {} parent missing", joint.name))?;
                    if parent_idx >= idx {
                        return Err(format!(
                            "leaf joint {} parent not ordered first",
                            joint.name
                        ));
                    }
                    let pf = &fitted[parent_idx];
                    let pj = &self.spec.joints[parent_idx];
                    let ref_parent_head = dvec3(pj.rest_head);
                    let ref_parent_tail = dvec3(pj.rest_tail);
                    let ref_parent_len = (ref_parent_tail - ref_parent_head).length();
                    if ref_parent_len < 1e-6 {
                        return Err(format!("parent {} has degenerate reference length", parent));
                    }
                    let scale = pf.length / ref_parent_len;
                    let ref_dir = (ref_parent_tail - ref_parent_head) / ref_parent_len;
                    let fit_dir = (pf.tail - pf.head).normalize_or_zero();
                    let q = rotation_between(ref_dir, fit_dir);
                    let ref_leaf_head = dvec3(joint.rest_head);
                    let ref_leaf_tail = dvec3(joint.rest_tail);
                    let fit_head = pf.head + q * ((ref_leaf_head - ref_parent_head) * scale);
                    let fit_tail = pf.head + q * ((ref_leaf_tail - ref_parent_head) * scale);
                    let leaf_rest_r = mat3_from_rows(&joint.rest_world);
                    let fit_q = q * mat3_to_quat(leaf_rest_r);
                    let world = DMat4::from_rotation_translation(fit_q, fit_head);
                    fitted.push(FittedJointBuild {
                        head: fit_head,
                        tail: fit_tail,
                        rotation: fit_q,
                        world,
                        length: (fit_tail - fit_head).length(),
                    });
                }
            }
        }
        let mut joints = Vec::with_capacity(fitted.len());
        for (idx, joint) in self.spec.joints.iter().enumerate() {
            let build = &fitted[idx];
            let parent_idx = match &joint.parent {
                Some(p) => Some(
                    *self
                        .joint_by_name
                        .get(p)
                        .ok_or_else(|| format!("joint {} parent '{p}' missing", joint.name))?,
                ),
                None => None,
            };
            let local = if let Some(pidx) = parent_idx {
                fitted[pidx].world.inverse() * build.world
            } else {
                build.world
            };
            if !local.is_finite() {
                return Err(format!(
                    "non-finite fitted local transform for {}",
                    joint.name
                ));
            }
            joints.push(FittedJoint {
                index: idx,
                name: joint.name.clone(),
                parent_index: parent_idx,
                role: joint.role.clone(),
                semantic_alias: joint.semantic_alias.clone(),
                weighted: joint.weighted,
                deform: joint.deform,
                leaf_marker: joint.leaf_marker,
                mirror: joint.mirror.clone(),
                bind_head: build.head,
                bind_tail: build.tail,
                bind_world: build.world,
                bind_local: local,
                bind_rotation: build.rotation,
                length: build.length,
            });
        }
        Ok(FittedRig { joints })
    }

    pub fn solve_pose(&self, fitted: &FittedRig, state: &RigState) -> Result<RigSolve, String> {
        if state.rig_id != self.spec.rig_id {
            return Err("rig state identity mismatch".to_string());
        }
        let mut posed_local = Vec::with_capacity(fitted.joints.len());
        let mut posed_world = Vec::with_capacity(fitted.joints.len());
        let mut local_rotations = Vec::with_capacity(fitted.joints.len());
        let mut local_translations = Vec::with_capacity(fitted.joints.len());
        for joint in &fitted.joints {
            let entry = state.pose.get(&joint.name);
            let (rotation, translation) = match entry {
                Some(e) => (
                    DQuat::from_xyzw(e.rotation[0], e.rotation[1], e.rotation[2], e.rotation[3])
                        .normalize(),
                    dvec3(e.translation),
                ),
                None => (DQuat::IDENTITY, DVec3::ZERO),
            };
            let delta = DMat4::from_translation(translation) * DMat4::from_quat(rotation);
            let local = joint.bind_local * delta;
            let world = match joint.parent_index {
                Some(pidx) => posed_world[pidx] * local,
                None => local,
            };
            if !world.is_finite() {
                return Err(format!("non-finite posed transform for {}", joint.name));
            }
            local_rotations.push(rotation);
            local_translations.push(translation);
            posed_local.push(local);
            posed_world.push(world);
        }
        Ok(RigSolve {
            posed_local,
            posed_world,
            local_rotations,
            local_translations,
            pose_count: state.pose.len(),
        })
    }

    pub fn skin(
        &self,
        fitted: &FittedRig,
        solve: &RigSolve,
        base_positions: &[f32],
    ) -> Result<Vec<f32>, String> {
        let skin_matrices: Vec<DMat4> = fitted
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
            .collect();
        self.skin_with_matrices(&skin_matrices, base_positions)
    }

    pub fn skin_with_matrices(
        &self,
        skin_matrices: &[DMat4],
        base_positions: &[f32],
    ) -> Result<Vec<f32>, String> {
        let mut out = Vec::with_capacity(base_positions.len());
        for (vi, entries) in self.weights.iter().enumerate() {
            let p = DVec3::new(
                base_positions[vi * 3] as f64,
                base_positions[vi * 3 + 1] as f64,
                base_positions[vi * 3 + 2] as f64,
            );
            let mut q = DVec3::ZERO;
            for &(jidx, w) in entries {
                let m = skin_matrices[jidx as usize];
                let tp = m.transform_point3(p);
                q += tp * w as f64;
            }
            if !q.is_finite() {
                return Err(format!(
                    "non-finite skinned position at canonical vertex {vi}"
                ));
            }
            out.push(q.x as f32);
            out.push(q.y as f32);
            out.push(q.z as f32);
        }
        Ok(out)
    }

    pub fn four_influence_weights(&self) -> Vec<Vec<(u16, f32)>> {
        self.weights
            .iter()
            .map(|entries| {
                if entries.len() <= 4 {
                    return entries.clone();
                }
                let mut sorted = entries.clone();
                sorted.sort_by(|a, b| {
                    b.1.partial_cmp(&a.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.0.cmp(&b.0))
                });
                sorted.truncate(4);
                let sum: f32 = sorted.iter().map(|(_, w)| *w).sum();
                sorted.into_iter().map(|(idx, w)| (idx, w / sum)).collect()
            })
            .collect()
    }

    pub fn four_influence_error(
        &self,
        fitted: &FittedRig,
        solve: &RigSolve,
        base_positions: &[f32],
    ) -> Result<f64, String> {
        let skin_matrices: Vec<DMat4> = fitted
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
            .collect();
        let reduced = self.four_influence_weights();
        let mut max_err = 0.0_f64;
        for (vi, entries) in self.weights.iter().enumerate() {
            let p = DVec3::new(
                base_positions[vi * 3] as f64,
                base_positions[vi * 3 + 1] as f64,
                base_positions[vi * 3 + 2] as f64,
            );
            let mut full = DVec3::ZERO;
            for &(jidx, w) in entries {
                full += skin_matrices[jidx as usize].transform_point3(p) * w as f64;
            }
            let mut reduced_p = DVec3::ZERO;
            for &(jidx, w) in &reduced[vi] {
                reduced_p += skin_matrices[jidx as usize].transform_point3(p) * w as f64;
            }
            max_err = max_err.max((full - reduced_p).length());
        }
        Ok(max_err)
    }

    pub fn evaluate_sockets(&self, solve: &RigSolve) -> Vec<RigSocketEvaluation> {
        let mut sockets = Vec::with_capacity(self.spec.sockets.len());
        for s in &self.spec.sockets {
            let Some(parent_idx) = self.joint_by_name.get(&s.parent).copied() else {
                continue;
            };
            let local = dvec3(s.local_translation);
            let pos = solve.posed_world[parent_idx].transform_point3(local);
            let parent_rot = mat3_from_dmat4_rotation(solve.posed_world[parent_idx]);
            let local_q = DQuat::from_xyzw(
                s.local_rotation_xyzw[0],
                s.local_rotation_xyzw[1],
                s.local_rotation_xyzw[2],
                s.local_rotation_xyzw[3],
            )
            .normalize();
            let world_rot = parent_rot * DMat3::from_quat(local_q);
            let axes = [
                [world_rot.x_axis.x, world_rot.x_axis.y, world_rot.x_axis.z],
                [world_rot.y_axis.x, world_rot.y_axis.y, world_rot.y_axis.z],
                [world_rot.z_axis.x, world_rot.z_axis.y, world_rot.z_axis.z],
            ];
            sockets.push(RigSocketEvaluation {
                name: s.name.clone(),
                parent: s.parent.clone(),
                position: arr3(pos),
                axes,
            });
        }
        sockets
    }

    pub fn joint_evaluations(
        &self,
        fitted: &FittedRig,
        solve: &RigSolve,
        skin_ms: f64,
        state: &RigState,
    ) -> RigEvaluation {
        let skin_matrices: Vec<DMat4> = fitted
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
            .collect();
        let joints: Vec<RigJointEvaluation> = fitted
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| {
                let posed_head = skin_matrices[i].transform_point3(j.bind_head);
                let posed_tail = skin_matrices[i].transform_point3(j.bind_tail);
                let rot = mat3_from_dmat4_rotation(solve.posed_world[i]);
                let axes = [
                    [rot.x_axis.x, rot.x_axis.y, rot.x_axis.z],
                    [rot.y_axis.x, rot.y_axis.y, rot.y_axis.z],
                    [rot.z_axis.x, rot.z_axis.y, rot.z_axis.z],
                ];
                RigJointEvaluation {
                    index: j.index,
                    name: j.name.clone(),
                    parent: j.parent_index.map(|p| self.spec.joints[p].name.clone()),
                    role: j.role.clone(),
                    semantic_alias: j.semantic_alias.clone(),
                    weighted: j.weighted,
                    deform: j.deform,
                    leaf_marker: j.leaf_marker,
                    mirror: j.mirror.clone(),
                    bind_head: arr3(j.bind_head),
                    bind_tail: arr3(j.bind_tail),
                    posed_head: arr3(posed_head),
                    posed_tail: arr3(posed_tail),
                    axes,
                    local_rotation: arr4(solve.local_rotations[i]),
                    local_translation: arr3(solve.local_translations[i]),
                }
            })
            .collect();
        let sockets: Vec<RigSocketEvaluation> = self
            .spec
            .sockets
            .iter()
            .filter_map(|s| {
                let parent_idx = *self.joint_by_name.get(&s.parent)?;
                let local = dvec3(s.local_translation);
                let pos = solve.posed_world[parent_idx].transform_point3(local);
                let parent_rot = mat3_from_dmat4_rotation(solve.posed_world[parent_idx]);
                let local_q = DQuat::from_xyzw(
                    s.local_rotation_xyzw[0],
                    s.local_rotation_xyzw[1],
                    s.local_rotation_xyzw[2],
                    s.local_rotation_xyzw[3],
                )
                .normalize();
                let world_rot = parent_rot * DMat3::from_quat(local_q);
                let axes = [
                    [world_rot.x_axis.x, world_rot.x_axis.y, world_rot.x_axis.z],
                    [world_rot.y_axis.x, world_rot.y_axis.y, world_rot.y_axis.z],
                    [world_rot.z_axis.x, world_rot.z_axis.y, world_rot.z_axis.z],
                ];
                Some(RigSocketEvaluation {
                    name: s.name.clone(),
                    parent: s.parent.clone(),
                    position: arr3(pos),
                    axes,
                })
            })
            .collect();
        RigEvaluation {
            rig_id: self.spec.rig_id.clone(),
            schema_version: self.spec.schema_version,
            source_fbx_sha256: self.weights_source_fbx_sha256.clone(),
            skinned_vertex_count: self.weights.len(),
            skin_ms,
            pose_rotation_count: solve.pose_count,
            pose_active: !state.pose.is_empty(),
            joints,
            sockets,
            weights_diagnostics: self.diagnostics.clone(),
            warnings: if state
                .pose
                .values()
                .any(|e| e.translation.iter().any(|v| v.abs() > 1e-12))
            {
                vec![
                    "Pelvis/root pose translation is applied in rest-local axes (D3 prototype; no ground-contact IK yet).".to_string(),
                ]
            } else {
                Vec::new()
            },
        }
    }

    pub fn prepare_export_rig(
        &self,
        state: &RigState,
        positions: &[f32],
    ) -> Result<(FittedRig, RigSolve), String> {
        let fitted = self.fit(positions)?;
        let solve = self.solve_pose(&fitted, state)?;
        Ok((fitted, solve))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RigPoseEntry {
    #[serde(default = "identity_rotation_xyzw")]
    pub rotation: [f64; 4],
    #[serde(default = "zero_translation")]
    pub translation: [f64; 3],
}

fn identity_rotation_xyzw() -> [f64; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn zero_translation() -> [f64; 3] {
    [0.0, 0.0, 0.0]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RigState {
    pub rig_id: String,
    #[serde(default)]
    pub pose: BTreeMap<String, RigPoseEntry>,
}

impl RigState {
    pub fn rest(rig_id: &str) -> Self {
        Self {
            rig_id: rig_id.to_string(),
            pose: BTreeMap::new(),
        }
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

#[derive(Clone, Debug)]
pub struct FittedJoint {
    pub index: usize,
    pub name: String,
    pub parent_index: Option<usize>,
    pub role: String,
    pub semantic_alias: String,
    pub weighted: bool,
    pub deform: bool,
    pub leaf_marker: bool,
    pub mirror: Option<String>,
    pub bind_head: DVec3,
    pub bind_tail: DVec3,
    pub bind_world: DMat4,
    pub bind_local: DMat4,
    pub bind_rotation: DQuat,
    pub length: f64,
}

struct FittedJointBuild {
    head: DVec3,
    tail: DVec3,
    rotation: DQuat,
    world: DMat4,
    length: f64,
}

#[derive(Clone, Debug)]
pub struct FittedRig {
    pub joints: Vec<FittedJoint>,
}

pub struct RigSolve {
    pub posed_local: Vec<DMat4>,
    pub posed_world: Vec<DMat4>,
    pub local_rotations: Vec<DQuat>,
    pub local_translations: Vec<DVec3>,
    pub pose_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RigJointEvaluation {
    pub index: usize,
    pub name: String,
    pub parent: Option<String>,
    pub role: String,
    pub semantic_alias: String,
    pub weighted: bool,
    pub deform: bool,
    pub leaf_marker: bool,
    pub mirror: Option<String>,
    pub bind_head: [f64; 3],
    pub bind_tail: [f64; 3],
    pub posed_head: [f64; 3],
    pub posed_tail: [f64; 3],
    /// World axes columns [x, y, z] of the posed joint orientation.
    pub axes: [[f64; 3]; 3],
    pub local_rotation: [f64; 4],
    pub local_translation: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct RigSocketEvaluation {
    pub name: String,
    pub parent: String,
    pub position: [f64; 3],
    /// World axes columns [x, y, z] of the attached socket/proxy orientation.
    pub axes: [[f64; 3]; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct RigEvaluation {
    pub rig_id: String,
    pub schema_version: u32,
    pub source_fbx_sha256: String,
    pub skinned_vertex_count: usize,
    pub skin_ms: f64,
    pub pose_rotation_count: usize,
    pub pose_active: bool,
    pub joints: Vec<RigJointEvaluation>,
    pub sockets: Vec<RigSocketEvaluation>,
    pub weights_diagnostics: WeightDiagnostics,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BoneWeightMap {
    pub bone: String,
    pub joint_index: usize,
    pub role: String,
    pub semantic_alias: String,
    pub weighted: bool,
    pub vertex_count: usize,
    pub nonzero_vertex_count: usize,
    pub max_weight: f32,
    pub weights: Vec<f32>,
}

// ---------------------------------------------------------------------------
// Math helpers (canonical LAS f64)
// ---------------------------------------------------------------------------
fn dvec3(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

fn arr3(v: DVec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn arr4(q: DQuat) -> [f64; 4] {
    [q.x, q.y, q.z, q.w]
}

fn mat3_from_rows(rows: &[[f64; 4]; 4]) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(rows[0][0], rows[1][0], rows[2][0]),
        DVec3::new(rows[0][1], rows[1][1], rows[2][1]),
        DVec3::new(rows[0][2], rows[1][2], rows[2][2]),
    )
}

fn mat4_from_rows(rows: &[[f64; 4]; 4]) -> DMat4 {
    DMat4::from_cols(
        DVec4::new(rows[0][0], rows[1][0], rows[2][0], rows[3][0]),
        DVec4::new(rows[0][1], rows[1][1], rows[2][1], rows[3][1]),
        DVec4::new(rows[0][2], rows[1][2], rows[2][2], rows[3][2]),
        DVec4::new(rows[0][3], rows[1][3], rows[2][3], rows[3][3]),
    )
}

fn mat4_from_rest_rows(rows: &[[f64; 4]; 4]) -> DMat4 {
    mat4_from_rows(rows)
}

fn mat3_to_quat(m: DMat3) -> DQuat {
    DQuat::from_mat3(&m).normalize()
}

fn mat3_from_dmat4_rotation(m: DMat4) -> DMat3 {
    let x = m.x_axis.truncate();
    let y = m.y_axis.truncate();
    let z = m.z_axis.truncate();
    DMat3::from_cols(
        x.normalize_or_zero(),
        y.normalize_or_zero(),
        z.normalize_or_zero(),
    )
}

fn rotation_between(a: DVec3, b: DVec3) -> DQuat {
    let a = a.normalize_or_zero();
    let b = b.normalize_or_zero();
    let dot = a.dot(b).clamp(-1.0, 1.0);
    if dot > 1.0 - 1e-12 {
        return DQuat::IDENTITY;
    }
    if dot < -1.0 + 1e-12 {
        let mut axis = a.cross(DVec3::X);
        if axis.length_squared() < 1e-8 {
            axis = a.cross(DVec3::Z);
        }
        return DQuat::from_axis_angle(axis.normalize(), std::f64::consts::PI);
    }
    let axis = a.cross(b).normalize();
    DQuat::from_axis_angle(axis, dot.acos())
}

fn eval_landmark(def: &LandmarkDef, positions: &[f32]) -> Result<DVec3, String> {
    let indices: &[u32] = match def {
        LandmarkDef::CubeCentroid {
            canonical_vertex_ids: Some(ids),
            source_group,
            ..
        } => {
            if ids.is_empty() {
                return Err(format!("empty landmark cube group {source_group}"));
            }
            ids
        }
        LandmarkDef::CubeCentroid {
            canonical_vertex_ids: None,
            source_group,
            ..
        } => {
            return Err(format!(
                "rig landmark cube {source_group} has no canonical_vertex_ids"
            ));
        }
        LandmarkDef::VertexMean { indices, .. } => {
            if indices.is_empty() {
                return Err("empty vertex_mean landmark".to_string());
            }
            let mut sum = DVec3::ZERO;
            for &idx in indices {
                let base = idx * 3;
                if base + 2 >= positions.len() {
                    return Err(format!("vertex_mean landmark index {idx} out of range"));
                }
                sum += DVec3::new(
                    positions[base] as f64,
                    positions[base + 1] as f64,
                    positions[base + 2] as f64,
                );
            }
            return Ok(sum / indices.len() as f64);
        }
    };
    let mut sum = DVec3::ZERO;
    for &idx in indices {
        let base = idx as usize * 3;
        if base + 2 >= positions.len() {
            return Err(format!("cube landmark index {idx} out of range"));
        }
        sum += DVec3::new(
            positions[base] as f64,
            positions[base + 1] as f64,
            positions[base + 2] as f64,
        );
    }
    Ok(sum / indices.len() as f64)
}

/// GLB export helper: canonical LAS -> glTF Y-up (+Y up, +Z forward, +X left
/// because anatomical right maps to -X when the character faces +Z). Proper
/// rotation (-x, z, y); round-trips through Blender's glTF importer to the
/// same canonical orientation used by our MPFB oracle.
pub fn canonical_to_gltf(p: DVec3) -> DVec3 {
    DVec3::new(-p.x, p.z, p.y)
}

/// Matrix mapping canonical coordinates to glTF coordinates.
pub fn canonical_to_gltf_matrix() -> DMat4 {
    DMat4::from_cols(
        DVec4::new(-1.0, 0.0, 0.0, 0.0),
        DVec4::new(0.0, 0.0, 1.0, 0.0),
        DVec4::new(0.0, 1.0, 0.0, 0.0),
        DVec4::new(0.0, 0.0, 0.0, 1.0),
    )
}

/// 4x4 matrix as glTF column-major f32 array.
pub fn mat4_to_cols_f32(m: DMat4) -> [f32; 16] {
    [
        m.x_axis.x as f32,
        m.x_axis.y as f32,
        m.x_axis.z as f32,
        m.x_axis.w as f32,
        m.y_axis.x as f32,
        m.y_axis.y as f32,
        m.y_axis.z as f32,
        m.y_axis.w as f32,
        m.z_axis.x as f32,
        m.z_axis.y as f32,
        m.z_axis.z as f32,
        m.z_axis.w as f32,
        m.w_axis.x as f32,
        m.w_axis.y as f32,
        m.w_axis.z as f32,
        m.w_axis.w as f32,
    ]
}
