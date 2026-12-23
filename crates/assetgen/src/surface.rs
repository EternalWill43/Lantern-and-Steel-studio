//! Generic section/boundary/loft/shell surface math.
//!
//! Coordinate contract for recipes and generated meshes: millimetres, right-handed,
//! `+Y` up, `+Z` front, `+X` anatomical left (the same construction frame used by
//! the retained Prisma laboratory and the canonical hm08 export). Conversion to
//! Character Studio canonical metres (`+X` right, `+Y` forward, `+Z` up) is a
//! boundary operation of the Studio integration, not part of generic geometry.
use crate::math::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryKey {
    pub deg: f64,
    pub y: f64,
}

pub fn boundary_curve(
    keys: &[[f64; 2]],
    fallback: f64,
    degrees: f64,
    y_lo: Option<f64>,
    y_hi: Option<f64>,
) -> f64 {
    if keys.is_empty() {
        return fallback;
    }
    let mut pts: Vec<BoundaryKey> = keys
        .iter()
        .map(|k| BoundaryKey {
            deg: wrap_deg(k[0]),
            y: k[1],
        })
        .collect();
    pts.sort_by(|a, b| {
        a.deg
            .partial_cmp(&b.deg)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });
    let m = pts.len();
    if m == 1 {
        return pts[0].y;
    }
    let at = |j: i64| -> (f64, f64) {
        let idx = j.rem_euclid(m as i64) as usize;
        let wrap = (j as f64 / m as f64).floor();
        (pts[idx].deg + 360.0 * wrap, pts[idx].y)
    };
    let mut x = wrap_deg(degrees);
    let i: usize = if x < pts[0].deg {
        x += 360.0;
        m - 1
    } else {
        let mut idx = m - 1;
        for (j, pt) in pts.iter().enumerate() {
            if pt.deg <= x {
                idx = j;
            }
        }
        idx
    };
    let (a0, y0) = at(i as i64 - 1);
    let (a1, y1) = at(i as i64);
    let (a2, y2) = at(i as i64 + 1);
    let (a3, y3) = at(i as i64 + 2);
    let _ = a0;
    let h = a2 - a1;
    let t = (x - a1) / h;
    let (t2, t3) = (t * t, t * t * t);
    let m1 = (y2 - y0) / (a2 - a0);
    let m2 = (y3 - y1) / (a3 - a1);
    let mut val = (2.0 * t3 - 3.0 * t2 + 1.0) * y1
        + (t3 - 2.0 * t2 + t) * h * m1
        + (-2.0 * t3 + 3.0 * t2) * y2
        + (t3 - t2) * h * m2;
    if let (Some(lo), Some(hi)) = (y_lo, y_hi) {
        val = val.clamp(lo, hi);
    }
    val
}

#[derive(Clone, Debug)]
pub struct SurfaceBase {
    pub sections: Vec<[f64; 6]>,
    pub y_min: f64,
    pub y_max: f64,
    pub span: f64,
    ys: Vec<f64>,
    values: [Vec<f64>; 5],
    slopes: [Vec<f64>; 5],
    pub top: Vec<[f64; 2]>,
    pub bottom: Vec<[f64; 2]>,
    pub folds: Vec<[f64; 6]>,
    pub bumps: Vec<[f64; 5]>,
    pub closed: bool,
    pub top_cap: bool,
    /// Optional [y, dx_mm] centerline keys added to local X before folding.
    pub centerline_x: Vec<[f64; 2]>,
}

