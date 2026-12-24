//! Composable recipe execution: build independent components, decorations,
//! local/limb transforms, exact mirrors, validation and deterministic metadata.
use crate::body_surface::{BodySurfaceContext, BodySurfaceIndex, apply_fitting_pass};
use crate::deform::apply_deformations;
use crate::math::*;
use crate::measurements::{
    LimbShellConfig, Measurements, TorsoEnclosingConfig, TorsoShellConfig, limb_frame,
    limb_shell_centerline, limb_shell_rows, torso_enclosing_rows, torso_shell_rows,
};
use crate::mesh::{
    CoonsBuildSpec, LoftBuildSpec, RailPanelBuildSpec, RenderMesh, box_mesh, mesh_coons, mesh_loft,
    mesh_rail_panel, mesh_shell, sphere, tube,
};
use crate::prop_geometry::{
    Projection, Shape, chamfer_box, extrude, lathe, map_uvs, shade, texel_density,
};
use crate::recipe::{
    ComponentRecipe, DecorationGeometry, FittingSpec, FrameSpec, GeneratedPath, GeneratedPosition,
    GeometrySpec, MaterialDef, PathSource, PositionSource, ResolvedRecipe, SectionFit,
    SectionSource, SweepSpec, resolve_recipe_value, validate_recipe,
};
use crate::rigging::{EquipmentRig, build_equipment_rig};
use crate::rigid_armor::{FitWorld, OccupiedLayer};
use crate::surface::{LoftSurface, ShellSurface};
use crate::textures::{TextureSetOutput, generate_texture_set};
use crate::validate::{ValidationReport, validate_generated};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const GENERATED_STATUS: &str = "experimental";

#[derive(Clone, Debug)]
pub enum SurfaceRef {
    Loft(LoftSurface),
    Shell(ShellSurface),
}

#[derive(Clone, Debug)]
pub struct GeneratedMesh {
    pub name: String,
    pub component_id: String,
    pub plate_section: Option<crate::tailoring::PlateSection>,
    pub material: String,
    pub mesh: RenderMesh,
}

