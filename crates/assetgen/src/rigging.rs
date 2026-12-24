//! Versioned equipment rigging contract, auxiliary chains, weights and skinning
//! validation compatible with LAS Humanoid v1 (LAS66) and MEC.
//!
//! The canonical LAS66 hierarchy is preserved unchanged. Equipment bones are
//! namespaced (`las_equip.<chain>.s<spoke>.l<level>`) and only supplement it.
use crate::generator::GeneratedMesh;
use crate::las66_hierarchy::{EQUIPMENT_PIVOTS, LAS66_JOINTS};
use crate::math::*;
use crate::measurements::Measurements;
use crate::recipe::{ComponentRecipe, ComponentRigSpec, EquipmentRigSpec, ResolvedRecipe};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const EQUIPMENT_RIG_CONTRACT: &str = "las_equipment_rig_v1";

#[derive(Clone, Debug, Serialize)]
pub struct RigJoint {
    pub name: String,
    pub parent: Option<String>,
    pub source: String,
    pub role: String,
    pub rest_mm: [f64; 3],
    pub rest_m: [f64; 3],
    pub local_translation_m: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoke: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct MeshWeights {
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub max_influences: usize,
    pub weight_sum_min: f64,
    pub weight_sum_max: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ComponentRigOutput {
    pub component_id: String,
    pub mode: String,
    pub joint: Option<String>,
    pub driving_joint: Option<String>,
    pub pivot_mm: Option<[f64; 3]>,
    pub local_axes: [[f64; 3]; 3],
    pub rotation_limits_deg: [f64; 2],
    pub deform_regions: usize,
    pub chains: Vec<String>,
    pub landmarks: Vec<String>,
    pub overlap_band_mm: Option<f64>,
    pub parent_component: Option<String>,
    pub weight_summary: serde_json::Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttachmentSocketOutput {
    pub id: String,
    pub joint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
    pub rest_mm: [f64; 3],
    pub local_translation_mm: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axes: Option<[[f64; 3]; 3]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuxiliaryChainOutput {
    pub id: String,
    pub parent: String,
    pub component: String,
    pub spokes: u32,
    pub levels: Vec<f64>,
    pub bone_names: Vec<String>,
    pub center_xz_mm: [f64; 2],
    pub y_range_mm: [f64; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct EquipmentRig {
    pub contract: String,
    pub schema_version: u32,
    pub base_rig: String,
    pub joints: Vec<RigJoint>,
    pub canonical_joint_count: usize,
    pub auxiliary_joint_count: usize,
    pub inverse_bind_matrices: Vec<[f64; 16]>,
    pub component_rigs: Vec<ComponentRigOutput>,
    pub auxiliary_chains: Vec<AuxiliaryChainOutput>,
    pub attachment_sockets: Vec<AttachmentSocketOutput>,
    pub mesh_weights: BTreeMap<String, MeshWeights>,
    pub validation: serde_json::Value,
}

fn mat4_identity() -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
fn mat4_translation(t: Vec3) -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
fn mat4_mul(a: [[f64; 4]; 4], b: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}
fn mat4_transform_point(m: [[f64; 4]; 4], p: Vec3) -> Vec3 {
    let v = [p[0], p[1], p[2], 1.0];
    let r = [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2] + m[0][3],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2] + m[1][3],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2] + m[2][3],
    ];
    [r[0], r[1], r[2]]
}
fn mat4_inverse_rigid(m: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let r = [
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    ];
    let rinv = [
        [r[0][0], r[1][0], r[2][0]],
        [r[0][1], r[1][1], r[2][1]],
        [r[0][2], r[1][2], r[2][2]],
    ];
    let t = [m[0][3], m[1][3], m[2][3]];
    let ti = mat_vec(rinv, [-t[0], -t[1], -t[2]]);
    [
        [rinv[0][0], rinv[0][1], rinv[0][2], ti[0]],
        [rinv[1][0], rinv[1][1], rinv[1][2], ti[1]],
        [rinv[2][0], rinv[2][1], rinv[2][2], ti[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
fn mat4_col_major(m: [[f64; 4]; 4]) -> [f64; 16] {
    [
        m[0][0], m[1][0], m[2][0], m[3][0], m[0][1], m[1][1], m[2][1], m[3][1], m[0][2], m[1][2],
        m[2][2], m[3][2], m[0][3], m[1][3], m[2][3], m[3][3],
    ]
}

fn mirror_joint_name(name: &str) -> String {
    if name.contains("Left") {
        name.replace("Left", "Right")
    } else if name.contains("Right") {
        name.replace("Right", "Left")
    } else {
        name.to_string()
    }
}

fn canonical_positions(measurements: &Measurements) -> Result<BTreeMap<String, Vec3>> {
    let mut out = BTreeMap::new();
    for j in LAS66_JOINTS {
        let p = measurements.joints.get(j.name).copied().with_context(|| {
            format!(
                "canonical LAS66 joint '{}' missing from measurements",
                j.name
            )
        })?;
        out.insert(j.name.to_string(), p);
    }
    Ok(out)
}

fn component_vertex_positions(meshes: &[GeneratedMesh]) -> BTreeMap<String, Vec<Vec3>> {
    let mut out: BTreeMap<String, Vec<Vec3>> = BTreeMap::new();
    for gm in meshes {
        out.entry(gm.component_id.clone())
            .or_default()
            .extend(gm.mesh.verts.iter().copied());
    }
    out
}

fn radial_angle(x: f64, z: f64) -> f64 {
    x.atan2(z).rem_euclid(TAU)
}

fn build_auxiliary_chains(
    recipe: &ResolvedRecipe,
    spec: &EquipmentRigSpec,
    measurements: &Measurements,
    canonical_pos: &BTreeMap<String, Vec3>,
    component_vertices: &BTreeMap<String, Vec<Vec3>>,
) -> Result<(Vec<RigJoint>, Vec<AuxiliaryChainOutput>)> {
    let mut joints = Vec::new();
    let mut outputs = Vec::new();
    let mut seen_chains = BTreeSet::new();
    for chain in &spec.auxiliary_chains {
        ensure!(
            !chain.id.is_empty()
                && chain
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "invalid auxiliary chain id '{}'",
            chain.id
        );
        ensure!(
            seen_chains.insert(chain.id.clone()),
            "duplicate auxiliary chain '{}'",
            chain.id
        );
        let parent = chain.parent.as_str();
        ensure!(
            canonical_pos.contains_key(parent)
                || joints.iter().any(|j: &RigJoint| j.name == parent),
            "auxiliary chain '{}' parent '{parent}' is not a canonical or earlier auxiliary joint",
            chain.id
        );
        let parent_mm = if let Some(p) = canonical_pos.get(parent) {
            *p
        } else {
            joints
                .iter()
                .find(|j| j.name.as_str() == parent)
                .unwrap()
                .rest_mm
        };
        let comp_id = chain.component.as_deref().context(format!(
            "auxiliary chain '{}' needs a source component",
            chain.id
        ))?;
        let verts = component_vertices.get(comp_id).with_context(|| {
            format!(
                "auxiliary chain '{}' component '{comp_id}' has no generated vertices",
                chain.id
            )
        })?;
        ensure!(
            !verts.is_empty(),
            "auxiliary chain '{}' component has no vertices",
            chain.id
        );
        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        let mut cx = 0.0;
        let mut cz = 0.0;
        for p in verts {
            y_min = y_min.min(p[1]);
            y_max = y_max.max(p[1]);
            cx += p[0];
            cz += p[2];
        }
        cx /= verts.len() as f64;
        cz /= verts.len() as f64;
        ensure!(
            y_max - y_min > 1.0,
            "auxiliary chain '{}' component is too thin vertically",
            chain.id
        );
        let spokes = chain.spokes.max(1);
        let mut levels = chain.levels.clone();
        ensure!(
            levels.len() >= 2,
            "auxiliary chain '{}' needs >= 2 levels",
            chain.id
        );
        ensure!(
            levels
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "auxiliary chain '{}' levels must be in 0..1",
            chain.id
        );
        levels.sort_by(|a, b| a.total_cmp(b));
        let radius_scale = chain.radius_scale.unwrap_or(1.0).max(0.05);
        let band = ((y_max - y_min) * 0.08).max(15.0);
        // Collect ring positions/spokes.
        let mut ring_positions: Vec<Vec<Vec3>> = Vec::new();
        for &t in &levels {
            let y = y_max + (y_min - y_max) * t;
            let selected: Vec<Vec3> = verts
                .iter()
                .copied()
                .filter(|p| (p[1] - y).abs() <= band)
                .collect();
            let ring_src = if selected.is_empty() {
                verts
            } else {
                &selected
            };
            let max_r = ring_src
                .iter()
                .map(|p| ((p[0] - cx).powi(2) + (p[2] - cz).powi(2)).sqrt())
                .fold(1.0_f64, f64::max);
            let mut ring = Vec::new();
            for k in 0..spokes {
                let theta = TAU * k as f64 / spokes as f64;
                let radial = max_r * radius_scale;
                ring.push([cx + theta.sin() * radial, y, cz + theta.cos() * radial]);
            }
            ring_positions.push(ring);
        }
        let mut bone_names = Vec::new();
        let root_name = format!("las_equip.{}.root", chain.id);
        let root_pos = [cx, y_max, cz];
        if spokes > 1 {
            joints.push(RigJoint {
                name: root_name.clone(),
                parent: Some(parent.to_string()),
                source: "auxiliary".into(),
                role: format!("equipment_chain_root:{}", chain.id),
                rest_mm: root_pos,
                rest_m: mul(root_pos, 0.001),
                local_translation_m: mul(sub(root_pos, parent_mm), 0.001),
                chain: Some(chain.id.clone()),
                spoke: None,
                level: None,
            });
        }
        let mut prev_per_spoke: Vec<String> = Vec::new();
        for k in 0..spokes {
            let name = format!("las_equip.{}.s{}.l0", chain.id, k);
            let pos = ring_positions[0][k as usize];
            let (pname, ppos) = if spokes > 1 {
                (root_name.clone(), root_pos)
            } else {
                (parent.to_string(), parent_mm)
            };
            joints.push(RigJoint {
                name: name.clone(),
                parent: Some(pname),
                source: "auxiliary".into(),
                role: format!("equipment_chain:{}", chain.id),
                rest_mm: pos,
                rest_m: mul(pos, 0.001),
                local_translation_m: mul(sub(pos, ppos), 0.001),
                chain: Some(chain.id.clone()),
                spoke: Some(k),
                level: Some(0),
            });
            bone_names.push(name.clone());
            prev_per_spoke.push(name);
        }
        for (li, ring) in ring_positions.iter().enumerate().skip(1) {
            for (k, &pos) in ring.iter().enumerate() {
                let k = k as u32;
                let name = format!("las_equip.{}.s{}.l{}", chain.id, k, li);
                let parent_name = prev_per_spoke[k as usize].clone();
                let parent_pos = joints
                    .iter()
                    .find(|j| j.name == parent_name)
                    .map(|j| j.rest_mm)
                    .unwrap_or(pos);
                joints.push(RigJoint {
                    name: name.clone(),
                    parent: Some(parent_name),
                    source: "auxiliary".into(),
                    role: format!("equipment_chain:{}", chain.id),
                    rest_mm: pos,
                    rest_m: mul(pos, 0.001),
                    local_translation_m: mul(sub(pos, parent_pos), 0.001),
                    chain: Some(chain.id.clone()),
                    spoke: Some(k),
                    level: Some(li as u32),
                });
                bone_names.push(name.clone());
                prev_per_spoke[k as usize] = name;
            }
        }
        outputs.push(AuxiliaryChainOutput {
            id: chain.id.clone(),
            parent: parent.to_string(),
            component: comp_id.to_string(),
            spokes,
            levels,
            bone_names,
            center_xz_mm: [cx, cz],
            y_range_mm: [y_max, y_min],
        });
    }
    let _ = recipe;
    let _ = measurements;
    Ok((joints, outputs))
}

/// Width of the inward fade at each edge of a `flexible_weighted` band.
const BAND_FADE_MM: f64 = 30.;

fn chain_weights_for_vertex(
    chain_out: &AuxiliaryChainOutput,
    joint_index: &BTreeMap<String, usize>,
    p: Vec3,
) -> Vec<(usize, f64)> {
    let [cx, cz] = chain_out.center_xz_mm;
    let [y_top, y_bot] = chain_out.y_range_mm;
    let span = (y_top - y_bot).max(1e-6);
    let t = ((y_top - p[1]) / span).clamp(0.0, 1.0);
    let theta = radial_angle(p[0] - cx, p[2] - cz);
    let spokes = chain_out.spokes.max(1);
    let k = ((theta / TAU * spokes as f64).round() as i64).rem_euclid(spokes as i64) as u32;
    let levels = &chain_out.levels;
    // Vertical position among level spans; level positions are evenly sampled by t levels.
    let mut out = Vec::new();
    let mut bl = None;
    for (i, &lv) in levels.iter().enumerate() {
        if lv <= t {
            bl = Some(i);
        }
    }
    let li = match bl {
        Some(i) if i >= levels.len() - 1 => levels.len() - 1,
        Some(i) => i,
        None => 0,
    };
    let name_for = |lvl: usize| format!("las_equip.{}.s{}.l{}", chain_out.id, k, lvl);
    if li >= levels.len() - 1 {
        if let Some(&idx) = joint_index.get(&name_for(levels.len() - 1)) {
            out.push((idx, 1.0));
        }
    } else {
        let t0 = levels[li];
        let t1 = levels[li + 1];
        let f = if (t1 - t0).abs() > 1e-9 {
            ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        for (lvl, w) in [(li, 1.0 - f), (li + 1, f)] {
            if let Some(&idx) = joint_index.get(&name_for(lvl)) {
                out.push((idx, w));
            }
        }
    }
    // Blend toward the canonical parent near the top/waist.
    if let Some(&pidx) = joint_index.get(&chain_out.parent) {
        let blend = (1.0 - t / levels[0].max(1e-6)).clamp(0.0, 1.0) * 0.55;
        if blend > 1e-4 {
            for (_, w) in &mut out {
                *w *= 1.0 - blend;
            }
            out.push((pidx, blend));
        }
    }
    out
}

fn normalize_top4(mut entries: Vec<(usize, f64)>) -> ([u16; 4], [f32; 4]) {
    let mut merged: BTreeMap<usize, f64> = BTreeMap::new();
    for (idx, w) in entries.drain(..) {
        if w.is_finite() && w > 0.0 {
            *merged.entry(idx).or_default() += w;
        }
    }
    let mut v: Vec<(usize, f64)> = merged.into_iter().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(4);
    let sum: f64 = v.iter().map(|(_, w)| *w).sum();
    let mut joints = [0u16; 4];
    let mut weights = [0.0f32; 4];
    if sum > 1e-12 {
        for (k, (idx, w)) in v.iter().enumerate() {
            joints[k] = *idx as u16;
            weights[k] = (*w / sum) as f32;
        }
        // Put residual rounding on first weight so float sum stays normalized.
        let used: f32 = weights.iter().sum();
        weights[0] += 1.0 - used;
    }
    (joints, weights)
}

fn resolve_component_rig<'a>(
    recipe: &'a ResolvedRecipe,
    comp_source: &'a ComponentRecipe,
    mirrored: bool,
) -> Option<ComponentRigSpec> {
    let mut rig = comp_source.rig.clone()?;
    if mirrored {
        if let Some(j) = rig.joint.as_mut() {
            *j = mirror_joint_name(j);
        }
        if let Some(j) = rig.driving_joint.as_mut() {
            *j = mirror_joint_name(j);
        }
        if let Some(p) = rig.pivot.as_mut() {
            p[0] = -p[0];
        }
        for r in &mut rig.deform_regions {
            if let Some(j) = r.joint.as_mut() {
                *j = mirror_joint_name(j);
            }
        }
    }
    let _ = recipe;
    Some(rig)
}

/// Build and validate the equipment rig for a generated recipe.
pub fn build_equipment_rig(
    recipe: &ResolvedRecipe,
    raw_components: &[ComponentRecipe],
    meshes: &[GeneratedMesh],
    measurements: &Measurements,
    inherited_weights: &BTreeMap<String, Vec<Vec<(String, f64)>>>,
) -> Result<Option<EquipmentRig>> {
    let Some(spec) = recipe.equipment_rig.as_ref() else {
        // Reject component rig metadata without the contract rather than silently
        // pretending it is exported rigging.
        ensure!(
            recipe.components.iter().all(|c| c.rig.is_none()),
            "component rig definitions require recipe.equipment_rig contract las_equipment_rig_v1"
        );
        return Ok(None);
    };
    ensure!(
        spec.schema_version == 1,
        "equipment_rig schema_version must be 1"
    );
    ensure!(
        spec.contract == EQUIPMENT_RIG_CONTRACT,
        "equipment_rig contract must be {EQUIPMENT_RIG_CONTRACT}"
    );
    ensure!(
        spec.base_rig == "LAS Humanoid v1",
        "equipment_rig base_rig must be LAS Humanoid v1"
    );
    let canonical_pos = canonical_positions(measurements)?;
    let mut mesh_names = BTreeSet::new();
    for gm in meshes {
        ensure!(
            mesh_names.insert(gm.name.as_str()),
            "duplicate generated mesh name '{}' prevents unambiguous skin weighting",
            gm.name
        );
    }
    let mut joints: Vec<RigJoint> = Vec::new();
    for j in LAS66_JOINTS {
        let pos = canonical_pos[j.name];
        let parent_pos = j
            .parent
            .and_then(|p| canonical_pos.get(p))
            .copied()
            .unwrap_or([0.0; 3]);
        joints.push(RigJoint {
            name: j.name.to_string(),
            parent: j.parent.map(str::to_string),
            source: "canonical_las66".into(),
            role: j.role.to_string(),
            rest_mm: pos,
            rest_m: mul(pos, 0.001),
            local_translation_m: mul(sub(pos, parent_pos), 0.001),
            chain: None,
            spoke: None,
            level: None,
        });
    }
    let canonical_count = joints.len();
    let component_vertices = component_vertex_positions(meshes);
    let (aux_joints, chain_outputs) = build_auxiliary_chains(
        recipe,
        spec,
        measurements,
        &canonical_pos,
        &component_vertices,
    )?;
    for aj in aux_joints {
        ensure!(
            aj.name.starts_with("las_equip."),
            "auxiliary joint '{}' must be namespaced with las_equip.",
            aj.name
        );
        ensure!(
            !joints.iter().any(|j| j.name == aj.name),
            "duplicate joint '{}'",
            aj.name
        );
        joints.push(aj);
    }
    let follows = |name: &str| {
        raw_components.iter().any(|c| {
            c.rig
                .as_ref()
                .and_then(|r| r.joint.as_deref())
                .is_some_and(|j| j == name || (c.mirror.is_some() && mirror_joint_name(j) == name))
        })
    };
    for p in EQUIPMENT_PIVOTS.iter().filter(|p| follows(p.name)) {
        let rest = canonical_pos[p.driver];
        joints.push(RigJoint {
            name: p.name.into(),
            parent: Some(p.base.into()),
            source: "equipment_pivot".into(),
            role: format!("follows:{}", p.driver),
            rest_mm: rest,
            rest_m: mul(rest, 0.001),
            local_translation_m: mul(sub(rest, canonical_pos[p.base]), 0.001),
            chain: None,
            spoke: None,
            level: None,
        });
    }
    // Resolve declared attachment sockets against canonical joints and measured
    // socket records (e.g. socket_grip.R); these are metadata for equipment
    // placement/verification and do not alter the deform skeleton.
    let mut attachment_sockets = Vec::new();
    let mut seen_socket_ids = BTreeSet::new();
    for sock in &spec.attachment_sockets {
        ensure!(
            !sock.id.is_empty()
                && sock
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "invalid attachment socket id '{}'",
            sock.id
        );
        ensure!(
            seen_socket_ids.insert(sock.id.clone()),
            "duplicate attachment socket '{}'",
            sock.id
        );
        let joint_pos = canonical_pos.get(&sock.joint).copied().with_context(|| {
            format!(
                "attachment socket '{}' references unknown joint '{}'",
                sock.id, sock.joint
            )
        })?;
        let mut rest = joint_pos;
        let mut axes = None;
        if let Some(socket_name) = sock.socket.as_deref() {
            let measured = measurements.sockets.get(socket_name).with_context(|| {
                format!(
                    "attachment socket '{}' references measurement socket '{socket_name}' absent from selected character measurements",
                    sock.id
                )
            })?;
            ensure!(
                measured.parent == sock.joint,
                "attachment socket '{}' joint '{}' does not match measured socket '{socket_name}' parent '{}'",
                sock.id,
                sock.joint,
                measured.parent
            );
            rest = measured.position_mm;
            if measured.axes.iter().any(|a| a.iter().any(|v| *v != 0.0)) {
                axes = Some(measured.axes);
            }
        }
        attachment_sockets.push(AttachmentSocketOutput {
            id: sock.id.clone(),
            joint: sock.joint.clone(),
            socket: sock.socket.clone(),
            rest_mm: rest,
            local_translation_mm: sub(rest, joint_pos),
            axes,
            notes: sock.notes.clone(),
        });
    }
    // Validate parent references and compute world rest matrices/inverse binds.
    let mut index_by_name = BTreeMap::new();
    for (i, j) in joints.iter().enumerate() {
        index_by_name.insert(j.name.clone(), i);
    }
    let mut world_mats = vec![mat4_identity(); joints.len()];
    for (i, j) in joints.iter().enumerate() {
        ensure!(
            j.rest_mm.iter().all(|v| v.is_finite()),
            "non-finite rest transform on '{}'",
            j.name
        );
        let mut m = mat4_translation(j.local_translation_m);
        if let Some(par) = &j.parent {
            let pidx = *index_by_name
                .get(par)
                .with_context(|| format!("joint '{}' references unknown parent '{par}'", j.name))?;
            ensure!(
                pidx < i,
                "joint '{}' parent '{par}' must precede it (acyclic order)",
                j.name
            );
            m = mat4_mul(world_mats[pidx], m);
        }
        world_mats[i] = m;
    }
    let mut inverse_binds = Vec::with_capacity(joints.len());
    for (i, m) in world_mats.iter().enumerate() {
        let inv = mat4_inverse_rigid(*m);
        let check = mat4_mul(*m, inv);
        for (r, row) in check.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                ensure!(
                    (*value - if r == c { 1.0 } else { 0.0 }).abs() < 1e-6,
                    "inverse bind check failed for joint '{}'",
                    joints[i].name
                );
            }
        }
        inverse_binds.push(mat4_col_major(inv));
    }
    // Component rig validation and weight generation. Component rig metadata is
    // recorded once per component while weights are recorded per generated mesh.
    let mut component_rigs: Vec<ComponentRigOutput> = Vec::new();
    let mut component_rig_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut component_weight_totals: BTreeMap<String, (usize, usize, f64, f64)> = BTreeMap::new();
    let mut mesh_weights = BTreeMap::new();
    for gm in meshes {
        let comp_id = &gm.component_id;
        let source_idx = raw_components
            .iter()
            .position(|c| c.id == *comp_id)
            .or_else(|| {
                raw_components
                    .iter()
                    .position(|c| c.mirror.as_ref().is_some_and(|m| m.as_id == *comp_id))
            })
            .with_context(|| format!("component '{comp_id}' missing from resolved recipe"))?;
        let mirrored = raw_components[source_idx].id != *comp_id;
        let comp = &raw_components[source_idx];
        let rig_spec = resolve_component_rig(recipe, comp, mirrored)
            .or_else(|| {
                if inherited_weights.contains_key(&gm.name) {
                    Some(ComponentRigSpec {
                        mode: "inherited_body_weights".into(),
                        ..Default::default()
                    })
                } else {
                    comp.anchor
                        .as_ref()
                        .and_then(|a| a.joint.as_ref())
                        .map(|joint| ComponentRigSpec {
                            mode: "rigid_single_joint".into(),
                            joint: Some(if mirrored {
                                mirror_joint_name(joint)
                            } else {
                                joint.clone()
                            }),
                            driving_joint: Some(if mirrored {
                                mirror_joint_name(joint)
                            } else {
                                joint.clone()
                            }),
                            ..Default::default()
                        })
                }
            })
            .with_context(|| {
                format!("component '{comp_id}' has no rig definition and no anchor joint fallback")
            })?;
        let mode = rig_spec.mode.as_str();
        ensure!(
            matches!(
                mode,
                "rigid_single_joint"
                    | "articulated_rigid"
                    | "flexible_weighted"
                    | "auxiliary_chain"
                    | "inherited_body_weights"
            ),
            "component '{comp_id}' unsupported rig mode '{mode}'"
        );
        let mut active_chains = rig_spec.chains.clone();
        if mode == "auxiliary_chain" && active_chains.is_empty() {
            for c in recipe.components.iter() {
                if c.id == comp.id && c.rig.as_ref().is_some_and(|r| !r.chains.is_empty()) {
                    active_chains = c.rig.as_ref().unwrap().chains.clone();
                }
            }
        }
        if mode == "auxiliary_chain" {
            ensure!(
                !active_chains.is_empty(),
                "component '{comp_id}' auxiliary_chain mode needs chains"
            );
        }
        for ch in &active_chains {
            ensure!(
                chain_outputs.iter().any(|c| c.id == *ch),
                "component '{comp_id}' references unknown auxiliary chain '{ch}'"
            );
        }
        if let Some(joint) = rig_spec.joint.as_deref() {
            ensure!(
                index_by_name.contains_key(joint),
                "component '{comp_id}' rig joint '{joint}' not found in LAS66/equipment rig"
            );
        }
        if let Some(joint) = rig_spec.driving_joint.as_deref() {
            ensure!(
                index_by_name.contains_key(joint),
                "component '{comp_id}' driving_joint '{joint}' not found in LAS66/equipment rig"
            );
        }
        for r in &rig_spec.deform_regions {
            if let Some(j) = r.joint.as_deref() {
                ensure!(
                    index_by_name.contains_key(j),
                    "component '{comp_id}' deform_region joint '{j}' not found"
                );
            }
            if let Some(ch) = r.chain.as_deref() {
                ensure!(
                    chain_outputs.iter().any(|c| c.id == ch),
                    "component '{comp_id}' deform_region chain '{ch}' not found"
                );
            }
            ensure!(
                r.weight.is_finite() && r.weight >= 0.0,
                "component '{comp_id}' deform_region weight must be finite and >= 0"
            );
        }
        if let Some(limits) = rig_spec.rotation_limits_deg {
            ensure!(
                limits.iter().all(|v| v.is_finite()) && limits[0] <= limits[1],
                "component '{comp_id}' invalid rotation_limits_deg"
            );
        }
        if let Some(axes) = rig_spec.local_axes {
            ensure!(
                axes.iter().all(|a| a.iter().all(|v| v.is_finite())),
                "component '{comp_id}' local_axes must be finite"
            );
        }
        // For rigid/articulated plates the exported skin rotates around the
        // target joint's rest origin. An explicit pivot is therefore accepted
        // only when it coincides with that actual joint rather than pretending
        // metadata can move the pivot independently of exported skinning.
        if matches!(mode, "rigid_single_joint" | "articulated_rigid") {
            let joint_name = rig_spec
                .joint
                .as_deref()
                .or(rig_spec.driving_joint.as_deref());
            if let (Some(joint_name), Some(pivot)) = (joint_name, rig_spec.pivot) {
                if let Some(joint_pos) = measurements.joints.get(joint_name) {
                    ensure!(
                        dist(pivot, *joint_pos) <= 0.5,
                        "component '{comp_id}' pivot {:?} must coincide with rig joint '{joint_name}' rest pivot {:?} (within 0.5 mm) for actual skinning",
                        pivot,
                        joint_pos
                    );
                }
            }
        }
        let joint_index = |name: &str| index_by_name.get(name).copied();
        let mut mw = MeshWeights::default();
        mw.joints.reserve(gm.mesh.verts.len());
        mw.weights.reserve(gm.mesh.verts.len());
        let center = gm
            .mesh
            .bounds()
            .map(|b| {
                [
                    (b[0] + b[3]) * 0.5,
                    (b[1] + b[4]) * 0.5,
                    (b[2] + b[5]) * 0.5,
                ]
            })
            .unwrap_or([0.0; 3]);
        for (p_index, p) in gm.mesh.verts.iter().enumerate() {
            let entries: Vec<(usize, f64)> = match mode {
                "rigid_single_joint" | "articulated_rigid" => {
                    let jname = rig_spec
                        .joint
                        .as_deref()
                        .or(rig_spec.driving_joint.as_deref())
                        .with_context(|| {
                            format!("component '{comp_id}' rigid rig needs joint or driving_joint")
                        })?;
                    vec![(joint_index(jname).unwrap(), 1.0)]
                }
                "auxiliary_chain" => {
                    let mut acc = BTreeMap::new();
                    for ch in &active_chains {
                        let cout = chain_outputs.iter().find(|c| c.id == *ch).unwrap();
                        for (idx, w) in chain_weights_for_vertex(cout, &index_by_name, *p) {
                            *acc.entry(idx).or_insert(0.0) += w;
                        }
                    }
                    acc.into_iter().collect()
                }
                "inherited_body_weights" => {
                    let Some(entries_by_vertex) = inherited_weights.get(&gm.name) else {
                        bail!(
                            "component '{comp_id}' mesh '{}' uses inherited_body_weights but no inherited evaluated-body weights exist for this mesh",
                            gm.name
                        );
                    };
                    ensure!(
                        entries_by_vertex.len() == gm.mesh.verts.len(),
                        "component '{comp_id}' inherited weight vertex count mismatch for mesh '{}'",
                        gm.name
                    );
                    let mut acc: BTreeMap<usize, f64> = BTreeMap::new();
                    for (jname, w) in &entries_by_vertex[p_index] {
                        let idx = joint_index(jname).with_context(|| {
                            format!(
                                "component '{comp_id}' inherited body weight references unknown canonical joint '{jname}'"
                            )
                        })?;
                        *acc.entry(idx).or_insert(0.0) += *w;
                    }
                    acc.into_iter().collect()
                }
                "flexible_weighted" => {
                    let mut acc: BTreeMap<usize, f64> = BTreeMap::new();
                    for r in &rig_spec.deform_regions {
                        // Bands meet by overlapping. Fade towards each edge so
                        // the overlap blends instead of stepping.
                        let fade = |v: f64, lo: Option<f64>, hi: Option<f64>| {
                            let inside = (v - lo.unwrap_or(f64::NEG_INFINITY))
                                .min(hi.unwrap_or(f64::INFINITY) - v);
                            if inside < 0. {
                                0.
                            } else {
                                (inside / BAND_FADE_MM).clamp(1e-3, 1.)
                            }
                        };
                        let env = fade(p[1], r.y_min, r.y_max) * fade(p[0], r.x_min, r.x_max);
                        let w = r.weight * env;
                        if w <= 0.0 {
                            continue;
                        }
                        if let Some(j) = r.joint.as_deref() {
                            if let Some(idx) = joint_index(j) {
                                *acc.entry(idx).or_insert(0.0) += w;
                            }
                        }
                        if let Some(ch) = r.chain.as_deref() {
                            if let Some(cout) = chain_outputs.iter().find(|c| c.id == ch) {
                                for (idx, cw) in chain_weights_for_vertex(cout, &index_by_name, *p)
                                {
                                    *acc.entry(idx).or_insert(0.0) += w * cw;
                                }
                            }
                        }
                    }
                    for ch in &active_chains {
                        if let Some(cout) = chain_outputs.iter().find(|c| c.id == *ch) {
                            for (idx, cw) in chain_weights_for_vertex(cout, &index_by_name, *p) {
                                *acc.entry(idx).or_insert(0.0) += cw;
                            }
                        }
                    }
                    if acc.is_empty() {
                        if let Some(j) = rig_spec.joint.as_deref().and_then(&joint_index) {
                            acc.insert(j, 1.0);
                        } else {
                            bail!(
                                "component '{comp_id}' flexible_weighted vertex has no valid deform region/chain influence"
                            );
                        }
                    }
                    acc.into_iter().collect()
                }
                _ => unreachable!(),
            };
            let (j4, w4) = normalize_top4(entries);
            let sum: f64 = w4.iter().map(|w| *w as f64).sum();
            ensure!(
                (sum - 1.0).abs() < 1e-4,
                "component '{comp_id}' weights are not normalized (sum {sum})"
            );
            let influences = w4.iter().filter(|w| **w > 0.0).count();
            ensure!(
                (1..=4).contains(&influences),
                "component '{comp_id}' invalid influences {influences}"
            );
            mw.max_influences = mw.max_influences.max(influences);
            mw.weight_sum_min = if mw.weight_sum_min == 0.0 {
                sum
            } else {
                mw.weight_sum_min.min(sum)
            };
            mw.weight_sum_max = mw.weight_sum_max.max(sum);
            mw.joints.push(j4);
            mw.weights.push(w4);
        }
        let pivot = rig_spec.pivot.unwrap_or_else(|| {
            if let Some(j) = rig_spec
                .joint
                .as_deref()
                .or(rig_spec.driving_joint.as_deref())
            {
                index_by_name.get(j).map_or(center, |&i| joints[i].rest_mm)
            } else {
                center
            }
        });
        let limits = rig_spec.rotation_limits_deg.unwrap_or([-45.0, 45.0]);
        let totals =
            component_weight_totals
                .entry(comp_id.clone())
                .or_insert((0, 0, f64::INFINITY, 0.0));
        totals.0 += mw.joints.len();
        totals.1 = totals.1.max(mw.max_influences);
        totals.2 = totals.2.min(mw.weight_sum_min);
        totals.3 = totals.3.max(mw.weight_sum_max);
        if !component_rig_idx.contains_key(comp_id) {
            component_rig_idx.insert(comp_id.clone(), component_rigs.len());
            component_rigs.push(ComponentRigOutput {
                component_id: comp_id.clone(),
                mode: mode.to_string(),
                joint: rig_spec.joint.clone(),
                driving_joint: rig_spec.driving_joint.clone(),
                pivot_mm: Some(pivot),
                local_axes: rig_spec.local_axes.unwrap_or([
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                ]),
                rotation_limits_deg: limits,
                deform_regions: rig_spec.deform_regions.len(),
                chains: active_chains,
                landmarks: rig_spec.landmarks.clone(),
                overlap_band_mm: rig_spec.overlap_band_mm,
                parent_component: rig_spec.parent_component.clone(),
                weight_summary: Value::Null,
            });
        }
        mesh_weights.insert(gm.name.clone(), mw);
    }
    // Ensure every output component has a rig (including mirrored components).
    let mut seen_components: BTreeSet<String> = component_rigs
        .iter()
        .map(|c| c.component_id.clone())
        .collect();
    for raw in raw_components {
        if !seen_components.contains(&raw.id) && raw.enabled {
            // Component may have been merged into another mesh name? Every component has at least one mesh.
            let has_mesh = meshes.iter().any(|m| m.component_id == raw.id);
            if has_mesh {
                bail!("component '{}' missing rig weights", raw.id);
            }
            seen_components.remove(&raw.id);
        }
    }
    for cr in &mut component_rigs {
        if let Some(&(vertices, max_inf, wmin, wmax)) =
            component_weight_totals.get(&cr.component_id)
        {
            cr.weight_summary = serde_json::json!({
                "vertices": vertices,
                "max_influences": max_inf,
                "weight_sum_min": wmin,
                "weight_sum_max": wmax,
            });
        }
    }
    let auxiliary_joint_count = joints.len() - canonical_count;
    let mut rig = EquipmentRig {
        contract: EQUIPMENT_RIG_CONTRACT.into(),
        schema_version: 1,
        base_rig: "LAS Humanoid v1".into(),
        joints,
        canonical_joint_count: canonical_count,
        auxiliary_joint_count,
        inverse_bind_matrices: inverse_binds,
        component_rigs,
        auxiliary_chains: chain_outputs,
        attachment_sockets,
        mesh_weights,
        validation: Value::Null,
    };
    let isolated = validate_isolated_deformation(&rig, meshes)?;
    ensure!(
        isolated.failed.is_empty(),
        "isolated equipment deformation validation failed: {}",
        isolated.failed.join("; ")
    );
    let payload = serde_json::json!({
        "contract": EQUIPMENT_RIG_CONTRACT,
        "schema_version": 1,
        "base_rig": "LAS Humanoid v1",
        "canonical_joints": rig.canonical_joint_count,
        "auxiliary_joints": rig.auxiliary_joint_count,
        "components": rig.component_rigs.len(),
        "skinned_meshes": rig.mesh_weights.len(),
        "max_influences": rig.mesh_weights.values().map(|m| m.max_influences).max().unwrap_or(0),
        "weights_normalized": rig.mesh_weights.values().all(|m| (m.weight_sum_min - 1.0).abs() < 1e-4 && (m.weight_sum_max - 1.0).abs() < 1e-4),
        "rest_transforms_valid": true,
        "inverse_bind_validated": true,
        "isolated_deformation_tested": true,
        "isolated_deformation_passed": isolated.failed.is_empty(),
        "isolated_meshes_tested": isolated.tests.len(),
        "isolated_meshes_moved": isolated.tests.iter().filter(|t| t.moved_vertices > 0).count(),
        "isolated_failures": isolated.failed,
        "isolated_unexpected_component_moves": isolated.unexpected_component_moves,
        "rest_skinning_identity_max_error_mm": isolated.rest_identity_max_error_mm,
        "rigid_distance_max_error_mm": isolated.rigid_distance_max_error_mm,
        "attachment_sockets": &rig.attachment_sockets,
        "isolated_tests": isolated.tests.iter().map(|t| serde_json::json!({
            "mesh": t.mesh,
            "component": t.component,
            "mode": t.mode,
            "joint_tested": t.joint,
            "moved_vertices": t.moved_vertices,
            "max_displacement_mm": t.max_displacement_mm,
            "rigid_distance_error_mm": t.rigid_distance_error_mm,
            "isolation_violations": t.isolation_violations,
        })).collect::<Vec<_>>(),
        "notes": "Actual exported equipment skinning. Rest transforms, inverse binds and weights validated; each generated mesh was posed by rotating an influencing canonical/auxiliary joint 20 degrees and checked for movement, rigid distance preservation and non-influence on unrelated components. This is an isolated rest-pose diagnostic and does not imply runtime animation or cloth-solver compatibility.",
    });
    rig.validation = payload;
    Ok(Some(rig))
}

struct IsolatedTest {
    mesh: String,
    component: String,
    mode: String,
    joint: String,
    moved_vertices: usize,
    max_displacement_mm: f64,
    rigid_distance_error_mm: f64,
    isolation_violations: usize,
}

struct IsolatedSummary {
    tests: Vec<IsolatedTest>,
    failed: Vec<String>,
    unexpected_component_moves: usize,
    rest_identity_max_error_mm: f64,
    rigid_distance_max_error_mm: f64,
}

fn subtree_joint_indices(rig: &EquipmentRig, target: usize) -> BTreeSet<usize> {
    let mut idx = BTreeMap::new();
    for (i, j) in rig.joints.iter().enumerate() {
        idx.insert(j.name.as_str(), i);
    }
    let mut set = BTreeSet::from([target]);
    loop {
        let before = set.len();
        for (i, j) in rig.joints.iter().enumerate() {
            if set.contains(&i) {
                continue;
            }
            if let Some(parent) = j.parent.as_deref() {
                if let Some(&pi) = idx.get(parent) {
                    if set.contains(&pi) {
                        set.insert(i);
                    }
                }
            }
        }
        if set.len() == before {
            break;
        }
    }
    set
}

fn validate_isolated_deformation(
    rig: &EquipmentRig,
    meshes: &[GeneratedMesh],
) -> Result<IsolatedSummary> {
    let rest = rest_world_matrices(rig);
    let mut failed = Vec::new();
    let mut tests = Vec::new();
    let mut rest_identity_max_error_mm = 0.0_f64;
    let mut rigid_distance_max_error_mm = 0.0_f64;
    let mut unexpected_component_moves = 0usize;
    let joint_idx: BTreeMap<&str, usize> = rig
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| (j.name.as_str(), i))
        .collect();
    for cr in &rig.component_rigs {
        let cr_meshes: Vec<&GeneratedMesh> = meshes
            .iter()
            .filter(|m| m.component_id == cr.component_id)
            .collect();
        for gm in cr_meshes {
            let mw = rig.mesh_weights.get(&gm.name).with_context(|| {
                format!("isolated rig validation: missing weights for '{}'", gm.name)
            })?;
            let rest_pts = deform_points(rig, &gm.name, &gm.mesh.verts, &rest)?;
            for (a, b) in gm.mesh.verts.iter().zip(rest_pts.iter()) {
                rest_identity_max_error_mm = rest_identity_max_error_mm.max(dist(*a, *b));
            }
            // Pick an influencing joint to test. Auxiliary-chain components use
            // their strongest auxiliary joint; others use their declared joint
            // or the strongest influencing canonical joint.
            let mut totals: BTreeMap<usize, f64> = BTreeMap::new();
            let sample_n = mw.joints.len().min(256);
            for vi in 0..sample_n {
                for k in 0..4 {
                    let w = mw.weights[vi][k] as f64;
                    if w > 0.0 {
                        *totals.entry(mw.joints[vi][k] as usize).or_default() += w;
                    }
                }
            }
            let preferred = if cr.mode == "auxiliary_chain" {
                let aux: BTreeMap<usize, f64> = totals
                    .iter()
                    .filter(|(i, _)| rig.joints[**i].source == "auxiliary")
                    .map(|(i, w)| (*i, *w))
                    .collect();
                if aux.is_empty() { totals.clone() } else { aux }
            } else if let Some(name) = cr
                .joint
                .as_deref()
                .or(cr.driving_joint.as_deref())
                .and_then(|n| joint_idx.get(n).copied())
            {
                BTreeMap::from([(name, 1.0)])
            } else {
                totals.clone()
            };
            let Some((target_idx, _)) = preferred
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
            else {
                failed.push(format!("{}: no influencing joint found", gm.name));
                continue;
            };
            let target_idx = *target_idx;
            let target_name = rig.joints[target_idx].name.clone();
            let posed = posed_world_matrices(rig, &target_name, [1.0, 0.0, 0.0], 20.0)?;
            let posed_pts = deform_points(rig, &gm.name, &gm.mesh.verts, &posed)?;
            let mut moved_vertices = 0usize;
            let mut max_displacement_mm = 0.0_f64;
            for (a, b) in gm.mesh.verts.iter().zip(posed_pts.iter()) {
                let d = dist(*a, *b);
                if d > 1e-4 {
                    moved_vertices += 1;
                }
                max_displacement_mm = max_displacement_mm.max(d);
            }
            if moved_vertices == 0 {
                failed.push(format!(
                    "{}: rotating influencing joint '{}' did not move mesh",
                    gm.name, target_name
                ));
            }
            let mut rigid_err = 0.0_f64;
            if matches!(cr.mode.as_str(), "rigid_single_joint" | "articulated_rigid") {
                let n = gm.mesh.verts.len().min(24);
                for i in 0..n {
                    for j in (i + 1)..n {
                        let d0 = dist(gm.mesh.verts[i], gm.mesh.verts[j]);
                        let d1 = dist(posed_pts[i], posed_pts[j]);
                        rigid_err = rigid_err.max((d0 - d1).abs());
                    }
                }
                rigid_distance_max_error_mm = rigid_distance_max_error_mm.max(rigid_err);
                if rigid_err > 1e-3 {
                    failed.push(format!(
                        "{}: rigid component distance error {:.6} mm",
                        gm.name, rigid_err
                    ));
                }
            }
            // Rotation must not move meshes weighted exclusively to joints
            // outside the tested joint's subtree.
            let affected = subtree_joint_indices(rig, target_idx);
            let mut isolation_violations = 0usize;
            for other in meshes {
                if other.name == gm.name {
                    continue;
                }
                let omw = &rig.mesh_weights[&other.name];
                let references = (0..omw.joints.len()).any(|vi| {
                    (0..4).any(|k| {
                        omw.weights[vi][k] > 0.0 && affected.contains(&(omw.joints[vi][k] as usize))
                    })
                });
                if references {
                    continue;
                }
                for (vi, vert) in other
                    .mesh
                    .verts
                    .iter()
                    .enumerate()
                    .take(omw.joints.len().min(8))
                {
                    let rest_v = deform_vertex(rig, omw, vi, *vert, &rest);
                    let posed_v = deform_vertex(rig, omw, vi, *vert, &posed);
                    if dist(rest_v, posed_v) > 1e-4 {
                        isolation_violations += 1;
                        unexpected_component_moves += 1;
                    }
                }
            }
            if isolation_violations > 0 {
                failed.push(format!(
                    "{}: rotating '{}' moved vertices on {} unrelated mesh samples",
                    gm.name, target_name, isolation_violations
                ));
            }
            tests.push(IsolatedTest {
                mesh: gm.name.clone(),
                component: gm.component_id.clone(),
                mode: cr.mode.clone(),
                joint: target_name,
                moved_vertices,
                max_displacement_mm,
                rigid_distance_error_mm: rigid_err,
                isolation_violations,
            });
        }
    }
    if rest_identity_max_error_mm > 1e-3 {
        failed.push(format!(
            "rest-pose skinning is not identity (max error {:.6} mm)",
            rest_identity_max_error_mm
        ));
    }
    Ok(IsolatedSummary {
        tests,
        failed,
        unexpected_component_moves,
        rest_identity_max_error_mm,
        rigid_distance_max_error_mm,
    })
}

/// Rest-pose world matrices for a rig.
pub fn rest_world_matrices(rig: &EquipmentRig) -> Vec<[[f64; 4]; 4]> {
    let mut mats = Vec::with_capacity(rig.joints.len());
    let mut idx = BTreeMap::new();
    for (i, j) in rig.joints.iter().enumerate() {
        idx.insert(j.name.clone(), i);
        let mut m = mat4_translation(j.local_translation_m);
        if let Some(par) = &j.parent {
            if let Some(&pi) = idx.get(par) {
                m = mat4_mul(mats[pi], m);
            }
        }
        mats.push(m);
    }
    mats
}

/// Apply a simple local-axis rotation (degrees) to one joint and return posed
/// world matrices for isolated equipment deformation tests/demos.
pub fn posed_world_matrices(
    rig: &EquipmentRig,
    joint_name: &str,
    axis: Vec3,
    angle_deg: f64,
) -> Result<Vec<[[f64; 4]; 4]>> {
    let idx: BTreeMap<String, usize> = rig
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| (j.name.clone(), i))
        .collect();
    let target = *idx
        .get(joint_name)
        .with_context(|| format!("pose joint '{joint_name}' not found"))?;
    let axis = unit(axis);
    let (s, c) = (rad(angle_deg).sin(), rad(angle_deg).cos());
    let t = 1.0 - c;
    let (x, y, z) = (axis[0], axis[1], axis[2]);
    let r = [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ];
    let rot4 = [
        [r[0][0], r[0][1], r[0][2], 0.0],
        [r[1][0], r[1][1], r[1][2], 0.0],
        [r[2][0], r[2][1], r[2][2], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut mats = Vec::with_capacity(rig.joints.len());
    let mut idx_by_name = BTreeMap::new();
    for (i, j) in rig.joints.iter().enumerate() {
        idx_by_name.insert(j.name.clone(), i);
        let local = mat4_translation(j.local_translation_m);
        let local = if i == target {
            mat4_mul(local, rot4)
        } else {
            local
        };
        let m = if let Some(par) = &j.parent {
            mat4_mul(mats[*idx_by_name.get(par).unwrap()], local)
        } else {
            local
        };
        mats.push(m);
    }
    Ok(mats)
}

fn deform_vertex(
    rig: &EquipmentRig,
    mw: &MeshWeights,
    vi: usize,
    p: Vec3,
    posed_world: &[[[f64; 4]; 4]],
) -> Vec3 {
    let p_m = mul(p, 0.001);
    let mut acc = [0.0; 3];
    for k in 0..4 {
        let w = mw.weights[vi][k] as f64;
        if w <= 0.0 {
            continue;
        }
        let j = mw.joints[vi][k] as usize;
        let ib = rig.inverse_bind_matrices[j];
        // inverse bind stored column-major; transpose to row-major.
        let ibm = [
            [ib[0], ib[4], ib[8], ib[12]],
            [ib[1], ib[5], ib[9], ib[13]],
            [ib[2], ib[6], ib[10], ib[14]],
            [ib[3], ib[7], ib[11], ib[15]],
        ];
        let local = mat4_transform_point(ibm, p_m);
        let posed = mat4_transform_point(posed_world[j], local);
        for d in 0..3 {
            acc[d] += posed[d] * w;
        }
    }
    mul(acc, 1000.0)
}

/// Skin one generated mesh with posed joint world matrices and rest inverse binds.
pub fn deform_points(
    rig: &EquipmentRig,
    mesh_name: &str,
    rest_verts: &[Vec3],
    posed_world: &[[[f64; 4]; 4]],
) -> Result<Vec<Vec3>> {
    let mw = rig
        .mesh_weights
        .get(mesh_name)
        .with_context(|| format!("no rig weights for mesh '{mesh_name}'"))?;
    ensure!(
        mw.joints.len() == rest_verts.len(),
        "rig weight vertex count mismatch for '{mesh_name}'"
    );
    let mut out = Vec::with_capacity(rest_verts.len());
    for (vi, p) in rest_verts.iter().enumerate() {
        out.push(deform_vertex(rig, mw, vi, *p, posed_world));
    }
    Ok(out)
}

/// Compact rigging payload for browser overlays and JSON APIs.
pub fn preview_json(rig: &EquipmentRig) -> serde_json::Value {
    let weights_summary: BTreeMap<String, serde_json::Value> = rig
        .mesh_weights
        .iter()
        .map(|(name, mw)| {
            (
                name.clone(),
                serde_json::json!({
                    "vertices": mw.joints.len(),
                    "max_influences": mw.max_influences,
                    "weight_sum_min": mw.weight_sum_min,
                    "weight_sum_max": mw.weight_sum_max,
                    "dominant_joints": mw.joints.iter().map(|j| j[0]).collect::<Vec<_>>(),
                    "influence_counts": mw.weights.iter().map(|w| w.iter().filter(|x| **x > 0.0).count() as u8).collect::<Vec<_>>(),
                }),
            )
        })
        .collect();
    serde_json::json!({
        "contract": rig.contract,
        "schema_version": rig.schema_version,
        "base_rig": rig.base_rig,
        "canonical_joint_count": rig.canonical_joint_count,
        "auxiliary_joint_count": rig.auxiliary_joint_count,
        "joints": rig.joints.iter().map(|j| serde_json::json!({
            "name": j.name,
            "parent": j.parent,
            "source": j.source,
            "role": j.role,
            "rest_m": j.rest_m,
            "chain": j.chain,
            "spoke": j.spoke,
            "level": j.level,
        })).collect::<Vec<_>>(),
        "component_rigs": rig.component_rigs,
        "auxiliary_chains": rig.auxiliary_chains,
        "attachment_sockets": &rig.attachment_sockets,
        "mesh_weights": weights_summary,
        "validation": rig.validation,
    })
}
