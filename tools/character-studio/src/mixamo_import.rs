//! Automatic Mixamo binary-FBX animation import + retargeting to the canonical
//! LAS Humanoid v1 66-joint rig.
//!
//! The raw FBX is never rewritten. We parse its armature rest transforms and
//! animation curves in Rust, extract canonical world-space pose rotations, and
//! solve target local pose deltas relative to the canonical rig's rest-local
//! frames. This works for both the owner-rigged A-pose reference FBX and stock
//! Mixamo humanoid downloads (T-pose rest, with or without skin).

use crate::animation::{
    ANIMATION_SCHEMA_VERSION, AnimationClip, AnimationFrame, AnimationVariant, ClipPoseEntry,
};
use crate::fbx::{FbxNode, FbxProp, parse_binary_fbx};
use crate::rig::{Rig, RigJoint};
use anyhow::{Context, Result, anyhow, bail, ensure};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const FBX_KTIME_SECONDS: f64 = 1.0 / 46_186_158_000.0;
const MAX_IMPORT_FRAMES: usize = 4000;
const MAX_SOURCE_BONES: usize = 512;
const NON_HIPS_TRANSLATION_TOLERANCE_M: f64 = 1e-4;

#[derive(Clone, Debug)]
struct Curve {
    times: Vec<i64>,
    values: Vec<f64>,
    default: f64,
}

