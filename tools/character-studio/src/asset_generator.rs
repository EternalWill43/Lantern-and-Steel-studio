//! Asset Generator integration: derive the shared anatomical measurement contract
//! from the current canonical hm08 body/rig, and serve versioned procedural
//! recipes through deterministic local APIs. Generated assets remain
//! experimental; no automatic promotion into canonical parts/assets.
use crate::assets::AssetPack;
use crate::morph::evaluate;
use crate::preset::CharacterState;
use crate::rig::RigState;
use anyhow::{Context, Result, bail, ensure};
use las_assetgen::body_surface::{BODY_SURFACE_SCHEMA_VERSION, BodySurfaceContext};
use las_assetgen::measurements::{
    LimbMeasurement, LimbRow, MEASUREMENT_SCHEMA_VERSION, MeasurementSocket, Measurements, TorsoRow,
};
use las_assetgen::schema::{
    MAX_COMPONENTS, MAX_PREVIEW_TRIANGLES, MAX_RECIPE_BYTES, recipe_schema_json,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn join_side(role: &str, name: &str) -> String {
    if name.contains("Left") {
        format!("{role}.L")
    } else if name.contains("Right") {
        format!("{role}.R")
    } else {
        role.to_string()
    }
}

fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn fit_power(xs: &[f64], zs: &[f64], rx: f64, front: f64, back: f64, cz: f64) -> f64 {
    if rx <= 1e-6 || xs.is_empty() {
        return 2.2;
    }
    let n = xs.len();
    let z: Vec<f64> = zs.iter().map(|v| v - cz).collect();
    let d: Vec<f64> = z
        .iter()
        .map(|v| if *v >= 0.0 { front } else { back }.max(1e-6))
        .collect();
    let a: Vec<f64> = xs.iter().map(|v| (v.abs() / rx).clamp(0.0, 1.0)).collect();
    let b: Vec<f64> = z
        .iter()
        .zip(&d)
        .map(|(zv, dv)| (zv.abs() / dv).clamp(0.0, 1.0))
        .collect();
    let theta: Vec<f64> = (0..n)
        .map(|i| (sign(xs[i]) * a[i]).atan2(sign(z[i]) * b[i]))
        .collect();
    let sx: Vec<f64> = theta.iter().map(|v| v.sin()).collect();
    let sz: Vec<f64> = theta.iter().map(|v| v.cos()).collect();
    let mut best = (1e9_f64, 2.2_f64);
    for j in 0..53 {
        let p = 1.6 + (4.2 - 1.6) * j as f64 / 52.0;
        let e = 2.0 / p;
        let mut err_sum = 0.0;
        for i in 0..n {
            let mx = rx * sign(sx[i]) * sx[i].abs().powf(e);
            let mz = cz + d[i] * sign(sz[i]) * sz[i].abs().powf(e);
            err_sum += (mx - xs[i]).powi(2) + (mz - z[i]).powi(2);
        }
        let err = err_sum / n as f64;
        if err < best.0 {
            best = (err, p);
        }
    }
    (best.1 * 100.0).round() / 100.0
}

#[allow(clippy::too_many_arguments)]
fn sections_for_y(
    verts: &[[f64; 3]],
    roles: &[String],
    ys: &[f64],
    bin_h: f64,
    x_limit: Option<&dyn Fn(f64) -> f64>,
    sym_x: bool,
    mask: &dyn Fn(&str) -> bool,
    center_z: bool,
) -> Vec<TorsoRow> {
    let mut out = Vec::new();
    for &y in ys {
        let lim = x_limit.map(|f| f(y));
        let mut pts: Vec<[f64; 3]> = Vec::new();
        for (i, p) in verts.iter().enumerate() {
            if !mask(&roles[i]) {
                continue;
            }
            if (p[1] - y).abs() > bin_h {
                continue;
            }
            if let Some(lim) = lim {
                if p[0].abs() > lim {
                    continue;
                }
            }
            pts.push(*p);
        }
        if pts.len() < 8 {
            continue;
        }
        let xmin = pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let xmax = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let zmin = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        let (cx, rx) = if sym_x {
            (0.0, xmin.abs().max(xmax.abs()))
        } else {
            (0.5 * (xmax + xmin), 0.5 * (xmax - xmin))
        };
        let cz = if center_z { 0.5 * (zmax + zmin) } else { 0.0 };
        let front = zmax - cz;
        let back = cz - zmin;
        if front <= 1.0 || back <= 1.0 {
            continue;
        }
        let xs: Vec<f64> = pts.iter().map(|p| p[0] - cx).collect();
        let zs: Vec<f64> = pts.iter().map(|p| p[2]).collect();
        let p = fit_power(&xs, &zs, rx, front, back, cz);
        out.push(TorsoRow {
            y: (y * 10.0).round() / 10.0,
            rx: (rx * 10.0).round() / 10.0,
            front: (front * 10.0).round() / 10.0,
            back: (back * 10.0).round() / 10.0,
            center_z: (cz * 10.0).round() / 10.0,
            center_x: (cx * 10.0).round() / 10.0,
            power: p,
            n: pts.len(),
            xmin: (xmin * 10.0).round() / 10.0,
            xmax: (xmax * 10.0).round() / 10.0,
            zmin: (zmin * 10.0).round() / 10.0,
            zmax: (zmax * 10.0).round() / 10.0,
        });
    }
    out
}

fn vec_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn vec_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn vec_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn vec_norm(a: [f64; 3]) -> [f64; 3] {
    let l = vec_dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn round_vec(v: [f64; 3], decimals: i32) -> [f64; 3] {
    let f = 10f64.powi(decimals);
    [
        (v[0] * f).round() / f,
        (v[1] * f).round() / f,
        (v[2] * f).round() / f,
    ]
}

#[allow(clippy::too_many_arguments)]
fn axis_sections(
    verts: &[[f64; 3]],
    roles: &[String],
    joints: &BTreeMap<String, [f64; 3]>,
    role_base: &str,
    prox_name: &str,
    dist_name: &str,
    levels: &[f64],
    side: &str,
    along_window: f64,
    robust: bool,
) -> Result<LimbMeasurement> {
    let prox = *joints
        .get(prox_name)
        .with_context(|| format!("missing joint {prox_name}"))?;
    let dist = *joints
        .get(dist_name)
        .with_context(|| format!("missing joint {dist_name}"))?;
    let mut ey = vec_sub(dist, prox);
    let l = vec_dot(ey, ey).sqrt();
    ensure!(l > 1e-9, "degenerate limb axis {prox_name}->{dist_name}");
    ey = [ey[0] / l, ey[1] / l, ey[2] / l];
    let ref_z = [0.0, 0.0, 1.0];
    let mut ez = vec_sub(
        ref_z,
        [
            ey[0] * vec_dot(ref_z, ey),
            ey[1] * vec_dot(ref_z, ey),
            ey[2] * vec_dot(ref_z, ey),
        ],
    );
    ez = vec_norm(ez);
    let ex = vec_cross(ey, ez);
    let role = format!("{role_base}.{side}");
    let toe_role = format!("toe.{side}");
    // Adjacent limb segments share skin around joints: Mixamo weights can
    // assign ankle skin above the ankle joint to Foot, and knee skin near the
    // knee to Leg. Include those adjacent roles only for lower-limb fits so
    // boots/trousers enclose the actual skin across the joint.
    let extra_roles: Vec<String> = if robust {
        match role_base {
            "thigh" => vec![format!("shin.{side}")],
            "shin" => vec![format!("foot.{side}")],
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let mut rows = Vec::new();
    for &t in levels {
        let s = t * l;
        let mut xs = Vec::new();
        let mut zs = Vec::new();
        let mut alongs = Vec::new();
        for (i, p) in verts.iter().enumerate() {
            // Foot protection (boots) must cover the toe region too; the
            // anatomical foot/toe split is a rig role split, not a gap.
            if roles[i] != role
                && !(robust && role_base == "foot" && roles[i] == toe_role)
                && !extra_roles.iter().any(|r| r == &roles[i])
            {
                continue;
            }
            let rel = vec_sub(*p, prox);
            let along = vec_dot(rel, ey);
            if (along - s).abs() > along_window {
                continue;
            }
            let x = vec_dot(rel, ex);
            let z = vec_dot(rel, ez);
            xs.push(x);
            zs.push(z);
            alongs.push(along);
        }
        if xs.len() < 5 {
            continue;
        }
        let xmin = xs.iter().copied().fold(f64::INFINITY, f64::min);
        let xmax = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let zmin = zs.iter().copied().fold(f64::INFINITY, f64::min);
        let zmax = zs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let rx = 0.5 * (xmax - xmin);
        let cz = 0.5 * (zmax + zmin);
        let front = zmax - cz;
        let back = cz - zmin;
        if front <= 1.0 || back <= 1.0 {
            continue;
        }
        let cx = 0.5 * (xmax + xmin);
        let xrel: Vec<f64> = xs.iter().map(|x| x - cx).collect();
        let p_fit = fit_power(&xrel, &zs, rx, front, back, cz);
        if !robust {
            rows.push(LimbRow {
                t: (t * 1000.0).round() / 1000.0,
                y_local: ((l / 2.0 - s) * 10.0).round() / 10.0,
                rx: (rx * 10.0).round() / 10.0,
                front: (front * 10.0).round() / 10.0,
                back: (back * 10.0).round() / 10.0,
                center_z: (cz * 10.0).round() / 10.0,
                power: p_fit,
                center_x: 0.0,
                n: xs.len(),
            });
            continue;
        }
        // A superellipse that shares a bounding box with the measured samples
        // still cuts box corners (e.g. inner-thigh/glute or deltoid corners).
        // Choose the roundest shape near the least-squares fit that keeps the
        // required uniform inflation small (prefer <= 4%), then inflate by the
        // worst radial sample so fitted clothing encloses every measured point
        // without becoming baggy.
        let radial_scale = |p: f64| -> f64 {
            let mut s_max = 0.0_f64;
            for (x, z) in xrel.iter().zip(zs.iter()) {
                let dz = z - cz;
                let d = if dz >= 0.0 { front } else { back }.max(1e-6);
                let ax = (x.abs() / rx.max(1e-6)).powf(p);
                let az = (dz.abs() / d).powf(p);
                let val = (ax + az).powf(1.0 / p);
                if val.is_finite() {
                    s_max = s_max.max(val);
                }
            }
            s_max.max(1.0)
        };
        let mut p = p_fit;
        let mut scale = radial_scale(p);
        if scale > 1.04 {
            for step in 1..=26 {
                let candidate = (p_fit + 0.1 * step as f64).min(4.2);
                let sc = radial_scale(candidate);
                p = candidate;
                scale = sc;
                if sc <= 1.04 || candidate >= 4.2 {
                    break;
                }
            }
        }
        rows.push(LimbRow {
            t: (t * 1000.0).round() / 1000.0,
            y_local: ((l / 2.0 - s) * 10.0).round() / 10.0,
            rx: (rx * scale * 10.0).round() / 10.0,
            front: (front * scale * 10.0).round() / 10.0,
            back: (back * scale * 10.0).round() / 10.0,
            center_z: (cz * 10.0).round() / 10.0,
            power: (p * 100.0).round() / 100.0,
            center_x: (-cx * 10.0).round() / 10.0,
            n: xs.len(),
        });
    }
    Ok(LimbMeasurement {
        length: (l * 10.0).round() / 10.0,
        axis: round_vec(ey, 5),
        ez: round_vec(ez, 5),
        ex: round_vec(ex, 5),
        prox: round_vec(prox, 2),
        dist: round_vec(dist, 2),
        rows,
    })
}

/// Derive the versioned anatomical measurement contract from the current
/// canonical hm08 asset pack and evaluated neutral body. Coordinates are mm in
/// the assetgen construction frame (`+Y` up, `+Z` front, `+X` anatomical left).
pub fn compute_body_hash(
    asset_pack: &str,
    topology_sha256: &str,
    base_positions: &[f32],
) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"las-equipment-body-v1\n");
    hasher.update(asset_pack.as_bytes());
    hasher.update(b"\n");
    hasher.update(topology_sha256.as_bytes());
    hasher.update(b"\n");
    for v in base_positions {
        hasher.update(v.to_le_bytes());
    }
    hex::encode(hasher.finalize())
}

/// Build the optional evaluated-body surface context used by surface-aware
/// recipe operations (for example `surface_conforming_strip`).
pub fn build_body_surface_context(
    pack: &AssetPack,
    state: &CharacterState,
) -> Result<BodySurfaceContext> {
    let evaluation = evaluate(pack, state).map_err(|e| anyhow::anyhow!(e))?;
    let base_positions = evaluation
        .pre_rig_positions
        .clone()
        .unwrap_or_else(|| evaluation.positions.clone());
    build_body_surface_context_from_evaluation(pack, state, &evaluation, &base_positions)
}

pub fn build_body_surface_context_from_evaluation(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &crate::morph::Evaluation,
    base_positions: &[f32],
) -> Result<BodySurfaceContext> {
    state
        .validate_identity(&pack.asset_pack, &pack.topology_sha256)
        .map_err(|e| anyhow::anyhow!(e))?;
    let n = base_positions.len() / 3;
    let mut positions_mm = Vec::with_capacity(n);
    let mut normals_mm = Vec::with_capacity(n);
    for i in 0..n {
        let x = base_positions[i * 3] as f64 * 1000.0;
        let y = base_positions[i * 3 + 1] as f64 * 1000.0;
        let z = base_positions[i * 3 + 2] as f64 * 1000.0;
        positions_mm.push([-x, z, y]);
        let nx = evaluation.normals[i * 3] as f64;
        let ny = evaluation.normals[i * 3 + 1] as f64;
        let nz = evaluation.normals[i * 3 + 2] as f64;
        let mut nn = [-nx, nz, ny];
        let nl = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
        if nl > 1e-12 {
            nn = [nn[0] / nl, nn[1] / nl, nn[2] / nl];
        } else {
            nn = [0.0, 1.0, 0.0];
        }
        normals_mm.push(nn);
    }
    let skin_id = pack
        .render
        .materials
        .iter()
        .find(|m| m.key == "skin")
        .map(|m| m.id);
    let mut skin_faces = Vec::new();
    for tri in &pack.render.triangle_sources {
        if Some(tri.material) != skin_id {
            continue;
        }
        let f = [
            tri.corners[0].vertex,
            tri.corners[1].vertex,
            tri.corners[2].vertex,
        ];
        if f[0] == f[1] || f[1] == f[2] || f[2] == f[0] {
            continue;
        }
        skin_faces.push(f);
    }
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let weights: Vec<Vec<(u16, f32)>> = pack.rig.four_influence_weights();
    let mut landmarks_mm = BTreeMap::new();
    if let Ok(report) = crate::landmarks::build_landmark_report(pack, state, base_positions) {
        for p in report
            .primary_landmarks
            .iter()
            .chain(report.joint_groups.iter())
        {
            let mm = [
                -(p.position[0] as f64) * 1000.0,
                (p.position[2] as f64) * 1000.0,
                (p.position[1] as f64) * 1000.0,
            ];
            landmarks_mm.insert(p.id.clone(), mm);
            landmarks_mm.entry(p.source_group.clone()).or_insert(mm);
        }
    }
    let body_hash = compute_body_hash(&pack.asset_pack, &pack.topology_sha256, base_positions);
    let state_label = state.preset.clone().unwrap_or_else(|| state.name.clone());
    let source = format!(
        "Character Studio evaluated body surface for selected state '{state_label}' ({}; skin triangles {}, canonical weights {})",
        state.name,
        skin_faces.len(),
        weights.len()
    );
    let ctx = BodySurfaceContext {
        schema_version: BODY_SURFACE_SCHEMA_VERSION,
        asset_pack: pack.asset_pack.clone(),
        topology_sha256: pack.topology_sha256.clone(),
        body_hash,
        source,
        positions_mm,
        normals_mm,
        skin_faces,
        joint_names,
        weights,
        landmarks_mm,
    };
    ctx.validate()?;
    Ok(ctx)
}

pub fn extract_measurements(pack: &AssetPack) -> Result<Measurements> {
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    extract_measurements_impl(pack, &state, false)
}

/// Derive the same versioned measurement contract from an actually selected
/// CharacterState (preset, macro proportions, detail/morph values and part
/// assignments). Uses a wider robust limb/torso sampling window so low-poly
/// anatomical regions are not underestimated by sparse vertex slices; the
/// neutral fixture is never substituted for a live state.
pub fn extract_measurements_for_state(
    pack: &AssetPack,
    state: &CharacterState,
) -> Result<Measurements> {
    extract_measurements_impl(pack, state, true)
}

fn extract_measurements_impl(
    pack: &AssetPack,
    state: &CharacterState,
    robust: bool,
) -> Result<Measurements> {
    state
        .validate_identity(&pack.asset_pack, &pack.topology_sha256)
        .map_err(|e| anyhow::anyhow!(e))?;
    let ev = evaluate(pack, state).map_err(|e| anyhow::anyhow!(e))?;
    let base_positions = ev.pre_rig_positions.as_deref().unwrap_or(&ev.positions);
    let state_label = state.preset.clone().unwrap_or_else(|| state.name.clone());
    let source = format!(
        "Character Studio evaluated selected character state '{state_label}' ({}; detail controls {}, parts {}) + fitted LAS Humanoid v1 rig weights and sockets",
        state.name,
        state.detail.len(),
        state.parts.len()
    );
    let skin_id = pack
        .render
        .materials
        .iter()
        .find(|m| m.key == "skin")
        .map(|m| m.id)
        .context("canonical render mesh has no skin material")?;
    let mut used = vec![false; pack.base_positions.len()];
    for tri in &pack.render.triangle_sources {
        if tri.material != skin_id {
            continue;
        }
        for c in &tri.corners {
            if let Some(slot) = used.get_mut(c.vertex as usize) {
                *slot = true;
            }
        }
    }
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut roles: Vec<String> = Vec::new();
    let mut torso_points: Vec<[f64; 3]> = Vec::new();
    for vi in 0..pack.base_positions.len() {
        if !used[vi] {
            continue;
        }
        let x = base_positions[vi * 3] as f64 * 1000.0;
        let y = base_positions[vi * 3 + 1] as f64 * 1000.0;
        let z = base_positions[vi * 3 + 2] as f64 * 1000.0;
        let p = [-x, z, y];
        let entries = &pack.rig.weights[vi];
        let Some((jidx, _)) = entries
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        else {
            continue;
        };
        let joint = &pack.rig.spec.joints[*jidx as usize];
        let role = join_side(&joint.role, &joint.name);
        // The neutral fixture keeps its historical torso-role sample set;
        // selected-state extraction keeps all side/hip/shoulder skin in the
        // torso height band so enclosing garment fits cannot leak those verts.
        if robust {
            if p[1] >= 650.0 && p[1] <= 1550.0 {
                torso_points.push(round_vec(p, 2));
            }
        } else if ["pelvis", "spine_01", "spine_02", "chest"].contains(&joint.role.as_str()) {
            torso_points.push(round_vec(p, 2));
        }
        verts.push(p);
        roles.push(role);
    }
    ensure!(
        verts.len() > 1000,
        "too few canonical skin vertices: {}",
        verts.len()
    );
    let fitted = pack
        .rig
        .fit(base_positions)
        .map_err(|e| anyhow::anyhow!(e))?;
    let mut joints = BTreeMap::new();
    let mut joint_roles = BTreeMap::new();
    for j in &fitted.joints {
        let p = j.bind_head;
        joints.insert(
            j.name.clone(),
            round_vec([-p.x * 1000.0, p.z * 1000.0, p.y * 1000.0], 2),
        );
        joint_roles.insert(j.name.clone(), j.role.clone());
    }
    let rest_state = RigState::rest(&pack.rig.spec.rig_id);
    let rest_solve = pack
        .rig
        .solve_pose(&fitted, &rest_state)
        .map_err(|e| anyhow::anyhow!(e))?;
    let mut sockets = BTreeMap::new();
    for socket in if robust {
        pack.rig.evaluate_sockets(&rest_solve)
    } else {
        Vec::new()
    } {
        let convert_pos = |v: [f64; 3]| {
            let mm = |x: f64| (x * 1_000_000.0).round() / 1000.0;
            [-mm(v[0]), mm(v[2]), mm(v[1])]
        };
        let convert_axis = |v: [f64; 3]| [-v[0], v[2], v[1]];
        let axes = [
            convert_axis(socket.axes[0]),
            convert_axis(socket.axes[1]),
            convert_axis(socket.axes[2]),
        ];
        sockets.insert(
            socket.name.clone(),
            MeasurementSocket {
                name: socket.name.clone(),
                parent: socket.parent.clone(),
                position_mm: convert_pos(socket.position),
                axes,
            },
        );
    }
    let torso_roles = ["pelvis", "spine_01", "spine_02", "chest"];
    let any_role = |_r: &str| true;
    let torsomask = |r: &str| {
        if r.ends_with(".L") || r.ends_with(".R") {
            torso_roles.contains(&&r[..r.len() - 2])
        } else {
            torso_roles.contains(&r)
        }
    };
    let low_ys = [
        820.0, 850.0, 880.0, 910.0, 940.0, 970.0, 1000.0, 1030.0, 1060.0, 1090.0, 1120.0, 1150.0,
    ];
    let high_ys = [
        1180.0, 1210.0, 1240.0, 1270.0, 1300.0, 1320.0, 1335.0, 1350.0, 1370.0, 1390.0, 1410.0,
        1430.0,
    ];
    let xlim = |y: f64| {
        if y < 1342.0 {
            150.0
        } else if y < 1358.0 {
            110.0
        } else {
            70.0
        }
    };
    let torso_bin = if robust { 24.0 } else { 16.0 };
    let mut torso_sections = sections_for_y(
        &verts, &roles, &low_ys, torso_bin, None, true, &torsomask, true,
    );
    torso_sections.extend(sections_for_y(
        &verts,
        &roles,
        &high_ys,
        torso_bin,
        Some(&xlim),
        true,
        &any_role,
        true,
    ));
    let head_ys: Vec<f64> = (0..=14).map(|i| 1380.0 + 15.0 * i as f64).collect();
    let head_mask = |r: &str| r == "head";
    let head_sections = sections_for_y(
        &verts, &roles, &head_ys, 12.0, None, false, &head_mask, true,
    );
    let mut limbs = BTreeMap::new();
    for (side, sfx) in [("L", "Left"), ("R", "Right")] {
        limbs.insert(
            format!("upper_arm_{side}"),
            axis_sections(
                &verts,
                &roles,
                &joints,
                "upper_arm",
                &format!("mixamorig:{sfx}Arm"),
                &format!("mixamorig:{sfx}ForeArm"),
                if robust {
                    &[
                        -0.38, -0.32, -0.26, -0.2, -0.14, -0.08, -0.03, 0.02, 0.08, 0.14, 0.22,
                        0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0,
                    ]
                } else {
                    &[0.0, 0.15, 0.3, 0.5, 0.7, 0.9, 1.0]
                },
                side,
                if robust { 36.0 } else { 15.0 },
                robust,
            )?,
        );
        limbs.insert(
            format!("forearm_{side}"),
            axis_sections(
                &verts,
                &roles,
                &joints,
                "forearm",
                &format!("mixamorig:{sfx}ForeArm"),
                &format!("mixamorig:{sfx}Hand"),
                if robust {
                    &[
                        0.0, 0.08, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.95, 1.05,
                    ]
                } else {
                    &[0.0, 0.12, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0]
                },
                side,
                if robust { 36.0 } else { 15.0 },
                robust,
            )?,
        );
        limbs.insert(
            format!("thigh_{side}"),
            axis_sections(
                &verts,
                &roles,
                &joints,
                "thigh",
                &format!("mixamorig:{sfx}UpLeg"),
                &format!("mixamorig:{sfx}Leg"),
                if robust {
                    &[
                        0.0, 0.08, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.95, 1.05,
                    ]
                } else {
                    &[0.15, 0.25, 0.4, 0.6, 0.8, 1.0]
                },
                side,
                if robust { 36.0 } else { 15.0 },
                robust,
            )?,
        );
        limbs.insert(
            format!("shin_{side}"),
            axis_sections(
                &verts,
                &roles,
                &joints,
                "shin",
                &format!("mixamorig:{sfx}Leg"),
                &format!("mixamorig:{sfx}Foot"),
                if robust {
                    &[
                        0.0, 0.08, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.95, 1.0, 1.05,
                    ]
                } else {
                    &[0.0, 0.12, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0]
                },
                side,
                if robust { 36.0 } else { 15.0 },
                robust,
            )?,
        );
        limbs.insert(
            format!("foot_{side}"),
            axis_sections(
                &verts,
                &roles,
                &joints,
                "foot",
                &format!("mixamorig:{sfx}Foot"),
                &format!("mixamorig:{sfx}ToeBase"),
                if robust {
                    &[
                        -0.45, -0.35, -0.25, -0.15, -0.05, 0.05, 0.15, 0.25, 0.35, 0.45, 0.55,
                        0.65, 0.75, 0.85, 0.95, 1.05, 1.15, 1.25, 1.35, 1.45,
                    ]
                } else {
                    &[0.0, 0.3, 0.6, 0.9]
                },
                side,
                if robust { 16.0 } else { 15.0 },
                robust,
            )?,
        );
    }
    let mut body_bytes = Vec::with_capacity(base_positions.len() * 4);
    for v in base_positions {
        body_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let source_body_sha256 = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(pack.asset_pack.as_bytes());
        h.update([0]);
        h.update(pack.topology_sha256.as_bytes());
        h.update([0]);
        h.update(state_label.as_bytes());
        h.update([0]);
        h.update(state.materials.skin_srgb.as_bytes());
        h.update([0]);
        h.update(&body_bytes);
        hex::encode(h.finalize())
    };
    let measurement = Measurements {
        schema_version: MEASUREMENT_SCHEMA_VERSION,
        id: las_assetgen::measurements::DEFAULT_MEASUREMENTS_ID.to_string(),
        asset_pack: pack.asset_pack.clone(),
        topology_sha256: pack.topology_sha256.clone(),
        source,
        source_body_sha256,
        units: "mm".into(),
        up: "+Y".into(),
        front: "+Z".into(),
        left: "+X".into(),
        torso_sections,
        torso_points_mm: torso_points,
        head_sections,
        limbs,
        joints,
        joint_roles,
        sockets,
    };
    measurement.validate()?;
    Ok(measurement)
}

// ---------------------------------------------------------------------------
// Data-driven artwork collections (ENV-PROP-01, experimental)
// ---------------------------------------------------------------------------
// Recipes are authored outside the built-in character templates and stay
// authoritative as JSON files under their collection recipe roots. Studio
// exposes them through the embedded `collections.json` registry (edited by hand;
// `crates/assetgen/tests/props.rs` checks it against the recipe files) so selecting, inspecting, editing
// parameters, regenerating and exporting collection assets does not change the
// built-in template count.

const COLLECTIONS_REGISTRY_JSON: &str =
    include_str!("../../../crates/assetgen/recipes/collections.json");

fn env_props_repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collection_registry_entries() -> Vec<Value> {
    let registry: Value = serde_json::from_str(COLLECTIONS_REGISTRY_JSON)
        .unwrap_or_else(|_| json!({"schema_version": 1, "collections": []}));
    registry
        .get("collections")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn environment_prop_parameter_summary(recipe: &Value) -> Vec<Value> {
    let mut params = Vec::new();
    if let Some(map) = recipe.get("parameters").and_then(Value::as_object) {
        for (name, def) in map {
            let mut item = def.clone();
            if let Some(obj) = item.as_object_mut() {
                obj.insert("id".to_string(), Value::String(name.clone()));
            }
            params.push(item);
        }
    }
    params
}

fn collection_asset_catalog(entry: &Value) -> Vec<Value> {
    let root = env_props_repo_root();
    let collection = entry
        .get("collection")
        .and_then(Value::as_str)
        .unwrap_or("environment");
    let recipe_root = entry
        .get("recipe_root")
        .and_then(Value::as_str)
        .unwrap_or("crates/assetgen/recipes/environment");
    let mut out = Vec::new();
    let Some(assets) = entry.get("assets").and_then(Value::as_array) else {
        return out;
    };
    for asset in assets {
        let rel = asset.get("recipe").and_then(Value::as_str).unwrap_or("");
        let folder = std::path::Path::new(rel)
            .parent()
            .and_then(|p| p.strip_prefix(recipe_root).ok())
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .to_string();
        let mut item = json!({
            "asset_number": asset.get("asset_number"),
            "id": asset.get("id"),
            "name": asset.get("slug").and_then(Value::as_str).unwrap_or("Environment prop"),
            "slug": asset.get("slug"),
            "category_code": asset.get("category_code"),
            "category": asset.get("category"),
            "collection": collection,
            "status": "experimental",
            "folder": folder,
            "recipe": rel,
            "available": false,
        });
        if let Ok(text) = std::fs::read_to_string(root.join(rel)) {
            if let Ok(recipe) = serde_json::from_str::<Value>(&text) {
                let params = environment_prop_parameter_summary(&recipe);
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("available".into(), Value::Bool(true));
                    obj.insert(
                        "name".into(),
                        recipe.get("name").cloned().unwrap_or(Value::Null),
                    );
                    obj.insert(
                        "id".into(),
                        recipe.get("id").cloned().unwrap_or(Value::Null),
                    );
                    obj.insert(
                        "description".into(),
                        recipe.get("description").cloned().unwrap_or(Value::Null),
                    );
                    obj.insert(
                        "revision".into(),
                        recipe.get("revision").cloned().unwrap_or(Value::Null),
                    );
                    obj.insert("parameter_count".into(), json!(params.len()));
                    obj.insert("parameters".into(), Value::Array(params));
                    obj.insert(
                        "placement".into(),
                        recipe
                            .get("metadata")
                            .and_then(|m| m.get("placement"))
                            .cloned()
                            .unwrap_or(Value::Null),
                    );
                    if let Some(status) = recipe
                        .get("metadata")
                        .and_then(|m| m.get("status"))
                        .and_then(Value::as_str)
                    {
                        obj.insert("status".into(), Value::String(status.to_string()));
                    }
                }
            }
        }
        out.push(item);
    }
    out
}

/// Generic catalog view of all collections registered in `collections.json`.
pub fn collections_catalog() -> Vec<Value> {
    collection_registry_entries()
        .iter()
        .map(|entry| {
            let assets = collection_asset_catalog(entry);
            let mut summary = json!({
                "collection": entry.get("collection"),
                "slug": entry.get("slug"),
                "label": entry.get("label"),
                "title": entry.get("title"),
                "status": entry.get("status"),
                "asset_count": assets.len(),
                "evidence_dir": entry.get("evidence_dir"),
                "legacy_catalog_key": entry.get("legacy_catalog_key"),
                "legacy_recipe_route": entry.get("legacy_recipe_route"),
                "assets": assets,
            });
            if let Some(obj) = summary.as_object_mut() {
                if let Some(route) = entry
                    .get("legacy_recipe_route")
                    .and_then(Value::as_str)
                    .filter(|r| !r.is_empty())
                {
                    obj.insert(
                        "recipe_endpoint".into(),
                        json!(format!("/api/asset-generator/{route}/{{id}}")),
                    );
                } else if let Some(slug) = entry.get("slug").and_then(Value::as_str) {
                    obj.insert(
                        "recipe_endpoint".into(),
                        json!(format!(
                            "/api/asset-generator/collections/{slug}/recipes/{{id}}"
                        )),
                    );
                }
            }
            summary
        })
        .collect()
}

/// Summaries of the legacy ENV-PROP-01 environment prop collection. Reads the
/// authoritative recipe JSON files from this checkout at request time; entries
/// stay listed with `available: false` if a recipe file is absent.
pub fn environment_props_catalog() -> Vec<Value> {
    let entries = collection_registry_entries();
    let entry = entries
        .iter()
        .find(|e| e.get("legacy_catalog_key").and_then(Value::as_str) == Some("environment_props"))
        .or_else(|| {
            entries
                .iter()
                .find(|e| e.get("slug").and_then(Value::as_str) == Some("environment_props"))
        });
    entry.map(collection_asset_catalog).unwrap_or_default()
}

fn collection_recipe_for_entry(entry: &Value, id: &str) -> Result<Value> {
    let assets = entry
        .get("assets")
        .and_then(Value::as_array)
        .context("collection entry has no assets")?;
    let asset = assets
        .iter()
        .find(|asset| asset.get("id").and_then(Value::as_str) == Some(id))
        .with_context(|| format!("unknown collection recipe '{id}'"))?;
    let rel = asset
        .get("recipe")
        .and_then(Value::as_str)
        .context("collection asset entry is missing recipe path")?;
    let path = env_props_repo_root().join(rel);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read collection recipe {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("parse collection recipe {}", path.display()))
}

/// Load one full collection recipe by collection slug and stable recipe id,
/// using the embedded registry/manifest asset list as an allow-list.
pub fn collection_recipe(slug: &str, id: &str) -> Result<Value> {
    let entries = collection_registry_entries();
    let entry = entries
        .iter()
        .find(|e| e.get("slug").and_then(Value::as_str) == Some(slug))
        .with_context(|| format!("unknown collection '{slug}'"))?;
    collection_recipe_for_entry(entry, id)
}

/// Load one full ENV-PROP-01 recipe document by its stable recipe id, using
/// the embedded registry allow-list (no caller-supplied path joins).
pub fn environment_prop_recipe(id: &str) -> Result<Value> {
    let entries = collection_registry_entries();
    let entry = entries
        .iter()
        .find(|e| {
            e.get("legacy_recipe_route").and_then(Value::as_str) == Some("environment-props")
                || e.get("legacy_catalog_key").and_then(Value::as_str) == Some("environment_props")
                || e.get("slug").and_then(Value::as_str) == Some("environment_props")
        })
        .context("environment prop collection is not registered")?;
    collection_recipe_for_entry(entry, id)
}

pub fn catalog_json(measurements: &Measurements) -> Result<Value> {
    let templates: Result<Vec<Value>> = las_assetgen::recipe::builtin_templates()?
        .into_iter()
        .map(|(_, raw)| Ok(las_assetgen::recipe::template_summary(&raw)))
        .collect();
    Ok(json!({
        "schema_version": 1,
        "api_version": 1,
        "generator": "las-assetgen",
        "generator_version": las_assetgen::recipe::GENERATOR_VERSION,
        "recipe_schema_version": las_assetgen::recipe::RECIPE_SCHEMA_VERSION,
        "status": "experimental",
        "measurement": measurements.metadata(),
        "templates": templates?,
        "environment_props": environment_props_catalog(),
        "collections": collections_catalog(),
        "limits": {
            "max_recipe_body_bytes": MAX_RECIPE_BYTES,
            "max_components": MAX_COMPONENTS,
            "max_preview_triangles": MAX_PREVIEW_TRIANGLES,
        },
        "validation_phases": [
            "json_syntax",
            "recipe_schema",
            "parameter_resolution",
            "anatomical_references",
            "geometry_generation",
            "mesh_validation"
        ],
        "construction_methods": {
            "surface_conforming": "surface_conforming_strip against optional evaluated_body body surface context (geodesic surface route, width across skin, outward clearance/thickness, inherited LAS66 body weights, per-component clearance fitting)",
            "tailored_torso": "Sleeveless sewn pattern; standalone skin fit. Equipment Studio fits linen, gambeson, mail and rigid plate in order.",
            "independently_shaped": "loft/shell/coons/rail_panel for flowing skirts, loose sleeves and cloaks",
            "rigid_anatomical_shells": "rigid/articulated shells bound to canonical LAS66 joints",
            "combine_in_recipe": "components in one recipe may mix construction methods"
        },
        "body_context": {
            "optional": true,
            "required_for": ["surface_conforming_strip", "tailored_torso", "component fitting modes detect/conform_clearance"],
            "provided_by": "Equipment Studio selected evaluated character; Asset Generator API/CLI use the canonical neutral hm08 evaluated body context",
            "schema_version": las_assetgen::body_surface::BODY_SURFACE_SCHEMA_VERSION
        },
        "fitting": {
            "modes": ["off", "detect", "conform_clearance"],
            "unresolved_policy": "surface_conforming_strip and conform_clearance components reject generation on unresolved body intersections or below-clearance vertices",
            "reports": "component fitting reports include before/after body/equipment triangle intersection pairs, min clearance and moved vertex counts"
        },
        "gates": {
            "fitting_binding_masking": "MEC gate pending; surface-aware strip construction + opt-in clearance fitting implemented experimentally",
            "animation": "rest + sampled animation diagnostics; animation/cloth compatibility remains a separate gate",
            "optimization": "pending",
            "owner_visual_acceptance": "pending"
        },
        "ai_inference": false,
        "endpoints": {
            "catalog": "GET /api/asset-generator/catalog",
            "schema": "GET /api/asset-generator/schema",
            "validate": "POST /api/asset-generator/validate?preview=0|1",
            "template": "GET /api/asset-generator/templates/<id>",
            "environment_props": "GET /api/asset-generator/environment-props (list in catalog)",
            "environment_prop": "GET /api/asset-generator/environment-props/<id>",
            "collections": "GET /api/asset-generator/collections (list in catalog)",
            "collection_recipe": "GET /api/asset-generator/collections/<slug>/recipes/<id>",
            "generate": "POST /api/asset-generator/generate",
            "export": "POST /api/asset-generator/export?format=glb|obj|json|recipe",
            "recipes": "GET/POST /api/asset-generator/recipes",
            "recipe": "GET /api/asset-generator/recipes/<id>",
            "delete": "POST /api/asset-generator/recipes/delete"
        }
    }))
}

pub fn schema_json() -> Value {
    recipe_schema_json()
}

pub fn resolve_request_recipe(body: &Value) -> Result<Value> {
    if let Some(recipe) = body.get("recipe") {
        return Ok(recipe.clone());
    }
    let template_id = body
        .get("template_id")
        .and_then(Value::as_str)
        .context("request needs either 'recipe' or 'template_id'")?;
    let template = las_assetgen::recipe::get_builtin_template(template_id)?;
    let overrides: BTreeMap<String, Value> = body
        .get("parameter_values")
        .and_then(Value::as_object)
        .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    las_assetgen::recipe::merge_parameter_values(template, &overrides)
}

pub fn generate_request(
    body: &Value,
    measurements: &Measurements,
) -> Result<las_assetgen::generator::GenerationOutput> {
    generate_request_with_body(body, measurements, None)
}

pub fn generate_request_with_body(
    body: &Value,
    measurements: &Measurements,
    body_surface: Option<&BodySurfaceContext>,
) -> Result<las_assetgen::generator::GenerationOutput> {
    if body.get("template_id").is_none() && body.get("recipe").is_none() {
        bail!("request needs 'template_id' or 'recipe'");
    }
    let raw = resolve_request_recipe(body)?;
    las_assetgen::generator::generate_with_body(&raw, measurements, body_surface)
}

// ---------------------------------------------------------------------------
// Local generated-asset recipe store (experimental; never canonical assets)
// ---------------------------------------------------------------------------

pub fn store_dir_ready(dir: &std::path::Path) -> Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            ensure!(
                !meta.file_type().is_symlink(),
                "asset generator store must not be a symlink"
            );
            ensure!(meta.is_dir(), "asset generator store is not a directory");
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("create asset generator store {}", dir.display()))?;
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().context("file has no parent")?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("commit {}", path.display()))?;
    Ok(())
}

