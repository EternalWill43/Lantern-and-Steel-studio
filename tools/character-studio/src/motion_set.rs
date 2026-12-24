//! The clips a character is dressed for.
//!
//! `clip_set.json` names them; this module builds them on a fitted character,
//! applies the arm carriage to the normal gaits, and picks the handful of poses
//! that a piece is fitted against. Garment fitting always uses a roomy carriage
//! sized on the bare body, so a fit never depends on what else is worn or on the
//! order of edits. What the Studio plays, sweeps and exports uses the carriage
//! measured for the current outfit.
use crate::action_library::{
    action_library, build_combat_clips, build_look_clips, carriage_joints, carriage_turns,
    look_path,
};
use crate::arm_carriage::{self, Clearance, Dress, Sizing, Worn};
use crate::asset_generator::build_body_surface_context_from_evaluation;
use crate::assets::AssetPack;
use crate::clip_sweep::{Weapon, weapons};
use crate::equipment_studio::{CharacterData, EquipmentSession};
use crate::fighter::{FighterClip, build_character_clips, make_clip};
use crate::morph::evaluate;
use crate::motion_fit::{Motion, MotionSample, canonical_to_mm};
use crate::preset::CharacterState;
use crate::rig::{FittedRig, RigState};
use crate::studio::rig_state_from_arrays;
use anyhow::{Context, Result, anyhow, ensure};
use glam::DVec3;
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::las66_hierarchy::EQUIPMENT_PIVOTS;
use las_assetgen::rigid_armor::{Rigid, SweptPoses, swap_side};
use pose_compose::layers::{CarriageArm, CarriageConfig, look_amount};
use pose_compose::{ClipTurn, IDENTITY_Q, PoseClip, Quat, quat_mul, sample_clip};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

const CLIP_SET_JSON: &str = include_str!("../assets/equipment_studio/clip_set.json");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipSet {
    pub schema_version: u32,
    #[serde(default)]
    pub notes: String,
    pub groups: Vec<ClipGroup>,
    pub looks: Vec<LookClip>,
    /// Source clips whose arm passes through the bare body, and how to turn it.
    #[serde(default)]
    pub clearances: Vec<Clearance>,
    /// Walks on the Animation Studio timeline that carry the arms the same way.
    pub timeline_walks: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipGroup {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub fit: bool,
    #[serde(default)]
    pub sweep: bool,
    /// Sweep a sword and shield along with these clips.
    #[serde(default)]
    pub weapons: bool,
    pub clips: Vec<String>,
}

/// Hold a stance while the look travels round the edge of its limits.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookClip {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub stance: bool,
    #[serde(default)]
    pub block: bool,
    #[serde(default, rename = "move")]
    pub movement: [f64; 2],
    /// One lap of the look for each, as a share of its limits.
    #[serde(default = "full_ring")]
    pub rings: Vec<f64>,
}

fn full_ring() -> Vec<f64> {
    vec![1.0]
}

pub fn clip_set() -> Result<&'static ClipSet> {
    static SET: OnceLock<Result<ClipSet, String>> = OnceLock::new();
    SET.get_or_init(|| {
        let set: ClipSet = serde_json::from_str(CLIP_SET_JSON).map_err(|e| e.to_string())?;
        let mut seen = BTreeSet::new();
        for id in set.groups.iter().flat_map(|g| &g.clips) {
            if !seen.insert(id) {
                return Err(format!("clip '{id}' is listed twice"));
            }
        }
        if set.schema_version != 1 {
            return Err("unsupported schema_version".into());
        }
        Ok(set)
    })
    .as_ref()
    .map_err(|e| anyhow!("clip_set.json: {e}"))
}

impl ClipSet {
    pub fn group(&self, clip: &str) -> Option<&ClipGroup> {
        self.groups
            .iter()
            .find(|g| g.clips.iter().any(|c| c == clip))
    }
}

