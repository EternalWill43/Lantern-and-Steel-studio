use character_studio::assets::AssetPack;
use character_studio::equipment_studio::{EquipmentSession, TAILORED, sweep_clips};
use character_studio::equipment_studio::{OWNER_CHARACTER_TEXT, build_character_data};
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::diagnostics::{
    validate_recipe_text_with_output, validate_recipe_text_with_output_with_body,
};
use las_assetgen::generator::generate_with_body;
use las_assetgen::report::count_triangle_intersections;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[test]
fn articulated_cuirass() {
    use character_studio::equipment_studio::{ARTICULATED_PLATE, export_budget_glb};
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s =
        EquipmentSession::from_character(&pack, OWNER_CHARACTER_TEXT, "owner", PathBuf::new())
            .unwrap();
    for (slot, text) in TAILORED[..3]
        .iter()
        .copied()
        .chain([("plate", ARTICULATED_PLATE)])
    {
        s.set_piece(
            &pack,
            serde_json::from_value(json!({"slot":slot,"recipe_text":text,"equipped":true}))
                .unwrap(),
        )
        .unwrap();
    }
    let sections = &s.compiled["plate"].extra_meshes;
    assert_eq!(sections.len(), 2);
    for (section, joint) in [
        ("chest", "mixamorig:Spine1"),
        ("abdomen", "mixamorig:Spine"),
    ] {
        let mesh = sections
            .iter()
            .find(|m| m.extras["plate_section"] == section)
            .unwrap();
        let index = s
            .character
            .rig_joint_names
            .iter()
            .position(|name| name == joint)
            .unwrap();
        assert!(!mesh.weights.is_empty());
        assert!(
            mesh.weights
                .iter()
                .all(|w| w.as_slice() == [(index as u16, 1.0)])
        );
    }
    let rev = s.revision;
    for (component, field, key, value) in [
        (1, "geometry", "plate_section", "chest"),
        (0, "geometry", "layer", "mail"),
        (0, "geometry", "plate_section", "shoulder"),
        (0, "rig", "mode", "inherited_body_weights"),
    ] {
        let mut invalid: Value = serde_json::from_str(ARTICULATED_PLATE).unwrap();
        invalid["components"][component][field][key] = json!(value);
        let req = serde_json::from_value(
            json!({"slot":"plate","recipe_text":invalid.to_string(),"equipped":true}),
        )
        .unwrap();
        assert!(s.set_piece(&pack, req).is_err());
        assert_eq!(s.revision, rev);
    }
    let sweep = sweep_clips(&pack, &s).unwrap();
    let clips = sweep["clips"].as_array().unwrap();
    assert_eq!(
        clips
            .iter()
            .map(|c| c["samples"].as_u64().unwrap())
            .sum::<u64>(),
        s.character.motion.samples.len() as u64
    );
    for clip in clips {
        assert_eq!(
            clip["peak_pairs"],
            0,
            "{}",
            clip["frames"][clip["worst_sample"].as_u64().unwrap() as usize]
        );
    }
    let glb = export_budget_glb(&pack, &s, 7500).unwrap();
    let doc = character_studio::glb::parse_glb(&glb.bytes).unwrap();
    let budget = &doc.json["asset"]["extras"]["generated_equipment_bridge"]["budget"];
    eprintln!("articulated {budget}");
    assert_eq!(glb.report.skin_joint_count, 66);
    assert_eq!(glb.report.animation_count, 4);
    assert!(glb.report.triangle_count <= 7500);
    assert_eq!(budget["rest_body_equipment_pairs"], 0);
    let clips = budget["sampled_body_vs_generated_equipment"]
        .as_array()
        .unwrap();
    assert_eq!(clips.len(), 4);
    assert!(
        clips
            .iter()
            .all(|c| c["peak_body_equipment_pairs"] == 0 && c["capped"] == false)
    );
    // The stock presets differ from the customized owner build. Flexible
    // clothing still contacts the body there; isolate the new plate contacts.
    for id in [
        "dark_elf_female",
        "dark_elf_male",
        "human_female",
        "human_male",
    ] {
        let state = character_studio::fighter::preset_state(&pack, id).unwrap();
        let config = serde_json::to_string(&state).unwrap();
        s.import_character(&pack, &config, id).unwrap();
        let sweep = sweep_clips(&pack, &s).unwrap();
        for c in sweep["clips"].as_array().unwrap() {
            let mut peak = 0;
            for frame in c["frames"].as_array().unwrap() {
                let plate_contacts = frame["contacts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|a| {
                        ["mesh", "against"]
                            .iter()
                            .any(|&k| a[k].as_str().unwrap().starts_with("plate."))
                    })
                    .map(|a| a["pairs"].as_u64().unwrap())
                    .sum::<u64>();
                peak = peak.max(plate_contacts);
            }
            eprintln!("{id} {} peak {}, plate {peak}", c["id"], c["peak_pairs"]);
            assert_eq!(peak, 0, "{id} {}", c["id"]);
        }
    }
    // A bad joint choice can pass resting validation. Prove the sweep
    // detects moving contacts even when both surfaces share one slot.
    let wrong_joint = ARTICULATED_PLATE.replace("mixamorig:Spine1", "mixamorig:Spine2");
    s.set_piece(
        &pack,
        serde_json::from_value(json!({
            "slot":"plate","recipe_text":wrong_joint,"equipped":true
        }))
        .unwrap(),
    )
    .unwrap();
    let sweep = sweep_clips(&pack, &s).unwrap();
    assert!(
        sweep["clips"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["frames"].as_array().unwrap())
            .flat_map(|f| f["contacts"].as_array().unwrap())
            .any(|a| a["mesh"].as_str().unwrap().ends_with(".abdomen")
                && a["against"].as_str().unwrap().ends_with(".chest"))
    );
}

