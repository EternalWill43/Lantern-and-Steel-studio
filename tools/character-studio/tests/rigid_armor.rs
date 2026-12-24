use character_studio::assets::AssetPack;
use character_studio::equipment_studio::{
    EquipmentSession, LOWER, OWNER_CHARACTER_TEXT, TAILORED, export_budget_glb, export_session_glb,
};
use character_studio::glb::{ParsedGlb, parse_glb, read_accessor_f32};
use character_studio::rigid_armor::FITTED;
use glam::{Mat4, Quat, Vec3};
use las_assetgen::rigid_armor::{edge_strain, rigid_deviation};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn load_pack_or_skip() -> Option<AssetPack> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("../../.vendor/mpfb/data"));
    if !data.join("3dobjs/base.obj").is_file() {
        eprintln!("MPFB canonical body data unavailable; skipping rigid armor test");
        return None;
    }
    let targets = root.join("../../art/lab/character-studio/custom_targets");
    Some(AssetPack::load(&data, Some(&targets)).unwrap())
}

fn owner(pack: &AssetPack) -> EquipmentSession {
    EquipmentSession::from_character(pack, OWNER_CHARACTER_TEXT, "owner", PathBuf::new()).unwrap()
}

/// The four clips every outfit is played in. `tests/clip_sweep.rs` covers the
/// whole clip set.
fn sweep_basic(pack: &AssetPack, s: &EquipmentSession) -> anyhow::Result<Value> {
    let basic = ["neutral_idle", "walk", "sword_guard", "sword_attack"];
    character_studio::clip_sweep::sweep_only(pack, s, |id| basic.contains(&id))
}

fn apply(
    s: &mut EquipmentSession,
    pack: &AssetPack,
    slot: &str,
    text: &str,
) -> anyhow::Result<Value> {
    let req = json!({"slot":slot,"recipe_text":text,"equipped":true});
    s.set_piece(pack, serde_json::from_value(req).unwrap())
}

/// Peak pairs, touching samples, deepest and garment-caused depth in mm, and
/// the body regions at the peak.
type Peaks = BTreeMap<(String, String), (u64, usize, f64, f64, String)>;

/// Every contact on a plate.
fn plate_contacts(sweep: &Value) -> Peaks {
    let mut peaks = Peaks::new();
    for clip in sweep["clips"].as_array().unwrap() {
        for frame in clip["frames"].as_array().unwrap() {
            for hit in frame["contacts"].as_array().unwrap() {
                let [a, b] = ["mesh", "against"].map(|k| hit[k].as_str().unwrap().to_string());
                if !a.contains("armor.fitted_") && !b.contains("armor.fitted_") {
                    continue;
                }
                let n = hit["pairs"].as_u64().unwrap();
                let e = peaks.entry((a, b)).or_default();
                e.1 += 1;
                e.2 = e.2.max(hit["max_depth_mm"].as_f64().unwrap());
                e.3 = e.3.max(hit["fit_depth_mm"].as_f64().unwrap());
                if n > e.0 {
                    e.0 = n;
                    e.4 = format!("{}@{} {}", clip["id"], frame["time_s"], hit["body_roles"]);
                }
            }
        }
    }
    peaks
}

/// The bare torso garment set, or every quilted and mail layer as well.
fn dress(pack: &AssetPack, s: &mut EquipmentSession, torso_layers: usize) {
    for (slot, text) in TAILORED[..torso_layers].iter().copied().chain(LOWER) {
        apply(s, pack, slot, text).unwrap();
    }
    for (slot, text) in FITTED {
        apply(s, pack, slot, text).unwrap();
    }
}

fn plate_reports(s: &EquipmentSession) -> Vec<Value> {
    s.compiled
        .values()
        .flat_map(|cp| &cp.output.components)
        .filter_map(|c| {
            let mut b = c.body_aware.clone()?;
            b["id"] = json!(c.id);
            (b["operation"] == "fitted_plate").then_some(b)
        })
        .collect()
}

fn short(mesh: &str) -> &str {
    mesh.rsplit('.').next().unwrap()
}

