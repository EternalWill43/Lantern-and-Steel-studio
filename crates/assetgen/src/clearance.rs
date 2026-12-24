//! Signed distance to a closed or locally closed triangle surface.
//!
//! Fitting and motion diagnostics need to know how far a garment sits below
//! skin, not just whether two triangles cross. The sign uses angle-weighted
//! pseudonormals, which stay correct at sharp edges where an interpolated
//! smooth normal can point to the wrong side.
use crate::body_surface::SurfaceBvh;
use crate::math::*;
use std::collections::BTreeMap;

/// Connectivity shared by every posed copy of one mesh.
pub struct SurfaceTopology {
    faces: Vec<[u32; 3]>,
    /// Face across edge `(k, k + 1)`, or `u32::MAX` at a boundary.
    across: Vec<[u32; 3]>,
    /// Vertices on an open edge.
    open: Vec<bool>,
    /// Corners `[face, k]` meeting at vertex `v`, from `first[v]` on.
    first: Vec<u32>,
    corners: Vec<[u32; 2]>,
    /// Tree of the resting surface, fitted again to every pose.
    rest: Option<SurfaceBvh>,
}

impl SurfaceTopology {
    pub fn new(faces: Vec<[u32; 3]>) -> Self {
        let mut open: BTreeMap<(u32, u32), (usize, usize)> = BTreeMap::new();
        let mut across = vec![[u32::MAX; 3]; faces.len()];
        for (i, f) in faces.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                if let Some((j, l)) = open.remove(&(b, a)) {
                    across[i][k] = j as u32;
                    across[j][l] = i as u32;
                } else {
                    open.insert((a, b), (i, k));
                }
            }
        }
        let count = faces.iter().flatten().max().map_or(0, |&v| v as usize + 1);
        let mut rim = vec![false; count];
        for (a, b) in open.into_keys() {
            (rim[a as usize], rim[b as usize]) = (true, true);
        }
        let mut first = vec![0u32; count + 1];
        for &v in faces.iter().flatten() {
            first[v as usize + 1] += 1;
        }
        for v in 0..count {
            first[v + 1] += first[v];
        }
        let mut corners = vec![[0; 2]; 3 * faces.len()];
        let mut next = first.clone();
        for (i, f) in faces.iter().enumerate() {
            for (k, &v) in f.iter().enumerate() {
                corners[next[v as usize] as usize] = [i as u32, k as u32];
                next[v as usize] += 1;
            }
        }
        Self {
            faces,
            across,
            open: rim,
            first,
            corners,
            rest: None,
        }
    }

    /// For a surface queried in many poses: its poses share one search tree
    /// built around `rest`.
    pub fn resting(faces: Vec<[u32; 3]>, rest: &[Vec3]) -> Self {
        let mut topology = Self::new(faces);
        topology.rest = Some(SurfaceBvh::build(&topology.faces, rest));
        topology
    }

    pub fn faces(&self) -> &[[u32; 3]] {
        &self.faces
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SignedHit {
    /// Positive outside, negative below the surface.
    pub distance: f64,
    /// Unit direction that increases the signed distance.
    pub outward: Vec3,
    pub face: usize,
    pub barycentric: [f64; 3],
    /// The nearest point lies on an open edge, so the sign says little.
    pub rim: bool,
}

pub struct SignedSurface<'a> {
    topology: &'a SurfaceTopology,
    bvh: SurfaceBvh,
    positions: Vec<Vec3>,
}

impl<'a> SignedSurface<'a> {
    pub fn new(topology: &'a SurfaceTopology, positions: &[Vec3]) -> Self {
        let faces = &topology.faces;
        Self {
            bvh: match &topology.rest {
                Some(tree) => tree.refit(positions),
                None => SurfaceBvh::build(faces, positions),
            },
            topology,
            positions: positions.to_vec(),
        }
    }

    fn corners(&self, face: usize) -> [Vec3; 3] {
        self.topology.faces[face].map(|i| self.positions[i as usize])
    }

    fn face_normal(&self, face: usize) -> Vec3 {
        let p = self.corners(face);
        let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        if len(c) > 1e-12 { unit(c) } else { [0.; 3] }
    }