fn recipe_file(dir: &std::path::Path, id: &str) -> Result<std::path::PathBuf> {
    las_assetgen::recipe::validate_slug(id, "recipe id")?;
    Ok(dir.join(format!("{id}.json")))
}

fn recipe_meta_file(dir: &std::path::Path, id: &str) -> Result<std::path::PathBuf> {
    las_assetgen::recipe::validate_slug(id, "recipe id")?;
    Ok(dir.join(format!("{id}.meta.json")))
}

pub fn list_recipes(dir: &std::path::Path) -> Result<Vec<Value>> {
    let mut entries = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(entries);
    };
    let mut files: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.ends_with(".meta.json") || !name.ends_with(".json") {
            continue;
        }
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if las_assetgen::recipe::validate_slug(id, "recipe id").is_err() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes.len() > MAX_RECIPE_BYTES {
            continue;
        }
        let Ok(recipe) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let meta = std::fs::read(path.with_file_name(format!("{id}.meta.json")))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or(Value::Null);
        entries.push(json!({
            "id": recipe.get("id").cloned().unwrap_or(json!(id)),
            "name": recipe.get("name").cloned().unwrap_or(json!(id)),
            "category": recipe.get("category").cloned().unwrap_or(Value::Null),
            "revision": recipe.get("revision").cloned().unwrap_or(Value::Null),
            "description": recipe.get("description").cloned().unwrap_or(Value::Null),
            "status": "experimental",
            "meta": meta,
        }));
    }
    Ok(entries)
}

