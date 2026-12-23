//! Deterministic mesh diagnostics used by recipes, API responses and tests.
use crate::math::*;
use crate::mesh::RenderMesh;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Default)]
pub struct MeshDiagnostics {
    pub name: String,
    pub triangles: usize,
    pub vertices: usize,
    pub bounds_mm: Option<[f64; 6]>,
    pub surface_area_mm2: f64,
    pub degenerate_triangles: usize,
    pub min_triangle_area_mm2: f64,
    pub face_normal_agreement_fraction: f64,
    pub normal_unit_max_error: f64,
    pub normal_nonfinite: usize,
    pub position_nonfinite: usize,
    pub logical_positions: usize,
    pub seam_duplicate_vertices: usize,
    pub boundary_edges: usize,
    pub nonmanifold_edges: usize,
    pub winding_conflicts: usize,
    pub connected_components: usize,
    pub component_sizes: Vec<usize>,
    pub uv_nonfinite: usize,
    pub uv_min: Option<[f64; 2]>,
    pub uv_max: Option<[f64; 2]>,
    pub uv_zero_area_triangles: usize,
    pub uv_positive_fraction: f64,
    pub warnings: Vec<String>,
}

fn weld_key(p: Vec3) -> (i64, i64, i64) {
    (
        (p[0] * 100.0).round_ties_even() as i64,
        (p[1] * 100.0).round_ties_even() as i64,
        (p[2] * 100.0).round_ties_even() as i64,
    )
}

