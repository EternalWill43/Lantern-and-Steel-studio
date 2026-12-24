use character_studio::api::{AppState, bind_loopback, serve};
use character_studio::asset_generator::{
    catalog_json, delete_recipe, extract_measurements, generate_request, list_recipes, load_recipe,
    resolve_request_recipe, save_recipe, schema_json,
};
use character_studio::assets::AssetPack;
use las_assetgen::measurements::Measurements;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn mpfb_data() -> PathBuf {
    std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mpfb/data")
        })
}

fn custom_targets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../art/lab/character-studio/custom_targets")
}

fn load_pack_or_skip() -> Option<AssetPack> {
    if !mpfb_data().join("3dobjs/base.obj").is_file() {
        eprintln!("MPFB canonical body data unavailable; skipping extraction test");
        return None;
    }
    Some(AssetPack::load(&mpfb_data(), Some(&custom_targets())).unwrap())
}

fn reference_metrics() -> Value {
    serde_json::from_str(include_str!(
        "../../../crates/assetgen/tests/fixtures/reference_metrics.json"
    ))
    .unwrap()
}

fn assert_json_close(actual: &Value, expected: &Value, tol: f64, path: &str) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(e)) => {
            let a = a.as_f64().unwrap();
            let e = e.as_f64().unwrap();
            assert!((a - e).abs() <= tol, "{path}: derived {a} vs reference {e}");
        }
        (Value::Array(a), Value::Array(e)) => {
            assert_eq!(a.len(), e.len(), "{path}: array length");
            for (i, (av, ev)) in a.iter().zip(e).enumerate() {
                assert_json_close(av, ev, tol, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(e)) => {
            assert_eq!(a.len(), e.len(), "{path}: object keys");
            for (k, av) in a {
                let ev = e
                    .get(k)
                    .unwrap_or_else(|| panic!("{path}: missing key {k}"));
                assert_json_close(av, ev, tol, &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

fn assert_bounds_close(actual: &[f64], expected: &Value, tol_mm: f64, label: &str) {
    for (i, exp) in expected.as_array().unwrap().iter().enumerate() {
        let exp = exp.as_f64().unwrap();
        let diff = (actual[i] - exp).abs();
        assert!(
            diff <= tol_mm,
            "{label}: bounds[{i}] {:.4} vs {:.4} diff {:.4}",
            actual[i],
            exp,
            diff
        );
    }
}

#[test]
fn extraction_matches_reference_fixture_and_templates_generate() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let meas = extract_measurements(&pack).expect("extract current measurements");
    let fixture: Measurements = serde_json::from_str(include_str!(
        "../../../crates/assetgen/tests/fixtures/hm08_measurements.json"
    ))
    .unwrap();
    assert_eq!(meas.schema_version, fixture.schema_version);
    assert_eq!(meas.id, fixture.id);
    assert_eq!(meas.asset_pack, fixture.asset_pack);
    assert_eq!(meas.topology_sha256, fixture.topology_sha256);
    assert_eq!(meas.units, "mm");
    assert_eq!(
        (meas.up.as_str(), meas.front.as_str(), meas.left.as_str()),
        ("+Y", "+Z", "+X")
    );
    assert_eq!(
        serde_json::to_value(&meas.torso_sections).unwrap(),
        serde_json::to_value(&fixture.torso_sections).unwrap()
    );
    let mut derived_points: Vec<[i64; 3]> = meas
        .torso_points_mm
        .iter()
        .map(|p| {
            [
                (p[0] * 100.0).round() as i64,
                (p[1] * 100.0).round() as i64,
                (p[2] * 100.0).round() as i64,
            ]
        })
        .collect();
    let mut fixture_points: Vec<[i64; 3]> = fixture
        .torso_points_mm
        .iter()
        .map(|p| {
            [
                (p[0] * 100.0).round() as i64,
                (p[1] * 100.0).round() as i64,
                (p[2] * 100.0).round() as i64,
            ]
        })
        .collect();
    derived_points.sort();
    fixture_points.sort();
    assert_eq!(derived_points, fixture_points, "torso sample point set");
    assert_eq!(
        serde_json::to_value(&meas.head_sections).unwrap(),
        serde_json::to_value(&fixture.head_sections).unwrap()
    );
    assert_eq!(meas.limbs.len(), fixture.limbs.len());
    // Limb axes/rows agree with the retained reference extraction up to
    // 0.1 mm serialized rounding and 5-decimal axis rounding.
    assert_json_close(
        &serde_json::to_value(&meas.limbs).unwrap(),
        &serde_json::to_value(&fixture.limbs).unwrap(),
        0.11,
        "limbs",
    );
    assert_json_close(
        &serde_json::to_value(&meas.joints).unwrap(),
        &serde_json::to_value(&fixture.joints).unwrap(),
        0.011,
        "joints",
    );
    assert_eq!(
        serde_json::to_value(&meas.joint_roles).unwrap(),
        serde_json::to_value(&fixture.joint_roles).unwrap()
    );
    assert!(!meas.source_body_sha256.is_empty());
    assert_eq!(meas.joints.len(), 66);
    assert_eq!(meas.limbs.len(), 10);
    assert_eq!(meas.torso_points_mm.len(), 1435);

    let refs = reference_metrics();
    for id in [
        "dress.kirtle",
        "dress.dark_elf",
        "armor.steel",
        "armor.gothic",
    ] {
        let request = json!({"template_id": id});
        let raw = resolve_request_recipe(&request).unwrap();
        let out = generate_request(&json!({"recipe": raw}), &meas)
            .unwrap_or_else(|e| panic!("{id}: {e:#}"));
        assert!(out.validation.ok, "{id}: {:?}", out.validation.warnings);
        assert_eq!(out.metadata["status"], "experimental");
        if let Some(dress) = refs["dresses"].get(id) {
            assert_eq!(
                out.validation.total_triangles as u64,
                dress["triangles"].as_u64().unwrap()
            );
            assert_eq!(
                out.validation.total_vertices as u64,
                dress["vertices"].as_u64().unwrap()
            );
            assert_bounds_close(
                &out.validation.bounds_mm.unwrap(),
                &dress["bounds_mm"],
                0.5,
                id,
            );
        } else {
            let armor = &refs["armor"][id];
            assert_eq!(out.components.len(), 13);
            for (name, exp) in armor["components"].as_object().unwrap() {
                let comp = out.components.iter().find(|c| c.id == *name).expect(name);
                assert_eq!(comp.triangles as u64, exp["triangles"].as_u64().unwrap());
                assert_eq!(comp.vertices as u64, exp["vertices"].as_u64().unwrap());
                assert_bounds_close(
                    &comp.bounds_mm.unwrap(),
                    &exp["bounds_mm"],
                    1.0,
                    &format!("{id}/{name}"),
                );
            }
            assert_bounds_close(
                &out.validation.bounds_mm.unwrap(),
                &armor["bounds_mm"],
                1.0,
                id,
            );
        }
    }
}

#[test]
fn catalog_and_local_recipe_store_round_trip() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let meas = extract_measurements(&pack).unwrap();
    let catalog = catalog_json(&meas).unwrap();
    assert_eq!(catalog["status"], "experimental");
    assert_eq!(catalog["ai_inference"], false);
    assert_eq!(catalog["templates"].as_array().unwrap().len(), 6);
    assert_eq!(catalog["measurement"]["torso_points"], 1435);
    assert_eq!(
        catalog["limits"]["max_recipe_body_bytes"].as_u64().unwrap(),
        las_assetgen::schema::MAX_RECIPE_BYTES as u64
    );
    let phases = catalog["validation_phases"].as_array().unwrap();
    for phase in [
        "json_syntax",
        "recipe_schema",
        "parameter_resolution",
        "anatomical_references",
        "geometry_generation",
        "mesh_validation",
    ] {
        assert!(phases.iter().any(|p| p == phase), "missing phase {phase}");
    }
    assert_eq!(schema_json()["x-schema-version"], 1);

    let dir = std::env::temp_dir().join(format!("las-assetgen-store-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut raw = las_assetgen::recipe::get_builtin_template("dress.kirtle").unwrap();
    raw["id"] = json!("unit.kirtle.variant");
    raw["name"] = json!("Unit kirtle variant");
    raw["parameter_values"] = json!({"fit_margin": 10.0});
    let saved = save_recipe(&dir, &raw, &meas).unwrap();
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["status"], "experimental");
    assert_eq!(saved["validation_ok"], true);
    let listed = list_recipes(&dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["id"], "unit.kirtle.variant");
    let loaded = load_recipe(&dir, "unit.kirtle.variant").unwrap();
    assert_eq!(loaded["parameter_values"]["fit_margin"], 10.0);
    assert!(delete_recipe(&dir, "unit.kirtle.variant").unwrap());
    assert!(list_recipes(&dir).unwrap().is_empty());
    assert!(!delete_recipe(&dir, "unit.kirtle.variant").unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

fn spawn_assetgen_server(name: &str) -> (SocketAddr, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "las-assetgen-http-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let animation_dir = dir.join("imported_animations");
    let app = AppState::load_with_animation_dir(
        &mpfb_data(),
        Some(&custom_targets()),
        Some(&animation_dir),
    )
    .unwrap();
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    (addr, dir)
}

fn http_raw_post(addr: SocketAddr, path: &str, content_type: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    stream.flush().unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&out[..split]);
    let status = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (status, out[split + 4..].to_vec())
}

fn http_raw_get(addr: SocketAddr, path: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let head = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out);
    let (head, rest) = text.split_once("\r\n\r\n").unwrap();
    let status = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let body_start = out.len() - rest.len();
    (status, out[body_start..].to_vec())
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn padded_http_recipe(target_bytes: usize) -> String {
    let mut raw = json!({
        "schema_version": 1,
        "id": "http.test.padded",
        "name": "HTTP padded ingestion fixture",
        "category": "test",
        "revision": 1,
        "description": "Exact-size HTTP ingestion fixture",
        "measurements": "hm08_canonical_v1",
        "parameters": {},
        "parameter_values": {},
        "materials": {"test": {"color": [0.5, 0.5, 0.5], "metal": 0.0, "rough": 0.5}},
        "components": [{
            "id": "box_base",
            "material": "test",
            "anchor": {"type": "anatomical_region", "region": "test", "joint": "mixamorig:Spine2"},
            "geometry": {"type": "box", "size": [10.0, 10.0, 10.0], "pos": [0.0, 1000.0, 0.0]}
        }],
        "metadata": {"padding": "x"}
    });
    let base = serde_json::to_string(&raw).unwrap().len();
    assert!(target_bytes > base);
    raw["metadata"]["padding"] = Value::String("x".repeat(target_bytes - base + 1));
    let text = serde_json::to_string(&raw).unwrap();
    assert_eq!(text.len(), target_bytes);
    text
}

#[test]
fn http_raw_ingestion_is_lossless_at_required_sizes_and_round_trips() {
    let Some(_pack) = load_pack_or_skip() else {
        return;
    };
    let (addr, dir) = spawn_assetgen_server("lossless");
    let (status, schema_bytes) = http_raw_get(addr, "/api/asset-generator/schema");
    assert_eq!(status, 200);
    let schema: Value = serde_json::from_slice(&schema_bytes).unwrap();
    assert_eq!(schema["$id"], las_assetgen::schema::RECIPE_SCHEMA_ID);

    for target in [1024usize, 10 * 1024, 100 * 1024, 250 * 1024, 1024 * 1024] {
        let text = padded_http_recipe(target);
        let expected_hash = sha256_hex(text.as_bytes());
        let (status, body) = http_raw_post(
            addr,
            "/api/asset-generator/validate",
            "application/json",
            text.as_bytes(),
        );
        assert_eq!(status, 200, "target {target}");
        let result: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(result["api_version"], 1);
        assert_eq!(result["ok"], true, "target {target}: {result:?}");
        assert_eq!(result["input_bytes"].as_u64().unwrap() as usize, target);
        assert_eq!(result["input_sha256"], expected_hash);
        assert_eq!(result["diagnostics"].as_array().unwrap().len(), 0);
        assert_eq!(result["generated"]["triangles"], 12);
    }

    // Raw recipe transport, generation, JSON/recipe export and re-import.
    let original = serde_json::to_string_pretty(
        &las_assetgen::recipe::get_builtin_template("dress.kirtle").unwrap(),
    )
    .unwrap();
    let hash = sha256_hex(original.as_bytes());
    let (status, validate_body) = http_raw_post(
        addr,
        "/api/asset-generator/validate?preview=1",
        "application/json",
        original.as_bytes(),
    );
    assert_eq!(status, 200);
    let validated: Value = serde_json::from_slice(&validate_body).unwrap();
    assert_eq!(validated["ok"], true, "{validated:?}");
    assert_eq!(
        validated["input_bytes"].as_u64().unwrap() as usize,
        original.len()
    );
    assert_eq!(validated["input_sha256"], hash);
    assert!(validated["preview"]["meshes"].as_array().unwrap().len() >= 3);

    let (status, gen_body) = http_raw_post(
        addr,
        "/api/asset-generator/generate",
        "application/json",
        original.as_bytes(),
    );
    assert_eq!(status, 200);
    let generated: Value = serde_json::from_slice(&gen_body).unwrap();
    assert_eq!(generated["id"], "dress.kirtle");
    assert_eq!(generated["validation"]["ok"], true);
    assert_eq!(generated["recipe"]["id"], "dress.kirtle");

    let (status, exported_recipe) = http_raw_post(
        addr,
        "/api/asset-generator/export?format=recipe",
        "application/json",
        original.as_bytes(),
    );
    assert_eq!(status, 200);
    assert_eq!(
        exported_recipe,
        original.as_bytes(),
        "format=recipe must preserve exact bytes"
    );

    let (status, exported_json) = http_raw_post(
        addr,
        "/api/asset-generator/export?format=json",
        "application/json",
        original.as_bytes(),
    );
    assert_eq!(status, 200);
    let export_value: Value = serde_json::from_slice(&exported_json).unwrap();
    assert_eq!(export_value["recipe_text"].as_str().unwrap(), original);
    assert_eq!(export_value["recipe_text_sha256"], hash);
    assert_eq!(export_value["recipe"]["id"], "dress.kirtle");

    // Re-import the exported wrapper: exact raw text is unwrapped and preserved.
    let (status, revalidated_body) = http_raw_post(
        addr,
        "/api/asset-generator/validate",
        "application/json",
        &exported_json,
    );
    assert_eq!(status, 200);
    let revalidated: Value = serde_json::from_slice(&revalidated_body).unwrap();
    assert_eq!(revalidated["ok"], true, "{revalidated:?}");
    assert_eq!(
        revalidated["input_bytes"].as_u64().unwrap() as usize,
        original.len()
    );
    assert_eq!(revalidated["input_sha256"], hash);

    let (status, regenerated_body) = http_raw_post(
        addr,
        "/api/asset-generator/generate",
        "application/json",
        &exported_json,
    );
    assert_eq!(status, 200);
    let regenerated: Value = serde_json::from_slice(&regenerated_body).unwrap();
    assert_eq!(regenerated["recipe_sha256"], generated["recipe_sha256"]);
    assert_eq!(regenerated["validation"]["total_triangles"], 50920);

    // Re-import exact format=recipe bytes directly.
    let (status, direct_body) = http_raw_post(
        addr,
        "/api/asset-generator/validate",
        "application/json",
        &exported_recipe,
    );
    assert_eq!(status, 200);
    let direct: Value = serde_json::from_slice(&direct_body).unwrap();
    assert_eq!(direct["ok"], true);
    assert_eq!(direct["input_sha256"], hash);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn http_validation_errors_are_categorized_and_actionable() {
    let Some(_pack) = load_pack_or_skip() else {
        return;
    };
    let (addr, dir) = spawn_assetgen_server("errors");

    let bad_syntax = "{\n  \"schema_version\": 1,\n  \"id\": \"broken\",\n  \"bad\" 1\n}\n";
    let (status, body) = http_raw_post(
        addr,
        "/api/asset-generator/generate",
        "application/json",
        bad_syntax.as_bytes(),
    );
    assert_eq!(status, 422);
    let failure: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        failure["error"]["code"],
        "asset_generator_validation_failed"
    );
    assert_eq!(failure["validation"]["category"], "json_syntax");
    let diag = &failure["error"]["diagnostics"][0];
    assert_eq!(diag["category"], "json_syntax");
    assert_eq!(diag["line"], 4);
    assert!(
        diag["excerpt"]
            .as_str()
            .unwrap()
            .contains(">   4 |   \"bad\" 1")
    );

    let (status, body) = http_raw_post(
        addr,
        "/api/asset-generator/validate",
        "application/json",
        bad_syntax.as_bytes(),
    );
    assert_eq!(status, 200);
    let result: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(result["ok"], false);
    assert_eq!(result["category"], "json_syntax");
    assert_eq!(result["input_bytes"], bad_syntax.len());

    let mut raw = las_assetgen::recipe::get_builtin_template("dress.kirtle").unwrap();
    raw["components"][0]["geometry"]["type"] = json!("capsule");
    let bad_schema = serde_json::to_vec(&raw).unwrap();
    let (status, body) = http_raw_post(
        addr,
        "/api/asset-generator/generate",
        "application/json",
        &bad_schema,
    );
    assert_eq!(status, 422);
    let failure: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(failure["validation"]["category"], "recipe_schema");
    let diag = failure["error"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["path"] == "$.components[0].geometry.type")
        .unwrap();
    assert_eq!(diag["component"], "dress_body");
    assert_eq!(diag["rejected_value"], "capsule");
    assert!(
        diag["supported_alternatives"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "shell")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m2_templates_preview_textures_and_rigging_overlay_data() {
    let meas: Measurements = serde_json::from_str(include_str!(
        "../../../crates/assetgen/tests/fixtures/hm08_measurements.json"
    ))
    .unwrap();
    let catalog = catalog_json(&meas).unwrap();
    let ids: Vec<&str> = catalog["templates"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    assert_eq!(ids.len(), 6);
    for id in ["dress.kirtle", "dress.invoker_court", "armor.plate_full"] {
        assert!(ids.contains(&id), "missing catalog template {id}");
    }
    for id in ["dress.invoker_court", "armor.plate_full"] {
        let out = generate_request(&json!({"template_id": id}), &meas).unwrap();
        assert!(out.validation.ok, "{id}: {:?}", out.validation.warnings);
        assert!(out.rig.is_some(), "{id} must have exported rig");
        assert!(!out.texture_sets.is_empty());
        let preview = las_assetgen::generator::preview_json(&out);
        assert_eq!(preview["rigging"]["contract"], "las_equipment_rig_v1");
        assert!(preview["rigging"]["joints"].as_array().unwrap().len() >= 66);
        assert!(!preview["textures"].as_object().unwrap().is_empty());
        let images = preview["textures"]
            .as_object()
            .unwrap()
            .values()
            .filter(|t| {
                t["base_color_data_url"]
                    .as_str()
                    .unwrap()
                    .starts_with("data:image/png;base64,")
            })
            .count();
        assert!(images >= 4);
        // Preview material carries texture_set/emissive fields consumed by the Studio viewer.
        let material_names: Vec<&str> = out
            .meshes
            .iter()
            .map(|m| m.material.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert!(
            material_names
                .iter()
                .any(|name| { preview["materials"][*name]["texture_set"].is_string() })
        );
        let glb = las_assetgen::export::glb_bytes(&out).unwrap();
        assert_eq!(&glb[..4], b"glTF");
    }
}

#[test]
fn environment_prop_catalog_is_data_driven_and_keeps_template_count() {
    let meas: Measurements = serde_json::from_str(include_str!(
        "../../../crates/assetgen/tests/fixtures/hm08_measurements.json"
    ))
    .unwrap();
    let catalog = catalog_json(&meas).unwrap();
    // The built-in character template list is unchanged.
    assert_eq!(catalog["templates"].as_array().unwrap().len(), 6);
    let props = catalog["environment_props"].as_array().unwrap();
    assert_eq!(props.len(), 50);
    let collections = catalog["collections"].as_array().unwrap();
    assert_eq!(collections.len(), 2);
    assert_eq!(collections[1]["slug"], "medieval_props");
    assert_eq!(collections[0]["collection"], "ENV-PROP-01");
    assert_eq!(collections[0]["slug"], "environment_props");
    assert_eq!(collections[0]["asset_count"], 50);
    assert_eq!(collections[0]["assets"].as_array().unwrap().len(), 50);
    assert_eq!(
        collections[0]["recipe_endpoint"],
        "/api/asset-generator/environment-props/{id}"
    );
    let mut ids = std::collections::BTreeSet::new();
    let mut numbers = std::collections::BTreeSet::new();
    for prop in props {
        let id = prop["id"].as_str().unwrap().to_string();
        assert!(ids.insert(id.clone()), "duplicate environment prop id {id}");
        let number = prop["asset_number"].as_u64().unwrap();
        assert!(numbers.insert(number), "duplicate asset number {number}");
        assert_eq!(prop["collection"], "ENV-PROP-01");
        assert_eq!(prop["status"], "experimental");
        assert_eq!(prop["available"], true, "{id} recipe unavailable");
        let count = prop["parameter_count"].as_u64().unwrap();
        assert!((3..=6).contains(&count), "{id} has {count} parameters");
        assert_eq!(prop["parameters"].as_array().unwrap().len() as u64, count);
        assert!(prop["category_code"].is_string());
        assert!(
            prop["placement"]["type"].is_string(),
            "{id} missing placement"
        );
    }
    assert_eq!(*numbers.iter().next().unwrap(), 1);
    assert_eq!(*numbers.iter().next_back().unwrap(), 50);

    let first_id = props[0]["id"].as_str().unwrap();
    let recipe = character_studio::asset_generator::environment_prop_recipe(first_id).unwrap();
    assert_eq!(recipe["id"], first_id);
    assert_eq!(recipe["schema_version"], 1);
    assert!(recipe["components"].as_array().unwrap().len() > 4);
    assert!(
        character_studio::asset_generator::environment_prop_recipe("env.unknown.nope").is_err()
    );
    assert!(character_studio::asset_generator::environment_prop_recipe("../manifest").is_err());
}

#[test]
fn http_environment_props_catalog_and_recipe_endpoint() {
    let Some(_pack) = load_pack_or_skip() else {
        return;
    };
    let (addr, dir) = spawn_assetgen_server("env-props");

    let (status, body) = http_raw_get(addr, "/api/asset-generator/catalog");
    assert_eq!(status, 200);
    let catalog: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(catalog["templates"].as_array().unwrap().len(), 6);
    let props = catalog["environment_props"].as_array().unwrap();
    assert_eq!(props.len(), 50);
    let id = props[0]["id"].as_str().unwrap();

    let (status, body) = http_raw_get(
        addr,
        &format!("/api/asset-generator/environment-props/{id}"),
    );
    assert_eq!(status, 200);
    let recipe: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(recipe["id"], id);
    assert_eq!(recipe["schema_version"], 1);
    assert!(recipe["parameters"].as_object().unwrap().len() >= 3);

    let (status, generic_body) = http_raw_get(
        addr,
        &format!("/api/asset-generator/collections/environment_props/recipes/{id}"),
    );
    assert_eq!(status, 200);
    let generic_recipe: Value = serde_json::from_slice(&generic_body).unwrap();
    assert_eq!(generic_recipe["id"], id);
    assert_eq!(generic_recipe, recipe);

    let (status, _) = http_raw_get(
        addr,
        "/api/asset-generator/collections/unknown/recipes/env.unknown.missing",
    );
    assert_eq!(status, 404);

    let (status, body) = http_raw_get(
        addr,
        "/api/asset-generator/environment-props/env.unknown.missing",
    );
    assert_eq!(status, 404);
    let failure: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(failure["error"]["code"], "environment_prop_not_found");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn http_medieval_prop_kit_generates_textured_previews_and_glbs() {
    let Some(_pack) = load_pack_or_skip() else {
        return;
    };
    let (addr, dir) = spawn_assetgen_server("medieval-props");
    let (_, body) = http_raw_get(addr, "/api/asset-generator/catalog");
    let catalog: Value = serde_json::from_slice(&body).unwrap();
    let assets = catalog["collections"][1]["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 17);
    for asset in assets {
        let id = asset["id"].as_str().unwrap();
        let path = format!("/api/asset-generator/collections/medieval_props/recipes/{id}");
        let (status, recipe) = http_raw_get(addr, &path);
        assert_eq!(status, 200, "{id}");
        let post = |path: &str| http_raw_post(addr, path, "application/json", &recipe);
        let (status, body) = post("/api/asset-generator/generate");
        assert_eq!(status, 200, "{id}");
        let preview: Value = serde_json::from_slice(&body).unwrap();
        assert!(!preview["textures"].as_object().unwrap().is_empty(), "{id}");
        let report = &preview["metadata"]["prop_report"];
        assert_eq!(report["within_budget"], true, "{id}");
        assert!(report["triangles"].as_u64().unwrap() <= 300, "{id}");
        let (status, glb) = post("/api/asset-generator/export?format=glb");
        assert_eq!((status, &glb[..4]), (200, &b"glTF"[..]), "{id}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
