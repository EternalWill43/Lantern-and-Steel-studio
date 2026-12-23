//! Single geometry authority: resolve authored parameters to target weights,
//! rebuild canonical positions from immutable base, compute smooth normals.

use crate::assets::AssetPack;
use crate::macro_model::resolve_macro_stack;
use crate::parts::{BodyMaskEvaluation, PartEvaluation};
use crate::preset::{
    CharacterState, LOOK_CLAY, LOOK_SKIN, PREVIEW_UNDERGARMENT_PART, parse_hex_srgb,
};
use crate::rig::RigEvaluation;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ActiveTarget {
    pub target: String,
    pub weight: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Evaluation {
    /// Canonical LAS positions, flat f32 array indexed by canonical vertex.
    pub positions: Vec<f32>,
    /// Canonical LAS smooth vertex normals, flat f32 array indexed by canonical vertex.
    pub normals: Vec<f32>,
    pub bounds: Bounds,
    pub active_targets: Vec<ActiveTarget>,
    pub parts_visible: Vec<String>,
    pub modular_parts: Vec<PartEvaluation>,
    pub body_mask: BodyMaskEvaluation,
    pub rig: Option<RigEvaluation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grip_pose: Option<crate::equipment::GripPoseReport>,
    pub equipment_reports: Vec<crate::equipment::EquipmentAuthoringReport>,
    #[serde(skip)]
    pub pre_rig_positions: Option<Vec<f32>>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedWeights {
    pub targets: Vec<ActiveTarget>,
}

pub fn resolve_state_weights(
    pack: &AssetPack,
    state: &CharacterState,
) -> Result<ResolvedWeights, String> {
    state.validate_identity(&pack.asset_pack, &pack.topology_sha256)?;
    state
        .macro_profile
        .validate_adult()
        .map_err(|e| format!("invalid macro profile: {e}"))?;
    parse_hex_srgb(&state.materials.skin_srgb).map_err(|e| format!("materials.skin_srgb: {e}"))?;
    parse_hex_srgb(&state.materials.eyes_srgb).map_err(|e| format!("materials.eyes_srgb: {e}"))?;
    if !matches!(
        state.materials.look.as_str(),
        LOOK_SKIN | LOOK_CLAY | crate::preset::LOOK_DEEP
    ) {
        return Err(format!(
            "materials.look='{}' is unsupported; expected skin, deep or clay",
            state.materials.look
        ));
    }
    pack.parts.validate_state_parts(&state.parts)?;
    let _ = PREVIEW_UNDERGARMENT_PART;
    if let Some(dyn_cfg) = &state.dynamics {
        dyn_cfg.validate()?;
    }
    if let Some(cloth_cfg) = &state.cloth {
        cloth_cfg.validate()?;
    }
    if let Some(rig_value) = &state.rig {
        pack.rig
            .parse_state(rig_value)
            .map_err(|e| format!("invalid rig state: {e}"))?;
    }

    let mut weights = BTreeMap::<String, f64>::new();
    let macro_stack = resolve_macro_stack(&pack.macro_config, &state.macro_profile)
        .map_err(|e| format!("failed to resolve macro profile: {e}"))?;
    for mw in &macro_stack {
        if pack.target_path(&mw.target).is_err() {
            return Err(format!(
                "unsupported macro combination: required target '{}' is absent from the pinned pack",
                mw.target
            ));
        }
        *weights.entry(mw.target.clone()).or_insert(0.0) += mw.weight;
    }
    for (id, &value) in &state.detail {
        if !value.is_finite() {
            return Err(format!("detail.{id} is not finite"));
        }
        let Some(control) = pack.catalog.controls.iter().find(|c| c.id == *id) else {
            return Err(format!("unknown detail control '{id}'"));
        };
        if value < control.min - 1e-9 || value > control.max + 1e-9 {
            return Err(format!(
                "detail.{id}={value} is outside [{}, {}]",
                control.min, control.max
            ));
        }
        if value.abs() < 1e-12 {
            continue;
        }
        let (target_rel, magnitude) = if control.min < 0.0 {
            if value > 0.0 {
                (control.positive.as_ref(), value)
            } else {
                (control.negative.as_ref(), -value)
            }
        } else if value > 0.0 {
            (control.positive.as_ref(), value)
        } else {
            (None, 0.0)
        };
        let Some(target_rel) = target_rel else {
            if magnitude > 0.0 {
                return Err(format!(
                    "detail.{id} has no target for the requested direction"
                ));
            }
            continue;
        };
        *weights.entry(target_rel.clone()).or_insert(0.0) += magnitude;
    }

    // Deterministic target order and omission of effectively-zero weights.
    let targets = weights
        .into_iter()
        .filter(|(_, w)| *w > 1e-12)
        .map(|(target, weight)| ActiveTarget { target, weight })
        .collect();
    Ok(ResolvedWeights { targets })
}

pub fn evaluate(pack: &AssetPack, state: &CharacterState) -> Result<Evaluation, String> {
    let resolved = resolve_state_weights(pack, state)?;
    let n = pack.base_positions.len();
    let mut pos = vec![[0.0_f64; 3]; n];
    for (i, p) in pack.base_positions.iter().enumerate() {
        pos[i] = [p[0] as f64, p[1] as f64, p[2] as f64];
    }
    for active in &resolved.targets {
        let target = pack
            .load_target_cached(&active.target)
            .map_err(|e| format!("failed to load target {}: {e}", active.target))?;
        for i in 0..target.len() {
            let idx = target.indices[i] as usize;
            let d = target.deltas[i];
            let w = active.weight;
            pos[idx][0] += d[0] as f64 * w;
            pos[idx][1] += d[1] as f64 * w;
            pos[idx][2] += d[2] as f64 * w;
        }
    }

    let mut positions = Vec::with_capacity(n * 3);
    for (i, p) in pos.iter().enumerate() {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            return Err(format!(
                "non-finite evaluated position at canonical vertex {i}"
            ));
        }
        positions.push(p[0] as f32);
        positions.push(p[1] as f32);
        positions.push(p[2] as f32);
    }

    // Optional Phase D rig: fit the owner Mixamo reference skeleton to these
    // canonical morphed landmarks, solve local pose deltas, and LBS-skin.
    let base_positions_for_parts = positions.clone();
    let mut rig_eval = None;
    let mut pre_rig_positions = None;
    let mut rig_warnings = Vec::<String>::new();
    let mut grip_pose = None;
    let mut equipment_reports = Vec::new();
    let mut fitted_for_parts = None;
    let mut solve_for_parts = None;
    if let Some(rig_value) = &state.rig {
        let mut rig_state = pack
            .rig
            .parse_state(rig_value)
            .map_err(|e| format!("invalid rig state: {e}"))?;
        let fitted = pack
            .rig
            .fit(&positions)
            .map_err(|e| format!("rig fit failed: {e}"))?;
        let (grip_report, mut reports) = crate::equipment::apply_grip_pose_with_authoring(
            pack,
            state,
            &mut rig_state,
            Some(&fitted),
            Some(&positions),
        )
        .map_err(|e| format!("equipment grip pose failed: {e}"))?;
        grip_pose = Some(grip_report);
        let solve = pack
            .rig
            .solve_pose(&fitted, &rig_state)
            .map_err(|e| format!("rig pose failed: {e}"))?;
        crate::equipment::fill_equipment_report_world(&mut reports, Some(&fitted), Some(&solve));
        equipment_reports = reports;
        let started = std::time::Instant::now();
        let skinned = pack
            .rig
            .skin(&fitted, &solve, &positions)
            .map_err(|e| format!("skin failed: {e}"))?;
        let skin_ms = started.elapsed().as_secs_f64() * 1000.0;
        let evaluation = pack
            .rig
            .joint_evaluations(&fitted, &solve, skin_ms, &rig_state);
        rig_warnings.extend(evaluation.warnings.iter().cloned());
        rig_eval = Some(evaluation);
        pre_rig_positions = Some(positions.clone());
        positions = skinned;
        // Normals/bounds must be computed from the posed skinned positions.
        for (i, chunk) in positions.chunks_exact(3).enumerate() {
            pos[i] = [chunk[0] as f64, chunk[1] as f64, chunk[2] as f64];
        }
        fitted_for_parts = Some(fitted);
        solve_for_parts = Some(solve);
    } else if state.parts.iter().any(|(id, inst)| {
        inst["visible"] == true
            && pack
                .parts
                .get(id)
                .is_some_and(|p| p.attachment.is_some() || p.part_id == "cc0_elegant_blouse")
    }) {
        let fitted = pack.rig.fit(&positions)?;
        let mut rest_state = crate::rig::RigState::rest(&pack.rig.spec.rig_id);
        let (rest_grip, mut reports) = crate::equipment::apply_grip_pose_with_authoring(
            pack,
            state,
            &mut rest_state,
            Some(&fitted),
            Some(&positions),
        )
        .map_err(|e| format!("equipment grip pose failed: {e}"))?;
        grip_pose = Some(rest_grip);
        if let Ok(rest_solve) = pack.rig.solve_pose(&fitted, &rest_state) {
            crate::equipment::fill_equipment_report_world(
                &mut reports,
                Some(&fitted),
                Some(&rest_solve),
            );
        } else {
            crate::equipment::fill_equipment_report_world(&mut reports, Some(&fitted), None);
        }
        equipment_reports = reports;
        fitted_for_parts = Some(fitted);
    }
    let (modular_parts, body_mask) = pack
        .parts
        .evaluate_state(
            &state.parts,
            &base_positions_for_parts,
            fitted_for_parts.as_ref(),
            solve_for_parts.as_ref(),
            pack.render.triangle_count,
            Some((&base_positions_for_parts, &pack.render)),
        )
        .map_err(|e| format!("modular part evaluation failed: {e}"))?;

    // Smooth normals are accumulated per canonical vertex across all visible
    // triangles so UV seam duplicates keep continuous shading.
    let mut accum = vec![[0.0_f64; 3]; n];
    let mut visible = vec![false; n];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut degenerate = 0usize;
    for tri in &pack.render.triangle_sources {
        let a = tri.corners[0].vertex as usize;
        let b = tri.corners[1].vertex as usize;
        let c = tri.corners[2].vertex as usize;
        for &idx in &[a, b, c] {
            visible[idx] = true;
            for k in 0..3 {
                min[k] = min[k].min(pos[idx][k]);
                max[k] = max[k].max(pos[idx][k]);
            }
        }
        let p0 = pos[a];
        let p1 = pos[b];
        let p2 = pos[c];
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        if nx * nx + ny * ny + nz * nz < 1e-20 {
            degenerate += 1;
            continue;
        }
        for &idx in &[a, b, c] {
            accum[idx][0] += nx;
            accum[idx][1] += ny;
            accum[idx][2] += nz;
        }
    }

    // Optional preview part triangles contribute normals for their canonical
    // helper-shell vertices without changing bounds or canonical topology.
    for part in &pack.preview_parts {
        for tri in &part.corners {
            let a = tri[0].vertex as usize;
            let b = tri[1].vertex as usize;
            let c = tri[2].vertex as usize;
            let p0 = pos[a];
            let p1 = pos[b];
            let p2 = pos[c];
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let nx = e1[1] * e2[2] - e1[2] * e2[1];
            let ny = e1[2] * e2[0] - e1[0] * e2[2];
            let nz = e1[0] * e2[1] - e1[1] * e2[0];
            for &idx in &[a, b, c] {
                accum[idx][0] += nx;
                accum[idx][1] += ny;
                accum[idx][2] += nz;
            }
        }
    }

    let mut normals = vec![0.0_f32; n * 3];
    let mut zero_normals = 0usize;
    for i in 0..n {
        let a = accum[i];
        let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if len > 1e-12 {
            normals[i * 3] = (a[0] / len) as f32;
            normals[i * 3 + 1] = (a[1] / len) as f32;
            normals[i * 3 + 2] = (a[2] / len) as f32;
        } else if visible[i] {
            zero_normals += 1;
        }
    }

    if !min[0].is_finite() || !max[0].is_finite() {
        return Err("no visible geometry was evaluated".to_string());
    }
    for part in &modular_parts {
        if part.visible {
            for k in 0..3 {
                min[k] = min[k].min(part.bounds.min[k] as f64);
                max[k] = max[k].max(part.bounds.max[k] as f64);
            }
        }
    }
    let mut warnings = Vec::new();
    if degenerate > 0 {
        warnings.push(format!("{degenerate} degenerate visible triangles"));
    }
    if zero_normals > 0 {
        warnings.push(format!(
            "{zero_normals} visible vertices have no finite normal"
        ));
    }
    warnings.extend(rig_warnings);

    let parts_visible = state
        .parts
        .iter()
        .filter_map(|(id, v)| {
            let visible = v.as_bool() == Some(true)
                || (v.is_object() && v.get("visible").and_then(|x| x.as_bool()) == Some(true));
            visible.then(|| id.clone())
        })
        .collect();

    Ok(Evaluation {
        positions,
        normals,
        bounds: Bounds {
            min: [min[0] as f32, min[1] as f32, min[2] as f32],
            max: [max[0] as f32, max[1] as f32, max[2] as f32],
        },
        active_targets: resolved.targets,
        parts_visible,
        modular_parts,
        body_mask,
        rig: rig_eval,
        grip_pose,
        equipment_reports,
        pre_rig_positions,
        warnings,
    })
}
