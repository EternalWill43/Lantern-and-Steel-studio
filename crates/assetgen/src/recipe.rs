//! Versioned data-recipe schema, parameter substitution and built-in templates.
//!
//! Recipes are parameterised JSON documents. Components are independent and
//! tagged by primitive `type`, so new construction primitives can be added as
//! additional variants without invalidating existing recipes or editor code.
use crate::math::Vec3;
use crate::measurements::{BackAdjust, ExtraRow};
use crate::prop_geometry::{ChamferBoxSpec, ExtrudeSpec, LatheSpec, UvSpec};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const RECIPE_SCHEMA_VERSION: u32 = 1;
pub const GENERATOR_VERSION: &str = "las-assetgen-0.1.0";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParameterDef {
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    pub default: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaterialDef {
    pub color: [f64; 3],
    #[serde(default)]
    pub metal: f64,
    #[serde(default = "default_rough")]
    pub rough: f64,
    #[serde(default)]
    pub coat: Option<f64>,
    #[serde(default = "default_true")]
    pub double_sided: bool,
    #[serde(default)]
    pub texture_set: Option<String>,
    #[serde(default)]
    pub emissive: Option<[f64; 3]>,
    #[serde(default)]
    pub emissive_strength: Option<f64>,
    /// Optional independent dye channel (0..=2). Recipes keep the material
    /// and geometry intact while a caller-supplied palette overrides the
    /// material base colour; neutral pattern textures multiply that colour.
    #[serde(default)]
    pub dye_channel: Option<u8>,
    /// Physical behaviour, independent of looks: mail is metal yet flexible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<Stiffness>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stiffness {
    Rigid,
    Flexible,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextureSetDef {
    /// weave | leather | steel | blackened_steel | botanical_embroidery | mail
    /// or one of `prop_textures::PROP_PATTERNS`.
    pub pattern: String,
    #[serde(default = "default_texture_size")]
    pub size: u32,
    #[serde(default = "default_texture_seed")]
    pub seed: u32,
    #[serde(default = "default_texture_repeat")]
    pub repeat: [f64; 2],
    #[serde(default)]
    pub base_color: Option<[f64; 3]>,
    #[serde(default)]
    pub secondary_color: Option<[f64; 3]>,
    #[serde(default)]
    pub accent_color: Option<[f64; 3]>,
    #[serde(default)]
    pub roughness: Option<f64>,
    #[serde(default)]
    pub metallic: Option<f64>,
    #[serde(default)]
    pub relief: Option<f64>,
    /// Physical `[along grain, across]` tile size; replaces `repeat`.
    #[serde(default)]
    pub tile_mm: Option<[f64; 2]>,
    /// Boards, blocks, strands, threads or dents per tile (prop patterns).
    #[serde(default)]
    pub cells: Option<u32>,
    #[serde(default)]
    pub wear: Option<f64>,
    #[serde(default)]
    pub motif: Option<String>,
}

fn default_texture_size() -> u32 {
    256
}
fn default_texture_seed() -> u32 {
    1
}
fn default_texture_repeat() -> [f64; 2] {
    [4.0, 4.0]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeformationSpec {
    Bulge {
        center: Vec3,
        radius: f64,
        height: f64,
        #[serde(default)]
        direction: Option<Vec3>,
    },
    Crease {
        start: Vec3,
        end: Vec3,
        radius: f64,
        depth: f64,
        #[serde(default)]
        direction: Option<Vec3>,
    },
    Fold {
        y_min: f64,
        y_max: f64,
        frequency: f64,
        amplitude: f64,
        #[serde(default)]
        phase_deg: f64,
        #[serde(default)]
        direction: Option<Vec3>,
    },
    Sag {
        center: Vec3,
        radius: f64,
        drop: Vec3,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct EquipmentRigSpec {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub contract: String,
    #[serde(default)]
    pub base_rig: String,
    #[serde(default)]
    pub auxiliary_chains: Vec<AuxiliaryChainSpec>,
    #[serde(default)]
    pub attachment_sockets: Vec<AttachmentSocketSpec>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttachmentSocketSpec {
    pub id: String,
    pub joint: String,
    #[serde(default)]
    pub socket: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuxiliaryChainSpec {
    pub id: String,
    pub parent: String,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default = "default_chain_spokes")]
    pub spokes: u32,
    #[serde(default = "default_chain_levels")]
    pub levels: Vec<f64>,
    #[serde(default)]
    pub landmarks: Vec<String>,
    #[serde(default)]
    pub radius_scale: Option<f64>,
    #[serde(default)]
    pub notes: String,
}
fn default_chain_spokes() -> u32 {
    1
}
fn default_chain_levels() -> Vec<f64> {
    vec![0.25, 0.5, 0.75, 1.0]
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DeformRegionSpec {
    #[serde(default)]
    pub joint: Option<String>,
    #[serde(default)]
    pub chain: Option<String>,
    #[serde(default)]
    pub y_min: Option<f64>,
    #[serde(default)]
    pub y_max: Option<f64>,
    #[serde(default)]
    pub x_min: Option<f64>,
    #[serde(default)]
    pub x_max: Option<f64>,
    #[serde(default)]
    pub weight: f64,
    #[serde(default)]
    pub region: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ComponentRigSpec {
    /// rigid_single_joint | articulated_rigid | flexible_weighted | auxiliary_chain | inherited_body_weights
    pub mode: String,
    #[serde(default)]
    pub joint: Option<String>,
    #[serde(default)]
    pub driving_joint: Option<String>,
    #[serde(default)]
    pub pivot: Option<Vec3>,
    #[serde(default)]
    pub local_axes: Option<[Vec3; 3]>,
    #[serde(default)]
    pub rotation_limits_deg: Option<[f64; 2]>,
    #[serde(default)]
    pub deform_regions: Vec<DeformRegionSpec>,
    #[serde(default)]
    pub chains: Vec<String>,
    #[serde(default)]
    pub landmarks: Vec<String>,
    #[serde(default)]
    pub overlap_band_mm: Option<f64>,
    #[serde(default)]
    pub parent_component: Option<String>,
    #[serde(default)]
    pub notes: String,
}

fn default_rough() -> f64 {
    0.5
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TransformSpec {
    pub translation: Vec3,
    pub rotation_euler_deg: Vec3,
    pub scale: Vec3,
}

impl Default for TransformSpec {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation_euler_deg: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnchorSpec {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub joint: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub side: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub interface_ids: Vec<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub deform_mode: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MirrorSpec {
    #[serde(default = "default_axis")]
    pub axis: String,
    pub as_id: String,
}

fn default_axis() -> String {
    "x".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum FrameSpec {
    LimbFrame {
        proximal: String,
        distal: String,
        out_vec: Vec3,
        #[serde(default)]
        origin_shift: f64,
        #[serde(default)]
        ez_shift: f64,
        /// Optional named measurement socket whose rest position overrides
        /// the limb-frame origin (for example `socket_grip.R`).
        #[serde(default)]
        origin_socket: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SectionSource {
    Explicit(Vec<[f64; 6]>),
    Fit(Box<SectionFit>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtraRowDef {
    pub y: f64,
    #[serde(default)]
    pub rx_delta: f64,
    #[serde(default)]
    pub front_delta: f64,
    #[serde(default)]
    pub back_delta: f64,
    #[serde(default)]
    pub cz_delta: f64,
    #[serde(default)]
    pub from_last: bool,
}

impl From<&ExtraRowDef> for ExtraRow {
    fn from(value: &ExtraRowDef) -> Self {
        Self {
            y: value.y,
            rx_delta: value.rx_delta,
            front_delta: value.front_delta,
            back_delta: value.back_delta,
            cz_delta: value.cz_delta,
            from_last: value.from_last,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackAdjustDef {
    pub y_min: f64,
    pub upper_rx_add: f64,
    pub upper_front_add: f64,
    pub upper_back_add: f64,
    pub lower_rx_add: f64,
    pub lower_front_add: f64,
    pub lower_back_add: f64,
}

impl From<&BackAdjustDef> for BackAdjust {
    fn from(value: &BackAdjustDef) -> Self {
        Self {
            y_min: value.y_min,
            upper_rx_add: value.upper_rx_add,
            upper_front_add: value.upper_front_add,
            upper_back_add: value.upper_back_add,
            lower_rx_add: value.lower_rx_add,
            lower_front_add: value.lower_front_add,
            lower_back_add: value.lower_back_add,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SectionFit {
    TorsoEnclosing {
        ys: Vec<f64>,
        margin: f64,
        power: f64,
        #[serde(default = "default_band")]
        band: f64,
        #[serde(default = "default_xlim")]
        xlim: f64,
        #[serde(default)]
        extra_margin_above_y: Option<f64>,
        #[serde(default)]
        extra_margin: f64,
        #[serde(default)]
        prepend: Vec<[f64; 6]>,
        #[serde(default)]
        append: Vec<[f64; 6]>,
    },
    TorsoShell {
        ys: Vec<f64>,
        ease: f64,
        waist_ease: f64,
        waist_y_min: f64,
        waist_y_max: f64,
        upper_y_min: f64,
        upper_rx_ease_scale: f64,
        upper_front_ease_scale: f64,
        upper_back_ease_scale: f64,
        power_bias: f64,
        angular: f64,
        angular_y_min: f64,
        angular_y_max: f64,
        power_min: f64,
        power_max: f64,
        #[serde(default)]
        first_y_add: [f64; 3],
        #[serde(default)]
        extra_rows: Vec<ExtraRowDef>,
        #[serde(default)]
        widen_y_min: f64,
        #[serde(default)]
        widen_add: [f64; 3],
        #[serde(default)]
        back_adjust: Option<BackAdjustDef>,
    },
    LimbShell {
        limb: String,
        #[serde(default)]
        t_min: Option<f64>,
        #[serde(default)]
        t_max: Option<f64>,
        #[serde(default)]
        ease: Option<f64>,
        #[serde(default)]
        front_ease: Option<f64>,
        #[serde(default)]
        back_ease: Option<f64>,
    },
}

fn default_band() -> f64 {
    14.0
}
fn default_xlim() -> f64 {
    155.0
}

fn default_sides() -> u32 {
    64
}
fn default_levels() -> u32 {
    64
}
fn default_start_deg() -> f64 {
    180.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoftSpec {
    #[serde(default = "default_sides")]
    pub sides: u32,
    #[serde(default = "default_levels")]
    pub levels: u32,
    pub sections: SectionSource,
    #[serde(default)]
    pub top: Vec<[f64; 2]>,
    #[serde(default)]
    pub bottom: Vec<[f64; 2]>,
    #[serde(default)]
    pub folds: Vec<[f64; 6]>,
    #[serde(default)]
    pub bumps: Vec<[f64; 5]>,
    #[serde(default)]
    pub top_lip: [f64; 2],
    #[serde(default)]
    pub bottom_lip: [f64; 2],
    #[serde(default)]
    pub caps: bool,
    #[serde(default = "default_start_deg")]
    pub start_deg: f64,
    #[serde(default)]
    pub rows_t: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShellSpec {
    #[serde(default = "default_sides")]
    pub sides: u32,
    #[serde(default = "default_levels")]
    pub levels: u32,
    pub sections: SectionSource,
    #[serde(default)]
    pub top: Vec<[f64; 2]>,
    #[serde(default)]
    pub bottom: Vec<[f64; 2]>,
    #[serde(default)]
    pub folds: Vec<[f64; 6]>,
    #[serde(default)]
    pub bumps: Vec<[f64; 5]>,
    pub thickness: f64,
    #[serde(default = "default_roll")]
    pub roll: f64,
    #[serde(default)]
    pub angle_start: f64,
    #[serde(default = "default_angle_span")]
    pub angle_span: f64,
    #[serde(default)]
    pub closed: Option<bool>,
    #[serde(default)]
    pub top_cap: bool,
    #[serde(default)]
    pub rows_t: Option<Vec<f64>>,
}

fn default_roll() -> f64 {
    1.5
}
fn default_angle_span() -> f64 {
    360.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeneratedPath {
    LoftMeridian {
        surface: String,
        deg: f64,
        y_start: f64,
        y_end: f64,
        #[serde(default)]
        clamp_top_margin: Option<f64>,
        #[serde(default)]
        offset: f64,
        samples: usize,
        #[serde(default)]
        min_step: f64,
    },
    LoftBoundary {
        surface: String,
        edge: String,
        #[serde(default)]
        lift: f64,
        #[serde(default)]
        offset: f64,
        samples: usize,
        deg_start: f64,
        deg_end: f64,
    },
    LoftIso {
        surface: String,
        y: f64,
        #[serde(default)]
        offset: f64,
        samples: usize,
        deg_start: f64,
        deg_end: f64,
    },
    ShellBorder {
        surface: String,
        t: f64,
        #[serde(default)]
        offset: f64,
        samples: usize,
        #[serde(default)]
        col_start: f64,
        #[serde(default = "default_col_end")]
        col_end: f64,
        #[serde(default)]
        closed: bool,
    },
    ShellBridge {
        front_surface: String,
        back_surface: String,
        y: f64,
        front_col: f64,
        back_col: f64,
        #[serde(default)]
        front_offset: f64,
        #[serde(default)]
        back_offset: f64,
        #[serde(default)]
        mid_x_add: f64,
    },
}

fn default_col_end() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PathSource {
    Points(Vec<Vec3>),
    Generated(GeneratedPath),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeneratedPosition {
    ShellPoint {
        surface: String,
        col: f64,
        t: f64,
        #[serde(default)]
        offset: f64,
    },
    ShellPointAtY {
        surface: String,
        col: f64,
        y: f64,
        #[serde(default)]
        offset: f64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PositionSource {
    Explicit(Vec3),
    Generated(GeneratedPosition),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepSpec {
    pub radius: f64,
    #[serde(default = "default_sweep_sides")]
    pub sides: u32,
    pub path: PathSource,
}

fn default_sweep_sides() -> u32 {
    8
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SphereSpec {
    pub radius: f64,
    #[serde(default = "default_sphere_seg")]
    pub seg: u32,
    #[serde(default = "default_sphere_rings")]
    pub rings: u32,
    pub position: PositionSource,
}

fn default_sphere_seg() -> u32 {
    16
}
fn default_sphere_rings() -> u32 {
    10
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BoxSpec {
    pub size: Vec3,
    pub pos: Vec3,
    #[serde(default)]
    pub rot: Option<Vec3>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RivetsSpec {
    pub surface: String,
    pub cols: Vec<f64>,
    pub t_values: Vec<f64>,
    #[serde(default)]
    pub offset: f64,
    pub radius: f64,
    #[serde(default = "default_sphere_seg")]
    pub seg: u32,
    #[serde(default = "default_sphere_rings")]
    pub rings: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoonsSpec {
    pub bottom: Vec<Vec3>,
    pub top: Vec<Vec3>,
    pub left: Vec<Vec3>,
    pub right: Vec<Vec3>,
    #[serde(default = "default_grid_columns")]
    pub columns: usize,
    #[serde(default = "default_grid_rows")]
    pub rows: usize,
    #[serde(default)]
    pub u_samples: Option<Vec<f64>>,
    #[serde(default)]
    pub v_samples: Option<Vec<f64>>,
    #[serde(default)]
    pub thickness: f64,
    #[serde(default)]
    pub offset: f64,
}

fn default_grid_columns() -> usize {
    24
}
fn default_grid_rows() -> usize {
    24
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RailPanelSpec {
    pub left_edge: Vec<Vec3>,
    pub right_edge: Vec<Vec3>,
    #[serde(default = "default_grid_columns")]
    pub columns: usize,
    #[serde(default = "default_grid_rows")]
    pub rows: usize,
    #[serde(default)]
    pub u_samples: Option<Vec<f64>>,
    #[serde(default)]
    pub v_samples: Option<Vec<f64>>,
    #[serde(default)]
    pub thickness: f64,
    #[serde(default)]
    pub offset: f64,
    #[serde(default)]
    pub center_bulge: f64,
}

fn default_strip_clearance() -> f64 {
    3.0
}
fn default_strip_thickness() -> f64 {
    1.5
}
fn default_strip_columns() -> usize {
    5
}
fn default_strip_rows() -> usize {
    32
}
fn default_surface_target() -> String {
    "evaluated_body".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SurfaceConformingStripSpec {
    #[serde(default = "default_surface_target")]
    pub target: String,
    pub landmarks: Vec<String>,
    pub width_mm: f64,
    #[serde(default = "default_strip_clearance")]
    pub clearance_mm: f64,
    #[serde(default = "default_strip_thickness")]
    pub thickness_mm: f64,
    #[serde(default = "default_strip_columns")]
    pub columns: usize,
    #[serde(default = "default_strip_rows")]
    pub rows: usize,
    #[serde(default = "default_true")]
    pub inherit_skin_weights: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct FittingSpec {
    /// off | detect | conform_clearance
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub clearance_mm: Option<f64>,
    #[serde(default)]
    pub max_iterations: Option<u32>,
    #[serde(default)]
    pub smoothing_iterations: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GeometrySpec {
    Loft(LoftSpec),
    Shell(ShellSpec),
    Sweep(SweepSpec),
    Sphere(SphereSpec),
    Box(BoxSpec),
    Coons(CoonsSpec),
    RailPanel(RailPanelSpec),
    SurfaceConformingStrip(SurfaceConformingStripSpec),
    TailoredTorso(crate::tailoring::TorsoSpec),
    TailoredLower(crate::tailoring::LowerSpec),
    TailoredArm(crate::tailoring::ArmSpec),
    Lathe(LatheSpec),
    Extrude(ExtrudeSpec),
    ChamferBox(ChamferBoxSpec),
    FittedPlate(crate::rigid_armor::PlateSpec),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DecorationGeometry {
    Sweep(SweepSpec),
    Sphere(SphereSpec),
    Box(BoxSpec),
    SurfaceRivets(RivetsSpec),
    Lathe(LatheSpec),
    Extrude(ExtrudeSpec),
    ChamferBox(ChamferBoxSpec),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecorationSpec {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    pub geometry: DecorationGeometry,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentRecipe {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub material: String,
    #[serde(default)]
    pub anchor: Option<AnchorSpec>,
    #[serde(default)]
    pub transform: TransformSpec,
    #[serde(default)]
    pub frame: Option<FrameSpec>,
    #[serde(default)]
    pub mirror: Option<MirrorSpec>,
    pub geometry: GeometrySpec,
    #[serde(default)]
    pub decorations: Vec<DecorationSpec>,
    #[serde(default)]
    pub deformations: Vec<DeformationSpec>,
    #[serde(default)]
    pub rig: Option<ComponentRigSpec>,
    #[serde(default)]
    pub fitting: Option<FittingSpec>,
    #[serde(default)]
    pub uv: Option<UvSpec>,
    /// Hard/soft shading split; prop primitives default to 50 degrees.
    #[serde(default)]
    pub crease_angle_deg: Option<f64>,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolvedRecipe {
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub revision: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub measurements: String,
    #[serde(default)]
    pub materials: BTreeMap<String, MaterialDef>,
    #[serde(default)]
    pub texture_sets: BTreeMap<String, TextureSetDef>,
    #[serde(default)]
    pub components: Vec<ComponentRecipe>,
    #[serde(default)]
    pub equipment_rig: Option<EquipmentRigSpec>,
    #[serde(default)]
    pub budget: Option<crate::prop_schema::BudgetSpec>,
    #[serde(default)]
    pub metadata: Value,
}

pub fn validate_slug(id: &str, what: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id.len() <= 96
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "invalid {what}: '{id}'"
    );
    Ok(())
}

pub fn validate_recipe(recipe: &ResolvedRecipe) -> Result<()> {
    ensure!(
        recipe.schema_version == RECIPE_SCHEMA_VERSION,
        "unsupported recipe schema_version {} (expected {})",
        recipe.schema_version,
        RECIPE_SCHEMA_VERSION
    );
    validate_slug(&recipe.id, "recipe id")?;
    ensure!(!recipe.materials.is_empty(), "recipe has no materials");
    ensure!(!recipe.components.is_empty(), "recipe has no components");
    for (name, mat) in &recipe.materials {
        validate_slug(name, "material id")?;
        ensure!(
            mat.color.iter().all(|c| c.is_finite()),
            "non-finite color in material {name}"
        );
        ensure!(
            mat.metal.is_finite() && (0.0..=1.0).contains(&mat.metal),
            "invalid metal in {name}"
        );
        ensure!(
            mat.rough.is_finite() && (0.0..=1.0).contains(&mat.rough),
            "invalid roughness in {name}"
        );
        if let Some(set) = &mat.texture_set {
            ensure!(
                recipe.texture_sets.contains_key(set),
                "material '{name}' references unknown texture_set '{set}'"
            );
        }
        if let Some(ch) = mat.dye_channel {
            ensure!(
                ch < 3,
                "material '{name}' dye_channel must be 0..=2, got {ch}"
            );
        }
        if let Some(em) = &mat.emissive {
            ensure!(
                em.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                "invalid emissive in {name}"
            );
        }
        if let Some(strength) = mat.emissive_strength {
            ensure!(
                strength.is_finite() && (0.0..=50.0).contains(&strength),
                "invalid emissive_strength in {name}"
            );
        }
    }
    for (name, set) in &recipe.texture_sets {
        validate_slug(name, "texture_set id")?;
        ensure!(
            !set.pattern.is_empty(),
            "texture_set '{name}' needs a pattern"
        );
        ensure!(
            (16..=2048).contains(&set.size),
            "texture_set '{name}' size out of range"
        );
        ensure!(
            set.repeat.iter().all(|v| v.is_finite() && *v > 0.0),
            "texture_set '{name}' repeat must be positive"
        );
    }
    let mut ids = BTreeSet::new();
    let mut plate_sections = BTreeSet::new();
    for comp in &recipe.components {
        validate_slug(&comp.id, "component id")?;
        ensure!(
            ids.insert(comp.id.clone()),
            "duplicate component id '{}'",
            comp.id
        );
        ensure!(
            recipe.materials.contains_key(&comp.material),
            "component '{}' references unknown material '{}'",
            comp.id,
            comp.material
        );
        crate::rigid_armor::validate_stiffness(recipe, comp)?;
        if let Some(mirror) = &comp.mirror {
            ensure!(
                mirror.axis == "x",
                "unsupported mirror axis '{}'",
                mirror.axis
            );
            validate_slug(&mirror.as_id, "mirror component id")?;
            ensure!(
                mirror.as_id != comp.id,
                "mirror as_id must differ from component id"
            );
            ensure!(
                ids.insert(mirror.as_id.clone()),
                "duplicate/generated component id '{}'",
                mirror.as_id
            );
        }
        if let Some(anchor) = &comp.anchor {
            ensure!(
                !anchor.kind.is_empty(),
                "anchor type required on '{}'",
                comp.id
            );
            if anchor.kind == "anatomical_joint" {
                ensure!(
                    anchor.joint.is_some(),
                    "anatomical_joint anchor needs joint on '{}'",
                    comp.id
                );
            }
        }
        for dec in &comp.decorations {
            if let Some(mat) = &dec.material {
                ensure!(
                    recipe.materials.contains_key(mat),
                    "decoration on '{}' references unknown material '{}'",
                    comp.id,
                    mat
                );
            }
        }
        if let GeometrySpec::SurfaceConformingStrip(strip) = &comp.geometry {
            ensure!(
                strip.landmarks.len() >= 2,
                "component '{}' surface_conforming_strip needs at least two landmarks",
                comp.id
            );
            ensure!(
                strip.landmarks.iter().all(|s| !s.trim().is_empty()),
                "component '{}' surface_conforming_strip landmarks must be non-empty",
                comp.id
            );
            ensure!(
                strip.width_mm.is_finite() && strip.width_mm > 0.0,
                "component '{}' surface_conforming_strip width_mm must be > 0",
                comp.id
            );
            ensure!(
                strip.clearance_mm.is_finite() && strip.clearance_mm >= 0.0,
                "component '{}' surface_conforming_strip clearance_mm must be >= 0",
                comp.id
            );
            ensure!(
                strip.thickness_mm.is_finite() && strip.thickness_mm >= 0.0,
                "component '{}' surface_conforming_strip thickness_mm must be >= 0",
                comp.id
            );
            ensure!(
                (2..=256).contains(&strip.columns) && (2..=512).contains(&strip.rows),
                "component '{}' surface_conforming_strip columns/rows out of range",
                comp.id
            );
            ensure!(
                strip.target.is_empty() || strip.target == "evaluated_body",
                "component '{}' surface_conforming_strip target '{}' is unsupported",
                comp.id,
                strip.target
            );
            ensure!(
                comp.frame.is_none()
                    && comp.transform.translation == [0.0; 3]
                    && comp.transform.rotation_euler_deg == [0.0; 3]
                    && comp.transform.scale == [1.0; 3],
                "component '{}' surface_conforming_strip is constructed in body space; use identity transform and no frame",
                comp.id
            );
            ensure!(
                comp.decorations.is_empty(),
                "component '{}' surface_conforming_strip does not yet support decorations; use separate components",
                comp.id
            );
            if strip.inherit_skin_weights {
                if let Some(rig) = &comp.rig {
                    ensure!(
                        rig.mode == "inherited_body_weights",
                        "component '{}' surface_conforming_strip inherit_skin_weights requires rig.mode 'inherited_body_weights' or omitted rig",
                        comp.id
                    );
                }
            } else if let Some(rig) = &comp.rig {
                ensure!(
                    rig.mode != "inherited_body_weights",
                    "component '{}' rig.mode 'inherited_body_weights' requires a surface_conforming_strip with inherit_skin_weights",
                    comp.id
                );
            }
        } else if matches!(
            &comp.geometry,
            GeometrySpec::TailoredTorso(_)
                | GeometrySpec::TailoredLower(_)
                | GeometrySpec::TailoredArm(_)
        ) {
            ensure!(
                comp.frame.is_none()
                    && comp.mirror.is_none()
                    && comp.transform.translation == [0.0; 3]
                    && comp.transform.rotation_euler_deg == [0.0; 3]
                    && comp.transform.scale == [1.0; 3]
                    && comp.decorations.is_empty()
                    && comp.deformations.is_empty()
                    && comp.fitting.is_none(),
                "tailored geometry controls its own body-space fit; use separate trim components"
            );
            let mode = comp.rig.as_ref().map(|r| r.mode.as_str());
            if let GeometrySpec::TailoredLower(spec) = &comp.geometry {
                spec.validate()?;
                ensure!(
                    mode.is_none() || mode == Some("inherited_body_weights"),
                    "tailored_lower requires inherited_body_weights"
                );
            }
            if let GeometrySpec::TailoredArm(spec) = &comp.geometry {
                spec.validate()?;
                ensure!(
                    mode.is_none() || mode == Some("inherited_body_weights"),
                    "tailored_arm requires inherited_body_weights"
                );
            }
            if let GeometrySpec::TailoredTorso(spec) = &comp.geometry {
                spec.validate()?;
                ensure!(
                    if spec.plate_section.is_some() {
                        mode == Some("articulated_rigid")
                    } else if spec.layer.rigid() {
                        mode == Some("rigid_single_joint")
                    } else {
                        mode.is_none() || mode == Some("inherited_body_weights")
                    },
                    "tailored_torso requires inherited_body_weights for cloth, rigid_single_joint for whole plate, articulated_rigid for plate sections"
                );
                if comp.enabled && spec.layer.rigid() {
                    ensure!(
                        plate_sections.insert(spec.plate_section)
                            && (plate_sections.len() == 1 || !plate_sections.contains(&None)),
                        "duplicate or conflicting plate sections"
                    );
                }
            }
        } else if let GeometrySpec::FittedPlate(spec) = &comp.geometry {
            crate::rigid_armor::validate_component(comp, spec)?;
        } else if let Some(rig) = &comp.rig {
            ensure!(
                rig.mode != "inherited_body_weights",
                "component '{}' rig.mode 'inherited_body_weights' requires a surface strip or tailored garment",
                comp.id
            );
        }
        if let Some(fitting) = &comp.fitting {
            ensure!(
                matches!(
                    fitting.mode.as_str(),
                    "off" | "detect" | "conform_clearance"
                ),
                "component '{}' has unsupported fitting mode '{}'",
                comp.id,
                fitting.mode
            );
            if let Some(c) = fitting.clearance_mm {
                ensure!(
                    c.is_finite() && c >= 0.0,
                    "component '{}' fitting clearance_mm must be finite and >= 0",
                    comp.id
                );
            }
            if let Some(iters) = fitting.max_iterations {
                ensure!(
                    (1..=64).contains(&iters),
                    "component '{}' fitting max_iterations must be 1..=64",
                    comp.id
                );
            }
            if let Some(smooth) = fitting.smoothing_iterations {
                ensure!(
                    smooth <= 16,
                    "component '{}' fitting smoothing_iterations must be 0..=16",
                    comp.id
                );
            }
        }
        if let Some(rig) = &comp.rig {
            ensure!(
                matches!(
                    rig.mode.as_str(),
                    "rigid_single_joint"
                        | "articulated_rigid"
                        | "flexible_weighted"
                        | "auxiliary_chain"
                        | "inherited_body_weights"
                ),
                "component '{}' has unsupported rig mode '{}'",
                comp.id,
                rig.mode
            );
        }
    }
    if let Some(rig) = &recipe.equipment_rig {
        ensure!(
            rig.schema_version == 1,
            "equipment_rig schema_version must be 1"
        );
        ensure!(
            rig.contract == "las_equipment_rig_v1",
            "equipment_rig contract must be las_equipment_rig_v1"
        );
        ensure!(
            rig.base_rig == "LAS Humanoid v1",
            "equipment_rig base_rig must be LAS Humanoid v1"
        );
    }
    Ok(())
}

fn substitute(value: &mut Value, context: &BTreeMap<String, Value>) -> Result<()> {
    match value {
        Value::String(s) => {
            if let Some(name) = s.strip_prefix('$') {
                let val = context
                    .get(name)
                    .with_context(|| format!("unknown recipe parameter '${name}'"))?
                    .clone();
                *value = val;
            }
        }
        Value::Array(items) => {
            for item in items {
                substitute(item, context)?;
            }
        }
        Value::Object(map) => {
            for (_, item) in map.iter_mut() {
                substitute(item, context)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Resolve `$parameter` placeholders, deserialize the typed recipe and return
/// both the resolved value and the original document shape for storage.
pub fn resolve_recipe_value(raw: &Value) -> Result<(ResolvedRecipe, Value)> {
    ensure!(raw.is_object(), "recipe must be a JSON object");
    let schema = raw
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    ensure!(
        schema == RECIPE_SCHEMA_VERSION as u64,
        "unsupported recipe schema_version {schema}"
    );
    let mut context = BTreeMap::<String, Value>::new();
    if let Some(params) = raw.get("parameters") {
        let params = params
            .as_object()
            .context("recipe.parameters must be an object")?;
        for (name, def) in params {
            let default = def
                .get("default")
                .with_context(|| format!("parameter '{name}' has no default"))?
                .clone();
            context.insert(name.clone(), default);
        }
    }
    if let Some(values) = raw.get("parameter_values") {
        let values = values
            .as_object()
            .context("recipe.parameter_values must be an object")?;
        for (name, value) in values {
            ensure!(
                context.contains_key(name),
                "unknown parameter override '{name}'"
            );
            context.insert(name.clone(), value.clone());
        }
    }
    let mut resolved = raw.clone();
    for section in ["materials", "texture_sets", "components", "metadata"] {
        if let Some(value) = resolved.get_mut(section) {
            substitute(value, &context)?;
        }
    }
    if let Some(d) = crate::prop_schema::diagnose(&resolved, false).first() {
        anyhow::bail!("{}: {}", d.path.as_deref().unwrap_or("$"), d.message);
    }
    let mut recipe: ResolvedRecipe =
        serde_json::from_value(resolved.clone()).context("parse resolved recipe")?;
    crate::rigid_armor::expand_mirrors(&mut recipe);
    validate_recipe(&recipe)?;
    Ok((recipe, resolved))
}

pub struct BuiltinTemplate {
    pub filename: &'static str,
    pub json: &'static str,
}

pub const BUILTIN_TEMPLATES: &[BuiltinTemplate] = &[
    BuiltinTemplate {
        filename: "dress_kirtle.json",
        json: include_str!("../templates/dress_kirtle.json"),
    },
    BuiltinTemplate {
        filename: "dress_dark_elf.json",
        json: include_str!("../templates/dress_dark_elf.json"),
    },
    BuiltinTemplate {
        filename: "armor_steel.json",
        json: include_str!("../templates/armor_steel.json"),
    },
    BuiltinTemplate {
        filename: "armor_gothic.json",
        json: include_str!("../templates/armor_gothic.json"),
    },
    BuiltinTemplate {
        filename: "dress_invoker_court.json",
        json: include_str!("../templates/dress_invoker_court.json"),
    },
    BuiltinTemplate {
        filename: "armor_plate_full.json",
        json: include_str!("../templates/armor_plate_full.json"),
    },
];

pub fn builtin_template_values() -> Result<Vec<(String, Value)>> {
    let mut out = Vec::new();
    for item in BUILTIN_TEMPLATES {
        let value: Value = serde_json::from_str(item.json)
            .with_context(|| format!("parse builtin template {}", item.filename))?;
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .with_context(|| format!("builtin template {} missing id", item.filename))?
            .to_string();
        out.push((id, value));
    }
    Ok(out)
}

pub fn get_builtin_template(id: &str) -> Result<Value> {
    builtin_templates()?
        .into_iter()
        .find(|(template_id, _)| template_id == id)
        .map(|(_, value)| value)
        .with_context(|| format!("unknown asset generator template '{id}'"))
}

pub fn builtin_templates() -> Result<Vec<(String, Value)>> {
    builtin_template_values()
}

/// Merge parameter overrides into the raw recipe document without losing
/// parameter definitions or component data.
pub fn merge_parameter_values(
    mut raw: Value,
    overrides: &BTreeMap<String, Value>,
) -> Result<Value> {
    if overrides.is_empty() {
        return Ok(raw);
    }
    let params = raw
        .get("parameters")
        .and_then(Value::as_object)
        .context("recipe has no parameters object")?;
    for name in overrides.keys() {
        ensure!(params.contains_key(name), "unknown parameter '{name}'");
    }
    let obj = raw.as_object_mut().context("recipe must be an object")?;
    let values = obj
        .entry("parameter_values".to_string())
        .or_insert_with(|| Value::Object(Default::default()));
    let values = values
        .as_object_mut()
        .context("parameter_values must be an object")?;
    for (k, v) in overrides {
        values.insert(k.clone(), v.clone());
    }
    Ok(raw)
}

pub fn template_summary(value: &Value) -> Value {
    let mut params = Vec::new();
    if let Some(map) = value.get("parameters").and_then(Value::as_object) {
        for (name, def) in map {
            let mut item = def.clone();
            if let Some(obj) = item.as_object_mut() {
                obj.insert("id".to_string(), Value::String(name.clone()));
            }
            params.push(item);
        }
    }
    serde_json::json!({
        "id": value.get("id").cloned().unwrap_or(Value::Null),
        "name": value.get("name").cloned().unwrap_or(Value::Null),
        "category": value.get("category").cloned().unwrap_or(Value::Null),
        "revision": value.get("revision").cloned().unwrap_or(Value::Null),
        "description": value.get("description").cloned().unwrap_or(Value::Null),
        "components": value.get("components").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
        "materials": value.get("materials").and_then(Value::as_object).map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
        "parameters": params,
        "status": "experimental",
    })
}

pub fn validate_recipe_json_shape(raw: &Value) -> Result<()> {
    let _ = resolve_recipe_value(raw)?;
    Ok(())
}

fn lod_array(values: Vec<f64>, factor: f64) -> Vec<f64> {
    if values.len() <= 2 {
        return values;
    }
    let keep = ((values.len() as f64 * factor).round() as usize).clamp(2, values.len());
    let mut out = Vec::with_capacity(keep);
    for i in 0..keep {
        let idx = if keep == 1 {
            0
        } else {
            ((i as f64) * (values.len() - 1) as f64 / (keep - 1) as f64).round() as usize
        };
        out.push(values[idx.min(values.len() - 1)]);
    }
    out
}

fn apply_lod_to_value(value: &mut Value, factor: f64, omit_details: bool) {
    match value {
        Value::Object(map) => {
            for key in ["sides", "levels", "columns", "rows", "seg", "rings"] {
                if let Some(v) = map.get(key).and_then(Value::as_u64) {
                    let min = match key {
                        "sides" | "columns" => 8u64,
                        "levels" | "rows" => 4u64,
                        "seg" => 6u64,
                        "rings" => 4u64,
                        _ => 4u64,
                    };
                    // Never raise counts already below the garment minimums.
                    let scaled = ((v as f64 * factor).round() as u64).max(min.min(v));
                    map.insert(key.to_string(), json!(scaled));
                }
            }
            for key in ["rows_t", "u_samples", "v_samples"] {
                if let Some(Value::Array(arr)) = map.get(key) {
                    let vals: Vec<f64> = arr.iter().filter_map(Value::as_f64).collect();
                    if vals.len() == arr.len() {
                        let scaled = lod_array(vals, factor);
                        map.insert(key.to_string(), json!(scaled));
                    }
                }
            }
            if omit_details {
                if let Some(Value::Array(decs)) = map.get("decorations") {
                    let kept: Vec<Value> = decs
                        .iter()
                        .filter(|d| {
                            let ty = d
                                .get("geometry")
                                .and_then(|g| g.get("type"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            // Rivet clusters and tiny decorative spheres are omitted
                            // on reduced variants; silhouette-bearing sweeps/boxes stay.
                            ty != "surface_rivets" && ty != "sphere"
                        })
                        .cloned()
                        .collect();
                    map.insert("decorations".to_string(), json!(kept));
                }
                if let Some(Value::Object(ts)) = map.get_mut("texture_sets") {
                    for (_, def) in ts.iter_mut() {
                        if let Some(obj) = def.as_object_mut() {
                            if let Some(Value::Number(n)) = obj.get("size") {
                                let scaled = ((n.as_u64().unwrap_or(128) as f64 * factor).round()
                                    as u64)
                                    .max(32);
                                obj.insert("size".to_string(), json!(scaled));
                            }
                        }
                    }
                }
            }
            for (_, child) in map.iter_mut() {
                apply_lod_to_value(child, factor, omit_details);
            }
        }
        Value::Array(arr) => {
            for child in arr.iter_mut() {
                apply_lod_to_value(child, factor, omit_details);
            }
        }
        _ => {}
    }
}

/// Derive a direct procedural LOD recipe by reducing parametric tessellation
/// controls rather than destructively decimating generated triangles. Tiny
/// rivet/sphere ornaments can be omitted while silhouette-bearing trims remain.
pub fn derive_lod_recipe(raw: &Value, factor: f64, omit_details: bool) -> Result<Value> {
    ensure!(raw.is_object(), "recipe must be a JSON object");
    ensure!(
        factor.is_finite() && factor > 0.05 && factor <= 1.0,
        "LOD factor must be in (0.05, 1.0]"
    );
    let mut out = raw.clone();
    let id = out
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("recipe")
        .to_string();
    let base_id = id.strip_suffix(".lod").unwrap_or(&id).to_string();
    let lod_suffix = format!("lod{}", (factor * 100.0).round() as u32);
    let obj = out.as_object_mut().unwrap();
    obj.insert("id".into(), json!(format!("{base_id}.{lod_suffix}")));
    if let Some(name) = obj.get("name").and_then(Value::as_str) {
        obj.insert("name".into(), json!(format!("{name} — {lod_suffix}")));
    }
    apply_lod_to_value(&mut out, factor, omit_details);
    if let Some(meta) = out.get_mut("metadata").and_then(Value::as_object_mut) {
        meta.insert(
            "lod".into(),
            json!({
                "derived_directly_from_recipe": base_id,
                "factor": factor,
                "omit_small_details": omit_details,
                "method": "direct parametric tessellation reduction (no destructive decimation)",
            }),
        );
    }
    resolve_recipe_value(&out).context("derived LOD recipe must validate")?;
    Ok(out)
}
