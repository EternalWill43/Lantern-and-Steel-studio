//! Deterministic procedural PBR texture synthesis and PNG encoding.
//!
//! Textures are generated from recipe texture-set definitions, never from an
//! external AI or network service. Patterns reuse shared material vocabulary:
//! fabric weave, leather grain, steel/blackened steel, mail and mathematical
//! curve/leaf botanical embroidery borders.
use crate::math::*;
use crate::recipe::{MaterialDef, TextureSetDef};
use anyhow::{Context, Result, ensure};
use std::f64::consts::PI;

#[derive(Clone, Debug)]
pub struct TextureImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct TextureSetOutput {
    pub name: String,
    pub pattern: String,
    pub size: u32,
    pub repeat: [f64; 2],
    pub base_color: TextureImage,
    pub normal: TextureImage,
    pub metallic_roughness: TextureImage,
    pub base_color_sha256: String,
    pub normal_sha256: String,
    pub metallic_roughness_sha256: String,
}

fn hash2(seed: u32, x: u32, y: u32) -> f64 {
    let mut h =
        seed.wrapping_mul(0x9e3779b9) ^ x.wrapping_mul(0x85ebca6b) ^ y.wrapping_mul(0xc2b2ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    (h & 0xffff) as f64 / 65535.0
}

fn value_noise(seed: u32, x: f64, y: f64) -> f64 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let tx = x - xi as f64;
    let ty = y - yi as f64;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let h = |ix: i32, iy: i32| hash2(seed, ix.rem_euclid(4096) as u32, iy.rem_euclid(4096) as u32);
    let a = h(xi, yi) * (1.0 - sx) + h(xi + 1, yi) * sx;
    let b = h(xi, yi + 1) * (1.0 - sx) + h(xi + 1, yi + 1) * sx;
    a * (1.0 - sy) + b * sy
}

fn fbm(seed: u32, x: f64, y: f64, octaves: u32) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += amp * value_noise(seed, x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub(crate) fn linear_to_srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn clamp_rgb(v: [f64; 3]) -> [f64; 3] {
    [
        v[0].clamp(0.0, 1.0),
        v[1].clamp(0.0, 1.0),
        v[2].clamp(0.0, 1.0),
    ]
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().context("write PNG header")?;
        writer.write_image_data(rgba).context("write PNG pixels")?;
    }
    Ok(bytes)
}

fn make_image(width: u32, height: u32, rgba: Vec<u8>) -> Result<TextureImage> {
    let png = encode_png(width, height, &rgba)?;
    Ok(TextureImage {
        width,
        height,
        rgba,
        png,
    })
}