#[test]
fn tailored_torso_layers() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s =
        EquipmentSession::from_character(&pack, OWNER_CHARACTER_TEXT, "owner", PathBuf::new())
            .unwrap();
    let apply = |s: &mut EquipmentSession, slot: &str, text: &str| {
        s.set_piece(
            &pack,
            serde_json::from_value(json!({
                "slot":slot,"recipe_text":text,"equipped":true
            }))
            .unwrap(),
        )
    };
    for (slot, text) in TAILORED {
        let v = apply(&mut s, slot, text).unwrap();
        assert_eq!(
            v["piece"]["rest_clearance"]["body_equipment_triangle_intersection_pairs"],
            0
        );
        assert!(s.compiled[slot].rigging["all_weights_normalized_max4"] == true);
        if slot == "torso" || slot == "mail" {
            assert_eq!(s.compiled[slot].output.components[0].triangles, 776);
            assert!(
                character_studio::equipment_studio::export_budget_glb(&pack, &s, 7501).is_err()
            );
            let sweep = sweep_clips(&pack, &s).unwrap();
            let artifact =
                character_studio::equipment_studio::export_budget_glb(&pack, &s, 7500).unwrap();
            let parsed = character_studio::glb::parse_glb(&artifact.bytes).unwrap();
            let budget = &parsed.json["asset"]["extras"]["generated_equipment_bridge"]["budget"];
            eprintln!("{slot} reduced {budget}");
            assert_eq!(budget["final_flexible_pairs"], 0);
            assert_eq!(sweep["clips"].as_array().unwrap().len(), 4);
            assert_eq!(
                sweep["clips"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["samples"].as_u64().unwrap())
                    .sum::<u64>(),
                s.character.motion.samples.len() as u64
            );
            for c in sweep["clips"].as_array().unwrap() {
                if c["id"] == "walk" {
                    assert_eq!(c["samples"], 30);
                }
                assert_eq!(c["peak_pairs"], 0, "{c}");
                assert_eq!(
                    c["samples"].as_u64().unwrap() as usize,
                    c["frames"].as_array().unwrap().len()
                );
            }
        }
    }
    let rev = s.revision;
    assert!(apply(&mut s, "duplicate", TAILORED[0].1).is_err());
    assert_eq!(s.revision, rev);
    let before = s.compiled["plate"].extra_meshes[0]
        .positions_canonical_m
        .clone();
    let mut changed: Value = serde_json::from_str(TAILORED[0].1).unwrap();
    changed["components"][0]["geometry"]["clearance_mm"] = json!(0);
    assert!(apply(&mut s, "torso", &changed.to_string()).is_err());
    assert_eq!(s.revision, rev);
    assert_eq!(
        s.compiled["plate"].extra_meshes[0].positions_canonical_m,
        before
    );
    let toggle = |s: &mut EquipmentSession, patch: Value| {
        s.set_piece_state(&pack, serde_json::from_value(patch).unwrap())
            .unwrap()
    };
    assert_eq!(
        toggle(&mut s, json!({"slot":"padding","hidden":true}))["geometry_regenerated"],
        false
    );
    assert_eq!(
        toggle(&mut s, json!({"slot":"padding","hidden":false}))["geometry_regenerated"],
        false
    );
    assert_eq!(
        toggle(&mut s, json!({"slot":"padding","equipped":false}))["rebuilt_slots"],
        json!(["mail", "padding", "plate"])
    );
    assert_ne!(
        s.compiled["plate"].extra_meshes[0].positions_canonical_m,
        before
    );
    toggle(&mut s, json!({"slot":"padding","equipped":true}));
    assert_eq!(
        s.compiled["plate"].extra_meshes[0].positions_canonical_m,
        before
    );
    assert!(
        s.compiled["plate"].extra_meshes[0]
            .weights
            .iter()
            .all(|w| w.len() == 1)
    );
    let v = apply(&mut s, "torso", TAILORED[0].1).unwrap();
    assert_eq!(v["rebuilt_slots"].as_array().unwrap().len(), 4);
    let glb = character_studio::equipment_studio::export_budget_glb(&pack, &s, 7500).unwrap();
    eprintln!(
        "export {} triangles, {} masked, {} body",
        glb.report.triangle_count, glb.report.masked_body_triangles, glb.report.body_triangle_count
    );
    assert!(glb.report.triangle_count <= 7500);
    assert_eq!(glb.report.generated_equipment_count, 4);
    assert_eq!(
        glb.report.generated_equipment_triangle_count,
        776 * 3 + 384 - 768
    );
    assert!(glb.report.masked_body_triangles > 0);
    assert_eq!(glb.report.skin_joint_count, 66);
    assert_eq!(glb.report.animation_count, 4);
    let parsed = character_studio::glb::parse_glb(&glb.bytes).unwrap();
    let actual: usize = parsed.json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["primitives"].as_array().unwrap())
        .map(|pr| {
            let idx = pr["indices"].as_u64().unwrap() as usize;
            parsed.json["accessors"][idx]["count"].as_u64().unwrap() as usize / 3
        })
        .sum();
    assert_eq!(actual, glb.report.triangle_count);
    let mut doc = character_studio::equipment_studio::build_assembly_document(
        &s,
        Some("tailored"),
        Some("test"),
    );
    doc["pieces"].as_array_mut().unwrap().reverse();
    let (restored, _) =
        character_studio::equipment_studio::load_assembly_document(&pack, Path::new(""), &doc)
            .unwrap();
    assert_eq!(
        restored.compiled["plate"].extra_meshes[0].positions_canonical_m,
        before
    );
    let old_hash = s.character.body_hash.clone();
    let mut other: Value = serde_json::from_str(OWNER_CHARACTER_TEXT).unwrap();
    other["macro"]["weight"] = json!(0.4);
    other["macro"]["height"] = json!(0.5);
    s.import_character(&pack, &other.to_string(), "changed build")
        .unwrap();
    assert_ne!(s.character.body_hash, old_hash);
    assert_ne!(
        s.compiled["plate"].extra_meshes[0].positions_canonical_m,
        before
    );
    assert!(
        s.pieces
            .iter()
            .zip(TAILORED)
            .all(|(p, (_, text))| p.recipe_text == text)
    );
    assert_eq!(
        s.remove_piece("padding").unwrap()["rebuilt_slots"],
        json!(["mail", "plate"])
    );
}