pub fn diagnose_mesh(mesh: &RenderMesh) -> MeshDiagnostics {
    let mut diag = MeshDiagnostics {
        name: mesh.name.clone(),
        triangles: mesh.faces.len(),
        vertices: mesh.verts.len(),
        bounds_mm: mesh.bounds(),
        ..Default::default()
    };
    let pos_bad = mesh
        .verts
        .iter()
        .filter(|p| !p.iter().all(|v| v.is_finite()))
        .count();
    let nrm_bad = mesh
        .normals
        .iter()
        .filter(|n| !n.iter().all(|v| v.is_finite()))
        .count();
    diag.position_nonfinite = pos_bad;
    diag.normal_nonfinite = nrm_bad;
    if mesh.faces.is_empty() || mesh.verts.is_empty() {
        return diag;
    }
    let mut key_to_w: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut wl = Vec::with_capacity(mesh.verts.len());
    for p in &mesh.verts {
        let key = weld_key(*p);
        let next = key_to_w.len() as u32;
        let id = *key_to_w.entry(key).or_insert(next);
        wl.push(id);
    }
    diag.logical_positions = key_to_w.len();
    diag.seam_duplicate_vertices = mesh.verts.len().saturating_sub(diag.logical_positions);

    let mut areas = Vec::with_capacity(mesh.faces.len());
    let mut normal_dot_sum = 0.0;
    let mut normal_dot_count = 0usize;
    for f in &mesh.faces {
        let (a, b, c) = (
            mesh.verts[f[0] as usize],
            mesh.verts[f[1] as usize],
            mesh.verts[f[2] as usize],
        );
        let cr = cross(sub(b, a), sub(c, a));
        let area = len(cr) * 0.5;
        areas.push(area);
        if area < 1e-7 {
            diag.degenerate_triangles += 1;
        }
        diag.surface_area_mm2 += area;
        if len(cr) > 1e-12 {
            let fnorm = mul(cr, 1.0 / len(cr));
            let vn = add(
                add(mesh.normals[f[0] as usize], mesh.normals[f[1] as usize]),
                mesh.normals[f[2] as usize],
            );
            if len(vn) > 1e-12 {
                normal_dot_sum += dot(fnorm, unit(vn));
                normal_dot_count += 1;
            }
        }
    }
    diag.min_triangle_area_mm2 = areas.iter().copied().fold(f64::INFINITY, f64::min);
    if areas.is_empty() {
        diag.min_triangle_area_mm2 = 0.0;
    }
    diag.face_normal_agreement_fraction = if normal_dot_count > 0 {
        normal_dot_sum / normal_dot_count as f64
    } else {
        0.0
    };
    diag.normal_unit_max_error = mesh
        .normals
        .iter()
        .filter(|n| n.iter().all(|v| v.is_finite()))
        .map(|n| (len(*n) - 1.0).abs())
        .fold(0.0_f64, f64::max);

    let mut undirected: HashMap<(u32, u32), usize> = HashMap::new();
    let mut directed: HashMap<(u32, u32), usize> = HashMap::new();
    for f in &mesh.faces {
        let wf = [wl[f[0] as usize], wl[f[1] as usize], wl[f[2] as usize]];
        for (u, v) in [(wf[0], wf[1]), (wf[1], wf[2]), (wf[2], wf[0])] {
            let key = if u < v { (u, v) } else { (v, u) };
            *undirected.entry(key).or_default() += 1;
            *directed.entry((u, v)).or_default() += 1;
        }
    }
    diag.boundary_edges = undirected.values().filter(|&&n| n == 1).count();
    diag.nonmanifold_edges = undirected.values().filter(|&&n| n > 2).count();
    diag.winding_conflicts = directed.values().filter(|&&n| n > 1).count();

    // Union-find connected components over welded logical vertices.
    let n = key_to_w.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for f in &mesh.faces {
        let wf = [
            wl[f[0] as usize] as usize,
            wl[f[1] as usize] as usize,
            wl[f[2] as usize] as usize,
        ];
        for (u, v) in [(wf[0], wf[1]), (wf[1], wf[2])] {
            let ru = find(&mut parent, u);
            let rv = find(&mut parent, v);
            if ru != rv {
                parent[rv] = ru;
            }
        }
    }
    let mut comps: HashMap<usize, usize> = HashMap::new();
    for v in 0..n {
        let r = find(&mut parent, v);
        *comps.entry(r).or_default() += 1;
    }
    diag.connected_components = comps.len();
    let mut sizes: Vec<usize> = comps.into_values().collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.truncate(10);
    diag.component_sizes = sizes;

    let uv_bad = mesh
        .uvs
        .iter()
        .filter(|uv| !uv[0].is_finite() || !uv[1].is_finite())
        .count();
    diag.uv_nonfinite = uv_bad;
    if uv_bad == 0 && !mesh.uvs.is_empty() {
        let mut mn = [f64::INFINITY; 2];
        let mut mx = [f64::NEG_INFINITY; 2];
        for uv in &mesh.uvs {
            for k in 0..2 {
                mn[k] = mn[k].min(uv[k]);
                mx[k] = mx[k].max(uv[k]);
            }
        }
        diag.uv_min = Some(mn);
        diag.uv_max = Some(mx);
        let mut positive = 0usize;
        for f in &mesh.faces {
            let a = mesh.uvs[f[0] as usize];
            let b = mesh.uvs[f[1] as usize];
            let c = mesh.uvs[f[2] as usize];
            let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area2.abs() < 1e-12 {
                diag.uv_zero_area_triangles += 1;
            }
            if area2 > 0.0 {
                positive += 1;
            }
        }
        diag.uv_positive_fraction = positive as f64 / mesh.faces.len().max(1) as f64;
    }
    if diag.position_nonfinite > 0 {
        diag.warnings.push("non-finite positions".into());
    }
    if diag.normal_nonfinite > 0 {
        diag.warnings.push("non-finite normals".into());
    }
    if diag.degenerate_triangles > 0 {
        diag.warnings.push(format!(
            "{} degenerate triangles",
            diag.degenerate_triangles
        ));
    }
    if diag.nonmanifold_edges > 0 {
        diag.warnings
            .push(format!("{} nonmanifold edges", diag.nonmanifold_edges));
    }
    if diag.uv_nonfinite > 0 {
        diag.warnings.push("non-finite UVs".into());
    }
    if diag.uv_zero_area_triangles > 0 {
        diag.warnings.push(format!(
            "{} zero-area UV triangles",
            diag.uv_zero_area_triangles
        ));
    }
    if normal_dot_count > 0 && diag.face_normal_agreement_fraction < 0.5 {
        diag.warnings.push(format!(
            "vertex normals disagree with face winding (agreement {:.3})",
            diag.face_normal_agreement_fraction
        ));
    }
    diag
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct ValidationReport {
    pub ok: bool,
    pub status: String,
    pub materials: usize,
    pub components: usize,
    pub meshes: usize,
    pub total_triangles: usize,
    pub total_vertices: usize,
    pub bounds_mm: Option<[f64; 6]>,
    pub total_degenerate_triangles: usize,
    pub total_nonmanifold_edges: usize,
    pub total_boundary_edges: usize,
    pub total_winding_conflicts: usize,
    pub total_uv_zero_area_triangles: usize,
    pub total_nonfinite: usize,
    pub warnings: Vec<String>,
    pub per_mesh: Vec<MeshDiagnostics>,
    pub gates: serde_json::Value,
}

pub fn validate_generated(meshes: &[RenderMesh]) -> ValidationReport {
    let per_mesh: Vec<MeshDiagnostics> = meshes.iter().map(diagnose_mesh).collect();
    let mut bounds: Option<[f64; 6]> = None;
    for d in &per_mesh {
        if let Some(b) = d.bounds_mm {
            bounds = Some(match bounds {
                None => b,
                Some(cur) => [
                    cur[0].min(b[0]),
                    cur[1].min(b[1]),
                    cur[2].min(b[2]),
                    cur[3].max(b[3]),
                    cur[4].max(b[4]),
                    cur[5].max(b[5]),
                ],
            });
        }
    }
    let total_triangles = per_mesh.iter().map(|d| d.triangles).sum();
    let total_vertices = per_mesh.iter().map(|d| d.vertices).sum();
    let total_degenerate_triangles = per_mesh.iter().map(|d| d.degenerate_triangles).sum();
    let total_nonmanifold_edges = per_mesh.iter().map(|d| d.nonmanifold_edges).sum();
    let total_boundary_edges = per_mesh.iter().map(|d| d.boundary_edges).sum();
    let total_winding_conflicts = per_mesh.iter().map(|d| d.winding_conflicts).sum();
    let total_uv_zero_area_triangles = per_mesh.iter().map(|d| d.uv_zero_area_triangles).sum();
    let total_nonfinite: usize = per_mesh
        .iter()
        .map(|d| d.position_nonfinite + d.normal_nonfinite + d.uv_nonfinite)
        .sum();
    let mut warnings = Vec::new();
    for d in &per_mesh {
        for w in &d.warnings {
            warnings.push(format!("{}: {w}", d.name));
        }
    }
    if per_mesh.is_empty() {
        warnings.push("no meshes generated".into());
    }
    let ok = total_triangles > 0
        && total_nonfinite == 0
        && total_degenerate_triangles == 0
        && total_nonmanifold_edges == 0;
    ValidationReport {
        ok,
        status: "experimental".into(),
        materials: 0,
        components: 0,
        meshes: per_mesh.len(),
        total_triangles,
        total_vertices,
        bounds_mm: bounds,
        total_degenerate_triangles,
        total_nonmanifold_edges,
        total_boundary_edges,
        total_winding_conflicts,
        total_uv_zero_area_triangles,
        total_nonfinite,
        warnings,
        per_mesh,
        gates: serde_json::json!({
            "experimental": true,
            "fit_validated": false,
            "binding_validated": false,
            "animation_validated": false,
            "optimization_validated": false,
            "owner_visual_acceptance": false,
            "note": "Generated assets remain experimental until MEC fitting/masking/binding, animation, optimization and owner visual acceptance gates pass."
        }),
    }
}
