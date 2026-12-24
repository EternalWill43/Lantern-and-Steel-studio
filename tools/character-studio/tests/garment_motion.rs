//! Flexible garments against posed skin at every stored clip sample, with
//! the clip-aware fit on and off. Run with `--nocapture` for the table.
use character_studio::assets::AssetPack;
use character_studio::equipment_studio::*;
use character_studio::fighter::preset_state;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn load_pack() -> Option<AssetPack> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map_or_else(|| root.join(".vendor/mpfb/data"), PathBuf::from);
    if !data.join("3dobjs/base.obj").is_file() {
        eprintln!("MPFB data unavailable; skipping");
        return None;
    }
    let targets = root.join("art/lab/character-studio/custom_targets");
    Some(AssetPack::load(&data, Some(&targets)).unwrap())
}

/// The four clips every outfit is played in. `tests/clip_sweep.rs` covers the
/// whole clip set.
fn sweep_basic(pack: &AssetPack, s: &EquipmentSession) -> anyhow::Result<Value> {
    let basic = ["neutral_idle", "walk", "sword_guard", "sword_attack"];
    character_studio::clip_sweep::sweep_only(pack, s, |id| basic.contains(&id))
}

/// Linen, gambeson, mail, trousers, boots.
fn outfit() -> impl Iterator<Item = (&'static str, &'static str)> {
    TAILORED[..3].iter().chain(&LOWER).copied()
}

