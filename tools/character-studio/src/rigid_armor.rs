//! Studio side of rigid plates: stored poses, what lies beneath each plate,
//! refitting after edits, and rigidity measurements for the clip sweep.
use crate::assets::AssetPack;
use crate::equipment_studio::{CharacterData, CompiledPiece, PieceRecord, compile_piece_within};
use crate::fighter::FighterClip;
use crate::glb::ExtraSkinnedMesh;
use crate::rig::{FittedRig, RigSolve};
use anyhow::{Context, Result, ensure};
use glam::{DMat4, DVec3};
use las_assetgen::generator::GenerationOutput;
use las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS;
use las_assetgen::recipe::GeometrySpec;
use las_assetgen::rigid_armor::{
    FitWorld, OccupiedLayer, Rigid, SweptPoses, edge_strain, rigid_deviation,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Example pieces in the order they are worn.
pub const FITTED: [(&str, &str); 5] = [
    (
        "cuirass",
        include_str!("../assets/equipment_studio/fixtures/fitted_cuirass.json"),
    ),
    (
        "shoulders",
        include_str!("../assets/equipment_studio/fixtures/fitted_pauldrons.json"),
    ),
    (
        "forearms",
        include_str!("../assets/equipment_studio/fixtures/fitted_vambraces.json"),
    ),
    (
        "shins",
        include_str!("../assets/equipment_studio/fixtures/fitted_greaves.json"),
    ),
    (
        "head",
        include_str!("../assets/equipment_studio/fixtures/fitted_helmet.json"),
    ),
];

/// Each equipment pivot relative to its base joint, and its driving joint.
/// Interpolating the whole local transform keeps it rigid in every pose.
pub(crate) fn pivot_locals(
    fitted: &FittedRig,
    solve: &RigSolve,
) -> [(usize, usize, DMat4); EQUIPMENT_PIVOTS.len()] {
    let find = |name: &str| {
        let at = fitted.joints.iter().position(|j| j.name == name);
        at.expect("LAS66 joint")
    };
    EQUIPMENT_PIVOTS.map(|p| {
        let (base, driver) = (find(p.base), find(p.driver));
        let part = |b: DMat4, d: DMat4| {
            let (_, r, t) = (b.inverse() * d).to_scale_rotation_translation();
            (r, t)
        };
        let (r0, t0) = part(
            fitted.joints[base].bind_world,
            fitted.joints[driver].bind_world,
        );
        let (r1, t1) = part(solve.posed_world[base], solve.posed_world[driver]);
        let local = DMat4::from_rotation_translation(r0.slerp(r1, p.share), t0.lerp(t1, p.share));
        (base, driver, local)
    })
}

/// Rest-to-posed matrix of every LAS66 joint, then of the equipment pivots.
pub(crate) fn skin_matrices(fitted: &FittedRig, solve: &RigSolve) -> Vec<DMat4> {
    let joints = fitted.joints.iter().zip(&solve.posed_world);
    joints
        .map(|(j, posed)| *posed * j.bind_world.inverse())
        .chain(pivot_locals(fitted, solve).map(|(base, driver, local)| {
            solve.posed_world[base] * local * fitted.joints[driver].bind_world.inverse()
        }))
        .collect()
}

/// Joint names in the order of `skin_matrices`.
pub(crate) fn palette(pack: &AssetPack) -> Vec<String> {
    let joints = pack.rig.spec.joints.iter().map(|j| j.name.clone());
    joints
        .chain(EQUIPMENT_PIVOTS.map(|p| p.name.to_string()))
        .collect()
}

/// Joint transforms of every stored sample in the generator's mm frame.
pub(crate) fn swept_poses(
    pack: &AssetPack,
    fitted: &FittedRig,
    clips: &[FighterClip],
) -> Result<SweptPoses> {
    // Canonical metres (x, y, z) are generator millimetres (-x, z, y).
    let canonical = |p: DVec3| DVec3::new(-p.x, p.z, p.y) * 0.001;
    let convert = |m: DMat4| -> Rigid {
        let at = |p: DVec3| {
            let q = m.transform_point3(canonical(p)) * 1000.;
            DVec3::new(-q.x, q.z, q.y)
        };
        let o = at(DVec3::ZERO);
        let axes = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| at(a * 1000.) - o);
        std::array::from_fn(|r| {
            [
                axes[0][r] * 0.001,
                axes[1][r] * 0.001,
                axes[2][r] * 0.001,
                o[r],
            ]
        })
    };
    let mut samples = Vec::new();
    for state in clips.iter().flat_map(|c| &c.states) {
        let solve = pack
            .rig
            .solve_pose(fitted, state)
            .map_err(|e| anyhow::anyhow!(e))?;
        samples.push(
            skin_matrices(fitted, &solve)
                .into_iter()
                .map(convert)
                .collect(),
        );
    }
    Ok(SweptPoses {
        joints: palette(pack),
        samples,
    })
}

