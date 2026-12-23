use las_assetgen::export::{export_json, glb_bytes};
use las_assetgen::generator::generate;
use las_assetgen::measurements::Measurements;
use las_assetgen::rigging::{deform_points, posed_world_matrices, rest_world_matrices};
use serde_json::{Value, json};

fn meas() -> Measurements {
    serde_json::from_str(include_str!("fixtures/hm08_measurements.json")).unwrap()
}

fn m2_test_recipe() -> Value {
    json!({
        "schema_version": 1,
        "id": "test.m2.rig",
        "name": "M2 geometry/material/rig test",
        "category": "test",
        "revision": 1,
        "description": "Coons/rail/deformation/texture/rig contract test",
        "measurements": "hm08_canonical_v1",
        "parameters": {},
        "parameter_values": {},
        "texture_sets": {
            "botanical": {
                "pattern": "botanical_embroidery",
                "size": 64,
                "seed": 7,
                "repeat": [2.0, 2.0],
                "base_color": [0.08, 0.02, 0.03],
                "accent_color": [0.72, 0.45, 0.12],
                "roughness": 0.7,
                "metallic": 0.0,
                "relief": 1.0
            },
            "mail": {"pattern": "mail", "size": 64, "seed": 3, "repeat": [4.0, 4.0], "roughness": 0.4, "metallic": 0.85}
        },
        "materials": {
            "cloth": {"color": [0.16, 0.02, 0.04], "metal": 0.0, "rough": 0.6, "texture_set": "botanical"},
            "metal": {"color": [0.2, 0.2, 0.22], "metal": 0.9, "rough": 0.35, "texture_set": "mail"},
            "gold": {"color": [0.55, 0.32, 0.09], "metal": 0.8, "rough": 0.3, "emissive": [0.2, 0.1, 0.02], "emissive_strength": 1.5}
        },
        "equipment_rig": {
            "schema_version": 1,
            "contract": "las_equipment_rig_v1",
            "base_rig": "LAS Humanoid v1",
            "auxiliary_chains": [{
                "id": "skirt_radial",
                "parent": "mixamorig:Hips",
                "component": "skirt_panel",
                "spokes": 4,
                "levels": [0.25, 0.5, 0.75, 1.0],
                "landmarks": ["waist", "hem"]
            }]
        },
        "components": [
            {
                "id": "rigid_box",
                "material": "metal",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2"},
                "rig": {
                    "mode": "rigid_single_joint",
                    "joint": "mixamorig:Spine2",
                    "driving_joint": "mixamorig:Spine2",
                    "rotation_limits_deg": [-15.0, 15.0]
                },
                "geometry": {"type": "box", "size": [100.0, 100.0, 100.0], "pos": [0.0, 1000.0, 0.0]}
            },
            {
                "id": "mirrored_box",
                "material": "metal",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:LeftArm"},
                "rig": {"mode": "articulated_rigid", "joint": "mixamorig:LeftArm", "driving_joint": "mixamorig:LeftArm", "rotation_limits_deg": [-30.0, 30.0], "overlap_band_mm": 8.0},
                "mirror": {"axis": "x", "as_id": "mirrored_box_R"},
                "geometry": {"type": "box", "size": [40.0, 40.0, 40.0], "pos": [180.0, 1200.0, 0.0]}
            },
            {
                "id": "bust_patch",
                "material": "cloth",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2"},
                "rig": {"mode": "flexible_weighted", "deform_regions": [
                    {"joint": "mixamorig:Spine2", "weight": 1.0, "y_min": 900.0, "y_max": 1300.0, "region": "chest"}
                ]},
                "deformations": [
                    {"op": "bulge", "center": [0.0, 1100.0, 100.0], "radius": 90.0, "height": 12.0},
                    {"op": "crease", "start": [-60.0, 1050.0, 120.0], "end": [60.0, 1050.0, 120.0], "radius": 25.0, "depth": -3.0}
                ],
                "geometry": {
                    "type": "coons",
                    "bottom": [[-100.0, 1000.0, 80.0], [-50.0, 1010.0, 120.0], [0.0, 1005.0, 130.0], [50.0, 1010.0, 120.0], [100.0, 1000.0, 80.0]],
                    "top": [[-110.0, 1200.0, 70.0], [-55.0, 1220.0, 105.0], [0.0, 1205.0, 115.0], [55.0, 1220.0, 105.0], [110.0, 1200.0, 70.0]],
                    "left": [[-100.0, 1000.0, 80.0], [-108.0, 1100.0, 75.0], [-110.0, 1200.0, 70.0]],
                    "right": [[100.0, 1000.0, 80.0], [108.0, 1100.0, 75.0], [110.0, 1200.0, 70.0]],
                    "columns": 16, "rows": 14, "thickness": 2.0, "offset": 0.0
                }
            },
            {
                "id": "front_panel",
                "material": "cloth",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Hips"},
                "rig": {"mode": "flexible_weighted", "deform_regions": [
                    {"joint": "mixamorig:Hips", "weight": 0.6},
                    {"joint": "mixamorig:LeftUpLeg", "weight": 0.2},
                    {"joint": "mixamorig:RightUpLeg", "weight": 0.2}
                ]},
                "deformations": [{"op": "fold", "y_min": 300.0, "y_max": 900.0, "frequency": 2.0, "amplitude": 8.0, "phase_deg": 15.0}],
                "geometry": {
                    "type": "rail_panel",
                    "left_edge": [[-70.0, 900.0, 160.0], [-85.0, 600.0, 190.0], [-45.0, 250.0, 180.0]],
                    "right_edge": [[70.0, 900.0, 160.0], [85.0, 600.0, 190.0], [45.0, 250.0, 180.0]],
                    "columns": 12, "rows": 18, "thickness": 2.5, "center_bulge": 12.0
                }
            },
            {
                "id": "skirt_panel",
                "material": "cloth",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Hips"},
                "rig": {"mode": "auxiliary_chain", "chains": ["skirt_radial"]},
                "geometry": {
                    "type": "loft",
                    "sides": 32, "levels": 24,
                    "sections": [[250.0, 260.0, 220.0, 230.0, 10.0, 2.0], [500.0, 220.0, 180.0, 190.0, 15.0, 2.0], [900.0, 160.0, 110.0, 120.0, 40.0, 2.1]]
                }
            }
        ],
        "metadata": {"status": "experimental"}
    })
}