impl Curve {
    fn eval(&self, tick: i64) -> f64 {
        if self.times.is_empty() {
            return self.default;
        }
        if tick <= self.times[0] {
            return self.values[0];
        }
        if tick >= *self.times.last().unwrap() {
            return *self.values.last().unwrap();
        }
        let mut lo = 0usize;
        let mut hi = self.times.len() - 1;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if self.times[mid] <= tick {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let t0 = self.times[lo];
        let t1 = self.times[hi];
        if tick == t0 {
            return self.values[lo];
        }
        if tick == t1 {
            return self.values[hi];
        }
        let f = if t1 > t0 {
            (tick - t0) as f64 / (t1 - t0) as f64
        } else {
            0.0
        };
        self.values[lo] + (self.values[hi] - self.values[lo]) * f
    }
}

#[derive(Clone, Debug, Default)]
struct AnimCurveNode {
    defaults: [f64; 3],
    curves: [Option<Curve>; 3],
}

#[derive(Clone, Debug)]
struct RawModel {
    name: String,
    parent_uid: Option<i64>,
    bone_like: bool,
    translation: [f64; 3],
    rotation_deg: [f64; 3],
    pre_rotation_deg: [f64; 3],
    acns: HashMap<String, AnimCurveNode>,
}

#[derive(Clone, Debug)]
pub struct MixamoFbxSkeleton {
    pub action_name: String,
    pub fps: f64,
    pub timestamps: Vec<f64>,
    pub bone_names: Vec<String>,
    pub parent_indices: Vec<i32>,
    pub rest_local: Vec<DMat4>,
    pub rest_world: Vec<DMat4>,
    pub pose_world_rot: Vec<Vec<DQuat>>,
    pub pose_hips_world: Vec<DVec3>,
    pub rest_hips_world: DVec3,
    pub static_leaf_markers: Vec<String>,
    pub animated_bone_count: usize,
    pub source_bone_count: usize,
    pub max_non_hips_translation_m: f64,
    pub max_scale_deviation: f64,
    pub keyframes_per_channel: usize,
    pub frame_start: i64,
    pub frame_end: i64,
}

fn clean_name(raw: &str) -> String {
    raw.split('\u{0}').next().unwrap_or(raw).to_string()
}

fn prop_map(node: &FbxNode) -> Result<HashMap<String, Vec<FbxProp>>> {
    let mut out = HashMap::new();
    if let Some(p70) = node.child("Properties70") {
        for p in p70.children_named("P") {
            let Some(key) = p.props.first().and_then(FbxProp::as_str) else {
                continue;
            };
            if p.props.len() < 4 {
                continue;
            }
            out.insert(key.to_string(), p.props[4..].to_vec());
        }
    }
    Ok(out)
}

fn vec3_prop(
    map: &HashMap<String, Vec<FbxProp>>,
    key: &str,
    default: [f64; 3],
) -> Result<[f64; 3]> {
    let Some(values) = map.get(key) else {
        return Ok(default);
    };
    ensure!(
        values.len() >= 3,
        "FBX property '{key}' has fewer than 3 values"
    );
    let mut out = [0.0; 3];
    for i in 0..3 {
        let v = values[i]
            .as_f64()
            .ok_or_else(|| anyhow!("FBX property '{key}' is not numeric"))?;
        ensure!(v.is_finite(), "FBX property '{key}' is non-finite");
        out[i] = v;
    }
    Ok(out)
}

fn scalar_prop_f64(map: &HashMap<String, Vec<FbxProp>>, key: &str, default: f64) -> Result<f64> {
    let Some(values) = map.get(key) else {
        return Ok(default);
    };
    let v = values
        .first()
        .and_then(FbxProp::as_f64)
        .ok_or_else(|| anyhow!("FBX property '{key}' is not numeric"))?;
    ensure!(v.is_finite(), "FBX property '{key}' is non-finite");
    Ok(v)
}

fn euler_xyz_quat(deg: [f64; 3]) -> DQuat {
    let x = deg[0].to_radians();
    let y = deg[1].to_radians();
    let z = deg[2].to_radians();
    // Matches Blender/FBX Euler XYZ: Rz * Ry * Rx.
    (DQuat::from_rotation_z(z) * DQuat::from_rotation_y(y) * DQuat::from_rotation_x(x)).normalize()
}

fn canonical_basis() -> (DMat3, DMat3) {
    // Raw Mixamo armature space (X right, Y up, Z forward) -> canonical LAS
    // (+X anatomical right, +Y forward, +Z up): (-x, z, y).
    let s = DMat3::from_cols(
        DVec3::new(-1.0, 0.0, 0.0),
        DVec3::new(0.0, 0.0, 1.0),
        DVec3::new(0.0, 1.0, 0.0),
    );
    (s, s.transpose())
}

fn source_local(translation_raw: [f64; 3], rotation_raw: DQuat, unit_to_m: f64) -> DMat4 {
    // Blender/FBX bone-local rotation is kept in the armature frame; only
    // translation units change from source cm to metres. World transforms are
    // converted to canonical LAS by left-multiplying with `canonical_basis`.
    let t = DVec3::from_array(translation_raw) * unit_to_m;
    DMat4::from_rotation_translation(rotation_raw.normalize(), t)
}

fn canonical_world_quat(q_raw: DQuat, s0: DMat3) -> DQuat {
    DQuat::from_mat3(&(s0 * DMat3::from_quat(q_raw.normalize()))).normalize()
}

fn parse_curve(node: &FbxNode) -> Result<Curve> {
    let times = node
        .child("KeyTime")
        .and_then(|n| n.props.first())
        .and_then(FbxProp::as_i64_slice)
        .ok_or_else(|| anyhow!("FBX AnimationCurve is missing KeyTime"))?
        .to_vec();
    let values = if let Some(n) = node.child("KeyValueFloat") {
        n.props
            .first()
            .and_then(FbxProp::as_f64_values)
            .ok_or_else(|| anyhow!("invalid FBX KeyValueFloat"))?
    } else if let Some(n) = node.child("KeyValueDouble") {
        n.props
            .first()
            .and_then(FbxProp::as_f64_values)
            .ok_or_else(|| anyhow!("invalid FBX KeyValueDouble"))?
    } else {
        bail!("FBX AnimationCurve is missing KeyValueFloat/KeyValueDouble");
    };
    ensure!(!times.is_empty(), "FBX AnimationCurve has no keyframes");
    ensure!(
        times.len() == values.len(),
        "FBX AnimationCurve key count mismatch ({} times, {} values)",
        times.len(),
        values.len()
    );
    ensure!(
        values.iter().all(|v| v.is_finite()),
        "FBX AnimationCurve contains non-finite key values"
    );
    for pair in times.windows(2) {
        ensure!(
            pair[1] > pair[0],
            "FBX AnimationCurve key times are not strictly increasing"
        );
    }
    let default = node
        .child("Default")
        .and_then(|n| n.props.first())
        .and_then(FbxProp::as_f64)
        .unwrap_or(0.0);
    ensure!(
        default.is_finite(),
        "FBX AnimationCurve default is non-finite"
    );
    Ok(Curve {
        times,
        values,
        default,
    })
}

fn parse_model_props(node: &FbxNode, name: &str) -> Result<([f64; 3], [f64; 3], [f64; 3])> {
    let map = prop_map(node)?;
    let translation = vec3_prop(&map, "Lcl Translation", [0.0; 3])?;
    let rotation = vec3_prop(&map, "Lcl Rotation", [0.0; 3])?;
    let pre = vec3_prop(&map, "PreRotation", [0.0; 3])?;
    if let Some(vals) = map.get("Lcl Scaling") {
        ensure!(
            vals.len() >= 3,
            "FBX Lcl Scaling on {name} has fewer than 3 values"
        );
        for val in vals.iter().take(3) {
            let v = val.as_f64().unwrap_or(f64::NAN);
            ensure!(
                v.is_finite() && (v - 1.0).abs() < 1e-5,
                "FBX source bone '{name}' has unsupported non-unit scale {v}"
            );
        }
    }
    if map.contains_key("RotationOrder") {
        let order = scalar_prop_f64(&map, "RotationOrder", 0.0)?;
        ensure!(
            order.round() as i64 == 0,
            "FBX source bone '{name}' uses unsupported rotation order {order} (only XYZ is supported)"
        );
    }
    for (key, default) in [
        ("PostRotation", [0.0; 3]),
        ("RotationOffset", [0.0; 3]),
        ("RotationPivot", [0.0; 3]),
        ("ScalingOffset", [0.0; 3]),
        ("ScalingPivot", [0.0; 3]),
        ("GeometricTranslation", [0.0; 3]),
        ("GeometricRotation", [0.0; 3]),
    ] {
        let v = vec3_prop(&map, key, default)?;
        ensure!(
            v.iter().all(|x| x.abs() < 1e-7),
            "FBX source bone '{name}' has unsupported non-zero {key}"
        );
    }
    let gscale = vec3_prop(&map, "GeometricScaling", [1.0; 3])?;
    ensure!(
        gscale.iter().all(|x| (x - 1.0).abs() < 1e-7),
        "FBX source bone '{name}' has unsupported GeometricScaling"
    );
    Ok((translation, rotation, pre))
}

/// Parse a Mixamo binary FBX into canonical source-space skeleton animation.
pub fn extract_mixamo_fbx(bytes: &[u8]) -> Result<MixamoFbxSkeleton> {
    let top = parse_binary_fbx(bytes)?;
    let objects = top
        .iter()
        .find(|n| n.name == "Objects")
        .ok_or_else(|| anyhow!("FBX has no Objects node"))?;
    let connections = top
        .iter()
        .find(|n| n.name == "Connections")
        .ok_or_else(|| anyhow!("FBX has no Connections node"))?;

    let mut global = top
        .iter()
        .find(|n| n.name == "GlobalSettings")
        .ok_or_else(|| anyhow!("FBX has no GlobalSettings node"))?;
    let gmap = prop_map(global)?;
    let up_axis = scalar_prop_f64(&gmap, "UpAxis", 1.0)?;
    let up_sign = scalar_prop_f64(&gmap, "UpAxisSign", 1.0)?;
    let front_axis = scalar_prop_f64(&gmap, "FrontAxis", 2.0)?;
    let front_sign = scalar_prop_f64(&gmap, "FrontAxisSign", 1.0)?;
    let coord_axis = scalar_prop_f64(&gmap, "CoordAxis", 0.0)?;
    let coord_sign = scalar_prop_f64(&gmap, "CoordAxisSign", 1.0)?;
    ensure!(
        up_axis.round() as i64 == 1
            && up_sign.round() as i64 == 1
            && front_axis.round() as i64 == 2
            && front_sign.round() as i64 == 1
            && coord_axis.round() as i64 == 0
            && coord_sign.round() as i64 == 1,
        "unsupported FBX axis layout (expected standard Mixamo Y-up, +Z front, +X right)"
    );
    let unit_scale = scalar_prop_f64(&gmap, "UnitScaleFactor", 1.0)?;
    ensure!(
        unit_scale > 0.0 && unit_scale.is_finite() && (unit_scale - 1.0).abs() < 1e-5,
        "unsupported FBX UnitScaleFactor {unit_scale} (expected Mixamo cm units, value 1.0)"
    );
    let unit_to_m = unit_scale * 0.01;
    let (s0, _s0t) = canonical_basis();
    let _ = &mut global;

    // Connections: OO hierarchy and OP property links (curve nodes -> models,
    // curves -> curve nodes).
    let mut model_oo = HashMap::<i64, Vec<i64>>::new();
    let mut acn_targets = Vec::<(i64, i64, String)>::new();
    let mut curve_targets = Vec::<(i64, i64, String)>::new();
    for c in &connections.children {
        let kind = c.props.first().and_then(FbxProp::as_str).unwrap_or("");
        let (Some(src), Some(dst)) = (
            c.props.get(1).and_then(FbxProp::as_i64),
            c.props.get(2).and_then(FbxProp::as_i64),
        ) else {
            continue;
        };
        match kind {
            "OO" => {
                model_oo.entry(src).or_default().push(dst);
            }
            "OP" => {
                let prop = c
                    .props
                    .get(3)
                    .and_then(FbxProp::as_str)
                    .unwrap_or("")
                    .to_string();
                if prop.starts_with("d|") {
                    curve_targets.push((src, dst, prop));
                } else if !prop.is_empty() {
                    acn_targets.push((src, dst, prop));
                }
            }
            _ => {}
        }
    }

    // Animation stack name (Mixamo exports one stack/layer).
    let action_name = objects
        .children_named("AnimationStack")
        .next()
        .and_then(|n| n.props.get(1))
        .and_then(FbxProp::as_str)
        .map(clean_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "mixamo.com".to_string());

    // Curves.
    let mut curves = HashMap::<i64, Curve>::new();
    for node in objects.children_named("AnimationCurve") {
        let Some(uid) = node.props.first().and_then(FbxProp::as_i64) else {
            continue;
        };
        curves.insert(uid, parse_curve(node)?);
    }

    // Animation curve nodes.
    let mut acns = HashMap::<i64, AnimCurveNode>::new();
    for node in objects.children_named("AnimationCurveNode") {
        let Some(uid) = node.props.first().and_then(FbxProp::as_i64) else {
            continue;
        };
        let map = prop_map(node)?;
        let mut acn = AnimCurveNode::default();
        for (axis, key) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
            if let Some(vals) = map.get(*key) {
                if let Some(v) = vals.first().and_then(FbxProp::as_f64) {
                    ensure!(
                        v.is_finite(),
                        "FBX AnimationCurveNode default is non-finite"
                    );
                    acn.defaults[axis] = v;
                }
            }
        }
        acns.insert(uid, acn);
    }
    for (src, dst, prop) in curve_targets {
        let axis = match prop.as_str() {
            "d|X" => 0usize,
            "d|Y" => 1,
            "d|Z" => 2,
            _ => continue,
        };
        let Some(acn) = acns.get_mut(&dst) else {
            continue;
        };
        let Some(curve) = curves.get(&src) else {
            continue;
        };
        if acn.curves[axis].is_some() {
            bail!("duplicate FBX animation curve for {prop} on curve node {dst}");
        }
        acn.curves[axis] = Some(curve.clone());
    }

