use character_studio::api::{AppState, bind_loopback, serve};
use character_studio::assets::AssetPack;
use character_studio::equipment_studio::{
    ANATOMY_SCHEMA, ANATOMY_SCHEMA_VERSION, DARK_ELF_LINEN_TUNIC_TEXT, EquipmentSession,
    FIXTURE_BRACERS_TEXT, FIXTURE_TUNIC_TEXT, OUTFIT_ASSEMBLY_SCHEMA,
    OUTFIT_ASSEMBLY_SCHEMA_VERSION, OWNER_CHARACTER_TEXT, SetPieceRequest, SetPieceStateRequest,
    anatomy_schema_json, build_authoring_bundle, build_full_report, build_preview_json,
    export_budget_glb, export_session_glb, load_assembly_document, save_assembly,
};
use character_studio::glb::parse_glb;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
        eprintln!("MPFB canonical body data unavailable; skipping equipment studio test");
        return None;
    }
    Some(AssetPack::load(&mpfb_data(), Some(&custom_targets())).unwrap())
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_store_dir(tag: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "equipment_studio_test_{}_{}_{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn http_get(addr: SocketAddr, path: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(180)))
        .unwrap();
    let head = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http header terminator");
    let headers = String::from_utf8_lossy(&out[..split]).to_string();
    let status = headers
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (status, headers, out[split + 4..].to_vec())
}

fn http_post_json(addr: SocketAddr, path: &str, body: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(180)))
        .unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http header terminator");
    let headers = String::from_utf8_lossy(&out[..split]).to_string();
    let status = headers
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (status, headers, out[split + 4..].to_vec())
}

#[test]
fn new_sessions_open_in_a_fitted_outfit() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s = EquipmentSession::default_for_pack(&pack, temp_store_dir("default")).unwrap();
    let slots: Vec<_> = s.pieces.iter().map(|p| p.slot.as_str()).collect();
    assert_eq!(
        slots,
        [
            "torso",
            "legs",
            "feet",
            "sleeves",
            "bracers",
            "cuirass",
            "shoulders"
        ]
    );
    for (slot, cp) in &s.compiled {
        assert!(cp.warnings.is_empty(), "{slot}: {:?}", cp.warnings);
    }
    let preview = build_preview_json(&pack, &s).unwrap();
    assert_eq!(
        preview["diagnostics"]["rest_body_equipment_intersection_pairs"],
        0
    );
    let glb = export_budget_glb(&pack, &s, 7500).unwrap();
    let doc = parse_glb(&glb.bytes).unwrap();
    let triangles: u64 = doc.json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["primitives"].as_array().unwrap())
        .map(|p| {
            let i = p["indices"].as_u64().unwrap() as usize;
            doc.json["accessors"][i]["count"].as_u64().unwrap() / 3
        })
        .sum();
    eprintln!("default outfit: {triangles} triangles in the budgeted file");
    assert!(triangles <= 7500);

    // The older bracers have no fit against the sleeves they now cover.
    let mut wear = |slot: &str, text: &str| {
        let req = json!({"slot":slot,"recipe_text":text,"equipped":true});
        s.set_piece(&pack, serde_json::from_value(req).unwrap())
    };
    let piece = wear("forearms", FIXTURE_BRACERS_TEXT).unwrap()["piece"].take();
    let warnings = piece["warnings"].to_string();
    assert!(
        warnings.contains("not fitted: 'forearms' cuts through"),
        "{warnings}"
    );
    // Static Asset Generator models are refused with a reason.
    for id in [
        "armor_gothic",
        "armor_steel",
        "dress_dark_elf",
        "dress_kirtle",
    ] {
        let templates =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/assetgen/templates");
        let text = std::fs::read_to_string(templates.join(format!("{id}.json"))).unwrap();
        let error = format!("{:#}", wear("extra", &text).unwrap_err());
        assert!(error.contains("without an equipment_rig"), "{id}: {error}");
    }
    assert_eq!(s.pieces.len(), 8);
}