#[test]
fn skinned_metal_stretches_and_is_named() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s = owner(&pack);
    let legacy = include_str!("../../../crates/assetgen/recipes/fighter/fighter.cuirass.json");
    apply(&mut s, &pack, "legacy", legacy).unwrap();
    let warnings = &s.compiled["legacy"].warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("cuirass_front") && w.contains("will stretch")),
        "{warnings:?}"
    );
    let sweep = sweep_basic(&pack, &s).unwrap();
    let mut worst = 0.0_f64;
    for clip in sweep["clips"].as_array().unwrap() {
        for r in clip["rigidity"].as_array().unwrap() {
            worst = worst.max(r["max_edge_change_mm"].as_f64().unwrap());
        }
        eprintln!(
            "legacy cuirass {} peak pairs {}",
            clip["id"], clip["peak_pairs"]
        );
    }
    eprintln!("legacy cuirass largest edge change {worst:.2} mm");
    assert!(worst > 20.);
}

#[test]
fn fitted_plates_stay_rigid_and_clear_of_their_support() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut failed = Vec::new();
    for (id, layers) in [
        ("owner", 1),
        ("owner", 3),
        ("dark_elf_female", 3),
        ("dark_elf_male", 1),
        ("human_female", 1),
        ("human_male", 3),
    ] {
        let mut s = owner(&pack);
        if id != "owner" {
            let state = character_studio::fighter::preset_state(&pack, id).unwrap();
            s.import_character(&pack, &serde_json::to_string(&state).unwrap(), id)
                .unwrap();
        }
        dress(&pack, &mut s, layers);
        let plates = plate_reports(&s);
        assert_eq!(plates.len(), 16);
        for p in &plates {
            // Both of a pair are cut alike, though the stored swing is one-sided.
            if let Some(side) = p["id"].as_str().unwrap().strip_suffix("_L") {
                let twin = format!("{side}_R");
                let twin = plates.iter().find(|q| q["id"] == twin.as_str()).unwrap();
                if side == "cap" {
                    for end in 0..2 {
                        let cut = |p: &Value| p["edge_relief_mm"][end].as_f64().unwrap();
                        let (l, r) = (cut(p), cut(twin));
                        assert!(
                            (l - r).abs() < 1.5,
                            "{id} cap cut {l} mm left, {r} mm right"
                        );
                    }
                }
            }
            if !p["overlap"].is_null() {
                let [least, need] =
                    ["least_mm", "required_mm"].map(|k| p["overlap"][k].as_f64().unwrap());
                assert!(least >= need - 0.02, "{id} {p}");
            }
        }
        let sweep = sweep_basic(&pack, &s).unwrap();
        let clips = sweep["clips"].as_array().unwrap();
        assert_eq!(
            clips
                .iter()
                .map(|c| c["samples"].as_u64().unwrap())
                .sum::<u64>(),
            65
        );
        let mut worst = [0.0_f64; 3];
        for clip in clips {
            let rigid: Vec<_> = clip["rigidity"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["plate"] == true)
                .collect();
            assert_eq!(rigid.len(), 16);
            for r in rigid {
                assert_eq!(r["single_joint"], true, "{r}");
                for (w, key) in worst.iter_mut().zip([
                    "max_edge_change_mm",
                    "max_edge_strain",
                    "max_solid_deviation_mm",
                ]) {
                    *w = w.max(r[key].as_f64().unwrap());
                }
            }
        }
        eprintln!("{id}/{layers}: edge change, strain, deviation {worst:?}");
        assert!(worst[0] < 0.01 && worst[1] < 1e-3 && worst[2] < 0.01);

        // Trunk and shin plates never do more than graze each other, and never
        // touch a garment.
        let contacts = plate_contacts(&sweep);
        let arm = |m: &str| m.contains("shoulders.") || m.contains("forearms.");
        for ((mesh, against), hit) in &contacts {
            eprintln!("  {} / {}: {hit:?}", short(mesh), short(against));
            assert!(
                against == "body"
                    || arm(mesh)
                    || arm(against)
                    || (against.contains("armor.fitted_") && hit.2 < 1.),
                "{id}/{layers} {mesh} / {against}: {hit:?}"
            );
            assert!(!mesh.contains("greave"), "{id}/{layers} {mesh}: {hit:?}");
            // The raised arm folds past caps and breastplate; the metal itself
            // may account for only a little of that.
            if (mesh.contains("cap_") || mesh.contains("breast")) && hit.3 > 11. {
                failed.push(format!("{id}/{layers} {mesh} / {against}: {hit:?}"));
            }
        }
        // Quiet clips are clean. What is left comes from the arm raised and
        // brought across the chest in the attack.
        for clip in clips {
            let peak = clip["frames"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    f["contacts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|h| {
                            ["mesh", "against"]
                                .iter()
                                .any(|k| h[k].as_str().unwrap().contains("armor.fitted_"))
                        })
                        .map(|h| h["pairs"].as_u64().unwrap())
                        .sum::<u64>()
                })
                .max()
                .unwrap();
            eprintln!("  {} peak plate pairs {peak}", clip["id"]);
            let limit = match clip["id"].as_str().unwrap() {
                "sword_attack" => 80,
                _ => 0,
            };
            if peak > limit {
                failed.push(format!("{id}/{layers} {} peak {peak}", clip["id"]));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

fn verts(s: &EquipmentSession, slot: &str) -> Vec<Vec<[f64; 3]>> {
    let meshes = &s.compiled[slot].output.meshes;
    meshes.iter().map(|m| m.mesh.verts.clone()).collect()
}

#[test]
fn plates_refit_with_their_layers_and_edits_are_transactional() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s = owner(&pack);
    let cuirass = FITTED[0].1;
    apply(&mut s, &pack, "torso", TAILORED[0].1).unwrap();
    apply(&mut s, &pack, "cuirass", cuirass).unwrap();
    let thin = verts(&s, "cuirass");
    // Putting padding on underneath moves the plate out.
    apply(&mut s, &pack, "padding", TAILORED[1].1).unwrap();
    let thick = verts(&s, "cuirass");
    assert_ne!(thin, thick);
    let state = |s: &mut EquipmentSession, equipped: Option<bool>, visible: Option<bool>| {
        let req = json!({"slot":"padding","equipped":equipped,"visible":visible});
        s.set_piece_state(&pack, serde_json::from_value(req).unwrap())
            .unwrap();
    };
    // Hidden padding keeps its space, unequipped padding gives it up.
    state(&mut s, None, Some(false));
    assert_eq!(verts(&s, "cuirass"), thick);
    state(&mut s, Some(false), None);
    assert_eq!(verts(&s, "cuirass"), thin);
    state(&mut s, Some(true), None);
    assert_eq!(verts(&s, "cuirass"), thick);

    // Dressing in the other order gives the same metal.
    let mut other = owner(&pack);
    for (slot, text) in [("cuirass", cuirass), TAILORED[1], TAILORED[0]] {
        apply(&mut other, &pack, slot, text).unwrap();
    }
    assert_eq!(verts(&other, "cuirass"), thick);

    // Rejected edits leave recipe and mesh alone.
    let kept = s
        .pieces
        .iter()
        .find(|p| p.slot == "cuirass")
        .unwrap()
        .recipe_text
        .clone();
    let mut bad: Value = serde_json::from_str(cuirass).unwrap();
    bad["components"][0]["rig"] = json!({"mode":"flexible_weighted"});
    let bent = format!(
        "{:#}",
        apply(&mut s, &pack, "cuirass", &bad.to_string()).unwrap_err()
    );
    assert!(bent.contains("rigid"), "{bent}");
    let mut bad: Value = serde_json::from_str(cuirass).unwrap();
    bad["components"][1]["geometry"]["overlap"]["component"] = json!("absent");
    let lost = format!(
        "{:#}",
        apply(&mut s, &pack, "cuirass", &bad.to_string()).unwrap_err()
    );
    assert!(lost.contains("absent"), "{lost}");
    assert_eq!(verts(&s, "cuirass"), thick);
    assert_eq!(
        s.pieces
            .iter()
            .find(|p| p.slot == "cuirass")
            .unwrap()
            .recipe_text,
        kept
    );
    s.remove_piece("padding").unwrap();
    assert_eq!(verts(&s, "cuirass"), thin);

    // Editing one plate refits only what is stacked from there up. Moving it
    // above the pauldrons and back must match dressing from scratch.
    apply(&mut s, &pack, "shoulders", FITTED[1].1).unwrap();
    let before = verts(&s, "shoulders");
    let mut high: Value = serde_json::from_str(cuirass).unwrap();
    for c in high["components"].as_array_mut().unwrap() {
        if c["geometry"]["type"] == "fitted_plate" {
            c["geometry"]["stack"] = json!(9);
        }
    }
    apply(&mut s, &pack, "cuirass", &high.to_string()).unwrap();
    let mut fresh = owner(&pack);
    apply(&mut fresh, &pack, "torso", TAILORED[0].1).unwrap();
    apply(&mut fresh, &pack, "shoulders", FITTED[1].1).unwrap();
    apply(&mut fresh, &pack, "cuirass", &high.to_string()).unwrap();
    for slot in ["shoulders", "cuirass"] {
        assert_eq!(verts(&s, slot), verts(&fresh, slot), "{slot}");
    }
    apply(&mut s, &pack, "cuirass", cuirass).unwrap();
    assert_eq!(verts(&s, "shoulders"), before);
}

