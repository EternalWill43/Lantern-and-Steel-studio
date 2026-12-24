//! Layer model, mouse aim, action library and Rust/JS parity. Needs no MPFB
//! data except the fitted-character export: the rest runs on the tracked
//! reference skeleton.

use character_studio::action_library::{
    ActionLibrary, action_library, build_combat_clips, build_library, joint_positions, simulate,
    validate_model,
};
use character_studio::assets::AssetPack;
use character_studio::morph::evaluate;
use character_studio::preset::CharacterState;
use pose_compose::layers::{
    LayerInput, LayerKind, LayerRuntime, LayerWork, SEQUENCE_DT, Sequence, advance, run_sequence,
    sequence_input,
};
use pose_compose::{Quat, SampledPose, quat_inv, quat_mul, sample_clip};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::process::Command;

fn lib() -> &'static ActionLibrary {
    action_library().expect("shipped library bakes")
}

fn joint(name: &str) -> usize {
    let full = format!("mixamorig:{name}");
    let joints = &lib().skeleton.joints;
    joints.iter().position(|j| *j == full).expect(name)
}

fn angle(a: Quat, b: Quat) -> f64 {
    let d = quat_mul(quat_inv(a), b);
    let v = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    (2.0 * v.atan2(d[3].abs())).to_degrees()
}

fn sequence(id: &str) -> &'static Sequence {
    let s = lib().model.sequences.iter().find(|s| s.id == id);
    s.expect("shipped sequence")
}

/// Actor-space rotation of every joint.
fn world(pose: &SampledPose) -> Vec<Quat> {
    let sk = &lib().skeleton;
    let mut out: Vec<Quat> = Vec::new();
    for j in 0..sk.joints.len() {
        let local = quat_mul(sk.bind_local_rotations[j], pose.rotations[j]);
        out.push(sk.parents[j].map_or(local, |p| quat_mul(out[p], local)));
    }
    out
}

fn assert_limits(pose: &SampledPose, what: &str) {
    for (j, q) in pose.rotations.iter().enumerate() {
        let a = angle([0.0, 0.0, 0.0, 1.0], *q);
        let limit = lib().joint_limits_deg[j];
        assert!(
            a <= limit + 1e-6,
            "{what}: {} at {a:.1} deg exceeds {limit}",
            lib().skeleton.joints[j]
        );
    }
}

#[test]
fn layers_partition_the_body() {
    let l = lib();
    let joints = &l.skeleton.joints;
    let mask = |id: &str| -> BTreeSet<usize> {
        let layer = l.model.layer(id).expect(id);
        let m = l.model.mask(layer, joints);
        (0..m.len()).filter(|j| m[*j] > 0.0).collect()
    };
    let (loco, torso) = (mask("locomotion"), mask("torso"));
    let (off, main) = (mask("off_hand"), mask("main_hand"));
    assert_eq!(loco.len(), joints.len(), "locomotion covers every bone");
    assert_eq!((torso.len(), off.len(), main.len()), (6, 24, 24));
    assert!(off.is_disjoint(&main) && torso.is_disjoint(&off) && torso.is_disjoint(&main));
    assert!(off.iter().all(|j| joints[*j].contains("Left")));
    assert!(main.iter().all(|j| joints[*j].contains("Right")));
    // What no action layer touches is exactly root, pelvis and legs.
    let action: BTreeSet<usize> = torso.iter().chain(&off).chain(&main).copied().collect();
    let rest: Vec<&String> = (0..joints.len())
        .filter(|j| !action.contains(j))
        .map(|j| &joints[j])
        .collect();
    assert_eq!(rest.len(), 12);
    assert!(rest.iter().all(|n| {
        let leg = ["root", "Hips", "UpLeg", "Leg", "Foot", "Toe"];
        leg.iter().any(|p| n.contains(p))
    }));
}

