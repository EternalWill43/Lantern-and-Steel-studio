//! scratch probe
use character_studio::assets::AssetPack;
use character_studio::equipment_studio::*;
use character_studio::fighter::preset_state;
use character_studio::rigid_armor::FITTED;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn load_pack() -> AssetPack {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = PathBuf::from(std::env::var_os("CHARACTER_STUDIO_MPFB_DATA").unwrap());
    AssetPack::load(
        &data,
        Some(&root.join("art/lab/character-studio/custom_targets")),
    )
    .unwrap()
}
fn main() {
    let pack = load_pack();
    let build = |preset: &str, edit: &dyn Fn(&mut character_studio::preset::MacroProfile)| {
        let mut state = preset_state(&pack, preset).unwrap();
        edit(&mut state.macro_profile);
        serde_json::to_string(&state).unwrap()
    };
    let bodies = vec![
        ("owner", OWNER_CHARACTER_TEXT.to_owned()),
        ("female", build("human_female", &|_| ())),
        ("male", build("human_male", &|_| ())),
        ("heavy female", build("human_female", &|m| m.weight = 0.75)),
        (
            "tall muscular male",
            build("human_male", &|m| (m.height, m.muscle) = (0.65, 0.75)),
        ),
        ("lean male", build("human_male", &|m| m.weight = 0.3)),
    ];
    for (name, config) in bodies {
        for kit in ["cloth", "plate"] {
            let t = Instant::now();
            let mut s =
                EquipmentSession::from_character(&pack, &config, name, PathBuf::new()).unwrap();
            eprintln!(
                "== {name} {kit}: character {:.2}s",
                t.elapsed().as_secs_f64()
            );
            let mut worst = 0.0f64;
            let slots: Vec<(&str, &str)> = if kit == "cloth" {
                TAILORED[..3].iter().chain(&LOWER).copied().collect()
            } else {
                TAILORED[..1]
                    .iter()
                    .chain(&LOWER)
                    .chain(&ARMS)
                    .copied()
                    .chain(FITTED)
                    .collect()
            };
            for (slot, text) in slots {
                let t = Instant::now();
                let r = json!({"slot":slot,"recipe_text":text,"equipped":true});
                if let Err(e) = s.set_piece(&pack, serde_json::from_value(r).unwrap()) {
                    eprintln!("REJECT {slot} {e:#}");
                }
                let d = t.elapsed().as_secs_f64();
                worst = worst.max(d);
                eprint!("{slot} {d:.2}s ");
            }
            eprintln!("worst equip {worst:.2}");
            let run = |s: &EquipmentSession, what: &str| {
                let t = Instant::now();
                let sweep = sweep_clips(&pack, s).unwrap();
                let d = t.elapsed().as_secs_f64();
                if let Some(o) = std::env::var_os("OUT") {
                    std::fs::write(
                        PathBuf::from(o).join(format!("{name}_{kit}.json").replace(' ', "_")),
                        serde_json::to_vec(&sweep).unwrap(),
                    )
                    .unwrap();
                }
                let n: u64 = sweep["clips"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["samples"].as_u64().unwrap())
                    .sum();
                eprintln!(
                    "carriage {}\narmed {}\nclear {}",
                    sweep["arm_carriage"]["arms"],
                    sweep["arm_carriage_armed"]["arms"],
                    sweep["arm_clearances"]
                );
                eprintln!("{what}: {n} samples {d:.2}s");
                for c in sweep["clips"].as_array().unwrap() {
                    let fr = c["frames"].as_array().unwrap();
                    let sum = |k: &str| fr.iter().map(|f| f[k].as_u64().unwrap()).sum::<u64>();
                    if sum("total")
                        + sum("hand_hip_pairs")
                        + sum("leg_pairs")
                        + sum("weapon_pairs")
                        + sum("arm_head_pairs")
                        == 0
                    {
                        continue;
                    }
                    let mut by = std::collections::BTreeMap::<String, u64>::new();
                    for f in fr {
                        for h in f["contacts"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .chain(f["weapon_contacts"].as_array().unwrap())
                        {
                            let sh = |k: &str| {
                                h[k].as_str()
                                    .unwrap()
                                    .rsplit('.')
                                    .next()
                                    .unwrap()
                                    .to_string()
                            };
                            *by.entry(format!("{}/{}", sh("mesh"), sh("against")))
                                .or_default() += h["pairs"].as_u64().unwrap();
                        }
                    }
                    let mut by: Vec<_> = by.into_iter().collect();
                    by.sort_by_key(|e| std::cmp::Reverse(e.1));
                    by.truncate(5);
                    eprintln!(
                        "  {:28} n{:3} pairs {:6} peak {:5} depth {:5.1} fit {:5.1} handhip {:5} legs {:4} armhead {:4} weap {:5}/{:5.1} {:?}",
                        c["id"].as_str().unwrap(),
                        fr.len(),
                        sum("total"),
                        c["peak_pairs"],
                        c["max_depth_mm"].as_f64().unwrap(),
                        c["fit_depth_mm"].as_f64().unwrap(),
                        sum("hand_hip_pairs"),
                        sum("leg_pairs"),
                        sum("arm_head_pairs"),
                        sum("weapon_pairs"),
                        c["weapon_depth_mm"].as_f64().unwrap(),
                        by
                    );
                }
                let _ = Value::Null;
            };
            if std::env::var_os("NOSWEEP").is_some() {
                dressed_probe(&pack, &s);
            } else {
                run(&s, "all");
            }
        }
        if std::env::var_os("ONE").is_some() {
            break;
        }
    }
}
fn dressed_probe(pack: &AssetPack, s: &EquipmentSession) {
    let d = character_studio::motion_set::dressed(pack, s).unwrap();
    eprintln!("{} {:?}", d.report["arms"], d.clearances);
}
