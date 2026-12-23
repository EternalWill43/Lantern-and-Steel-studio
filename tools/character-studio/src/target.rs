//! Sparse MakeHuman/MPFB `.target` and `.target.gz` parser.

use crate::obj::canonical_target_delta;
use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const MAX_EXPANDED_TARGET_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct SparseTarget {
    pub indices: Vec<u32>,
    pub deltas: Vec<[f32; 3]>,
}

impl SparseTarget {
    pub fn len(&self) -> usize {
        self.indices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

pub fn load_target(path: &Path, vertex_count: usize) -> Result<SparseTarget> {
    let bytes = read_target_bytes(path)?;
    let text = std::str::from_utf8(&bytes)
        .with_context(|| format!("target is not UTF-8: {}", path.display()))?;
    parse_target_str(text, vertex_count)
        .with_context(|| format!("failed to parse target {}", path.display()))
}

fn read_target_bytes(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let is_gzip = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    if is_gzip {
        let decoder = GzDecoder::new(file);
        let mut limited = decoder.take((MAX_EXPANDED_TARGET_BYTES + 1) as u64);
        let mut out = Vec::new();
        limited
            .read_to_end(&mut out)
            .with_context(|| format!("failed to decompress {}", path.display()))?;
        if out.len() > MAX_EXPANDED_TARGET_BYTES {
            bail!(
                "expanded target exceeds {} bytes: {}",
                MAX_EXPANDED_TARGET_BYTES,
                path.display()
            );
        }
        Ok(out)
    } else {
        let meta = file.metadata()?;
        if meta.len() > MAX_EXPANDED_TARGET_BYTES as u64 {
            bail!("target exceeds size limit: {}", path.display());
        }
        let mut out = Vec::with_capacity(meta.len() as usize);
        let mut file = file;
        file.read_to_end(&mut out)?;
        Ok(out)
    }
}

pub fn parse_target_str(text: &str, vertex_count: usize) -> Result<SparseTarget> {
    let mut rows = Vec::<(u32, [f32; 3])>::new();
    for (line_no, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('"') {
            continue;
        }
        // The MPFB format uses exactly one space between the four fields. Extra
        // trailing fields are ignored by upstream; fewer than four is an error.
        let fields: Vec<&str> = line.split(' ').collect();
        if fields.len() < 4 {
            bail!(
                "line {}: expected at least 4 single-space-separated fields",
                line_no + 1
            );
        }
        let index: u32 = fields[0]
            .parse()
            .with_context(|| format!("line {}: bad vertex index", line_no + 1))?;
        if index as usize >= vertex_count {
            bail!(
                "line {}: vertex index {index} out of range (mesh has {vertex_count} vertices)",
                line_no + 1
            );
        }
        let mut vals = [0.0_f32; 3];
        for (slot, field) in fields[1..4].iter().enumerate() {
            let value: f32 = field
                .parse()
                .with_context(|| format!("line {}: bad offset '{field}'", line_no + 1))?;
            if !value.is_finite() {
                bail!("line {}: non-finite target offset", line_no + 1);
            }
            vals[slot] = value;
        }
        rows.push((index, canonical_target_delta(vals[0], vals[1], vals[2])));
    }
    rows.sort_by_key(|(i, _)| *i);
    for pair in rows.windows(2) {
        if pair[0].0 == pair[1].0 {
            bail!("duplicate vertex index {} in target", pair[0].0);
        }
    }
    let mut indices = Vec::with_capacity(rows.len());
    let mut deltas = Vec::with_capacity(rows.len());
    for (i, d) in rows {
        indices.push(i);
        deltas.push(d);
    }
    Ok(SparseTarget { indices, deltas })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;

    #[test]
    fn parses_plain_and_gzip_and_axis_conversion() {
        let text = "# comment\n0 .1 -.2 .3\n2 0 0 0\n";
        let t = parse_target_str(text, 3).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t.indices, vec![0, 2]);
        // canonical delta = (-f1*.1, f3*.1, f2*.1)
        assert!((t.deltas[0][0] + 0.01).abs() < 1e-6);
        assert!((t.deltas[0][1] - 0.03).abs() < 1e-6);
        assert!((t.deltas[0][2] + 0.02).abs() < 1e-6);

        let path = std::env::temp_dir().join(format!(
            "character-studio-target-test-{}.target.gz",
            std::process::id()
        ));
        let mut enc = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        enc.write_all(b"0 .1 0 0\n").unwrap();
        enc.finish().unwrap();
        let loaded = load_target(&path, 3).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.len(), 1);
    }

    #[test]
    fn rejects_malformed_rows() {
        assert!(parse_target_str("0 1 2\n", 3).is_err());
        assert!(parse_target_str("5 1 2 3\n", 1).is_err());
        assert!(parse_target_str("0 NaN 2 3\n", 3).is_err());
        assert!(parse_target_str("0 1 2 3\n0 4 5 6\n", 3).is_err());
        assert!(parse_target_str("0  1 2 3\n", 3).is_err());
    }
}