    // Models: keep Mixamo limb bones; ignore mesh/armature helper models.
    let mut raw_models = HashMap::<i64, RawModel>::new();
    for node in objects.children_named("Model") {
        let Some(uid) = node.props.first().and_then(FbxProp::as_i64) else {
            continue;
        };
        let name = node
            .props
            .get(1)
            .and_then(FbxProp::as_str)
            .map(clean_name)
            .unwrap_or_default();
        let kind = node.props.get(2).and_then(FbxProp::as_str).unwrap_or("");
        let bone_like = kind == "LimbNode" && name.starts_with("mixamorig:");
        let (translation, rotation_deg, pre_rotation_deg) = if bone_like {
            parse_model_props(node, &name)?
        } else {
            ([0.0; 3], [0.0; 3], [0.0; 3])
        };
        raw_models.insert(
            uid,
            RawModel {
                name,
                parent_uid: None,
                bone_like,
                translation,
                rotation_deg,
                pre_rotation_deg,
                acns: HashMap::new(),
            },
        );
    }
    let bone_like_uids: HashSet<i64> = raw_models
        .iter()
        .filter(|(_, m)| m.bone_like)
        .map(|(uid, _)| *uid)
        .collect();
    for (uid, model) in &mut raw_models {
        if let Some(parents) = model_oo.get(uid) {
            for parent in parents {
                if bone_like_uids.contains(parent) {
                    ensure!(
                        model.parent_uid.is_none(),
                        "FBX bone '{}' has multiple bone parents",
                        model.name
                    );
                    model.parent_uid = Some(*parent);
                }
            }
        }
    }
    for (acn_uid, model_uid, prop) in acn_targets {
        if !raw_models.get(&model_uid).is_some_and(|m| m.bone_like) {
            continue;
        }
        if prop == "Lcl Scaling" {
            bail!(
                "FBX source animates Lcl Scaling, which is unsupported by the rotation-only humanoid contract"
            );
        }
        ensure!(
            prop == "Lcl Translation" || prop == "Lcl Rotation",
            "unsupported FBX animated bone property '{prop}'"
        );
        let Some(acn) = acns.get(&acn_uid).cloned() else {
            bail!("FBX curve node {acn_uid} is missing");
        };
        let Some(model) = raw_models.get_mut(&model_uid) else {
            bail!("FBX curve node targets missing model {model_uid}");
        };
        if model.acns.insert(prop.clone(), acn).is_some() {
            bail!(
                "duplicate FBX animation curve node for {} / {prop}",
                model.name
            );
        }
    }

    // Filter source Mixamo bones.
    let bone_uids: Vec<i64> = raw_models
        .iter()
        .filter(|(_, m)| m.bone_like)
        .map(|(uid, _)| *uid)
        .collect();
    ensure!(
        !bone_uids.is_empty(),
        "FBX contains no Mixamo LimbNode bones"
    );
    ensure!(
        bone_uids.len() <= MAX_SOURCE_BONES,
        "FBX contains too many source bones ({})",
        bone_uids.len()
    );
    let uid_to_name: HashMap<i64, String> = bone_uids
        .iter()
        .map(|uid| (*uid, raw_models[uid].name.clone()))
        .collect();
    let mut name_to_uid = HashMap::<String, i64>::new();
    for (uid, name) in &uid_to_name {
        if name_to_uid.insert(name.clone(), *uid).is_some() {
            bail!("duplicate FBX source bone name '{name}'");
        }
    }