pub fn load_recipe(dir: &std::path::Path, id: &str) -> Result<Value> {
    let path = recipe_file(dir, id)?;
    let bytes = std::fs::read(&path).with_context(|| format!("read saved recipe '{id}'"))?;
    ensure!(
        bytes.len() <= MAX_RECIPE_BYTES,
        "saved recipe exceeds {MAX_RECIPE_BYTES} byte limit"
    );
    let value: Value = serde_json::from_slice(&bytes)?;
    Ok(value)
}

pub fn save_recipe(
    dir: &std::path::Path,
    raw: &Value,
    measurements: &Measurements,
) -> Result<Value> {
    save_recipe_with_body(dir, raw, measurements, None)
}

pub fn save_recipe_with_body(
    dir: &std::path::Path,
    raw: &Value,
    measurements: &Measurements,
    body_surface: Option<&BodySurfaceContext>,
) -> Result<Value> {
    store_dir_ready(dir)?;
    let (recipe, _) =
        las_assetgen::recipe::resolve_recipe_value(raw).context("validate recipe before saving")?;
    las_assetgen::recipe::validate_recipe(&recipe)?;
    let path = recipe_file(dir, &recipe.id)?;
    let meta_path = recipe_meta_file(dir, &recipe.id)?;
    let output = las_assetgen::generator::generate_with_body(raw, measurements, body_surface)
        .context("generate recipe for validation metadata before saving")?;
    let raw_bytes = serde_json::to_vec_pretty(raw)?;
    ensure!(
        raw_bytes.len() <= MAX_RECIPE_BYTES,
        "recipe exceeds local store size limit of {MAX_RECIPE_BYTES} bytes"
    );
    write_atomic(&path, &raw_bytes)?;
    let meta = json!({
        "schema_version": 1,
        "id": recipe.id,
        "revision": recipe.revision,
        "status": "experimental",
        "generator_version": output.generator_version,
        "recipe_sha256": output.recipe_sha256,
        "measurements": output.measurements,
        "validation": output.validation,
        "gates": output.gates,
        "saved_at_unix": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "note": "Local generated recipe store only; not promoted to canonical Character Studio parts. Experimental until MEC fitting/binding/animation/optimization and owner visual acceptance gates pass."
    });
    write_atomic(&meta_path, &serde_json::to_vec_pretty(&meta)?)?;
    Ok(json!({
        "ok": true,
        "id": recipe.id,
        "path": path.display().to_string(),
        "meta_path": meta_path.display().to_string(),
        "recipe_sha256": output.recipe_sha256,
        "validation_ok": output.validation.ok,
        "status": "experimental",
        "meta": meta,
    }))
}

pub fn delete_recipe(dir: &std::path::Path, id: &str) -> Result<bool> {
    let path = recipe_file(dir, id)?;
    let meta_path = recipe_meta_file(dir, id)?;
    if !path.is_file() {
        return Ok(false);
    }
    std::fs::remove_file(&path)?;
    if meta_path.is_file() {
        let _ = std::fs::remove_file(&meta_path);
    }
    Ok(true)
}