#[test]
fn clips_only_move_the_layers_they_declare() {
    let l = lib();
    for d in &l.declarations {
        let clip = &l.clips[&d.clip_id];
        assert!(!d.drives.is_empty());
        let mut allowed = vec![false; l.skeleton.joints.len()];
        for id in &d.drives {
            let layer = l.model.layer(id).expect("declared layer exists");
            for (j, w) in l.model.mask(layer, &l.skeleton.joints).iter().enumerate() {
                allowed[j] |= *w > 0.0;
            }
        }
        for f in &clip.frames {
            for (j, q) in f.rotations.iter().enumerate() {
                assert!(allowed[j] || *q == [0.0, 0.0, 0.0, 1.0], "{}", d.clip_id);
            }
        }
    }
}

#[test]
fn validation_reports_broken_models() {
    let good = serde_json::to_value(&lib().model).unwrap();
    assert_eq!(validate_model(&good).unwrap(), Vec::<String>::new());
    let broken = |path: &str, value: Value| {
        let mut m = good.clone();
        *m.pointer_mut(path).expect(path) = value;
        validate_model(&m).unwrap().join("\n")
    };
    assert!(broken("/regions/head/0", json!("nope")).contains("unknown joint"));
    assert!(broken("/regions/head/0", json!("mixamorig:Hips")).contains("is in both"));
    assert!(broken("/initial_state", json!("nope")).contains("initial_state"));
    assert!(
        broken(
            "/states/guard/tracks/main_hand/clip_id",
            json!("act_block_hold")
        )
        .contains("does not declare layer 'main_hand'")
    );
    assert!(broken("/aim/bones/0/max_yaw_deg", json!(-1.0)).contains("non-negative"));
    assert!(!broken("/layers", json!(7)).is_empty());
}

#[test]
fn baking_is_deterministic() {
    let again = build_library().unwrap();
    assert_eq!(
        serde_json::to_string(&again.clips).unwrap(),
        serde_json::to_string(&lib().clips).unwrap()
    );
}

#[test]
fn library_clips_respect_limits_and_loop_cleanly() {
    let l = lib();
    for d in l
        .declarations
        .iter()
        .filter(|d| d.clip_id != "mixamo_walking__in_place")
    {
        let clip = &l.clips[&d.clip_id];
        let frames = &clip.frames;
        for f in frames {
            let pose = SampledPose {
                rotations: f.rotations.clone(),
                translations: f.translations.clone(),
            };
            assert_limits(&pose, &format!("{} at {:.3}s", d.clip_id, f.time));
        }
        if !d.looped {
            continue;
        }
        let n = frames.len();
        assert_eq!(frames[0].rotations, frames[n - 1].rotations);
        assert_eq!(frames[0].translations, frames[n - 1].translations);
        // The step across the seam changes no more than steps inside do.
        for j in 0..l.skeleton.joints.len() {
            let step = |a: usize, b: usize| {
                let (a, b) = (frames[a].rotations[j], frames[b].rotations[j]);
                quat_mul(quat_inv(a), b)
            };
            let bend = |a: Quat, b: Quat| angle(a, b);
            let seam = bend(step(n - 2, n - 1), step(0, 1));
            let inside = (1..n - 1)
                .map(|i| bend(step(i - 1, i), step(i, i + 1)))
                .fold(0.0, f64::max);
            assert!(
                seam <= inside * 1.1 + 0.05,
                "{} {}: seam {seam:.3} vs {inside:.3} deg",
                d.clip_id,
                l.skeleton.joints[j]
            );
        }
    }
}

#[test]
fn planted_feet_track_the_ground() {
    let l = lib();
    let toes = [joint("LeftToeBase"), joint("RightToeBase")];
    let floor = joint_positions(l, &SampledPose::identity(l.skeleton.joints.len()))[toes[0]][2];
    for set in [&l.model.locomotion.normal, &l.model.locomotion.guarded] {
        for slot in &set.slots {
            if slot.clip_id.starts_with("mixamo") {
                continue;
            }
            let clip = &l.clips[&slot.clip_id];
            let speed = slot.stride_m / clip.duration_s;
            assert!((speed - slot.speed_m_s).abs() < 0.02, "{}", slot.clip_id);
            let (s, c) = slot.angle_deg.to_radians().sin_cos();
            let balls: Vec<_> = clip
                .frames
                .iter()
                .map(|f| {
                    (
                        f.time,
                        joint_positions(l, &sample_clip(clip, f.time, false)),
                    )
                })
                .collect();
            let mut planted = 0;
            for w in balls.windows(2) {
                let dt = w[1].0 - w[0].0;
                let mut down = 0;
                for t in toes {
                    let (a, b) = (w[0].1[t], w[1].1[t]);
                    assert!(a[2] > floor - 1e-4, "{} sinks", slot.clip_id);
                    if a[2] < floor + 1e-4 && b[2] < floor + 1e-4 {
                        down += 1;
                        // Existing shielded steps slide up to 2.3 mm a sample.
                        let dx = b[0] - a[0] + s * speed * dt;
                        let dy = b[1] - a[1] + c * speed * dt;
                        let slide = dx.hypot(dy);
                        assert!(slide < 0.0005, "{} slides {slide}", slot.clip_id);
                    }
                }
                planted += usize::from(down > 0);
            }
            assert_eq!(planted, balls.len() - 1, "{} floats", slot.clip_id);
        }
    }
}

