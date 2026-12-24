//! Explicit offline check of the dressed character against every sample of
//! every clip in the set: skin against gear, gear against gear, the bare body
//! against itself where limbs pass, and a sword and shield against both.
//!
//! Work is one flat list of samples spread over all cores. Each sample poses
//! everything once, then tests only faces inside the overlap of two bounding
//! boxes, so clean pairs cost a box test.
use crate::arm_carriage::below;
use crate::assets::AssetPack;
use crate::equipment_studio::EquipmentSession;
use crate::glb::ExtraSkinnedMesh;
use crate::motion_fit::{
    ContactRuler, Motion, MotionSample, canonical_to_mm, crossing, depth_between, parallel,
    skin_topology, workers,
};
use crate::motion_set::{clip_set, dressed};
use crate::rig::FittedRig;
use crate::rigid_armor::Rigidity;
use anyhow::{Context, Result, ensure};
use las_assetgen::clearance::{SignedSurface, SurfaceTopology};
use las_assetgen::generator::ComponentInfo;
use las_assetgen::report::visit_intersections;
use serde_json::{Value, json};
use std::cell::OnceCell;
use std::collections::BTreeSet;

type P = [f64; 3];
type Weights = Vec<(u16, f32)>;

/// Intersections counted per pair of meshes before giving up.
const CAP: usize = 200_000;

#[derive(Clone, Copy)]
struct Bounds {
    lo: P,
    hi: P,
}

impl Bounds {
    fn of(points: impl IntoIterator<Item = P>) -> Self {
        let mut b = Bounds {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            for k in 0..3 {
                b.lo[k] = b.lo[k].min(p[k]);
                b.hi[k] = b.hi[k].max(p[k]);
            }
        }
        b
    }

    fn overlaps(&self, o: &Bounds) -> bool {
        (0..3).all(|k| self.lo[k] <= o.hi[k] && o.lo[k] <= self.hi[k])
    }

    fn holds(&self, p: P) -> bool {
        (0..3).all(|k| (self.lo[k]..=self.hi[k]).contains(&p[k]))
    }
}

/// A surface in one pose.
struct Posed {
    verts: Vec<P>,
    bounds: Bounds,
}

impl Posed {
    fn new(verts: Vec<P>) -> Self {
        Self {
            bounds: Bounds::of(verts.iter().copied()),
            verts,
        }
    }
}

struct Hits {
    pairs: usize,
    capped: bool,
    /// Faces of the first and second surface that touch.
    a: BTreeSet<usize>,
    b: BTreeSet<usize>,
    list: Vec<[usize; 2]>,
}

fn cross(a: &Posed, fa: &[[u32; 3]], b: &Posed, fb: &[[u32; 3]]) -> Hits {
    let mut hits = Hits {
        pairs: 0,
        capped: false,
        a: BTreeSet::new(),
        b: BTreeSet::new(),
        list: vec![],
    };
    if !a.bounds.overlaps(&b.bounds) {
        return hits;
    }
    let (found_a, found_b, list) = (&mut hits.a, &mut hits.b, &mut hits.list);
    let (pairs, capped) = visit_intersections(&a.verts, fa, &b.verts, fb, CAP, |x, y| {
        found_a.insert(x);
        found_b.insert(y);
        list.push([x, y]);
    });
    (hits.pairs, hits.capped) = (pairs, capped);
    hits
}

struct Gear<'a> {
    slot: &'a str,
    mesh: &'a ExtraSkinnedMesh,
    rest: Vec<P>,
    faces: Vec<[u32; 3]>,
    /// One vertex of every connected part.
    parts: Vec<usize>,
    fitted: bool,
    section: bool,
    /// How much solid material has to pass where this lies.
    material_mm: f64,
    /// Per skin vertex: lies inside this garment at rest. Where such skin
    /// folds onto itself, two layers of the garment meet.
    covers: Vec<bool>,
}