#[derive(Clone, Debug, Serialize)]
pub struct ComponentInfo {
    pub id: String,
    pub geometry_type: String,
    pub material: String,
    pub anchor: Option<Value>,
    pub metadata: Value,
    pub tags: Vec<String>,
    pub mirrored_from: Option<String>,
    pub frame_applied: bool,
    pub meshes: Vec<String>,
    pub triangles: usize,
    pub vertices: usize,
    pub bounds_mm: Option<[f64; 6]>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_aware: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fitting: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct GenerationOutput {
    pub id: String,
    pub name: String,
    pub category: String,
    pub revision: u32,
    pub description: String,
    pub generator_version: String,
    pub recipe_sha256: String,
    pub measurements: Value,
    pub resolved_recipe: Value,
    pub raw_recipe: Value,
    pub materials: BTreeMap<String, MaterialDef>,
    pub components: Vec<ComponentInfo>,
    pub meshes: Vec<GeneratedMesh>,
    pub validation: ValidationReport,
    pub texture_sets: BTreeMap<String, TextureSetOutput>,
    pub rig: Option<EquipmentRig>,
    pub metadata: Value,
    pub gates: Value,
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

fn resolve_sections(source: &SectionSource, meas: &Measurements) -> Result<Vec<[f64; 6]>> {
    let rows = match source {
        SectionSource::Explicit(rows) => rows.clone(),
        SectionSource::Fit(fit) => match fit.as_ref() {
            SectionFit::TorsoEnclosing {
                ys,
                margin,
                power,
                band,
                xlim,
                extra_margin_above_y,
                extra_margin,
                prepend,
                append,
            } => torso_enclosing_rows(
                meas,
                &TorsoEnclosingConfig {
                    ys: ys.clone(),
                    margin: *margin,
                    power: *power,
                    band: *band,
                    xlim: *xlim,
                    extra_margin_above_y: *extra_margin_above_y,
                    extra_margin: *extra_margin,
                    prepend: prepend.clone(),
                    append: append.clone(),
                },
            )?,
            SectionFit::TorsoShell {
                ys,
                ease,
                waist_ease,
                waist_y_min,
                waist_y_max,
                upper_y_min,
                upper_rx_ease_scale,
                upper_front_ease_scale,
                upper_back_ease_scale,
                power_bias,
                angular,
                angular_y_min,
                angular_y_max,
                power_min,
                power_max,
                first_y_add,
                extra_rows,
                widen_y_min,
                widen_add,
                back_adjust,
            } => torso_shell_rows(
                meas,
                &TorsoShellConfig {
                    ys: ys.clone(),
                    ease: *ease,
                    waist_ease: *waist_ease,
                    waist_y_min: *waist_y_min,
                    waist_y_max: *waist_y_max,
                    upper_y_min: *upper_y_min,
                    upper_rx_ease_scale: *upper_rx_ease_scale,
                    upper_front_ease_scale: *upper_front_ease_scale,
                    upper_back_ease_scale: *upper_back_ease_scale,
                    power_bias: *power_bias,
                    angular: *angular,
                    angular_y_min: *angular_y_min,
                    angular_y_max: *angular_y_max,
                    power_min: *power_min,
                    power_max: *power_max,
                    first_y_add: *first_y_add,
                    extra_rows: extra_rows.iter().map(Into::into).collect(),
                    widen_y_min: *widen_y_min,
                    widen_add: *widen_add,
                    back_adjust: back_adjust.as_ref().map(Into::into),
                },
            )?,
            SectionFit::LimbShell {
                limb,
                t_min,
                t_max,
                ease,
                front_ease,
                back_ease,
            } => {
                let ease = ease.unwrap_or(0.0);
                limb_shell_rows(
                    meas,
                    &LimbShellConfig {
                        limb: limb.clone(),
                        t_min: t_min.unwrap_or(0.0),
                        t_max: t_max.unwrap_or(1.0),
                        ease,
                        front_ease: front_ease.unwrap_or(ease),
                        back_ease: back_ease.unwrap_or(ease),
                    },
                )?
            }
        },
    };
    ensure!(rows.len() >= 2, "surface needs at least two section rows");
    for w in rows.windows(2) {
        ensure!(
            w[1][0] > w[0][0],
            "section rows must be strictly increasing in Y ({} then {})",
            w[0][0],
            w[1][0]
        );
    }
    Ok(rows)
}

fn resolve_centerline(meas: &Measurements, source: &SectionSource) -> Vec<[f64; 2]> {
    if let SectionSource::Fit(fit) = source {
        if let SectionFit::LimbShell {
            limb,
            t_min,
            t_max,
            ease,
            front_ease,
            back_ease,
        } = fit.as_ref()
        {
            let ease = ease.unwrap_or(0.0);
            return limb_shell_centerline(
                meas,
                &LimbShellConfig {
                    limb: limb.clone(),
                    t_min: t_min.unwrap_or(0.0),
                    t_max: t_max.unwrap_or(1.0),
                    ease,
                    front_ease: front_ease.unwrap_or(ease),
                    back_ease: back_ease.unwrap_or(ease),
                },
            );
        }
    }
    Vec::new()
}

fn t_for_y(surf: &ShellSurface, col: f64, y: f64) -> f64 {
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..25 {
        let mid = 0.5 * (lo + hi);
        if surf.boundary_at(col, mid) < y {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn shell<'a>(surfaces: &'a BTreeMap<String, SurfaceRef>, name: &str) -> Result<&'a ShellSurface> {
    match surfaces.get(name) {
        Some(SurfaceRef::Shell(s)) => Ok(s),
        Some(SurfaceRef::Loft(_)) => bail!("surface '{name}' is a loft, expected shell"),
        None => bail!("unknown or not-yet-built shell surface '{name}'"),
    }
}

fn loft<'a>(surfaces: &'a BTreeMap<String, SurfaceRef>, name: &str) -> Result<&'a LoftSurface> {
    match surfaces.get(name) {
        Some(SurfaceRef::Loft(s)) => Ok(s),
        Some(SurfaceRef::Shell(_)) => bail!("surface '{name}' is a shell, expected loft"),
        None => bail!("unknown or not-yet-built loft surface '{name}'"),
    }
}

fn resolve_path(source: &PathSource, surfaces: &BTreeMap<String, SurfaceRef>) -> Result<Vec<Vec3>> {
    match source {
        PathSource::Points(points) => Ok(points.clone()),
        PathSource::Generated(path) => match path {
            GeneratedPath::LoftMeridian {
                surface,
                deg,
                y_start,
                y_end,
                clamp_top_margin,
                offset,
                samples,
                min_step,
            } => {
                ensure!(*samples >= 2, "loft meridian needs at least 2 samples");
                let surf = loft(surfaces, surface)?;
                let mut pts: Vec<Vec3> = Vec::new();
                for i in 0..*samples {
                    let t = i as f64 / (*samples - 1) as f64;
                    let mut y = y_start + (y_end - y_start) * t;
                    if let Some(margin) = clamp_top_margin {
                        y = y.min(surf.base.top_y(*deg) - margin);
                    }
                    let p = round_vec(surf.surface_at(*deg, Some(y), 0.0, *offset), 3);
                    if let Some(last) = pts.last() {
                        let maxd = (0..3).map(|k| (p[k] - last[k]).abs()).fold(0.0, f64::max);
                        if maxd < *min_step {
                            continue;
                        }
                    }
                    pts.push(p);
                }
                Ok(pts)
            }
            GeneratedPath::LoftBoundary {
                surface,
                edge,
                lift,
                offset,
                samples,
                deg_start,
                deg_end,
            } => {
                ensure!(*samples >= 2, "loft boundary path needs at least 2 samples");
                let surf = loft(surfaces, surface)?;
                let mut pts = Vec::with_capacity(*samples);
                for i in 0..*samples {
                    let f = i as f64 / (*samples - 1) as f64;
                    let deg = deg_start + (deg_end - deg_start) * f;
                    let y = match edge.as_str() {
                        "top" => surf.base.top_y(deg),
                        "bottom" => surf.base.bottom_y(deg),
                        _ => bail!("unknown loft boundary edge '{edge}'"),
                    } + lift;
                    pts.push(round_vec(surf.surface_at(deg, Some(y), 0.0, *offset), 3));
                }
                Ok(pts)
            }
            GeneratedPath::LoftIso {
                surface,
                y,
                offset,
                samples,
                deg_start,
                deg_end,
            } => {
                ensure!(*samples >= 2, "loft iso path needs at least 2 samples");
                let surf = loft(surfaces, surface)?;
                let mut pts = Vec::with_capacity(*samples);
                for i in 0..*samples {
                    let f = i as f64 / (*samples - 1) as f64;
                    let deg = deg_start + (deg_end - deg_start) * f;
                    pts.push(round_vec(surf.surface_at(deg, Some(*y), 0.0, *offset), 3));
                }
                Ok(pts)
            }
            GeneratedPath::ShellBorder {
                surface,
                t,
                offset,
                samples,
                col_start,
                col_end,
                closed,
            } => {
                ensure!(*samples >= 2, "shell border path needs at least 2 samples");
                let surf = shell(surfaces, surface)?;
                let mut pts = Vec::with_capacity(*samples);
                if *closed {
                    for i in 0..*samples {
                        let col = i as f64 / *samples as f64;
                        pts.push(round_vec(surf.outer_point(col, *t, *offset), 3));
                    }
                } else {
                    for i in 0..*samples {
                        let f = i as f64 / (*samples - 1) as f64;
                        let col = col_start + (col_end - col_start) * f;
                        pts.push(round_vec(surf.outer_point(col, *t, *offset), 3));
                    }
                }
                Ok(pts)
            }
            GeneratedPath::ShellBridge {
                front_surface,
                back_surface,
                y,
                front_col,
                back_col,
                front_offset,
                back_offset,
                mid_x_add,
            } => {
                let front = shell(surfaces, front_surface)?;
                let back = shell(surfaces, back_surface)?;
                let tf = t_for_y(front, *front_col, *y);
                let tb = t_for_y(back, *back_col, *y);
                let pf = round_vec(front.outer_point(*front_col, tf, *front_offset), 3);
                let pb = round_vec(back.outer_point(*back_col, tb, *back_offset), 3);
                let mut mid = lerp(pf, pb, 0.5);
                mid[0] += mid_x_add;
                Ok(vec![pf, round_vec(mid, 3), pb])
            }
        },
    }
}

fn resolve_position(
    source: &PositionSource,
    surfaces: &BTreeMap<String, SurfaceRef>,
) -> Result<Vec3> {
    match source {
        PositionSource::Explicit(p) => Ok(*p),
        PositionSource::Generated(pos_gen) => match pos_gen {
            GeneratedPosition::ShellPoint {
                surface,
                col,
                t,
                offset,
            } => {
                let surf = shell(surfaces, surface)?;
                Ok(round_vec(surf.outer_point(*col, *t, *offset), 3))
            }
            GeneratedPosition::ShellPointAtY {
                surface,
                col,
                y,
                offset,
            } => {
                let surf = shell(surfaces, surface)?;
                let t = t_for_y(surf, *col, *y);
                Ok(round_vec(surf.outer_point(*col, t, *offset), 3))
            }
        },
    }
}

fn make_sweep(
    spec: &SweepSpec,
    name: &str,
    material: &str,
    surfaces: &BTreeMap<String, SurfaceRef>,
) -> Result<Option<RenderMesh>> {
    let path = resolve_path(&spec.path, surfaces)?;
    tube(name, material, &path, spec.radius, spec.sides)
}

fn make_sphere(
    radius: f64,
    seg: u32,
    rings: u32,
    position: Vec3,
    name: &str,
    material: &str,
) -> RenderMesh {
    sphere(name, material, position, radius, seg, rings)
}

fn frame_matrix(comp: &ComponentRecipe, meas: &Measurements) -> Result<Option<(Mat3, Vec3)>> {
    match &comp.frame {
        None => Ok(None),
        Some(FrameSpec::LimbFrame {
            proximal,
            distal,
            out_vec,
            origin_shift,
            ez_shift,
            origin_socket,
        }) => {
            let (r, base_origin) = limb_frame(meas, proximal, distal, *out_vec, 0.0, 0.0)?;
            let mut origin = base_origin;
            if let Some(socket) = origin_socket {
                let s = meas.sockets.get(socket).with_context(|| {
                    format!("frame references unknown measurement socket '{socket}'")
                })?;
                origin = s.position_mm;
            }
            let ex = [r[0][0], r[1][0], r[2][0]];
            let ez = [r[0][2], r[1][2], r[2][2]];
            let origin = add(add(origin, mul(ex, *origin_shift)), mul(ez, *ez_shift));
            Ok(Some((r, origin)))
        }
    }
}

fn apply_component_transform(
    mesh: &RenderMesh,
    frame: Option<&(Mat3, Vec3)>,
    transform: &crate::recipe::TransformSpec,
) -> Result<RenderMesh> {
    ensure!(
        transform.scale.iter().all(|v| v.is_finite() && *v > 1e-9),
        "component scale must be finite and positive"
    );
    let r_local = euler_matrix(transform.rotation_euler_deg);
    let (r_world, t_world) = if let Some((rf, tf)) = frame {
        let r = mat_mul(*rf, r_local);
        let t = add(mat_vec(*rf, transform.translation), *tf);
        (r, t)
    } else {
        (r_local, transform.translation)
    };
    let xf = |p: Vec3| {
        let scaled = [
            p[0] * transform.scale[0],
            p[1] * transform.scale[1],
            p[2] * transform.scale[2],
        ];
        add(mat_vec(r_world, scaled), t_world)
    };
    let xfn = |n: Vec3| unit(mat_vec(r_world, n));
    Ok(RenderMesh {
        name: mesh.name.clone(),
        material: mesh.material.clone(),
        verts: mesh.verts.iter().map(|p| xf(*p)).collect(),
        normals: mesh.normals.iter().map(|n| xfn(*n)).collect(),
        uvs: mesh.uvs.clone(),
        faces: mesh.faces.clone(),
    })
}

fn merge_meshes(
    group: &mut Vec<(String, String, RenderMesh)>,
    material: &str,
    mesh: RenderMesh,
    name: &str,
) {
    if let Some((_, _, existing)) = group.iter_mut().find(|(_, mat, _)| mat == material) {
        let offset = existing.verts.len() as u32;
        existing.verts.extend_from_slice(&mesh.verts);
        existing.normals.extend_from_slice(&mesh.normals);
        existing.uvs.extend_from_slice(&mesh.uvs);
        existing.faces.extend(
            mesh.faces
                .iter()
                .map(|f| [f[0] + offset, f[1] + offset, f[2] + offset]),
        );
    } else {
        let mut m = mesh;
        m.name = name.to_string();
        m.material = material.to_string();
        group.push((name.to_string(), material.to_string(), m));
    }
}

/// Opt-in crease shading and physical UV mapping for one built primitive.
fn finish_primitive(
    mut mesh: RenderMesh,
    material: &str,
    shape: Shape,
    comp: &ComponentRecipe,
    recipe: &ResolvedRecipe,
) -> Result<RenderMesh> {
    if let Some(deg) = comp.crease_angle_deg {
        shade(&mut mesh, deg);
    }
    let set = recipe
        .materials
        .get(material)
        .and_then(|m| m.texture_set.as_ref())
        .and_then(|name| recipe.texture_sets.get(name));
    let tile = set.and_then(|s| s.tile_mm);
    let uv = comp.uv.clone().unwrap_or_default();
    if tile.is_some() || uv.projection == Projection::Fit {
        map_uvs(&mut mesh, shape, &uv, tile, comp.transform.scale, &comp.id);
    } else {
        ensure!(
            comp.uv.is_none() || set.is_none(),
            "component '{}' uv mapping needs texture_set.tile_mm on material '{material}'",
            comp.id
        );
    }
    Ok(mesh)
}

/// Enforce the recipe budget and summarise prop cost and texel density.
/// Recipes that use no prop features report `None` and stay unchanged.
fn prop_report(
    recipe: &ResolvedRecipe,
    meshes: &[GeneratedMesh],
    textures: &BTreeMap<String, TextureSetOutput>,
) -> Result<Option<Value>> {
    if recipe.budget.is_none() && recipe.texture_sets.values().all(|t| t.tile_mm.is_none()) {
        return Ok(None);
    }
    let budget = recipe.budget.clone().unwrap_or_default();
    let triangles: usize = meshes.iter().map(|m| m.mesh.triangles()).sum();
    let png_bytes = |t: &TextureSetOutput| {
        t.base_color.png.len() + t.normal.png.len() + t.metallic_roughness.png.len()
    };
    let used: std::collections::BTreeSet<&str> = meshes
        .iter()
        .filter_map(|m| recipe.materials.get(&m.material)?.texture_set.as_deref())
        .collect();
    let used: Vec<&TextureSetOutput> = used.iter().filter_map(|n| textures.get(*n)).collect();
    let texture_bytes: usize = used.iter().map(|t| png_bytes(t)).sum();
    let largest = used.iter().map(|t| t.size).max().unwrap_or(0);
    if let Some(max) = budget.max_triangles {
        ensure!(
            triangles <= max,
            "recipe budget exceeded: {triangles} triangles > {max}"
        );
    }
    if let Some(max) = budget.max_texture_size {
        ensure!(
            largest <= max,
            "recipe budget exceeded: {largest}px texture > {max}px"
        );
    }
    if let Some(max) = budget.max_texture_bytes {
        ensure!(
            texture_bytes <= max,
            "recipe budget exceeded: {texture_bytes} texture bytes > {max}"
        );
    }
    let density: BTreeMap<&str, f64> = meshes
        .iter()
        .filter_map(|m| {
            let set = textures.get(recipe.materials.get(&m.material)?.texture_set.as_deref()?)?;
            let d = texel_density(&m.mesh, set.size, set.repeat);
            Some((m.name.as_str(), d.round()))
        })
        .collect();
    Ok(Some(json!({
        "triangles": triangles,
        "budget": budget,
        "within_budget": true,
        "largest_texture_px": largest,
        "texture_bytes": texture_bytes,
        "textures": used.iter().map(|t| json!({
            "name": t.name,
            "pattern": t.pattern,
            "size": t.size,
            "png_bytes": png_bytes(t),
        })).collect::<Vec<_>>(),
        "texel_density_px_per_m": density,
    })))
}

fn mirror_anchor(anchor: &Value) -> Value {
    let mut out = anchor.clone();
    if let Some(obj) = out.as_object_mut() {
        for key in ["joint", "region", "side", "notes"] {
            if let Some(Value::String(text)) = obj.get_mut(key) {
                if key == "side" {
                    *text = match text.as_str() {
                        "left" => "right".into(),
                        "right" => "left".into(),
                        "L" => "R".into(),
                        "R" => "L".into(),
                        other => other.to_string(),
                    };
                } else {
                    let swapped = if text.contains("Left") {
                        text.replace("Left", "Right")
                    } else if text.contains("Right") {
                        text.replace("Right", "Left")
                    } else {
                        text.clone()
                    };
                    let swapped = if swapped.contains(".L") {
                        swapped.replace(".L", ".R")
                    } else if swapped.contains(".R") {
                        swapped.replace(".R", ".L")
                    } else {
                        swapped
                    };
                    *text = swapped;
                }
            }
        }
    }
    out
}

fn mirror_name(source_component: &str, target_component: &str, name: &str) -> String {
    if name == source_component {
        target_component.to_string()
    } else if let Some(rest) = name.strip_prefix(&format!("{source_component}_")) {
        format!("{target_component}_{rest}")
    } else if let Some(rest) = name.strip_prefix(source_component) {
        format!("{target_component}{rest}")
    } else {
        format!("{target_component}_{name}")
    }
}

fn mirror_equipment_joint_name(name: &str) -> String {
    if name.contains("Left") {
        name.replace("Left", "Right")
    } else if name.contains("Right") {
        name.replace("Right", "Left")
    } else {
        name.to_string()
    }
}

fn bounds_union(cur: Option<[f64; 6]>, next: Option<[f64; 6]>) -> Option<[f64; 6]> {
    match (cur, next) {
        (None, b) => b,
        (a, None) => a,
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].min(b[2]),
            a[3].max(b[3]),
            a[4].max(b[4]),
            a[5].max(b[5]),
        ]),
    }
}