#[test]
fn m2_features_generate_deterministically_and_export_skin_textures() {
    let m = meas();
    let raw = m2_test_recipe();
    let a = generate(&raw, &m).expect("generate m2 test");
    let b = generate(&raw, &m).unwrap();
    assert!(a.validation.ok, "{:?}", a.validation.warnings);
    assert_eq!(a.validation.total_triangles, b.validation.total_triangles);
    assert_eq!(glb_bytes(&a).unwrap(), glb_bytes(&b).unwrap());
    // Coons/rail components present.
    for id in [
        "rigid_box",
        "mirrored_box",
        "mirrored_box_R",
        "bust_patch",
        "front_panel",
        "skirt_panel",
    ] {
        assert!(
            a.components.iter().any(|c| c.id == id),
            "missing component {id}"
        );
    }
    let c = a.components.iter().find(|c| c.id == "bust_patch").unwrap();
    assert_eq!(c.geometry_type, "coons");
    let r = a.components.iter().find(|c| c.id == "front_panel").unwrap();
    assert_eq!(r.geometry_type, "rail_panel");
    // Textures generated and deterministic.
    assert_eq!(a.texture_sets.len(), 2);
    let bot = &a.texture_sets["botanical"];
    assert_eq!(&bot.base_color.png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(bot.base_color_sha256.len() == 64);
    // Rig contract actual joints/weights.
    let rig = a.rig.as_ref().expect("rig present");
    assert_eq!(rig.contract, "las_equipment_rig_v1");
    assert_eq!(rig.canonical_joint_count, 66);
    assert!(rig.auxiliary_joint_count > 0);
    assert!(
        rig.joints
            .iter()
            .filter(|j| j.source == "auxiliary")
            .all(|j| j.name.starts_with("las_equip."))
    );
    let mirrored = rig
        .component_rigs
        .iter()
        .find(|c| c.component_id == "mirrored_box_R")
        .unwrap();
    assert_eq!(mirrored.joint.as_deref(), Some("mixamorig:RightArm"));
    for mw in rig.mesh_weights.values() {
        assert!(mw.max_influences <= 4 && mw.max_influences >= 1);
        assert!((mw.weight_sum_min - 1.0).abs() < 1e-4);
        assert!((mw.weight_sum_max - 1.0).abs() < 1e-4);
    }
    // Rest inverse bind round trip.
    let rest = rest_world_matrices(rig);
    for (i, m) in rest.iter().enumerate() {
        let ib = rig.inverse_bind_matrices[i];
        let mut sum = [[0.0_f64; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                sum[r][c] = (0..4).map(|k| m[r][k] * ib[c * 4 + k]).sum();
            }
        }
        for (r, row) in sum.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                assert!(
                    (*value - if r == c { 1.0 } else { 0.0 }).abs() < 1e-9,
                    "rest/IBM mismatch {i}"
                );
            }
        }
    }
    // GLB carries textures and skin.
    let glb = glb_bytes(&a).unwrap();
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    assert_eq!(&glb[16..20], b"JSON");
    let doc: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    assert_eq!(doc["images"].as_array().unwrap().len(), 6);
    assert_eq!(doc["textures"].as_array().unwrap().len(), 6);
    assert_eq!(doc["skins"].as_array().unwrap().len(), 1);
    assert!(doc["skins"][0]["joints"].as_array().unwrap().len() > 66);
    assert!(doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"].is_number());
    let skinned_prims = doc["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| {
            m["primitives"][0]["attributes"]["JOINTS_0"].is_number()
                && m["primitives"][0]["attributes"]["WEIGHTS_0"].is_number()
        })
        .count();
    assert_eq!(skinned_prims, doc["meshes"].as_array().unwrap().len());
    // JSON export carries texture/rig summaries.
    let j = export_json(&a).unwrap();
    assert_eq!(j["rigging"]["contract"], "las_equipment_rig_v1");
    assert_eq!(j["texture_sets"].as_object().unwrap().len(), 2);
}

