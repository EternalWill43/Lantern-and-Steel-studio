//! Minimal bounded reader for binary FBX 7.x files (Mixamo animation imports).
//!
//! This is not a general FBX SDK. It preserves the node/property tree needed to
//! read Mixamo armature rest transforms and animation curves without Blender or
//! Python at runtime. Mesh geometry/skin arrays in with-skin FBX downloads are
//! parsed structurally but ignored by the animation importer.

use anyhow::{Result, bail, ensure};
use flate2::read::ZlibDecoder;
use std::io::Read;

pub const FBX_BINARY_MAGIC: &[u8; 23] = b"Kaydara FBX Binary  \x00\x1a\x00";
const MAX_NODES: usize = 500_000;
const MAX_DEPTH: usize = 128;
const MAX_ARRAY_ELEMENTS: usize = 8_000_000;
const MAX_UNCOMPRESSED_ARRAY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub enum FbxProp {
    I16(i16),
    Bool(bool),
    I32(i32),
    F32(f32),
    F64(f64),
    I64(i64),
    F32Array(Vec<f32>),
    F64Array(Vec<f64>),
    I64Array(Vec<i64>),
    I32Array(Vec<i32>),
    BoolArray(Vec<u8>),
    String(String),
    Raw(Vec<u8>),
}

