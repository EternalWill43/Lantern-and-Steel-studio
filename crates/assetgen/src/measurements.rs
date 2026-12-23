//! Shared anatomical measurement contract and fit operations.
//!
//! Character Studio extracts this record from the current canonical hm08 body
//! and LAS Humanoid v1 rig. The vector geometry is millimetres in the
//! assetgen/Prisma construction frame (`+Y` up, `+Z` front, `+X` anatomical left).
use crate::math::*;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MEASUREMENT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_MEASUREMENTS_ID: &str = "hm08_canonical_v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TorsoRow {
    pub y: f64,
    pub rx: f64,
    pub front: f64,
    pub back: f64,
    pub center_z: f64,
    #[serde(default)]
    pub center_x: f64,
    pub power: f64,
    #[serde(default)]
    pub n: usize,
    #[serde(default)]
    pub xmin: f64,
    #[serde(default)]
    pub xmax: f64,
    #[serde(default)]
    pub zmin: f64,
    #[serde(default)]
    pub zmax: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LimbRow {
    pub t: f64,
    pub y_local: f64,
    pub rx: f64,
    pub front: f64,
    pub back: f64,
    pub center_z: f64,
    pub power: f64,
    /// Cross-section center offset in limb-frame local +X (mm). Added so
    /// limb_shell follows the real limb centerline instead of assuming it
    /// coincides with the straight proximal->distal joint axis.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub center_x: f64,
    #[serde(default)]
    pub n: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LimbMeasurement {
    pub length: f64,
    pub axis: [f64; 3],
    pub ez: [f64; 3],
    pub ex: [f64; 3],
    pub prox: [f64; 3],
    pub dist: [f64; 3],
    pub rows: Vec<LimbRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeasurementSocket {
    pub name: String,
    pub parent: String,
    /// Rest-pose socket origin in assetgen mm construction frame.
    pub position_mm: [f64; 3],
    /// Rest-pose socket local axes columns in the same construction frame.
    #[serde(default)]
    pub axes: [[f64; 3]; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Measurements {
    pub schema_version: u32,
    pub id: String,
    pub asset_pack: String,
    pub topology_sha256: String,
    pub source: String,
    pub source_body_sha256: String,
    pub units: String,
    pub up: String,
    pub front: String,
    pub left: String,
    pub torso_sections: Vec<TorsoRow>,
    /// Torso-dominant skin sample points used by enclosing garment fit ops.
    /// Runtime extraction populates this; serialized fixtures may include it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub torso_points_mm: Vec<[f64; 3]>,
    pub head_sections: Vec<TorsoRow>,
    pub limbs: BTreeMap<String, LimbMeasurement>,
    pub joints: BTreeMap<String, [f64; 3]>,
    pub joint_roles: BTreeMap<String, String>,
    /// Nondeforming rig sockets resolved from the selected character state
    /// (for example `socket_grip.R`); recipes may use them as frame origins.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sockets: BTreeMap<String, MeasurementSocket>,
}

impl Measurements {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == MEASUREMENT_SCHEMA_VERSION,
            "unsupported measurement schema version {}",
            self.schema_version
        );
        ensure!(self.units == "mm", "measurements must be in mm");
        ensure!(
            self.up == "+Y" && self.front == "+Z" && self.left == "+X",
            "unexpected measurement axes"
        );
        ensure!(!self.torso_sections.is_empty(), "no torso sections");
        ensure!(!self.joints.is_empty(), "no joint positions");
        for (name, socket) in &self.sockets {
            ensure!(
                !name.is_empty() && socket.name == *name,
                "invalid measurement socket name '{name}'"
            );
            ensure!(
                socket.position_mm.iter().all(|v| v.is_finite()),
                "non-finite measurement socket position for '{name}'"
            );
            ensure!(
                socket.axes.iter().all(|a| a.iter().all(|v| v.is_finite())),
                "non-finite measurement socket axes for '{name}'"
            );
        }
        Ok(())
    }

    pub fn metadata(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "schema_version": self.schema_version,
            "asset_pack": self.asset_pack,
            "topology_sha256": self.topology_sha256,
            "source": self.source,
            "source_body_sha256": self.source_body_sha256,
            "units": self.units,
            "axes": {"up": self.up, "front": self.front, "left": self.left},
            "torso_sections": self.torso_sections.len(),
            "torso_points": self.torso_points_mm.len(),
            "joints": self.joints.len(),
            "sockets": self.sockets.len(),
        })
    }

    pub fn joint(&self, name: &str) -> Result<Vec3> {
        self.joints
            .get(name)
            .copied()
            .with_context(|| format!("measurement joint '{name}' missing"))
    }

    pub fn interp_torso_section(&self, y: f64) -> TorsoRow {
        let rows = &self.torso_sections;
        if y <= rows[0].y {
            let mut r = rows[0].clone();
            r.y = y;
            return r;
        }
        if y >= rows[rows.len() - 1].y {
            let mut r = rows[rows.len() - 1].clone();
            r.y = y;
            return r;
        }
        for w in rows.windows(2) {
            if w[0].y <= y && y <= w[1].y {
                let (a, b) = (&w[0], &w[1]);
                let t = (y - a.y) / (b.y - a.y);
                let lerp = |x: f64, y2: f64| x + (y2 - x) * t;
                return TorsoRow {
                    y,
                    rx: lerp(a.rx, b.rx),
                    front: lerp(a.front, b.front),
                    back: lerp(a.back, b.back),
                    center_z: lerp(a.center_z, b.center_z),
                    center_x: lerp(a.center_x, b.center_x),
                    power: lerp(a.power, b.power),
                    n: a.n,
                    xmin: lerp(a.xmin, b.xmin),
                    xmax: lerp(a.xmax, b.xmax),
                    zmin: lerp(a.zmin, b.zmin),
                    zmax: lerp(a.zmax, b.zmax),
                };
            }
        }
        rows[rows.len() - 1].clone()
    }
}

