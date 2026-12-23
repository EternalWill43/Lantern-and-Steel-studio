use las_assetgen::body_surface::{
    BODY_SURFACE_SCHEMA_VERSION, BodySurfaceContext, BodySurfaceIndex,
};
use las_assetgen::diagnostics::validate_recipe_value_with_output_with_body;
use las_assetgen::generator::generate_with_body;
use las_assetgen::las66_hierarchy::LAS66_JOINTS;
use las_assetgen::measurements::Measurements;
use las_assetgen::report::count_triangle_intersections;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn sphere_body(radius: f64, center: [f64; 3]) -> BodySurfaceContext {
    let rings = 16usize;
    let sectors = 32usize;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut faces = Vec::new();
    for r in 0..=rings {
        let phi = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * r as f64 / rings as f64;
        let cp = phi.cos();
        let sp = phi.sin();
        for s in 0..sectors {
            let th = std::f64::consts::TAU * s as f64 / sectors as f64;
            let n = [cp * th.sin(), sp, cp * th.cos()];
            positions.push([
                center[0] + radius * n[0],
                center[1] + radius * n[1],
                center[2] + radius * n[2],
            ]);
            normals.push(n);
        }
    }
    let vid = |r: usize, s: usize| (r * sectors + (s % sectors)) as u32;
    for r in 0..rings {
        for s in 0..sectors {
            let a = vid(r, s);
            let b = vid(r, s + 1);
            let c = vid(r + 1, s + 1);
            let d = vid(r + 1, s);
            if r > 0 {
                faces.push([a, b, c]);
            }
            if r < rings - 1 {
                faces.push([a, c, d]);
            }
        }
    }
    let joint_names: Vec<String> = LAS66_JOINTS.iter().map(|j| j.name.to_string()).collect();
    let spine_idx = joint_names
        .iter()
        .position(|n| n == "mixamorig:Spine2")
        .expect("LAS66 Spine2") as u16;
    let weights: Vec<Vec<(u16, f32)>> = positions
        .iter()
        .map(|_| vec![(spine_idx, 1.0_f32)])
        .collect();
    let mut landmarks_mm = BTreeMap::new();
    landmarks_mm.insert(
        "front".to_string(),
        [center[0], center[1], center[2] + radius],
    );
    landmarks_mm.insert(
        "top".to_string(),
        [center[0], center[1] + radius, center[2]],
    );
    landmarks_mm.insert(
        "back".to_string(),
        [center[0], center[1], center[2] - radius],
    );
    BodySurfaceContext {
        schema_version: BODY_SURFACE_SCHEMA_VERSION,
        asset_pack: "synthetic-sphere-pack".into(),
        topology_sha256: "synthetic-sphere-topology".into(),
        body_hash: "synthetic-sphere-body-hash".into(),
        source: "deterministic test sphere".into(),
        positions_mm: positions,
        normals_mm: normals,
        skin_faces: faces,
        joint_names,
        weights,
        landmarks_mm,
    }
}

fn measurements() -> Measurements {
    serde_json::from_str(include_str!("fixtures/hm08_measurements.json")).unwrap()
}

fn strip_recipe() -> Value {
    json!({
        "schema_version": 1,
        "id": "surface.test_strap",
        "name": "Surface-conforming synthetic strap",
        "materials": {"cloth": {"color": [0.2, 0.25, 0.3], "rough": 0.8, "metal": 0.0}},
        "equipment_rig": {
            "schema_version": 1,
            "contract": "las_equipment_rig_v1",
            "base_rig": "LAS Humanoid v1"
        },
        "components": [{
            "id": "strap",
            "material": "cloth",
            "geometry": {
                "type": "surface_conforming_strip",
                "target": "evaluated_body",
                "landmarks": ["front", "top", "back"],
                "width_mm": 20.0,
                "clearance_mm": 3.0,
                "thickness_mm": 1.5,
                "columns": 4,
                "rows": 14,
                "inherit_skin_weights": true
            }
        }]
    })
}

