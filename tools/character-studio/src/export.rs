//! Deterministic JSON and unrigged OBJ export of evaluated visible geometry.

use crate::assets::AssetPack;
use crate::morph::Evaluation;
use crate::preset::{CharacterState, PREVIEW_UNDERGARMENT_PART};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::fmt::Write as _;

pub fn export_state_json(state: &CharacterState) -> Result<String> {
    let mut saved = state.clone();
    for (id, profile) in [
        ("swept_ponytail", crate::hair_fit::PROFILE),
        ("short_swept", crate::attachments::SHORT_PROFILE),
        ("ash_swept", crate::attachments::ASH_PROFILE),
    ] {
        if let Some(serde_json::Value::Object(hair)) = saved.parts.get_mut(id) {
            hair.entry("fit_profile").or_insert(profile.into());
        }
    }
    serde_json::to_string_pretty(&saved).context("failed to serialize character state")
}

pub fn export_obj(
    pack: &AssetPack,
    state: &CharacterState,
    evaluation: &Evaluation,
) -> Result<String> {
    let part_visible = state
        .parts
        .get(PREVIEW_UNDERGARMENT_PART)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mut triangles: Vec<(String, u8, [crate::obj::Corner; 3])> = pack
        .render
        .triangle_sources
        .iter()
        .map(|t| {
            (
                pack.groups[t.group_id as usize].clone(),
                t.material,
                t.corners,
            )
        })
        .collect();
    if part_visible {
        for part in &pack.preview_parts {
            for corners in &part.corners {
                triangles.push((
                    "basic_undergarment_preview".to_string(),
                    part.material_id,
                    *corners,
                ));
            }
        }
    }
    let visible_group_count = pack
        .group_info
        .iter()
        .filter(|g| g.visible_in_preview)
        .count()
        + usize::from(part_visible && !pack.preview_parts.is_empty());

    let mut out = String::new();
    writeln!(out, "# Character Studio OBJ export (unrigged)")?;
    writeln!(out, "# asset_pack: {}", state.asset_pack)?;
    writeln!(out, "# topology_sha256: {}", state.topology_sha256)?;
    writeln!(
        out,
        "# canonical basis: metres, +X anatomical right, +Y forward, +Z up"
    )?;
    writeln!(
        out,
        "# mesh: {} canonical vertices, {} visible triangles, {} visible groups",
        pack.base_positions.len(),
        triangles.len(),
        visible_group_count
    )?;

    // Deduplicate visible canonical vertices and UV corners in deterministic
    // encounter order. OBJ may reorder/remap vertices; authoring state JSON
    // remains the canonical identity source.
    let mut vertex_map = HashMap::<u32, usize>::new();
    let mut vertex_order = Vec::<u32>::new();
    let mut uv_map = HashMap::<u32, usize>::new();
    let mut uv_order = Vec::<u32>::new();
    for (_, _, corners) in &triangles {
        for corner in corners {
            vertex_map.entry(corner.vertex).or_insert_with(|| {
                vertex_order.push(corner.vertex);
                vertex_order.len() - 1
            });
            uv_map.entry(corner.uv).or_insert_with(|| {
                uv_order.push(corner.uv);
                uv_order.len() - 1
            });
        }
    }
    for &canon in &vertex_order {
        let x = evaluation.positions[canon as usize * 3];
        let y = evaluation.positions[canon as usize * 3 + 1];
        let z = evaluation.positions[canon as usize * 3 + 2];
        writeln!(out, "v {x:.6} {y:.6} {z:.6}")?;
    }
    for &uv in &uv_order {
        let [u, v] = pack.base_uvs[uv as usize];
        writeln!(out, "vt {u:.6} {v:.6}")?;
    }

    let material_key = |id: u8| -> &'static str {
        pack.render
            .materials
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.key)
            .unwrap_or("skin")
    };
    let mut current_group: Option<&str> = None;
    let mut current_material: Option<u8> = None;
    for (group, material, corners) in &triangles {
        if current_group != Some(group.as_str()) {
            writeln!(out, "g {group}")?;
            current_group = Some(group.as_str());
        }
        if current_material != Some(*material) {
            writeln!(out, "usemtl {}", material_key(*material))?;
            current_material = Some(*material);
        }
        let mut parts = [String::new(), String::new(), String::new()];
        for (dst, corner) in parts.iter_mut().zip(corners.iter()) {
            let v = vertex_map[&corner.vertex] + 1;
            let vt = uv_map[&corner.uv] + 1;
            *dst = format!("{v}/{vt}");
        }
        writeln!(out, "f {} {} {}", parts[0], parts[1], parts[2])?;
    }
    Ok(out)
}
