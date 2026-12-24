use las_assetgen::diagnostics::validate_recipe_schema_value;
use las_assetgen::recipe::{resolve_recipe_value, validate_recipe};
use serde_json::{Value, json};

fn plate() -> Value {
    json!({
        "schema_version": 1, "id": "test.plate", "name": "Plate",
        "materials": {"steel": {"color": [0.4, 0.4, 0.4], "metal": 0.9, "stiffness": "rigid"}},
        "equipment_rig": {"schema_version": 1, "contract": "las_equipment_rig_v1",
            "base_rig": "LAS Humanoid v1"},
        "components": [{
            "id": "greave_L", "material": "steel",
            "anchor": {"type": "anatomical_joint", "joint": "mixamorig:LeftLeg"},
            "mirror": {"axis": "x", "as_id": "greave_R"},
            "geometry": {"type": "fitted_plate",
                "axis": {"from": "mixamorig:LeftLeg", "to": "mixamorig:LeftFoot"},
                "span": [0.2, 0.8], "arc_deg": [-100, 60], "columns": 8, "rows": 3,
                "clearance_mm": 3, "thickness_mm": 2},
            "rig": {"mode": "rigid_single_joint", "joint": "mixamorig:LeftLeg"}
        }]
    })
}

fn check(raw: &Value) -> Result<(), String> {
    let found = validate_recipe_schema_value(raw, false);
    if !found.is_empty() {
        return Err(format!("{found:?}"));
    }
    let (recipe, _) = resolve_recipe_value(raw).map_err(|e| format!("{e:#}"))?;
    validate_recipe(&recipe).map_err(|e| format!("{e:#}"))
}

#[test]
fn mirrored_plates_become_two_independent_fits() {
    check(&plate()).unwrap();
    let (recipe, _) = resolve_recipe_value(&plate()).unwrap();
    assert_eq!(recipe.components.len(), 2);
    let twin = serde_json::to_value(&recipe.components[1]).unwrap();
    assert_eq!(twin["id"], "greave_R");
    assert_eq!(twin["rig"]["joint"], "mixamorig:RightLeg");
    assert_eq!(twin["geometry"]["axis"]["to"], "mixamorig:RightFoot");
    assert_eq!(twin["geometry"]["arc_deg"], json!([-60.0, 100.0]));
}

#[test]
fn plates_and_rigid_materials_must_follow_one_joint() {
    let mut raw = plate();
    raw["components"][0]["rig"] = json!({"mode": "flexible_weighted"});
    raw["materials"]["steel"]
        .as_object_mut()
        .unwrap()
        .remove("stiffness");
    let err = check(&raw).unwrap_err();
    assert!(err.contains("exactly one joint"), "{err}");
    raw["materials"]["steel"]["stiffness"] = json!("rigid");
    raw["components"][0]["geometry"] =
        json!({"type": "box", "size": [10, 10, 10], "pos": [0, 0, 0]});
    let err = check(&raw).unwrap_err();
    assert!(err.contains("rigid material"), "{err}");
    // The same shape in a flexible material, such as mail, may still bend.
    raw["materials"]["steel"]["stiffness"] = json!("flexible");
    check(&raw).unwrap();
}

#[test]
fn plate_limits_are_checked_before_generation() {
    for (key, bad) in [
        ("columns", json!(2)),
        ("clearance_mm", json!(0)),
        ("max_lift_mm", json!(41)),
        ("relief_mm", json!(81)),
        ("span", json!([0.8, 0.2])),
        ("arc_deg", json!([-200, 20])),
        ("trim", json!([[10, 0.2, 0.8], [-10, 0.2, 0.8]])),
        ("unknown", json!(1)),
    ] {
        let mut raw = plate();
        raw["components"][0]["geometry"][key] = bad;
        assert!(check(&raw).is_err(), "{key}");
    }
}
