//! Bounded coarse cloth simulation (PBD/XPBD-style constrained particles)
//! for the knee-cloak engineering fixture. Character Studio lab only; no
//! authoritative gameplay cloth physics and no claim that a live solver
//! survives standard glTF export.
use crate::animation::AnimationClip;
use crate::assets::AssetPack;
use crate::morph::evaluate;
use crate::preset::CharacterState;
use crate::rig::{FittedRig, RigSolve, RigState};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const CLOTH_SCHEMA_VERSION: u32 = 1;
pub const CLOTH_FIXED_DT: f64 = 1.0 / 120.0;
pub const CLOAK_COLS: usize = 13;
pub const CLOAK_ROWS: usize = 17;
pub const CLOAK_VERTICES: usize = CLOAK_COLS * CLOAK_ROWS;

fn d_profile() -> String {
    "wool".into()
}
fn d_density() -> f64 {
    260.0
}
fn d_stretch() -> f64 {
    0.92
}
fn d_bend() -> f64 {
    0.55
}
fn d_damping() -> f64 {
    3.5
}
fn d_gravity() -> f64 {
    9.81
}
fn d_wind() -> [f64; 3] {
    [0.0; 3]
}
fn d_wind_response() -> f64 {
    1.0
}
fn d_friction() -> f64 {
    0.55
}
fn d_thickness() -> f64 {
    0.006
}
fn d_iterations() -> u32 {
    8
}
fn d_substeps() -> u32 {
    2
}
fn d_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClothConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "d_profile")]
    pub profile: String,
    #[serde(default = "d_density")]
    pub density_g_m2: f64,
    #[serde(default = "d_stretch")]
    pub stretch_stiffness: f64,
    #[serde(default = "d_bend")]
    pub bend_stiffness: f64,
    #[serde(default = "d_damping")]
    pub damping: f64,
    #[serde(default = "d_gravity")]
    pub gravity: f64,
    #[serde(default = "d_wind")]
    pub wind: [f64; 3],
    #[serde(default = "d_wind_response")]
    pub wind_response: f64,
    #[serde(default = "d_friction")]
    pub friction: f64,
    #[serde(default = "d_thickness")]
    pub thickness_m: f64,
    #[serde(default = "d_iterations")]
    pub iterations: u32,
    #[serde(default = "d_substeps")]
    pub substeps: u32,
    #[serde(default = "d_true")]
    pub collisions: bool,
}

impl Default for ClothConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            profile: d_profile(),
            density_g_m2: d_density(),
            stretch_stiffness: d_stretch(),
            bend_stiffness: d_bend(),
            damping: d_damping(),
            gravity: d_gravity(),
            wind: d_wind(),
            wind_response: d_wind_response(),
            friction: d_friction(),
            thickness_m: d_thickness(),
            iterations: d_iterations(),
            substeps: d_substeps(),
            collisions: true,
        }
    }
}