fn index(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

/// Unsigned accessor data of any width, widened to u32.
fn read_uint(glb: &ParsedGlb, accessor: usize) -> Vec<u32> {
    let a = &glb.json["accessors"][accessor];
    let view = &glb.json["bufferViews"][index(&a["bufferView"])];
    let at = |v: &Value| v["byteOffset"].as_u64().unwrap_or(0) as usize;
    let per = match a["type"].as_str().unwrap() {
        "SCALAR" => 1,
        "VEC4" => 4,
        other => panic!("{other}"),
    };
    let width = match index(&a["componentType"]) {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        other => panic!("{other}"),
    };
    assert!(view["byteStride"].is_null());
    let start = at(a) + at(view);
    glb.bin[start..start + index(&a["count"]) * per * width]
        .chunks(width)
        .map(|b| b.iter().rev().fold(0, |n, &x| n << 8 | u32::from(x)))
        .collect()
}

/// Play every clip in the file and measure plates as any glTF viewer would.
fn exported_plate_bend(glb: &ParsedGlb) -> (usize, f64, f64) {
    let json = &glb.json;
    let nodes = json["nodes"].as_array().unwrap();
    let f3 = |v: &Value, or: f32| {
        v.as_array().map_or(Vec3::splat(or), |a| {
            Vec3::from_array(std::array::from_fn(|i| a[i].as_f64().unwrap() as f32))
        })
    };
    let rest: Vec<(Vec3, Quat, Vec3)> = nodes
        .iter()
        .map(|n| {
            assert!(n["matrix"].is_null());
            let q = n["rotation"].as_array().map_or(Quat::IDENTITY, |a| {
                Quat::from_array(std::array::from_fn(|i| a[i].as_f64().unwrap() as f32))
            });
            (f3(&n["translation"], 0.), q, f3(&n["scale"], 1.))
        })
        .collect();
    let mut parent = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in n["children"].as_array().into_iter().flatten() {
            parent[index(c)] = Some(i);
        }
    }
    let mut plates = 0;
    let (mut change, mut away) = (0.0_f64, 0.0_f64);
    for node in nodes {
        let Some(mesh) = node["mesh"].as_u64().map(|m| &json["meshes"][m as usize]) else {
            continue;
        };
        if !mesh["name"]
            .as_str()
            .unwrap_or("")
            .contains("armor.fitted_")
        {
            continue;
        }
        plates += 1;
        let prim = &mesh["primitives"][0];
        let attr = &prim["attributes"];
        let points: Vec<Vec3> = read_accessor_f32(glb, index(&attr["POSITION"]))
            .unwrap()
            .chunks(3)
            .map(Vec3::from_slice)
            .collect();
        let joints = read_uint(glb, index(&attr["JOINTS_0"]));
        let weights = read_accessor_f32(glb, index(&attr["WEIGHTS_0"])).unwrap();
        let faces: Vec<[u32; 3]> = read_uint(glb, index(&prim["indices"]))
            .chunks(3)
            .map(|f| [f[0], f[1], f[2]])
            .collect();
        let skin = &json["skins"][index(&node["skin"])];
        let bones = skin["joints"].as_array().unwrap();
        // Shoulder caps also need the two equipment pivots.
        let pivots = las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS.len();
        let capped = mesh["name"].as_str().unwrap().contains("cap_");
        assert_eq!(bones.len(), if capped { 66 + pivots } else { 66 });
        let inverse: Vec<Mat4> = read_accessor_f32(glb, index(&skin["inverseBindMatrices"]))
            .unwrap()
            .chunks(16)
            .map(Mat4::from_cols_slice)
            .collect();
        let wide = |p: Vec3| p.as_dvec3().to_array();
        let still: Vec<_> = points.iter().map(|&p| wide(p)).collect();
        for clip in json["animations"].as_array().unwrap() {
            let tracks: Vec<_> = clip["channels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| {
                    let out = index(&clip["samplers"][index(&c["sampler"])]["output"]);
                    let path = c["target"]["path"].as_str().unwrap();
                    (
                        index(&c["target"]["node"]),
                        path,
                        read_accessor_f32(glb, out).unwrap(),
                    )
                })
                .collect();
            let width = |path: &str| if path == "rotation" { 4 } else { 3 };
            let frames = tracks.iter().map(|t| t.2.len() / width(t.1)).max().unwrap();
            for frame in 0..frames {
                let mut local = rest.clone();
                for (node, path, data) in &tracks {
                    let n = width(path);
                    let k = frame.min(data.len() / n - 1) * n;
                    match *path {
                        "rotation" => local[*node].1 = Quat::from_slice(&data[k..k + 4]),
                        "translation" => local[*node].0 = Vec3::from_slice(&data[k..k + 3]),
                        _ => local[*node].2 = Vec3::from_slice(&data[k..k + 3]),
                    }
                }
                let skinned: Vec<Mat4> = bones
                    .iter()
                    .zip(&inverse)
                    .map(|(b, inv)| {
                        let mut m = *inv;
                        let mut at = Some(index(b));
                        while let Some(i) = at {
                            let (t, q, s) = local[i];
                            m = Mat4::from_scale_rotation_translation(s, q.normalize(), t) * m;
                            at = parent[i];
                        }
                        m
                    })
                    .collect();
                let moved: Vec<_> = points
                    .iter()
                    .enumerate()
                    .map(|(v, &p)| {
                        let sum = (0..4).fold(Vec3::ZERO, |sum, k| {
                            let w = weights[v * 4 + k];
                            sum + skinned[joints[v * 4 + k] as usize].transform_point3(p) * w
                        });
                        wide(sum)
                    })
                    .collect();
                change = change.max(edge_strain(&still, &moved, &faces).0 * 1000.);
                away = away.max(rigid_deviation(&still, &moved) * 1000.);
            }
        }
    }
    (plates, change, away)
}

