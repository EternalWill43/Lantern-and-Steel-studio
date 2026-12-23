//! F2 authoring primitives. Build connectivity and correspondence once; refit
//! only in bind space. No animation channels or extra joints are required.
use crate::assets::RenderMesh;
use crate::hair_fit::{Anatomy, Coverage, HeadMap, PROFILE, Report, point};
use crate::parts::{PartAsset, PartLibrary, PartMaterial, PartMesh, PartWeightDiagnostics};
use crate::rig::{FittedRig, Rig};
use anyhow::{Context, Result, ensure};
use glam::{DMat3, DMat4, DQuat, DVec3 as V, EulerRot};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::f64::consts::{PI, TAU};

mod swept;
mod watch;
pub(crate) use swept::ASH as ASH_PROFILE;
pub(crate) use swept::PROFILE as SHORT_PROFILE;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    pub offset_m: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub scale: f64,
}

impl Default for Adjustment {
    fn default() -> Self {
        Self {
            offset_m: [0.; 3],
            rotation_deg: [0.; 3],
            scale: 1.,
        }
    }
}

impl Adjustment {
    pub fn validate(self) -> Result<()> {
        ensure!(
            self.offset_m.iter().all(|v| v.abs() <= 0.1)
                && self.rotation_deg.iter().all(|v| v.abs() <= 180.)
                && (0.75..=1.25).contains(&self.scale),
            "outside attachment limits"
        );
        Ok(())
    }

    pub(crate) fn matrix(self) -> DMat4 {
        let [x, y, z] = self.rotation_deg.map(f64::to_radians);
        DMat4::from_scale_rotation_translation(
            V::splat(self.scale),
            DQuat::from_euler(EulerRot::XYZ, x, y, z),
            self.offset_m.into(),
        )
    }
}

/// Complete item placement input for one attachment evaluation: active mode,
/// recipe item transform, pivot, handle seat offset and per-mode support
/// offsets. Grouping these keeps the frame/geometry API small and makes the
/// single composition point explicit.
#[derive(Clone, Copy)]
pub struct ItemPlacement<'a> {
    pub mode: Option<&'a str>,
    pub adjustment: Adjustment,
    pub pivot_m: [f64; 3],
    pub seat_offset_m: [f64; 3],
    pub params: Option<&'a AttachmentParams>,
}

impl Default for ItemPlacement<'_> {
    fn default() -> Self {
        Self {
            mode: None,
            adjustment: Adjustment::default(),
            pivot_m: [0.; 3],
            seat_offset_m: [0.; 3],
            params: None,
        }
    }
}

/// Per-mode support-anchor offset expressed in the contract mode frame
/// (the actual joint mount on the forearm/hand). Item-local translation and
/// rotation remain in `Adjustment`; the contract `grip_anchor_m`/`grip_axes`
/// define the handle frame inside the item frame. Each conversion is composed
/// once in `Attachment::item_frame_with`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModeOffset {
    #[serde(default)]
    pub offset_m: [f64; 3],
    #[serde(default)]
    pub rotation_deg: [f64; 3],
}

impl Default for ModeOffset {
    fn default() -> Self {
        Self {
            offset_m: [0.; 3],
            rotation_deg: [0.; 3],
        }
    }
}

impl ModeOffset {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.offset_m
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 0.20)
                && self
                    .rotation_deg
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 180.0),
            "support offset must be finite, within ±0.20 m and ±180°"
        );
        Ok(())
    }

    pub fn is_zero(&self) -> bool {
        self.offset_m.iter().all(|v| *v == 0.0) && self.rotation_deg.iter().all(|v| *v == 0.0)
    }

    pub(crate) fn matrix(&self) -> DMat4 {
        let [x, y, z] = self.rotation_deg.map(f64::to_radians);
        DMat4::from_rotation_translation(
            DQuat::from_euler(EulerRot::XYZ, x, y, z),
            V::from(self.offset_m),
        )
    }
}

pub const ATTACHMENT_PARAMS_VERSION: u32 = 1;
fn attachment_params_version() -> u32 {
    ATTACHMENT_PARAMS_VERSION
}

/// Versioned explicit mode anchor offsets for equipment with named attachment
/// modes (e.g. shield `forearm_strapped` vs `hand_gripped`). Legacy recipes
/// omit this field and resolve to zero offsets.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AttachmentParams {
    #[serde(default = "attachment_params_version")]
    pub version: u32,
    #[serde(default)]
    pub mode_offsets: std::collections::BTreeMap<String, ModeOffset>,
}

impl Default for AttachmentParams {
    fn default() -> Self {
        Self {
            version: ATTACHMENT_PARAMS_VERSION,
            mode_offsets: Default::default(),
        }
    }
}

