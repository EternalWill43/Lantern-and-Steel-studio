//! Hair fit contract. All coordinates are unposed LAS metres. The surface
//! query, coverage curve and contact tests know nothing about part topology.
use crate::assets::RenderMesh;
use anyhow::{Result, ensure};
use glam::{DMat3, DVec3 as V};
use serde::Serialize;
use std::f64::consts::PI;

// MPFB 2.0.18 hm08, zero-based. Full translation islands in [lr]-ear-trans-up;
// the last 24 vertices of each island form its single attachment loop.
// LAS X is anatomical right. Keep the intervening scalp vertices!
const ISLANDS: [[usize; 4]; 2] = [[12011, 12142, 12163, 12367], [5412, 5543, 5566, 5770]];
fn island(side: usize) -> impl Iterator<Item = usize> {
    let [a, b, c, d] = ISLANDS[side];
    (a..=b).chain(c..=d)
}

pub(crate) fn point(base: &[f32], i: usize) -> V {
    glam::Vec3::from_slice(&base[3 * i..]).as_dvec3()
}

pub(crate) struct HeadMap {
    scalp: Vec<[usize; 3]>,
    ears: [Vec<[usize; 3]>; 2],
    rims: [Vec<usize>; 2],
}

impl HeadMap {
    pub fn new(reference: &[[f32; 3]], render: &RenderMesh) -> Result<Self> {
        let mut map = Self {
            scalp: vec![],
            ears: Default::default(),
            rims: Default::default(),
        };
        for face in &render.triangle_sources {
            let ids = face.corners.map(|c| c.vertex as usize);
            if ids
                .iter()
                .any(|&i| i >= 13380 || reference[i][2] < reference[881][2] - 0.212)
            {
                continue;
            }
            let mut excluded = false;
            for (side, &[a, b, c, d]) in ISLANDS.iter().enumerate() {
                let ear = ids.map(|i| (a..=b).contains(&i) || (c..=d).contains(&i));
                if ear.iter().any(|&x| x) {
                    excluded = true;
                    if ear.iter().all(|&x| x) {
                        map.ears[side].push(ids);
                    } else {
                        for (i, inside) in ids.into_iter().zip(ear) {
                            if !inside {
                                map.rims[side].push(i)
                            }
                        }
                    }
                }
            }
            if !excluded {
                map.scalp.push(ids);
            }
        }
        for side in 0..2 {
            map.rims[side].sort_unstable();
            map.rims[side].dedup();
            ensure!(
                map.ears[side].len() == 648 && !map.rims[side].is_empty(),
                "unexpected hm08 ear patch"
            );
        }
        Ok(map)
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct Ear {
    root: [f64; 3],
    tip: [f64; 3],
    lobe: [f64; 3],
    anterior: [f64; 3],
    posterior: [f64; 3],
    temple: [f64; 3],
    superior_scalp: [f64; 3],
}

pub(crate) struct Frame {
    pub origin: V,
    pub normal: V,
    pub tangent: V,
    pub bitangent: V,
    pub ambiguous: bool,
}

struct Face {
    ids: [usize; 3],
    inverse: DMat3,
}

pub(crate) struct Anatomy<'a> {
    map: &'a HeadMap,
    base: &'a [f32],
    pub ears: [Ear; 2],
    center: V,
    basis: DMat3,
    normals: Vec<V>,
    faces: Vec<Face>,
    bins: [Vec<usize>; 64],
    pub scale: f64,
}

impl<'a> Anatomy<'a> {
    pub fn new(map: &'a HeadMap, base: &'a [f32]) -> Result<Self> {
        let p = |i| point(base, i);
        // Mid-sagittal brow and occiput; parietal axis follows head tilt.
        let center = (p(220) + p(5389)) * 0.5;
        let right = p(987) - p(7682);
        let up = right.cross(p(220) - p(5389)).normalize();
        let forward = up.cross(right).normalize();
        let basis = DMat3::from_cols(right.normalize(), forward, up);
        ensure!(basis.is_finite() && up.z > 0., "degenerate head frame");
        let ears = std::array::from_fn(|s| {
            let end = ISLANDS[s][3];
            let root = (end - 23..=end).map(p).sum::<V>() / 24.;
            let support = |axis: V| {
                island(s)
                    .map(p)
                    .max_by(|a, b| a.dot(axis).total_cmp(&b.dot(axis)))
                    .unwrap()
                    .to_array()
            };
            Ear {
                root: root.to_array(),
                tip: support(up),
                lobe: support(-up),
                anterior: support(forward),
                posterior: support(-forward),
                temple: p([7576, 871][s]).to_array(),
                superior_scalp: p([7682, 987][s]).to_array(),
            }
        });
        let mut out = Self {
            map,
            base,
            center,
            basis,
            ears,
            scale: (right.length() / 0.148).clamp(0.72, 1.35),
            normals: vec![V::ZERO; 13380],
            faces: vec![],
            bins: std::array::from_fn(|_| vec![]),
        };
        for &ids in &map.scalp {
            let pts = ids.map(|i| p(i) - center);
            let [a, b, c] = pts;
            let normal = (b - a).cross(c - a);
            if normal.dot(a) <= 1e-12 {
                continue;
            }
            for i in ids {
                out.normals[i] += normal;
            }
            // Conservative cone bound in world Z, including curved edges
            // after projection onto the unit sphere.
            let axis = (a + b + c).normalize();
            let radius = pts
                .map(|v| v.normalize().distance(axis))
                .into_iter()
                .fold(0., f64::max);
            for k in Self::bin(axis.z - radius)..=Self::bin(axis.z + radius) {
                out.bins[k].push(out.faces.len());
            }
            out.faces.push(Face {
                ids,
                inverse: DMat3::from_cols(a, b, c).inverse(),
            });
        }
        for n in &mut out.normals {
            *n = n.normalize_or_zero();
        }
        Ok(out)
    }
    fn bin(z: f64) -> usize {
        (((z + 1.) * 32.) as usize).min(63)
    }
    fn angles(&self, p: V) -> (f64, f64) {
        let v = self.basis.transpose() * (p - self.center);
        (v.x.abs().atan2(v.y), v.x.hypot(v.y).atan2(v.z))
    }
    pub fn sample(&self, azimuth: f64, polar: f64) -> Result<Frame> {
        let (s, c) = polar.sin_cos();
        self.project(self.center + self.basis * V::new(-azimuth.sin() * s, azimuth.cos() * s, c))
    }
    // Project the side silhouette back onto the ipsilateral scalp. The
    // radial chart alone foreshortens a long, outward-pointing helix.
    fn side_surface(&self, target: V, side: usize) -> Option<V> {
        let axis = self.basis.x_axis * if side == 0 { -1. } else { 1. };
        let start = target - axis * axis.dot(target - self.center);
        let mut depth = 0.0_f64;
        for &ids in &self.map.scalp {
            let [a, b, c] = ids.map(|i| point(self.base, i));
            let normal = (b - a).cross(c - a);
            let denom = normal.dot(axis);
            if denom <= 1e-12 {
                continue;
            }
            let d = normal.dot(a - start) / denom;
            if d <= depth {
                continue;
            }
            let hit = start + axis * d;
            if edges([a, b, c])
                .iter()
                .all(|&(x, y)| (y - x).cross(hit - x).dot(normal) >= -1e-18)
            {
                depth = d;
            }
        }
        (depth > 0.).then_some(start + axis * depth)
    }
    pub fn project(&self, p: V) -> Result<Frame> {
        let dir = (p - self.center).normalize();
        let mut best = 0.;
        let mut far = 0.0_f64;
        let mut normal = V::ZERO;
        for &k in &self.bins[Self::bin(dir.z)] {
            let f = &self.faces[k];
            let v = f.inverse * dir;
            if v.min_element() < -1e-7 {
                continue;
            }
            let sum = v.element_sum();
            far = far.max(sum.recip());
            if sum > best {
                best = sum;
                normal = (DMat3::from_cols_array_2d(&f.ids.map(|i| self.normals[i].to_array()))
                    * v)
                    .normalize();
            }
        }
        ensure!(
            best > 0. && normal.is_finite(),
            "no eligible scalp at {:?}",
            self.angles(p)
        );
        let tangent = self
            .basis
            .x_axis
            .reject_from_normalized(normal)
            .try_normalize()
            .unwrap_or_else(|| self.basis.y_axis.cross(normal).normalize());
        Ok(Frame {
            origin: self.center + dir / best,
            normal,
            tangent,
            bitangent: normal.cross(tangent),
            ambiguous: far - best.recip() > 1e-6 || normal.dot(dir) < 0.25,
        })
    }
}

// Style policy. An azimuth is measured from the forehead towards LAS left.
// A consumer can query any density, or only request a few attachment frames.
pub(crate) const LEGACY: &str = "swept_ponytail.exposed.v1";
pub(crate) const PROFILE: &str = "swept_ponytail.exposed.v2";
pub(crate) struct Coverage {
    pub profile: &'static str,
    curves: [Vec<(f64, f64)>; 2],
    limits: [Vec<(f64, f64)>; 2],
    pub tie: Frame,
}

impl Coverage {
    pub fn exposed(head: &Anatomy, profile: &'static str) -> Result<Self> {
        let legacy = profile == LEGACY;
        let angles = |i| head.angles(point(head.base, i));
        let curves = std::array::from_fn(|s| {
            let ear = head.ears[s];
            let (_, front) = angles(5243);
            let (corner, height) = angles([7018, 248][s]);
            let (temple, drop) = head.angles(ear.temple.into());
            let (anterior, _) = head.angles(ear.anterior.into());
            let (posterior, _) = head.angles(ear.posterior.into());
            let (root, _) = head.angles(ear.root.into());
            let start = (anterior - 0.16).min(temple + 0.12).max(corner + 0.32);
            let end = (posterior + 0.22).max(root + 0.24).min(2.38);
            let (_, back) = angles(5266);
            let drop = drop + if legacy { 0. } else { 0.31 };
            vec![
                (0., front),
                (0.28, front - 0.05),
                (corner, height),
                (start, drop),
                (root, drop + 0.045),
                (end, back - 0.34),
                (2.58, back - 0.08),
                (PI, back),
            ]
        });
        // Upper silhouette in the fitted head chart. Include the outside
        // loop of the excluded faces, so even a small folded ear cannot
        // turn into a scalp anchor. Round the shoulders of the cutout.
        let limits = std::array::from_fn(|s| {
            let mut limits: Vec<_> = island(s)
                .chain(head.map.rims[s].iter().copied())
                .map(|i| {
                    let (a, b) = angles(i);
                    let radius = point(head.base, i).distance(head.center);
                    // Outboard helix points can pass in front of hair in
                    // profile. Their shadow is not part of the scalp hole.
                    let lateral = (point(head.base, i) - V::from(head.ears[s].root))
                        .dot(head.basis.x_axis)
                        * if s == 0 { -1. } else { 1. };
                    let margin = if legacy || head.map.rims[s].binary_search(&i).is_ok() {
                        0.006
                    } else {
                        0.0035 - (lateral / head.scale - 0.008).max(0.) * 2.
                    };
                    (a, b - margin * head.scale / radius)
                })
                .collect();
            if !legacy {
                return limits;
            }
            let ear = head.ears[s];
            let up = head.basis.z_axis;
            // Additional profile intent for the upper helix only. The
            // projected point is a constraint, never a mesh attachment.
            let tip = V::from_array(ear.tip);
            for q in island(s).map(|i| point(head.base, i)) {
                if (tip - q).dot(up) > 0.010 * head.scale {
                    continue;
                }
                if let Some(p) = head.side_surface(q + up * (0.006 * head.scale), s) {
                    limits.push(head.angles(p));
                }
            }
            limits
        });
        for curve in &curves {
            ensure!(
                curve.windows(2).all(|w| w[0].0 < w[1].0),
                "invalid temple landmark order"
            );
        }
        let (_, h) = angles(962);
        Ok(Self {
            profile,
            curves,
            limits,
            tie: head.sample(PI, h - 0.125)?,
        })
    }
    pub fn boundary(&self, azimuth: f64) -> f64 {
        // Round the join between the two independently moving envelopes
        // in angle space, independent of a consumer's sampling density.
        [1., 4., 6., 4., 1.]
            .into_iter()
            .enumerate()
            .map(|(i, w)| w * self.limit(azimuth + (i as f64 - 2.) * 0.085))
            .sum::<f64>()
            / 16.
    }
    fn limit(&self, azimuth: f64) -> f64 {
        let a = azimuth.cos().acos();
        let s = usize::from(azimuth.sin() < 0.);
        let w = self.curves[s].windows(2).find(|w| a <= w[1].0).unwrap();
        let t = (a - w[0].0) / (w[1].0 - w[0].0);
        let mut b = w[0].1 + (w[1].1 - w[0].1) * t * t * (3. - 2. * t);
        for &(u, v) in &self.limits[s] {
            let d = (a - u).abs();
            let round = if self.profile == LEGACY { 0.10 } else { 0.055 };
            b = b.min(v + 1.15 * (d.hypot(round) - round));
        }
        b
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Region {
    pub samples: usize,
    pub min_mm: Option<f64>,
    pub max_mm: Option<f64>,
    pub penetrations: usize,
    pub depth_mm: f64,
    pub ambiguous: usize,
    pub gaps: usize,
    pub max_gap_excess_mm: f64,
    pub intentional: usize,
    pub crossings: usize,
    pub uncertain_pairs: usize,
}
impl Region {
    fn record(&mut self, distance: f64, intended: bool, gap: bool, ambiguous: bool) {
        self.samples += 1;
        if ambiguous || !distance.is_finite() {
            self.ambiguous += 1;
            return;
        }
        let mm = distance * 1000.;
        self.min_mm = Some(self.min_mm.unwrap_or(mm).min(mm));
        self.max_mm = Some(self.max_mm.unwrap_or(mm).max(mm));
        if intended {
            self.intentional += 1
        } else if mm < 0. {
            self.penetrations += 1;
            self.depth_mm = self.depth_mm.max(-mm)
        }
        if gap {
            self.gaps += 1
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub profile: &'static str,
    pub(crate) landmarks: [Ear; 2],
    pub ears: [Region; 2],
    pub adjacency_mm: [std::collections::BTreeMap<&'static str, Vec<f64>>; 2],
    pub scalp: std::collections::BTreeMap<&'static str, Region>,
    pub tie: [f64; 3],
}

type Tri = [V; 3];
fn edges([a, b, c]: Tri) -> [(V, V); 3] {
    [(a, b), (b, c), (c, a)]
}

fn distance_squared(p: V, t: Tri) -> f64 {
    let [a, b, c] = t;
    let n = (b - a).cross(c - a);
    if n.length_squared() > 1e-24
        && edges(t)
            .iter()
            .all(|&(x, y)| (y - x).cross(p - x).dot(n) >= 0.)
    {
        return (p - a).dot(n).powi(2) / n.length_squared();
    }
    edges(t)
        .into_iter()
        .map(|(x, y)| {
            let e = y - x;
            p.distance_squared(
                x + e * ((p - x).dot(e) / e.length_squared().max(1e-24)).clamp(0., 1.),
            )
        })
        .fold(f64::INFINITY, f64::min)
}

// Triangle separating axes, including in-plane axes for coplanar pairs.
// A plane touch or degenerate pair cannot establish a proper crossing.
fn contact(a: Tri, b: Tri) -> Option<bool> {
    let dirs = |[p, q, r]: Tri| [q - p, r - q, p - r];
    let x = dirs(a);
    let y = dirs(b);
    let n = x[0].cross(x[1]);
    let m = y[0].cross(y[1]);
    let mut proper = n.length_squared() > 1e-24 && m.length_squared() > 1e-24;
    for axis in [n, m]
        .into_iter()
        .chain(x.into_iter().flat_map(|e| y.map(|f| e.cross(f))))
        .chain(x.map(|e| e.cross(n)))
        .chain(y.map(|e| e.cross(m)))
    {
        let Some(u) = axis.try_normalize() else {
            continue;
        };
        let span = |t: Tri| {
            let v = V::from_array(t.map(|p| p.dot(u)));
            (v.min_element(), v.max_element())
        };
        let (lo, hi) = span(a);
        let (l, h) = span(b);
        let overlap = (hi - l).min(h - lo);
        if overlap < -1e-9 {
            return None;
        }
        if overlap <= 1e-9 {
            proper = false
        }
    }
    Some(proper)
}

fn bounds([a, b, c]: Tri) -> (V, V) {
    (a.min(b).min(c), a.max(b).max(c))
}

impl HeadMap {
    // Only for a closed, oriented hair solid. Signed distance at the ear
    // vertices uses winding of a vertical half-ray through that solid.
    // Also intersect every ear triangle: no inference from samples alone.
    fn ear_clearance(&self, body: &[f32], points: &[[f32; 3]], faces: &[[u32; 3]]) -> [Region; 2] {
        let mut regions: [Region; 2] = Default::default();
        let triangles: Vec<_> = faces
            .iter()
            .map(|f| {
                let t = f.map(|i| glam::Vec3::from_array(points[i as usize]).as_dvec3());
                (t, bounds(t))
            })
            .collect();
        for (side, region) in regions.iter_mut().enumerate() {
            let p = |i| point(body, i);
            let mut samples: Vec<_> = island(side)
                .map(|i| (p(i), f64::INFINITY, 0i32, false))
                .collect();
            let patch: Vec<_> = self.ears[side]
                .iter()
                .map(|f| {
                    let t = f.map(p);
                    (t, bounds(t))
                })
                .collect();
            let mut min = V::splat(f64::INFINITY);
            let mut max = -min;
            for &(q, ..) in &samples {
                min = min.min(q);
                max = max.max(q);
            }
            for &(tri, (lo, hi)) in &triangles {
                let sep = (lo - max).max(min - hi);
                if sep.max_element() <= 1e-9 {
                    for &(ear, (l, h)) in &patch {
                        if (lo - h).max(l - hi).max_element() > 1e-9 {
                            continue;
                        }
                        match contact(tri, ear) {
                            Some(true) => region.crossings += 1,
                            Some(false) => region.uncertain_pairs += 1,
                            None => {}
                        }
                    }
                }
                // A common upper bound tightens as nearer triangles arrive.
                let ray_possible = sep.x.max(sep.y) <= 1e-9 && hi.z >= min.z;
                if !ray_possible
                    && sep.max(V::ZERO).length_squared()
                        > (samples[0].1.sqrt() + min.distance(max)).powi(2)
                {
                    continue;
                }
                for (q, d2, winding, uncertain) in &mut samples {
                    let delta = (lo - *q).max(*q - hi);
                    if delta.max(V::ZERO).length_squared() < *d2 {
                        *d2 = d2.min(distance_squared(*q, tri));
                    }
                    if delta.x.max(delta.y) > 1e-9 || q.z > hi.z {
                        continue;
                    }
                    let [a, b, c] = tri;
                    let uv = |v: V, w: V| v.x * w.y - v.y * w.x;
                    let det = uv(b - a, c - a);
                    if det.abs() < 1e-14 {
                        if uv(b - a, *q - a).abs() < 1e-12 {
                            *uncertain = true
                        }
                        continue;
                    }
                    let u = uv(*q - a, c - a) / det;
                    let v = uv(b - a, *q - a) / det;
                    let edge = u.min(v).min(1. - u - v);
                    if edge >= -1e-8 && a.z + u * (b.z - a.z) + v * (c.z - a.z) >= q.z {
                        if edge < 1e-8 {
                            *uncertain = true
                        }
                        *winding += det.signum() as i32;
                    }
                }
            }
            for (_, d2, w, ambiguous) in samples {
                region.record(
                    if w > 0 { -d2.sqrt() } else { d2.sqrt() },
                    false,
                    false,
                    ambiguous || !(0..=1).contains(&w) || d2 < 1e-18,
                );
            }
        }
        regions
    }
}

impl Anatomy<'_> {
    pub fn inspect(
        &self,
        points: &[[f32; 3]],
        faces: &[[u32; 3]],
        style: &Coverage,
        rim: &[V],
    ) -> Report {
        // Match samples anatomically, not by the azimuth of a moving tip.
        // Distances are chords to the closed hairline polyline (metres → mm).
        let adjacency_mm = std::array::from_fn(|s| {
            let mut groups = std::collections::BTreeMap::<_, Vec<f64>>::new();
            let end = ISLANDS[s][3];
            for i in (end - 23..=end).chain(self.map.rims[s].iter().copied()) {
                let q = point(self.base, i);
                let rel = self.basis.transpose() * (q - V::from(self.ears[s].root));
                if rel.z < 0. {
                    continue;
                }
                let root = i >= end - 23 && i <= end;
                let name = if rel.y.abs() < rel.z * 0.55 {
                    if root { "root_top" } else { "scalp_top" }
                } else if rel.y > 0. {
                    if root { "root_front" } else { "scalp_front" }
                } else if root {
                    "root_back"
                } else {
                    "scalp_back"
                };
                let d = rim
                    .iter()
                    .zip(rim.iter().cycle().skip(1))
                    .map(|(&a, &b)| {
                        let e = b - a;
                        q.distance(a + e * ((q - a).dot(e) / e.length_squared()).clamp(0., 1.))
                    })
                    .fold(f64::INFINITY, f64::min);
                groups.entry(name).or_default().push(1000. * d);
            }
            groups
        });
        Report {
            profile: style.profile,
            adjacency_mm,
            landmarks: self.ears,
            ears: self.map.ear_clearance(self.base, points, faces),
            scalp: Default::default(),
            tie: style.tie.origin.to_array(),
        }
    }

    /// Signed local normal residual at a visible surface or deliberately
    /// embedded return sample. Compare to its own designed offset envelope.
    pub fn check_scalp(&self, report: &mut Report, p: V, returning: bool, limit: f64) {
        let (a, b) = self.angles(p);
        let name = if returning {
            "return"
        } else if b < 0.55 {
            "crown"
        } else if a < 0.87 {
            "hairline"
        } else if a > 2.32 {
            "rear"
        } else if (p - self.center).dot(self.basis.x_axis) < 0. {
            "left_temple"
        } else {
            "right_temple"
        };
        let r = report.scalp.entry(name).or_default();
        let Ok(f) = self.project(p) else {
            r.record(0., false, false, true);
            return;
        };
        let d = (p - f.origin).dot(f.normal);
        let ambiguous = f.ambiguous || d.abs() < 1e-8;
        if !ambiguous {
            r.max_gap_excess_mm = r.max_gap_excess_mm.max(1000. * (d - limit));
        }
        r.record(
            d,
            returning && d < 0.,
            if returning { d >= 0. } else { d > limit },
            ambiguous,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{assets::AssetPack, morph::evaluate, preset::CharacterState};
    use std::path::PathBuf;

    #[test]
    fn phase_f2a_walk_against_preserved_f2_and_displaced_shell() {
        let data = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mpfb/data")
            });
        if !data.join("3dobjs/base.obj").is_file() {
            return;
        }
        let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/lab/character-studio");
        let pack = AssetPack::load(&data, Some(&lab.join("custom_targets"))).unwrap();
        let map = HeadMap::new(&pack.base_positions, &pack.render).unwrap();
        let fixture = lab.join("out/f2");
        let mut state: CharacterState =
            serde_json::from_slice(&std::fs::read(fixture.join("f2_state.json")).unwrap()).unwrap();
        if let Some(serde_json::Value::Object(sword)) = state.parts.get_mut("sword_proxy") {
            sword.insert("finger_closure".into(), serde_json::json!(0.0));
        }
        let old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(fixture.join("f2_reference.json")).unwrap())
                .unwrap();
        let clip = pack.animations.get("mixamo_walking").unwrap();
        let id = "swept_ponytail";
        let faces = &pack.parts.get(id).unwrap().mesh.triangle_vertices;
        for (key, frame) in old["animations"]["in_place"].as_object().unwrap() {
            state.rig = Some(
                clip.sample_pose("in_place", frame["time_s"].as_f64().unwrap())
                    .unwrap()
                    .to_value(),
            );
            let ev = evaluate(&pack, &state).unwrap();
            let floats =
                |v: &serde_json::Value| serde_json::from_value::<Vec<f32>>(v.clone()).unwrap();
            let body = floats(&frame["positions"]);
            assert_eq!(body.len(), ev.positions.len());
            assert!(
                body.iter()
                    .zip(&ev.positions)
                    .all(|(a, b)| (a - b).abs() < 1e-6)
            );
            let part = ev.modular_parts.iter().find(|p| p.id == id).unwrap();
            let previous = floats(&frame["parts"][id]);
            let before = map.ear_clearance(&body, previous.as_chunks::<3>().0, faces);
            let after = map.ear_clearance(&ev.positions, part.positions.as_chunks::<3>().0, faces);
            for s in 0..2 {
                let a = &before[s];
                let b = &after[s];
                eprintln!(
                    "F2A walk {key} side {s}: min {:?} -> {:?} mm; crossing pairs {} -> {}; inside {} -> {}; ambiguous {} -> {}",
                    a.min_mm,
                    b.min_mm,
                    a.crossings,
                    b.crossings,
                    a.penetrations,
                    b.penetrations,
                    a.ambiguous,
                    b.ambiguous
                );
                assert_eq!(b.crossings + b.penetrations + b.uncertain_pairs, 0);
                assert!(b.min_mm.is_some_and(|v| v > 0.));
            }
            if key == "0" {
                // Negative control: deliberately sink the cap into both ears.
                let mut lowered = part.positions.clone();
                for p in lowered.chunks_exact_mut(3) {
                    p[2] -= 0.032
                }
                let damaged = map.ear_clearance(&body, lowered.as_chunks::<3>().0, faces);
                assert!(damaged.iter().all(|r| r.crossings > 0 && r.depth_mm > 0.));
            }
            let mut short = state.clone();
            short.parts.remove(id);
            short.parts.insert(
                "short_swept".into(),
                serde_json::json!({"visible":true,"version":1}),
            );
            let ev = evaluate(&pack, &short).unwrap();
            let hair = ev
                .modular_parts
                .iter()
                .find(|p| p.id == "short_swept")
                .unwrap();
            let mesh = &pack.parts.get("short_swept").unwrap().mesh;
            let faces = mesh.indices.as_chunks::<3>().0;
            let fit = map.ear_clearance(&ev.positions, hair.positions.as_chunks::<3>().0, faces);
            for r in fit {
                eprintln!("F2B walk {key}: {:?} mm", r.min_mm);
                assert_eq!(
                    r.crossings + r.penetrations + r.uncertain_pairs + r.ambiguous,
                    0
                );
                assert!(r.min_mm.is_some_and(|v| v > 0.));
            }
        }
    }
    #[test]
    fn separate_crossing_touch_and_miss() {
        let t = [V::ZERO, V::X, V::Y];
        let p = V::new(0.2, 0.2, 0.);
        assert_eq!(contact(t, [p - V::Z, p + V::Z, p + V::X]), Some(true));
        assert_eq!(contact(t, t), Some(false));
        assert_eq!(contact(t, t.map(|v| v + V::Z)), None);
        assert_eq!(distance_squared(p + V::Z, t), 1.);
    }
}