#[test]
fn exported_files_keep_plates_rigid_within_the_dressed_budget() {
    let Some(pack) = load_pack_or_skip() else {
        return;
    };
    let mut s = owner(&pack);
    dress(&pack, &mut s, 1);
    let source = export_session_glb(&pack, &s).unwrap();
    let reduced = export_budget_glb(&pack, &s, 7500).unwrap();
    for (label, glb) in [("source", &source), ("budget", &reduced)] {
        let doc = parse_glb(&glb.bytes).unwrap();
        assert_eq!(doc.json["animations"].as_array().unwrap().len(), 4);
        let triangles: usize = doc.json["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["primitives"].as_array().unwrap())
            .map(|p| index(&doc.json["accessors"][index(&p["indices"])]["count"]) / 3)
            .sum();
        let (plates, change, away) = exported_plate_bend(&doc);
        eprintln!(
            "{label}: {triangles} triangles, {plates} plates, edge change {change:.5} mm, deviation {away:.5} mm"
        );
        assert_eq!(plates, 16);
        assert!(change < 0.01 && away < 0.02, "{change} {away}");
        if label == "budget" {
            assert!(triangles <= 7500);
            assert_eq!(triangles, glb.report.triangle_count);
            eprintln!(
                "{}",
                doc.json["asset"]["extras"]["generated_equipment_bridge"]["budget"]
            );
        }
    }
}