impl<'a> Gear<'a> {
    fn new(slot: &'a str, mesh: &'a ExtraSkinnedMesh, material_mm: f64, skin: &[P]) -> Self {
        let verts: Vec<_> = mesh
            .positions_canonical_m
            .iter()
            .map(|p| p.map(f64::from))
            .collect();
        let faces: Vec<[u32; 3]> = mesh
            .indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        let mut root: Vec<usize> = (0..verts.len()).collect();
        fn find(root: &mut [usize], mut i: usize) -> usize {
            while root[i] != i {
                root[i] = root[root[i]];
                i = root[i];
            }
            i
        }
        for f in &faces {
            for k in 1..3 {
                let (a, b) = (
                    find(&mut root, f[0] as usize),
                    find(&mut root, f[k] as usize),
                );
                root[a.max(b)] = a.min(b);
            }
        }
        let used: BTreeSet<usize> = faces.iter().flatten().map(|&v| v as usize).collect();
        let parts = used
            .into_iter()
            .filter(|&v| find(&mut root, v) == v)
            .collect();
        let rest = canonical_to_mm(&verts);
        let covers = covered(&rest, &faces, skin);
        Self {
            slot,
            mesh,
            rest,
            faces,
            covers,
            parts,
            fitted: mesh.extras["component_geometry"] == "fitted_plate",
            section: mesh.extras["plate_section"].is_string(),
            material_mm,
        }
    }

    /// Parts of one garment may touch; separate plates may not.
    fn may_touch(&self, o: &Gear) -> bool {
        self.slot == o.slot && !(self.section && o.section) && !(self.fitted && o.fitted)
    }
}

/// Skin points close beneath a resting garment, away from its open edges.
fn covered(verts: &[P], faces: &[[u32; 3]], skin: &[P]) -> Vec<bool> {
    const NEAR_MM: f64 = 40.;
    let topology = SurfaceTopology::new(faces.to_vec());
    let surface = SignedSurface::new(&topology, verts);
    let mut near = Bounds::of(verts.iter().copied());
    for k in 0..3 {
        near.lo[k] -= NEAR_MM;
        near.hi[k] += NEAR_MM;
    }
    let below = |p: &P| {
        near.holds(*p)
            && surface
                .query(*p)
                .is_some_and(|h| !h.rim && (-NEAR_MM..0.).contains(&h.distance))
    };
    skin.iter().map(below).collect()
}

/// A hand prop that rides on one joint.
pub struct Weapon {
    pub name: &'static str,
    pub rest: Vec<P>,
    pub faces: Vec<[u32; 3]>,
    pub weights: Vec<Weights>,
    /// Skin of the limb that carries it is not reported.
    carried_by: Vec<bool>,
}

/// Sword and shield as Animation Studio attaches them to this body.
pub fn weapons(
    pack: &AssetPack,
    fitted: &FittedRig,
    base_positions: &[f32],
) -> Result<Vec<Weapon>> {
    let kit = [
        ("sword_proxy", "RightHand"),
        ("shield_proxy", "LeftForeArm"),
    ];
    let parts = kit
        .map(|(id, _)| (id.to_string(), json!({"visible":true})))
        .into();
    kit.into_iter()
        .map(|(id, limb)| {
            let asset = pack.parts.get(id).context("part asset missing")?;
            let rest = pack
                .parts
                .fit_part_rest_positions(asset, &parts, base_positions, fitted, None)
                .map_err(|e| anyhow::anyhow!("fit part '{id}': {e}"))?;
            let rest: Vec<_> = rest
                .chunks_exact(3)
                .map(|p| [p[0], p[1], p[2]].map(f64::from))
                .collect();
            ensure!(
                rest.len() == asset.weights.len(),
                "part '{id}' has {} vertices but {} weights",
                rest.len(),
                asset.weights.len()
            );
            let limb = format!("mixamorig:{limb}");
            let limb = fitted.joints.iter().position(|j| j.name == limb);
            let carried_by = below(fitted, limb.context("weapon joint missing")?);
            Ok(Weapon {
                name: id.strip_suffix("_proxy").unwrap_or(id),
                rest: canonical_to_mm(&rest),
                faces: asset.mesh.triangle_vertices.clone(),
                weights: asset.weights.clone(),
                carried_by,
            })
        })
        .collect()
}