/// Every clip of the set, in the order it lists them. Clips of groups with
/// weapons use the `armed` carriage. `core` holds the four source clips, and
/// `cleared` those that replace one of them.
pub fn build_clips(
    pack: &AssetPack,
    fitted: &FittedRig,
    core: &[FighterClip],
    carriage: &CarriageConfig,
    armed: &CarriageConfig,
    cleared: &[FighterClip],
) -> Result<Vec<FighterClip>> {
    let set = clip_set()?;
    let mut made = Vec::new();
    for (carriage, weapons) in [(carriage, false), (armed, true)] {
        let mut clips = build_combat_clips(pack, fitted, carriage, false)?;
        clips.extend(build_look_clips(pack, fitted, carriage, &set.looks)?);
        made.extend(
            clips
                .into_iter()
                .filter(|c| set.group(&c.id).is_some_and(|g| g.weapons == weapons)),
        );
    }
    let mut out = Vec::new();
    for id in set.groups.iter().flat_map(|g| &g.clips) {
        let clip = if let Some(source) = id.strip_suffix("_source") {
            let mut c = source_clip(core, source)?.clone();
            c.id = id.clone();
            c.label += ", source arms";
            c
        } else if let Some(c) = cleared.iter().find(|c| c.id == *id) {
            c.clone()
        } else if id == "walk" {
            carried(pack, fitted, source_clip(core, id)?, carriage)?
        } else if let Some(c) = core.iter().find(|c| c.id == *id) {
            c.clone()
        } else {
            let at = made
                .iter()
                .position(|c| c.id == *id)
                .with_context(|| format!("clip_set.json lists unknown clip '{id}'"))?;
            made.swap_remove(at)
        };
        ensure!(
            !clip.states.is_empty() && clip.states.len() == clip.sample_times.len(),
            "clip '{id}' has invalid samples"
        );
        out.push(clip);
    }
    Ok(out)
}

fn source_clip<'a>(core: &'a [FighterClip], id: &str) -> Result<&'a FighterClip> {
    core.iter()
        .find(|c| c.id == id)
        .with_context(|| format!("source clip '{id}' missing"))
}

/// A copy of `clip` with the arms turned outward. The source is only read.
pub fn carried(
    pack: &AssetPack,
    fitted: &FittedRig,
    clip: &FighterClip,
    carriage: &CarriageConfig,
) -> Result<FighterClip> {
    let turns = carriage_turns(&action_library()?.skeleton, &carriage.arms);
    turned(pack, fitted, clip, "arm carriage", |_| turns.clone())
}

fn turned(
    pack: &AssetPack,
    fitted: &FittedRig,
    clip: &FighterClip,
    what: &str,
    turns: impl Fn(usize) -> Vec<(usize, Quat)>,
) -> Result<FighterClip> {
    let mut states = clip.states.clone();
    for (i, state) in states.iter_mut().enumerate() {
        turn_arms(pack, state, &turns(i));
    }
    make_clip(
        pack,
        fitted,
        &clip.id,
        &clip.label,
        clip.looped,
        clip.duration_s,
        clip.fps,
        &format!("{} + {what}", clip.source),
        &clip.variant_id,
        clip.sample_times.clone(),
        states,
    )
}