pub fn generate(raw_recipe: &Value, measurements: &Measurements) -> Result<GenerationOutput> {
    generate_with_body(raw_recipe, measurements, None)
}

pub fn generate_with_body(
    raw_recipe: &Value,
    measurements: &Measurements,
    body_context: Option<&BodySurfaceContext>,
) -> Result<GenerationOutput> {
    generate_over(raw_recipe, measurements, body_context, None)
}

/// Compile a torso piece against a previously fitted compatible inner pattern.
pub fn generate_over(
    raw_recipe: &Value,
    measurements: &Measurements,
    body_context: Option<&BodySurfaceContext>,
    inner: Option<&RenderMesh>,
) -> Result<GenerationOutput> {
    generate_within(raw_recipe, measurements, body_context, inner, None)
}

/// As `generate_over`, fitting rigid plates to stored poses and worn layers.
pub fn generate_within(
    raw_recipe: &Value,
    measurements: &Measurements,
    body_context: Option<&BodySurfaceContext>,
    inner: Option<&RenderMesh>,
    world: Option<&FitWorld>,
) -> Result<GenerationOutput> {
    measurements.validate()?;
    let (recipe, resolved_value) = resolve_recipe_value(raw_recipe)?;
    validate_recipe(&recipe)?;
    if !recipe.measurements.is_empty() && recipe.measurements != measurements.id {
        bail!(
            "recipe expects measurements '{}', current body provides '{}'",
            recipe.measurements,
            measurements.id
        );
    }
    if let Some(body) = body_context {
        body.validate().context("evaluated body surface context")?;
    }
    let recipe_sha256 = sha256_hex(&serde_json::to_vec(raw_recipe)?);
    let resolved_sha256 = sha256_hex(&serde_json::to_vec(&resolved_value)?);
    let _ = resolved_sha256;
    let mut warnings = Vec::new();
    let body_index = match body_context {
        Some(body) => Some(
            BodySurfaceIndex::new(body, measurements)
                .context("index evaluated body surface context")?,
        ),
        None => None,
    };
    let mut inherited_weights: BTreeMap<String, Vec<Vec<(String, f64)>>> = BTreeMap::new();
    let mut fit_world = world.cloned().unwrap_or_default();
    let mut plate_edges = BTreeMap::new();

    // Pass 1: resolve primary surfaces for all enabled loft/shell components so
    // decorations and trim components can reference parent or neighbouring surfaces.
    let mut surfaces: BTreeMap<String, SurfaceRef> = BTreeMap::new();
    for comp in recipe.components.iter().filter(|c| c.enabled) {
        match &comp.geometry {
            GeometrySpec::Loft(spec) => {
                let sections = resolve_sections(&spec.sections, measurements)
                    .with_context(|| format!("component '{}' sections", comp.id))?;
                let surface_centerline = resolve_centerline(measurements, &spec.sections);
                let surf = LoftSurface::new(
                    sections,
                    spec.top.clone(),
                    spec.bottom.clone(),
                    spec.folds.clone(),
                    spec.bumps.clone(),
                    spec.caps,
                    surface_centerline,
                )
                .with_context(|| format!("component '{}' loft surface", comp.id))?;
                surfaces.insert(comp.id.clone(), SurfaceRef::Loft(surf));
            }
            GeometrySpec::Shell(spec) => {
                let sections = resolve_sections(&spec.sections, measurements)
                    .with_context(|| format!("component '{}' sections", comp.id))?;
                let closed = spec
                    .closed
                    .unwrap_or_else(|| (spec.angle_span - 360.0).abs() < 1e-6);
                let surface_centerline = resolve_centerline(measurements, &spec.sections);
                let surf = ShellSurface::new(
                    sections,
                    spec.top.clone(),
                    spec.bottom.clone(),
                    spec.folds.clone(),
                    spec.bumps.clone(),
                    spec.angle_start,
                    spec.angle_span,
                    closed,
                    spec.thickness,
                    spec.roll,
                    spec.top_cap,
                    surface_centerline,
                )
                .with_context(|| format!("component '{}' shell surface", comp.id))?;
                surfaces.insert(comp.id.clone(), SurfaceRef::Shell(surf));
            }
            GeometrySpec::Sweep(_)
            | GeometrySpec::Sphere(_)
            | GeometrySpec::Box(_)
            | GeometrySpec::Coons(_)
            | GeometrySpec::RailPanel(_)
            | GeometrySpec::TailoredTorso(_)
            | GeometrySpec::TailoredLower(_)
            | GeometrySpec::TailoredArm(_)
            | GeometrySpec::Lathe(_)
            | GeometrySpec::Extrude(_)
            | GeometrySpec::ChamferBox(_)
            | GeometrySpec::FittedPlate(_)
            | GeometrySpec::SurfaceConformingStrip(_) => {}
        }
    }

    // Pass 2: build meshes, transforms, decorations and mirror duplicates.
    let mut all_meshes: Vec<GeneratedMesh> = Vec::new();
    let mut component_infos: Vec<ComponentInfo> = Vec::new();
    for comp in recipe.components.iter().filter(|c| c.enabled) {
        let geometry_type = match &comp.geometry {
            GeometrySpec::Loft(_) => "loft",
            GeometrySpec::Shell(_) => "shell",
            GeometrySpec::Sweep(_) => "sweep",
            GeometrySpec::Sphere(_) => "sphere",
            GeometrySpec::Box(_) => "box",
            GeometrySpec::Coons(_) => "coons",
            GeometrySpec::RailPanel(_) => "rail_panel",
            GeometrySpec::SurfaceConformingStrip(_) => "surface_conforming_strip",
            GeometrySpec::TailoredTorso(_) => "tailored_torso",
            GeometrySpec::TailoredLower(_) => "tailored_lower",
            GeometrySpec::TailoredArm(_) => "tailored_arm",
            GeometrySpec::Lathe(_) => "lathe",
            GeometrySpec::Extrude(_) => "extrude",
            GeometrySpec::ChamferBox(_) => "chamfer_box",
            GeometrySpec::FittedPlate(_) => "fitted_plate",
        };
        let frame = frame_matrix(comp, measurements)
            .with_context(|| format!("component '{}' frame", comp.id))?;
        let mut local_groups: Vec<(String, String, RenderMesh)> = Vec::new();
        let mut local_inherited: BTreeMap<String, Vec<Vec<(String, f64)>>> = BTreeMap::new();
        let mut body_aware: Option<Value> = None;
        let finish =
            |mesh, material: &str, shape| finish_primitive(mesh, material, shape, comp, &recipe);
        match &comp.geometry {
            GeometrySpec::Loft(spec) => {
                let surf = loft(&surfaces, &comp.id)?;
                let build = LoftBuildSpec {
                    sides: spec.sides,
                    levels: spec.levels,
                    top_lip: spec.top_lip,
                    bottom_lip: spec.bottom_lip,
                    start_deg: spec.start_deg,
                    caps: spec.caps,
                    rows_t: spec.rows_t.clone(),
                };
                let mesh = mesh_loft(surf, &build, &comp.material, &comp.id)?;
                let mesh = finish(mesh, &comp.material, Shape::Revolved(None))?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Shell(spec) => {
                let surf = shell(&surfaces, &comp.id)?;
                let mesh = mesh_shell(
                    surf,
                    spec.sides,
                    spec.levels,
                    spec.rows_t.as_deref(),
                    &comp.material,
                    &comp.id,
                )?;
                let mesh = finish(mesh, &comp.material, Shape::Revolved(None))?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Sweep(spec) => {
                if let Some(mesh) = make_sweep(spec, &comp.id, &comp.material, &surfaces)? {
                    let mesh = finish(mesh, &comp.material, Shape::Path)?;
                    merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
                } else {
                    warnings.push(format!(
                        "component '{}' sweep path had <2 unique points",
                        comp.id
                    ));
                }
            }
            GeometrySpec::Sphere(spec) => {
                let pos = resolve_position(&spec.position, &surfaces)
                    .with_context(|| format!("component '{}' position", comp.id))?;
                let mesh = make_sphere(
                    spec.radius,
                    spec.seg,
                    spec.rings,
                    pos,
                    &comp.id,
                    &comp.material,
                );
                let mesh = finish(mesh, &comp.material, Shape::Revolved(None))?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Box(spec) => {
                let mesh = box_mesh(&comp.id, &comp.material, spec.pos, spec.size, spec.rot);
                let mesh = finish(mesh, &comp.material, Shape::Flat)?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Lathe(spec) => {
                let mesh = lathe(spec, &comp.id, &comp.material)
                    .with_context(|| format!("component '{}' lathe", comp.id))?;
                let mesh = finish(mesh, &comp.material, Shape::Revolved(Some(spec.axis())))?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Extrude(spec) => {
                let mesh = extrude(spec, &comp.id, &comp.material)
                    .with_context(|| format!("component '{}' extrude", comp.id))?;
                let mesh = finish(mesh, &comp.material, Shape::Flat)?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::ChamferBox(spec) => {
                let mesh = chamfer_box(spec, &comp.id, &comp.material)
                    .with_context(|| format!("component '{}' chamfer_box", comp.id))?;
                let mesh = finish(mesh, &comp.material, Shape::Flat)?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::Coons(spec) => {
                let build = CoonsBuildSpec {
                    bottom: &spec.bottom,
                    top: &spec.top,
                    left: &spec.left,
                    right: &spec.right,
                    columns: spec.columns,
                    rows: spec.rows,
                    u_samples: spec.u_samples.as_deref(),
                    v_samples: spec.v_samples.as_deref(),
                    thickness: spec.thickness,
                    offset: spec.offset,
                };
                let mesh = mesh_coons(&build, &comp.material, &comp.id)
                    .with_context(|| format!("component '{}' coons patch", comp.id))?;
                let mesh = finish(mesh, &comp.material, Shape::Flat)?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::RailPanel(spec) => {
                let build = RailPanelBuildSpec {
                    left_edge: &spec.left_edge,
                    right_edge: &spec.right_edge,
                    columns: spec.columns,
                    rows: spec.rows,
                    u_samples: spec.u_samples.as_deref(),
                    v_samples: spec.v_samples.as_deref(),
                    thickness: spec.thickness,
                    offset: spec.offset,
                    center_bulge: spec.center_bulge,
                };
                let mesh = mesh_rail_panel(&build, &comp.material, &comp.id)
                    .with_context(|| format!("component '{}' rail panel", comp.id))?;
                let mesh = finish(mesh, &comp.material, Shape::Flat)?;
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::TailoredLower(spec) => {
                let idx = body_index
                    .as_ref()
                    .context("tailored_lower requires evaluated_body surface context")?;
                let (mesh, weights, info) = crate::tailoring::build_lower(
                    idx,
                    measurements,
                    spec,
                    &comp.material,
                    &comp.id,
                    inner,
                )?;
                local_inherited.insert(mesh.name.clone(), weights);
                body_aware = Some(info);
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::TailoredArm(spec) => {
                let idx = body_index
                    .as_ref()
                    .context("tailored_arm requires evaluated_body surface context")?;
                let (mesh, weights, info) = crate::tailoring::build_arm(
                    idx,
                    measurements,
                    spec,
                    &comp.material,
                    &comp.id,
                    inner,
                )?;
                local_inherited.insert(mesh.name.clone(), weights);
                body_aware = Some(info);
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::TailoredTorso(spec) => {
                let idx = body_index
                    .as_ref()
                    .context("tailored_torso requires evaluated_body surface context")?;
                let (mesh, weights, info) = crate::tailoring::build(
                    idx,
                    measurements,
                    spec,
                    &comp.material,
                    &comp.id,
                    inner,
                )?;
                if !spec.layer.rigid() {
                    local_inherited.insert(mesh.name.clone(), weights);
                }
                body_aware = Some(info);
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
            GeometrySpec::FittedPlate(spec) => {
                let idx = body_index
                    .as_ref()
                    .context("fitted_plate requires evaluated_body surface context")?;
                let joint = comp
                    .rig
                    .as_ref()
                    .and_then(|r| r.joint.as_deref())
                    .context("fitted_plate requires rig.joint")?;
                let fitted = crate::rigid_armor::build(
                    idx,
                    measurements,
                    spec,
                    joint,
                    &comp.material,
                    &comp.id,
                    &fit_world,
                    &mut plate_edges,
                )
                .with_context(|| format!("component '{}' fitted_plate", comp.id))?;
                // Later plates in this recipe stack over this one.
                let carrier = crate::rigid_armor::plate_joints(idx.context, &fit_world)
                    .iter()
                    .position(|n| n == joint)
                    .context("unknown plate joint")? as u16;
                fit_world.layers.push(OccupiedLayer {
                    name: comp.id.clone(),
                    verts: fitted.mesh.verts.clone(),
                    faces: fitted.mesh.faces.clone(),
                    weights: vec![vec![(carrier, 1.0)]; fitted.mesh.verts.len()],
                    solid: true,
                });
                body_aware = Some(fitted.info);
                merge_meshes(&mut local_groups, &comp.material, fitted.mesh, &comp.id);
            }
            GeometrySpec::SurfaceConformingStrip(spec) => {
                let idx = body_index.as_ref().with_context(|| {
                    format!(
                        "component '{}' surface_conforming_strip requires evaluated_body surface context (select a character/evaluated body)",
                        comp.id
                    )
                })?;
                let (mesh, weights, info) = idx
                    .build_strip(spec, measurements, &comp.material, &comp.id)
                    .with_context(|| format!("component '{}' surface_conforming_strip", comp.id))?;
                if spec.inherit_skin_weights {
                    local_inherited.insert(mesh.name.clone(), weights);
                }
                body_aware = Some(info);
                merge_meshes(&mut local_groups, &comp.material, mesh, &comp.id);
            }
        }
        for (dec_idx, dec) in comp.decorations.iter().enumerate() {
            let material = dec.material.as_deref().unwrap_or(&comp.material);
            let default_name = format!("{}_trim{}", comp.id, dec_idx + 1);
            let name = dec.id.as_deref().unwrap_or(&default_name);
            match &dec.geometry {
                DecorationGeometry::Sweep(spec) => {
                    if let Some(mesh) = make_sweep(spec, name, material, &surfaces)
                        .with_context(|| format!("decoration {name} sweep"))?
                    {
                        let mesh = finish(mesh, material, Shape::Path)?;
                        merge_meshes(&mut local_groups, material, mesh, name);
                    } else {
                        warnings.push(format!(
                            "decoration '{name}' sweep path had <2 unique points"
                        ));
                    }
                }
                DecorationGeometry::Sphere(spec) => {
                    let pos = resolve_position(&spec.position, &surfaces)
                        .with_context(|| format!("decoration {name} position"))?;
                    let mesh = make_sphere(spec.radius, spec.seg, spec.rings, pos, name, material);
                    let mesh = finish(mesh, material, Shape::Revolved(None))?;
                    merge_meshes(&mut local_groups, material, mesh, name);
                }
                DecorationGeometry::Box(spec) => {
                    let mesh = box_mesh(name, material, spec.pos, spec.size, spec.rot);
                    let mesh = finish(mesh, material, Shape::Flat)?;
                    merge_meshes(&mut local_groups, material, mesh, name);
                }
                DecorationGeometry::Lathe(spec) => {
                    let mesh = lathe(spec, name, material)
                        .with_context(|| format!("decoration {name} lathe"))?;
                    let mesh = finish(mesh, material, Shape::Revolved(Some(spec.axis())))?;
                    merge_meshes(&mut local_groups, material, mesh, name);
                }
                DecorationGeometry::Extrude(spec) => {
                    let mesh = extrude(spec, name, material)
                        .with_context(|| format!("decoration {name} extrude"))?;
                    let mesh = finish(mesh, material, Shape::Flat)?;
                    merge_meshes(&mut local_groups, material, mesh, name);
                }
                DecorationGeometry::ChamferBox(spec) => {
                    let mesh = chamfer_box(spec, name, material)
                        .with_context(|| format!("decoration {name} chamfer_box"))?;
                    let mesh = finish(mesh, material, Shape::Flat)?;
                    merge_meshes(&mut local_groups, material, mesh, name);
                }
                DecorationGeometry::SurfaceRivets(spec) => {
                    let surf = shell(&surfaces, &spec.surface)
                        .with_context(|| format!("rivets on '{}' reference surface", comp.id))?;
                    let mut idx = 0usize;
                    for &t in &spec.t_values {
                        for &col in &spec.cols {
                            idx += 1;
                            let pos = round_vec(surf.outer_point(col, t, spec.offset), 3);
                            let rivet_name = format!("{name}_{idx}");
                            let mesh = make_sphere(
                                spec.radius,
                                spec.seg,
                                spec.rings,
                                pos,
                                &rivet_name,
                                material,
                            );
                            let mesh = finish(mesh, material, Shape::Revolved(None))?;
                            merge_meshes(&mut local_groups, material, mesh, name);
                        }
                    }
                }
            }
        }
        // Apply generic component-local deformation fields to geometry and ornaments.
        if !comp.deformations.is_empty() {
            for (_, _, mesh) in &mut local_groups {
                apply_deformations(mesh, &comp.deformations);
            }
        }
        // Apply component frame and local transform to all local meshes.
        let mut world_groups: Vec<(String, String, RenderMesh)> = Vec::new();
        for (name, material, mesh) in local_groups {
            let transformed = apply_component_transform(&mesh, frame.as_ref(), &comp.transform)?;
            merge_meshes(&mut world_groups, &material, transformed, &name);
        }
        for (name, weights) in &local_inherited {
            inherited_weights.insert(name.clone(), weights.clone());
        }
        let tailored_clearance = match &comp.geometry {
            GeometrySpec::TailoredTorso(spec) => Some(spec.clearance_mm),
            GeometrySpec::TailoredLower(spec) => Some(spec.clearance_mm),
            GeometrySpec::TailoredArm(spec) => Some(spec.clearance_mm),
            _ => None,
        };
        let effective_fitting: Option<FittingSpec> = if let Some(clearance) = tailored_clearance {
            Some(FittingSpec {
                mode: "conform_clearance".into(),
                clearance_mm: Some(clearance),
                smoothing_iterations: Some(0),
                max_iterations: Some(4),
            })
        } else if let GeometrySpec::SurfaceConformingStrip(strip) = &comp.geometry {
            let mut f = comp.fitting.clone().unwrap_or_default();
            // Surface-conforming components always run clearance validation
            // and reject unresolved body intersections/clearance failures.
            f.mode = "conform_clearance".to_string();
            if f.clearance_mm.is_none() {
                f.clearance_mm = Some(strip.clearance_mm);
            }
            if f.max_iterations.is_none() {
                f.max_iterations = Some(4);
            }
            if f.smoothing_iterations.is_none() {
                f.smoothing_iterations = Some(2);
            }
            Some(f)
        } else {
            comp.fitting
                .clone()
                .filter(|f| !f.mode.is_empty() && f.mode != "off")
        };
        let mut component_fitting: Option<Value> = None;
        if let Some(fitting) = effective_fitting {
            let idx = body_index.as_ref().with_context(|| {
                format!(
                    "component '{}' fitting mode '{}' requires evaluated_body surface context",
                    comp.id, fitting.mode
                )
            })?;
            let mut mesh_reports = Vec::new();
            for (mesh_name, _, mesh) in &mut world_groups {
                let outcome = apply_fitting_pass(idx, mesh, &fitting)
                    .with_context(|| format!("component '{}' fitting pass", comp.id))?;
                if let GeometrySpec::TailoredLower(spec) = &comp.geometry
                    && let Some(lower) = inner
                {
                    ensure!(
                        spec.layer == crate::tailoring::LowerLayer::Boots,
                        "trousers must be fitted directly to skin"
                    );
                    let cuff = mesh.bounds().context("missing boot cuff")?[4];
                    let mut overlap = lower.verts.iter().filter(|p| p[1] < cuff).peekable();
                    ensure!(
                        overlap.peek().is_some()
                            && overlap.all(|&p| crate::tailoring::enclosed(mesh, p)),
                        "trouser hems must fit inside boots"
                    );
                    ensure!(
                        crate::report::count_triangle_intersections(
                            &lower.verts,
                            &lower.faces,
                            &mesh.verts,
                            &mesh.faces,
                            1
                        ) == (0, false),
                        "lower garments intersect at rest"
                    );
                }
                if let GeometrySpec::TailoredArm(spec) = &comp.geometry
                    && let Some(lower) = inner
                {
                    ensure!(
                        spec.layer == crate::tailoring::ArmLayer::Bracer,
                        "sleeves must be fitted directly to skin"
                    );
                    ensure!(
                        crate::report::count_triangle_intersections(
                            &lower.verts,
                            &lower.faces,
                            &mesh.verts,
                            &mesh.faces,
                            1
                        ) == (0, false),
                        "bracers intersect the sleeve at rest"
                    );
                }
                if let GeometrySpec::TailoredTorso(spec) = &comp.geometry {
                    if let Some(lower) = inner {
                        crate::tailoring::check_layers(lower, mesh, spec.plate_section)?;
                    }
                    if spec.plate_section.is_some() {
                        for prev in all_meshes.iter().filter(|m| m.plate_section.is_some()) {
                            ensure!(
                                crate::report::count_triangle_intersections(
                                    &prev.mesh.verts,
                                    &prev.mesh.faces,
                                    &mesh.verts,
                                    &mesh.faces,
                                    1
                                ) == (0, false),
                                "plate sections intersect at rest"
                            );
                        }
                    }
                }
                if fitting.mode == "conform_clearance" && outcome.rejected {
                    let mut hits = std::collections::BTreeSet::new();
                    crate::report::visit_intersections(
                        &idx.context.positions_mm,
                        &idx.context.skin_faces,
                        &mesh.verts,
                        &mesh.faces,
                        256,
                        |_, face| {
                            hits.insert(face);
                        },
                    );
                    bail!(
                        "component '{}' mesh '{}' has unresolved body clearance after fitting: {} body/equipment intersection pairs, {} vertices below clearance {} mm; affected faces (first 256 pairs): {hits:?}",
                        comp.id,
                        mesh_name,
                        outcome.unresolved_body_intersections,
                        outcome.vertices_below_clearance,
                        fitting.clearance_mm.unwrap_or(2.0)
                    );
                }
                mesh_reports.push(json!({
                    "mesh": mesh_name,
                    "report": outcome.report,
                }));
            }
            component_fitting = Some(json!({
                "mode": fitting.mode,
                "clearance_mm": fitting.clearance_mm.unwrap_or(2.0),
                "max_iterations": fitting.max_iterations.unwrap_or(4),
                "smoothing_iterations": fitting.smoothing_iterations.unwrap_or(2),
                "meshes": mesh_reports,
                "rejected": false,
            }));
        }
        let anchor_value = comp
            .anchor
            .as_ref()
            .map(|a| serde_json::to_value(a).unwrap_or(Value::Null));
        let build_info = |id: &str,
                          mesh_group: &[(String, String, RenderMesh)],
                          mirrored_from: Option<String>,
                          anchor: Option<Value>,
                          body_aware_info: Option<Value>,
                          fitting_info: Option<Value>| {
            let mut meshes_names = Vec::new();
            let mut triangles = 0usize;
            let mut vertices = 0usize;
            let mut bounds: Option<[f64; 6]> = None;
            for (name, _, mesh) in mesh_group {
                meshes_names.push(name.clone());
                triangles += mesh.triangles();
                vertices += mesh.verts.len();
                bounds = bounds_union(bounds, mesh.bounds());
            }
            ComponentInfo {
                id: id.to_string(),
                geometry_type: geometry_type.to_string(),
                material: comp.material.clone(),
                anchor: anchor.clone(),
                metadata: comp.metadata.clone(),
                tags: comp.tags.clone(),
                mirrored_from,
                frame_applied: frame.is_some(),
                meshes: meshes_names,
                triangles,
                vertices,
                bounds_mm: bounds,
                warnings: Vec::new(),
                body_aware: body_aware_info,
                fitting: fitting_info,
            }
        };
        component_infos.push(build_info(
            &comp.id,
            &world_groups,
            None,
            anchor_value.clone(),
            body_aware.clone(),
            component_fitting.clone(),
        ));
        for (name, material, mesh) in &world_groups {
            all_meshes.push(GeneratedMesh {
                name: name.clone(),
                component_id: comp.id.clone(),
                plate_section: match &comp.geometry {
                    GeometrySpec::TailoredTorso(spec) => spec.plate_section,
                    _ => None,
                },
                material: material.clone(),
                mesh: mesh.clone(),
            });
        }
        if let Some(mirror) = &comp.mirror {
            let mirror_groups: Vec<(String, String, RenderMesh)> = world_groups
                .iter()
                .map(|(name, material, mesh)| {
                    let mut mm = mesh.mirrored_x();
                    let new_name = mirror_name(&comp.id, &mirror.as_id, name);
                    if let Some(weights) = inherited_weights.get(name).cloned() {
                        let mirrored_weights: Vec<Vec<(String, f64)>> = weights
                            .into_iter()
                            .map(|entries| {
                                entries
                                    .into_iter()
                                    .map(|(jn, w)| (mirror_equipment_joint_name(&jn), w))
                                    .collect()
                            })
                            .collect();
                        inherited_weights.insert(new_name.clone(), mirrored_weights);
                    }
                    mm.name = new_name.clone();
                    mm.material = material.clone();
                    (new_name, material.clone(), mm)
                })
                .collect();
            let mirror_anchor_value = comp.anchor.as_ref().map(|a| {
                let value = serde_json::to_value(a).unwrap_or(Value::Null);
                mirror_anchor(&value)
            });
            component_infos.push(build_info(
                &mirror.as_id,
                &mirror_groups,
                Some(comp.id.clone()),
                mirror_anchor_value,
                body_aware.clone(),
                component_fitting.clone(),
            ));
            for (name, material, mesh) in mirror_groups {
                all_meshes.push(GeneratedMesh {
                    name,
                    component_id: mirror.as_id.clone(),
                    plate_section: None,
                    material,
                    mesh,
                });
            }
        }
    }

    let meshes_for_validation: Vec<RenderMesh> =
        all_meshes.iter().map(|m| m.mesh.clone()).collect();
    let mut validation = validate_generated(&meshes_for_validation);
    validation.materials = recipe.materials.len();
    validation.components = component_infos.len();
    if !warnings.is_empty() {
        validation.warnings.extend(warnings.iter().cloned());
    }
    // Sets are independent and dominate generation time (pattern evaluation and
    // PNG encoding), so each gets its own thread. Output does not depend on order.
    let texture_sets = std::thread::scope(|scope| {
        let jobs: Vec<_> = recipe
            .texture_sets
            .iter()
            .map(|(name, def)| {
                let mat = recipe
                    .materials
                    .values()
                    .find(|m| m.texture_set.as_deref() == Some(name.as_str()))
                    .cloned()
                    .unwrap_or(MaterialDef {
                        color: [0.5, 0.5, 0.5],
                        metal: 0.0,
                        rough: 0.6,
                        coat: None,
                        double_sided: true,
                        texture_set: None,
                        emissive: None,
                        emissive_strength: None,
                        dye_channel: None,
                        stiffness: None,
                    });
                let job = scope.spawn(move || generate_texture_set(name, def, &mat));
                (name, job)
            })
            .collect();
        jobs.into_iter()
            .map(|(name, job)| {
                let set = job
                    .join()
                    .map_err(|_| anyhow::anyhow!("texture generation panicked"))
                    .and_then(|r| r)
                    .with_context(|| format!("texture_set '{name}'"))?;
                Ok((name.clone(), set))
            })
            .collect::<Result<BTreeMap<String, TextureSetOutput>>>()
    })?;
    let rig = build_equipment_rig(
        &recipe,
        &recipe.components,
        &all_meshes,
        measurements,
        &inherited_weights,
    )
    .context("equipment rigging")?;
    let texture_meta: BTreeMap<String, Value> = texture_sets
        .iter()
        .map(|(name, t)| {
            (
                name.clone(),
                json!({
                    "pattern": t.pattern,
                    "size": t.size,
                    "repeat": t.repeat,
                    "base_color_sha256": t.base_color_sha256,
                    "normal_sha256": t.normal_sha256,
                    "metallic_roughness_sha256": t.metallic_roughness_sha256,
                }),
            )
        })
        .collect();
    let prop_report = prop_report(&recipe, &all_meshes, &texture_sets)?;
    let rig_meta = rig.as_ref().map(|r| r.validation.clone());
    let mut metadata = json!({
        "status": GENERATED_STATUS,
        "generator_version": crate::recipe::GENERATOR_VERSION,
        "recipe_schema_version": recipe.schema_version,
        "recipe_id": recipe.id,
        "recipe_revision": recipe.revision,
        "recipe_sha256": recipe_sha256,
        "resolved_recipe_sha256": resolved_sha256,
        "measurements": measurements.metadata(),
        "texture_sets": texture_meta,
        "equipment_rig": rig_meta,
        "license": "Original Lantern and Steel procedural recipe; no Prisma code or third-party assets embedded",
        "note": "Experimental procedural generation. Not masked, optimization-approved or owner-visually accepted. Optional evaluated-body context and fitting diagnostics are recorded when used."
    });
    if let Some(report) = prop_report {
        metadata["prop_report"] = report;
    }
    if let Some(body) = body_context {
        if let Some(obj) = metadata.as_object_mut() {
            obj.insert("body_context".to_string(), body.metadata());
        }
    }
    let fitting_meta: Vec<Value> = component_infos
        .iter()
        .filter_map(|c| {
            c.fitting
                .as_ref()
                .map(|f| json!({"component": c.id, "report": f}))
        })
        .collect();
    if !fitting_meta.is_empty() {
        if let Some(obj) = metadata.as_object_mut() {
            obj.insert("fitting".to_string(), json!(fitting_meta));
        }
    }
    if !inherited_weights.is_empty() {
        if let Some(obj) = metadata.as_object_mut() {
            obj.insert(
                "inherited_body_weight_meshes".to_string(),
                json!(inherited_weights.keys().cloned().collect::<Vec<_>>()),
            );
        }
    }
    let gates = validation.gates.clone();
    Ok(GenerationOutput {
        id: recipe.id.clone(),
        name: recipe.name.clone(),
        category: recipe.category.clone(),
        revision: recipe.revision,
        description: recipe.description.clone(),
        generator_version: crate::recipe::GENERATOR_VERSION.to_string(),
        recipe_sha256,
        measurements: measurements.metadata(),
        resolved_recipe: resolved_value,
        raw_recipe: raw_recipe.clone(),
        materials: recipe.materials.clone(),
        components: component_infos,
        meshes: all_meshes,
        validation,
        texture_sets,
        rig,
        metadata,
        gates,
    })
}

pub fn preview_json(output: &GenerationOutput) -> Value {
    let meshes: Vec<Value> = output
        .meshes
        .iter()
        .map(|gm| {
            json!({
                "name": gm.name,
                "component_id": gm.component_id,
                "material": gm.material,
                "positions_m": gm.mesh.verts.iter().map(|p| [p[0] * 0.001, p[1] * 0.001, p[2] * 0.001]).collect::<Vec<_>>(),
                "normals": gm.mesh.normals,
                "uvs": gm.mesh.uvs,
                "indices": gm.mesh.faces.iter().flat_map(|f| [f[0], f[1], f[2]]).collect::<Vec<_>>(),
                "triangles": gm.mesh.triangles(),
                "vertices": gm.mesh.verts.len(),
            })
        })
        .collect();
    let materials: BTreeMap<String, Value> = output
        .materials
        .iter()
        .map(|(name, mat)| {
            (
                name.clone(),
                json!({
                    "color": mat.color,
                    "metal": mat.metal,
                    "rough": mat.rough,
                    "coat": mat.coat,
                    "double_sided": mat.double_sided,
                    "texture_set": mat.texture_set,
                    "emissive": mat.emissive,
                    "emissive_strength": mat.emissive_strength,
                    "dye_channel": mat.dye_channel,
                }),
            )
        })
        .collect();
    let textures: BTreeMap<String, Value> = output
        .texture_sets
        .iter()
        .map(|(name, t)| {
            (
                name.clone(),
                json!({
                    "pattern": t.pattern,
                    "size": t.size,
                    "repeat": t.repeat,
                    "base_color_sha256": t.base_color_sha256,
                    "normal_sha256": t.normal_sha256,
                    "metallic_roughness_sha256": t.metallic_roughness_sha256,
                    "base_color_data_url": format!("data:image/png;base64,{}", crate::textures::base64_encode(&t.base_color.png)),
                    "normal_data_url": format!("data:image/png;base64,{}", crate::textures::base64_encode(&t.normal.png)),
                    "masks_emission": crate::prop_textures::is_prop_pattern(&t.pattern),
                    "metallic_roughness_data_url": format!("data:image/png;base64,{}", crate::textures::base64_encode(&t.metallic_roughness.png)),
                }),
            )
        })
        .collect();
    json!({
        "schema_version": 1,
        "status": GENERATED_STATUS,
        "selection": "experimental",
        "id": output.id,
        "name": output.name,
        "category": output.category,
        "revision": output.revision,
        "description": output.description,
        "generator_version": output.generator_version,
        "recipe_sha256": output.recipe_sha256,
        "measurements": output.measurements,
        "recipe": output.raw_recipe,
        "resolved_recipe": output.resolved_recipe,
        "materials": materials,
        "textures": textures,
        "components": output.components,
        "meshes": meshes,
        "rigging": output.rig.as_ref().map(crate::rigging::preview_json),
        "validation": output.validation,
        "metadata": output.metadata,
        "gates": output.gates,
        "units": "m",
        "source_recipe_units": "mm",
    })
}

/// Apply three independent dye-channel colours to a generated output without
/// touching any generated geometry, UVs, textures or rig weights. Only
/// materials that declare `dye_channel` are recoloured; the PBR base-colour
/// factor multiplies their neutral pattern texture in Studio/GLB.
pub fn apply_dye_palette(output: &mut GenerationOutput, palette: &[[f64; 3]; 3]) -> Result<()> {
    for (i, c) in palette.iter().enumerate() {
        ensure!(
            c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "dye channel {i} colour must be finite linear RGB in [0, 1], got {c:?}"
        );
    }
    for mat in output.materials.values_mut() {
        if let Some(ch) = mat.dye_channel {
            ensure!(ch < 3, "material dye_channel must be 0..=2");
            mat.color = palette[ch as usize];
        }
    }
    if let Some(meta) = output.metadata.as_object_mut() {
        meta.insert(
            "dye_palette".into(),
            json!([
                {"channel": 0, "color": palette[0]},
                {"channel": 1, "color": palette[1]},
                {"channel": 2, "color": palette[2]},
            ]),
        );
    }
    Ok(())
}