/// Sample pattern scalar fields for one texel in `[0,1)^2`.
fn pattern_height(
    pattern: &str,
    seed: u32,
    u: f64,
    v: f64,
    _accent: bool,
) -> (f64, f64, f64, [f64; 3], f64) {
    // returns (height, roughness, metallic, color, accent_mask)
    match pattern {
        "weave" | "fabric_weave" => {
            let warp = (u * 16.0 * PI).sin().abs();
            let weft = (v * 16.0 * PI).sin().abs();
            let checker = (((u * 8.0).floor() as i32 + (v * 8.0).floor() as i32) & 1) == 0;
            let h = if checker {
                warp * 0.65 + weft * 0.2
            } else {
                weft * 0.65 + warp * 0.2
            };
            let grain = fbm(seed, u * 9.0, v * 9.0, 3) * 0.08;
            (
                0.35 + 0.55 * h + grain,
                0.72 + 0.18 * (1.0 - h),
                0.0,
                [0.0; 3],
                0.0,
            )
        }
        "leather" | "leather_grain" => {
            let n = fbm(seed, u * 6.0, v * 6.0, 4);
            let pores = (value_noise(seed + 7, u * 42.0, v * 42.0) - 0.5) * 0.25;
            let cells = ((u * 18.0 * PI).sin() * (v * 18.0 * PI).sin()).abs();
            let h = 0.35 + 0.4 * n + 0.15 * cells + pores;
            (h, 0.58 + 0.25 * n, 0.0, [0.0; 3], 0.0)
        }
        "steel" | "blackened_steel" => {
            let brushed = fbm(seed, u * 3.0, v * 70.0, 3);
            let pits = (value_noise(seed + 3, u * 95.0, v * 95.0) - 0.5).abs();
            let h = 0.55 + 0.18 * brushed - 0.2 * pits;
            (h, 0.34 + 0.25 * brushed + 0.08 * pits, 1.0, [0.0; 3], 0.0)
        }
        "mail" | "chainmail" => {
            let cu = (u * 8.0).fract() - 0.5;
            let cv = (v * 8.0).fract() - 0.5;
            let ring = ((cu * cu + cv * cv).sqrt() * 5.0).sin().abs();
            let interlock = (((u * 8.0).floor() as i32 + (v * 8.0).floor() as i32) & 1) == 0;
            let h = 0.2 + 0.7 * ring * if interlock { 1.0 } else { 0.7 };
            (h, 0.4 + 0.25 * (1.0 - ring), 0.85, [0.0; 3], 0.0)
        }
        "botanical_embroidery" | "botanical_border" => {
            let fabric = 0.4
                + 0.35 * (u * 30.0 * PI).sin().abs() * (v * 30.0 * PI).sin().abs()
                + 0.08 * fbm(seed, u * 8.0, v * 8.0, 3);
            // Repeated sinuous vine with leaves and rosette dots along a tileable band.
            let mut mask = 0.0_f64;
            for band in [0.18_f64, 0.5_f64, 0.82_f64] {
                let phase = band * 13.0 + seed as f64 * 0.37;
                let vine_v = band + 0.10 * (2.0 * PI * (u * 2.0) + phase).sin();
                let dv = (v - vine_v).abs();
                mask = mask.max((1.0 - dv / 0.035).clamp(0.0, 1.0));
                // leaves along the vine (elliptical petals)
                for k in 0..6 {
                    let t = k as f64 / 6.0;
                    let lu = (u + t + phase * 0.03).fract() - 0.5;
                    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let lv = v - (vine_v + sign * 0.085);
                    let e = (lu / 0.09).powi(2) + (lv / 0.032).powi(2);
                    if e < 1.0 {
                        mask = mask.max(0.65 + 0.35 * (1.0 - e));
                    }
                }
                for k in 0..8 {
                    let cu = (u - k as f64 / 8.0)
                        .abs()
                        .min(1.0 - (u - k as f64 / 8.0).abs());
                    let cv = (v - band).abs();
                    if cu * cu + cv * cv < 0.0016 {
                        mask = mask.max(1.0);
                    }
                }
            }
            // Repeated border at v=0 and v=1 (tileable hem motif).
            let border = (v.min(1.0 - v) < 0.055).then(|| {
                let c = (u * 12.0).fract() - 0.5;
                (1.0 - (c * c * 140.0 + (v.min(1.0 - v) - 0.025).abs() * 140.0).min(1.0)).max(0.0)
            });
            if let Some(b) = border {
                mask = mask.max(b);
            }
            let h = fabric + mask * 0.75;
            let rough = 0.72 - 0.42 * mask;
            let metal = 0.05 + 0.9 * mask;
            (h, rough, metal, [0.0; 3], mask.clamp(0.0, 1.0))
        }
        _ => {
            let n = fbm(seed, u * 8.0, v * 8.0, 3);
            (0.4 + 0.2 * n, 0.6, 0.0, [0.0; 3], 0.0)
        }
    }
}

