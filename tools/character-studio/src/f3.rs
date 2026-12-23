//! F3 posed-geometry diagnostics and bounded pre-skin corrective morphs.
use crate::assets::{AssetPack, RenderMesh};
use crate::diagnostics::{DeformationDiagnostics, analyze_deformation};
use crate::morph::Evaluation;
use crate::parts::PartEvaluation;
use crate::preset::CharacterState;
use crate::rig::{FittedRig, RigSolve};
use glam::{DMat3, DQuat, DVec3};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const F3_SCHEMA_VERSION: u32 = 1;
pub const BLOUSE_CORRECTION_PROFILE: &str = "blouse.fit.v1";
pub const CONTACT_EPSILON_M: f64 = 0.0005;

#[derive(Clone, Debug, Serialize)]
pub struct PartDeformationDiagnostics {
    pub part_id: String,
    pub triangle_count: usize,
    pub degenerate_triangles: usize,
    pub severe_compression_triangles: usize,
    pub local_flipped_triangles: usize,
    pub boundary_edges: usize,
    pub boundary_length_m: f64,
    pub min_area_ratio: f64,
    pub max_area_ratio: f64,
    pub self_intersection_pairs: usize,
    pub correction: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyPartContact {
    pub part_id: String,
    pub sample_count: usize,
    pub penetration_samples: usize,
    pub max_depth_m: f64,
    pub ambiguous: usize,
    pub intended: bool,
    pub region: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartPairIntersection {
    pub a: String,
    pub b: String,
    pub intersecting_pairs: usize,
    pub contact_kind: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PhaseF3Report {
    pub schema_version: u32,
    pub body_deformation: Option<DeformationDiagnostics>,
    pub body_part_contacts: Vec<BodyPartContact>,
    pub part_pair_intersections: Vec<PartPairIntersection>,
    pub equipment: Vec<serde_json::Value>,
    pub parts: Vec<PartDeformationDiagnostics>,
    pub thresholds: F3Thresholds,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct F3Thresholds {
    pub contact_epsilon_m: f64,
    pub cell_m: f64,
    pub compression_ratio_below: f64,
    pub stretch_ratio_above: f64,
    pub open_mesh_signed_check: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct CorrectiveReport {
    pub profile: &'static str,
    pub stage: &'static str,
    pub driver_joints: Vec<String>,
    pub max_displacement_m: f64,
    pub corrected_vertices: usize,
    pub rest_clearance_vertices: usize,
    pub pose_corrective_vertices: usize,
    pub export_semantics: &'static str,
}

const CELL: f64 = 0.045;

fn v3(a: [f32; 3]) -> DVec3 {
    DVec3::new(a[0] as f64, a[1] as f64, a[2] as f64)
}

fn tri_tri_intersect(a: DVec3, b: DVec3, c: DVec3, d: DVec3, e: DVec3, f: DVec3) -> bool {
    let n1 = (b - a).cross(c - a);
    let n2 = (e - d).cross(f - d);
    if n1.length_squared() < 1e-24 || n2.length_squared() < 1e-24 {
        return false;
    }
    let test = |p: DVec3, q: DVec3, r: DVec3, s: DVec3, t: DVec3| {
        let n = (q - p).cross(r - p);
        if n.length_squared() < 1e-24 {
            return false;
        }
        let e1 = q - p;
        let e2 = r - p;
        let v = t - s;
        let h = v.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            return false;
        }
        let inv = 1.0 / det;
        let su = s - p;
        let uu = inv * su.dot(h);
        if !(-1e-9..=1.0 + 1e-9).contains(&uu) {
            return false;
        }
        let qv = su.cross(e1);
        let vv = inv * v.dot(qv);
        if vv < -1e-9 || uu + vv > 1.0 + 1e-9 {
            return false;
        }
        let tt = inv * e2.dot(qv);
        (-1e-9..=1.0 + 1e-9).contains(&tt)
    };
    test(a, b, c, d, e)
        || test(a, b, c, e, f)
        || test(a, b, c, f, d)
        || test(d, e, f, a, b)
        || test(d, e, f, b, c)
        || test(d, e, f, c, a)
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

fn part_triangles(eval: &PartEvaluation, mesh: &crate::parts::PartMesh) -> Vec<[DVec3; 3]> {
    let at = |r: u32| {
        v3([
            eval.positions[r as usize * 3],
            eval.positions[r as usize * 3 + 1],
            eval.positions[r as usize * 3 + 2],
        ])
    };
    mesh.indices
        .chunks_exact(3)
        .filter_map(|c| {
            let t = [at(c[0]), at(c[1]), at(c[2])];
            ((t[1] - t[0]).cross(t[2] - t[0]).length_squared() > 1e-24).then_some(t)
        })
        .collect()
}

fn boundary_stats(mesh: &crate::parts::PartMesh, pts: &[DVec3]) -> (usize, f64) {
    let mut edges = HashMap::<(u32, u32), (usize, f64)>::new();
    for &[a, b, c] in &mesh.triangle_vertices {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            let len = pts[u as usize].distance(pts[v as usize]);
            let e = edges.entry(key).or_insert((0, 0.));
            e.0 += 1;
            e.1 = len;
        }
    }
    let mut count = 0;
    let mut length = 0.;
    for (n, len) in edges.values() {
        if *n == 1 {
            count += 1;
            length += *len;
        }
    }
    (count, length)
}

fn count_self_intersections(tris: &[[DVec3; 3]]) -> usize {
    let mut grid = HashMap::<(i32, i32, i32), Vec<usize>>::new();
    for (i, t) in tris.iter().enumerate() {
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        for x in (lo.x / CELL).floor() as i32..=(hi.x / CELL).floor() as i32 {
            for y in (lo.y / CELL).floor() as i32..=(hi.y / CELL).floor() as i32 {
                for z in (lo.z / CELL).floor() as i32..=(hi.z / CELL).floor() as i32 {
                    grid.entry((x, y, z)).or_default().push(i);
                }
            }
        }
    }
    let mut checked = HashSet::<(usize, usize)>::new();
    let mut count = 0;
    for list in grid.values() {
        for i in 0..list.len() {
            for j in i + 1..list.len() {
                let (a, b) = if list[i] < list[j] {
                    (list[i], list[j])
                } else {
                    (list[j], list[i])
                };
                if !checked.insert((a, b)) {
                    continue;
                }
                if tri_tri_intersect(
                    tris[a][0], tris[a][1], tris[a][2], tris[b][0], tris[b][1], tris[b][2],
                ) {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Analyze the actual posed body, garment and equipment meshes. This runs on
/// demand (API/editor diagnostics) rather than in the render loop.
pub fn diagnose(pack: &AssetPack, state: &CharacterState, eval: &Evaluation) -> PhaseF3Report {
    let base = eval.pre_rig_positions.as_deref().unwrap_or(&eval.positions);
    let fitted = pack.rig.fit(base).ok();
    let solve = fitted.as_ref().and_then(|f| {
        state
            .rig
            .as_ref()
            .and_then(|r| pack.rig.parse_state(r).ok())
            .and_then(|mut rs| {
                let _ =
                    crate::equipment::apply_grip_pose(pack, state, &mut rs, Some(f), Some(base));
                pack.rig.solve_pose(f, &rs).ok()
            })
    });
    let mut notes = vec![
        "Body-to-part distances are nearest-triangle signed checks using posed body normals; open part meshes use sided samples, not a global inside classification.".into(),
        "Hair/equipment intentional overlaps and sub-0.5 mm contact are reported separately from unintended penetration.".into(),
    ];
    let body_deformation = if let (Some(f), Some(s)) = (&fitted, &solve) {
        analyze_deformation(pack, f, s, base, &eval.positions).ok()
    } else {
        None
    };

    let body_group = pack.groups.iter().position(|g| g == "body");
    let mut body_tris: Vec<[DVec3; 3]> = Vec::new();
    let mut body_normals: Vec<[DVec3; 3]> = Vec::new();
    for tri in &pack.render.triangle_sources {
        if body_group.is_some_and(|g| g != tri.group_id as usize) {
            continue;
        }
        let ids = tri.corners.map(|c| c.vertex as usize);
        let [a, b, c] = ids.map(|i| {
            v3([
                eval.positions[i * 3],
                eval.positions[i * 3 + 1],
                eval.positions[i * 3 + 2],
            ])
        });
        if (b - a).cross(c - a).length_squared() < 1e-24 {
            continue;
        }
        let ns = ids.map(|i| {
            DVec3::new(
                eval.normals[i * 3] as f64,
                eval.normals[i * 3 + 1] as f64,
                eval.normals[i * 3 + 2] as f64,
            )
        });
        body_tris.push([a, b, c]);
        body_normals.push(ns);
    }
    let mut grid = HashMap::<(i32, i32, i32), Vec<usize>>::new();
    for (i, t) in body_tris.iter().enumerate() {
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        for x in (lo.x / CELL).floor() as i32..=(hi.x / CELL).floor() as i32 {
            for y in (lo.y / CELL).floor() as i32..=(hi.y / CELL).floor() as i32 {
                for z in (lo.z / CELL).floor() as i32..=(hi.z / CELL).floor() as i32 {
                    grid.entry((x, y, z)).or_default().push(i);
                }
            }
        }
    }
    let mut body_part_contacts = Vec::new();
    let mut parts_diag = Vec::new();
    let mut pair_tris = Vec::<(String, Vec<[DVec3; 3]>)>::new();
    for asset in &pack.parts.parts {
        let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
            continue;
        };
        if !inst.visible {
            continue;
        }
        let Some(pe) = eval.modular_parts.iter().find(|p| p.id == asset.part_id) else {
            continue;
        };
        let tris = part_triangles(pe, &asset.mesh);
        let pts: Vec<DVec3> = pe
            .positions
            .chunks_exact(3)
            .map(|c| DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64))
            .collect();
        let (boundary_edges, boundary_length) = boundary_stats(&asset.mesh, &pts);
        // deformation against rest fitted positions
        let mut min_ratio = f64::INFINITY;
        let mut max_ratio: f64 = 0.;
        let mut degenerate = 0;
        let mut compression = 0;
        let mut flipped = 0;
        let rest = asset
            .rest_positions(&inst, base, fitted.as_ref())
            .unwrap_or_else(|_| vec![[0.; 3]; asset.mesh.vertex_count]);
        let mut posed_canon = vec![DVec3::ZERO; asset.mesh.vertex_count];
        for (r, &c) in asset.mesh.render_to_vertex.iter().enumerate() {
            posed_canon[c as usize] = DVec3::new(
                pe.positions[r * 3] as f64,
                pe.positions[r * 3 + 1] as f64,
                pe.positions[r * 3 + 2] as f64,
            );
        }
        let rest_at = |u: u32| v3(rest[u as usize]);
        let pos_at = |u: u32| posed_canon[u as usize];
        let skin_q = |vi: u32| -> DQuat {
            let Some(s) = solve.as_ref() else {
                return DQuat::IDENTITY;
            };
            let Some(f) = fitted.as_ref() else {
                return DQuat::IDENTITY;
            };
            let mut sum = glam::DVec4::ZERO;
            let mut ref_q: Option<DQuat> = None;
            for &(j, w) in &asset.weights[vi as usize] {
                let m = s.posed_world[j as usize] * f.joints[j as usize].bind_world.inverse();
                let r = DMat3::from_cols(
                    m.x_axis.truncate().normalize_or_zero(),
                    m.y_axis.truncate().normalize_or_zero(),
                    m.z_axis.truncate().normalize_or_zero(),
                );
                let mut jq = DQuat::from_mat3(&r).normalize();
                if let Some(rq) = ref_q {
                    if rq.dot(jq) < 0. {
                        jq = -jq;
                    }
                } else {
                    ref_q = Some(jq);
                }
                sum += glam::DVec4::new(jq.x, jq.y, jq.z, jq.w) * w as f64;
            }
            let q = DQuat::from_xyzw(sum.x, sum.y, sum.z, sum.w);
            if q.length_squared() < 1e-12 {
                DQuat::IDENTITY
            } else {
                q.normalize()
            }
        };
        for f in asset.mesh.triangle_vertices.iter() {
            let [a, b, c] = *f;
            let rn = (rest_at(b) - rest_at(a)).cross(rest_at(c) - rest_at(a));
            let pn = (pos_at(b) - pos_at(a)).cross(pos_at(c) - pos_at(a));
            if rn.length_squared() < 1e-24 {
                continue;
            }
            if pn.length_squared() < 1e-24 {
                degenerate += 1;
                continue;
            }
            let ratio = pn.length() / rn.length();
            min_ratio = min_ratio.min(ratio);
            max_ratio = max_ratio.max(ratio);
            if ratio < 0.10 {
                compression += 1;
            }
            let qa = skin_q(a);
            let qb = skin_q(b);
            let qc = skin_q(c);
            let mut q = DQuat::from_xyzw(
                (qa.x + qb.x + qc.x) / 3.0,
                (qa.y + qb.y + qc.y) / 3.0,
                (qa.z + qb.z + qc.z) / 3.0,
                (qa.w + qb.w + qc.w) / 3.0,
            );
            if q.length_squared() < 1e-12 {
                q = DQuat::IDENTITY;
            } else {
                q = q.normalize();
            }
            if (q * rn.normalize()).dot(pn.normalize()) < 0. {
                flipped += 1;
            }
        }
        let self_inter = count_self_intersections(&tris);
        parts_diag.push(PartDeformationDiagnostics {
            part_id: asset.part_id.clone(),
            triangle_count: asset.mesh.triangle_count,
            degenerate_triangles: degenerate,
            severe_compression_triangles: compression,
            local_flipped_triangles: flipped,
            boundary_edges,
            boundary_length_m: boundary_length,
            min_area_ratio: if min_ratio.is_finite() { min_ratio } else { 0. },
            max_area_ratio: max_ratio,
            self_intersection_pairs: self_inter,
            correction: if asset.part_id == "cc0_elegant_blouse" && inst.corrections {
                Some(BLOUSE_CORRECTION_PROFILE)
            } else {
                None
            },
        });
        // body-part signed nearest samples on vertices and triangle centroids
        let intended = asset
            .attachment
            .as_ref()
            .and_then(|a| a.equipment.as_ref())
            .is_some_and(|c| c.intended_contact);
        let mut samples = 0usize;
        let mut penetrating = 0usize;
        let mut ambiguous = 0usize;
        let mut max_depth = 0.0_f64;
        let mut sample_pts: Vec<DVec3> = pts.clone();
        for t in &tris {
            sample_pts.push((t[0] + t[1] + t[2]) / 3.0);
        }
        for p in sample_pts {
            let cell = (
                (p.x / CELL).floor() as i32,
                (p.y / CELL).floor() as i32,
                (p.z / CELL).floor() as i32,
            );
            let mut best = f64::INFINITY;
            let mut best_tri = None;
            for dx in -2..=2 {
                for dy in -2..=2 {
                    for dz in -2..=2 {
                        if let Some(list) = grid.get(&(cell.0 + dx, cell.1 + dy, cell.2 + dz)) {
                            for &ti in list {
                                let t = body_tris[ti];
                                let (q, _) = nearest_on_triangle(p, t[0], t[1], t[2]);
                                let d = p.distance_squared(q);
                                if d < best {
                                    best = d;
                                    best_tri = Some(ti);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(ti) = best_tri {
                let t = body_tris[ti];
                let (q, bary) = nearest_on_triangle(p, t[0], t[1], t[2]);
                let dist = p.distance(q);
                let ns = body_normals[ti];
                let mut n = ns[0] * bary[0] + ns[1] * bary[1] + ns[2] * bary[2];
                let gn = (t[1] - t[0]).cross(t[2] - t[0]);
                if gn.length_squared() < 1e-24 || n.length_squared() < 1e-12 {
                    ambiguous += 1;
                    continue;
                }
                if n.dot(gn) < 0. {
                    n = -n;
                }
                n = n.normalize();
                let signed = (p - q).dot(n);
                samples += 1;
                if signed < -CONTACT_EPSILON_M && dist < 0.18 {
                    penetrating += 1;
                    max_depth = max_depth.max(-signed);
                } else if dist > 0.18 {
                    samples -= 1;
                }
            }
        }
        if penetrating > 0 || !tris.is_empty() {
            let side = if pts.iter().map(|p| p.x).sum::<f64>() / pts.len().max(1) as f64 * 2.0 > 0.
            {
                "right"
            } else {
                "left"
            };
            let region = if asset.part_id.contains("hair") || asset.part_id == "short_swept" {
                "head"
            } else if asset.slots.iter().any(|s| s == "wrist.R") {
                "forearm"
            } else if asset.slots.iter().any(|s| s == "waist") {
                "hip"
            } else {
                side
            };
            body_part_contacts.push(BodyPartContact {
                part_id: asset.part_id.clone(),
                sample_count: samples,
                penetration_samples: penetrating,
                max_depth_m: max_depth,
                ambiguous,
                intended,
                region: region.into(),
            });
        }
        pair_tris.push((asset.part_id.clone(), tris));
    }
    let mut equipment_reports = Vec::new();
    if let (Some(f), Some(s)) = (&fitted, &solve) {
        for asset in &pack.parts.parts {
            let Ok(inst) = pack.parts.instance_from_state(asset, &state.parts) else {
                continue;
            };
            if !inst.visible {
                continue;
            }
            let Some(att) = asset.attachment.as_ref() else {
                continue;
            };
            let Some(contract) = att.equipment.as_ref() else {
                continue;
            };
            let mode = inst
                .attachment_mode
                .clone()
                .unwrap_or_else(|| contract.default_attachment_type.clone());
            let Some(frame_bind) = att.item_frame_with(
                f,
                Some(base),
                crate::attachments::ItemPlacement {
                    mode: Some(&mode),
                    adjustment: inst.adjustment,
                    pivot_m: inst.pivot_m,
                    seat_offset_m: inst.grip_parameters.handle_seat_offset_m,
                    params: Some(&inst.attachment_params),
                },
            ) else {
                continue;
            };
            let support_idx = att.support_joint_index(f, Some(&mode));
            let skin = s.posed_world[support_idx] * f.joints[support_idx].bind_world.inverse();
            let frame_world = skin * frame_bind;
            let anchor_world =
                frame_world.transform_point3(DVec3::from_array(contract.grip_anchor_m));
            let r3 = DMat3::from_cols(
                frame_world.x_axis.truncate(),
                frame_world.y_axis.truncate(),
                frame_world.z_axis.truncate(),
            );
            let axis = (r3 * DVec3::from_array(contract.grip_axes[1])).normalize_or_zero();
            let half = contract.handle_length_m * 0.5;
            let mut tip_distances: Vec<(String, f64)> = Vec::new();
            if let Some(fp) = &contract.finger_pose {
                let mut seen = std::collections::BTreeSet::new();
                for name in fp.joint_rotations_deg.keys() {
                    if !name.ends_with('3') {
                        continue;
                    }
                    let leaf = name.trim_end_matches('3').to_string() + "4";
                    if !seen.insert(leaf.clone()) {
                        continue;
                    }
                    if let Some(i) = f.joints.iter().position(|j| j.name == leaf) {
                        let skin_i = s.posed_world[i] * f.joints[i].bind_world.inverse();
                        let p = skin_i.transform_point3(f.joints[i].bind_head);
                        let delta = p - anchor_world;
                        let along = delta.dot(axis).clamp(-half, half);
                        let closest = anchor_world + axis * along;
                        tip_distances.push((leaf, p.distance(closest)));
                    }
                }
            }
            let max_tip = tip_distances
                .iter()
                .map(|(_, d)| *d)
                .fold(0.0_f64, f64::max);
            let min_tip = tip_distances
                .iter()
                .map(|(_, d)| *d)
                .fold(f64::INFINITY, f64::min);
            let weapon = contract.semantic == "weapon_grip";
            let mut grip_mesh_contact = serde_json::Value::Null;
            if weapon {
                let hand_name = contract
                    .finger_pose
                    .as_ref()
                    .map(|f| f.hand.as_str())
                    .unwrap_or("mixamorig:RightHand");
                let hand_joints: Vec<usize> = f
                    .joints
                    .iter()
                    .enumerate()
                    .filter(|(_, j)| j.name.starts_with(hand_name))
                    .map(|(i, _)| i)
                    .collect();
                let base = eval.pre_rig_positions.as_deref().unwrap_or(&eval.positions);
                let radius = contract.handle_radius_m;
                let mut region_counts: std::collections::BTreeMap<
                    String,
                    (usize, usize, usize, f64),
                > = std::collections::BTreeMap::new();
                let mut hand_vertex_weight = vec![0.0_f64; pack.rig.weights.len()];
                for (vi, ws) in pack.rig.weights.iter().enumerate() {
                    let hw: f64 = ws
                        .iter()
                        .filter(|(j, _)| hand_joints.contains(&(*j as usize)))
                        .map(|(_, w)| *w as f64)
                        .sum();
                    hand_vertex_weight[vi] = hw;
                    if hw < 0.5 {
                        continue;
                    }
                    let p = DVec3::new(
                        eval.positions[vi * 3] as f64,
                        eval.positions[vi * 3 + 1] as f64,
                        eval.positions[vi * 3 + 2] as f64,
                    );
                    let along = (p - anchor_world).dot(axis).clamp(-half, half);
                    let q = anchor_world + axis * along;
                    let d = p.distance(q);
                    let dominant = ws
                        .iter()
                        .filter(|(j, _)| hand_joints.contains(&(*j as usize)))
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(j, _)| f.joints[*j as usize].name.as_str())
                        .unwrap_or("");
                    let region = if dominant.contains("Thumb") {
                        "thumb"
                    } else if dominant.contains("Index")
                        || dominant.contains("Middle")
                        || dominant.contains("Ring")
                        || dominant.contains("Pinky")
                    {
                        "digits"
                    } else {
                        "palm"
                    };
                    let entry = region_counts.entry(region.into()).or_insert((0, 0, 0, 0.0));
                    entry.0 += 1;
                    if d < radius {
                        entry.1 += 1;
                        entry.3 = entry.3.max(radius - d);
                    }
                    if d <= radius + 0.004 {
                        entry.2 += 1;
                    }
                }
                // Local hand mesh fold/compression: body triangles whose three
                // vertices are predominantly hand/finger weighted.
                let mut local_tri_count = 0usize;
                let mut compressed = 0usize;
                let mut min_edge_ratio = f64::INFINITY;
                let mut max_edge_ratio = 0.0_f64;
                let body_group = pack.groups.iter().position(|g| g == "body");
                let at_rest = |i: usize| -> DVec3 {
                    DVec3::new(
                        base[i * 3] as f64,
                        base[i * 3 + 1] as f64,
                        base[i * 3 + 2] as f64,
                    )
                };
                let at_pose = |i: usize| -> DVec3 {
                    DVec3::new(
                        eval.positions[i * 3] as f64,
                        eval.positions[i * 3 + 1] as f64,
                        eval.positions[i * 3 + 2] as f64,
                    )
                };
                for tri in &pack.render.triangle_sources {
                    if body_group.is_some_and(|g| g != tri.group_id as usize) {
                        continue;
                    }
                    let ids = tri.corners.map(|c| c.vertex as usize);
                    if !ids.iter().all(|i| hand_vertex_weight[*i] >= 0.5) {
                        continue;
                    }
                    let edges = [(0, 1), (1, 2), (2, 0)];
                    let mut tri_min = f64::INFINITY;
                    let mut tri_max = 0.0_f64;
                    let mut valid = true;
                    for (a, b) in edges {
                        let lr = at_rest(ids[a]).distance(at_rest(ids[b]));
                        let lp = at_pose(ids[a]).distance(at_pose(ids[b]));
                        if lr < 1e-6 {
                            valid = false;
                            break;
                        }
                        let ratio = lp / lr;
                        tri_min = tri_min.min(ratio);
                        tri_max = tri_max.max(ratio);
                    }
                    if !valid {
                        continue;
                    }
                    local_tri_count += 1;
                    min_edge_ratio = min_edge_ratio.min(tri_min);
                    max_edge_ratio = max_edge_ratio.max(tri_max);
                    if tri_min < 0.25 || tri_max > 4.0 {
                        compressed += 1;
                    }
                }
                let region_json: serde_json::Map<String, serde_json::Value> = region_counts
                    .into_iter()
                    .map(|(k, (n, pen, contact, depth))| {
                        (
                            k,
                            serde_json::json!({
                                "vertices": n,
                                "penetrating_vertices": pen,
                                "contact_vertices": contact,
                                "max_penetration_m": depth,
                            }),
                        )
                    })
                    .collect();
                grip_mesh_contact = serde_json::json!({
                    "method": "posed body hand/finger vertices vs finite handle cylinder; local hand triangle edge ratios",
                    "handle_radius_m": radius,
                    "regions": region_json,
                    "hand_triangles": local_tri_count,
                    "compressed_or_folded_triangles": compressed,
                    "min_edge_ratio": if min_edge_ratio.is_finite() { min_edge_ratio } else { 0.0 },
                    "max_edge_ratio": max_edge_ratio,
                    "grip_report": eval.grip_pose,
                });
            }
            let support_joint = contract
                .modes
                .get(&mode)
                .map(|m| m.joint.clone())
                .unwrap_or_else(|| f.joints[att.parent_index].name.clone());
            let arm_dist = f
                .joints
                .iter()
                .position(|j| j.name == support_joint)
                .map(|i| {
                    let j = &f.joints[i];
                    let posed = s.posed_world[i];
                    let head = posed.w_axis.truncate();
                    let local_tail = j.bind_world.inverse().transform_point3(j.bind_tail);
                    let tail = posed.transform_point3(local_tail);
                    let ja = (tail - head).normalize_or_zero();
                    let d = anchor_world - head;
                    let along = d.dot(ja).clamp(0.0, head.distance(tail));
                    anchor_world.distance(head + ja * along)
                });
            equipment_reports.push(serde_json::json!({
                "part_id": asset.part_id, "semantic": contract.semantic,
                "attachment_mode": mode, "allowed_modes": contract.attachment_types,
                "support_joint": support_joint,
                "support_offset_m": inst.attachment_params.mode_offsets.get(&mode).map(|o| o.offset_m).unwrap_or([0.;3]),
                "support_rotation_deg": inst.attachment_params.mode_offsets.get(&mode).map(|o| o.rotation_deg).unwrap_or([0.;3]),
                "grip_mode": inst.grip_mode.as_str(),
                "manual_joints": inst.grip_manual_pose.joint_rotations_deg.keys().cloned().collect::<Vec<_>>(),
                "finger_closure": inst.finger_closure,
                "handle_length_m": contract.handle_length_m, "handle_radius_m": contract.handle_radius_m,
                "fingertip_handle_distance_min_m": if min_tip.is_finite(){min_tip}else{0.},
                "fingertip_handle_distance_max_m": max_tip,
                "arm_anchor_distance_m": arm_dist,
                "within_handle_zone": if weapon { !tip_distances.is_empty() && max_tip <= contract.handle_radius_m + 0.04 } else { arm_dist.is_some_and(|d| d <= 0.16) },
                "fit_restrictions": contract.fit_restrictions,
                "pivot_m": inst.pivot_m,
                "grip_mesh_contact": grip_mesh_contact,
            }));
        }
    }
    // Part-to-part triangle intersection counts (only overlapping bounds).
    let mut part_pair_intersections = Vec::new();
    for i in 0..pair_tris.len() {
        for j in i + 1..pair_tris.len() {
            let (a_id, a) = &pair_tris[i];
            let (b_id, b) = &pair_tris[j];
            let mut count = 0usize;
            for ta in a {
                let lo_a = ta[0].min(ta[1]).min(ta[2]);
                let hi_a = ta[0].max(ta[1]).max(ta[2]);
                for tb in b {
                    let lo_b = tb[0].min(tb[1]).min(tb[2]);
                    let hi_b = tb[0].max(tb[1]).max(tb[2]);
                    if lo_a.x > hi_b.x
                        || lo_b.x > hi_a.x
                        || lo_a.y > hi_b.y
                        || lo_b.y > hi_a.y
                        || lo_a.z > hi_b.z
                        || lo_b.z > hi_a.z
                    {
                        continue;
                    }
                    if tri_tri_intersect(ta[0], ta[1], ta[2], tb[0], tb[1], tb[2]) {
                        count += 1;
                    }
                }
            }
            if count > 0 {
                let a_equip = pack
                    .parts
                    .get(a_id)
                    .and_then(|p| p.attachment.as_ref())
                    .and_then(|a| a.equipment.as_ref())
                    .is_some();
                let b_equip = pack
                    .parts
                    .get(b_id)
                    .and_then(|p| p.attachment.as_ref())
                    .and_then(|a| a.equipment.as_ref())
                    .is_some();
                let kind = match (a_equip, b_equip) {
                    (true, true) => "equipment-equipment",
                    (true, false) | (false, true) => "equipment-clothing",
                    _ => "clothing-clothing",
                };
                part_pair_intersections.push(PartPairIntersection {
                    a: a_id.clone(),
                    b: b_id.clone(),
                    intersecting_pairs: count,
                    contact_kind: kind.into(),
                });
            }
        }
    }
    if body_deformation.is_none() {
        notes.push("No active rig solve; rest-pose body diagnostics only.".into());
    }
    PhaseF3Report {
        schema_version: F3_SCHEMA_VERSION,
        body_deformation,
        body_part_contacts,
        part_pair_intersections,
        equipment: equipment_reports,
        parts: parts_diag,
        thresholds: F3Thresholds {
            contact_epsilon_m: CONTACT_EPSILON_M,
            cell_m: CELL,
            compression_ratio_below: 0.10,
            stretch_ratio_above: 2.50,
            open_mesh_signed_check: "nearest posed body triangle with outward-interpolated normal; open-mesh samples are sided and ambiguous samples reported",
        },
        notes,
    }
}

/// F3 pre-skin corrective morph for the F1 blouse. First lifts vertices to a
/// bounded rest clearance against the morphed body; then adds local shoulder,
/// elbow and neck driven offsets. Applied once before ordinary LBS; exported
/// GLBs bake the resulting bind geometry and record the profile name.
pub fn apply_blouse_corrective(
    rest: &mut [[f32; 3]],
    weights: &[Vec<(u16, f32)>],
    fitted: Option<&FittedRig>,
    solve: Option<&RigSolve>,
    joints: &[String],
    body: Option<(&[f32], &RenderMesh)>,
) -> Result<Option<CorrectiveReport>, String> {
    const REST_CLEARANCE_M: f64 = 0.0025;
    const MAX_REST_LIFT_M: f64 = 0.014;
    let mut changed = 0usize;
    let mut max_d = 0.0_f64;
    let mut rest_changed = 0usize;
    // Deterministic spatial hash + nearest-triangle signed clearance. Cache
    // only the rest-space displacement vector by body/rest content hash; pose
    // corrections are always recomputed from the current solve.
    type RestCache = std::sync::OnceLock<std::sync::Mutex<Option<(u64, usize, Vec<[f32; 3]>)>>>;
    static REST_CACHE: RestCache = std::sync::OnceLock::new();
    if let Some((base_pos, mesh)) = body {
        let mut key: u64 = 0xcbf29ce484222325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                key ^= b as u64;
                key = key.wrapping_mul(0x100000001b3);
            }
        };
        for p in rest.iter().take(8).chain(rest.iter().rev().take(8)) {
            mix(&p[0].to_le_bytes());
            mix(&p[1].to_le_bytes());
            mix(&p[2].to_le_bytes());
        }
        for chunk in base_pos.chunks(3) {
            for &v in chunk {
                mix(&v.to_le_bytes());
            }
        }
        let cache = REST_CACHE.get_or_init(|| std::sync::Mutex::new(None));
        let mut guard = cache
            .lock()
            .map_err(|_| "blouse corrective cache poisoned".to_string())?;
        if let Some((_, _, cached)) = guard
            .as_ref()
            .filter(|(k, n, o)| *k == key && *n == rest.len() && o.len() == rest.len())
        {
            for (p, c) in rest.iter_mut().zip(cached.iter()) {
                let dx = c[0] as f64 - p[0] as f64;
                let dy = c[1] as f64 - p[1] as f64;
                let dz = c[2] as f64 - p[2] as f64;
                if dx.abs() + dy.abs() + dz.abs() > 1e-9 {
                    *p = *c;
                    changed += 1;
                    rest_changed += 1;
                    max_d = max_d.max((dx * dx + dy * dy + dz * dz).sqrt());
                }
            }
        } else {
            let cell = 0.05_f64;
            let at = |i: usize| {
                DVec3::new(
                    base_pos[i * 3] as f64,
                    base_pos[i * 3 + 1] as f64,
                    base_pos[i * 3 + 2] as f64,
                )
            };
            let mut tris: Vec<([DVec3; 3], DVec3)> = Vec::new();
            for tri in &mesh.triangle_sources {
                let ids = tri.corners.map(|c| c.vertex as usize);
                let [a, b, c] = ids.map(at);
                let n = (b - a).cross(c - a);
                if n.length_squared() < 1e-24 {
                    continue;
                }
                tris.push(([a, b, c], n.normalize()));
            }
            let mut grid = HashMap::<(i32, i32, i32), Vec<usize>>::new();
            for (ti, (t, _)) in tris.iter().enumerate() {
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
            // Bounded sleeve tuck under wrist armor: keep the shirt sleeve outside
            // the body but slim the forearm zone that sits inside the rigid bracer.
            // Applied before pose offsets; unmasked diagnostics still run on the
            // resulting cloth mesh.
            if let (Some(fitted), Some((base_pos, _mesh))) = (fitted, body) {
                for side in ["Left", "Right"] {
                    let Some(f_idx) = joints
                        .iter()
                        .position(|j| j == &format!("mixamorig:{side}ForeArm"))
                    else {
                        continue;
                    };
                    let Some(h_idx) = joints
                        .iter()
                        .position(|j| j == &format!("mixamorig:{side}Hand"))
                    else {
                        continue;
                    };
                    let fj = &fitted.joints[f_idx];
                    let axis = (fj.bind_tail - fj.bind_head).normalize_or_zero();
                    let length = (fj.bind_tail - fj.bind_head).length();
                    if axis.length_squared() < 0.5 || length < 0.05 {
                        continue;
                    }
                    // Body surface envelope along this forearm (10 mm bins).
                    const BINS: usize = 24;
                    let mut body_max = [0.0_f64; BINS];
                    for chunk in base_pos.chunks_exact(3) {
                        let p = DVec3::new(chunk[0] as f64, chunk[1] as f64, chunk[2] as f64);
                        let v = p - fj.bind_head;
                        let t = v.dot(axis) / length;
                        if !(-0.05..=1.15).contains(&t) {
                            continue;
                        }
                        let radial = v - axis * (v.dot(axis));
                        let r = radial.length();
                        if r > 0.065 {
                            continue;
                        }
                        let bin = (((t + 0.05) / 1.2).clamp(0.0, 0.9999) * BINS as f64) as usize;
                        body_max[bin] = body_max[bin].max(r);
                    }
                    // Fill sparse bins from nearest populated neighbours.
                    let mut envelope = body_max;
                    for (i, slot) in envelope.iter_mut().enumerate() {
                        if *slot > 0.0 {
                            continue;
                        }
                        let mut near = 0.0_f64;
                        for (j, r) in body_max.iter().enumerate() {
                            if *r > 0.0 && j.abs_diff(i) <= 2 {
                                near = near.max(*r);
                            }
                        }
                        if near > 0.0 {
                            *slot = near;
                        }
                    }
                    let body_radius = |t: f64| -> f64 {
                        let x = ((t + 0.05) / 1.2).clamp(0.0, 0.9999) * BINS as f64;
                        let i = x.floor() as usize;
                        let f = x - i as f64;
                        let a = envelope[i];
                        let b = envelope[(i + 1).min(BINS - 1)];
                        if a > 0.0 && b > 0.0 {
                            a * (1.0 - f) + b * f
                        } else if a > 0.0 {
                            a
                        } else if b > 0.0 {
                            b
                        } else {
                            0.0
                        }
                    };
                    for (vi, p) in rest.iter_mut().enumerate() {
                        let w = weights.get(vi).map(Vec::as_slice).unwrap_or(&[]);
                        let arm_w = w
                            .iter()
                            .filter(|(j, _)| *j as usize == f_idx || *j as usize == h_idx)
                            .map(|(_, wt)| *wt as f64)
                            .sum::<f64>();
                        if arm_w < 0.35 {
                            continue;
                        }
                        let q = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
                        let v = q - fj.bind_head;
                        let t = v.dot(axis) / length;
                        if !(0.40..=0.96).contains(&t) {
                            continue;
                        }
                        let br = body_radius(t);
                        if br <= 0.0 {
                            continue;
                        }
                        let target = br + 0.0015;
                        let along = v.dot(axis);
                        let radial = v - axis * along;
                        let r = radial.length();
                        if r <= target || r < 1e-9 {
                            continue;
                        }
                        let smooth = |a: f64, b: f64, x: f64| -> f64 {
                            let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
                            u * u * (3.0 - 2.0 * u)
                        };
                        let fade_in = smooth(0.41, 0.48, t);
                        let fade_out = 1.0 - smooth(0.89, 0.95, t);
                        let strength = fade_in * fade_out;
                        let new_r = r * (1.0 - strength) + target * strength;
                        let np = fj.bind_head + axis * along + radial * (new_r / r);
                        let delta = (np - q).length();
                        if delta > 1e-7 {
                            *p = [np.x as f32, np.y as f32, np.z as f32];
                            changed += 1;
                            rest_changed += 1;
                            max_d = max_d.max(delta);
                        }
                    }
                }
            }
            for p in rest.iter_mut() {
                let q = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
                let c = (
                    (q.x / cell).floor() as i32,
                    (q.y / cell).floor() as i32,
                    (q.z / cell).floor() as i32,
                );
                let mut best = f64::INFINITY;
                let mut best_idx = None;
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        for dz in -2..=2 {
                            if let Some(list) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                                for &ti in list {
                                    let t = tris[ti].0;
                                    let (closest, _) = nearest_on_triangle(q, t[0], t[1], t[2]);
                                    let d = q.distance_squared(closest);
                                    if d < best {
                                        best = d;
                                        best_idx = Some(ti);
                                    }
                                }
                            }
                        }
                    }
                }
                let Some(ti) = best_idx else {
                    continue;
                };
                let (t, n) = tris[ti];
                let (closest, _) = nearest_on_triangle(q, t[0], t[1], t[2]);
                let signed = (q - closest).dot(n);
                if signed < REST_CLEARANCE_M {
                    let lift = (REST_CLEARANCE_M - signed).clamp(0.0, MAX_REST_LIFT_M);
                    let np = q + n * lift;
                    *p = [np.x as f32, np.y as f32, np.z as f32];
                    changed += 1;
                    rest_changed += 1;
                    max_d = max_d.max(lift);
                }
            }
            *guard = Some((key, rest.len(), rest.to_vec()));
        }
    }
    let mut pose_changed = 0usize;
    if let (Some(fitted), Some(solve)) = (fitted, solve) {
        let angle = |name: &str| -> f64 {
            let Some(i) = joints.iter().position(|j| j == name) else {
                return 0.;
            };
            let q = solve.local_rotations[i];
            let w = q.w.abs().clamp(0.0, 1.0);
            2.0 * w.acos()
        };
        let shoulder = angle("mixamorig:LeftArm").max(angle("mixamorig:RightArm"));
        let elbow = angle("mixamorig:LeftForeArm").max(angle("mixamorig:RightForeArm"));
        let neck = angle("mixamorig:Neck").max(angle("mixamorig:Head"));
        if shoulder.max(elbow).max(neck) > 1e-4 {
            let zmax = rest.iter().map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max);
            for (vi, p) in rest.iter_mut().enumerate() {
                let w = weights.get(vi).map(Vec::as_slice).unwrap_or(&[]);
                let dominant = w
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|x| x.0 as usize)
                    .unwrap_or(0);
                if dominant >= fitted.joints.len() {
                    continue;
                }
                let joint = &fitted.joints[dominant];
                let mut delta = DVec3::ZERO;
                let is_arm = joint.name.contains("Arm")
                    || joint.name.contains("ForeArm")
                    || joint.name.contains("Hand");
                if is_arm {
                    let s = if joint.name.contains("Arm") {
                        shoulder
                    } else {
                        elbow
                    };
                    if s > 1e-4 {
                        let p3 = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
                        let axis = (joint.bind_tail - joint.bind_head).normalize_or_zero();
                        let radial = (p3
                            - (joint.bind_head + axis * (p3 - joint.bind_head).dot(axis)))
                        .normalize_or_zero();
                        delta += radial * (0.004 * (s * 0.5).sin()).min(0.0035);
                    }
                } else if p[2] > zmax - 0.055 && neck > 1e-4 {
                    let p3 = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
                    let radial = DVec3::new(p3.x, p3.y, 0.).normalize_or_zero();
                    delta += radial * (0.003 * (neck * 0.5).sin()).min(0.0025);
                }
                if delta.length() > 1e-7 {
                    *p = [
                        (p[0] as f64 + delta.x) as f32,
                        (p[1] as f64 + delta.y) as f32,
                        (p[2] as f64 + delta.z) as f32,
                    ];
                    changed += 1;
                    pose_changed += 1;
                    max_d = max_d.max(delta.length());
                }
            }
        }
    }
    if changed == 0 {
        return Ok(Some(CorrectiveReport {
            profile: BLOUSE_CORRECTION_PROFILE,
            stage: "pre_skin_bind_space",
            driver_joints: vec![
                "rest_clearance".into(),
                "shoulder".into(),
                "elbow".into(),
                "neck".into(),
            ],
            max_displacement_m: 0.,
            corrected_vertices: 0,
            rest_clearance_vertices: 0,
            pose_corrective_vertices: 0,
            export_semantics: "baked into exported bind geometry; never re-applied on load",
        }));
    }
    Ok(Some(CorrectiveReport {
        profile: BLOUSE_CORRECTION_PROFILE,
        stage: "pre_skin_bind_space",
        driver_joints: vec![
            "rest_clearance".into(),
            "shoulder".into(),
            "elbow".into(),
            "neck".into(),
        ],
        max_displacement_m: max_d,
        corrected_vertices: changed,
        rest_clearance_vertices: rest_changed,
        pose_corrective_vertices: pose_changed,
        export_semantics: "baked into exported bind geometry; never re-applied on load",
    }))
}