#[test]
fn isolated_rig_deformation_moves_rigid_and_auxiliary_weights() {
    let m = meas();
    let out = generate(&m2_test_recipe(), &m).unwrap();
    let rig = out.rig.as_ref().unwrap();
    // Rigid box rotates around its joint and remains rigid.
    let posed = posed_world_matrices(rig, "mixamorig:Spine2", [0.0, 0.0, 1.0], 15.0).unwrap();
    let gm = out.meshes.iter().find(|g| g.name == "rigid_box").unwrap();
    let deformed = deform_points(rig, "rigid_box", &gm.mesh.verts, &posed).unwrap();
    let rest = rest_world_matrices(rig);
    let rest_pts = deform_points(rig, "rigid_box", &gm.mesh.verts, &rest).unwrap();
    for (a, b) in gm.mesh.verts.iter().zip(rest_pts.iter()) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-6, "rest skinning must be identity");
        }
    }
    let moved = deformed
        .iter()
        .zip(gm.mesh.verts.iter())
        .filter(|(a, b)| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() > 1e-3
        })
        .count();
    assert!(
        moved > 0,
        "rigid component should move when its joint rotates"
    );
    // Pairwise distance preservation for rigid component.
    let d0 = ((gm.mesh.verts[0][0] - gm.mesh.verts[1][0]).powi(2)
        + (gm.mesh.verts[0][1] - gm.mesh.verts[1][1]).powi(2)
        + (gm.mesh.verts[0][2] - gm.mesh.verts[1][2]).powi(2))
    .sqrt();
    let d1 = ((deformed[0][0] - deformed[1][0]).powi(2)
        + (deformed[0][1] - deformed[1][1]).powi(2)
        + (deformed[0][2] - deformed[1][2]).powi(2))
    .sqrt();
    assert!(
        (d0 - d1).abs() < 1e-4,
        "rigid component deformed internally"
    );
    // Auxiliary skirt chain bone rotation moves lower skirt smoothly while waist moves less.
    let aux_name = rig
        .joints
        .iter()
        .find(|j| j.source == "auxiliary" && j.level == Some(2))
        .unwrap()
        .name
        .clone();
    let posed_aux = posed_world_matrices(rig, &aux_name, [1.0, 0.0, 0.0], 20.0).unwrap();
    let skirt = out.meshes.iter().find(|g| g.name == "skirt_panel").unwrap();
    let sk_rest = deform_points(rig, "skirt_panel", &skirt.mesh.verts, &rest).unwrap();
    let sk_pose = deform_points(rig, "skirt_panel", &skirt.mesh.verts, &posed_aux).unwrap();
    let max_move = sk_pose
        .iter()
        .zip(sk_rest.iter())
        .map(|(a, b)| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        })
        .fold(0.0_f64, f64::max);
    assert!(
        max_move > 1.0,
        "auxiliary chain should deform skirt (max move {max_move})"
    );
}