pub(crate) fn hex_sha(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

pub fn generate_texture_set(
    name: &str,
    set: &TextureSetDef,
    mat: &MaterialDef,
) -> Result<TextureSetOutput> {
    if crate::prop_textures::is_prop_pattern(&set.pattern) {
        return crate::prop_textures::generate(name, set, mat);
    }
    ensure!(
        (16..=2048).contains(&set.size),
        "texture_set '{name}' size must be 16..=2048"
    );
    let n = set.size;
    let base = set.base_color.unwrap_or(mat.color);
    let secondary = set
        .secondary_color
        .unwrap_or([base[0] * 0.62, base[1] * 0.62, base[2] * 0.62]);
    let accent = set.accent_color.unwrap_or([0.72, 0.48, 0.15]);
    let rough_base = set.roughness.unwrap_or(mat.rough);
    let metal_base = set.metallic.unwrap_or(mat.metal);
    let relief = set.relief.unwrap_or(1.0) * 2.4;
    let mut base_rgba = vec![0u8; (n * n * 4) as usize];
    let mut normal_rgba = vec![0u8; (n * n * 4) as usize];
    let mut orm_rgba = vec![0u8; (n * n * 4) as usize];
    let mut heights = vec![0.0_f64; (n * n) as usize];
    let mut aux = vec![(0.0_f64, 0.0_f64, 0.0_f64, [0.0_f64; 3], 0.0_f64); (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let u = x as f64 / n as f64;
            let v = y as f64 / n as f64;
            let (h, r, m, _, mask) = pattern_height(&set.pattern, set.seed, u, v, true);
            let idx = (y * n + x) as usize;
            heights[idx] = h;
            aux[idx] = (h, r, m, [0.0; 3], mask);
            let fabric_var = fbm(set.seed + 11, u * 5.0, v * 5.0, 3);
            let col = if set.pattern.contains("botanical") {
                let base_mix = mix(base, secondary, (fabric_var * 0.55).clamp(0.0, 0.55));
                mix(base_mix, accent, mask)
            } else {
                let shade = 0.78 + 0.22 * h + 0.08 * (fabric_var - 0.5);
                clamp_rgb(mul(base, shade))
            };
            let roughness = (r * (rough_base / 0.62).clamp(0.4, 1.6)).clamp(0.05, 1.0);
            let metallic = if set.pattern.contains("botanical") {
                (metal_base * (1.0 - mask) + mask).clamp(0.0, 1.0)
            } else {
                metal_base.clamp(0.0, 1.0)
            };
            let p = idx * 4;
            // Recipe colours are linear RGB; glTF base-colour PNGs are sRGB.
            base_rgba[p] = (linear_to_srgb(col[0]) * 255.0).round().clamp(0.0, 255.0) as u8;
            base_rgba[p + 1] = (linear_to_srgb(col[1]) * 255.0).round().clamp(0.0, 255.0) as u8;
            base_rgba[p + 2] = (linear_to_srgb(col[2]) * 255.0).round().clamp(0.0, 255.0) as u8;
            base_rgba[p + 3] = 255;
            orm_rgba[p] = 255;
            orm_rgba[p + 1] = (roughness * 255.0).round().clamp(0.0, 255.0) as u8;
            orm_rgba[p + 2] = (metallic * 255.0).round().clamp(0.0, 255.0) as u8;
            orm_rgba[p + 3] = 255;
        }
    }
    // Tangent-space normal from wrapped height finite differences.
    for y in 0..n {
        for x in 0..n {
            let h = |xx: u32, yy: u32| heights[(yy * n + xx) as usize];
            let xl = (x + n - 1) % n;
            let xr = (x + 1) % n;
            let yd = (y + n - 1) % n;
            let yu = (y + 1) % n;
            let dx = (h(xr, y) - h(xl, y)) * relief;
            let dy = (h(x, yu) - h(x, yd)) * relief;
            // Image rows run down while glTF tangent-space +Y points up.
            let normal = unit([-dx, dy, 1.0]);
            let p = ((y * n + x) * 4) as usize;
            normal_rgba[p] = ((normal[0] * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            normal_rgba[p + 1] = ((normal[1] * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            normal_rgba[p + 2] = ((normal[2] * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            normal_rgba[p + 3] = 255;
        }
    }
    let base_color = make_image(n, n, base_rgba)?;
    let normal = make_image(n, n, normal_rgba)?;
    let metallic_roughness = make_image(n, n, orm_rgba)?;
    let base_color_sha256 = hex_sha(&base_color.png);
    let normal_sha256 = hex_sha(&normal.png);
    let metallic_roughness_sha256 = hex_sha(&metallic_roughness.png);
    Ok(TextureSetOutput {
        name: name.to_string(),
        pattern: set.pattern.clone(),
        size: n,
        repeat: if set.tile_mm.is_some() {
            [1.0, 1.0]
        } else {
            set.repeat
        },
        base_color,
        normal,
        metallic_roughness,
        base_color_sha256,
        normal_sha256,
        metallic_roughness_sha256,
    })
}

/// Minimal standard base64 for local data-URL previews.
pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
