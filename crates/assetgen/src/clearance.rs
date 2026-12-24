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
        Self { faces, across }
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
}

pub struct SignedSurface<'a> {
    topology: &'a SurfaceTopology,
    bvh: SurfaceBvh,
    face_normals: Vec<Vec3>,
    vertex_normals: Vec<Vec3>,
}

impl<'a> SignedSurface<'a> {
    pub fn new(topology: &'a SurfaceTopology, positions: &[Vec3]) -> Self {
        let mut vertex_normals = vec![[0.; 3]; positions.len()];
        let mut face_normals = Vec::with_capacity(topology.faces.len());
        for f in &topology.faces {
            let p = f.map(|i| positions[i as usize]);
            let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let n = if len(c) > 1e-12 { unit(c) } else { [0.; 3] };
            for k in 0..3 {
                let u = unit(sub(p[(k + 1) % 3], p[k]));
                let v = unit(sub(p[(k + 2) % 3], p[k]));
                let angle = dot(u, v).clamp(-1., 1.).acos();
                let slot = &mut vertex_normals[f[k] as usize];
                *slot = add(*slot, mul(n, angle));
            }
            face_normals.push(n);
        }
        Self {
            bvh: SurfaceBvh::build(&topology.faces, positions),
            topology,
            face_normals,
            vertex_normals,
        }
    }

    pub fn query(&self, p: Vec3) -> Option<SignedHit> {
        let (face, point, barycentric, d2) = self.bvh.nearest(p)?;
        let f = self.topology.faces[face];
        let zero = barycentric.map(|b| b <= 1e-9);
        let pseudo = match zero.iter().filter(|&&z| z).count() {
            0 => self.face_normals[face],
            1 => {
                // The opposite edge starts one corner after the zero weight.
                let k = (zero.iter().position(|&z| z).unwrap_or(0) + 1) % 3;
                let other = self.topology.across[face][k];
                let n = self.face_normals[face];
                if other == u32::MAX {
                    n
                } else {
                    add(n, self.face_normals[other as usize])
                }
            }
            _ => {
                let k = zero.iter().position(|&z| !z).unwrap_or(0);
                self.vertex_normals[f[k] as usize]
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
        })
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
    fn depth_samples_the_interior_of_a_large_face() {
        // All three corners clear the cube while the middle cuts through it.
        let (v, topology) = cube();
        let s = SignedSurface::new(&topology, &v);
        let tri = [[-20., 5., 7.], [30., 5., 7.], [5., 40., 7.]];
        let (depth, face) = max_depth(&s, &tri, [[0, 1, 2]]);
        assert!(depth > 2.5 && depth <= 3. && face.is_some(), "{depth}");
    }
}