#[derive(Clone, Debug)]
pub struct TorsoEnclosingConfig {
    pub ys: Vec<f64>,
    pub margin: f64,
    pub power: f64,
    pub band: f64,
    pub xlim: f64,
    pub extra_margin_above_y: Option<f64>,
    pub extra_margin: f64,
    pub prepend: Vec<[f64; 6]>,
    pub append: Vec<[f64; 6]>,
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn round_py(v: f64, decimals: i32) -> f64 {
    let f = 10f64.powi(decimals);
    (v * f).round_ties_even() / f
}

pub fn torso_enclosing_rows(
    meas: &Measurements,
    cfg: &TorsoEnclosingConfig,
) -> Result<Vec<[f64; 6]>> {
    ensure!(
        !meas.torso_points_mm.is_empty(),
        "measurements do not include torso sample points for enclosing fit"
    );
    if !(cfg.power.is_finite() && cfg.power > 0.5) {
        bail!("invalid torso fit power {}", cfg.power);
    }
    let mut out = cfg.prepend.clone();
    for &y in &cfg.ys {
        let pts: Vec<Vec3> = meas
            .torso_points_mm
            .iter()
            .copied()
            .filter(|p| (p[1] - y).abs() <= cfg.band && p[0].abs() <= cfg.xlim)
            .collect();
        if pts.len() < 8 {
            continue;
        }
        let xmax = pts.iter().map(|p| p[0].abs()).fold(0.0_f64, f64::max);
        let zmin = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        let cz = 0.5 * (zmax + zmin);
        let fr = pts
            .iter()
            .filter(|p| p[2] - cz >= 0.0)
            .map(|p| p[2] - cz)
            .fold(0.0_f64, f64::max);
        let bk = pts
            .iter()
            .filter(|p| p[2] - cz < 0.0)
            .map(|p| cz - p[2])
            .fold(0.0_f64, f64::max);
        if xmax <= 1e-9 || fr <= 1e-9 || bk <= 1e-9 {
            continue;
        }
        let mut s_max: f64 = 0.0;
        for p in &pts {
            let x = p[0].abs();
            let dz = p[2] - cz;
            let d = if dz >= 0.0 { fr } else { bk };
            let val = (x / xmax).powf(cfg.power) + (dz.abs() / d).powf(cfg.power);
            if val.is_finite() {
                s_max = s_max.max(val);
            }
        }
        let s = s_max.max(1.0).powf(1.0 / cfg.power);
        let extra = match cfg.extra_margin_above_y {
            Some(y0) if y >= y0 => cfg.extra_margin,
            _ => 0.0,
        };
        out.push([
            y,
            round_py(xmax * s + cfg.margin + extra, 1),
            round_py(fr * s + cfg.margin + extra, 1),
            round_py(bk * s + cfg.margin + extra, 1),
            round_py(cz, 1),
            round_py(cfg.power, 2),
        ]);
    }
    out.extend(cfg.append.iter().copied());
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct ExtraRow {
    pub y: f64,
    pub rx_delta: f64,
    pub front_delta: f64,
    pub back_delta: f64,
    pub cz_delta: f64,
    /// If true derive from the last base row before upper widening; otherwise explicit zero.
    pub from_last: bool,
}

#[derive(Clone, Debug)]
pub struct BackAdjust {
    pub y_min: f64,
    pub upper_rx_add: f64,
    pub upper_front_add: f64,
    pub upper_back_add: f64,
    pub lower_rx_add: f64,
    pub lower_front_add: f64,
    pub lower_back_add: f64,
}

#[derive(Clone, Debug)]
pub struct TorsoShellConfig {
    pub ys: Vec<f64>,
    pub ease: f64,
    pub waist_ease: f64,
    pub waist_y_min: f64,
    pub waist_y_max: f64,
    pub upper_y_min: f64,
    pub upper_rx_ease_scale: f64,
    pub upper_front_ease_scale: f64,
    pub upper_back_ease_scale: f64,
    pub power_bias: f64,
    pub angular: f64,
    pub angular_y_min: f64,
    pub angular_y_max: f64,
    pub power_min: f64,
    pub power_max: f64,
    pub first_y_add: [f64; 3],
    pub extra_rows: Vec<ExtraRow>,
    pub widen_y_min: f64,
    pub widen_add: [f64; 3],
    pub back_adjust: Option<BackAdjust>,
}

pub fn torso_shell_rows(meas: &Measurements, cfg: &TorsoShellConfig) -> Result<Vec<[f64; 6]>> {
    ensure!(!cfg.ys.is_empty(), "torso shell fit has no section rows");
    let mut rows: Vec<[f64; 6]> = Vec::new();
    for (idx, &y) in cfg.ys.iter().enumerate() {
        let r = meas.interp_torso_section(y);
        let ease = if y >= cfg.waist_y_min && y <= cfg.waist_y_max {
            cfg.waist_ease
        } else {
            cfg.ease
        };
        let mut rx = r.rx + ease;
        let mut front = r.front + ease;
        let mut back = r.back + ease;
        if y >= cfg.upper_y_min {
            rx = r.rx + ease * cfg.upper_rx_ease_scale;
            front = r.front + ease * cfg.upper_front_ease_scale;
            back = r.back + ease * cfg.upper_back_ease_scale;
        }
        let p_base = if r.power > 1.8 { r.power } else { 2.25 };
        let mut p = (p_base
            + cfg.power_bias
                * (0.35
                    + 0.45
                        * if y >= cfg.angular_y_min && y <= cfg.angular_y_max {
                            1.0
                        } else {
                            0.2
                        }))
        .clamp(cfg.power_min, cfg.power_max);
        if cfg.power_bias != 0.0 && y >= cfg.angular_y_min {
            p = p.max(cfg.angular);
        }
        if idx == 0 {
            rx += cfg.first_y_add[0];
            front += cfg.first_y_add[1];
            back += cfg.first_y_add[2];
        }
        rows.push([
            y,
            round_py(rx, 1),
            round_py(front, 1),
            round_py(back, 1),
            round_py(r.center_z, 1),
            round_py(p, 2),
        ]);
    }
    let last = *rows.last().unwrap();
    for extra in &cfg.extra_rows {
        let _ = extra.from_last;
        rows.push([
            extra.y,
            round_py(last[1] + extra.rx_delta, 1),
            round_py(last[2] + extra.front_delta, 1),
            round_py(last[3] + extra.back_delta, 1),
            round_py(last[4] + extra.cz_delta, 1),
            last[5],
        ]);
    }
    for row in &mut rows {
        if row[0] >= cfg.widen_y_min {
            row[1] = round_py(row[1] + cfg.widen_add[0], 1);
            row[2] = round_py(row[2] + cfg.widen_add[1], 1);
            row[3] = round_py(row[3] + cfg.widen_add[2], 1);
        }
    }
    if let Some(ba) = &cfg.back_adjust {
        for row in &mut rows {
            let upper = row[0] >= ba.y_min;
            let (rx_add, fr_add, bk_add) = if upper {
                (ba.upper_rx_add, ba.upper_front_add, ba.upper_back_add)
            } else {
                (ba.lower_rx_add, ba.lower_front_add, ba.lower_back_add)
            };
            row[1] = round_py(row[1] + rx_add, 1);
            row[2] = round_py(row[2] + fr_add, 1);
            row[3] = round_py(row[3] + bk_add, 1);
        }
    }
    Ok(rows)
}

pub fn limb_frame(
    meas: &Measurements,
    proximal: &str,
    distal: &str,
    out_vec: Vec3,
    origin_shift: f64,
    ez_shift: f64,
) -> Result<(Mat3, Vec3)> {
    let p0 = meas.joint(proximal)?;
    let p1 = meas.joint(distal)?;
    let mut axis = sub(p1, p0);
    let length = len(axis);
    ensure!(length > 1e-9, "degenerate limb frame {proximal}->{distal}");
    axis = mul(axis, 1.0 / length);
    let ey = mul(axis, -1.0);
    let mut ez = sub(out_vec, mul(ey, dot(out_vec, ey)));
    ensure!(len(ez) > 1e-9, "degenerate limb frame out vector");
    ez = unit(ez);
    let ex = cross(ey, ez);
    let origin = add(add(p0, mul(ex, origin_shift)), mul(ez, ez_shift));
    let r = [
        [ex[0], ey[0], ez[0]],
        [ex[1], ey[1], ez[1]],
        [ex[2], ey[2], ez[2]],
    ];
    Ok((r, origin))
}

/// Generic limb-ring fit operation: builds loft/shell sections in the local
/// `limb_frame` coordinate system from the selected character's measured limb
/// rows, rather than hardcoding body dimensions in a recipe.
#[derive(Clone, Debug)]
pub struct LimbShellConfig {
    pub limb: String,
    pub t_min: f64,
    pub t_max: f64,
    pub ease: f64,
    pub front_ease: f64,
    pub back_ease: f64,
}

pub fn limb_shell_rows(meas: &Measurements, cfg: &LimbShellConfig) -> Result<Vec<[f64; 6]>> {
    ensure!(
        cfg.t_min.is_finite() && cfg.t_max.is_finite() && cfg.t_min < cfg.t_max,
        "limb_shell t_min must be < t_max"
    );
    ensure!(
        cfg.ease.is_finite() && cfg.front_ease.is_finite() && cfg.back_ease.is_finite(),
        "limb_shell eases must be finite"
    );
    let limb = meas
        .limbs
        .get(&cfg.limb)
        .with_context(|| format!("limb_shell references unknown limb '{}'", cfg.limb))?;
    ensure!(
        !limb.rows.is_empty(),
        "limb_shell '{}' has no measured rows",
        cfg.limb
    );
    let rows_sorted = {
        let mut r = limb.rows.clone();
        r.sort_by(|a, b| a.t.total_cmp(&b.t));
        r
    };
    let sample = |t: f64| -> Result<LimbRow> {
        if t <= rows_sorted[0].t {
            if rows_sorted.len() == 1 || (rows_sorted[0].t - t).abs() < 1e-9 {
                return Ok(rows_sorted[0].clone());
            }
            let a = &rows_sorted[0];
            let b = &rows_sorted[1];
            let k = (t - a.t) / (b.t - a.t);
            let lerp = |x: f64, y: f64| (x + (y - x) * k).max(2.0);
            return Ok(LimbRow {
                t,
                y_local: a.y_local + (b.y_local - a.y_local) * k,
                rx: lerp(a.rx, b.rx),
                front: lerp(a.front, b.front),
                back: lerp(a.back, b.back),
                center_z: a.center_z + (b.center_z - a.center_z) * k,
                power: a.power + (b.power - a.power) * k,
                center_x: a.center_x + (b.center_x - a.center_x) * k,
                n: a.n,
            });
        }
        if t >= rows_sorted[rows_sorted.len() - 1].t {
            let a = &rows_sorted[rows_sorted.len() - 1];
            if rows_sorted.len() == 1 || (t - a.t).abs() < 1e-9 {
                return Ok(a.clone());
            }
            let prev = &rows_sorted[rows_sorted.len() - 2];
            let k = (t - prev.t) / (a.t - prev.t);
            let lerp = |x: f64, y: f64| (x + (y - x) * k).clamp(2.0, x.max(y) * 2.5 + 10.0);
            return Ok(LimbRow {
                t,
                y_local: prev.y_local + (a.y_local - prev.y_local) * k,
                rx: lerp(prev.rx, a.rx),
                front: lerp(prev.front, a.front),
                back: lerp(prev.back, a.back),
                center_z: prev.center_z + (a.center_z - prev.center_z) * k,
                power: prev.power + (a.power - prev.power) * k,
                center_x: prev.center_x + (a.center_x - prev.center_x) * k,
                n: a.n,
            });
        }
        for w in rows_sorted.windows(2) {
            if w[0].t <= t && t <= w[1].t {
                if (t - w[0].t).abs() < 1e-12 {
                    return Ok(w[0].clone());
                }
                if (t - w[1].t).abs() < 1e-12 {
                    return Ok(w[1].clone());
                }
                let k = (t - w[0].t) / (w[1].t - w[0].t);
                return Ok(LimbRow {
                    t,
                    y_local: w[0].y_local + (w[1].y_local - w[0].y_local) * k,
                    rx: w[0].rx + (w[1].rx - w[0].rx) * k,
                    front: w[0].front + (w[1].front - w[0].front) * k,
                    back: w[0].back + (w[1].back - w[0].back) * k,
                    center_z: w[0].center_z + (w[1].center_z - w[0].center_z) * k,
                    power: w[0].power + (w[1].power - w[0].power) * k,
                    center_x: w[0].center_x + (w[1].center_x - w[0].center_x) * k,
                    n: w[0].n,
                });
            }
        }
        Ok(rows_sorted[rows_sorted.len() - 1].clone())
    };
    let mut sample_ts: Vec<f64> = rows_sorted
        .iter()
        .map(|r| r.t)
        .filter(|t| *t > cfg.t_min + 1e-9 && *t < cfg.t_max - 1e-9)
        .collect();
    sample_ts.push(cfg.t_min);
    sample_ts.push(cfg.t_max);
    sample_ts.sort_by(|a, b| a.total_cmp(b));
    sample_ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut rows: Vec<[f64; 6]> = Vec::new();
    for t in sample_ts {
        let row = sample(t)?;
        if row.t < cfg.t_min - 1e-9 || row.t > cfg.t_max + 1e-9 {
            continue;
        }
        // LimbRow.y_local is centered between proximal/distal; limb_frame's
        // origin is at the proximal joint, so local y = -s = y_local - length/2.
        let y = round_py(row.y_local - limb.length * 0.5, 1);
        rows.push([
            y,
            round_py(row.rx + cfg.ease, 1),
            round_py(row.front + cfg.front_ease, 1),
            round_py(row.back + cfg.back_ease, 1),
            round_py(row.center_z, 1),
            round_py(row.power.clamp(1.5, 4.0), 2),
        ]);
    }
    rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
    rows.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9);
    ensure!(
        rows.len() >= 2,
        "limb_shell '{}' needs at least two distinct measured rows in t range [{}, {}]",
        cfg.limb,
        cfg.t_min,
        cfg.t_max
    );
    Ok(rows)
}

/// Sample the limb centerline x-offset (limb-frame local +X, mm) as [y, dx]
/// keys for the same t range as `limb_shell_rows`. Generic surface geometry
/// consumes this optional centerline to follow the measured limb axis.
pub fn limb_shell_centerline(meas: &Measurements, cfg: &LimbShellConfig) -> Vec<[f64; 2]> {
    let Some(limb) = meas.limbs.get(&cfg.limb) else {
        return Vec::new();
    };
    let mut rows = limb.rows.clone();
    rows.sort_by(|a, b| a.t.total_cmp(&b.t));
    if rows.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<[f64; 2]> = rows
        .iter()
        .filter(|r| r.t >= cfg.t_min - 1e-9 && r.t <= cfg.t_max + 1e-9)
        .map(|r| [round_py(r.y_local - limb.length * 0.5, 1), r.center_x])
        .collect();
    if out.len() < 2 {
        out = rows
            .iter()
            .map(|r| [round_py(r.y_local - limb.length * 0.5, 1), r.center_x])
            .collect();
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9);
    out
}
