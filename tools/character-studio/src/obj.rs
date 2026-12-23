//! Independent Wavefront OBJ reader for the hm08 base mesh.
//!
//! Canonical basis is metres, right-handed, LAS-compatible:
//! +X anatomical right, +Y forward, +Z up. Source OBJ coordinates are
//! converted by scale 0.1 and rotation: (x_raw, y_raw, z_raw) ->
//! (-0.1*x_raw, 0.1*z_raw, 0.1*y_raw). The ground translation is applied
//! later once the fixed adult-female macro has been resolved.

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub const HM08_RAW_SCALE: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    pub vertex: u32,
    pub uv: u32,
}

#[derive(Clone, Debug)]
pub struct SourceFace {
    pub group_id: u32,
    pub corners: Vec<Corner>,
}

#[derive(Clone, Debug)]
pub struct ParsedObj {
    /// Canonical LAS orientation, pre-ground-translation (metres).
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub faces: Vec<SourceFace>,
    pub groups: Vec<String>,
    pub group_vertices: Vec<Vec<u32>>,
    pub topology_sha256: String,
}

fn parse_index(token: &str, current_len: usize, axis: &str) -> Result<u32> {
    let value: i64 = token
        .parse()
        .with_context(|| format!("invalid {axis} index '{token}'"))?;
    if value == 0 {
        bail!("OBJ indices are 1-based (or negative); found 0");
    }
    let resolved = if value > 0 {
        value - 1
    } else {
        current_len as i64 + value
    };
    if resolved < 0 || resolved >= current_len as i64 {
        bail!("{axis} index {value} out of range for {current_len} entries");
    }
    Ok(resolved as u32)
}

pub fn parse_obj(text: &str) -> Result<ParsedObj> {
    let mut positions = Vec::<[f32; 3]>::new();
    let mut uvs = Vec::<[f32; 2]>::new();
    let mut faces = Vec::<SourceFace>::new();
    let mut group_lookup = HashMap::<String, u32>::new();
    let mut groups = Vec::<String>::new();
    let mut current_group = 0_u32;

    for (line_no, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let kind = tokens.next().unwrap();
        match kind {
            "v" => {
                let vals: Vec<&str> = tokens.collect();
                if vals.len() < 3 {
                    bail!("line {}: vertex needs 3 coordinates", line_no + 1);
                }
                let x: f32 = vals[0]
                    .parse()
                    .with_context(|| format!("line {}: bad x", line_no + 1))?;
                let y: f32 = vals[1]
                    .parse()
                    .with_context(|| format!("line {}: bad y", line_no + 1))?;
                let z: f32 = vals[2]
                    .parse()
                    .with_context(|| format!("line {}: bad z", line_no + 1))?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    bail!("line {}: non-finite vertex coordinate", line_no + 1);
                }
                let raw = [x, y, z];
                positions.push(canonical_pre_ground(raw));
            }
            "vt" => {
                let vals: Vec<&str> = tokens.collect();
                if vals.len() < 2 {
                    bail!(
                        "line {}: texture coordinate needs at least u v",
                        line_no + 1
                    );
                }
                let u: f32 = vals[0]
                    .parse()
                    .with_context(|| format!("line {}: bad u", line_no + 1))?;
                let v: f32 = vals[1]
                    .parse()
                    .with_context(|| format!("line {}: bad v", line_no + 1))?;
                if !u.is_finite() || !v.is_finite() {
                    bail!("line {}: non-finite texture coordinate", line_no + 1);
                }
                uvs.push([u, v]);
            }
            "g" => {
                let name = line[1..].trim();
                if name.is_empty() {
                    continue;
                }
                let id = if let Some(id) = group_lookup.get(name) {
                    *id
                } else {
                    let id = groups.len() as u32;
                    groups.push(name.to_string());
                    group_lookup.insert(name.to_string(), id);
                    id
                };
                current_group = id;
            }
            "f" => {
                if groups.is_empty() {
                    groups.push("default".to_string());
                    group_lookup.insert("default".to_string(), 0);
                }
                let mut corners = Vec::new();
                for token in tokens {
                    let fields: Vec<&str> = token.split('/').collect();
                    if fields.is_empty() || fields[0].is_empty() {
                        bail!("line {}: face corner missing vertex index", line_no + 1);
                    }
                    let vertex = parse_index(fields[0], positions.len(), "vertex")
                        .with_context(|| format!("line {}", line_no + 1))?;
                    if fields.len() < 2 || fields[1].is_empty() {
                        bail!(
                            "line {}: face corner '{token}' needs a texture index (v/vt)",
                            line_no + 1
                        );
                    }
                    let uv = parse_index(fields[1], uvs.len(), "uv")
                        .with_context(|| format!("line {}", line_no + 1))?;
                    if fields.len() > 3 {
                        bail!("line {}: malformed face corner '{token}'", line_no + 1);
                    }
                    corners.push(Corner { vertex, uv });
                }
                if corners.len() < 3 {
                    bail!("line {}: face needs at least 3 corners", line_no + 1);
                }
                faces.push(SourceFace {
                    group_id: current_group,
                    corners,
                });
            }
            // Normals are recomputed smoothly from geometry; other standard
            // metadata/group statements do not affect canonical topology.
            "vn" | "o" | "s" | "usemtl" | "mtllib" | "vp" => {}
            other => bail!("line {}: unsupported OBJ statement '{other}'", line_no + 1),
        }
    }

    if positions.is_empty() || uvs.is_empty() || faces.is_empty() || groups.is_empty() {
        bail!("OBJ is missing vertices, UVs, faces or groups");
    }

    let mut group_vertices = vec![Vec::<u32>::new(); groups.len()];
    let mut seen = vec![false; positions.len()];
    for face in &faces {
        for corner in &face.corners {
            let gi = face.group_id as usize;
            let vi = corner.vertex as usize;
            if !seen[vi] {
                seen[vi] = true;
                group_vertices[gi].push(corner.vertex);
            }
        }
    }
    for list in &mut group_vertices {
        list.sort_unstable();
    }

    let topology_sha256 = topology_hash(&positions, &uvs, &faces, &groups);
    Ok(ParsedObj {
        positions,
        uvs,
        faces,
        groups,
        group_vertices,
        topology_sha256,
    })
}