fn heaviest(weights: &Weights) -> usize {
    weights
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |w| w.0 as usize)
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

pub fn sweep(pack: &AssetPack, session: &EquipmentSession) -> Result<Value> {
    let set = clip_set()?;
    sweep_only(pack, session, |id| set.group(id).is_some_and(|g| g.sweep))
}

/// The same for whichever clips are `wanted`, the source ones included.
pub fn sweep_only(
    pack: &AssetPack,
    session: &EquipmentSession,
    wanted: impl Fn(&str) -> bool,
) -> Result<Value> {
    let ch = &session.character;
    let set = clip_set()?;
    let dressed = dressed(pack, session)?;
    let body = &ch.body_surface;
    let skin = &body.skin_faces;
    let joints = &ch.fitted.joints;
    // Skin faces by the joint that moves each corner most.
    let main: Vec<usize> = body.weights.iter().map(heaviest).collect();
    let region = |keep: &dyn Fn(&str, &str) -> bool| -> Vec<[u32; 3]> {
        skin.iter()
            .filter(|f| {
                f.iter().all(|&v| {
                    let j = &joints[main[v as usize]];
                    keep(&j.role, &j.name)
                })
            })
            .copied()
            .collect()
    };
    let hips = region(&|r, _| matches!(r, "pelvis" | "thigh"));
    let lower = |r: &str| matches!(r, "shin" | "foot" | "toe");
    let left_leg = region(&|r, n| lower(r) && n.contains("Left"));
    let right_leg = region(&|r, n| lower(r) && n.contains("Right"));

    let finger = |r: &str| {
        let kinds = ["hand", "thumb", "index", "middle", "ring", "pinky"];
        kinds.iter().any(|k| r.starts_with(k))
    };
    let arms = region(&|r, _| finger(r) || matches!(r, "upper_arm" | "forearm"));
    let head = region(&|r, _| matches!(r, "neck" | "head"));
    let hands = region(&|r, _| finger(r));

    let gear: Vec<Gear> = session
        .pieces
        .iter()
        .filter(|p| p.equipped && !p.hidden)
        .flat_map(|p| {
            let cp = &session.compiled[&p.slot];
            cp.extra_meshes.iter().map(move |m| {
                let own = |c: &&ComponentInfo| m.extras["component_id"] == c.id.as_str();
                let info = cp.output.components.iter().find(own);
                let info = info.and_then(|c| c.body_aware.as_ref());
                let material = info.and_then(|i| i["thickness_mm"].as_f64());
                Gear::new(&p.slot, m, material.unwrap_or(1.), &body.positions_mm)
            })
        })
        .collect();
    let weapons = &ch.weapons;
    let weapon_skin: Vec<Vec<[u32; 3]>> = weapons
        .iter()
        .map(|w| {
            skin.iter()
                .filter(|f| f.iter().all(|&v| !w.carried_by[main[v as usize]]))
                .copied()
                .collect()
        })
        .collect();
    // Gear riding on the same limb moves with the prop and is a wearing
    // question, not a motion one.
    let weapon_gear: Vec<Vec<bool>> = weapons
        .iter()
        .map(|w| {
            gear.iter()
                .map(|g| g.mesh.weights.iter().any(|v| !w.carried_by[heaviest(v)]))
                .collect()
        })
        .collect();

    let clips: Vec<_> = dressed
        .clips
        .iter()
        .filter(|c| wanted(&c.id))
        .filter_map(|c| Some((c, set.group(&c.id)?)))
        .collect();
    let list: Vec<_> = clips.iter().map(|(c, _)| (*c).clone()).collect();
    let samples = Motion::sample(pack, &ch.fitted, &list)?.samples;
    let armed: Vec<bool> = clips
        .iter()
        .flat_map(|(c, g)| std::iter::repeat_n(g.weapons, c.states.len()))
        .collect();
    let topology = skin_topology(body);
    let ruler = ContactRuler::new(body, &topology, gear.iter().map(|g| g.mesh));

    let role = |v: &u32| {
        let j = &joints[main[*v as usize]];
        crate::equipment_studio::join_side(&j.role, &j.name)
    };
    let measure = |sample: &MotionSample, armed: bool| -> Result<(Value, Rigidity)> {
        let flesh = Posed::new(sample.skin(body));
        // Building the signed skin costs more than most clean samples do.
        let surface = OnceCell::new();
        let ruled = || surface.get_or_init(|| ruler.pose(sample));
        let hand_hip = cross(&flesh, &hips, &flesh, &hands);
        let legs = cross(&flesh, &left_leg, &flesh, &right_leg);
        let arm_head = cross(&flesh, &head, &flesh, &arms);
        ensure!(
            !hand_hip.capped && !legs.capped && !arm_head.capped,
            "bare body diagnostic exceeded contact limit"
        );
        let posed: Vec<_> = gear
            .iter()
            .map(|g| Posed::new(sample.pose(&g.rest, &g.mesh.weights)))
            .collect();
        let mut rigidity = Rigidity::default();
        for (g, p) in gear.iter().zip(&posed) {
            let metres: Vec<P> = p.verts.iter().map(|v| v.map(|x| x * 0.001)).collect();
            rigidity.record(g.mesh, &metres, &g.faces);
        }
        let mut contacts = vec![];
        let (mut total, mut no_space) = (0, 0);
        for (idx, (g, p)) in gear.iter().zip(&posed).enumerate() {
            let hits = cross(&flesh, skin, p, &g.faces);
            total += hits.pairs;
            let mut affected = hits.b;
            // A part wholly below skin crosses nothing and has no pairs. Any
            // one of its vertices gives it away.
            let mut submerged = vec![];
            if hits.pairs > 0 || g.parts.iter().any(|&v| ruled().depth(p.verts[v]) > 0.) {
                submerged = ruled().submerged(&p.verts, &g.faces);
                affected.extend(&submerged);
            }
            if !affected.is_empty() || hits.capped {
                let faces = affected.iter().map(|&i| g.faces[i]);
                let c = ruled().contact(idx, &p.verts, faces, g.material_mm);
                let own = hits.list.iter().filter(|[s, f]| {
                    let at = crossing(
                        skin[*s].map(|v| flesh.verts[v as usize]),
                        g.faces[*f].map(|v| p.verts[v as usize]),
                    );
                    // Both walls of a fold wear the garment.
                    let layers = if skin[*s].iter().all(|&v| g.covers[v as usize]) {
                        2.
                    } else {
                        1.
                    };
                    !ruled().has_space_at(idx, &p.verts, g.faces[*f], at, layers * g.material_mm)
                });
                let own = own.count();
                no_space += own;
                let roles: BTreeSet<_> = hits.a.iter().map(|&f| role(&skin[f][0])).collect();
                contacts.push(json!({"mesh":g.mesh.name,"against":"body","pairs":hits.pairs,"capped":hits.capped,
                    "body_self_pairs":own,"equipment_depth_mm":round2(c.gear_mm),
                    "max_depth_mm":round2(c.depth_mm),"fit_depth_mm":round2(c.fit_mm),
                    "submerged_faces":submerged.len(),"body_roles":roles,
                    "mesh_faces":affected.iter().take(64).collect::<Vec<_>>(),"affected_faces":affected.len()}));
            }
            for (under, (o, q)) in gear.iter().zip(&posed).enumerate().take(idx) {
                if g.may_touch(o) {
                    continue;
                }
                let hits = cross(q, &o.faces, p, &g.faces);
                total += hits.pairs;
                if hits.pairs > 0 || hits.capped {
                    let material = g.material_mm + o.material_mm;
                    let own = hits.list.iter().filter(|[a, b]| {
                        let (fa, fb) = (o.faces[*a], g.faces[*b]);
                        let at = crossing(
                            fa.map(|v| q.verts[v as usize]),
                            fb.map(|v| p.verts[v as usize]),
                        );
                        !ruled().has_space_at(idx, &p.verts, fb, at, material)
                            || !ruled().has_space_at(under, &q.verts, fa, at, material)
                    });
                    let own = own.count();
                    no_space += own;
                    let [depth, real] = depth_between(
                        &q.verts,
                        &o.faces,
                        &p.verts,
                        hits.b.iter().map(|&i| g.faces[i]),
                        |f, b| own < hits.pairs && ruled().has_space(idx, f, b, material),
                    );
                    contacts.push(json!({"mesh":g.mesh.name,"against":o.mesh.name,"pairs":hits.pairs,"capped":hits.capped,
                        "body_self_pairs":own,"equipment_depth_mm":round2(real),
                        "max_depth_mm":round2(depth),"fit_depth_mm":round2(real),"body_roles":[],
                        "mesh_faces":hits.b.iter().take(64).collect::<Vec<_>>(),"affected_faces":hits.b.len()}));
                }
            }
        }
        let mut struck = vec![];
        if armed {
            let held: Vec<_> = weapons
                .iter()
                .map(|w| Posed::new(sample.pose(&w.rest, &w.weights)))
                .collect();
            for (i, (w, p)) in weapons.iter().zip(&held).enumerate() {
                let mut report =
                    |against: &str, hits: Hits, depth: f64, roles: BTreeSet<String>| {
                        struck.push(json!({"mesh":w.name,"against":against,"pairs":hits.pairs,
                        "capped":hits.capped,"max_depth_mm":round2(depth),"body_roles":roles}));
                    };
                let hits = cross(&flesh, &weapon_skin[i], p, &w.faces);
                if hits.pairs > 0 {
                    let depth = hits
                        .b
                        .iter()
                        .flat_map(|&f| w.faces[f])
                        .map(|v| ruled().depth(p.verts[v as usize]))
                        .fold(0., f64::max);
                    let roles = hits
                        .a
                        .iter()
                        .map(|&f| role(&weapon_skin[i][f][0]))
                        .collect();
                    report("body", hits, depth, roles);
                }
                for (g, q) in gear
                    .iter()
                    .zip(&posed)
                    .zip(&weapon_gear[i])
                    .filter(|(_, used)| **used)
                    .map(|(g, _)| g)
                {
                    let hits = cross(q, &g.faces, p, &w.faces);
                    if hits.pairs > 0 {
                        let faces = hits.b.iter().map(|&f| w.faces[f]);
                        let [depth, _] =
                            depth_between(&q.verts, &g.faces, &p.verts, faces, |_, _| false);
                        report(&g.mesh.name, hits, depth, BTreeSet::new());
                    }
                }
                if let (Some(o), Some(q)) = (weapons.get(i + 1), held.get(i + 1)) {
                    let hits = cross(q, &o.faces, p, &w.faces);
                    if hits.pairs > 0 {
                        let faces = hits.b.iter().map(|&f| w.faces[f]);
                        let [depth, _] =
                            depth_between(&q.verts, &o.faces, &p.verts, faces, |_, _| false);
                        report(o.name, hits, depth, BTreeSet::new());
                    }
                }
            }
        }
        let deepest = |list: &[Value], key: &str| {
            list.iter()
                .filter_map(|c| c[key].as_f64())
                .fold(0., f64::max)
        };
        let weapon_pairs: u64 = struck.iter().filter_map(|c| c["pairs"].as_u64()).sum();
        Ok((
            json!({"time_s":sample.time_s,"total":total,"body_self_pairs":no_space,"equipment_pairs":total-no_space,
            "max_depth_mm":deepest(&contacts, "max_depth_mm"),"equipment_depth_mm":deepest(&contacts, "equipment_depth_mm"),
            "fit_depth_mm":deepest(&contacts, "fit_depth_mm"),"hand_hip_pairs":hand_hip.pairs,"leg_pairs":legs.pairs,"arm_head_pairs":arm_head.pairs,
            "weapon_pairs":weapon_pairs,"weapon_depth_mm":deepest(&struck, "max_depth_mm"),
            "contacts":contacts,"weapon_contacts":struck}),
            rigidity,
        ))
    };
    let mut frames = parallel(workers().min(samples.len()), samples.len(), |i| {
        measure(&samples[i], armed[i])
    })
    .into_iter();
    let mut out = Vec::new();
    for (clip, group) in clips {
        let mut rigidity = Rigidity::default();
        let mut list = Vec::with_capacity(clip.states.len());
        for frame in frames.by_ref().take(clip.states.len()) {
            let (frame, bend) = frame?;
            rigidity.merge(bend);
            list.push(frame);
        }
        // First of equal peaks, as a reader scanning the clip would find it.
        let peak = |key: &str| {
            list.iter()
                .map(|f| f[key].as_f64().unwrap_or_default())
                .enumerate()
                .fold((0, 0.), |a, b| if b.1 > a.1 { b } else { a })
        };
        let sum = |key: &str| list.iter().filter_map(|f| f[key].as_u64()).sum::<u64>();
        let (worst, pairs) = peak("total");
        let (deepest, depth) = peak("max_depth_mm");
        let (fit_at, fit_depth) = peak("fit_depth_mm");
        let (gear_at, gear_depth) = peak("equipment_depth_mm");
        let (weapon_at, weapon_depth) = peak("weapon_depth_mm");
        out.push(
            json!({"id":clip.id,"label":clip.label,"group":group.id,"samples":list.len(),"peak_pairs":pairs as usize,
            "pairs":sum("total"),"body_self_pairs":sum("body_self_pairs"),"equipment_pairs":sum("equipment_pairs"),
            "equipment_depth_mm":gear_depth,"equipment_time_s":clip.sample_times[gear_at],"hand_hip_pairs":sum("hand_hip_pairs"),"leg_pairs":sum("leg_pairs"),"arm_head_pairs":sum("arm_head_pairs"),
            "peak_hand_hip_pairs":peak("hand_hip_pairs").1 as usize,
            "max_depth_mm":depth,"deepest_time_s":clip.sample_times[deepest],
            "fit_depth_mm":fit_depth,"fit_time_s":clip.sample_times[fit_at],
            "weapons":group.weapons,"weapon_pairs":sum("weapon_pairs"),
            "weapon_depth_mm":weapon_depth,"weapon_time_s":clip.sample_times[weapon_at],
            "worst_sample":worst,"worst_time_s":clip.sample_times[worst],"rigidity":rigidity.report(),"frames":list}),
        );
    }
    Ok(
        json!({"body_hash":ch.body_hash,"assembly":session.assembly_summary(),
        "arm_carriage":dressed.report,"arm_carriage_armed":dressed.armed_report,
        "arm_clearances":dressed.clearances,"clips":out,
        "scope":"Every stored sample of every swept clip in clip_set.json; full body vs gear, cross-slot and plate section pairs. Hand/fingers vs pelvis/thigh, left vs right lower leg and arms vs head and neck are bare-body counts by dominant joint and are excluded from gear totals. No subframe, general self-collision or visibility guarantee.",
        "weapons":"The sword and shield proxies are swept in guarded and combat clips. Contacts with the limb that carries them, or gear riding only on that limb, are left out; weapon pairs are never part of gear totals.",
        "pairs":"Each gear pair is one of two kinds. body_self_pairs cross where the bare skin under the gear has less free space than the material alone needs: the body touches itself there and nothing can fit. Where skin a garment covers folds onto itself, two layers of material count. equipment_pairs are the rest, conflicts a better fit or a different motion could resolve.",
        "depth":"max_depth_mm is the deepest sampled gear point below posed skin or an inner layer. fit_depth_mm counts only points whose resting space over the covered skin is still free in that pose, so the garment itself is at fault. The rest is the bare body folding, or another limb pressing, into the space the garment occupies."}),
    )
}
