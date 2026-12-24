//! Sweep two outfits on six bodies over the whole clip set and write a compact
//! summary, the evidence in `art/preview/equipment-studio/clip-sweep`.
//!
//!   CHARACTER_STUDIO_MPFB_DATA=... cargo run --release -p character-studio \
//!     --example clip_sweep_report -- <out.json> [body substring] [kit] [clip substring]
use character_studio::assets::AssetPack;
use character_studio::clip_sweep::sweep_only;
use character_studio::equipment_studio::*;
use character_studio::fighter::preset_state;
use character_studio::motion_set::clip_set;
use character_studio::preset::MacroProfile;
use character_studio::rigid_armor::FITTED;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn short(name: &Value) -> String {
    let name = name.as_str().unwrap_or("?");
    name.rsplit('.').next().unwrap_or(name).to_string()
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wanted = |i: usize, s: &str| args.get(i).is_none_or(|a| s.contains(a.as_str()));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map_or_else(|| root.join(".vendor/mpfb/data"), PathBuf::from);
    let targets = root.join("art/lab/character-studio/custom_targets");
    let pack = AssetPack::load(&data, Some(&targets))?;
    let build = |preset: &str, edit: &dyn Fn(&mut MacroProfile)| -> anyhow::Result<String> {
        let mut state = preset_state(&pack, preset)?;
        edit(&mut state.macro_profile);
        Ok(serde_json::to_string(&state)?)
    };
    let bodies = [
        ("owner", OWNER_CHARACTER_TEXT.to_owned()),
        ("female", build("human_female", &|_| ())?),
        ("male", build("human_male", &|_| ())?),
        ("heavy female", build("human_female", &|m| m.weight = 0.75)?),
        (
            "tall muscular male",
            build("human_male", &|m| (m.height, m.muscle) = (0.65, 0.75))?,
        ),
        ("lean male", build("human_male", &|m| m.weight = 0.3)?),
    ];
    // Linen, gambeson, mail, trousers, boots; and the fitted plate kit.
    let cloth: Vec<_> = TAILORED[..3].iter().chain(&LOWER).copied().collect();
    let plate: Vec<_> = TAILORED[..1]
        .iter()
        .chain(&LOWER)
        .chain(&ARMS)
        .copied()
        .chain(FITTED)
        .collect();
    let mut runs = vec![];
    for (body, config) in bodies.iter().filter(|b| wanted(1, b.0)) {
        for (kit, pieces) in [("cloth", &cloth), ("plate", &plate)] {
            if !wanted(2, kit) {
                continue;
            }
            let start = Instant::now();
            let mut s = EquipmentSession::from_character(&pack, config, body, PathBuf::new())?;
            let build_s = start.elapsed().as_secs_f64();
            let (mut equip, mut rejected) = (BTreeMap::new(), vec![]);
            for (slot, text) in pieces {
                let start = Instant::now();
                let piece = json!({"slot":slot,"recipe_text":text,"equipped":true});
                if let Err(e) = s.set_piece(&pack, serde_json::from_value(piece)?) {
                    rejected.push(json!({"slot":slot,"error":format!("{e:#}")}));
                }
                equip.insert(slot, (start.elapsed().as_secs_f64() * 100.).round() / 100.);
            }
            let start = Instant::now();
            let set = clip_set()?;
            let sweep = sweep_only(&pack, &s, |id| {
                set.group(id).is_some_and(|g| g.sweep) && wanted(3, id)
            })?;
            let sweep_s = start.elapsed().as_secs_f64();
            let mut clips = vec![];
            for c in sweep["clips"].as_array().into_iter().flatten() {
                let mut by = BTreeMap::<String, u64>::new();
                for f in c["frames"].as_array().into_iter().flatten() {
                    for h in ["contacts", "weapon_contacts"]
                        .iter()
                        .filter_map(|k| f[*k].as_array())
                        .flatten()
                    {
                        let pair = format!("{} into {}", short(&h["mesh"]), short(&h["against"]));
                        let own = h["body_self_pairs"].as_u64().unwrap_or(0);
                        let real = h["pairs"].as_u64().unwrap_or(0) - own;
                        if real > 0 {
                            *by.entry(pair).or_default() += real;
                        }
                    }
                }
                let mut most: Vec<_> = by.into_iter().collect();
                most.sort_by_key(|e| std::cmp::Reverse(e.1));
                most.truncate(6);
                let bend = c["rigidity"].as_array().into_iter().flatten();
                let bend = bend
                    .filter(|r| r["plate"] == true)
                    .filter_map(|r| r["max_edge_change_mm"].as_f64())
                    .fold(0., f64::max);
                clips.push(json!({"id":c["id"],"samples":c["samples"],"pairs":c["pairs"],"peak_pairs":c["peak_pairs"],
                    "body_self_pairs":c["body_self_pairs"],"equipment_pairs":c["equipment_pairs"],
                    "equipment_depth_mm":c["equipment_depth_mm"],"max_depth_mm":c["max_depth_mm"],"fit_depth_mm":c["fit_depth_mm"],
                    "hand_hip_pairs":c["hand_hip_pairs"],"leg_pairs":c["leg_pairs"],"arm_head_pairs":c["arm_head_pairs"],
                    "weapon_pairs":c["weapon_pairs"],"weapon_depth_mm":c["weapon_depth_mm"],
                    "plate_edge_change_mm":bend,"most":most}));
            }
            let sum = |k: &str| clips.iter().filter_map(|c| c[k].as_u64()).sum::<u64>();
            eprintln!(
                "{body} {kit}: build {build_s:.2}s, equip {equip:?}, sweep {} samples {sweep_s:.1}s; hand/hip {} legs {} arm/head {} weapon {}",
                sum("samples"),
                sum("hand_hip_pairs"),
                sum("leg_pairs"),
                sum("arm_head_pairs"),
                sum("weapon_pairs")
            );
            eprintln!(
                "  arms {}",
                sweep["arm_carriage_armed"]["guard"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .chain(
                        sweep["arm_carriage_armed"]["arms"]
                            .as_array()
                            .into_iter()
                            .flatten()
                    )
                    .map(|a| format!(
                        "{} {}+{} {} |",
                        short(&a["joint"]),
                        a["out_deg"],
                        a["look_out_deg"],
                        a["blocked"]
                    ))
                    .collect::<String>()
            );
            for c in clips.iter().filter(|c| {
                c["equipment_pairs"] != 0 || c["body_self_pairs"] != 0 || c["weapon_pairs"] != 0
            }) {
                eprintln!(
                    "  {:26} self {:>5} gear {:>5} depth {:>5} gear {:>5} fit {:>5}  {}",
                    c["id"].as_str().unwrap_or(""),
                    c["body_self_pairs"],
                    c["equipment_pairs"],
                    c["max_depth_mm"],
                    c["equipment_depth_mm"],
                    c["fit_depth_mm"],
                    c["most"]
                );
            }
            runs.push(json!({"body":body,"kit":kit,"character_build_s":build_s,"equip_s":equip,"rejected":rejected,"sweep_s":sweep_s,
                "arm_carriage":sweep["arm_carriage"]["arms"],"arm_carriage_armed":sweep["arm_carriage_armed"]["arms"],
                "guard_carriage":sweep["arm_carriage"]["guard"],"guard_carriage_armed":sweep["arm_carriage_armed"]["guard"],
                "arm_clearances":sweep["arm_clearances"],"clips":clips}));
        }
    }
    let out = args.first().map_or("clip_sweep.json", |s| s.as_str());
    // One run per line keeps the file small and still readable in a diff.
    let lines: Vec<_> = runs.iter().map(Value::to_string).collect();
    std::fs::write(
        out,
        format!(
            "{{\"schema\":\"las.equipment_studio.clip_sweep_summary\",\"runs\":[\n{}\n]}}\n",
            lines.join(",\n")
        ),
    )?;
    Ok(())
}