impl SurfaceBase {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sections: Vec<[f64; 6]>,
        top: Vec<[f64; 2]>,
        bottom: Vec<[f64; 2]>,
        folds: Vec<[f64; 6]>,
        bumps: Vec<[f64; 5]>,
        closed: bool,
        top_cap: bool,
        centerline_x: Vec<[f64; 2]>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(sections.len() >= 2, "surface needs at least 2 sections");
        let ys: Vec<f64> = sections.iter().map(|s| s[0]).collect();
        let y_min = ys[0];
        let y_max = *ys.last().unwrap();
        let span = (y_max - y_min).max(1e-12);
        let mut values: [Vec<f64>; 5] = std::array::from_fn(|_| Vec::with_capacity(sections.len()));
        for s in &sections {
            for k in 0..5 {
                values[k].push(s[k + 1]);
            }
        }
        let n = ys.len();
        let mut slopes: [Vec<f64>; 5] = std::array::from_fn(|_| Vec::with_capacity(n));
        for k in 0..5 {
            let mut m = Vec::with_capacity(n);
            for i in 0..n {
                let lo = i.saturating_sub(1);
                let hi = (i + 1).min(n - 1);
                m.push((values[k][hi] - values[k][lo]) / (ys[hi] - ys[lo]));
            }
            slopes[k] = m;
        }
        Ok(Self {
            sections,
            y_min,
            y_max,
            span,
            ys,
            values,
            slopes,
            top,
            bottom,
            folds,
            bumps,
            closed,
            top_cap,
            centerline_x,
        })
    }

    pub fn centerline_x_at(&self, y: f64) -> f64 {
        let keys = &self.centerline_x;
        if keys.is_empty() {
            return 0.0;
        }
        if y <= keys[0][0] {
            return keys[0][1];
        }
        let last = keys.len() - 1;
        if y >= keys[last][0] {
            return keys[last][1];
        }
        for w in keys.windows(2) {
            if w[0][0] <= y && y <= w[1][0] {
                let span = (w[1][0] - w[0][0]).max(1e-12);
                let t = (y - w[0][0]) / span;
                return w[0][1] + (w[1][1] - w[0][1]) * t;
            }
        }
        keys[last][1]
    }

    pub fn section(&self, y: f64) -> [f64; 6] {
        let y = y.clamp(self.y_min, self.y_max);
        let ys = &self.ys;
        let mut lo = 0usize;
        let mut hi = ys.len() - 1;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if ys[mid] <= y {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let i = lo;
        let h = ys[i + 1] - ys[i];
        let t = (y - ys[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let mut out = [y, 0.0, 0.0, 0.0, 0.0, 2.0];
        for k in 0..5 {
            let a = self.values[k][i];
            let b = self.values[k][i + 1];
            let v = (2.0 * t3 - 3.0 * t2 + 1.0) * a
                + (t3 - 2.0 * t2 + t) * h * self.slopes[k][i]
                + (-2.0 * t3 + 3.0 * t2) * b
                + (t3 - t2) * h * self.slopes[k][i + 1];
            out[k + 1] = v.clamp(a.min(b), a.max(b));
        }
        out[5] = out[5].clamp(1.0, 8.0);
        out
    }

    pub fn base(&self, y: f64, theta: f64) -> Vec3 {
        let s = self.section(y);
        let (rx, front, back, cz, power) = (s[1], s[2], s[3], s[4], s[5]);
        let (sn, cs) = (theta.sin(), theta.cos());
        let sup = |t: f64| t.abs().powf(2.0 / power).copysign(t);
        let x = rx * sup(sn) + self.centerline_x_at(s[0]);
        let z = cz + (if cs >= 0.0 { front } else { back }) * sup(cs);
        let (dx, dz) = (x, z - cz);
        let l = dx.hypot(dz);
        let (ux, uz) = if l > 1e-12 {
            (dx / l, dz / l)
        } else {
            (0.0, 1.0)
        };
        let ty = (s[0] - self.y_min) / self.span;
        let mut fold = 0.0;
        for f in &self.folds {
            let (n, amp, phase, twist, a, b) = (f[0], f[1], f[2], f[3], f[4], f[5]);
            let env = if b > a {
                ease(a, b, ty)
            } else if a > b {
                1.0 - ease(b, a, ty)
            } else {
                0.0
            };
            fold += amp * env * (n * theta + rad(phase) + rad(twist) * ty).sin();
        }
        let mut bump = 0.0;
        for b in &self.bumps {
            let (by, angle, hh, ha, depth) = (b[0], b[1], b[2], b[3], b[4]);
            let dy = (s[0] - by) / hh;
            let mut da = theta - rad(angle);
            da = da.sin().atan2(da.cos());
            let ta = da / rad(ha);
            bump += depth * (-dy * dy - ta * ta).exp();
        }
        let push = l * fold + bump;
        [x + ux * push, s[0], z + uz * push]
    }

    pub fn normal(&self, y: f64, theta: f64) -> Vec3 {
        let et = 1e-3;
        let ey = 0.05f64.min(self.span * 1e-3);
        let p = self.base(y, theta);
        let _ = p;
        let dt = sub(self.base(y, theta + et), self.base(y, theta - et));
        let dy = sub(
            self.base((y + ey).min(self.y_max), theta),
            self.base((y - ey).max(self.y_min), theta),
        );
        let mut n = cross(dt, dy);
        if dot(n, n) < 1e-12 {
            let s = self.section(y);
            let x = s[1] * theta.sin();
            let dz = (if theta.cos() >= 0.0 { s[2] } else { s[3] }) * theta.cos();
            let l2 = x.hypot(dz);
            n = [x / l2, 0.0, dz / l2];
        } else {
            n = unit(n);
        }
        let s = self.section(y);
        let x = s[1] * theta.sin();
        let dz = (if theta.cos() >= 0.0 { s[2] } else { s[3] }) * theta.cos();
        if n[0] * x + n[2] * dz < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        n
    }

    pub fn top_y(&self, deg: f64) -> f64 {
        boundary_curve(
            &self.top,
            self.y_max,
            deg,
            Some(self.y_min),
            Some(self.y_max),
        )
    }

    pub fn bottom_y(&self, deg: f64) -> f64 {
        boundary_curve(
            &self.bottom,
            self.y_min,
            deg,
            Some(self.y_min),
            Some(self.y_max),
        )
    }
}

#[derive(Clone, Debug)]
pub struct LoftSurface {
    pub base: SurfaceBase,
}

impl LoftSurface {
    pub fn new(
        sections: Vec<[f64; 6]>,
        top: Vec<[f64; 2]>,
        bottom: Vec<[f64; 2]>,
        folds: Vec<[f64; 6]>,
        bumps: Vec<[f64; 5]>,
        caps: bool,
        centerline_x: Vec<[f64; 2]>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            base: SurfaceBase::new(
                sections,
                top,
                bottom,
                folds,
                bumps,
                true,
                caps,
                centerline_x,
            )?,
        })
    }

    pub fn surface_at(&self, deg: f64, y: Option<f64>, lift: f64, offset: f64) -> Vec3 {
        let theta = rad(deg);
        let y = y.unwrap_or_else(|| self.base.top_y(deg) + lift);
        let p = self.base.base(y, theta);
        let n = self.base.normal(y, theta);
        add(p, mul(n, offset))
    }
}

