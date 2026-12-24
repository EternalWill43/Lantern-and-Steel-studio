//! The whole clip set on several bodies: hands, legs, arms, sword and shield
//! keep clear, corrected clips stay close to their sources, and equipping
//! looks at a bounded number of poses. Run with `--nocapture` for numbers.
use character_studio::assets::AssetPack;
use character_studio::clip_sweep::{sweep, sweep_only};
use character_studio::equipment_studio::*;
use character_studio::fighter::{FighterClip, preset_state};
use character_studio::motion_fit::Motion;
use character_studio::motion_set::{FIT_POSES, clip_set, dressed, timeline_turns};
use character_studio::preset::{CharacterState, MacroProfile};
use character_studio::rig::RigPoseEntry;
use character_studio::rigid_armor::FITTED;
use character_studio::studio::build_studio_payload;
use las_assetgen::report::count_triangle_intersections;
use pose_compose::{CompositionConfig, apply_solved_turns, compose};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const ATTACK: &str = "authored_sword_attack_v1";
const CLEAR: [&str; 4] = [
    "hand_hip_pairs",
    "leg_pairs",
    "arm_head_pairs",
    "weapon_pairs",
];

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

/// The owner build, the stock presets, and two that crowd the arms.
fn bodies(pack: &AssetPack) -> Vec<(&'static str, String)> {
    let build = |preset: &str, edit: &dyn Fn(&mut MacroProfile)| {
        let mut state = preset_state(pack, preset).unwrap();
        edit(&mut state.macro_profile);
        serde_json::to_string(&state).unwrap()
    };
    let mut out = vec![("owner", OWNER_CHARACTER_TEXT.to_owned())];
    for id in [
        "human_female",
        "human_male",
        "dark_elf_female",
        "dark_elf_male",
    ] {
        out.push((id, build(id, &|_| ())));
    }
    out.push(("heavy female", build("human_female", &|m| m.weight = 0.75)));
    out.push((
        "tall muscular male",
        build("human_male", &|m| (m.height, m.muscle) = (0.65, 0.75)),
    ));
    out
}

fn session(pack: &AssetPack, config: &str) -> EquipmentSession {
    EquipmentSession::from_character(pack, config, "test", PathBuf::new()).unwrap()
}

fn put(pack: &AssetPack, s: &mut EquipmentSession, slot: &str, text: &str) -> Value {
    let request = json!({"slot":slot,"recipe_text":text,"equipped":true});
    s.set_piece(pack, serde_json::from_value(request).unwrap())
        .unwrap_or_else(|e| panic!("{slot}: {e:#}"))
}

fn sum(sweep: &Value, key: &str) -> u64 {
    let clips = sweep["clips"].as_array().unwrap();
    clips.iter().map(|c| c[key].as_u64().unwrap()).sum()
}

fn assert_clear(name: &str, sweep: &Value) {
    for clip in sweep["clips"].as_array().unwrap() {
        for key in CLEAR {
            assert_eq!(clip[key], 0, "{name} {} {key}", clip["id"]);
        }
    }
    for key in ["arm_carriage", "arm_carriage_armed"] {
        for set in ["arms", "guard"] {
            for arm in sweep[key][set].as_array().unwrap() {
                assert_eq!(arm["blocked"], false, "{name} {key} {set} {arm}");
            }
        }
    }
    for c in sweep["arm_clearances"].as_array().unwrap() {
        assert_eq!(c["blocked"], false, "{name} {c}");
    }
}

/// Outward turn of the left and right arm in the normal gaits.
fn carriage(s: &Value) -> [f64; 2] {
    [0, 1].map(|i| s["arm_carriage"]["arms"][i]["out_deg"].as_f64().unwrap())
}