#[test]
fn equipment_studio_anatomy_piece_independence_assembly_bundle_and_glb() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let store_dir = temp_store_dir("backend");
    let mut session =
        EquipmentSession::from_character(&pack, OWNER_CHARACTER_TEXT, "owner", store_dir.clone())
            .expect("owner session");
    session
        .set_piece(
            &pack,
            serde_json::from_value(json!({
                "slot":"torso","recipe_text":DARK_ELF_LINEN_TUNIC_TEXT,"equipped":true,
                "recipe_file":"dark_elf_linen_tunic.json"
            }))
            .unwrap(),
        )
        .expect("surface-conforming linen tunic");
    assert_eq!(session.pieces.len(), 1);
    assert_eq!(session.pieces[0].slot, "torso");
    assert_eq!(
        session.pieces[0].recipe_id,
        "clothing.dark_elf.linen_bodice"
    );
    assert!(
        session.pieces[0]
            .recipe_text
            .contains("surface_conforming_strip")
    );
    assert_eq!(session.pieces[0].recipe_text, DARK_ELF_LINEN_TUNIC_TEXT);
    assert!(session.pieces.iter().all(|p| p.equipped && !p.hidden));
    // Add the independent plain-bracer fixture for multi-piece assembly tests.
    session
        .set_piece(
            &pack,
            SetPieceRequest {
                slot: "forearms".into(),
                name: Some("Plain fitted bracers (engineering fixture)".into()),
                layer: None,
                recipe_file: Some("plain_fitted_bracers.json".into()),
                recipe_text: FIXTURE_BRACERS_TEXT.to_string(),
                recipe: None,
                equipped: true,
                hidden: false,
                material_overrides: BTreeMap::new(),
            },
        )
        .expect("add plain bracers fixture");
    assert_eq!(session.pieces.len(), 2);
    assert_eq!(session.pieces[0].slot, "torso");
    assert_eq!(session.pieces[1].slot, "forearms");
    assert_eq!(session.character.raw_config_sha256.len(), 64);
    assert_eq!(
        session.character.config_hash,
        session.character.raw_config_sha256
    );
    assert_eq!(session.character.body_hash.len(), 64);
    assert_ne!(session.character.config_hash, session.character.body_hash);
    assert!(session.character.raw_config_text.contains("elf-ear-point"));
    assert!(session.character.raw_config_text.contains("rig_id"));
    assert!(session.character.rig_config_preserved);
    assert_eq!(session.character.ignored_parts.len(), 0);

    // Versioned anatomical export v1 richness.
    let anatomy = &session.character.anatomy;
    assert_eq!(anatomy["schema"], ANATOMY_SCHEMA);
    assert_eq!(anatomy["schema_version"], ANATOMY_SCHEMA_VERSION);
    assert_eq!(anatomy["units"], "mm");
    assert_eq!(anatomy["identity"]["topology_sha256"], pack.topology_sha256);
    assert_eq!(anatomy["identity"]["rig_id"], pack.rig.spec.rig_id);
    assert_eq!(anatomy["identity"]["joint_count"], 66);
    assert_eq!(
        anatomy["identity"]["config_hash"],
        session.character.config_hash
    );
    assert_eq!(
        anatomy["identity"]["body_hash"],
        session.character.body_hash
    );
    assert!(anatomy["body_dimensions"]["height_mm"].as_f64().unwrap() > 1200.0);
    for key in ["shoulders", "bust", "waist", "abdomen", "hips"] {
        assert!(
            anatomy["torso"]["landmarks"][key]["sampled_ring_mm"]
                .as_array()
                .unwrap()
                .len()
                == 16,
            "torso landmark {key}"
        );
    }
    assert!(anatomy["torso"]["sections"].as_array().unwrap().len() >= 20);
    assert!(
        anatomy["neck_head_ears"]["head_sections"]
            .as_array()
            .unwrap()
            .len()
            > 5
    );
    assert!(anatomy["neck_head_ears"]["ears"]["left"]["available"] == true);
    assert!(anatomy["neck_head_ears"]["ears"]["right"]["available"] == true);
    assert_eq!(
        anatomy["neck_head_ears"]["ears"]["elf_ear_point_detail"]["left"],
        1.0
    );
    for limb in ["upper_arm_L", "forearm_L", "thigh_L", "shin_L", "foot_L"] {
        assert!(
            anatomy["arms"].get(limb).is_some() || anatomy["legs"].get(limb).is_some(),
            "limb {limb} present"
        );
    }
    assert!(anatomy["arms"]["hand_L"]["bounds"]["available"] == true);
    assert!(
        anatomy["arms"]["finger_joint_chains"]["L.Thumb"]
            .as_array()
            .unwrap()
            .len()
            == 4
    );
    assert!(
        anatomy["arms"]["wrist_hand_finger_landmarks"]
            .as_object()
            .unwrap()
            .len()
            > 20
    );
    assert!(anatomy["legs"]["foot_sole_landmarks"]["L"]["available"] == true);
    assert!(
        !anatomy["legs"]["foot_sole_landmarks"]["L"]["contour_xz_mm"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(anatomy["joints"]["frames"].as_array().unwrap().len(), 66);
    let first_frame = &anatomy["joints"]["frames"][0];
    for key in [
        "head_mm",
        "tail_mm",
        "orientation_quat_xyzw",
        "axes_columns_mm_frame",
    ] {
        assert!(!first_frame[key].is_null(), "joint frame field {key}");
    }
    assert!(anatomy["joints"]["sockets"].get("socket_grip.R").is_some());
    assert!(anatomy["surface_landmarks"].as_array().unwrap().len() > 100);
    assert!(
        anatomy["sampled_contours"]["torso"][0]["points_mm"]
            .as_array()
            .unwrap()
            .len()
            == 16
    );
    assert!(
        anatomy["sampled_contours"]["limbs"]["forearm_L"][0]["points_mm"]
            .as_array()
            .unwrap()
            .len()
            == 12
    );
    let schema = anatomy_schema_json();
    assert_eq!(schema["schema"], ANATOMY_SCHEMA);
    assert_eq!(schema["schema_version"], ANATOMY_SCHEMA_VERSION);

    // Preview payload: full body preserved + clips + pieces + mask + layers.
    let preview = build_preview_json(&pack, &session).expect("preview");
    assert_eq!(preview["body"]["indices"].as_array().unwrap().len() % 3, 0);
    assert!(preview["body"]["positions"].as_array().unwrap().len() > 10_000 * 3);
    assert_eq!(preview["clips"].as_array().unwrap().len(), 4);
    let clip_ids: Vec<&str> = preview["clips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        clip_ids,
        vec!["neutral_idle", "walk", "sword_guard", "sword_attack"]
    );
    assert_eq!(preview["pieces"].as_array().unwrap().len(), 2);
    assert!(!preview["equipment"].as_array().unwrap().is_empty());
    assert!(
        preview["body_mask"]["masked_triangle_count"]
            .as_u64()
            .unwrap()
            > 100
    );
    assert_eq!(preview["validation"]["all_piece_recipes_valid"], true);
    assert_eq!(preview["validation"]["all_weights_normalized_max4"], true);
    assert!(
        preview["validation"]["unsupported_auxiliary_deformation_slots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(preview["assembly_layers"].as_array().unwrap().len() >= 2);

    // Independent per-piece recipe edit + independent material override.
    let torso_before = session.pieces[0].clone();
    let bracers_before = session.pieces[1].clone();
    let mut raw_recipe: Value = serde_json::from_str(&torso_before.recipe_text).unwrap();
    raw_recipe["parameter_values"]["fit_ease"] = json!(10.0);
    raw_recipe["revision"] = json!(4);
    let edited_text = serde_json::to_string_pretty(&raw_recipe).unwrap();
    let apply = session
        .set_piece(
            &pack,
            SetPieceRequest {
                slot: "torso".into(),
                name: None,
                layer: None,
                recipe_file: Some("dark_elf_linen_tunic.json".into()),
                recipe_text: edited_text.clone(),
                recipe: None,
                equipped: true,
                hidden: false,
                material_overrides: BTreeMap::new(),
            },
        )
        .expect("single piece replacement");
    assert_eq!(apply["scope"], "single_piece");
    assert_eq!(apply["slot"], "torso");
    assert_eq!(session.pieces[0].recipe_text, edited_text);
    assert_ne!(session.pieces[0].recipe_sha256, torso_before.recipe_sha256);
    assert_eq!(
        session.pieces[1].recipe_sha256, bracers_before.recipe_sha256,
        "other outfit piece recipe untouched"
    );
    assert_eq!(session.pieces[1].recipe_text, bracers_before.recipe_text);
    assert_eq!(session.pieces[0].recipe_revision, 4);

    // Failed generation preserves the previous successful piece assembly.
    let before_fail = session.pieces[0].recipe_sha256.clone();
    let bad = session.set_piece(
        &pack,
        SetPieceRequest {
            slot: "torso".into(),
            name: None,
            layer: None,
            recipe_file: None,
            recipe_text: r#"{"schema_version":1,"id":"bad","components":[]}"#.into(),
            recipe: None,
            equipped: true,
            hidden: false,
            material_overrides: BTreeMap::new(),
        },
    );
    assert!(bad.is_err(), "invalid recipe must be rejected");
    assert_eq!(session.pieces[0].recipe_sha256, before_fail);
    assert_eq!(session.pieces.len(), 2);

    // Material/dye override is per-piece and does not regenerate geometry.
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "cloth_dye".into(),
        character_studio::equipment_studio::MaterialOverride {
            color: Some([0.42, 0.11, 0.09]),
            metallic: None,
            roughness: None,
        },
    );
    let state_resp = session
        .set_piece_state(
            &pack,
            SetPieceStateRequest {
                slot: "torso".into(),
                equipped: None,
                hidden: None,
                layer: None,
                material_overrides: Some(overrides.clone()),
            },
        )
        .expect("material override");
    assert_eq!(state_resp["geometry_regenerated"], false);
    assert_eq!(state_resp["scope"], "single_piece_state_only");
    assert_eq!(
        state_resp["piece"]["materials"]["piece.torso:cloth_dye"]["color"],
        json!([0.42, 0.11, 0.09])
    );
    // Equip/hide toggle keeps geometry/other pieces intact.
    let hidden_resp = session
        .set_piece_state(
            &pack,
            SetPieceStateRequest {
                slot: "forearms".into(),
                equipped: None,
                hidden: Some(true),
                layer: None,
                material_overrides: None,
            },
        )
        .expect("hide piece");
    assert_eq!(hidden_resp["piece"]["hidden"], true);
    assert_eq!(hidden_resp["piece"]["equipped"], true);
    assert!(session.pieces[1].hidden);

    // Save/reload reproduces whole outfit (config + exact recipes + overrides).
    let saved = save_assembly(
        &session,
        &store_dir,
        Some("test_outfit"),
        Some("Test outfit save/load"),
    )
    .expect("save assembly");
    let saved_doc = saved["assembly"].clone();
    assert_eq!(saved_doc["schema"], OUTFIT_ASSEMBLY_SCHEMA);
    assert_eq!(saved_doc["schema_version"], OUTFIT_ASSEMBLY_SCHEMA_VERSION);
    assert_eq!(
        saved_doc["character"]["config_text"],
        session.character.raw_config_text
    );
    assert_eq!(saved_doc["pieces"].as_array().unwrap().len(), 2);
    assert_eq!(saved_doc["pieces"][0]["recipe_text"], edited_text);
    assert_eq!(
        saved_doc["pieces"][0]["material_overrides"]["cloth_dye"]["color"],
        json!([0.42, 0.11, 0.09])
    );
    assert_eq!(saved_doc["pieces"][1]["hidden"], true);
    assert!(Path::new(saved["saved_path"].as_str().unwrap()).is_file());

    // Remove a piece, then reload the saved assembly to prove reproduction.
    session.remove_piece("forearms").unwrap();
    assert_eq!(session.pieces.len(), 1);
    let (restored, summary) =
        load_assembly_document(&pack, &store_dir, &saved_doc).expect("load assembly document");
    assert_eq!(summary["piece_count"], 2);
    assert_eq!(
        restored.character.raw_config_text,
        session.character.raw_config_text
    );
    assert_eq!(restored.pieces.len(), 2);
    assert_eq!(restored.pieces[0].recipe_text, edited_text);
    assert_eq!(
        restored.pieces[0].material_overrides["cloth_dye"].color,
        Some([0.42, 0.11, 0.09])
    );
    assert!(restored.pieces[1].hidden);
    assert_eq!(
        restored.pieces[1].recipe_sha256,
        bracers_before.recipe_sha256
    );

    // Failed assembly load returns error and caller can preserve old session.
    let bad_doc = json!({
        "schema": OUTFIT_ASSEMBLY_SCHEMA,
        "schema_version": OUTFIT_ASSEMBLY_SCHEMA_VERSION,
        "character": {"config_text": session.character.raw_config_text},
        "pieces": [{"slot":"torso","recipe_text":"not json"}]
    });
    assert!(load_assembly_document(&pack, &store_dir, &bad_doc).is_err());
    assert_eq!(
        restored.pieces.len(),
        2,
        "old restored session unaffected by failed load"
    );

    // Full report: clipping samples (idle/walk/guard/attack), rigging, layers, mask, derived GLB.
    let report = build_full_report(&pack, &restored).expect("full report");
    assert_eq!(report["assembly"]["piece_count"], 2);
    assert!(report["clipping"]["pose_samples"].as_array().unwrap().len() >= 4);
    let sample_clips: Vec<&str> = report["clipping"]["pose_samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["clip"].as_str().unwrap())
        .collect();
    assert!(sample_clips.contains(&"walk"));
    assert!(sample_clips.contains(&"sword_guard"));
    assert!(sample_clips.contains(&"sword_attack"));
    assert_eq!(report["rigging"]["all_piece_weights_normalized_max4"], true);
    assert_eq!(report["rigging"]["canonical_joint_count"], 66);
    assert_eq!(report["body_mask"]["full_body_preserved"], true);
    assert!(
        report["body_mask"]["masked_triangle_count"]
            .as_u64()
            .unwrap()
            > 100
    );
    assert_eq!(report["derived_glb"]["authoritative"], false);
    assert_eq!(report["derived_glb"]["validation"]["skin_joint_count"], 66);
    assert_eq!(report["derived_glb"]["validation"]["animation_count"], 4);
    assert_eq!(report["derived_glb"]["sha256"].as_str().unwrap().len(), 64);
    assert!(
        !report["assembly_measured_outer_surfaces"]["layers"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Derived GLB contains both pieces + 66 joints + all four clips.
    let glb = export_session_glb(&pack, &restored).expect("export GLB");
    assert!(glb.bytes.starts_with(b"glTF"));
    assert_eq!(glb.report.skin_joint_count, 66);
    assert!(
        glb.report.generated_equipment_count >= 1,
        "visible/equipped pieces export; hidden forearms intentionally excluded"
    );

    // Offline authoring bundle has all required files and reproducible docs/schema.
    let bundle = build_authoring_bundle(&pack, &restored).expect("bundle zip");
    assert_eq!(&bundle[..4], &[0x50, 0x4b, 0x03, 0x04]);
    let bundle_text = String::from_utf8_lossy(&bundle);
    for name in [
        "manifest.json",
        "character_config.json",
        "character_evaluated.json",
        "anatomical_measurements.json",
        "anatomical_schema.json",
        "asset_generator_schema.json",
        "outfit_assembly.json",
        "reports/fit_validation_report.json",
        "docs/equipment-studio-anatomy-v1.md",
        "docs/equipment-studio.md",
        "recipes/torso.json",
        "recipes/forearms.json",
        "README.md",
    ] {
        assert!(
            bundle.windows(name.len()).any(|w| w == name.as_bytes()),
            "bundle contains {name}"
        );
    }
    assert!(bundle_text.contains("\"schema\": \"las.equipment_studio.authoring_bundle\""));
    assert!(bundle_text.contains("character_config_text") || bundle_text.contains("equipment_rig"));
    let mut manifest_raw = Vec::new();
    // Extract manifest.json local entry body from stored zip for validation.
    let needle = b"manifest.json";
    if let Some(pos) = bundle.windows(needle.len()).position(|w| w == needle) {
        let name_len = u16::from_le_bytes([bundle[pos - 4], bundle[pos - 3]]) as usize;
        let extra_len = u16::from_le_bytes([bundle[pos - 2], bundle[pos - 1]]) as usize;
        let comp_size = u32::from_le_bytes([
            bundle[pos - 12],
            bundle[pos - 11],
            bundle[pos - 10],
            bundle[pos - 9],
        ]) as usize;
        let data_start = pos + name_len + extra_len;
        if data_start + comp_size <= bundle.len() {
            manifest_raw.extend_from_slice(&bundle[data_start..data_start + comp_size]);
            let manifest: Value = serde_json::from_slice(&manifest_raw).unwrap();
            assert_eq!(manifest["schema"], "las.equipment_studio.authoring_bundle");
            assert_eq!(manifest["schema_versions"]["anatomy"], 1);
            assert_eq!(manifest["schema_versions"]["outfit_assembly"], 1);
        }
    }
    assert!(!manifest_raw.is_empty());
    let _ = FIXTURE_TUNIC_TEXT;
    let _ = std::fs::remove_dir_all(&store_dir);
}

#[test]
fn equipment_studio_http_routes_preserve_previous_state_on_failures() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let anim_dir = temp_store_dir("anim");
    let app =
        AppState::load_with_animation_dir(&mpfb_data(), Some(&custom_targets()), Some(&anim_dir))
            .expect("app state");
    let _ = &pack;
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });

    // Static page + assets served.
    let (status, headers, body) = http_get(addr, "/equipment-studio");
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("text/html"));
    assert!(String::from_utf8_lossy(&body).contains("Equipment Studio"));
    let (status, _, _) = http_get(addr, "/equipment-studio.js");
    assert_eq!(status, 200);
    let (status, _, _) = http_get(addr, "/equipment-studio.css");
    assert_eq!(status, 200);

    // Index + preview.
    let (status, _, body) = http_get(addr, "/api/equipment-studio");
    assert_eq!(status, 200);
    let index: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(index["schema"], "las.equipment_studio.index");
    assert_eq!(index["character"]["name"], "Dark elf female");
    // The clip list comes from the server; samples of one clip on demand.
    let (status, _, body) = http_get(addr, "/api/equipment-studio/clips");
    assert_eq!(status, 200);
    let list: Value = serde_json::from_slice(&body).unwrap();
    let groups = list["groups"].as_array().unwrap();
    assert_eq!(groups[0]["id"], "basic");
    assert!(groups.len() >= 5);
    let (status, _, body) = http_get(addr, "/api/equipment-studio/clip?id=seq_bash_combo");
    assert_eq!(status, 200);
    let clip: Value = serde_json::from_slice(&body).unwrap();
    assert!(clip.to_string().contains("seq_bash_combo"));
    let (status, _, _) = http_get(addr, "/api/equipment-studio/clip?id=no_such_clip");
    assert_eq!(status, 404);

    // Trade the default outfit for the single tunic these routes are checked on.
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let preview: Value = serde_json::from_slice(&body).unwrap();
    for p in preview["pieces"].as_array().unwrap() {
        let body = json!({"slot": p["slot"]}).to_string();
        let (status, _, _) = http_post_json(addr, "/api/equipment-studio/pieces/remove", &body);
        assert_eq!(status, 200);
    }
    let tunic = json!({"slot":"torso","recipe_text":DARK_ELF_LINEN_TUNIC_TEXT,"equipped":true});
    let (status, _, _) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/apply",
        &tunic.to_string(),
    );
    assert_eq!(status, 200);
    let (status, _, body) = http_get(addr, "/api/equipment-studio/preview");
    assert_eq!(status, 200);
    let preview: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(preview["pieces"].as_array().unwrap().len(), 1);
    assert_eq!(
        preview["pieces"][0]["recipe_id"],
        "clothing.dark_elf.linen_bodice"
    );
    assert_eq!(
        preview["pieces"][0]["rest_clearance"]["body_equipment_triangle_intersection_pairs"],
        0
    );
    assert!(
        preview["pieces"][0]["validation"]["fitting"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
    let initial_torso_sha = preview["pieces"][0]["recipe_sha256"]
        .as_str()
        .unwrap()
        .to_string();

    // Anatomy endpoints.
    let (status, _, body) = http_get(addr, "/api/equipment-studio/anatomy");
    assert_eq!(status, 200);
    let anatomy: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(anatomy["schema"], ANATOMY_SCHEMA);
    assert_eq!(anatomy["joints"]["frames"].as_array().unwrap().len(), 66);
    let (status, _, body) = http_get(addr, "/api/equipment-studio/anatomy/schema");
    assert_eq!(status, 200);
    let schema: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(schema["schema"], ANATOMY_SCHEMA);

    // Invalid piece apply returns 422 and preserves previous successful pieces.
    let bad_body = json!({
        "slot": "torso",
        "recipe_text": "{\"schema_version\":1,\"id\":\"broken\"}"
    });
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/apply",
        &serde_json::to_string(&bad_body).unwrap(),
    );
    assert_eq!(status, 422);
    let err: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(err["preserved_previous_assembly"], true);
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let after_bad: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(after_bad["pieces"].as_array().unwrap().len(), 1);
    assert_eq!(
        after_bad["pieces"][0]["recipe_sha256"].as_str().unwrap(),
        initial_torso_sha
    );

    // Valid single-piece apply changes only that slot.
    let mut tunic: Value = serde_json::from_str(FIXTURE_TUNIC_TEXT).unwrap();
    tunic["revision"] = json!(3);
    tunic["materials"]["cloth_dye"]["color"] = json!([0.12, 0.25, 0.22]);
    let apply_body = json!({
        "slot": "torso",
        "recipe_text": serde_json::to_string_pretty(&tunic).unwrap(),
        "equipped": true,
        "hidden": false
    });
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/apply",
        &serde_json::to_string(&apply_body).unwrap(),
    );
    assert_eq!(status, 200);
    let applied: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(applied["scope"], "single_piece");
    assert_eq!(applied["piece"]["recipe_revision"], 3);
    assert_eq!(
        applied["piece"]["materials"]["piece.torso:cloth_dye"]["color"],
        json!([0.12, 0.25, 0.22])
    );
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let after_apply: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        after_apply["pieces"][0]["recipe_revision"].as_u64(),
        Some(3)
    );
    // Add the plain-bracer fixture as an independent second piece.
    let bracers_body = json!({
        "slot": "forearms",
        "recipe_text": FIXTURE_BRACERS_TEXT,
        "equipped": true,
        "hidden": false
    });
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/apply",
        &serde_json::to_string(&bracers_body).unwrap(),
    );
    assert_eq!(status, 200);
    let bracers_applied: Value = serde_json::from_slice(&body).unwrap();
    let initial_bracers_sha = bracers_applied["piece"]["recipe_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let after_apply: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(after_apply["pieces"].as_array().unwrap().len(), 2);
    assert_eq!(
        after_apply["pieces"][1]["recipe_sha256"].as_str().unwrap(),
        initial_bracers_sha
    );

    // Material override + hide/equip state endpoints.
    let state_body = json!({
        "slot": "torso",
        "material_overrides": {
            "cloth_dye": {"color": [0.45, 0.12, 0.18], "metallic": 0.1, "roughness": 0.65}
        }
    });
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/state",
        &serde_json::to_string(&state_body).unwrap(),
    );
    assert_eq!(status, 200);
    let state_resp: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(state_resp["geometry_regenerated"], false);
    assert_eq!(
        state_resp["piece"]["materials"]["piece.torso:cloth_dye"]["color"],
        json!([0.45, 0.12, 0.18])
    );
    let hide_body = json!({"slot": "forearms", "hidden": true});
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/state",
        &serde_json::to_string(&hide_body).unwrap(),
    );
    assert_eq!(status, 200);
    let hide_resp: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(hide_resp["piece"]["hidden"], true);
    let show_body = json!({"slot": "forearms", "hidden": false});
    let (status, _, _) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/state",
        &serde_json::to_string(&show_body).unwrap(),
    );
    assert_eq!(status, 200);

    // Failed character import preserves previous session/assembly.
    let bad_config = json!({"schema_version": 1, "asset_pack": "wrong"});
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/character/import",
        &serde_json::to_string(&bad_config).unwrap(),
    );
    assert_eq!(status, 422);
    let imp_err: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(imp_err["error"]["preserved_previous_session"], true);
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let after_bad_import: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        after_bad_import["character"]["config_hash"],
        after_apply["character"]["config_hash"]
    );
    assert_eq!(
        after_bad_import["pieces"][0]["recipe_revision"].as_u64(),
        Some(3)
    );

    // Assembly save, mutate, failed load, successful load.
    let unique = format!("http_test_outfit_{}", std::process::id());
    let save_body = json!({"id": unique, "name": "HTTP test outfit"});
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/assembly/save",
        &serde_json::to_string(&save_body).unwrap(),
    );
    assert_eq!(status, 200);
    let saved: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved["id"], unique);
    let (status, _, body) = http_get(addr, "/api/equipment-studio/assemblies");
    assert_eq!(status, 200);
    let list: Value = serde_json::from_slice(&body).unwrap();
    assert!(
        list["assemblies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == unique)
    );
    let (status, _, body) = http_get(addr, &format!("/api/equipment-studio/assemblies/{unique}"));
    assert_eq!(status, 200);
    let doc: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(doc["schema"], OUTFIT_ASSEMBLY_SCHEMA);
    assert_eq!(doc["pieces"][0]["recipe_text"], apply_body["recipe_text"]);
    assert_eq!(
        doc["pieces"][0]["material_overrides"]["cloth_dye"]["color"],
        json!([0.45, 0.12, 0.18])
    );

    // Remove piece via API then restore saved assembly.
    let (status, _, _) = http_post_json(
        addr,
        "/api/equipment-studio/pieces/remove",
        &serde_json::to_string(&json!({"slot": "forearms"})).unwrap(),
    );
    assert_eq!(status, 200);
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let after_remove: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(after_remove["pieces"].as_array().unwrap().len(), 1);

    let bad_load = json!({"id": "../../not-a-valid-id"});
    let (status, _, _) = http_post_json(
        addr,
        "/api/equipment-studio/assembly/load",
        &serde_json::to_string(&bad_load).unwrap(),
    );
    assert!(status == 422 || status == 400);
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let still_one: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(still_one["pieces"].as_array().unwrap().len(), 1);

    let load_body = json!({"id": unique});
    let (status, _, body) = http_post_json(
        addr,
        "/api/equipment-studio/assembly/load",
        &serde_json::to_string(&load_body).unwrap(),
    );
    assert_eq!(status, 200);
    let loaded: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(loaded["loaded"], true);
    assert_eq!(loaded["assembly_summary"]["piece_count"], 2);
    let (_, _, body) = http_get(addr, "/api/equipment-studio/preview");
    let restored: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(restored["pieces"].as_array().unwrap().len(), 2);
    assert_eq!(restored["pieces"][0]["recipe_revision"].as_u64(), Some(3));
    assert_eq!(
        restored["pieces"][0]["material_overrides"]["cloth_dye"]["color"],
        json!([0.45, 0.12, 0.18])
    );

    // Report, GLB export, authoring bundle zip.
    let (status, _, body) = http_get(addr, "/api/equipment-studio/report");
    assert_eq!(status, 200);
    let report: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        report["schema"],
        "las.equipment_studio.fit_validation_report"
    );
    assert!(report["clipping"]["pose_samples"].as_array().unwrap().len() >= 4);
    assert_eq!(report["derived_glb"]["authoritative"], false);

    let (status, headers, body) = http_get(addr, "/api/equipment-studio/export");
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("model/gltf-binary"));
    assert!(body.starts_with(b"glTF"));
    assert!(headers.contains("X-Character-Studio-Equipment-Studio-Pieces"));

    let (status, headers, body) = http_get(addr, "/api/equipment-studio/bundle");
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("application/zip"));
    assert_eq!(&body[..4], &[0x50, 0x4b, 0x03, 0x04]);
    assert!(body.windows(9).any(|w| w == b"README.md".as_slice()));
    let bundle_text = String::from_utf8_lossy(&body);
    assert!(bundle_text.contains("anatomical_measurements.json"));
    assert!(
        bundle_text.contains("equipment_studio_authoring_bundle")
            || bundle_text.contains("outfit_assembly")
    );

    // Cleanup saved assembly file from the real store dir.
    let _ = std::fs::remove_file(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../art/lab/character-studio/out/equipment_studio/assemblies")
            .join(format!("{unique}.json")),
    );
    let _ = std::fs::remove_dir_all(&anim_dir);
    // Keep temp store for http test is default repo out; nothing else to clean.
}