#[derive(Clone, Debug)]
pub struct ShellSurface {
    pub base: SurfaceBase,
    pub angle_start: f64,
    pub angle_span: f64,
    pub closed: bool,
    pub thickness: f64,
    pub roll: f64,
}

impl ShellSurface {
    // Mirrors the reference construction signature with explicit named controls.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sections: Vec<[f64; 6]>,
        top: Vec<[f64; 2]>,
        bottom: Vec<[f64; 2]>,
        folds: Vec<[f64; 6]>,
        bumps: Vec<[f64; 5]>,
        angle_start: f64,
        angle_span: f64,
        closed: bool,
        thickness: f64,
        roll: f64,
        top_cap: bool,
        centerline_x: Vec<[f64; 2]>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            base: SurfaceBase::new(
                sections,
                top,
                bottom,
                folds,
                bumps,
                closed,
                top_cap,
                centerline_x,
            )?,
            angle_start,
            angle_span,
            closed: closed || (angle_span - 360.0).abs() < 1e-6,
            thickness,
            roll,
        })
    }

    pub fn theta_at(&self, frac: f64) -> f64 {
        rad(self.angle_start + self.angle_span * frac)
    }

    pub fn deg_at(&self, frac: f64) -> f64 {
        self.angle_start + self.angle_span * frac
    }

    pub fn boundary_at(&self, col_frac: f64, t: f64) -> f64 {
        let deg = self.deg_at(col_frac);
        let yb = self.base.bottom_y(deg);
        let yt = self.base.top_y(deg);
        yb + (yt - yb) * t
    }

    pub fn outer(&self, col_frac: f64, t: f64) -> (Vec3, Vec3) {
        let theta = self.theta_at(col_frac);
        let y = self.boundary_at(col_frac, t);
        let p = self.base.base(y, theta);
        let n = self.base.normal(y, theta);
        (p, n)
    }

    pub fn outer_point(&self, col_frac: f64, t: f64, offset: f64) -> Vec3 {
        let (p, n) = self.outer(col_frac, t);
        add(p, mul(n, offset))
    }
}