    // Topological ordering (parents before children).
    let mut ordered_names = Vec::<String>::new();
    let mut state = HashMap::<i64, u8>::new();
    fn visit(
        uid: i64,
        raw_models: &HashMap<i64, RawModel>,
        state: &mut HashMap<i64, u8>,
        out: &mut Vec<String>,
    ) -> Result<()> {
        match state.get(&uid).copied().unwrap_or(0) {
            2 => return Ok(()),
            1 => bail!("cycle in FBX bone hierarchy"),
            _ => {}
        }
        state.insert(uid, 1);
        let model = &raw_models[&uid];
        if let Some(parent) = model.parent_uid {
            visit(parent, raw_models, state, out)?;
        }
        state.insert(uid, 2);
        out.push(model.name.clone());
        Ok(())
    }
    let mut sorted_uids = bone_uids.clone();
    sorted_uids.sort();
    for uid in sorted_uids {
        visit(uid, &raw_models, &mut state, &mut ordered_names)?;
    }
    let n_bones = ordered_names.len();
    let name_to_idx: HashMap<String, usize> = ordered_names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), i))
        .collect();
    let mut ordered = Vec::with_capacity(n_bones);
    for name in &ordered_names {
        let uid = name_to_uid[name];
        let m = raw_models.remove(&uid).unwrap();
        ordered.push(m);
    }
    let parent_indices: Vec<i32> = ordered
        .iter()
        .map(|m| {
            m.parent_uid
                .and_then(|p| uid_to_name.get(&p))
                .and_then(|name| name_to_idx.get(name))
                .map(|i| *i as i32)
                .unwrap_or(-1)
        })
        .collect();

    // Collect animation sample times from all curves attached to bones.
    let mut tick_set = BTreeSet::<i64>::new();
    let mut keyframes_per_channel = 0usize;
    let mut animated_bone_count = 0usize;
    for m in &ordered {
        if !m.acns.is_empty() {
            animated_bone_count += 1;
        }
        for acn in m.acns.values() {
            for c in acn.curves.iter().flatten() {
                keyframes_per_channel = keyframes_per_channel.max(c.times.len());
                for &t in &c.times {
                    tick_set.insert(t);
                }
            }
        }
    }
    ensure!(
        !tick_set.is_empty(),
        "FBX contains no bone animation curves"
    );
    ensure!(
        tick_set.len() <= MAX_IMPORT_FRAMES,
        "FBX animation has {} samples, exceeding the {MAX_IMPORT_FRAMES}-sample import limit",
        tick_set.len()
    );
    let ticks: Vec<i64> = tick_set.into_iter().collect();
    let frame_start = 1i64;
    let frame_end = ticks.len() as i64;
    let first_tick = ticks[0];
    let timestamps: Vec<f64> = ticks
        .iter()
        .map(|t| (*t - first_tick) as f64 * FBX_KTIME_SECONDS)
        .collect();
    ensure!(
        timestamps.iter().all(|t| t.is_finite()) && timestamps.windows(2).all(|w| w[1] > w[0]),
        "invalid FBX animation timestamps"
    );
    let duration = *timestamps.last().unwrap();
    ensure!(duration > 0.0, "FBX animation has zero duration");
    let mut deltas = timestamps
        .windows(2)
        .map(|w| w[1] - w[0])
        .collect::<Vec<_>>();
    deltas.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_dt = deltas[deltas.len() / 2];
    let raw_fps = 1.0 / median_dt;
    let fps = if (raw_fps - raw_fps.round()).abs() < 1e-3 {
        raw_fps.round()
    } else {
        raw_fps
    };

    // Rest locals and worlds.
    let build_local = |m: &RawModel, tick: Option<i64>| -> Result<DMat4> {
        let mut t = m.translation;
        let mut r = m.rotation_deg;
        if let Some(acn) = m.acns.get("Lcl Translation") {
            if let Some(tick) = tick {
                for axis in 0..3 {
                    t[axis] = match &acn.curves[axis] {
                        Some(c) => c.eval(tick),
                        None => acn.defaults[axis],
                    };
                }
            }
        }
        if let Some(acn) = m.acns.get("Lcl Rotation") {
            if let Some(tick) = tick {
                for axis in 0..3 {
                    r[axis] = match &acn.curves[axis] {
                        Some(c) => c.eval(tick),
                        None => acn.defaults[axis],
                    };
                }
            }
        }
        ensure!(
            t.iter().all(|v| v.is_finite()) && r.iter().all(|v| v.is_finite()),
            "non-finite FBX transform for bone '{}'",
            m.name
        );
        let q = euler_xyz_quat(m.pre_rotation_deg) * euler_xyz_quat(r);
        Ok(source_local(t, q, unit_to_m))
    };

    let mut rest_local = Vec::with_capacity(n_bones);
    let mut rest_world_raw = Vec::with_capacity(n_bones);
    for (i, m) in ordered.iter().enumerate() {
        let local = build_local(m, None)?;
        let world = match parent_indices[i] {
            p if p >= 0 => rest_world_raw[p as usize] * local,
            _ => local,
        };
        rest_local.push(local);
        rest_world_raw.push(world);
    }
    // Canonical source rest worlds: canonical LAS = S0 * raw armature world.
    let rest_world: Vec<DMat4> = rest_world_raw
        .iter()
        .map(|w| {
            let (s, q, t) = w.to_scale_rotation_translation();
            let qc = canonical_world_quat(q, s0);
            let tc = s0 * t;
            let _ = s;
            DMat4::from_rotation_translation(qc, tc)
        })
        .collect();
    let decompose_rot = |m: DMat4, label: &str| -> Result<(DQuat, DVec3, f64)> {
        let (s, q, t) = m.to_scale_rotation_translation();
        let dev = (s.x - 1.0)
            .abs()
            .max((s.y - 1.0).abs())
            .max((s.z - 1.0).abs());
        ensure!(
            q.is_finite() && t.is_finite() && s.is_finite() && dev < 1e-4,
            "source bone transform '{label}' is not finite rigid scale (scale {s:?})"
        );
        Ok((q.normalize(), t, dev))
    };
    let mut max_scale_deviation = 0.0_f64;
    for (i, m) in ordered.iter().enumerate() {
        let (_, _, dev) = decompose_rot(rest_local[i], &m.name)?;
        max_scale_deviation = max_scale_deviation.max(dev);
    }

    let hips_idx = name_to_idx
        .get("mixamorig:Hips")
        .copied()
        .ok_or_else(|| anyhow!("FBX is missing required Mixamo bone 'mixamorig:Hips'"))?;

    let mut pose_world_rot = Vec::with_capacity(ticks.len());
    let mut pose_hips_world = Vec::with_capacity(ticks.len());
    let mut max_non_hips_translation_m = 0.0_f64;
    let mut non_hips_translation_bone: Option<String> = None;
    let mut locals = vec![DMat4::IDENTITY; n_bones];
    let mut worlds = vec![DMat4::IDENTITY; n_bones];
    for &tick in &ticks {
        for (i, m) in ordered.iter().enumerate() {
            let local = build_local(m, Some(tick))?;
            if i != hips_idx {
                let delta_t = local.w_axis.truncate() - rest_local[i].w_axis.truncate();
                if delta_t.length() > max_non_hips_translation_m {
                    max_non_hips_translation_m = delta_t.length();
                    non_hips_translation_bone = Some(m.name.clone());
                }
            }
            let (_, _, dev) = decompose_rot(local, &m.name)?;
            max_scale_deviation = max_scale_deviation.max(dev);
            locals[i] = local;
        }
        for i in 0..n_bones {
            worlds[i] = match parent_indices[i] {
                p if p >= 0 => worlds[p as usize] * locals[i],
                _ => locals[i],
            };
        }
        let mut rots = Vec::with_capacity(n_bones);
        for (i, m) in ordered.iter().enumerate() {
            let (q, _, dev) = decompose_rot(worlds[i], &m.name)?;
            max_scale_deviation = max_scale_deviation.max(dev);
            rots.push(canonical_world_quat(q, s0));
        }
        pose_world_rot.push(rots);
        pose_hips_world.push(s0 * worlds[hips_idx].w_axis.truncate());
    }
    ensure!(
        max_non_hips_translation_m <= NON_HIPS_TRANSLATION_TOLERANCE_M,
        "FBX animates translation on non-Hips bone '{}' (max {:.6} m); compatible Mixamo humanoid clips animate rotations plus Hips translation",
        non_hips_translation_bone.unwrap_or_else(|| "unknown".to_string()),
        max_non_hips_translation_m
    );
    let rest_hips_world = rest_world[hips_idx].w_axis.truncate();
    ensure!(
        rest_hips_world.is_finite(),
        "FBX source rest Hips position is non-finite"
    );

    let static_leaf_markers = ordered
        .iter()
        .filter(|m| m.name.ends_with("_End") || is_leaf_suffix(&m.name))
        .map(|m| m.name.clone())
        .collect();

    Ok(MixamoFbxSkeleton {
        action_name,
        fps,
        timestamps,
        bone_names: ordered_names,
        parent_indices,
        rest_local,
        rest_world,
        pose_world_rot,
        pose_hips_world,
        rest_hips_world,
        static_leaf_markers,
        animated_bone_count,
        source_bone_count: n_bones,
        max_non_hips_translation_m,
        max_scale_deviation,
        keyframes_per_channel,
        frame_start,
        frame_end,
    })
}