#[test]
fn anatomical_lower_layers_refit_and_export_with_full_outfit() {
    use character_studio::equipment_studio::{ARTICULATED_PLATE, LOWER, export_budget_glb};
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut config: Value = serde_json::from_str(OWNER_CHARACTER_TEXT).unwrap();
    config["parts"]["short_swept"] = json!({"version":pack.parts.get("short_swept").unwrap().revision,"visible":true,"apply_body_mask":true});
    let mut s =
        EquipmentSession::from_character(&pack, &config.to_string(), "dressed", PathBuf::new())
            .unwrap();
    let apply = |s: &mut EquipmentSession, slot: &str, text: &str| {
        s.set_piece(
            &pack,
            serde_json::from_value(json!({"slot":slot,"recipe_text":text,"equipped":true}))
                .unwrap(),
        )
    };
    let toggle = |s: &mut EquipmentSession, patch: Value| {
        s.set_piece_state(&pack, serde_json::from_value(patch).unwrap())
            .unwrap()
    };
    let boots = |s: &EquipmentSession| {
        s.compiled["feet"].extra_meshes[0]
            .positions_canonical_m
            .clone()
    };
    for (slot, text) in TAILORED[..3]
        .iter()
        .copied()
        .chain([("plate", ARTICULATED_PLATE), LOWER[1]])
    {
        apply(&mut s, slot, text).unwrap();
    }
    let bare = boots(&s);
    let fitted = apply(&mut s, "legs", LOWER[0].1).unwrap();
    assert_eq!(fitted["rebuilt_slots"], json!(["feet", "legs"]));
    let over = boots(&s);
    assert_ne!(bare, over);
    assert_eq!(
        toggle(&mut s, json!({"slot":"legs","hidden":true}))["geometry_regenerated"],
        false
    );
    assert_eq!(boots(&s), over);
    toggle(
        &mut s,
        json!({"slot":"legs","hidden":false,"equipped":false}),
    );
    assert_eq!(boots(&s), bare);
    toggle(&mut s, json!({"slot":"legs","equipped":true}));
    assert_eq!(boots(&s), over);
    let rev = s.revision;
    assert!(apply(&mut s, "duplicate", LOWER[1].1).is_err());
    let mut bad: Value = serde_json::from_str(LOWER[0].1).unwrap();
    bad["components"][0]["geometry"]["ease_mm"] = json!([0, 0, 21]);
    assert!(apply(&mut s, "legs", &bad.to_string()).is_err());
    bad["components"][0]["geometry"]["ease_mm"] = json!([3, 6, 8]);
    assert!(apply(&mut s, "legs", &bad.to_string()).is_err());
    assert_eq!(s.revision, rev);
    assert_eq!(boots(&s), over);
    for (slot, text) in LOWER {
        assert!(
            !validate_recipe_text_with_output(text, &s.character.measurements, false)
                .0
                .ok
        );
        let cp = &s.compiled[slot];
        assert_eq!(
            component_body_intersections(
                &s.character.body_surface,
                &cp.output,
                &cp.output.components[0].id
            ),
            0
        );
        assert!(
            cp.extra_meshes[0]
                .weights
                .iter()
                .all(|w| (1..=4).contains(&w.len())
                    && (w.iter().map(|p| p.1).sum::<f32>() - 1.).abs() < 1e-5)
        );
    }
    let sweep = sweep_clips(&pack, &s).unwrap();
    for clip in sweep["clips"].as_array().unwrap() {
        if clip["id"] == "walk" {
            assert!(clip["peak_hand_hip_pairs"].as_u64().unwrap() > 0);
            for frame in clip["frames"].as_array().unwrap() {
                for hit in frame["contacts"].as_array().unwrap() {
                    assert!(hit["mesh"].as_str().unwrap().starts_with("legs."), "{hit}");
                    assert_eq!(hit["against"], "body");
                    assert!(frame["hand_hip_pairs"].as_u64().unwrap() > 0, "{hit}");
                    assert!(
                        hit["body_roles"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .all(|r| r == "hand.L" || r.as_str().unwrap().starts_with("thumb_")),
                        "{hit}"
                    );
                }
            }
        } else {
            assert_eq!(clip["peak_pairs"], 0, "{}", clip["id"]);
        }
    }
    let export = export_budget_glb(&pack, &s, 7500).unwrap();
    let doc = character_studio::glb::parse_glb(&export.bytes).unwrap();
    let budget = &doc.json["asset"]["extras"]["generated_equipment_bridge"]["budget"];
    eprintln!("fitted outfit {budget}");
    assert_eq!(budget["rest_body_equipment_pairs"], 0);
    for clip in budget["sampled_body_vs_generated_equipment"]
        .as_array()
        .unwrap()
    {
        assert_eq!(clip["capped"], false);
        let contacts = clip["cumulative_pairs_by_mesh"].as_object().unwrap();
        if clip["clip"] == "walk" {
            assert!(contacts.keys().all(|k| k.starts_with("legs.")));
            // The hand passes through the bare hip here. Which reduced
            // triangles meet it shifts by a pair or two with cloth weights.
            assert!(clip["peak_body_equipment_pairs"].as_u64().unwrap() <= 36);
            let total: u64 = contacts.values().map(|v| v.as_u64().unwrap()).sum();
            assert!(total <= 112, "{clip}");
        } else {
            assert_eq!(clip["peak_body_equipment_pairs"], 0, "{clip}");
        }
    }
    assert_eq!(
        export.report.generated_equipment_triangle_count,
        2018 + 1024 + 732
    );
    assert_eq!(export.report.modular_parts[0].triangle_count, 768);
    assert!(export.report.triangle_count <= 7500);
    assert!(export.report.masked_body_triangles > 3000);
    assert_eq!(
        s.remove_piece("legs").unwrap()["rebuilt_slots"],
        json!(["feet"])
    );
    assert_eq!(boots(&s), bare);
    apply(&mut s, "legs", LOWER[0].1).unwrap();
    for id in [
        "dark_elf_female",
        "dark_elf_male",
        "human_female",
        "human_male",
    ] {
        let state = character_studio::fighter::preset_state(&pack, id).unwrap();
        s.import_character(&pack, &serde_json::to_string(&state).unwrap(), id)
            .unwrap();
        let sweep = sweep_clips(&pack, &s).unwrap();
        for clip in sweep["clips"].as_array().unwrap() {
            for frame in clip["frames"].as_array().unwrap() {
                for hit in frame["contacts"].as_array().unwrap() {
                    assert_eq!(hit["against"], "body", "{id}: {hit}");
                    assert!(
                        !hit["mesh"].as_str().unwrap().starts_with("feet."),
                        "{id}: {hit}"
                    );
                }
            }
        }
    }
}

#[test]
fn dressed_budget_includes_configured_hair_and_footwear() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let apply = |s: &mut EquipmentSession, slot: &str, text: &str| {
        s.set_piece(
            &pack,
            serde_json::from_value(json!({
                "slot":slot,"recipe_text":text,"equipped":true
            }))
            .unwrap(),
        )
    };
    let mut config: Value = serde_json::from_str(OWNER_CHARACTER_TEXT).unwrap();
    let asset = pack
        .parts
        .get("short_swept")
        .expect("bundled short_swept hair");
    config["parts"]["short_swept"] =
        json!({"version":asset.revision,"visible":true,"apply_body_mask":true});
    let mut dressed =
        EquipmentSession::from_character(&pack, &config.to_string(), "hair test", PathBuf::new())
            .unwrap();
    apply(&mut dressed, "torso", TAILORED[0].1).unwrap();
    for (slot, text) in [
        (
            "legs",
            include_str!("../../../crates/assetgen/recipes/fighter/fighter.trousers.json"),
        ),
        (
            "feet",
            include_str!("../../../crates/assetgen/recipes/fighter/fighter.boots.json"),
        ),
    ] {
        let val = apply(&mut dressed, slot, text).unwrap();
        eprintln!(
            "{slot} {} triangles, {} rest pairs",
            val["piece"]["validation"]["triangles"],
            val["piece"]["rest_clearance"]["body_equipment_triangle_intersection_pairs"]
        );
    }
    let dressed_glb =
        character_studio::equipment_studio::export_budget_glb(&pack, &dressed, 7500).unwrap();
    eprintln!(
        "dressed total {} body {} hair {} gear {}",
        dressed_glb.report.triangle_count,
        dressed_glb.report.body_triangle_count,
        dressed_glb.report.modular_parts[0].triangle_count,
        dressed_glb.report.generated_equipment_triangle_count
    );
    assert_eq!(dressed_glb.report.modular_part_count, 1);
    assert!(dressed_glb.report.triangle_count <= 7500);
    assert!(character_studio::equipment_studio::export_budget_glb(&pack, &dressed, 4000).is_err());
    for (slot, text) in &TAILORED[1..] {
        apply(&mut dressed, slot, text).unwrap();
    }
    // Keeping the full fighter recipes leaves too little topology for
    // the body. Exercise the safety check before allocating less to legs.
    let rejected = character_studio::equipment_studio::export_budget_glb(&pack, &dressed, 7500);
    assert!(
        rejected
            .err()
            .is_some_and(|e| e.to_string().contains("reduction intersects"))
    );
    for slot in ["legs", "feet"] {
        let mut recipe = dressed.compiled[slot].raw_recipe.clone();
        for c in recipe["components"].as_array_mut().unwrap() {
            c["geometry"]["sides"] = json!(12);
            c["geometry"]["levels"] = json!(5);
        }
        let v = apply(&mut dressed, slot, &recipe.to_string()).unwrap();
        assert_eq!(v["rebuilt_slots"], json!([slot]));
        eprintln!(
            "lighter {slot} {} tris {} pairs",
            v["piece"]["validation"]["triangles"],
            v["piece"]["rest_clearance"]["body_equipment_triangle_intersection_pairs"]
        );
    }
    let armored =
        character_studio::equipment_studio::export_budget_glb(&pack, &dressed, 7500).unwrap();
    eprintln!(
        "armored total {} body {} hair {} gear {}",
        armored.report.triangle_count,
        armored.report.body_triangle_count,
        armored.report.modular_parts[0].triangle_count,
        armored.report.generated_equipment_triangle_count
    );
    assert!(armored.report.triangle_count <= 7500);
    apply(
        &mut dressed,
        "plate",
        character_studio::equipment_studio::ARTICULATED_PLATE,
    )
    .unwrap();
    let articulated =
        character_studio::equipment_studio::export_budget_glb(&pack, &dressed, 7500).unwrap();
    assert_eq!(
        articulated.report.generated_equipment_triangle_count,
        1560 + 458 + 1792
    );
    assert_eq!(articulated.report.modular_parts[0].triangle_count, 768);
    assert!(articulated.report.triangle_count <= 7500);
    for artifact in [dressed_glb, armored, articulated] {
        let parsed = character_studio::glb::parse_glb(&artifact.bytes).unwrap();
        let budget = &parsed.json["asset"]["extras"]["generated_equipment_bridge"]["budget"];
        assert_eq!(budget["total"], artifact.report.triangle_count);
        assert_eq!(
            budget["sampled_body_vs_generated_equipment"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        eprintln!("reduced dressed metrics {budget}");
    }
}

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
        eprintln!("MPFB canonical body data unavailable; skipping surface tunic test");
        return None;
    }
    Some(AssetPack::load(&mpfb_data(), Some(&custom_targets())).unwrap())
}

