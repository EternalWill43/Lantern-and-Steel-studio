//! Seamlessly tileable procedural PBR patterns for low-triangle props.
//!
//! Every pattern is evaluated on periodic lattices, so opposite texture edges
//! match exactly and UVs may repeat freely. Convention: the grain, board, strand
//! or brush direction runs along **U**; boards and strands stack along **V**.
//! Cavity occlusion derived from the height field is baked lightly into the base
//! colour and stored in the red channel of the metallic/roughness image.
use crate::math::*;
use crate::recipe::{MaterialDef, TextureSetDef};
use crate::textures::{TextureImage, TextureSetOutput, hex_sha, linear_to_srgb};
use anyhow::{Context, Result, ensure};
use std::f64::consts::PI;

/// Prop pattern names accepted in `texture_sets.*.pattern`.
pub const PROP_PATTERNS: &[&str] = &[
    "wood_grain",
    "wood_planks",
    "painted_wood",
    "forged_metal",
    "brushed_metal",
    "rusted_metal",
    "worn_leather",
    "cloth_weave",
    "rough_stone",
    "stone_blocks",
    "rope_twist",
    "leaded_glass",
];

/// Painted divisions available to `painted_wood`.
pub const MOTIFS: &[&str] = &["plain", "pale", "quarterly", "bend", "chevron", "cross"];

pub fn is_prop_pattern(pattern: &str) -> bool {
    PROP_PATTERNS.contains(&pattern)
}

/// Pattern defaults: `(cells, relief depth as a fraction of the tile, roughness, metallic)`.
fn defaults(pattern: &str) -> (u32, f64, f64, f64) {
    match pattern {
        "wood_grain" => (5, 0.010, 0.74, 0.0),
        "wood_planks" => (4, 0.018, 0.78, 0.0),
        "painted_wood" => (6, 0.012, 0.62, 0.0),
        "forged_metal" => (7, 0.014, 0.46, 1.0),
        "brushed_metal" => (1, 0.003, 0.30, 1.0),
        "rusted_metal" => (6, 0.014, 0.50, 1.0),
        "worn_leather" => (18, 0.012, 0.66, 0.0),
        "cloth_weave" => (16, 0.022, 0.92, 0.0),
        "rough_stone" => (5, 0.030, 0.90, 0.0),
        "stone_blocks" => (4, 0.030, 0.90, 0.0),
        "rope_twist" => (3, 0.080, 0.92, 0.0),
        "leaded_glass" => (4, 0.020, 0.22, 0.0),
        _ => (4, 0.01, 0.6, 0.0),
    }
}

fn hash(seed: u32, x: i64, y: i64) -> f64 {
    let mut h = seed.wrapping_mul(0x9e37_79b9)
        ^ (x as u32).wrapping_mul(0x85eb_ca6b)
        ^ (y as u32).wrapping_mul(0xc2b2_ae35).rotate_left(13);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h & 0xffff) as f64 / 65535.0
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise with `fu` by `fv` lattice cells per tile, periodic in both axes.
/// Requires `u` and `v` in `0..=1`, so wrapping needs a compare, not a division.
fn noise(seed: u32, u: f64, v: f64, fu: i64, fv: i64) -> f64 {
    debug_assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
    let (x, y) = (u * fu as f64, v * fv as f64);
    let (xi, yi) = (x as i64, y as i64);
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - xi as f64), ease(y - yi as f64));
    let wrap = |i: i64, n: i64| if i >= n { i - n } else { i };
    let (x0, x1) = (wrap(xi, fu), wrap(xi + 1, fu));
    let (y0, y1) = (wrap(yi, fv), wrap(yi + 1, fv));
    let a = hash(seed, x0, y0) * (1.0 - tx) + hash(seed, x1, y0) * tx;
    let b = hash(seed, x0, y1) * (1.0 - tx) + hash(seed, x1, y1) * tx;
    a * (1.0 - ty) + b * ty
}

