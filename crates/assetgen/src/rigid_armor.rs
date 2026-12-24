//! Rigid plates fitted to the space swept by the body and everything worn
//! beneath them, as seen from the single joint that carries the plate.
//!
//! A plate never inherits skin weights. Its shape is solved once, at rest,
//! from support points expressed in the plate's own joint frame over every
//! supplied pose. Animation then only moves it as one solid. All lengths are
//! in the evaluated mm frame.
use crate::body_surface::{BodySurfaceContext, BodySurfaceIndex};
use crate::las66_hierarchy::{EQUIPMENT_PIVOTS, LAS66_JOINTS};
use crate::math::*;
use crate::measurements::Measurements;
use crate::mesh::{RenderMesh, recompute_normals};
use crate::recipe::{ComponentRecipe, GeometrySpec, ResolvedRecipe};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Rest-to-posed skin transform, row major, in mm.
pub type Rigid = [[f64; 4]; 3];

pub fn apply(m: &Rigid, p: Vec3) -> Vec3 {
    std::array::from_fn(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3])
}

fn compose(a: &Rigid, b: &Rigid) -> Rigid {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let shift = if c == 3 { a[r][3] } else { 0. };
            a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + shift
        })
    })
}

fn inverse(m: &Rigid) -> Rigid {
    let t = [m[0][3], m[1][3], m[2][3]];
    std::array::from_fn(|r| {
        let row = [m[0][r], m[1][r], m[2][r]];
        [row[0], row[1], row[2], -dot(row, t)]
    })
}

/// Joint transforms for stored animation samples.
#[derive(Clone, Debug, Default)]
pub struct SweptPoses {
    pub joints: Vec<String>,
    pub samples: Vec<Vec<Rigid>>,
}

/// Something worn beneath a plate. Weights index `SweptPoses::joints`.
#[derive(Clone, Debug)]
pub struct OccupiedLayer {
    pub name: String,
    pub verts: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
    pub weights: Vec<Vec<(u16, f32)>>,
    /// Another rigid plate.
    pub solid: bool,
}