/// Stacking order of a piece containing fitted plates.
fn stack(record: &PieceRecord) -> Result<Option<u32>> {
    // Keep ordinary pieces free of a second full parse.
    if !record.recipe_text.contains("fitted_plate") {
        return Ok(None);
    }
    let raw: Value = serde_json::from_str(&record.recipe_text)?;
    let (recipe, _) = las_assetgen::recipe::resolve_recipe_value(&raw)?;
    let mut order = None;
    let mut tailored = false;
    for c in recipe.components.iter().filter(|c| c.enabled) {
        match &c.geometry {
            GeometrySpec::FittedPlate(spec) => order = order.max(Some(spec.stack)),
            GeometrySpec::TailoredTorso(_)
            | GeometrySpec::TailoredLower(_)
            | GeometrySpec::TailoredArm(_) => tailored = true,
            _ => {}
        }
    }
    ensure!(
        order.is_none() || !tailored,
        "keep fitted_plate and tailored garments in separate pieces"
    );
    Ok(order)
}

/// Stacking order a compiled piece was fitted with.
fn compiled_stack(cp: &CompiledPiece) -> Option<u32> {
    let components = cp.raw_recipe["components"].as_array()?;
    components
        .iter()
        .filter(|c| c["geometry"]["type"] == "fitted_plate" && c["enabled"] != false)
        .map(|c| c["geometry"]["stack"].as_u64().unwrap_or(0) as u32)
        .max()
}

pub(crate) fn is_plate(record: &PieceRecord) -> Result<bool> {
    Ok(stack(record)?.is_some())
}