fn is_leaf_suffix(name: &str) -> bool {
    name.ends_with("Thumb4")
        || name.ends_with("Index4")
        || name.ends_with("Middle4")
        || name.ends_with("Ring4")
        || name.ends_with("Pinky4")
}

fn mat4_from_rows(rows: &[[f64; 4]; 4]) -> DMat4 {
    DMat4::from_cols(
        glam::DVec4::new(rows[0][0], rows[1][0], rows[2][0], rows[3][0]),
        glam::DVec4::new(rows[0][1], rows[1][1], rows[2][1], rows[3][1]),
        glam::DVec4::new(rows[0][2], rows[1][2], rows[2][2], rows[3][2]),
        glam::DVec4::new(rows[0][3], rows[1][3], rows[2][3], rows[3][3]),
    )
}

fn round8(v: f64) -> f64 {
    (v * 1e8).round() / 1e8
}

fn round8_vec3(v: DVec3) -> [f64; 3] {
    [round8(v.x), round8(v.y), round8(v.z)]
}

fn round8_quat(q: DQuat) -> [f64; 4] {
    [round8(q.x), round8(q.y), round8(q.z), round8(q.w)]
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut last_sep = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_sep = false;
        } else if !last_sep && !out.is_empty() {
            out.push('_');
            last_sep = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('_').to_string()
}