/// Turns for the source clips named in `clearances`, each keeping one arm clear
/// of the body and whatever is worn there: a turn per sample, and a report.
fn clearance_turns(
    pack: &AssetPack,
    fitted: &FittedRig,
    body: &BodySurfaceContext,
    core: &[FighterClip],
    worn: &[Worn<'_>],
    fitting: bool,
) -> Result<Vec<(&'static Clearance, Vec<f64>, Value)>> {
    let specs = clip_set()?.clearances.iter();
    specs
        .map(|spec| {
            let source = source_clip(core, &spec.clip)?;
            let samples = Motion::sample(pack, fitted, std::slice::from_ref(source))?.samples;
            let gap = if fitting {
                spec.fit_clearance_mm
            } else {
                spec.skin_clearance_mm
            };
            let axis = clearance_axis(spec)?.1;
            let (turn, report) =
                arm_carriage::clear_clip(spec, gap, axis, fitted, body, worn, &samples)?;
            Ok((spec, turn, report))
        })
        .collect()
}

/// Copies of those clips with the turns applied.
fn clear_sources(
    pack: &AssetPack,
    fitted: &FittedRig,
    body: &BodySurfaceContext,
    core: &[FighterClip],
    worn: &[Worn<'_>],
    fitting: bool,
) -> Result<(Vec<FighterClip>, Vec<Value>)> {
    let skeleton = &action_library()?.skeleton;
    let (mut clips, mut reports) = (vec![], vec![]);
    for (spec, turn, report) in clearance_turns(pack, fitted, body, core, worn, fitting)? {
        let source = source_clip(core, &spec.clip)?;
        clips.push(turned(pack, fitted, source, "arm clearance", |i| {
            carriage_turns(skeleton, &clearance_turn(spec, turn[i]))
        })?);
        reports.push(report);
    }
    Ok((clips, reports))
}

/// What Animation Studio needs to keep this body's arms clear: the carriage for
/// the mouse-look preview, which always holds sword and shield, and turns for
/// the timeline's walks and attack, which clear the bare arms only. Sized on
/// the bare body: the page's loose blouse and hair are not something to steer around.
/// `clips` are the timeline's own.
pub fn timeline_turns(
    pack: &AssetPack,
    state: &CharacterState,
    clips: &BTreeMap<String, PoseClip>,
) -> Result<Value> {
    let mut state = state.clone();
    state.rig = None;
    state.parts.clear();
    let evaluation = evaluate(pack, &state).map_err(|e| anyhow!("evaluate character: {e}"))?;
    let base = &evaluation.positions;
    let fitted = pack.rig.fit(base).map_err(|e| anyhow!(e))?;
    let body = build_body_surface_context_from_evaluation(pack, &state, &evaluation, base)?;
    let weapons = weapons(pack, &fitted, base)?;
    let held = held(&weapons);
    let set = clip_set()?;
    let posed = |id: &String| -> Result<FighterClip> {
        let clip = clips
            .get(id)
            .with_context(|| format!("timeline clip '{id}' missing"))?;
        let steps = (clip.duration_s * 30.0).round().max(1.0) as usize;
        let times: Vec<_> = (0..=steps)
            .map(|i| clip.duration_s * i as f64 / steps as f64)
            .collect();
        let states = times
            .iter()
            .map(|&t| {
                let p = sample_clip(clip, t, false);
                rig_state_from_arrays(&pack.rig.spec, &p.rotations, &p.translations)
            })
            .collect();
        make_clip(
            pack,
            &fitted,
            id,
            id,
            false,
            clip.duration_s,
            30.0,
            id,
            "timeline",
            times,
            states,
        )
    };
    let config = &action_library()?.model.arm_carriage;
    let gap = config.skin_clearance_mm;
    let core = build_character_clips(pack, &state, &fitted, false)?;
    let gaits = uncarried_gaits(pack, &fitted, vec![source_clip(&core, "walk")?.clone()])?;
    let [_, (armed, report_armed)] = gaits.size(config, gap, &fitted, &body, &[], &held)?;

    let skeleton = &action_library()?.skeleton;
    let mut clip_turns = BTreeMap::new();
    let mut walks = vec![];
    // Each walk gets its own size: the sideways ones twist the hips into the
    // arms and would hold them far too wide going forward.
    for id in &set.timeline_walks {
        let walk = Uncarried {
            gaits: Motion::sample(pack, &fitted, &[posed(id)?])?.samples,
            ..Default::default()
        };
        let [(carriage, report), _] = walk.size(config, gap, &fitted, &body, &[], &[])?;
        let arms: Vec<_> = carriage_joints(skeleton, &carriage.arms)
            .iter()
            .zip(&carriage.arms)
            .map(|((joint, axis), arm)| ClipTurn {
                joint: *joint,
                axis: axis.normalize().to_array(),
                keys: vec![[0.0, arm.out_deg]],
                after_ik: false,
            })
            .collect();
        clip_turns.insert(id.clone(), arms);
        walks.push(json!({"clip":id,"arms":report["arms"]}));
    }
    let mut clearances = vec![];
    for (spec, turn, report) in clearance_turns(pack, &fitted, &body, &core, &[], false)? {
        let (joint, axis) = clearance_axis(spec)?;
        let times = &source_clip(&core, &spec.clip)?.sample_times;
        let turn = ClipTurn {
            joint,
            axis: axis.normalize().to_array(),
            keys: times.iter().zip(turn).map(|(t, d)| [*t, d]).collect(),
            after_ik: true,
        };
        clip_turns.insert(spec.timeline_clip.clone(), vec![turn]);
        clearances.push(report);
    }
    Ok(json!({"arm_carriage":armed,"clip_turns":clip_turns,
        "walks":walks,"report_armed":report_armed,"clearances":clearances}))
}

/// Joint of a clearance and its axis in that joint's bind frame.
fn clearance_axis(spec: &Clearance) -> Result<(usize, DVec3)> {
    let arm = clearance_turn(spec, 0.0);
    let found = carriage_joints(&action_library()?.skeleton, &arm);
    found.first().copied().context("clearance joint missing")
}

fn clearance_turn(spec: &Clearance, out_deg: f64) -> [CarriageArm; 1] {
    [CarriageArm {
        joint: spec.joint.clone(),
        axis: spec.axis,
        out_deg,
        look_out_deg: 0.0,
    }]
}

fn turn_arms(pack: &AssetPack, state: &mut RigState, turns: &[(usize, Quat)]) {
    for (j, q) in turns {
        let entry = state
            .pose
            .entry(pack.rig.spec.joints[*j].name.clone())
            .or_insert_with(|| crate::rig::RigPoseEntry {
                rotation: IDENTITY_Q,
                translation: [0.0; 3],
            });
        entry.rotation = quat_mul(*q, entry.rotation);
    }
}

/// Samples before any carriage: what sizing works from.
#[derive(Default)]
pub struct Uncarried {
    pub gaits: Vec<MotionSample>,
    /// The normal walk at look limits, and how far each look has gone.
    pub looks: Vec<MotionSample>,
    pub look_amounts: Vec<f64>,
    /// Guarded gaits, then guard and block at look limits.
    pub guards: Vec<MotionSample>,
    pub guard_looks: Vec<MotionSample>,
    pub guard_look_amounts: Vec<f64>,
}

/// `clips` are the walks to size for besides the library's own gaits.
pub fn uncarried_gaits(
    pack: &AssetPack,
    fitted: &FittedRig,
    mut clips: Vec<FighterClip>,
) -> Result<Uncarried> {
    let mut off = action_library()?.model.arm_carriage.clone();
    off.arms.clear();
    off.guard.clear();
    let listed = |id: &str| {
        let group = clip_set()?.groups.iter().find(|g| g.id == id);
        group.with_context(|| format!("clip_set.json needs a {id} group"))
    };
    let (normal, guarded) = (listed("normal_gaits")?, listed("guarded_gaits")?);
    let mut guards = vec![];
    for clip in build_combat_clips(pack, fitted, &off, false)? {
        if normal.clips.contains(&clip.id) {
            clips.push(clip);
        } else if guarded.clips.contains(&clip.id) {
            guards.push(clip);
        }
    }
    let aim = &action_library()?.model.aim;
    let looks = |guard: bool| -> Result<(Vec<MotionSample>, Vec<f64>)> {
        let looks: Vec<_> = clip_set()?
            .looks
            .iter()
            .filter(|l| (l.stance || l.block) == guard)
            .cloned()
            .collect();
        let clips = build_look_clips(pack, fitted, &off, &looks)?;
        let paths = looks.iter().flat_map(|l| look_path(aim, l));
        let amounts = paths.map(|[yaw, pitch]| look_amount(aim, yaw, pitch));
        Ok((
            Motion::sample(pack, fitted, &clips)?.samples,
            amounts.collect(),
        ))
    };
    let (guard_looks, guard_look_amounts) = looks(true)?;
    let (looks, look_amounts) = looks(false)?;
    Ok(Uncarried {
        gaits: Motion::sample(pack, fitted, &clips)?.samples,
        looks,
        look_amounts,
        guards: Motion::sample(pack, fitted, &guards)?.samples,
        guard_looks,
        guard_look_amounts,
    })
}

impl Uncarried {
    /// The carriage with empty hands, then with everything `held`.
    pub fn size(
        &self,
        config: &CarriageConfig,
        skin_gap_mm: f64,
        fitted: &FittedRig,
        body: &BodySurfaceContext,
        worn: &[Worn<'_>],
        held: &[Worn<'_>],
    ) -> Result<[(CarriageConfig, Value); 2]> {
        let gaps = [skin_gap_mm, config.gear_clearance_mm];
        let mut dress = Dress {
            fitted,
            body,
            worn,
            held,
        };
        let sizing = Sizing {
            poses: &self.gaits,
            looks: &self.looks,
            look_amounts: &self.look_amounts,
        };
        let normal =
            arm_carriage::measure(&config.arms, config.max_out_deg, gaps, &dress, &sizing)?;
        let sizing = Sizing {
            poses: &self.guards,
            looks: &self.guard_looks,
            look_amounts: &self.guard_look_amounts,
        };
        // The guard is about the arms and what they wear. Sword and shield
        // are held out in front of it.
        dress.held = &[];
        let [guard, _] =
            arm_carriage::measure(&config.guard, config.max_guard_deg, gaps, &dress, &sizing)?;
        let mut items = [0, held.len()].into_iter();
        Ok(normal.map(|normal| {
            let mut out = config.clone();
            (out.arms, out.guard) = (normal.arms, guard.arms.clone());
            let report = json!({"arms": normal.report, "guard": guard.report,
                "skin_gap_mm": skin_gap_mm, "gear_gap_mm": config.gear_clearance_mm,
                "worn_pieces": worn.len(), "held_items": items.next(),
                "samples": self.gaits.len(), "guard_samples": self.guards.len()});
            (out, report)
        }))
    }
}

/// Poses garments are fitted to, and the gaits needed to size the carriage of
/// an outfit later.
pub struct FitMotion {
    pub motion: Motion,
    pub uncarried: Uncarried,
    pub carriage: CarriageConfig,
}

pub fn fit_motion(
    pack: &AssetPack,
    fitted: &FittedRig,
    body: &BodySurfaceContext,
    core: &[FighterClip],
) -> Result<FitMotion> {
    let uncarried = uncarried_gaits(pack, fitted, vec![source_clip(core, "walk")?.clone()])?;
    let config = &action_library()?.model.arm_carriage;
    let [(carriage, _), _] =
        uncarried.size(config, config.fit_clearance_mm, fitted, body, &[], &[])?;
    let (cleared, _) = clear_sources(pack, fitted, body, core, &[], true)?;
    let set = clip_set()?;
    let clips: Vec<_> = build_clips(pack, fitted, core, &carriage, &carriage, &cleared)?
        .into_iter()
        .filter(|c| set.group(&c.id).is_some_and(|g| g.fit))
        .collect();
    Ok(FitMotion {
        motion: Motion::sample(pack, fitted, &clips)?,
        uncarried,
        carriage,
    })
}

/// The clips as the current outfit wears them.
pub struct Dressed {
    key: Vec<(String, String)>,
    pub carriage: CarriageConfig,
    pub report: Value,
    /// The same with sword and shield in hand.
    pub armed: CarriageConfig,
    pub armed_report: Value,
    pub clearances: Vec<Value>,
    pub clips: Vec<FighterClip>,
}

impl Dressed {
    pub fn clip(&self, id: &str) -> Option<&FighterClip> {
        self.clips.iter().find(|c| c.id == id)
    }

    /// The four clips that are exported and used by the reduction checks.
    pub fn basic(&self) -> Result<Vec<&FighterClip>> {
        let set = clip_set()?;
        Ok(self
            .clips
            .iter()
            .filter(|c| set.group(&c.id).is_some_and(|g| g.id == "basic"))
            .collect())
    }

    /// What the page needs to list clips, without their samples.
    pub fn listing(&self) -> Result<Value> {
        let groups: Vec<_> = clip_set()?
            .groups
            .iter()
            .map(|g| {
                let clips: Vec<_> = g
                    .clips
                    .iter()
                    .filter_map(|id| self.clip(id))
                    .map(|c| {
                        json!({"id":c.id,"label":c.label,"looped":c.looped,
                            "duration_s":c.duration_s,"samples":c.states.len(),"source":c.source})
                    })
                    .collect();
                json!({"id":g.id,"label":g.label,"fit":g.fit,"sweep":g.sweep,
                    "weapons":g.weapons,"clips":clips})
            })
            .collect();
        Ok(json!({"groups":groups,"arm_carriage":self.report,
            "arm_carriage_armed":self.armed_report,"arm_clearances":self.clearances}))
    }
}

/// Worn pieces as posed surfaces. Hidden pieces still take up their space.
fn worn(session: &EquipmentSession) -> Vec<Worn<'_>> {
    session
        .pieces
        .iter()
        .filter(|p| p.equipped)
        .filter_map(|p| session.compiled.get(&p.slot))
        .flat_map(|cp| &cp.extra_meshes)
        .map(|m| {
            let verts: Vec<_> = m
                .positions_canonical_m
                .iter()
                .map(|p| p.map(f64::from))
                .collect();
            Worn {
                verts: canonical_to_mm(&verts),
                faces: m
                    .indices
                    .chunks_exact(3)
                    .map(|t| [t[0], t[1], t[2]])
                    .collect(),
                weights: &m.weights,
            }
        })
        .collect()
}

/// Weapons as surfaces the arms carry.
pub fn held(weapons: &[Weapon]) -> Vec<Worn<'_>> {
    weapons
        .iter()
        .map(|w| Worn {
            verts: w.rest.clone(),
            faces: w.faces.clone(),
            weights: &w.weights,
        })
        .collect()
}

/// Measure the carriage of the current outfit and build its clips. Kept until
/// the worn pieces change.
pub fn dressed(pack: &AssetPack, session: &EquipmentSession) -> Result<Arc<Dressed>> {
    let ch: &CharacterData = &session.character;
    let key: Vec<_> = session
        .pieces
        .iter()
        .filter(|p| p.equipped)
        .map(|p| (p.slot.clone(), p.recipe_sha256.clone()))
        .collect();
    let mut slot = ch.dressed.lock().map_err(|_| anyhow!("clip cache lost"))?;
    if let Some(d) = slot.as_ref().filter(|d| d.key == key) {
        return Ok(d.clone());
    }
    let config = &action_library()?.model.arm_carriage;
    let (worn, held) = (worn(session), held(&ch.weapons));
    let gap = config.skin_clearance_mm;
    let [(carriage, report), (armed, armed_report)] =
        ch.uncarried
            .size(config, gap, &ch.fitted, &ch.body_surface, &worn, &held)?;
    let (cleared, clearances) =
        clear_sources(pack, &ch.fitted, &ch.body_surface, &ch.clips, &worn, false)?;
    let built = Arc::new(Dressed {
        key,
        clips: build_clips(pack, &ch.fitted, &ch.clips, &carriage, &armed, &cleared)?,
        clearances,
        armed,
        armed_report,
        carriage,
        report,
    });
    *slot = Some(built.clone());
    Ok(built)
}

/// Poses kept per piece. Tests check the result against the whole set.
pub const FIT_POSES: usize = 40;
/// Poses closer than this to a kept one add nothing.
const SAME_MM: f64 = 3.0;
const MARKERS: usize = 48;

/// Indices of the most different poses, as seen by the given skinned points.
///
/// A few well spread markers are posed in every sample and expressed relative
/// to the joint that carries most of them, so walking or turning as a whole
/// does not count. Starting from rest, the sample whose worst marker is
/// farthest from everything already kept is added next.
pub fn representatives(
    samples: &[&MotionSample],
    points: &[[f64; 3]],
    weights: &[Vec<(u16, f32)>],
    count: usize,
) -> Vec<usize> {
    if samples.len() <= count || points.is_empty() {
        return (0..samples.len()).collect();
    }
    let at: Vec<_> = points.iter().map(|&p| DVec3::from_array(p)).collect();
    let mut total = vec![0f64; samples[0].matrices.len()];
    for &(j, w) in weights.iter().flatten() {
        total[j as usize] += f64::from(w);
    }
    // First of equals, so the choice is stable.
    let farthest = |d: &[f64]| {
        (0..d.len())
            .rev()
            .max_by(|&a, &b| d[a].total_cmp(&d[b]))
            .expect("not empty")
    };
    let anchor = farthest(&total);
    let mut markers = vec![0];
    let mut near: Vec<f64> = at.iter().map(|p| p.distance(at[0])).collect();
    while markers.len() < MARKERS.min(at.len()) {
        let next = farthest(&near);
        markers.push(next);
        for (d, p) in near.iter_mut().zip(&at) {
            *d = d.min(p.distance(at[next]));
        }
    }
    let posed: Vec<Vec<DVec3>> = samples
        .iter()
        .map(|s| {
            let back = s.matrices[anchor].inverse();
            markers
                .iter()
                .map(|&m| (back * s.blend(&weights[m])).transform_point3(at[m]))
                .collect()
        })
        .collect();
    let apart = |a: &[DVec3], b: &[DVec3]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| a.distance_squared(*b))
            .fold(0., f64::max)
            .sqrt()
    };
    let rest: Vec<_> = markers.iter().map(|&m| at[m]).collect();
    let mut away: Vec<f64> = posed.iter().map(|p| apart(p, &rest)).collect();
    let mut kept = Vec::new();
    while kept.len() < count {
        let next = farthest(&away);
        if away[next] < SAME_MM {
            break;
        }
        kept.push(next);
        for (d, p) in away.iter_mut().zip(&posed) {
            *d = d.min(apart(p, &posed[next]));
        }
    }
    kept.sort_unstable();
    kept
}

