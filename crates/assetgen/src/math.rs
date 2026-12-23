//! Small deterministic 3D math helpers used by the parametric geometry kernel.
pub type Vec3 = [f64; 3];

pub const TAU: f64 = std::f64::consts::TAU;

pub fn rad(deg: f64) -> f64 {
    deg.to_radians()
}

pub fn deg(rad: f64) -> f64 {
    rad.to_degrees()
}

pub fn sat(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

pub fn wrap_deg(d: f64) -> f64 {
    d.rem_euclid(360.0)
}

pub fn ease(a: f64, b: f64, x: f64) -> f64 {
    let u = if b != a { sat((x - a) / (b - a)) } else { 0.0 };
    u * u * (3.0 - 2.0 * u)
}

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn len(v: Vec3) -> f64 {
    dot(v, v).sqrt()
}

pub fn dist(a: Vec3, b: Vec3) -> f64 {
    len(sub(a, b))
}

pub fn unit(v: Vec3) -> Vec3 {
    let l = len(v);
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

pub fn lerp(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub type Mat3 = [[f64; 3]; 3];

/// `R = Rz * Ry * Rx`, matching the prototype transform convention.
pub fn euler_matrix(rot_deg: Vec3) -> Mat3 {
    let (rx, ry, rz) = (rad(rot_deg[0]), rad(rot_deg[1]), rad(rot_deg[2]));
    let (cx, sx) = (rx.cos(), rx.sin());
    let (cy, sy) = (ry.cos(), ry.sin());
    let (cz, sz) = (rz.cos(), rz.sin());
    let mx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let my = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let mz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mat_mul(mz, mat_mul(my, mx))
}

pub fn mat_mul(a: Mat3, b: Mat3) -> Mat3 {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

pub fn mat_vec(m: Mat3, v: Vec3) -> Vec3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn compose_scale(m: Mat3, scale: Vec3) -> Mat3 {
    [
        [m[0][0] * scale[0], m[0][1] * scale[1], m[0][2] * scale[2]],
        [m[1][0] * scale[0], m[1][1] * scale[1], m[1][2] * scale[2]],
        [m[2][0] * scale[0], m[2][1] * scale[1], m[2][2] * scale[2]],
    ]
}

pub fn round_to(v: f64, decimals: i32) -> f64 {
    let f = 10f64.powi(decimals);
    (v * f).round() / f
}

pub fn round_vec(v: Vec3, decimals: i32) -> Vec3 {
    [
        round_to(v[0], decimals),
        round_to(v[1], decimals),
        round_to(v[2], decimals),
    ]
}