fn component_body_intersections(
    body: &BodySurfaceContext,
    out: &las_assetgen::generator::GenerationOutput,
    component_id: &str,
) -> usize {
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for gm in &out.meshes {
        if gm.component_id != component_id {
            continue;
        }
        let base = verts.len() as u32;
        verts.extend_from_slice(&gm.mesh.verts);
        for f in &gm.mesh.faces {
            faces.push([base + f[0], base + f[1], base + f[2]]);
        }
    }
    count_triangle_intersections(
        &body.positions_mm,
        &body.skin_faces,
        &verts,
        &faces,
        200_000,
    )
    .0
}

#[test]
fn surface_conforming_tunic_fits_shoulders_and_inherits_weights() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let character =
        build_character_data(&pack, OWNER_CHARACTER_TEXT, "owner dark elf config").unwrap();
    let text = include_str!("../assets/equipment_studio/fixtures/dark_elf_linen_tunic.json");
    let raw: Value = serde_json::from_str(text).unwrap();

    // Measurement-only validation without body context must fail clearly.
    let (no_body, _) = validate_recipe_text_with_output(text, &character.measurements, false);
    assert!(!no_body.ok);
    assert_eq!(no_body.category.as_deref(), Some("geometry_generation"));
    assert!(
        no_body
            .message
            .as_deref()
            .unwrap_or("")
            .contains("requires evaluated_body surface context"),
        "missing body context diagnostic: {:?}",
        no_body.message
    );
    let no_body_gen = generate_with_body(&raw, &character.measurements, None).unwrap_err();
    assert!(
        format!("{no_body_gen:#}").contains("requires evaluated_body surface context"),
        "{no_body_gen:#}"
    );

    // Validation with the selected evaluated body succeeds and records data.
    let (result, output) = validate_recipe_text_with_output_with_body(
        text,
        &character.measurements,
        Some(&character.body_surface),
        false,
    );
    assert!(
        result.ok,
        "surface tunic validation failed: {:?} {:?}",
        result.category, result.diagnostics
    );
    let out = output.expect("validated output");
    assert!(out.validation.ok);
    assert!(out.components.len() == 3);
    assert_eq!(
        out.metadata.pointer("/body_context/body_hash"),
        Some(&json!(character.body_hash))
    );
    assert_eq!(
        out.metadata.pointer("/body_context/skin_triangle_count"),
        Some(&json!(character.body_surface.skin_faces.len()))
    );

    for component in ["bodice_body", "shoulder_strap_L", "shoulder_strap_R"] {
        assert_eq!(
            component_body_intersections(&character.body_surface, &out, component),
            0,
            "rest body/equipment intersections for {component}"
        );
    }
    for side in ["L", "R"] {
        let comp = out
            .components
            .iter()
            .find(|c| c.id == format!("shoulder_strap_{side}"))
            .unwrap();
        assert_eq!(comp.geometry_type, "surface_conforming_strip");
        let body_aware = comp.body_aware.as_ref().expect("strip body-aware info");
        assert_eq!(body_aware["operation"], "surface_conforming_strip");
        assert_eq!(body_aware["body_hash"], json!(character.body_hash));
        assert_eq!(body_aware["width_mm"], 28.0);
        assert_eq!(body_aware["clearance_mm"], 3.0);
        assert_eq!(body_aware["thickness_mm"], 1.5);
        assert_eq!(body_aware["inherit_skin_weights"], true);
        assert_eq!(
            body_aware["landmarks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect::<Vec<_>>(),
            vec![
                format!("{}_upper_bust", if side == "L" { "left" } else { "right" }),
                format!(
                    "{}_shoulder_top",
                    if side == "L" { "left" } else { "right" }
                ),
                format!("{}_upper_back", if side == "L" { "left" } else { "right" }),
            ]
        );
        let resolved = body_aware["resolved_anchors"].as_array().unwrap();
        assert_eq!(resolved.len(), 3);
        for anchor in resolved {
            assert!(anchor["resolved_mm"].as_array().unwrap().len() == 3);
        }
        let fitting = comp.fitting.as_ref().expect("strip fitting report");
        let report = &fitting["meshes"][0]["report"];
        assert_eq!(report["mode"], "conform_clearance");
        assert_eq!(report["rejected"], false);
        assert_eq!(report["body_intersection_pairs_before"], 0);
        assert_eq!(report["body_intersection_pairs_after"], 0);
        assert_eq!(report["vertices_below_clearance_after"], 0);
        assert!(
            report["min_signed_clearance_after_mm"].as_f64().unwrap() >= 2.999,
            "min clearance {report:?}"
        );
        assert!(
            report["max_correction_mm"].as_f64().unwrap() >= 0.0,
            "fitting correction recorded"
        );
    }
    let rig = out.rig.as_ref().expect("equipment rig");
    assert_eq!(rig.contract, "las_equipment_rig_v1");
    assert_eq!(rig.canonical_joint_count, 66);
    assert_eq!(rig.auxiliary_joint_count, 0);
    assert_eq!(
        out.metadata["inherited_body_weight_meshes"],
        json!(["shoulder_strap_L", "shoulder_strap_R"])
    );
    let modes: Vec<&str> = rig.component_rigs.iter().map(|c| c.mode.as_str()).collect();
    assert_eq!(
        modes
            .iter()
            .filter(|m| **m == "inherited_body_weights")
            .count(),
        2
    );
    for name in ["shoulder_strap_L", "shoulder_strap_R"] {
        let mw = rig.mesh_weights.get(name).unwrap();
        assert!(!mw.joints.is_empty());
        assert!(mw.max_influences <= 4);
        assert!((mw.weight_sum_min - 1.0).abs() < 1e-3);
        assert!((mw.weight_sum_max - 1.0).abs() < 1e-3);
        // Inherited body weights for shoulder straps include spine/shoulder/clavicle influences.
        let has_shoulder_or_spine = (0..mw.joints.len()).any(|vi| {
            (0..4).any(|k| {
                mw.weights[vi][k] > 0.0
                    && rig.joints[mw.joints[vi][k] as usize]
                        .name
                        .contains("Shoulder")
            })
        });
        assert!(
            has_shoulder_or_spine,
            "{name} should inherit shoulder weights"
        );
    }
    assert_eq!(rig.validation["isolated_deformation_passed"], true);
    assert_eq!(rig.validation["weights_normalized"], true);
}