#[test]
fn m2_experiment_templates_generate_valid_high_and_rigged() {
    let m = meas();
    for id in ["dress.invoker_court", "armor.plate_full"] {
        let raw = las_assetgen::recipe::get_builtin_template(id).unwrap();
        let out = generate(&raw, &m).unwrap_or_else(|e| panic!("generate {id}: {e:#}"));
        println!(
            "M2 {id}: tris {} verts {} components {} meshes {} textures {} rig {:?}",
            out.validation.total_triangles,
            out.validation.total_vertices,
            out.components.len(),
            out.meshes.len(),
            out.texture_sets.len(),
            out.rig
                .as_ref()
                .map(|r| (r.joints.len(), r.auxiliary_joint_count))
        );
        assert!(
            out.validation.ok,
            "{id} warnings: {:?}",
            out.validation.warnings
        );
        assert!(out.rig.is_some(), "{id} must export actual rigging");
        assert!(!out.texture_sets.is_empty(), "{id} must generate textures");
        assert!(
            id != "dress.invoker_court" || out.components.iter().any(|c| c.id == "bust_panel_L")
        );
        let glb = glb_bytes(&out).unwrap();
        assert_eq!(&glb[..4], b"glTF");
    }
}

#[test]
fn direct_procedural_lod_reduces_triangles_and_preserves_rig_and_compat() {
    let m = meas();
    let raw = las_assetgen::recipe::get_builtin_template("dress.invoker_court").unwrap();
    let high = generate(&raw, &m).unwrap();
    let lod = las_assetgen::recipe::derive_lod_recipe(&raw, 0.45, true).unwrap();
    let low = generate(&lod, &m).unwrap();
    assert!(low.validation.ok, "{:?}", low.validation.warnings);
    assert!(
        low.validation.warnings.is_empty(),
        "{:?}",
        low.validation.warnings
    );
    assert!(
        low.validation.total_triangles < high.validation.total_triangles / 2,
        "LOD not reduced: {} vs {}",
        low.validation.total_triangles,
        high.validation.total_triangles
    );
    assert_eq!(low.rig.as_ref().unwrap().contract, "las_equipment_rig_v1");
    assert_eq!(low.rig.as_ref().unwrap().canonical_joint_count, 66);
    assert!(!low.texture_sets.is_empty());
    // Existing M1 recipes remain compatible with no rig/textures.
    for id in ["dress.kirtle", "armor.steel", "armor.gothic"] {
        let out = generate(&las_assetgen::recipe::get_builtin_template(id).unwrap(), &m).unwrap();
        assert!(out.validation.ok && out.rig.is_none() && out.texture_sets.is_empty());
    }
}