impl ClothConfig {
    pub fn for_profile(profile: &str) -> Option<Self> {
        let (density, stretch, bend, damping, friction, thickness, wind_response) = match profile {
            "wool" => (260.0, 0.92, 0.55, 3.5, 0.55, 0.006, 1.0),
            "linen" => (180.0, 0.88, 0.38, 4.0, 0.45, 0.004, 0.9),
            "silk" => (95.0, 0.80, 0.22, 5.0, 0.30, 0.002, 1.2),
            "leather" => (620.0, 0.97, 0.82, 6.0, 0.75, 0.008, 0.55),
            _ => return None,
        };
        Some(Self {
            enabled: true,
            profile: profile.into(),
            density_g_m2: density,
            stretch_stiffness: stretch,
            bend_stiffness: bend,
            damping,
            gravity: 9.81,
            wind: [0.0; 3],
            wind_response,
            friction,
            thickness_m: thickness,
            iterations: 8,
            substeps: 2,
            collisions: true,
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        if ClothConfig::for_profile(&self.profile).is_none() {
            return Err(format!("unknown cloth profile '{}'", self.profile));
        }
        if !self.density_g_m2.is_finite()
            || !(20.0..=3000.0).contains(&self.density_g_m2)
            || !self.stretch_stiffness.is_finite()
            || !(0.05..=1.0).contains(&self.stretch_stiffness)
            || !self.bend_stiffness.is_finite()
            || !(0.0..=1.0).contains(&self.bend_stiffness)
            || !self.damping.is_finite()
            || !(0.0..=40.0).contains(&self.damping)
            || !self.gravity.is_finite()
            || !(-20.0..=20.0).contains(&self.gravity)
            || self.wind.iter().any(|v| !v.is_finite() || v.abs() > 50.0)
            || !self.wind_response.is_finite()
            || !(0.0..=5.0).contains(&self.wind_response)
            || !self.friction.is_finite()
            || !(0.0..=1.0).contains(&self.friction)
            || !self.thickness_m.is_finite()
            || !(0.0005..=0.05).contains(&self.thickness_m)
            || !(1..=32).contains(&self.iterations)
            || !(1..=8).contains(&self.substeps)
        {
            return Err("cloth settings outside supported bounds".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ProfileSummary {
    pub id: &'static str,
    pub density_g_m2: f64,
    pub stretch_stiffness: f64,
    pub bend_stiffness: f64,
    pub damping: f64,
    pub friction: f64,
    pub thickness_m: f64,
    pub wind_response: f64,
}

pub fn profiles() -> Vec<ProfileSummary> {
    ["wool", "linen", "silk", "leather"]
        .iter()
        .map(|id| {
            let c = ClothConfig::for_profile(id).unwrap();
            ProfileSummary {
                id,
                density_g_m2: c.density_g_m2,
                stretch_stiffness: c.stretch_stiffness,
                bend_stiffness: c.bend_stiffness,
                damping: c.damping,
                friction: c.friction,
                thickness_m: c.thickness_m,
                wind_response: c.wind_response,
            }
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct ClothCollider {
    pub name: String,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub radius_m: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClothFrame {
    pub time_s: f64,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub static_positions: Vec<f32>,
    pub colliders: Vec<ClothCollider>,
    pub max_stretch_ratio: f64,
    pub max_compression_ratio: f64,
    pub final_proxy_penetration_particles: usize,
    pub max_final_proxy_penetration_m: f64,
    pub visible_body_penetration_samples: usize,
    pub max_visible_body_penetration_m: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClothDiagnostics {
    pub schema_version: u32,
    pub profile: String,
    pub fixed_dt_s: f64,
    pub internal_steps: usize,
    pub iterations: u32,
    pub substeps: u32,
    pub particle_count: usize,
    pub triangle_count: usize,
    pub pinned_count: usize,
    pub total_mass_kg: f64,
    pub max_stretch_ratio: f64,
    pub max_compression_ratio: f64,
    pub max_constraint_error_m: f64,
    pub collision_events: usize,
    pub max_collision_penetration_m: f64,
    pub final_proxy_penetration_particles: usize,
    pub max_final_proxy_penetration_m: f64,
    pub frames_with_visible_penetration: usize,
    pub max_visible_body_penetration_samples: usize,
    pub max_visible_body_penetration_m: f64,
    pub visible_penetration_duration_s: f64,
    pub visible_check_method: String,
    pub preroll_cycles: u32,
    pub static_pose: bool,
    pub cost_ms: f64,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClothResult {
    pub schema_version: u32,
    pub clip_id: String,
    pub variant: String,
    pub fps: f64,
    pub duration_s: f64,
    pub frames: Vec<ClothFrame>,
    pub diagnostics: ClothDiagnostics,
}

pub const CLOAK_TRIANGLES: usize = (CLOAK_ROWS - 1) * (CLOAK_COLS - 1) * 2;

pub fn cloth_triangles() -> Vec<[usize; 3]> {
    let mut tris = Vec::with_capacity(CLOAK_TRIANGLES);
    for r in 0..CLOAK_ROWS - 1 {
        for c in 0..CLOAK_COLS - 1 {
            let a = r * CLOAK_COLS + c;
            let b = a + 1;
            let d = a + CLOAK_COLS;
            let e = d + 1;
            tris.push([a, d, b]);
            tris.push([b, d, e]);
        }
    }
    tris
}

fn normals_for(positions: &[DVec3]) -> Vec<f32> {
    let mut acc = vec![DVec3::ZERO; positions.len()];
    for [a, b, c] in cloth_triangles() {
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    let mut out = Vec::with_capacity(positions.len() * 3);
    for n in acc {
        let v = n.normalize_or_zero();
        out.extend_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
    }
    out
}

fn push_capsule(
    out: &mut Vec<ClothCollider>,
    get: &dyn Fn(&str) -> Option<DVec3>,
    name: &str,
    a_name: &str,
    b_name: &str,
    radius: f64,
) {
    if let (Some(a), Some(b)) = (get(a_name), get(b_name)) {
        out.push(ClothCollider {
            name: name.into(),
            a: a.to_array(),
            b: b.to_array(),
            radius_m: radius,
        });
    }
}

fn build_colliders(get: &dyn Fn(&str) -> Option<DVec3>) -> Vec<ClothCollider> {
    let mut out = Vec::new();
    // Trunk and shoulders are approximated by several narrower capsules so
    // the cloak follows the back/waist/shoulder silhouette instead of a
    // single oversized tube.
    push_capsule(
        &mut out,
        get,
        "torso_core",
        "mixamorig:Hips",
        "mixamorig:Neck",
        0.118,
    );
    push_capsule(
        &mut out,
        get,
        "chest_band",
        "mixamorig:LeftArm",
        "mixamorig:RightArm",
        0.118,
    );
    push_capsule(
        &mut out,
        get,
        "waist_band",
        "mixamorig:Hips",
        "mixamorig:Spine1",
        0.115,
    );
    push_capsule(
        &mut out,
        get,
        "pelvis_band",
        "mixamorig:LeftUpLeg",
        "mixamorig:RightUpLeg",
        0.126,
    );
    if let (Some(h), Some(top)) = (get("mixamorig:Head"), get("mixamorig:HeadTop_End")) {
        let c = (h + top) * 0.5;
        out.push(ClothCollider {
            name: "head_sphere".into(),
            a: c.to_array(),
            b: c.to_array(),
            radius_m: 0.102,
        });
    }
    for (name, joint, radius) in [
        ("left_shoulder", "mixamorig:LeftArm", 0.072),
        ("right_shoulder", "mixamorig:RightArm", 0.072),
    ] {
        if let Some(p) = get(joint) {
            out.push(ClothCollider {
                name: name.into(),
                a: p.to_array(),
                b: p.to_array(),
                radius_m: radius,
            });
        }
    }
    push_capsule(
        &mut out,
        get,
        "left_upper_arm",
        "mixamorig:LeftArm",
        "mixamorig:LeftForeArm",
        0.060,
    );
    push_capsule(
        &mut out,
        get,
        "right_upper_arm",
        "mixamorig:RightArm",
        "mixamorig:RightForeArm",
        0.060,
    );
    push_capsule(
        &mut out,
        get,
        "left_forearm",
        "mixamorig:LeftForeArm",
        "mixamorig:LeftHand",
        0.046,
    );
    push_capsule(
        &mut out,
        get,
        "right_forearm",
        "mixamorig:RightForeArm",
        "mixamorig:RightHand",
        0.046,
    );
    for (side, up, lo, foot) in [
        (
            "left",
            "mixamorig:LeftUpLeg",
            "mixamorig:LeftLeg",
            "mixamorig:LeftFoot",
        ),
        (
            "right",
            "mixamorig:RightUpLeg",
            "mixamorig:RightLeg",
            "mixamorig:RightFoot",
        ),
    ] {
        push_capsule(&mut out, get, &format!("{side}_thigh"), up, lo, 0.100);
        push_capsule(&mut out, get, &format!("{side}_knee"), lo, lo, 0.088);
        push_capsule(&mut out, get, &format!("{side}_shin"), lo, foot, 0.078);
        if let Some(p) = get(up) {
            out.push(ClothCollider {
                name: format!("{side}_hip"),
                a: p.to_array(),
                b: p.to_array(),
                radius_m: 0.114,
            });
        }
    }
    out
}

fn capsule_penetration(p: DVec3, c: &ClothCollider, margin: f64) -> Option<(f64, DVec3)> {
    let a = DVec3::from_array(c.a);
    let b = DVec3::from_array(c.b);
    let ab = b - a;
    let t = if ab.length_squared() > 1e-16 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    let d = p.distance(q);
    let min_d = c.radius_m + margin;
    if d < min_d {
        let dir = if d > 1e-9 {
            (p - q) / d
        } else {
            DVec3::new(0.0, -1.0, 0.0)
        };
        Some((min_d - d, dir))
    } else {
        None
    }
}

fn endpoint_project(
    p: &mut DVec3,
    cols: &[ClothCollider],
    margin: f64,
    friction: f64,
    prev: &mut DVec3,
    events: &mut usize,
    max_pre: &mut f64,
) {
    let mut first = 0.0_f64;
    let mut touched = false;
    for pass in 0..6 {
        let mut deepest = 0.0_f64;
        let mut deepest_dir = DVec3::ZERO;
        let mut sum_dir = DVec3::ZERO;
        for c in cols {
            if let Some((depth, dir)) = capsule_penetration(*p, c, margin) {
                if pass == 0 {
                    first = first.max(depth);
                }
                if depth > deepest {
                    deepest = depth;
                    deepest_dir = dir;
                }
                sum_dir += dir * (depth + 1e-4);
                touched = true;
            }
        }
        if deepest <= 0.0 {
            break;
        }
        let push_dir = if sum_dir.length_squared() > 1e-14 {
            sum_dir.normalize()
        } else {
            deepest_dir
        };
        *p += push_dir * (deepest + 1e-5);
    }
    if touched {
        *events += 1;
        *max_pre = (*max_pre).max(first);
        let v = *p - *prev;
        *prev = *p - v * (1.0 - friction * 0.20);
    }
}

fn swept_project(
    p: &mut DVec3,
    prev: DVec3,
    cols: &[ClothCollider],
    margin: f64,
    events: &mut usize,
    max_pre: &mut f64,
) {
    let mut best_depth = 0.0_f64;
    let mut best_push = DVec3::ZERO;
    for t in [0.30_f64, 0.60] {
        let sample = prev.lerp(*p, t);
        for c in cols {
            if let Some((depth, dir)) = capsule_penetration(sample, c, margin) {
                if depth > best_depth {
                    best_depth = depth;
                    best_push = dir * (depth + 1e-9);
                }
            }
        }
    }
    if best_depth > 0.0 {
        *p += best_push;
        *events += 1;
        *max_pre = (*max_pre).max(best_depth);
    }
}

fn nearest_on_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> (DVec3, [f64; 3]) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1., 0., 0.]);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0., 1., 0.]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-30);
        return (a + ab * v, [1. - v, v, 0.]);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0., 0., 1.]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-30);
        return (a + ac * w, [1. - w, 0., w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30);
        return (b + (c - b) * w, [0., 1. - w, w]);
    }
    let denom = 1.0 / (va + vb + vc).max(1e-30);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w, [1. - v - w, v, w])
}

struct ClothSampler {
    base: Vec<f32>,
    fitted: FittedRig,
    rest_cloak: Vec<DVec3>,
    chest_index: usize,
    joint_idx: HashMap<String, usize>,
    body_tri_ids: Vec<[u32; 3]>,
    body_max_vertex: usize,
}

struct ClothPoseData {
    colliders: Vec<ClothCollider>,
    static_vec: Vec<DVec3>,
    static_positions: Vec<f32>,
    solve: RigSolve,
}

impl ClothSampler {
    fn new(
        pack: &AssetPack,
        state: &CharacterState,
        asset: &crate::parts::PartAsset,
        inst: &crate::parts::PartInstance,
    ) -> Result<Self, String> {
        let mut clean = state.clone();
        clean.rig = None;
        clean.dynamics = None;
        clean.cloth = None;
        let base_eval = evaluate(pack, &clean)?;
        let base = base_eval
            .pre_rig_positions
            .clone()
            .unwrap_or(base_eval.positions);
        let fitted = pack.rig.fit(&base)?;
        let rest = asset
            .rest_positions(inst, &base, Some(&fitted))
            .map_err(|e| e.to_string())?;
        let rest_cloak: Vec<DVec3> = rest
            .iter()
            .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
            .collect();
        let attachment = asset
            .attachment
            .as_ref()
            .ok_or("cloak missing attachment")?;
        let chest_index = attachment.parent_index;
        let body_group = pack.groups.iter().position(|g| g == "body");
        let mut body_tri_ids = Vec::new();
        let mut max_v = 0usize;
        for tri in &pack.render.triangle_sources {
            if body_group.is_some_and(|g| g != tri.group_id as usize) {
                continue;
            }
            let ids = tri.corners.map(|c| c.vertex);
            max_v = max_v
                .max(ids[0] as usize)
                .max(ids[1] as usize)
                .max(ids[2] as usize);
            body_tri_ids.push(ids);
        }
        let joint_idx: HashMap<String, usize> = pack
            .rig
            .spec
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| (j.name.clone(), i))
            .collect();
        Ok(Self {
            base,
            fitted,
            rest_cloak,
            chest_index,
            joint_idx,
            body_tri_ids,
            body_max_vertex: max_v,
        })
    }
}

fn compute_pose_data(
    sampler: &ClothSampler,
    pack: &AssetPack,
    rig_state: &RigState,
) -> Result<ClothPoseData, String> {
    let solve = pack.rig.solve_pose(&sampler.fitted, rig_state)?;
    let mut joint_heads = HashMap::new();
    for (name, &idx) in &sampler.joint_idx {
        joint_heads.insert(name.clone(), solve.posed_world[idx].w_axis.truncate());
    }
    let get = |name: &str| joint_heads.get(name).copied();
    let colliders = build_colliders(&get);
    let skin_chest = solve.posed_world[sampler.chest_index]
        * sampler.fitted.joints[sampler.chest_index]
            .bind_world
            .inverse();
    let static_vec: Vec<DVec3> = sampler
        .rest_cloak
        .iter()
        .map(|p| skin_chest.transform_point3(*p))
        .collect();
    let mut static_positions = Vec::with_capacity(CLOAK_VERTICES * 3);
    for q in &static_vec {
        static_positions.extend_from_slice(&[q.x as f32, q.y as f32, q.z as f32]);
    }
    Ok(ClothPoseData {
        colliders,
        static_vec,
        static_positions,
        solve,
    })
}

fn visible_body_penetration(
    sampler: &ClothSampler,
    pack: &AssetPack,
    solve: &RigSolve,
    cloak_positions: &[DVec3],
) -> (usize, f64) {
    let n_verts = sampler.body_max_vertex + 1;
    let skin_mats: Vec<DMat4> = sampler
        .fitted
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| solve.posed_world[i] * j.bind_world.inverse())
        .collect();
    let mut world_pts = vec![DVec3::ZERO; n_verts];
    for vi in 0..n_verts.min(pack.rig.weights.len()) {
        let p = DVec3::new(
            sampler.base[vi * 3] as f64,
            sampler.base[vi * 3 + 1] as f64,
            sampler.base[vi * 3 + 2] as f64,
        );
        let mut q = DVec3::ZERO;
        for &(j, w) in &pack.rig.weights[vi] {
            q += skin_mats[j as usize].transform_point3(p) * w as f64;
        }
        world_pts[vi] = q;
    }
    let mut tris: Vec<[DVec3; 3]> = Vec::with_capacity(sampler.body_tri_ids.len());
    let mut tri_normals: Vec<DVec3> = Vec::with_capacity(sampler.body_tri_ids.len());
    let mut vert_normals = vec![DVec3::ZERO; n_verts];
    for ids in &sampler.body_tri_ids {
        let t = [
            world_pts[ids[0] as usize],
            world_pts[ids[1] as usize],
            world_pts[ids[2] as usize],
        ];
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        if n.length_squared() < 1e-24 {
            continue;
        }
        let nn = n.normalize();
        vert_normals[ids[0] as usize] += n;
        vert_normals[ids[1] as usize] += n;
        vert_normals[ids[2] as usize] += n;
        tris.push(t);
        tri_normals.push(nn);
    }
    for n in &mut vert_normals {
        *n = n.normalize_or_zero();
    }
    let cell = 0.06_f64;
    let mut grid = HashMap::<(i32, i32, i32), Vec<usize>>::new();
    for (ti, t) in tris.iter().enumerate() {
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        for x in (lo.x / cell).floor() as i32..=(hi.x / cell).floor() as i32 {
            for y in (lo.y / cell).floor() as i32..=(hi.y / cell).floor() as i32 {
                for z in (lo.z / cell).floor() as i32..=(hi.z / cell).floor() as i32 {
                    grid.entry((x, y, z)).or_default().push(ti);
                }
            }
        }
    }
    let mut samples: Vec<DVec3> = cloak_positions.to_vec();
    for [a, b, c] in cloth_triangles() {
        samples.push((cloak_positions[a] + cloak_positions[b] + cloak_positions[c]) / 3.0);
    }
    let mut penetrating = 0usize;
    let mut max_depth = 0.0_f64;
    for p in samples {
        let c = (
            (p.x / cell).floor() as i32,
            (p.y / cell).floor() as i32,
            (p.z / cell).floor() as i32,
        );
        let mut best = f64::INFINITY;
        let mut best_tri = None;
        for rad in 0..=4i32 {
            for dx in -rad..=rad {
                for dy in -rad..=rad {
                    for dz in -rad..=rad {
                        if rad > 0 && dx.abs() < rad && dy.abs() < rad && dz.abs() < rad {
                            continue;
                        }
                        if let Some(list) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                            for &ti in list {
                                let t = tris[ti];
                                let (q, _) = nearest_on_triangle(p, t[0], t[1], t[2]);
                                let d2 = p.distance_squared(q);
                                if d2 < best {
                                    best = d2;
                                    best_tri = Some(ti);
                                }
                            }
                        }
                    }
                }
            }
            if best.is_finite() && rad >= 1 {
                break;
            }
        }
        if let Some(ti) = best_tri {
            if best.sqrt() > 0.18 {
                continue;
            }
            let ids = sampler.body_tri_ids[ti];
            let t = tris[ti];
            let (q, bary) = nearest_on_triangle(p, t[0], t[1], t[2]);
            let mut n = vert_normals[ids[0] as usize] * bary[0]
                + vert_normals[ids[1] as usize] * bary[1]
                + vert_normals[ids[2] as usize] * bary[2];
            if n.length_squared() < 1e-16 {
                n = tri_normals[ti];
            }
            if n.dot(tri_normals[ti]) < 0.0 {
                n = -n;
            }
            let n = n.normalize_or_zero();
            let signed = (p - q).dot(n);
            if signed < -0.0005 {
                penetrating += 1;
                max_depth = max_depth.max(-signed);
            }
        }
    }
    (penetrating, max_depth)
}

#[allow(clippy::too_many_arguments)]
fn simulate_cloth_engine(
    pack: &AssetPack,
    state: &CharacterState,
    clip_variant: Option<(&AnimationClip, &str)>,
    static_pose: bool,
    duration_s: f64,
    fps: f64,
    cfg: &ClothConfig,
    preroll_cycles: u32,
) -> Result<ClothResult, String> {
    if !cfg.enabled {
        return Err("cloth simulation is disabled".into());
    }
    cfg.validate()?;
    if !duration_s.is_finite() || duration_s <= 0.0 || duration_s > 8.0 {
        return Err("duration_s must be in (0,8]".into());
    }
    if !fps.is_finite() || !(1.0..=120.0).contains(&fps) {
        return Err("fps must be in [1,120]".into());
    }
    if preroll_cycles > 4 {
        return Err("preroll_cycles must be <= 4".into());
    }
    if let Some((clip, variant)) = clip_variant {
        if clip.variant(variant).is_none() {
            return Err(format!("unknown clip variant '{variant}'"));
        }
    }
    let asset = pack
        .parts
        .get("knee_cloak")
        .ok_or("missing knee_cloak fixture")?;
    if asset.mesh.vertex_count != CLOAK_VERTICES {
        return Err("knee_cloak topology mismatch".into());
    }
    let inst = pack
        .parts
        .instance_from_state(asset, &state.parts)
        .map_err(|e| e.to_string())?;
    if !inst.visible {
        return Err("knee_cloak must be visible for cloth simulation".into());
    }
    let start = std::time::Instant::now();
    let sampler = ClothSampler::new(pack, state, asset, &inst)?;
    let static_rig = if static_pose {
        let mut rs = match &state.rig {
            Some(v) => pack.rig.parse_state(v)?,
            None => RigState::rest(&pack.rig.spec.rig_id),
        };
        let _ = crate::equipment::apply_grip_pose(
            pack,
            state,
            &mut rs,
            Some(&sampler.fitted),
            Some(&sampler.base),
        )?;
        Some(rs)
    } else {
        None
    };
    let cycle_duration = if static_pose {
        duration_s
    } else {
        let (clip, _) = clip_variant.ok_or("clip required")?;
        duration_s.min(clip.duration_s().max(1e-3))
    };
    let static_pose0 = if let Some(rs) = &static_rig {
        Some(compute_pose_data(&sampler, pack, rs)?)
    } else {
        None
    };
    let (initial_pose, initial_cols) = if let Some(p) = &static_pose0 {
        (p.static_vec.clone(), p.colliders.clone())
    } else {
        let (clip, variant) = clip_variant.unwrap();
        let rs = clip.sample_pose(variant, 0.0)?;
        let pd = compute_pose_data(&sampler, pack, &rs)?;
        (pd.static_vec.clone(), pd.colliders.clone())
    };
    let mut p = initial_pose.clone();
    if static_pose && cfg.collisions {
        // Push the initial skinned drape out of the posed body proxies so frame
        // zero reports the actual garment clearance rather than pre-push overlap.
        let mut init_events = 0usize;
        let mut init_pen = 0.0_f64;
        let margin = cfg.thickness_m + 0.006;
        for pos in p.iter_mut() {
            let mut pv = *pos;
            endpoint_project(
                pos,
                &initial_cols,
                margin,
                cfg.friction,
                &mut pv,
                &mut init_events,
                &mut init_pen,
            );
        }
    }
    let mut prev = p.clone();
    let pinned: Vec<bool> = (0..CLOAK_VERTICES)
        .map(|i| {
            let row = i / CLOAK_COLS;
            let col = i % CLOAK_COLS;
            row == 0 || (row == 1 && (col == 0 || col == CLOAK_COLS - 1))
        })
        .collect();
    let pinned_count = pinned.iter().filter(|x| **x).count();
    // Structural, shear and bending constraints from the initial static drape.
    let mut edges: Vec<(usize, usize, f64, u8)> = Vec::new();
    for r in 0..CLOAK_ROWS {
        for c in 0..CLOAK_COLS {
            let a = r * CLOAK_COLS + c;
            if c + 1 < CLOAK_COLS {
                let b = a + 1;
                edges.push((a, b, p[a].distance(p[b]), 0));
            }
            if r + 1 < CLOAK_ROWS {
                let b = a + CLOAK_COLS;
                edges.push((a, b, p[a].distance(p[b]), 0));
            }
            if r + 1 < CLOAK_ROWS && c + 1 < CLOAK_COLS {
                let b = a + CLOAK_COLS + 1;
                edges.push((a, b, p[a].distance(p[b]), 1));
            }
            if r + 1 < CLOAK_ROWS && c > 0 {
                let b = a + CLOAK_COLS - 1;
                edges.push((a, b, p[a].distance(p[b]), 1));
            }
            if c + 2 < CLOAK_COLS {
                let b = a + 2;
                edges.push((a, b, p[a].distance(p[b]), 2));
            }
            if r + 2 < CLOAK_ROWS {
                let b = a + 2 * CLOAK_COLS;
                edges.push((a, b, p[a].distance(p[b]), 2));
            }
        }
    }
    let mass_per_particle =
        (cfg.density_g_m2 * 0.001 * 1.35 * 0.95 / CLOAK_VERTICES as f64).max(0.0004);
    let total_mass_kg = mass_per_particle * (CLOAK_VERTICES - pinned_count) as f64;
    let output_every = ((1.0 / (CLOTH_FIXED_DT * fps)).round() as usize).max(1);
    let recorded_steps = (duration_s / CLOTH_FIXED_DT).ceil() as usize;
    let preroll_steps = if preroll_cycles > 0 && !static_pose {
        (preroll_cycles as f64 * cycle_duration / CLOTH_FIXED_DT).round() as usize
    } else {
        0
    };
    let total_steps = preroll_steps + recorded_steps;
    let mut frames = Vec::new();
    let mut max_stretch_ratio = 0.0_f64;
    let mut max_compression_ratio = 0.0_f64;
    let mut max_constraint_error = 0.0_f64;
    let mut collision_events = 0usize;
    let mut max_col_pen = 0.0_f64;
    let mut max_frame_proxy_particles = 0usize;
    let mut max_frame_proxy_depth = 0.0_f64;
    let mut max_visible_samples = 0usize;
    let mut max_visible_depth = 0.0_f64;
    let mut frames_with_visible = 0usize;
    let mut visible_duration = 0.0_f64;
    let mut last_time = -1.0_f64;
    for step in 0..=total_steps {
        let sim_t = step as f64 * CLOTH_FIXED_DT;
        let pose_data = if static_pose {
            compute_pose_data(&sampler, pack, static_rig.as_ref().unwrap())?
        } else {
            let (clip, variant) = clip_variant.unwrap();
            let t_pose = if preroll_cycles > 0 {
                let m = sim_t % cycle_duration.max(1e-9);
                if (sim_t - 0.0).abs() < 1e-12 {
                    0.0
                } else if m < CLOTH_FIXED_DT * 0.5 && sim_t >= cycle_duration {
                    cycle_duration
                } else {
                    m
                }
            } else {
                sim_t.min(cycle_duration)
            };
            let rs = clip.sample_pose(variant, t_pose)?;
            compute_pose_data(&sampler, pack, &rs)?
        };
        let pin_now = &pose_data.static_vec;
        let cols = &pose_data.colliders;
        let mut frame_stretch = 0.0_f64;
        let mut frame_comp = 0.0_f64;
        if step > 0 {
            for _sub in 0..cfg.substeps {
                let dt = CLOTH_FIXED_DT / cfg.substeps as f64;
                let damp = (-cfg.damping * dt).exp();
                let acc = DVec3::new(
                    cfg.wind[0] * cfg.wind_response,
                    cfg.wind[1] * cfg.wind_response,
                    -cfg.gravity + cfg.wind[2] * cfg.wind_response,
                );
                let old = p.clone();
                for i in 0..CLOAK_VERTICES {
                    if pinned[i] {
                        p[i] = pin_now[i];
                        prev[i] = p[i];
                        continue;
                    }
                    let v = (p[i] - prev[i]) * damp;
                    let next = p[i] + v + acc * (dt * dt);
                    let delta = next - old[i];
                    if delta.length() > 0.08 {
                        p[i] = old[i] + delta.normalize() * 0.08;
                    } else {
                        p[i] = next;
                    }
                    prev[i] = old[i];
                }
                let margin = cfg.thickness_m + 0.006;
                for _ in 0..cfg.iterations {
                    for i in 0..CLOAK_VERTICES {
                        if pinned[i] {
                            p[i] = pin_now[i];
                        }
                    }
                    for &(a, b, rest, kind) in &edges {
                        let stiffness = match kind {
                            0 => cfg.stretch_stiffness,
                            1 => cfg.stretch_stiffness * 0.55,
                            _ => cfg.bend_stiffness * 0.35,
                        };
                        if stiffness <= 1e-6 {
                            continue;
                        }
                        let d = p[b] - p[a];
                        let len = d.length();
                        if len < 1e-12 {
                            continue;
                        }
                        let err = len - rest;
                        let corr = d / len * (err * stiffness);
                        let (wa, wb) = (
                            if pinned[a] { 0.0 } else { 1.0 },
                            if pinned[b] { 0.0 } else { 1.0 },
                        );
                        let wsum = wa + wb;
                        if wsum > 0.0 {
                            if wa > 0.0 {
                                p[a] += corr * (wa / wsum);
                            }
                            if wb > 0.0 {
                                p[b] -= corr * (wb / wsum);
                            }
                        }
                    }
                    if cfg.collisions {
                        for i in 0..CLOAK_VERTICES {
                            if pinned[i] {
                                continue;
                            }
                            let mut pv = prev[i];
                            let mut pcur = p[i];
                            endpoint_project(
                                &mut pcur,
                                cols,
                                margin,
                                cfg.friction,
                                &mut pv,
                                &mut collision_events,
                                &mut max_col_pen,
                            );
                            p[i] = pcur;
                            prev[i] = pv;
                        }
                    }
                }
                if cfg.collisions {
                    for i in 0..CLOAK_VERTICES {
                        if pinned[i] {
                            continue;
                        }
                        let start_prev = prev[i];
                        let mut pcur = p[i];
                        swept_project(
                            &mut pcur,
                            start_prev,
                            cols,
                            margin,
                            &mut collision_events,
                            &mut max_col_pen,
                        );
                        let mut pv = start_prev;
                        endpoint_project(
                            &mut pcur,
                            cols,
                            margin,
                            cfg.friction,
                            &mut pv,
                            &mut collision_events,
                            &mut max_col_pen,
                        );
                        endpoint_project(
                            &mut pcur,
                            cols,
                            margin,
                            cfg.friction,
                            &mut pv,
                            &mut collision_events,
                            &mut max_col_pen,
                        );
                        p[i] = pcur;
                        prev[i] = pv;
                    }
                }
            }
            for &(a, b, rest, kind) in &edges {
                if kind == 2 || rest < 1e-9 {
                    continue;
                }
                let ratio = p[a].distance(p[b]) / rest;
                let err = (ratio - 1.0).abs() * rest;
                frame_stretch = frame_stretch.max(ratio);
                frame_comp = frame_comp.max(1.0 / ratio.max(1e-9));
                max_constraint_error = max_constraint_error.max(err);
            }
            max_stretch_ratio = max_stretch_ratio.max(frame_stretch);
            max_compression_ratio = max_compression_ratio.max(frame_comp);
        }
        let record = if preroll_cycles > 0 && !static_pose {
            step >= preroll_steps
                && (((step - preroll_steps) % output_every == 0) || step == total_steps)
        } else {
            step % output_every == 0 || step == total_steps
        };
        if record {
            let out_time_raw = if preroll_steps > 0 {
                (step - preroll_steps) as f64 * CLOTH_FIXED_DT
            } else {
                sim_t
            };
            let out_time = out_time_raw.min(duration_s);
            if last_time >= 0.0 && out_time <= last_time + 1e-6 {
                continue;
            }
            last_time = out_time;
            let margin = cfg.thickness_m + 0.006;
            let mut proxy_particles = 0usize;
            let mut proxy_depth = 0.0_f64;
            if cfg.collisions && step > 0 {
                for i in 0..CLOAK_VERTICES {
                    if pinned[i] {
                        continue;
                    }
                    let mut d = 0.0_f64;
                    for c in cols {
                        if let Some((dep, _)) = capsule_penetration(p[i], c, margin) {
                            d = d.max(dep);
                        }
                    }
                    if d > 0.0 {
                        proxy_particles += 1;
                        proxy_depth = proxy_depth.max(d);
                    }
                }
            }
            let (vis_samples, vis_depth) =
                visible_body_penetration(&sampler, pack, &pose_data.solve, &p);
            max_frame_proxy_particles = max_frame_proxy_particles.max(proxy_particles);
            max_frame_proxy_depth = max_frame_proxy_depth.max(proxy_depth);
            max_visible_samples = max_visible_samples.max(vis_samples);
            max_visible_depth = max_visible_depth.max(vis_depth);
            if vis_samples > 0 {
                frames_with_visible += 1;
                visible_duration += 1.0 / fps;
            }
            let mut positions = Vec::with_capacity(CLOAK_VERTICES * 3);
            for q in &p {
                positions.extend_from_slice(&[q.x as f32, q.y as f32, q.z as f32]);
            }
            frames.push(ClothFrame {
                time_s: out_time,
                positions,
                normals: normals_for(&p),
                static_positions: pose_data.static_positions.clone(),
                colliders: cols.clone(),
                max_stretch_ratio: frame_stretch,
                max_compression_ratio: frame_comp,
                final_proxy_penetration_particles: proxy_particles,
                max_final_proxy_penetration_m: proxy_depth,
                visible_body_penetration_samples: vis_samples,
                max_visible_body_penetration_m: vis_depth,
            });
        }
    }
    let clip_id = if static_pose {
        "static_pose".into()
    } else {
        clip_variant.unwrap().0.animation_id.clone()
    };
    let variant = if static_pose {
        "static_pose".into()
    } else {
        clip_variant.unwrap().1.to_string()
    };
    Ok(ClothResult {
        schema_version: CLOTH_SCHEMA_VERSION,
        clip_id,
        variant,
        fps,
        duration_s,
        frames,
        diagnostics: ClothDiagnostics {
            schema_version: CLOTH_SCHEMA_VERSION,
            profile: cfg.profile.clone(),
            fixed_dt_s: CLOTH_FIXED_DT,
            internal_steps: total_steps + 1,
            iterations: cfg.iterations,
            substeps: cfg.substeps,
            particle_count: CLOAK_VERTICES,
            triangle_count: CLOAK_TRIANGLES,
            pinned_count,
            total_mass_kg,
            max_stretch_ratio,
            max_compression_ratio,
            max_constraint_error_m: max_constraint_error,
            collision_events,
            max_collision_penetration_m: max_col_pen,
            final_proxy_penetration_particles: max_frame_proxy_particles,
            max_final_proxy_penetration_m: max_frame_proxy_depth,
            frames_with_visible_penetration: frames_with_visible,
            max_visible_body_penetration_samples: max_visible_samples,
            max_visible_body_penetration_m: max_visible_depth,
            visible_penetration_duration_s: visible_duration,
            visible_check_method: "posed skinned body-group triangles vs dynamic cloak vertices and face centroids, outward interpolated vertex normals, signed threshold 0.5 mm".into(),
            preroll_cycles,
            static_pose,
            cost_ms: start.elapsed().as_secs_f64() * 1000.0,
            note: "Bounded coarse PBD cloth lab fixture; shoulder/upper-back pin row + corners, tapered folded static drape, multi-capsule posed body proxies, swept+endpoint fixed 120 Hz substeps. Standard GLB may carry static/posed cloth or explicit offline cache, not this live solver.".into(),
        },
    })
}

/// Deterministic PBD cloth simulation of the coarse cloak fixture over a clip.
pub fn simulate_cloth(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    duration_s: f64,
    fps: f64,
    cfg: &ClothConfig,
) -> Result<ClothResult, String> {
    simulate_cloth_engine(
        pack,
        state,
        Some((clip, variant)),
        false,
        duration_s,
        fps,
        cfg,
        0,
    )
}

/// Looping clip simulation with optional pre-roll cycles; the returned frames
/// cover one cycle aligned to clip time 0..duration_s.
#[allow(clippy::too_many_arguments)]
pub fn simulate_cloth_looped(
    pack: &AssetPack,
    state: &CharacterState,
    clip: &AnimationClip,
    variant: &str,
    duration_s: f64,
    fps: f64,
    cfg: &ClothConfig,
    preroll_cycles: u32,
) -> Result<ClothResult, String> {
    simulate_cloth_engine(
        pack,
        state,
        Some((clip, variant)),
        false,
        duration_s,
        fps,
        cfg,
        preroll_cycles,
    )
}

/// Settle/drape the cloth on the current posed body (state.rig, or rest mode)
/// without requiring an animation clip.
pub fn simulate_cloth_static(
    pack: &AssetPack,
    state: &CharacterState,
    duration_s: f64,
    fps: f64,
    cfg: &ClothConfig,
) -> Result<ClothResult, String> {
    simulate_cloth_engine(pack, state, None, true, duration_s, fps, cfg, 0)
}

pub fn profiles_json() -> serde_json::Value {
    serde_json::json!({"schema_version": CLOTH_SCHEMA_VERSION, "profiles": profiles(), "vertices": CLOAK_VERTICES, "triangles": CLOAK_TRIANGLES})
}

pub fn cloth_part_position_at_static(
    pack: &AssetPack,
    state: &CharacterState,
    time_s: f64,
    clip: &AnimationClip,
    variant: &str,
) -> Result<Vec<f32>, String> {
    let mut st = state.clone();
    let pose = clip.sample_pose(variant, time_s)?;
    st.rig = Some(pose.to_value());
    let ev = evaluate(pack, &st)?;
    Ok(ev
        .modular_parts
        .iter()
        .find(|p| p.id == "knee_cloak")
        .map(|p| p.positions.clone())
        .unwrap_or_default())
}

pub fn summary_map(r: &ClothResult) -> BTreeMap<String, serde_json::Value> {
    let mut m = BTreeMap::new();
    m.insert("frames".into(), serde_json::json!(r.frames.len()));
    m.insert(
        "diagnostics".into(),
        serde_json::to_value(&r.diagnostics).unwrap_or_default(),
    );
    m
}