    fn vertex_normal(&self, v: u32) -> Vec3 {
        let first = &self.topology.first[v as usize..];
        let mut sum = [0.; 3];
        for &[face, k] in &self.topology.corners[first[0] as usize..first[1] as usize] {
            let (p, k) = (self.corners(face as usize), k as usize);
            let u = unit(sub(p[(k + 1) % 3], p[k]));
            let w = unit(sub(p[(k + 2) % 3], p[k]));
            let angle = dot(u, w).clamp(-1., 1.).acos();
            sum = add(sum, mul(self.face_normal(face as usize), angle));
        }
        sum
    }

    pub fn query(&self, p: Vec3) -> Option<SignedHit> {
        self.query_within(p, f64::INFINITY)
    }

    /// The same, or nothing if the surface is farther than `limit` away.
    pub fn query_within(&self, p: Vec3, limit: f64) -> Option<SignedHit> {
        let (face, point, barycentric, d2) = self.bvh.nearest_within(p, limit * limit)?;
        let f = self.topology.faces[face];
        let zero = barycentric.map(|b| b <= 1e-9);
        let mut rim = false;
        let pseudo = match zero.iter().filter(|&&z| z).count() {
            0 => self.face_normal(face),
            1 => {
                // The opposite edge starts one corner after the zero weight.
                let k = (zero.iter().position(|&z| z).unwrap_or(0) + 1) % 3;
                let other = self.topology.across[face][k];
                let n = self.face_normal(face);
                if other == u32::MAX {
                    rim = true;
                    n
                } else {
                    add(n, self.face_normal(other as usize))
                }
            }
            _ => {
                let k = zero.iter().position(|&z| !z).unwrap_or(0);
                rim = self.topology.open[f[k] as usize];
                self.vertex_normal(f[k])
            }
        };
        let rel = sub(p, point);
        let distance = d2.sqrt();
        let sign = if dot(rel, pseudo) >= 0. { 1. } else { -1. };
        let outward = if distance > 1e-6 {
            mul(rel, sign / distance)
        } else {
            unit(pseudo)
        };
        Some(SignedHit {
            distance: sign * distance,
            outward,
            face,
            barycentric,
            rim,
        })
    }

    /// Free height above a surface point along `dir`, up to `limit`.
    ///
    /// Posed skin overlaps itself: a raised arm passes through the shoulder.
    /// There the nearest surface can face away from a point that is deep
    /// inside the arm, so `query` alone calls it free. Counting every
    /// surface the ray leaves and enters does not have that ambiguity.
    pub fn clear_height(&self, base: Vec3, dir: Vec3, limit: f64) -> f64 {
        /// Skips the faces the ray starts on.
        const SKIN: f64 = 1e-3;
        let (mut inside, mut first) = (0, limit);
        self.bvh
            .crossings(add(base, mul(dir, SKIN)), dir, |t, leaving| {
                inside += if leaving { 1 } else { -1 };
                if !leaving {
                    first = first.min(t + SKIN);
                }
            });
        if inside > 0 { 0. } else { first }
    }
}

/// Barycentric lattice with `n` intervals per edge, corners included.
pub fn face_lattice(n: usize) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for i in 0..=n {
        for j in 0..=n - i {
            let k = n - i - j;
            out.push([i, j, k].map(|v| v as f64 / n as f64));
        }
    }
    out
}

