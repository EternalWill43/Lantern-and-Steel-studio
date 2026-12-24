use las_assetgen::diagnostics::{
    classify_mesh_report, validate_recipe_text, validate_recipe_text_with_output,
    validate_recipe_value,
};
use las_assetgen::measurements::Measurements;
use las_assetgen::mesh::RenderMesh;
use las_assetgen::recipe::{get_builtin_template, resolve_recipe_value};
use las_assetgen::schema::{
    MAX_COMPONENTS, MAX_PREVIEW_TRIANGLES, MAX_RECIPE_BYTES, recipe_schema_json,
};
use las_assetgen::validate::validate_generated;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn fixture_measurements() -> Measurements {
    serde_json::from_str(include_str!("fixtures/hm08_measurements.json")).unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn padded_minimal_recipe(target_bytes: usize) -> String {
    let mut raw = json!({
        "schema_version": 1,
        "id": "test.padded",
        "name": "Padded ingestion fixture",
        "category": "test",
        "revision": 1,
        "description": "Exact-size lossless ingestion fixture",
        "measurements": "hm08_canonical_v1",
        "parameters": {},
        "parameter_values": {},
        "materials": {
            "test": {"color": [0.5, 0.5, 0.5], "metal": 0.0, "rough": 0.5}
        },
        "components": [{
            "id": "box_base",
            "material": "test",
            "anchor": {"type": "anatomical_region", "region": "test", "joint": "mixamorig:Spine2"},
            "geometry": {"type": "box", "size": [10.0, 10.0, 10.0], "pos": [0.0, 1000.0, 0.0]}
        }],
        "metadata": {"padding": "x"}
    });
    let base = serde_json::to_string(&raw).unwrap().len();
    assert!(
        target_bytes > base,
        "target {target_bytes} must exceed base {base}"
    );
    raw["metadata"]["padding"] = Value::String("x".repeat(target_bytes - base + 1));
    let text = serde_json::to_string(&raw).unwrap();
    assert_eq!(text.len(), target_bytes);
    text
}

#[test]
fn tailored_torso_needs_skin_and_checks_physical_layer() {
    let mut raw = json!({
        "schema_version":1,"id":"test.linen","name":"Linen",
        "materials":{"cloth":{"color":[0.5,0.5,0.5]}},
        "components":[{"id":"panel","material":"cloth",
            "geometry":{"type":"tailored_torso","layer":"linen","clearance_mm":3,
                "thickness_mm":1,"ease_mm":[5,4,3],"strap_width_mm":28}}]
    });
    let meas = fixture_measurements();
    let missing = validate_recipe_value(&raw, &meas);
    assert!(!missing.ok);
    assert!(
        missing.diagnostics[0].message.contains("evaluated_body"),
        "{:?}",
        missing.diagnostics
    );
    for (field, bad) in [
        ("layer", json!("unknown")),
        ("clearance_mm", json!(0)),
        ("ease_mm", json!([1, 2])),
        ("strap_width_mm", json!(43)),
    ] {
        let value = &mut raw["components"][0]["geometry"][field];
        let old = std::mem::replace(value, bad);
        let result = validate_recipe_value(&raw, &meas);
        assert!(!result.ok, "{field}");
        raw["components"][0]["geometry"][field] = old;
    }
}

#[test]
fn tailored_lower_checks_fit_before_generation() {
    let raw = json!({
        "schema_version":1,"id":"test.lower","name":"Lower",
        "materials":{"cloth":{"color":[0.5,0.5,0.5]}},
        "components":[{"id":"panel","material":"cloth",
            "geometry":{"type":"tailored_lower","layer":"trousers","clearance_mm":2,
                "thickness_mm":1,"ease_mm":[3,6,1]}}]
    });
    let meas = fixture_measurements();
    let missing = validate_recipe_value(&raw, &meas);
    assert!(!missing.ok);
    assert!(missing.diagnostics[0].message.contains("evaluated_body"));
    for (field, bad) in [
        ("layer", json!("linen")),
        ("clearance_mm", json!(11)),
        ("thickness_mm", json!(0)),
        ("ease_mm", json!([3, 21, 1])),
        ("ease_mm", json!([3, 2])),
    ] {
        let mut invalid = raw.clone();
        invalid["components"][0]["geometry"][field] = bad;
        let result = validate_recipe_value(&invalid, &meas);
        assert!(!result.ok, "{field}");
        assert!(!result.diagnostics[0].message.contains("evaluated_body"));
    }
}

#[test]
fn machine_readable_schema_and_templates_are_validated() {
    let schema = recipe_schema_json();
    assert_eq!(schema["x-schema-version"], 1);
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(schema["properties"]["schema_version"]["const"], 1);
    assert_eq!(
        schema["$defs"]["geometry"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
    assert_eq!(
        schema["$defs"]["tailored_lower"]["properties"]["layer"]["enum"],
        json!(["trousers", "boots"])
    );
    assert_eq!(
        schema["$defs"]["decoration_geometry"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        schema["x-limits"]["max_components"].as_u64().unwrap() as usize,
        MAX_COMPONENTS
    );
    assert_eq!(
        schema["x-limits"]["max_recipe_bytes"].as_u64().unwrap() as usize,
        MAX_RECIPE_BYTES
    );
    assert_eq!(
        schema["x-limits"]["max_preview_triangles"]
            .as_u64()
            .unwrap() as usize,
        MAX_PREVIEW_TRIANGLES
    );
    let byte_limit = MAX_RECIPE_BYTES;
    assert!(byte_limit >= 1024 * 1024);

    let meas = fixture_measurements();
    for id in [
        "dress.kirtle",
        "dress.dark_elf",
        "armor.steel",
        "armor.gothic",
    ] {
        let raw = get_builtin_template(id).unwrap();
        let result = validate_recipe_value(&raw, &meas);
        assert!(
            result.ok,
            "{id} should pass structured validation: {:?}",
            result.diagnostics
        );
        assert_eq!(result.category, None);
        let generated = result.generated.unwrap();
        assert!(generated["triangles"].as_u64().unwrap() > 1000);
    }
}

#[test]
fn json_syntax_errors_report_line_context_and_truncation() {
    let meas = fixture_measurements();
    let bad = "{\n  \"schema_version\": 1,\n  \"id\": \"x\",\n  \"bad\" 1\n}\n";
    let result = validate_recipe_text(bad, &meas);
    assert!(!result.ok);
    assert_eq!(result.category.as_deref(), Some("json_syntax"));
    let d = &result.diagnostics[0];
    assert_eq!(d.category, "json_syntax");
    assert_eq!(d.line, Some(4));
    assert!(d.column.is_some());
    assert!(d.offset.is_some());
    assert_eq!(d.line_text.as_deref(), Some("  \"bad\" 1"));
    let excerpt = d.excerpt.as_deref().unwrap();
    assert!(excerpt.contains(" 3 |"));
    assert!(excerpt.contains(">   4 |   \"bad\" 1"));
    assert!(excerpt.contains('^'));

    let full = padded_minimal_recipe(10_000);
    let truncated = &full[..1_000];
    let result = validate_recipe_text(truncated, &meas);
    assert_eq!(result.category.as_deref(), Some("json_syntax"));
    assert_eq!(result.input_bytes, 1_000);
    assert_eq!(result.input_sha256, sha256_hex(truncated.as_bytes()));
    let d = &result.diagnostics[0];
    assert!(d.hint.as_deref().unwrap().contains("truncated"));
    assert!(d.excerpt.as_deref().unwrap().contains('^'));
}

#[test]
fn recipe_schema_errors_identify_component_path_value_and_alternatives() {
    let meas = fixture_measurements();
    let raw = get_builtin_template("dress.kirtle").unwrap();
    let mut bad = raw.clone();
    bad["components"][1]["geometry"]["type"] = json!("capsule");
    let result = validate_recipe_value(&bad, &meas);
    assert!(!result.ok);
    assert_eq!(result.category.as_deref(), Some("recipe_schema"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[1].geometry.type"))
        .unwrap();
    assert_eq!(d.component.as_deref(), Some("bodiceSeamL"));
    assert_eq!(d.rejected_value, Some(json!("capsule")));
    for alt in ["loft", "shell", "sweep", "sphere", "box"] {
        assert!(
            d.supported_alternatives.iter().any(|s| s == alt),
            "missing alternative {alt}"
        );
    }

    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["thickness_typo"] = json!(3.0);
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("recipe_schema"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[0].geometry.thickness_typo"))
        .unwrap();
    assert_eq!(d.component.as_deref(), Some("dress_body"));
    assert_eq!(d.rejected_value, Some(json!("thickness_typo")));
    assert!(d.supported_alternatives.iter().any(|s| s == "sides"));

    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["sides"] = json!(2);
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("recipe_schema"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[0].geometry.sides"))
        .unwrap();
    assert_eq!(d.rejected_value, Some(json!(2)));
    assert!(d.supported_alternatives[0].contains(">= 3"));

    let mut bad = raw.clone();
    bad["materials"]["linen"]["color"] = json!([0.2, 0.3]);
    let result = validate_recipe_value(&bad, &meas);
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.materials.linen.color"))
        .unwrap();
    assert_eq!(d.rejected_value, Some(json!([0.2, 0.3])));
    assert!(d.supported_alternatives.iter().any(|s| s.contains('3')));
}

#[test]
fn parameter_resolution_errors_are_separate_and_precise() {
    let meas = fixture_measurements();
    let raw = get_builtin_template("dress.kirtle").unwrap();

    let mut bad = raw.clone();
    bad["parameter_values"] = json!({"bogus_override": 1});
    let result = validate_recipe_value(&bad, &meas);
    assert!(!result.ok);
    assert_eq!(result.category.as_deref(), Some("parameter_resolution"));
    let d = &result.diagnostics[0];
    assert_eq!(d.path.as_deref(), Some("$.parameter_values.bogus_override"));
    assert_eq!(d.rejected_value, Some(json!(1)));
    assert!(d.supported_alternatives.iter().any(|s| s == "fit_margin"));

    let mut bad = raw.clone();
    bad["parameter_values"] = json!({"fit_margin": 999.0});
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("parameter_resolution"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.parameter_values.fit_margin"))
        .unwrap();
    assert_eq!(d.rejected_value, Some(json!(999.0)));
    assert!(d.supported_alternatives[0].contains("0"));
    assert!(d.supported_alternatives[0].contains("40"));

    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["sides"] = json!("$not_declared");
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("parameter_resolution"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[0].geometry.sides"))
        .unwrap();
    assert_eq!(d.rejected_value, Some(json!("$not_declared")));
    assert!(d.supported_alternatives.iter().any(|s| s == "sides"));
}

#[test]
fn anatomical_reference_errors_are_separate_and_precise() {
    let meas = fixture_measurements();
    let raw = get_builtin_template("armor.steel").unwrap();

    let mut bad = raw.clone();
    bad["components"][0]["anchor"]["joint"] = json!("mixamorig:NoSuchJoint");
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("anatomical_references"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[0].anchor.joint"))
        .unwrap();
    assert_eq!(d.component.as_deref(), Some("cuirass_front"));
    assert_eq!(d.rejected_value, Some(json!("mixamorig:NoSuchJoint")));
    assert!(
        d.supported_alternatives
            .iter()
            .any(|s| s == "mixamorig:Spine2")
    );

    let mut bad = raw.clone();
    bad["components"][2]["frame"]["proximal"] = json!("mixamorig:NoSuchArm");
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("anatomical_references"));
    let d = result
        .diagnostics
        .iter()
        .find(|d| d.path.as_deref() == Some("$.components[2].frame.proximal"))
        .unwrap();
    assert_eq!(d.component.as_deref(), Some("pauldron_L_lame1"));
    assert_eq!(d.rejected_value, Some(json!("mixamorig:NoSuchArm")));
    assert!(
        d.supported_alternatives
            .iter()
            .any(|s| s == "mixamorig:LeftArm")
    );

    let mut bad = raw.clone();
    bad["measurements"] = json!("some_other_contract");
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("anatomical_references"));
    let d = &result.diagnostics[0];
    assert_eq!(d.path.as_deref(), Some("$.measurements"));
    assert_eq!(d.rejected_value, Some(json!("some_other_contract")));
    assert_eq!(d.supported_alternatives, vec!["hm08_canonical_v1"]);
}

#[test]
fn geometry_generation_and_mesh_validation_have_their_own_categories() {
    let meas = fixture_measurements();
    let raw = get_builtin_template("dress.kirtle").unwrap();
    let mut bad = raw.clone();
    // One explicit section row passes schema shape validation but fails
    // surface construction (needs at least two rows).
    bad["components"][0]["geometry"]["sections"] = json!([[1000.0, 100.0, 70.0, 70.0, 0.0, 2.0]]);
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("geometry_generation"));
    assert_eq!(
        result.diagnostics[0].component.as_deref(),
        Some("dress_body")
    );
    assert_eq!(
        result.diagnostics[0].path.as_deref(),
        Some("$.components[0]")
    );

    let mut bad = raw.clone();
    bad["components"][0]["geometry"]["sections"] = json!([
        [1100.0, 100.0, 70.0, 70.0, 0.0, 2.0],
        [1000.0, 100.0, 70.0, 70.0, 0.0, 2.0]
    ]);
    let result = validate_recipe_value(&bad, &meas);
    assert_eq!(result.category.as_deref(), Some("geometry_generation"));
    assert!(
        result.diagnostics[0]
            .message
            .contains("strictly increasing in Y")
    );

    let mesh = RenderMesh {
        name: "bad_mesh".into(),
        material: "m".into(),
        verts: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        faces: vec![[0, 1, 2]],
    };
    let report = validate_generated(&[mesh]);
    assert!(!report.ok);
    let diagnostics = classify_mesh_report(&report, &raw);
    assert_eq!(diagnostics[0].category, "mesh_validation");
    assert!(diagnostics[0].message.contains("degenerate"));
}

#[test]
fn ingestion_is_byte_lossless_at_required_sizes() {
    let meas = fixture_measurements();
    for target in [1024usize, 10 * 1024, 100 * 1024, 250 * 1024, 1024 * 1024] {
        let text = padded_minimal_recipe(target);
        assert_eq!(text.len(), target);
        let expected_hash = sha256_hex(text.as_bytes());
        let (result, output) = validate_recipe_text_with_output(&text, &meas, true);
        assert!(
            result.ok,
            "{target} byte recipe failed: {:?}",
            result.diagnostics
        );
        assert_eq!(result.input_bytes, target);
        assert_eq!(result.input_sha256, expected_hash);
        assert_eq!(result.recipe_id.as_deref(), Some("test.padded"));
        let preview = result.preview.as_ref().unwrap();
        assert_eq!(
            preview["recipe"],
            serde_json::from_str::<Value>(&text).unwrap()
        );
        let output = output.unwrap();
        assert_eq!(output.validation.total_triangles, 12);
        // Export round trip keeps the raw recipe value intact.
        let exported = las_assetgen::export::export_json(&output).unwrap();
        assert_eq!(exported["recipe"], preview["recipe"]);
        let reimport = validate_recipe_value(&exported["recipe"], &meas);
        assert!(
            reimport.ok,
            "{target} byte reimport failed: {:?}",
            reimport.diagnostics
        );
        let resolved_again = resolve_recipe_value(&exported["recipe"]).unwrap().0;
        assert_eq!(resolved_again.id, "test.padded");
    }
}