/// Physical surroundings for fitting. Without poses, plates fit at rest only.
#[derive(Clone, Debug, Default)]
pub struct FitWorld {
    pub poses: SweptPoses,
    pub layers: Vec<OccupiedLayer>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reference {
    #[default]
    Front,
    Back,
    Up,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AxisSpec {
    pub from: String,
    pub to: String,
    /// Body direction at arc angle zero.
    #[serde(default)]
    pub reference: Reference,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OverlapSpec {
    /// Earlier plate in this recipe that slides beneath this one.
    pub component: String,
    /// Smallest cover to keep in every supplied pose.
    pub min_mm: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlateSpec {
    pub axis: AxisSpec,
    /// Start and end along the axis. 0 and 1 are the two joints.
    pub span: [f64; 2],
    #[serde(default = "full_arc")]
    pub arc_deg: [f64; 2],
    /// Optional outline: ascending `[degrees, start, end]`, replacing `span`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trim: Vec<[f64; 3]>,
    pub columns: usize,
    pub rows: usize,
    pub clearance_mm: f64,
    pub thickness_mm: f64,
    #[serde(default)]
    pub ease_mm: [f64; 2],
    #[serde(default)]
    pub flare_mm: [f64; 2],
    /// Keel along arc angle zero.
    #[serde(default)]
    pub ridge_mm: f64,
    /// Close the end over a dome. 90 closes completely.
    #[serde(default)]
    pub dome_deg: f64,
    /// How far motion may push the plate out from its rest fit.
    #[serde(default = "default_lift")]
    pub max_lift_mm: f64,
    /// How far each edge may be cut back where motion drives it into the body
    /// or a layer beneath. Edges covering an overlap are never cut.
    #[serde(default)]
    pub relief_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<OverlapSpec>,
    /// Pieces with a higher number are worn over pieces with a lower one.
    #[serde(default)]
    pub stack: u32,
}

fn full_arc() -> [f64; 2] {
    [-180., 180.]
}

fn default_lift() -> f64 {
    12.
}

impl PlateSpec {
    fn closed(&self) -> bool {
        self.arc_deg[1] - self.arc_deg[0] >= 360. - 1e-6
    }

    pub fn validate(&self) -> Result<()> {
        let [a, b] = self.arc_deg;
        ensure!(
            (-180.0..180.0).contains(&a) && a < b && b <= 180.,
            "fitted_plate arc_deg must ascend within -180..180"
        );
        ensure!(
            (3..=48).contains(&self.columns) && (1..=24).contains(&self.rows),
            "fitted_plate needs 3-48 columns and 1-24 rows"
        );
        ensure!(
            (b - a) / self.columns as f64 <= 60.,
            "fitted_plate columns must span at most 60 degrees each"
        );
        let ordered = |s: f64, e: f64| (-1.0..=2.0).contains(&s) && s + 0.01 < e && e <= 2.;
        ensure!(
            ordered(self.span[0], self.span[1])
                && self.trim.iter().all(|t| ordered(t[1], t[2]))
                && self.trim.windows(2).all(|w| w[0][0] < w[1][0]),
            "fitted_plate span and trim must ascend within -1..2, trim angles must ascend"
        );
        ensure!(
            (1.0..=20.0).contains(&self.clearance_mm)
                && (0.5..=10.0).contains(&self.thickness_mm)
                && (0.0..=40.0).contains(&self.max_lift_mm)
                && (0.0..=80.0).contains(&self.relief_mm)
                && (0.0..=30.0).contains(&self.ridge_mm)
                && (0.0..=90.0).contains(&self.dome_deg)
                && self
                    .ease_mm
                    .iter()
                    .chain(&self.flare_mm)
                    .all(|v| (0.0..=40.0).contains(v)),
            "invalid fitted_plate: clearance 1-20, thickness 0.5-10, lift 0-40, relief 0-80, ridge 0-30, dome 0-90, ease and flare 0-40"
        );
        ensure!(
            self.dome_deg == 0. || self.trim.iter().all(|t| t[2] == self.span[1]),
            "a domed fitted_plate must end at span[1] in every trim entry"
        );
        ensure!(self.stack <= 9, "fitted_plate stack must be 0-9");
        ensure!(
            self.axis.from != self.axis.to,
            "fitted_plate axis joints must differ"
        );
        if let Some(o) = &self.overlap {
            ensure!(
                (0.0..=40.0).contains(&o.min_mm),
                "overlap min_mm must be 0-40"
            );
        }
        Ok(())
    }

    /// Axis start and end at one arc angle.
    fn limits(&self, degrees: f64) -> [f64; 2] {
        let Some(first) = self.trim.first() else {
            return self.span;
        };
        let last = self.trim[self.trim.len() - 1];
        if degrees <= first[0] {
            return [first[1], first[2]];
        }
        for w in self.trim.windows(2) {
            if degrees <= w[1][0] {
                let t = (degrees - w[0][0]) / (w[1][0] - w[0][0]);
                return [1, 2].map(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
            }
        }
        [last[1], last[2]]
    }
}

/// Recipe rules that keep a plate solid: exactly one carrying joint.
pub fn validate_component(comp: &ComponentRecipe, spec: &PlateSpec) -> Result<()> {
    spec.validate()
        .with_context(|| format!("component '{}'", comp.id))?;
    ensure!(
        comp.frame.is_none()
            && comp.transform.translation == [0.0; 3]
            && comp.transform.rotation_euler_deg == [0.0; 3]
            && comp.transform.scale == [1.0; 3]
            && comp.decorations.is_empty()
            && comp.deformations.is_empty()
            && comp.fitting.is_none(),
        "component '{}' fitted_plate controls its own body-space fit; use separate components for trim",
        comp.id
    );
    let rig = comp
        .rig
        .as_ref()
        .with_context(|| format!("component '{}' fitted_plate requires a rig", comp.id))?;
    ensure!(
        matches!(
            rig.mode.as_str(),
            "rigid_single_joint" | "articulated_rigid"
        ) && rig.joint.is_some()
            && (rig.driving_joint.is_none() || rig.driving_joint == rig.joint)
            && rig.deform_regions.is_empty()
            && rig.chains.is_empty(),
        "component '{}' fitted_plate must follow exactly one joint: use rigid_single_joint or articulated_rigid with rig.joint and no deform regions or chains",
        comp.id
    );
    Ok(())
}

/// A material declared rigid must follow one joint, whatever the geometry.
pub fn validate_stiffness(recipe: &ResolvedRecipe, comp: &ComponentRecipe) -> Result<()> {
    let names = std::iter::once(&comp.material)
        .chain(comp.decorations.iter().filter_map(|d| d.material.as_ref()));
    let rigid = names
        .filter_map(|n| recipe.materials.get(n))
        .any(|m| m.stiffness == Some(crate::recipe::Stiffness::Rigid));
    let bends = match &comp.rig {
        Some(rig) => !matches!(
            rig.mode.as_str(),
            "rigid_single_joint" | "articulated_rigid"
        ),
        None => match &comp.geometry {
            GeometrySpec::SurfaceConformingStrip(s) => s.inherit_skin_weights,
            GeometrySpec::TailoredTorso(_)
            | GeometrySpec::TailoredLower(_)
            | GeometrySpec::TailoredArm(_) => true,
            _ => false,
        },
    };
    ensure!(
        !(rigid && bends),
        "component '{}' uses a rigid material but would deform; bind it with rigid_single_joint or articulated_rigid",
        comp.id
    );
    Ok(())
}

pub fn swap_side(name: &str) -> String {
    if name.contains("Left") {
        name.replace("Left", "Right")
    } else {
        name.replace("Right", "Left")
    }
}

/// Animation is not symmetric, so fit each side of a mirrored plate itself.
pub fn expand_mirrors(recipe: &mut ResolvedRecipe) {
    let twins: BTreeMap<String, String> = recipe
        .components
        .iter()
        .filter(|c| matches!(c.geometry, GeometrySpec::FittedPlate(_)))
        .filter_map(|c| Some((c.id.clone(), c.mirror.as_ref()?.as_id.clone())))
        .collect();
    let mut out = Vec::with_capacity(recipe.components.len());
    for mut comp in std::mem::take(&mut recipe.components) {
        let GeometrySpec::FittedPlate(_) = &comp.geometry else {
            out.push(comp);
            continue;
        };
        // An unsupported axis is reported by ordinary recipe validation.
        let Some(mirror) = comp.mirror.take_if(|m| m.axis == "x") else {
            out.push(comp);
            continue;
        };
        let mut twin = comp.clone();
        twin.id = mirror.as_id;
        if let Some(j) = twin.anchor.as_mut().and_then(|a| a.joint.as_mut()) {
            *j = swap_side(j);
        }
        if let Some(rig) = &mut twin.rig {
            for j in [&mut rig.joint, &mut rig.driving_joint]
                .into_iter()
                .flatten()
            {
                *j = swap_side(j);
            }
            if let Some(p) = &mut rig.pivot {
                p[0] = -p[0];
            }
        }
        if let GeometrySpec::FittedPlate(spec) = &mut twin.geometry {
            spec.axis.from = swap_side(&spec.axis.from);
            spec.axis.to = swap_side(&spec.axis.to);
            spec.arc_deg = [-spec.arc_deg[1], -spec.arc_deg[0]];
            spec.trim.reverse();
            for t in &mut spec.trim {
                t[0] = -t[0];
            }
            if let Some(o) = &mut spec.overlap
                && let Some(id) = twins.get(&o.component)
            {
                o.component = id.clone();
            }
        }
        out.push(comp);
        out.push(twin);
    }
    recipe.components = out;
}

fn hops(a: &str, b: &str) -> usize {
    let chain = |name: &str| {
        let mut out = vec![name.to_string()];
        while let Some(p) = LAS66_JOINTS
            .iter()
            .find(|j| j.name == out[out.len() - 1])
            .and_then(|j| j.parent)
            .or_else(|| {
                let pivot = EQUIPMENT_PIVOTS
                    .iter()
                    .find(|p| p.name == out[out.len() - 1]);
                pivot.map(|p| p.base)
            })
        {
            out.push(p.to_string());
        }
        out
    };
    let (a, b) = (chain(a), chain(b));
    a.iter()
        .enumerate()
        .find_map(|(i, n)| b.iter().position(|m| m == n).map(|j| i + j))
        .unwrap_or(usize::MAX)
}

/// Cylinder about a joint axis, optionally ending in a dome.
struct Frame {
    origin: Vec3,
    axis: Vec3,
    zero: Vec3,
    side: Vec3,
    length: f64,
    /// Center of the dome along the axis.
    cap: Option<f64>,
}

struct Polar {
    s: f64,
    theta: f64,
    radius: f64,
    ray: (Vec3, Vec3),
}

impl Frame {
    fn new(m: &Measurements, spec: &PlateSpec) -> Result<Self> {
        let origin = m.joint(&spec.axis.from)?;
        let to = m.joint(&spec.axis.to)?;
        let length = dist(origin, to);
        ensure!(length > 1., "fitted_plate axis joints coincide");
        let axis = unit(sub(to, origin));
        let hint = match spec.axis.reference {
            Reference::Front => [0., 0., 1.],
            Reference::Back => [0., 0., -1.],
            Reference::Up => [0., 1., 0.],
        };
        let flat = sub(hint, mul(axis, dot(hint, axis)));
        ensure!(
            len(flat) > 0.2,
            "fitted_plate reference direction runs along its axis"
        );
        let zero = unit(flat);
        Ok(Self {
            origin,
            axis,
            zero,
            side: cross(axis, zero),
            length,
            cap: (spec.dome_deg > 0.).then_some(spec.span[1] * length),
        })
    }

    fn radial(&self, theta: f64) -> Vec3 {
        add(mul(self.zero, theta.cos()), mul(self.side, theta.sin()))
    }

    fn at(&self, s: f64) -> Vec3 {
        add(self.origin, mul(self.axis, s))
    }

    fn polar(&self, p: Vec3) -> Polar {
        let rel = sub(p, self.origin);
        let s = dot(rel, self.axis);
        let (x, z) = (dot(rel, self.side), dot(rel, self.zero));
        let theta = x.atan2(z);
        if let Some(cap) = self.cap.filter(|&c| s > c) {
            let v = sub(rel, mul(self.axis, cap));
            return Polar {
                s,
                theta,
                radius: len(v),
                ray: (self.at(cap), unit(v)),
            };
        }
        Polar {
            s,
            theta,
            radius: x.hypot(z),
            ray: (self.at(s), self.radial(theta)),
        }
    }
}

/// Fixed grid with one free radius per logical vertex.
struct Grid {
    /// Ray origin, ray direction, arc angle and axial position per variable.
    rays: Vec<(Vec3, Vec3, f64, f64)>,
    radius: Vec<f64>,
    /// Variable index by row and column, including the repeated seam column.
    ids: Vec<Vec<usize>>,
    closed: bool,
    arc: [f64; 2],
    cylinder_rows: usize,
}

fn cross_ray(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f64> {
    let (e, f) = (sub(b, a), sub(c, a));
    let h = cross(d, f);
    let det = dot(e, h);
    if det.abs() < 1e-9 {
        return None;
    }
    let rel = sub(o, a);
    let u = dot(rel, h) / det;
    let q = cross(rel, e);
    let v = dot(d, q) / det;
    (u >= -1e-6 && v >= -1e-6 && u + v <= 1. + 1e-6).then(|| dot(f, q) / det)
}

impl Grid {
    fn new(frame: &Frame, spec: &PlateSpec, edges: &[[f64; 2]]) -> Self {
        let arc = spec.arc_deg.map(rad);
        let closed = spec.closed();
        let mut grid = Self {
            rays: vec![],
            radius: vec![],
            ids: vec![],
            closed,
            arc,
            cylinder_rows: spec.rows,
        };
        let distinct = spec.columns + usize::from(!closed);
        for row in 0..=spec.rows {
            let t = row as f64 / spec.rows as f64;
            let mut ids = Vec::new();
            for (col, edge) in edges.iter().enumerate().take(distinct) {
                let theta = arc[0] + (arc[1] - arc[0]) * col as f64 / spec.columns as f64;
                let [s0, s1] = spec.limits(deg(theta)).map(|v| v * frame.length);
                let (s0, s1) = (s0 - edge[0], s1 + edge[1]);
                let s = s0 + (s1 - s0) * t;
                ids.push(grid.rays.len());
                grid.rays.push((frame.at(s), frame.radial(theta), theta, s));
            }
            grid.ids.push(ids);
        }
        if let Some(cap) = frame.cap {
            let steps = (spec.dome_deg / 30.).ceil().max(1.) as usize;
            for step in 1..=steps {
                let up = rad(spec.dome_deg * step as f64 / steps as f64);
                let s = cap + 1.;
                if up > PI_2 - 1e-6 {
                    let id = grid.rays.len();
                    grid.rays.push((frame.at(cap), frame.axis, 0., s));
                    grid.ids.push(vec![id; distinct]);
                    continue;
                }
                let mut ids = Vec::new();
                for col in 0..distinct {
                    let theta = arc[0] + (arc[1] - arc[0]) * col as f64 / spec.columns as f64;
                    ids.push(grid.rays.len());
                    let d = add(
                        mul(frame.radial(theta), up.cos()),
                        mul(frame.axis, up.sin()),
                    );
                    grid.rays.push((frame.at(cap), d, theta, s));
                }
                grid.ids.push(ids);
            }
        }
        if closed {
            for row in &mut grid.ids {
                row.push(row[0]);
            }
        }
        grid.radius = vec![0.; grid.rays.len()];
        grid
    }

    fn columns(&self) -> usize {
        self.ids[0].len() - 1
    }

    fn point(&self, id: usize) -> Vec3 {
        let (o, d, ..) = self.rays[id];
        add(o, mul(d, self.radius[id]))
    }

    fn column_of(&self, theta: f64) -> Option<usize> {
        let mut t = theta - self.arc[0];
        if self.closed {
            t = t.rem_euclid(TAU);
        }
        let step = (self.arc[1] - self.arc[0]) / self.columns() as f64;
        if t < 0. || t > self.arc[1] - self.arc[0] {
            return None;
        }
        Some(((t / step) as usize).min(self.columns() - 1))
    }

    /// Distance to the plate along a ray, with the face it strikes.
    fn strike(&self, col: usize, (o, d): (Vec3, Vec3)) -> Option<(f64, [usize; 3])> {
        for rows in self.ids.windows(2) {
            let (a, b) = (rows[0][col], rows[0][col + 1]);
            let (c, e) = (rows[1][col + 1], rows[1][col]);
            for f in [[a, b, c], [a, c, e]] {
                if f[0] != f[1]
                    && f[1] != f[2]
                    && f[0] != f[2]
                    && let Some(t) = cross_ray(o, d, f.map(|i| self.point(i)))
                    && t > 0.
                {
                    return Some((t, f));
                }
            }
        }
        None
    }

    fn neighbours(&self) -> Vec<BTreeSet<usize>> {
        let mut out = vec![BTreeSet::new(); self.rays.len()];
        let mut join = |a: usize, b: usize| {
            if a != b {
                out[a].insert(b);
                out[b].insert(a);
            }
        };
        for (i, row) in self.ids.iter().enumerate() {
            for w in row.windows(2) {
                join(w[0], w[1]);
            }
            if let Some(next) = self.ids.get(i + 1) {
                for (&a, &b) in row.iter().zip(next) {
                    join(a, b);
                }
            }
        }
        out
    }

    /// Bridge hollows around each section so the plate stays convex, as beaten
    /// metal is. Only raises vertices, so it cannot lose clearance.
    fn bridge(&mut self) {
        let n = self.columns();
        for row in &self.ids[..=self.cylinder_rows] {
            let theta: Vec<_> = row.iter().map(|&i| self.rays[i].2).collect();
            let r: Vec<_> = row.iter().map(|&i| self.radius[i]).collect();
            let step = (self.arc[1] - self.arc[0]) / n as f64;
            let widest = ((3. / step) as usize).min(n);
            for i in 0..row.len() {
                for width in 2..=widest {
                    for left in 1..width {
                        let right = width - left;
                        let (j, k) = if self.closed {
                            ((i + n - left) % n, (i + right) % n)
                        } else if left <= i && i + right <= n {
                            (i - left, i + right)
                        } else {
                            continue;
                        };
                        let turn = |t: f64| t.rem_euclid(TAU);
                        let (a, b) = (turn(theta[i] - theta[j]), turn(theta[k] - theta[i]));
                        let chord = r[j] * r[k] * (a + b).sin() / (r[j] * a.sin() + r[k] * b.sin());
                        self.radius[row[i]] = self.radius[row[i]].max(chord);
                    }
                }
            }
        }
    }

    /// Lift faces until every target lies underneath. Never lowers a vertex.
    fn raise(&mut self, targets: &[Target]) -> f64 {
        let mut worst = 0.;
        for _ in 0..40 {
            worst = 0.0_f64;
            let mut lift = vec![0.0_f64; self.radius.len()];
            for t in targets {
                if let Some((r, face)) = self.strike(t.col, t.ray) {
                    let short = t.need - r;
                    if short > 0.02 {
                        worst = worst.max(short);
                        for i in face {
                            lift[i] = lift[i].max(short + 0.01);
                        }
                    }
                }
            }
            if worst == 0. {
                break;
            }
            for (r, l) in self.radius.iter_mut().zip(lift) {
                *r += l;
            }
        }
        worst
    }
}

const PI_2: f64 = std::f64::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
struct Target {
    bin: u32,
    col: usize,
    ray: (Vec3, Vec3),
    need: f64,
}

/// A rest point carried by up to three skinned vertices.
#[derive(Clone, Copy)]
struct Support {
    corners: [(u32, f64); 3],
}

/// Skinned geometry near one plate, holding only the vertices it needs.
struct Source {
    rest: Vec<Vec3>,
    /// Weights of vertex `v` are `weights[first[v]..first[v + 1]]`.
    first: Vec<u32>,
    weights: Vec<(u16, f64)>,
    supports: Vec<Support>,
    /// Faces that must stay clear of the plate edges.
    faces: Vec<[u32; 3]>,
}

fn dominant(ws: &[(u16, f64)]) -> Option<u16> {
    ws.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0)
}

fn blend(verts: &[Vec3], s: &Support) -> Vec3 {
    s.corners
        .iter()
        .fold([0.; 3], |p, &(v, w)| add(p, mul(verts[v as usize], w)))
}

impl Source {
    fn new(
        verts: &[Vec3],
        weights: &[Vec<(u16, f64)>],
        mut supports: Vec<Support>,
        mut faces: Vec<[u32; 3]>,
    ) -> Self {
        let mut out = Self {
            rest: vec![],
            first: vec![0],
            weights: vec![],
            supports: vec![],
            faces: vec![],
        };
        let mut slot = vec![u32::MAX; verts.len()];
        let used = supports.iter_mut().flat_map(|s| &mut s.corners);
        for v in used.map(|c| &mut c.0).chain(faces.iter_mut().flatten()) {
            let i = *v as usize;
            if slot[i] == u32::MAX {
                slot[i] = out.rest.len() as u32;
                out.rest.push(verts[i]);
                out.weights.extend(&weights[i]);
                out.first.push(out.weights.len() as u32);
            }
            *v = slot[i];
        }
        (out.supports, out.faces) = (supports, faces);
        out
    }

    /// Skin every vertex with joint matrices already relative to the plate.
    fn skin(&self, joints: &[Rigid], out: &mut Vec<Vec3>) {
        out.clear();
        out.extend(self.rest.iter().enumerate().map(|(v, &p)| {
            let ws = &self.weights[self.first[v] as usize..self.first[v + 1] as usize];
            ws.iter().fold([0.; 3], |q, &(j, w)| {
                add(q, mul(apply(&joints[j as usize], p), w))
            })
        }));
    }
}

/// Highest target per small bin of the plate's surface.
struct Targets {
    slot: Vec<u32>,
    list: Vec<Target>,
}

const BIN_RAD: f64 = 0.02;
const BIN_MM: f64 = 1.5;
const ARC_BINS: usize = 316;
const AXIS_BINS: usize = 512;

impl Targets {
    fn new() -> Self {
        Self {
            slot: vec![u32::MAX; ARC_BINS * AXIS_BINS],
            list: vec![],
        }
    }

    fn add(&mut self, t: Target) {
        let s = &mut self.slot[t.bin as usize];
        if *s == u32::MAX {
            *s = self.list.len() as u32;
            self.list.push(t);
        } else if t.need > self.list[*s as usize].need {
            self.list[*s as usize] = t;
        }
    }
}

// Axial and angular reach beyond the outline from which moving skin or
// cloth can slide beneath a plate.
const PAD_MM: f64 = 80.;
const PAD_RAD: f64 = 0.8;
/// Longest spacing of samples on sparse garment faces.
const SAMPLE_MM: f64 = 10.;

/// Fitted plate, plus what an overlapping neighbour needs to know about it.
pub struct Fitted {
    pub mesh: RenderMesh,
    pub info: Value,
}

struct Problem<'a> {
    spec: &'a PlateSpec,
    joint: usize,
    world: &'a FitWorld,
    frame: Frame,
    /// On the body centre line with a symmetric arc.
    centred: bool,
    sources: Vec<Source>,
    /// Joint matrices of every pose relative to the plate's own joint.
    relative: Vec<Vec<Rigid>>,
}

impl Problem<'_> {
    fn targets(&self, grid: &Grid, points: impl Iterator<Item = Vec3>, out: &mut Targets) {
        let margin = self.spec.clearance_mm + self.spec.thickness_mm;
        let start = grid.ids[0].iter().map(|&i| grid.rays[i].3);
        let lowest = start.fold(f64::INFINITY, f64::min) - margin;
        for p in points {
            let mut q = self.frame.polar(p);
            let mut theta = q.theta;
            // A plate edge also needs room to its side.
            if !grid.closed {
                let slack = margin / q.radius.max(1.);
                let [a, b] = grid.arc;
                if theta < a && theta > a - slack {
                    theta = a + 1e-6;
                } else if theta > b && theta < b + slack {
                    theta = b - 1e-6;
                }
            }
            let Some(col) = grid.column_of(theta) else {
                continue;
            };
            let on_dome = self.frame.cap.is_some_and(|c| q.s > c);
            if !on_dome {
                let step = (grid.arc[1] - grid.arc[0]) / grid.columns() as f64;
                let u = ((theta - grid.arc[0]).rem_euclid(TAU) / step - col as f64).clamp(0., 1.);
                let edge = |row: usize| {
                    let [a, b] = [col, col + 1].map(|c| grid.rays[grid.ids[row][c]].3);
                    a + (b - a) * u
                };
                let (lo, hi) = (edge(0), edge(grid.cylinder_rows));
                if q.s < lo - margin || (q.s > hi + margin && self.frame.cap.is_none()) {
                    continue;
                }
                let s = q.s.max(lo + 1e-3);
                let s = if self.frame.cap.is_some() {
                    s
                } else {
                    s.min(hi - 1e-3)
                };
                q.ray = (self.frame.at(s), self.frame.radial(theta));
            }
            let need = q.radius + margin;
            // The dome keeps its own bins past the cylinder.
            let along = (q.s - lowest) / BIN_MM;
            let around = (theta - grid.arc[0]).rem_euclid(TAU) / BIN_RAD;
            let bin = (around as usize).min(ARC_BINS - 1) * AXIS_BINS
                + (along.max(0.) as usize).min(AXIS_BINS - 1);
            out.add(Target {
                bin: bin as u32,
                col,
                ray: q.ray,
                need,
            });
        }
    }

    /// Convex rest contour, so the plate bridges hollows instead of
    /// following skin detail.
    fn contour(&self, grid: &mut Grid, rest: &[Vec3], edges: &[[f64; 2]]) {
        let spec = self.spec;
        let grown = |k: usize| edges.iter().map(|e| e[k]).fold(0.0_f64, f64::max);
        let extend = [grown(0), grown(1)];
        let polar: Vec<_> = rest
            .iter()
            .map(|&p| (p, self.frame.polar(p)))
            .filter(|(_, q)| {
                let [a, b] = grid.arc;
                let near = grid.closed || (q.theta > a - 0.35 && q.theta < b + 0.35);
                let [lo, hi] = spec.limits(deg(q.theta)).map(|v| v * self.frame.length);
                near && q.s > lo - extend[0] - 12.
                    && (self.frame.cap.is_some() || q.s < hi + extend[1] + 12.)
            })
            .collect();
        let rows = grid.ids.len();
        for row in 0..rows {
            let t = (row as f64 / grid.cylinder_rows as f64).min(1.);
            let ease = spec.ease_mm[0] + (spec.ease_mm[1] - spec.ease_mm[0]) * t;
            let margin = spec.clearance_mm + spec.thickness_mm + ease;
            for id in grid.ids[row].clone() {
                let (o, d, _, s) = grid.rays[id];
                let dome = row > grid.cylinder_rows;
                let mut r = 0.0_f64;
                if dome {
                    for (p, q) in &polar {
                        if q.s > self.frame.cap.unwrap_or_default() - 5.
                            && dot(unit(sub(*p, o)), d) > 0.85
                        {
                            r = r.max(dot(sub(*p, o), d));
                        }
                    }
                } else {
                    let band = (spec.limits(0.)[1] - spec.limits(0.)[0]) * self.frame.length
                        / spec.rows as f64
                        * 0.5;
                    let local: Vec<_> = polar
                        .iter()
                        .filter(|(_, q)| (q.s - s).abs() < band.max(10.))
                        .map(|(p, _)| sub(*p, o))
                        .collect();
                    if !local.is_empty() {
                        let across = cross(self.frame.axis, d);
                        r = f64::INFINITY;
                        for i in -12..=12 {
                            let tilt = rad(5. * i as f64);
                            let n = add(mul(d, tilt.cos()), mul(across, tilt.sin()));
                            let support = local
                                .iter()
                                .map(|&p| dot(p, n))
                                .fold(f64::NEG_INFINITY, f64::max);
                            r = r.min(support.max(0.) / tilt.cos());
                        }
                    }
                }
                grid.radius[id] = grid.radius[id].max(r + margin);
            }
        }
        // A row beyond the last supporting surface continues its neighbour.
        let bare = |g: &Grid, row: usize, col: usize| g.radius[g.ids[row][col]] < 15.;
        for col in 0..grid.ids[0].len() {
            for row in (0..self.spec.rows).rev() {
                if bare(grid, row, col) {
                    grid.radius[grid.ids[row][col]] = grid.radius[grid.ids[row + 1][col]];
                }
            }
            for row in 1..=self.spec.rows {
                if bare(grid, row, col) {
                    grid.radius[grid.ids[row][col]] = grid.radius[grid.ids[row - 1][col]];
                }
            }
        }
        // Tension along the axis, moving outward only.
        for _ in 0..2 {
            let prev = grid.radius.clone();
            for i in 1..rows - 1 {
                for col in 0..grid.ids[i].len() {
                    let [a, b, c] = [i - 1, i, i + 1].map(|r| grid.ids[r][col]);
                    let pull = (prev[a] + prev[c]) * 0.5 - prev[b];
                    grid.radius[b] = grid.radius[b].max(prev[b] + 0.5 * pull);
                }
            }
        }
        for (id, &(_, _, theta, s)) in grid.rays.iter().enumerate() {
            let on_axis = self.frame.cap.is_some_and(|c| s > c);
            let keel = (1. - theta.abs() / 0.6).max(0.);
            let [lo, hi] = spec.limits(deg(theta)).map(|v| v * self.frame.length);
            let near = |d: f64| (1. - d.abs() / 25.).max(0.);
            let end = if self.frame.cap.is_some() {
                0.
            } else {
                spec.flare_mm[1] * near(hi - s)
            };
            if !on_axis {
                grid.radius[id] += spec.ridge_mm * keel + spec.flare_mm[0] * near(s - lo) + end;
            }
        }
    }

    fn solve(&self, edges: &[[f64; 2]]) -> Result<(Grid, Value)> {
        let mut grid = Grid::new(&self.frame, self.spec, edges);
        let rest: Vec<Vec3> = self
            .sources
            .iter()
            .flat_map(|s| s.supports.iter().map(|p| blend(&s.rest, p)))
            .collect();
        ensure!(rest.len() >= 12, "plate region holds no supporting surface");
        self.contour(&mut grid, &rest, edges);
        let mut fixed = Targets::new();
        self.targets(&grid, rest.iter().copied(), &mut fixed);
        let short = grid.raise(&fixed.list);
        ensure!(
            short < 0.1,
            "plate cannot clear its support at rest ({short:.2} mm short)"
        );
        let base = grid.radius.clone();
        // The swept envelope: every support in every pose, seen from the
        // joint carrying the plate.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let batch = self.relative.len().div_ceil(threads.min(16)).max(1);
        let mut swept = Targets::new();
        std::thread::scope(|scope| {
            let grid = &grid;
            let work: Vec<_> = self
                .relative
                .chunks(batch)
                .map(|poses| {
                    scope.spawn(move || {
                        let mut found = Targets::new();
                        let mut verts = vec![];
                        for joints in poses {
                            for source in &self.sources {
                                source.skin(joints, &mut verts);
                                let points = source.supports.iter().map(|s| blend(&verts, s));
                                self.targets(grid, points, &mut found);
                            }
                        }
                        found.list
                    })
                })
                .collect();
            // Merge in pose order, so the thread count never changes the fit.
            for w in work {
                for t in w.join().expect("plate sweep thread") {
                    swept.add(t);
                }
            }
        });
        let limit = self.spec.max_lift_mm;
        let mut wanted = 0.0_f64;
        let moving: Vec<_> = swept
            .list
            .into_iter()
            .filter_map(|mut t| {
                let (r, _) = grid.strike(t.col, t.ray)?;
                // Out of reach: a limb passing in front, not support.
                if t.need > r + 2. * limit {
                    return None;
                }
                wanted = wanted.max(t.need - r);
                t.need = t.need.min(r + limit);
                Some(t)
            })
            .collect();
        grid.raise(&moving);
        // Spread local lifts so a moving fold does not leave a dent.
        let around = grid.neighbours();
        for _ in 0..2 {
            let lift: Vec<_> = grid.radius.iter().zip(&base).map(|(r, b)| r - b).collect();
            for (i, near) in around.iter().enumerate() {
                let mean = near.iter().map(|&n| lift[n]).sum::<f64>() / near.len().max(1) as f64;
                grid.radius[i] = base[i] + lift[i].max(mean);
            }
        }
        grid.bridge();
        let lift = grid
            .radius
            .iter()
            .zip(&base)
            .map(|(r, b)| r - b)
            .fold(0.0_f64, f64::max);
        let info = json!({
            "swept_samples": self.world.poses.samples.len(),
            "support_points": rest.len(),
            "motion_lift_mm": round_to(lift, 3),
            "motion_shortfall_mm": round_to((wanted - limit).max(0.), 3),
        });
        Ok((grid, info))
    }

    /// Cut `edges` back where stored motion drives a plate edge into the body
    /// or a layer beneath. Contacts deeper than the allowance stay for the
    /// clip sweep to report. Returns whether anything was cut.
    fn relieve(&self, grid: &Grid, fixed: [bool; 2], edges: &mut [[f64; 2]]) -> bool {
        let shell = shell(grid, self.spec.thickness_mm, "", "");
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &shell.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let limits =
            |col: usize| [0, grid.cylinder_rows].map(|row| grid.rays[grid.ids[row][col]].3);
        let relieve_poses = |poses: &[Vec<Rigid>]| {
            let mut cut = vec![[0.0_f64; 2]; edges.len()];
            let (mut verts, mut near) = (vec![], vec![]);
            for joints in poses {
                for source in &self.sources {
                    source.skin(joints, &mut verts);
                    near.clear();
                    near.extend(source.faces.iter().filter(|f| {
                        let p = f.map(|v| verts[v as usize]);
                        (0..3).all(|k| {
                            p.iter().any(|q| q[k] <= hi[k]) && p.iter().any(|q| q[k] >= lo[k])
                        })
                    }));
                    if near.is_empty() {
                        continue;
                    }
                    let mut hits = BTreeSet::new();
                    crate::report::visit_intersections(
                        &verts,
                        &near,
                        &shell.verts,
                        &shell.faces,
                        10_000,
                        |face, _| {
                            hits.insert(face);
                        },
                    );
                    for face in hits {
                        let p = near[face].map(|v| verts[v as usize]);
                        let n = (dist(p[0], p[1]).max(dist(p[1], p[2])).max(dist(p[2], p[0])) / 4.)
                            .ceil()
                            .clamp(1., 32.) as usize;
                        for i in 0..=n {
                            for j in 0..=n - i {
                                let [u, v] = [i, j].map(|k| k as f64 / n as f64);
                                let at =
                                    add(mul(p[0], 1. - u - v), add(mul(p[1], u), mul(p[2], v)));
                                let q = self.frame.polar(at);
                                let Some(col) = grid.column_of(q.theta) else {
                                    continue;
                                };
                                let Some((r, _)) = grid.strike(col, q.ray) else {
                                    continue;
                                };
                                if (r - q.radius).abs() > self.spec.thickness_mm + 4. {
                                    continue;
                                }
                                for c in [col, col + 1] {
                                    let [s0, s1] = limits(c);
                                    let deep = [q.s - s0, s1 - q.s].map(|d| d.max(0.) + 3.);
                                    let end =
                                        usize::from(fixed[0] || (!fixed[1] && deep[1] < deep[0]));
                                    if !fixed[end]
                                        && deep[end] - edges[c][end] <= self.spec.relief_mm
                                    {
                                        cut[c][end] = cut[c][end].max(deep[end]);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            cut
        };
        // Cuts merge by maximum, so the split across threads does not matter.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let batch = self.relative.len().div_ceil(threads.min(16)).max(1);
        let mut cut = vec![[0.0_f64; 2]; edges.len()];
        std::thread::scope(|scope| {
            let relieve_poses = &relieve_poses;
            let work: Vec<_> = self
                .relative
                .chunks(batch)
                .map(|poses| scope.spawn(move || relieve_poses(poses)))
                .collect();
            for w in work {
                let part = w.join().expect("plate relief thread");
                for (c, p) in cut.iter_mut().zip(part) {
                    *c = [c[0].max(p[0]), c[1].max(p[1])];
                }
            }
        });
        if grid.closed {
            let last = cut.len() - 1;
            let both = [0, 1].map(|k| cut[0][k].max(cut[last][k]));
            (cut[0], cut[last]) = (both, both);
        }
        // A plate on the centre line keeps matching sides, so a motion that
        // raises one arm does not leave a lopsided outline.
        if self.centred {
            for c in 0..cut.len() / 2 {
                let other = cut.len() - 1 - c;
                let both = [0, 1].map(|k| cut[c][k].max(cut[other][k]));
                (cut[c], cut[other]) = (both, both);
            }
        }
        // Taper each cut along the edge so it stays a clean line, and leave a
        // usable strip of metal.
        const STEP_MM: f64 = 4.;
        let mut changed = false;
        // How far each column would end up cut back, counting earlier rounds.
        let total: Vec<[f64; 2]> = cut
            .iter()
            .zip(edges.iter())
            .map(|(c, e)| [0, 1].map(|k| if c[k] > 0. { c[k] - e[k] } else { 0. }))
            .collect();
        for (c, e) in edges.iter_mut().enumerate() {
            let [s0, s1] = limits(c);
            let mut room = (s1 - s0 - 15.).max(0.);
            for k in 0..2 {
                let want = total
                    .iter()
                    .enumerate()
                    .map(|(n, v)| v[k] - STEP_MM * n.abs_diff(c) as f64)
                    .fold(0., f64::max);
                let want = (want + e[k]).min(room);
                if want > 0.5 {
                    e[k] -= want;
                    room -= want;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Least cover over the neighbour's near edge, across all poses.
    fn cover(&self, grid: &Grid, edge: &[Vec3], neighbour: usize, below: bool) -> Result<f64> {
        let mut least = f64::INFINITY;
        let rest = vec![
            [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];
            self.joint.max(neighbour) + 1
        ];
        for pose in std::iter::once(&rest).chain(&self.world.poses.samples) {
            let back = inverse(&pose[self.joint]);
            for w in edge.windows(2) {
                for t in [0., 0.5, 1.] {
                    let p = apply(&back, apply(&pose[neighbour], lerp(w[0], w[1], t)));
                    let q = self.frame.polar(p);
                    let Some(col) = grid.column_of(q.theta) else {
                        continue;
                    };
                    let row = if below { 0 } else { grid.cylinder_rows };
                    let [a, b] = [col, col + 1].map(|c| grid.rays[grid.ids[row][c]].3);
                    let step = (grid.arc[1] - grid.arc[0]) / grid.columns() as f64;
                    let u = (q.theta - grid.arc[0]).rem_euclid(TAU) / step - col as f64;
                    let own = a + (b - a) * u;
                    least = least.min(if below { q.s - own } else { own - q.s });
                }
            }
        }
        ensure!(least.is_finite(), "overlapping plates share no arc");
        Ok(least)
    }
}

/// Fingerprint of everything in `layers` that can shape or touch plates riding
/// on `plates`. Equal fingerprints fit the same plates to the same result.
/// `near` bounds the plates at rest, where any contact is reported.
pub fn surroundings(
    plates: &[String],
    joints: &[String],
    layers: &[OccupiedLayer],
    near: Option<[f64; 6]>,
) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let used: BTreeSet<u16> = layers
        .iter()
        .flat_map(|l| l.weights.iter().flatten().map(|w| w.0))
        .collect();
    let carries: Vec<bool> = (0..joints.len())
        .map(|j| used.contains(&(j as u16)) && plates.iter().any(|p| bears(p, &joints[j], 3)))
        .collect();
    let mut hash = DefaultHasher::new();
    for layer in layers {
        (&layer.name, layer.solid).hash(&mut hash);
        let mut wanted = vec![false; layer.verts.len()];
        for f in &layer.faces {
            let p = f.map(|v| layer.verts[v as usize]);
            let beneath = f.iter().all(|&v| {
                let ws = &layer.weights[v as usize];
                ws.iter().any(|w| carries[w.0 as usize])
            });
            let beside = near.is_some_and(|b| {
                (0..3).all(|k| p.iter().any(|q| q[k] >= b[k]) && p.iter().any(|q| q[k] <= b[k + 3]))
            });
            if beneath || beside {
                f.hash(&mut hash);
                f.iter().for_each(|&v| wanted[v as usize] = true);
            }
        }
        for v in (0..wanted.len()).filter(|&v| wanted[v]) {
            layer.verts[v].map(f64::to_bits).hash(&mut hash);
            for (j, w) in &layer.weights[v] {
                (j, w.to_bits()).hash(&mut hash);
            }
        }
    }
    hash.finish()
}

/// Whether what moves with `joint` can hold up a plate on `plate`: it is at
/// most `reach` joints away and not on the other side of the body.
fn bears(plate: &str, joint: &str, reach: usize) -> bool {
    let other = ["Left", "Right"].into_iter().find(|s| plate.contains(s));
    let other = other.map(swap_side);
    hops(plate, joint) <= reach && other.is_none_or(|s| !joint.contains(&s))
}

/// Joints a plate may follow, in palette order. Rest-only fits have no
/// poses, so the equipment pivots are appended here.
pub fn plate_joints(context: &BodySurfaceContext, world: &FitWorld) -> Vec<String> {
    if !world.poses.joints.is_empty() {
        return world.poses.joints.clone();
    }
    let pivots = EQUIPMENT_PIVOTS.iter().map(|p| p.name.to_string());
    context.joint_names.iter().cloned().chain(pivots).collect()
}

/// Split a face into samples no further apart than `SAMPLE_MM`.
fn sample_face(f: [u32; 3], p: [Vec3; 3], out: &mut Vec<Support>) {
    let longest = dist(p[0], p[1]).max(dist(p[1], p[2])).max(dist(p[2], p[0]));
    let n = (longest / SAMPLE_MM).ceil().clamp(1., 24.) as usize;
    for i in 0..=n {
        for j in 0..=n - i {
            let [u, v] = [i, j].map(|k| k as f64 / n as f64);
            out.push(Support {
                corners: [(f[0], 1. - u - v), (f[1], u), (f[2], v)],
            });
        }
    }
}

/// Fit one plate. `earlier` lists plates already built for this recipe with
/// their single joint and `[start, end]` edges, by component id.
#[allow(clippy::too_many_arguments)]
pub fn build(
    body: &BodySurfaceIndex<'_>,
    m: &Measurements,
    spec: &PlateSpec,
    joint_name: &str,
    material: &str,
    name: &str,
    world: &FitWorld,
    earlier: &mut BTreeMap<String, PlateEdges>,
) -> Result<Fitted> {
    let context = body.context;
    let names = &plate_joints(context, world);
    let find = |n: &str| names.iter().position(|j| j == n);
    let joint = find(joint_name).with_context(|| format!("unknown plate joint {joint_name}"))?;
    let mut frame = Frame::new(m, spec)?;
    let remap: Vec<u16> = context
        .joint_names
        .iter()
        .map(|n| {
            find(n)
                .map(|i| i as u16)
                .with_context(|| format!("pose data lacks joint {n}"))
        })
        .collect::<Result<_>>()?;
    let body_weights: Vec<Vec<(u16, f64)>> = context
        .weights
        .iter()
        .map(|ws| {
            ws.iter()
                .map(|&(j, w)| (remap[j as usize], w as f64))
                .collect()
        })
        .collect();
    let skin: BTreeSet<u32> = context.skin_faces.iter().flatten().copied().collect();
    ensure!(
        skin.iter()
            .all(|&v| body_weights.get(v as usize).is_some_and(|w| !w.is_empty())),
        "fitted_plate requires evaluated skin weights"
    );
    // Center the section on the limb or trunk segment between both joints.
    let on_segment: Vec<bool> = names
        .iter()
        .map(|n| {
            n != &spec.axis.to
                && hops(&spec.axis.from, n).saturating_add(hops(n, &spec.axis.to))
                    == hops(&spec.axis.from, &spec.axis.to)
        })
        .collect();
    let mut extent = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let [lo, hi] = spec.span.map(|v| v * frame.length);
    for &v in &skin {
        let j = dominant(&body_weights[v as usize]).unwrap_or_default();
        let rel = sub(context.positions_mm[v as usize], frame.origin);
        let s = dot(rel, frame.axis);
        if on_segment[j as usize] && s > lo && s < hi.max(lo + 20.) {
            let (x, z) = (dot(rel, frame.side), dot(rel, frame.zero));
            extent = [
                extent[0].min(x),
                extent[1].max(x),
                extent[2].min(z),
                extent[3].max(z),
            ];
        }
    }
    if extent.iter().all(|v| v.is_finite()) {
        frame.origin = add(
            frame.origin,
            add(
                mul(frame.side, (extent[0] + extent[1]) * 0.5),
                mul(frame.zero, (extent[2] + extent[3]) * 0.5),
            ),
        );
    }
    // Only nearby anatomy can hold up a plate. A swinging arm in front of a
    // breastplate is a contact for the sweep to report, not a shape to fit.
    let central = !["Left", "Right"].iter().any(|s| joint_name.contains(s));
    let within =
        |reach: usize| -> Vec<bool> { names.iter().map(|n| bears(joint_name, n, reach)).collect() };
    let local = within(2);
    // A pauldron on the arm still has to ride over a breastplate.
    let stacked = within(3);
    let [a, b] = spec.arc_deg.map(rad);
    let reachable = |p: Vec3| {
        let q = frame.polar(p);
        let [lo, hi] = spec.limits(deg(q.theta)).map(|v| v * frame.length);
        q.s > lo - PAD_MM
            && (frame.cap.is_some() || q.s < hi + PAD_MM)
            && (spec.closed() || (q.theta > a - PAD_RAD && q.theta < b + PAD_RAD))
    };
    let mut sources = vec![];
    let supports = skin
        .iter()
        .filter(|&&v| {
            dominant(&body_weights[v as usize]).is_some_and(|j| local[j as usize])
                && reachable(context.positions_mm[v as usize])
        })
        .map(|&v| Support {
            corners: [(v, 1.), (v, 0.), (v, 0.)],
        })
        .collect();
    let edge_faces = |faces: &[[u32; 3]], verts: &[Vec3], weights: &[Vec<(u16, f64)>]| {
        let mut out = vec![];
        if spec.relief_mm > 0. {
            out.extend(faces.iter().copied().filter(|f| {
                f.iter()
                    .all(|&v| dominant(&weights[v as usize]).is_some_and(|j| stacked[j as usize]))
                    && f.iter()
                        .any(|&v| dist(verts[v as usize], frame.at(0.5 * (lo + hi))) < 400.)
            }));
        }
        out
    };
    sources.push(Source::new(
        &context.positions_mm,
        &body_weights,
        supports,
        edge_faces(&context.skin_faces, &context.positions_mm, &body_weights),
    ));
    let mut layer_weights = vec![];
    for layer in &world.layers {
        ensure!(
            layer.weights.len() == layer.verts.len(),
            "missing weights on {}",
            layer.name
        );
        let weights: Vec<Vec<(u16, f64)>> = layer
            .weights
            .iter()
            .map(|ws| ws.iter().map(|&(j, w)| (j, w as f64)).collect())
            .collect();
        let mut supports = vec![];
        for &f in &layer.faces {
            let p = f.map(|v| layer.verts[v as usize]);
            let relevant = if layer.solid { &stacked } else { &local };
            let near = f
                .iter()
                .all(|&v| dominant(&weights[v as usize]).is_some_and(|j| relevant[j as usize]));
            if near && (p.iter().any(|&q| reachable(q))) {
                sample_face(f, p, &mut supports);
            }
        }
        sources.push(Source::new(
            &layer.verts,
            &weights,
            supports,
            edge_faces(&layer.faces, &layer.verts, &weights),
        ));
        layer_weights.push(weights);
    }
    let problem = Problem {
        spec,
        joint,
        world,
        frame,
        centred: central && (a + b).abs() < 1e-6,
        sources,
        relative: world
            .poses
            .samples
            .iter()
            .map(|pose| {
                let back = inverse(&pose[joint]);
                pose.iter().map(|m| compose(&back, m)).collect()
            })
            .collect(),
    };
    // Growth of each edge past the authored outline, per grid column.
    let mut edges = vec![[0.0_f64; 2]; spec.columns + 1];
    // A closed crown has no end edge.
    let mut fixed = [false, spec.dome_deg > 0.];
    let (mut grid, mut fit) = problem.solve(&edges)?;
    let mut overlap = Value::Null;
    if let Some(o) = &spec.overlap {
        let other = earlier.get(&o.component).with_context(|| {
            format!(
                "overlap component '{}' must be a fitted_plate listed earlier",
                o.component
            )
        })?;
        let neighbour = find(&other.joint).context("unknown overlap joint")?;
        let mean = |edge: &[Vec3]| {
            edge.iter().map(|&p| problem.frame.polar(p).s).sum::<f64>() / edge.len().max(1) as f64
        };
        let [s0, s1] = spec.limits(0.).map(|v| v * problem.frame.length);
        let (e0, e1) = (mean(&other.edges[0]), mean(&other.edges[1]));
        // The neighbour sits toward the start of this plate, or toward its end.
        let below = (e0 + e1) < (s0 + s1);
        let near = &other.edges[usize::from((e1 > e0) == below)];
        let covering = usize::from(!below);
        fixed[covering] = true;
        let mut extended = 0.;
        let mut least = problem.cover(&grid, near, neighbour, below)?;
        let before = least;
        for _ in 0..3 {
            if least >= o.min_mm - 0.01 {
                break;
            }
            extended += o.min_mm - least + 0.5;
            edges.iter_mut().for_each(|e| e[covering] = extended);
            ensure!(
                extended <= 60.,
                "covering '{}' in motion needs more than 60 mm of extra plate",
                o.component
            );
            (grid, fit) = problem.solve(&edges)?;
            least = problem.cover(&grid, near, neighbour, below)?;
        }
        ensure!(
            least >= o.min_mm - 0.01,
            "cannot keep '{}' covered in motion: {least:.1} mm",
            o.component
        );
        overlap = json!({"component":o.component,"required_mm":o.min_mm,
            "authored_least_mm":round_to(before, 2),"least_mm":round_to(least, 2),
            "extended_mm":round_to(extended, 2)});
    }
    let before = edges.clone();
    if spec.relief_mm > 0. {
        for _ in 0..4 {
            if !problem.relieve(&grid, fixed, &mut edges) {
                break;
            }
            (grid, fit) = problem.solve(&edges)?;
        }
    }
    let relieved = [0, 1].map(|k| {
        let cut = before.iter().zip(&edges).map(|(b, e)| b[k] - e[k]);
        round_to(cut.fold(0.0_f64, f64::max), 2)
    });
    let edge = |row: usize| grid.ids[row].iter().map(|&i| grid.point(i)).collect();
    earlier.insert(
        name.to_string(),
        PlateEdges {
            joint: joint_name.to_string(),
            edges: [edge(0), edge(grid.ids.len() - 1)],
        },
    );
    let mesh = shell(&grid, spec.thickness_mm, material, name);
    let mut least = f64::INFINITY;
    let mut most = 0.0_f64;
    for &p in &mesh.verts {
        let hit = body.nearest_hit(p).context("missing plate support")?;
        let d = dot(sub(p, hit.point), hit.normal);
        least = least.min(d);
        most = most.max(d);
    }
    // Reject contact with whatever carries the plate. A forearm hanging beside
    // the hip in the bind pose says nothing about fit, so only report that.
    let mut elsewhere: BTreeMap<String, usize> = BTreeMap::new();
    let mut check =
        |label: &str, verts: &[Vec3], faces: &[[u32; 3]], carrier: &dyn Fn(u32) -> Option<u16>| {
            let mut touched: BTreeMap<&str, usize> = BTreeMap::new();
            crate::report::visit_intersections(
                verts,
                faces,
                &mesh.verts,
                &mesh.faces,
                10_000,
                |face, _| {
                    let joints = faces[face].map(|v| carrier(v).unwrap_or_default() as usize);
                    let first = names[joints[0]].as_str();
                    if joints.iter().any(|&j| local[j]) {
                        *touched.entry(first).or_default() += 1;
                    } else {
                        *elsewhere.entry(format!("{label}: {first}")).or_default() += 1;
                    }
                },
            );
            ensure!(
                touched.is_empty(),
                "plate intersects {label} at rest (triangle pairs by joint): {touched:?}"
            );
            Ok(())
        };
    check(
        "the body",
        &context.positions_mm,
        &context.skin_faces,
        &|v| dominant(&body_weights[v as usize]),
    )?;
    for (layer, weights) in world.layers.iter().zip(&layer_weights) {
        check(&layer.name, &layer.verts, &layer.faces, &|v| {
            dominant(&weights[v as usize])
        })?;
    }
    let info = json!({"operation":"fitted_plate","joint":joint_name,"body_hash":context.body_hash,
        "clearance_mm":spec.clearance_mm,"thickness_mm":spec.thickness_mm,
        "layers_beneath":world.layers.iter().map(|l|&l.name).collect::<Vec<_>>(),
        "rest_skin_distance_mm":[round_to(least,2),round_to(most,2)],
        "fit":fit,"edge_relief_mm":relieved,"overlap":overlap,"bind_pose_contacts_elsewhere":elsewhere,"inherit_skin_weights":false});
    Ok(Fitted { mesh, info })
}

pub struct PlateEdges {
    joint: String,
    edges: [Vec<Vec3>; 2],
}

/// Outer surface plus a turned rim showing the plate's thickness.
fn shell(grid: &Grid, thickness: f64, material: &str, name: &str) -> RenderMesh {
    let columns = grid.columns();
    let width = columns + 1;
    let mut mesh = RenderMesh {
        name: name.into(),
        material: material.into(),
        verts: vec![],
        normals: vec![],
        uvs: vec![],
        faces: vec![],
    };
    let mut logical = vec![];
    for (i, row) in grid.ids.iter().enumerate() {
        for (j, &id) in row.iter().enumerate() {
            mesh.verts.push(grid.point(id));
            mesh.uvs.push([
                j as f64 / columns as f64,
                i as f64 / (grid.ids.len() - 1) as f64,
            ]);
            logical.push(id);
        }
    }
    for i in 0..grid.ids.len() - 1 {
        for j in 0..columns {
            let a = i * width + j;
            let quad = [a, a + 1, a + 1 + width, a + width];
            for f in [[0, 1, 2], [0, 2, 3]] {
                let f = f.map(|k| quad[k]);
                let l = f.map(|v| logical[v]);
                if l[0] != l[1] && l[1] != l[2] && l[0] != l[2] {
                    mesh.faces.push(f.map(|v| v as u32));
                }
            }
        }
    }
    // Weld normals where the seam or the crown repeats a vertex.
    let mut normals = vec![[0.; 3]; grid.rays.len()];
    for f in &mesh.faces {
        let [a, b, c] = f.map(|v| mesh.verts[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        for &v in f {
            let l = logical[v as usize];
            normals[l] = add(normals[l], n);
        }
    }
    let mut edges: BTreeMap<(usize, usize), (u32, u32)> = BTreeMap::new();
    for &[a, b, c] in &mesh.faces {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let (l, k) = (logical[i as usize], logical[j as usize]);
            if edges.remove(&(k, l)).is_none() {
                edges.insert((l, k), (i, j));
            }
        }
    }
    let surface = mesh.verts.len();
    let mut rim: BTreeMap<u32, u32> = BTreeMap::new();
    let mut corner = |mesh: &mut RenderMesh, v: u32| {
        *rim.entry(v).or_insert_with(|| {
            let id = mesh.verts.len() as u32;
            let p = mesh.verts[v as usize];
            let n = unit(normals[logical[v as usize]]);
            let [s, t] = mesh.uvs[v as usize];
            // Continue the swatch outward from the panel.
            let out = |x: f64| {
                if x < 1e-9 {
                    -0.02
                } else if x > 1. - 1e-9 {
                    0.02
                } else {
                    0.
                }
            };
            mesh.verts.extend([p, sub(p, mul(n, thickness))]);
            mesh.uvs.extend([[s, t], [s + out(s), t + out(t)]]);
            id
        })
    };
    for (i, j) in edges.into_values() {
        let a = corner(&mut mesh, i);
        let b = corner(&mut mesh, j);
        mesh.faces.push([b, a, a + 1]);
        mesh.faces.push([b, a + 1, b + 1]);
    }
    mesh.normals = vec![[0.; 3]; mesh.verts.len()];
    recompute_normals(&mut mesh);
    for v in 0..surface {
        mesh.normals[v] = unit(normals[logical[v]]);
    }
    mesh
}

/// Greatest change of any edge between rest and pose: millimetres and ratio.
pub fn edge_strain(rest: &[Vec3], posed: &[Vec3], faces: &[[u32; 3]]) -> (f64, f64) {
    let mut worst = (0.0_f64, 0.0_f64);
    for &[a, b, c] in faces {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let (i, j) = (i as usize, j as usize);
            let before = dist(rest[i], rest[j]);
            let change = (dist(posed[i], posed[j]) - before).abs();
            worst.0 = worst.0.max(change);
            if before > 1e-6 {
                worst.1 = worst.1.max(change / before);
            }
        }
    }
    worst
}

/// Farthest any vertex strays from the best frame carried by three
/// well-spread vertices. Bending without edge change still shows here.
pub fn rigid_deviation(rest: &[Vec3], posed: &[Vec3]) -> f64 {
    let far = |score: &dyn Fn(Vec3) -> f64| {
        (0..rest.len()).max_by(|&a, &b| score(rest[a]).total_cmp(&score(rest[b])))
    };
    let Some(&first) = rest.first() else {
        return 0.;
    };
    let a = 0;
    let Some(b) = far(&|p| dist(p, first)) else {
        return 0.;
    };
    let along = unit(sub(rest[b], first));
    let Some(c) = far(&|p| len(cross(sub(p, first), along))) else {
        return 0.;
    };
    let basis = |v: &[Vec3]| {
        let x = unit(sub(v[b], v[a]));
        let z = unit(cross(x, sub(v[c], v[a])));
        [x, cross(z, x), z]
    };
    let (from, to) = (basis(rest), basis(posed));
    rest.iter()
        .zip(posed)
        .map(|(&p, &q)| {
            let rel = sub(p, rest[a]);
            let moved = (0..3).fold(posed[a], |s, k| add(s, mul(to[k], dot(rel, from[k]))));
            dist(moved, q)
        })
        .fold(0., f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strain_separates_solid_motion_from_bending() {
        let rest = [[0., 0., 0.], [100., 0., 0.], [100., 50., 0.], [0., 50., 0.]];
        let faces = [[0, 1, 2], [0, 2, 3]];
        let turn = euler_matrix([20., 35., -50.]);
        let solid = rest.map(|p| add(mat_vec(turn, p), [5., -8., 30.]));
        assert!(edge_strain(&rest, &solid, &faces).0 < 1e-9);
        assert!(rigid_deviation(&rest, &solid) < 1e-9);
        let mut bent = solid;
        bent[3] = add(bent[3], [0., 0., 4.]);
        assert!(rigid_deviation(&rest, &bent) > 1.);
        assert!(edge_strain(&rest, &bent, &faces).0 > 0.);
    }

    #[test]
    fn hierarchy_distance_keeps_arms_out_of_the_breastplate() {
        assert_eq!(hops("mixamorig:Spine1", "mixamorig:LeftArm"), 3);
        assert_eq!(hops("mixamorig:LeftForeArm", "mixamorig:LeftHand"), 1);
        assert_eq!(hops("mixamorig:Hips", "mixamorig:Hips"), 0);
    }
}
