use las_assetgen::export::{export_json, glb_bytes, obj_bytes};
use las_assetgen::generator::{GenerationOutput, generate, preview_json};
use las_assetgen::measurements::Measurements;
use las_assetgen::recipe::{
    builtin_templates, get_builtin_template, merge_parameter_values, resolve_recipe_value,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn fixture_measurements() -> Measurements {
    serde_json::from_str(include_str!("fixtures/hm08_measurements.json")).unwrap()
}

fn reference_metrics() -> Value {
    serde_json::from_str(include_str!("fixtures/reference_metrics.json")).unwrap()
}

fn assert_bounds_close(actual: Option<[f64; 6]>, expected: &Value, tol_mm: f64, label: &str) {
    let actual = actual.unwrap_or_else(|| panic!("{label}: no bounds"));
    for (i, exp) in expected.as_array().unwrap().iter().enumerate() {
        let exp = exp.as_f64().unwrap();
        let diff = (actual[i] - exp).abs();
        assert!(
            diff <= tol_mm,
            "{label}: bounds[{i}] actual {:.4} expected {:.4} diff {:.4} > {tol_mm}",
            actual[i],
            exp,
            diff
        );
    }
}

fn generate_template(id: &str, meas: &Measurements) -> GenerationOutput {
    let raw = get_builtin_template(id).unwrap();
    generate(&raw, meas).unwrap_or_else(|e| panic!("generate {id}: {e:#}"))
}

#[test]
fn builtin_templates_resolve_and_validate() {
    let templates = builtin_templates().unwrap();
    assert_eq!(templates.len(), 6);
    for (id, raw) in templates {
        let (recipe, resolved) = resolve_recipe_value(&raw).unwrap();
        assert_eq!(recipe.id, id);
        assert_eq!(recipe.schema_version, 1);
        assert!(!recipe.components.is_empty());
        assert!(resolved.get("components").is_some());
    }
}

#[test]
fn templates_match_prisma_reference_metrics() {
    let meas = fixture_measurements();
    meas.validate().unwrap();
    let refs = reference_metrics();
    for id in ["dress.kirtle", "dress.dark_elf"] {
        let out = generate_template(id, &meas);
        let expected = &refs["dresses"][id];
        assert_eq!(
            out.validation.total_triangles as u64,
            expected["triangles"].as_u64().unwrap(),
            "{id} triangles"
        );
        assert_eq!(
            out.validation.total_vertices as u64,
            expected["vertices"].as_u64().unwrap(),
            "{id} vertices"
        );
        assert_bounds_close(out.validation.bounds_mm, &expected["bounds_mm"], 0.5, id);
        assert!(
            out.validation.ok,
            "{id} validation warnings: {:?}",
            out.validation.warnings
        );
        assert!(
            out.validation.warnings.is_empty(),
            "{id} warnings: {:?}",
            out.validation.warnings
        );
        assert_eq!(out.validation.status, "experimental");
        assert_eq!(out.gates["experimental"], true);
        assert_eq!(out.gates["fit_validated"], false);
        assert_eq!(out.gates["binding_validated"], false);
    }
    for id in ["armor.steel", "armor.gothic"] {
        let out = generate_template(id, &meas);
        let expected = &refs["armor"][id];
        assert!(
            out.validation.ok,
            "{id} validation warnings: {:?}",
            out.validation.warnings
        );
        assert!(
            out.validation.warnings.is_empty(),
            "{id} warnings: {:?}",
            out.validation.warnings
        );
        assert_equal_components(&out, expected, id);
    }
}

fn assert_equal_components(out: &GenerationOutput, expected: &Value, label: &str) {
    let comps = expected["components"].as_object().unwrap();
    let mut checked = 0usize;
    for (name, exp) in comps {
        let comp = out
            .components
            .iter()
            .find(|c| c.id == *name)
            .unwrap_or_else(|| panic!("{label}: missing component {name}"));
        assert_eq!(
            comp.triangles as u64,
            exp["triangles"].as_u64().unwrap(),
            "{label}/{name} triangles"
        );
        assert_eq!(
            comp.vertices as u64,
            exp["vertices"].as_u64().unwrap(),
            "{label}/{name} vertices"
        );
        assert_bounds_close(
            comp.bounds_mm,
            &exp["bounds_mm"],
            1.0,
            &format!("{label}/{name}"),
        );
        checked += 1;
    }
    assert_eq!(checked, 13, "{label}: expected 13 modular components");
    assert_bounds_close(out.validation.bounds_mm, &expected["bounds_mm"], 1.0, label);
}

#[test]
fn generation_is_deterministic_and_gates_are_experimental() {
    let meas = fixture_measurements();
    for id in [
        "dress.kirtle",
        "dress.dark_elf",
        "armor.steel",
        "armor.gothic",
    ] {
        let a = generate_template(id, &meas);
        let b = generate_template(id, &meas);
        assert_eq!(
            preview_json(&a),
            preview_json(&b),
            "{id} preview determinism"
        );
        assert_eq!(
            glb_bytes(&a).unwrap(),
            glb_bytes(&b).unwrap(),
            "{id} GLB determinism"
        );
        assert_eq!(obj_bytes(&a), obj_bytes(&b), "{id} OBJ determinism");
        assert_eq!(a.gates["owner_visual_acceptance"], false);
        assert_eq!(a.gates["animation_validated"], false);
        assert_eq!(a.gates["optimization_validated"], false);
        assert!(
            a.components.iter().all(|c| c.anchor.is_some()),
            "{id} anchors missing"
        );
        for diag in &a.validation.per_mesh {
            assert!(
                diag.face_normal_agreement_fraction > 0.5,
                "{id}/{} vertex normals disagree with face winding ({:.3})",
                diag.name,
                diag.face_normal_agreement_fraction
            );
        }
    }
}

#[test]
fn parameter_overrides_and_recipe_composition_work() {
    let meas = fixture_measurements();
    let base_raw = get_builtin_template("dress.kirtle").unwrap();
    let base = generate(&base_raw, &meas).unwrap();
    let mut overrides = BTreeMap::new();
    overrides.insert("fit_margin".to_string(), json!(16.0));
    overrides.insert("linen_color".to_string(), json!([0.5, 0.25, 0.1]));
    let modified = merge_parameter_values(base_raw.clone(), &overrides).unwrap();
    let out = generate(&modified, &meas).unwrap();
    assert_eq!(
        out.validation.total_triangles,
        base.validation.total_triangles
    );
    assert_eq!(out.materials["linen"].color, [0.5, 0.25, 0.1]);
    assert_eq!(out.raw_recipe["parameter_values"]["fit_margin"], 16.0);
    // Resolved fit operation carries the overridden margin into torso sections.
    let resolved_margin = &out.resolved_recipe["components"][0]["geometry"]["sections"]["margin"];
    assert_eq!(resolved_margin, &json!(16.0));
    let base_margin = &base.resolved_recipe["components"][0]["geometry"]["sections"]["margin"];
    assert_eq!(base_margin, &json!(8.0));
    // Geometry-affecting integer override changes tessellation deterministically.
    let mut overrides = BTreeMap::new();
    overrides.insert("sides".to_string(), json!(120));
    let low = generate(
        &merge_parameter_values(base_raw, &overrides).unwrap(),
        &meas,
    )
    .unwrap();
    assert!(low.validation.total_triangles < base.validation.total_triangles);
    assert!(low.validation.ok);
}

#[test]
fn invalid_recipes_are_rejected() {
    let meas = fixture_measurements();
    let raw = get_builtin_template("dress.kirtle").unwrap();
    // Unknown parameter override.
    let mut bad = raw.clone();
    bad["parameter_values"] = json!({"does_not_exist": 1});
    assert!(generate(&bad, &meas).is_err());
    // Duplicate component id.
    let mut bad = raw.clone();
    let dup = bad["components"][0].clone();
    bad["components"].as_array_mut().unwrap().push(dup);
    assert!(generate(&bad, &meas).is_err());
    // Unknown material on a component.
    let mut bad = raw.clone();
    bad["components"][0]["material"] = json!("missing_material");
    assert!(generate(&bad, &meas).is_err());
    // Unresolved placeholder.
    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["sides"] = json!("$no_such_param");
    let err = generate(&bad, &meas).unwrap_err().to_string();
    assert!(err.contains("unknown recipe parameter"), "{err}");
    // Invalid section order.
    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["sections"] = json!([[100.0, 1.0, 1.0, 1.0, 0.0, 2.0]]);
    assert!(generate(&bad, &meas).is_err());
    // Unsupported mirror axis.
    let mut bad = raw.clone();
    bad["components"][0]["mirror"] = json!({"axis": "y", "as_id": "other"});
    assert!(generate(&bad, &meas).is_err());
}

#[test]
fn exports_carry_recipe_metadata_and_valid_glb_structure() {
    let meas = fixture_measurements();
    let out = generate_template("armor.gothic", &meas);
    let glb = glb_bytes(&out).unwrap();
    assert_eq!(&glb[0..4], b"glTF");
    let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
    let total = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
    assert_eq!(version, 2);
    assert_eq!(total, glb.len());
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    assert_eq!(&glb[16..20], b"JSON");
    let doc: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    assert_eq!(doc["asset"]["version"], "2.0");
    assert_eq!(doc["extras"]["assetGenerator"]["status"], "experimental");
    assert_eq!(
        doc["extras"]["assetGenerator"]["gates"]["owner_visual_acceptance"],
        false
    );
    assert_eq!(doc["extras"]["recipe"]["id"], "armor.gothic");
    assert!(doc["meshes"].as_array().unwrap().len() > 10);
    assert!(
        doc["accessors"].as_array().unwrap().len() >= doc["meshes"].as_array().unwrap().len() * 4
    );
    let obj = String::from_utf8(obj_bytes(&out)).unwrap();
    assert!(obj.contains("# status: experimental"));
    assert!(obj.contains("v "));
    assert!(obj.contains("vt "));
    assert!(obj.contains("vn "));
    assert!(obj.contains("f "));
    assert!(obj.contains("usemtl blackSteel"));
    let json_export = export_json(&out).unwrap();
    assert_eq!(json_export["status"], "experimental");
    assert_eq!(json_export["validation"]["ok"], true);
    assert_eq!(
        json_export["mesh_summaries"].as_array().unwrap().len(),
        out.meshes.len()
    );
}

#[test]
fn generic_geometry_primitives_and_validation_can_be_composed() {
    let meas = fixture_measurements();
    let recipe = json!({
        "schema_version": 1,
        "id": "test.composed",
        "name": "Composed primitive test",
        "category": "test",
        "revision": 1,
        "description": "Generic geometry unit fixture",
        "measurements": "hm08_canonical_v1",
        "parameters": {},
        "parameter_values": {},
        "materials": { "test": { "color": [0.5, 0.5, 0.5], "metal": 0.0, "rough": 0.5 } },
        "components": [
            {
                "id": "shell_plate",
                "material": "test",
                "anchor": { "type": "anatomical_joint", "joint": "mixamorig:Spine2" },
                "mirror": { "axis": "x", "as_id": "shell_plate_R" },
                "geometry": {
                    "type": "shell",
                    "sides": 24, "levels": 8,
                    "sections": [[1000.0,100.0,70.0,70.0,0.0,2.2],[1200.0,110.0,75.0,75.0,0.0,2.2],[1300.0,100.0,65.0,65.0,0.0,2.2]],
                    "top": [[0.0,1300.0]], "bottom": [[0.0,1000.0]],
                    "thickness": 2.0, "roll": 1.5,
                    "angle_start": 20.0, "angle_span": 120.0, "closed": false
                },
                "decorations": [
                    { "id": "rivet", "material": "test",
                      "geometry": { "type": "surface_rivets", "surface": "shell_plate", "cols": [0.5], "t_values": [0.5], "offset": 2.0, "radius": 2.0, "seg": 8, "rings": 4 } }
                ]
            },
            {
                "id": "box_trim",
                "material": "test",
                "anchor": { "type": "anatomical_region", "region": "test" },
                "geometry": { "type": "box", "size": [10.0, 20.0, 10.0], "pos": [0.0, 1100.0, 100.0], "rot": [0.0, 0.0, 15.0] }
            },
            {
                "id": "sphere_marker",
                "material": "test",
                "anchor": { "type": "anatomical_region", "region": "test" },
                "geometry": { "type": "sphere", "radius": 4.0, "seg": 8, "rings": 6, "position": [0.0, 1150.0, 0.0] }
            }
        ],
        "metadata": { "kind": "unit_test" }
    });
    let out = generate(&recipe, &meas).unwrap();
    assert_eq!(
        out.components.len(),
        4,
        "mirror component should be emitted"
    );
    assert!(
        out.components
            .iter()
            .any(|c| c.id == "shell_plate_R" && c.mirrored_from.as_deref() == Some("shell_plate"))
    );
    assert!(out.validation.ok);
    assert!(out.validation.total_triangles > 100);
    // Mirroring is exact around X.
    let left = out
        .components
        .iter()
        .find(|c| c.id == "shell_plate")
        .unwrap();
    let right = out
        .components
        .iter()
        .find(|c| c.id == "shell_plate_R")
        .unwrap();
    let lb = left.bounds_mm.unwrap();
    let rb = right.bounds_mm.unwrap();
    assert!((lb[0] + rb[3]).abs() < 1e-6 && (lb[3] + rb[0]).abs() < 1e-6);
}

#[test]
fn diagnostics_detect_degenerate_and_nonmanifold_meshes() {
    use las_assetgen::mesh::RenderMesh;
    use las_assetgen::validate::validate_generated;
    let mesh = RenderMesh {
        name: "bad".into(),
        material: "m".into(),
        verts: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        faces: vec![[0, 1, 2]],
    };
    let report = validate_generated(&[mesh]);
    assert!(!report.ok);
    assert_eq!(report.total_degenerate_triangles, 1);
    assert!(!report.warnings.is_empty());
}

#[test]
fn legacy_debug_metrics_smoke() {
    // Compact smoke assertion retained for quick local visibility.
    let meas = fixture_measurements();
    for id in [
        "dress.kirtle",
        "dress.dark_elf",
        "armor.steel",
        "armor.gothic",
    ] {
        let out = generate_template(id, &meas);
        assert!(out.validation.meshes > 0);
        assert!(out.validation.total_triangles > 1000);
    }
}