#[test]
fn every_clip_keeps_limbs_and_weapons_clear_on_every_body() {
    let Some(pack) = load_pack() else { return };
    let mut touched = 0;
    for (name, config) in bodies(&pack) {
        let s = session(&pack, &config);
        let source = sweep_only(&pack, &s, |id| id.ends_with("_source")).unwrap();
        let clips = source["clips"].as_array().unwrap();
        assert_eq!(clips.len(), 2);
        let before = [
            sum(&source, "hand_hip_pairs"),
            sum(&source, "arm_head_pairs"),
        ];
        touched += usize::from(before[0] > 0);
        let all = sweep(&pack, &s).unwrap();
        eprintln!(
            "{name:20} source walk hand/hip {:4}, source attack arm/head {:4} -> 0, 0; carriage {:.1?} deg",
            before[0],
            before[1],
            carriage(&all)
        );
        assert_clear(name, &all);
        let set = clip_set().unwrap();
        let listed = set.groups.iter().filter(|g| g.sweep).map(|g| g.clips.len());
        assert_eq!(
            all["clips"].as_array().unwrap().len(),
            listed.sum::<usize>()
        );
        assert_eq!(
            sum(&all, "samples"),
            s.character.motion.samples.len() as u64
        );
    }
    assert!(touched >= 3, "the source walk no longer shows the problem");
}

#[test]
fn heavier_and_armoured_outfits_hold_the_arms_wider() {
    let Some(pack) = load_pack() else { return };
    let heavy = {
        let mut state = preset_state(&pack, "human_female").unwrap();
        state.macro_profile.weight = 0.75;
        serde_json::to_string(&state).unwrap()
    };
    let mut angles = vec![];
    for config in [OWNER_CHARACTER_TEXT, &heavy] {
        let mut s = session(&pack, config);
        let bare = sweep_only(&pack, &s, |id| id == "walk").unwrap();
        let plate = TAILORED[..1].iter().chain(&LOWER).chain(&ARMS).copied();
        for (slot, text) in plate.chain(FITTED) {
            put(&pack, &mut s, slot, text);
        }
        let all = sweep(&pack, &s).unwrap();
        assert_clear("plate", &all);
        eprintln!(
            "carriage bare {:.1?}, plate {:.1?}",
            carriage(&bare),
            carriage(&all)
        );
        angles.push([carriage(&bare), carriage(&all)]);
    }
    let both = |a: [f64; 2]| a[0] + a[1];
    for [bare, plate] in &angles {
        assert!(both(*plate) > both(*bare) + 1.);
        assert!(plate.iter().all(|d| *d < 20.), "arms held out: {plate:?}");
    }
    assert!(both(angles[1][0]) > both(angles[0][0]) + 1.);
}