#[test]
fn forward_walks_share_a_foot_phase() {
    let l = lib();
    let set = &l.model.locomotion;
    let ankle = joint("LeftFoot");
    for slot in [&set.normal.slots[0], &set.guarded.slots[0]] {
        let clip = &l.clips[&slot.clip_id];
        let foremost = (0..200)
            .map(|i| {
                let p = i as f64 / 200.0;
                let t = (p + slot.phase_offset_cycles).rem_euclid(1.0) * clip.duration_s;
                (joint_positions(l, &sample_clip(clip, t, true))[ankle][1], p)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1;
        let off = (foremost + 0.5).rem_euclid(1.0) - 0.5;
        println!("{}: left foot foremost at {foremost:.3}", slot.clip_id);
        assert!(off.abs() < 0.07, "{}: {foremost}", slot.clip_id);
    }
}

fn settled(input: &LayerInput) -> LayerRuntime {
    let mut rt = LayerRuntime::new(&lib().model);
    for _ in 0..240 {
        advance(&lib().model, &mut rt, input, SEQUENCE_DT);
    }
    rt
}

fn pose_of(work: &mut LayerWork, rt: &LayerRuntime) -> SampledPose {
    let l = lib();
    work.evaluate(&l.model, &l.skeleton, &l.clips, rt).unwrap();
    work.pose.clone()
}

#[test]
fn aim_at_zero_is_identity() {
    let l = lib();
    let mut off = l.model.clone();
    for layer in &mut off.layers {
        layer.enabled &= layer.kind != LayerKind::Aim;
    }
    let rt = settled(&LayerInput {
        movement: [0.0, 1.0],
        stance: true,
        ..Default::default()
    });
    let with = pose_of(&mut LayerWork::new(&l.model, &l.skeleton), &rt);
    let mut work = LayerWork::new(&off, &l.skeleton);
    work.evaluate(&off, &l.skeleton, &l.clips, &rt).unwrap();
    assert_eq!(with, work.pose);
}

#[test]
fn aim_turns_the_head_onto_the_look_and_leaves_the_legs() {
    let l = lib();
    let mut work = LayerWork::new(&l.model, &l.skeleton);
    let look = |yaw: f64, pitch: f64| {
        settled(&LayerInput {
            look: [yaw, pitch],
            stance: true,
            ..Default::default()
        })
    };
    let rest = pose_of(&mut work, &look(0.0, 0.0));
    let aimed = pose_of(&mut work, &look(40.0, 25.0));
    let (a, b) = (world(&rest), world(&aimed));
    let turn = quat_mul(b[joint("Head")], quat_inv(a[joint("Head")]));
    // Rz(-40) * Rx(25)
    let want = quat_mul(
        pose_compose::quat_axis_angle([0.0, 0.0, 1.0], -40f64.to_radians()),
        pose_compose::quat_axis_angle([1.0, 0.0, 0.0], 25f64.to_radians()),
    );
    assert!(
        angle(turn, want) < 0.05,
        "head turned {}",
        angle(turn, want)
    );
    for (j, name) in l.skeleton.joints.iter().enumerate() {
        let aim = l.model.aim.bones.iter().any(|b| b.joint == *name);
        if !aim {
            assert_eq!(rest.rotations[j], aimed.rotations[j], "{name}");
        }
    }
    // Shield and sword hands swing round with the look.
    for hand in ["LeftHand", "RightHand"] {
        assert!(angle(a[joint(hand)], b[joint(hand)]) > 25.0);
    }
}

#[test]
fn aim_clamps_hold_at_any_look() {
    let l = lib();
    let mut work = LayerWork::new(&l.model, &l.skeleton);
    let rt = settled(&LayerInput {
        stance: true,
        block: true,
        ..Default::default()
    });
    for (yaw, pitch) in [(500.0, 400.0), (-500.0, -400.0), (90.0, -90.0)] {
        pose_of(&mut work, &rt);
        work.apply_aim(&l.model.aim, &l.skeleton, yaw, pitch);
        assert_eq!(work.aim.len(), l.model.aim.bones.len());
        for (a, b) in work.aim.iter().zip(&l.model.aim.bones) {
            assert!(a.yaw_deg.abs() <= b.max_yaw_deg && a.pitch_deg.abs() <= b.max_pitch_deg);
            // Arms turn against a downward look, by too little to reach a limit.
            assert!(a.clamped || b.pitch_down.is_some());
        }
        assert_limits(&work.pose, "extreme aim");
    }
    // Raw mouse input past the limits is held by the runtime as well.
    let rt = settled(&LayerInput {
        look: [0.0, 900.0],
        ..Default::default()
    });
    assert!(rt.look_pitch.x <= l.model.aim.max_pitch_up_deg + 1e-9);
}

/// Largest joint speed and frame-to-frame speed change over a sequence at
/// 60 Hz, in degrees per frame.
fn motion(seq: &Sequence, movement: Option<[f64; 2]>) -> (f64, f64, String) {
    let l = lib();
    let mut work = LayerWork::new(&l.model, &l.skeleton);
    let mut rt = LayerRuntime::new(&l.model);
    let (mut speed, mut jerk, mut at) = (0.0f64, 0.0f64, String::new());
    let mut last: Option<(SampledPose, Vec<Quat>)> = None;
    for step in 0..(seq.duration_s / SEQUENCE_DT) as usize {
        let input = sequence_input(seq, step, movement);
        advance(&l.model, &mut rt, &input, SEQUENCE_DT);
        if step % 2 == 1 {
            continue;
        }
        let pose = pose_of(&mut work, &rt);
        assert_limits(&pose, &format!("{} at {:.2}s", seq.id, rt.time_s));
        let mut steps = Vec::new();
        for j in 0..pose.rotations.len() {
            let prev = last
                .as_ref()
                .map_or(pose.rotations[j], |p| p.0.rotations[j]);
            let d = quat_mul(quat_inv(prev), pose.rotations[j]);
            if let Some((_, before)) = &last {
                speed = speed.max(angle([0.0, 0.0, 0.0, 1.0], d));
                if let Some(b) = before.get(j) {
                    let change = angle(*b, d);
                    if change > jerk {
                        jerk = change;
                        let name = &l.skeleton.joints[j];
                        at = format!("{name} {:.3}s in {}", rt.time_s, rt.state().state);
                    }
                }
            }
            steps.push(d);
        }
        if last.is_none() {
            steps.clear();
        }
        last = Some((pose, steps));
    }
    (speed, jerk, at)
}

#[test]
fn sequences_never_pop() {
    for seq in &lib().model.sequences {
        for movement in [None, Some([0.0, 1.0]), Some([-1.0, 1.0]), Some([1.0, 0.0])] {
            let (speed, jerk, at) = motion(seq, movement);
            println!(
                "{:22} {movement:?}: {speed:.1} deg/frame, change {jerk:.1} ({at})",
                seq.id
            );
            // The fastest authored cut peaks near 27 degrees a frame.
            assert!(speed < 32.0, "{} moves {speed:.1} deg in a frame", seq.id);
            assert!(jerk < 16.0, "{} jumps by {jerk:.1} deg: {at}", seq.id);
        }
    }
}

#[test]
fn block_lowers_before_the_swing_and_returns_to_guard() {
    let l = lib();
    let seq = sequence("block_swing_recover");
    let mut work = LayerWork::new(&l.model, &l.skeleton);
    let shield = joint("LeftHand");
    for movement in [None, Some([0.0, 1.0])] {
        let mut rt = LayerRuntime::new(&l.model);
        let mut states: Vec<String> = Vec::new();
        let (mut held, mut lowest) = (f64::MIN, f64::MAX);
        for step in 0..(seq.duration_s / SEQUENCE_DT) as usize {
            advance(
                &l.model,
                &mut rt,
                &sequence_input(seq, step, movement),
                SEQUENCE_DT,
            );
            let state = &rt.state().state;
            if states.last() != Some(state) {
                states.push(state.clone());
            }
            let height = joint_positions(l, &pose_of(&mut work, &rt))[shield][2];
            match state.as_str() {
                "block_hold" => held = held.max(height),
                "swing_light_1" => lowest = lowest.min(height),
                _ => {}
            }
        }
        assert_eq!(
            states,
            [
                "guard",
                "block_raise",
                "block_hold",
                "open_light",
                "swing_light_1",
                "guard"
            ]
        );
        assert!(held - lowest > 0.2, "shield drops {:.2} m", held - lowest);
        let travelled = rt.position[1];
        assert_eq!(movement.is_some(), travelled > 1.0, "moved {travelled}");
    }
}

/// Attacking and letting go of block together must still lower the shield, in
/// whichever order the two arrive.
#[test]
fn releasing_block_while_attacking_never_skips_lowering() {
    let l = lib();
    let holding = LayerInput {
        block: true,
        stance: true,
        ..Default::default()
    };
    for (press, open) in [
        ("attack_light", "open_light"),
        ("attack_heavy", "open_heavy"),
    ] {
        for released_first in [0, 1, 6, 12] {
            let mut rt = settled(&holding);
            let mut input = LayerInput {
                block: false,
                ..holding.clone()
            };
            for _ in 0..released_first {
                advance(&l.model, &mut rt, &input, SEQUENCE_DT);
            }
            input.press = Some(press.into());
            advance(&l.model, &mut rt, &input, SEQUENCE_DT);
            assert_eq!(rt.state().state, open, "{released_first} steps after");
        }
    }
}

/// How far planted feet drift while the runtime itself drives the ground.
#[test]
fn feet_stay_planted_while_travelling_in_any_direction() {
    let l = lib();
    let toes = [joint("LeftToeBase"), joint("RightToeBase")];
    let mut work = LayerWork::new(&l.model, &l.skeleton);
    for (stance, deg) in [false, true]
        .into_iter()
        .flat_map(|s| (0..16).map(move |i| (s, f64::from(i) * 22.5)))
    {
        let (s, c) = deg.to_radians().sin_cos();
        let input = LayerInput {
            movement: [s, c],
            stance,
            ..Default::default()
        };
        let mut rt = settled(&input);
        let mut last: Option<Vec<[f64; 3]>> = None;
        let (mut drift, mut frames) = (0.0f64, 0.0);
        for _ in 0..240 {
            let from = rt.position;
            advance(&l.model, &mut rt, &input, SEQUENCE_DT);
            let at = joint_positions(l, &pose_of(&mut work, &rt));
            if let Some(prev) = &last {
                let moved = [rt.position[0] - from[0], rt.position[1] - from[1]];
                let low = if at[toes[0]][2] < at[toes[1]][2] {
                    toes[0]
                } else {
                    toes[1]
                };
                let (a, b) = (prev[low], at[low]);
                drift += (b[0] - a[0] + moved[0]).hypot(b[1] - a[1] + moved[1]);
                frames += 1.0;
            }
            last = Some(at);
        }
        let slide = drift / (frames * SEQUENCE_DT);
        println!("stance {stance:5} {deg:5} deg: planted foot drifts {slide:.3} m/s");
        // The tracked walk brings its own drift; everything else is tighter.
        let limit = if stance { 0.06 } else { 0.25 };
        assert!(slide < limit, "{deg}: {slide}");
    }
}

/// The browser mirror gives the same poses. Skips when `node` is missing.
#[test]
fn javascript_mirror_matches_rust() {
    if Command::new("node").arg("--version").output().is_err() {
        println!("node not found: Rust/JS parity NOT checked");
        return;
    }
    let l = lib();
    // The shipped library carries the guard by nothing; a worn outfit does.
    let mut model = l.model.clone();
    for (arm, out) in model.arm_carriage.guard.iter_mut().zip([9., 4.]) {
        (arm.out_deg, arm.look_out_deg) = (out, 3.);
    }
    let mut cases = Vec::new();
    for seq in &model.sequences {
        for movement in [json!(null), json!([-1.0, 1.0])] {
            let times: Vec<f64> = (0..32)
                .map(|i| seq.duration_s * f64::from(i) / 31.0)
                .collect();
            let mut req = json!({ "sequence_id": seq.id, "times_s": times, "model": model });
            if !movement.is_null() {
                req["move"] = movement.clone();
            }
            cases.push(json!({ "move": movement, "expected": simulate(&req).unwrap() }));
        }
    }
    let dir = std::env::temp_dir().join(format!("combat-layers-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = dir.join("cases.json");
    let body = json!({
        "model": model, "clips": l.clips, "skeleton": l.skeleton, "cases": cases,
    });
    std::fs::write(&data, serde_json::to_vec(&body).unwrap()).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new("node")
        .arg(root.join("tests").join("combat_layers_parity.js"))
        .arg(root.join("web").join("pose_compose.js"))
        .arg(&data)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let text = String::from_utf8_lossy(&out.stdout);
    println!("{text}");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}{errors}");
}

#[test]
fn replaying_a_sequence_is_deterministic() {
    let l = lib();
    let seq = sequence("bash_combo");
    let a = run_sequence(&l.model, seq, None, 1.7);
    assert_eq!(a, run_sequence(&l.model, seq, None, 1.7));
}

/// Between them the scripted sequences play every action clip, so sweeping
/// `build_combat_clips` covers the whole library.
#[test]
fn sequences_play_every_action_clip() {
    let l = lib();
    let mut seen = BTreeSet::new();
    for seq in &l.model.sequences {
        let mut rt = LayerRuntime::new(&l.model);
        for step in 0..(seq.duration_s / SEQUENCE_DT) as usize {
            advance(
                &l.model,
                &mut rt,
                &sequence_input(seq, step, None),
                SEQUENCE_DT,
            );
            let tracks = &l.model.states[&rt.state().state].tracks;
            seen.extend(tracks.values().map(|t| t.clip_id.clone()));
        }
    }
    for d in &l.declarations {
        let gait = d.drives.iter().any(|x| x == "locomotion");
        assert!(gait || seen.contains(&d.clip_id), "{} unused", d.clip_id);
    }
}

#[test]
fn library_exports_as_full_body_clips_on_a_fitted_character() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map_or_else(|| root.join("../../.vendor/mpfb/data"), Into::into);
    if !data.join("3dobjs/base.obj").is_file() {
        println!("MPFB data unavailable: fitted export NOT checked");
        return;
    }
    let lab = root.join("../../art/lab/character-studio");
    let pack = AssetPack::load(&data, Some(&lab.join("custom_targets"))).unwrap();
    let preset = std::fs::read_to_string(lab.join("presets/human_male.json")).unwrap();
    let mut state: CharacterState = serde_json::from_str(&preset).unwrap();
    state.rig = None;
    let body = evaluate(&pack, &state).unwrap();
    let base = body.pre_rig_positions.unwrap_or(body.positions);
    let fitted = pack.rig.fit(&base).unwrap();
    let clips = build_combat_clips(&pack, &fitted, &lib().model.arm_carriage, false).unwrap();
    let l = lib();
    let gaits = l.declarations.iter().filter(|d| d.drives == ["locomotion"]);
    assert_eq!(clips.len(), gaits.count() + l.model.sequences.len());
    for c in &clips {
        assert_eq!(c.states.len(), c.sample_times.len(), "{}", c.id);
        assert!(c.sample_times.windows(2).all(|w| w[0] < w[1]), "{}", c.id);
        let finite = |m: &[f32; 16]| m.iter().all(|v| v.is_finite());
        assert!(c.local_matrices.iter().flatten().all(finite), "{}", c.id);
    }
}