#[test]
fn m2_validation_report_covers_interference_clearance_rig_and_glb() {
    let m = meas();
    let raw = las_assetgen::recipe::get_builtin_template("dress.invoker_court").unwrap();
    let out = generate(&raw, &m).unwrap();
    let glb = glb_bytes(&out).unwrap();
    let report = las_assetgen::report::build_report_with_proxy(
        &out,
        &glb,
        1.0,
        Some(1234),
        &m.torso_points_mm,
    )
    .unwrap();
    assert_eq!(report["status"], "experimental");
    assert_eq!(report["validation"]["ok"], true);
    assert_eq!(report["glb"]["ok"], true);
    assert_eq!(report["glb"]["checks"]["binary_weights_valid"], true);
    assert_eq!(report["glb"]["checks"]["skin_joint_count_matches"], true);
    assert_eq!(report["glb"]["checks"]["inverse_bind_count_matches"], true);
    assert_eq!(report["glb"]["counts"]["skins"], 1);
    assert!(report["glb"]["counts"]["skin_joints"].as_u64().unwrap() > 66);
    assert!(
        report["interference"]["tested_mesh_pairs"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(report["interference"]["pairs"].is_array());
    assert!(
        report["clearance"]["torso_proxy_clearance"]
            .as_array()
            .unwrap()
            .len()
            > 5
    );
    assert_eq!(report["rigging"]["contract"], "las_equipment_rig_v1");
    assert_eq!(report["rigging"]["canonical_joint_count"], 66);
    assert_eq!(report["rigging"]["isolated_deformation_passed"], true);
    assert_eq!(report["rigging"]["isolated_unexpected_component_moves"], 0);
    assert_eq!(report["textures"]["sets"].as_array().unwrap().len(), 4);
    assert_eq!(report["performance"]["peak_rss_kib_vmhwm"], 1234);
    // Armor must validate with zero mesh diagnostics and actual plates.
    let armor = generate(
        &las_assetgen::recipe::get_builtin_template("armor.plate_full").unwrap(),
        &m,
    )
    .unwrap();
    for id in [
        "helmet",
        "helmet_backside",
        "helmet_visor",
        "gorget",
        "cuirass_front",
        "cuirass_back",
        "pauldron_L_lame1",
        "rerebrace_L",
        "couter_L",
        "vambrace_L",
        "gauntlet_palm_L",
        "tasset_L",
        "cuisse_L",
        "poleyn_L",
        "greave_L",
        "sabaton_L",
    ] {
        assert!(
            armor.components.iter().any(|c| c.id == id),
            "missing plate component {id}"
        );
    }
    let rig = armor.rig.as_ref().unwrap();
    assert!(
        rig.component_rigs
            .iter()
            .any(|c| c.mode == "articulated_rigid")
    );
    assert!(
        rig.component_rigs
            .iter()
            .any(|c| c.mode == "auxiliary_chain")
    );
    assert!(
        rig.component_rigs
            .iter()
            .any(|c| c.mode == "flexible_weighted")
    );
    // Helmet has a real open eye slit between visor top and dome bottom.
    let dome = armor.components.iter().find(|c| c.id == "helmet").unwrap();
    let visor = armor
        .components
        .iter()
        .find(|c| c.id == "helmet_visor")
        .unwrap();
    assert!(!dome.meshes.is_empty() && !visor.meshes.is_empty());
    assert!(dome.bounds_mm.unwrap()[1] >= visor.bounds_mm.unwrap()[4]);
}

#[test]
fn m2_lod_recipe_files_are_valid_and_smaller() {
    let m = meas();
    let cases = [
        (
            "dress.invoker_court",
            include_str!("../recipes/m2/dress_invoker_court_lod45.json"),
        ),
        (
            "armor.plate_full",
            include_str!("../recipes/m2/armor_plate_full_lod40.json"),
        ),
    ];
    for (high_id, low_text) in cases {
        let high = generate(
            &las_assetgen::recipe::get_builtin_template(high_id).unwrap(),
            &m,
        )
        .unwrap();
        let low_raw: Value = serde_json::from_str(low_text).unwrap();
        let low = generate(&low_raw, &m).unwrap();
        assert!(
            low.validation.ok,
            "{}: {:?}",
            high_id, low.validation.warnings
        );
        assert!(low.validation.warnings.is_empty());
        assert!(low.validation.total_triangles < high.validation.total_triangles * 6 / 10);
        assert_eq!(low.rig.as_ref().unwrap().contract, "las_equipment_rig_v1");
        assert_eq!(low.rig.as_ref().unwrap().canonical_joint_count, 66);
        assert!(!low.texture_sets.is_empty());
    }
}

#[test]
fn intersection_helper_handles_separate_enclosed_and_overlapping_boxes() {
    let box_mesh = |half: f64, center: [f64; 3]| {
        let mut v = Vec::new();
        for &z in &[-1.0, 1.0] {
            for &y in &[-1.0, 1.0] {
                for &x in &[-1.0, 1.0] {
                    v.push([
                        center[0] + x * half,
                        center[1] + y * half,
                        center[2] + z * half,
                    ]);
                }
            }
        }
        let f = vec![
            [0, 1, 3],
            [0, 3, 2],
            [4, 6, 7],
            [4, 7, 5],
            [0, 4, 5],
            [0, 5, 1],
            [2, 3, 7],
            [2, 7, 6],
            [0, 2, 6],
            [0, 6, 4],
            [1, 5, 7],
            [1, 7, 3],
        ];
        (v, f)
    };
    let (a_v, a_f) = box_mesh(10.0, [0.0, 0.0, 0.0]);
    let (far_v, far_f) = box_mesh(10.0, [100.0, 0.0, 0.0]);
    let (big_v, big_f) = box_mesh(80.0, [0.0, 0.0, 0.0]);
    let (over_v, over_f) = box_mesh(10.0, [10.0, 0.0, 0.0]);
    assert_eq!(
        las_assetgen::report::count_triangle_intersections(&a_v, &a_f, &far_v, &far_f, 1000).0,
        0
    );
    assert_eq!(
        las_assetgen::report::count_triangle_intersections(&a_v, &a_f, &big_v, &big_f, 1000).0,
        0
    );
    assert!(
        las_assetgen::report::count_triangle_intersections(&a_v, &a_f, &over_v, &over_f, 1000).0
            > 0
    );
}

#[test]
fn fighter_fit_ops_sockets_and_dye_channels_generate() {
    use las_assetgen::generator::apply_dye_palette;
    let mut measurements = meas();
    let grip = [401.0, 1050.0, 205.0];
    measurements.sockets.insert(
        "socket_grip.R".to_string(),
        las_assetgen::measurements::MeasurementSocket {
            name: "socket_grip.R".into(),
            parent: "mixamorig:RightHand".into(),
            position_mm: grip,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        },
    );
    let recipe = json!({
        "schema_version": 1,
        "id": "test.fighter.extensions",
        "name": "Fighter extension fit/socket/dye test",
        "category": "test",
        "revision": 1,
        "description": "limb_shell, torso_enclosing, measured socket frame, attachment socket, dye channel",
        "measurements": "hm08_canonical_v1",
        "parameters": {},
        "parameter_values": {},
        "materials": {
            "cloth": {"color": [0.5, 0.5, 0.5], "metal": 0.0, "rough": 0.6, "dye_channel": 0},
            "steel": {"color": [0.4, 0.4, 0.45], "metal": 0.9, "rough": 0.3}
        },
        "equipment_rig": {
            "schema_version": 1,
            "contract": "las_equipment_rig_v1",
            "base_rig": "LAS Humanoid v1",
            "auxiliary_chains": [],
            "attachment_sockets": [{
                "id": "grip", "joint": "mixamorig:RightHand", "socket": "socket_grip.R"
            }]
        },
        "components": [
            {
                "id": "shell_arm", "material": "cloth",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:LeftArm"},
                "rig": {"mode": "flexible_weighted", "deform_regions": [{"joint": "mixamorig:LeftArm", "weight": 1.0}]},
                "frame": {"source": "limb_frame", "proximal": "mixamorig:LeftArm", "distal": "mixamorig:LeftForeArm", "out_vec": [0.0, 0.0, 1.0]},
                "geometry": {"type": "loft", "sides": 8, "levels": 4, "caps": false,
                    "sections": {"op": "limb_shell", "limb": "upper_arm_L", "t_min": 0.05, "t_max": 0.5, "ease": 6.0}}
            },
            {
                "id": "torso_tube", "material": "cloth",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2"},
                "rig": {"mode": "flexible_weighted", "deform_regions": [{"joint": "mixamorig:Spine2", "weight": 1.0}]},
                "geometry": {"type": "loft", "sides": 8, "levels": 4, "caps": false,
                    "sections": {"op": "torso_enclosing", "ys": [1050.0, 1120.0, 1200.0], "margin": 8.0, "power": 2.5, "band": 14.0, "xlim": 175.0, "prepend": [], "append": []}}
            },
            {
                "id": "socket_box", "material": "steel",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:RightHand"},
                "rig": {"mode": "rigid_single_joint", "joint": "mixamorig:RightHand"},
                "frame": {"source": "limb_frame", "proximal": "mixamorig:RightHand", "distal": "mixamorig:RightHandMiddle1", "out_vec": [0.0, 0.0, 1.0], "origin_socket": "socket_grip.R"},
                "geometry": {"type": "box", "size": [10.0, 10.0, 10.0], "pos": [0.0, 0.0, 0.0]}
            }
        ]
    });
    let mut out = generate(&recipe, &measurements).expect("generated");
    assert!(out.validation.ok);
    let rig = out.rig.as_ref().expect("equipment rig");
    assert_eq!(rig.canonical_joint_count, 66);
    assert_eq!(rig.attachment_sockets.len(), 1);
    assert_eq!(rig.attachment_sockets[0].id, "grip");
    assert_eq!(
        rig.attachment_sockets[0].socket.as_deref(),
        Some("socket_grip.R")
    );
    for (i, expected) in grip.iter().enumerate() {
        assert!((rig.attachment_sockets[0].rest_mm[i] - expected).abs() < 0.01);
    }
    let box_comp = out
        .components
        .iter()
        .find(|c| c.id == "socket_box")
        .unwrap();
    let bounds = box_comp.bounds_mm.expect("bounds");
    let center = [
        (bounds[0] + bounds[3]) * 0.5,
        (bounds[1] + bounds[4]) * 0.5,
        (bounds[2] + bounds[5]) * 0.5,
    ];
    for (i, expected) in grip.iter().enumerate() {
        assert!(
            (center[i] - expected).abs() < 1.0,
            "socket frame center {center:?}"
        );
    }
    let before = out.materials["cloth"].color;
    let steel_before = out.materials["steel"].color;
    let palette = [[0.7, 0.1, 0.2], [0.1, 0.6, 0.3], [0.2, 0.2, 0.9]];
    apply_dye_palette(&mut out, &palette).expect("dye");
    assert_eq!(out.materials["cloth"].color, palette[0]);
    assert_ne!(out.materials["cloth"].color, before);
    assert_eq!(out.materials["steel"].color, steel_before);
    let mut bad = recipe.clone();
    bad["materials"]["cloth"]["dye_channel"] = json!(3);
    assert!(
        generate(&bad, &measurements).is_err(),
        "out-of-range dye channel rejected"
    );
}