#[test]
fn surface_conforming_strip_builds_on_synthetic_evaluated_body() {
    let radius = 100.0;
    let center = [0.0, 1350.0, 0.0];
    let body = sphere_body(radius, center);
    let meas = measurements();
    let raw = strip_recipe();

    // Missing body context is a clear geometry diagnostic, not a silent fallback.
    let missing = generate_with_body(&raw, &meas, None).unwrap_err();
    assert!(
        format!("{missing:#}").contains("requires evaluated_body surface context"),
        "{missing:#}"
    );

    let out = generate_with_body(&raw, &meas, Some(&body)).expect("synthetic strip generates");
    assert!(out.validation.ok, "warnings {:?}", out.validation.warnings);
    assert_eq!(out.components.len(), 1);
    let comp = &out.components[0];
    assert_eq!(comp.geometry_type, "surface_conforming_strip");
    let info = comp.body_aware.as_ref().unwrap();
    assert_eq!(info["operation"], "surface_conforming_strip");
    assert_eq!(info["body_hash"], "synthetic-sphere-body-hash");
    assert_eq!(info["landmarks"], json!(["front", "top", "back"]));
    let fit = &comp.fitting.as_ref().unwrap()["meshes"][0]["report"];
    assert_eq!(fit["mode"], "conform_clearance");
    assert_eq!(fit["rejected"], false);
    assert_eq!(fit["body_intersection_pairs_before"], 0);
    assert_eq!(fit["body_intersection_pairs_after"], 0);
    assert_eq!(fit["vertices_below_clearance_after"], 0);
    assert!(fit["min_signed_clearance_after_mm"].as_f64().unwrap() >= 2.999);

    // Every generated vertex clears the actual evaluated body skin triangles
    // by at least the requested clearance (measured to nearest surface point).
    let index = BodySurfaceIndex::new(&body, &meas).unwrap();
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for gm in &out.meshes {
        let base = verts.len() as u32;
        for p in &gm.mesh.verts {
            let hit = index.nearest_hit(*p).expect("body hit");
            let signed =
                if las_assetgen::math::dot(las_assetgen::math::sub(*p, hit.point), hit.normal)
                    >= 0.0
                {
                    hit.distance
                } else {
                    -hit.distance
                };
            assert!(
                signed >= 2.999,
                "strip vertex clearance {signed} mm below requested 3 mm"
            );
            let d = [p[0] - center[0], p[1] - center[1], p[2] - center[2]];
            let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            assert!(r >= radius, "strip vertex must be outside nominal sphere");
            verts.push(*p);
        }
        for f in &gm.mesh.faces {
            faces.push([base + f[0], base + f[1], base + f[2]]);
        }
    }
    let (pairs, _) = count_triangle_intersections(
        &body.positions_mm,
        &body.skin_faces,
        &verts,
        &faces,
        200_000,
    );
    assert_eq!(pairs, 0);

    // Inherited body skin weights are exported as normalized max-4 LAS66 weights.
    let rig = out.rig.as_ref().expect("rig");
    assert_eq!(rig.canonical_joint_count, 66);
    assert_eq!(rig.auxiliary_joint_count, 0);
    assert_eq!(rig.component_rigs[0].mode, "inherited_body_weights");
    let mw = rig.mesh_weights.get("strap").unwrap();
    assert_eq!(mw.joints.len(), verts.len());
    assert!(mw.max_influences <= 4);
    assert!((mw.weight_sum_min - 1.0).abs() < 1e-3);
    assert!((mw.weight_sum_max - 1.0).abs() < 1e-3);
    assert_eq!(rig.validation["isolated_deformation_passed"], true);
    assert_eq!(
        out.metadata["inherited_body_weight_meshes"],
        json!(["strap"])
    );
    assert_eq!(
        out.metadata["body_context"]["body_hash"],
        "synthetic-sphere-body-hash"
    );
}

#[test]
fn fitting_detect_and_conform_modes_and_schema_validation() {
    let body = sphere_body(100.0, [0.0, 1350.0, 0.0]);
    let meas = measurements();
    let recipe = |mode: &str| -> Value {
        json!({
            "schema_version": 1,
            "id": format!("surface.probe_{mode}"),
            "materials": {"m": {"color": [0.5, 0.5, 0.5]}},
            "equipment_rig": {
                "schema_version": 1,
                "contract": "las_equipment_rig_v1",
                "base_rig": "LAS Humanoid v1"
            },
            "components": [{
                "id": "block",
                "material": "m",
                "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2"},
                "geometry": {"type": "box", "pos": [0.0, 1350.0, 0.0], "size": [20.0, 300.0, 300.0]},
                "rig": {"mode": "rigid_single_joint", "joint": "mixamorig:Spine2", "driving_joint": "mixamorig:Spine2"},
                "fitting": {"mode": mode, "clearance_mm": 3.0, "max_iterations": 2, "smoothing_iterations": 0}
            }]
        })
    };
    let detect = generate_with_body(&recipe("detect"), &meas, Some(&body)).expect("detect");
    let report = &detect.components[0].fitting.as_ref().unwrap()["meshes"][0]["report"];
    assert_eq!(report["mode"], "detect");
    assert!(report["body_intersection_pairs_before"].as_u64().unwrap() > 0);
    assert_eq!(
        report["body_intersection_pairs_after"],
        report["body_intersection_pairs_before"]
    );
    assert_eq!(report["vertices_moved"], 0);

    let err = generate_with_body(&recipe("conform_clearance"), &meas, Some(&body)).unwrap_err();
    assert!(
        format!("{err:#}").contains("unresolved body clearance after fitting"),
        "{err:#}"
    );

    // Schema validation rejects invalid width/mode clearly before generation.
    let mut bad = strip_recipe();
    bad["components"][0]["geometry"]["width_mm"] = json!(0.0);
    let (result, _) =
        validate_recipe_value_with_output_with_body(&bad, &meas, Some(&body), None, false);
    assert!(!result.ok);
    assert_eq!(result.category.as_deref(), Some("recipe_schema"));
    let mut bad_mode = recipe("detect");
    bad_mode["components"][0]["fitting"]["mode"] = json!("pull_hard");
    let (result, _) =
        validate_recipe_value_with_output_with_body(&bad_mode, &meas, Some(&body), None, false);
    assert!(!result.ok);
    assert_eq!(result.category.as_deref(), Some("recipe_schema"));
}