/// Retarget a parsed Mixamo FBX skeleton onto the canonical rig and build a
/// complete Character Studio animation clip with root-motion/in-place variants.
pub fn retarget_mixamo_clip(
    rig: &Rig,
    source: &MixamoFbxSkeleton,
    filename: &str,
    source_sha256: &str,
    source_bytes: usize,
) -> Result<AnimationClip> {
    let source_by_name: HashMap<&str, usize> = source
        .bone_names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();

    let spec = &rig.spec;
    let target_root = spec
        .joints
        .iter()
        .find(|j| j.parent.is_none())
        .ok_or_else(|| anyhow!("target rig has no root joint"))?;
    let target_root_rest_world = mat4_from_rows(&target_root.rest_world);
    let target_root_rest_local = mat4_from_rows(&target_root.rest_local);
    let (_, target_root_world_q, _) = target_root_rest_world.to_scale_rotation_translation();
    let (_, target_root_local_q, _) = target_root_rest_local.to_scale_rotation_translation();
    // Root has no rotation delta; posed root world orientation is rest root.
    let root_pose_q = target_root_world_q.normalize();
    let _ = target_root_local_q;

    let target_weighted: Vec<&RigJoint> = spec.joints.iter().filter(|j| j.weighted).collect();
    ensure!(
        target_weighted.len() == 52,
        "target rig weighted joint count changed unexpectedly ({})",
        target_weighted.len()
    );
    for j in &target_weighted {
        ensure!(
            source_by_name.contains_key(j.name.as_str()),
            "FBX is missing required Mixamo bone '{}'",
            j.name
        );
    }
    let source_hips_idx = *source_by_name
        .get("mixamorig:Hips")
        .ok_or_else(|| anyhow!("FBX missing mixamorig:Hips"))?;
    let source_hips_parent = source.parent_indices[source_hips_idx];
    ensure!(
        source_hips_parent < 0,
        "FBX Hips parent is not the Mixamo root (unexpected hierarchy)"
    );

    // Validate hierarchy compatibility for weighted bones against target rig.
    for j in &target_weighted {
        let s_idx = source_by_name[j.name.as_str()];
        let s_parent = if source.parent_indices[s_idx] >= 0 {
            Some(source.bone_names[source.parent_indices[s_idx] as usize].as_str())
        } else {
            None
        };
        let target_parent = j.parent.as_deref();
        if target_parent == Some(target_root.name.as_str()) {
            ensure!(
                s_parent.is_none(),
                "FBX bone '{}' parent '{:?}' does not match target motion-root parent",
                j.name,
                s_parent
            );
        } else {
            ensure!(
                s_parent == target_parent,
                "FBX hierarchy mismatch for '{}': source parent {:?}, expected {:?}",
                j.name,
                s_parent,
                target_parent
            );
        }
    }

    // Target rest-local/world rotations and positions.
    let mut target_rest_local_q = HashMap::<&str, DQuat>::new();
    let mut target_rest_world_q = HashMap::<&str, DQuat>::new();
    let mut target_rest_local_t = HashMap::<&str, DVec3>::new();
    let mut target_rest_world_t = HashMap::<&str, DVec3>::new();
    for j in &spec.joints {
        let l = mat4_from_rows(&j.rest_local);
        let w = mat4_from_rows(&j.rest_world);
        let (ls, lq, lt) = l.to_scale_rotation_translation();
        let (ws, wq, wt) = w.to_scale_rotation_translation();
        ensure!(
            ls.is_finite()
                && ws.is_finite()
                && (ls - DVec3::ONE).length() < 1e-4
                && (ws - DVec3::ONE).length() < 1e-4,
            "target rig rest transform for '{}' is not rigid",
            j.name
        );
        target_rest_local_q.insert(j.name.as_str(), lq.normalize());
        target_rest_world_q.insert(j.name.as_str(), wq.normalize());
        target_rest_local_t.insert(j.name.as_str(), lt);
        target_rest_world_t.insert(j.name.as_str(), wt);
    }
    let hips_rest_world_t = target_rest_world_t["mixamorig:Hips"];
    let root_rest_world_t = target_rest_world_t[target_root.name.as_str()];
    let target_hip_height = (hips_rest_world_t.z - root_rest_world_t.z).abs();
    let source_hip_height = source.rest_hips_world.z.abs();
    ensure!(
        target_hip_height > 0.1 && source_hip_height > 0.1,
        "invalid source/target rest hip height (source {:.4} m, target {:.4} m)",
        source_hip_height,
        target_hip_height
    );
    let translation_scale = target_hip_height / source_hip_height;
    ensure!(
        translation_scale.is_finite() && (0.2..=5.0).contains(&translation_scale),
        "source skeleton proportions are out of supported retarget range (scale {translation_scale:.3})"
    );
    let hips_rest_world_q = target_rest_world_q["mixamorig:Hips"];
    let root_rest_world_q = root_pose_q;

    // Target schema order: parents are earlier than children; but we look up
    // parent pose rotation directly from source world rotations, so schema
    // order is not required for solving. Keep schema order for output.
    let mut previous_delta_q = HashMap::<&str, DQuat>::new();
    let mut frames = Vec::with_capacity(source.timestamps.len());
    let mut raw_hips_trajectory = Vec::with_capacity(source.timestamps.len());
    let mut max_recon_pos_err = 0.0_f64;
    let mut max_recon_rot_err_deg = 0.0_f64;

    for (fi, stamp) in source.timestamps.iter().enumerate() {
        let mut pose = BTreeMap::<String, ClipPoseEntry>::new();
        let source_hips_pose_pos = source.pose_hips_world[fi];
        let disp_source = source_hips_pose_pos - source.rest_hips_world;
        raw_hips_trajectory.push(round8_vec3(source_hips_pose_pos));
        let disp_scaled = disp_source * translation_scale;
        let horizontal = DVec3::new(disp_scaled.x, disp_scaled.y, 0.0);
        let vertical = DVec3::new(0.0, 0.0, disp_scaled.z);
        let root_local = root_rest_world_q.inverse() * horizontal;
        let hips_local = hips_rest_world_q.inverse() * vertical;
        let root_translation = round8_vec3(root_local);
        let hips_translation = round8_vec3(hips_local);
        let recon = hips_rest_world_t
            + root_rest_world_q * DVec3::from_array(root_translation)
            + hips_rest_world_q * DVec3::from_array(hips_translation);
        max_recon_pos_err =
            max_recon_pos_err.max((recon - (hips_rest_world_t + disp_scaled)).length());

        for j in &target_weighted {
            let s_idx = source_by_name[j.name.as_str()];
            let desired = source.pose_world_rot[fi][s_idx].normalize();
            let parent_pose_q = if j.parent.as_deref() == Some(target_root.name.as_str()) {
                root_pose_q
            } else if let Some(parent) = j.parent.as_deref() {
                let p_idx = *source_by_name
                    .get(parent)
                    .ok_or_else(|| anyhow!("FBX missing parent bone '{parent}'"))?;
                source.pose_world_rot[fi][p_idx].normalize()
            } else {
                root_pose_q
            };
            let rest_local_q = target_rest_local_q[j.name.as_str()];
            let mut dq = rest_local_q.inverse() * parent_pose_q.inverse() * desired;
            dq = dq.normalize();
            if !dq.is_finite() {
                bail!(
                    "non-finite retarget rotation for '{}' at frame {}",
                    j.name,
                    fi + 1
                );
            }
            if let Some(prev) = previous_delta_q.get(j.name.as_str()) {
                if prev.dot(dq) < 0.0 {
                    dq = -dq;
                }
            }
            previous_delta_q.insert(j.name.as_str(), dq);
            let rotation = round8_quat(dq);
            let translation = if j.name == "mixamorig:Hips" {
                Some(hips_translation)
            } else {
                None
            };
            pose.insert(
                j.name.clone(),
                ClipPoseEntry {
                    rotation,
                    translation,
                },
            );
        }
        ensure!(
            pose.len() == target_weighted.len(),
            "internal retarget pose count mismatch"
        );
        frames.push(AnimationFrame {
            time: round9(*stamp),
            root_translation,
            pose,
        });

        // Verify target world rotation reconstruction against source pose world.
        let mut target_world_q = HashMap::<&str, DQuat>::new();
        for j in &target_weighted {
            let parent_q = if j.parent.as_deref() == Some(target_root.name.as_str()) {
                root_pose_q
            } else if let Some(parent) = j.parent.as_deref() {
                *target_world_q
                    .get(parent)
                    .ok_or_else(|| anyhow!("target parent '{parent}' not yet solved"))?
            } else {
                root_pose_q
            };
            let entry = &frames.last().unwrap().pose[&j.name];
            let dq = DQuat::from_xyzw(
                entry.rotation[0],
                entry.rotation[1],
                entry.rotation[2],
                entry.rotation[3],
            )
            .normalize();
            let world_q = (parent_q * target_rest_local_q[j.name.as_str()] * dq).normalize();
            target_world_q.insert(j.name.as_str(), world_q);
            let s_idx = source_by_name[j.name.as_str()];
            let desired = source.pose_world_rot[fi][s_idx].normalize();
            let dot = world_q.dot(desired).abs().clamp(-1.0, 1.0);
            let angle = 2.0 * dot.acos().to_degrees();
            max_recon_rot_err_deg = max_recon_rot_err_deg.max(angle);
        }
    }

    // Metrics/loop checks.
    let first = &frames[0];
    let last = frames.last().unwrap();
    let mut loop_q = 0.0_f64;
    let mut loop_t = 0.0_f64;
    for (name, e0) in &first.pose {
        let e1 = &last.pose[name];
        let dq = [
            (e0.rotation[0] - e1.rotation[0]).abs(),
            (e0.rotation[1] - e1.rotation[1]).abs(),
            (e0.rotation[2] - e1.rotation[2]).abs(),
            (e0.rotation[3] - e1.rotation[3]).abs(),
        ]
        .into_iter()
        .fold(0.0_f64, f64::max);
        let dq_neg = [
            (e0.rotation[0] + e1.rotation[0]).abs(),
            (e0.rotation[1] + e1.rotation[1]).abs(),
            (e0.rotation[2] + e1.rotation[2]).abs(),
            (e0.rotation[3] + e1.rotation[3]).abs(),
        ]
        .into_iter()
        .fold(0.0_f64, f64::max);
        loop_q = loop_q.max(dq.min(dq_neg));
        let t0 = e0.translation.unwrap_or([0.0; 3]);
        let t1 = e1.translation.unwrap_or([0.0; 3]);
        loop_t = loop_t.max(
            (0..3)
                .map(|k| (t0[k] - t1[k]).abs())
                .fold(0.0_f64, f64::max),
        );
    }
    let root_first = DVec3::from_array(first.root_translation);
    let root_last = DVec3::from_array(last.root_translation);
    let root_delta_world = root_rest_world_q * (root_last - root_first);
    let stride = root_delta_world.length();
    let duration = *source.timestamps.last().unwrap();
    let avg_speed = if duration > 0.0 {
        stride / duration
    } else {
        0.0
    };
    let mut inplace_z = Vec::with_capacity(frames.len());
    let mut inplace_xy = Vec::with_capacity(frames.len());
    for frame in &frames {
        let h = frame.pose["mixamorig:Hips"].translation.unwrap_or([0.0; 3]);
        let t_world = hips_rest_world_q * DVec3::from_array(h);
        inplace_z.push(t_world.z);
        inplace_xy.push((t_world.x * t_world.x + t_world.y * t_world.y).sqrt());
    }
    let min_z = inplace_z.iter().copied().fold(f64::INFINITY, f64::min);
    let max_z = inplace_z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bob_amp = max_z - min_z;
    let max_xy = inplace_xy.iter().copied().fold(0.0_f64, f64::max);
    let loopable = loop_q < 0.01 && loop_t < 0.005;
    let loop_note = if loopable {
        "Start/end body pose matches within the recorded tolerance; in-place loops wrap at origin while root-motion loops restart root translation at the cycle origin; interpolation uses shortest-path quaternion slerp and latest sample at t=duration.".to_string()
    } else {
        format!(
            "Start/end body pose differs (max quaternion component delta {loop_q:.6}, translation delta {loop_t:.6} m); looping will jump unless the source clip is authored loopable."
        )
    };

    let stem = std::path::Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Mixamo Clip")
        .trim()
        .to_string();
    let display_name = if stem.is_empty() {
        "Mixamo Clip".to_string()
    } else {
        stem.chars().take(80).collect::<String>()
    };
    let slug = slugify(&display_name);
    let slug = if slug.is_empty() {
        "clip".to_string()
    } else {
        slug
    };
    let hash8: String = source_sha256.chars().take(8).collect();
    let animation_id = format!("mixamo_import_{slug}_{hash8}");

    let source_meta = json!({
        "fbx_path": filename,
        "fbx_filename": filename,
        "fbx_sha256": source_sha256,
        "fbx_bytes": source_bytes,
        "action_name": source.action_name,
        "frame_start": source.frame_start,
        "frame_end": source.frame_end,
        "fps": source.fps,
        "fps_base": 1.0,
        "keyframes_per_channel": source.keyframes_per_channel,
        "sample_count": frames.len(),
        "duration_s": round9(duration),
        "timestamps_s": source.timestamps.iter().map(|t| round9(*t)).collect::<Vec<_>>(),
        "sampling": "Exact source FBX keyframe times sampled from binary FBX animation curves; world-space pose rotations retargeted onto the canonical rig; source rests/bind poses are preserved and never rewritten.",
        "source_bone_count": source.source_bone_count,
        "animated_bone_count": source.animated_bone_count,
        "static_leaf_markers": source.static_leaf_markers,
        "source_rest_pose": "FBX Model rest transforms (Lcl Translation/Lcl Rotation/PreRotation); not animation frame zero",
        "source_hips_rest_height_m": round8(source_hip_height),
        "target_hips_rest_height_m": round8(target_hip_height),
        "translation_scale_factor": round8(translation_scale),
        "max_source_scale_deviation": round8(source.max_scale_deviation),
        "max_non_hips_translation_m": round8(source.max_non_hips_translation_m),
        "reconstruction_against_source_hips_max_position_error_m": round8(max_recon_pos_err),
        "reconstruction_against_source_world_rotation_max_deg": round8(max_recon_rot_err_deg),
        "raw_hips_world_trajectory_canonical": raw_hips_trajectory,
        "root_stride_vector_world_canonical": round8_vec3(root_delta_world),
        "root_stride_horizontal_m": round8(stride),
        "root_average_speed_m_s": round8(avg_speed),
        "in_place_vertical_bob_range_m": [round8(min_z), round8(max_z)],
        "in_place_vertical_bob_amplitude_m": round8(bob_amp),
        "in_place_max_horizontal_pelvis_displacement_m": round8(max_xy),
        "loop_body_pose_max_quaternion_component_diff": round8(loop_q),
        "loop_body_pose_max_translation_diff_m": round8(loop_t),
        "retargeting": "world_pose_to_target_rest_local",
    });
    let rest_mapping = json!({
        "mode": "world_pose_retarget_from_source_rest",
        "description": "Source Mixamo pose world rotations are copied to the canonical rig's posed world rotations; each target local pose delta is computed as inv(target_rest_local) * inv(parent_pose_world) * source_pose_world. This handles arbitrary source rest poses (T-pose default Mixamo characters, A-pose owner exports) and preserves the canonical rest skeleton. Source Hips world translation delta is uniformly scaled by target_hips_rest_height/source_hips_rest_height, split into horizontal root motion on las_motion_root in root rest-local axes and vertical/residual translation on Hips in Hips rest-local axes. Rotations are unit quaternions xyzw; non-Hips joints are rotation-only.",
        "source_to_target_bone_mapping": format!("exact Mixamo name match for {}/{} weighted bones; leaf/observation markers are static and not weighted; las_motion_root is added nondeforming motion root", target_weighted.len(), source.source_bone_count),
        "rotation_order": "xyzw",
        "units": "metres",
        "axes": "canonical LAS right-handed +X anatomical right, +Y forward, +Z up (same as rig schema)",
        "source_rest_frame": "FBX Model rest transforms (Mixamo humanoid skeleton)",
        "target_rest_frame": format!("canonical reference rig {} rest-local matrices", spec.rig_id),
        "translation_scale_factor": round8(translation_scale),
        "source_hips_rest_height_m": round8(source_hip_height),
        "target_hips_rest_height_m": round8(target_hip_height),
        "hips_decomposition": "disp_world = (source_hips_pose_world - source_hips_rest_world) * (target_hips_rest_height / source_hips_rest_height); root_translation_local = R_root_rest^T * (disp_world.x, disp_world.y, 0); hips_translation_local = R_hips_rest_world^T * (0, 0, disp_world.z)",
        "loop_duration_s": round9(duration),
    });
    let variants = vec![
        AnimationVariant {
            id: "root_motion".to_string(),
            label: format!("{display_name} — root motion"),
            description: "Preserves the original source clip horizontal travel on las_motion_root (frame.root_translation); all rotations and vertical pelvis bob preserved. Looping resets root translation to the cycle origin.".to_string(),
            root_translation_policy: "frame_root_translation".to_string(),
        },
        AnimationVariant {
            id: "in_place".to_string(),
            label: format!("{display_name} — in place"),
            description: "las_motion_root stays at origin; horizontal root motion removed; all bone rotations and vertical pelvis bob preserved. Loop wraps in body pose.".to_string(),
            root_translation_policy: "zero".to_string(),
        },
    ];
    let metrics = json!({
        "root_stride_horizontal_m": round8(stride),
        "root_average_speed_m_s": round8(avg_speed),
        "in_place_vertical_bob_amplitude_m": round8(bob_amp),
        "loop_body_pose_max_quaternion_component_diff": round8(loop_q),
        "max_non_hips_translation_m": round8(source.max_non_hips_translation_m),
        "max_scale_deviation": round8(source.max_scale_deviation),
        "translation_scale_factor": round8(translation_scale),
    });
    let payload = json!({
        "schema_version": ANIMATION_SCHEMA_VERSION,
        "animation_id": animation_id,
        "version": 1,
        "name": display_name,
        "rig_id": spec.rig_id,
        "source": source_meta,
        "rest_space_mapping": rest_mapping,
        "variants": variants,
        "loop": {
            "loopable": loopable,
            "duration_s": round9(duration),
            "note": loop_note,
        },
        "metrics": metrics,
        "frames": frames,
    });

    let clip: AnimationClip = serde_json::from_value(payload)
        .context("internal error building retargeted animation clip JSON")?;
    crate::animation::validate_clip(&clip, spec, &rig.weights_source_fbx_sha256)
        .map_err(|e| anyhow!("retargeted clip failed validation: {e}"))?;
    Ok(clip)
}

fn round9(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

/// Full import pipeline: raw FBX bytes -> validated retargeted AnimationClip.
pub fn import_mixamo_fbx(
    rig: &Rig,
    bytes: &[u8],
    filename: &str,
) -> Result<(AnimationClip, Value)> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let sha256 = hex::encode(hasher.finalize());
    let source = extract_mixamo_fbx(bytes)
        .with_context(|| format!("failed to parse Mixamo FBX '{}'", filename))?;
    let clip = retarget_mixamo_clip(rig, &source, filename, &sha256, bytes.len())?;
    let summary = json!({
        "animation_id": clip.animation_id,
        "name": clip.name,
        "source_sha256": sha256,
        "frame_count": clip.frames.len(),
        "fps": source.fps,
        "duration_s": clip.frames.last().map(|f| f.time).unwrap_or(0.0),
        "source_file": filename,
        "translation_scale_factor": clip.metrics["translation_scale_factor"].clone(),
        "root_stride_horizontal_m": clip.metrics["root_stride_horizontal_m"].clone(),
    });
    Ok((clip, summary))
}