impl FbxProp {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            FbxProp::I16(v) => Some(*v as i64),
            FbxProp::I32(v) => Some(*v as i64),
            FbxProp::I64(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            FbxProp::F32(v) => Some(*v as f64),
            FbxProp::F64(v) => Some(*v),
            FbxProp::I16(v) => Some(*v as f64),
            FbxProp::I32(v) => Some(*v as f64),
            FbxProp::I64(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            FbxProp::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_i64_slice(&self) -> Option<&[i64]> {
        match self {
            FbxProp::I64Array(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_f64_values(&self) -> Option<Vec<f64>> {
        match self {
            FbxProp::F32Array(v) => Some(v.iter().map(|x| *x as f64).collect()),
            FbxProp::F64Array(v) => Some(v.clone()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FbxNode {
    pub name: String,
    pub props: Vec<FbxProp>,
    pub children: Vec<FbxNode>,
}

impl FbxNode {
    pub fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FbxNode> {
        self.children.iter().filter(move |c| c.name == name)
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    version: u32,
    nodes: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn need(&self, n: usize) -> Result<()> {
        ensure!(
            self.pos
                .checked_add(n)
                .is_some_and(|end| end <= self.bytes.len()),
            "truncated FBX file at byte {}",
            self.pos
        );
        Ok(())
    }

    fn read_u8(&mut self) -> Result<u8> {
        self.need(1)?;
        let v = self.bytes[self.pos];
        self.pos += 1;
        Ok(v)
    }

    fn read_u32(&mut self) -> Result<u32> {
        self.need(4)?;
        let v = u32::from_le_bytes(self.bytes[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }

    fn read_u64(&mut self) -> Result<u64> {
        self.need(8)?;
        let v = u64::from_le_bytes(self.bytes[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }

    fn read_i16(&mut self) -> Result<i16> {
        self.need(2)?;
        let v = i16::from_le_bytes(self.bytes[self.pos..self.pos + 2].try_into().unwrap());
        self.pos += 2;
        Ok(v)
    }

    fn read_i32(&mut self) -> Result<i32> {
        self.need(4)?;
        let v = i32::from_le_bytes(self.bytes[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }

    fn read_i64(&mut self) -> Result<i64> {
        self.need(8)?;
        let v = i64::from_le_bytes(self.bytes[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }

    fn read_f32(&mut self) -> Result<f32> {
        self.need(4)?;
        let v = f32::from_le_bytes(self.bytes[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }

    fn read_f64(&mut self) -> Result<f64> {
        self.need(8)?;
        let v = f64::from_le_bytes(self.bytes[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        self.need(n)?;
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn read_string(&mut self) -> Result<String> {
        let n = self.read_u32()? as usize;
        ensure!(
            n <= 4 * 1024 * 1024,
            "FBX string property too large ({n} bytes)"
        );
        Ok(String::from_utf8_lossy(self.read_bytes(n)?).into_owned())
    }

    fn read_array_header(&mut self) -> Result<(usize, u32, usize)> {
        let n = self.read_u32()? as usize;
        let encoding = self.read_u32()?;
        let compressed_len = self.read_u32()? as usize;
        ensure!(
            n <= MAX_ARRAY_ELEMENTS,
            "FBX array too large ({n} elements)"
        );
        ensure!(encoding <= 1, "unsupported FBX array encoding {encoding}");
        Ok((n, encoding, compressed_len))
    }

    fn read_array_bytes(
        &mut self,
        n: usize,
        encoding: u32,
        compressed_len: usize,
        elem_bytes: usize,
    ) -> Result<Vec<u8>> {
        let expected = n
            .checked_mul(elem_bytes)
            .ok_or_else(|| anyhow::anyhow!("FBX array byte length overflow"))?;
        ensure!(
            expected <= MAX_UNCOMPRESSED_ARRAY_BYTES,
            "FBX array expands to {expected} bytes (limit {MAX_UNCOMPRESSED_ARRAY_BYTES})"
        );
        let payload = self.read_bytes(compressed_len)?;
        if encoding == 0 {
            ensure!(
                payload.len() == expected,
                "FBX array length mismatch: expected {expected}, got {}",
                payload.len()
            );
            Ok(payload.to_vec())
        } else {
            let mut decoder = ZlibDecoder::new(payload);
            let mut out = Vec::with_capacity(expected.min(1024 * 1024));
            decoder
                .by_ref()
                .take((MAX_UNCOMPRESSED_ARRAY_BYTES + 1) as u64)
                .read_to_end(&mut out)
                .map_err(|e| anyhow::anyhow!("invalid zlib-compressed FBX array: {e}"))?;
            ensure!(
                out.len() == expected,
                "decompressed FBX array length mismatch: expected {expected}, got {}",
                out.len()
            );
            Ok(out)
        }
    }

    fn read_prop(&mut self) -> Result<FbxProp> {
        let tag = self.read_u8()?;
        Ok(match tag {
            b'Y' => FbxProp::I16(self.read_i16()?),
            b'C' => FbxProp::Bool(self.read_u8()? != 0),
            b'I' => FbxProp::I32(self.read_i32()?),
            b'F' => FbxProp::F32(self.read_f32()?),
            b'D' => FbxProp::F64(self.read_f64()?),
            b'L' => FbxProp::I64(self.read_i64()?),
            b'S' => FbxProp::String(self.read_string()?),
            b'R' => {
                let n = self.read_u32()? as usize;
                ensure!(n <= MAX_UNCOMPRESSED_ARRAY_BYTES, "FBX raw blob too large");
                FbxProp::Raw(self.read_bytes(n)?.to_vec())
            }
            b'f' => {
                let (n, enc, clen) = self.read_array_header()?;
                let bytes = self.read_array_bytes(n, enc, clen, 4)?;
                let mut out = Vec::with_capacity(n);
                for c in bytes.chunks_exact(4) {
                    out.push(f32::from_le_bytes(c.try_into().unwrap()));
                }
                FbxProp::F32Array(out)
            }
            b'd' => {
                let (n, enc, clen) = self.read_array_header()?;
                let bytes = self.read_array_bytes(n, enc, clen, 8)?;
                let mut out = Vec::with_capacity(n);
                for c in bytes.chunks_exact(8) {
                    out.push(f64::from_le_bytes(c.try_into().unwrap()));
                }
                FbxProp::F64Array(out)
            }
            b'l' => {
                let (n, enc, clen) = self.read_array_header()?;
                let bytes = self.read_array_bytes(n, enc, clen, 8)?;
                let mut out = Vec::with_capacity(n);
                for c in bytes.chunks_exact(8) {
                    out.push(i64::from_le_bytes(c.try_into().unwrap()));
                }
                FbxProp::I64Array(out)
            }
            b'i' => {
                let (n, enc, clen) = self.read_array_header()?;
                let bytes = self.read_array_bytes(n, enc, clen, 4)?;
                let mut out = Vec::with_capacity(n);
                for c in bytes.chunks_exact(4) {
                    out.push(i32::from_le_bytes(c.try_into().unwrap()));
                }
                FbxProp::I32Array(out)
            }
            b'b' => {
                let (n, enc, clen) = self.read_array_header()?;
                let bytes = self.read_array_bytes(n, enc, clen, 1)?;
                FbxProp::BoolArray(bytes)
            }
            other => bail!("unsupported FBX property type '{}'", other as char),
        })
    }

    fn read_node(&mut self, depth: usize) -> Result<Option<FbxNode>> {
        ensure!(depth <= MAX_DEPTH, "FBX node nesting exceeds {MAX_DEPTH}");
        let end_offset;
        let num_props;
        if self.version >= 7500 {
            end_offset = self.read_u64()?;
            num_props = self.read_u64()? as usize;
            let _prop_list_len = self.read_u64()?;
        } else {
            end_offset = self.read_u32()? as u64;
            num_props = self.read_u32()? as usize;
            let _prop_list_len = self.read_u32()?;
        }
        let name_len = self.read_u8()? as usize;
        if end_offset == 0 {
            return Ok(None);
        }
        ensure!(
            end_offset <= self.bytes.len() as u64 && end_offset as usize >= self.pos,
            "invalid FBX node end offset {end_offset}"
        );
        self.nodes += 1;
        ensure!(
            self.nodes <= MAX_NODES,
            "FBX node count exceeds {MAX_NODES}"
        );
        ensure!(name_len <= 256, "FBX node name too long");
        let name = String::from_utf8_lossy(self.read_bytes(name_len)?).into_owned();
        ensure!(
            num_props <= 1_000_000,
            "FBX node property count too large ({num_props})"
        );
        let mut props = Vec::with_capacity(num_props.min(64));
        for _ in 0..num_props {
            props.push(self.read_prop()?);
        }
        let end = end_offset as usize;
        let mut children = Vec::new();
        while self.pos < end {
            match self.read_node(depth + 1)? {
                Some(child) => children.push(child),
                None => break,
            }
        }
        ensure!(
            self.pos <= end,
            "FBX node '{}' overran its end offset",
            name
        );
        self.pos = end;
        Ok(Some(FbxNode {
            name,
            props,
            children,
        }))
    }
}

/// Parse the top-level node records of a binary FBX 7.x file.
pub fn parse_binary_fbx(bytes: &[u8]) -> Result<Vec<FbxNode>> {
    ensure!(bytes.len() > 27, "FBX file is too small");
    if bytes.starts_with(b"; FBX") {
        bail!("ASCII FBX is unsupported; download a standard FBX Binary (.fbx) from Mixamo");
    }
    ensure!(
        &bytes[..23] == FBX_BINARY_MAGIC,
        "not a binary FBX file (expected Kaydara FBX Binary header)"
    );
    let version = u32::from_le_bytes(bytes[23..27].try_into().unwrap());
    ensure!(
        (7000..=7700).contains(&version),
        "unsupported FBX binary version {version} (supported: 7000-7700)"
    );
    let mut reader = Reader {
        bytes,
        pos: 27,
        version,
        nodes: 0,
    };
    let mut top = Vec::new();
    while reader.remaining() > 0 {
        // A top-level null record followed by footer padding ends the node stream.
        if reader.remaining() < if version >= 7500 { 25 } else { 13 } {
            break;
        }
        match reader.read_node(0)? {
            Some(node) => top.push(node),
            None => break,
        }
    }
    ensure!(!top.is_empty(), "FBX file contains no top-level nodes");
    ensure!(
        top.iter().any(|n| n.name == "Objects"),
        "FBX file has no Objects node"
    );
    Ok(top)
}