fn canonical_pre_ground(raw: [f32; 3]) -> [f32; 3] {
    [
        -raw[0] * HM08_RAW_SCALE,
        raw[2] * HM08_RAW_SCALE,
        raw[1] * HM08_RAW_SCALE,
    ]
}

/// Fan-triangulate a source polygon without reordering vertices. A quad
/// becomes (0,1,2) and (0,2,3); the source face remains one logical face.
pub fn triangulate(corners: &[Corner]) -> Vec<[Corner; 3]> {
    let mut out = Vec::with_capacity(corners.len().saturating_sub(2));
    for i in 1..corners.len() - 1 {
        out.push([corners[0], corners[i], corners[i + 1]]);
    }
    out
}

pub fn topology_hash(
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    faces: &[SourceFace],
    groups: &[String],
) -> String {
    let mut h = Sha256::new();
    h.update(b"hm08-character-studio-topology-v1\0");
    h.update((positions.len() as u64).to_le_bytes());
    h.update((uvs.len() as u64).to_le_bytes());
    h.update((groups.len() as u64).to_le_bytes());
    h.update((faces.len() as u64).to_le_bytes());
    for g in groups {
        h.update((g.len() as u64).to_le_bytes());
        h.update(g.as_bytes());
    }
    for f in faces {
        h.update(f.group_id.to_le_bytes());
        h.update((f.corners.len() as u32).to_le_bytes());
        for c in &f.corners {
            h.update(c.vertex.to_le_bytes());
            h.update(c.uv.to_le_bytes());
        }
    }
    hex::encode(h.finalize())
}

/// Convert the source target-file fields `(x, z, y_inverted)` into a
/// canonical LAS delta in metres. Verified against the MPFB 2.0.18 oracle.
pub fn canonical_target_delta(f1: f32, f2: f32, f3: f32) -> [f32; 3] {
    [
        -f1 * HM08_RAW_SCALE,
        f3 * HM08_RAW_SCALE,
        f2 * HM08_RAW_SCALE,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quad_groups_uv_and_negative_indices() {
        let src = "\
# tiny fixture
v 1 2 3
v 2 2 3
v 2 3 3
v 1 3 3
vt 0 0
vt 1 0
vt 1 1
vt 0 1
g body
f 1/1 2/2 3/3 4/4
g helper
f -4/1 -3/2 -2/3
";
        let obj = parse_obj(src).unwrap();
        assert_eq!(obj.positions.len(), 4);
        assert_eq!(obj.uvs.len(), 4);
        assert_eq!(obj.faces.len(), 2);
        assert_eq!(obj.groups, vec!["body", "helper"]);
        assert_eq!(triangulate(&obj.faces[0].corners).len(), 2);
        assert_eq!(triangulate(&obj.faces[1].corners).len(), 1);
        // canonical basis: x=-0.1*x_raw, y=0.1*z_raw, z=0.1*y_raw
        assert_eq!(obj.positions[0], [-0.1, 0.3, 0.2]);
        assert!(obj.topology_sha256.len() == 64);
    }

    #[test]
    fn rejects_malformed_faces_and_zero_indices() {
        assert!(parse_obj("v 0 0 0\nvt 0 0\nv 1 0 0\nv 0 1 0\ng b\nf 0/1 2/1 3/1\n").is_err());
        assert!(parse_obj("v 0 0 0\nvt 0 0\nv 1 0 0\nv 0 1 0\ng b\nf 1 2 3\n").is_err());
        assert!(parse_obj("v 0 0 0\nvt 0 0\nv 1 0 0\nv 0 1 0\ng b\nf 1/1 2/1 9/1\n").is_err());
    }
}