/// Fractal noise; octaves above `limit` cells (Nyquist) are dropped.
fn fbm(seed: u32, u: f64, v: f64, fu: i64, fv: i64, octaves: u32, limit: i64) -> f64 {
    let (mut sum, mut amp, mut norm) = (0.0, 0.5, 0.0);
    let (mut fu, mut fv) = (fu, fv);
    for o in 0..octaves {
        if o > 0 && fu.max(fv) > limit {
            break;
        }
        sum += amp * noise(seed.wrapping_add(o * 101), u, v, fu, fv);
        norm += amp;
        amp *= 0.5;
        fu *= 2;
        fv *= 2;
    }
    sum / norm
}

/// Periodic Worley cells: `(nearest, second nearest, cell random)` in cell units.
/// Requires `u` and `v` in `0..=1`.
fn cells(seed: u32, u: f64, v: f64, fu: i64, fv: i64) -> (f64, f64, f64) {
    let (x, y) = (u * fu as f64, v * fv as f64);
    let (xi, yi) = (x as i64, y as i64);
    let wrap = |i: i64, n: i64| match i {
        i if i < 0 => i + n,
        i if i >= n => i - n,
        i => i,
    };
    let (mut f1, mut f2, mut nearest) = (81.0, 81.0, (0, 0));
    for cy in yi - 1..=yi + 1 {
        let wy = wrap(cy, fv);
        for cx in xi - 1..=xi + 1 {
            let wx = wrap(cx, fu);
            let px = cx as f64 + 0.15 + 0.7 * hash(seed, wx, wy) - x;
            let py = cy as f64 + 0.15 + 0.7 * hash(seed.wrapping_add(17), wx, wy) - y;
            let d = px * px + py * py;
            if d < f1 {
                (f2, f1) = (f1, d);
                nearest = (wx, wy);
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    let id = hash(seed.wrapping_add(31), nearest.0, nearest.1);
    (f1.sqrt(), f2.sqrt(), id)
}

struct Texel {
    color: Vec3,
    height: f64,
    rough: f64,
    metal: f64,
}

struct Ctx<'a> {
    seed: u32,
    cells: i64,
    wear: f64,
    limit: i64,
    base: Vec3,
    dark: Vec3,
    accent: Vec3,
    rough: f64,
    metal: f64,
    motif: &'a str,
}

/// Growth rings, fine fibres and the occasional knot. Returns `(tone, height)`.
fn wood(c: &Ctx, seed: u32, u: f64, v: f64, rings: i64) -> (f64, f64) {
    let wobble = fbm(seed + 3, u, v, 2, 3, 2, c.limit);
    let (ku, kv) = (hash(seed, 91, 7), hash(seed, 13, 57));
    let wrap = |d: f64| (d + 0.5).rem_euclid(1.0) - 0.5;
    let (du, dv) = (wrap(u - ku) / 0.10, wrap(v - kv) / 0.055);
    let knot = (-(du * du + dv * dv)).exp();
    let phase = v * rings as f64 + 1.6 * wobble + 1.3 * knot;
    let f = phase.rem_euclid(1.0);
    // Slow earlywood ramp followed by a sharper dark latewood line.
    let ring = smooth(0.0, 0.78, f) * (1.0 - smooth(0.86, 1.0, f));
    let fibre = fbm(seed + 5, u, v, 3, 40, 3, c.limit);
    let streak = noise(seed + 9, u, v, 2, 14);
    let tone = (0.36 * (1.0 - ring) + 0.38 * fibre + 0.26 * streak) * (1.0 - 0.75 * knot);
    (tone.clamp(0.0, 1.0), 0.35 * tone + 0.65 * fibre)
}

fn wood_color(c: &Ctx, tone: f64, shift: f64) -> Vec3 {
    let k = smooth(0.12, 0.72, tone);
    mul(lerp(c.dark, c.base, k), (0.82 + 0.36 * tone) * shift)
}

/// Which part of a painted motif covers this texel: `true` = accent colour.
fn motif_at(motif: &str, u: f64, v: f64) -> bool {
    let (x, y) = (u - 0.5, v - 0.5);
    match motif {
        "pale" => x.abs() < 0.17,
        "quarterly" => (x < 0.0) != (y < 0.0),
        "bend" => (x - y).abs() < 0.17,
        "chevron" => (y - 0.12 + 0.02 - x.abs() * 0.9).abs() < 0.12,
        "cross" => x.abs() < 0.10 || (y + 0.06).abs() < 0.10,
        _ => false,
    }
}

fn texel(pattern: &str, c: &Ctx, u: f64, v: f64) -> Texel {
    let s = c.seed;
    let grime = fbm(s + 71, u, v, 3, 3, 4, c.limit);
    match pattern {
        "wood_grain" => {
            let (tone, h) = wood(c, s, u, v, c.cells);
            let worn = c.wear * smooth(0.52, 0.72, grime);
            let grey = [0.30, 0.28, 0.25];
            Texel {
                color: lerp(
                    wood_color(c, tone, 1.0),
                    mul(grey, 0.6 + 0.8 * tone),
                    worn * 0.7,
                ),
                height: h,
                rough: c.rough + 0.10 * (1.0 - tone) + 0.10 * worn,
                metal: c.metal,
            }
        }
        "wood_planks" | "painted_wood" => {
            let x = v * c.cells as f64;
            let board = x.floor() as i64;
            let f = x - board as f64;
            let r = hash(s + 200, board, 0);
            let edge = f.min(1.0 - f);
            let ragged = 0.03 + 0.025 * noise(s + 40 + board as u32, u, 0.0, 9, 1);
            let gap = 1.0 - smooth(ragged * 0.5, ragged * 1.5, edge);
            let bs = s.wrapping_add(1 + (board as u32) * 37);
            let shifted = (u + r).rem_euclid(1.0);
            let (tone, h) = wood(c, bs, shifted, v, c.cells * 2);
            let round = smooth(0.0, 0.16, edge);
            let mut color = wood_color(c, tone, 0.80 + 0.40 * r);
            let worn = c.wear * smooth(0.50, 0.72, grime);
            color = lerp(color, mul([0.30, 0.28, 0.25], 0.6 + 0.8 * tone), worn * 0.6);
            let mut height = 0.25 * h + 0.75 * round;
            let mut rough = c.rough + 0.10 * (1.0 - tone);
            if pattern == "painted_wood" {
                // `secondary_color` is the bare wood; base/accent are the paint.
                let bare = mul(
                    lerp(mul(c.dark, 0.45), c.dark, smooth(0.1, 0.7, tone)),
                    0.8 + 0.4 * r,
                );
                let field = if motif_at(c.motif, u, v) {
                    c.accent
                } else {
                    c.base
                };
                let paint = mul(field, 0.80 + 0.22 * grime + 0.10 * tone);
                let flake = fbm(s + 90, u, v, 6, 18, 4, c.limit) + 0.30 * (1.0 - round);
                let cut = 0.98 - 0.55 * c.wear;
                let chipped = smooth(cut - 0.05, cut + 0.03, flake);
                color = lerp(paint, bare, chipped);
                height += 0.12 * (1.0 - chipped);
                rough += 0.18 * chipped;
            }
            Texel {
                color: mul(color, 1.0 - 0.80 * gap),
                height,
                rough: rough + 0.12 * gap,
                metal: c.metal,
            }
        }
        "forged_metal" | "rusted_metal" => {
            // Overlapping hammer facets.
            let (f1, _, id) = cells(s, u, v, c.cells, c.cells);
            let (g1, _, _) = cells(s + 5, u, v, c.cells * 2, c.cells * 2);
            let dent = (f1 * f1).min(1.0) * 0.7 + (g1 * g1).min(1.0) * 0.3;
            let scale = fbm(s + 7, u, v, 5, 5, 4, c.limit);
            let mut color = mul(
                lerp(c.base, c.dark, smooth(0.42, 0.75, scale) * 0.75),
                0.78 + 0.22 * dent + 0.18 * id,
            );
            let mut rough = c.rough + 0.22 * (scale - 0.5) - 0.10 * dent;
            let mut metal = c.metal;
            let mut height = dent + 0.15 * scale;
            // Bright worn facet rims.
            color = lerp(
                color,
                [0.62, 0.62, 0.60],
                c.wear * 0.45 * smooth(0.45, 0.85, dent),
            );
            if pattern == "rusted_metal" {
                let n = fbm(s + 50, u, v, 3, 3, 5, c.limit);
                let cut = 0.78 - 0.55 * c.wear;
                let rust = smooth(cut - 0.05, cut + 0.09, n);
                let fine = fbm(s + 60, u, v, 24, 24, 2, c.limit);
                let tint = mul(c.accent, 0.45 + 0.95 * fine);
                color = lerp(color, tint, rust);
                rough = rough * (1.0 - rust) + 0.94 * rust;
                metal *= 1.0 - 0.9 * rust;
                height += rust * (0.25 + 0.35 * fine);
            }
            Texel {
                color,
                height,
                rough,
                metal,
            }
        }
        "brushed_metal" => {
            let streak = fbm(s, u, v, 2, 48, 3, c.limit);
            let long = noise(s + 4, u, v, 1, 24);
            let scratch = smooth(0.80, 0.90, noise(s + 8, u, v, 3, c.limit.min(64)));
            let tarnish = c.wear * smooth(0.48, 0.78, grime);
            let lit = 0.80 + 0.22 * streak + 0.10 * long + 0.10 * scratch;
            Texel {
                color: lerp(mul(c.base, lit), c.dark, tarnish * 0.8),
                height: 0.6 * streak + 0.4 * scratch,
                rough: c.rough + 0.20 * (streak - 0.5) + 0.35 * tarnish,
                metal: c.metal,
            }
        }
        "worn_leather" => {
            let (f1, f2, id) = cells(s, u, v, c.cells, c.cells);
            let crease = smooth(0.0, 0.32, f2 - f1);
            let fold = fbm(s + 6, u, v, 4, 3, 3, c.limit);
            let worn = c.wear * smooth(0.50, 0.75, grime);
            let tone = 0.62 + 0.28 * crease + 0.10 * id + 0.22 * (fold - 0.5);
            let worn_tint = add(mul(c.base, 1.35), [0.05, 0.035, 0.02]);
            Texel {
                color: mul(lerp(lerp(c.dark, c.base, crease), worn_tint, worn), tone),
                height: 0.55 * crease + 0.45 * fold,
                rough: c.rough + 0.14 * (1.0 - crease) - 0.16 * worn,
                metal: c.metal,
            }
        }
        "cloth_weave" => {
            let n = c.cells + c.cells % 2; // plain weave repeats every two threads
            let (x, y) = (u * n as f64, v * n as f64);
            let (xi, yi) = (x.floor() as i64, y.floor() as i64);
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let warp_up = (xi + yi).rem_euclid(2) == 0;
            // Thread profile across its width, bowed along its visible length.
            let (across, along) = if warp_up { (fx, fy) } else { (fy, fx) };
            let height = (PI * across).sin().sqrt() * (0.55 + 0.45 * (PI * along).sin());
            let thread = if warp_up {
                hash(s + 1, xi, 0)
            } else {
                hash(s + 2, yi, 1)
            };
            let own = if warp_up {
                c.base
            } else {
                lerp(c.base, c.dark, 0.35)
            };
            let faded = c.wear * smooth(0.45, 0.75, grime);
            let color = mul(own, (0.62 + 0.38 * height) * (0.86 + 0.28 * thread));
            Texel {
                color: lerp(
                    color,
                    mul([0.42, 0.40, 0.36], 0.6 + 0.4 * height),
                    faded * 0.5,
                ),
                height,
                rough: c.rough,
                metal: c.metal,
            }
        }
        "rough_stone" | "stone_blocks" => {
            let mut joint = 0.0;
            let mut round = 1.0;
            let mut tone = 1.0;
            let mut ss = s;
            if pattern == "stone_blocks" {
                let y = v * c.cells as f64;
                let row = y.floor() as i64;
                // Two blocks per row length unit; running bond stays periodic.
                let cols = (c.cells / 2).max(1);
                let x = u * cols as f64 + 0.5 * row.rem_euclid(2) as f64;
                let jag = 0.05 * (noise(s + 33, u, v, 16, 16) - 0.5);
                let col = (x.floor() as i64).rem_euclid(cols);
                let fx = x - x.floor();
                let fy = y - row as f64;
                let aspect = c.cells as f64 / cols as f64;
                let edge = (fx.min(1.0 - fx) * aspect).min(fy.min(1.0 - fy)) + jag;
                joint = 1.0 - smooth(0.035, 0.085, edge);
                round = smooth(0.03, 0.22, edge);
                tone = 0.74 + 0.50 * hash(s + 60, col, row);
                ss = s + 1 + (row as u32) * 13 + col as u32;
            }
            let (f1, f2, id) = cells(ss, u, v, c.cells * 2, c.cells * 2);
            let chip = smooth(0.0, 0.5, f2 - f1);
            let body = fbm(ss + 3, u, v, 4, 4, 5, c.limit);
            let speck = noise(ss + 8, u, v, c.limit.min(64), c.limit.min(64));
            let mut color = lerp(c.dark, c.base, smooth(0.25, 0.70, body));
            color = mul(
                color,
                (0.80 + 0.14 * chip + 0.10 * id + 0.18 * (speck - 0.5)) * tone,
            );
            // `accent_color` is moss/lichen that settles with wear.
            let moss = c.wear * smooth(0.52, 0.70, grime) * (0.5 + 0.5 * speck);
            color = lerp(color, c.accent, moss * 0.85);
            color = lerp(color, mul(c.dark, 0.55), joint * 0.85);
            Texel {
                color,
                height: 0.55 * round + 0.30 * body + 0.15 * chip,
                rough: c.rough + 0.08 * (speck - 0.5),
                metal: c.metal,
            }
        }
        "rope_twist" => {
            // Strands climb one V tile per `cells` strands, so both axes repeat.
            let phase = u * c.cells as f64 + v * 3.0;
            let strand = phase.floor() as i64;
            let f = phase - phase.floor();
            let height = (PI * f).sin().max(0.0).sqrt();
            let fibre = noise(s + 2, u, v, (c.cells * 5).min(c.limit), 9);
            let hair = noise(s + 6, u, v, c.limit.min(48), c.limit.min(48));
            let tone = 0.42 + 0.58 * height;
            let vary = 0.86 + 0.28 * hash(s, strand.rem_euclid(3), 5);
            Texel {
                color: mul(
                    lerp(c.dark, c.base, (0.35 + 0.65 * fibre) * height),
                    tone * vary * (0.85 + 0.3 * hair) * (1.0 - 0.35 * c.wear * grime),
                ),
                height: height * 0.9 + 0.1 * hair,
                rough: c.rough,
                metal: c.metal,
            }
        }
        _ => {
            // leaded_glass: diamond quarries between dark lead cames.
            let n = c.cells as f64;
            let (a, b) = (u * n + v * n, u * n - v * n);
            let edge = |t: f64| (t - t.floor()).min(1.0 - (t - t.floor()));
            let e = edge(a).min(edge(b));
            let lead = 1.0 - smooth(0.05, 0.09, e);
            let pane = hash(
                s,
                (a.floor() as i64).rem_euclid(c.cells),
                (b.floor() as i64).rem_euclid(c.cells),
            );
            let ripple = fbm(s + 4, u, v, 6, 6, 3, c.limit);
            // Brightest where a flame would sit, falling off to the edges.
            let glow = (1.0 - 1.6 * ((u - 0.5).powi(2) + (v - 0.55).powi(2))).clamp(0.25, 1.0);
            let glass = mul(
                lerp(c.accent, c.base, 0.25 + 0.75 * pane),
                (0.65 + 0.5 * ripple) * glow,
            );
            Texel {
                color: lerp(glass, c.dark, lead),
                height: lead + 0.15 * ripple * (1.0 - lead),
                rough: c.rough * (1.0 - lead) + 0.6 * lead,
                metal: 0.7 * lead,
            }
        }
    }
}

fn encode(n: u32, rgba: Vec<u8>) -> Result<TextureImage> {
    // Opaque maps: dropping the alpha channel keeps embedded PNGs small.
    let rgb: Vec<u8> = rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, n, n);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    let mut writer = encoder.write_header().context("write PNG header")?;
    writer.write_image_data(&rgb).context("write PNG pixels")?;
    writer.finish().context("finish PNG")?;
    Ok(TextureImage {
        width: n,
        height: n,
        rgba,
        png,
    })
}

fn byte(v: f64) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Wrapped separable box blur used for cavity occlusion.
fn blur(src: &[f64], n: usize, radius: usize) -> Vec<f64> {
    let w = (2 * radius + 1) as f64;
    let mut tmp = vec![0.0; n * n];
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            tmp[y * n + x] = (0..=2 * radius)
                .map(|k| src[y * n + (x + n + k - radius) % n])
                .sum::<f64>()
                / w;
        }
    }
    for y in 0..n {
        for x in 0..n {
            out[y * n + x] = (0..=2 * radius)
                .map(|k| tmp[((y + n + k - radius) % n) * n + x])
                .sum::<f64>()
                / w;
        }
    }
    out
}