/// Poses for plates riding on `joints`: chosen by how the skin around those
/// joints moves. `basic` adds every sample of the basic clips: a plate cannot
/// give way between two chosen poses as cloth can. A pair of plates also meets
/// each pose left for right, so both sides are cut and lifted alike.
pub fn plate_poses(
    character: &CharacterData,
    joints: &[String],
    count: usize,
    basic: bool,
) -> SweptPoses {
    let rig = &character.fitted.joints;
    let paired = joints
        .iter()
        .any(|j| j.contains("Left") && joints.contains(&swap_side(j)));
    // A plate on an equipment pivot follows the joint that drives it.
    let joints: Vec<_> = joints
        .iter()
        .map(|n| {
            let pivot = EQUIPMENT_PIVOTS.iter().find(|p| p.name == n);
            pivot.map_or(n.clone(), |p| p.driver.to_string())
        })
        .collect();
    let near: Vec<bool> = rig
        .iter()
        .map(|j| {
            let parent = |j: &crate::rig::FittedJoint| j.parent_index.map(|p| &rig[p].name);
            let own = |n: &String| joints.contains(n);
            own(&j.name)
                || parent(j).is_some_and(own)
                || rig
                    .iter()
                    .any(|c| own(&c.name) && parent(c) == Some(&j.name))
        })
        .collect();
    let body = &character.body_surface;
    let (mut points, mut weights) = (vec![], vec![]);
    let mut seen = vec![false; body.positions_mm.len()];
    for &v in body.skin_faces.iter().flatten() {
        let v = v as usize;
        if !std::mem::replace(&mut seen[v], true)
            && body.weights[v].iter().all(|(j, _)| near[*j as usize])
        {
            points.push(body.positions_mm[v]);
            weights.push(body.weights[v].clone());
        }
    }
    let samples: Vec<_> = character.motion.samples.iter().collect();
    let mut kept = representatives(&samples, &points, &weights, count);
    if let (true, Ok(set)) = (basic, clip_set()) {
        let is_basic = |s: &MotionSample| set.group(&s.clip).is_some_and(|g| g.id == "basic");
        kept.extend((0..samples.len()).filter(|&i| is_basic(samples[i])));
        kept.sort_unstable();
        kept.dedup();
    }
    let rows = |m: &glam::DMat4| std::array::from_fn(|r| std::array::from_fn(|c| m.col(c)[r]));
    // Rest is not among the chosen, being the pose they are farthest from, but
    // a plate has to be cut clear of it as well.
    let rest = vec![glam::DMat4::IDENTITY; character.rig_joint_names.len()];
    let kept = kept.iter().map(|&i| &samples[i].matrices);
    let mut poses: Vec<Vec<Rigid>> = std::iter::once(&rest)
        .chain(kept)
        .map(|joints| joints.iter().map(rows).collect())
        .collect();
    let names = &character.rig_joint_names;
    if paired {
        let twin: Vec<usize> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let other = swap_side(n);
                names.iter().position(|n| *n == other).unwrap_or(i)
            })
            .collect();
        // Across the x = 0 plane: whatever has one x index changes sign.
        let flip = |m: Rigid| -> Rigid {
            std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    if (r == 0) != (c == 0) {
                        -m[r][c]
                    } else {
                        m[r][c]
                    }
                })
            })
        };
        let flipped = |pose: &Vec<Rigid>| twin.iter().map(|&t| flip(pose[t])).collect();
        poses.extend(poses[1..].iter().map(flipped).collect::<Vec<_>>());
    }
    SweptPoses {
        joints: names.clone(),
        samples: poses,
    }
}
