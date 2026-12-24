use character_studio::api::{AppState, bind_loopback, serve};
use character_studio::assets::AssetPack;
use character_studio::diagnostics::analyze_deformation;
use character_studio::export::{export_obj, export_state_json};
use character_studio::glb::{
    GlbAnimation, export_glb, export_glb_with_animations, parse_glb, read_accessor_f32,
};
use character_studio::landmarks::build_landmark_report;
use character_studio::morph::{Evaluation, evaluate};
use character_studio::preset::{
    CharacterState, LOOK_CLAY, LOOK_SKIN, MacroProfile, PREVIEW_UNDERGARMENT_PART, RaceWeights,
};
use character_studio::rig::{RigPoseEntry, RigState};
use character_studio::studio::{
    AttackEventLedger, AttentionConfig, AuthoredClipMeta, ContactCorrectionConfig, EquipmentConfig,
    EquipmentGrip, FootContactMarker, IkContactConfig, ShieldTargetConfig, StudioExtras,
    attack_events_at_time, attack_events_between, build_studio_payload, evaluate_studio,
    evaluate_studio_full, load_attack_definitions_from_dir, load_authored_clips_from_dir,
    save_attack_definition_to_dir, save_authored_clip_to_dir,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

fn mpfb_data() -> PathBuf {
    std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mpfb/data")
        })
}

fn mpfb_available() -> bool {
    mpfb_data().join("3dobjs/base.obj").is_file()
}

fn custom_targets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/lab/character-studio/custom_targets")
}

fn test_animation_dir(name: &str) -> PathBuf {
    // Put imported animations under a per-test parent so derived authored and
    // attack-definition stores are isolated too (they use store_dir.parent()).
    let root = std::env::temp_dir().join(format!(
        "cs-animation-store-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    root.join("imported_animations")
}

fn isolated_app(name: &str) -> (std::sync::Arc<AppState>, PathBuf) {
    let dir = test_animation_dir(name);
    let app =
        AppState::load_with_animation_dir(&mpfb_data(), Some(&custom_targets_dir()), Some(&dir))
            .unwrap();
    (app, dir)
}

fn load_pack() -> Option<AssetPack> {
    if !mpfb_available() {
        eprintln!("MPFB 2.0.18 data unavailable; skipping asset tests");
        return None;
    }
    Some(AssetPack::load(&mpfb_data(), Some(&custom_targets_dir())).expect("load asset pack"))
}

#[test]
fn asset_pack_counts_catalog_and_custom_targets() {
    let Some(pack) = load_pack() else { return };
    assert_eq!(pack.base_positions.len(), 19158);
    assert_eq!(pack.parsed_face_count, 18486);
    assert_eq!(pack.base_uvs.len(), 21334);
    assert_eq!(pack.groups.len(), 139);
    assert_eq!(pack.render.triangle_count, 27596);
    assert_eq!(pack.catalog.sections.len(), 24);
    assert_eq!(pack.catalog.controls.len(), 302);
    assert_eq!(pack.visible_groups.len(), 9);
    assert!(!pack.visible_groups.contains("helper-tights"));
    assert_eq!(pack.render.materials.len(), 5);
    assert_eq!(pack.preview_parts.len(), 1);
    assert!(!pack.catalog.macro_controls.controls.is_empty());
    assert!(pack.catalog.macro_controls.adjustable);
    assert_eq!(pack.catalog.macro_controls.adult_age_bounds, [0.5, 1.0]);
    assert_eq!(pack.catalog.macro_controls.controls.len(), 11);
    assert!(!pack.catalog.macro_controls.unsupported_macros.is_empty());
    assert_eq!(
        pack.catalog
            .material_controls
            .modes
            .iter()
            .map(|m| m.id)
            .collect::<Vec<_>>(),
        ["skin", "deep", "clay"]
    );
    assert!(!pack.catalog.material_controls.hair_available);
    assert!(pack.catalog.material_controls.hair_note.contains("hair"));
    assert_eq!(pack.catalog.presets.len(), 4);
    assert!(pack.catalog.presets.iter().any(|p| p.id == "human_male"));
    assert!(pack.catalog.presets.iter().any(|p| p.id == "dark_elf_male"));
    let male = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "human_male")
        .unwrap();
    assert_eq!(male.state.macro_profile.gender, 1.0);
    assert_eq!(male.state.materials.look, LOOK_SKIN);
    assert_eq!(male.state.parts.len(), 0);
    assert_eq!(pack.catalog.landmarks.schema_version, 1);
    assert_eq!(pack.catalog.preview_parts[0].id, PREVIEW_UNDERGARMENT_PART);
    assert!(!pack.catalog.preview_parts[0].default_visible);
    assert_eq!(pack.catalog.coverage.sections, 23);
    assert_eq!(pack.catalog.coverage.categories, 234);
    assert_eq!(pack.catalog.coverage.metadata_targets, 592);
    assert_eq!(pack.catalog.coverage.resolved_targets, 592);
    assert!(pack.catalog.coverage.missing_targets.is_empty());
    assert!(pack.catalog.coverage.unsupported_categories.is_empty());
    assert_eq!(pack.catalog.coverage.custom_controls, 2);
    assert_eq!(pack.custom_targets_loaded, 2);
    let dark = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_female")
        .unwrap();
    assert_eq!(
        dark.state.detail.get("custom/elf-ear-point:left"),
        Some(&1.0)
    );
    assert_eq!(dark.state.materials.skin_srgb, "#566478");
    let human = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "human_female")
        .unwrap();
    assert_eq!(human.state.detail.len(), 0);
    assert_eq!(human.state.topology_sha256, dark.state.topology_sha256);
}

#[test]
fn mpfb_oracle_sample_parity() {
    let Some(pack) = load_pack() else { return };
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let ev = evaluate(&pack, &state).expect("evaluate human");
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/mpfb_female_oracle_sample.json")).unwrap();
    let mut max_err = 0.0_f64;
    for (idx_str, expected) in fixture["vertices"].as_object().unwrap() {
        let idx: usize = idx_str.parse().unwrap();
        let actual = [
            ev.positions[idx * 3] as f64,
            ev.positions[idx * 3 + 1] as f64,
            ev.positions[idx * 3 + 2] as f64,
        ];
        let exp = [
            expected[0].as_f64().unwrap(),
            expected[1].as_f64().unwrap(),
            expected[2].as_f64().unwrap(),
        ];
        let err = ((actual[0] - exp[0]).powi(2)
            + (actual[1] - exp[1]).powi(2)
            + (actual[2] - exp[2]).powi(2))
        .sqrt();
        max_err = max_err.max(err);
    }
    assert!(
        max_err <= 0.001,
        "oracle max vertex error {max_err} m exceeds 1 mm"
    );
    assert_eq!(
        ev.active_targets
            .iter()
            .map(|t| t.target.as_str())
            .collect::<Vec<_>>(),
        vec![
            "macrodetails/african-female-young",
            "macrodetails/asian-female-young",
            "macrodetails/caucasian-female-young",
            "macrodetails/universal-female-young-averagemuscle-averageweight",
        ]
    );
    // Deterministic fresh evaluation and no cumulative drift after reset.
    let ev2 = evaluate(&pack, &state).unwrap();
    assert_eq!(ev.positions, ev2.positions);
    assert_eq!(ev.normals, ev2.normals);
}

#[test]
fn detail_sliders_deform_actual_mesh_and_custom_ears_are_local() {
    let Some(pack) = load_pack() else { return };
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    let mut edited = base.clone();
    edited
        .detail
        .insert("nose/nose-width1-decr-incr".into(), 0.8);
    edited
        .detail
        .insert("nose/nose-scale-vert-decr-incr".into(), -0.6);
    edited
        .detail
        .insert("torso/measure-shoulder-dist-decr-incr".into(), 0.7);
    let ev = evaluate(&pack, &edited).unwrap();
    let mut moved = 0usize;
    let mut max_delta = 0.0_f32;
    for i in 0..pack.base_positions.len() {
        let d = ((ev.positions[i * 3] - base_ev.positions[i * 3]).powi(2)
            + (ev.positions[i * 3 + 1] - base_ev.positions[i * 3 + 1]).powi(2)
            + (ev.positions[i * 3 + 2] - base_ev.positions[i * 3 + 2]).powi(2))
        .sqrt();
        if d > 1e-6 {
            moved += 1;
        }
        max_delta = max_delta.max(d);
    }
    assert!(moved > 100, "detail sliders affected only {moved} vertices");
    assert!(
        max_delta > 0.002,
        "max detail delta {max_delta} m is too small"
    );
    assert_eq!(edited.topology_sha256, base.topology_sha256);

    // Negative direction on an opposite slider selects the negative target.
    let mut neg = base.clone();
    neg.detail.insert("nose/nose-width1-decr-incr".into(), -0.8);
    let neg_ev = evaluate(&pack, &neg).unwrap();
    let mut neg_max = 0.0_f32;
    for i in 0..pack.base_positions.len() * 3 {
        neg_max = neg_max.max((neg_ev.positions[i] - ev.positions[i]).abs());
    }
    assert!(
        neg_max > 0.001,
        "opposite negative target did not differ from positive"
    );

    // Custom pointed ear target must be local to the authored ear patch and symmetric.
    let elf = CharacterState::dark_elf_female(&pack.asset_pack, &pack.topology_sha256);
    let elf_ev = evaluate(&pack, &elf).unwrap();
    let mut changed = Vec::new();
    for i in 0..pack.base_positions.len() {
        let d = ((elf_ev.positions[i * 3] - base_ev.positions[i * 3]).powi(2)
            + (elf_ev.positions[i * 3 + 1] - base_ev.positions[i * 3 + 1]).powi(2)
            + (elf_ev.positions[i * 3 + 2] - base_ev.positions[i * 3 + 2]).powi(2))
        .sqrt();
        if d > 1e-6 {
            changed.push(i);
        }
    }
    assert!(
        changed.len() <= 254 && changed.len() >= 240,
        "custom ear changed {} verts",
        changed.len()
    );
    assert_eq!(changed.len() % 2, 0);
    let max_ear = changed
        .iter()
        .map(|&i| {
            let d = [0, 1, 2]
                .map(|k| (elf_ev.positions[i * 3 + k] - base_ev.positions[i * 3 + k]) as f64);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .fold(0.0_f64, f64::max);
    assert!(
        max_ear > 0.03,
        "custom ear point max displacement {max_ear} m too subtle"
    );
    for &i in &changed {
        assert!(
            pack.base_positions[i][2] > 1.45,
            "ear target moved non-head vertex {i} at z={}",
            pack.base_positions[i][2]
        );
    }
    assert_eq!(elf_ev.positions.len(), base_ev.positions.len());
    assert_eq!(elf.topology_sha256, base.topology_sha256);
}

#[test]
fn validation_rejects_bad_state_and_export_round_trips() {
    let Some(pack) = load_pack() else { return };
    let mut state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let mut bad = state.clone();
    bad.asset_pack = "other-pack".into();
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.topology_sha256 = "deadbeef".into();
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.schema_version = 99;
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.macro_profile = MacroProfile::fixed_adult_female();
    bad.macro_profile.age = 0.25;
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.macro_profile.gender = 2.0;
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.materials.eyes_srgb = "not-a-colour".into();
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.materials.look = "chrome".into();
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.detail.insert("not/a-control".into(), 1.0);
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.detail.insert("nose/nose-width1-decr-incr".into(), 2.0);
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.parts.insert("hair".into(), Value::Bool(true));
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.parts.insert(
        PREVIEW_UNDERGARMENT_PART.into(),
        Value::String("yes".into()),
    );
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.rig = Some(Value::Null);
    assert!(evaluate(&pack, &bad).is_err());
    bad = state.clone();
    bad.materials.skin_srgb = "blue".into();
    assert!(evaluate(&pack, &bad).is_err());

    state
        .detail
        .insert("chin/chin-height-decr-incr".into(), 0.5);
    state.materials.skin_srgb = "#566478".into();
    let ev = evaluate(&pack, &state).unwrap();
    let text = export_obj(&pack, &state, &ev).unwrap();
    let parsed = character_studio::obj::parse_obj(&text).expect("exported OBJ should parse");
    assert_eq!(parsed.faces.len(), pack.render.triangle_count);
    assert_eq!(parsed.uvs.len(), parsed.uvs.len());
    assert_eq!(parsed.uvs.len(), {
        // unique UVs referenced by visible triangles
        let mut set = std::collections::BTreeSet::new();
        for t in &pack.render.triangle_sources {
            for c in &t.corners {
                set.insert(c.uv);
            }
        }
        set.len()
    });
    assert_eq!(parsed.groups.len(), pack.visible_groups.len());
    let json = export_state_json(&state).unwrap();
    let round: CharacterState = serde_json::from_str(&json).unwrap();
    assert_eq!(round, state);
}

#[test]
fn every_metadata_target_file_parses_with_bounded_sparse_reader() {
    let Some(pack) = load_pack() else { return };
    let mut checked = 0usize;
    let mut paths = std::collections::BTreeSet::new();
    for c in &pack.catalog.controls {
        for logical in [c.positive.as_ref(), c.negative.as_ref()]
            .into_iter()
            .flatten()
        {
            if logical.starts_with("custom/") {
                continue;
            }
            if paths.insert(logical.clone()) {
                let p = pack.target_path(logical).unwrap();
                let t = character_studio::target::load_target(&p, pack.base_positions.len())
                    .unwrap_or_else(|e| panic!("target {logical} failed: {e}"));
                assert!(
                    !t.is_empty() || logical.contains("triangle"),
                    "unexpected empty target {logical}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 400, "only checked {checked} targets");
    for mw in &pack.macro_stack {
        if paths.insert(mw.target.clone()) {
            character_studio::target::load_target(
                &pack.target_path(&mw.target).unwrap(),
                pack.base_positions.len(),
            )
            .unwrap();
            checked += 1;
        }
    }
    eprintln!("parsed {checked} metadata target files");
}

fn http_request_bytes(addr: SocketAddr, req: impl AsRef<[u8]>) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(req.as_ref()).unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP headers");
    let headers = String::from_utf8_lossy(&response[..split]).to_string();
    let body = response[split + 4..].to_vec();
    (headers, body)
}

fn http_request(addr: SocketAddr, req: &str) -> (String, String) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(req.as_bytes()).unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let text = String::from_utf8_lossy(&response).to_string();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap();
    (headers.to_string(), body.to_string())
}

#[test]
fn http_api_security_limits_and_loopback_only() {
    if !mpfb_available() {
        eprintln!("MPFB 2.0.18 data unavailable; skipping HTTP test");
        return;
    }
    let (app, _anim_dir) = isolated_app("http-security");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let state = CharacterState::human_female(
        "hm08-mpfb2.0.18-8e761e6624b8",
        "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087",
    );
    let body = serde_json::to_string(&serde_json::json!({"revision": 7, "state": state})).unwrap();

    let (h, b) = http_request(addr, "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let health: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["api_version"], 1);
    assert_eq!(health["macro_adjustable"], true);
    assert_eq!(health["macro_controls"], 11);
    assert_eq!(health["preview_parts"], 1);
    assert_eq!(health["landmark_schema_version"], 1);
    assert!(health["reference_macro_stack"].as_array().unwrap().len() >= 4);

    let (h, b) = http_request(addr, "GET /api/mesh HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let mesh: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(mesh["preview_parts"].as_array().unwrap().len(), 1);
    assert_eq!(mesh["preview_parts"][0]["default_visible"], false);
    assert_eq!(mesh["preview_parts"][0]["id"], PREVIEW_UNDERGARMENT_PART);
    assert_eq!(mesh["landmarks"]["schema_version"], 1);
    assert!(mesh["preview_parts"][0]["triangle_count"].as_u64().unwrap() > 50);

    let (h, b) = http_request(addr, "GET /api/catalog HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let catalog: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(catalog["macro_controls"]["adjustable"], true);
    assert_eq!(
        catalog["macro_controls"]["controls"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
    assert_eq!(catalog["presets"].as_array().unwrap().len(), 4);
    assert_eq!(catalog["material_controls"]["hair_available"], false);
    assert_eq!(catalog["preview_parts"].as_array().unwrap().len(), 1);

    let (h, _) = http_request(addr, "GET /../../etc/passwd HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 400"), "{h}");
    let (h, _) = http_request(addr, "GET /nope HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 404"), "{h}");

    let eval_req = format!(
        "POST /api/v1/evaluate HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        addr.port(),
        body.len(),
        body
    );
    let (h, b) = http_request(addr, &eval_req);
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let response: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(response["revision"], 7);
    assert_eq!(response["positions"].as_array().unwrap().len(), 19158 * 3);
    assert!(response["evaluation_ms"].as_f64().unwrap() > 0.0);

    // Wrong content-type and cross-origin writes are rejected.
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 400"), "{h}");
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");
    // Oversized content-length is refused before body read.
    let (h, _) = http_request(
        addr,
        "POST /api/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 9999999\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 413"), "{h}");
    let (h, _) = http_request(
        addr,
        "POST /api/export?format=stl HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 400"), "{h}");

    // Unknown detail yields 422 with explanation.
    let bad_body = body.replace("\"detail\":{}", "\"detail\":{\"bad\":1}");
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bad_body.len(),
            bad_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}\n{b}");
    assert!(b.contains("unknown detail control"));

    // Phase C landmarks endpoint, export format and security checks.
    let state_body = serde_json::to_string(&state).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/landmarks HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            state_body.len(),
            state_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let landmarks: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(landmarks["landmark_schema_version"], 1);
    assert_eq!(landmarks["helper_group_count"], 125);
    assert_eq!(landmarks["helper_vertex_count"], 1000);
    assert_eq!(landmarks["joint_groups"].as_array().unwrap().len(), 125);
    assert_eq!(
        landmarks["helper_joint_metadata"].as_array().unwrap().len(),
        125
    );
    assert!(
        landmarks["helper_metadata_summary"]["upstream_rig_reference_count"]
            .as_u64()
            .unwrap()
            > 500
    );
    let (h, _) = http_request(addr, "GET /api/landmarks HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/landmarks HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            state_body.len(),
            state_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");
    let mut bad_macro_state = state.clone();
    bad_macro_state.macro_profile.age = 0.25;
    let bad_macro_body = serde_json::to_string(&bad_macro_state).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/landmarks HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bad_macro_body.len(),
            bad_macro_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}\n{b}");
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/export?format=landmarks HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            state_body.len(),
            state_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    assert!(h.contains("_landmarks.json"), "{h}");
    let exported: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(exported["landmark_schema_version"], 1);
    let mut part_state = state.clone();
    part_state
        .parts
        .insert(PREVIEW_UNDERGARMENT_PART.to_string(), Value::Bool(true));
    let part_body = serde_json::to_string(&part_state).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/export?format=obj HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            part_body.len(),
            part_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        b.contains("g basic_undergarment_preview\n"),
        "OBJ export omitted preview part"
    );

    // Loopback binding is enforced.
    assert!(bind_loopback("0.0.0.0:0".parse().unwrap()).is_err());
}

fn profile_from_fixture(value: &Value) -> MacroProfile {
    serde_json::from_value(value.clone()).expect("fixture macro profile")
}

#[test]
fn phase_c_macro_profiles_match_mpfb_fixture_and_resolve_all_targets() {
    let Some(pack) = load_pack() else { return };
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/mpfb_phase_c_oracle_sample.json")).unwrap();
    let profiles = fixture["profiles"].as_object().unwrap();
    assert_eq!(profiles.len(), 12);
    let tolerance = fixture["max_expected_parity_m"].as_f64().unwrap();
    let base_state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let mut worst_error = 0.0_f64;
    for (name, profile_data) in profiles {
        let macro_profile = profile_from_fixture(&profile_data["macro"]);
        macro_profile
            .validate_adult()
            .unwrap_or_else(|e| panic!("profile {name} rejected: {e}"));
        let mut state = base_state.clone();
        state.macro_profile = macro_profile;
        state.name = name.clone();
        let ev = evaluate(&pack, &state)
            .unwrap_or_else(|e| panic!("profile {name} failed evaluation: {e}"));
        assert_eq!(ev.positions.len(), pack.base_positions.len() * 3);
        assert!(ev.positions.iter().all(|v| v.is_finite()));
        assert!(ev.normals.iter().all(|v| v.is_finite()));

        // Resolved target stack names and weights must match the MPFB oracle.
        let expected_stack = profile_data["resolved_stack"].as_array().unwrap();
        let expected_map: std::collections::BTreeMap<String, f64> = expected_stack
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().unwrap().to_string(),
                    pair[1].as_f64().unwrap(),
                )
            })
            .collect();
        let actual_map: std::collections::BTreeMap<String, f64> = ev
            .active_targets
            .iter()
            .map(|t| (t.target.clone(), t.weight))
            .collect();
        assert_eq!(
            actual_map.len(),
            expected_map.len(),
            "profile {name} resolved target count differs"
        );
        for (target, expected_weight) in &expected_map {
            let actual = actual_map
                .get(target)
                .unwrap_or_else(|| panic!("profile {name} missing target {target}"));
            assert!(
                (actual - expected_weight).abs() < 1e-12,
                "profile {name} target {target} weight {actual} != {expected_weight}"
            );
            assert!(
                pack.target_path(target).is_ok(),
                "profile {name} target {target} missing from pinned pack"
            );
        }

        let sample = profile_data["vertices"].as_object().unwrap();
        assert_eq!(
            sample.len(),
            fixture["sample_vertex_count"].as_u64().unwrap() as usize
        );
        for (idx_str, expected) in sample {
            let idx: usize = idx_str.parse().unwrap();
            let actual = [
                ev.positions[idx * 3] as f64,
                ev.positions[idx * 3 + 1] as f64,
                ev.positions[idx * 3 + 2] as f64,
            ];
            let exp = [
                expected[0].as_f64().unwrap(),
                expected[1].as_f64().unwrap(),
                expected[2].as_f64().unwrap(),
            ];
            let err = ((actual[0] - exp[0]).powi(2)
                + (actual[1] - exp[1]).powi(2)
                + (actual[2] - exp[2]).powi(2))
            .sqrt();
            worst_error = worst_error.max(err);
            assert!(
                err <= tolerance,
                "profile {name} vertex {idx} error {err:.9} m exceeds {tolerance}"
            );
        }
    }
    assert!(
        worst_error <= tolerance,
        "worst Phase C oracle error {worst_error} m exceeds {tolerance} m"
    );
    // Every profile keeps canonical topology and helper geometry stable.
    assert_eq!(pack.base_positions.len(), 19158);
    assert_eq!(pack.groups.len(), 139);
    assert_eq!(pack.group_info.len(), 139);
}

#[test]
fn phase_c_macro_validation_combinations_and_no_reset_drift() {
    let Some(pack) = load_pack() else { return };
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    for (field, bad) in [
        ("gender", -0.01),
        ("gender", 1.01),
        ("age", 0.499),
        ("age", 1.01),
        ("muscle", 1.2),
        ("weight", -0.2),
        ("proportions", 2.0),
        ("height", -1.0),
        ("cupsize", 1.1),
        ("firmness", -0.5),
    ] {
        let mut state = base.clone();
        match field {
            "gender" => state.macro_profile.gender = bad,
            "age" => state.macro_profile.age = bad,
            "muscle" => state.macro_profile.muscle = bad,
            "weight" => state.macro_profile.weight = bad,
            "proportions" => state.macro_profile.proportions = bad,
            "height" => state.macro_profile.height = bad,
            "cupsize" => state.macro_profile.cupsize = bad,
            "firmness" => state.macro_profile.firmness = bad,
            _ => unreachable!(),
        }
        let err = evaluate(&pack, &state).unwrap_err();
        assert!(
            err.contains("macro") && err.contains(field),
            "unexpected error for {field}={bad}: {err}"
        );
    }
    let mut child = base.clone();
    child.macro_profile.age = 0.25;
    let err = evaluate(&pack, &child).unwrap_err();
    assert!(
        err.contains("adult"),
        "child age error was not explicit: {err}"
    );
    for race_bad in [
        RaceWeights {
            asian: -0.1,
            caucasian: 0.5,
            african: 0.5,
        },
        RaceWeights {
            asian: 0.5,
            caucasian: 1.1,
            african: 0.5,
        },
    ] {
        let mut state = base.clone();
        state.macro_profile.race = race_bad;
        assert!(evaluate(&pack, &state).is_err());
    }
    let mut nan_state = base.clone();
    nan_state.macro_profile.muscle = f64::NAN;
    assert!(evaluate(&pack, &nan_state).is_err());

    // Short/stocky vs tall/slender, male/female, old and extreme combinations.
    let mut profiles = std::collections::BTreeMap::<&str, (MacroProfile, Vec<f32>)>::new();
    let mut add = |name: &'static str, edit: fn(&mut MacroProfile)| {
        let mut state = base.clone();
        edit(&mut state.macro_profile);
        let ev = evaluate(&pack, &state).unwrap();
        profiles.insert(name, (state.macro_profile, ev.positions));
    };
    add("female", |_| {});
    add("male", |p| p.gender = 1.0);
    add("short_stocky", |p| {
        p.height = 0.0;
        p.weight = 1.0;
    });
    add("tall_slender", |p| {
        p.height = 1.0;
        p.weight = 0.0;
        p.muscle = 0.0;
    });
    add("short_slender", |p| {
        p.height = 0.0;
        p.weight = 0.0;
        p.muscle = 0.0;
    });
    add("old", |p| {
        p.age = 1.0;
        p.weight = 0.8;
        p.proportions = 0.0;
    });
    add("extreme", |p| {
        p.gender = 0.0;
        p.age = 1.0;
        p.muscle = 1.0;
        p.weight = 1.0;
        p.proportions = 1.0;
        p.height = 0.0;
        p.cupsize = 1.0;
        p.firmness = 0.0;
    });

    let bounds = |positions: &[f32]| -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in positions.chunks_exact(3) {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    };
    let (_, short_pos) = &profiles["short_stocky"];
    let (_, tall_pos) = &profiles["tall_slender"];
    let (short_min, short_max) = bounds(short_pos);
    let (tall_min, tall_max) = bounds(tall_pos);
    assert!(
        tall_max[2] - tall_min[2] > short_max[2] - short_min[2] + 0.05,
        "tall profile is not meaningfully taller"
    );
    let (short_slender_min, short_slender_max) = bounds(&profiles["short_slender"].1);
    let torso_span = |positions: &[f32]| -> f32 {
        // Arm span grows with height too; compare pelvis-to-chest width using
        // body vertices whose height is in the torso band.
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        for p in positions.chunks_exact(3) {
            if p[2] > 0.75 && p[2] < 1.25 && p[0].abs() < 0.38 {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
            }
        }
        max_x - min_x
    };
    let _ = (short_slender_min, short_slender_max);
    let stocky_span = torso_span(short_pos);
    let slender_span = torso_span(&profiles["short_slender"].1);
    assert!(
        stocky_span > slender_span + 0.005,
        "stocky torso {stocky_span} not broader than slender torso {slender_span}"
    );
    let differing = |a: &[f32], b: &[f32]| -> usize {
        a.chunks_exact(3)
            .zip(b.chunks_exact(3))
            .filter(|(p, q)| {
                (p[0] - q[0]).abs() + (p[1] - q[1]).abs() + (p[2] - q[2]).abs() > 0.002
            })
            .count()
    };
    let (_, female_pos) = &profiles["female"];
    let (_, male_pos) = &profiles["male"];
    assert!(
        differing(female_pos, male_pos) > 2000,
        "male/female macro profiles differ on too few vertices"
    );
    assert!(differing(female_pos, &profiles["old"].1) > 100);
    assert!(differing(female_pos, &profiles["extreme"].1) > 2000);
    for (name, (_, pos)) in &profiles {
        assert_eq!(pos.len(), pack.base_positions.len() * 3, "profile {name}");
        assert!(pos.iter().all(|v| v.is_finite()), "profile {name}");
    }

    // Repeated mixed edits never accumulate drift: reset returns exact base.
    let mut edited = base.clone();
    for step in 0..40 {
        let t = (step as f64) / 39.0;
        edited.macro_profile.height = t;
        edited.macro_profile.weight = 1.0 - t;
        edited.macro_profile.muscle = (t * 1.7).fract();
        edited.macro_profile.gender = (t * 3.0).fract();
        edited.macro_profile.age = 0.5 + 0.5 * t;
        edited
            .detail
            .insert("nose/nose-width1-decr-incr".to_string(), (t * 2.0) - 1.0);
        edited
            .detail
            .insert("chin/chin-height-decr-incr".to_string(), t * 1.0);
        let ev = evaluate(&pack, &edited).unwrap();
        assert!(ev.positions.iter().all(|v| v.is_finite()));
    }
    let reset_ev = evaluate(&pack, &base).unwrap();
    assert_eq!(reset_ev.positions, base_ev.positions);
    assert_eq!(reset_ev.normals, base_ev.normals);
    assert_eq!(reset_ev.active_targets, base_ev.active_targets);
    assert_eq!(reset_ev.bounds, base_ev.bounds);
}

#[test]
fn phase_c_materials_parts_export_and_legacy_save_compatibility() {
    let Some(pack) = load_pack() else { return };
    let mut base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();

    // Clay look changes presentation state only, never geometry/weights.
    let mut clay = base.clone();
    clay.materials.look = LOOK_CLAY.into();
    let clay_ev = evaluate(&pack, &clay).unwrap();
    assert_eq!(clay_ev.positions, base_ev.positions);
    assert_eq!(clay_ev.normals, base_ev.normals);
    assert_eq!(clay_ev.active_targets, base_ev.active_targets);

    // Eye tint is validated and independent from skin tint.
    let mut tinted = base.clone();
    tinted.materials.eyes_srgb = "#5D7D99".into();
    tinted.materials.skin_srgb = "#394655".into();
    let tinted_ev = evaluate(&pack, &tinted).unwrap();
    assert_eq!(tinted_ev.positions, base_ev.positions);
    let mut bad = base.clone();
    bad.materials.eyes_srgb = "#12345".into();
    assert!(evaluate(&pack, &bad).is_err());
    bad = base.clone();
    bad.materials.look = "neon".into();
    assert!(evaluate(&pack, &bad).is_err());

    // Default preview part is off and does not alter anatomical body geometry.
    assert!(base.parts.is_empty());
    assert!(base_ev.parts_visible.is_empty());
    let mut dressed = base.clone();
    dressed
        .parts
        .insert(PREVIEW_UNDERGARMENT_PART.to_string(), Value::Bool(true));
    let dressed_ev = evaluate(&pack, &dressed).unwrap();
    assert_eq!(
        dressed_ev.parts_visible,
        vec![PREVIEW_UNDERGARMENT_PART.to_string()]
    );
    assert_eq!(dressed_ev.positions, base_ev.positions);
    assert_eq!(dressed_ev.normals, base_ev.normals);
    assert_eq!(dressed_ev.active_targets, base_ev.active_targets);
    let part = &pack.preview_parts[0];
    assert!(
        part.triangle_count > 50,
        "preview part is unexpectedly tiny"
    );
    assert_eq!(part.indices.len(), part.triangle_count * 3);
    assert!(
        pack.preview_parts
            .iter()
            .all(|p| p.id != "helper-tights" && p.material_id == 4)
    );

    // OBJ export includes the optional preview part only when enabled.
    let off_obj = export_obj(&pack, &base, &base_ev).unwrap();
    let off_parsed = character_studio::obj::parse_obj(&off_obj).unwrap();
    assert_eq!(off_parsed.faces.len(), pack.render.triangle_count);
    assert!(
        !off_parsed
            .groups
            .contains(&"basic_undergarment_preview".to_string())
    );
    let on_obj = export_obj(&pack, &dressed, &dressed_ev).unwrap();
    let on_parsed = character_studio::obj::parse_obj(&on_obj).unwrap();
    assert_eq!(
        on_parsed.faces.len(),
        pack.render.triangle_count + part.triangle_count
    );
    assert!(
        on_parsed
            .groups
            .contains(&"basic_undergarment_preview".to_string())
    );
    assert_eq!(on_parsed.groups.len(), pack.visible_groups.len() + 1);

    // Save/load round-trip preserves materials, parts and macro profile.
    let json = export_state_json(&dressed).unwrap();
    let round: CharacterState = serde_json::from_str(&json).unwrap();
    assert_eq!(round, dressed);
    assert_eq!(round.materials.look, LOOK_SKIN);
    assert_eq!(round.materials.eyes_srgb, "#D9D3C7");

    // Legacy Phase A/B save shape (materials only had skin_srgb) loads with
    // defaults and evaluates identically to the human_female preset.
    let legacy_json = r##"{
      "schema_version": 1,
      "asset_pack": "hm08-mpfb2.0.18-8e761e6624b8",
      "topology_sha256": "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087",
      "name": "Human female",
      "preset": "human_female",
      "macro": {
        "gender": 0.0, "age": 0.5, "muscle": 0.5, "weight": 0.5,
        "proportions": 0.5, "height": 0.5, "cupsize": 0.5, "firmness": 0.5,
        "race": {"asian": 0.3333333333333333, "caucasian": 0.3333333333333333, "african": 0.3333333333333333}
      },
      "detail": {},
      "materials": {"skin_srgb": "#C8A590"},
      "parts": {},
      "rig": null
    }"##;
    let legacy: CharacterState = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(legacy.materials.eyes_srgb, "#D9D3C7");
    assert_eq!(legacy.materials.look, LOOK_SKIN);
    assert_eq!(legacy.parts.len(), 0);
    assert_eq!(legacy.macro_profile, MacroProfile::fixed_adult_female());
    let legacy_ev = evaluate(&pack, &legacy).unwrap();
    assert_eq!(legacy_ev.positions, base_ev.positions);
    base.materials.look = LOOK_CLAY.into();
    assert!(evaluate(&pack, &base).is_ok());
}

#[test]
fn phase_c_landmarks_and_helper_metadata_are_versioned_and_tracked() {
    let Some(pack) = load_pack() else { return };
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    let report = build_landmark_report(&pack, &base, &base_ev.positions).unwrap();
    assert_eq!(report.landmark_schema_version, 1);
    assert_eq!(report.canonical_vertex_count, 19158);
    assert_eq!(report.helper_group_count, 125);
    assert_eq!(report.helper_vertex_count, 1000);
    assert_eq!(report.joint_groups.len(), 125);
    assert!(report.joint_groups.iter().all(|p| p.vertex_count == 8));
    assert!(
        report
            .joint_groups
            .iter()
            .all(|p| p.canonical_vertices.len() == 8)
    );
    assert!(
        report
            .joint_groups
            .iter()
            .all(|p| p.position.iter().all(|v| v.is_finite()))
    );
    for p in &report.joint_groups {
        let from_group = pack
            .groups
            .iter()
            .position(|g| g == &p.source_group)
            .map(|gid| {
                let mut sum = [0.0_f64; 3];
                for &idx in &pack.group_vertices[gid] {
                    for k in 0..3 {
                        sum[k] += base_ev.positions[idx as usize * 3 + k] as f64;
                    }
                }
                let n = pack.group_vertices[gid].len() as f64;
                [sum[0] / n, sum[1] / n, sum[2] / n]
            })
            .unwrap();
        for k in 0..3 {
            assert!((p.position[k] as f64 - from_group[k]).abs() < 1e-5);
        }
    }
    let primary_ids: std::collections::BTreeSet<&str> = report
        .primary_landmarks
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    for required in [
        "shoulder_L",
        "shoulder_R",
        "elbow_L",
        "elbow_R",
        "wrist_L",
        "wrist_R",
        "hip_L",
        "hip_R",
        "knee_L",
        "knee_R",
        "ankle_L",
        "ankle_R",
        "finger_1_1_L",
        "finger_1_4_L",
        "finger_2_2_L",
        "finger_3_3_L",
        "finger_4_4_L",
        "finger_5_1_R",
        "toe_1_1_L",
        "toe_1_3_L",
        "toe_5_4_R",
        "head_base",
        "pelvis",
        "neck",
    ] {
        assert!(
            primary_ids.contains(required),
            "missing landmark {required}"
        );
    }
    assert_eq!(report.primary_landmarks.len(), 38 + 40 + 40);

    // Actual helper-to-joint metadata: vertex ranges and upstream cube refs.
    assert_eq!(report.helper_joint_metadata.len(), 125);
    assert!(
        report
            .helper_joint_metadata
            .iter()
            .all(|m| m.vertex_ranges_match_metadata && m.canonical_vertex_count == 8)
    );
    assert_eq!(
        report.helper_metadata_summary.joint_cubes_ranges,
        vec![[13606, 14597], [19150, 19157]]
    );
    assert_eq!(report.helper_metadata_summary.upstream_rig_files.len(), 8);
    assert!(report.helper_metadata_summary.upstream_rig_reference_count > 500);
    let hand = report
        .helper_joint_metadata
        .iter()
        .find(|m| m.source_group == "joint-l-hand")
        .unwrap();
    assert!(hand.upstream_cube_references.iter().any(|r| {
        r.rig_file == "rig.mixamo.json"
            && r.bone == "mixamorig:LeftHand"
            && r.end == "head"
            && r.strategy == "CUBE"
    }));
    assert!(hand.upstream_cube_references.iter().any(|r| {
        r.rig_file == "rig.mixamo.json" && r.bone == "mixamorig:LeftForeArm" && r.end == "tail"
    }));

    // Every side-paired helper mirrors across canonical X in neutral state.
    let by_group: std::collections::BTreeMap<&str, [f32; 3]> = report
        .joint_groups
        .iter()
        .map(|p| (p.source_group.as_str(), p.position))
        .collect();
    for (group, left_pos) in &by_group {
        if let Some(rest) = group.strip_prefix("joint-l-") {
            let right_group = format!("joint-r-{rest}");
            if let Some(right_pos) = by_group.get(right_group.as_str()) {
                assert!(
                    (left_pos[0] + right_pos[0]).abs() < 1e-4,
                    "{group} x mirror"
                );
                assert!(
                    (left_pos[1] - right_pos[1]).abs() < 1e-4,
                    "{group} y mirror"
                );
                assert!(
                    (left_pos[2] - right_pos[2]).abs() < 1e-4,
                    "{group} z mirror"
                );
            }
        }
    }

    // Changed proportions move anatomical landmarks without changing topology.
    let mut tall = base.clone();
    tall.macro_profile.height = 1.0;
    tall.macro_profile.weight = 0.0;
    tall.macro_profile.muscle = 0.0;
    let tall_ev = evaluate(&pack, &tall).unwrap();
    let tall_report = build_landmark_report(&pack, &tall, &tall_ev.positions).unwrap();
    assert_eq!(tall_report.helper_group_count, 125);
    assert_eq!(tall_report.joint_groups.len(), 125);
    let tall_by_group: std::collections::BTreeMap<&str, [f32; 3]> = tall_report
        .joint_groups
        .iter()
        .map(|p| (p.source_group.as_str(), p.position))
        .collect();
    for group in [
        "joint-pelvis",
        "joint-head",
        "joint-l-shoulder",
        "joint-l-elbow",
        "joint-l-hand",
        "joint-l-upper-leg",
        "joint-l-knee",
        "joint-l-ankle",
        "joint-l-finger-3-2",
        "joint-l-toe-1-2",
    ] {
        let a = by_group[group];
        let b = tall_by_group[group];
        let moved = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        assert!(
            moved > 0.002,
            "{group} moved only {moved} m for tall slender"
        );
    }
    let mut short = base.clone();
    short.macro_profile.height = 0.0;
    short.macro_profile.weight = 1.0;
    let short_ev = evaluate(&pack, &short).unwrap();
    let short_report = build_landmark_report(&pack, &short, &short_ev.positions).unwrap();
    let short_by_group: std::collections::BTreeMap<&str, [f32; 3]> = short_report
        .joint_groups
        .iter()
        .map(|p| (p.source_group.as_str(), p.position))
        .collect();
    assert!(short_by_group["joint-head"][2] < tall_by_group["joint-head"][2] - 0.05);
    assert!(short_by_group["joint-l-knee"][2] < tall_by_group["joint-l-knee"][2] - 0.02);
    assert!(
        short_report
            .joint_groups
            .iter()
            .all(|p| p.position.iter().all(|v| v.is_finite()))
    );
}

#[test]
fn phase_d_reference_rig_schema_fit_and_rest_skinning() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    assert_eq!(rig.spec.rig_id, "las_mixamo_female_v1");
    assert_eq!(rig.spec.joints.len(), 66);
    assert_eq!(rig.diagnostics.weighted_joints, 52);
    assert_eq!(rig.diagnostics.leaf_marker_joints, 13);
    assert_eq!(rig.diagnostics.canonical_vertices, 19158);
    assert_eq!(rig.diagnostics.max_influences, 7);
    assert_eq!(rig.diagnostics.unweighted_vertices, 0);
    assert_eq!(rig.diagnostics.weights_on_root_controls_or_leaf_markers, 0);
    assert_eq!(rig.weights.len(), 19158);
    assert_eq!(
        rig.weights_source_fbx_sha256,
        "db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607"
    );
    let prov = &rig.spec.provenance;
    assert_eq!(prov["source_armature_bones"], 65);
    assert_eq!(prov["source_mesh_vertices"], 13380);
    assert_eq!(prov["source_mesh_faces"], 13378);
    assert_eq!(prov["topology_proof"]["body_faces_matched"], 13378);
    assert_eq!(
        prov["topology_proof"]["canonical_face_list_sha256"],
        prov["topology_proof"]["reference_face_list_sha256"]
    );
    assert_eq!(rig.spec.semantic_aliases.len(), 66);
    assert_eq!(rig.spec.v2bm_aliases.len(), 66);
    assert_eq!(
        rig.spec.semantic_aliases.get("pelvis").map(String::as_str),
        Some("mixamorig:Hips")
    );
    assert_eq!(
        rig.spec.semantic_aliases.get("hand.L").map(String::as_str),
        Some("mixamorig:LeftHand")
    );
    assert_eq!(
        rig.spec
            .semantic_aliases
            .get("index_01.R")
            .map(String::as_str),
        Some("mixamorig:RightHandIndex1")
    );
    assert_eq!(rig.spec.mirror_map.len(), 58);
    assert_eq!(rig.spec.sockets.len(), 11);
    for socket in &rig.spec.sockets {
        assert!(
            rig.joint_by_name.contains_key(&socket.parent),
            "socket {}",
            socket.name
        );
    }
    assert!(rig.spec.twist_helpers.is_empty());
    assert!(
        rig.spec
            .control_aliases
            .contains_key("control_root_placement")
    );
    // Root has no weights; leaf markers have no weights.
    for j in &rig.spec.joints {
        if j.name == "las_motion_root" || j.leaf_marker || !j.weighted {
            assert!(
                rig.weights
                    .iter()
                    .all(|entries| entries.iter().all(|(idx, _)| *idx as usize != j.index))
            );
        }
    }
    // All weight vectors are finite, nonnegative, normalized, and weighted joints only.
    for (vi, entries) in rig.weights.iter().enumerate() {
        assert!(!entries.is_empty(), "vertex {vi} unweighted");
        let sum: f32 = entries.iter().map(|(_, w)| *w).sum();
        assert!((sum - 1.0).abs() < 1e-5, "vertex {vi} weight sum {sum}");
        for &(idx, w) in entries {
            assert!(w.is_finite() && w >= 0.0);
            assert!(rig.spec.joints[idx as usize].weighted);
        }
    }
    assert!(!rig.spec.joints[0].weighted);
    assert!(!rig.spec.joints[1].mirror.is_some());

    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    assert!(base_ev.rig.is_none());
    let fitted = rig.fit(&base_ev.positions).unwrap();
    assert_eq!(fitted.joints.len(), 66);
    let mut max_fit_err = 0.0_f64;
    for (idx, fj) in fitted.joints.iter().enumerate() {
        let j = &rig.spec.joints[idx];
        assert_eq!(j.name, fj.name);
        let err_h = (fj.bind_head - glam::DVec3::from_array(j.reference_fitted_head)).length();
        let err_t = (fj.bind_tail - glam::DVec3::from_array(j.reference_fitted_tail)).length();
        max_fit_err = max_fit_err.max(err_h).max(err_t);
        assert!(
            err_h < 5e-5 && err_t < 5e-5,
            "joint {} fit mismatch head={err_h} tail={err_t}",
            j.name
        );
        assert!(fj.length > 1e-4, "joint {} length {}", j.name, fj.length);
        assert!(fj.bind_world.is_finite() && fj.bind_local.is_finite());
    }
    assert!(max_fit_err < 5e-5, "max fit err {max_fit_err}");

    // Rest pose rig skinning equals canonical morph positions.
    let mut rigged = base.clone();
    rigged.rig = Some(RigState::rest(&rig.spec.rig_id).to_value());
    let rigged_ev = evaluate(&pack, &rigged).unwrap();
    let rig_eval = rigged_ev.rig.as_ref().expect("rig evaluation");
    assert_eq!(rig_eval.joints.len(), 66);
    assert_eq!(rig_eval.sockets.len(), 11);
    assert_eq!(rig_eval.skinned_vertex_count, 19158);
    assert!(!rig_eval.pose_active);
    let mut max_rest_err = 0.0_f32;
    let mut max_norm_diff = 0.0_f32;
    for (a, b) in rigged_ev.positions.iter().zip(base_ev.positions.iter()) {
        max_rest_err = max_rest_err.max((a - b).abs());
    }
    for (a, b) in rigged_ev.normals.iter().zip(base_ev.normals.iter()) {
        max_norm_diff = max_norm_diff.max((a - b).abs());
    }
    assert!(max_rest_err < 1e-4, "rest skin error {max_rest_err}");
    assert!(max_norm_diff < 1e-4, "rest normal error {max_norm_diff}");
    assert_eq!(rigged_ev.bounds, base_ev.bounds);

    // Fitting/rest skinning holds on male and extreme proportions.
    for mutate in [
        (|p: &mut MacroProfile| p.gender = 1.0) as fn(&mut MacroProfile),
        |p: &mut MacroProfile| {
            p.height = 1.0;
            p.weight = 0.0;
            p.muscle = 0.0;
        },
        |p: &mut MacroProfile| {
            p.age = 1.0;
            p.height = 0.0;
            p.weight = 1.0;
            p.muscle = 1.0;
            p.cupsize = 1.0;
        },
    ] {
        let mut shaped = base.clone();
        mutate(&mut shaped.macro_profile);
        let morph_ev = evaluate(&pack, &shaped).unwrap();
        let f = rig.fit(&morph_ev.positions).unwrap();
        assert!(f.joints.iter().all(|j| j.length > 1e-4));
        shaped.rig = Some(RigState::rest(&rig.spec.rig_id).to_value());
        let posed_ev = evaluate(&pack, &shaped).unwrap();
        let mut err = 0.0_f32;
        for (a, b) in posed_ev.positions.iter().zip(morph_ev.positions.iter()) {
            err = err.max((a - b).abs());
        }
        assert!(err < 1e-4, "shaped rest skin error {err}");
        let head_shift = (f.joints[6].bind_head - fitted.joints[6].bind_head).length();
        if shaped.macro_profile.gender > 0.5 || shaped.macro_profile.height < 0.5 {
            assert!(head_shift > 0.01, "fitted head did not track morph");
        }
    }

    // Invalid rig states are rejected.
    let mut bad = base.clone();
    bad.rig = Some(Value::Null);
    assert!(evaluate(&pack, &bad).is_err());
    bad.rig = Some(serde_json::json!({"rig_id": "wrong", "pose": {}}));
    assert!(evaluate(&pack, &bad).is_err());
    bad.rig = Some(
        serde_json::json!({"rig_id": rig.spec.rig_id, "pose": {"nope": {"rotation": [0,0,0,1]}}}),
    );
    assert!(evaluate(&pack, &bad).is_err());
    bad.rig = Some(
        serde_json::json!({"rig_id": rig.spec.rig_id, "pose": {"mixamorig:Head": {"rotation": [0,0,0,2]}}}),
    );
    assert!(evaluate(&pack, &bad).is_err());
    bad.rig = Some(
        serde_json::json!({"rig_id": rig.spec.rig_id, "pose": {"mixamorig:Head": {"rotation": [0,0,0,1], "translation": [0,0.1,0]}}}),
    );
    assert!(evaluate(&pack, &bad).is_err());
}

fn read_index_u16(parsed: &character_studio::glb::ParsedGlb, accessor_idx: usize) -> Vec<u16> {
    let acc = &parsed.json["accessors"][accessor_idx];
    let bv_idx = acc["bufferView"].as_u64().unwrap() as usize;
    let bv = &parsed.json["bufferViews"][bv_idx];
    let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
        + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let count = acc["count"].as_u64().unwrap() as usize;
    let comp = acc["componentType"].as_u64().unwrap();
    let mut out = Vec::with_capacity(count);
    if comp == 5123 {
        for i in 0..count {
            let p = base + i * 2;
            out.push(u16::from_le_bytes(parsed.bin[p..p + 2].try_into().unwrap()));
        }
    } else if comp == 5125 {
        for i in 0..count {
            let p = base + i * 4;
            let v = u32::from_le_bytes(parsed.bin[p..p + 4].try_into().unwrap());
            out.push(v as u16);
        }
    } else {
        panic!("index accessor component {comp}");
    }
    out
}

fn glb_node_matrix(node: &Value) -> glam::DMat4 {
    if let Some(arr) = node["matrix"].as_array() {
        let mut cols = [0.0_f64; 16];
        for (i, v) in arr.iter().enumerate() {
            cols[i] = v.as_f64().unwrap();
        }
        return glam::DMat4::from_cols_array(&cols);
    }
    let t = node["translation"].as_array().unwrap();
    let r = node["rotation"].as_array().unwrap();
    let s = node["scale"].as_array().unwrap();
    let translation = glam::DVec3::new(
        t[0].as_f64().unwrap(),
        t[1].as_f64().unwrap(),
        t[2].as_f64().unwrap(),
    );
    let rotation = glam::DQuat::from_xyzw(
        r[0].as_f64().unwrap(),
        r[1].as_f64().unwrap(),
        r[2].as_f64().unwrap(),
        r[3].as_f64().unwrap(),
    );
    let scale = glam::DVec3::new(
        s[0].as_f64().unwrap(),
        s[1].as_f64().unwrap(),
        s[2].as_f64().unwrap(),
    );
    glam::DMat4::from_scale_rotation_translation(scale, rotation, translation)
}

fn glb_skin_worlds(parsed: &character_studio::glb::ParsedGlb) -> Vec<glam::DMat4> {
    let nodes = parsed.json["nodes"].as_array().unwrap();
    let joint_count = parsed.json["skins"][0]["joints"].as_array().unwrap().len();
    let mut children = vec![Vec::<usize>::new(); nodes.len()];
    let mut parent = vec![None; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        if let Some(kids) = node["children"].as_array() {
            for k in kids {
                let ki = k.as_u64().unwrap() as usize;
                children[i].push(ki);
                parent[ki] = Some(i);
            }
        }
    }
    let mut local = vec![glam::DMat4::IDENTITY; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        if node.get("matrix").is_some() || node.get("rotation").is_some() {
            local[i] = glb_node_matrix(node);
        }
    }
    let mut world = vec![glam::DMat4::IDENTITY; nodes.len()];
    fn compute(
        i: usize,
        parent_world: glam::DMat4,
        parent: &[Option<usize>],
        local: &[glam::DMat4],
        world: &mut [glam::DMat4],
    ) {
        world[i] = if parent[i].is_some() {
            parent_world * local[i]
        } else {
            local[i]
        };
        // handled by caller recursion below
    }
    let _ = compute;
    // Deterministic parent-before-child traversal (nodes are ordered topologically).
    for i in 0..nodes.len() {
        world[i] = if let Some(p) = parent[i] {
            world[p] * local[i]
        } else {
            local[i]
        };
    }
    world.truncate(joint_count);
    world
}

#[test]
fn watch_skin_grip_and_reduced_hierarchy_match_canonical() {
    use character_studio::reduce::{build_topology, export_reduced_glb};
    let Some(pack) = load_pack() else { return };
    let state: CharacterState = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs07/recipes/blackguard.json"
    ))
    .unwrap();
    let ev = evaluate(&pack, &state).unwrap();
    assert_eq!(ev.equipment_reports.len(), 2);
    for r in &ev.equipment_reports {
        assert_eq!(r.manual_joints.len(), 16);
        assert!(r.manual_constraints.is_empty());
    }
    let mut unmasked = state.clone();
    for item in unmasked.parts.values_mut() {
        item["apply_body_mask"] = false.into();
    }
    let clean = evaluate(&pack, &unmasked).unwrap();
    assert_eq!(clean.positions, ev.positions);
    assert!(ev.body_mask.masked_triangle_count > 0 && !clean.body_mask.apply);
    let canon = parse_glb(&export_glb(&pack, &state, &ev).unwrap().bytes).unwrap();
    let topo = build_topology(&pack, &state, 7500).unwrap();
    assert!(topo.total_humanoid_triangles.abs_diff(7500) <= 2);
    let reduced = parse_glb(&export_reduced_glb(&pack, &state, &topo, &[]).unwrap().bytes).unwrap();
    for glb in [&canon, &reduced] {
        assert_eq!(glb.json["images"].as_array().unwrap().len(), 5);
        assert_eq!(glb.json["skins"][0]["joints"].as_array().unwrap().len(), 66);
        assert_eq!(
            glb.json["scenes"][0]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|v| v.as_u64().unwrap() < 66)
                .count(),
            1
        );
        for i in [0, 1] {
            assert!(
                glb.json["materials"][i]["pbrMetallicRoughness"]["baseColorTexture"]["index"]
                    .is_number()
            );
        }
    }
    for (a, b) in glb_skin_worlds(&canon)
        .iter()
        .zip(glb_skin_worlds(&reduced))
    {
        assert!(a.abs_diff_eq(b, 1e-5));
    }
}

#[test]
fn phase_d_skinned_glb_export_roundtrip_neutral_and_test_pose() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();

    let mut pose_state = base.clone();
    let rotation = |axis: [f64; 3], deg: f64| -> [f64; 4] {
        let half = (deg.to_radians()) / 2.0;
        let s = half.sin();
        [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
    };
    pose_state.rig = Some(serde_json::json!({
        "rig_id": rig.spec.rig_id,
        "pose": {
            "mixamorig:LeftArm": {"rotation": rotation([1.0, 0.0, 0.0], 55.0)},
            "mixamorig:LeftForeArm": {"rotation": rotation([1.0, 0.0, 0.0], 65.0)},
            "mixamorig:LeftUpLeg": {"rotation": rotation([1.0, 0.0, 0.0], -35.0)},
            "mixamorig:LeftLeg": {"rotation": rotation([1.0, 0.0, 0.0], 55.0)},
            "mixamorig:Head": {"rotation": rotation([0.0, 1.0, 0.0], 30.0)},
        }
    }));

    for (label, state, expected_ev, expect_pose) in [
        ("neutral", base.clone(), base_ev.clone(), false),
        (
            "test_pose",
            pose_state.clone(),
            evaluate(&pack, &pose_state).unwrap(),
            true,
        ),
    ] {
        let export = export_glb(&pack, &state, &expected_ev).unwrap();
        assert_eq!(export.report.rig_id, rig.spec.rig_id);
        assert_eq!(export.report.pose_active, expect_pose);
        assert_eq!(export.report.render_vertex_count, 15063);
        assert_eq!(export.report.triangle_count, 27596);
        assert_eq!(export.report.skin_joint_count, 66);
        assert_eq!(export.report.material_count, 4);
        assert_eq!(export.report.primitive_count, 4);
        assert_eq!(export.bytes.len(), export.report.file_bytes);
        if expect_pose {
            assert!(
                export.report.four_influence_max_error_m > 1e-6,
                "posed four-influence variant should differ slightly from full 7-influence master"
            );
            assert!(
                export.report.four_influence_max_error_m < 0.005,
                "four-influence error too high: {} m",
                export.report.four_influence_max_error_m
            );
            eprintln!(
                "FOUR_INFLUENCE_ERROR_M {}",
                export.report.four_influence_max_error_m
            );
        } else {
            assert!(
                export.report.four_influence_max_error_m < 1e-5,
                "neutral four-influence error {}",
                export.report.four_influence_max_error_m
            );
        }
        let parsed = parse_glb(&export.bytes).expect("GLB parses");
        let gltf = &parsed.json;
        assert_eq!(gltf["asset"]["version"], "2.0");
        assert_eq!(gltf["asset"]["extras"]["rig_id"], rig.spec.rig_id);
        assert!(
            (gltf["asset"]["extras"]["four_influence_max_error_m"]
                .as_f64()
                .unwrap()
                - export.report.four_influence_max_error_m)
                .abs()
                < 1e-15
        );
        let nodes = gltf["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 67);
        assert_eq!(nodes[0]["name"], "las_motion_root");
        assert_eq!(nodes[66]["name"], "CharacterMesh");
        assert_eq!(nodes[66]["skin"], 0);
        let skin = &gltf["skins"][0];
        let skin_joints = skin["joints"].as_array().unwrap();
        assert_eq!(skin_joints.len(), 66);
        assert_eq!(skin["skeleton"], 0);
        for (i, j) in skin_joints.iter().enumerate() {
            assert_eq!(j.as_u64().unwrap() as usize, i);
            assert_eq!(nodes[i]["name"], rig.spec.joints[i].name);
        }
        let mesh = &gltf["meshes"][0];
        let prims = mesh["primitives"].as_array().unwrap();
        assert_eq!(prims.len(), 4);
        let attrs = &prims[0]["attributes"];
        let a_pos = attrs["POSITION"].as_u64().unwrap() as usize;
        let a_nrm = attrs["NORMAL"].as_u64().unwrap() as usize;
        let a_uv = attrs["TEXCOORD_0"].as_u64().unwrap() as usize;
        let a_j = attrs["JOINTS_0"].as_u64().unwrap() as usize;
        let a_w = attrs["WEIGHTS_0"].as_u64().unwrap() as usize;
        let positions = read_accessor_f32(&parsed, a_pos).unwrap();
        let normals = read_accessor_f32(&parsed, a_nrm).unwrap();
        let uvs = read_accessor_f32(&parsed, a_uv).unwrap();
        assert_eq!(positions.len(), 15063 * 3);
        assert_eq!(normals.len(), 15063 * 3);
        assert_eq!(uvs.len(), 15063 * 2);
        assert!(positions.iter().all(|v| v.is_finite()));
        assert!(normals.iter().all(|v| v.is_finite()));
        let acc_pos = &gltf["accessors"][a_pos];
        let min_expected: Vec<f64> = acc_pos["min"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        for (k, minv) in min_expected.iter().enumerate() {
            let actual = (0..15063)
                .map(|i| positions[i * 3 + k] as f64)
                .fold(f64::INFINITY, f64::min);
            assert!((actual - minv).abs() < 1e-4);
        }
        // Read JOINTS_0 directly as u16.
        let acc_j = &gltf["accessors"][a_j];
        let bv_j = &gltf["bufferViews"][acc_j["bufferView"].as_u64().unwrap() as usize];
        let base_j = bv_j["byteOffset"].as_u64().unwrap() as usize
            + acc_j["byteOffset"].as_u64().unwrap_or(0) as usize;
        let mut joints_u16 = Vec::with_capacity(15063 * 4);
        for i in 0..15063 * 4 {
            let p = base_j + i * 2;
            joints_u16.push(u16::from_le_bytes(parsed.bin[p..p + 2].try_into().unwrap()));
        }
        let weights = read_accessor_f32(&parsed, a_w).unwrap();
        assert_eq!(weights.len(), 15063 * 4);
        let weighted_idx: std::collections::BTreeSet<usize> = rig
            .spec
            .joints
            .iter()
            .filter(|j| j.weighted)
            .map(|j| j.index)
            .collect();
        for r in 0..15063 {
            let sum: f32 = weights[r * 4..r * 4 + 4].iter().sum();
            assert!((sum - 1.0).abs() < 1e-4, "glb vertex {r} weight sum {sum}");
            for slot in 0..4 {
                let w = weights[r * 4 + slot];
                let j = joints_u16[r * 4 + slot] as usize;
                assert!(j < 66);
                assert!(w >= 0.0);
                if w > 0.0 {
                    assert!(
                        weighted_idx.contains(&j),
                        "glb vertex {r} has weight on unweighted joint {j} ({})",
                        rig.spec.joints[j].name
                    );
                }
            }
        }
        // All primitive indices valid and total triangles match.
        let mut total_tris = 0usize;
        for prim in prims {
            let idx_acc = prim["indices"].as_u64().unwrap() as usize;
            let indices = read_index_u16(&parsed, idx_acc);
            assert_eq!(indices.len() % 3, 0);
            assert!(indices.iter().all(|&i| (i as usize) < 15063));
            total_tris += indices.len() / 3;
        }
        assert_eq!(total_tris, 27596);

        // Reconstruct skinned GLB positions from bind POSITION + node transforms
        // + inverse bind matrices and compare with Rust evaluation.
        let ibm_acc = skin["inverseBindMatrices"].as_u64().unwrap() as usize;
        let ibm_raw = read_accessor_f32(&parsed, ibm_acc).unwrap();
        assert_eq!(ibm_raw.len(), 66 * 16);
        let ibms: Vec<glam::DMat4> = (0..66)
            .map(|i| {
                let mut cols = [0.0_f64; 16];
                for k in 0..16 {
                    cols[k] = ibm_raw[i * 16 + k] as f64;
                }
                glam::DMat4::from_cols_array(&cols)
            })
            .collect();
        let worlds = glb_skin_worlds(&parsed);
        let skin_mats: Vec<glam::DMat4> = (0..66).map(|i| worlds[i] * ibms[i]).collect();
        let render_to_canonical = &pack.render.render_to_canonical;
        let mut max_err = 0.0_f64;
        let mut max_bind_vs_eval_neutral = 0.0_f64;
        for r in 0..15063 {
            let c = render_to_canonical[r] as usize;
            let p = glam::DVec3::new(
                positions[r * 3] as f64,
                positions[r * 3 + 1] as f64,
                positions[r * 3 + 2] as f64,
            );
            let mut skinned = glam::DVec3::ZERO;
            for slot in 0..4 {
                let w = weights[r * 4 + slot] as f64;
                let j = joints_u16[r * 4 + slot] as usize;
                skinned += skin_mats[j].transform_point3(p) * w;
            }
            let expected_c = glam::DVec3::new(
                expected_ev.positions[c * 3] as f64,
                expected_ev.positions[c * 3 + 1] as f64,
                expected_ev.positions[c * 3 + 2] as f64,
            );
            let expected_g = character_studio::rig::canonical_to_gltf(expected_c);
            max_err = max_err.max((skinned - expected_g).length());
            if !expect_pose {
                max_bind_vs_eval_neutral = max_bind_vs_eval_neutral.max((p - expected_g).length());
            }
        }
        assert!(
            max_err < 0.005,
            "{label} GLB skin reconstruction error {max_err} m"
        );
        if !expect_pose {
            assert!(max_bind_vs_eval_neutral < 1e-4);
        }
        eprintln!(
            "GLB_ROUNDTRIP {label} max_err={max_err:.9} bytes={}",
            export.bytes.len()
        );
    }
}

fn axis_angle_quat(axis: usize, deg: f64) -> [f64; 4] {
    let half = deg.to_radians() / 2.0;
    let mut q = [0.0, 0.0, 0.0, half.cos()];
    q[axis] = half.sin();
    q
}

type PoseSpec<'a> = (&'a str, usize, f64);

fn pose_state(rig_id: &str, entries: &[PoseSpec<'_>]) -> RigState {
    let mut state = RigState::rest(rig_id);
    for &(name, axis, deg) in entries {
        state.pose.insert(
            name.to_string(),
            RigPoseEntry {
                rotation: axis_angle_quat(axis, deg),
                translation: [0.0; 3],
            },
        );
    }
    state
}

fn rigged_state(base: &CharacterState, pose: RigState) -> CharacterState {
    let mut st = base.clone();
    st.rig = Some(pose.to_value());
    st
}

#[test]
fn phase_d_fk_motion_tests_sockets_weights_and_refit() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    let rid = &rig.spec.rig_id;
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();

    let motions: Vec<(&str, Vec<PoseSpec<'_>>)> = vec![
        ("shoulder_lift_L", vec![("mixamorig:LeftArm", 0, -60.0)]),
        ("shoulder_lift_R", vec![("mixamorig:RightArm", 0, -60.0)]),
        ("elbow_bend_L", vec![("mixamorig:LeftForeArm", 0, -95.0)]),
        ("elbow_bend_R", vec![("mixamorig:RightForeArm", 0, -95.0)]),
        ("wrist_twist_L", vec![("mixamorig:LeftHand", 1, 70.0)]),
        ("hip_flex_L", vec![("mixamorig:LeftUpLeg", 0, 55.0)]),
        ("hip_flex_R", vec![("mixamorig:RightUpLeg", 0, 55.0)]),
        ("knee_bend_L", vec![("mixamorig:LeftLeg", 0, -75.0)]),
        ("knee_bend_R", vec![("mixamorig:RightLeg", 0, -75.0)]),
        ("ankle_bend_L", vec![("mixamorig:LeftFoot", 0, 25.0)]),
        ("ankle_bend_R", vec![("mixamorig:RightFoot", 0, 25.0)]),
        ("toe_roll_L", vec![("mixamorig:LeftToeBase", 0, -35.0)]),
        ("toe_roll_R", vec![("mixamorig:RightToeBase", 0, -35.0)]),
        ("head_turn", vec![("mixamorig:Head", 1, 55.0)]),
    ];
    let mut metrics_rows = Vec::new();
    for (name, entries) in &motions {
        let ps = pose_state(rid, entries);
        let st = rigged_state(&base, ps.clone());
        let ev = evaluate(&pack, &st).unwrap();
        assert!(ev.positions.iter().all(|v| v.is_finite()), "{name}");
        let diff = ev
            .positions
            .iter()
            .zip(base_ev.positions.iter())
            .map(|(a, b)| (*a - *b).abs())
            .fold(0.0_f32, f32::max);
        assert!(diff > 0.005, "{name} deformation too small: {diff}");
        let rig_eval = ev.rig.as_ref().unwrap();
        assert!(rig_eval.pose_active, "{name}");
        assert_eq!(rig_eval.joints.len(), 66);
        assert!(rig_eval.joints.iter().all(|j| {
            j.posed_head.iter().all(|v| v.is_finite())
                && j.posed_tail.iter().all(|v| v.is_finite())
                && j.axes.iter().flatten().all(|v| v.is_finite())
        }));
        let fitted = rig.fit(&base_ev.positions).unwrap();
        let solve = rig.solve_pose(&fitted, &ps).unwrap();
        let diag =
            analyze_deformation(&pack, &fitted, &solve, &base_ev.positions, &ev.positions).unwrap();
        assert_eq!(diag.degenerate_triangles, 0, "{name}");
        metrics_rows.push((name.to_string(), diag));
    }
    // Deep crouch includes a local pelvis translation; evaluate it separately
    // because pose_state used zero translation above.
    let mut crouch = pose_state(
        rid,
        &[
            ("mixamorig:LeftUpLeg", 0, 72.0),
            ("mixamorig:RightUpLeg", 0, 72.0),
            ("mixamorig:LeftLeg", 0, -105.0),
            ("mixamorig:RightLeg", 0, -105.0),
            ("mixamorig:LeftFoot", 0, 33.0),
            ("mixamorig:RightFoot", 0, 33.0),
        ],
    );
    crouch.pose.insert(
        "mixamorig:Hips".to_string(),
        RigPoseEntry {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, -0.30, 0.0],
        },
    );
    let crouch_state = rigged_state(&base, crouch.clone());
    let crouch_ev = evaluate(&pack, &crouch_state).unwrap();
    assert!(crouch_ev.positions.iter().all(|v| v.is_finite()));
    assert!(crouch_ev.bounds.max[2] < base_ev.bounds.max[2] - 0.20);
    let crouch_fitted = rig.fit(&base_ev.positions).unwrap();
    let crouch_solve = rig.solve_pose(&crouch_fitted, &crouch).unwrap();
    let crouch_diag = analyze_deformation(
        &pack,
        &crouch_fitted,
        &crouch_solve,
        &base_ev.positions,
        &crouch_ev.positions,
    )
    .unwrap();
    assert_eq!(crouch_diag.degenerate_triangles, 0);
    metrics_rows.push(("deep_crouch".to_string(), crouch_diag));

    // Each finger curl individually (all 5 digits, both sides), plus thumb opposition.
    for side in ["Left", "Right"] {
        for digit in ["Thumb", "Index", "Middle", "Ring", "Pinky"] {
            let prefix = format!("mixamorig:{side}Hand{digit}");
            let mut entries = Vec::new();
            for seg in ["1", "2", "3"] {
                let name = format!("{prefix}{seg}");
                entries.push((name, 0usize, -45.0));
            }
            let borrowed: Vec<PoseSpec<'_>> = entries
                .iter()
                .map(|(n, a, d)| (n.as_str(), *a, *d))
                .collect();
            let ps = pose_state(rid, &borrowed);
            let ev = evaluate(&pack, &rigged_state(&base, ps)).unwrap();
            // Hand vertices around this side should move measurably.
            let hand_landmark = rig
                .joint_by_name
                .get(&format!("mixamorig:{side}Hand"))
                .copied()
                .unwrap();
            let _ = hand_landmark;
            let mut moved = 0usize;
            let mut max_move = 0.0_f32;
            for i in 0..pack.base_positions.len() {
                let d = ((ev.positions[i * 3] - base_ev.positions[i * 3]).powi(2)
                    + (ev.positions[i * 3 + 1] - base_ev.positions[i * 3 + 1]).powi(2)
                    + (ev.positions[i * 3 + 2] - base_ev.positions[i * 3 + 2]).powi(2))
                .sqrt();
                if d > 1e-4 {
                    moved += 1;
                    max_move = max_move.max(d);
                }
            }
            assert!(
                moved > 20 && max_move > 0.01,
                "{side} {digit} curl moved {moved} verts max {max_move}"
            );
            assert!(ev.positions.iter().all(|v| v.is_finite()));
        }
    }
    let thumb_pose = pose_state(
        rid,
        &[
            ("mixamorig:LeftHandThumb1", 2, -45.0),
            ("mixamorig:LeftHandThumb2", 2, -45.0),
            ("mixamorig:LeftHandThumb3", 2, -35.0),
        ],
    );
    let thumb_ev = evaluate(&pack, &rigged_state(&base, thumb_pose)).unwrap();
    assert!(thumb_ev.positions.iter().all(|v| v.is_finite()));
    let thumb_diff = thumb_ev
        .positions
        .iter()
        .zip(base_ev.positions.iter())
        .map(|(a, b)| (*a - *b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        thumb_diff > 0.005,
        "thumb opposition displacement {thumb_diff}"
    );

    // Equipment sockets: attached proxy verification under pose (stations stay
    // fixed in parent-local coordinates and move with the parent joint).
    let rest_state = rigged_state(&base, RigState::rest(rid));
    let rest_eval = evaluate(&pack, &rest_state).unwrap();
    let rest_sockets = rest_eval.rig.as_ref().unwrap().sockets.clone();
    let probe_pose = pose_state(
        rid,
        &[
            ("mixamorig:LeftArm", 0, -45.0),
            ("mixamorig:LeftForeArm", 0, -70.0),
            ("mixamorig:RightArm", 0, -45.0),
            ("mixamorig:RightForeArm", 0, -50.0),
            ("mixamorig:Head", 1, 40.0),
            ("mixamorig:RightUpLeg", 0, 35.0),
        ],
    );
    let probe_ev = evaluate(&pack, &rigged_state(&base, probe_pose)).unwrap();
    let probe_rig = probe_ev.rig.as_ref().unwrap();
    assert_eq!(rest_sockets.len(), 11);
    assert_eq!(probe_rig.sockets.len(), 11);
    for s in &probe_rig.sockets {
        assert!(
            s.position.iter().all(|v| v.is_finite()),
            "socket {}",
            s.name
        );
        assert!(s.axes.iter().flatten().all(|v| v.is_finite()));
        // axes must be orthonormal
        let axes = s.axes;
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        assert!((dot(axes[0], axes[1])).abs() < 1e-5);
        assert!((dot(axes[0], axes[2])).abs() < 1e-5);
        assert!((dot(axes[1], axes[2])).abs() < 1e-5);
        assert!((dot(axes[0], axes[0]) - 1.0).abs() < 1e-5);
    }
    // Socket local offset relative to its parent joint must stay constant.
    for (name, joint_name) in [
        ("socket_grip.L", "mixamorig:LeftHand"),
        ("socket_shield.L", "mixamorig:LeftForeArm"),
        ("socket_grip.R", "mixamorig:RightHand"),
        ("socket_headgear", "mixamorig:Head"),
        ("socket_eye", "mixamorig:Head"),
        ("socket_hip.L", "mixamorig:Hips"),
    ] {
        let socket_rest = rig.spec.sockets.iter().find(|s| s.name == name).unwrap();
        assert_eq!(socket_rest.parent, joint_name);
        let rest_j = rest_eval
            .rig
            .as_ref()
            .unwrap()
            .joints
            .iter()
            .find(|j| j.name == joint_name)
            .unwrap();
        let probe_j = probe_rig
            .joints
            .iter()
            .find(|j| j.name == joint_name)
            .unwrap();
        let s_rest = rest_sockets.iter().find(|s| s.name == name).unwrap();
        let s_probe = probe_rig.sockets.iter().find(|s| s.name == name).unwrap();
        let dist = |a: [f64; 3], b: [f64; 3]| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        let d_rest = dist(s_rest.position, rest_j.posed_head);
        let d_probe = dist(s_probe.position, probe_j.posed_head);
        assert!(
            (d_rest - d_probe).abs() < 1e-4,
            "{name} parent-distance drift"
        );
        if joint_name != "mixamorig:Hips" {
            assert!(
                dist(s_rest.position, s_probe.position) > 0.01,
                "{name} did not follow pose"
            );
        }
    }
    // Socket grip moves with the hand when the arm poses.
    let grip_rest = rest_sockets
        .iter()
        .find(|s| s.name == "socket_grip.L")
        .unwrap();
    let grip_probe = probe_rig
        .sockets
        .iter()
        .find(|s| s.name == "socket_grip.L")
        .unwrap();
    assert!((grip_rest.position[2] - grip_probe.position[2]).abs() > 0.05);

    // Weight heatmap query: weighted bones have weights, root/leaf markers do not.
    let head_map = rig.bone_weights("head").unwrap();
    assert!(head_map.nonzero_vertex_count > 2000);
    assert!(head_map.max_weight > 0.5);
    let root_map = rig.bone_weights("las_motion_root").unwrap();
    assert_eq!(root_map.nonzero_vertex_count, 0);
    let leaf_map = rig.bone_weights("mixamorig:LeftHandIndex4").unwrap();
    assert_eq!(leaf_map.nonzero_vertex_count, 0);
    let hand_map = rig.bone_weights("hand.L").unwrap();
    assert_eq!(hand_map.bone, "mixamorig:LeftHand");
    assert!(hand_map.nonzero_vertex_count > 500);
    assert!(rig.bone_weights("does_not_exist").is_err());

    // Skeleton refits under changed proportions while preserving the same pose
    // and renders finite skinned geometry; sockets follow their parent joints.
    let mut posed_tall = rigged_state(
        &base,
        pose_state(
            rid,
            &[("mixamorig:LeftArm", 0, 45.0), ("mixamorig:Head", 1, 30.0)],
        ),
    );
    posed_tall.macro_profile.height = 1.0;
    posed_tall.macro_profile.weight = 0.0;
    posed_tall.macro_profile.muscle = 0.0;
    let tall_ev = evaluate(&pack, &posed_tall).unwrap();
    let tall_rig = tall_ev.rig.as_ref().unwrap();
    let base_rig_rest = evaluate(&pack, &base).unwrap();
    let head_idx = rig.joint_by_name["mixamorig:Head"];
    let rest_fit = rig.fit(&base_rig_rest.positions).unwrap();
    let tall_fit = rig
        .fit(
            &evaluate(&pack, &{
                let mut st = posed_tall.clone();
                st.rig = None;
                st
            })
            .unwrap()
            .positions,
        )
        .unwrap();
    assert!(
        (tall_fit.joints[head_idx].bind_head.z - rest_fit.joints[head_idx].bind_head.z).abs()
            > 0.05,
        "fitted head should move with tall proportions"
    );
    assert!(tall_rig.joints[head_idx].posed_head[2] > 1.3);
    assert!(tall_ev.positions.iter().all(|v| v.is_finite()));
    // Dark elf male with ear morph + skin tint keeps rig binding.
    let mut elf_male = CharacterState::dark_elf_male(&pack.asset_pack, &pack.topology_sha256);
    elf_male.rig = Some(pose_state(rid, &[("mixamorig:LeftForeArm", 0, 60.0)]).to_value());
    let elf_ev = evaluate(&pack, &elf_male).unwrap();
    assert!(elf_ev.positions.iter().all(|v| v.is_finite()));
    assert_eq!(elf_ev.rig.as_ref().unwrap().joints.len(), 66);

    // Rotation-aware diagnostic baseline on the unchanged rest mesh.
    let rest_fitted = rig.fit(&base_ev.positions).unwrap();
    let rest_solve = rig.solve_pose(&rest_fitted, &RigState::rest(rid)).unwrap();
    let rest_diag = analyze_deformation(
        &pack,
        &rest_fitted,
        &rest_solve,
        &base_ev.positions,
        &base_ev.positions,
    )
    .unwrap();
    eprintln!(
        "PHASE_D_DEFORMATION_DIAGNOSTICS rest_baseline raw_gt90={} local_flip={} self_int={} deg={}",
        rest_diag.rest_frame_normal_gt90_triangles,
        rest_diag.local_rotation_flipped_triangles,
        rest_diag.body_self_intersection_pairs,
        rest_diag.degenerate_triangles
    );
    for (name, d) in &metrics_rows {
        eprintln!(
            "  {name:18} edge={:.3}/{:.3} area={:.3}/{:.3} comp={} stretch={} deg={} raw_gt90={} local_flip={} self_int={}",
            d.max_edge_stretch_ratio,
            d.min_edge_stretch_ratio,
            d.max_triangle_area_ratio,
            d.min_triangle_area_ratio,
            d.severe_compression_triangles,
            d.severe_stretch_triangles,
            d.degenerate_triangles,
            d.rest_frame_normal_gt90_triangles,
            d.local_rotation_flipped_triangles,
            d.body_self_intersection_pairs
        );
        if name == "elbow_bend_L" {
            assert!(d.rest_frame_normal_gt90_triangles > 500);
            assert_eq!(d.local_rotation_flipped_triangles, 0);
        }
    }
    eprintln!("  thumb_opposition max_disp={thumb_diff:.5}");
}

#[test]
fn phase_d_http_rig_endpoints_and_glb_export() {
    if !mpfb_available() {
        eprintln!("MPFB 2.0.18 data unavailable; skipping Phase D HTTP test");
        return;
    }
    let (app, _anim_dir) = isolated_app("phase-d-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });

    let (h, b) = http_request(addr, "GET /api/rig HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let rig_json: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(rig_json["rig_id"], "las_mixamo_female_v1");
    assert_eq!(rig_json["joint_count"], 66);
    assert_eq!(rig_json["weighted_joint_count"], 52);
    assert_eq!(rig_json["leaf_marker_joint_count"], 13);
    assert_eq!(rig_json["joints"].as_array().unwrap().len(), 66);
    assert_eq!(rig_json["sockets"].as_array().unwrap().len(), 11);
    assert_eq!(rig_json["semantic_aliases"].as_object().unwrap().len(), 66);
    assert_eq!(rig_json["mirror_map"].as_object().unwrap().len(), 58);
    assert_eq!(rig_json["weights_diagnostics"]["unweighted_vertices"], 0);
    assert_eq!(
        rig_json["source_fbx_sha256"],
        "db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607"
    );
    let (h, _) = http_request(
        addr,
        "POST /api/rig HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");

    let (h, b) = http_request(
        addr,
        "GET /api/rig/weights?bone=hand.L HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let hand_weights: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(hand_weights["bone"], "mixamorig:LeftHand");
    assert_eq!(hand_weights["weights"].as_array().unwrap().len(), 19158);
    assert!(hand_weights["nonzero_vertex_count"].as_u64().unwrap() > 500);
    let (h, b) = http_request(
        addr,
        "GET /api/rig/weights?bone=mixamorig%3AHead HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let head_weights: Value = serde_json::from_str(&b).unwrap();
    assert!(head_weights["nonzero_vertex_count"].as_u64().unwrap() > 2000);
    let (h, _) = http_request(addr, "GET /api/rig/weights HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 400"), "{h}");
    let (h, _) = http_request(
        addr,
        "GET /api/rig/weights?bone=nope HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 404"), "{h}");

    let state = CharacterState::human_female(
        "hm08-mpfb2.0.18-8e761e6624b8",
        "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087",
    );
    // Local-playback support endpoints: static skin weights + per-appearance
    // fitted bind skeleton/base positions for browser display-rate LBS.
    let (h, weights_raw) = http_request_bytes(
        addr,
        "GET /api/rig/skin-weights HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(h.contains("Content-Type: application/octet-stream"), "{h}");
    assert!(
        h.contains("X-Character-Studio-SkinWeights: skin-weights-v1"),
        "{h}"
    );
    let sw_meta_len = u32::from_le_bytes(weights_raw[0..4].try_into().unwrap()) as usize;
    let sw_meta: Value = serde_json::from_slice(&weights_raw[4..4 + sw_meta_len]).unwrap();
    assert_eq!(sw_meta["format"], "skin-weights-v1");
    assert_eq!(sw_meta["vertex_count"], 19158);
    assert_eq!(sw_meta["joint_count"], 66);
    assert_eq!(sw_meta["max_influences"], 7);
    let total_influences = sw_meta["total_influences"].as_u64().unwrap() as usize;
    assert_eq!(total_influences, 43723);
    assert_eq!(sw_meta["weights_float_count"], total_influences);
    let sw_base = 4 + ((sw_meta_len + 3) & !3);
    let sw_joint_offset = sw_base + total_influences * 4;
    let sw_counts_offset = sw_joint_offset + total_influences;
    assert_eq!(weights_raw.len(), sw_counts_offset + 19158);
    let joint_indices = &weights_raw[sw_joint_offset..sw_joint_offset + total_influences];
    let counts = &weights_raw[sw_counts_offset..sw_counts_offset + 19158];
    assert!(joint_indices.iter().all(|&j| (j as usize) < 66));
    assert!(counts.iter().all(|&c| (1..=7).contains(&c)));
    assert_eq!(
        counts.iter().map(|&c| c as usize).sum::<usize>(),
        total_influences
    );
    let mut off = 0usize;
    for (vi, &count) in counts.iter().enumerate() {
        let cnt = count as usize;
        let mut sum = 0.0_f64;
        for k in 0..cnt {
            let pos = sw_base + (off + k) * 4;
            sum += f32::from_le_bytes(weights_raw[pos..pos + 4].try_into().unwrap()) as f64;
        }
        assert!((sum - 1.0).abs() < 1e-4, "vertex {vi} weight sum {sum}");
        off += cnt;
    }
    let (h, _) = http_request(
        addr,
        "POST /api/rig/skin-weights HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");

    let bind_body = serde_json::json!({"revision": 17, "state": state}).to_string();
    let (h, bind_raw) = http_request_bytes(
        addr,
        format!(
            "POST /api/rig/playback-bind HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bind_body.len(),
            bind_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(h.contains("Content-Type: application/octet-stream"), "{h}");
    assert!(
        h.contains("X-Character-Studio-Bind: playback-bind-v1"),
        "{h}"
    );
    let bind_meta_len = u32::from_le_bytes(bind_raw[0..4].try_into().unwrap()) as usize;
    let bind_meta: Value = serde_json::from_slice(&bind_raw[4..4 + bind_meta_len]).unwrap();
    assert_eq!(bind_meta["format"], "playback-bind-v1");
    assert_eq!(bind_meta["revision"], 17);
    assert_eq!(bind_meta["rig_id"], "las_mixamo_female_v1");
    assert_eq!(bind_meta["skinned_vertex_count"], 19158);
    assert_eq!(bind_meta["base_positions_float_count"], 19158 * 3);
    assert_eq!(bind_meta["joints"].as_array().unwrap().len(), 66);
    assert_eq!(bind_meta["sockets"].as_array().unwrap().len(), 11);
    for joint in bind_meta["joints"].as_array().unwrap() {
        let local = joint["bind_local_cols"].as_array().unwrap();
        let world_inv = joint["bind_world_inv_cols"].as_array().unwrap();
        assert_eq!(local.len(), 16);
        assert_eq!(world_inv.len(), 16);
        assert!(local.iter().all(|v| v.as_f64().unwrap().is_finite()));
        assert!(world_inv.iter().all(|v| v.as_f64().unwrap().is_finite()));
        // Pure rigid bind transforms: bottom row of column-major matrices is 0,0,0,1.
        for m in [local, world_inv] {
            assert!((m[3].as_f64().unwrap()).abs() < 1e-9);
            assert!((m[7].as_f64().unwrap()).abs() < 1e-9);
            assert!((m[11].as_f64().unwrap()).abs() < 1e-9);
            assert!((m[15].as_f64().unwrap() - 1.0).abs() < 1e-9);
        }
    }
    let bind_base = 4 + ((bind_meta_len + 3) & !3);
    let part_metas = bind_meta["parts"].as_array().unwrap();
    assert_eq!(part_metas.len(), 3);
    let find_part_meta = |id: &str| part_metas.iter().find(|m| m["part_id"] == id).unwrap();
    let blouse_meta = find_part_meta("cc0_elegant_blouse");
    let gemini_meta = find_part_meta("harvested_gemini_bob");
    let hair_meta = find_part_meta("harvested_platinum_bob");
    let part_floats = blouse_meta["base_positions_float_count"].as_u64().unwrap() as usize;
    let gemini_floats = gemini_meta["base_positions_float_count"].as_u64().unwrap() as usize;
    let hair_floats = hair_meta["base_positions_float_count"].as_u64().unwrap() as usize;
    let body_bytes = 19158 * 3 * 4;
    let part_offset = blouse_meta["data_byte_offset"].as_u64().unwrap() as usize;
    let gemini_offset = gemini_meta["data_byte_offset"].as_u64().unwrap() as usize;
    let hair_offset = hair_meta["data_byte_offset"].as_u64().unwrap() as usize;
    assert_eq!(part_offset, body_bytes);
    assert_eq!(part_floats, 1810 * 3);
    assert_eq!(gemini_offset, body_bytes + part_floats * 4);
    assert_eq!(gemini_floats, 5046 * 3);
    assert_eq!(hair_offset, gemini_offset + gemini_floats * 4);
    assert_eq!(hair_floats, 11007 * 3);
    assert_eq!(
        bind_raw.len(),
        bind_base + body_bytes + (part_floats + gemini_floats + hair_floats) * 4
    );
    let direct_base_pack = pack_for_http();
    let base_eval = evaluate(&direct_base_pack, &state).unwrap();
    for i in [0usize, 1, 19157, 30000, 57473] {
        let pos = bind_base + i * 4;
        let v = f32::from_le_bytes(bind_raw[pos..pos + 4].try_into().unwrap());
        assert_eq!(v.to_bits(), base_eval.positions[i].to_bits());
    }
    let (h, _) = http_request(
        addr,
        "GET /api/rig/playback-bind HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/rig/playback-bind HTTP/1.1\r\nHost: x\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bind_body.len(),
            bind_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");

    let rest_body = serde_json::to_string(&state).unwrap();
    let mut posed = state.clone();
    posed.rig = Some(serde_json::json!({
        "rig_id": "las_mixamo_female_v1",
        "pose": {
            "mixamorig:LeftArm": {"rotation": [0.0, 0.0, 0.0, 1.0], "translation": [0.0, 0.0, 0.0]},
            "mixamorig:LeftForeArm": {"rotation": [-0.6763, 0.0, 0.0, 0.7366]},
            "mixamorig:Head": {"rotation": [0.0, 0.4617, 0.0, 0.8870]}
        }
    }));
    let posed_body = serde_json::to_string(&posed).unwrap();
    let eval_body = serde_json::json!({"revision": 11, "state": posed}).to_string();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            eval_body.len(),
            eval_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let ev: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(ev["rig"]["rig_id"], "las_mixamo_female_v1");
    assert_eq!(ev["rig"]["joints"].as_array().unwrap().len(), 66);
    assert_eq!(ev["rig"]["sockets"].as_array().unwrap().len(), 11);
    assert_eq!(ev["rig"]["pose_active"], true);
    assert_eq!(ev["rig"]["pose_rotation_count"], 2); // identity LeftArm entry normalized out
    assert!(ev["rig"]["skin_ms"].as_f64().unwrap() >= 0.0);

    let mut bad_rig = state.clone();
    bad_rig.rig = Some(serde_json::json!({
        "rig_id": "las_mixamo_female_v1",
        "pose": {"mixamorig:NoSuchBone": {"rotation": [0,0,0,1]}}
    }));
    let bad_rig_body = serde_json::json!({"revision": 12, "state": bad_rig}).to_string();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bad_rig_body.len(),
            bad_rig_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}\n{b}");
    assert!(b.contains("unknown joint"));

    // Export skinned GLB neutral and posed; check binary/headers/semantics.
    let (h, _b) = http_request(
        addr,
        &format!(
            "POST /api/export?format=glb HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            posed_body.len(),
            posed_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.to_ascii_lowercase()
            .contains("content-type: model/gltf-binary"),
        "{h}"
    );
    assert!(
        h.contains("attachment; filename=\"human_female.glb\""),
        "{h}"
    );
    assert!(
        h.contains("X-Character-Studio-Four-Influence-Max-Error-M"),
        "{h}"
    );
    // Raw HTTP parser here decodes body as UTF-8 lossy String; GLB is binary.
    // Verify the export via direct Rust function and HTTP path for neutral
    // (text-safe header checks), and check direct GlbExport semantics.
    let base_ev = evaluate(&pack_for_http(), &state).unwrap();
    let export = export_glb(&pack_for_http(), &state, &base_ev).unwrap();
    let glb_bytes = export.bytes;
    assert_eq!(&glb_bytes[..4], b"glTF");
    let parsed = parse_glb(&glb_bytes).unwrap();
    assert_eq!(
        parsed.json["skins"][0]["joints"].as_array().unwrap().len(),
        66
    );
    assert_eq!(
        parsed.json["asset"]["extras"]["rig_id"],
        "las_mixamo_female_v1"
    );

    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/export?format=glb HTTP/1.1\r\nHost: x\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            rest_body.len(),
            rest_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");

    // Phase E animation library endpoints.
    let (h, b) = http_request(addr, "GET /api/animations HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let anim_list: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(anim_list["animations"].as_array().unwrap().len(), 1);
    let listed = &anim_list["animations"][0];
    assert_eq!(listed["animation_id"], "mixamo_walking");
    assert_eq!(listed["frame_count"], 30);
    assert_eq!(listed["fps"].as_f64().unwrap(), 30.0);
    assert_eq!(listed["variants"].as_array().unwrap().len(), 2);
    assert_eq!(
        listed["rest_space_mapping"]["mode"],
        "local_pose_delta_relative_to_source_rest"
    );
    let (h, b) = http_request(
        addr,
        "GET /api/animations/mixamo_walking HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let clip_json: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(clip_json["frames"].as_array().unwrap().len(), 30);
    assert_eq!(
        clip_json["frames"][0]["pose"].as_object().unwrap().len(),
        52
    );
    assert!(clip_json["frames"][0]["root_translation"].is_array());
    let (h, _) = http_request(
        addr,
        "GET /api/animations/no_such_clip HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 404"), "{h}");
    let (h, _) = http_request(
        addr,
        "POST /api/animations HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");

    // Phase E smooth playback endpoint: Rust samples clip directly and returns
    // metadata JSON + Float32 positions/normals in one binary response.
    let playback_body = serde_json::json!({
        "revision": 91,
        "state": state,
        "animation_id": "mixamo_walking",
        "variant": "in_place",
        "time": 0.25,
    })
    .to_string();
    let (h, raw) = http_request_bytes(
        addr,
        format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            playback_body.len(),
            playback_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(h.contains("Content-Type: application/octet-stream"), "{h}");
    assert!(
        h.contains("X-Character-Studio-Playback: binary-float32-v1"),
        "{h}"
    );
    assert!(raw.len() > 4);
    let meta_len = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let meta: Value = serde_json::from_slice(&raw[4..4 + meta_len]).unwrap();
    assert_eq!(meta["api_version"], 1);
    assert_eq!(meta["revision"], 91);
    assert_eq!(meta["binary_format"], "playback-float32-v1");
    assert_eq!(meta["playback_animation_id"], "mixamo_walking");
    assert_eq!(meta["playback_variant"], "in_place");
    assert!((meta["playback_time_s"].as_f64().unwrap() - 0.25).abs() < 1e-12);
    assert_eq!(meta["rig"]["joints"].as_array().unwrap().len(), 66);
    assert_eq!(
        meta["active_target_count"],
        meta["active_targets"].as_array().unwrap().len()
    );
    let vertex_count = meta["canonical_vertex_count"].as_u64().unwrap() as usize;
    let pos_floats = meta["positions_float_count"].as_u64().unwrap() as usize;
    let nrm_floats = meta["normals_float_count"].as_u64().unwrap() as usize;
    assert_eq!(vertex_count, 19158);
    assert_eq!(pos_floats, vertex_count * 3);
    assert_eq!(nrm_floats, vertex_count * 3);
    let pos_offset = 4 + ((meta_len + 3) & !3);
    let nrm_offset = pos_offset + pos_floats * 4;
    assert_eq!(raw.len(), nrm_offset + nrm_floats * 4);
    // Binary payload matches direct Rust evaluation at the sampled clip time.
    let direct_pack = pack_for_http();
    let direct_clip = direct_pack.animations.get("mixamo_walking").unwrap();
    let direct_rig = direct_clip.sample_pose("in_place", 0.25).unwrap();
    let mut direct_state = state.clone();
    direct_state.rig = Some(direct_rig.to_value());
    let direct_ev = evaluate(&direct_pack, &direct_state).unwrap();
    for i in [0usize, 1, 17, vertex_count - 1] {
        for c in 0..3 {
            let idx = (i * 3 + c) * 4;
            let v = f32::from_le_bytes(
                raw[pos_offset + idx..pos_offset + idx + 4]
                    .try_into()
                    .unwrap(),
            );
            assert_eq!(v.to_bits(), direct_ev.positions[i * 3 + c].to_bits());
            let n = f32::from_le_bytes(
                raw[nrm_offset + idx..nrm_offset + idx + 4]
                    .try_into()
                    .unwrap(),
            );
            assert_eq!(n.to_bits(), direct_ev.normals[i * 3 + c].to_bits());
        }
    }
    // root-motion playback endpoint returns same pose at origin difference only via root.
    let rm_body = serde_json::json!({
        "revision": 92,
        "state": state,
        "animation_id": "mixamo_walking",
        "variant": "root_motion",
        "time": 0.9666666666666667,
    })
    .to_string();
    let (h, raw_rm) = http_request_bytes(
        addr,
        format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            rm_body.len(),
            rm_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let rm_meta_len = u32::from_le_bytes(raw_rm[0..4].try_into().unwrap()) as usize;
    let rm_meta: Value = serde_json::from_slice(&raw_rm[4..4 + rm_meta_len]).unwrap();
    assert_eq!(rm_meta["playback_variant"], "root_motion");
    let root_joint = rm_meta["rig"]["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["name"] == "las_motion_root")
        .unwrap();
    let root_head = root_joint["posed_head"].as_array().unwrap();
    assert!(root_head[1].as_f64().unwrap() > 1.4, "{root_head:?}");
    // Validation/security errors.
    let bad_variant = serde_json::json!({
        "revision": 93,
        "state": state,
        "animation_id": "mixamo_walking",
        "variant": "no_such_variant",
        "time": 0.1,
    })
    .to_string();
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bad_variant.len(),
            bad_variant
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}");
    let unknown_clip = serde_json::json!({
        "revision": 94,
        "state": state,
        "animation_id": "no_such_clip",
        "variant": "in_place",
        "time": 0.1,
    })
    .to_string();
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            unknown_clip.len(),
            unknown_clip
        ),
    );
    assert!(h.starts_with("HTTP/1.1 404"), "{h}");
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            playback_body.len(),
            playback_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");
    let (h, _) = http_request(
        addr,
        "GET /api/playback/evaluate HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");
}

fn pack_for_http() -> AssetPack {
    AssetPack::load(&mpfb_data(), Some(&custom_targets_dir())).unwrap()
}

#[test]
fn phase_e_walking_animation_mapping_loop_and_body_preview() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    let lib = &pack.animations;
    assert_eq!(lib.clips.len(), 1);
    let clip = lib.get("mixamo_walking").expect("walking clip");
    assert_eq!(clip.rig_id, rig.spec.rig_id);
    assert_eq!(clip.frames.len(), 30);
    assert_eq!(clip.source["fps"], 30);
    assert_eq!(clip.source["frame_start"], 1);
    assert_eq!(clip.source["frame_end"], 30);
    assert_eq!(clip.source["action_name"], "Armature|mixamo.com|Layer0");
    assert_eq!(
        clip.source["fbx_sha256"],
        "db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607"
    );
    assert!((clip.duration_s() - 29.0 / 30.0).abs() < 1e-8);
    assert_eq!(clip.frames[0].pose.len(), 52);
    assert!(clip.variants.iter().any(|v| v.id == "root_motion"));
    assert!(clip.variants.iter().any(|v| v.id == "in_place"));
    let stride = clip.metrics["root_stride_horizontal_m"].as_f64().unwrap();
    let speed = clip.metrics["root_average_speed_m_s"].as_f64().unwrap();
    let bob = clip.metrics["in_place_vertical_bob_amplitude_m"]
        .as_f64()
        .unwrap();
    assert!((stride - 1.46370554).abs() < 1e-6, "stride {stride}");
    assert!((speed - 1.51417814).abs() < 1e-6, "speed {speed}");
    assert!((bob - 0.04720641).abs() < 1e-6, "bob {bob}");
    assert!(
        clip.source["reconstruction_against_source_hips_max_position_error_m"]
            .as_f64()
            .unwrap()
            < 1e-4
    );
    assert!(
        clip.source["loop_body_pose_max_quaternion_component_diff"]
            .as_f64()
            .unwrap()
            < 2e-4
    );
    assert_eq!(
        clip.rest_space_mapping["mode"],
        "local_pose_delta_relative_to_source_rest"
    );
    assert_eq!(clip.rest_space_mapping["rotation_order"], "xyzw");
    assert_eq!(clip.rest_space_mapping["units"], "metres");

    // Exact frame sampling matches stored frame data.
    let sample0 = clip.sample_pose("in_place", 0.0).unwrap();
    assert_eq!(sample0.pose.len(), 52);
    for (name, stored) in &clip.frames[0].pose {
        let sampled = sample0.pose.get(name).expect(name);
        for k in 0..4 {
            assert!((sampled.rotation[k] - stored.rotation[k]).abs() < 1e-7);
        }
        let st = stored.translation.unwrap_or([0.0; 3]);
        for k in 0..3 {
            assert!((sampled.translation[k] - st[k]).abs() < 1e-9);
        }
    }
    let mid = clip.sample_pose("in_place", 0.5).unwrap();
    assert_eq!(mid.pose.len(), 52);
    for e in mid.pose.values() {
        let n: f64 = e.rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!((n - 1.0).abs() < 1e-6);
    }
    assert!(clip.sample_pose("bogus", 0.0).is_err());

    // Root-motion vs in-place decomposition: identical body pose, root translation only.
    let rm_start = clip.sample_pose("root_motion", 0.0).unwrap();
    let rm_end = clip.sample_pose("root_motion", clip.duration_s()).unwrap();
    let ip_start = clip.sample_pose("in_place", 0.0).unwrap();
    let ip_end = clip.sample_pose("in_place", clip.duration_s()).unwrap();
    assert!(!ip_start.pose.contains_key("las_motion_root"));
    assert!(!ip_end.pose.contains_key("las_motion_root"));
    assert!(rm_start.pose.contains_key("las_motion_root"));
    assert!(rm_end.pose.contains_key("las_motion_root"));
    for name in ip_start.pose.keys() {
        let a = rm_start.pose.get(name).unwrap();
        let b = ip_start.pose.get(name).unwrap();
        for k in 0..4 {
            assert!((a.rotation[k] - b.rotation[k]).abs() < 1e-9);
        }
        for k in 0..3 {
            assert!((a.translation[k] - b.translation[k]).abs() < 1e-9);
        }
    }
    let root_rest_rows = &rig.spec.joints[0].rest_world;
    let root_rot = glam::DMat3::from_cols(
        glam::DVec3::new(
            root_rest_rows[0][0],
            root_rest_rows[1][0],
            root_rest_rows[2][0],
        ),
        glam::DVec3::new(
            root_rest_rows[0][1],
            root_rest_rows[1][1],
            root_rest_rows[2][1],
        ),
        glam::DVec3::new(
            root_rest_rows[0][2],
            root_rest_rows[1][2],
            root_rest_rows[2][2],
        ),
    );
    let root_t0 = rm_start.pose["las_motion_root"].translation;
    let root_t1 = rm_end.pose["las_motion_root"].translation;
    let root_local_delta = glam::DVec3::new(
        root_t1[0] - root_t0[0],
        root_t1[1] - root_t0[1],
        root_t1[2] - root_t0[2],
    );
    let root_world_delta = root_rot * root_local_delta;
    assert!((root_world_delta.length() - stride).abs() < 1e-6);
    assert!(
        root_world_delta.y > 1.4,
        "source walking forward travel missing: {root_world_delta:?}"
    );

    // In-place pelvis vertical bob, zero planar pelvis displacement.
    let hips_rows = &rig
        .spec
        .joints
        .iter()
        .find(|j| j.name == "mixamorig:Hips")
        .unwrap()
        .rest_world;
    let hips_rot = glam::DMat3::from_cols(
        glam::DVec3::new(hips_rows[0][0], hips_rows[1][0], hips_rows[2][0]),
        glam::DVec3::new(hips_rows[0][1], hips_rows[1][1], hips_rows[2][1]),
        glam::DVec3::new(hips_rows[0][2], hips_rows[1][2], hips_rows[2][2]),
    );
    let mut hip_zs = Vec::new();
    let mut max_hip_xy = 0.0_f64;
    for frame in &clip.frames {
        let t = frame.pose["mixamorig:Hips"].translation.unwrap_or([0.0; 3]);
        let w = hips_rot * glam::DVec3::new(t[0], t[1], t[2]);
        hip_zs.push(w.z);
        max_hip_xy = max_hip_xy.max(w.x.hypot(w.y));
    }
    let bob_range = hip_zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
        - hip_zs.iter().cloned().fold(f64::INFINITY, f64::min);
    assert!((bob_range - bob).abs() < 1e-5);
    assert!(max_hip_xy < 1e-5);

    let human = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let male = CharacterState::human_male(&pack.asset_pack, &pack.topology_sha256);
    let dark_elf_male = CharacterState::dark_elf_male(&pack.asset_pack, &pack.topology_sha256);
    let mut tall = human.clone();
    tall.macro_profile.height = 1.0;
    tall.macro_profile.weight = 0.0;
    tall.macro_profile.muscle = 0.0;
    let mut short = human.clone();
    short.macro_profile.height = 0.0;
    short.macro_profile.weight = 1.0;
    short.macro_profile.muscle = 0.5;
    let configs: Vec<(&str, CharacterState)> = vec![
        ("human_female", human.clone()),
        ("human_male", male.clone()),
        ("tall_slender", tall.clone()),
        ("short_stocky", short.clone()),
        ("dark_elf_male", dark_elf_male.clone()),
    ];

    // Loop seam and root-motion stride check on human female.
    let eval_clip_pose = |base: &CharacterState, variant: &str, time: f64| -> Evaluation {
        let pose = clip.sample_pose(variant, time).unwrap();
        let mut st = base.clone();
        st.rig = Some(pose.to_value());
        evaluate(&pack, &st).unwrap()
    };
    let hf_first = eval_clip_pose(&human, "in_place", 0.0);
    let hf_last = eval_clip_pose(&human, "in_place", clip.duration_s());
    let loop_seam = hf_first
        .positions
        .iter()
        .zip(hf_last.positions.iter())
        .map(|(a, b)| (*a - *b).abs())
        .fold(0.0_f32, f32::max);
    assert!(loop_seam < 1e-3, "in-place loop seam {loop_seam} m");
    let rm_first = eval_clip_pose(&human, "root_motion", 0.0);
    let rm_last = eval_clip_pose(&human, "root_motion", clip.duration_s());
    let mut rm_loop_shift_err = 0.0_f32;
    for i in 0..hf_first.positions.len() / 3 {
        let a = glam::DVec3::new(
            rm_first.positions[i * 3] as f64 + root_world_delta.x,
            rm_first.positions[i * 3 + 1] as f64 + root_world_delta.y,
            rm_first.positions[i * 3 + 2] as f64 + root_world_delta.z,
        );
        let b = glam::DVec3::new(
            rm_last.positions[i * 3] as f64,
            rm_last.positions[i * 3 + 1] as f64,
            rm_last.positions[i * 3 + 2] as f64,
        );
        rm_loop_shift_err = rm_loop_shift_err.max((a - b).length() as f32);
    }
    assert!(
        rm_loop_shift_err < 2e-3,
        "root-motion loop+stride error {rm_loop_shift_err}"
    );

    // Finger animation amplitudes from source clip: each finger articulated.
    let mut finger_max = Vec::new();
    for side in ["Left", "Right"] {
        for digit in ["Thumb", "Index", "Middle", "Ring", "Pinky"] {
            let mut max_angle = 0.0_f64;
            for seg in ["1", "2", "3"] {
                let name = format!("mixamorig:{side}Hand{digit}{seg}");
                for frame in &clip.frames {
                    let q = frame.pose[&name].rotation;
                    let angle = 2.0 * q[3].abs().clamp(-1.0, 1.0).acos().to_degrees();
                    max_angle = max_angle.max(angle);
                }
            }
            assert!(
                max_angle > 5.0,
                "{side} {digit} finger amplitude too small: {max_angle}"
            );
            finger_max.push(format!("{side}.{digit}={max_angle:.1}deg"));
        }
    }

    // Apply the same clip to multiple body configurations; verify continuity,
    // loop seam, joint alignment, foot clearance and preserved topology.
    let mut preview_rows = Vec::new();
    for (name, base_state) in &configs {
        let rest_ev = evaluate(&pack, base_state).unwrap();
        let foot_z_threshold = rest_ev.bounds.min[2] + 0.10;
        let mut left_foot = Vec::new();
        let mut right_foot = Vec::new();
        for vi in 0..13380usize {
            let x = rest_ev.positions[vi * 3];
            let z = rest_ev.positions[vi * 3 + 2];
            if z < foot_z_threshold {
                if x < 0.0 {
                    left_foot.push(vi);
                } else {
                    right_foot.push(vi);
                }
            }
        }
        assert!(left_foot.len() > 200 && right_foot.len() > 200);
        let mut prev_positions: Option<Vec<f32>> = None;
        let mut max_step = 0.0_f32;
        let mut steps = Vec::new();
        let mut min_lowest_foot_z = f32::INFINITY;
        let mut max_lowest_foot_z = f32::NEG_INFINITY;
        let mut max_chain_gap_err = 0.0_f32;
        let mut max_bone_len_err = 0.0_f32;
        let mut first_positions: Option<Vec<f32>> = None;
        let mut last_positions: Option<Vec<f32>> = None;
        for frame in &clip.frames {
            let ev = eval_clip_pose(base_state, "in_place", frame.time);
            assert_eq!(ev.positions.len(), 19158 * 3);
            assert!(ev.positions.iter().all(|v| v.is_finite()), "{name}");
            let rig_eval = ev.rig.as_ref().unwrap();
            assert_eq!(rig_eval.joints.len(), 66);
            assert!(rig_eval.joints.iter().all(|j| {
                j.posed_head.iter().all(|v| v.is_finite())
                    && j.posed_tail.iter().all(|v| v.is_finite())
            }));
            // Joint alignment: fixed bone lengths and connected chains.
            let by_name: std::collections::BTreeMap<
                &str,
                &character_studio::rig::RigJointEvaluation,
            > = rig_eval
                .joints
                .iter()
                .map(|j| (j.name.as_str(), j))
                .collect();
            for j in &rig_eval.joints {
                let rest_len = glam::DVec3::from_array(j.bind_tail)
                    .distance(glam::DVec3::from_array(j.bind_head));
                let pose_len = glam::DVec3::from_array(j.posed_tail)
                    .distance(glam::DVec3::from_array(j.posed_head));
                max_bone_len_err = max_bone_len_err.max((rest_len - pose_len).abs() as f32);
                if let Some(parent) = j.parent.as_deref() {
                    let p = by_name[parent];
                    let bind_gap = glam::DVec3::from_array(p.bind_tail)
                        .distance(glam::DVec3::from_array(j.bind_head));
                    if bind_gap < 1e-4 {
                        let pose_gap = glam::DVec3::from_array(p.posed_tail)
                            .distance(glam::DVec3::from_array(j.posed_head));
                        max_chain_gap_err = max_chain_gap_err.max(pose_gap.abs() as f32);
                    }
                }
            }
            let low_left = left_foot
                .iter()
                .map(|&i| ev.positions[i * 3 + 2])
                .fold(f32::INFINITY, f32::min);
            let low_right = right_foot
                .iter()
                .map(|&i| ev.positions[i * 3 + 2])
                .fold(f32::INFINITY, f32::min);
            let low = low_left.min(low_right);
            min_lowest_foot_z = min_lowest_foot_z.min(low);
            max_lowest_foot_z = max_lowest_foot_z.max(low);
            if let Some(prev) = &prev_positions {
                let mut md = 0.0_f32;
                for i in (0..ev.positions.len()).step_by(3) {
                    let d = ((ev.positions[i] - prev[i]).powi(2)
                        + (ev.positions[i + 1] - prev[i + 1]).powi(2)
                        + (ev.positions[i + 2] - prev[i + 2]).powi(2))
                    .sqrt();
                    md = md.max(d);
                }
                max_step = max_step.max(md);
                steps.push(md);
            }
            if first_positions.is_none() {
                first_positions = Some(ev.positions.clone());
            }
            last_positions = Some(ev.positions.clone());
            prev_positions = Some(ev.positions);
        }
        let seam = first_positions
            .unwrap()
            .iter()
            .zip(last_positions.unwrap().iter())
            .map(|(a, b)| (*a - *b).abs())
            .fold(0.0_f32, f32::max);
        assert!(seam < 1e-3, "{name} loop seam {seam}");
        assert!(
            max_bone_len_err < 1e-4,
            "{name} bone length drift {max_bone_len_err}"
        );
        assert!(
            max_chain_gap_err < 1e-3,
            "{name} chain gap drift {max_chain_gap_err}"
        );
        assert!(
            max_lowest_foot_z < 0.08,
            "{name} foot clearance too high {max_lowest_foot_z}"
        );
        assert!(
            min_lowest_foot_z > -0.05,
            "{name} foot penetration too low {min_lowest_foot_z}"
        );
        assert!(
            max_step > 0.02 && max_step < 0.5,
            "{name} max step {max_step}"
        );
        assert_eq!(base_state.topology_sha256, pack.topology_sha256);
        preview_rows.push((
            name.to_string(),
            seam,
            max_step,
            min_lowest_foot_z,
            max_lowest_foot_z,
            max_bone_len_err,
            max_chain_gap_err,
        ));
    }

    eprintln!(
        "PHASE_E_ANIMATION_METRICS stride={stride:.6} speed={speed:.6} bob={bob:.6} loop_seam_in_place={loop_seam:.6} root_loop_shift_err={rm_loop_shift_err:.6}"
    );
    for (name, seam, step, foot_min, foot_max, bone_err, chain_err) in &preview_rows {
        eprintln!(
            "  body={name:14} loop_seam={seam:.6} max_step={step:.4} lowest_foot_z={foot_min:.4}..{foot_max:.4} bone_len_err={bone_err:.6} chain_gap_err={chain_err:.6}"
        );
    }
    eprintln!("  fingers: {}", finger_max.join(" "));
}

fn local_downloads() -> PathBuf {
    std::env::var_os("CHARACTER_STUDIO_MIXAMO_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mixamo"))
}

fn quote_rotation_diff(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let d = (0..4).map(|i| (a[i] - b[i]).abs()).fold(0.0_f64, f64::max);
    let n = (0..4).map(|i| (a[i] + b[i]).abs()).fold(0.0_f64, f64::max);
    d.min(n)
}

#[test]
fn mixamo_standard_fbx_import_retarget() {
    let Some(pack) = load_pack() else { return };
    let downloads = local_downloads();
    let load = |name: &str| -> Option<Vec<u8>> {
        let path = downloads.join(name);
        if path.is_file() {
            Some(std::fs::read(&path).unwrap())
        } else {
            eprintln!("local Mixamo FBX unavailable; skipping {name}");
            None
        }
    };

    // Owner with-skin A-pose reference must reproduce the tracked clip.
    if let Some(bytes) = load("Walking (1).fbx") {
        let t0 = std::time::Instant::now();
        let (clip, summary) = character_studio::mixamo_import::import_mixamo_fbx(
            &pack.rig,
            &bytes,
            "Walking (1).fbx",
        )
        .unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(summary["frame_count"], 30);
        assert_eq!(clip.frames.len(), 30);
        assert_eq!(clip.rig_id, "las_mixamo_female_v1");
        assert_eq!(
            clip.rest_space_mapping["mode"],
            "world_pose_retarget_from_source_rest"
        );
        assert_eq!(clip.source["source_bone_count"], 65);
        assert_eq!(clip.source["animated_bone_count"], 52);
        assert_eq!(clip.source["fps"], 30.0);
        assert!((clip.frames.last().unwrap().time - 29.0 / 30.0).abs() < 1e-8);
        assert!(clip.source["max_non_hips_translation_m"].as_f64().unwrap() < 1e-4);
        assert!(clip.source["max_source_scale_deviation"].as_f64().unwrap() < 1e-4);
        assert!(
            clip.source["reconstruction_against_source_hips_max_position_error_m"]
                .as_f64()
                .unwrap()
                < 1e-5
        );
        assert!(
            clip.source["reconstruction_against_source_world_rotation_max_deg"]
                .as_f64()
                .unwrap()
                < 1e-3
        );
        let embedded = pack.animations.get("mixamo_walking").unwrap();
        let mut max_q = 0.0_f64;
        let mut max_hips_t = 0.0_f64;
        let mut max_root = 0.0_f64;
        for (a, b) in clip.frames.iter().zip(embedded.frames.iter()) {
            for (jn, e) in &a.pose {
                let eb = &b.pose[jn];
                max_q = max_q.max(quote_rotation_diff(&e.rotation, &eb.rotation));
                if jn == "mixamorig:Hips" {
                    let t0 = e.translation.unwrap_or([0.0; 3]);
                    let t1 = eb.translation.unwrap_or([0.0; 3]);
                    for k in 0..3 {
                        max_hips_t = max_hips_t.max((t0[k] - t1[k]).abs());
                    }
                }
            }
            for k in 0..3 {
                max_root = max_root.max((a.root_translation[k] - b.root_translation[k]).abs());
            }
        }
        assert!(max_q < 1e-4, "owner retarget rotation diff {max_q}");
        assert!(
            max_hips_t < 1e-4,
            "owner retarget hips translation diff {max_hips_t}"
        );
        assert!(max_root < 1e-4, "owner retarget root diff {max_root}");
        assert!(
            (clip.metrics["root_stride_horizontal_m"].as_f64().unwrap() - 1.46370554).abs() < 5e-5
        );
        eprintln!(
            "MIXAMO_IMPORT owner_with_skin ok {ms:.1} ms max_q={max_q:.8} max_hips_t={max_hips_t:.8} max_root={max_root:.8} stride={}",
            clip.metrics["root_stride_horizontal_m"]
        );
    }

    // Owner in-place FBX export must produce near-zero root stride while
    // preserving the walking body rotations.
    if let Some(bytes) = load("Walking (2).fbx") {
        let (clip, _) = character_studio::mixamo_import::import_mixamo_fbx(
            &pack.rig,
            &bytes,
            "Walking (2).fbx",
        )
        .unwrap();
        assert!(clip.metrics["root_stride_horizontal_m"].as_f64().unwrap() < 1e-3);
        assert!(
            clip.metrics["in_place_vertical_bob_amplitude_m"]
                .as_f64()
                .unwrap()
                > 0.02
        );
        let embedded = pack.animations.get("mixamo_walking").unwrap();
        let mut max_q = 0.0_f64;
        for (a, b) in clip.frames.iter().zip(embedded.frames.iter()) {
            for (jn, e) in &a.pose {
                max_q = max_q.max(quote_rotation_diff(&e.rotation, &b.pose[jn].rotation));
            }
        }
        assert!(max_q < 1e-4, "in-place owner rotation diff {max_q}");
        eprintln!(
            "MIXAMO_IMPORT owner_in_place ok max_q={max_q:.8} stride={}",
            clip.metrics["root_stride_horizontal_m"]
        );
    }

    // Stock Mixamo default humanoid without skin (T-pose rest) must retarget to
    // the same walking rotations as the owner A-pose clip; root motion is scaled
    // by target/source rest hip height.
    if let Some(bytes) = load("Walking.fbx") {
        let t0 = std::time::Instant::now();
        let (clip, _) =
            character_studio::mixamo_import::import_mixamo_fbx(&pack.rig, &bytes, "Walking.fbx")
                .unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(clip.frames.len(), 30);
        let scale = clip.metrics["translation_scale_factor"].as_f64().unwrap();
        assert!(
            (scale - 0.99583641).abs() < 1e-5,
            "unexpected scale {scale}"
        );
        let embedded = pack.animations.get("mixamo_walking").unwrap();
        let mut max_q = 0.0_f64;
        for (a, b) in clip.frames.iter().zip(embedded.frames.iter()) {
            for (jn, e) in &a.pose {
                max_q = max_q.max(quote_rotation_diff(&e.rotation, &b.pose[jn].rotation));
            }
        }
        assert!(max_q < 1e-4, "stock T-pose retarget rotation diff {max_q}");
        let stride = clip.metrics["root_stride_horizontal_m"].as_f64().unwrap();
        let expected = 1.46370554 * scale;
        assert!(
            (stride - expected).abs() < 5e-4,
            "stock stride {stride} expected {expected}"
        );
        eprintln!(
            "MIXAMO_IMPORT stock_no_skin ok {ms:.1} ms max_q={max_q:.8} stride={stride:.8} scale={scale:.8}"
        );
    }

    // Stock default female/male characters (no skin, T-pose rest) with different
    // frame counts, and 60 fps stock Silly Dancing no-skin/with-skin pair.
    let mut imported_clips = Vec::new();
    for (name, expected_frames, expected_fps, expected_scale) in [
        ("Walking female.fbx", 30usize, 30.0_f64, 0.84999312_f64),
        ("Walking male.fbx", 32usize, 30.0_f64, 0.84999312_f64),
        ("Silly Dancing (1).fbx", 230usize, 60.0_f64, 0.84999312_f64),
        ("Silly Dancing.fbx", 230usize, 60.0_f64, 0.84999312_f64),
    ] {
        if let Some(bytes) = load(name) {
            let t0 = std::time::Instant::now();
            let (clip, summary) =
                character_studio::mixamo_import::import_mixamo_fbx(&pack.rig, &bytes, name)
                    .unwrap();
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(clip.frames.len(), expected_frames, "{name} frame count");
            assert_eq!(summary["frame_count"], expected_frames);
            assert!((clip.source["fps"].as_f64().unwrap() - expected_fps).abs() < 1e-6);
            let scale = clip.metrics["translation_scale_factor"].as_f64().unwrap();
            assert!(
                (scale - expected_scale).abs() < 1e-5,
                "{name} scale {scale}"
            );
            assert!(
                clip.source["reconstruction_against_source_world_rotation_max_deg"]
                    .as_f64()
                    .unwrap()
                    < 1e-3
            );
            eprintln!(
                "MIXAMO_IMPORT {name} ok {ms:.1} ms frames={} fps={} dur={:.4} stride={:.5} scale={:.5}",
                clip.frames.len(),
                clip.source["fps"],
                clip.frames.last().unwrap().time,
                clip.metrics["root_stride_horizontal_m"],
                scale
            );
            imported_clips.push((name.to_string(), clip));
        }
    }
    // With-skin and without-skin stock Silly Dancing exports must produce the
    // same retargeted motion.
    let silly_no_skin = imported_clips
        .iter()
        .find(|(n, _)| n == "Silly Dancing (1).fbx")
        .map(|(_, c)| c);
    let silly_with_skin = imported_clips
        .iter()
        .find(|(n, _)| n == "Silly Dancing.fbx")
        .map(|(_, c)| c);
    if let (Some(a), Some(b)) = (silly_no_skin, silly_with_skin) {
        let mut max_q = 0.0_f64;
        let mut max_root = 0.0_f64;
        let mut max_hips = 0.0_f64;
        for (fa, fb) in a.frames.iter().zip(b.frames.iter()) {
            for (jn, ea) in &fa.pose {
                let eb = &fb.pose[jn];
                max_q = max_q.max(quote_rotation_diff(&ea.rotation, &eb.rotation));
                if jn == "mixamorig:Hips" {
                    let ta = ea.translation.unwrap_or([0.0; 3]);
                    let tb = eb.translation.unwrap_or([0.0; 3]);
                    for k in 0..3 {
                        max_hips = max_hips.max((ta[k] - tb[k]).abs());
                    }
                }
            }
            for k in 0..3 {
                max_root = max_root.max((fa.root_translation[k] - fb.root_translation[k]).abs());
            }
        }
        assert!(
            max_q < 1e-4,
            "silly with/without skin rotation diff {max_q}"
        );
        // The with-skin export's rest skeleton is shifted ~1.55 cm forward
        // relative to the no-skin export while pose translation curves are
        // identical, so displacement from rest differs by ~1.3 cm after
        // hip-height scaling; rotations remain identical.
        assert!(max_root < 0.02, "silly root diff {max_root}");
        assert!(max_hips < 0.02, "silly hips diff {max_hips}");
        eprintln!(
            "MIXAMO_IMPORT silly_with_vs_without max_q={max_q:.8} max_root={max_root:.8} max_hips={max_hips:.8}"
        );
    }

    // Retargeted stock clips must evaluate on multiple canonical body shapes
    // with finite output, fixed 66-joint skeleton and preserved skin topology.
    let body_configs: Vec<(&str, CharacterState)> = vec![
        (
            "human_female",
            pack.catalog
                .presets
                .iter()
                .find(|p| p.id == "human_female")
                .unwrap()
                .state
                .clone(),
        ),
        (
            "human_male",
            pack.catalog
                .presets
                .iter()
                .find(|p| p.id == "human_male")
                .unwrap()
                .state
                .clone(),
        ),
        (
            "dark_elf_male",
            pack.catalog
                .presets
                .iter()
                .find(|p| p.id == "dark_elf_male")
                .unwrap()
                .state
                .clone(),
        ),
        ("tall_slender", {
            let mut s = pack.catalog.presets[0].state.clone();
            s.macro_profile.height = 1.0;
            s.macro_profile.weight = 0.0;
            s.macro_profile.muscle = 0.0;
            s
        }),
        ("short_stocky", {
            let mut s = pack.catalog.presets[0].state.clone();
            s.macro_profile.height = 0.0;
            s.macro_profile.weight = 1.0;
            s.macro_profile.muscle = 0.5;
            s
        }),
    ];
    for (name, clip) in &imported_clips {
        let duration = clip.frames.last().unwrap().time;
        let sample_t = (duration * 0.37).min(duration);
        let rig_state = clip.sample_pose("in_place", sample_t).unwrap();
        for (body_name, base) in &body_configs {
            let mut state = base.clone();
            state.rig = Some(rig_state.to_value());
            let ev = evaluate(&pack, &state).unwrap();
            assert!(ev.positions.iter().all(|v| v.is_finite()));
            assert!(ev.normals.iter().all(|v| v.is_finite()));
            let rig_eval = ev.rig.as_ref().unwrap();
            assert_eq!(rig_eval.joints.len(), 66);
            assert_eq!(ev.positions.len(), 19158 * 3);
            assert_eq!(state.topology_sha256, pack.topology_sha256);
            eprintln!(
                "MIXAMO_EVAL {name} on {body_name} finite joints={} bounds_z={:.3}..{:.3}",
                rig_eval.joints.len(),
                ev.bounds.min[2],
                ev.bounds.max[2]
            );
        }
    }

    // Malformed input diagnostics.
    assert!(
        character_studio::mixamo_import::import_mixamo_fbx(&pack.rig, b"", "empty.fbx").is_err()
    );
    assert!(
        character_studio::mixamo_import::import_mixamo_fbx(
            &pack.rig,
            b"; FBX 7.4.0 project file\n",
            "ascii.fbx"
        )
        .is_err()
    );
    assert!(
        character_studio::mixamo_import::import_mixamo_fbx(
            &pack.rig,
            b"Kaydara FBX Binary  \x00\x1a\x00not really",
            "bad.fbx"
        )
        .is_err()
    );
}

#[test]
fn mixamo_fbx_import_http_endpoint() {
    if !mpfb_available() {
        eprintln!("MPFB 2.0.18 data unavailable; skipping FBX import HTTP test");
        return;
    }
    let stock_path = local_downloads().join("Walking.fbx");
    if !stock_path.is_file() {
        eprintln!("local stock Mixamo Walking.fbx unavailable; skipping FBX import HTTP test");
        return;
    }
    let fbx = std::fs::read(&stock_path).unwrap();
    assert!(fbx.len() > 300_000);
    let (app, anim_dir) = isolated_app("mixamo-import-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });

    let (h, b) = http_request(addr, "GET /api/animations HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let before: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(before["animations"].as_array().unwrap().len(), 1);
    assert_eq!(before["imported_count"], 0);

    let upload = format!(
        "POST /api/animations/import?filename=Walking.fbx HTTP/1.1\r\nHost: x\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        fbx.len()
    );
    let mut req = upload.into_bytes();
    req.extend_from_slice(&fbx);
    let (h, raw) = http_request_bytes(addr, &req);
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let imported: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(imported["imported"], true);
    assert_eq!(imported["already_loaded"], false);
    let id = imported["animation_id"].as_str().unwrap().to_string();
    assert!(id.starts_with("mixamo_import_walking_"));
    assert_eq!(imported["persisted"], true);
    let persisted_path = anim_dir.join(format!("{id}.json.gz"));
    assert!(
        persisted_path.is_file(),
        "expected persisted clip {}",
        persisted_path.display()
    );
    assert!(persisted_path.metadata().unwrap().len() > 1000);
    assert_eq!(imported["summary"]["frame_count"], 30);
    assert_eq!(imported["summary"]["fps"], 30.0);
    assert!(
        imported["summary"]["root_stride_horizontal_m"]
            .as_f64()
            .unwrap()
            > 1.4
    );

    // Re-importing the same file is idempotent.
    let (h, raw) = http_request_bytes(addr, &req);
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let again: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(again["already_loaded"], true);
    assert_eq!(again["animation_id"], id.as_str());

    let (h, b) = http_request(addr, "GET /api/animations HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let after: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(after["animations"].as_array().unwrap().len(), 2);
    assert_eq!(after["imported_count"], 1);
    let listed = after["animations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["animation_id"] == id.as_str())
        .unwrap();
    assert_eq!(listed["imported"], true);
    assert_eq!(
        listed["rest_space_mapping"]["mode"],
        "world_pose_retarget_from_source_rest"
    );

    let (h, b) = http_request(
        addr,
        &format!("GET /api/animations/{id} HTTP/1.1\r\nHost: x\r\n\r\n"),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let clip: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(clip["animation_id"], id.as_str());
    assert_eq!(clip["frames"].as_array().unwrap().len(), 30);
    assert_eq!(clip["frames"][0]["pose"].as_object().unwrap().len(), 52);
    assert_eq!(clip["source"]["fbx_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(
        clip["rest_space_mapping"]["mode"],
        "world_pose_retarget_from_source_rest"
    );
    assert!(
        clip["source"]["reconstruction_against_source_world_rotation_max_deg"]
            .as_f64()
            .unwrap()
            < 1e-3
    );

    // Imported clip works through the single-frame Rust playback API.
    let pack = pack_for_http();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let body = serde_json::json!({
        "revision": 77,
        "state": state,
        "animation_id": id,
        "variant": "in_place",
        "time": 0.25,
    })
    .to_string();
    let (h, raw) = http_request_bytes(
        addr,
        format!(
            "POST /api/playback/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let meta_len = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let meta: Value = serde_json::from_slice(&raw[4..4 + meta_len]).unwrap();
    assert_eq!(meta["playback_animation_id"], id.as_str());
    assert_eq!(meta["playback_variant"], "in_place");
    assert_eq!(meta["rig"]["joints"].as_array().unwrap().len(), 66);

    // Persistent store: a fresh server/app load reads the persisted clip with
    // no source FBX present; invalid persisted files are skipped explicitly.
    std::fs::write(anim_dir.join("corrupt_persisted.json.gz"), b"not gzip").unwrap();
    let reloaded = AppState::load_with_animation_dir(
        &mpfb_data(),
        Some(&custom_targets_dir()),
        Some(&anim_dir),
    )
    .unwrap();
    assert_eq!(reloaded.imported_animations.lock().unwrap().len(), 1);
    assert!(
        reloaded
            .imported_animations
            .lock()
            .unwrap()
            .contains_key(&id)
    );
    assert!(
        reloaded
            .animation_store_warnings
            .iter()
            .any(|w| w.contains("corrupt_persisted")),
        "{:?}",
        reloaded.animation_store_warnings
    );

    // Validation/security diagnostics.
    let (h, _) = http_request(
        addr,
        "POST /api/animations/import?filename=bad.fbx HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 400"), "{h}");
    let (h, _) = http_request(
        addr,
        "POST /api/animations/import?filename=bad.fbx HTTP/1.1\r\nHost: x\r\nContent-Type: application/octet-stream\r\nContent-Length: 10\r\n\r\nnot an fbx",
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}");
    let mut evil_req = format!(
        "POST /api/animations/import?filename=Walking.fbx HTTP/1.1\r\nHost: x\r\nOrigin: http://evil.example\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        fbx.len()
    )
    .into_bytes();
    evil_req.extend_from_slice(&fbx);
    let (h, _) = http_request_bytes(addr, &evil_req);
    assert!(h.starts_with("HTTP/1.1 403"), "{h}");
    let (h, _) = http_request(
        addr,
        "GET /api/animations/import HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");
}

#[test]
fn phase_e_animated_glb_export_variants_materials_and_parts() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_female")
        .unwrap()
        .state
        .clone();
    // Equip the existing engineering blouse and one experimental hair part so
    // animated export covers textures, material factors, masking and parts.
    for part_id in ["cc0_elegant_blouse", "harvested_gemini_bob"] {
        if let Some(part) = pack.parts.get(part_id) {
            state.parts.insert(
                part_id.to_string(),
                part_config(part, true, "#c9a87c", part_id == "cc0_elegant_blouse"),
            );
        }
    }
    let ev = evaluate(&pack, &state).unwrap();
    let base = ev.pre_rig_positions.as_deref().unwrap_or(&ev.positions);
    let fitted = rig.fit(base).unwrap();
    let rest_solve = rig
        .solve_pose(&fitted, &RigState::rest(&rig.spec.rig_id))
        .unwrap();
    let specs = vec![
        GlbAnimation {
            name: "mixamo_walking__root_motion".to_string(),
            clip,
            variant_id: "root_motion",
        },
        GlbAnimation {
            name: "mixamo_walking__in_place".to_string(),
            clip,
            variant_id: "in_place",
        },
    ];
    let export = export_glb_with_animations(&pack, &state, &ev, &specs).unwrap();
    assert_eq!(export.report.animation_count, 2);
    assert_eq!(export.report.animations.len(), 2);
    assert_eq!(export.report.skin_joint_count, 66);
    assert!(!export.report.pose_active);
    assert_eq!(export.report.modular_part_count, state.parts.len());
    assert!(export.report.material_count >= 5);
    let parsed = parse_glb(&export.bytes).unwrap();
    let animations = parsed.json["animations"].as_array().unwrap();
    assert_eq!(animations.len(), 2);
    assert_eq!(animations[0]["name"], "mixamo_walking__root_motion");
    assert_eq!(animations[1]["name"], "mixamo_walking__in_place");
    assert_eq!(parsed.json["asset"]["extras"]["animated_export"], true);
    assert_eq!(
        parsed.json["asset"]["extras"]["animation_base_pose"],
        "rest"
    );
    let nodes = parsed.json["nodes"].as_array().unwrap();
    let joint_count = 66usize;
    for node in nodes.iter().take(joint_count) {
        assert!(
            node.get("matrix").is_none(),
            "animated joint node has matrix"
        );
        assert!(node.get("translation").is_some());
        assert!(node.get("rotation").is_some());
        assert!(node.get("scale").is_some());
        let q = node["rotation"].as_array().unwrap();
        let n: f64 = q
            .iter()
            .map(|v| v.as_f64().unwrap().powi(2))
            .sum::<f64>()
            .sqrt();
        assert!((n - 1.0).abs() < 1e-5, "node rotation norm {n}");
    }
    let g = character_studio::rig::canonical_to_gltf_matrix();
    let root_base = glb_node_matrix(&nodes[0]);
    let expected_root = g * rest_solve.posed_world[0];
    let root_err = (root_base - expected_root)
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    assert!(root_err < 1e-5, "root rest TRS error {root_err}");
    for idx in [1usize, 10, 30, 65] {
        let got = glb_node_matrix(&nodes[idx]);
        let want = rest_solve.posed_local[idx];
        let err = (got - want)
            .to_cols_array()
            .iter()
            .fold(0.0_f64, |m, v| m.max(v.abs()));
        assert!(err < 1e-5, "rest joint {idx} TRS error {err}");
    }
    let rotation_channels = |anim: &Value| -> std::collections::BTreeMap<(usize, String), usize> {
        let mut map = std::collections::BTreeMap::new();
        for ch in anim["channels"].as_array().unwrap() {
            let node = ch["target"]["node"].as_u64().unwrap() as usize;
            let path = ch["target"]["path"].as_str().unwrap().to_string();
            let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
            map.insert((node, path), sampler_idx);
        }
        map
    };
    let channels_rm = rotation_channels(&animations[0]);
    let channels_ip = rotation_channels(&animations[1]);
    // Source timing preserved exactly (30 keys, 0..0.9666667 s).
    let first_sampler = &animations[0]["samplers"][0];
    let time_acc = first_sampler["input"].as_u64().unwrap() as usize;
    let times = read_accessor_f32(&parsed, time_acc).unwrap();
    assert_eq!(times.len(), 30);
    assert!((times[0] - 0.0).abs() < 1e-7);
    assert!((times[29] - clip.duration_s() as f32).abs() < 1e-6);
    for i in 1..times.len() {
        assert!((times[i] - times[i - 1] - 1.0 / 30.0).abs() < 2e-5);
    }
    // Root translation channel exists only in root_motion and carries stride.
    let root_node = rig.root_joint_index().unwrap();
    // Root node index is 0 for LAS Humanoid v1; in-place explicitly keys zero
    // root translation so animation switches cannot inherit previous root travel.
    assert_eq!(root_node, 0);
    assert!(channels_rm.contains_key(&(root_node, "translation".to_string())));
    assert!(channels_ip.contains_key(&(root_node, "translation".to_string())));
    let root_sampler_idx = channels_rm[&(root_node, "translation".to_string())];
    let root_out = animations[0]["samplers"][root_sampler_idx]["output"]
        .as_u64()
        .unwrap() as usize;
    let root_vals = read_accessor_f32(&parsed, root_out).unwrap();
    assert_eq!(root_vals.len(), 30 * 3);
    let stride = ((root_vals[29 * 3] - root_vals[0]) as f64)
        .hypot((root_vals[29 * 3 + 1] - root_vals[1]) as f64)
        .hypot((root_vals[29 * 3 + 2] - root_vals[2]) as f64);
    assert!(
        (stride - 1.46370554).abs() < 1e-4,
        "animated root stride {stride}"
    );
    // In-place root translation channel is explicitly zero for all frames.
    let ip_root_sampler = channels_ip[&(root_node, "translation".to_string())];
    let ip_root_out = animations[1]["samplers"][ip_root_sampler]["output"]
        .as_u64()
        .unwrap() as usize;
    let ip_root_vals = read_accessor_f32(&parsed, ip_root_out).unwrap();
    assert_eq!(ip_root_vals.len(), 30 * 3);
    assert!(
        ip_root_vals.iter().all(|v| v.abs() < 1e-7),
        "in_place root translation not zero"
    );

    // Sample an animated bone at frame 15 against Rust solve output.
    let left_arm_idx = rig.resolve_joint_query("upper_arm.L").unwrap();
    let frame_idx = 15usize;
    let frame_time = clip.frames[frame_idx].time;
    let sampled = clip.sample_pose("root_motion", frame_time).unwrap();
    let solve = rig.solve_pose(&fitted, &sampled).unwrap();
    let (_, want_q, _) = solve.posed_local[left_arm_idx].to_scale_rotation_translation();
    let channel = &animations[0]["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["target"]["node"].as_u64().unwrap() as usize == left_arm_idx
                && c["target"]["path"] == "rotation"
        })
        .unwrap();
    let sampler_idx = channel["sampler"].as_u64().unwrap() as usize;
    let out_acc = animations[0]["samplers"][sampler_idx]["output"]
        .as_u64()
        .unwrap() as usize;
    let qvals = read_accessor_f32(&parsed, out_acc).unwrap();
    assert_eq!(qvals.len(), 30 * 4);
    let got = [
        qvals[frame_idx * 4] as f64,
        qvals[frame_idx * 4 + 1] as f64,
        qvals[frame_idx * 4 + 2] as f64,
        qvals[frame_idx * 4 + 3] as f64,
    ];
    let dot = (got[0] * want_q.x + got[1] * want_q.y + got[2] * want_q.z + got[3] * want_q.w).abs();
    assert!(dot > 0.999999, "animated quaternion mismatch dot={dot}");
    // Both variants carry identical body rotation channels.
    for ((node, path), sampler_idx) in &channels_rm {
        if path != "rotation" {
            continue;
        }
        let other = channels_ip[&(*node, path.clone())];
        let a = animations[0]["samplers"][sampler_idx]["output"]
            .as_u64()
            .unwrap() as usize;
        let b = animations[1]["samplers"][other]["output"].as_u64().unwrap() as usize;
        let av = read_accessor_f32(&parsed, a).unwrap();
        let bv = read_accessor_f32(&parsed, b).unwrap();
        assert_eq!(av.len(), bv.len());
        for (x, y) in av.iter().zip(bv.iter()) {
            assert!(
                (x - y).abs() < 1e-5,
                "variant rotation mismatch at node {node}"
            );
        }
    }
    // Materials/textures/part nodes retained.
    assert!(parsed.json["images"].as_array().unwrap().len() >= 2);
    assert!(parsed.json["textures"].as_array().unwrap().len() >= 2);
    let part_nodes = parsed.json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["name"].as_str().is_some_and(|s| s.starts_with("Part:")))
        .count();
    assert_eq!(part_nodes, state.parts.len());
    assert!(export.report.file_bytes > 100_000);

    // Static export remains matrix-based with zero animations.
    let static_export = export_glb(&pack, &state, &ev).unwrap();
    assert_eq!(static_export.report.animation_count, 0);
    let static_parsed = parse_glb(&static_export.bytes).unwrap();
    assert!(static_parsed.json.get("animations").is_none());
    assert!(static_parsed.json["nodes"][0].get("matrix").is_some());

    // HTTP export variants, errors and headers.
    let (app, _dir) = isolated_app("animated-glb-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let state_json = serde_json::to_string(&state).unwrap();
    let req = |query: &str| {
        format!(
            "POST /api/export?format=glb&{query} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            state_json.len(),
            state_json
        )
    };
    let (h, raw) = http_request_bytes(addr, req("animation=mixamo_walking&variant=both"));
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(h.contains("X-Character-Studio-Animation-Count: 2"), "{h}");
    assert!(
        h.contains("X-Character-Studio-Animation-Names: mixamo_walking__root_motion,mixamo_walking__in_place"),
        "{h}"
    );
    assert_eq!(&raw[0..4], b"glTF");
    let parsed_http = parse_glb(&raw).unwrap();
    assert_eq!(parsed_http.json["animations"].as_array().unwrap().len(), 2);
    let (h, raw) = http_request_bytes(addr, req("animation=mixamo_walking&variant=in_place"));
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(h.contains("X-Character-Studio-Animation-Count: 1"), "{h}");
    assert!(
        h.contains("X-Character-Studio-Animation-Names: mixamo_walking__in_place"),
        "{h}"
    );
    let parsed_one = parse_glb(&raw).unwrap();
    assert_eq!(parsed_one.json["animations"].as_array().unwrap().len(), 1);
    let (h, _) = http_request(addr, &req("animation=no_such_clip&variant=both"));
    assert!(h.contains("HTTP/1.1 404"), "{h}");
    let (h, _) = http_request(addr, &req("animation=mixamo_walking&variant=sideways"));
    assert!(h.contains("HTTP/1.1 400"), "{h}");
}

#[test]
fn animation_studio_layers_world_feet_determinism_loop_timings_and_http() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    // Demo scenario has independent gesture/shield layers and both variants.
    assert_eq!(payload.scenario_id, "walk_gesture_shield_v1");
    assert_eq!(payload.config.events.len(), 2);
    assert!(payload.clips.contains_key("mixamo_walking__in_place"));
    assert!(payload.clips.contains_key("mixamo_walking__root_motion"));
    assert!(payload.clips.contains_key("manual_upper_gesture_reach_v1"));
    assert!(
        payload
            .clips
            .contains_key("manual_shield_raise_hold_lower_v1")
    );
    let n = pack.rig.spec.joints.len();
    let joint_idx = |name: &str| {
        pack.rig
            .spec
            .joints
            .iter()
            .position(|j| j.name == name)
            .unwrap()
    };
    let root_idx = joint_idx("las_motion_root");
    let hips_idx = joint_idx("mixamorig:Hips");
    let foot_indices: Vec<usize> = [
        "mixamorig:LeftFoot",
        "mixamorig:RightFoot",
        "mixamorig:LeftToeBase",
        "mixamorig:RightToeBase",
        "mixamorig:LeftUpLeg",
        "mixamorig:RightUpLeg",
        "mixamorig:LeftLeg",
        "mixamorig:RightLeg",
    ]
    .iter()
    .map(|n| joint_idx(n))
    .collect();
    // Ground-truth configuration for gesture/shield must not mask root, pelvis or legs.
    for ev in &payload.config.events {
        assert_eq!(ev.mask[root_idx], 0.0, "root masked by {}", ev.id);
        assert_eq!(ev.mask[hips_idx], 0.0, "pelvis masked by {}", ev.id);
        for &fi in &foot_indices {
            assert_eq!(ev.mask[fi], 0.0, "leg/foot {} masked by {}", fi, ev.id);
        }
    }
    let mut base_config = payload.config.clone();
    base_config.events.clear();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let dur = payload.timeline.duration_s;
    let looped = payload.timeline.looped;
    let ev_at = |cfg: &pose_compose::CompositionConfig, t: f64, st: &CharacterState| {
        evaluate_studio(
            &pack,
            st,
            &payload.clips,
            cfg,
            dur,
            looped,
            t,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let max_head_diff = |a: &[[f32; 3]], b: &[[f32; 3]], indices: &[usize]| -> f32 {
        indices
            .iter()
            .map(|&i| {
                (0..3)
                    .map(|k| (a[i][k] - b[i][k]).abs())
                    .fold(0.0_f32, f32::max)
            })
            .fold(0.0_f32, f32::max)
    };
    // World-space feet, root and pelvis trajectories must match solo locomotion at
    // every sampled composite time (including during gesture, interruption and shield hold).
    let mut world_foot_indices = foot_indices.clone();
    world_foot_indices.extend([root_idx, hips_idx]);
    for &t in &[0.0, 0.25, 0.62, 0.98, 1.8, 2.85, 3.9] {
        let comp = ev_at(&payload.config, t, &state);
        let base = ev_at(&base_config, t, &state);
        let max_joint = max_head_diff(&comp.joint_heads, &base.joint_heads, &world_foot_indices);
        assert!(
            max_joint < 1e-9,
            "world foot/root/pelvis drift at t={t}: {max_joint}"
        );
        // Also check world-space skinned vertices weighted only to lower-body chain.
        let lower = [
            "mixamorig:Hips",
            "mixamorig:LeftUpLeg",
            "mixamorig:RightUpLeg",
            "mixamorig:LeftLeg",
            "mixamorig:RightLeg",
            "mixamorig:LeftFoot",
            "mixamorig:RightFoot",
            "mixamorig:LeftToeBase",
            "mixamorig:RightToeBase",
        ];
        let lower_j: Vec<u16> = lower.iter().map(|name| joint_idx(name) as u16).collect();
        let mut max_skin = 0.0_f32;
        let mut checked = 0usize;
        for (vi, entries) in pack.rig.weights.iter().enumerate() {
            if !entries.is_empty() && entries.iter().all(|(j, _)| lower_j.contains(j)) {
                for k in 0..3 {
                    max_skin = max_skin
                        .max((comp.positions[vi * 3 + k] - base.positions[vi * 3 + k]).abs());
                }
                checked += 1;
            }
        }
        assert!(
            checked > 200,
            "expected lower-body weighted vertices, got {checked}"
        );
        assert!(
            max_skin < 1e-6,
            "world lower-body skin drift at t={t}: {max_skin}"
        );
    }
    // Root-motion variant also preserves world-space feet while upper body acts.
    // Disable the directional base here so the legacy single-clip root-motion
    // comparison path remains covered.
    let mut rm_comp_cfg = payload.config.clone();
    rm_comp_cfg.directional = None;
    rm_comp_cfg.locomotion_clip_id = "mixamo_walking__root_motion".into();
    let mut rm_base_cfg = rm_comp_cfg.clone();
    rm_base_cfg.events.clear();
    for &t in &[0.5, 0.62, 0.98] {
        let rm_comp = ev_at(&rm_comp_cfg, t, &state);
        let rm_base = ev_at(&rm_base_cfg, t, &state);
        assert!(
            max_head_diff(
                &rm_comp.joint_heads,
                &rm_base.joint_heads,
                &world_foot_indices
            ) < 1e-9,
            "root-motion composite changed feet at t={t}"
        );
    }
    let rm_mid = ev_at(&rm_base_cfg, 0.5, &state);
    let mut ip_single_cfg = payload.config.clone();
    ip_single_cfg.directional = None;
    ip_single_cfg.events.clear();
    let ip_base = ev_at(&ip_single_cfg, 0.5, &state);
    let root_move = (0..3)
        .map(|k| (rm_mid.joint_heads[root_idx][k] - ip_base.joint_heads[root_idx][k]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        root_move > 0.5,
        "root-motion comparison should move root: {root_move}"
    );

    // Priority conflict at 0.98 resolves Spine1/Spine2 to shield (P40) while
    // gesture keeps unconflicting right-arm claims; interruption fades gesture.
    let interrupt = ev_at(&payload.config, 0.98, &state);
    assert_eq!(interrupt.active_layers.len(), 2);
    let spine2 = joint_idx("mixamorig:Spine2");
    let right_arm = joint_idx("mixamorig:RightArm");
    assert_eq!(
        interrupt.claims[spine2].as_ref().unwrap().layer_id,
        "shield_guard"
    );
    assert_eq!(
        interrupt.claims[right_arm].as_ref().unwrap().layer_id,
        "gesture"
    );
    let conflicts: Vec<usize> = interrupt.conflicts.iter().map(|c| c.joint).collect();
    assert!(
        conflicts.contains(&spine2),
        "expected Spine2 conflict {conflicts:?}"
    );
    let hold = ev_at(&payload.config, 0.98 + 0.35, &state);
    assert!(
        hold.active_layers.iter().all(|l| l.id != "gesture"),
        "gesture should be interrupted: {:?}",
        hold.active_layers
    );
    assert_eq!(
        hold.claims[spine2].as_ref().unwrap().layer_id,
        "shield_guard"
    );

    // Deterministic pure timeline: forward, backward, replay and loop wrap.
    let forward = ev_at(&payload.config, 0.62, &state);
    let _ = ev_at(&payload.config, 2.2, &state);
    let backward = ev_at(&payload.config, 0.62, &state);
    assert_eq!(forward.composed, backward.composed);
    assert_eq!(
        forward
            .claims
            .iter()
            .map(|c| c.as_ref().map(|x| x.layer_id.clone()))
            .collect::<Vec<_>>(),
        backward
            .claims
            .iter()
            .map(|c| c.as_ref().map(|x| x.layer_id.clone()))
            .collect::<Vec<_>>()
    );
    let loop_early = ev_at(&payload.config, 0.62, &state);
    let loop_late = ev_at(&payload.config, dur + 0.62, &state);
    assert!((loop_late.timeline_time_s - loop_early.timeline_time_s).abs() < 1e-12);
    let max_loop_q = loop_late
        .composed
        .rotations
        .iter()
        .zip(&loop_early.composed.rotations)
        .flat_map(|(a, b)| (0..4).map(move |k| (a[k] - b[k]).abs()))
        .fold(0.0_f64, f64::max);
    assert!(max_loop_q < 1e-9, "loop wrap mismatch {max_loop_q}");
    // Replaying interrupted event yields identical result wherever evaluated.
    let again = ev_at(&payload.config, 0.98, &state);
    assert_eq!(interrupt.composed, again.composed);
    assert_eq!(interrupt.conflicts.len(), again.conflicts.len());

    // Timings reported separately (clip sampling, composition, FK, skinning, sockets).
    assert!(forward.timings_ms.clip_sampling_ms >= 0.0);
    assert!(forward.timings_ms.pose_composition_ms >= 0.0);
    assert!(forward.timings_ms.fk_ms >= 0.0);
    assert!(forward.timings_ms.skinning_ms >= 0.0);
    assert!(forward.timings_ms.socket_updates_ms >= 0.0);
    assert!(forward.timings_ms.total_ms >= forward.timings_ms.fk_ms);

    // World-space foot trajectories also hold on a different body proportion.
    let tall = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "human_female")
        .unwrap()
        .state
        .clone();
    let mut tall_state = tall.clone();
    tall_state.macro_profile.height = 1.0;
    tall_state.macro_profile.weight = 0.0;
    tall_state.macro_profile.muscle = 0.0;
    let tall_comp = ev_at(&payload.config, 0.62, &tall_state);
    let tall_base = ev_at(&base_config, 0.62, &tall_state);
    assert!(
        max_head_diff(
            &tall_comp.joint_heads,
            &tall_base.joint_heads,
            &world_foot_indices
        ) < 1e-9
    );

    // Arbitrary full-body override config suspends locomotion phase then resumes.
    let mut full_cfg = payload.config.clone();
    let full_event = &mut full_cfg.events[0];
    full_event.id = "full_body_test".into();
    full_event.clip_id = "manual_shield_raise_hold_lower_v1".into();
    full_event.start_time = 1.0;
    full_event.duration_s = Some(0.5);
    full_event.mask = vec![1.0; n];
    full_event.priority = 60;
    full_event.suspend_locomotion = true;
    full_cfg.events.truncate(1);
    let held = ev_at(&full_cfg, 1.25, &state);
    let resumed = ev_at(&full_cfg, 2.0, &state);
    assert!((held.locomotion_time_s - 1.0).abs() < 1e-9);
    assert!((resumed.locomotion_time_s - 1.5).abs() < 1e-9);
    assert!(
        held.claims
            .iter()
            .all(|c| c.as_ref().is_some_and(|x| x.layer_id == "full_body_test"))
    );

    // HTTP endpoints: demo payload, parity evaluation, invalid JSON handling.
    let (app, _dir) = isolated_app("studio-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let (h, b) = http_request(addr, "GET /api/studio/demo HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let demo: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(demo["scenario_id"], "walk_gesture_shield_v1");
    assert_eq!(demo["config"]["events"].as_array().unwrap().len(), 2);
    let body = serde_json::json!({
        "revision": 3, "state": state, "timeline_time": 0.98,
        "config_override": payload.config, "timeline_duration_s": dur, "timeline_looped": looped
    })
    .to_string();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let ev: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(ev["claims"].as_array().unwrap().len(), 66);
    assert_eq!(ev["active_layers"].as_array().unwrap().len(), 2);
    assert_eq!(ev["conflicts"].as_array().unwrap().len(), 2);
    assert!(ev["timings_ms"]["fk_ms"].as_f64().unwrap() >= 0.0);
    assert!(ev["timings_ms"]["socket_updates_ms"].as_f64().unwrap() >= 0.0);
    let (h, _) = http_request(
        addr,
        "POST /api/studio/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.contains("HTTP/1.1 400"), "{h}");
    let (h, _) = http_request(addr, "GET /api/studio/evaluate HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.contains("HTTP/1.1 405"), "{h}");
}

#[test]
fn animation_studio_attention_ik_claims_limits_and_determinism() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let dur = payload.timeline.duration_s;
    let looped = payload.timeline.looped;
    let cfg = &payload.config;
    let clips = &payload.clips;
    let att = payload.attention.clone();
    let ik = IkContactConfig::default();
    let eval = |t: f64, a: Option<&AttentionConfig>, k: Option<&IkContactConfig>| {
        evaluate_studio(&pack, &state, clips, cfg, dur, looped, t, a, k, None).unwrap()
    };
    assert!(att.enabled && !ik.enabled);
    // Base attention aims all four upper-body joints.
    let base = eval(0.0, Some(&att), Some(&ik));
    assert_eq!(base.attention.applied_joints.len(), 4);
    assert!(base.attention.yaw_deg.abs() > 5.0);
    assert!(base.attention.skipped_claimed_joints.is_empty());
    assert!(base.timings_ms.constraints_ms >= 0.0);

    // Gesture claims spine/neck/head + right arm: attention & IK must not override.
    let gesture = eval(
        0.62,
        Some(&att),
        Some(&IkContactConfig {
            enabled: true,
            ..ik.clone()
        }),
    );
    assert!(gesture.attention.applied_joints.is_empty());
    assert_eq!(gesture.attention.skipped_claimed_joints.len(), 4);
    assert!(gesture.ik_contact.applied_joints.is_empty());
    assert_eq!(gesture.ik_contact.skipped_claimed_joints.len(), 3);
    let gesture_no_ik = eval(0.62, Some(&att), Some(&ik));
    assert_eq!(gesture.composed, gesture_no_ik.composed);

    // Shield claims spine only: attention moves neck/head; IK reaches head anchor.
    let ik_on = IkContactConfig {
        enabled: true,
        ..ik.clone()
    };
    let shield = eval(1.8, Some(&att), Some(&ik_on));
    assert_eq!(
        shield.attention.applied_joints,
        vec!["mixamorig:Neck", "mixamorig:Head"]
    );
    assert_eq!(
        shield.attention.skipped_claimed_joints,
        vec!["mixamorig:Spine1", "mixamorig:Spine2"]
    );
    assert_eq!(
        shield.ik_contact.applied_joints,
        vec!["mixamorig:RightArm", "mixamorig:RightForeArm"]
    );
    assert!(shield.ik_contact.skipped_claimed_joints.is_empty());
    assert_eq!(shield.ik_contact.reachable, Some(true));
    assert_eq!(shield.ik_contact.clamped, Some(false));
    assert!(shield.ik_contact.target_error_m.unwrap() < 1e-4);
    assert_eq!(
        shield.ik_contact.anchor_parent.as_deref(),
        Some("mixamorig:Head")
    );
    let wrist = shield.ik_contact.wrist_position.unwrap();
    let target = shield.ik_contact.target_position.unwrap();
    let target_err = ((wrist[0] - target[0]).powi(2)
        + (wrist[1] - target[1]).powi(2)
        + (wrist[2] - target[2]).powi(2))
    .sqrt();
    assert!(target_err < 1e-4);

    // Determinism: forward/back and loop wrap identical with attention + IK.
    let _ = eval(2.2, Some(&att), Some(&ik_on));
    let replay = eval(1.8, Some(&att), Some(&ik_on));
    assert_eq!(shield.composed, replay.composed);
    assert_eq!(shield.attention.note, replay.attention.note);
    let loop_ev = eval(dur + 1.8, Some(&att), Some(&ik_on));
    let mut max_loop_q = 0.0_f64;
    for (a, b) in loop_ev
        .composed
        .rotations
        .iter()
        .zip(shield.composed.rotations.iter())
    {
        for k in 0..4 {
            max_loop_q = max_loop_q.max((a[k] - b[k]).abs());
        }
    }
    assert!(max_loop_q < 1e-9, "loop wrap pose drift {max_loop_q}");

    // Limits: deadzone, coincident target, behind clamp, eyes-only unavailable.
    let head_idx = pack
        .rig
        .spec
        .joints
        .iter()
        .position(|j| j.name == "mixamorig:Head")
        .unwrap();
    let neutral = eval(0.0, None, None);
    let hp = neutral.joint_heads[head_idx];
    let hp = [hp[0] as f64, hp[1] as f64, hp[2] as f64];
    let dead = AttentionConfig {
        enabled: true,
        target: [hp[0], hp[1] + 0.6, hp[2]],
        ..att.clone()
    };
    let dead_ev = eval(0.0, Some(&dead), Some(&ik));
    assert!(dead_ev.attention.deadzone);
    assert!(dead_ev.attention.applied_joints.is_empty());
    let coin = AttentionConfig {
        enabled: true,
        target: hp,
        ..att.clone()
    };
    let coin_ev = eval(0.0, Some(&coin), Some(&ik));
    assert!(coin_ev.attention.applied_joints.is_empty());
    assert!(coin_ev.attention.note.contains("coincides"));
    let behind = AttentionConfig {
        enabled: true,
        target: [hp[0] + 0.15, hp[1] - 0.8, hp[2] + 0.1],
        ..att.clone()
    };
    let behind_ev = eval(0.0, Some(&behind), Some(&ik));
    assert!(behind_ev.attention.clamped_to_cone && behind_ev.attention.clamped_to_limits);
    assert!(behind_ev.attention.yaw_deg.abs() <= 70.0001);
    assert!(behind_ev.attention.pitch_deg.abs() <= 45.0001);
    assert_eq!(behind_ev.attention.applied_joints.len(), 4);
    let eyes = AttentionConfig {
        enabled: true,
        profile: "eyes_only".into(),
        ..att.clone()
    };
    let eyes_ev = eval(0.0, Some(&eyes), Some(&ik));
    assert!(!eyes_ev.attention.available);
    assert!(eyes_ev.attention.applied_joints.is_empty());
    assert!(eyes_ev.attention.note.contains("no eye bones"));
    let head_neck = AttentionConfig {
        enabled: true,
        profile: "head_neck".into(),
        ..att.clone()
    };
    let hn_ev = eval(0.0, Some(&head_neck), Some(&ik));
    assert_eq!(
        hn_ev.attention.applied_joints,
        vec!["mixamorig:Neck", "mixamorig:Head"]
    );

    // Auto-orbit + reaction delay is pure and loop deterministic.
    let auto = AttentionConfig {
        enabled: true,
        auto_orbit: true,
        reaction_delay_s: 0.2,
        profile: "head_neck".into(),
        ..att.clone()
    };
    let auto1 = eval(0.62, Some(&auto), Some(&ik));
    let auto_loop = eval(dur + 0.62, Some(&auto), Some(&ik));
    let auto_nodelay = eval(
        0.62,
        Some(&AttentionConfig {
            reaction_delay_s: 0.0,
            ..auto.clone()
        }),
        Some(&ik),
    );
    let delay_shift = ((auto1.attention.target_position[0]
        - auto_nodelay.attention.target_position[0])
        .powi(2)
        + (auto1.attention.target_position[1] - auto_nodelay.attention.target_position[1]).powi(2))
    .sqrt();
    assert!(delay_shift > 0.03, "delay target shift {delay_shift}");
    let auto_loop_diff = auto1
        .composed
        .rotations
        .iter()
        .zip(&auto_loop.composed.rotations)
        .flat_map(|(a, b)| (0..4).map(move |k| (a[k] - b[k]).abs()))
        .fold(0.0_f64, f64::max);
    assert!(
        auto_loop_diff < 1e-12,
        "auto orbit loop diff {auto_loop_diff}"
    );

    // Out-of-reach IK clamps to reachable ray and reports miss.
    let far = IkContactConfig {
        enabled: true,
        target_mode: "world".into(),
        world_target: [0.0, 2.5, 1.5],
        ..ik.clone()
    };
    let far_ev = eval(
        0.0,
        Some(&AttentionConfig {
            enabled: false,
            ..att.clone()
        }),
        Some(&far),
    );
    assert_eq!(far_ev.ik_contact.clamped, Some(true));
    assert_eq!(far_ev.ik_contact.reachable, Some(false));
    assert!(far_ev.ik_contact.target_error_m.unwrap() > 0.5);

    // Explicit allow_constraints permits constraints over claims.
    let mut allow_cfg = cfg.clone();
    allow_cfg.events[0].allow_constraints = true;
    let allow = evaluate_studio(
        &pack,
        &state,
        clips,
        &allow_cfg,
        dur,
        looped,
        0.62,
        Some(&att),
        Some(&ik_on),
        None,
    )
    .unwrap();
    assert_eq!(allow.attention.applied_joints.len(), 4);
    assert_eq!(allow.ik_contact.applied_joints.len(), 2);

    // HTTP demo + evaluate override fields.
    let (app, _dir) = isolated_app("studio-attention-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let (h, b) = http_request(addr, "GET /api/studio/demo HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let demo: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(demo["attention"]["enabled"], true);
    assert_eq!(demo["ik_contact"]["enabled"], false);
    let body = serde_json::json!({
        "revision": 5, "state": state, "timeline_time": 1.8,
        "config_override": cfg, "timeline_duration_s": dur, "timeline_looped": looped,
        "attention_override": att, "ik_override": ik_on
    })
    .to_string();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let ev: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(
        ev["attention"]["applied_joints"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        ev["ik_contact"]["applied_joints"].as_array().unwrap().len(),
        2
    );
    assert!(ev["timings_ms"]["constraints_ms"].as_f64().unwrap() >= 0.0);
}

fn part_config(
    part: &character_studio::parts::PartAsset,
    visible: bool,
    tint: &str,
    mask: bool,
) -> Value {
    serde_json::json!({
        "version": part.revision,
        "visible": visible,
        "tint": tint,
        "wireframe": false,
        "apply_body_mask": mask,
    })
}

#[test]
fn phase_f1_mhclo_part_fit_weights_mask_deformation_and_glb() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig;
    assert!(
        pack.parts.parts.len() >= 2,
        "expected F1 baseline garment + harvested hair pilot"
    );
    assert!(pack.parts.get("harvested_platinum_bob").is_some());
    let part = pack
        .parts
        .get("cc0_elegant_blouse")
        .expect("baseline blouse asset");
    assert_eq!(part.revision, 1);
    assert_eq!(part.license, "CC0");
    assert_eq!(part.basemesh, "hm08");
    assert_eq!(part.mesh.vertex_count, 1810);
    assert_eq!(part.mesh.triangle_count, 3464);
    assert_eq!(part.mesh.render_to_vertex.len(), 2026);
    assert_eq!(part.bindings.len(), 1810);
    assert_eq!(part.delete_verts.len(), 3229);
    assert_eq!(part.masked_triangles.len(), 4016);
    assert_eq!(part.masked_source_faces.len(), 2006);
    assert_eq!(part.weights.len(), 1810);
    assert_eq!(part.weight_diagnostics.unweighted_vertices, 0);
    assert!(part.weight_diagnostics.max_influences <= 7);
    assert!((part.weight_diagnostics.weight_sum_min - 1.0).abs() < 1e-4);
    assert!((part.weight_diagnostics.weight_sum_max - 1.0).abs() < 1e-4);
    for kind in ["diffuse", "normal", "ao"] {
        if part.textures.contains_key(kind) {
            assert!(
                !part
                    .material
                    .missing_textures
                    .iter()
                    .any(|m| m.contains(kind)),
                "present texture {kind} reported missing: {:?}",
                part.material.missing_textures
            );
        } else {
            assert!(
                part.material
                    .missing_textures
                    .iter()
                    .any(|m| m.contains(kind)),
                "missing texture {kind} must be reported explicitly: {:?}",
                part.material.missing_textures
            );
        }
    }
    if part.textures.contains_key("diffuse") {
        assert!(
            part.material.missing_textures.is_empty(),
            "{:?}",
            part.material.missing_textures
        );
    }
    eprintln!(
        "F1_PART LOADED {} verts={} tris={} render={} mappings={} weights max_infl={} mask_tris={} mask_source_faces={} textures={:?}",
        part.part_id,
        part.mesh.vertex_count,
        part.mesh.triangle_count,
        part.mesh.render_to_vertex.len(),
        part.bindings.len(),
        part.weight_diagnostics.max_influences,
        part.masked_triangles.len(),
        part.masked_source_faces.len(),
        part.textures.keys().collect::<Vec<_>>()
    );

    // Body identity and no-part baseline.
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    assert!(base_ev.modular_parts.iter().all(|p| !p.visible));
    assert!(!base_ev.body_mask.apply);
    assert_eq!(base_ev.body_mask.masked_triangle_count, 0);

    let mut equipped = base.clone();
    equipped.parts.insert(
        part.part_id.clone(),
        part_config(part, true, "#E8D8C8", true),
    );
    let ev = evaluate(&pack, &equipped).unwrap();
    assert_eq!(
        ev.positions, base_ev.positions,
        "equipping garment must not alter canonical body geometry"
    );
    assert_eq!(equipped.topology_sha256, pack.topology_sha256);
    assert_eq!(ev.parts_visible, vec!["cc0_elegant_blouse".to_string()]);
    assert_eq!(ev.modular_parts.len(), 3);
    let pe = ev
        .modular_parts
        .iter()
        .find(|p| p.id == "cc0_elegant_blouse")
        .unwrap();
    assert_eq!(pe.id, "cc0_elegant_blouse");
    assert!(pe.visible);
    assert_eq!(pe.positions.len(), part.mesh.render_to_vertex.len() * 3);
    assert_eq!(pe.normals.len(), part.mesh.render_to_vertex.len() * 3);
    assert!(pe.positions.iter().all(|v| v.is_finite()));
    assert!(pe.normals.iter().all(|v| v.is_finite()));
    // MPFB 2.0.18 oracle fitted this derived blouse to the same human_female
    // base shape with bbox canonical (-0.440196..0.442020, -0.087000..0.191978,
    // 0.864542..1.366687 m); our independent Rust fit matches within 1e-5 m.
    assert!(
        (pe.bounds.min[0] - (-0.440196)).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(
        (pe.bounds.max[0] - 0.442020).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(
        (pe.bounds.min[1] - (-0.087000)).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(
        (pe.bounds.max[1] - 0.191978).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(
        (pe.bounds.min[2] - 0.864542).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(
        (pe.bounds.max[2] - 1.366687).abs() < 1e-4,
        "{:?}",
        pe.bounds
    );
    assert!(ev.bounds.max[2] >= pe.bounds.max[2] - 1e-6);
    assert!(ev.body_mask.apply);
    assert_eq!(ev.body_mask.masked_triangle_count, 4016);
    assert_eq!(ev.body_mask.masked_source_face_count, 2006);
    assert_eq!(ev.body_mask.total_body_triangles, 27596);
    assert_eq!(ev.body_mask.masked_triangles.len(), 4016);
    // Conservative mask boundary: covered body triangles must start above the
    // blouse hem so body skin stays continuous under the hem (no see-through
    // mask holes/jagged cutouts below the garment edge).
    let masked_min_z = |e: &Evaluation| -> f32 {
        let mut min_z = f32::INFINITY;
        for &t in &e.body_mask.masked_triangles {
            for k in 0..3 {
                let rv = pack.render.indices[t as usize * 3 + k] as usize;
                let cv = pack.render.render_to_canonical[rv] as usize;
                min_z = min_z.min(e.positions[cv * 3 + 2]);
            }
        }
        min_z
    };
    let hidden_min_z = masked_min_z(&ev);
    assert!(
        hidden_min_z >= pe.bounds.min[2] + 0.01,
        "mask must start above blouse hem: hidden_min_z={hidden_min_z:.4} hem={:.4}",
        pe.bounds.min[2]
    );
    eprintln!(
        "F1_MASK_HEM hidden_min_z={hidden_min_z:.4} hem={:.4} margin={:.4}",
        pe.bounds.min[2],
        hidden_min_z - pe.bounds.min[2]
    );

    // Mask can be disabled without disabling fitting/part diagnostics.
    let mut unmasked = equipped.clone();
    unmasked.parts.insert(
        part.part_id.clone(),
        part_config(part, true, "#E8D8C8", false),
    );
    let ev_unmasked = evaluate(&pack, &unmasked).unwrap();
    assert!(!ev_unmasked.body_mask.apply);
    assert_eq!(ev_unmasked.body_mask.masked_triangle_count, 0);
    let unmasked_blouse = ev_unmasked
        .modular_parts
        .iter()
        .find(|p| p.id == "cc0_elegant_blouse")
        .unwrap();
    assert!(unmasked_blouse.visible);
    assert_eq!(unmasked_blouse.positions, pe.positions);

    // Anatomical coverage sanity from transferred weights: sleeves use the
    // matching side arm chain; blouse does not pull thigh/shin/foot bones.
    let joint_names: Vec<&str> = rig.spec.joints.iter().map(|j| j.name.as_str()).collect();
    let mut right_sleeve = 0usize;
    let mut left_sleeve = 0usize;
    let mut lower_leg_influences = 0usize;
    let mut hip_influences = 0usize;
    for (vi, entries) in part.weights.iter().enumerate() {
        let px = pe.positions[(0..part.mesh.render_to_vertex.len())
            .find(|&r| part.mesh.render_to_vertex[r] as usize == vi)
            .unwrap_or(0)
            * 3];
        let dominant = joint_names[entries[0].0 as usize];
        for (j, _) in entries {
            let jn = joint_names[*j as usize];
            if jn.contains("UpLeg") {
                hip_influences += 1;
            } else if jn.contains("Leg") || jn.contains("Foot") || jn.contains("Toe") {
                lower_leg_influences += 1;
            }
        }
        if px > 0.30 && dominant.contains("Right") {
            right_sleeve += 1;
        }
        if px < -0.30 && dominant.contains("Left") {
            left_sleeve += 1;
        }
    }
    assert!(
        right_sleeve > 20,
        "right sleeve dominant side check {right_sleeve}"
    );
    assert!(
        left_sleeve > 20,
        "left sleeve dominant side check {left_sleeve}"
    );
    assert_eq!(
        lower_leg_influences, 0,
        "blouse should not weight shins/feet/toes"
    );
    assert!(
        hip_influences <= 100,
        "blouse hem UpLeg influences should stay limited ({hip_influences})"
    );

    // Posed and multi-body evaluation.
    let mut body_configs = vec![
        ("human_female", base.clone()),
        (
            "dark_elf_female",
            pack.catalog
                .presets
                .iter()
                .find(|p| p.id == "dark_elf_female")
                .unwrap()
                .state
                .clone(),
        ),
        (
            "human_male",
            pack.catalog
                .presets
                .iter()
                .find(|p| p.id == "human_male")
                .unwrap()
                .state
                .clone(),
        ),
    ];
    let mut tall = base.clone();
    tall.macro_profile.height = 1.0;
    tall.macro_profile.weight = 0.0;
    tall.macro_profile.muscle = 0.0;
    body_configs.push(("tall_slender", tall));
    let mut short = base.clone();
    short.macro_profile.height = 0.0;
    short.macro_profile.weight = 1.0;
    short.macro_profile.muscle = 0.5;
    body_configs.push(("short_stocky", short));
    let pose = |joint: &str, axis: usize, deg: f64| -> Value {
        let mut q = [0.0f64, 0.0, 0.0, 1.0];
        q[axis] = (deg.to_radians() / 2.0).sin();
        q[3] = (deg.to_radians() / 2.0).cos();
        serde_json::json!({"rig_id": rig.spec.rig_id, "pose": {joint: {"rotation": q}}})
    };
    let walk_clip = pack.animations.get("mixamo_walking").unwrap();
    let walk_rig = walk_clip.sample_pose("in_place", 0.25).unwrap();
    let mut static_female_part = pe.positions.clone();
    for (body_name, body_state) in &body_configs {
        for (pose_name, rig_val) in [
            (
                "rest",
                serde_json::json!({"rig_id": rig.spec.rig_id, "pose": {}}),
            ),
            ("shoulder_lift_L", pose("mixamorig:LeftArm", 0, -60.0)),
            ("elbow_bend_L", pose("mixamorig:LeftForeArm", 0, -95.0)),
            ("hip_flex_L", pose("mixamorig:LeftUpLeg", 0, 55.0)),
            ("walk_0.25", walk_rig.to_value()),
        ] {
            let mut st = body_state.clone();
            st.parts.insert(
                part.part_id.clone(),
                part_config(part, true, "#E8D8C8", true),
            );
            st.rig = Some(rig_val);
            let e = evaluate(&pack, &st).unwrap();
            assert!(e.positions.iter().all(|v| v.is_finite()));
            assert_eq!(e.rig.as_ref().unwrap().joints.len(), 66);
            let p = e
                .modular_parts
                .iter()
                .find(|p| p.id == "cc0_elegant_blouse")
                .unwrap();
            assert!(p.visible);
            assert_eq!(p.positions.len(), 2026 * 3);
            assert!(p.positions.iter().all(|v| v.is_finite()));
            assert!(p.normals.iter().all(|v| v.is_finite()));
            assert_eq!(e.body_mask.masked_triangle_count, 4016);
            if *body_name == "human_female" && pose_name == "shoulder_lift_L" {
                let max_move = p
                    .positions
                    .iter()
                    .zip(static_female_part.iter())
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0f32, f32::max);
                assert!(
                    max_move > 0.05,
                    "sleeve should move with shoulder pose {max_move}"
                );
            }
            if pose_name == "rest" {
                let hz = masked_min_z(&e);
                assert!(
                    hz >= p.bounds.min[2] + 0.005,
                    "rest mask hem margin {body_name}: hidden_min_z={hz:.4} hem={:.4}",
                    p.bounds.min[2]
                );
            }
            if *body_name == "human_female" && pose_name == "rest" {
                static_female_part = p.positions.clone();
            }
            eprintln!(
                "F1_EVAL {body_name} {pose_name} parts={} z={:.3}..{:.3} mask={}",
                e.modular_parts.len(),
                p.bounds.min[2],
                p.bounds.max[2],
                e.body_mask.masked_triangle_count
            );
        }
    }

    // GLB export includes body + separate part mesh sharing the skeleton and
    // applies body mask by filtering covered body triangles.
    let mut posed = equipped.clone();
    posed.rig = Some(pose("mixamorig:LeftArm", 0, -60.0));
    let posed_ev = evaluate(&pack, &posed).unwrap();
    let export = export_glb(&pack, &posed, &posed_ev).unwrap();
    assert_eq!(export.report.modular_part_count, 1);
    assert_eq!(export.report.masked_body_triangles, 4016);
    assert_eq!(export.report.body_triangle_count, 27596 - 4016);
    assert_eq!(export.report.triangle_count, 27596 - 4016 + 3464);
    assert_eq!(export.report.material_count, 5);
    assert_eq!(export.report.primitive_count, 5);
    assert_eq!(export.report.skin_joint_count, 66);
    assert!(export.report.part_four_influence_max_error_m < 0.005);
    let parsed = parse_glb(&export.bytes).expect("F1 GLB parses");
    let gltf = &parsed.json;
    assert_eq!(gltf["meshes"].as_array().unwrap().len(), 2);
    assert_eq!(gltf["materials"].as_array().unwrap().len(), 5);
    let nodes = gltf["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 68);
    assert_eq!(nodes[66]["name"], "CharacterMesh");
    assert_eq!(nodes[67]["name"], "Part:cc0_elegant_blouse");
    assert_eq!(nodes[67]["skin"], 0);
    assert_eq!(nodes[67]["mesh"], 1);
    let scene_nodes: Vec<u64> = gltf["scenes"][0]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(scene_nodes, vec![0, 66, 67]);
    let body_prims = gltf["meshes"][0]["primitives"].as_array().unwrap();
    let mut body_tris = 0usize;
    for pr in body_prims {
        let ia = pr["indices"].as_u64().unwrap() as usize;
        let idx = read_index_u16(&parsed, ia);
        assert_eq!(idx.len() % 3, 0);
        body_tris += idx.len() / 3;
    }
    assert_eq!(body_tris, 27596 - 4016);

    let part_prims = gltf["meshes"][1]["primitives"].as_array().unwrap();
    assert_eq!(part_prims.len(), 1);
    let attrs = &part_prims[0]["attributes"];
    let pa_pos = attrs["POSITION"].as_u64().unwrap() as usize;
    let pa_nrm = attrs["NORMAL"].as_u64().unwrap() as usize;
    let pa_uv = attrs["TEXCOORD_0"].as_u64().unwrap() as usize;
    let pa_j = attrs["JOINTS_0"].as_u64().unwrap() as usize;
    let pa_w = attrs["WEIGHTS_0"].as_u64().unwrap() as usize;
    let positions = read_accessor_f32(&parsed, pa_pos).unwrap();
    let normals = read_accessor_f32(&parsed, pa_nrm).unwrap();
    let uvs = read_accessor_f32(&parsed, pa_uv).unwrap();
    let weights = read_accessor_f32(&parsed, pa_w).unwrap();
    assert_eq!(positions.len(), 2026 * 3);
    assert_eq!(normals.len(), 2026 * 3);
    assert_eq!(uvs.len(), 2026 * 2);
    assert_eq!(weights.len(), 2026 * 4);
    assert!(positions.iter().all(|v| v.is_finite()));
    assert!(normals.iter().all(|v| v.is_finite()));
    assert!(uvs.iter().all(|v| v.is_finite()));
    let acc_j = &gltf["accessors"][pa_j];
    let bv_j = &gltf["bufferViews"][acc_j["bufferView"].as_u64().unwrap() as usize];
    let base_j = bv_j["byteOffset"].as_u64().unwrap() as usize
        + acc_j["byteOffset"].as_u64().unwrap_or(0) as usize;
    let mut joints_u16 = Vec::with_capacity(2026 * 4);
    for i in 0..2026 * 4 {
        let p = base_j + i * 2;
        joints_u16.push(u16::from_le_bytes(parsed.bin[p..p + 2].try_into().unwrap()));
    }
    let weighted_idx: std::collections::BTreeSet<usize> = rig
        .spec
        .joints
        .iter()
        .filter(|j| j.weighted)
        .map(|j| j.index)
        .collect();
    for r in 0..2026 {
        let sum: f32 = weights[r * 4..r * 4 + 4].iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-4,
            "part GLB vertex {r} weight sum {sum}"
        );
        for slot in 0..4 {
            let w = weights[r * 4 + slot];
            let j = joints_u16[r * 4 + slot] as usize;
            assert!(j < 66 && w >= 0.0);
            if w > 0.0 {
                assert!(weighted_idx.contains(&j));
            }
        }
    }
    let pidx = read_index_u16(&parsed, part_prims[0]["indices"].as_u64().unwrap() as usize);
    assert_eq!(pidx.len(), 3464 * 3);
    assert!(pidx.iter().all(|&i| (i as usize) < 2026));

    // Skinned GLB part positions match Rust evaluated part positions.
    let skin = &gltf["skins"][0];
    let ibm_raw = read_accessor_f32(
        &parsed,
        skin["inverseBindMatrices"].as_u64().unwrap() as usize,
    )
    .unwrap();
    let ibms: Vec<glam::DMat4> = (0..66)
        .map(|i| {
            let mut cols = [0.0_f64; 16];
            for k in 0..16 {
                cols[k] = ibm_raw[i * 16 + k] as f64;
            }
            glam::DMat4::from_cols_array(&cols)
        })
        .collect();
    let worlds = glb_skin_worlds(&parsed);
    let skin_mats: Vec<glam::DMat4> = (0..66).map(|i| worlds[i] * ibms[i]).collect();
    let eval_part = posed_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "cc0_elegant_blouse")
        .unwrap();
    let mut max_err = 0.0_f64;
    for r in 0..2026 {
        let p = glam::DVec3::new(
            positions[r * 3] as f64,
            positions[r * 3 + 1] as f64,
            positions[r * 3 + 2] as f64,
        );
        let mut skinned = glam::DVec3::ZERO;
        for slot in 0..4 {
            let w = weights[r * 4 + slot] as f64;
            let j = joints_u16[r * 4 + slot] as usize;
            skinned += skin_mats[j].transform_point3(p) * w;
        }
        let expected_c = glam::DVec3::new(
            eval_part.positions[r * 3] as f64,
            eval_part.positions[r * 3 + 1] as f64,
            eval_part.positions[r * 3 + 2] as f64,
        );
        let expected_g = character_studio::rig::canonical_to_gltf(expected_c);
        max_err = max_err.max((skinned - expected_g).length());
    }
    assert!(
        max_err < 0.005,
        "F1 part GLB skin reconstruction error {max_err}"
    );
    eprintln!(
        "F1_GLB parts={} body_tris={} masked_body_tris={} part_tris=3464 max_err={max_err:.6} four_err={:.6}",
        export.report.modular_part_count,
        export.report.body_triangle_count,
        export.report.masked_body_triangles,
        export.report.part_four_influence_max_error_m
    );

    // State validation rejects unknown parts and bad metadata.
    let mut bad = base.clone();
    bad.parts
        .insert("no_such_part".to_string(), serde_json::json!(true));
    assert!(evaluate(&pack, &bad).is_err());
    let mut bad = base.clone();
    bad.parts.insert(
        part.part_id.clone(),
        serde_json::json!({"version": 99, "visible": true, "tint": "#FFFFFF"}),
    );
    assert!(evaluate(&pack, &bad).is_err());
    let mut bad = base.clone();
    bad.parts.insert(
        part.part_id.clone(),
        serde_json::json!({"version": 1, "visible": true, "tint": "red"}),
    );
    assert!(evaluate(&pack, &bad).is_err());
    let mut bad = base.clone();
    bad.parts
        .insert(part.part_id.clone(), serde_json::json!(true));
    assert!(evaluate(&pack, &bad).is_err());
}

#[test]
fn phase_f1_part_library_rejects_invalid_assets_explicitly() {
    let Some(pack) = load_pack() else { return };
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/parts/cc0_elegant_blouse");
    let tmp_root = std::env::temp_dir().join(format!("cs-f1-part-invalid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    let write_copy = |case: &str,
                      manifest_edit: Option<&dyn Fn(&mut Value)>,
                      mhclo_edit: Option<&dyn Fn(String) -> String>,
                      mhmat_edit: Option<&dyn Fn(String) -> String>|
     -> PathBuf {
        let root = tmp_root.join(case);
        let dir = root.join("cc0_elegant_blouse");
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "cc0_elegant_blouse.obj",
            "cc0_elegant_blouse.mhclo",
            "cc0_elegant_blouse.mhmat",
            "part.json",
        ] {
            std::fs::copy(src.join(f), dir.join(f)).unwrap();
        }
        if let Some(edit) = manifest_edit {
            let path = dir.join("part.json");
            let mut v: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            edit(&mut v);
            std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        }
        if let Some(edit) = mhclo_edit {
            let path = dir.join("cc0_elegant_blouse.mhclo");
            let text = edit(std::fs::read_to_string(&path).unwrap());
            std::fs::write(&path, text).unwrap();
        }
        if let Some(edit) = mhmat_edit {
            let path = dir.join("cc0_elegant_blouse.mhmat");
            let text = edit(std::fs::read_to_string(&path).unwrap());
            std::fs::write(&path, text).unwrap();
        }
        root
    };
    let load = |root: &PathBuf| {
        character_studio::parts::PartLibrary::load(
            &pack.rig,
            pack.base_positions.len(),
            &pack.source_faces,
            &pack.groups,
            &pack.render,
            &pack.asset_pack,
            &pack.topology_sha256,
            root,
        )
    };
    // Untouched copy loads.
    let ok_root = write_copy("valid", None, None, None);
    let ok = load(&ok_root).unwrap();
    assert_eq!(ok.parts.len(), 1);
    assert_eq!(ok.parts[0].weight_diagnostics.unweighted_vertices, 0);

    // Unknown/missing license is rejected, never assumed CC0.
    let root = write_copy(
        "bad_license",
        Some(&|v| v["license"] = serde_json::json!("CC-BY-UNKNOWN")),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("unknown license must fail")
        .to_string();
    assert!(err.contains("license") || err.contains("License"), "{err}");
    let root = write_copy(
        "missing_license",
        Some(&|v| {
            v.as_object_mut().unwrap().remove("license");
        }),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("missing license must fail")
        .to_string();
    assert!(err.contains("license"), "{err}");
    // Manifest/MHCLO license disagreement.
    let root = write_copy(
        "license_mismatch",
        Some(&|v| v["license"] = serde_json::json!("CC-BY")),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("license mismatch must fail")
        .to_string();
    assert!(err.contains("disagrees"), "{err}");
    // Unrecognized MHCLO license comment.
    let root = write_copy(
        "mhclo_bad_license",
        Some(&|v| v["license"] = serde_json::json!("CC-BY-4.0")),
        Some(&|t| t.replace("# license CC0", "# license PROPRIETARY-ALL-RIGHTS")),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("unrecognized MHCLO license must fail")
        .to_string();
    assert!(
        err.contains("unrecognized") || err.contains("license"),
        "{err}"
    );
    // MHCLO claims CC-BY but manifest CC0.
    let root = write_copy(
        "mhclo_claim_ccby",
        None,
        Some(&|t| t.replace("# license CC0", "# license CC-BY-4.0")),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("mhclo claim mismatch must fail")
        .to_string();
    assert!(err.contains("disagrees"), "{err}");

    // Path traversal / absolute paths / bad extension.
    let root = write_copy(
        "mhclo_traversal",
        Some(&|v| v["mhclo"] = serde_json::json!("../cc0_elegant_blouse.mhclo")),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("manifest traversal must fail")
        .to_string();
    assert!(
        err.contains("traversal") || err.contains("relative"),
        "{err}"
    );
    let root = write_copy(
        "obj_traversal",
        None,
        Some(&|t| {
            t.replace(
                "obj_file cc0_elegant_blouse.obj",
                "obj_file ../cc0_elegant_blouse.obj",
            )
        }),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("MHCLO obj traversal must fail")
        .to_string();
    assert!(
        err.contains("traversal") || err.contains("relative"),
        "{err}"
    );
    let root = write_copy(
        "bad_ext",
        Some(&|v| v["mhclo"] = serde_json::json!("cc0_elegant_blouse.obj")),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("bad extension must fail")
        .to_string();
    assert!(err.contains("extension"), "{err}");
    let root = write_copy(
        "bad_id",
        Some(&|v| v["part_id"] = serde_json::json!("../escape")),
        None,
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("bad part_id must fail")
        .to_string();
    assert!(err.contains("invalid part_id"), "{err}");

    // Basemesh and mapping strict bounds.
    let root = write_copy(
        "bad_basemesh",
        None,
        Some(&|t| t.replace("basemesh hm08", "basemesh hm07")),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("basemesh mismatch must fail")
        .to_string();
    assert!(err.contains("basemesh"), "{err}");
    let root = write_copy(
        "bad_weight_sum",
        None,
        Some(&|t| {
            let mut lines: Vec<String> = t.lines().map(str::to_string).collect();
            let i = lines
                .iter()
                .position(|l| l.starts_with("17193 17764 17063 "))
                .unwrap();
            let mut words: Vec<String> = lines[i].split_whitespace().map(str::to_string).collect();
            words[3] = "9.0".to_string();
            lines[i] = words.join(" ");
            lines.join("\n") + "\n"
        }),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("bad weight sum must fail")
        .to_string();
    assert!(err.contains("sum"), "{err}");
    let root = write_copy(
        "bad_index",
        None,
        Some(&|t| {
            let mut lines: Vec<String> = t.lines().map(str::to_string).collect();
            let i = lines
                .iter()
                .position(|l| l.starts_with("17193 17764 17063 "))
                .unwrap();
            let mut words: Vec<String> = lines[i].split_whitespace().map(str::to_string).collect();
            words[0] = "999999".to_string();
            lines[i] = words.join(" ");
            lines.join("\n") + "\n"
        }),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("out of range base index must fail")
        .to_string();
    assert!(err.contains("out of range"), "{err}");
    let root = write_copy(
        "unknown_key",
        None,
        Some(&|t| t.replace("basemesh hm08", "frobnicate 1\nbasemesh hm08")),
        None,
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("unknown MHCLO key must fail")
        .to_string();
    assert!(err.contains("unsupported MHCLO key"), "{err}");
    let root = write_copy("bad_mapping_count", None, None, None);
    // Extra mapping row not present in OBJ must fail count equality.
    {
        let path = root.join("cc0_elegant_blouse/cc0_elegant_blouse.mhclo");
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.replace(
            "verts 0\n",
            "verts 0\n17193 17764 17063 0.09480 0.50568 0.39952 0.01575 0.04970 0.03557\n",
        );
        std::fs::write(&path, text).unwrap();
    }
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("mapping count mismatch must fail")
        .to_string();
    assert!(err.contains("does not match OBJ vertex count"), "{err}");

    // Missing optional texture file is an explicit warning; path traversal
    // in a texture reference is rejected as invalid part data.
    let root = write_copy(
        "missing_texture",
        None,
        None,
        Some(&|t| {
            t.replace(
                "diffuseTexture female_elegantsuit01_diffuse.png",
                "diffuseTexture missing_diffuse.png",
            )
        }),
    );
    let lib = load(&root).expect("missing optional texture should load with warning");
    let part = &lib.parts[0];
    assert!(!part.textures.contains_key("diffuse"));
    assert!(
        part.material
            .missing_textures
            .iter()
            .any(|m| m.contains("diffuse") && m.contains("missing_diffuse.png")),
        "{:?}",
        part.material.missing_textures
    );
    assert!(
        lib.warnings.iter().any(|w| w.contains("diffuse")),
        "{:?}",
        lib.warnings
    );
    let root = write_copy(
        "unsafe_texture_path",
        None,
        None,
        Some(&|t| {
            t.replace(
                "diffuseTexture female_elegantsuit01_diffuse.png",
                "diffuseTexture ../nope.png",
            )
        }),
    );
    let err = load(&root)
        .err()
        .map(|e| format!("{e:#}"))
        .expect("unsafe texture path must fail")
        .to_string();
    assert!(
        err.contains("traversal") || err.contains("invalid diffuse texture path"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&tmp_root);
}

#[test]
fn phase_f1_http_parts_textures_bind_playback_evaluate_and_glb() {
    if !mpfb_available() {
        eprintln!("MPFB 2.0.18 data unavailable; skipping F1 HTTP test");
        return;
    }
    let (app, _anim_dir) = isolated_app("phase-f1-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });

    let (h, b) = http_request(addr, "GET /api/parts HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let lib: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(lib["schema_version"], 1);
    assert_eq!(lib["parts"].as_array().unwrap().len(), 26);
    let short = lib["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["part_id"] == "short_swept")
        .unwrap();
    assert_eq!(short["mesh"]["render_vertex_count"], 500);
    assert_eq!(
        short["material"]["textures"]["diffuse"]["url"],
        "/api/parts/short_swept/texture/diffuse"
    );
    let p = lib["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["part_id"] == "cc0_elegant_blouse")
        .unwrap();
    assert_eq!(p["part_id"], "cc0_elegant_blouse");
    assert_eq!(p["commercial_status"], "experimental");
    assert_eq!(p["asset_pack"], "hm08-mpfb2.0.18-8e761e6624b8");
    assert_eq!(
        p["topology_sha256"],
        "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087"
    );
    assert_eq!(p["license"], "CC0");
    assert_eq!(p["basemesh"], "hm08");
    assert_eq!(p["mesh"]["vertex_count"], 1810);
    assert_eq!(p["mesh"]["triangle_count"], 3464);
    assert_eq!(p["mesh"]["render_vertex_count"], 2026);
    assert_eq!(p["mesh"]["indices"].as_array().unwrap().len(), 3464 * 3);
    assert_eq!(p["mesh"]["uvs"].as_array().unwrap().len(), 2026 * 2);
    assert_eq!(p["fit"]["mapping_count"], 1810);
    assert_eq!(p["weights"].as_array().unwrap().len(), 1810);
    assert_eq!(p["weight_diagnostics"]["unweighted_vertices"], 0);
    assert!(p["weight_diagnostics"]["max_influences"].as_u64().unwrap() <= 7);
    assert_eq!(p["mask"]["masked_triangle_count"], 4016);
    assert_eq!(p["mask"]["masked_source_face_count"], 2006);
    assert_eq!(p["mask"]["delete_vert_count"], 3229);

    let (h, b) = http_request(
        addr,
        "GET /api/parts/cc0_elegant_blouse HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let detail: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(detail["part_id"], "cc0_elegant_blouse");
    assert_eq!(detail["license_declared"], "CC0");
    assert_eq!(detail["source_asset"], "female_elegantsuit01");

    let diffuse_present = p["material"]["textures"].get("diffuse").is_some();
    if diffuse_present {
        assert!(
            p["material"]["missing_textures"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let (h, body) = http_request_bytes(
            addr,
            "GET /api/parts/cc0_elegant_blouse/texture/diffuse HTTP/1.1\r\nHost: x\r\n\r\n",
        );
        assert!(h.starts_with("HTTP/1.1 200"), "{h}");
        assert!(
            h.to_ascii_lowercase().contains("content-type: image/png"),
            "{h}"
        );
        assert!(
            h.to_ascii_lowercase().contains("cache-control: no-store"),
            "{h}"
        );
        assert!(body.len() > 8);
        assert_eq!(&body[..8], b"\x89PNG\r\n\x1a\n");
    } else {
        assert!(
            !p["material"]["missing_textures"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let (h, _) = http_request(
            addr,
            "GET /api/parts/cc0_elegant_blouse/texture/diffuse HTTP/1.1\r\nHost: x\r\n\r\n",
        );
        assert!(h.starts_with("HTTP/1.1 404"), "{h}");
    }
    let (h, b) = http_request(
        addr,
        "GET /api/parts/cc0_elegant_blouse/texture/bogus HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 404"), "{h}\n{b}");
    let (h, b) = http_request(addr, "GET /api/parts/nope HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 404"), "{h}\n{b}");
    let (h, _) = http_request(
        addr,
        "POST /api/parts HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(h.starts_with("HTTP/1.1 405"), "{h}");

    let rig = &pack_for_http().rig;
    let mut state = CharacterState::human_female(
        "hm08-mpfb2.0.18-8e761e6624b8",
        "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087",
    );
    state.parts.insert(
        "cc0_elegant_blouse".to_string(),
        serde_json::json!({
            "version": 1,
            "visible": true,
            "tint": "#D0C0A8",
            "wireframe": false,
            "apply_body_mask": true,
        }),
    );
    let eval_body =
        serde_json::to_string(&serde_json::json!({"revision": 12, "state": state})).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            eval_body.len(),
            eval_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let ev: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(ev["revision"], 12);
    assert_eq!(ev["positions"].as_array().unwrap().len(), 19158 * 3);
    assert_eq!(ev["modular_parts"].as_array().unwrap().len(), 3);
    let mp = ev["modular_parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "cc0_elegant_blouse")
        .unwrap();
    assert_eq!(mp["id"], "cc0_elegant_blouse");
    assert_eq!(mp["visible"], true);
    assert_eq!(mp["positions"].as_array().unwrap().len(), 2026 * 3);
    assert_eq!(mp["normals"].as_array().unwrap().len(), 2026 * 3);
    assert_eq!(ev["body_mask"]["apply"], true);
    assert_eq!(ev["body_mask"]["masked_triangle_count"], 4016);
    assert_eq!(
        ev["body_mask"]["masked_triangles"]
            .as_array()
            .unwrap()
            .len(),
        4016
    );
    assert_eq!(ev["body_mask"]["total_body_triangles"], 27596);
    assert!(ev["topology_sha256"].is_null() || ev["topology_sha256"].is_string());

    // Invalid part state rejected without substituting.
    let mut bad_state = state.clone();
    bad_state.parts.insert(
        "cc0_elegant_blouse".to_string(),
        serde_json::json!({"version": 1, "visible": true, "tint": "not-a-color"}),
    );
    let bad_body =
        serde_json::to_string(&serde_json::json!({"revision": 13, "state": bad_state})).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/evaluate HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            addr.port(),
            bad_body.len(),
            bad_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}\n{b}");
    assert!(b.contains("tint"), "{b}");

    // Playback bind carries fitted part rest positions for local garment LBS.
    let bind_body =
        serde_json::to_string(&serde_json::json!({"revision": 14, "state": state})).unwrap();
    let (h, bytes) = http_request_bytes(
        addr,
        format!(
            "POST /api/rig/playback-bind HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bind_body.len(),
            bind_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.contains("X-Character-Studio-Bind: playback-bind-v1"),
        "{h}"
    );
    assert!(bytes.len() > 8);
    let meta_len = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let bind_meta: Value = serde_json::from_slice(&bytes[4..4 + meta_len]).unwrap();
    assert_eq!(bind_meta["format"], "playback-bind-v1");
    assert_eq!(bind_meta["skinned_vertex_count"], 19158);
    assert_eq!(bind_meta["base_positions_float_count"], 19158 * 3);
    let bind_parts = bind_meta["parts"].as_array().unwrap();
    assert_eq!(bind_parts.len(), 3);
    let find_bind = |id: &str| bind_parts.iter().find(|m| m["part_id"] == id).unwrap();
    let blouse_bind = find_bind("cc0_elegant_blouse");
    let gemini_bind = find_bind("harvested_gemini_bob");
    let hair_bind = find_bind("harvested_platinum_bob");
    assert_eq!(blouse_bind["vertex_count"], 1810);
    assert_eq!(blouse_bind["base_positions_float_count"], 1810 * 3);
    assert_eq!(gemini_bind["vertex_count"], 5046);
    assert_eq!(gemini_bind["base_positions_float_count"], 5046 * 3);
    assert_eq!(hair_bind["vertex_count"], 11007);
    assert_eq!(hair_bind["base_positions_float_count"], 11007 * 3);
    let base_off = 4 + ((meta_len + 3) & !3);
    let part_rel_off = blouse_bind["data_byte_offset"].as_u64().unwrap() as usize;
    let gemini_rel_off = gemini_bind["data_byte_offset"].as_u64().unwrap() as usize;
    let hair_rel_off = hair_bind["data_byte_offset"].as_u64().unwrap() as usize;
    assert_eq!(part_rel_off, 19158 * 3 * 4);
    assert_eq!(gemini_rel_off, part_rel_off + 1810 * 3 * 4);
    assert_eq!(hair_rel_off, gemini_rel_off + 5046 * 3 * 4);
    let body_off = base_off + part_rel_off;
    assert_eq!(bytes.len(), body_off + (1810 + 5046 + 11007) * 3 * 4);
    let part_rest_f32: Vec<f32> = bytes[body_off..]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    let part_rest: Vec<f32> = part_rest_f32.to_vec();
    let rtv: Vec<usize> = p["mesh"]["render_to_vertex"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as usize)
        .collect();
    let ev_pos: Vec<f32> = mp["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    assert_eq!(ev_pos.len(), rtv.len() * 3);
    let mut max_rest_diff = 0.0f32;
    for (r, &vi) in rtv.iter().enumerate() {
        for k in 0..3 {
            max_rest_diff = max_rest_diff.max((part_rest[vi * 3 + k] - ev_pos[r * 3 + k]).abs());
        }
    }
    assert!(
        max_rest_diff < 1e-7,
        "bind/evaluate rest parity {max_rest_diff}"
    );
    eprintln!("F1_HTTP bind part rest parity max_diff={max_rest_diff}");

    // GLB export via HTTP includes separate skinned garment and masked body.
    let state_body = serde_json::to_string(&state).unwrap();
    let (h, glb_bytes) = http_request_bytes(
        addr,
        format!(
            "POST /api/export?format=glb HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            state_body.len(),
            state_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.to_ascii_lowercase()
            .contains("content-type: model/gltf-binary"),
        "{h}"
    );
    assert!(
        h.contains("attachment; filename=\"human_female.glb\""),
        "{h}"
    );
    assert!(
        h.contains("X-Character-Studio-Modular-Part-Count: 1"),
        "{h}"
    );
    assert!(
        h.contains("X-Character-Studio-Part-Four-Influence-Max-Error-M:"),
        "{h}"
    );
    let parsed = parse_glb(&glb_bytes).unwrap();
    assert_eq!(parsed.json["meshes"].as_array().unwrap().len(), 2);
    assert_eq!(parsed.json["materials"].as_array().unwrap().len(), 5);
    let nodes = parsed.json["nodes"].as_array().unwrap();
    assert!(nodes.iter().any(|n| n["name"] == "Part:cc0_elegant_blouse"));
    let part_node = nodes
        .iter()
        .find(|n| n["name"] == "Part:cc0_elegant_blouse")
        .unwrap();
    assert_eq!(part_node["skin"], 0);
    let body_prims = parsed.json["meshes"][0]["primitives"].as_array().unwrap();
    let mut body_tris = 0usize;
    for pr in body_prims {
        let idx = read_index_u16(&parsed, pr["indices"].as_u64().unwrap() as usize);
        body_tris += idx.len() / 3;
    }
    assert_eq!(body_tris, 27596 - 4016);
    let part_prims = parsed.json["meshes"][1]["primitives"].as_array().unwrap();
    let pidx = read_index_u16(&parsed, part_prims[0]["indices"].as_u64().unwrap() as usize);
    assert_eq!(pidx.len(), 3464 * 3);
    let material = &parsed.json["materials"][4];
    assert_eq!(material["name"], "part_cc0_elegant_blouse");
    // Tint is expressed in the part material's baseColorFactor (sRGB -> linear).
    let factor = material["pbrMetallicRoughness"]["baseColorFactor"]
        .as_array()
        .unwrap();
    assert!(factor[0].as_f64().unwrap() > factor[2].as_f64().unwrap());
    let _ = rig;
    eprintln!(
        "F1_HTTP_GLB bytes={} body_tris={} part_tris={}",
        glb_bytes.len(),
        body_tris,
        pidx.len() / 3
    );
}

#[test]
fn phase_f1_followup_topology_slots_status_paths_and_optional_parts() {
    let Some(pack) = load_pack() else { return };
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/parts/cc0_elegant_blouse");
    let tmp_root =
        std::env::temp_dir().join(format!("cs-f1-followup-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    let write_copy = |case: &str,
                      part_id: &str,
                      manifest_edit: Option<&dyn Fn(&mut Value)>,
                      mhclo_edit: Option<&dyn Fn(String) -> String>,
                      mhmat_edit: Option<&dyn Fn(String) -> String>|
     -> PathBuf {
        let root = tmp_root.join(case);
        let dir = root.join(part_id);
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "cc0_elegant_blouse.obj",
            "cc0_elegant_blouse.mhclo",
            "cc0_elegant_blouse.mhmat",
            "part.json",
        ] {
            std::fs::copy(src.join(f), dir.join(f)).unwrap();
        }
        {
            let path = dir.join("part.json");
            let mut v: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            v["part_id"] = serde_json::json!(part_id);
            if let Some(edit) = manifest_edit {
                edit(&mut v);
            }
            std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        }
        if let Some(edit) = mhclo_edit {
            let path = dir.join("cc0_elegant_blouse.mhclo");
            let text = edit(std::fs::read_to_string(&path).unwrap());
            std::fs::write(&path, text).unwrap();
        }
        if let Some(edit) = mhmat_edit {
            let path = dir.join("cc0_elegant_blouse.mhmat");
            let text = edit(std::fs::read_to_string(&path).unwrap());
            std::fs::write(&path, text).unwrap();
        }
        root
    };
    let strict_load = |root: &PathBuf| {
        character_studio::parts::PartLibrary::load(
            &pack.rig,
            pack.base_positions.len(),
            &pack.source_faces,
            &pack.groups,
            &pack.render,
            &pack.asset_pack,
            &pack.topology_sha256,
            root,
        )
    };
    let optional_load = |root: &PathBuf| {
        character_studio::parts::PartLibrary::load_optional(
            &pack.rig,
            pack.base_positions.len(),
            &pack.source_faces,
            &pack.groups,
            &pack.render,
            &pack.asset_pack,
            &pack.topology_sha256,
            root,
        )
    };
    let expect_err = |root: &PathBuf, msg: &str| -> String {
        let err = strict_load(root)
            .err()
            .map(|e| format!("{e:#}"))
            .unwrap_or_else(|| panic!("expected error containing '{msg}'"))
            .to_string();
        assert!(err.contains(msg), "error '{err}' did not contain '{msg}'");
        err
    };

    write_copy(
        "missing_topology",
        "p_missing_topo",
        Some(&|v| {
            v.as_object_mut().unwrap().remove("topology_sha256");
        }),
        None,
        None,
    );
    expect_err(&tmp_root.join("missing_topology"), "topology_sha256");
    write_copy(
        "wrong_topology",
        "p_wrong_topo",
        Some(&|v| v["topology_sha256"] = serde_json::json!("0".repeat(64))),
        None,
        None,
    );
    expect_err(
        &tmp_root.join("wrong_topology"),
        "does not match canonical topology",
    );
    write_copy(
        "wrong_pack",
        "p_wrong_pack",
        Some(&|v| v["asset_pack"] = serde_json::json!("hm08-mpfb2.0.18-000000000000")),
        None,
        None,
    );
    expect_err(
        &tmp_root.join("wrong_pack"),
        "does not match canonical asset pack",
    );
    write_copy(
        "missing_status",
        "p_missing_status",
        Some(&|v| {
            v.as_object_mut().unwrap().remove("commercial_status");
        }),
        None,
        None,
    );
    expect_err(&tmp_root.join("missing_status"), "commercial_status");
    write_copy(
        "bad_status",
        "p_bad_status",
        Some(&|v| v["commercial_status"] = serde_json::json!("maybe")),
        None,
        None,
    );
    expect_err(
        &tmp_root.join("bad_status"),
        "unsupported commercial_status",
    );
    let root = write_copy(
        "local_license_claimed_approved",
        "p_local_approved",
        Some(&|v| {
            v["commercial_status"] = serde_json::json!("commercial_approved");
            v["license"] = serde_json::json!("LOCAL-EVALUATION-ONLY");
        }),
        Some(&|t| t.replace("# license CC0", "# license LOCAL-EVALUATION-ONLY")),
        None,
    );
    expect_err(&root, "LOCAL-EVALUATION-ONLY");
    write_copy(
        "empty_slots",
        "p_empty_slots",
        Some(&|v| v["slots"] = serde_json::json!([])),
        None,
        None,
    );
    expect_err(&tmp_root.join("empty_slots"), "slots");
    write_copy(
        "unknown_slot",
        "p_unknown_slot",
        Some(&|v| v["slots"] = serde_json::json!(["torso", "weapon"])),
        None,
        None,
    );
    expect_err(&tmp_root.join("unknown_slot"), "unsupported part slot");
    write_copy(
        "duplicate_slot",
        "p_duplicate_slot",
        Some(&|v| v["slots"] = serde_json::json!(["torso", "torso"])),
        None,
        None,
    );
    expect_err(&tmp_root.join("duplicate_slot"), "duplicate part slot");
    write_copy(
        "bad_rigid_joint",
        "p_bad_rigid_joint",
        Some(&|v| v["rigid_joint"] = serde_json::json!("mixamorig:HeadTop_End")),
        None,
        None,
    );
    expect_err(&tmp_root.join("bad_rigid_joint"), "rigid_joint");
    write_copy(
        "unknown_rigid_joint",
        "p_unknown_rigid_joint",
        Some(&|v| v["rigid_joint"] = serde_json::json!("mixamorig:NoSuchBone")),
        None,
        None,
    );
    expect_err(&tmp_root.join("unknown_rigid_joint"), "rigid_joint");

    // Missing optional sidecar is a note/warning; unsafe sidecar path is rejected.
    let root = write_copy(
        "missing_sidecar",
        "p_missing_sidecar",
        None,
        Some(&|t| {
            t.replace(
                "basemesh hm08",
                "vertexboneweights_file missing_optional.mhw\nbasemesh hm08",
            )
        }),
        None,
    );
    let lib = strict_load(&root).expect("missing optional sidecar should not fail load");
    assert!(
        lib.parts[0]
            .notes
            .iter()
            .any(|n| n.contains("optional weight sidecar") && n.contains("missing_optional.mhw")),
        "{:?}",
        lib.parts[0].notes
    );
    let root = write_copy(
        "unsafe_sidecar",
        "p_unsafe_sidecar",
        None,
        Some(&|t| {
            t.replace(
                "basemesh hm08",
                "vertexboneweights_file ../escape.mhw\nbasemesh hm08",
            )
        }),
        None,
    );
    expect_err(&root, "invalid optional weight sidecar path");

    // Optional texture path that is a symlink escaping the part directory is rejected.
    #[cfg(unix)]
    {
        let root = write_copy("symlink_texture", "p_symlink_texture", None, None, None);
        let part_dir = root.join("p_symlink_texture");
        let outside = tmp_root.join("outside.png");
        std::fs::write(&outside, b"not a real png but outside the part directory").unwrap();
        std::os::unix::fs::symlink(&outside, part_dir.join("escape.png")).unwrap();
        let path = part_dir.join("cc0_elegant_blouse.mhmat");
        let text = std::fs::read_to_string(&path).unwrap().replace(
            "diffuseTexture female_elegantsuit01_diffuse.png",
            "diffuseTexture escape.png",
        );
        std::fs::write(&path, text).unwrap();
        expect_err(&root, "escapes asset directory");
    }

    // Optional/relaxed library loader skips a malformed optional part with an
    // explicit warning while keeping valid parts; strict loader still errors.
    let mixed_root = tmp_root.join("optional_mixed");
    {
        let good_dir = mixed_root.join("good_part");
        let bad_dir = mixed_root.join("bad_part");
        std::fs::create_dir_all(&good_dir).unwrap();
        std::fs::create_dir_all(&bad_dir).unwrap();
        for f in [
            "cc0_elegant_blouse.obj",
            "cc0_elegant_blouse.mhclo",
            "cc0_elegant_blouse.mhmat",
            "part.json",
        ] {
            std::fs::copy(src.join(f), good_dir.join(f)).unwrap();
        }
        let good_manifest = good_dir.join("part.json");
        let mut v: Value =
            serde_json::from_str(&std::fs::read_to_string(&good_manifest).unwrap()).unwrap();
        v["part_id"] = serde_json::json!("good_part");
        std::fs::write(&good_manifest, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        std::fs::write(bad_dir.join("part.json"), b"{\"schema_version\": 999}\n").unwrap();
    }
    assert!(strict_load(&mixed_root).is_err());
    let lib = optional_load(&mixed_root).expect("optional loader should tolerate bad part");
    assert_eq!(lib.parts.len(), 1);
    assert_eq!(lib.parts[0].part_id, "good_part");
    assert!(
        lib.warnings
            .iter()
            .any(|w| w.contains("skipped invalid optional part") && w.contains("bad_part")),
        "{:?}",
        lib.warnings
    );
    let _ = std::fs::remove_dir_all(&tmp_root);
}

#[test]
fn phase_f1_followup_multipart_masks_rigid_bind_and_glb_materials() {
    let Some(pack) = load_pack() else { return };
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/parts/cc0_elegant_blouse");
    let orig = pack.parts.get("cc0_elegant_blouse").unwrap();

    // Pick a body source face outside the blouse mask for a disjoint second mask.
    let body_group_id = pack.groups.iter().position(|g| g == "body").unwrap() as u32;
    let disjoint_face = pack
        .source_faces
        .iter()
        .find(|f| {
            f.group_id == body_group_id
                && !f
                    .corners
                    .iter()
                    .all(|c| orig.delete_verts.contains(&c.vertex))
        })
        .unwrap();
    let disjoint_verts: Vec<u32> = disjoint_face.corners.iter().map(|c| c.vertex).collect();

    let tmp_root =
        std::env::temp_dir().join(format!("cs-f1-followup-multi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    let copy_part = |part_id: &str,
                     slots: &[&str],
                     rigid_joint: Option<&str>,
                     delete_override: Option<&[u32]>,
                     mhmat_edit: Option<&dyn Fn(String) -> String>|
     -> PathBuf {
        let dir = tmp_root.join(part_id);
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "cc0_elegant_blouse.obj",
            "cc0_elegant_blouse.mhclo",
            "cc0_elegant_blouse.mhmat",
            "part.json",
        ] {
            std::fs::copy(src.join(f), dir.join(f)).unwrap();
        }
        let manifest_path = dir.join("part.json");
        let mut v: Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
        v["part_id"] = serde_json::json!(part_id);
        v["slots"] = serde_json::json!(slots);
        if let Some(j) = rigid_joint {
            v["rigid_joint"] = serde_json::json!(j);
        }
        std::fs::write(&manifest_path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        if let Some(dels) = delete_override {
            let p = dir.join("cc0_elegant_blouse.mhclo");
            let text = std::fs::read_to_string(&p).unwrap();
            let head = text.split("\ndelete_verts\n").next().unwrap();
            let mut out = String::from(head);
            out.push_str("\ndelete_verts\n");
            for (i, vert) in dels.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(&vert.to_string());
            }
            out.push('\n');
            std::fs::write(&p, out).unwrap();
        }
        if let Some(edit) = mhmat_edit {
            let p = dir.join("cc0_elegant_blouse.mhmat");
            let text = edit(std::fs::read_to_string(&p).unwrap());
            std::fs::write(&p, text).unwrap();
        }
        dir
    };
    copy_part("part_a", &["torso"], None, None, None);
    let _part_b_dir = copy_part("part_b", &["legs"], None, Some(&disjoint_verts), None);
    copy_part("part_c", &["torso"], None, Some(&disjoint_verts), None);
    let rigid_dir = copy_part(
        "rigid_hair_test",
        &["hair"],
        Some("mixamorig:Head"),
        None,
        None,
    );
    let _opacity_dir = copy_part(
        "opacity_part",
        &["accessory"],
        None,
        Some(&disjoint_verts),
        Some(&|t| {
            t.replace("opacity 1.0", "opacity 0.65")
                .replace("backfaceCull True", "backfaceCull False")
        }),
    );

    let lib = character_studio::parts::PartLibrary::load(
        &pack.rig,
        pack.base_positions.len(),
        &pack.source_faces,
        &pack.groups,
        &pack.render,
        &pack.asset_pack,
        &pack.topology_sha256,
        &tmp_root,
    )
    .unwrap();
    assert_eq!(lib.parts.len(), 5);
    let part_a = lib.get("part_a").unwrap();
    let part_b = lib.get("part_b").unwrap();
    assert!(!part_b.masked_triangles.is_empty());
    assert!(!part_b.masked_source_faces.is_empty());
    assert_eq!(part_a.slots, vec!["torso".to_string()]);
    assert!(
        part_b
            .masked_triangles
            .iter()
            .all(|t| !part_a.masked_triangles.contains(t))
    );

    let visible_cfg = serde_json::json!({
        "version": 1,
        "visible": true,
        "tint": "#FFFFFF",
        "wireframe": false,
        "apply_body_mask": true,
    });
    // Slot conflict: two visible parts claiming torso.
    let mut conflict = std::collections::BTreeMap::new();
    conflict.insert("part_a".to_string(), visible_cfg.clone());
    conflict.insert("part_c".to_string(), visible_cfg.clone());
    let err = lib
        .validate_state_parts(&conflict)
        .expect_err("slot conflict must be rejected");
    assert!(err.contains("equipment slot conflict on 'torso'"), "{err}");
    // Distinct slots are valid and mask diagnostics are the union of both parts.
    let mut both = std::collections::BTreeMap::new();
    both.insert("part_a".to_string(), visible_cfg.clone());
    both.insert("part_b".to_string(), visible_cfg.clone());
    lib.validate_state_parts(&both).unwrap();
    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    let (_, body_mask) = lib
        .evaluate_state(
            &both,
            &base_ev.positions,
            None,
            None,
            pack.render.triangle_count,
            None,
        )
        .unwrap();
    let expected_tris: std::collections::BTreeSet<u32> = part_a
        .masked_triangles
        .iter()
        .chain(part_b.masked_triangles.iter())
        .copied()
        .collect();
    let expected_faces: std::collections::BTreeSet<u32> = part_a
        .masked_source_faces
        .iter()
        .chain(part_b.masked_source_faces.iter())
        .copied()
        .collect();
    assert_eq!(body_mask.masked_triangle_count, expected_tris.len());
    assert_eq!(body_mask.masked_source_face_count, expected_faces.len());
    assert_eq!(
        body_mask.masked_source_faces,
        expected_faces.into_iter().collect::<Vec<_>>()
    );
    assert!(body_mask.masked_source_face_count > part_a.masked_source_faces.len());
    assert!(body_mask.masked_triangle_count > part_a.masked_triangles.len());

    // Rigid joint binding: all weights are 1.0 on the explicit deforming joint.
    let rigid = character_studio::parts::PartLibrary::load(
        &pack.rig,
        pack.base_positions.len(),
        &pack.source_faces,
        &pack.groups,
        &pack.render,
        &pack.asset_pack,
        &pack.topology_sha256,
        rigid_dir.parent().unwrap(),
    )
    .unwrap();
    let hair_test = rigid.get("rigid_hair_test").unwrap();
    let head_idx = pack.rig.joint_by_name["mixamorig:Head"] as u16;
    assert_eq!(hair_test.rigid_joint.as_deref(), Some("mixamorig:Head"));
    assert_eq!(hair_test.weight_diagnostics.max_influences, 1);
    assert_eq!(
        hair_test.weight_diagnostics.weighted_vertices,
        hair_test.mesh.vertex_count
    );
    assert!(
        hair_test
            .weights
            .iter()
            .all(|entries| entries == &vec![(head_idx, 1.0)])
    );

    // Textured/tinted GLB material export, opacity + doubleSided + color HSV controls.
    let mut pack2 = load_pack().unwrap();
    pack2.parts = character_studio::parts::PartLibrary::load(
        &pack2.rig,
        pack2.base_positions.len(),
        &pack2.source_faces,
        &pack2.groups,
        &pack2.render,
        &pack2.asset_pack,
        &pack2.topology_sha256,
        tmp_root.join("opacity_part").parent().unwrap(),
    )
    .unwrap();
    let mut st = CharacterState::human_female(&pack2.asset_pack, &pack2.topology_sha256);
    let tint = "#80C040";
    let hue_shift = 75.0;
    let saturation = 1.2_f32;
    let brightness = 0.8_f32;
    st.parts.insert(
        "opacity_part".to_string(),
        serde_json::json!({
            "version": 1,
            "visible": true,
            "tint": tint,
            "hue_shift": hue_shift,
            "saturation": saturation,
            "brightness": brightness,
            "wireframe": false,
            "apply_body_mask": true,
        }),
    );
    let ev2 = evaluate(&pack2, &st).unwrap();
    let export = export_glb(&pack2, &st, &ev2).unwrap();
    let parsed = parse_glb(&export.bytes).unwrap();
    let gltf = &parsed.json;
    let mat = gltf["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "part_opacity_part")
        .unwrap();
    let factor = mat["pbrMetallicRoughness"]["baseColorFactor"]
        .as_array()
        .unwrap();
    let expected = character_studio::parts::effective_tint_linear_rgba(
        tint, hue_shift, saturation, brightness, 0.65,
    );
    for k in 0..4 {
        assert!(
            (factor[k].as_f64().unwrap() as f32 - expected[k]).abs() < 1e-5,
            "factor[{k}] {:?} vs {:?}",
            factor[k],
            expected
        );
    }
    assert_eq!(mat["alphaMode"], "BLEND");
    assert_eq!(mat["doubleSided"], true);
    if pack2
        .parts
        .get("opacity_part")
        .unwrap()
        .textures
        .contains_key("diffuse")
    {
        assert!(mat["pbrMetallicRoughness"]["baseColorTexture"]["index"].is_u64());
        assert!(mat["normalTexture"]["index"].is_u64());
        assert!(mat["occlusionTexture"]["index"].is_u64());
        let images = gltf["images"].as_array().unwrap();
        assert_eq!(images.len(), 3);
        let textures = gltf["textures"].as_array().unwrap();
        assert_eq!(textures.len(), 3);
        assert_eq!(gltf["samplers"].as_array().unwrap().len(), 1);
        for (kind, field) in [
            ("diffuse", "baseColorTexture"),
            ("normal", "normalTexture"),
            ("ao", "occlusionTexture"),
        ] {
            let tex_idx = if field == "baseColorTexture" {
                mat["pbrMetallicRoughness"][field]["index"]
                    .as_u64()
                    .unwrap() as usize
            } else {
                mat[field]["index"].as_u64().unwrap() as usize
            };
            let source = textures[tex_idx]["source"].as_u64().unwrap() as usize;
            let img = &images[source];
            assert_eq!(img["mimeType"], "image/png");
            let bv_idx = img["bufferView"].as_u64().unwrap() as usize;
            let bv = &gltf["bufferViews"][bv_idx];
            let off = bv["byteOffset"].as_u64().unwrap() as usize;
            let len = bv["byteLength"].as_u64().unwrap() as usize;
            let embedded = &parsed.bin[off..off + len];
            let original = std::fs::read(
                pack2
                    .parts
                    .get("opacity_part")
                    .unwrap()
                    .textures
                    .get(kind)
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(
                embedded,
                original.as_slice(),
                "embedded {kind} texture bytes differ"
            );
        }
        assert_eq!(mat["normalTexture"]["scale"].as_f64().unwrap(), 1.0);
        assert_eq!(mat["occlusionTexture"]["strength"].as_f64().unwrap(), 1.0);
    }
    let _ = std::fs::remove_dir_all(&tmp_root);
}

fn anatomy_cases(pack: &AssetPack) -> Vec<Vec<(String, CharacterState)>> {
    let mut result = Vec::new();
    for preset in &pack.catalog.presets {
        let mut cases = vec![("default".to_string(), preset.state.clone())];
        for c in &pack.catalog.controls {
            if !["ears/", "head/", "asym/asym-ear", "custom/elf-ear"]
                .iter()
                .any(|p| c.id.starts_with(p))
            {
                continue;
            }
            for value in [c.min, c.max] {
                let mut st = preset.state.clone();
                st.detail.insert(c.id.clone(), value);
                cases.push((format!("{}={value}", c.id), st));
            }
        }
        for sign in [-1., 1.] {
            let mut st = preset.state.clone();
            for (side, k) in [("left", sign), ("right", -sign)] {
                for control in ["trans-down-up", "trans-backward-forward", "scale-decr-incr"] {
                    st.detail.insert(format!("ears/ear-{control}:{side}"), k);
                }
                st.detail
                    .insert(format!("custom/elf-ear-point:{side}"), (k + 1.) / 2.);
            }
            cases.push((format!("opposed={sign}"), st));
        }
        result.push(cases);
    }
    result
}

#[test]
fn phase_f2b_swept() {
    let Some(pack) = load_pack() else { return };
    let hair = pack.parts.get("short_swept").unwrap();
    let mesh = &hair.mesh;
    assert_eq!(mesh.triangle_count, 768);
    assert_eq!(mesh.vertex_count, 394);
    assert_eq!(hair.rigid_joint.as_deref(), Some("mixamorig:Head"));
    assert!(hair.masked_triangles.is_empty());
    let mut edges = BTreeMap::new();
    for &[a, b, c] in &mesh.triangle_vertices {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edges.entry((x.min(y), x.max(y))).or_insert([0; 2])[usize::from(x > y)] += 1;
        }
    }
    assert!(edges.values().all(|n| *n == [1, 1]));
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for (preset, cases) in pack.catalog.presets.iter().zip(anatomy_cases(&pack)) {
        for (name, mut st) in cases {
            let case = format!("{}/{}", preset.id, name);
            st.parts.insert(
                hair.part_id.clone(),
                part_config(hair, true, "#A96743", false),
            );
            let ev = match evaluate(&pack, &st) {
                Ok(ev) => ev,
                Err(e) => {
                    failures.push(format!("{case}: {e}"));
                    continue;
                }
            };
            let part = ev
                .modular_parts
                .iter()
                .find(|p| p.id == hair.part_id)
                .unwrap();
            if name == "default" {
                let saved: CharacterState =
                    serde_json::from_str(&export_state_json(&st).unwrap()).unwrap();
                assert_eq!(
                    saved.parts["short_swept"]["fit_profile"],
                    "short_swept.exposed.v1"
                );
                // Force regeneration on a different anatomy.
                let mut other = saved.clone();
                other.detail.insert("head/head-diamond".into(), 1.);
                evaluate(&pack, &other).unwrap();
                let again = evaluate(&pack, &saved).unwrap();
                assert_eq!(
                    again
                        .modular_parts
                        .iter()
                        .find(|p| p.id == hair.part_id)
                        .unwrap()
                        .positions,
                    part.positions
                );
            }
            let fit = part.hair_fit.as_ref().unwrap();
            let mut stretch = Vec::new();
            let mut by_surface = [0.0_f64; 4];
            let mut area = f64::INFINITY;
            let mut flipped = 0;
            for (face, tri) in mesh
                .triangle_vertices
                .iter()
                .zip(mesh.indices.chunks_exact(3))
            {
                let indices: [u32; 3] = tri.try_into().unwrap();
                assert_eq!(indices.map(|i| mesh.render_to_vertex[i as usize]), *face);
                let [a, b, c] = indices
                    .map(|i| glam::Vec3::from_slice(&part.positions[i as usize * 3..]).as_dvec3());
                let n = (b - a).cross(c - a);
                area = area.min(n.length() * 5e5);
                let smooth = indices
                    .map(|i| glam::Vec3::from_slice(&part.normals[i as usize * 3..]).as_dvec3());
                assert!(smooth.iter().all(|n| (n.length() - 1.).abs() < 1e-5));
                if smooth.into_iter().sum::<glam::DVec3>().dot(n) <= 0. {
                    eprintln!("{case}: {face:?}");
                    flipped += 1;
                }
                let [u, v, w] = indices.map(|i| {
                    let uv = glam::Vec2::from_array(mesh.uvs[i as usize]).as_dvec2()
                        * glam::dvec2(256., 512.);
                    assert!((8.0..=248.).contains(&uv.x) && (8.0..=504.).contains(&uv.y));
                    uv
                });
                let (ab, ac) = (v - u, w - u);
                let det = ab.perp_dot(ac);
                assert!(det.abs() > 1.);
                // Outer bands descend from crown to rim in reversed ring
                // order; buried return and longitudinal lock strips ascend.
                let surface = if face[0] >= 290 {
                    3
                } else if face.iter().all(|&i| i < 97) {
                    0
                } else if face[0] < 97 {
                    1
                } else {
                    2
                };
                assert_eq!(det > 0., matches!(surface, 1 | 2));
                let tangent = ((b - a) * ac.y - (c - a) * ab.y) / det;
                let flow = ((c - a) * ab.x - (b - a) * ac.x) / det;
                assert!(tangent.cross(flow).length() > 1e-12);
                let trace = tangent.length_squared() + flow.length_squared();
                let ratio = trace / (2. * tangent.cross(flow).length());
                let condition = ratio + (ratio * ratio - 1.).max(0.).sqrt();
                by_surface[surface] = by_surface[surface].max(condition);
                stretch.push(condition);
            }
            stretch.sort_by(f64::total_cmp);
            if flipped > 0
                || area < 1e-5
                || fit
                    .ears
                    .iter()
                    .chain(fit.scalp.values())
                    .any(|r| r.crossings + r.penetrations + r.ambiguous + r.uncertain_pairs > 0)
            {
                failures.push(case.clone());
            }
            rows.push(serde_json::json!({
                "case":case,"fit":fit,"flipped":flipped,"min_area_mm2":area,
                "stretch":[stretch[384],stretch[729],stretch[767]],"max_by_surface":by_surface,
                "render_vertices":mesh.render_to_vertex.len(),"part_ms":part.skin_ms
            }));
        }
    }
    if let Some(path) = std::env::var_os("F2B_REPORT") {
        std::fs::write(path, serde_json::to_vec(&rows).unwrap()).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} failures: {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
    assert_eq!(rows.len(), 372);
}

#[test]
fn phase_f2a_independent_anatomy_sweep() {
    let Some(pack) = load_pack() else { return };
    let hair = pack.parts.get("swept_ponytail").unwrap();
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for (preset, cases) in pack.catalog.presets.iter().zip(anatomy_cases(&pack)) {
        let mut baseline = Vec::new();
        for (name, mut st) in cases {
            let case = format!("{}/{}", preset.id, name);
            st.parts.insert(
                hair.part_id.clone(),
                part_config(hair, true, "#88442C", false),
            );
            if std::env::var_os("F2A_LEGACY").is_some() {
                st.parts.get_mut(&hair.part_id).unwrap()["fit_profile"] =
                    "swept_ponytail.exposed.v1".into();
            }
            let ev = match evaluate(&pack, &st) {
                Ok(e) => e,
                Err(e) => {
                    failures.push(format!("{case}: {e}"));
                    continue;
                }
            };
            let part = ev
                .modular_parts
                .iter()
                .find(|p| p.id == hair.part_id)
                .unwrap();
            let fit = part.hair_fit.as_ref().unwrap();
            let p = |i: usize| glam::Vec3::from_slice(&part.positions[3 * i..]).as_dvec3();
            // Moving one pointed tip must change its own aperture while the
            // opposite rim, crown and tie stay on their original anchors.
            if name == "default" {
                baseline = (0..hair.mesh.vertex_count).map(p).collect();
            } else if name.starts_with("custom/elf-ear-point:") {
                let changed = name.ends_with(if preset.id.starts_with("human") {
                    "=1"
                } else {
                    "=0"
                });
                if changed {
                    let (near, far) = if name.contains(":left") {
                        (20, 60)
                    } else {
                        (60, 20)
                    };
                    let shift = |i: usize| p(i).distance(baseline[i]);
                    assert!(
                        (near - 6..=near + 6).any(|i| shift(1521 + i) > 0.001),
                        "{case}"
                    );
                    assert!(
                        (far - 6..=far + 6).all(|i| shift(1521 + i) < 1e-6),
                        "{case}"
                    );
                    assert!((3041..baseline.len()).all(|i| shift(i) < 1e-6), "{case}");
                }
            }
            let mut edge = 0.0_f64;
            let mut turn = 0.0_f64;
            for i in 0..80 {
                let a = p(1521 + i);
                let b = p(1521 + (i + 1) % 80);
                let c = p(1521 + (i + 2) % 80);
                edge = edge.max(a.distance(b));
                turn = turn.max((b - a).angle_between(c - b).to_degrees());
            }
            let rings = &hair.attachment.as_ref().unwrap().tail_rings;
            let tie = glam::DVec3::from_array(fit.tie);
            let root = p(rings[0][0]);
            let root_depth = root.distance(tie);
            let nearest = (1521..3042)
                .map(|i| p(i).distance(tie))
                .fold(f64::INFINITY, f64::min);
            let mut min_area = f64::INFINITY;
            let mut flipped = 0;
            for f in &hair.mesh.triangle_vertices {
                let [a, b, c] = f.map(|i| p(i as usize));
                let n = (b - a).cross(c - a);
                min_area = min_area.min(n.length() * 0.5);
                if f.iter().all(|i| (1521..3042).contains(i)) {
                    let inside = |i: u32| {
                        if i == 3041 {
                            0
                        } else {
                            1 + (18 - (i - 1521) / 80) * 80 + (i - 1521) % 80
                        }
                    };
                    let q = f
                        .map(|i| p(inside(i) as usize))
                        .into_iter()
                        .sum::<glam::DVec3>();
                    flipped += usize::from(n.dot(a + b + c - q) <= 0.);
                }
            }
            if fit.ears.iter().any(|r| {
                r.samples != 337
                    || r.crossings > 0
                    || r.uncertain_pairs > 0
                    || r.ambiguous > 0
                    || r.penetrations > 0
                    || r.min_mm.is_none()
            }) || fit
                .scalp
                .values()
                .any(|r| r.penetrations > 0 || r.ambiguous > 0)
                || fit.scalp["return"].intentional != fit.scalp["return"].samples
                || min_area < 1e-12
                || flipped > 0
                || turn >= 90.
                || edge > 0.025
                || nearest > 0.024
                || !(0.008..0.017).contains(&root_depth)
            {
                failures.push(format!(
                    "{case}: flipped={flipped}, area={min_area}, edge={edge}, tie={nearest}"
                ));
            }
            rows.push(serde_json::json!({
                "case": case, "fit": fit,
                "max_edge_mm": edge * 1000., "max_turn_deg": turn,
                "min_area_mm2": min_area * 1e6, "flipped_outer": flipped,
                "tie_to_outer_vertex_mm": nearest * 1000.,
                "root_depth_mm": root_depth * 1000., "part_ms": part.skin_ms
            }));
        }
    }
    if let Some(path) = std::env::var_os("F2A_REPORT") {
        std::fs::write(path, serde_json::to_vec(&rows).unwrap()).unwrap();
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(rows.len(), 4 * (1 + 2 * 45 + 2));
}

#[test]
fn phase_f2_controlled_attachments_refit_and_rigid_skinning() {
    let Some(pack) = load_pack() else { return };
    let rig = &pack.rig.spec.rig_id;
    let parts = &pack.parts;
    let mut kit = BTreeMap::new();
    for (id, parent) in [
        ("swept_ponytail", "Head"),
        ("belt_pouch", "Hips"),
        ("wrist_bracer", "RightForeArm"),
        ("sword_proxy", "RightHand"),
        ("shield_proxy", "LeftForeArm"),
    ] {
        let part = parts.get(id).unwrap();
        let a = part.attachment.as_ref().unwrap();
        assert_eq!(
            part.rigid_joint.as_ref().unwrap(),
            &format!("mixamorig:{parent}")
        );
        assert_eq!(part.weights.len(), part.mesh.vertex_count);
        assert!(
            part.weights
                .iter()
                .all(|w| w == &[(a.parent_index as u16, 1.)])
        );
        assert!(part.masked_triangles.is_empty());
        kit.insert(id.to_owned(), part_config(part, true, "#762D16", false));
    }
    let hair = parts.get("swept_ponytail").unwrap();
    let rings = &hair.attachment.as_ref().unwrap().tail_rings;
    assert_eq!(rings.len(), 18);
    assert!(rings.windows(2).all(|p| p[0][0] == p[1][0] + p[1][1]));
    assert_eq!(rings[0][0] + rings[0][1], hair.mesh.vertex_count);
    // Both shell and tail must be closed, with opposing edge directions.
    let mut edges = BTreeMap::new();
    for &[x, y, z] in &hair.mesh.triangle_vertices {
        for (a, b) in [(x, y), (y, z), (z, x)] {
            assert_ne!(a, b);
            let count = edges.entry((a.min(b), a.max(b))).or_insert([0; 2]);
            count[usize::from(a > b)] += 1;
        }
    }
    assert!(edges.values().all(|n| *n == [1, 1]));
    let mut bodies: Vec<_> = pack
        .catalog
        .presets
        .iter()
        .map(|p| p.state.clone())
        .collect();
    for k in [-1., 1.] {
        let mut state = bodies[if k > 0. { 3 } else { 0 }].clone();
        state.macro_profile.height = (1. - k) / 2.;
        state.macro_profile.weight = 1. - state.macro_profile.height;
        state.macro_profile.muscle = state.macro_profile.weight;
        for axis in ["horiz", "depth", "vert"] {
            state
                .detail
                .insert(format!("head/head-scale-{axis}-decr-incr"), k);
        }
        bodies.push(state);
    }
    for body in bodies {
        let plain = evaluate(&pack, &body).unwrap();
        let mut equipped = body.clone();
        equipped.parts = kit.clone();
        // The F3 weapon contract curls fingers procedurally; isolate rigid-part refit here.
        equipped.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 0.into();
        let rest = evaluate(&pack, &equipped).unwrap();
        assert_eq!(rest.positions, plain.positions);
        assert_eq!(rest.body_mask.masked_triangle_count, 0);
        let motion = pose_state(
            rig,
            &[
                ("mixamorig:Head", 1, 42.),
                ("mixamorig:RightHand", 0, 35.),
                ("mixamorig:RightForeArm", 2, 30.),
                ("mixamorig:LeftForeArm", 0, -55.),
                ("mixamorig:Hips", 1, 18.),
            ],
        );
        let posed = evaluate(&pack, &rigged_state(&equipped, motion.clone())).unwrap();
        let unclad = evaluate(&pack, &rigged_state(&body, motion)).unwrap();
        assert_eq!(posed.positions, unclad.positions);
        assert_eq!(posed.rig.as_ref().unwrap().joints.len(), 66);
        for id in kit.keys() {
            let a = &rest
                .modular_parts
                .iter()
                .find(|p| &p.id == id)
                .unwrap()
                .positions;
            let b = &posed
                .modular_parts
                .iter()
                .find(|p| &p.id == id)
                .unwrap()
                .positions;
            assert_eq!(a.len(), parts.get(id).unwrap().mesh.vertex_count * 3);
            assert_eq!(a.len(), b.len());
            assert_ne!(a, b);
            let dist =
                |v: &[f32], i| glam::Vec3::from_slice(v).distance(glam::Vec3::from_slice(&v[i..]));
            for i in (0..a.len()).step_by(3) {
                assert!(
                    (dist(a, i) - dist(b, i)).abs() < 1e-6,
                    "{id} deformed at {}",
                    i / 3
                );
            }
        }
    }
}

#[test]
fn phase_f2_attachment_persistence_bounds_and_glb() {
    let Some(pack) = load_pack() else { return };
    let mut state = pack.catalog.presets[0].state.clone();
    for part in pack.parts.parts.iter().filter(|p| {
        p.attachment.is_some()
            && !matches!(
                p.part_id.as_str(),
                "short_swept" | "ash_swept" | "watch_sword" | "watch_shield"
            )
    }) {
        state.parts.insert(
            part.part_id.clone(),
            part_config(part, true, "#723F24", false),
        );
    }
    let adj =
        serde_json::json!({"offset_m":[0.003,-0.004,0.002],"rotation_deg":[2,14,-3],"scale":1.04});
    for (id, key, bad) in [
        ("swept_ponytail", "adjustment", adj.clone()),
        ("belt_pouch", "opacity", 1.into()),
        ("wrist_bracer", "metallic", 1.1.into()),
        ("swept_ponytail", "alpha_cutoff", (-0.1).into()),
    ] {
        let mut invalid = state.clone();
        invalid.parts.get_mut(id).unwrap()[key] = bad;
        assert!(evaluate(&pack, &invalid).is_err());
    }
    for (key, bad) in [
        ("offset_m", serde_json::json!([0, 0, 0.101])),
        ("scale", 0.74.into()),
        ("rotation_deg", serde_json::json!([181, 0, 0])),
    ] {
        let mut invalid = state.clone();
        let mut adjustment = adj.clone();
        adjustment[key] = bad;
        invalid.parts.get_mut("belt_pouch").unwrap()["adjustment"] = adjustment;
        assert!(evaluate(&pack, &invalid).is_err());
    }
    let before = evaluate(&pack, &state).unwrap();
    state.parts.get_mut("wrist_bracer").unwrap()["adjustment"] = adj;
    let hair = state.parts.get_mut("swept_ponytail").unwrap();
    hair["opacity"] = 0.86.into();
    hair["alpha_cutoff"] = 0.45.into();
    let migrated: CharacterState =
        serde_json::from_str(&export_state_json(&state).unwrap()).unwrap();
    assert_eq!(
        migrated.parts["swept_ponytail"]["fit_profile"],
        "swept_ponytail.exposed.v2"
    );
    hair_profile_check(&pack, &migrated);
    state = migrated;
    let restored: CharacterState =
        serde_json::from_str(&export_state_json(&state).unwrap()).unwrap();
    assert_eq!(state.parts, restored.parts);
    let after = evaluate(&pack, &restored).unwrap();
    for (a, b) in before.modular_parts.iter().zip(&after.modular_parts) {
        assert_eq!(a.positions != b.positions, a.id == "wrist_bracer");
    }
    let pose = pose_state(
        &pack.rig.spec.rig_id,
        &[("mixamorig:Head", 1, 32.), ("mixamorig:RightArm", 0, 48.)],
    );
    let st = rigged_state(&restored, pose);
    let ev = evaluate(&pack, &st).unwrap();
    let parsed = parse_glb(&export_glb(&pack, &st, &ev).unwrap().bytes).unwrap();
    let g = &parsed.json;
    let worlds = glb_skin_worlds(&parsed);
    let ibm = read_accessor_f32(
        &parsed,
        g["skins"][0]["inverseBindMatrices"].as_u64().unwrap() as usize,
    )
    .unwrap();
    assert_eq!(ibm.len(), 66 * 16);
    for (id, instance) in &st.parts {
        let node = g["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["extras"]["part_id"] == *id)
            .unwrap();
        assert_eq!(node["skin"], 0);
        assert_eq!(&node["extras"]["instance"], instance);
        let parent = pack
            .parts
            .get(id)
            .unwrap()
            .attachment
            .as_ref()
            .unwrap()
            .parent_index;
        let pr = &g["meshes"][node["mesh"].as_u64().unwrap() as usize]["primitives"][0];
        let mat = &g["materials"][pr["material"].as_u64().unwrap() as usize];
        if id == "swept_ponytail" {
            assert_eq!(
                node["extras"]["attachment"]["fit_profile"],
                instance["fit_profile"]
            );
            assert_eq!(mat["alphaMode"], "MASK");
            assert!((mat["alphaCutoff"].as_f64().unwrap() - 0.45).abs() < 1e-6);
            assert!(
                (mat["pbrMetallicRoughness"]["baseColorFactor"][3]
                    .as_f64()
                    .unwrap()
                    - 0.86)
                    .abs()
                    < 1e-6
            );
        }
        let pos = read_accessor_f32(
            &parsed,
            pr["attributes"]["POSITION"].as_u64().unwrap() as usize,
        )
        .unwrap();
        let transform =
            worlds[parent] * glam::Mat4::from_cols_slice(&ibm[16 * parent..]).as_dmat4();
        let expected = &ev
            .modular_parts
            .iter()
            .find(|p| &p.id == id)
            .unwrap()
            .positions;
        assert_eq!(pos.len(), expected.len());
        for (p, q) in pos.chunks_exact(3).zip(expected.chunks_exact(3)) {
            let actual = transform.transform_point3(glam::Vec3::from_slice(p).as_dvec3());
            let reference =
                character_studio::rig::canonical_to_gltf(glam::Vec3::from_slice(q).as_dvec3());
            assert!(
                actual.distance(reference) < 1e-6,
                "{id} inverse bind mismatch"
            );
        }
    }
}

fn hair_profile_check(pack: &AssetPack, st: &CharacterState) {
    let id = "swept_ponytail";
    let mut legacy = st.clone();
    legacy.parts.get_mut(id).unwrap()["fit_profile"] = "swept_ponytail.exposed.v1".into();
    let restored = serde_json::from_str(&export_state_json(&legacy).unwrap()).unwrap();
    let bind = |state| {
        evaluate(pack, state)
            .unwrap()
            .modular_parts
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
    };
    let old = bind(&restored);
    let new = bind(st);
    assert_ne!(old.positions, new.positions);
    assert_eq!(old.positions, bind(&legacy).positions);
    for (before, after) in old
        .hair_fit
        .unwrap()
        .adjacency_mm
        .iter()
        .zip(new.hair_fit.unwrap().adjacency_mm)
    {
        for region in ["root_back", "root_front", "scalp_front"] {
            assert_eq!(before[region].len(), after[region].len());
            assert!(before[region].iter().sum::<f64>() > after[region].iter().sum::<f64>());
        }
    }
    for id in ["swept_ponytail", "wrist_bracer"] {
        let mut bad = st.clone();
        bad.parts.get_mut(id).unwrap()["fit_profile"] = "unknown".into();
        assert!(evaluate(pack, &bad).is_err());
    }
}

#[test]
fn phase_f3_clipping_correctives_and_equipment_grip_shield_wear() {
    let Some(pack) = load_pack() else { return };
    let rig_id = &pack.rig.spec.rig_id;
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_male")
        .unwrap()
        .state
        .clone();
    for id in [
        "short_swept",
        "cc0_elegant_blouse",
        "sword_proxy",
        "shield_proxy",
        "belt_pouch",
        "wrist_bracer",
    ] {
        state.parts.insert(
            id.into(),
            part_config(pack.parts.get(id).unwrap(), true, "#88442C", false),
        );
    }
    let pose = pose_state(
        rig_id,
        &[
            ("mixamorig:RightArm", 2, -60.),
            ("mixamorig:RightForeArm", 0, -95.),
            ("mixamorig:Neck", 1, 40.),
        ],
    );
    let corrected_state = rigged_state(&state, pose.clone());
    let eval = evaluate(&pack, &corrected_state).unwrap();
    let report = character_studio::f3::diagnose(&pack, &corrected_state, &eval);
    assert_eq!(report.schema_version, 1);
    assert!(report.body_deformation.is_some());
    let blouse_ev = eval
        .modular_parts
        .iter()
        .find(|p| p.id == "cc0_elegant_blouse")
        .unwrap();
    let correction = blouse_ev
        .correction
        .as_ref()
        .expect("F3 blouse corrective report");
    assert_eq!(correction.profile, "blouse.fit.v1");
    assert!(correction.corrected_vertices > 100 && correction.max_displacement_m > 0.0005);
    assert_eq!(correction.stage, "pre_skin_bind_space");
    let grip = eval.grip_pose.as_ref().expect("weapon finger pose");
    assert!(grip.applied && grip.joints.len() >= 15 && (grip.closure - 1.0).abs() < 1e-6);
    let sword = report
        .equipment
        .iter()
        .find(|e| e["part_id"] == "sword_proxy")
        .unwrap();
    assert_eq!(sword["semantic"], "weapon_grip");
    assert_eq!(sword["within_handle_zone"], true);
    assert!(sword["fingertip_handle_distance_max_m"].as_f64().unwrap() < 0.065);
    // Disabling the local corrective and finger pose restores baseline geometry.
    let mut baseline_state = corrected_state.clone();
    baseline_state.parts.get_mut("cc0_elegant_blouse").unwrap()["corrections"] = false.into();
    baseline_state.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 0.into();
    let baseline = evaluate(&pack, &baseline_state).unwrap();
    assert!(
        baseline
            .modular_parts
            .iter()
            .find(|p| p.id == "cc0_elegant_blouse")
            .unwrap()
            .correction
            .is_none()
    );
    assert!(!baseline.grip_pose.as_ref().unwrap().applied);
    assert_ne!(
        blouse_ev.positions,
        baseline
            .modular_parts
            .iter()
            .find(|p| p.id == "cc0_elegant_blouse")
            .unwrap()
            .positions
    );
    assert_ne!(eval.positions, baseline.positions);
    let report_base = character_studio::f3::diagnose(&pack, &baseline_state, &baseline);
    let pen = |r: &character_studio::f3::PhaseF3Report| {
        r.body_part_contacts
            .iter()
            .find(|c| c.part_id == "cc0_elegant_blouse")
            .map(|c| c.penetration_samples)
            .unwrap_or(0)
    };
    assert!(
        pen(&report) < pen(&report_base),
        "corrective {} vs baseline {}",
        pen(&report),
        pen(&report_base)
    );
    // Shield attachment modes are distinct and validated.
    let shield_forearm = eval
        .modular_parts
        .iter()
        .find(|p| p.id == "shield_proxy")
        .unwrap()
        .positions
        .clone();
    let mut hand_state = corrected_state.clone();
    hand_state.parts.get_mut("shield_proxy").unwrap()["attachment_mode"] = "hand_gripped".into();
    let hand_eval = evaluate(&pack, &hand_state).unwrap();
    let shield_hand = hand_eval
        .modular_parts
        .iter()
        .find(|p| p.id == "shield_proxy")
        .unwrap()
        .positions
        .clone();
    assert_ne!(shield_forearm, shield_hand);
    let mut bad_mode = hand_state.clone();
    bad_mode.parts.get_mut("shield_proxy").unwrap()["attachment_mode"] = "wrist_magic".into();
    assert!(evaluate(&pack, &bad_mode).is_err());
    // Pouch placement: the original default intersects body/blouse; the reusable
    // default placement clears the neutral and sampled walking poses.
    let mut neutral = state.clone();
    let ne = evaluate(&pack, &rigged_state(&neutral, pose_state(rig_id, &[]))).unwrap();
    let nr = character_studio::f3::diagnose(
        &pack,
        &rigged_state(&neutral, pose_state(rig_id, &[])),
        &ne,
    );
    assert_eq!(
        nr.body_part_contacts
            .iter()
            .find(|c| c.part_id == "belt_pouch")
            .map(|c| c.penetration_samples)
            .unwrap_or(0),
        0
    );
    assert!(
        !nr.part_pair_intersections
            .iter()
            .any(|p| (p.a == "belt_pouch" && p.b == "cc0_elegant_blouse")
                || (p.b == "belt_pouch" && p.a == "cc0_elegant_blouse"))
    );
    let mut legacy = neutral.clone();
    legacy.parts.get_mut("belt_pouch").unwrap()["adjustment"] = serde_json::json!({
        "offset_m": [0.0347, 0.0421, -0.014], "rotation_deg": [0., 0., 8.], "scale": 1.0
    });
    let le = evaluate(&pack, &rigged_state(&legacy, pose_state(rig_id, &[]))).unwrap();
    let lr =
        character_studio::f3::diagnose(&pack, &rigged_state(&legacy, pose_state(rig_id, &[])), &le);
    let legacy_pen = lr
        .body_part_contacts
        .iter()
        .find(|c| c.part_id == "belt_pouch")
        .map(|c| c.penetration_samples)
        .unwrap_or(0);
    assert!(
        legacy_pen > 0,
        "legacy pouch placement should reproduce body intersection"
    );
    assert!(
        lr.part_pair_intersections
            .iter()
            .any(|p| p.a == "belt_pouch" || p.b == "belt_pouch")
    );
    // Pivot, finger closure and correction settings persist and change geometry.
    neutral.parts.get_mut("belt_pouch").unwrap()["pivot_m"] = serde_json::json!([0.02, 0.0, 0.0]);
    neutral.parts.get_mut("belt_pouch").unwrap()["adjustment"] = serde_json::json!({
        "offset_m": [0.01, 0.0, 0.0], "rotation_deg": [0.0, 45.0, 0.0], "scale": 1.0
    });
    neutral.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 0.55.into();
    neutral.parts.get_mut("cc0_elegant_blouse").unwrap()["corrections"] = false.into();
    let migrated: CharacterState =
        serde_json::from_str(&export_state_json(&neutral).unwrap()).unwrap();
    assert_eq!(migrated.parts["sword_proxy"]["finger_closure"], 0.55);
    assert_eq!(
        migrated.parts["belt_pouch"]["pivot_m"],
        serde_json::json!([0.02, 0.0, 0.0])
    );
    assert_eq!(migrated.parts["cc0_elegant_blouse"]["corrections"], false);
    let re = evaluate(&pack, &rigged_state(&migrated, pose.clone())).unwrap();
    let re2 = evaluate(&pack, &rigged_state(&migrated, pose.clone())).unwrap();
    assert_eq!(re.positions, re2.positions);
    // GLB carries equipment contracts, baked corrective/finger pose channels.
    let export = character_studio::glb::export_glb_with_animations(
        &pack,
        &corrected_state,
        &eval,
        &[character_studio::glb::GlbAnimation {
            name: "walk__in_place".into(),
            clip: pack.animations.get("mixamo_walking").unwrap(),
            variant_id: "in_place",
        }],
    )
    .unwrap();
    let jl = u32::from_le_bytes(export.bytes[12..16].try_into().unwrap()) as usize;
    let gltf: Value = serde_json::from_slice(&export.bytes[20..20 + jl]).unwrap();
    let sword_node = gltf["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == "Part:sword_proxy")
        .unwrap();
    assert_eq!(
        sword_node["extras"]["attachment"]["equipment"]["contract_version"],
        1
    );
    assert_eq!(
        sword_node["extras"]["attachment"]["equipment"]["default_attachment_type"],
        "hand_gripped"
    );
    let names: Vec<&str> = gltf["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["name"].as_str())
        .collect();
    let finger_node = names
        .iter()
        .position(|n| *n == "mixamorig:RightHandIndex2")
        .unwrap();
    assert!(
        gltf["animations"][0]["channels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["target"]["node"] == finger_node && c["target"]["path"] == "rotation")
    );
}

#[test]
fn phase_f4_secondary_solver_determinism_reset_collision_and_http() {
    let Some(pack) = load_pack() else { return };
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_male")
        .unwrap()
        .state
        .clone();
    for id in ["swept_ponytail", "belt_pouch"] {
        state.parts.insert(
            id.into(),
            part_config(pack.parts.get(id).unwrap(), true, "#88442C", false),
        );
    }
    let cfg = character_studio::secondary::SecondaryConfig {
        enabled: true,
        stiffness: 0.72,
        damping: 5.0,
        gravity: 9.81,
        wind: [0.8, 0.0, 0.0],
        collisions: true,
        iterations: 6,
        substeps: 1,
        mass_kg: 0.25,
        collision_radius_m: 0.018,
        max_bend_rad: 1.35,
        chains: vec!["swept_ponytail".into(), "belt_pouch".into()],
    };
    state.dynamics = Some(cfg.clone());
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let a = character_studio::secondary::simulate(&pack, &state, clip, "in_place", 0.8, 30.0, &cfg)
        .unwrap();
    let b = character_studio::secondary::simulate(&pack, &state, clip, "in_place", 0.8, 30.0, &cfg)
        .unwrap();
    assert_eq!(a.frames.len(), 25);
    assert_eq!(a.diagnostics.base_joint_count, 66);
    assert!(a.diagnostics.extension_joint_count >= 10);
    assert_eq!(
        a.frames, b.frames,
        "secondary simulation must be deterministic"
    );
    assert!(a.frames.iter().all(|f| {
        f.dynamic_part_positions
            .values()
            .all(|p| p.iter().all(|v| v.is_finite()))
    }));
    assert!(a.diagnostics.max_length_error_m.is_finite());
    assert!(
        a.diagnostics.final_length_error_m < 0.01,
        "chain stretch {}",
        a.diagnostics.final_length_error_m
    );
    let first = &a.frames[0].chain_points["swept_ponytail"];
    let last = &a.frames.last().unwrap().chain_points["swept_ponytail"];
    let moved: f64 = first
        .iter()
        .zip(last)
        .map(|(a, b)| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        })
        .fold(0.0, f64::max);
    assert!(
        moved > 0.005,
        "ponytail should respond visibly to walking/wind: {moved}"
    );
    assert!(a.frames.iter().any(|f| {
        f.extension_joints
            .iter()
            .all(|j| j.name.starts_with("las_ext_"))
    }));
    // Dynamic mesh differs from the static skinned mesh and extension names never replace base joints.
    let last_frame = a.frames.last().unwrap();
    let mut dyn_state = state.clone();
    let pose = clip.sample_pose("in_place", last_frame.time_s).unwrap();
    dyn_state.rig = Some(pose.to_value());
    let static_eval = evaluate(&pack, &dyn_state).unwrap();
    let static_hair = &static_eval
        .modular_parts
        .iter()
        .find(|p| p.id == "swept_ponytail")
        .unwrap()
        .positions;
    let dynamic_hair = &last_frame.dynamic_part_positions["swept_ponytail"];
    let max_delta = static_hair
        .iter()
        .zip(dynamic_hair)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_delta > 0.001,
        "dynamic ponytail geometry should differ from static: {max_delta}"
    );
    assert_eq!(static_eval.rig.as_ref().unwrap().joints.len(), 66);
    // Discontinuity/reset: t=0 starts from evaluated rest chain; different gravity changes response.
    let mut other = cfg.clone();
    other.gravity = 1.0;
    other.wind = [-1.5, 0.0, 0.0];
    let c =
        character_studio::secondary::simulate(&pack, &state, clip, "in_place", 0.8, 30.0, &other)
            .unwrap();
    assert_ne!(
        a.frames.last().unwrap().chain_points,
        c.frames.last().unwrap().chain_points
    );
    let mut bad = cfg.clone();
    bad.iterations = 0;
    assert!(bad.validate().is_err());
    let mut no_collide = cfg.clone();
    no_collide.collisions = false;
    let d = character_studio::secondary::simulate(
        &pack,
        &state,
        clip,
        "in_place",
        0.2,
        30.0,
        &no_collide,
    )
    .unwrap();
    assert_eq!(d.diagnostics.collision_events, 0);
    // HTTP endpoint returns the same Rust-authored frames and rejects invalid config.
    let (app, _dir) = isolated_app("phase-f4");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let body = serde_json::json!({"state": state, "clip_id": "mixamo_walking", "variant": "in_place", "duration_s": 0.2, "fps": 30.0});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/simulate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.to_string().len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res["schema_version"], 1);
    assert!(res["frames"].as_array().unwrap().len() >= 7);
    assert_eq!(res["diagnostics"]["base_joint_count"], 66);
}

#[test]
fn phase_f5_cloth_cloak_profiles_determinism_collision_and_http() {
    let Some(pack) = load_pack() else { return };
    let cloak = pack.parts.get("knee_cloak").expect("knee_cloak fixture");
    assert_eq!(cloak.mesh.vertex_count, 221);
    assert_eq!(cloak.mesh.triangle_count, 384);
    assert_eq!(cloak.mesh.uvs.len(), 221);
    assert_eq!(cloak.weight_diagnostics.unweighted_vertices, 0);
    assert_eq!(cloak.weight_diagnostics.weight_sum_min, 1.0);
    assert!(cloak.material.double_sided);
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_male")
        .unwrap()
        .state
        .clone();
    state.parts.insert(
        "knee_cloak".into(),
        part_config(cloak, true, "#6B7F8F", false),
    );
    let mut cfg = character_studio::cloth::ClothConfig::for_profile("wool").unwrap();
    cfg.wind = [1.0, 0.0, 0.0];
    state.cloth = Some(cfg.clone());
    let saved = character_studio::export::export_state_json(&state).unwrap();
    assert!(saved.contains("\"cloth\""));
    let restored: CharacterState = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.cloth.as_ref().unwrap().profile, "wool");
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let a =
        character_studio::cloth::simulate_cloth(&pack, &state, clip, "in_place", 0.6, 30.0, &cfg)
            .unwrap();
    let b =
        character_studio::cloth::simulate_cloth(&pack, &state, clip, "in_place", 0.6, 30.0, &cfg)
            .unwrap();
    assert_eq!(a.frames.len(), 19);
    assert_eq!(a.diagnostics.particle_count, 221);
    assert_eq!(a.diagnostics.triangle_count, 384);
    assert_eq!(a.diagnostics.pinned_count, 15);
    assert!(
        a.diagnostics.max_stretch_ratio < 1.35,
        "cloth stretch {}",
        a.diagnostics.max_stretch_ratio
    );
    assert!(a.diagnostics.max_compression_ratio < 1.35);
    assert!(a.diagnostics.max_constraint_error_m < 0.03);
    assert!(a.diagnostics.total_mass_kg > 0.05);
    let eq = |x: &character_studio::cloth::ClothResult,
              y: &character_studio::cloth::ClothResult| {
        x.frames
            .iter()
            .zip(&y.frames)
            .all(|(a, b)| a.positions == b.positions && a.normals == b.normals)
    };
    assert!(eq(&a, &b), "cloth simulation must be deterministic");
    assert!(
        a.frames
            .iter()
            .all(|f| f.positions.iter().all(|v| v.is_finite()))
    );
    assert!(a.frames.iter().any(|f| {
        f.positions
            .iter()
            .zip(&f.static_positions)
            .any(|(x, y)| (x - y).abs() > 0.01)
    }));
    let mut thick = cfg.clone();
    thick.thickness_m = 0.03;
    let th =
        character_studio::cloth::simulate_cloth(&pack, &state, clip, "in_place", 0.2, 30.0, &thick)
            .unwrap();
    assert!(
        th.diagnostics.collision_events > 0,
        "thick proxy contact should resolve collisions"
    );
    // Profiles expose distinct authored defaults and invalid values are rejected.
    assert_eq!(character_studio::cloth::profiles().len(), 4);
    for name in ["wool", "linen", "silk", "leather"] {
        let p = character_studio::cloth::ClothConfig::for_profile(name).unwrap();
        p.validate().unwrap();
    }
    let mut bad = cfg.clone();
    bad.profile = "unobtainium".into();
    assert!(bad.validate().is_err());
    let mut bad2 = cfg.clone();
    bad2.iterations = 0;
    assert!(bad2.validate().is_err());
    // Wind/gravity drive real solver behavior.
    let mut windy = cfg.clone();
    windy.wind = [5.0, 0.0, 0.0];
    let w =
        character_studio::cloth::simulate_cloth(&pack, &state, clip, "in_place", 0.6, 30.0, &windy)
            .unwrap();
    assert_ne!(
        a.frames.last().unwrap().positions,
        w.frames.last().unwrap().positions
    );
    let mut no_col = cfg.clone();
    no_col.collisions = false;
    let nc = character_studio::cloth::simulate_cloth(
        &pack, &state, clip, "in_place", 0.2, 30.0, &no_col,
    )
    .unwrap();
    assert_eq!(nc.diagnostics.collision_events, 0);
    // HTTP endpoint and profiles.
    let (app, _dir) = isolated_app("phase-f5");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let body = serde_json::json!({"state": state, "clip_id": "mixamo_walking", "variant": "in_place", "duration_s": 0.2, "fps": 30.0});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/cloth HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.to_string().len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res["schema_version"], 1);
    assert!(res["frames"].as_array().unwrap().len() >= 7);
    assert_eq!(res["diagnostics"]["triangle_count"], 384);
    let (h, b) = http_request(
        addr,
        "GET /api/phase-f/cloth/profiles HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    let prof: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(prof["profiles"].as_array().unwrap().len(), 4);
}

#[test]
fn phase_cs06r_cloth_static_looped_sync_and_contact_reports() {
    let Some(pack) = load_pack() else { return };
    let recipe: Value = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06r/dark_elf_corrected.json"
    ))
    .unwrap();
    let state: CharacterState = serde_json::from_value(recipe).unwrap();
    let cfg = state.cloth.clone().expect("recipe cloth config");
    let cloak = pack.parts.get("knee_cloak").unwrap();
    assert_eq!(cloak.mesh.vertex_count, 221);
    assert_eq!(cloak.mesh.triangle_count, 384);
    assert!(cloak.mesh.uvs.iter().any(|uv| uv[0] > 0.5 && uv[1] > 0.5));
    assert!(cloak.mesh.uvs.iter().any(|uv| uv[0] < 0.1 && uv[1] < 0.1));
    // Static-pose settle (the default editor state when no clip pose is active).
    let a = character_studio::cloth::simulate_cloth_static(&pack, &state, 0.9, 30.0, &cfg).unwrap();
    let b = character_studio::cloth::simulate_cloth_static(&pack, &state, 0.9, 30.0, &cfg).unwrap();
    assert_eq!(a.diagnostics.particle_count, 221);
    assert_eq!(a.diagnostics.triangle_count, 384);
    assert_eq!(a.diagnostics.pinned_count, 15);
    assert!(a.diagnostics.static_pose);
    assert!(a.frames.len() >= 25);
    assert!(a.frames.iter().all(|f| {
        f.positions.len() == 221 * 3
            && f.static_positions.len() == 221 * 3
            && f.normals.len() == 221 * 3
    }));
    assert!(
        a.frames
            .iter()
            .all(|f| f.positions.iter().all(|v| v.is_finite()))
    );
    assert!(
        a.frames
            .iter()
            .zip(&b.frames)
            .all(|(x, y)| x.positions == y.positions && x.normals == y.normals),
        "static cloth simulation must be deterministic"
    );
    // Settled drape differs from static skinned-only and hangs under gravity/wind.
    let f0 = &a.frames[0];
    let fl = a.frames.last().unwrap();
    let max_settle: f32 = f0
        .positions
        .iter()
        .zip(&fl.positions)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(max_settle > 0.02, "cloak settle movement {max_settle}");
    let max_dyn_static: f32 = fl
        .positions
        .iter()
        .zip(&fl.static_positions)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(max_dyn_static > 0.01, "dynamic vs static {max_dyn_static}");
    assert!(a.diagnostics.max_final_proxy_penetration_m < 1e-4);
    assert_eq!(a.diagnostics.frames_with_visible_penetration, 0);
    assert!(a.diagnostics.cost_ms < 2000.0);
    // Looped clip with pre-roll: frames cover one cycle, dynamic sync changes with body motion.
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let c = character_studio::cloth::simulate_cloth_looped(
        &pack, &state, clip, "in_place", 0.9667, 30.0, &cfg, 2,
    )
    .unwrap();
    let d = character_studio::cloth::simulate_cloth_looped(
        &pack, &state, clip, "in_place", 0.9667, 30.0, &cfg, 2,
    )
    .unwrap();
    assert_eq!(c.diagnostics.preroll_cycles, 2);
    assert!(c.frames.len() >= 28 && c.frames.len() <= 32);
    assert!(c.frames[0].time_s.abs() < 1e-9);
    assert!((c.frames.last().unwrap().time_s - 0.9667).abs() < 0.04);
    assert!(c.frames.windows(2).all(|w| w[1].time_s > w[0].time_s));
    assert!(
        c.frames
            .iter()
            .zip(&d.frames)
            .all(|(x, y)| x.positions == y.positions && x.normals == y.normals),
        "looped cloth must be deterministic"
    );
    assert!(c.diagnostics.max_stretch_ratio < 1.4);
    assert!(c.diagnostics.max_constraint_error_m < 0.02);
    assert!(c.diagnostics.max_final_proxy_penetration_m < 1e-4);
    assert!(c.diagnostics.max_visible_body_penetration_m < 0.003);
    assert!(c.diagnostics.frames_with_visible_penetration <= 3);
    let max_clip_static: f32 = c
        .frames
        .iter()
        .flat_map(|f| {
            f.positions
                .iter()
                .zip(&f.static_positions)
                .map(|(x, y)| (x - y).abs())
        })
        .fold(0.0, f32::max);
    assert!(max_clip_static > 0.02);
    // Wind and gravity materially change the solver result; collisions off yields no events.
    let mut no_wind = cfg.clone();
    no_wind.wind = [0.0; 3];
    let nw =
        character_studio::cloth::simulate_cloth_static(&pack, &state, 0.5, 30.0, &no_wind).unwrap();
    let wd =
        character_studio::cloth::simulate_cloth_static(&pack, &state, 0.5, 30.0, &cfg).unwrap();
    assert_ne!(
        nw.frames.last().unwrap().positions,
        wd.frames.last().unwrap().positions
    );
    let mut no_col = cfg.clone();
    no_col.collisions = false;
    let nc =
        character_studio::cloth::simulate_cloth_static(&pack, &state, 0.2, 30.0, &no_col).unwrap();
    assert_eq!(nc.diagnostics.collision_events, 0);
    // HTTP static + looped modes.
    let (app, _dir) = isolated_app("phase-cs06r-cloth");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let body =
        serde_json::json!({"state": state, "pose_mode": "static", "duration_s": 0.3, "fps": 30.0});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/cloth HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.to_string().len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res["diagnostics"]["static_pose"], true);
    assert_eq!(res["diagnostics"]["particle_count"], 221);
    let body2 = serde_json::json!({"state": state, "clip_id": "mixamo_walking", "variant": "in_place", "duration_s": 0.5, "fps": 30.0, "preroll_cycles": 1});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/cloth HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body2.to_string().len(),
            body2
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res2: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res2["diagnostics"]["preroll_cycles"], 1);
    assert!(res2["frames"].as_array().unwrap().len() >= 14);
}

#[test]
fn phase_cs06r_qem_geometric_quality_preview_counts_and_export_parity() {
    let Some(pack) = load_pack() else { return };
    let state: CharacterState = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06r/dark_elf_corrected.json"
    ))
    .unwrap();
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let before = evaluate(&pack, &state).unwrap().positions;
    let qem = character_studio::reduce::measure_reduction_with_algorithm(
        &pack,
        &state,
        5000,
        Some(clip),
        character_studio::reduce::ReductionAlgorithm::Qem,
    )
    .unwrap();
    let clus = character_studio::reduce::measure_reduction_with_algorithm(
        &pack,
        &state,
        5000,
        Some(clip),
        character_studio::reduce::ReductionAlgorithm::Clustering,
    )
    .unwrap();
    assert_eq!(qem.algorithm, "qem");
    assert_eq!(clus.algorithm, "clustering");
    assert_eq!(qem.reduced_triangles_excl_weapons, 5000);
    assert_eq!(qem.canonical_visible_submitted_triangles, 29964);
    assert_eq!(qem.canonical_masked_body_triangles, 4016);
    assert_eq!(qem.canonical_weapon_triangles, 232);
    assert_eq!(qem.canonical_shield_triangles, 832);
    assert_eq!(qem.canonical_hair_triangles, 768);
    assert_eq!(qem.canonical_clothing_triangles, 3848);
    assert_eq!(qem.canonical_armor_worn_triangles, 704);
    assert_eq!(qem.reduced_untouched_triangles, 1064);
    assert_eq!(qem.reduced_untouched_parts.len(), 2);
    assert_eq!(qem.reduced_visible_submitted_triangles, 6064);
    assert!(qem.neutral_body_surface_error_m[0] < 0.0005);
    assert!(qem.neutral_body_surface_error_m[2] < 0.004);
    assert!(qem.walking_body_surface_error_m[2] < 0.006);
    assert!(
        qem.neutral_normal_error_deg[0] < 25.0,
        "normal error {:?}",
        qem.neutral_normal_error_deg
    );
    assert!(
        qem.neutral_normal_error_deg[1] < 65.0 && qem.neutral_normal_error_deg[2] < 91.0,
        "normal error {:?}",
        qem.neutral_normal_error_deg
    );
    assert!(qem.neutral_body_surface_error_m[0] * 10.0 < clus.neutral_body_surface_error_m[0]);
    assert_eq!(qem.nonmanifold_edges, 0);
    assert_eq!(qem.degenerate_triangles, 0);
    assert!(clus.nonmanifold_edges > 0);
    assert!(qem.folded_edge_pairs < clus.folded_edge_pairs);
    assert_eq!(qem.uv_nonfinite_components, 0);
    assert_eq!(qem.canonical_uv_degenerate_triangles, 1768);
    assert!(qem.uv_degenerate_triangles <= qem.canonical_uv_degenerate_triangles);
    assert!(qem.uv_seam_clusters > 0);
    assert!(qem.all_weights_normalized && qem.unweighted_vertices == 0);
    assert!(qem.max_weight_sum_error < 1e-4);
    for region in ["head_face", "ears_temples", "hands_fingers"] {
        let err = qem.neutral_region_surface_error_m.get(region).unwrap();
        assert!(err[0] < 0.004, "{region} mean {err:?}");
        assert!(err[2] < 0.012, "{region} max {err:?}");
    }
    let topo = character_studio::reduce::build_topology_with_algorithm(
        &pack,
        &state,
        5000,
        character_studio::reduce::ReductionAlgorithm::Qem,
    )
    .unwrap();
    assert_eq!(topo.body_source_triangles, 27596);
    assert_eq!(topo.body_triangles, 2784);
    let mats: std::collections::BTreeSet<u8> =
        topo.body_primitives.iter().map(|p| p.material).collect();
    assert!(mats.contains(&0) && mats.contains(&1) && mats.contains(&2) && mats.contains(&3));
    assert_eq!(topo.total_humanoid_triangles, 5000);
    assert!(
        topo.notes
            .iter()
            .any(|n| n.contains("23580 visible after stable garment mask"))
    );
    // Canonical source/rig preserved and morph correspondence reused.
    let after = evaluate(&pack, &state).unwrap().positions;
    assert_eq!(before, after);
    let mut other = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "human_female")
        .unwrap()
        .state
        .clone();
    other.parts = state.parts.clone();
    let (a, _) = character_studio::reduce::instantiate(&pack, &topo, &state, true).unwrap();
    let (b, _) = character_studio::reduce::instantiate(&pack, &topo, &other, true).unwrap();
    assert_ne!(a["body"][0].positions, b["body"][0].positions);
    // Export GLB matches selected topology counts, includes untouched rigid
    // weapons/shield, and validates animated output.
    let glb = character_studio::reduce::export_reduced_glb(
        &pack,
        &state,
        &topo,
        &[
            character_studio::reduce::ReducedAnimation {
                name: "walk_in_place",
                clip,
                variant_id: "in_place",
            },
            character_studio::reduce::ReducedAnimation {
                name: "walk_root_motion",
                clip,
                variant_id: "root_motion",
            },
        ],
    )
    .unwrap();
    let parsed = parse_glb(&glb.bytes).unwrap();
    let extras = &parsed.json["asset"]["extras"];
    assert_eq!(extras["reduction_algorithm"], "qem");
    assert_eq!(extras["reduced_triangles_humanoid"], 5000);
    assert_eq!(extras["visible_submitted_triangles"], 6064);
    assert_eq!(extras["untouched_triangles"], 1064);
    assert_eq!(
        parsed.json["skins"][0]["joints"].as_array().unwrap().len(),
        66
    );
    assert_eq!(parsed.json["animations"].as_array().unwrap().len(), 2);
    let accessors = parsed.json["accessors"].as_array().unwrap();
    let mut glb_tris = 0usize;
    for node in parsed.json["nodes"].as_array().unwrap() {
        if let Some(mi) = node.get("mesh").and_then(|v| v.as_u64()) {
            let mesh = &parsed.json["meshes"][mi as usize];
            for prim in mesh["primitives"].as_array().unwrap() {
                let ai = prim["indices"].as_u64().unwrap() as usize;
                glb_tris += accessors[ai]["count"].as_u64().unwrap() as usize / 3;
            }
        }
    }
    assert_eq!(glb_tris, 6064);
    // HTTP preview, algorithm validation, and export selection headers.
    let (app, _dir) = isolated_app("phase-cs06r-qem");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let body =
        serde_json::json!({"state": state, "target": 5000, "preview": true, "algorithm": "qem"});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/reduction HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.to_string().len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res["algorithm"], "qem");
    assert_eq!(
        res["counts"]["reduced"]["visible_submitted_triangles"],
        6064
    );
    assert_eq!(res["reduced"].as_array().unwrap().len(), 11);
    assert!(res["reduced"].as_array().unwrap().iter().all(|m| {
        m["rest_positions"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    }));
    let bad =
        serde_json::json!({"state": state, "target": 5000, "preview": true, "algorithm": "magic"});
    let (h, _) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/reduction HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            bad.to_string().len(),
            bad
        ),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}");
    let export_body = serde_json::to_string(&state).unwrap();
    let (h, bytes) = http_request_bytes(
        addr,
        format!(
            "POST /api/export?format=glb_reduced&target=5000&algorithm=clustering HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            export_body.len(),
            export_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.to_ascii_lowercase()
            .contains("x-character-studio-reduction-algorithm: clustering")
    );
    assert_eq!(&bytes[0..4], b"glTF");
}

#[test]
fn phase_cs06r_offline_dynamic_interchange_secondary_cloth_and_correctives() {
    let Some(pack) = load_pack() else { return };
    let mut state: CharacterState = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06r/dark_elf_corrected.json"
    ))
    .unwrap();
    // Enable both supported secondary chains with cloth+blouse still active.
    let f4: Value = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/f4/secondary_recipe.json"
    ))
    .unwrap();
    state.parts.remove("short_swept");
    state.parts.insert(
        "swept_ponytail".into(),
        f4["parts"]["swept_ponytail"].clone(),
    );
    state.dynamics.as_mut().unwrap().chains = vec!["swept_ponytail".into(), "belt_pouch".into()];
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let evaluation = evaluate(&pack, &state).unwrap();
    let cfg = state.dynamics.clone().unwrap();
    let specs = vec![
        character_studio::glb::GlbAnimation {
            name: "mixamo_walking__in_place".into(),
            clip,
            variant_id: "in_place",
        },
        character_studio::glb::GlbAnimation {
            name: "mixamo_walking__root_motion".into(),
            clip,
            variant_id: "root_motion",
        },
    ];
    // Standard animated GLB baseline remains live-solver-free and 66-joint.
    let standard =
        character_studio::glb::export_glb_with_animations(&pack, &state, &evaluation, &specs)
            .unwrap();
    let std_parsed = parse_glb(&standard.bytes).unwrap();
    assert_eq!(
        std_parsed.json["skins"][0]["joints"]
            .as_array()
            .unwrap()
            .len(),
        66
    );
    assert!(
        std_parsed.json["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["extras"]["namespaced_extension_joint"].as_bool() != Some(true))
    );
    assert!(
        standard
            .report
            .unsupported_effects
            .iter()
            .any(|e| e.contains("live_secondary_solver_not_exported"))
    );
    // Dynamic GLB: base skin stays 66; namespaced extension nodes/tracks are added.
    let dyn_export =
        character_studio::interchange::export_glb_dynamic(&pack, &state, &evaluation, &specs, &cfg)
            .unwrap();
    let summary =
        character_studio::interchange::parse_dynamic_glb_summary(&dyn_export.bytes).unwrap();
    assert_eq!(summary.base_joint_count, 66);
    assert_eq!(summary.skin_joint_count, 66);
    assert_eq!(summary.extension_joint_count, 10);
    assert!(
        summary
            .extension_nodes
            .iter()
            .all(|n| n["name"].as_str().unwrap().starts_with("las_ext_"))
    );
    for anim in &summary.animations {
        assert_eq!(anim["extension_channels"].as_u64().unwrap(), 20);
    }
    assert_eq!(summary.cloth_cache_entries.len(), 2);
    assert_eq!(
        summary.corrective_policy.as_deref(),
        Some("never_reapply_on_load_or_export")
    );
    assert!(
        summary
            .unsupported_effects
            .iter()
            .any(|e| e.contains("pose_driven_corrective_offsets_studio_only"))
    );
    assert!(
        summary
            .unsupported_effects
            .iter()
            .any(|e| e.contains("live_cloth_solver_not_embedded"))
    );
    let parsed_dyn = parse_glb(&dyn_export.bytes).unwrap();
    assert_eq!(
        parsed_dyn.json["skins"][0]["joints"]
            .as_array()
            .unwrap()
            .len(),
        66
    );
    assert_eq!(parsed_dyn.json["animations"].as_array().unwrap().len(), 2);
    // Offline cloth point-cache export + independent reconstruction.
    let cache = character_studio::interchange::export_cloth_cache(
        &pack,
        &state,
        clip,
        "in_place",
        clip.duration_s(),
        30.0,
        2,
        &state.cloth.clone().unwrap(),
    )
    .unwrap();
    assert_eq!(cache.format, "las.cloth_point_cache");
    assert_eq!(cache.schema_version, 1);
    assert_eq!(cache.topology.vertex_count, 221);
    assert_eq!(cache.topology.triangle_count, 384);
    assert_eq!(cache.topology.pinned_indices.len(), 15);
    assert_eq!(cache.topology.vertices_uv.len(), 221);
    assert_eq!(cache.proxies.frame_colliders.len(), cache.frames.len());
    assert!(cache.material.texture_file.is_some() && cache.material.texture_sha256.is_some());
    assert!(cache.source.units.contains("metres"));
    assert!(cache.source.space.contains("canonical_las"));
    assert!(cache.source.invalidate_on.len() >= 4);
    assert!(!cache.checksum_sha256.is_empty());
    let cache_bytes = serde_json::to_vec(&cache).unwrap();
    let reconstructed =
        character_studio::interchange::parse_and_reconstruct_cloth_cache(&cache_bytes).unwrap();
    assert!(reconstructed.checksum_valid);
    assert_eq!(reconstructed.frame_count, cache.frames.len());
    assert_eq!(reconstructed.triangle_count, 384);
    assert_eq!(reconstructed.pinned_count, 15);
    assert!(reconstructed.uvs_match_vertex_count);
    assert!(reconstructed.timestamps_strictly_increasing);
    assert!(reconstructed.max_normal_diff < 1e-5);
    let live = character_studio::cloth::simulate_cloth_looped(
        &pack,
        &state,
        clip,
        "in_place",
        clip.duration_s(),
        30.0,
        &state.cloth.clone().unwrap(),
        2,
    )
    .unwrap();
    assert_eq!(live.frames.len(), cache.frames.len());
    for (cf, lf) in cache.frames.iter().zip(&live.frames) {
        assert_eq!(cf.time_s, lf.time_s);
        assert_eq!(cf.positions, lf.positions);
        assert_eq!(cf.normals, lf.normals);
    }
    let uv_match: Vec<[f32; 2]> = pack.parts.get("knee_cloak").unwrap().mesh.uvs.clone();
    assert_eq!(reconstructed.frames[0].uvs, uv_match);
    // Invalidation identity changes with settings/recipe; tampering is rejected.
    let mut windy = state.cloth.clone().unwrap();
    windy.wind = [4.0, 0.0, 0.0];
    let cfg2 = character_studio::interchange::cloth_source_identity(
        &pack,
        &state,
        clip,
        "in_place",
        clip.duration_s(),
        30.0,
        2,
        &windy,
    )
    .unwrap();
    assert_ne!(cache.source.cache_key, cfg2.cache_key);
    let mut tampered: Value = serde_json::from_slice(&cache_bytes).unwrap();
    tampered["checksum_sha256"] = serde_json::json!("0000");
    assert!(
        character_studio::interchange::parse_and_reconstruct_cloth_cache(
            &serde_json::to_vec(&tampered).unwrap()
        )
        .is_err()
    );
    // HTTP export endpoints and standard compatibility.
    let (app, _dir) = isolated_app("phase-cs06r-interchange");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let export_body = serde_json::to_string(&state).unwrap();
    let (h, raw) = http_request_bytes(
        addr,
        format!(
            "POST /api/export?format=glb_dynamic&animation=mixamo_walking&variant=both HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            export_body.len(),
            export_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.to_ascii_lowercase()
            .contains("x-character-studio-dynamic-schema: las.character_studio.dynamic_glb v1")
    );
    assert!(
        h.to_ascii_lowercase()
            .contains("x-character-studio-dynamic-extension-joints: 10")
    );
    let http_summary = character_studio::interchange::parse_dynamic_glb_summary(&raw).unwrap();
    assert_eq!(http_summary.extension_joint_count, 10);
    let (h, raw) = http_request_bytes(
        addr,
        format!(
            "POST /api/export?format=cloth_cache&animation=mixamo_walking&variant=in_place&preroll_cycles=2 HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            export_body.len(),
            export_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert!(
        h.to_ascii_lowercase()
            .contains("x-character-studio-cloth-cache-format: las.cloth_point_cache v1")
    );
    let http_rec = character_studio::interchange::parse_and_reconstruct_cloth_cache(&raw).unwrap();
    assert!(http_rec.checksum_valid && http_rec.frame_count >= 28);
    // Canonical recipe state remains untouched by offline interchange exports.
    let after = evaluate(&pack, &state).unwrap().positions;
    assert_eq!(after, evaluation.positions);
}

#[test]
fn phase_f6b_reduction_tiers_morph_pose_metrics_and_glb() {
    let Some(pack) = load_pack() else { return };
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_male")
        .unwrap()
        .state
        .clone();
    for id in [
        "short_swept",
        "cc0_elegant_blouse",
        "knee_cloak",
        "belt_pouch",
        "wrist_bracer",
    ] {
        state.parts.insert(
            id.into(),
            part_config(pack.parts.get(id).unwrap(), true, "#B8A080", false),
        );
    }
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let before_canonical = evaluate(&pack, &state).unwrap().positions;
    let mut previous = usize::MAX;
    for tier in character_studio::reduce::TIERS {
        let m =
            character_studio::reduce::measure_reduction(&pack, &state, tier, Some(clip)).unwrap();
        eprintln!(
            "F6B tier {tier} reduced {} body {} rv {} neutral {:?} walk {:?} glb {} / {} gen {:.1} ms min_area {:.2e}",
            m.reduced_triangles_excl_weapons,
            m.topology_summary["body_triangles"],
            m.reduced_render_vertices,
            m.neutral_body_surface_error_m,
            m.walking_body_surface_error_m,
            m.glb_static_bytes,
            m.glb_animated_bytes,
            m.generation_ms,
            m.min_area_ratio
        );
        assert!(m.reduced_triangles_excl_weapons > 100);
        assert!(
            m.reduced_triangles_excl_weapons < previous,
            "tiers must decrease"
        );
        previous = m.reduced_triangles_excl_weapons;
        assert!(m.all_weights_normalized && m.unweighted_vertices == 0);
        assert!(
            m.neutral_body_surface_error_m[0].is_finite()
                && m.neutral_body_surface_error_m[2] < 0.25
        );
        assert!(m.walking_body_surface_error_m[0].is_finite());
        assert!(m.glb_static_bytes > 100_000);
        assert!(m.glb_animated_bytes > m.glb_static_bytes);
    }
    let topo = character_studio::reduce::build_topology(&pack, &state, 5000).unwrap();
    assert!(
        (topo.total_humanoid_triangles as f64 - 5000.0).abs() < 1500.0,
        "tier 5000 actual {}",
        topo.total_humanoid_triangles
    );
    let (meshes, _) = character_studio::reduce::instantiate(&pack, &topo, &state, false).unwrap();
    assert!(meshes.contains_key("body") && meshes.contains_key("short_swept"));
    let glb = character_studio::reduce::export_reduced_glb(
        &pack,
        &state,
        &topo,
        &[character_studio::reduce::ReducedAnimation {
            name: "walk",
            clip,
            variant_id: "in_place",
        }],
    )
    .unwrap();
    assert_eq!(&glb.bytes[0..4], b"glTF");
    let jl = u32::from_le_bytes(glb.bytes[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&glb.bytes[20..20 + jl]).unwrap();
    assert_eq!(json["skins"][0]["joints"].as_array().unwrap().len(), 66);
    assert!(json["animations"][0]["channels"].as_array().unwrap().len() > 10);
    assert_eq!(
        json["asset"]["extras"]["canonical_topology_preserved"],
        true
    );
    let after_canonical = evaluate(&pack, &state).unwrap().positions;
    assert_eq!(
        before_canonical, after_canonical,
        "canonical anatomy/state must remain untouched"
    );
    // Morph reuse: same reduced topology instantiates on a different preset.
    let mut other = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "human_female")
        .unwrap()
        .state
        .clone();
    other.parts = state.parts.clone();
    let (other_meshes, _) =
        character_studio::reduce::instantiate(&pack, &topo, &other, false).unwrap();
    assert_ne!(
        meshes["body"][0].positions,
        other_meshes["body"][0].positions
    );
    // HTTP endpoints.
    let (app, _dir) = isolated_app("phase-f6");
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let listener = std::net::TcpListener::bind(addr).unwrap();
    std::thread::spawn(move || {
        let _ = character_studio::api::serve(app, listener);
    });
    let body = serde_json::json!({"state": state, "target": 1000});
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/phase-f/reduction HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.to_string().len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let res: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(res["tier"], 1000);
    assert!(res["reduced_triangles_excl_weapons"].as_u64().unwrap() < 1500);
    let export_body = serde_json::to_string(&state).unwrap();
    let (h, bytes) = http_request_bytes(
        addr,
        format!(
            "POST /api/export?format=glb_reduced&target=1000 HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            export_body.len(),
            export_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}");
    assert_eq!(&bytes[0..4], b"glTF");
}

#[test]
fn phase_f6a_complete_character_export_metadata_grip_and_effects() {
    let Some(pack) = load_pack() else { return };
    let mut state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_male")
        .unwrap()
        .state
        .clone();
    for id in [
        "short_swept",
        "cc0_elegant_blouse",
        "sword_proxy",
        "shield_proxy",
        "belt_pouch",
        "wrist_bracer",
        "knee_cloak",
    ] {
        state.parts.insert(
            id.into(),
            part_config(pack.parts.get(id).unwrap(), true, "#B8A080", false),
        );
    }
    state.parts.get_mut("cc0_elegant_blouse").unwrap()["corrections"] = true.into();
    state.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 1.into();
    state.dynamics = Some(character_studio::secondary::SecondaryConfig {
        enabled: true,
        chains: vec!["swept_ponytail".into(), "belt_pouch".into()],
        ..Default::default()
    });
    state.cloth = Some(character_studio::cloth::ClothConfig::for_profile("linen").unwrap());
    let clip = pack.animations.get("mixamo_walking").unwrap();
    state.rig = Some(clip.sample_pose("in_place", 0.25).unwrap().to_value());
    let ev = evaluate(&pack, &state).unwrap();
    let specs = vec![
        character_studio::glb::GlbAnimation {
            name: "walk__root_motion".into(),
            clip,
            variant_id: "root_motion",
        },
        character_studio::glb::GlbAnimation {
            name: "walk__in_place".into(),
            clip,
            variant_id: "in_place",
        },
    ];
    let ex = character_studio::glb::export_glb_with_animations(&pack, &state, &ev, &specs).unwrap();
    assert_eq!(ex.report.modular_part_count, 7);
    assert_eq!(
        ex.report.corrective_profiles,
        vec!["blouse.fit.v1".to_string()]
    );
    assert_eq!(ex.report.cloth_parts, vec!["knee_cloak".to_string()]);
    assert_eq!(ex.report.secondary_extension_joint_count, 10);
    assert!(
        ex.report
            .unsupported_effects
            .iter()
            .any(|e| e.contains("live_cloth_solver_not_exported"))
    );
    assert!(
        ex.report
            .unsupported_effects
            .iter()
            .any(|e| e.contains("live_secondary_solver_not_exported"))
    );
    assert!(
        ex.report
            .unsupported_effects
            .iter()
            .any(|e| e.contains("pose_driven_corrective"))
    );
    let jl = u32::from_le_bytes(ex.bytes[12..16].try_into().unwrap()) as usize;
    let gltf: Value = serde_json::from_slice(&ex.bytes[20..20 + jl]).unwrap();
    assert_eq!(
        gltf["asset"]["extras"]["corrective_profiles"][0],
        "blouse.fit.v1"
    );
    assert_eq!(
        gltf["asset"]["extras"]["secondary_extension_joint_count"],
        10
    );
    assert_eq!(
        gltf["asset"]["extras"]["unsupported_effects"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // Complete recipe save persists equipment settings, dynamics and cloth.
    let saved = character_studio::export::export_state_json(&state).unwrap();
    assert!(saved.contains("\"dynamics\"") && saved.contains("\"cloth\""));
    let restored: CharacterState = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.cloth.as_ref().unwrap().profile, "linen");
    assert_eq!(restored.parts["sword_proxy"]["finger_closure"], 1.0);
    // Cloak material/UV is present in GLB and animation channels include finger closure.
    let names: Vec<&str> = gltf["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["name"].as_str())
        .collect();
    let finger_idx = names
        .iter()
        .position(|n| *n == "mixamorig:RightHandIndex2")
        .unwrap();
    assert!(
        gltf["animations"][0]["channels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["target"]["node"] == finger_idx && c["target"]["path"] == "rotation")
    );
    assert!(
        gltf["materials"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "part_knee_cloak"
                && m["pbrMetallicRoughness"]["baseColorTexture"].is_object())
    );
    assert_eq!(gltf["skins"][0]["joints"].as_array().unwrap().len(), 66);
}

#[test]
fn phase_cs06r_anatomical_grip_equipment_layers_and_bounds() {
    let Some(pack) = load_pack() else { return };
    let recipe: Value = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06r/dark_elf_corrected.json"
    ))
    .unwrap();
    let state: CharacterState = serde_json::from_value(recipe).unwrap();
    let rig_id = pack.rig.spec.rig_id.clone();
    let rest_state = rigged_state(&state, RigState::rest(&rig_id));
    let rest = evaluate(&pack, &rest_state).unwrap();
    let grip = rest.grip_pose.as_ref().expect("anatomical grip report");
    assert_eq!(grip.solver, "anatomical_handle_v1");
    assert!(
        grip.applied && grip.reachable && grip.joints.len() == 15,
        "{}",
        grip.note
    );
    assert_eq!(grip.joint_rotations_xyzw.len(), 15);
    assert_eq!(grip.fingers.len(), 4);
    assert_eq!(grip.thumb.as_ref().unwrap().contact_joints, 3);
    assert_eq!(grip.thumb.as_ref().unwrap().penetrating_joints, 0);
    for f in &grip.fingers {
        assert!(
            f.reachable && f.contact_joints >= 1 && f.penetrating_joints == 0,
            "{f:?}"
        );
        assert!(f.cumulative_flexion_deg > 60.0 && f.cumulative_flexion_deg < 180.0);
    }
    let diag = character_studio::f3::diagnose(&pack, &rest_state, &rest);
    let sword_eq = diag
        .equipment
        .iter()
        .find(|e| e["part_id"] == "sword_proxy")
        .unwrap();
    let contact = &sword_eq["grip_mesh_contact"];
    assert_eq!(contact["regions"]["palm"]["penetrating_vertices"], 0);
    assert!(
        contact["regions"]["palm"]["contact_vertices"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        contact["regions"]["digits"]["max_penetration_m"]
            .as_f64()
            .unwrap()
            < 0.004
    );
    assert!(
        contact["regions"]["thumb"]["max_penetration_m"]
            .as_f64()
            .unwrap()
            < 0.004
    );
    assert!(
        contact["regions"]["digits"]["contact_vertices"]
            .as_u64()
            .unwrap()
            > 20
    );
    assert!(sword_eq["within_handle_zone"].as_bool().unwrap());
    assert!(
        sword_eq["fingertip_handle_distance_max_m"]
            .as_f64()
            .unwrap()
            < 0.045
    );

    // Exterior layer semantics: corrected recipe anchors worn fixtures to the
    // blouse garment rather than a bare-body socket fallback.
    let anchors: BTreeMap<_, _> = rest
        .modular_parts
        .iter()
        .filter_map(|p| {
            p.wear_anchor.as_ref().map(|w| {
                (
                    p.id.clone(),
                    (
                        w.parent_part.clone(),
                        w.parent_joint.clone(),
                        w.fallback_to_body_socket,
                    ),
                )
            })
        })
        .collect();
    for id in ["wrist_bracer", "belt_pouch", "knee_cloak"] {
        let (parent, joint, fallback) = anchors.get(id).unwrap();
        assert_eq!(parent.as_deref(), Some("cc0_elegant_blouse"), "{id}");
        assert!(!*fallback, "{id}");
        assert!(joint.is_some(), "{id}");
    }
    // Legacy fallback remains loadable but explicitly labelled.
    let mut legacy = rest_state.clone();
    legacy.parts.get_mut("belt_pouch").unwrap()["attachment_mode"] = "surface".into();
    legacy.parts.get_mut("belt_pouch").unwrap()["attachment_parent"] = Value::Null;
    legacy.parts.get_mut("wrist_bracer").unwrap()["attachment_mode"] = "forearm".into();
    legacy.parts.get_mut("wrist_bracer").unwrap()["attachment_parent"] = Value::Null;
    legacy.parts.get_mut("knee_cloak").unwrap()["attachment_mode"] = "back_draped".into();
    legacy.parts.get_mut("knee_cloak").unwrap()["attachment_parent"] = Value::Null;
    let legacy_eval = evaluate(&pack, &legacy).unwrap();
    let pouch_anchor = legacy_eval
        .modular_parts
        .iter()
        .find(|p| p.id == "belt_pouch")
        .unwrap()
        .wear_anchor
        .as_ref()
        .unwrap();
    assert!(pouch_anchor.fallback_to_body_socket);
    assert!(pouch_anchor.label.contains("fallback"));

    // Layer validation: missing/hidden parent, self/cycle and slot conflict.
    let expect_err = |mut st: CharacterState, needle: &str| {
        let e = evaluate(&pack, &st).err().unwrap_or_default();
        assert!(e.contains(needle), "expected '{needle}' error, got '{e}'");
        let _ = &mut st;
    };
    let mut hidden_parent = rest_state.clone();
    hidden_parent.parts.get_mut("cc0_elegant_blouse").unwrap()["visible"] = false.into();
    expect_err(hidden_parent, "must be equipped and visible");
    let mut conflict = rest_state.clone();
    conflict.parts.get_mut("belt_pouch").unwrap()["attachment_parent"] = "sword_proxy".into();
    expect_err(conflict, "layer conflict");
    let mut cycle = rest_state.clone();
    cycle.parts.get_mut("cc0_elegant_blouse").unwrap()["attachment_parent"] = "belt_pouch".into();
    expect_err(cycle, "cycle");
    let mut self_parent = rest_state.clone();
    self_parent.parts.get_mut("belt_pouch").unwrap()["attachment_parent"] = "belt_pouch".into();
    expect_err(self_parent, "own attachment parent");

    // Recipe grip parameters persist and change geometry/presentation.
    let mut tuned = rest_state.clone();
    tuned.parts.get_mut("sword_proxy").unwrap()["grip_parameters"] = serde_json::json!({
        "version": 1, "thumb_opposition": 0.65, "handle_seat_offset_m": [0.0, 0.004, 0.0]
    });
    let saved = export_state_json(&tuned).unwrap();
    let restored: CharacterState = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        restored.parts["sword_proxy"]["grip_parameters"]["thumb_opposition"],
        0.65
    );
    assert_eq!(
        restored.parts["sword_proxy"]["grip_parameters"]["handle_seat_offset_m"][1],
        0.004
    );
    assert_eq!(
        restored.parts["belt_pouch"]["attachment_parent"],
        "cc0_elegant_blouse"
    );
    let tuned_eval = evaluate(&pack, &restored).unwrap();
    let tuned_grip = tuned_eval.grip_pose.as_ref().unwrap();
    assert_eq!(tuned_grip.thumb.as_ref().unwrap().opposition, 0.65);
    assert_ne!(
        tuned_eval
            .modular_parts
            .iter()
            .find(|p| p.id == "sword_proxy")
            .unwrap()
            .positions,
        rest.modular_parts
            .iter()
            .find(|p| p.id == "sword_proxy")
            .unwrap()
            .positions
    );
    // Half closure is an intentional partial grip, not an unreachable error.
    let mut half = rest_state.clone();
    half.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 0.5.into();
    let half_eval = evaluate(&pack, &half).unwrap();
    let half_grip = half_eval.grip_pose.as_ref().unwrap();
    assert!(half_grip.applied && half_grip.reachable);
    assert!(half_grip.note.contains("partial closure"));
    // Open closure disables the grip and restores the open hand.
    let mut open = rest_state.clone();
    open.parts.get_mut("sword_proxy").unwrap()["finger_closure"] = 0.into();
    let open_eval = evaluate(&pack, &open).unwrap();
    assert!(!open_eval.grip_pose.as_ref().unwrap().applied);
    assert_ne!(open_eval.positions, rest.positions);

    // Rigid handle, walking/attack/guard poses and body-shape compatibility.
    let clip = pack.animations.get("mixamo_walking").unwrap();
    let sword_distances = |ev: &Evaluation| -> Vec<f64> {
        let p = &ev
            .modular_parts
            .iter()
            .find(|q| q.id == "sword_proxy")
            .unwrap()
            .positions;
        let at =
            |i: usize| glam::DVec3::new(p[i * 3] as f64, p[i * 3 + 1] as f64, p[i * 3 + 2] as f64);
        [(0usize, 1usize), (0, 49), (1, 49), (50, 60), (60, 123)]
            .into_iter()
            .map(|(a, b)| at(a).distance(at(b)))
            .collect()
    };
    let rest_dists = sword_distances(&rest);
    for sample in [0.0, 0.25, 0.5, 0.75, 0.9] {
        let pose = clip.sample_pose("in_place", sample).unwrap();
        let st = rigged_state(&state, pose);
        let ev = evaluate(&pack, &st).unwrap();
        let g = ev.grip_pose.as_ref().unwrap();
        assert!(g.applied && g.reachable, "walk {sample}: {}", g.note);
        let d = sword_distances(&ev);
        for (a, b) in rest_dists.iter().zip(&d) {
            assert!((a - b).abs() < 1e-5, "handle must remain rigid");
        }
    }
    for entries in [
        vec![
            ("mixamorig:RightArm", 2, -55.),
            ("mixamorig:RightForeArm", 0, -80.),
        ],
        vec![
            ("mixamorig:RightArm", 0, 65.),
            ("mixamorig:RightForeArm", 2, -50.),
        ],
        vec![
            ("mixamorig:LeftArm", 0, -50.),
            ("mixamorig:LeftForeArm", 2, -70.),
        ],
    ] {
        let st = rigged_state(&state, pose_state(&rig_id, &entries));
        let ev = evaluate(&pack, &st).unwrap();
        assert!(ev.grip_pose.as_ref().unwrap().applied);
    }
    // Human female and supported height/weight extremes solve independently.
    let mut shapes = vec![
        pack.catalog
            .presets
            .iter()
            .find(|p| p.id == "human_female")
            .unwrap()
            .state
            .clone(),
    ];
    for (height, weight) in [(0.0, 0.0), (1.0, 1.0)] {
        let mut st = shapes[0].clone();
        st.macro_profile.height = height;
        st.macro_profile.weight = weight;
        st.macro_profile.muscle = weight;
        shapes.push(st);
    }
    for mut shape in shapes {
        shape.parts = state.parts.clone();
        let st = rigged_state(&shape, RigState::rest(&rig_id));
        let ev = evaluate(&pack, &st).unwrap();
        let g = ev.grip_pose.as_ref().unwrap();
        assert!(g.applied && g.reachable, "{}", g.note);
        assert_eq!(g.fingers.len(), 4);
        assert!(g.thumb.as_ref().unwrap().reachable);
    }
    // Bracer/sleeve and shield/sleeve rest layering corrected; no silent mask.
    let pairs: BTreeMap<(String, String), usize> = diag
        .part_pair_intersections
        .iter()
        .map(|p| ((p.a.clone(), p.b.clone()), p.intersecting_pairs))
        .collect();
    assert_eq!(
        pairs
            .get(&("cc0_elegant_blouse".into(), "wrist_bracer".into()))
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        pairs
            .get(&("cc0_elegant_blouse".into(), "shield_proxy".into()))
            .copied()
            .unwrap_or(0),
        0
    );
    // Shield attachment modes preserved; hand-gripped mode remains valid.
    let mut hand_shield = rest_state.clone();
    hand_shield.parts.get_mut("shield_proxy").unwrap()["attachment_mode"] = "hand_gripped".into();
    let hs = evaluate(&pack, &hand_shield).unwrap();
    let hs_pos = &hs
        .modular_parts
        .iter()
        .find(|p| p.id == "shield_proxy")
        .unwrap()
        .positions;
    let forearm_pos = &rest
        .modular_parts
        .iter()
        .find(|p| p.id == "shield_proxy")
        .unwrap()
        .positions;
    assert_ne!(hs_pos, forearm_pos);
}

#[test]
fn phase_f2_hair_pilot_fit_rigid_bind_colour_and_human_dark_elf() {
    let Some(pack) = load_pack() else { return };
    let hair = pack
        .parts
        .get("harvested_platinum_bob")
        .expect("harvested donor hair pilot");
    assert_eq!(hair.revision, 1);
    assert_eq!(hair.category, "hair");
    assert_eq!(hair.slots, vec!["hair".to_string()]);
    assert_eq!(hair.asset_pack, pack.asset_pack);
    assert_eq!(hair.topology_sha256, pack.topology_sha256);
    assert_eq!(hair.commercial_status, "experimental");
    assert_eq!(hair.license, "LOCAL-EVALUATION-ONLY");
    assert_eq!(hair.rigid_joint.as_deref(), Some("mixamorig:Head"));
    assert_eq!(hair.mesh.vertex_count, 11007);
    assert_eq!(hair.mesh.triangle_count, 9000);
    assert_eq!(hair.mesh.render_to_vertex.len(), 27000);
    assert_eq!(hair.bindings.len(), 11007);
    assert_eq!(hair.masked_triangles.len(), 0);
    assert_eq!(hair.masked_source_faces.len(), 0);
    assert_eq!(hair.weight_diagnostics.garment_vertices, 11007);
    assert_eq!(hair.weight_diagnostics.weighted_vertices, 11007);
    assert_eq!(hair.weight_diagnostics.unweighted_vertices, 0);
    assert_eq!(hair.weight_diagnostics.max_influences, 1);
    assert_eq!(hair.weight_diagnostics.weight_sum_min, 1.0);
    assert_eq!(hair.weight_diagnostics.weight_sum_max, 1.0);
    assert!(hair.material.double_sided);
    let head_idx = pack.rig.joint_by_name["mixamorig:Head"] as u16;
    assert!(
        hair.weights
            .iter()
            .all(|entries| entries == &vec![(head_idx, 1.0)])
    );
    if hair.textures.contains_key("diffuse") {
        assert!(hair.material.missing_textures.is_empty());
    } else {
        assert!(
            hair.material
                .missing_textures
                .iter()
                .any(|m| m.contains("diffuse"))
        );
    }
    let head_joint = &pack.rig.spec.joints[head_idx as usize];
    assert!(head_joint.weighted && !head_joint.leaf_marker);

    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    let hair_cfg = |tint: &str, mask: bool| {
        serde_json::json!({
            "version": hair.revision,
            "visible": true,
            "tint": tint,
            "hue_shift": 0,
            "saturation": 1.0,
            "brightness": 1.0,
            "wireframe": false,
            "apply_body_mask": mask,
        })
    };
    let mut human = base.clone();
    human.parts.insert(
        "harvested_platinum_bob".to_string(),
        hair_cfg("#D9C48A", true),
    );
    let human_ev = evaluate(&pack, &human).unwrap();
    assert_eq!(human_ev.positions, base_ev.positions);
    assert_eq!(human.topology_sha256, pack.topology_sha256);
    assert!(!human_ev.body_mask.apply);
    assert_eq!(human_ev.body_mask.masked_triangle_count, 0);
    assert_eq!(
        human_ev.parts_visible,
        vec!["harvested_platinum_bob".to_string()]
    );
    let hp = human_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_platinum_bob")
        .unwrap();
    assert!(hp.visible);
    assert_eq!(hp.positions.len(), 27000 * 3);
    assert_eq!(hp.normals.len(), 27000 * 3);
    assert!(hp.positions.iter().all(|v| v.is_finite()));
    assert!(hp.normals.iter().all(|v| v.is_finite()));
    assert!(
        (hp.bounds.min[0] - (-0.1025)).abs() < 0.005,
        "{:?}",
        hp.bounds
    );
    assert!((hp.bounds.max[0] - 0.1025).abs() < 0.005, "{:?}", hp.bounds);
    assert!((hp.bounds.min[2] - 1.36995).abs() < 0.01, "{:?}", hp.bounds);
    assert!((hp.bounds.max[2] - 1.63).abs() < 0.01, "{:?}", hp.bounds);

    // Hair and blouse slots are distinct and can be equipped together.
    let blouse = pack.parts.get("cc0_elegant_blouse").unwrap();
    let mut both = human.clone();
    both.parts.insert(
        "cc0_elegant_blouse".to_string(),
        part_config(blouse, true, "#FFFFFF", true),
    );
    let both_ev = evaluate(&pack, &both).unwrap();
    assert_eq!(both_ev.body_mask.masked_triangle_count, 4016);
    let both_hair = both_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_platinum_bob")
        .unwrap();
    assert!(both_hair.visible);

    // Dark elf female compatibility: pointed-ear head morph, same canonical topology.
    let elf_state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_female")
        .unwrap()
        .state
        .clone();
    let mut elf = elf_state.clone();
    elf.parts.insert(
        "harvested_platinum_bob".to_string(),
        hair_cfg("#C8CDD2", true),
    );
    let elf_ev = evaluate(&pack, &elf).unwrap();
    let ep = elf_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_platinum_bob")
        .unwrap();
    assert!(ep.visible);
    assert!(ep.positions.iter().all(|v| v.is_finite()));
    assert_eq!(elf.topology_sha256, pack.topology_sha256);
    assert_eq!(elf.detail["custom/elf-ear-point:left"], 1.0);
    assert!(!elf_ev.body_mask.apply);
    assert!(ep.bounds.max[2] > 1.6);

    // Rigid Head binding: head yaw moves the hair, preserves all inter-vertex
    // distances (single-bone rigid transform) and works in walk playback pose.
    let angle = 55.0_f64.to_radians() / 2.0;
    let mut posed = human.clone();
    posed.rig = Some(serde_json::json!({
        "rig_id": pack.rig.spec.rig_id,
        "pose": {"mixamorig:Head": {"rotation": [0.0, 0.0, angle.sin(), angle.cos()]}}
    }));
    let posed_ev = evaluate(&pack, &posed).unwrap();
    let pp = posed_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_platinum_bob")
        .unwrap();
    assert!(pp.positions.iter().all(|v| v.is_finite()));
    let mut max_move = 0.0f32;
    for i in 0..pp.positions.len() {
        max_move = max_move.max((pp.positions[i] - hp.positions[i]).abs());
    }
    assert!(
        max_move > 0.03,
        "head turn should move rigid hair: {max_move}"
    );
    let d_posed = ((pp.positions[0] - pp.positions[300]).powi(2)
        + (pp.positions[1] - pp.positions[301]).powi(2)
        + (pp.positions[2] - pp.positions[302]).powi(2))
    .sqrt();
    let d_rest = ((hp.positions[0] - hp.positions[300]).powi(2)
        + (hp.positions[1] - hp.positions[301]).powi(2)
        + (hp.positions[2] - hp.positions[302]).powi(2))
    .sqrt();
    assert!(
        (d_posed - d_rest).abs() < 1e-4,
        "rigid distance {d_posed} vs {d_rest}"
    );
    let walk_clip = pack.animations.get("mixamo_walking").unwrap();
    let walk_rig = walk_clip.sample_pose("in_place", 0.25).unwrap();
    let mut walk = human.clone();
    walk.rig = Some(walk_rig.to_value());
    let walk_ev = evaluate(&pack, &walk).unwrap();
    let wp = walk_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_platinum_bob")
        .unwrap();
    assert!(wp.positions.iter().all(|v| v.is_finite()));
    assert_eq!(walk_ev.rig.as_ref().unwrap().joints.len(), 66);

    // Colour/GLB material: diffuse texture embedded, tinted red factor, no body mask.
    let mut red = human.clone();
    red.parts.insert(
        "harvested_platinum_bob".to_string(),
        hair_cfg("#8E3B24", true),
    );
    let red_ev = evaluate(&pack, &red).unwrap();
    let export = export_glb(&pack, &red, &red_ev).unwrap();
    let parsed = parse_glb(&export.bytes).unwrap();
    let gltf = &parsed.json;
    assert_eq!(export.report.modular_part_count, 1);
    assert_eq!(gltf["meshes"].as_array().unwrap().len(), 2);
    assert_eq!(gltf["materials"].as_array().unwrap().len(), 5);
    let hair_node = gltf["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == "Part:harvested_platinum_bob")
        .unwrap();
    assert_eq!(hair_node["skin"], 0);
    assert_eq!(hair_node["extras"]["license"], "LOCAL-EVALUATION-ONLY");
    let mat = gltf["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "part_harvested_platinum_bob")
        .unwrap();
    assert_eq!(mat["doubleSided"], true);
    assert_eq!(mat["alphaMode"], "OPAQUE");
    let expected =
        character_studio::parts::effective_tint_linear_rgba("#8E3B24", 0.0, 1.0, 1.0, 1.0);
    let factor = mat["pbrMetallicRoughness"]["baseColorFactor"]
        .as_array()
        .unwrap();
    for k in 0..4 {
        assert!((factor[k].as_f64().unwrap() as f32 - expected[k]).abs() < 1e-5);
    }
    if hair.textures.contains_key("diffuse") {
        assert!(mat["pbrMetallicRoughness"]["baseColorTexture"]["index"].is_u64());
        assert_eq!(gltf["images"].as_array().unwrap().len(), 1);
        assert_eq!(gltf["textures"].as_array().unwrap().len(), 1);
        let img = &gltf["images"][0];
        assert_eq!(img["mimeType"], "image/png");
        let bv_idx = img["bufferView"].as_u64().unwrap() as usize;
        let bv = &gltf["bufferViews"][bv_idx];
        let off = bv["byteOffset"].as_u64().unwrap() as usize;
        let len = bv["byteLength"].as_u64().unwrap() as usize;
        assert_eq!(
            &parsed.bin[off..off + len],
            std::fs::read(hair.textures.get("diffuse").unwrap())
                .unwrap()
                .as_slice()
        );
    }
    eprintln!(
        "HAIR_PILOT verts={} tris={} render_verts={} max_head_turn_move={max_move:.3} color_ok=true",
        hair.mesh.vertex_count,
        hair.mesh.triangle_count,
        hair.mesh.render_to_vertex.len()
    );
}

#[test]
fn phase_h2_gemini_bob_pilot_fit_rigid_colour_and_human_dark_elf() {
    let Some(pack) = load_pack() else { return };
    let hair = pack
        .parts
        .get("harvested_gemini_bob")
        .expect("Gemini four-view harvested hair pilot");
    assert_eq!(hair.revision, 1);
    assert_eq!(hair.category, "hair");
    assert_eq!(hair.slots, vec!["hair".to_string()]);
    assert_eq!(hair.asset_pack, pack.asset_pack);
    assert_eq!(hair.topology_sha256, pack.topology_sha256);
    assert_eq!(hair.commercial_status, "experimental");
    assert_eq!(hair.license, "LOCAL-EVALUATION-ONLY");
    assert_eq!(hair.rigid_joint.as_deref(), Some("mixamorig:Head"));
    assert_eq!(hair.mesh.vertex_count, 5046);
    assert_eq!(hair.mesh.triangle_count, 9000);
    assert_eq!(hair.mesh.render_to_vertex.len(), 10508);
    assert_eq!(hair.bindings.len(), 5046);
    assert_eq!(hair.masked_triangles.len(), 0);
    assert_eq!(hair.weight_diagnostics.weighted_vertices, 5046);
    assert_eq!(hair.weight_diagnostics.unweighted_vertices, 0);
    assert_eq!(hair.weight_diagnostics.max_influences, 1);
    let head_idx = pack.rig.joint_by_name["mixamorig:Head"] as u16;
    assert!(
        hair.weights
            .iter()
            .all(|entries| entries == &vec![(head_idx, 1.0)])
    );
    assert!(hair.material.double_sided);

    let base = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let base_ev = evaluate(&pack, &base).unwrap();
    let cfg = |tint: &str| {
        serde_json::json!({
            "version": 1,
            "visible": true,
            "tint": tint,
            "hue_shift": 35.0,
            "saturation": 0.9,
            "brightness": 1.1,
            "wireframe": false,
            "apply_body_mask": true,
        })
    };
    let mut human = base.clone();
    human
        .parts
        .insert("harvested_gemini_bob".to_string(), cfg("#D9C48A"));
    let ev = evaluate(&pack, &human).unwrap();
    assert_eq!(ev.positions, base_ev.positions);
    assert_eq!(human.topology_sha256, pack.topology_sha256);
    assert!(!ev.body_mask.apply);
    assert_eq!(ev.modular_parts.len(), 3);
    let hp = ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_gemini_bob")
        .unwrap();
    assert!(hp.visible);
    assert_eq!(hp.positions.len(), 10508 * 3);
    assert!(hp.positions.iter().all(|v| v.is_finite()));
    assert!(hp.normals.iter().all(|v| v.is_finite()));
    assert!(
        (hp.bounds.min[0] - (-0.1025)).abs() < 0.005,
        "{:?}",
        hp.bounds
    );
    assert!((hp.bounds.max[0] - 0.1025).abs() < 0.005, "{:?}", hp.bounds);
    assert!(
        (hp.bounds.min[2] - 1.40497).abs() < 0.005,
        "{:?}",
        hp.bounds
    );
    assert!((hp.bounds.max[2] - 1.63).abs() < 0.01, "{:?}", hp.bounds);

    let elf_state = pack
        .catalog
        .presets
        .iter()
        .find(|p| p.id == "dark_elf_female")
        .unwrap()
        .state
        .clone();
    let mut elf = elf_state.clone();
    elf.parts
        .insert("harvested_gemini_bob".to_string(), cfg("#C8CDD2"));
    let elf_ev = evaluate(&pack, &elf).unwrap();
    let ep = elf_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_gemini_bob")
        .unwrap();
    assert!(ep.visible && ep.positions.iter().all(|v| v.is_finite()));
    assert_eq!(elf.topology_sha256, pack.topology_sha256);
    assert_eq!(elf.detail["custom/elf-ear-point:left"], 1.0);

    // Rigid Head binding on head turn and walk playback pose.
    let angle = 55.0_f64.to_radians() / 2.0;
    let mut posed = human.clone();
    posed.rig = Some(serde_json::json!({
        "rig_id": pack.rig.spec.rig_id,
        "pose": {"mixamorig:Head": {"rotation": [0.0, 0.0, angle.sin(), angle.cos()]}}
    }));
    let posed_ev = evaluate(&pack, &posed).unwrap();
    let pp = posed_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_gemini_bob")
        .unwrap();
    assert!(pp.positions.iter().all(|v| v.is_finite()));
    let mut max_move = 0.0f32;
    for i in 0..pp.positions.len() {
        max_move = max_move.max((pp.positions[i] - hp.positions[i]).abs());
    }
    assert!(
        max_move > 0.03,
        "head turn should move rigid hair: {max_move}"
    );
    let walk_clip = pack.animations.get("mixamo_walking").unwrap();
    let walk_rig = walk_clip.sample_pose("in_place", 0.25).unwrap();
    let mut walk = human.clone();
    walk.rig = Some(walk_rig.to_value());
    let walk_ev = evaluate(&pack, &walk).unwrap();
    let wp = walk_ev
        .modular_parts
        .iter()
        .find(|p| p.id == "harvested_gemini_bob")
        .unwrap();
    assert!(wp.positions.iter().all(|v| v.is_finite()));
    assert_eq!(walk_ev.rig.as_ref().unwrap().joints.len(), 66);
    eprintln!(
        "GEMINI_HAIR_PILOT verts={} tris={} render_verts={} max_head_turn_move={max_move:.3}",
        hair.mesh.vertex_count,
        hair.mesh.triangle_count,
        hair.mesh.render_to_vertex.len()
    );
}

#[test]
fn animation_studio_directional_locomotion_blend_contacts_families_and_constraints() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let dur = payload.timeline.duration_s;
    let looped = payload.timeline.looped;
    let base = &payload.config;
    let clips = &payload.clips;
    let n = pack.rig.spec.joints.len();
    let joint_idx = |name: &str| {
        pack.rig
            .spec
            .joints
            .iter()
            .position(|j| j.name == name)
            .unwrap()
    };

    // Derived clip set and templates are explicitly marked validation placeholders.
    assert_eq!(
        payload.directional_clip_set["status"],
        "derived_placeholder_validation"
    );
    assert_eq!(payload.directional_clip_set["clip_count"], 8);
    for (key, clip) in clips {
        if key.starts_with("locomotion_walk_") {
            assert!(clip.frames.len() == 30, "unexpected frame count for {key}");
        }
    }
    let families: Vec<&str> = payload
        .locomotion_families
        .iter()
        .map(|f| f.family_id.as_str())
        .collect();
    assert_eq!(
        families,
        vec![
            "civilian",
            "shielded",
            "two_handed",
            "dual_wielding",
            "shielded_combat"
        ]
    );
    for family in &families[..4] {
        for mode in ["four_cardinal", "eight_directional"] {
            let tpl = &payload.locomotion_templates[*family][mode];
            assert_eq!(tpl.status, "derived_placeholder_validation");
            assert_eq!(tpl.slots.len(), if mode == "four_cardinal" { 4 } else { 8 });
            assert!(tpl.stride_length_m > 1.0);
            for slot in &tpl.slots {
                assert!(clips.contains_key(&slot.clip_id));
            }
        }
        assert_eq!(
            payload.locomotion_templates[*family]["eight_directional"]
                .upper_override
                .is_some(),
            *family != "civilian"
        );
    }
    // Authored shielded combat family: four cardinal original cycles, no upper
    // override claims and no initial authored diagonals.
    let combat_info = payload
        .locomotion_families
        .iter()
        .find(|f| f.family_id == "shielded_combat")
        .unwrap();
    assert_eq!(combat_info.status, "original_authored_combat_locomotion_v1");
    assert_eq!(combat_info.modes, vec!["four_cardinal"]);
    let combat_tpl = &payload.locomotion_templates["shielded_combat"]["four_cardinal"];
    assert_eq!(combat_tpl.slots.len(), 4);
    assert_eq!(
        combat_tpl.slots[0].clip_id,
        "authored_combat_shielded_fwd_v1"
    );
    assert_eq!(
        combat_tpl.slots[1].clip_id,
        "authored_combat_shielded_right_v1"
    );
    assert_eq!(
        combat_tpl.slots[2].clip_id,
        "authored_combat_shielded_back_v1"
    );
    assert_eq!(
        combat_tpl.slots[3].clip_id,
        "authored_combat_shielded_left_v1"
    );
    assert!(combat_tpl.upper_override.is_none());
    assert!((combat_tpl.stride_length_m - 0.40).abs() < 1e-9);
    assert!((combat_tpl.cycle_duration_s - 0.5).abs() < 1e-9);
    assert!((combat_tpl.recommended_speed_m_s - 0.8).abs() < 1e-9);
    assert!(
        payload.combat_locomotion_clip_set["slot_clips"]
            .as_array()
            .unwrap()
            .len()
            == 4
    );
    assert_eq!(
        payload.combat_locomotion_clip_set["source_provenance"]["uses_v2bm"],
        false
    );

    let eval = |cfg: &pose_compose::CompositionConfig,
                t: f64,
                a: Option<&AttentionConfig>,
                k: Option<&IkContactConfig>| {
        let e = evaluate_studio(&pack, &state, clips, cfg, dur, looped, t, a, k, None).unwrap();
        assert!(e.positions.iter().all(|v| v.is_finite()));
        assert!(
            e.joint_heads
                .iter()
                .all(|p| p.iter().all(|v| v.is_finite()))
        );
        e
    };
    let mut cfg = base.clone();
    cfg.events.clear();
    let cycle = 30.0_f32 as f64 / 30.0;
    let stride = cfg.directional.as_ref().unwrap().stride_length_m;
    let speed = stride / cycle;

    let set_vel = |cfg: &mut pose_compose::CompositionConfig, deg: f64, speed: f64| {
        let r = deg.to_radians();
        let d = cfg.directional.as_mut().unwrap();
        d.velocity = [r.sin() * speed, r.cos() * speed];
        d.velocity_keys.clear();
    };

    // Phase advances by integrated actor-local distance / stride, independent of direction.
    set_vel(&mut cfg, 37.0, speed);
    let t_phase = 0.4 * cycle;
    let p37 = eval(&cfg, t_phase, None, None);
    let d37 = p37.directional.as_ref().unwrap();
    assert!(
        (d37.phase_cycles - 0.4).abs() < 1e-6,
        "phase {}",
        d37.phase_cycles
    );
    assert!((d37.distance_m - 0.4 * stride).abs() < 1e-4);
    assert!((d37.direction_deg - 37.0).abs() < 1e-6);
    assert!((d37.weights.iter().map(|w| w.weight).sum::<f64>() - 1.0).abs() < 1e-12);
    assert_eq!(d37.weights.len(), 2);
    assert!(d37.weights.iter().any(|w| (w.angle_deg - 0.0).abs() < 1e-6));
    assert!(
        d37.weights
            .iter()
            .any(|w| (w.angle_deg - 45.0).abs() < 1e-6)
    );
    set_vel(&mut cfg, 37.0, 0.6 * speed);
    let p37slow = eval(&cfg, t_phase, None, None);
    let assert_phase_half = |p: &character_studio::studio::StudioEvaluation| {
        let d = p.directional.as_ref().unwrap();
        assert!((d.phase_cycles - 0.24).abs() < 1e-6);
        assert!((d.speed_m_s - 0.6 * speed).abs() < 1e-6);
    };
    assert_phase_half(&p37slow);

    // Phase continuity across speed key changes (integrated distance, not re-timed clip speed).
    let mut keyed = cfg.clone();
    set_vel(&mut keyed, 0.0, 0.8);
    let d = keyed.directional.as_mut().unwrap();
    d.velocity_keys = vec![
        pose_compose::VelocityKey {
            time_s: 0.0,
            vx: 0.0,
            vy: 0.8,
        },
        pose_compose::VelocityKey {
            time_s: 0.5,
            vx: 0.0,
            vy: 1.6,
        },
        pose_compose::VelocityKey {
            time_s: 1.0,
            vx: 1.2,
            vy: 1.6,
        },
    ];
    let before = eval(&keyed, 0.499, None, None);
    let after = eval(&keyed, 0.501, None, None);
    let db = before.directional.as_ref().unwrap();
    let da = after.directional.as_ref().unwrap();
    let phase_step = (da.phase_cycles - db.phase_cycles + 1.0) % 1.0;
    let v_at = |t: f64| 0.8 + (1.6 - 0.8) * (t / 0.5);
    let expected_step = (v_at(0.499) + v_at(0.501)) * 0.5 / stride * 0.002;
    assert!(
        (phase_step - expected_step).abs() < 2e-5,
        "phase jump across speed key: {phase_step} vs {expected_step}"
    );
    assert!(da.speed_m_s > db.speed_m_s);
    let mid = eval(&keyed, 0.75, None, None).directional.unwrap();
    assert!(mid.direction_deg > 15.0 && mid.direction_deg < 25.0);
    assert!((mid.weights.iter().map(|w| w.weight).sum::<f64>() - 1.0).abs() < 1e-12);

    // Full 360 wrap: cardinal and eight-directional modes agree at cardinal headings,
    // and 359° ↔ 1° pose difference stays small with no angular jump.
    let mut four = base.clone();
    four.events.clear();
    four.directional = Some(
        payload.locomotion_templates["civilian"]["four_cardinal"]
            .clone()
            .into_config(&payload.directional),
    );
    for deg in [0.0, 90.0, 180.0, 270.0] {
        set_vel(&mut cfg, deg, speed);
        set_vel(&mut four, deg, speed);
        let a = eval(&cfg, 0.31, None, None);
        let b = eval(&four, 0.31, None, None);
        assert_eq!(a.directional.as_ref().unwrap().weights.len(), 1);
        assert_eq!(
            a.directional.as_ref().unwrap().weights[0].angle_deg,
            deg.rem_euclid(360.0)
        );
        let mut max_q = 0.0_f64;
        for (qa, qb) in a.composed.rotations.iter().zip(b.composed.rotations.iter()) {
            let mut dot: f64 = (0..4).map(|k| qa[k] * qb[k]).sum();
            if dot < 0.0 {
                dot = -dot;
            }
            max_q = max_q.max(dot.min(1.0).acos() * 2.0);
        }
        assert!(max_q < 1e-6, "cardinal {deg} four/eight mismatch {max_q}");
    }
    set_vel(&mut cfg, 359.0, speed);
    let p359 = eval(&cfg, 0.31, None, None);
    set_vel(&mut cfg, 1.0, speed);
    let p1 = eval(&cfg, 0.31, None, None);
    let w359 = &p359.directional.as_ref().unwrap().weights;
    let w1 = &p1.directional.as_ref().unwrap().weights;
    assert!(w359.iter().any(|w| (w.angle_deg - 315.0).abs() < 1e-6));
    assert!(w359.iter().any(|w| w.angle_deg.abs() < 1e-6));
    assert!(w1.iter().any(|w| w.angle_deg.abs() < 1e-6));
    assert!(w1.iter().any(|w| (w.angle_deg - 45.0).abs() < 1e-6));
    assert!(
        (p359.directional.as_ref().unwrap().phase_cycles
            - p1.directional.as_ref().unwrap().phase_cycles)
            .abs()
            < 1e-12
    );
    let mut wrap_angle = 0.0_f64;
    for (qa, qb) in p359
        .composed
        .rotations
        .iter()
        .zip(p1.composed.rotations.iter())
    {
        let mut dot: f64 = (0..4).map(|k| qa[k] * qb[k]).sum();
        if dot < 0.0 {
            dot = -dot;
        }
        wrap_angle = wrap_angle.max(dot.min(1.0).acos() * 2.0);
    }
    assert!(wrap_angle < 0.02, "wrap pose jump {wrap_angle}");

    // Directional transitions remain smooth when velocity direction rotates continuously.
    let mut turn = cfg.clone();
    let d = turn.directional.as_mut().unwrap();
    d.velocity_keys.clear();
    let mut keys = Vec::new();
    for i in 0..=80 {
        let tt = i as f64 * 0.05;
        let ang = (tt * 180.0).to_radians();
        keys.push(pose_compose::VelocityKey {
            time_s: tt,
            vx: ang.sin() * speed,
            vy: ang.cos() * speed,
        });
    }
    turn.directional.as_mut().unwrap().velocity_keys = keys;
    let mut prev_q: Option<Vec<pose_compose::Quat>> = None;
    let mut max_step_angle = 0.0_f64;
    for i in 1..320 {
        let t = i as f64 * 0.0125;
        let ev = eval(&turn, t, None, None);
        if let Some(prev) = prev_q.as_ref() {
            for (qa, qb) in prev.iter().zip(ev.composed.rotations.iter()) {
                let mut dot: f64 = (0..4).map(|k| qa[k] * qb[k]).sum();
                if dot < 0.0 {
                    dot = -dot;
                }
                max_step_angle = max_step_angle.max(dot.min(1.0).acos() * 2.0);
            }
        }
        prev_q = Some(ev.composed.rotations);
    }
    assert!(
        max_step_angle < 0.25,
        "directional turn jump {max_step_angle}"
    );

    // Foot contact stability + sliding metric for the forward derived cycle at matched stride speed.
    let left_toe = joint_idx("mixamorig:LeftToeBase");
    let right_toe = joint_idx("mixamorig:RightToeBase");
    set_vel(&mut cfg, 0.0, speed);
    let dir_vec = [0.0_f64, 1.0];
    let nsamples = 60usize;
    let mut samples = Vec::new();
    let mut min_height = f32::INFINITY;
    for k in 0..nsamples {
        let t = k as f64 * cycle / nsamples as f64;
        let ev = eval(&cfg, t, None, None);
        let l = ev.joint_heads[left_toe];
        let r = ev.joint_heads[right_toe];
        let h = l[2].min(r[2]) as f64;
        min_height = min_height.min(h as f32);
        samples.push((t, ev.directional.unwrap().distance_m, l, r));
    }
    let contact_thresh = (min_height as f64) + 0.03;
    let mut stance_samples = 0usize;
    let mut sliding_sum = 0.0_f64;
    let mut sliding_count = 0usize;
    let mut prev_adj: [Option<[f64; 2]>; 2] = [None, None];
    for (_, dist, l, r) in &samples {
        let feet = [l, r];
        let mut any_contact = false;
        for side in 0..2 {
            let p = feet[side];
            if (p[2] as f64) <= contact_thresh {
                any_contact = true;
                stance_samples += 1;
                let adj = [
                    p[0] as f64 + dir_vec[0] * dist,
                    p[1] as f64 + dir_vec[1] * dist,
                ];
                if let Some(prev) = prev_adj[side] {
                    sliding_sum += ((adj[0] - prev[0]).powi(2) + (adj[1] - prev[1]).powi(2)).sqrt();
                    sliding_count += 1;
                }
                prev_adj[side] = Some(adj);
            } else {
                prev_adj[side] = None;
            }
        }
        assert!(
            any_contact,
            "no toe in ground contact band at distance {dist}"
        );
    }
    let mean_slide = sliding_sum / sliding_count.max(1) as f64;
    eprintln!(
        "DIRECTIONAL_FEET min_height={min_height:.4} contact_thresh={contact_thresh:.4} stance_samples={stance_samples}/{nsamples} mean_stance_slide_per_sample={mean_slide:.5} max_turn_step={max_step_angle:.5} wrap_angle={wrap_angle:.5}"
    );
    assert!(
        mean_slide < 0.02,
        "forward stance foot slides too much: {mean_slide}"
    );

    // Family containment templates: overrides claim arm bones at priority 10; upper-body
    // actions at priority 20 override them, attention and right-hand IK remain independent.
    let mut shield_cfg = base.clone();
    shield_cfg.events.clear();
    shield_cfg.directional = Some(
        payload.locomotion_templates["shielded"]["eight_directional"]
            .clone()
            .into_config(&payload.directional),
    );
    set_vel(&mut shield_cfg, 45.0, speed);
    let left_arm = joint_idx("mixamorig:LeftArm");
    let right_arm = joint_idx("mixamorig:RightArm");
    let spine2 = joint_idx("mixamorig:Spine2");
    let att = payload.attention.clone();
    let ik_on = IkContactConfig {
        enabled: true,
        ..IkContactConfig::default()
    };
    let fam = eval(&shield_cfg, 0.62, Some(&att), Some(&ik_on));
    assert!(
        fam.claims[left_arm]
            .as_ref()
            .unwrap()
            .layer_id
            .starts_with("family:shielded")
    );
    assert_eq!(fam.claims[left_arm].as_ref().unwrap().priority, 10);
    assert!(fam.directional.as_ref().unwrap().upper_override_applied);
    assert_eq!(fam.attention.applied_joints.len(), 4);
    assert_eq!(fam.ik_contact.applied_joints.len(), 2);
    assert!(fam.ik_contact.target_error_m.unwrap() < 1e-4);
    // Target position is independent of movement direction.
    let mut shield_cfg2 = shield_cfg.clone();
    set_vel(&mut shield_cfg2, 225.0, speed);
    let fam2 = eval(&shield_cfg2, 0.62, Some(&att), Some(&ik_on));
    assert_eq!(
        fam.attention.target_position,
        fam2.attention.target_position
    );

    // Two-handed family claims both arms: right-hand IK blocked unless override allows constraints.
    let mut two = base.clone();
    two.events.clear();
    two.directional = Some(
        payload.locomotion_templates["two_handed"]["eight_directional"]
            .clone()
            .into_config(&payload.directional),
    );
    set_vel(&mut two, 180.0, speed);
    let blocked = eval(&two, 0.62, Some(&att), Some(&ik_on));
    assert!(
        blocked.claims[right_arm]
            .as_ref()
            .unwrap()
            .layer_id
            .starts_with("family:two_handed")
    );
    assert_eq!(blocked.ik_contact.skipped_claimed_joints.len(), 3);
    assert!(blocked.ik_contact.applied_joints.is_empty());
    assert_eq!(blocked.attention.applied_joints.len(), 4);
    let mut two_allow = two.clone();
    two_allow
        .directional
        .as_mut()
        .unwrap()
        .upper_override
        .as_mut()
        .unwrap()
        .allow_constraints = true;
    let allowed = eval(&two_allow, 0.62, Some(&att), Some(&ik_on));
    assert_eq!(allowed.ik_contact.applied_joints.len(), 2);
    assert!(
        allowed
            .attention
            .applied_joints
            .contains(&"mixamorig:Spine2".to_string())
    );

    // Demo upper-body action still resolves over the family override at equal joint claim.
    let mut family_action = base.clone();
    family_action.directional = Some(
        payload.locomotion_templates["two_handed"]["eight_directional"]
            .clone()
            .into_config(&payload.directional),
    );
    set_vel(&mut family_action, 315.0, speed);
    family_action.events[0].start_time = 0.0;
    let acted = eval(&family_action, 0.2, None, None);
    assert_eq!(
        acted.claims[right_arm].as_ref().unwrap().layer_id,
        "gesture"
    );
    assert_eq!(
        acted.claims[left_arm].as_ref().unwrap().layer_id,
        "family:two_handed"
    );
    assert!(
        acted
            .conflicts
            .iter()
            .any(|c| c.existing_layer == "family:two_handed" && c.winner_layer == "gesture")
    );
    assert!(
        acted.claims[spine2].is_none()
            || acted.claims[spine2].as_ref().unwrap().layer_id == "gesture"
    );

    // Dual-wielding family and four-cardinal mode smoke test.
    let mut dual = base.clone();
    dual.events.clear();
    dual.directional = Some(
        payload.locomotion_templates["dual_wielding"]["four_cardinal"]
            .clone()
            .into_config(&payload.directional),
    );
    set_vel(&mut dual, 270.0, speed);
    let dual_ev = eval(&dual, 0.62, Some(&att), Some(&ik_on));
    let dd = dual_ev.directional.as_ref().unwrap();
    assert_eq!(dd.mode, "four_cardinal");
    assert_eq!(dd.weights.len(), 1);
    assert_eq!(dd.weights[0].angle_deg, 270.0);
    assert_eq!(n, dual_ev.claims.len());
    assert_eq!(dual_ev.claims.len(), dual_ev.composed.rotations.len());
}

trait TemplateIntoConfig {
    fn into_config(
        self,
        base: &pose_compose::DirectionalLocomotionConfig,
    ) -> pose_compose::DirectionalLocomotionConfig;
}
impl TemplateIntoConfig for character_studio::studio::DirectionalTemplate {
    fn into_config(
        self,
        base: &pose_compose::DirectionalLocomotionConfig,
    ) -> pose_compose::DirectionalLocomotionConfig {
        pose_compose::DirectionalLocomotionConfig {
            family_id: self.family_id,
            family_label: self.family_label,
            status: self.status,
            mode: self.mode,
            slots: self.slots,
            stride_length_m: self.stride_length_m,
            phase_origin_cycles: base.phase_origin_cycles,
            velocity: base.velocity,
            velocity_keys: base.velocity_keys.clone(),
            velocity_interpolation: base.velocity_interpolation.clone(),
            idle_blend_speed_m_s: base.idle_blend_speed_m_s,
            direction_transition_ms: base.direction_transition_ms,
            movement_frame: base.movement_frame.clone(),
            actor_yaw_deg: base.actor_yaw_deg,
            upper_override: self.upper_override,
            proxies: self.proxies,
            notes: self.notes,
        }
    }
}

#[test]
fn animation_studio_ca3_followup_authored_combat_locomotion_and_upper_body_attack() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let joint_idx = |name: &str| joint_names.iter().position(|n| n == name).unwrap();
    let att_off = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..payload.ik_contact.clone()
    };
    let shield_off = ShieldTargetConfig {
        enabled: false,
        ..payload.shield_target.clone()
    };

    // Authored shielded combat metadata and clips.
    assert_eq!(
        payload.combat_locomotion_clip_set["status"],
        "original_authored_combat_locomotion_v1"
    );
    assert_eq!(
        payload.combat_locomotion_clip_set["source_provenance"]["uses_v2bm"],
        false
    );
    assert_eq!(
        payload.combat_locomotion_clip_set["source_provenance"]["uses_mixamo_clip_data"],
        false
    );
    assert!(
        payload.combat_locomotion_clip_set["max_ik_reach_clamp_m"]
            .as_f64()
            .unwrap()
            < 1e-9
    );
    for direction in ["forward", "backward", "right", "left"] {
        let diag = &payload.combat_locomotion_clip_set["diagnostics"][direction];
        assert!(diag["min_toe_height_m"].as_f64().unwrap().abs() < 1e-6);
        assert!(
            diag["mean_planted_stance_slide_m_per_frame"]
                .as_f64()
                .unwrap()
                < 1e-9
        );
        let yaw_min = diag["pelvis_facing_yaw_deg_min"].as_f64().unwrap();
        let yaw_max = diag["pelvis_facing_yaw_deg_max"].as_f64().unwrap();
        assert!(yaw_min > -4.0 && yaw_max < 4.0 && (yaw_max - yaw_min) < 8.0);
    }
    let combat_tpl = payload.locomotion_templates["shielded_combat"]["four_cardinal"].clone();
    assert_eq!(combat_tpl.slots.len(), 4);
    assert!(combat_tpl.upper_override.is_none());
    assert!((combat_tpl.stride_length_m - 0.4).abs() < 1e-9);
    assert!((combat_tpl.cycle_duration_s - 0.5).abs() < 1e-9);
    assert!((combat_tpl.recommended_speed_m_s - 0.8).abs() < 1e-9);
    assert_eq!(
        payload
            .clip_summaries
            .iter()
            .filter(|c| c.kind == "authored_combat_locomotion")
            .count(),
        4
    );

    // Runtime foot contacts, forward facing and independent targets for all
    // four authored directions on the fitted human reference.
    let cycle = combat_tpl.cycle_duration_s;
    let stride = combat_tpl.stride_length_m;
    let speed = combat_tpl.recommended_speed_m_s;
    let ltoe = joint_idx("mixamorig:LeftToeBase");
    let rtoe = joint_idx("mixamorig:RightToeBase");
    let lsh = joint_idx("mixamorig:LeftShoulder");
    let rsh = joint_idx("mixamorig:RightShoulder");
    let lup = joint_idx("mixamorig:LeftUpLeg");
    let rup = joint_idx("mixamorig:RightUpLeg");
    for deg in [0.0_f64, 90.0, 180.0, 270.0] {
        let rad = deg.to_radians();
        let dir = [rad.sin(), rad.cos()];
        let mut cfg = payload.config.clone();
        cfg.events.clear();
        let mut d = combat_tpl.clone().into_config(&payload.directional);
        d.velocity = [dir[0] * speed, dir[1] * speed];
        d.velocity_keys.clear();
        d.direction_transition_ms = 100.0;
        cfg.directional = Some(d);
        let nsamples = 24usize;
        let mut samples = Vec::new();
        let mut min_h = f64::INFINITY;
        for k in 0..nsamples {
            let t = k as f64 * cycle / nsamples as f64;
            let ev = evaluate_studio(
                &pack,
                &state,
                &payload.clips,
                &cfg,
                1.0,
                true,
                t,
                Some(&att_off),
                Some(&ik_off),
                Some(&shield_off),
            )
            .unwrap();
            let l = ev.joint_heads[ltoe];
            let r = ev.joint_heads[rtoe];
            let h = (l[2] as f64).min(r[2] as f64);
            min_h = min_h.min(h);
            let rv = [
                ev.joint_heads[rsh][0] - ev.joint_heads[lsh][0],
                ev.joint_heads[rsh][1] - ev.joint_heads[lsh][1],
            ];
            let hv = [
                ev.joint_heads[rup][0] - ev.joint_heads[lup][0],
                ev.joint_heads[rup][1] - ev.joint_heads[lup][1],
            ];
            let shoulder_yaw = (-rv[1] as f64).atan2(rv[0] as f64).to_degrees();
            let pelvis_yaw = (-hv[1] as f64).atan2(hv[0] as f64).to_degrees();
            assert!(
                shoulder_yaw.abs() < 15.0 && pelvis_yaw.abs() < 10.0,
                "deg {deg} yaw shoulder {shoulder_yaw} pelvis {pelvis_yaw}"
            );
            samples.push((
                ev.directional.unwrap().distance_m,
                [l[0] as f64, l[1] as f64, l[2] as f64],
                [r[0] as f64, r[1] as f64, r[2] as f64],
            ));
        }
        assert!(min_h > -0.01 && min_h < 0.01, "deg {deg} min_h {min_h}");
        let thresh = min_h + 0.025;
        let mut prev: [Option<[f64; 2]>; 2] = [None, None];
        let mut slide_sum = 0.0;
        let mut slide_n = 0usize;
        let mut contact = 0usize;
        for (dist, l, r) in &samples {
            let mut any = false;
            for (side, p) in [l, r].iter().enumerate() {
                if p[2] <= thresh {
                    any = true;
                    let adj = [p[0] + dir[0] * dist, p[1] + dir[1] * dist];
                    if let Some(prev_p) = prev[side] {
                        slide_sum +=
                            ((adj[0] - prev_p[0]).powi(2) + (adj[1] - prev_p[1]).powi(2)).sqrt();
                        slide_n += 1;
                    }
                    prev[side] = Some(adj);
                } else {
                    prev[side] = None;
                }
            }
            if any {
                contact += 1;
            }
        }
        assert_eq!(contact, nsamples, "deg {deg} contact coverage");
        let mean_slide = slide_sum / slide_n.max(1) as f64;
        assert!(
            mean_slide < 0.01,
            "deg {deg} authored stance foot slides {mean_slide}"
        );
        if deg == 90.0 {
            // Independent upper-body targets coexist with authored strafe.
            let mut cfg_indep = cfg.clone();
            cfg_indep.directional.as_mut().unwrap().velocity = [speed, 0.0];
            let att_on = AttentionConfig {
                enabled: true,
                ..payload.attention.clone()
            };
            let ik_on = IkContactConfig {
                enabled: true,
                target_mode: "world".into(),
                world_target: [0.25, 0.35, 1.1],
                ..payload.ik_contact.clone()
            };
            let shield_on = ShieldTargetConfig {
                enabled: true,
                target_mode: "world".into(),
                world_target: [-0.35, 0.35, 1.15],
                ..payload.shield_target.clone()
            };
            let ev = evaluate_studio(
                &pack,
                &state,
                &payload.clips,
                &cfg_indep,
                1.0,
                true,
                0.13,
                Some(&att_on),
                Some(&ik_on),
                Some(&shield_on),
            )
            .unwrap();
            assert_eq!(ev.attention.applied_joints.len(), 4);
            assert_eq!(ev.ik_contact.applied_joints.len(), 2);
            assert_eq!(ev.shield_target.applied_joints.len(), 2);
            assert!(ev.ik_contact.target_error_m.unwrap() < 1e-4);
            assert!(ev.shield_target.target_error_m.unwrap() < 1e-4);
            assert!(ev.claims.iter().all(|c| c.is_none()));
            assert!(ev.conflicts.is_empty());
        }
    }
    // Four-cardinal diagonal blending uses all four authored cycles without
    // requiring separate authored diagonal clips.
    let mut diag_cfg = payload.config.clone();
    diag_cfg.events.clear();
    let mut dd = combat_tpl.clone().into_config(&payload.directional);
    dd.velocity = [
        (45.0_f64).to_radians().sin() * speed,
        (45.0_f64).to_radians().cos() * speed,
    ];
    dd.velocity_keys.clear();
    diag_cfg.directional = Some(dd);
    let diag_ev = evaluate_studio(
        &pack,
        &state,
        &payload.clips,
        &diag_cfg,
        1.0,
        true,
        0.13,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
    )
    .unwrap();
    let dw = &diag_ev.directional.as_ref().unwrap().weights;
    assert_eq!(dw.len(), 2);
    assert!((dw.iter().map(|w| w.weight).sum::<f64>() - 1.0).abs() < 1e-12);
    assert!(dw.iter().any(|w| (w.angle_deg - 0.0).abs() < 1e-6));
    assert!(dw.iter().any(|w| (w.angle_deg - 90.0).abs() < 1e-6));
    // Stride matched to authored cycle: phase uses the authored stride.
    assert!(
        (diag_ev.directional.as_ref().unwrap().phase_cycles - (speed * 0.13 / stride) % 1.0).abs()
            < 1e-6
    );

    // Default tracked upper-body attack preserves hips/leg motion exactly
    // (including authored contact correction gating); full-body override still
    // claims lower body and freezes locomotion.
    let (defs, id) = character_studio::studio::load_attack_definitions(
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .unwrap();
    let def = defs.get(&id).unwrap().clone();
    assert_eq!(def.locomotion_policy, "upper_body_with_locomotion");
    let mut def_full = def.clone();
    def_full.locomotion_policy = "full_body_override".into();
    let mut base_cfg = payload.config.clone();
    base_cfg.events.clear();
    let cfg_move = character_studio::studio::ensure_attack_event(&base_cfg, &def, &joint_names);
    let cfg_full =
        character_studio::studio::ensure_attack_event(&base_cfg, &def_full, &joint_names);
    let extras_base = StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: Some(&payload.equipment),
        attack: Some(&def),
        actor_facing: None,
    };
    let ev_base = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &base_cfg,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras_base),
    )
    .unwrap();
    let ev_move = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras_base),
    )
    .unwrap();
    let extras_full = StudioExtras {
        attack: Some(&def_full),
        ..extras_base
    };
    let ev_full = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_full,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras_full),
    )
    .unwrap();
    for name in [
        "las_motion_root",
        "mixamorig:Hips",
        "mixamorig:LeftUpLeg",
        "mixamorig:RightUpLeg",
        "mixamorig:LeftLeg",
        "mixamorig:RightLeg",
        "mixamorig:LeftFoot",
        "mixamorig:RightFoot",
        "mixamorig:LeftToeBase",
        "mixamorig:RightToeBase",
    ] {
        let idx = joint_idx(name);
        let mut dot: f64 = (0..4)
            .map(|k| {
                ev_move.composed.rotations[idx][k] as f64
                    * ev_base.composed.rotations[idx][k] as f64
            })
            .sum();
        dot = dot.abs().min(1.0);
        let angle = dot.acos() * 2.0;
        assert!(angle < 1e-5, "{name} rotation changed {angle}");
        for k in 0..3 {
            assert!(
                (ev_move.composed.translations[idx][k] - ev_base.composed.translations[idx][k])
                    .abs()
                    < 1e-5,
                "{name} translation changed"
            );
            assert!(
                (ev_move.joint_heads[idx][k] - ev_base.joint_heads[idx][k]).abs() < 1e-5,
                "{name} head changed"
            );
        }
        assert!(
            ev_move.claims[idx].is_none()
                || !ev_move.claims[idx]
                    .as_ref()
                    .unwrap()
                    .layer_id
                    .starts_with("attack_timeline_")
        );
    }
    assert!((ev_move.locomotion_time_s - ev_base.locomotion_time_s).abs() < 1e-9);
    let left_up = joint_idx("mixamorig:LeftUpLeg");
    assert!(
        ev_full.claims[left_up]
            .as_ref()
            .unwrap()
            .layer_id
            .starts_with("attack_timeline_")
    );
    assert!(ev_full.locomotion_time_s < 1e-9);
}

#[test]
fn animation_studio_attention_smoothing_and_independent_shield_target() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let dur = payload.timeline.duration_s;
    let looped = payload.timeline.looped;
    let clips = &payload.clips;
    let joint_idx = |name: &str| {
        pack.rig
            .spec
            .joints
            .iter()
            .position(|j| j.name == name)
            .unwrap()
    };
    let att_on = payload.attention.clone();
    let att_off = AttentionConfig {
        enabled: false,
        ..att_on.clone()
    };
    let ik_on = IkContactConfig {
        enabled: true,
        ..IkContactConfig::default()
    };
    let shield_on = ShieldTargetConfig {
        enabled: true,
        target_mode: "world".into(),
        world_target: [-0.40, 0.34, 1.16],
        ..payload.shield_target.clone()
    };
    let mut cfg = payload.config.clone();
    // Starting from the base demo, use directional side/diagonal motion with all tracks active.
    cfg.events.clear();
    let eval = |c: &pose_compose::CompositionConfig,
                t: f64,
                att: Option<&AttentionConfig>,
                ik: Option<&IkContactConfig>,
                sh: Option<&ShieldTargetConfig>| {
        evaluate_studio(&pack, &state, clips, c, dur, looped, t, att, ik, sh).unwrap()
    };
    assert!(!payload.shield_target.enabled);
    assert_eq!(payload.shield_target.target_mode, "world");

    // Sideways and diagonal movement keep gaze, right hand and shield-hand targets independent.
    for (deg, speed) in [
        (45.0_f64, 1.2_f64),
        (90.0, 1.2),
        (135.0, 1.1),
        (225.0, 1.2),
        (270.0, 1.3),
        (315.0, 1.2),
    ] {
        let r = deg.to_radians();
        {
            let d = cfg.directional.as_mut().unwrap();
            d.velocity = [r.sin() * speed, r.cos() * speed];
            d.velocity_keys.clear();
        }
        let ev = eval(&cfg, 0.62, Some(&att_on), Some(&ik_on), Some(&shield_on));
        assert_eq!(ev.attention.applied_joints.len(), 4, "deg {deg}");
        assert_eq!(ev.ik_contact.applied_joints.len(), 2, "deg {deg}");
        assert_eq!(ev.shield_target.applied_joints.len(), 2, "deg {deg}");
        assert!(
            ev.ik_contact.target_error_m.unwrap() < 1e-4,
            "deg {deg} right hand"
        );
        assert!(
            ev.shield_target.target_error_m.unwrap() < 1e-4,
            "deg {deg} shield hand"
        );
        assert_eq!(ev.directional.as_ref().unwrap().weights.len(), 1);
        assert_eq!(ev.attention.target_position, att_on.target);
        assert_eq!(
            ev.shield_target.target_position.unwrap(),
            shield_on.world_target
        );
        let _ = joint_idx("mixamorig:LeftHand");
    }
    {
        let r = 90.0_f64.to_radians();
        let d = cfg.directional.as_mut().unwrap();
        d.velocity = [r.sin() * 1.2, r.cos() * 1.2];
    }

    // Head-relative shield target follows the composed head anchor (after attention) and clamps out-of-reach targets.
    let shield_head = ShieldTargetConfig {
        target_mode: "head_relative".into(),
        local_offset: [-0.32, 0.06, 0.22],
        ..shield_on.clone()
    };
    let sh_ev = eval(&cfg, 0.9, Some(&att_on), Some(&ik_on), Some(&shield_head));
    assert_eq!(
        sh_ev.shield_target.anchor_parent.as_deref(),
        Some("mixamorig:Head")
    );
    assert!(
        sh_ev.shield_target.applied_joints.len() == 2 || sh_ev.shield_target.clamped == Some(true)
    );
    assert!(sh_ev.shield_target.available);
    let far_shield = ShieldTargetConfig {
        enabled: true,
        target_mode: "world".into(),
        world_target: [-3.0, 0.0, 1.5],
        ..payload.shield_target.clone()
    };
    let far = eval(&cfg, 0.2, Some(&att_off), Some(&ik_on), Some(&far_shield));
    assert_eq!(far.shield_target.clamped, Some(true));
    assert_eq!(far.shield_target.reachable, Some(false));
    assert!(far.shield_target.target_error_m.unwrap() > 1.0);

    // Claims: shield guard claims the left arm and blocks shield target; gesture claims right arm and blocks right-hand IK.
    let base_demo = &payload.config;
    let block = evaluate_studio(
        &pack,
        &state,
        clips,
        base_demo,
        dur,
        looped,
        1.8,
        Some(&att_on),
        Some(&ik_on),
        Some(&shield_on),
    )
    .unwrap();
    assert!(
        block.claims[joint_idx("mixamorig:LeftArm")]
            .as_ref()
            .unwrap()
            .layer_id
            == "shield_guard"
    );
    assert_eq!(block.shield_target.skipped_claimed_joints.len(), 3);
    assert!(block.shield_target.applied_joints.is_empty());
    assert_eq!(block.ik_contact.applied_joints.len(), 2);
    let gesture = evaluate_studio(
        &pack,
        &state,
        clips,
        base_demo,
        dur,
        looped,
        0.62,
        Some(&att_on),
        Some(&ik_on),
        Some(&shield_on),
    )
    .unwrap();
    assert!(
        gesture.claims[joint_idx("mixamorig:RightArm")]
            .as_ref()
            .unwrap()
            .layer_id
            == "gesture"
    );
    assert!(gesture.ik_contact.applied_joints.is_empty());
    // Gesture leaves the left arm free for the independent shield target.
    assert_eq!(gesture.shield_target.applied_joints.len(), 2);

    // Shielded family claims left arm: shield target blocked unless allow_constraints is set.
    let mut shielded_cfg = payload.config.clone();
    shielded_cfg.directional = Some(
        payload.locomotion_templates["shielded"]["eight_directional"]
            .clone()
            .into_config(&payload.directional),
    );
    shielded_cfg.events.clear();
    let blocked_fam = evaluate_studio(
        &pack,
        &state,
        clips,
        &shielded_cfg,
        dur,
        looped,
        0.5,
        Some(&att_on),
        None,
        Some(&shield_on),
    )
    .unwrap();
    assert_eq!(blocked_fam.shield_target.skipped_claimed_joints.len(), 3);
    let mut allow_cfg = shielded_cfg.clone();
    allow_cfg
        .directional
        .as_mut()
        .unwrap()
        .upper_override
        .as_mut()
        .unwrap()
        .allow_constraints = true;
    let allowed_fam = evaluate_studio(
        &pack,
        &state,
        clips,
        &allow_cfg,
        dur,
        looped,
        0.5,
        Some(&att_on),
        None,
        Some(&shield_on),
    )
    .unwrap();
    assert_eq!(allowed_fam.shield_target.applied_joints.len(), 2);
    assert!(allowed_fam.shield_target.target_error_m.unwrap() < 1e-4);

    // Deterministic attention smoothing: static target unchanged; moving auto-orbit target gains lag,
    // wraps deterministically and never jumps at the angular seam.
    let static_ev = eval(&cfg, 0.5, Some(&att_on), None, Some(&payload.shield_target));
    assert_eq!(static_ev.attention.target_position, att_on.target);
    assert!(!static_ev.attention.smoothing_applied);
    let orbit_raw = AttentionConfig {
        enabled: true,
        auto_orbit: true,
        reaction_delay_s: 0.15,
        smoothing_tau_s: 0.0,
        smoothing_samples: 12,
        profile: "upper_body".into(),
        ..att_on.clone()
    };
    let orbit_smooth = AttentionConfig {
        smoothing_tau_s: 0.18,
        ..orbit_raw.clone()
    };
    let raw0 = eval(
        &cfg,
        0.62,
        Some(&orbit_raw),
        None,
        Some(&payload.shield_target),
    );
    let sm0 = eval(
        &cfg,
        0.62,
        Some(&orbit_smooth),
        None,
        Some(&payload.shield_target),
    );
    assert!(!raw0.attention.smoothing_applied);
    assert!(sm0.attention.smoothing_applied);
    let lag = ((sm0.attention.target_position[0] - raw0.attention.target_position[0]).powi(2)
        + (sm0.attention.target_position[1] - raw0.attention.target_position[1]).powi(2))
    .sqrt();
    assert!(lag > 0.02, "expected smoothing lag, got {lag}");
    let sm_loop = eval(
        &cfg,
        dur + 0.62,
        Some(&orbit_smooth),
        None,
        Some(&payload.shield_target),
    );
    let mut loop_pose_diff = 0.0_f64;
    for (a, b) in sm0
        .composed
        .rotations
        .iter()
        .zip(&sm_loop.composed.rotations)
    {
        for k in 0..4 {
            loop_pose_diff = loop_pose_diff.max((a[k] - b[k]).abs());
        }
    }
    assert!(
        loop_pose_diff < 1e-9,
        "smoothed loop mismatch {loop_pose_diff}"
    );
    assert!((sm0.attention.target_position[0] - sm_loop.attention.target_position[0]).abs() < 1e-9);
    // Sample 120 frames across the orbit and check yaw continuity / smoothing effect.
    let mut prev_raw_yaw: Option<f64> = None;
    let mut prev_sm_yaw: Option<f64> = None;
    let mut max_raw_step = 0.0_f64;
    let mut max_sm_step = 0.0_f64;
    let mut yaw_sum_sm = 0.0_f64;
    let mut yaw_sum_raw = 0.0_f64;
    for i in 0..120 {
        let t = i as f64 * dur / 120.0;
        let r = eval(
            &cfg,
            t,
            Some(&orbit_raw),
            None,
            Some(&payload.shield_target),
        )
        .attention
        .yaw_deg;
        let sm = eval(
            &cfg,
            t,
            Some(&orbit_smooth),
            None,
            Some(&payload.shield_target),
        )
        .attention
        .yaw_deg;
        if let Some(p) = prev_raw_yaw {
            max_raw_step = max_raw_step.max((r - p).abs());
            max_sm_step = max_sm_step.max((sm - prev_sm_yaw.unwrap()).abs());
        }
        prev_raw_yaw = Some(r);
        prev_sm_yaw = Some(sm);
        yaw_sum_raw += r;
        yaw_sum_sm += sm;
    }
    let _ = yaw_sum_sm;
    let _ = yaw_sum_raw;
    assert!(max_raw_step < 30.0, "raw yaw discontinuity {max_raw_step}");
    assert!(
        max_sm_step < 30.0,
        "smoothed yaw discontinuity {max_sm_step}"
    );
    assert!(
        max_sm_step <= max_raw_step + 0.5,
        "smoothing should not add yaw jumps {max_sm_step} vs {max_raw_step}"
    );
    eprintln!(
        "ATTENTION_SMOOTHING lag_m={lag:.4} max_yaw_step_raw={max_raw_step:.2} max_yaw_step_smoothed={max_sm_step:.2} loop_pose_diff={loop_pose_diff:.2e}"
    );

    // HTTP override exposes the independent shield target field.
    let (app, _dir) = isolated_app("studio-shield-http");
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let (h, b) = http_request(addr, "GET /api/studio/demo HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let demo: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(demo["shield_target"]["enabled"], false);
    assert_eq!(demo["attention"]["smoothing_tau_s"], 0.18);
    let body = serde_json::json!({
        "revision": 7, "state": state, "timeline_time": 0.62,
        "config_override": cfg, "timeline_duration_s": dur, "timeline_looped": looped,
        "attention_override": att_on, "ik_override": ik_on, "shield_target_override": shield_on
    })
    .to_string();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let ev: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(
        ev["shield_target"]["applied_joints"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(ev["shield_target"]["target_mode"], "world");
}

#[test]
fn animation_studio_manual_authoring_equipment_contact_and_http() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let n = pack.rig.spec.joints.len();
    let joint_idx = |name: &str| {
        pack.rig
            .spec
            .joints
            .iter()
            .position(|j| j.name == name)
            .unwrap()
    };
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let meta = payload
        .authored_clips
        .get("authored_sword_attack_v1")
        .expect("tracked authored clip")
        .clone();
    assert_eq!(meta.status, "original_authored_validation");
    assert_eq!(meta.source, "authored_in_animation_studio");
    assert_eq!(meta.keyframes.len(), 6);
    let labels: Vec<&str> = meta.keyframes.iter().map(|k| k.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "ready",
            "windup peak",
            "strike",
            "follow-through",
            "recovery",
            "ready end"
        ]
    );
    assert!(labels.iter().any(|l| l.contains("windup")));
    assert!(labels.iter().any(|l| l.contains("strike")));
    assert!(labels.iter().any(|l| l.contains("recovery")));
    assert_eq!(
        meta.keyframes.iter().map(|k| k.frame).collect::<Vec<_>>(),
        vec![0, 8, 14, 18, 24, 30]
    );

    let authored_map = payload.authored_clips.clone();
    let mut cfg = payload.config.clone();
    cfg.events = vec![pose_compose::LayerEvent {
        id: "authored_layer_authored_sword_attack_v1".into(),
        clip_id: "authored_sword_attack_v1".into(),
        start_time: 0.0,
        priority: 60,
        order: 10,
        blend_mode: pose_compose::BlendMode::Override,
        weight: 1.0,
        blend_in_s: 0.0,
        blend_out_s: 0.0,
        duration_s: Some(1.0),
        looped: false,
        speed: 1.0,
        mask: pack
            .rig
            .spec
            .joints
            .iter()
            .map(|j| {
                if j.name == "las_motion_root" {
                    0.0
                } else {
                    1.0
                }
            })
            .collect(),
        interrupt_group: Some("upper_body".into()),
        interrupt_previous: false,
        interrupt_blend_s: 0.2,
        suspend_locomotion: true,
        allow_constraints: false,
        retiming: Vec::new(),
    }];
    let att_off = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..payload.ik_contact.clone()
    };
    let shield_off = ShieldTargetConfig {
        enabled: false,
        ..payload.shield_target.clone()
    };
    let eval = |meta_map: &BTreeMap<String, AuthoredClipMeta>,
                c: &pose_compose::CompositionConfig,
                t: f64,
                att: &AttentionConfig,
                ik: &IkContactConfig,
                sh: &ShieldTargetConfig,
                eq_override: Option<&EquipmentConfig>,
                contact_override: Option<&ContactCorrectionConfig>| {
        let extras = StudioExtras {
            authored_clips: Some(meta_map),
            contact_correction: Some(contact_override.unwrap_or(&payload.contact_correction)),
            equipment: Some(&payload.equipment),
            equipment_override: eq_override,
            attack: None,
            actor_facing: None,
        };
        evaluate_studio_full(
            &pack,
            &state,
            &payload.clips,
            c,
            1.0,
            false,
            t,
            Some(att),
            Some(ik),
            Some(sh),
            Some(&extras),
        )
        .unwrap()
    };
    let root_idx = joint_idx("las_motion_root");
    let ltoe = joint_idx("mixamorig:LeftToeBase");
    let rtoe = joint_idx("mixamorig:RightToeBase");

    // Authored attack evaluation: windup/strike/recovery key labels, IK position/rotation,
    // shield facing, procedural equipment and grounded contacts.
    for (t, frame, label) in [
        (0.0, 0, "ready"),
        (8.0 / 30.0, 8, "windup peak"),
        (14.0 / 30.0, 14, "strike"),
        (24.0 / 30.0, 24, "recovery"),
    ] {
        let ev = eval(
            &authored_map,
            &cfg,
            t,
            &att_off,
            &ik_off,
            &shield_off,
            None,
            None,
        );
        let auth = ev.authored.as_ref().expect("authored evaluation metadata");
        assert_eq!(auth.clip_id, "authored_sword_attack_v1");
        assert_eq!(auth.frame, frame);
        assert_eq!(auth.label, label);
        assert_eq!(auth.keyframe_count, 6);
        let rh = auth.right_hand.as_ref().unwrap();
        assert!(rh.enabled && rh.target_error_m.unwrap() < 1e-4);
        assert!(rh.rotational_error_deg.unwrap() < 0.1);
        let sh = auth.left_shield.as_ref().unwrap();
        assert!(sh.enabled && sh.target_error_m.unwrap() < 1e-4);
        assert!(sh.rotational_error_deg.unwrap() < 0.1);
        assert_eq!(sh.rotation_clamped, Some(false));
        assert!(ev.equipment.sword.visible && ev.equipment.shield.visible);
        assert!(ev.equipment.sword.tip.is_some());
        assert!(ev.equipment.shield.facing_error_deg.unwrap() < 0.1);
        assert!(ev.contact_correction.enabled);
        assert_eq!(ev.contact_correction.applied_feet.len(), 2);
        assert!(ev.contact_correction.applied_feet.iter().all(|f| f.applied));
        assert!(ev.joint_heads[ltoe][2].abs() < 0.01 && ev.joint_heads[rtoe][2].abs() < 0.01);
        assert!(ev.joint_heads[root_idx][0].abs() < 1e-6);
        assert!(ev.joint_heads[root_idx][1].abs() < 1e-6);
        assert!(ev.joint_heads[root_idx][2].abs() < 1e-6);
        // Deterministic replay.
        let replay = eval(
            &authored_map,
            &cfg,
            t,
            &att_off,
            &ik_off,
            &shield_off,
            None,
            None,
        );
        assert_eq!(ev.composed, replay.composed);
        assert_eq!(
            ev.contact_correction.applied_feet.len(),
            replay.contact_correction.applied_feet.len()
        );
    }

    // Interpolation mode changes sampled in-between pose.
    let key14_before = eval(
        &authored_map,
        &cfg,
        14.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        None,
        None,
    );
    let mut step_map = authored_map.clone();
    step_map
        .get_mut("authored_sword_attack_v1")
        .unwrap()
        .keyframes[2]
        .interpolation = pose_compose::InterpolationMode::Step;
    let mut step_clips = payload.clips.clone();
    step_clips.insert(
        "authored_sword_attack_v1".into(),
        step_map["authored_sword_attack_v1"].pose_clip(n).unwrap(),
    );
    let step_extras = StudioExtras {
        authored_clips: Some(&step_map),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: None,
        attack: None,
        actor_facing: None,
    };
    let step16 = evaluate_studio_full(
        &pack,
        &state,
        &step_clips,
        &cfg,
        1.0,
        false,
        16.0 / 30.0,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&step_extras),
    )
    .unwrap();
    let mut step_max = 0.0_f64;
    for (a, b) in key14_before
        .composed
        .rotations
        .iter()
        .zip(step16.composed.rotations.iter())
    {
        for k in 0..4 {
            step_max = step_max.max((a[k] - b[k]).abs());
        }
    }
    assert!(
        step_max < 1e-9,
        "step interpolation must hold strike key: {step_max}"
    );
    let linear16 = eval(
        &authored_map,
        &cfg,
        16.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        None,
        None,
    );
    let mut linear_diff = 0.0_f64;
    for (a, b) in key14_before
        .composed
        .rotations
        .iter()
        .zip(linear16.composed.rotations.iter())
    {
        for k in 0..4 {
            linear_diff = linear_diff.max((a[k] - b[k]).abs());
        }
    }
    assert!(
        linear_diff > 1e-3,
        "blend frames should advance between keys"
    );

    // Wrist and shield orientation errors are distinct from positional errors and clamp anatomically.
    let mut clamp_map = authored_map.clone();
    {
        let k14 = &mut clamp_map
            .get_mut("authored_sword_attack_v1")
            .unwrap()
            .keyframes[2];
        let rh = k14.targets.get_mut("right_hand").unwrap();
        rh.orientation_xyzw = Some(pose_compose::quat_from_euler_deg_xyz(170.0, 0.0, 0.0));
        rh.max_rotation_deg = 5.0;
        let sh = k14.targets.get_mut("left_shield").unwrap();
        sh.max_rotation_deg = 5.0;
    }
    let clamped = eval(
        &clamp_map,
        &cfg,
        14.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        None,
        None,
    );
    let rhc = clamped
        .authored
        .as_ref()
        .unwrap()
        .right_hand
        .as_ref()
        .unwrap();
    assert!(rhc.target_error_m.unwrap() < 1e-4);
    assert!(rhc.rotation_clamped == Some(true));
    assert!(rhc.rotational_error_deg.unwrap() > 20.0);
    let shc = clamped
        .authored
        .as_ref()
        .unwrap()
        .left_shield
        .as_ref()
        .unwrap();
    assert!(shc.target_error_m.unwrap() < 1e-4);
    assert!(shc.rotation_clamped == Some(true));
    assert!(shc.rotational_error_deg.unwrap() > 5.0);

    // Equipment grip transforms override procedural proxy transforms and shield facing.
    let eq_override = EquipmentConfig {
        sword_grip: EquipmentGrip {
            local_translation: [0.01, 0.04, 0.0],
            local_rotation_xyzw: pose_compose::quat_from_euler_deg_xyz(0.0, 0.0, 25.0),
        },
        shield_grip: EquipmentGrip {
            local_translation: [0.015, 0.0, 0.0],
            local_rotation_xyzw: pose_compose::quat_from_euler_deg_xyz(0.0, 0.0, 15.0),
        },
        shield_facing_target: Some([0.14, 0.62, 1.30]),
        block_rotation_target: None,
        show_sword: true,
        show_shield: true,
    };
    let default_eq = eval(
        &authored_map,
        &cfg,
        14.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        None,
        None,
    );
    let edited_eq = eval(
        &authored_map,
        &cfg,
        14.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        Some(&eq_override),
        None,
    );
    let pos_delta = (0..3)
        .map(|k| {
            (edited_eq.equipment.sword.position[k] - default_eq.equipment.sword.position[k]).abs()
        })
        .fold(0.0_f64, f64::max);
    assert!(pos_delta > 0.01, "sword grip translation should move proxy");
    let q_dot: f64 = (0..4)
        .map(|k| {
            edited_eq.equipment.sword.orientation_xyzw[k]
                * default_eq.equipment.sword.orientation_xyzw[k]
        })
        .sum::<f64>()
        .abs()
        .clamp(0.0, 1.0);
    assert!(
        2.0 * q_dot.acos() > 0.2,
        "sword grip rotation should rotate proxy"
    );
    assert!(
        edited_eq
            .authored
            .as_ref()
            .unwrap()
            .left_shield
            .as_ref()
            .unwrap()
            .rotational_error_deg
            .unwrap()
            < 0.1
    );
    assert_eq!(
        edited_eq.equipment.shield_facing_target,
        Some([0.14, 0.62, 1.30])
    );

    // Claim-aware authored constraints and contact correction.
    let mut claim_cfg = cfg.clone();
    let leg_claim_id = "leg_claim_test";
    let mut leg_mask = vec![0.0; n];
    for name in [
        "mixamorig:LeftUpLeg",
        "mixamorig:LeftLeg",
        "mixamorig:LeftFoot",
        "mixamorig:RightUpLeg",
        "mixamorig:RightLeg",
        "mixamorig:RightFoot",
        "mixamorig:LeftArm",
        "mixamorig:LeftForeArm",
        "mixamorig:LeftHand",
    ] {
        leg_mask[joint_idx(name)] = 1.0;
    }
    claim_cfg.events.push(pose_compose::LayerEvent {
        id: leg_claim_id.into(),
        clip_id: "manual_family_two_handed_hold_v1".into(),
        start_time: 0.0,
        priority: 80,
        order: 5,
        blend_mode: pose_compose::BlendMode::Override,
        weight: 1.0,
        blend_in_s: 0.0,
        blend_out_s: 0.0,
        duration_s: Some(1.0),
        looped: false,
        speed: 1.0,
        mask: leg_mask,
        interrupt_group: None,
        interrupt_previous: false,
        interrupt_blend_s: 0.0,
        suspend_locomotion: false,
        allow_constraints: false,
        retiming: Vec::new(),
    });
    let claimed = eval(
        &authored_map,
        &claim_cfg,
        14.0 / 30.0,
        &att_off,
        &ik_off,
        &shield_off,
        None,
        None,
    );
    let ca = claimed.authored.as_ref().unwrap();
    assert_eq!(
        ca.left_shield
            .as_ref()
            .unwrap()
            .skipped_claimed_joints
            .len(),
        3
    );
    assert!(ca.left_shield.as_ref().unwrap().applied_joints.is_empty());
    assert!(
        claimed
            .contact_correction
            .applied_feet
            .iter()
            .all(|f| !f.applied && f.skipped_claim.as_deref() == Some(leg_claim_id))
    );

    // Contact grounding across body proportions preserves root and directional phase.
    let mut dir_cfg = payload.config.clone();
    let stride = payload
        .directional_clip_set
        .get("stride_length_m")
        .and_then(Value::as_f64)
        .unwrap();
    let cycle = payload
        .directional_clip_set
        .get("cycle_duration_s")
        .and_then(Value::as_f64)
        .unwrap();
    dir_cfg.events.clear();
    dir_cfg.directional.as_mut().unwrap().velocity = [0.0, stride / cycle];
    dir_cfg.directional.as_mut().unwrap().velocity_keys.clear();
    let contact_markers = ContactCorrectionConfig {
        enabled: true,
        markers: vec![FootContactMarker {
            id: "left_stance".into(),
            foot: "left".into(),
            start_time_s: 0.34 * cycle,
            end_time_s: 0.74 * cycle,
            anchor_position: None,
            ground_z: 0.0,
            weight: 1.0,
        }],
        max_vertical_correction_m: 0.15,
        max_horizontal_correction_m: 0.25,
        weight: 1.0,
    };
    let mut presets: Vec<(&str, CharacterState)> = vec![
        ("human_female", state.clone()),
        (
            "dark_elf_female",
            CharacterState::dark_elf_female(&pack.asset_pack, &pack.topology_sha256),
        ),
    ];
    let mut tall = state.clone();
    tall.macro_profile.height = 1.0;
    tall.macro_profile.weight = 0.0;
    tall.macro_profile.muscle = 0.0;
    let mut short = state.clone();
    short.macro_profile.height = 0.0;
    short.macro_profile.weight = 1.0;
    short.macro_profile.muscle = 0.5;
    presets.push(("tall_slender", tall));
    presets.push(("short_stocky", short));
    let att_off2 = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let contact_off = ContactCorrectionConfig {
        enabled: false,
        ..contact_markers.clone()
    };
    let mut before_errors = Vec::new();
    let mut after_errors = Vec::new();
    for (name, st) in &presets {
        let extras_off = StudioExtras {
            authored_clips: Some(&authored_map),
            contact_correction: Some(&contact_off),
            equipment: Some(&payload.equipment),
            equipment_override: None,
            attack: None,
            actor_facing: None,
        };
        let extras_on = StudioExtras {
            authored_clips: Some(&authored_map),
            contact_correction: Some(&contact_markers),
            equipment: Some(&payload.equipment),
            equipment_override: None,
            attack: None,
            actor_facing: None,
        };
        let t = 0.4 * cycle;
        let a = evaluate_studio_full(
            &pack,
            st,
            &payload.clips,
            &dir_cfg,
            1.0,
            false,
            t,
            Some(&att_off2),
            Some(&ik_off),
            Some(&shield_off),
            Some(&extras_off),
        )
        .unwrap();
        let b = evaluate_studio_full(
            &pack,
            st,
            &payload.clips,
            &dir_cfg,
            1.0,
            false,
            t,
            Some(&att_off2),
            Some(&ik_off),
            Some(&shield_off),
            Some(&extras_on),
        )
        .unwrap();
        let eb = a.joint_heads[ltoe][2].abs() as f64;
        let ea = b.joint_heads[ltoe][2].abs() as f64;
        assert!(ea < 1e-3, "{name} not grounded: {ea}");
        assert!(ea < eb, "{name} did not improve ({eb} -> {ea})");
        before_errors.push(eb);
        after_errors.push(ea);
        let root_diff = (0..3)
            .map(|k| (a.joint_heads[root_idx][k] - b.joint_heads[root_idx][k]).abs())
            .fold(0.0_f32, f32::max);
        assert!(root_diff < 1e-6, "{name} root moved {root_diff}");
        let phase_a = a.directional.as_ref().unwrap().phase_cycles;
        let phase_b = b.directional.as_ref().unwrap().phase_cycles;
        assert!((phase_a - phase_b).abs() < 1e-12);
        assert_eq!(a.active_layers.len(), b.active_layers.len());
    }
    let mean_before = before_errors.iter().sum::<f64>() / before_errors.len() as f64;
    let mean_after = after_errors.iter().sum::<f64>() / after_errors.len() as f64;
    eprintln!(
        "AUTHORING_CONTACT mean_before={mean_before:.4} mean_after={mean_after:.4} bodies={}",
        presets.len()
    );

    // Save/load original authored clips in an isolated local store and HTTP endpoints.
    let (app, dir) = isolated_app("studio-authoring-http");
    let store_dir = app.authored_clips_dir.clone();
    let mut saved_meta = meta.clone();
    saved_meta.keyframes[2].label = "strike edited".into();
    saved_meta.equipment.sword_grip.local_translation = [0.01, 0.04, 0.0];
    save_authored_clip_to_dir(&store_dir, saved_meta.clone(), n).unwrap();
    let (loaded, warnings) = load_authored_clips_from_dir(&store_dir, n);
    assert!(warnings.is_empty());
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].keyframes[2].label, "strike edited");
    assert_eq!(loaded[0].equipment.sword_grip.local_translation[1], 0.04);
    let mut bad = saved_meta.clone();
    bad.clip_id = "mixamo_walking__in_place".into();
    assert!(save_authored_clip_to_dir(&store_dir, bad, n).is_err());
    let mut bad_status = saved_meta.clone();
    bad_status.status = "derived_placeholder_validation".into();
    assert!(save_authored_clip_to_dir(&store_dir, bad_status, n).is_err());

    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let (h, b) = http_request(addr, "GET /api/studio/demo HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let demo: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(
        demo["authored_clips"]["authored_sword_attack_v1"]["keyframes"][2]["label"],
        "strike edited"
    );
    assert_eq!(demo["clips"].as_object().unwrap().len(), 20);
    let (h, b) = http_request(
        addr,
        "GET /api/studio/authored-clips HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let list: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(list["source_animations_immutable"], true);
    assert_eq!(list["clips"].as_array().unwrap().len(), 1);
    assert!(
        list["store_dir"]
            .as_str()
            .unwrap()
            .contains("authored_clips")
    );
    let (h, b) = http_request(addr, "GET /api/animations HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let anims: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(anims["animations"].as_array().unwrap().len(), 1);
    assert_eq!(anims["imported_count"], 0);
    let body = serde_json::to_string(&saved_meta).unwrap();
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/authored-clips HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let saved_resp: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(saved_resp["saved"], true);
    let del_body = r#"{"clip_id":"authored_sword_attack_v1"}"#;
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/authored-clips/delete HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            del_body.len(),
            del_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let del: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(del["deleted"], true);
    let (h, b) = http_request(addr, "GET /api/studio/demo HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let demo_restored: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(
        demo_restored["authored_clips"]["authored_sword_attack_v1"]["keyframes"][2]["label"],
        "strike"
    );
    let _ = std::fs::remove_dir_all(&store_dir);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn animation_studio_ca1_review_fixes_retime_fingerprint_events_and_cancel() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let (defs, id) = character_studio::studio::load_attack_definitions(
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .unwrap();
    assert_eq!(id, "attack_sword_slash_ca1_v1");
    let def = defs.get(&id).expect("tracked CA2 attack").clone();
    def.validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
        .unwrap();
    assert_eq!(def.schema_version, 1);
    assert_eq!(def.status, "ca2_offline_collision_validation");
    assert_eq!(def.source_clip_id, "authored_sword_attack_v1");
    assert_eq!(def.source_revision, 1);
    assert_eq!(
        def.source_content_fingerprint,
        character_studio::studio::source_content_fingerprint(
            "authored_sword_attack_v1",
            &payload.clips,
            &payload.authored_clips,
        )
    );
    assert!((def.source_end_s - 1.0).abs() < 1e-9);
    assert_eq!(
        def.sweep_interface.implementation_status,
        "ca2_offline_sweep"
    );
    let source_keys_before =
        serde_json::to_string(&payload.authored_clips["authored_sword_attack_v1"].keyframes)
            .unwrap();

    // Source revision / content fingerprint validation rejects stale references.
    let mut stale_authored = payload.authored_clips.clone();
    stale_authored
        .get_mut("authored_sword_attack_v1")
        .unwrap()
        .keyframes[2]
        .label = "changed source content".into();
    let err = def
        .validate(&pack.rig.spec, &payload.clips, &stale_authored)
        .unwrap_err();
    assert!(err.contains("source_content_fingerprint mismatch"), "{err}");
    let mut stale_rev = stale_authored.clone();
    stale_rev
        .get_mut("authored_sword_attack_v1")
        .unwrap()
        .revision = 2;
    assert!(
        def.validate(&pack.rig.spec, &payload.clips, &stale_rev)
            .is_err()
    );
    let mut missing_fp = def.clone();
    missing_fp.source_content_fingerprint.clear();
    assert!(
        missing_fp
            .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
            .is_err()
    );

    // Documented CA1 retime: 0.7 s windup + 0.4 s strike (1.1 s) -> 0.7 + 0.3 (1.0 s).
    let mut baseline = def.clone();
    baseline.markers[1].attack_time_s = 0.7;
    baseline.markers[2].attack_time_s = 1.1;
    baseline
        .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
        .unwrap();
    let base_eval = baseline.sample_at(0.85);
    assert!((base_eval.total_duration_s - 1.1).abs() < 1e-9);
    assert!((base_eval.source_time_s - 0.8125).abs() < 1e-9);
    assert_eq!(base_eval.segment_index, 1);
    assert_eq!(base_eval.segment_role, "strike");
    assert!((base_eval.playback_speed - 0.75).abs() < 1e-9);
    assert!((base_eval.source_frame - 24.375).abs() < 1e-6);
    assert!((base_eval.attack_frame - 25.5).abs() < 1e-6);
    assert_eq!(
        base_eval.active_window_semantics,
        "half_open_start_inclusive_end_exclusive"
    );
    // Active window source [0.3,0.8) maps to baseline attack [0.3, 0.833333...).
    let base_window = &base_eval.active_windows[0];
    assert!((base_window.attack_start_s - 0.3).abs() < 1e-9);
    assert!((base_window.attack_end_s - (0.7 + (0.1 / 0.3) * 0.4)).abs() < 1e-9);
    // Half-open boundary semantics: start inclusive, end exclusive.
    assert!(!base_eval.active_windows[0].active);
    assert!(baseline.sample_at(0.8).active_windows[0].active);
    let base_at_start = baseline.sample_at(0.3);
    assert!(base_at_start.active_windows[0].active);
    let base_at_end = baseline.sample_at(0.7 + (0.1 / 0.3) * 0.4);
    assert!(!base_at_end.active_windows[0].active);
    let base_before_end = baseline.sample_at(0.7 + (0.1 / 0.3) * 0.4 - 1e-4);
    assert!(base_before_end.active_windows[0].active);
    let base_follow = base_eval
        .events
        .iter()
        .find(|e| e.id == "sound_follow_through")
        .unwrap();
    assert!((base_follow.attack_time_s - (0.7 + (0.05 / 0.3) * 0.4)).abs() < 1e-9);
    let base_impact = base_eval
        .events
        .iter()
        .find(|e| e.id == "impact_blade")
        .unwrap();
    assert!((base_impact.attack_time_s - 0.4).abs() < 1e-9);
    assert!(base_impact.one_shot);

    let retimed_eval = def.sample_at(0.85);
    assert!((retimed_eval.total_duration_s - 1.0).abs() < 1e-9);
    assert!((retimed_eval.source_time_s - 0.85).abs() < 1e-9);
    assert_eq!(
        retimed_eval.active_window_semantics,
        "half_open_start_inclusive_end_exclusive"
    );
    assert!(def.sample_at(0.3).active_windows[0].active);
    assert!(!def.sample_at(0.8).active_windows[0].active);
    let follow = retimed_eval
        .events
        .iter()
        .find(|e| e.id == "sound_follow_through")
        .unwrap();
    assert!((follow.attack_time_s - 0.75).abs() < 1e-9);
    let at_075 = def.sample_at(0.75);
    assert!(at_075.can_cancel && at_075.in_recovery);
    assert!(!def.sample_at(0.8).can_cancel);
    assert!(!def.sample_at(0.9).can_cancel);
    assert!((retimed_eval.collision_shapes[0].windows[0].attack_start_s - 0.3).abs() < 1e-9);
    assert!(!def.sample_at(0.8).collision_shapes[0].windows[0].active);
    assert!(def.sample_at(0.4).collision_eligible);

    // Exact beginning/end events, adjacent simulation intervals, duplicate prevention and cancel.
    let mut edge = def.clone();
    edge.events = vec![
        character_studio::studio::AttackEventMarker {
            id: "ev_start".into(),
            label: "start".into(),
            kind: "impact".into(),
            source_time_s: 0.0,
            one_shot: true,
            payload: "start".into(),
        },
        character_studio::studio::AttackEventMarker {
            id: "ev_mid".into(),
            label: "mid".into(),
            kind: "sound".into(),
            source_time_s: 0.5,
            one_shot: true,
            payload: "mid".into(),
        },
        character_studio::studio::AttackEventMarker {
            id: "ev_end".into(),
            label: "end".into(),
            kind: "sound".into(),
            source_time_s: 1.0,
            one_shot: true,
            payload: "end".into(),
        },
    ];
    edge.validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
        .unwrap();
    assert_eq!(
        attack_events_at_time(&edge, 0.0)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_start"]
    );
    assert_eq!(
        attack_events_between(&edge, 0.0, 0.5)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_mid"]
    );
    assert_eq!(
        attack_events_between(&edge, 0.5, 1.0)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_end"]
    );
    assert!(attack_events_between(&edge, 0.0, 0.0).is_empty());
    let mut ledger = AttackEventLedger::default();
    assert_eq!(
        ledger
            .start(&edge, 0.0)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_start"]
    );
    assert!(ledger.advance(&edge, 0.0, 0.25).is_empty());
    assert!(ledger.advance(&edge, 0.0, 0.25).is_empty());
    assert_eq!(
        ledger
            .advance(&edge, 0.25, 0.5)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_mid"]
    );
    assert_eq!(
        ledger
            .advance(&edge, 0.5, 1.0)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_end"]
    );
    // Repeating or overlapping intervals never re-emits any one-shot marker.
    assert!(ledger.advance(&edge, 0.5, 1.0).is_empty());
    assert!(ledger.advance(&edge, 0.0, 1.0).is_empty());
    let mut ledger_mid = AttackEventLedger::default();
    assert_eq!(
        ledger_mid
            .start(&edge, 0.5)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_mid"]
    );
    assert_eq!(
        ledger_mid
            .advance(&edge, 0.5, 1.0)
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ev_end"]
    );
    ledger_mid.cancel();
    assert!(ledger_mid.advance(&edge, 0.0, 1.0).is_empty());

    // Cancellation disables future events and collision eligibility.
    let canceled_eval = def.sample_at_state(0.95, true);
    assert!(canceled_eval.canceled);
    assert!(!canceled_eval.events_enabled);
    assert!(!canceled_eval.collision_eligible);
    let mut canceled_ledger = AttackEventLedger::default();
    canceled_ledger.start(&edge, 0.0);
    canceled_ledger.cancel();
    assert!(canceled_ledger.advance(&edge, 0.0, 1.0).is_empty());

    // Strict map validation.
    let mut bad = def.clone();
    bad.markers[1].attack_time_s = 1.0;
    bad.markers[2].attack_time_s = 1.0;
    assert!(
        bad.validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
            .is_err()
    );
    let mut bad_source = def.clone();
    bad_source.source_end_s = 1.25;
    assert!(
        bad_source
            .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
            .is_err()
    );
    let mut bad_event = def.clone();
    bad_event.events[1].one_shot = false;
    assert!(
        bad_event
            .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
            .is_err()
    );
    let mut bad_instant = def.clone();
    bad_instant.collision_shapes[1].one_shot = false;
    assert!(
        bad_instant
            .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
            .is_err()
    );

    // Runtime composition retimes the immutable authored layer and exposes shape world transforms.
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let mut cfg = payload.config.clone();
    cfg.events = vec![character_studio::studio::attack_preview_event(
        &def,
        &joint_names,
    )];
    let att_off = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..payload.ik_contact.clone()
    };
    let shield_off = ShieldTargetConfig {
        enabled: false,
        ..payload.shield_target.clone()
    };
    let extras = StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: None,
        attack: Some(&def),
        actor_facing: None,
    };
    let ev = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg,
        def.total_duration_s(),
        false,
        0.85,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras),
    )
    .unwrap();
    let authored = ev.authored.as_ref().expect("authored retimed layer");
    assert!((authored.attack_time_s - 0.85).abs() < 1e-9);
    assert!((authored.source_time_s - 0.85).abs() < 1e-9);
    let attack = ev.attack.as_ref().expect("CA2 attack evaluation");
    assert!(attack.in_strike);
    assert!(!attack.collision_eligible);
    assert!(!attack.active_windows[0].active);
    let ev_mid = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg,
        def.total_duration_s(),
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras),
    )
    .unwrap();
    let attack_mid = ev_mid.attack.as_ref().expect("CA2 attack evaluation mid");
    assert!(attack_mid.collision_eligible);
    assert!(attack_mid.active_windows[0].active);
    assert_eq!(attack_mid.target_shapes.len(), 3);
    for sh in &attack.collision_shapes {
        assert!(sh.world_position.is_some(), "shape {} world pos", sh.id);
        assert!(sh.world_orientation_xyzw.is_some());
    }
    // Joint-attached shape follows final composed FK/IK joint frame.
    let mut joint_shape_def = def.clone();
    joint_shape_def.collision_shapes.push(
        character_studio::studio::AttackCollisionShapeInterface {
            id: "spine_joint_probe".into(),
            enabled: true,
            role: "hurtbox".into(),
            shape_type: "box".into(),
            attachment_kind: "joint".into(),
            attachment_joint: "mixamorig:Spine2".into(),
            socket: None,
            local_translation: [0.0; 3],
            local_rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            dimensions_m: [0.2, 0.2, 0.2],
            source_windows: Vec::new(),
            event_mode: "swept".into(),
            one_shot: true,
            instant_source_time_s: None,
        },
    );
    joint_shape_def
        .validate(&pack.rig.spec, &payload.clips, &payload.authored_clips)
        .unwrap();
    let joint_extras = StudioExtras {
        attack: Some(&joint_shape_def),
        ..extras
    };
    let ev_joint = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg,
        joint_shape_def.total_duration_s(),
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&joint_extras),
    )
    .unwrap();
    let probe = ev_joint
        .attack
        .as_ref()
        .unwrap()
        .collision_shapes
        .last()
        .unwrap();
    let spine_idx = pack
        .rig
        .spec
        .joints
        .iter()
        .position(|j| j.name == "mixamorig:Spine2")
        .unwrap();
    let sp = ev_joint.joint_heads[spine_idx];
    let wp = probe.world_position.unwrap();
    assert!(
        (wp[0] - sp[0] as f64).abs() < 1e-5
            && (wp[1] - sp[1] as f64).abs() < 1e-5
            && (wp[2] - sp[2] as f64).abs() < 1e-5
    );
    assert_eq!(
        serde_json::to_string(&payload.authored_clips["authored_sword_attack_v1"].keyframes)
            .unwrap(),
        source_keys_before
    );

    // Save/load versioned attack definition remains separate from source animations.
    let (app, animation_dir) = isolated_app("studio-ca1-http");
    let attack_dir = app.attack_definitions_dir.clone();
    let _ = std::fs::remove_dir_all(&attack_dir);
    let mut saved_def = def.clone();
    saved_def.markers[1].label = "strike start edited CA2".into();
    save_attack_definition_to_dir(
        &attack_dir,
        saved_def.clone(),
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .unwrap();
    let (loaded, warnings) = load_attack_definitions_from_dir(
        &attack_dir,
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].markers[1].label, "strike start edited CA2");
    assert_eq!(loaded[0].collision_shapes.len(), 3);
    assert_eq!(
        loaded[0].sweep_interface.implementation_status,
        "ca2_offline_sweep"
    );
    let mut bad_id_attack = saved_def.clone();
    bad_id_attack.attack_id = "../escape".into();
    assert!(
        save_attack_definition_to_dir(
            &attack_dir,
            bad_id_attack,
            &pack.rig.spec,
            &payload.clips,
            &payload.authored_clips,
        )
        .is_err()
    );

    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let (h, b) = http_request(
        addr,
        "GET /api/studio/attack-definitions HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let list: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(list["source_animations_immutable"], true);
    assert_eq!(
        list["tracked_example"]["markers"][1]["label"],
        "strike start (windup end)"
    );
    assert_eq!(
        list["definitions"][&def.attack_id]["markers"][1]["label"],
        "strike start edited CA2"
    );
    let (h, b) = http_request(addr, "GET /api/animations HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let anims: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(anims["animations"].as_array().unwrap().len(), 1);
    assert_eq!(anims["imported_count"], 0);
    let del_body = r#"{"attack_id":"attack_sword_slash_ca1_v1"}"#;
    let (h, b) = http_request(
        addr,
        &format!(
            "POST /api/studio/attack-definitions/delete HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            del_body.len(),
            del_body
        ),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let del: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(del["deleted"], true);
    let _ = std::fs::remove_dir_all(&animation_dir);
    let _ = std::fs::remove_dir_all(&attack_dir);
}

#[test]
fn animation_studio_ca2_collision_sweeps_scenarios_reference_and_http() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let (defs, id) = character_studio::studio::load_attack_definitions(
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .unwrap();
    let mut def = defs.get(&id).unwrap().clone();
    // CA2 offline sweep baseline remains the committed full-body attack pose;
    // CA3's tracked definition now defaults to upper-body-with-locomotion.
    def.locomotion_policy = "full_body_override".into();
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let mut cfg = payload.config.clone();
    cfg.events = vec![character_studio::studio::attack_preview_event(
        &def,
        &joint_names,
    )];
    let att_off = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..payload.ik_contact.clone()
    };
    let shield_off = ShieldTargetConfig {
        enabled: false,
        ..payload.shield_target.clone()
    };
    let extras = StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: None,
        attack: Some(&def),
        actor_facing: None,
    };
    let accuracy = character_studio::collision::SweepAccuracy {
        sample_spacing_m: def.sweep_interface.sample_spacing_m,
        max_rotation_per_step_deg: def.sweep_interface.max_rotation_per_step_deg,
        max_substeps: def.sweep_interface.max_substeps,
        max_time_step_s: def.sweep_interface.max_time_step_s,
    };
    let run = |d: &character_studio::studio::AttackDefinition,
               target: &character_studio::collision::TargetMannequinConfig,
               acc: character_studio::collision::SweepAccuracy,
               opts: &character_studio::collision::SweepOptions| {
        character_studio::studio::evaluate_attack_collision_for_definition(
            &pack,
            &state,
            &payload.clips,
            &cfg,
            Some(&att_off),
            Some(&ik_off),
            Some(&shield_off),
            &extras,
            d,
            target,
            acc,
            opts,
        )
        .unwrap()
    };
    let base_target = def.target_mannequin.clone();
    let contact = run(
        &def,
        &base_target,
        accuracy,
        &character_studio::collision::SweepOptions {
            compare_reference: true,
            ..Default::default()
        },
    );
    assert!(!contact.miss && contact.contacts.len() == 1);
    let hit = &contact.contacts[0];
    assert_eq!(hit.outcome, "hit");
    assert_eq!(hit.shape_id, "sword_blade_capsule");
    assert_eq!(hit.target_shape_id, "target_torso_box");
    assert!((hit.attack_time_s - 0.402993011).abs() < 1e-4);
    assert!(!contact.canceled && contact.collision_eligible);
    assert_eq!(
        contact.active_window_semantics,
        "half_open_start_inclusive_end_exclusive"
    );
    assert!(
        !contact.subdivision_budget_exhausted,
        "budget: samples={} substeps={} max={} windows={:?}",
        contact.samples_evaluated,
        contact.substeps_evaluated,
        contact.max_substeps,
        contact.windows
    );
    assert!(
        contact.samples_evaluated > 10 && contact.queries > 10 && contact.refinement_samples >= 1
    );
    assert!(!contact.sweep_samples.is_empty() && !contact.sweep_paths.is_empty());
    let refr = contact.reference.as_ref().expect("dense reference");
    assert!(
        refr.agreement && refr.contact_presence_match && refr.outcome_match,
        "{refr:?}"
    );
    assert!(!refr.subdivision_budget_exhausted, "{refr:?}");
    assert!(refr.max_contact_time_delta_s < 1e-3 && refr.max_contact_position_delta_m < 1e-3);

    // Insufficient reach miss.
    let far_target = character_studio::collision::TargetMannequinConfig {
        position_m: [0.0, 2.4, 0.0],
        ..base_target.clone()
    };
    let far = run(
        &def,
        &far_target,
        accuracy,
        &character_studio::collision::SweepOptions::default(),
    );
    assert!(far.miss && far.contacts.is_empty());

    // Attack passes over crouching target.
    let crouch_target = character_studio::collision::TargetMannequinConfig {
        crouch: 1.0,
        ..base_target.clone()
    };
    let crouch = run(
        &def,
        &crouch_target,
        accuracy,
        &character_studio::collision::SweepOptions::default(),
    );
    assert!(crouch.miss && crouch.contacts.is_empty());

    // Shield interception takes priority and reports blocked.
    let shield_target = character_studio::collision::TargetMannequinConfig {
        shield_blocking: true,
        ..base_target.clone()
    };
    let blocked = run(
        &def,
        &shield_target,
        accuracy,
        &character_studio::collision::SweepOptions::default(),
    );
    assert!(!blocked.miss && blocked.contacts.len() == 1);
    assert_eq!(blocked.contacts[0].outcome, "blocked");
    assert_eq!(blocked.contacts[0].target_shape_id, "target_shield_box");
    assert!(blocked.contacts[0].attack_time_s < contact.contacts[0].attack_time_s);

    // Moving target: stationary at 1.8 misses, moving into reach hits.
    let far_stationary = character_studio::collision::TargetMannequinConfig {
        position_m: [0.0, 1.8, 0.0],
        velocity_m_s: [0.0, 0.0],
        ..base_target.clone()
    };
    assert!(
        run(
            &def,
            &far_stationary,
            accuracy,
            &character_studio::collision::SweepOptions::default()
        )
        .miss
    );
    let moving = character_studio::collision::TargetMannequinConfig {
        position_m: [0.0, 1.8, 0.0],
        velocity_m_s: [0.0, -1.4],
        ..base_target.clone()
    };
    let moved = run(
        &def,
        &moving,
        accuracy,
        &character_studio::collision::SweepOptions {
            compare_reference: true,
            ..Default::default()
        },
    );
    assert!(!moved.miss);
    assert_eq!(moved.contacts[0].outcome, "hit");
    assert!(moved.reference.as_ref().unwrap().agreement);

    // Fast swing across a narrow target: detected and dense reference agrees.
    let narrow_target = character_studio::collision::TargetMannequinConfig {
        width_scale: 0.25,
        ..base_target.clone()
    };
    let narrow = run(
        &def,
        &narrow_target,
        accuracy,
        &character_studio::collision::SweepOptions {
            compare_reference: true,
            ..Default::default()
        },
    );
    assert!(!narrow.miss && narrow.contacts[0].outcome == "hit");
    assert!(narrow.reference.as_ref().unwrap().agreement);
    assert!(narrow.reference.as_ref().unwrap().max_contact_time_delta_s < 1e-3);

    // One-shot instant impact volume contact + repeated hit prevention via ledger.
    let mut instant_def = def.clone();
    for sh in &mut instant_def.collision_shapes {
        sh.enabled = sh.event_mode == "instant";
    }
    let instant_target = character_studio::collision::TargetMannequinConfig {
        position_m: [-0.08, 1.15, 0.0],
        ..base_target.clone()
    };
    let instant = run(
        &instant_def,
        &instant_target,
        accuracy,
        &character_studio::collision::SweepOptions::default(),
    );
    assert!(!instant.miss && instant.contacts.len() == 1);
    assert_eq!(instant.contacts[0].event_mode, "instant");
    assert!(instant.contacts[0].one_shot);
    assert!((instant.contacts[0].attack_time_s - 0.55).abs() < 1e-9);
    assert!(instant.samples_evaluated <= 3 && instant.queries == 3);
    let inc_instant = instant
        .instant_shapes
        .iter()
        .find(|x| x.shape_id == "sword_impact_sphere")
        .unwrap();
    assert!(inc_instant.eligible && inc_instant.status == "contact");
    // Re-evaluating the same attack instance with its hit ledger suppresses repeated hits.
    let repeat_opts = character_studio::collision::SweepOptions {
        already_hit_keys: instant.ledger_keys.clone(),
        ..Default::default()
    };
    let repeated = run(&instant_def, &instant_target, accuracy, &repeat_opts);
    assert!(repeated.miss && repeated.contacts.is_empty());
    assert!(repeated.previously_hit_suppressed >= 1);

    // Cancellation disables future events and collision eligibility.
    let canceled = run(
        &def,
        &base_target,
        accuracy,
        &character_studio::collision::SweepOptions {
            canceled: true,
            ..Default::default()
        },
    );
    assert!(
        canceled.canceled
            && !canceled.collision_eligible
            && canceled.miss
            && canceled.contacts.is_empty()
    );
    assert_eq!(canceled.samples_evaluated, 0);
    assert_eq!(canceled.queries, 0);

    // Budget saturation is reported honestly instead of silently dropping work.
    let tight = character_studio::collision::SweepAccuracy {
        sample_spacing_m: 0.001,
        max_rotation_per_step_deg: 1.0,
        max_substeps: 2,
        max_time_step_s: 0.05,
    };
    let saturated = run(
        &def,
        &base_target,
        tight,
        &character_studio::collision::SweepOptions::default(),
    );
    assert!(saturated.subdivision_budget_exhausted);
    assert!(!saturated.budget_exhausted_windows.is_empty());

    // Identical outcomes across differing (ignored) render frame rates.
    let mut fps_runs = Vec::new();
    for fps in [15.0, 30.0, 60.0, 144.0] {
        let opts = character_studio::collision::SweepOptions {
            render_fps: Some(fps),
            ..Default::default()
        };
        let r = run(&def, &base_target, accuracy, &opts);
        assert_eq!(r.presentation_fps_ignored, Some(fps));
        assert!(r.sampling_independent_of_render_fps);
        fps_runs.push((
            r.contacts.len(),
            r.samples_evaluated,
            r.queries,
            r.substeps_evaluated,
            r.contacts[0].attack_time_s,
            r.contacts[0].position,
        ));
    }
    assert!(fps_runs.windows(2).all(|w| w[0].0 == w[1].0
        && w[0].1 == w[1].1
        && w[0].2 == w[1].2
        && w[0].3 == w[1].3
        && w[0].4 == w[1].4));
    assert!(fps_runs.windows(2).all(|w| {
        w[0].5
            .iter()
            .zip(w[1].5.iter())
            .all(|(a, b)| (a - b).abs() < 1e-12)
    }));

    // HTTP offline collision endpoint and validation rejection.
    let (app, animation_dir) = isolated_app("studio-ca2-http");
    let attack_dir = app.attack_definitions_dir.clone();
    let _ = std::fs::remove_dir_all(&attack_dir);
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let post_collision = |body: &str| {
        http_request(
            addr,
            &format!(
                "POST /api/studio/collision/evaluate HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            ),
        )
    };
    let req = serde_json::json!({
        "revision": 7, "state": state, "timeline_time": 0.4,
        "config_override": cfg,
        "attention_override": att_off, "ik_override": ik_off, "shield_target_override": shield_off,
        "authored_clips_override": payload.authored_clips,
        "attack_override": def,
        "contact_correction_override": payload.contact_correction,
        "equipment_override": payload.equipment,
        "compare_reference": true, "render_fps": 144, "instance_id": "ca2-test-instance",
    });
    let (h, b) = post_collision(&serde_json::to_string(&req).unwrap());
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let resp: Value = serde_json::from_str(&b).unwrap();
    let ev = &resp["evaluation"];
    assert_eq!(resp["attack_definition_id"], "attack_sword_slash_ca1_v1");
    assert_eq!(ev["instance_id"], "ca2-test-instance");
    assert_eq!(ev["contacts"][0]["outcome"], "hit");
    assert_eq!(ev["contacts"][0]["shape_id"], "sword_blade_capsule");
    assert_eq!(ev["reference"]["agreement"], true);
    assert_eq!(ev["presentation_fps_ignored"].as_f64(), Some(144.0));
    assert_eq!(ev["sampling_independent_of_render_fps"], true);
    assert_eq!(ev["collision_eligible"], true);

    let mut shield_req = req.clone();
    shield_req["target_mannequin_override"] = serde_json::json!({"shield_blocking": true});
    let (h, b) = post_collision(&serde_json::to_string(&shield_req).unwrap());
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let shield_resp: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(
        shield_resp["evaluation"]["contacts"][0]["outcome"],
        "blocked"
    );
    assert_eq!(
        shield_resp["evaluation"]["contacts"][0]["target_shape_id"],
        "target_shield_box"
    );

    let mut canceled_req = req.clone();
    canceled_req["canceled"] = serde_json::json!(true);
    let (h, b) = post_collision(&serde_json::to_string(&canceled_req).unwrap());
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let canceled_resp: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(canceled_resp["evaluation"]["canceled"], true);
    assert_eq!(canceled_resp["evaluation"]["collision_eligible"], false);
    assert_eq!(
        canceled_resp["evaluation"]["contacts"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    let mut stale_req = req.clone();
    stale_req["attack_override"]["source_content_fingerprint"] =
        serde_json::json!("fnv1a64:0000000000000000");
    let (h, b) = post_collision(&serde_json::to_string(&stale_req).unwrap());
    assert!(h.starts_with("HTTP/1.1 422"), "{h}\n{b}");
    assert!(b.contains("source_content_fingerprint mismatch"), "{b}");
    let _ = std::fs::remove_dir_all(&animation_dir);
    let _ = std::fs::remove_dir_all(&attack_dir);
}

#[test]
fn animation_studio_ca3_locomotion_policy_and_export_parity_http() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let (defs, id) = character_studio::studio::load_attack_definitions(
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .unwrap();
    assert_eq!(id, "attack_sword_slash_ca1_v1");
    let def = defs.get(&id).unwrap().clone();
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let att_off = AttentionConfig {
        enabled: false,
        ..payload.attention.clone()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..payload.ik_contact.clone()
    };
    let shield_off = ShieldTargetConfig {
        enabled: false,
        ..payload.shield_target.clone()
    };
    let mut base_cfg = payload.config.clone();
    base_cfg.events.clear();

    // CA3 locomotion policy: full-body override claims lower body and freezes
    // locomotion; upper-body policy preserves both lower-body claims and
    // advancing locomotion time during the attack.
    // Tracked validation sword slash defaults to upper-body policy; keep an
    // explicit full-body override variant to verify both authored policies.
    assert_eq!(def.locomotion_policy, "upper_body_with_locomotion");
    let mut def_full = def.clone();
    def_full.locomotion_policy = "full_body_override".into();
    let cfg_full =
        character_studio::studio::ensure_attack_event(&base_cfg, &def_full, &joint_names);
    let def_move = def.clone();
    let cfg_move =
        character_studio::studio::ensure_attack_event(&base_cfg, &def_move, &joint_names);
    let left_up = joint_names
        .iter()
        .position(|n| n == "mixamorig:LeftUpLeg")
        .unwrap();
    let extras_full = StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: Some(&payload.equipment),
        attack: Some(&def_full),
        actor_facing: None,
    };
    let extras_move = StudioExtras {
        attack: Some(&def),
        ..extras_full.clone()
    };
    let ev_full = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_full,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras_full),
    )
    .unwrap();
    let ev_move = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&shield_off),
        Some(&extras_move),
    )
    .unwrap();
    assert!(
        ev_full
            .active_layers
            .iter()
            .any(|l| l.id.starts_with("attack_timeline_"))
    );
    assert!(
        ev_move
            .active_layers
            .iter()
            .any(|l| l.id.starts_with("attack_timeline_"))
    );
    assert_eq!(
        ev_full.claims[left_up]
            .as_ref()
            .map(|c| c.layer_id.starts_with("attack_timeline_")),
        Some(true)
    );
    assert!(
        !matches!(ev_move.claims[left_up].as_ref().map(|c| c.layer_id.as_str()), Some(l) if l.starts_with("attack_timeline_"))
    );
    assert!(ev_move.locomotion_time_s > ev_full.locomotion_time_s + 1e-6);
    let attack_event_full = &cfg_full.events[0];
    let attack_event_move = &cfg_move.events[0];
    assert!(attack_event_full.suspend_locomotion);
    assert!(!attack_event_move.suspend_locomotion);
    assert_eq!(attack_event_move.mask[left_up], 0.0);

    // Export HTTP endpoint: bundle, composed animation, attack definition,
    // root-motion policy, fingerprints, windows/events/phases, constraints,
    // equipment/sockets, collision outcomes and save/reload.
    let (app, animation_dir) = isolated_app("studio-ca3-http");
    let attack_dir = app.attack_definitions_dir.clone();
    let _ = std::fs::remove_dir_all(&attack_dir);
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let post = |path: &str, body: &str| {
        http_request(
            addr,
            &format!(
                "POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            ),
        )
    };
    let mut clean_cfg = payload.config.clone();
    clean_cfg.events.clear();
    let export_req = serde_json::json!({
        "revision": 0, "state": state, "mode": "bundle", "sample_fps": 30,
        "root_motion_policy": "preserve_source", "include_collision": true, "compare_reference": true,
        "config_override": clean_cfg, "attention_override": att_off, "ik_override": ik_off,
        "shield_target_override": shield_off, "equipment_override": payload.equipment,
        "contact_correction_override": payload.contact_correction,
        "authored_clips_override": payload.authored_clips, "attack_override": def,
        "target_mannequin_override": def.target_mannequin,
    });
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&export_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let bundle: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(bundle["format"], "gon.combat_authoring_export.v1");
    assert_eq!(bundle["schema_version"], 1);
    assert_eq!(bundle["reproducible"], true);
    assert_eq!(bundle["root_motion_policy"], "preserve_source");
    assert_eq!(bundle["rig"]["rig_id"], "las_mixamo_female_v1");
    assert!(
        bundle["rig"]["content_fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    assert_eq!(bundle["rig"]["joint_count"], 66);
    assert_eq!(
        bundle["source_animation"]["clip_id"],
        "authored_sword_attack_v1"
    );
    assert_eq!(
        bundle["source_animation"]["content_fingerprint"],
        def.source_content_fingerprint
    );
    assert_eq!(bundle["source_animation"]["preserved_immutable"], true);
    assert_eq!(
        bundle["attack_definition"]["attack_id"],
        "attack_sword_slash_ca1_v1"
    );
    assert_eq!(
        bundle["attack_definition"]["locomotion_policy"],
        "upper_body_with_locomotion"
    );
    assert_eq!(
        bundle["attack_definition"]["root_motion_policy"],
        "preserve_source"
    );
    assert_eq!(
        bundle["attack_definition"]["cancel_windows"][0]["id"],
        "cancel_late_strike"
    );
    assert_eq!(
        bundle["attack_definition"]["recovery_windows"][0]["id"],
        "recovery_tail"
    );
    let frames = bundle["composed_animation"]["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 31);
    assert_eq!(frames[0]["timeline_time_s"].as_f64(), Some(0.0));
    assert_eq!(frames[30]["timeline_time_s"].as_f64(), Some(1.0));
    let mut prev_t = -1.0;
    for (i, frame) in frames.iter().enumerate() {
        let t = frame["timeline_time_s"].as_f64().unwrap();
        assert!(t > prev_t && (t - i as f64 / 30.0).abs() < 1e-9);
        prev_t = t;
        assert_eq!(
            frame["composed_pose"]["rotations"]
                .as_array()
                .unwrap()
                .len(),
            66
        );
        assert_eq!(frame["claims"].as_array().unwrap().len(), 66);
        assert!(frame["constraints"].get("attention").is_some());
        assert!(frame["constraints"].get("ik_contact").is_some());
        assert!(frame["constraints"].get("shield_target").is_some());
        assert!(frame["constraints"].get("contact_correction").is_some());
        assert!(frame["equipment"]["sword"]["position"].is_array());
        assert!(frame["equipment"]["shield"]["position"].is_array());
        assert_eq!(frame["sockets"].as_array().unwrap().len(), 11);
        assert_eq!(frame["joint_heads"].as_array().unwrap().len(), 66);
        assert!(frame["attack"].is_object());
        assert!(
            !frame["attack"]["collision_shapes"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let blade = frame["attack"]["collision_shapes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "sword_blade_capsule")
            .unwrap();
        assert!(blade["world_position"][0].as_f64().unwrap().is_finite());
        assert!(
            blade["world_orientation_xyzw"][3]
                .as_f64()
                .unwrap()
                .is_finite()
        );
    }
    assert_eq!(frames[15]["attack"]["in_windup"], true);
    assert_eq!(frames[22]["attack"]["in_strike"], true);
    assert_eq!(frames[22]["attack"]["collision_eligible"], true);
    assert_eq!(frames[24]["attack"]["collision_eligible"], false);
    assert_eq!(frames[0]["attack"]["in_windup"], true);
    let events = bundle["composed_animation"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 4);
    assert!(events.iter().any(|e| e["id"] == "impact_blade"
        && (e["attack_time_s"].as_f64().unwrap() - 0.4).abs() < 1e-9
        && e["kind"] == "impact"));
    assert!(
        events.iter().any(|e| e["id"] == "sound_whoosh"
            && (e["attack_time_s"].as_f64().unwrap() - 0.35).abs() < 1e-9)
    );
    assert_eq!(
        bundle["composed_animation"]["windows"]["active"][0]["id"],
        "active_strike"
    );
    assert_eq!(
        bundle["composed_animation"]["windows"]["cancel"][0]["id"],
        "cancel_late_strike"
    );
    assert_eq!(
        bundle["composed_animation"]["windows"]["recovery"][0]["id"],
        "recovery_tail"
    );
    let col = &bundle["collision_evaluation"];
    assert_eq!(col["result_status"], "complete");
    assert_eq!(col["uncertain"], false);
    assert_eq!(col["incomplete"], false);
    assert_eq!(col["contacts"][0]["outcome"], "hit");
    assert_eq!(col["contacts"][0]["shape_id"], "sword_blade_capsule");
    assert!((col["contacts"][0]["attack_time_s"].as_f64().unwrap() - 0.402991899).abs() < 1e-4);
    assert_eq!(col["reference"]["agreement"], true);
    assert!(col["sweep_sample_count"].as_u64().unwrap() > 0);
    assert!(col.get("sweep_samples").is_none());

    // Separate composed-animation export and attack-definition export.
    let mut composed_req = export_req.clone();
    composed_req["mode"] = serde_json::json!("composed_animation");
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&composed_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let composed: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(composed["format"], "gon.composed_animation.v1");
    assert_eq!(composed["schema_version"], 1);
    assert_eq!(composed["sample_count"], 31);
    assert_eq!(composed["frames"].as_array().unwrap().len(), 31);
    assert_eq!(
        composed["attack_definition_id"],
        "attack_sword_slash_ca1_v1"
    );
    assert!(
        composed["attack_definition_fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    let mut attack_req = export_req.clone();
    attack_req["mode"] = serde_json::json!("attack_definition");
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&attack_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let attack_exp: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(attack_exp["format"], "gon.attack_definition_export.v1");
    assert_eq!(
        attack_exp["attack_definition"]["attack_id"],
        "attack_sword_slash_ca1_v1"
    );
    assert_eq!(
        attack_exp["attack_definition"]["source_content_fingerprint"],
        def.source_content_fingerprint
    );

    // Explicit root-motion policy: preserve vs strip linear root translation.
    let mut root_cfg = clean_cfg.clone();
    root_cfg.locomotion_clip_id = "mixamo_walking__root_motion".into();
    root_cfg.directional = None;
    let mut preserve_req = export_req.clone();
    preserve_req["config_override"] = serde_json::to_value(&root_cfg).unwrap();
    preserve_req["attack_override"] = serde_json::to_value(&def_move).unwrap();
    preserve_req["mode"] = serde_json::json!("composed_animation");
    preserve_req["include_collision"] = serde_json::json!(false);
    preserve_req["root_motion_policy"] = serde_json::json!("preserve_source");
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&preserve_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let preserve: Value = serde_json::from_str(&b).unwrap();
    let mut inplace_req = preserve_req.clone();
    inplace_req["root_motion_policy"] = serde_json::json!("in_place");
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&inplace_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let inplace: Value = serde_json::from_str(&b).unwrap();
    let root_i = joint_names
        .iter()
        .position(|n| n == "las_motion_root")
        .unwrap();
    let p_root = preserve["frames"][4]["composed_pose"]["translations"][root_i]
        .as_array()
        .unwrap();
    let i_root = inplace["frames"][4]["composed_pose"]["translations"][root_i]
        .as_array()
        .unwrap();
    assert!(
        p_root.iter().any(|v| v.as_f64().unwrap().abs() > 1e-4),
        "{p_root:?}"
    );
    assert!(i_root.iter().all(|v| v.as_f64().unwrap().abs() < 1e-12));
    assert_eq!(inplace["root_motion_policy"], "in_place");
    // Non-root rotations unchanged by root policy.
    assert_eq!(
        preserve["frames"][4]["composed_pose"]["rotations"],
        inplace["frames"][4]["composed_pose"]["rotations"]
    );
    let mut invalid_root = preserve_req.clone();
    invalid_root["root_motion_policy"] = serde_json::json!("bad_policy");
    let (h, _) = post(
        "/api/studio/export",
        &serde_json::to_string(&invalid_root).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}");

    // Save/reload versioned attack definition preserves new CA3 metadata.
    let mut saved_def = def.clone();
    saved_def.locomotion_policy = "upper_body_with_locomotion".into();
    saved_def.root_motion_policy = "in_place".into();
    let (h, b) = post(
        "/api/studio/attack-definitions",
        &serde_json::to_string(&saved_def).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let (h, b) = http_request(
        addr,
        "GET /api/studio/attack-definitions HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let listed: Value = serde_json::from_str(&b).unwrap();
    let reloaded = &listed["definitions"]["attack_sword_slash_ca1_v1"];
    assert_eq!(reloaded["locomotion_policy"], "upper_body_with_locomotion");
    assert_eq!(reloaded["root_motion_policy"], "in_place");
    assert_eq!(reloaded["sweep_interface"]["max_time_step_s"], 0.05);
    let loaded = load_attack_definitions_from_dir(
        &attack_dir,
        &pack.rig.spec,
        &payload.clips,
        &payload.authored_clips,
    )
    .0;
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].locomotion_policy, "upper_body_with_locomotion");
    assert_eq!(loaded[0].root_motion_policy, "in_place");
    let mut bad_def = def.clone();
    bad_def.locomotion_policy = "invalid_policy".into();
    let (h, _) = post(
        "/api/studio/attack-definitions",
        &serde_json::to_string(&bad_def).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 422"), "{h}");
    let _ = std::fs::remove_dir_all(&animation_dir);
    let _ = std::fs::remove_dir_all(&attack_dir);
}

#[test]
fn animation_studio_ca3_followup_actor_facing_angles_strafe_attack_and_export() {
    use character_studio::studio::{ActorFacingConfig, evaluate_attack_collision_for_definition};
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let state = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let joint_names: Vec<String> = pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let att_off = AttentionConfig {
        enabled: false,
        ..AttentionConfig::default()
    };
    let ik_off = IkContactConfig {
        enabled: false,
        ..IkContactConfig::default()
    };
    let sh_off = ShieldTargetConfig {
        enabled: false,
        ..ShieldTargetConfig::default()
    };
    let combat_tpl = payload.locomotion_templates["shielded_combat"]["four_cardinal"].clone();
    let mut base_cfg = payload.config.clone();
    base_cfg.events.clear();
    base_cfg.directional = Some(combat_tpl.into_config(&payload.directional));
    {
        let d = base_cfg.directional.as_mut().unwrap();
        d.velocity = [0.0, 0.8];
        d.velocity_keys.clear();
    }
    let rad = |yaw: f64| yaw.to_radians();
    let local_to_world = |yaw: f64, p: [f64; 3]| -> [f64; 3] {
        let a = rad(yaw);
        let (c, s) = (a.cos(), a.sin());
        [p[0] * c + p[1] * s, -p[0] * s + p[1] * c, p[2]]
    };
    let q_angle = |a: [f64; 4], b: [f64; 4]| -> f64 {
        let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])
            .abs()
            .clamp(0.0, 1.0);
        2.0 * dot.acos()
    };
    let q_from_yaw = |yaw: f64| -> [f64; 4] {
        let h = -rad(yaw) * 0.5;
        [0.0, 0.0, h.sin(), h.cos()]
    };

    // 1. Target-facing at eight world angles with independent gaze / weapon /
    // shield world targets rotated from actor-local points: anatomical local
    // pose is invariant (no double rotation), world outputs rotate exactly once.
    let attention_local = [0.28, 0.72, 1.52];
    let ik_local = [0.22, 0.28, 1.28];
    let shield_local = [-0.25, 0.32, 1.15];
    let shield_face_local = [0.18, 0.62, 1.30];
    let base_attention = AttentionConfig {
        enabled: true,
        profile: "upper_body".into(),
        target: attention_local,
        deadzone_deg: 0.0,
        cone_half_angle_deg: 179.0,
        max_yaw_deg: 80.0,
        max_pitch_deg: 60.0,
        ..AttentionConfig::default()
    };
    let base_ik = IkContactConfig {
        enabled: true,
        chain: "right_arm".into(),
        target_mode: "world".into(),
        world_target: ik_local,
        weight: 1.0,
        max_rotation_deg: 180.0,
        ..IkContactConfig::default()
    };
    let base_shield = ShieldTargetConfig {
        enabled: true,
        target_mode: "world".into(),
        world_target: shield_local,
        facing_target: Some(shield_face_local),
        weight: 1.0,
        max_rotation_deg: 120.0,
        ..ShieldTargetConfig::default()
    };
    let actor0 = ActorFacingConfig {
        enabled: true,
        mode: "target_facing".into(),
        body_facing_target: Some([0.0, 1.25, 1.0]),
        ..ActorFacingConfig::default()
    };
    let extras0 = StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(&payload.contact_correction),
        equipment: Some(&payload.equipment),
        equipment_override: Some(&payload.equipment),
        attack: None,
        actor_facing: Some(&actor0),
    };
    let ev0 = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &base_cfg,
        4.0,
        true,
        0.37,
        Some(&base_attention),
        Some(&base_ik),
        Some(&base_shield),
        Some(&extras0),
    )
    .unwrap();
    assert!(ev0.actor_facing.yaw_deg.abs() < 1e-9);
    assert!(ev0.ik_contact.target_error_m.unwrap() < 0.02);
    assert!(ev0.shield_target.target_error_m.unwrap() < 0.02);
    let mut checked_angles = 0usize;
    for yaw in [45.0_f64, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        let a = rad(yaw);
        let body_target = [1.25 * a.sin(), 1.25 * a.cos(), 1.0];
        let actor = ActorFacingConfig {
            enabled: true,
            mode: "target_facing".into(),
            body_facing_target: Some(body_target),
            ..ActorFacingConfig::default()
        };
        let attention = AttentionConfig {
            target: local_to_world(yaw, attention_local),
            ..base_attention.clone()
        };
        let ik = IkContactConfig {
            world_target: local_to_world(yaw, ik_local),
            ..base_ik.clone()
        };
        let shield = ShieldTargetConfig {
            world_target: local_to_world(yaw, shield_local),
            facing_target: Some(local_to_world(yaw, shield_face_local)),
            ..base_shield.clone()
        };
        let extras = StudioExtras {
            actor_facing: Some(&actor),
            ..extras0
        };
        let ev = evaluate_studio_full(
            &pack,
            &state,
            &payload.clips,
            &base_cfg,
            4.0,
            true,
            0.37,
            Some(&attention),
            Some(&ik),
            Some(&shield),
            Some(&extras),
        )
        .unwrap();
        assert!(
            (ev.actor_facing.yaw_deg - yaw).abs() < 1e-6,
            "yaw {} vs {}",
            ev.actor_facing.yaw_deg,
            yaw
        );
        // Local anatomical rotations/translations identical to yaw 0.
        for i in 0..ev.composed.rotations.len() {
            let dq = q_angle(ev.composed.rotations[i], ev0.composed.rotations[i]);
            assert!(dq < 2e-6, "joint {i} local q diff {dq} at yaw {yaw}");
            for k in 0..3 {
                assert!(
                    (ev.composed.translations[i][k] - ev0.composed.translations[i][k]).abs() < 1e-9
                );
            }
        }
        // World joint heads/sockets rotated exactly once.
        for i in 0..ev.joint_heads.len() {
            let p0 = [
                ev0.joint_heads[i][0] as f64,
                ev0.joint_heads[i][1] as f64,
                ev0.joint_heads[i][2] as f64,
            ];
            let expected = local_to_world(yaw, p0);
            for k in 0..3 {
                assert!(
                    (ev.joint_heads[i][k] as f64 - expected[k]).abs() < 1e-5,
                    "head {i} axis {k} yaw {yaw}"
                );
            }
        }
        for s in &ev.sockets {
            let s0 = ev0.sockets.iter().find(|x| x.name == s.name).unwrap();
            let expected = local_to_world(yaw, s0.position);
            for k in 0..3 {
                assert!((s.position[k] - expected[k]).abs() < 1e-6);
            }
            for ax in 0..3 {
                let e = local_to_world(yaw, [s0.axes[ax][0], s0.axes[ax][1], s0.axes[ax][2]]);
                for k in 0..3 {
                    assert!((s.axes[ax][k] - e[k]).abs() < 1e-5);
                }
            }
        }
        let qyaw = q_from_yaw(yaw);
        for (proxy, proxy0) in [
            (&ev.equipment.sword, &ev0.equipment.sword),
            (&ev.equipment.shield, &ev0.equipment.shield),
        ] {
            let expected = local_to_world(yaw, proxy0.position);
            for k in 0..3 {
                assert!((proxy.position[k] - expected[k]).abs() < 1e-6);
            }
            let f0 = proxy0.forward;
            let ef = local_to_world(yaw, f0);
            for k in 0..3 {
                assert!((proxy.forward[k] - ef[k]).abs() < 1e-4);
            }
            let expected_q =
                pose_compose::quat_mul(qyaw, pose_compose::quat_normalize(proxy0.orientation_xyzw));
            assert!(q_angle(proxy.orientation_xyzw, expected_q) < 2e-4);
        }
        // Independent targets still hit the same actor-local world points.
        let ik_err = ev.ik_contact.target_error_m.unwrap();
        assert!((ik_err - ev0.ik_contact.target_error_m.unwrap()).abs() < 1e-6);
        assert!(ik_err < 0.02);
        let sh_err = ev.shield_target.target_error_m.unwrap();
        assert!((sh_err - ev0.shield_target.target_error_m.unwrap()).abs() < 1e-6);
        assert!(sh_err < 0.02);
        let expected_sh_target = local_to_world(yaw, shield_local);
        let tpos = ev.shield_target.target_position.unwrap();
        for k in 0..3 {
            assert!((tpos[k] - expected_sh_target[k]).abs() < 1e-5);
        }
        // Shield blocking normal faces the world facing target after transform.
        let sh_face = local_to_world(yaw, shield_face_local);
        let normal = ev.shield_target.blocking_normal.unwrap();
        let wpos = ev.equipment.shield.position;
        let mut want = [
            sh_face[0] - wpos[0],
            sh_face[1] - wpos[1],
            sh_face[2] - wpos[2],
        ];
        let wl = (want[0] * want[0] + want[1] * want[1] + want[2] * want[2])
            .sqrt()
            .max(1e-12);
        want[0] /= wl;
        want[1] /= wl;
        want[2] /= wl;
        let dot =
            (normal[0] * want[0] + normal[1] * want[1] + normal[2] * want[2]).clamp(-1.0, 1.0);
        assert!(dot.acos().to_degrees() < 2.0, "shield facing {yaw}");
        checked_angles += 1;
    }
    assert_eq!(checked_angles, 7);

    // 2. Gaze-only leaves actor facing unchanged while attention still solves.
    let actor_gaze = ActorFacingConfig {
        enabled: true,
        mode: "gaze_only".into(),
        body_facing_target: Some([1.0, 1.0, 1.0]),
        ..ActorFacingConfig::default()
    };
    let extras_gaze = StudioExtras {
        actor_facing: Some(&actor_gaze),
        ..extras0
    };
    let ev_gaze = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &base_cfg,
        4.0,
        true,
        0.37,
        Some(&base_attention),
        Some(&base_ik),
        Some(&base_shield),
        Some(&extras_gaze),
    )
    .unwrap();
    assert_eq!(ev_gaze.actor_facing.mode, "gaze_only");
    assert!(ev_gaze.actor_facing.yaw_deg.abs() < 1e-9);
    assert_eq!(ev_gaze.actor_facing.target_source, "gaze_only");
    assert!(ev_gaze.attention.yaw_deg.abs() > 1e-3);
    for i in 0..ev_gaze.joint_heads.len() {
        for k in 0..3 {
            assert!((ev_gaze.joint_heads[i][k] - ev0.joint_heads[i][k]).abs() < 1e-5);
        }
    }

    // 3. Travel-facing world movement: yaw follows world input, gait converts to
    // actor-local while preserving phase; smooth turn is rate-limited on the
    // shortest 360° arc; coincident/lost targets fall back cleanly.
    let mut travel_cfg = base_cfg.clone();
    {
        let d = travel_cfg.directional.as_mut().unwrap();
        d.velocity = [0.8, 0.0]; // world +X -> yaw 90
        d.velocity_keys.clear();
    }
    let actor_travel = ActorFacingConfig {
        enabled: true,
        mode: "travel_facing".into(),
        body_facing_target: None,
        turn_style: "immediate".into(),
        base_yaw_deg: 0.0,
        ..ActorFacingConfig::default()
    };
    let extras_travel = StudioExtras {
        actor_facing: Some(&actor_travel),
        ..extras0
    };
    let ev_travel = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &travel_cfg,
        4.0,
        true,
        0.25,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_travel),
    )
    .unwrap();
    assert!((ev_travel.actor_facing.yaw_deg - 90.0).abs() < 1e-9);
    assert_eq!(ev_travel.actor_facing.movement_frame, "world");
    assert!(ev_travel.actor_facing.movement_active);
    let dir = ev_travel.directional.as_ref().unwrap();
    assert!(dir.direction_deg.abs() < 1e-9); // local gait forward
    assert!((dir.world_direction_deg - 90.0).abs() < 1e-9);
    assert!((dir.world_velocity[0] - 0.8).abs() < 1e-9);
    assert!((dir.phase_cycles - 0.5).abs() < 1e-6);

    let actor_smooth = ActorFacingConfig {
        enabled: true,
        mode: "travel_facing".into(),
        body_facing_target: None,
        turn_style: "smooth".into(),
        max_turn_rate_deg_s: 120.0,
        previous_yaw_deg: Some(0.0),
        turn_dt_s: Some(0.1),
        ..ActorFacingConfig::default()
    };
    let extras_smooth = StudioExtras {
        actor_facing: Some(&actor_smooth),
        ..extras0
    };
    let ev_smooth = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &travel_cfg,
        4.0,
        true,
        0.25,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_smooth),
    )
    .unwrap();
    assert!((ev_smooth.actor_facing.yaw_deg - 12.0).abs() < 1e-9);
    assert!((ev_smooth.actor_facing.desired_yaw_deg - 90.0).abs() < 1e-9);
    assert!((ev_smooth.actor_facing.yaw_delta_deg - 78.0).abs() < 1e-9);
    // Gait phase is independent of actor yaw smoothing.
    assert!((ev_smooth.directional.as_ref().unwrap().phase_cycles - 0.5).abs() < 1e-6);
    assert!(
        ev_smooth.actor_facing.movement_local_velocity[0].abs() > 0.1
            && ev_smooth.actor_facing.movement_local_velocity[1] > 0.1
    );

    // 360° wrap: previous 350°, desired 10°, rate 120°/s * 0.1s = 12° -> 2°.
    let mut wrap_cfg = base_cfg.clone();
    wrap_cfg.directional.as_mut().unwrap().velocity = [
        0.8 * (10.0_f64).to_radians().sin(),
        0.8 * (10.0_f64).to_radians().cos(),
    ];
    let actor_wrap = ActorFacingConfig {
        previous_yaw_deg: Some(350.0),
        ..actor_smooth.clone()
    };
    let extras_wrap = StudioExtras {
        actor_facing: Some(&actor_wrap),
        ..extras0
    };
    let ev_wrap = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &wrap_cfg,
        4.0,
        true,
        0.25,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_wrap),
    )
    .unwrap();
    assert!(
        (ev_wrap.actor_facing.yaw_deg - 2.0).abs() < 1e-9,
        "{:?}",
        ev_wrap.actor_facing
    );
    assert!((ev_wrap.actor_facing.desired_yaw_deg - 10.0).abs() < 1e-6);

    // Coincident body target and target loss fall back to base yaw with flags.
    let actor_coin = ActorFacingConfig {
        enabled: true,
        mode: "target_facing".into(),
        body_facing_target: Some([0.0, 0.0, 1.0]),
        base_yaw_deg: 15.0,
        ..ActorFacingConfig::default()
    };
    let extras_coin = StudioExtras {
        actor_facing: Some(&actor_coin),
        ..extras0
    };
    let ev_coin = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &base_cfg,
        4.0,
        true,
        0.25,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_coin),
    )
    .unwrap();
    assert!(ev_coin.actor_facing.coincident_target);
    assert!((ev_coin.actor_facing.yaw_deg - 15.0).abs() < 1e-9);
    assert_eq!(ev_coin.actor_facing.target_source, "coincident_target");
    let actor_lost = ActorFacingConfig {
        body_facing_target: None,
        base_yaw_deg: 15.0,
        ..actor_coin.clone()
    };
    let extras_lost = StudioExtras {
        actor_facing: Some(&actor_lost),
        ..extras0
    };
    let ev_lost = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &base_cfg,
        4.0,
        true,
        0.25,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_lost),
    )
    .unwrap();
    assert!(ev_lost.actor_facing.target_lost);
    assert!((ev_lost.actor_facing.yaw_deg - 15.0).abs() < 1e-9);
    assert_eq!(ev_lost.actor_facing.target_source, "target_lost");

    // 4. Upper-body attack while target-facing strafing around an off-center
    // target: actor yaw rotates attack collision shapes, target mannequin stays
    // world, lower-body locomotion is preserved, full-body policy still respected.
    let def = payload.attack_definitions[&payload.attack_definition_id].clone();
    assert_eq!(def.locomotion_policy, "upper_body_with_locomotion");
    let target_x = 1.25_f64 * (25.0_f64).to_radians().sin();
    let target_y = 1.25_f64 * (25.0_f64).to_radians().cos();
    let actor_offcenter = ActorFacingConfig {
        enabled: true,
        mode: "target_facing".into(),
        body_facing_target: Some([target_x, target_y, 1.0]),
        ..ActorFacingConfig::default()
    };
    let mut strafe_cfg = base_cfg.clone();
    strafe_cfg.directional.as_mut().unwrap().velocity = [0.8, 0.0]; // actor-local right strafe
    let cfg_move = character_studio::studio::ensure_attack_event(&strafe_cfg, &def, &joint_names);
    let mut cfg_full_base = strafe_cfg.clone();
    let mut def_full = def.clone();
    def_full.locomotion_policy = "full_body_override".into();
    let cfg_full =
        character_studio::studio::ensure_attack_event(&cfg_full_base, &def_full, &joint_names);
    cfg_full_base.events.clear();
    let extras_off = StudioExtras {
        attack: Some(&def),
        actor_facing: Some(&actor_offcenter),
        ..extras0
    };
    let extras_full = StudioExtras {
        attack: Some(&def_full),
        actor_facing: Some(&actor_offcenter),
        ..extras0
    };
    let ev_base_strafe = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_full_base,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras0),
    )
    .unwrap();
    let ev_move = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_off),
    )
    .unwrap();
    let ev_full = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_full,
        1.0,
        false,
        0.4,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_full),
    )
    .unwrap();
    assert!(
        (ev_move.actor_facing.yaw_deg - 25.0).abs() < 1e-3,
        "{:?}",
        ev_move.actor_facing
    );
    assert_eq!(ev_move.actor_facing.mode, "target_facing");
    assert_eq!(ev_move.actor_facing.movement_frame, "actor_local");
    let wv = ev_move.actor_facing.movement_world_velocity;
    let expected_wv =
        pose_compose::actor_local_to_world_xy(ev_move.actor_facing.yaw_deg, [0.8, 0.0]);
    assert!((wv[0] - expected_wv[0]).abs() < 1e-6 && (wv[1] - expected_wv[1]).abs() < 1e-6);
    // Lower-body anatomical pose matches base strafe locomotion during attack.
    for name in [
        "mixamorig:Hips",
        "mixamorig:LeftUpLeg",
        "mixamorig:RightUpLeg",
        "mixamorig:LeftLeg",
        "mixamorig:RightLeg",
        "mixamorig:LeftFoot",
        "mixamorig:RightFoot",
    ] {
        let idx = joint_names.iter().position(|n| n == name).unwrap();
        let dq = q_angle(
            ev_move.composed.rotations[idx],
            ev_base_strafe.composed.rotations[idx],
        );
        assert!(
            dq < 5e-5,
            "lower body {name} overwritten during upper-body attack: {dq}"
        );
        assert!(
            !matches!(ev_move.claims[idx].as_ref().map(|c| c.layer_id.as_str()), Some(l) if l.starts_with("attack_timeline_")),
            "attack claimed lower joint {name}"
        );
    }
    assert!(ev_move.locomotion_time_s > 0.0);
    assert!((ev_move.directional.as_ref().unwrap().phase_cycles - 0.8).abs() < 1e-6);
    // Full-body override claims lower body and suspends locomotion clock while
    // actor facing remains active and independent.
    let left_up = joint_names
        .iter()
        .position(|n| n == "mixamorig:LeftUpLeg")
        .unwrap();
    assert!(
        matches!(ev_full.claims[left_up].as_ref().map(|c| c.layer_id.as_str()), Some(l) if l.starts_with("attack_timeline_"))
    );
    assert!(ev_move.locomotion_time_s > ev_full.locomotion_time_s + 1e-6);
    assert!((ev_full.actor_facing.yaw_deg - 25.0).abs() < 1e-3);
    // Off-center target mannequin stays in world and the rotated attack sweep
    // still connects because the actor faces it.
    let target_cfg = character_studio::collision::TargetMannequinConfig {
        position_m: [target_x, target_y, 0.0],
        yaw_deg: 180.0,
        ..character_studio::collision::TargetMannequinConfig::default()
    };
    let sweep_extras = StudioExtras {
        attack: Some(&def),
        actor_facing: Some(&actor_offcenter),
        ..extras0
    };
    let accuracy = character_studio::collision::SweepAccuracy {
        sample_spacing_m: def.sweep_interface.sample_spacing_m,
        max_rotation_per_step_deg: def.sweep_interface.max_rotation_per_step_deg,
        max_substeps: def.sweep_interface.max_substeps,
        max_time_step_s: def.sweep_interface.max_time_step_s,
    };
    let options = character_studio::collision::SweepOptions {
        instance_id: "actor_facing_offcenter".into(),
        already_hit_keys: Vec::new(),
        canceled: false,
        compare_reference: false,
        render_fps: None,
    };
    let collision = evaluate_attack_collision_for_definition(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        &sweep_extras,
        &def,
        &target_cfg,
        accuracy,
        &options,
    )
    .unwrap();
    assert!(
        !collision.contacts.is_empty(),
        "off-center attack should connect"
    );
    assert!(
        collision
            .contacts
            .iter()
            .any(|c| c.shape_id == "sword_blade_capsule"
                && c.target_shape_id == "target_torso_box"
                && c.outcome == "hit")
    );
    // Attack collision shapes rotate by actor yaw (compare with yaw-0 sweep
    // collision shape at first contact time using parity of local pose).
    let ev_rot = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        1.0,
        false,
        0.4025,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_off),
    )
    .unwrap();
    let shape_rot = &ev_rot.attack.as_ref().unwrap().collision_shapes[0];
    let actor_zero = ActorFacingConfig {
        enabled: false,
        mode: "gaze_only".into(),
        ..ActorFacingConfig::default()
    };
    let extras_zero = StudioExtras {
        actor_facing: Some(&actor_zero),
        ..extras_off
    };
    let ev_zero = evaluate_studio_full(
        &pack,
        &state,
        &payload.clips,
        &cfg_move,
        1.0,
        false,
        0.4025,
        Some(&att_off),
        Some(&ik_off),
        Some(&sh_off),
        Some(&extras_zero),
    )
    .unwrap();
    let shape_zero = &ev_zero.attack.as_ref().unwrap().collision_shapes[0];
    let p0 = shape_zero.world_position.unwrap();
    let expected_shape = local_to_world(ev_rot.actor_facing.yaw_deg, p0);
    let p_rot = shape_rot.world_position.unwrap();
    for k in 0..3 {
        assert!(
            (p_rot[k] - expected_shape[k]).abs() < 1e-4,
            "attack shape not rotated once: {k}"
        );
    }
    let expected_q_shape = pose_compose::quat_mul(
        q_from_yaw(ev_rot.actor_facing.yaw_deg),
        pose_compose::quat_normalize(shape_zero.world_orientation_xyzw.unwrap()),
    );
    assert!(q_angle(shape_rot.world_orientation_xyzw.unwrap(), expected_q_shape) < 1e-3);
    // Target mannequin stays world-space (not rotated by actor transform).
    let tm0 = ev_zero.attack.as_ref().unwrap().target_shapes[1].position;
    let tm_rot = ev_rot.attack.as_ref().unwrap().target_shapes[1].position;
    for k in 0..3 {
        assert!((tm0[k] - tm_rot[k]).abs() < 1e-12);
    }

    // 5. HTTP export carries actor-facing metadata per frame, and in-place root
    // stripping subtracts the rotated world-space root translation.
    let (app, animation_dir) = isolated_app("studio-actor-facing-http");
    let attack_dir = app.attack_definitions_dir.clone();
    let _ = std::fs::remove_dir_all(&attack_dir);
    let listener = bind_loopback("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let _ = serve(app, listener);
    });
    let post = |path: &str, body: &str| {
        http_request(
            addr,
            &format!(
                "POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            ),
        )
    };
    let actor_export = ActorFacingConfig {
        enabled: true,
        mode: "target_facing".into(),
        body_facing_target: Some([1.0, 0.0, 1.0]),
        ..ActorFacingConfig::default()
    };
    let mut export_cfg = payload.config.clone();
    export_cfg.events.clear();
    export_cfg.locomotion_clip_id = "mixamo_walking__root_motion".into();
    export_cfg.directional = None;
    let base_req = serde_json::json!({
        "revision": 0, "state": state, "mode": "bundle", "sample_fps": 30,
        "root_motion_policy": "preserve_source", "include_collision": false, "compare_reference": false,
        "config_override": export_cfg, "attention_override": att_off, "ik_override": ik_off,
        "shield_target_override": sh_off, "equipment_override": payload.equipment,
        "contact_correction_override": payload.contact_correction,
        "authored_clips_override": payload.authored_clips, "attack_override": def,
        "actor_facing_override": actor_export,
    });
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&base_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let out: Value = serde_json::from_str(&b).unwrap();
    let frames = out["composed_animation"]["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 31);
    assert!((frames[4]["actor_facing"]["yaw_deg"].as_f64().unwrap() - 90.0).abs() < 1e-6);
    assert_eq!(frames[4]["actor_facing"]["mode"], "target_facing");
    assert!(
        (frames[4]["actor_facing"]["world_forward"][0]
            .as_f64()
            .unwrap()
            - 1.0)
            .abs()
            < 1e-9
    );
    let mut inplace_req = base_req.clone();
    inplace_req["root_motion_policy"] = serde_json::json!("in_place");
    let (h, b) = post(
        "/api/studio/export",
        &serde_json::to_string(&inplace_req).unwrap(),
    );
    assert!(h.starts_with("HTTP/1.1 200"), "{h}\n{b}");
    let inplace: Value = serde_json::from_str(&b).unwrap();
    let fi = &inplace["composed_animation"]["frames"][4];
    let fp = &frames[4];
    let root_i = joint_names
        .iter()
        .position(|n| n == "las_motion_root")
        .unwrap();
    let local_root: Vec<f64> = fp["composed_pose"]["translations"][root_i]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(local_root.iter().any(|v| v.abs() > 1e-4));
    assert!(
        fi["composed_pose"]["translations"][root_i]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v.as_f64().unwrap().abs() < 1e-12)
    );
    let world_shift = local_to_world(90.0, [local_root[0], local_root[1], local_root[2]]);
    let sock_idx = fp["sockets"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["name"] == "socket_grip.R")
        .unwrap();
    for k in 0..3 {
        let preserved = fp["sockets"][sock_idx]["position"][k].as_f64().unwrap();
        let stripped = fi["sockets"][sock_idx]["position"][k].as_f64().unwrap();
        assert!(
            ((preserved - stripped) - world_shift[k]).abs() < 1e-5,
            "in_place root shift axis {k}: {} vs {}",
            preserved - stripped,
            world_shift[k]
        );
    }
    let _ = std::fs::remove_dir_all(&animation_dir);
    let _ = std::fs::remove_dir_all(&attack_dir);
}

#[test]
fn phase_cs06u_manual_grip_presets_shield_and_glb() {
    use character_studio::equipment::{GripMode, editable_hand_joint_names};
    use character_studio::equipment_presets as ep;
    use glam::{DQuat, EulerRot};
    let Some(pack) = load_pack() else { return };
    let rig_id = pack.rig.spec.rig_id.clone();

    // CS-06U cloak-free review recipe vs preserved CS-06R fixture.
    let old_recipe: Value = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06r/dark_elf_corrected.json"
    ))
    .unwrap();
    let old_state: CharacterState = serde_json::from_value(old_recipe).unwrap();
    assert!(old_state.parts.contains_key("knee_cloak"));
    assert!(old_state.cloth.as_ref().unwrap().enabled);
    assert!(old_state.dynamics.as_ref().unwrap().enabled);
    let review_recipe: Value = serde_json::from_str(include_str!(
        "../../../art/preview/character-studio/cs06u/recipes/dark_elf_equipment_review.json"
    ))
    .unwrap();
    let review_state: CharacterState = serde_json::from_value(review_recipe).unwrap();
    assert!(!review_state.parts.contains_key("knee_cloak"));
    assert!(!review_state.cloth.as_ref().unwrap().enabled);
    assert!(
        review_state
            .dynamics
            .as_ref()
            .is_some_and(|d| d.enabled && d.chains == vec!["belt_pouch".to_string()])
    );

    // Baseline correction: sword blade exits the thumb/radial (+X) side of the
    // right hand, and the forearm-strapped shield is close to the forearm.
    let rest_state = rigged_state(&review_state, RigState::rest(&rig_id));
    let rest = evaluate(&pack, &rest_state).unwrap();
    let grip = rest.grip_pose.as_ref().expect("anatomical grip report");
    assert_eq!(grip.solver, "anatomical_handle_v1");
    assert!(grip.applied && grip.reachable);
    let axis = grip.handle_axis_hand.unwrap();
    assert!(
        axis[0] > 0.9 && axis[1].abs() < 0.05 && axis[2].abs() < 0.05,
        "sword handle axis should point along right-hand +X (thumb side), got {axis:?}"
    );
    let sword_report = rest
        .equipment_reports
        .iter()
        .find(|r| r.part_id == "sword_proxy")
        .unwrap();
    assert_eq!(sword_report.solver, "anatomical_handle_v1");
    assert_eq!(sword_report.support_joint, "mixamorig:RightHand");
    assert_eq!(sword_report.hand_joints.len(), 16);
    let shield_pairs: BTreeMap<(String, String), usize> = {
        let diag = character_studio::f3::diagnose(&pack, &rest_state, &rest);
        diag.part_pair_intersections
            .iter()
            .map(|p| ((p.a.clone(), p.b.clone()), p.intersecting_pairs))
            .collect()
    };
    assert_eq!(
        shield_pairs
            .get(&("cc0_elegant_blouse".into(), "shield_proxy".into()))
            .copied()
            .unwrap_or(0),
        0
    );
    let shield_report = rest
        .equipment_reports
        .iter()
        .find(|r| r.part_id == "shield_proxy")
        .unwrap();
    assert_eq!(shield_report.attachment_mode, "forearm_strapped");
    assert_eq!(shield_report.support_joint, "mixamorig:LeftForeArm");
    let shield_dist = shield_report.handle_to_support_segment_m.unwrap();
    assert!(
        shield_dist > 0.04 && shield_dist < 0.12,
        "shield support distance {shield_dist} m should be close to but not inside forearm"
    );

    // Legacy recipe compatibility: no new part fields required, cloak preserved.
    let legacy_state = rigged_state(&old_state, RigState::rest(&rig_id));
    let legacy_eval = evaluate(&pack, &legacy_state).unwrap();
    assert!(
        legacy_eval
            .modular_parts
            .iter()
            .any(|p| p.id == "knee_cloak" && p.visible)
    );
    assert_eq!(
        legacy_eval.grip_pose.as_ref().unwrap().grip_mode,
        "procedural"
    );

    // Manual wrist + finger + thumb overrides replace the procedural/animation
    // values only for the joints they claim.
    let overrides = [
        ("mixamorig:RightHand", [8.0_f64, -6.0, 4.0]),
        ("mixamorig:RightHandIndex1", [35.0, 0.0, 0.0]),
        ("mixamorig:RightHandThumb2", [12.0, 0.0, 20.0]),
    ];
    let manual_req = |deg: [f64; 3]| {
        DQuat::from_euler(
            EulerRot::XYZ,
            deg[0].to_radians(),
            deg[1].to_radians(),
            deg[2].to_radians(),
        )
    };
    let mut manual_state = rest_state.clone();
    manual_state.parts.get_mut("sword_proxy").unwrap()["grip_mode"] = "manual".into();
    manual_state.parts.get_mut("sword_proxy").unwrap()["grip_manual_pose"] = serde_json::json!({
        "version": 1,
        "joint_rotations_deg": overrides.iter().map(|(j, d)| (j.to_string(), serde_json::json!(d))).collect::<serde_json::Map<String, Value>>()
    });
    manual_state.parts.get_mut("sword_proxy").unwrap()["adjustment"] = serde_json::json!({
        "offset_m": [0.004, -0.003, 0.002],
        "rotation_deg": [0.0, 0.0, 0.0],
        "scale": 1.0
    });
    let manual_eval = evaluate(&pack, &manual_state).unwrap();
    let mg = manual_eval.grip_pose.as_ref().unwrap();
    assert_eq!(mg.grip_mode, "manual");
    assert!(mg.applied && mg.reachable);
    for (joint, deg) in overrides {
        let hj = mg.hand_joints.iter().find(|h| h.name == joint).unwrap();
        assert_eq!(hj.owner, "manual_override", "{joint}");
        assert_eq!(hj.manual_deg, Some(deg));
        let want = manual_req(deg);
        let got = hj.rotation_xyzw;
        let dot = (want.x * got[0] + want.y * got[1] + want.z * got[2] + want.w * got[3]).abs();
        assert!((1.0 - dot).abs() < 1e-9, "{joint} rot {got:?}");
        let rj = manual_eval
            .rig
            .as_ref()
            .unwrap()
            .joints
            .iter()
            .find(|j| j.name == joint)
            .unwrap();
        let want_xyzw = [want.x, want.y, want.z, want.w];
        let max_diff = rj
            .local_rotation
            .iter()
            .zip(want_xyzw.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        assert!(max_diff < 1e-9, "{joint} local rotation drifted {max_diff}");
    }
    // An unclaimed digit still follows the procedural grip.
    let unclaimed = mg
        .hand_joints
        .iter()
        .find(|h| h.name == "mixamorig:RightHandMiddle1")
        .unwrap();
    assert_eq!(unclaimed.owner, "procedural_grip");
    assert!(unclaimed.procedural_deg.is_some());

    // Manual overrides survive Walking clip recomputation and playback samples.
    let clip = pack.animations.get("mixamo_walking").unwrap();
    for t in [0.0_f64, 0.25, 0.5, 0.75, 0.9] {
        let pose = clip.sample_pose("in_place", t).unwrap();
        let st = rigged_state(&manual_state, pose);
        let ev = evaluate(&pack, &st).unwrap();
        let g = ev.grip_pose.as_ref().unwrap();
        assert_eq!(g.grip_mode, "manual");
        for (joint, deg) in overrides {
            let want = manual_req(deg);
            let rj = ev
                .rig
                .as_ref()
                .unwrap()
                .joints
                .iter()
                .find(|j| j.name == joint)
                .unwrap();
            let dot = (rj.local_rotation[0] * want.x
                + rj.local_rotation[1] * want.y
                + rj.local_rotation[2] * want.z
                + rj.local_rotation[3] * want.w)
                .abs();
            assert!((1.0 - dot).abs() < 1e-6, "{joint} at walking t={t}");
        }
    }

    // Unsupported manual angles are reported, never silently clamped.
    let mut out_of_range = manual_state.clone();
    out_of_range.parts.get_mut("sword_proxy").unwrap()["grip_manual_pose"]["joint_rotations_deg"]
        ["mixamorig:RightHand"] = serde_json::json!([120.0, 20.0, 30.0]);
    let oor_eval = evaluate(&pack, &out_of_range).unwrap();
    let og = oor_eval.grip_pose.as_ref().unwrap();
    assert!(!og.reachable);
    assert!(
        og.manual_constraints
            .iter()
            .any(|s| s.contains("not clamped")),
        "{:?}",
        og.manual_constraints
    );
    let want = manual_req([120.0, 20.0, 30.0]);
    let rj = oor_eval
        .rig
        .as_ref()
        .unwrap()
        .joints
        .iter()
        .find(|j| j.name == "mixamorig:RightHand")
        .unwrap();
    let dot = (rj.local_rotation[0] * want.x
        + rj.local_rotation[1] * want.y
        + rj.local_rotation[2] * want.z
        + rj.local_rotation[3] * want.w)
        .abs();
    assert!(
        (1.0 - dot).abs() < 1e-6,
        "authored 120° wrist must not be clamped"
    );

    // Explicit validation: missing/unsupported joint and mode mismatch.
    let mut bad_joint = manual_state.clone();
    bad_joint.parts.get_mut("sword_proxy").unwrap()["grip_manual_pose"]["joint_rotations_deg"]["mixamorig:RightHandIndex9"] =
        serde_json::json!([10.0, 0.0, 0.0]);
    let err = evaluate(&pack, &bad_joint).err().unwrap_or_default();
    assert!(
        err.contains("grip_manual_pose") || err.contains("editable joint"),
        "{err}"
    );
    let mut bad_mode = manual_state.clone();
    bad_mode.parts.get_mut("sword_proxy").unwrap()["grip_mode"] = "procedural".into();
    let err2 = evaluate(&pack, &bad_mode).err().unwrap_or_default();
    assert!(
        err2.contains("grip_manual_pose") && err2.contains("manual"),
        "{err2}"
    );

    // Both hands: manual left-hand grip on shield hand_gripped coexists with
    // the manual right-hand sword grip.
    let mut both = manual_state.clone();
    both.parts.get_mut("shield_proxy").unwrap()["attachment_mode"] = "hand_gripped".into();
    both.parts.get_mut("shield_proxy").unwrap()["grip_mode"] = "manual".into();
    both.parts.get_mut("shield_proxy").unwrap()["grip_manual_pose"] = serde_json::json!({
        "version": 1, "joint_rotations_deg": {"mixamorig:LeftHand": [0.0, 10.0, 0.0]}
    });
    let both_eval = evaluate(&pack, &both).unwrap();
    let left_hand = both_eval
        .rig
        .as_ref()
        .unwrap()
        .joints
        .iter()
        .find(|j| j.name == "mixamorig:LeftHand")
        .unwrap();
    let want_left = manual_req([0.0, 10.0, 0.0]);
    let dot_l = (left_hand.local_rotation[0] * want_left.x
        + left_hand.local_rotation[1] * want_left.y
        + left_hand.local_rotation[2] * want_left.z
        + left_hand.local_rotation[3] * want_left.w)
        .abs();
    assert!((1.0 - dot_l).abs() < 1e-6);
    let shield_both = both_eval
        .equipment_reports
        .iter()
        .find(|r| r.part_id == "shield_proxy")
        .unwrap();
    assert_eq!(shield_both.support_joint, "mixamorig:LeftHand");
    assert_eq!(
        shield_both.manual_joints,
        vec!["mixamorig:LeftHand".to_string()]
    );

    // Shield hand_gripped follows the LeftHand joint; forearm_strapped follows
    // LeftForeArm only. Distinct support offsets alter placement explicitly.
    let mut sh_hand = rest_state.clone();
    sh_hand.parts.get_mut("shield_proxy").unwrap()["attachment_mode"] = "hand_gripped".into();
    let sh_rest = evaluate(&pack, &sh_hand).unwrap();
    let sh_hand_pos = |ev: &Evaluation| -> Vec<f32> {
        ev.modular_parts
            .iter()
            .find(|p| p.id == "shield_proxy")
            .unwrap()
            .positions
            .clone()
    };
    let wrist_pose = pose_state(&rig_id, &[("mixamorig:LeftHand", 1, 35.0)]);
    let sh_wrist = evaluate(&pack, &rigged_state(&sh_hand, wrist_pose.clone())).unwrap();
    let hand_distances = |ev: &Evaluation, pos: &[f32]| -> Vec<f64> {
        let hand = ev
            .rig
            .as_ref()
            .unwrap()
            .joints
            .iter()
            .find(|j| j.name == "mixamorig:LeftHand")
            .unwrap();
        let h = hand.posed_head;
        pos.chunks_exact(3)
            .map(|p| {
                ((p[0] as f64 - h[0]).powi(2)
                    + (p[1] as f64 - h[1]).powi(2)
                    + (p[2] as f64 - h[2]).powi(2))
                .sqrt()
            })
            .collect()
    };
    let d0 = hand_distances(&sh_rest, &sh_hand_pos(&sh_rest));
    let p1 = sh_hand_pos(&sh_wrist);
    let d1 = hand_distances(&sh_wrist, &p1);
    let max_rigid_drift = d0
        .iter()
        .zip(d1.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_rigid_drift < 2e-4,
        "hand_gripped shield detached from wrist: {max_rigid_drift}"
    );
    let forearm_wrist = evaluate(&pack, &rigged_state(&rest_state, wrist_pose)).unwrap();
    let p0f = sh_hand_pos(&rest);
    let p1f = sh_hand_pos(&forearm_wrist);
    let max_forearm_move = p0f
        .iter()
        .zip(p1f.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_forearm_move < 1e-5,
        "forearm_strapped shield moved with wrist: {max_forearm_move}"
    );
    let mut offset_sh = sh_hand.clone();
    offset_sh.parts.get_mut("shield_proxy").unwrap()["attachment_params"] = serde_json::json!({
        "version": 1,
        "mode_offsets": {"hand_gripped": {"offset_m": [0.02, 0.0, 0.0], "rotation_deg": [0.0, 0.0, 0.0]}}
    });
    let offset_eval = evaluate(&pack, &offset_sh).unwrap();
    let offset_report = offset_eval
        .equipment_reports
        .iter()
        .find(|r| r.part_id == "shield_proxy")
        .unwrap();
    assert_eq!(offset_report.support_offset.offset_m, [0.02, 0.0, 0.0]);
    let moved = sh_hand_pos(&sh_rest)
        .iter()
        .zip(sh_hand_pos(&offset_eval).iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        moved > 0.015 && moved < 0.05,
        "support offset displacement {moved}"
    );
    let mut bad_mode_req = sh_hand.clone();
    bad_mode_req.parts.get_mut("shield_proxy").unwrap()["attachment_params"] = serde_json::json!({
        "version": 1,
        "mode_offsets": {"wrist_magic": {"offset_m": [0.0, 0.0, 0.0], "rotation_deg": [0.0, 0.0, 0.0]}}
    });
    assert!(evaluate(&pack, &bad_mode_req).is_err());

    // Reusable versioned item preset persistence, validation and apply.
    let hand = "mixamorig:RightHand";
    let editable = editable_hand_joint_names(hand);
    let preset_json = serde_json::json!({
        "schema_version": 1,
        "preset_id": "sword_proxy_cs06u_manual_test",
        "preset_revision": 1,
        "name": "Sword manual test preset",
        "description": "unit test",
        "item": {
            "equipment_id": "sword_proxy",
            "revision": 1,
            "contract_version": 1,
            "semantic": "weapon_grip"
        },
        "compatibility": {
            "rig_id": rig_id,
            "attachment_mode": "hand_gripped",
            "attachment_types": ["hand_gripped"],
            "hand": hand,
            "hand_compatibility": ["mixamorig:RightHand"],
            "required_joints": editable,
            "notes": "test"
        },
        "attachment": {
            "adjustment": {"offset_m": [0.004, -0.003, 0.002], "rotation_deg": [0.0, 0.0, 0.0], "scale": 1.0},
            "attachment_params": {"version": 1, "mode_offsets": {}},
            "grip_parameters": {"version": 1, "thumb_opposition": 1.0, "handle_seat_offset_m": [0.0, 0.0, 0.0]},
            "finger_closure": 1.0
        },
        "grip": {
            "mode": "manual",
            "manual_pose": {
                "version": 1,
                "joint_rotations_deg": {
                    "mixamorig:RightHand": [8.0, -6.0, 4.0],
                    "mixamorig:RightHandIndex1": [35.0, 0.0, 0.0],
                    "mixamorig:RightHandThumb2": [12.0, 0.0, 20.0]
                }
            },
            "constraints": {
                "offset_limit_m": 0.10,
                "rotation_limit_deg": 180.0,
                "support_offset_limit_m": 0.20,
                "finger_closure_range": [0.0, 1.0],
                "hand": hand,
                "allowed_joints": editable,
                "policy": "manual joints win; limits are reported, never silently clamped"
            }
        },
        "source": "unit_test"
    });
    let preset: ep::EquipmentPreset = serde_json::from_value(preset_json).unwrap();
    ep::validate_equipment_preset(&pack, &preset).unwrap();
    let dir = std::env::temp_dir().join(format!("cs06u-presets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let saved1 = ep::save_equipment_preset_to_dir(&dir, &pack, preset.clone()).unwrap();
    assert_eq!(saved1.preset_revision, 1);
    let saved2 = ep::save_equipment_preset_to_dir(&dir, &pack, preset.clone()).unwrap();
    assert_eq!(saved2.preset_revision, 2);
    let (loaded, warnings) = ep::load_equipment_presets_from_dir(&dir, &pack);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].preset_revision, 2);
    let stored = ep::get_equipment_preset_from_dir(&dir, &pack, &preset.preset_id).unwrap();
    let patch = ep::apply_equipment_preset(&pack, &stored, "sword_proxy").unwrap();
    assert_eq!(patch.grip_mode, GripMode::Manual);
    assert_eq!(patch.attachment_mode, "hand_gripped");
    let asset = pack.parts.get("sword_proxy").unwrap();
    let existing = manual_state.parts.get("sword_proxy").cloned();
    let tint_before = existing.as_ref().unwrap()["tint"].clone();
    let merged = ep::apply_patch_to_part_value(existing.as_ref(), asset, &patch).unwrap();
    assert_eq!(
        merged["tint"], tint_before,
        "apply must preserve character tint"
    );
    assert_eq!(merged["grip_mode"], "manual");
    assert_eq!(
        merged["preset_ref"]["preset_id"],
        "sword_proxy_cs06u_manual_test"
    );
    assert_eq!(
        merged["grip_manual_pose"]["joint_rotations_deg"]["mixamorig:RightHandIndex1"],
        serde_json::json!([35.0, 0.0, 0.0])
    );
    let err = ep::apply_equipment_preset(&pack, &stored, "shield_proxy").unwrap_err();
    assert!(err.contains("incompatible equipment"), "{err}");
    let mut missing_joint = preset.clone();
    missing_joint
        .compatibility
        .required_joints
        .push("mixamorig:MissingJoint".into());
    let err = ep::validate_equipment_preset(&pack, &missing_joint).unwrap_err();
    assert!(err.contains("missing joint"), "{err}");
    let mut unsupported_pose = preset.clone();
    unsupported_pose
        .grip
        .manual_pose
        .joint_rotations_deg
        .insert("mixamorig:RightHand".into(), [120.0, 20.0, 30.0]);
    let err = ep::validate_equipment_preset(&pack, &unsupported_pose).unwrap_err();
    assert!(
        err.contains("unsupported pose") && err.contains("not clamped"),
        "{err}"
    );
    let mut wrong_rev = preset.clone();
    wrong_rev.item.revision = 99;
    let err = ep::validate_equipment_preset(&pack, &wrong_rev).unwrap_err();
    assert!(err.contains("revision"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);

    // Character state persistence survives JSON reload.
    let saved_json = export_state_json(&manual_state).unwrap();
    let restored: CharacterState = serde_json::from_str(&saved_json).unwrap();
    assert_eq!(restored.parts["sword_proxy"]["grip_mode"], "manual");
    assert_eq!(
        restored.parts["sword_proxy"]["grip_manual_pose"]["joint_rotations_deg"]["mixamorig:RightHandThumb2"],
        serde_json::json!([12.0, 0.0, 20.0])
    );
    let restored_eval = evaluate(&pack, &restored).unwrap();
    let rg = restored_eval.grip_pose.as_ref().unwrap();
    assert_eq!(rg.grip_mode, "manual");
    for (joint, deg) in overrides {
        let want = manual_req(deg);
        let hj = rg.hand_joints.iter().find(|h| h.name == joint).unwrap();
        let dot = (want.x * hj.rotation_xyzw[0]
            + want.y * hj.rotation_xyzw[1]
            + want.z * hj.rotation_xyzw[2]
            + want.w * hj.rotation_xyzw[3])
            .abs();
        assert!((1.0 - dot).abs() < 1e-6, "{joint} after reload");
    }

    // GLB static + animated export carries authored transforms, support joint
    // weights and manual finger/wrist channels.
    let manual_state_with_both = both.clone();
    let manual_eval_both = evaluate(&pack, &manual_state_with_both).unwrap();
    let static_export = export_glb(&pack, &manual_state_with_both, &manual_eval_both).unwrap();
    let static_parsed = parse_glb(&static_export.bytes).unwrap();
    assert_eq!(
        static_parsed.json["asset"]["extras"]["equipment_grip_authoring"]["grip_mode"],
        "manual"
    );
    let sj = static_parsed.json["asset"]["extras"]["equipment_grip_authoring"]["manual_joints"]
        .as_array()
        .unwrap();
    assert!(sj.iter().any(|v| v == "mixamorig:RightHandIndex1"));
    let nodes = static_parsed.json["nodes"].as_array().unwrap();
    let sword_node = nodes
        .iter()
        .find(|n| n["name"] == "Part:sword_proxy")
        .unwrap();
    assert_eq!(sword_node["extras"]["instance"]["grip_mode"], "manual");
    assert_eq!(sword_node["extras"]["support_joint"], "mixamorig:RightHand");
    let shield_node = nodes
        .iter()
        .find(|n| n["name"] == "Part:shield_proxy")
        .unwrap();
    assert_eq!(shield_node["extras"]["support_joint"], "mixamorig:LeftHand");
    let specs = vec![GlbAnimation {
        name: "walking".into(),
        clip,
        variant_id: "in_place",
    }];
    let anim_export =
        export_glb_with_animations(&pack, &manual_state_with_both, &manual_eval_both, &specs)
            .unwrap();
    let anim_parsed = parse_glb(&anim_export.bytes).unwrap();
    let anim = &anim_parsed.json["animations"][0];
    let channels = anim["channels"].as_array().unwrap();
    let samplers = anim["samplers"].as_array().unwrap();
    // Expected frame 0 local rotations from Rust solve with manual grip.
    let fitted = pack
        .rig
        .fit(
            manual_eval_both
                .pre_rig_positions
                .as_deref()
                .unwrap_or(&manual_eval_both.positions),
        )
        .unwrap();
    let mut frame_rig_state = clip.sample_pose("in_place", 0.0).unwrap();
    let base_positions = manual_eval_both
        .pre_rig_positions
        .as_deref()
        .unwrap_or(&manual_eval_both.positions);
    character_studio::equipment::apply_grip_pose(
        &pack,
        &manual_state_with_both,
        &mut frame_rig_state,
        Some(&fitted),
        Some(base_positions),
    )
    .unwrap();
    let frame_solve = pack.rig.solve_pose(&fitted, &frame_rig_state).unwrap();
    for joint in [
        "mixamorig:RightHand",
        "mixamorig:RightHandIndex1",
        "mixamorig:RightHandThumb2",
        "mixamorig:LeftHand",
    ] {
        let idx = pack
            .rig
            .spec
            .joints
            .iter()
            .position(|j| j.name == joint)
            .unwrap();
        let ch = channels
            .iter()
            .find(|c| {
                c["target"]["node"].as_u64() == Some(idx as u64)
                    && c["target"]["path"] == "rotation"
            })
            .unwrap_or_else(|| panic!("missing rotation channel for manual joint {joint}"));
        let sampler = &samplers[ch["sampler"].as_u64().unwrap() as usize];
        let out_acc = sampler["output"].as_u64().unwrap() as usize;
        let vals = read_accessor_f32(&anim_parsed, out_acc).unwrap();
        let want = frame_solve.posed_local[idx]
            .to_scale_rotation_translation()
            .1;
        let got = &vals[0..4];
        let dot = (got[0] as f64 * want.x
            + got[1] as f64 * want.y
            + got[2] as f64 * want.z
            + got[3] as f64 * want.w)
            .abs();
        assert!(
            (1.0 - dot).abs() < 1e-4,
            "GLB channel {joint} frame0 mismatch ({dot})"
        );
    }
}