/// Full plate on six bodies: what equipment still cuts, and how deeply. Body
/// self-contact, where nothing can fit, is counted apart by the sweep.
#[test]
fn full_plate_clears_guard_and_look_limits() {
    let Some(pack) = load_pack() else { return };
    let mut all = bodies(&pack);
    all.retain(|(name, _)| !name.starts_with("dark_elf"));
    all.push(("lean male", {
        let mut state = preset_state(&pack, "human_male").unwrap();
        state.macro_profile.weight = 0.3;
        serde_json::to_string(&state).unwrap()
    }));
    // Most pairs over the look clips, and over everything.
    let limits = BTreeMap::from([
        ("owner", [200, 7400]),
        ("human_female", [1100, 10200]),
        ("heavy female", [1200, 7800]),
        ("human_male", [2600, 10100]),
        ("tall muscular male", [1550, 12100]),
        ("lean male", [1700, 8300]),
    ]);
    let mut failed = vec![];
    for (name, config) in all {
        let mut s = session(&pack, &config);
        let worn = TAILORED[..1].iter().chain(&LOWER).chain(&ARMS).copied();
        for (slot, text) in worn.chain(FITTED) {
            put(&pack, &mut s, slot, text);
        }
        let report = sweep(&pack, &s).unwrap();
        assert_clear(name, &report);
        let mut worst = BTreeMap::<(String, String), (u64, f64)>::new();
        let (mut look, mut total, mut own) = (0, 0, 0);
        for clip in report["clips"].as_array().unwrap() {
            let id = clip["id"].as_str().unwrap();
            let count = |v: &Value, k: &str| v[k].as_u64().unwrap();
            let gear = count(clip, "equipment_pairs");
            assert_eq!(gear + count(clip, "body_self_pairs"), count(clip, "pairs"));
            total += gear;
            own += count(clip, "body_self_pairs");
            if id.starts_with("look_") {
                look += gear;
            }
            for hit in clip["frames"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|f| f["contacts"].as_array().unwrap())
            {
                let short = |k: &str| {
                    hit[k]
                        .as_str()
                        .unwrap()
                        .rsplit('.')
                        .next()
                        .unwrap()
                        .to_owned()
                };
                let (mesh, against) = (short("mesh"), short("against"));
                let pairs = count(hit, "pairs") - count(hit, "body_self_pairs");
                // Standing or walking on guard, the arms stay off the metal.
                if id.starts_with("loco_guard")
                    && [&mesh, &against]
                        .iter()
                        .any(|m| m.starts_with("vambrace") || *m == "breast")
                    && pairs > 0
                {
                    failed.push(format!("{name} {id}: {hit}"));
                }
                if id.starts_with("look_") {
                    let e = worst.entry((mesh, against)).or_default();
                    e.0 += pairs;
                    e.1 = e.1.max(hit["equipment_depth_mm"].as_f64().unwrap());
                }
            }
        }
        let at = |a: &str, b: &str| {
            worst
                .get(&(a.into(), b.into()))
                .copied()
                .unwrap_or_default()
        };
        let guard = [0, 1].map(|i| {
            report["arm_carriage"]["guard"][i]["out_deg"]
                .as_f64()
                .unwrap()
        });
        let (neck, strap, breast) = (
            at("gorget", "body"),
            at("side_strap_L", "lame"),
            at("breast", "lame"),
        );
        eprintln!(
            "{name:20} guard {guard:.1?} deg; look pairs {look}, gorget/neck {neck:?} strap/lame {strap:?} breast/lame {breast:?}; all clips {total} equipment, {own} body"
        );
        if neck.0 > 620
            || neck.1 > 12.5
            || strap.0 > 110
            || strap.1 > 4.
            || breast.0 > 140
            || breast.1 > 5.
        {
            failed.push(format!(
                "{name}: gorget {neck:?} strap {strap:?} breast {breast:?}"
            ));
        }
        if look > limits[name][0] || total > limits[name][1] {
            failed.push(format!("{name}: {look} look pairs, {total} in all"));
        }
        assert!(guard.iter().all(|d| *d < 10.), "{name} guard {guard:?}");
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

fn pose_at(clip: &FighterClip, i: usize, joint: &str) -> RigPoseEntry {
    let entry = clip.states[i].pose.get(joint).cloned();
    entry.unwrap_or(RigPoseEntry {
        rotation: [0., 0., 0., 1.],
        translation: [0.; 3],
    })
}

/// Angle in degrees between two rotations.
fn apart(a: [f64; 4], b: [f64; 4]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    2. * dot.abs().min(1.).acos().to_degrees()
}

/// Only upper arms turn, so shoulders do not hunch, feet do not slide, and no
/// other joint can pass its limit.
#[test]
fn corrected_clips_only_turn_the_upper_arms_and_stay_smooth() {
    let Some(pack) = load_pack() else { return };
    let arms = ["mixamorig:LeftArm", "mixamorig:RightArm"];
    for (name, config) in bodies(&pack) {
        let s = session(&pack, &config);
        let core = serde_json::to_string(&s.character.clips[1].states).unwrap();
        let d = dressed(&pack, &s).unwrap();
        for (id, turning) in [("walk", &arms[..]), ("sword_attack", &arms[1..])] {
            let source = s.character.clips.iter().find(|c| c.id == id).unwrap();
            let (raw, clip) = (
                d.clip(&format!("{id}_source")).unwrap(),
                d.clip(id).unwrap(),
            );
            assert_eq!(raw.states, source.states, "{name} {id}: source changed");
            assert_eq!(raw.local_matrices, source.local_matrices);
            assert_eq!(raw.sample_times, clip.sample_times);
            let n = clip.states.len();
            let mut turns = vec![vec![]; turning.len()];
            for i in 0..n {
                for joint in pack.rig.spec.joints.iter().map(|j| j.name.as_str()) {
                    let [a, b] = [raw, clip].map(|c| pose_at(c, i, joint));
                    if let Some(k) = turning.iter().position(|j| *j == joint) {
                        assert_eq!(a.translation, b.translation);
                        turns[k].push(apart(a.rotation, b.rotation));
                    } else {
                        assert_eq!(a, b, "{name} {id} {joint}");
                    }
                }
            }
            for turn in &turns {
                let peak = turn.iter().copied().fold(0., f64::max);
                let step = turn.windows(2).map(|w| (w[1] - w[0]).abs());
                let step = step.fold(0., f64::max);
                eprintln!(
                    "{name:20} {id:13} turn {peak:5.1} deg, {step:4.1} between samples, {:.1} at the start",
                    turn[0]
                );
                if id == "walk" {
                    // The same angle throughout keeps the loop and the swing.
                    assert!(step < 1e-3 && peak < 20.);
                } else {
                    assert!(step < 10. && peak < 35.);
                    assert!(
                        turn[0] < 7. && turn[n - 1] < 0.5,
                        "starts and ends near the source"
                    );
                }
            }
        }
        assert_eq!(
            core,
            serde_json::to_string(&s.character.clips[1].states).unwrap()
        );
    }
}

#[test]
fn equipping_looks_at_a_bounded_choice_of_poses() {
    let Some(pack) = load_pack() else { return };
    let mut s = session(&pack, OWNER_CHARACTER_TEXT);
    assert!(s.character.motion.samples.len() > 1000);
    for (slot, text) in [TAILORED[0], LOWER[0], FITTED[0]] {
        let start = std::time::Instant::now();
        put(&pack, &mut s, slot, text);
        eprintln!("{slot}: {:.2} s", start.elapsed().as_secs_f64());
    }
    for slot in ["torso", "legs"] {
        let fits = s.compiled[slot].validation["motion_fit"].as_object();
        for fit in fits.unwrap().values() {
            assert!(fit["samples"].as_u64().unwrap() <= FIT_POSES as u64 + 1);
        }
    }
    let basic = clip_set().unwrap().groups[0].clips.clone();
    let samples = &s.character.motion.samples;
    let basic = samples.iter().filter(|m| basic.contains(&m.clip)).count();
    assert_eq!(basic, 65);
    let mut plates = 0;
    for c in &s.compiled["cuirass"].output.components {
        if let Some(n) = c
            .body_aware
            .as_ref()
            .and_then(|b| b["fit"]["swept_samples"].as_u64())
        {
            assert!(n as usize <= FIT_POSES + basic + 1, "{n}");
            plates += 1;
        }
    }
    assert!(plates > 0);
}

/// What Animation Studio plays by default, sampled between keys as well.
#[test]
fn timeline_walks_clear_the_hips_and_match_the_browser() {
    let Some(pack) = load_pack() else { return };
    let payload = build_studio_payload(&pack.rig.spec, &pack.animations.clips).unwrap();
    let walks = &clip_set().unwrap().timeline_walks;
    let ids: BTreeSet<_> = walks.iter().map(String::as_str).collect();
    let n = pack.rig.spec.joints.len();
    let mut parity = None;
    for (name, text) in bodies(&pack) {
        if !["owner", "human_male", "heavy female"].contains(&name) {
            continue;
        }
        let state: CharacterState = serde_json::from_str(&text).unwrap();
        let found = timeline_turns(&pack, &state, &payload.clips).unwrap();
        let s = session(&pack, &text);
        let body = &s.character.body_surface;
        let faces = |hand: bool| -> Vec<[u32; 3]> {
            let part = |v: u32| {
                let w = &body.weights[v as usize];
                let main = w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
                let role = s.character.fitted.joints[main as usize].role.as_str();
                if hand {
                    ["hand", "thumb", "index", "middle", "ring", "pinky"]
                        .iter()
                        .any(|k| role.starts_with(k))
                } else {
                    matches!(role, "pelvis" | "thigh")
                }
            };
            let all = body.skin_faces.iter().copied();
            all.filter(|f| f.iter().all(|&v| part(v))).collect()
        };
        let (hands, hips) = (faces(true), faces(false));
        let mut before = 0;
        for id in &ids {
            let mut config: CompositionConfig = serde_json::from_value(json!({
                "joint_count": n, "locomotion_clip_id": id, "clip_turns": found["clip_turns"]
            }))
            .unwrap();
            let duration = payload.clips[*id].duration_s;
            let mut pairs = [0, 0];
            for (k, count) in pairs.iter_mut().enumerate() {
                if k == 1 {
                    config.clip_turns.clear();
                }
                let mut clip = s.character.clips[1].clone();
                clip.sample_times = (0..60).map(|i| duration * f64::from(i) / 60.).collect();
                clip.states = clip
                    .sample_times
                    .iter()
                    .map(|&t| {
                        let pose = compose(&config, &payload.clips, t).unwrap().pose;
                        let mut state = s.character.clips[1].states[0].clone();
                        let joints = pack.rig.spec.joints.iter().map(|j| j.name.clone());
                        let entries = pose.rotations.iter().zip(&pose.translations);
                        state.pose = joints
                            .zip(entries.map(|(&rotation, &translation)| RigPoseEntry {
                                rotation,
                                translation,
                            }))
                            .collect();
                        state
                    })
                    .collect();
                let motion = Motion::sample(&pack, &s.character.fitted, &[clip]).unwrap();
                for sample in &motion.samples {
                    let skin = sample.skin(body);
                    *count += count_triangle_intersections(&skin, &hips, &skin, &hands, 100_000).0;
                }
            }
            assert_eq!(pairs[0], 0, "{name} {id}");
            before += pairs[1];
        }
        eprintln!("{name}: timeline walks hand/hip pairs {before} -> 0");
        parity.get_or_insert(found);
    }

    // The attack's turn follows its own hand solve, so it is applied apart.
    let config: CompositionConfig = serde_json::from_value(json!({
        "joint_count": n, "locomotion_clip_id": walks[0], "locomotion_speed": 1.3,
        "clip_turns": parity.unwrap()["clip_turns"]
    }))
    .unwrap();
    assert!(config.clip_turns[ATTACK][0].after_ik);
    let samples: Vec<_> = (0..40)
        .map(|i| {
            let (t, weight) = (f64::from(i) * 0.04, f64::from(i % 5) / 4.);
            let mut q = compose(&config, &payload.clips, t).unwrap().pose.rotations;
            apply_solved_turns(&config, ATTACK, t, weight, &mut q);
            json!({"t": t, "weight": weight, "rotations": q})
        })
        .collect();
    if Command::new("node").arg("--version").output().is_err() {
        println!("node not found: Rust/JS parity NOT checked");
        return;
    }
    let file = std::env::temp_dir().join(format!("clip-turns-parity-{}.json", std::process::id()));
    let clips = json!({walks[0].as_str(): payload.clips[&walks[0]]});
    let cases = json!({"config": config, "clips": clips, "attack": ATTACK, "samples": samples});
    std::fs::write(&file, serde_json::to_vec(&cases).unwrap()).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new("node")
        .arg(root.join("tests/clip_turns_parity.js"))
        .arg(root.join("web/pose_compose.js"))
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_file(&file).ok();
    let text = String::from_utf8_lossy(&out.stdout);
    println!("{text}");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}{errors}");
}