pub(crate) fn any_plates(records: &[PieceRecord]) -> Result<bool> {
    for r in records {
        if is_plate(r)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn occupy(cp: &CompiledPiece, layers: &mut Vec<OccupiedLayer>) {
    for (g, skinned) in cp.output.meshes.iter().zip(&cp.extra_meshes) {
        layers.push(OccupiedLayer {
            name: skinned.name.clone(),
            verts: g.mesh.verts.clone(),
            faces: g.mesh.faces.clone(),
            weights: skinned.weights.clone(),
            solid: skinned.extras["component_geometry"] == "fitted_plate"
                || !skinned.extras["plate_section"].is_null(),
        });
    }
}

/// Refit every plate over the garments and plates now beneath it. Results go
/// to `staged`, so a rejected plate leaves the previous outfit untouched.
pub(crate) fn refit_plates(
    character: &CharacterData,
    records: &[PieceRecord],
    previous: &BTreeMap<String, CompiledPiece>,
    changed: Option<&str>,
    staged: &mut BTreeMap<String, CompiledPiece>,
) -> Result<()> {
    let mut plates = Vec::new();
    for r in records {
        if let Some(order) = stack(r)? {
            plates.push((order, r));
        }
    }
    if plates.is_empty() {
        return Ok(());
    }
    // Slot names break ties, so the order of edits never changes the fit.
    plates.sort_by_key(|(order, r)| (*order, r.slot.clone()));
    let slots: BTreeSet<_> = plates.iter().map(|(_, r)| &r.slot).collect();
    let mut world = FitWorld {
        poses: character.swept.clone(),
        layers: vec![],
    };
    for r in records
        .iter()
        .filter(|r| r.equipped && !slots.contains(&r.slot))
    {
        let cp = staged
            .get(&r.slot)
            .or_else(|| previous.get(&r.slot))
            .with_context(|| format!("missing fitted piece '{}'", r.slot))?;
        occupy(cp, &mut world.layers);
    }
    // A plate only rests on what lies beneath it, so editing one leaves the
    // plates stacked before both its old and its new place alone.
    let first = changed.map_or(0, |slot| {
        let place = |order: u32| {
            plates
                .iter()
                .position(|(o, r)| (*o, r.slot.as_str()) >= (order, slot))
                .unwrap_or(plates.len())
        };
        let Some(now) = plates.iter().find(|(_, r)| r.slot == slot) else {
            return 0;
        };
        match previous.get(slot) {
            Some(cp) => compiled_stack(cp).map_or(0, |old| place(old).min(place(now.0))),
            None => place(now.0),
        }
    });
    for (i, (_, r)) in plates.into_iter().enumerate() {
        if i < first
            && let Some(kept) = previous.get(&r.slot)
        {
            if r.equipped {
                occupy(kept, &mut world.layers);
            }
            continue;
        }
        let cp = compile_piece_within(character, r, None, Some(&world))
            .with_context(|| format!("fit rigid slot '{}'", r.slot))?;
        if r.equipped {
            occupy(&cp, &mut world.layers);
        }
        staged.insert(r.slot.clone(), cp);
    }
    Ok(())
}

/// Name metal shells whose skin weights will bend them.
pub(crate) fn stretch_warnings(output: &GenerationOutput) -> Vec<String> {
    let Some(rig) = &output.rig else {
        return vec![];
    };
    output
        .components
        .iter()
        .filter(|c| {
            let metal = output.materials.get(&c.material).is_some_and(|m| {
                m.stiffness.is_none()
                    && m.metal >= 0.5
                    && m.texture_set
                        .as_ref()
                        .and_then(|t| output.texture_sets.get(t))
                        .is_none_or(|t| t.pattern != "mail")
            });
            metal
                && rig
                    .component_rigs
                    .iter()
                    .any(|r| r.component_id == c.id && r.mode == "flexible_weighted")
        })
        .map(|c| {
            format!(
                "metal component '{}' uses flexible_weighted and will stretch in motion; use fitted_plate or rigid_single_joint",
                c.id
            )
        })
        .collect()
}

/// Worst values of one mesh over a clip.
#[derive(Default)]
struct Bend {
    plate: bool,
    single_joint: bool,
    edge_change_mm: f64,
    edge_strain: f64,
    solid_deviation_mm: f64,
}

#[derive(Default)]
pub(crate) struct Rigidity(BTreeMap<String, Bend>);

impl Rigidity {
    pub(crate) fn record(&mut self, mesh: &ExtraSkinnedMesh, posed: &[[f64; 3]], f: &[[u32; 3]]) {
        let rest: Vec<_> = mesh
            .positions_canonical_m
            .iter()
            .map(|p| p.map(f64::from))
            .collect();
        let (change, ratio) = edge_strain(&rest, posed, f);
        let away = rigid_deviation(&rest, posed);
        if !self.0.contains_key(&mesh.name) {
            let single_joint = mesh.weights.first().is_some_and(|first| {
                first.len() == 1
                    && mesh
                        .weights
                        .iter()
                        .all(|w| w.len() == 1 && w[0].0 == first[0].0)
            });
            let bend = Bend {
                plate: mesh.extras["component_geometry"] == "fitted_plate",
                single_joint,
                ..Bend::default()
            };
            self.0.insert(mesh.name.clone(), bend);
        }
        let b = self.0.get_mut(&mesh.name).unwrap();
        b.edge_change_mm = b.edge_change_mm.max(change * 1000.);
        b.edge_strain = b.edge_strain.max(ratio);
        b.solid_deviation_mm = b.solid_deviation_mm.max(away * 1000.);
    }

    /// Fold another sample's worst values into this one.
    pub(crate) fn merge(&mut self, other: Rigidity) {
        for (name, o) in other.0 {
            match self.0.get_mut(&name) {
                Some(b) => {
                    b.edge_change_mm = b.edge_change_mm.max(o.edge_change_mm);
                    b.edge_strain = b.edge_strain.max(o.edge_strain);
                    b.solid_deviation_mm = b.solid_deviation_mm.max(o.solid_deviation_mm);
                }
                None => {
                    self.0.insert(name, o);
                }
            }
        }
    }

    pub(crate) fn report(&self) -> Value {
        self.0
            .iter()
            .map(|(name, b)| {
                json!({"mesh":name,"plate":b.plate,"single_joint":b.single_joint,
                    "max_edge_change_mm":b.edge_change_mm,"max_edge_strain":b.edge_strain,
                    "max_solid_deviation_mm":b.solid_deviation_mm})
            })
            .collect()
    }
}
