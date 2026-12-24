//! Studio side of rigid plates: stored poses, what lies beneath each plate,
//! refitting after edits, and rigidity measurements for the clip sweep.
use crate::equipment_studio::{CharacterData, CompiledPiece, PieceRecord, compile_piece_within};
use crate::glb::ExtraSkinnedMesh;
use anyhow::{Context, Result, ensure};
use las_assetgen::generator::GenerationOutput;
use las_assetgen::recipe::GeometrySpec;
use las_assetgen::rigid_armor::{
    FitWorld, OccupiedLayer, SweptPoses, edge_strain, rigid_deviation,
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
            GeometrySpec::TailoredTorso(_) | GeometrySpec::TailoredLower(_) => tailored = true,
            _ => {}
        }
    }
    ensure!(
        order.is_none() || !tailored,
        "keep fitted_plate and tailored garments in separate pieces"
    );
    Ok(order)
}

/// Joints the plates of a piece ride on.
fn plate_joints(record: &PieceRecord) -> Result<Vec<String>> {
    let raw: Value = serde_json::from_str(&record.recipe_text)?;
    let joint = |c: &Value| Some(c["rig"]["joint"].as_str()?.to_owned());
    let mut joints: Vec<_> = raw["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["geometry"]["type"] == "fitted_plate")
        .filter_map(joint)
        .collect();
    joints.sort();
    joints.dedup();
    Ok(joints)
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
        poses: SweptPoses::default(),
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
    for (_, r) in plates {
        world.poses = crate::motion_set::plate_poses(character, &plate_joints(r)?);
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