pub fn generate(name: &str, set: &TextureSetDef, mat: &MaterialDef) -> Result<TextureSetOutput> {
    ensure!(
        (16..=2048).contains(&set.size),
        "texture_set '{name}' size must be 16..=2048"
    );
    let n = set.size as usize;
    let (cells, depth, rough, metal) = defaults(&set.pattern);
    let base = set.base_color.unwrap_or(mat.color);
    let accent = match set.pattern.as_str() {
        "rusted_metal" => [0.28, 0.095, 0.03],
        "rough_stone" | "stone_blocks" => [0.075, 0.10, 0.035],
        "leaded_glass" => mul(base, 0.6),
        _ => [0.62, 0.42, 0.12],
    };
    let dark = match set.pattern.as_str() {
        "leaded_glass" => [0.02, 0.02, 0.024],
        "painted_wood" => [0.20, 0.115, 0.055],
        _ => mul(base, 0.36),
    };
    let ctx = Ctx {
        seed: set.seed.wrapping_mul(7919),
        cells: set.cells.unwrap_or(cells) as i64,
        wear: set.wear.unwrap_or(0.35),
        limit: (n / 2) as i64,
        base,
        dark: set.secondary_color.unwrap_or(dark),
        accent: set.accent_color.unwrap_or(accent),
        rough: set.roughness.unwrap_or(rough),
        metal: set.metallic.unwrap_or(metal),
        motif: set.motif.as_deref().unwrap_or("plain"),
    };
    let texels: Vec<Texel> = (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            texel(
                &set.pattern,
                &ctx,
                (x as f64 + 0.5) / n as f64,
                (y as f64 + 0.5) / n as f64,
            )
        })
        .collect();
    let heights: Vec<f64> = texels.iter().map(|t| t.height).collect();
    let soft = blur(&heights, n, (n / 24).max(1));
    // Slope is resolution independent: relief depth and texel both scale with the tile.
    let slope = depth * set.relief.unwrap_or(1.0) * n as f64 * 0.5;
    let (mut base_px, mut normal_px, mut orm_px) = (
        Vec::with_capacity(n * n * 4),
        Vec::with_capacity(n * n * 4),
        Vec::with_capacity(n * n * 4),
    );
    for (i, t) in texels.iter().enumerate() {
        let (x, y) = (i % n, i / n);
        let at = |x: usize, y: usize| heights[(y % n) * n + x % n];
        let ao = (1.0 - 1.1 * (soft[i] - heights[i]).max(0.0)).clamp(0.35, 1.0);
        let shade = 0.45 + 0.55 * ao;
        base_px.extend(t.color.map(|v| byte(linear_to_srgb(v * shade))));
        base_px.push(255);
        let dx = (at(x + 1, y) - at(x + n - 1, y)) * slope;
        let dy = (at(x, y + 1) - at(x, y + n - 1)) * slope;
        // glTF: image rows run down while normal +Y points up.
        normal_px.extend(unit([-dx, dy, 1.0]).map(|v| byte(v * 0.5 + 0.5)));
        normal_px.push(255);
        orm_px.extend([
            byte(ao),
            byte(t.rough.clamp(0.05, 1.0)),
            byte(t.metal.clamp(0.0, 1.0)),
            255,
        ]);
    }
    let base_color = encode(set.size, base_px)?;
    let normal = encode(set.size, normal_px)?;
    let metallic_roughness = encode(set.size, orm_px)?;
    Ok(TextureSetOutput {
        name: name.to_string(),
        pattern: set.pattern.clone(),
        size: set.size,
        // Physically mapped sets carry tile density in the mesh UVs themselves.
        repeat: if set.tile_mm.is_some() {
            [1.0, 1.0]
        } else {
            set.repeat
        },
        base_color_sha256: hex_sha(&base_color.png),
        normal_sha256: hex_sha(&normal.png),
        metallic_roughness_sha256: hex_sha(&metallic_roughness.png),
        base_color,
        normal,
        metallic_roughness,
    })
}