#[test]
fn fitting_modes_detect_conform_and_reject_work_as_specified() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let character =
        build_character_data(&pack, OWNER_CHARACTER_TEXT, "owner dark elf config").unwrap();
    let base_recipe = |fitting_mode: &str| -> Value {
        json!({
            "schema_version": 1,
            "id": format!("fit.probe_{fitting_mode}"),
            "name": "Fitting probe",
            "materials": {"probe": {"color": [0.5, 0.5, 0.5], "rough": 0.6, "metal": 0.0}},
            "equipment_rig": {
                "schema_version": 1,
                "contract": "las_equipment_rig_v1",
                "base_rig": "LAS Humanoid v1"
            },
            "components": [{
                "id": "penetrating_block",
                "material": "probe",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2"},
                "geometry": {"type": "box", "pos": [0.0, 1200.0, 0.0], "size": [360.0, 360.0, 260.0]},
                "rig": {"mode": "rigid_single_joint", "joint": "mixamorig:Spine2", "driving_joint": "mixamorig:Spine2"},
                "fitting": {"mode": fitting_mode, "clearance_mm": 3.0, "max_iterations": 2, "smoothing_iterations": 0}
            }]
        })
    };
    // Detect mode reports intersections without rejecting or modifying geometry.
    let detect_raw = base_recipe("detect");
    let detect = generate_with_body(
        &detect_raw,
        &character.measurements,
        Some(&character.body_surface),
    )
    .expect("detect fitting generates");
    let detect_report =
        detect.components[0].fitting.as_ref().unwrap()["meshes"][0]["report"].clone();
    assert_eq!(detect_report["mode"], "detect");
    assert!(
        detect_report["body_intersection_pairs_before"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        detect_report["body_intersection_pairs_after"],
        detect_report["body_intersection_pairs_before"]
    );
    assert_eq!(detect_report["vertices_moved"], 0);
    assert_eq!(detect_report["rejected"], false);

    // Conform mode rejects unresolved body intersections for a rigid block
    // whose vertices are already outside clearance but whose faces cross the body.
    let conform_raw = base_recipe("conform_clearance");
    let err = generate_with_body(
        &conform_raw,
        &character.measurements,
        Some(&character.body_surface),
    )
    .unwrap_err();
    let msg = format!("{err:#}");
    assert!(
        msg.contains("unresolved body clearance after fitting"),
        "expected rejection diagnostic, got: {msg}"
    );
    assert!(msg.contains("penetrating_block"));
    // Detect mode does not require rejecting; explicit fitting also requires body context.
    let no_body_err = generate_with_body(&detect_raw, &character.measurements, None).unwrap_err();
    assert!(
        format!("{no_body_err:#}").contains("requires evaluated_body surface context"),
        "{no_body_err:#}"
    );
}