impl AttachmentParams {
    pub fn validate(&self, contract: Option<&crate::equipment::EquipmentContract>) -> Result<()> {
        ensure!(
            self.version == ATTACHMENT_PARAMS_VERSION,
            "unsupported attachment_params version {}",
            self.version
        );
        for (mode, offset) in &self.mode_offsets {
            if let Some(contract) = contract {
                ensure!(
                    contract.modes.contains_key(mode),
                    "attachment_params mode_offsets references unsupported attachment mode '{mode}'"
                );
            }
            offset
                .validate()
                .map_err(|e| anyhow::anyhow!("attachment_params[{mode}]: {e}"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Fit {
    Scalp,
    Limb {
        start: f64,
        end: f64,
        clearance_m: f64,
    },
    Surface {
        anchor: usize,
        tangent: usize,
    },
    Socket {
        proxy: &'static str,
        palm: bool,
    },
    Cloth {
        profile: &'static str,
    },
}

#[derive(Serialize)]
pub struct Attachment {
    pub socket: &'static str,
    pub parent_index: usize,
    #[serde(flatten)]
    fit: Fit,
    #[serde(skip)]
    local: DMat4,
    #[serde(skip)]
    geometry: Geometry,
    #[serde(skip)]
    scalp: Option<Scalp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit_profile: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<crate::equipment::EquipmentContract>,
    #[serde(skip)]
    default_adjustment: Adjustment,
    /// Stable centreline samples, indices refer to rings in the part mesh.
    pub tail_rings: Vec<[usize; 2]>,
}

#[derive(Default)]
struct Geometry {
    points: Vec<V>,
    faces: Vec<[u32; 3]>,
}

impl Geometry {
    // Consecutive CCW rings from low to high, optional single-vertex poles.
    fn rings(&mut self, rings: impl IntoIterator<Item = Vec<V>>) {
        let mut prev = 0;
        for row in rings {
            let n = row.len();
            let b = self.points.len();
            let a = b - prev;
            if prev != 0 {
                assert!(n == prev || n == 1 || prev == 1);
                for i in 0..n.max(prev) {
                    let l = (a + i % prev) as u32;
                    let r = (a + (i + 1) % prev) as u32;
                    let u = (b + i % n) as u32;
                    let v = (b + (i + 1) % n) as u32;
                    if prev > 1 {
                        self.faces.push([l, r, v]);
                    }
                    if n > 1 {
                        self.faces.push([l, v, u]);
                    }
                }
            }
            self.points.extend(row);
            prev = n;
        }
    }

    fn lathe(&mut self, sides: usize, profile: &[(f64, f64)]) {
        self.rings(profile.iter().map(|&(z, r)| {
            (0..if r == 0. { 1 } else { sides })
                .map(|i| {
                    let (s, c) = (TAU * i as f64 / sides as f64).sin_cos();
                    V::new(c * r, s * r, z)
                })
                .collect()
        }));
    }

    fn block(&mut self, center: V, size: V) {
        // Small bevels keep flat faces flat with the shared smooth-normal pass.
        let mut rows = vec![vec![center - V::Z * size.z * 0.5]];
        for (z, k) in [(-0.5, 0.94), (-0.46, 1.), (0.46, 1.), (0.5, 0.94)] {
            rows.push(
                (0..8)
                    .map(|i| {
                        let a = (i / 2) as f64 * PI / 2.;
                        let y = if i % 2 == 0 { -0.9 } else { 0.9 };
                        let xy = DQuat::from_rotation_z(a) * V::new(1., y, 0.) * (0.5 * k);
                        center + size * xy.with_z(z)
                    })
                    .collect(),
            );
        }
        rows.push(vec![center + V::Z * size.z * 0.5]);
        self.rings(rows);
    }
}

struct Scalp {
    map: HeadMap,
    last: std::sync::Mutex<Option<HairBind>>,
}

struct HairBind {
    anatomy: Vec<f32>,
    points: Vec<[f32; 3]>,
    report: Report,
}

const SIDES: usize = 80;
const ROWS: usize = 19;

// Connectivity only. Preserve F2 indices including the separate tail.
fn scalp() -> (Geometry, Vec<[usize; 2]>) {
    let mut rows = Vec::new();
    for row in 0..=ROWS {
        rows.push(vec![V::ZERO; if row == 0 { 1 } else { SIDES }]);
    }
    // A closed, consistently wound cap with a single crown vertex per side.
    let mut g = Geometry::default();
    g.rings(rows.iter().chain(rows.iter().rev()).cloned());
    let mut tail = Vec::new();
    let mut rings = Vec::new();
    let mut start = g.points.len();
    // Local -Y exits occiput, then curves toward -Z. Ring order is tip → root.
    let path = [
        (-0.115, -0.246, 0.),
        (-0.105, -0.232, 0.009),
        (-0.089, -0.197, 0.017),
        (-0.078, -0.148, 0.024),
        (-0.078, -0.098, 0.028),
        (-0.081, -0.060, 0.030),
        (-0.081, -0.043, 0.029),
        (-0.079, -0.029, 0.027),
        (-0.072, -0.016, 0.025),
        (-0.062, -0.006, 0.023),
        (-0.050, 0., 0.020),
        (-0.036, 0.002, 0.016),
        (-0.034, 0.002, 0.018),
        (-0.023, 0.002, 0.018),
        (-0.021, 0.002, 0.016),
        (-0.01, 0., 0.026),
        (0.004, 0., 0.030),
        (0.012, 0., 0.),
    ];
    for (i, &(y, z, r)) in path.iter().enumerate() {
        let tilt = match i {
            0..=6 => 0.,
            7..=10 => (i - 6) as f64 * PI / 10.,
            _ => PI / 2.,
        };
        let n = if r == 0. { 1 } else { 32 };
        let mut ring = Vec::new();
        for j in 0..n {
            let a = TAU * j as f64 / n as f64;
            let radius = if i < 12 {
                r * (1. + 0.07 * (a * 8. + z * 12.).cos())
            } else {
                r
            };
            ring.push(
                V::new(0., y, z)
                    + DQuat::from_rotation_x(-tilt) * V::new(a.cos(), a.sin(), 0.) * radius,
            );
        }
        rings.push([start, n]);
        start += n;
        tail.push(ring);
    }
    rings.reverse();
    g.rings(tail);
    (g, rings)
}

const SHELL: usize = 1 + ROWS * SIDES;
fn outer(row: usize, i: usize) -> usize {
    if row == 0 {
        2 * SHELL - 1
    } else {
        SHELL + (ROWS - row) * SIDES + i
    }
}

impl Scalp {
    fn fit(
        &self,
        base: &[f32],
        geometry: &Geometry,
        profile: &'static str,
    ) -> Result<(Vec<[f32; 3]>, Report)> {
        // One bind per immutable style. Compare actual input floats, including
        // asymmetry, never pose, tint, recipe identity or a lossy hash.
        let mut last = self
            .last
            .lock()
            .map_err(|_| anyhow::anyhow!("hair bind poisoned"))?;
        if let Some(bind) = last
            .as_ref()
            .filter(|b| b.anatomy == base && b.report.profile == profile)
        {
            return Ok((bind.points.clone(), bind.report.clone()));
        }
        let head = Anatomy::new(&self.map, base)?;
        let style = Coverage::exposed(&head, profile)?;
        let (points, report) = if matches!(profile, swept::PROFILE | swept::ASH) {
            swept::fit(&head, &style, geometry)?
        } else {
            Self::ponytail(&head, &style, geometry)?
        };
        *last = Some(HairBind {
            anatomy: base.to_vec(),
            points: points.clone(),
            report: report.clone(),
        });
        Ok((points, report))
    }

    fn ponytail(
        head: &Anatomy,
        style: &Coverage,
        geometry: &Geometry,
    ) -> Result<(Vec<[f32; 3]>, Report)> {
        let mut points = vec![[0.; 3]; geometry.points.len()];
        let mut offsets = vec![0.; 2 * SHELL];
        for i in 0..SIDES {
            let a = TAU * i as f64 / SIDES as f64;
            let boundary = style.boundary(a);
            for row in usize::from(i != 0)..=ROWS {
                let t = row as f64 / ROWS as f64;
                let (s, c) = (t * boundary).sin_cos();
                let dir = V::new(-a.sin() * s, a.cos() * s, c);
                let f = head.sample(a, t * boundary)?;
                let roll = ((1. - t) * 5.).min(1.);
                let flow = dir.x.atan2(dir.z + 0.33 * dir.y);
                let ridge = (flow * 16. + 1.6 * dir.y).cos()
                    * 0.00075
                    * (dir.x.hypot(dir.z + 0.33 * dir.y) * 1.6).min(1.);
                let depth = (0.002 + roll * (0.008 + 0.005 * dir.z + ridge)) * head.scale;
                let inner = if row == 0 {
                    0
                } else {
                    1 + (row - 1) * SIDES + i
                };
                let outer = outer(row, i);
                points[inner] = (f.origin - f.normal * 0.002 * head.scale)
                    .as_vec3()
                    .to_array();
                points[outer] = (f.origin + f.normal * depth).as_vec3().to_array();
                offsets[outer] = depth;
            }
        }
        // The tie is independent of temple sampling. Keep the hanging tail
        // upright while using the local surface frame to set lateral heading.
        let tie = &style.tie;
        let x = (tie.tangent * tie.bitangent.z - tie.bitangent * tie.tangent.z)
            .try_normalize()
            .ok_or_else(|| anyhow::anyhow!("invalid occipital anchor"))?;
        let frame = DMat3::from_cols(x, V::Z.cross(x), V::Z);
        for j in 2 * SHELL..points.len() {
            points[j] = (tie.origin + frame * geometry.points[j] * head.scale)
                .as_vec3()
                .to_array();
        }
        ensure!(
            points.iter().flatten().all(|x| x.is_finite()),
            "invalid fitted hair"
        );
        let p = |i: usize| glam::Vec3::from_array(points[i]).as_dvec3();
        let rim: Vec<_> = (0..SIDES)
            .map(|i| (p(SHELL + i) + p(SHELL - SIDES + i)) * 0.5)
            .collect();
        let mut report = head.inspect(&points, &geometry.faces, style, &rim);
        // Inspect the actual facets, including chords spanning scalp ridges.
        // Omit the thin closing strip, which intentionally traverses skin.
        for ids in &geometry.faces {
            let ids = ids.map(|i| i as usize);
            if ids.iter().all(|&i| i < SHELL)
                || ids.iter().all(|&i| (SHELL..2 * SHELL).contains(&i))
            {
                let q = ids.map(p).into_iter().sum::<V>() / 3.;
                let envelope =
                    ids.map(|i| offsets[i]).into_iter().sum::<f64>() / 3. + 0.001 * head.scale;
                head.check_scalp(&mut report, q, ids[0] < SHELL, envelope);
            }
        }
        for i in 0..SIDES {
            let (a, b) = (p(SHELL + i), p(SHELL + (i + 1) % SIDES));
            for q in [a, (a + b) * 0.5] {
                head.check_scalp(&mut report, q, false, 0.003 * head.scale);
            }
        }
        Ok((points, report))
    }
}

impl Attachment {
    /// Bind-space frame for a named attachment mode.
    pub fn bind_frame(&self, rig: &FittedRig, mode: &str) -> Option<DMat4> {
        self.bind_frame_with_base(rig, mode, None)
    }

    /// Bind-space frame using the current canonical base mesh for anatomical
    /// palm seating when available. The same frame feeds diagnostics, grip
    /// solving and actual fitted part positions.
    pub fn bind_frame_with_base(
        &self,
        rig: &FittedRig,
        mode: &str,
        base: Option<&[f32]>,
    ) -> Option<DMat4> {
        if let Some(frame) = self.equipment.as_ref()?.modes.get(mode) {
            let j = rig.joints.iter().find(|j| j.name == frame.joint)?;
            let q = DQuat::from_xyzw(
                frame.local_rotation_xyzw[0],
                frame.local_rotation_xyzw[1],
                frame.local_rotation_xyzw[2],
                frame.local_rotation_xyzw[3],
            )
            .normalize();
            return Some(
                j.bind_world * DMat4::from_rotation_translation(q, frame.local_translation.into()),
            );
        }
        let j = &rig.joints[self.parent_index];
        let socket = j.bind_world * self.local;
        if matches!(self.fit, Fit::Socket { palm: true, .. }) {
            let mount = self.palm_mount_socket_local(rig, base)?;
            return Some(
                socket * DMat4::from_translation(mount) * self.default_adjustment.matrix(),
            );
        }
        Some(socket * self.default_adjustment.matrix())
    }

    /// Locate the handle seating centre on the palmar surface, derived from
    /// the fitted hand/finger MCP landmarks and the posed canonical hand mesh.
    /// Coordinates are socket-local; no extra joints are introduced.
    pub(crate) fn palm_mount_socket_local(
        &self,
        rig: &FittedRig,
        base: Option<&[f32]>,
    ) -> Option<V> {
        let hand = &rig.joints[self.parent_index];
        let hand_inv = hand.bind_world.inverse();
        let hand_name = self
            .equipment
            .as_ref()
            .and_then(|c| c.finger_pose.as_ref())
            .map(|f| f.hand.clone())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| hand.name.clone());
        let mut mcp = Vec::new();
        for finger in ["Index", "Middle", "Ring", "Pinky"] {
            if let Some(j) = rig
                .joints
                .iter()
                .find(|j| j.name == format!("{hand_name}{finger}1"))
            {
                mcp.push(hand_inv.transform_point3(j.bind_head));
            }
        }
        let mid_local = hand_inv.transform_point3(hand.bind_head.lerp(hand.bind_tail, 0.5));
        let mean_mcp_y = if mcp.is_empty() {
            (mid_local.y * 2.0).max(0.06)
        } else {
            mcp.iter().map(|p| p.y).sum::<f64>() / mcp.len() as f64
        };
        // Sit in the distal palm below the knuckles, not at the wrist-side
        // midpoint: ~72% of the wrist->MCP distance.
        let y_center = mean_mcp_y * 0.72;
        let x_center = if mcp.is_empty() {
            0.0
        } else {
            mcp.iter().map(|p| p.x).sum::<f64>() / mcp.len() as f64 * 0.15
        };
        let mut palm_z = mid_local.z.max(0.0);
        if let Some(base) = base {
            let mut z_max = f64::NEG_INFINITY;
            for chunk in base.chunks_exact(3) {
                let p = V::new(chunk[0] as f64, chunk[1] as f64, chunk[2] as f64);
                if p.distance(hand.bind_head) > 0.21 {
                    continue;
                }
                let lp = hand_inv.transform_point3(p);
                if lp.x.abs() < 0.040
                    && (lp.y - y_center).abs() < 0.018
                    && (-0.055..=0.055).contains(&lp.z)
                {
                    z_max = z_max.max(lp.z);
                }
            }
            if z_max.is_finite() {
                palm_z = z_max;
            }
        }
        let (radius, indent) = self
            .equipment
            .as_ref()
            .map(|c| {
                let r = c.handle_radius_m.max(0.004);
                let indent = c
                    .grip_profile
                    .as_ref()
                    .map(|p| p.palm_contact_indent_m)
                    .unwrap_or(0.004);
                (r, indent)
            })
            .unwrap_or((0.017, 0.004));
        let hand_target = V::new(x_center, y_center, palm_z + radius - indent);
        // self.local maps socket-local -> hand-local; invert it.
        Some(self.local.inverse().transform_point3(hand_target))
    }

    /// Compose the item-local frame once: joint/mode anchor -> support offset
    /// -> equipment default -> pivot + recipe item adjustment. This frame maps
    /// the part geometry's item-local coordinates into canonical bind space.
    pub fn item_frame_with(
        &self,
        rig: &FittedRig,
        base: Option<&[f32]>,
        placement: ItemPlacement<'_>,
    ) -> Option<DMat4> {
        let default_adj = self.default_adjustment.matrix();
        let pivot = DMat4::from_translation(V::from(placement.pivot_m))
            * DMat4::from_translation(-V::from(placement.pivot_m));
        let adj = pivot * placement.adjustment.matrix();
        if let (Some(mode), Some(contract)) = (placement.mode, &self.equipment) {
            if contract.modes.contains_key(mode) {
                let frame = self.bind_frame_with_base(rig, mode, base)?;
                let support = placement
                    .params
                    .and_then(|p| p.mode_offsets.get(mode))
                    .copied()
                    .unwrap_or_default()
                    .matrix();
                return Some(frame * support * default_adj * adj);
            }
        }
        let Fit::Socket { palm, .. } = self.fit else {
            return None;
        };
        let joint = &rig.joints[self.parent_index];
        let socket = joint.bind_world * self.local;
        let mut mount = if palm {
            self.palm_mount_socket_local(rig, base)?
        } else {
            V::ZERO
        };
        if palm {
            let seat = V::from(placement.seat_offset_m);
            if seat.length_squared() > 0.0 {
                mount += self.local.inverse().transform_vector3(seat);
            }
        }
        Some(socket * DMat4::from_translation(mount) * default_adj * adj)
    }

    /// Map a contract handle frame from the item frame using the contract's
    /// grip anchor/axes once (used by grip solving, diagnostics and overlays).
    pub fn handle_frame_in_item(contract: &crate::equipment::EquipmentContract) -> DMat4 {
        let axes = contract.grip_axes;
        let basis = DMat3::from_cols(V::from(axes[0]), V::from(axes[1]), V::from(axes[2]));
        DMat4::from_mat3_translation(basis, V::from(contract.grip_anchor_m))
    }

    pub fn support_joint_index(&self, rig: &FittedRig, mode: Option<&str>) -> usize {
        if let (Some(mode), Some(contract)) = (mode, &self.equipment) {
            if let Some(frame) = contract.modes.get(mode) {
                if let Some(idx) = rig.joints.iter().position(|j| j.name == frame.joint) {
                    return idx;
                }
            }
        }
        self.parent_index
    }

    pub fn is_rigid_single_joint(&self) -> bool {
        // Equipment with named modes (currently shield) is authored as rigid.
        self.equipment.as_ref().is_some_and(|c| !c.modes.is_empty())
    }

    pub fn adjustable(&self) -> bool {
        !matches!(self.fit, Fit::Scalp)
    }

    pub fn hair_bind(
        &self,
        base: &[f32],
        profile: Option<&'static str>,
    ) -> Result<(Vec<[f32; 3]>, Report)> {
        self.scalp
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing scalp"))?
            .fit(
                base,
                &self.geometry,
                profile.or(self.fit_profile).context("missing profile")?,
            )
    }

    pub fn positions(
        &self,
        base: &[f32],
        rig: &FittedRig,
        placement: ItemPlacement<'_>,
    ) -> Result<Vec<[f32; 3]>> {
        let default_adj = self.default_adjustment.matrix();
        let pivot = DMat4::from_translation(V::from(placement.pivot_m))
            * DMat4::from_translation(-V::from(placement.pivot_m));
        let adj = pivot * placement.adjustment.matrix();
        if let (Some(mode), Some(contract)) = (placement.mode, &self.equipment) {
            if contract.modes.contains_key(mode) {
                let frame = self
                    .item_frame_with(rig, Some(base), placement)
                    .ok_or_else(|| anyhow::anyhow!("missing attachment mode frame {mode}"))?;
                return Ok(self
                    .geometry
                    .points
                    .iter()
                    .map(|&p| frame.transform_point3(p).as_vec3().to_array())
                    .collect());
            }
        }
        let joint = &rig.joints[self.parent_index];
        let socket = joint.bind_world * self.local;
        let points = &self.geometry.points;
        let mut out = Vec::with_capacity(points.len());
        let mut push = |p: V| out.push(p.as_vec3().to_array());
        match self.fit {
            Fit::Scalp => return Ok(self.hair_bind(base, None)?.0),
            Fit::Socket { .. } => {
                let frame = self
                    .item_frame_with(rig, Some(base), placement)
                    .ok_or_else(|| anyhow::anyhow!("missing palm contact surface"))?;
                for &p in points {
                    push(frame.transform_point3(p));
                }
            }
            Fit::Surface { anchor, tangent } => {
                let origin = point(base, anchor);
                let up = socket.y_axis.truncate().normalize();
                let normal = (point(base, tangent) - origin).cross(up).normalize();
                let frame = DMat4::from_mat3_translation(
                    DMat3::from_cols(up.cross(normal), up, normal),
                    origin,
                ) * default_adj
                    * adj;
                for &p in points {
                    push(frame.transform_point3(p));
                }
            }
            Fit::Limb { start, end, .. } => {
                let axis = (joint.bind_tail - joint.bind_head).normalize();
                let z = socket.x_axis.truncate().cross(axis).normalize();
                let basis = DMat3::from_cols(axis.cross(z), axis, z);
                let center = joint.bind_head + axis * joint.length * (start + end) * 0.5;
                let frame = DMat4::from_mat3_translation(basis, center);
                let inv = frame.inverse();
                let length = joint.length * (end - start);
                let mut radii = [0.0_f64; 2];
                for i in 0..13380 {
                    let p = inv.transform_point3(point(base, i));
                    let radius = p.x.hypot(p.z);
                    if (p.y.abs() - length * 0.5).abs() < 0.015 && radius < 0.075 {
                        let k = usize::from(p.y > 0.);
                        radii[k] = radii[k].max(radius);
                    }
                }
                ensure!(
                    radii.iter().all(|r| *r > 0.01),
                    "no limb surface in fitting band"
                );
                let frame = frame * default_adj * adj;
                let clearance_m = match self.fit {
                    Fit::Limb { clearance_m, .. } => clearance_m,
                    _ => 0.0,
                };
                for &p in points {
                    let r = radii[0] + (radii[1] - radii[0]) * (p.z + 0.5) + 0.004 + clearance_m;
                    push(frame.transform_point3(V::new(p.x * r, p.z * length, -p.y * r)));
                }
            }
            Fit::Cloth { .. } => {
                // Draped knee-cloak fixture: curved shoulder/back shell with
                // deterministic vertical folds, tapered A-line hem and
                // rounded side wrap. The Rust PBD solver then settles it
                // against the posed body proxies.
                let j = |name: &str| rig.joints.iter().find(|q| q.name == name);
                let neck = j("mixamorig:Neck").map(|q| q.bind_head.z).unwrap_or(1.35);
                let hips = j("mixamorig:Hips").map(|q| q.bind_head.z).unwrap_or(0.90);
                let left_knee = j("mixamorig:LeftLeg")
                    .map(|q| q.bind_head.z)
                    .unwrap_or(0.50);
                let right_knee = j("mixamorig:RightLeg")
                    .map(|q| q.bind_head.z)
                    .unwrap_or(0.50);
                let shoulder = j("mixamorig:LeftArm")
                    .map(|q| q.bind_head.x.abs())
                    .unwrap_or(0.18);
                let scale = (shoulder / 0.19).clamp(0.75, 1.30);
                let top_z = neck - 0.025;
                let bottom_z = ((left_knee + right_knee) * 0.5 - 0.035).min(hips - 0.28);
                let top_w = 0.205 * scale;
                let hem_w = 0.335 * scale;
                let back_at = |z: f64| -> f64 {
                    let mut min_y = f64::INFINITY;
                    for i in 0..13380 {
                        let p = point(base, i);
                        if (p.z - z).abs() < 0.055 && p.x.abs() < 0.24 && p.y < 0.08 {
                            min_y = min_y.min(p.y);
                        }
                    }
                    if min_y.is_finite() { min_y } else { -0.11 }
                };
                let mut back_cache = std::collections::BTreeMap::<i32, f64>::new();
                let center_z = (top_z + bottom_z) * 0.5;
                let center_y = back_at(center_z) - 0.025;
                let center = V::new(0.0, center_y, center_z);
                for p in points {
                    let u01 = p.x.clamp(0.0, 1.0);
                    let t = p.y.clamp(0.0, 1.0);
                    let un = u01 * 2.0 - 1.0;
                    let z_base = top_z + (bottom_z - top_z) * t;
                    // Rounded hem: centre slightly longer than side edges.
                    let z = z_base - 0.022 * un * un * t;
                    let half_w = top_w + (hem_w - top_w) * t.powf(1.25);
                    let sway = 0.006 * (t * TAU * 2.0 + un * 1.3).sin() * t;
                    let x = un * half_w * (1.0 - 0.025 * (t * PI).sin()) + sway;
                    let key = (z / 0.04).round() as i32;
                    let back_y = *back_cache.entry(key).or_insert_with(|| back_at(z));
                    // Side wrap forward around the torso/shoulders; loose
                    // toward the hem so it hangs free of the legs.
                    let wrap_k = 0.86 - 0.16 * t;
                    let c = (wrap_k * un.abs()).clamp(0.0, 0.995);
                    let wrap = (0.072 - 0.028 * t) * (1.0 - (1.0 - c * c).sqrt());
                    let flare = 0.020 * t * t;
                    let pleat = (0.006 + 0.022 * t)
                        * (0.62 * (un * PI * 3.0 + 0.70 * t).sin()
                            + 0.38 * (un * PI * 5.0 - 1.10 * t).sin());
                    let y = back_y - 0.022 - flare + wrap + pleat;
                    let q = V::new(x, y, z);
                    push(center + adj.transform_vector3(q - center));
                }
            }
        }
        ensure!(
            out.iter().flatten().all(|v| v.is_finite()),
            "invalid attachment frame"
        );
        Ok(out)
    }
}

fn worn_contract(semantic: &str, socket: &str, kind: &str) -> crate::equipment::EquipmentContract {
    use crate::equipment::*;
    EquipmentContract {
        contract_version: EQUIPMENT_CONTRACT_VERSION,
        semantic: semantic.into(),
        attachment_types: vec![kind.into()],
        default_attachment_type: kind.into(),
        primary_socket: socket.into(),
        modes: Default::default(),
        grip_anchor_m: [0.; 3],
        grip_axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        handle_length_m: 0.03,
        handle_radius_m: 0.02,
        hand_compatibility: vec![],
        two_handed: false,
        secondary_hand_anchor: None,
        finger_pose: None,
        fit_restrictions: vec!["one visible part per declared slot".into()],
        collision_proxy: Some(CollisionProxy {
            kind: "box".into(),
            center_m: [0.; 3],
            half_extents_m: [0.055, 0.055, 0.10],
            radius_m: 0.01,
        }),
        intended_contact: false,
        incompatible_parts: vec![],
        articulated: false,
        grip_profile: None,
        wear_layer: Some(WearLayer {
            kind: "worn".into(),
            layer_order: 20,
            fallback_label: "body-socket fallback test".into(),
        }),
        parent_slots: vec![],
    }
}

pub(crate) fn sword_contract() -> crate::equipment::EquipmentContract {
    use crate::equipment::*;
    let mut joints = std::collections::BTreeMap::new();
    for (finger, angles) in [
        ("Index", [-76., 0., 0.]),
        ("Middle", [-84., 0., 0.]),
        ("Ring", [-90., 0., 0.]),
        ("Pinky", [-94., 0., 0.]),
    ] {
        for (i, a) in [
            (1, angles[0] * 0.85),
            (2, angles[0] * 1.05),
            (3, angles[0] * 0.75),
        ] {
            joints.insert(format!("mixamorig:RightHand{finger}{i}"), [-a, 0., 0.]);
        }
    }
    for (i, a) in [(1, 34.), (2, 46.), (3, 38.)] {
        joints.insert(format!("mixamorig:RightHandThumb{i}"), [0., 0., a]);
    }
    EquipmentContract {
        contract_version: EQUIPMENT_CONTRACT_VERSION,
        semantic: "weapon_grip".into(),
        attachment_types: vec!["hand_gripped".into()],
        default_attachment_type: "hand_gripped".into(),
        primary_socket: "socket_grip.R".into(),
        modes: Default::default(),
        grip_anchor_m: [0., 0.058, 0.],
        grip_axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        handle_length_m: 0.184,
        handle_radius_m: 0.017,
        hand_compatibility: vec!["mixamorig:RightHand".into()],
        two_handed: false,
        secondary_hand_anchor: None,
        finger_pose: Some(FingerPose {
            joint_rotations_deg: joints,
            default_closure: 1.0,
            hand: "mixamorig:RightHand".into(),
        }),
        fit_restrictions: vec![
            "right hand only".into(),
            "palm and fingers must remain within handle radius".into(),
        ],
        collision_proxy: Some(CollisionProxy {
            kind: "capsule".into(),
            center_m: [0., 0.09, 0.],
            half_extents_m: [0.02, 0.46, 0.02],
            radius_m: 0.017,
        }),
        intended_contact: true,
        incompatible_parts: vec![],
        articulated: false,
        grip_profile: Some(GripProfile {
            version: ANATOMICAL_GRIP_VERSION,
            solver: ANATOMICAL_GRIP_SOLVER.into(),
            finger_pad_m: 0.0120,
            thumb_pad_m: 0.0120,
            palm_contact_indent_m: 0.0015,
        }),
        wear_layer: Some(WearLayer {
            kind: "equipment".into(),
            layer_order: 40,
            fallback_label: "hand socket fallback".into(),
        }),
        parent_slots: vec![],
    }
}

fn shield_contract() -> crate::equipment::EquipmentContract {
    use crate::equipment::*;
    let mut modes = std::collections::BTreeMap::new();
    modes.insert(
        "forearm_strapped".into(),
        AttachmentFrame {
            joint: "mixamorig:LeftForeArm".into(),
            local_translation: [-0.045676, 0.183635, -0.032076],
            local_rotation_xyzw: [0.1649242, 0.8286378, 0.3173488, -0.4306382],
        },
    );
    modes.insert(
        "hand_gripped".into(),
        AttachmentFrame {
            joint: "mixamorig:LeftHand".into(),
            local_translation: [0.011508, 0.038869, -0.002283],
            local_rotation_xyzw: [0.6470746, 0.6470746, 0.2851217, -0.2851217],
        },
    );
    EquipmentContract {
        contract_version: EQUIPMENT_CONTRACT_VERSION,
        semantic: "shield".into(),
        attachment_types: vec!["forearm_strapped".into(), "hand_gripped".into()],
        default_attachment_type: "forearm_strapped".into(),
        primary_socket: "socket_shield.L".into(),
        modes,
        grip_anchor_m: [0., 0., 0.035],
        grip_axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        handle_length_m: 0.11,
        handle_radius_m: 0.017,
        hand_compatibility: vec!["mixamorig:LeftHand".into(), "mixamorig:LeftForeArm".into()],
        two_handed: false,
        secondary_hand_anchor: None,
        finger_pose: Some(FingerPose {
            joint_rotations_deg: std::collections::BTreeMap::from([
                ("mixamorig:LeftHandIndex1".into(), [-55., 0., 0.]),
                ("mixamorig:LeftHandIndex2".into(), [-62., 0., 0.]),
                ("mixamorig:LeftHandIndex3".into(), [-45., 0., 0.]),
                ("mixamorig:LeftHandMiddle1".into(), [-60., 0., 0.]),
                ("mixamorig:LeftHandMiddle2".into(), [-68., 0., 0.]),
                ("mixamorig:LeftHandMiddle3".into(), [-48., 0., 0.]),
                ("mixamorig:LeftHandThumb1".into(), [0., 0., -28.]),
            ]),
            default_closure: 0.7,
            hand: "mixamorig:LeftHand".into(),
        }),
        fit_restrictions: vec!["choose one of forearm_strapped or hand_gripped".into()],
        collision_proxy: Some(CollisionProxy {
            kind: "cylinder".into(),
            center_m: [0., 0.058, 0.],
            half_extents_m: [0.184, 0.184, 0.032],
            radius_m: 0.184,
        }),
        intended_contact: true,
        incompatible_parts: vec![],
        articulated: false,
        grip_profile: None,
        wear_layer: Some(WearLayer {
            kind: "armor".into(),
            layer_order: 35,
            fallback_label: "forearm socket fallback".into(),
        }),
        parent_slots: vec!["arms".into(), "torso".into()],
    }
}

struct Definition {
    id: &'static str,
    name: &'static str,
    slot: &'static str,
    socket: &'static str,
    parent: &'static str,
    fit: Fit,
    tint: &'static str,
    roughness: f32,
    metal: f32,
    default_adjustment: Adjustment,
    equipment: Option<crate::equipment::EquipmentContract>,
}

fn cloak_geometry() -> Geometry {
    let cols = crate::cloth::CLOAK_COLS as u32;
    let rows = crate::cloth::CLOAK_ROWS as u32;
    let mut g = Geometry::default();
    for row in 0..rows {
        for col in 0..cols {
            g.points.push(V::new(
                col as f64 / (cols - 1) as f64,
                row as f64 / (rows - 1) as f64,
                0.0,
            ));
        }
    }
    for row in 0..rows - 1 {
        for col in 0..cols - 1 {
            let a = row * cols + col;
            let b = a + 1;
            let d = a + cols;
            let e = d + 1;
            g.faces.push([a, d, b]);
            g.faces.push([b, d, e]);
        }
    }
    g
}

pub fn register(
    lib: &mut PartLibrary,
    rig: &Rig,
    base: &[[f32; 3]],
    render: &RenderMesh,
    pack: &str,
    topology: &str,
) -> Result<()> {
    ensure!(
        topology == "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087",
        "F2 requires hm08 topology"
    );
    let (hair, tail_rings) = scalp();
    let mut cuff = Geometry::default();
    cuff.lathe(
        32,
        &[
            (-0.5, 0.94),
            (-0.5, 1.08),
            (-0.43, 1.08),
            (-0.41, 1.),
            (0.41, 1.),
            (0.43, 1.08),
            (0.5, 1.08),
            (0.5, 0.94),
        ],
    );
    let last = cuff.points.len() - 32;
    for i in 0..32u32 {
        let j = (i + 1) % 32;
        let k = last as u32;
        cuff.faces.extend([[i + k, j + k, j], [i + k, j, i]]);
    }
    let mut pouch = Geometry::default();
    pouch.block(V::new(0., -0.025, 0.030), V::new(0.103, 0.115, 0.056));
    pouch.block(V::new(0., 0.01, 0.06), V::new(0.106, 0.056, 0.012));
    pouch.block(V::new(0., -0.011, 0.067), V::new(0.022, 0.034, 0.008));
    let mut sword = Geometry::default();
    sword.lathe(
        16,
        &[
            (-0.034, 0.),
            (-0.025, 0.019),
            (-0.015, 0.015),
            (0.142, 0.015),
            (0.15, 0.),
        ],
    );
    sword.block(V::new(0., 0., 0.148), V::new(0.19, 0.036, 0.026));
    sword.block(V::new(0., 0., 0.46), V::new(0.052, 0.014, 0.61));
    sword.lathe(4, &[(0.76, 0.), (0.76, 0.026), (0.86, 0.)]);
    for p in sword.points.iter_mut().rev().take(6) {
        p.y *= 0.26;
    }
    for p in &mut sword.points {
        *p = V::new(p.x, p.z, -p.y);
    }
    let mut shield = Geometry::default();
    shield.lathe(
        48,
        &[
            (-0.011, 0.),
            (-0.011, 0.158),
            (-0.014, 0.17),
            (0., 0.184),
            (0.014, 0.17),
            (0.011, 0.158),
            (0.011, 0.04),
            (0.03, 0.038),
            (0.055, 0.025),
            (0.063, 0.),
        ],
    );
    for p in &mut shield.points {
        p.z += 0.058;
    }
    shield.block(V::new(0., 0., 0.035), V::new(0.052, 0.091, 0.030));
    let mut tail = Some(tail_rings);
    for (d, geometry) in [
        (
            Definition {
                id: "swept_ponytail",
                name: "Swept ponytail",
                slot: "hair",
                socket: "socket_headgear",
                parent: "head",
                fit: Fit::Scalp,
                tint: "#88442C",
                roughness: 0.52,
                metal: 0.,
                default_adjustment: Adjustment::default(),
                equipment: None,
            },
            hair,
        ),
        (
            Definition {
                id: "short_swept",
                name: "Short swept · sculpted",
                slot: "hair",
                socket: "socket_headgear",
                parent: "head",
                fit: Fit::Scalp,
                tint: "#A96743",
                roughness: 0.57,
                metal: 0.,
                default_adjustment: Adjustment::default(),
                equipment: None,
            },
            swept::geometry(false),
        ),
        (
            Definition {
                id: "ash_swept",
                name: "Ash · layered crest",
                slot: "hair",
                socket: "socket_headgear",
                parent: "head",
                fit: Fit::Scalp,
                tint: "#E6DDCB",
                roughness: 0.63,
                metal: 0.,
                default_adjustment: Adjustment::default(),
                equipment: None,
            },
            swept::geometry(true),
        ),
        (
            Definition {
                id: "wrist_bracer",
                name: "Wrist bracer · R",
                slot: "wrist.R",
                socket: "socket_shield.R",
                parent: "forearm.R",
                fit: Fit::Limb {
                    start: 0.45,
                    end: 0.88,
                    clearance_m: 0.010,
                },
                tint: "#C59354",
                roughness: 0.38,
                metal: 0.55,
                default_adjustment: Adjustment::default(),
                equipment: Some({
                    let mut c = worn_contract("wrist_armor", "socket_shield.R", "forearm");
                    c.attachment_types = vec!["garment_anchor".into(), "forearm".into()];
                    c.default_attachment_type = "forearm".into();
                    c.parent_slots = vec!["arms".into(), "torso".into()];
                    c.wear_layer = Some(crate::equipment::WearLayer {
                        kind: "armor".into(),
                        layer_order: 30,
                        fallback_label: "bare-body forearm fallback test".into(),
                    });
                    c
                }),
            },
            cuff,
        ),
        (
            Definition {
                id: "belt_pouch",
                name: "Belt pouch · R",
                slot: "waist",
                socket: "socket_hip.R",
                parent: "pelvis",
                fit: Fit::Surface {
                    anchor: 4276,
                    tangent: 4275,
                },
                tint: "#97532F",
                roughness: 0.8,
                metal: 0.,
                default_adjustment: Adjustment {
                    offset_m: [-0.040, -0.037, 0.014],
                    rotation_deg: [0., 0., -8.],
                    scale: 1.0,
                },
                equipment: Some({
                    let mut c = worn_contract("belt_container", "socket_hip.R", "surface");
                    c.attachment_types = vec!["garment_anchor".into(), "surface".into()];
                    c.default_attachment_type = "surface".into();
                    c.parent_slots = vec!["torso".into(), "waist".into(), "legs".into()];
                    c.wear_layer = Some(crate::equipment::WearLayer {
                        kind: "container".into(),
                        layer_order: 25,
                        fallback_label: "bare-body hip socket fallback test".into(),
                    });
                    c
                }),
            },
            pouch,
        ),
        (
            Definition {
                id: "sword_proxy",
                name: "Sword proxy · R",
                slot: "hands",
                socket: "socket_grip.R",
                parent: "hand.R",
                fit: Fit::Socket {
                    proxy: "sword",
                    palm: true,
                },
                tint: "#ADC2DA",
                roughness: 0.28,
                metal: 0.68,
                default_adjustment: Adjustment {
                    offset_m: [-0.058, 0., 0.],
                    rotation_deg: [0., 0., -90.],
                    scale: 1.0,
                },
                equipment: Some(sword_contract()),
            },
            sword,
        ),
        (
            Definition {
                id: "shield_proxy",
                name: "Shield proxy · L",
                slot: "accessory",
                socket: "socket_shield.L",
                parent: "forearm.L",
                fit: Fit::Socket {
                    proxy: "shield",
                    palm: false,
                },
                tint: "#677E98",
                roughness: 0.42,
                metal: 0.4,
                default_adjustment: Adjustment::default(),
                equipment: Some(shield_contract()),
            },
            shield,
        ),
        (
            Definition {
                id: "knee_cloak",
                name: "Knee cloak · wool fixture",
                slot: "back",
                socket: "socket_back",
                parent: "chest",
                fit: Fit::Cloth {
                    profile: "knee_cloak.v1",
                },
                tint: "#6B7F8F",
                roughness: 0.88,
                metal: 0.,
                default_adjustment: Adjustment::default(),
                equipment: Some({
                    let mut c = worn_contract("cloth_cloak", "socket_back", "back_draped");
                    c.attachment_types = vec!["garment_anchor".into(), "back_draped".into()];
                    c.default_attachment_type = "back_draped".into();
                    c.parent_slots = vec!["back".into(), "torso".into(), "arms".into()];
                    c.wear_layer = Some(crate::equipment::WearLayer {
                        kind: "cloth".into(),
                        layer_order: 10,
                        fallback_label: "body back socket drape".into(),
                    });
                    c
                }),
            },
            cloak_geometry(),
        ),
    ]
    .into_iter()
    .chain(watch::items())
    {
        let parent_index = rig
            .resolve_joint_query(d.parent)
            .map_err(anyhow::Error::msg)?;
        let parent = &rig.spec.joints[parent_index];
        let s = rig
            .spec
            .sockets
            .iter()
            .find(|s| s.name == d.socket)
            .ok_or_else(|| anyhow::anyhow!("missing socket {}", d.socket))?;
        ensure!(
            s.parent == parent.name && parent.weighted && parent.deform,
            "incompatible socket {}",
            s.name
        );
        let local = DMat4::from_rotation_translation(
            DQuat::from_array(s.local_rotation_xyzw).normalize(),
            s.local_translation.into(),
        );
        let short = matches!(d.id, "short_swept" | "ash_swept");
        let scalp = if matches!(d.fit, Fit::Scalp) {
            Some(Scalp {
                map: HeadMap::new(base, render)?,
                last: Default::default(),
            })
        } else {
            None
        };
        let n = geometry.points.len();
        let mut mesh = PartMesh {
            vertex_count: n,
            render_to_vertex: (0..n as u32).collect(),
            uvs: vec![[0.; 2]; n],
            indices: geometry.faces.iter().flatten().copied().collect(),
            triangle_count: geometry.faces.len(),
            triangle_vertices: geometry.faces.clone(),
        };
        if short {
            swept::unwrap(&mut mesh, d.id == "ash_swept");
        }
        if d.id == "knee_cloak" {
            mesh.uvs = geometry
                .points
                .iter()
                .map(|p| [p.x as f32, 1.0 - p.y as f32])
                .collect();
        }
        let attachment = Attachment {
            socket: d.socket,
            parent_index,
            fit: d.fit,
            local,
            geometry,
            fit_profile: scalp.as_ref().map(|_| match d.id {
                "ash_swept" => swept::ASH,
                "short_swept" => swept::PROFILE,
                _ => PROFILE,
            }),
            equipment: d.equipment.clone(),
            default_adjustment: d.default_adjustment,
            scalp,
            tail_rings: if d.id == "swept_ponytail" {
                tail.take().unwrap()
            } else {
                vec![]
            },
        };
        let mut asset = PartAsset {
            part_id: d.id.into(),
            revision: 1,
            display_name: d.name.into(),
            category: if attachment.adjustable() {
                "equipment"
            } else {
                "hair"
            }
            .into(),
            slots: vec![d.slot.into()],
            asset_pack: pack.into(),
            topology_sha256: topology.into(),
            commercial_status: "prototype".into(),
            commercial_notes: None,
            rigid_joint: Some(parent.name.clone()),
            attachment: Some(attachment),
            license: "Original LAS prototype".into(),
            license_value: None,
            source: "tools/character-studio/src/attachments.rs".into(),
            source_asset: None,
            derivation_script: None,
            source_hashes: Default::default(),
            notes: vec![],
            part_dir: Default::default(),
            mhclo_file: String::new(),
            mhclo_sha256: String::new(),
            obj_sha256: String::new(),
            mhmat_sha256: String::new(),
            mhclo_uuid: None,
            mhclo_author: None,
            mhclo_description: None,
            tags: vec![],
            z_depth: 0,
            basemesh: "hm08".into(),
            bindings: vec![],
            scale_refs: [None, None, None],
            fallback_scale_factor: 1.,
            delete_verts: Default::default(),
            mesh,
            weights: vec![vec![(parent_index as u16, 1.)]; n],
            weight_diagnostics: PartWeightDiagnostics {
                garment_vertices: n,
                weighted_vertices: n,
                unweighted_vertices: 0,
                max_influences: 1,
                min_influences: 1,
                weight_sum_min: 1.,
                weight_sum_max: 1.,
                helper_reference_vertices: 0,
                references_helper_tights: false,
            },
            masked_triangles: vec![],
            masked_source_faces: vec![],
            material: PartMaterial {
                name: d.name.into(),
                diffuse_color: [1.; 3],
                roughness: d.roughness,
                metallic: d.metal,
                normal_strength: 0.,
                ao_strength: 0.,
                opacity: 1.,
                double_sided: false,
                default_tint: d.tint.into(),
                textures: Default::default(),
                missing_textures: vec![],
            },
            textures: Default::default(),
        };
        if short {
            swept::material(&mut asset)?;
        }
        if matches!(d.id, "watch_sword" | "watch_shield") {
            watch::material(&mut asset)?;
        }
        if d.id == "knee_cloak" {
            for row in 0..11 {
                for col in 0..9 {
                    let vi = row * 9 + col;
                    asset.mesh.uvs[vi] =
                        [(col as f32 + 0.5) / 9.0, 1.0 - (row as f32 + 0.5) / 11.0];
                }
            }
            let jidx = |name: &str| {
                rig.spec
                    .joints
                    .iter()
                    .position(|j| j.name == name)
                    .unwrap_or(parent_index) as u16
            };
            let (sp2, sp1, hips, lul, rul) = (
                jidx("mixamorig:Spine2"),
                jidx("mixamorig:Spine1"),
                jidx("mixamorig:Hips"),
                jidx("mixamorig:LeftUpLeg"),
                jidx("mixamorig:RightUpLeg"),
            );
            for vi in 0..asset.weights.len() {
                let row = vi / 9;
                asset.weights[vi] = match row {
                    0 => vec![(sp2, 1.0)],
                    1 => vec![(sp2, 0.75), (sp1, 0.25)],
                    2 => vec![(sp2, 0.35), (sp1, 0.65)],
                    3 => vec![(sp1, 0.70), (hips, 0.30)],
                    4 => vec![(sp1, 0.25), (hips, 0.75)],
                    5 => vec![(hips, 0.80), (lul, 0.10), (rul, 0.10)],
                    6 => vec![(hips, 0.55), (lul, 0.225), (rul, 0.225)],
                    7 => vec![(hips, 0.35), (lul, 0.325), (rul, 0.325)],
                    _ => vec![(lul, 0.5), (rul, 0.5)],
                };
            }
            asset.weight_diagnostics.max_influences = 3;
            asset.weight_diagnostics.weight_sum_min = 1.0;
            asset.weight_diagnostics.weight_sum_max = 1.0;
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/cloak.png");
            let hash = hex::encode(sha2::Sha256::digest(std::fs::read(&file)?));
            asset.source_hashes.insert("cloak.png".into(), hash);
            asset.derivation_script =
                Some("art/lab/character-studio/tools/cloak_texture.py".into());
            asset.source = "tools/character-studio/src/attachments.rs".into();
            asset
                .material
                .textures
                .insert("diffuse".into(), "cloak.png".into());
            asset.textures.insert("diffuse".into(), file);
            asset.material.double_sided = true;
        }
        ensure!(
            lib.by_id
                .insert(asset.part_id.clone(), lib.parts.len())
                .is_none(),
            "duplicate built-in {}",
            d.id
        );
        lib.parts.push(asset);
    }
    Ok(())
}