/// Greatest depth of the listed faces below the surface, in its units, and
/// the surface face where it occurs. The lattice bounds the sampling error;
/// this is a measurement, not a guaranteed continuous maximum.
pub fn max_depth(
    surface: &SignedSurface<'_>,
    verts: &[Vec3],
    faces: impl IntoIterator<Item = [u32; 3]>,
) -> (f64, Option<usize>) {
    let lattice = face_lattice(6);
    let mut best = (0., None);
    for f in faces {
        let t = f.map(|i| verts[i as usize]);
        for b in &lattice {
            let p = add(add(mul(t[0], b[0]), mul(t[1], b[1])), mul(t[2], b[2]));
            if let Some(h) = surface.query(p)
                && -h.distance > best.0
            {
                best = (-h.distance, Some(h.face));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> (Vec<Vec3>, SurfaceTopology) {
        let verts = (0..8)
            .map(|i| [i & 1, i >> 1 & 1, i >> 2].map(|b| 10. * b as f64))
            .collect();
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let faces = quads
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
        (verts, SurfaceTopology::new(faces))
    }

    #[test]
    fn sign_is_correct_at_faces_edges_and_corners() {
        let (v, topology) = cube();
        assert!(topology.across.iter().flatten().all(|&f| f != u32::MAX));
        let s = SignedSurface::new(&topology, &v);
        for (p, want) in [
            ([5., 5., 5.], -5.),
            ([5., 5., 9.], -1.),
            ([5., 5., 12.], 2.),
            ([13., 5., 14.], 5.),
            ([11., 12., 12.], 3.),
            ([9.5, 9., 9.2], -0.5),
        ] {
            let h = s.query(p).unwrap();
            assert!((h.distance - want).abs() < 1e-9, "{p:?}: {h:?}");
            let q = s.query(add(p, mul(h.outward, 0.1))).unwrap();
            assert!(q.distance > h.distance, "{p:?}");
        }
    }

    #[test]
    fn a_refitted_tree_answers_like_a_fresh_one() {
        let (rest, topology) = cube();
        let faces = topology.faces().to_vec();
        let shared = SurfaceTopology::resting(faces, &rest);
        let bent: Vec<Vec3> = rest
            .iter()
            .map(|p| [p[0] + 0.3 * p[2], p[1] - 0.2 * p[0], 1.5 * p[2]])
            .collect();
        let (a, b) = (
            SignedSurface::new(&topology, &bent),
            SignedSurface::new(&shared, &bent),
        );
        for i in 0..200 {
            let at = |k: i32| f64::from((i * k) % 31) - 10.;
            let p = [at(7), at(11), at(13)];
            let (x, y) = (a.query(p).unwrap(), b.query(p).unwrap());
            assert!((x.distance - y.distance).abs() < 1e-9, "{p:?}");
            let near = b.query_within(p, 4.);
            assert_eq!(near.is_some(), y.distance.abs() <= 4., "{p:?}");
        }
    }

    #[test]
    fn only_open_edges_count_as_a_rim() {
        let (v, topology) = cube();
        let lidless: Vec<_> = topology.faces()[..2]
            .iter()
            .chain(&topology.faces()[4..])
            .copied()
            .collect();
        let open = SurfaceTopology::new(lidless);
        let (closed, open) = (
            SignedSurface::new(&topology, &v),
            SignedSurface::new(&open, &v),
        );
        // Past the edge shared with the missing lid, and level with a side.
        let past = [5., -3., 13.];
        assert!(!closed.query(past).unwrap().rim);
        assert!(open.query(past).unwrap().rim);
        assert!(!open.query([-3., 5., 5.]).unwrap().rim);
    }

    #[test]
    fn overlapping_solids_leave_no_height() {
        // A tall box sunk through the top of the cube. A point just above the
        // cube is nearer to the cube than to any face of the box around it.
        let (mut v, topology) = cube();
        let mut faces = topology.faces().to_vec();
        let n = v.len() as u32;
        v.extend(
            v.clone()
                .iter()
                .map(|p| [p[0] * 3. - 10., p[1] * 3. - 10., 5. + p[2] * 4.]),
        );
        faces.extend(topology.faces().iter().map(|f| f.map(|i| i + n)));
        let both = SurfaceTopology::new(faces);
        let s = SignedSurface::new(&both, &v);
        assert!(s.query([5.1, 4.3, 11.]).unwrap().distance > 0.);
        assert_eq!(s.clear_height([5.1, 4.3, 10.], [0., 0., 1.], 20.), 0.);
        // Beside it, a shelf 6 mm up bounds the height, and a limit caps it.
        for p in &mut v[8..] {
            p[2] += 11.;
        }
        let s = SignedSurface::new(&both, &v);
        assert!((s.clear_height([5.1, 4.3, 10.], [0., 0., 1.], 20.) - 6.).abs() < 1e-9);
        assert_eq!(s.clear_height([5.1, 4.3, 10.], [0., 0., 1.], 4.), 4.);
    }

    #[test]
    fn depth_samples_the_interior_of_a_large_face() {
        // All three corners clear the cube while the middle cuts through it.
        let (v, topology) = cube();
        let s = SignedSurface::new(&topology, &v);
        let tri = [[-20., 5., 7.], [30., 5., 7.], [5., 40., 7.]];
        let (depth, face) = max_depth(&s, &tri, [[0, 1, 2]]);
        assert!(depth > 2.5 && depth <= 3. && face.is_some(), "{depth}");
    }
}