fn with_fit(text: &str, fit: Value) -> String {
    let mut recipe: Value = serde_json::from_str(text).unwrap();
    for c in recipe["components"].as_array_mut().unwrap() {
        if c["geometry"]["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("tailored_"))
        {
            c["geometry"]["motion_fit"] = fit.clone();
        }
    }
    recipe.to_string()
}

fn put(pack: &AssetPack, s: &mut EquipmentSession, slot: &str, text: &str) -> anyhow::Result<()> {
    let request = json!({"slot":slot,"recipe_text":text,"equipped":true});
    s.set_piece(pack, serde_json::from_value(request).unwrap())
        .map(|_| ())
}

fn dress(pack: &AssetPack, config: &str, mode: &str) -> EquipmentSession {
    let mut s = EquipmentSession::from_character(pack, config, "test", PathBuf::new()).unwrap();
    for (slot, text) in outfit() {
        let text = with_fit(text, json!({"mode":mode}));
        put(pack, &mut s, slot, &text).unwrap_or_else(|e| panic!("{slot} {mode}: {e:#}"));
    }
    s
}

#[derive(Debug, Default, Clone, Copy)]
struct Contact {
    pairs: u64,
    depth: f64,
    fit: f64,
}

/// Contacts per clip and garment slot over all samples.
fn contacts(pack: &AssetPack, s: &EquipmentSession) -> BTreeMap<(String, String), Contact> {
    let sweep = sweep_basic(pack, s).unwrap();
    let mut out = BTreeMap::<_, Contact>::new();
    for clip in sweep["clips"].as_array().unwrap() {
        for frame in clip["frames"].as_array().unwrap() {
            for hit in frame["contacts"].as_array().unwrap() {
                let arms = hit["mesh"].as_str().unwrap().contains("bracers");
                // Layers beneath may graze where the arm folds, never press in.
                let graze = hit["max_depth_mm"].as_f64().unwrap() < 0.05;
                assert!(
                    arms || graze || hit["against"] == "body",
                    "garment contact: {hit}"
                );
                assert_eq!(hit["capped"], false);
                let slot = hit["mesh"].as_str().unwrap().split('.').next().unwrap();
                let key = (clip["id"].as_str().unwrap().to_owned(), slot.to_owned());
                let c = out.entry(key).or_default();
                c.pairs += hit["pairs"].as_u64().unwrap();
                c.depth = c.depth.max(hit["max_depth_mm"].as_f64().unwrap());
                c.fit = c.fit.max(hit["fit_depth_mm"].as_f64().unwrap());
            }
        }
    }
    out
}

fn total(c: &BTreeMap<(String, String), Contact>, clip: &str) -> Contact {
    c.iter()
        .filter(|(k, _)| k.0 == clip)
        .fold(Contact::default(), |a, (_, c)| Contact {
            pairs: a.pairs + c.pairs,
            depth: a.depth.max(c.depth),
            fit: a.fit.max(c.fit),
        })
}

/// The human and dark elf presets share a body and differ only at the ears.
fn bodies(pack: &AssetPack) -> Vec<(&'static str, String)> {
    let build = |preset: &str, edit: &dyn Fn(&mut character_studio::preset::MacroProfile)| {
        let mut state = preset_state(pack, preset).unwrap();
        edit(&mut state.macro_profile);
        serde_json::to_string(&state).unwrap()
    };
    vec![
        ("owner", OWNER_CHARACTER_TEXT.to_owned()),
        ("female", build("human_female", &|_| ())),
        ("male", build("human_male", &|_| ())),
        ("heavy female", build("human_female", &|m| m.weight = 0.75)),
        (
            "tall muscular male",
            build("human_male", &|m| (m.height, m.muscle) = (0.65, 0.75)),
        ),
        ("lean male", build("human_male", &|m| m.weight = 0.3)),
    ]
}

#[test]
fn clip_fit_reduces_contacts() {
    let Some(pack) = load_pack() else { return };
    // Cumulative pairs allowed in walk and sword_attack. The arms now swing
    // clear, so what is left of the walk is the inner thighs of fuller figures
    // rubbing. Male attacks keep a strap pinched between raised arm and
    // collarbone.
    let limits = BTreeMap::from([
        ("owner", [0, 0]),
        ("female", [40, 0]),
        ("male", [5, 65]),
        ("heavy female", [370, 0]),
        ("tall muscular male", [0, 190]),
        ("lean male", [4, 0]),
    ]);
    let mut failed = Vec::new();
    for (name, config) in bodies(&pack) {
        let before = contacts(&pack, &dress(&pack, &config, "off"));
        let s = dress(&pack, &config, "clips");
        for piece in s.compiled.values() {
            let body = &s.character.body_surface;
            for m in &piece.output.meshes {
                let hits = las_assetgen::report::count_triangle_intersections(
                    &body.positions_mm,
                    &body.skin_faces,
                    &m.mesh.verts,
                    &m.mesh.faces,
                    1,
                );
                assert_eq!(hits, (0, false), "{name} {} at rest", m.name);
            }
        }
        let after = contacts(&pack, &s);
        for clip in &s.character.clips {
            let (b, a) = (total(&before, &clip.id), total(&after, &clip.id));
            eprintln!(
                "{name:20} {:13} pairs {:4} -> {:4}  depth {:5.2} -> {:5.2}  fit {:5.2} -> {:5.2}",
                clip.id, b.pairs, a.pairs, b.depth, a.depth, b.fit, a.fit
            );
            let limit = match clip.id.as_str() {
                "walk" => limits[name][0],
                "sword_attack" => limits[name][1],
                _ => 0,
            };
            // Depth may not grow, and the garment's own share stays under 2 mm.
            if a.depth > b.depth + 0.05 || a.fit > 2. || a.pairs > limit {
                failed.push(format!("{name} {}: {b:?} -> {a:?}", clip.id));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Sleeves and bracers on the same bodies. A fully bent elbow folds the skin
/// onto itself, and the sleeve with it, so attacks allow more depth.
#[test]
fn arm_patterns_follow_the_bending_arm() {
    let Some(pack) = load_pack() else { return };
    let mut failed = Vec::new();
    for (name, config) in bodies(&pack) {
        let mut results = Vec::new();
        for mode in ["off", "clips"] {
            let mut s =
                EquipmentSession::from_character(&pack, &config, "test", PathBuf::new()).unwrap();
            for (slot, text) in ARMS {
                let off = with_fit(text, json!({"mode":"off"}));
                put(&pack, &mut s, slot, if mode == "off" { &off } else { text })
                    .unwrap_or_else(|e| panic!("{name} {slot} {mode}: {e:#}"));
            }
            results.push(contacts(&pack, &s));
        }
        for clip in ["neutral_idle", "walk", "sword_guard", "sword_attack"] {
            for (slot, _) in ARMS {
                let [b, a] = [0, 1].map(|i: usize| {
                    let key = (clip.to_owned(), slot.to_owned());
                    results[i].get(&key).copied().unwrap_or_default()
                });
                eprintln!(
                    "{name:20} {clip:13} {slot:8} pairs {:4} -> {:4}  depth {:5.2} -> {:5.2}  fit {:5.2} -> {:5.2}",
                    b.pairs, a.pairs, b.depth, a.depth, b.fit, a.fit
                );
                let limit = if clip == "sword_attack" { 8. } else { 1.5 };
                if a.fit > limit || (clip == "neutral_idle" && a.pairs > 0) {
                    failed.push(format!("{name} {clip} {slot}: {b:?} -> {a:?}"));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn clip_fit_is_deterministic_and_within_budget() {
    let Some(pack) = load_pack() else { return };
    let config = serde_json::to_string(&preset_state(&pack, "human_female").unwrap()).unwrap();
    let [a, b] = [0, 1].map(|_| dress(&pack, &config, "clips"));
    let off = dress(&pack, &config, "off");
    let mut moved = 0;
    for (slot, _) in outfit() {
        let verts = |s: &EquipmentSession| s.compiled[slot].output.meshes[0].mesh.verts.clone();
        assert_eq!(verts(&a), verts(&b), "{slot}");
        assert_eq!(verts(&a).len(), verts(&off).len(), "{slot}");
        moved += (verts(&a) != verts(&off)) as usize;
    }
    assert!(moved >= 3);
    let glb = export_budget_glb(&pack, &a, 7500).unwrap();
    let doc = character_studio::glb::parse_glb(&glb.bytes).unwrap();
    let indices: u64 = doc.json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["primitives"].as_array().unwrap())
        .map(|p| {
            let accessor = p["indices"].as_u64().unwrap() as usize;
            doc.json["accessors"][accessor]["count"].as_u64().unwrap()
        })
        .sum();
    eprintln!("dressed GLB: {} triangles", indices / 3);
    assert!(indices / 3 <= 7500);
    assert_eq!(indices as usize / 3, glb.report.triangle_count);
}

#[test]
fn bad_clip_fit_leaves_the_outfit_alone() {
    let Some(pack) = load_pack() else { return };
    let mut s =
        EquipmentSession::from_character(&pack, OWNER_CHARACTER_TEXT, "owner", PathBuf::new())
            .unwrap();
    let linen = TAILORED[0].1;
    put(&pack, &mut s, "torso", linen).unwrap();
    let (revision, verts) = (
        s.revision,
        s.compiled["torso"].output.meshes[0].mesh.verts.clone(),
    );
    for fit in [
        json!({"clearance_mm":6}),
        json!({"max_offset_mm":41}),
        json!({"press_mm":-1}),
        json!({"falloff":1}),
        json!({"iterations":0}),
        json!({"mode":"always"}),
        json!({"unknown":1}),
        json!({"clips":["no_such_clip"]}),
    ] {
        let text = with_fit(linen, fit.clone());
        assert!(put(&pack, &mut s, "torso", &text).is_err(), "{fit}");
        assert_eq!(s.revision, revision);
        assert_eq!(s.compiled["torso"].output.meshes[0].mesh.verts, verts);
    }
    // Rigid plate must keep its shape.
    let plate = with_fit(ARTICULATED_PLATE, json!({}));
    assert!(put(&pack, &mut s, "plate", &plate).is_err());
    let one = with_fit(linen, json!({"clips":["walk"],"press_mm":0}));
    put(&pack, &mut s, "torso", &one).unwrap();
    assert_eq!(
        s.compiled["torso"].validation["motion_fit"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()["samples"],
        31,
        "30 walk samples and rest"
    );
}
