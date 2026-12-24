//! Machine-readable recipe schema and shared schema vocabulary.
//!
//! This is a JSON Schema (draft 2020-12) description of the versioned recipe
//! document accepted by the native executor. It is deliberately separate from
//! the build-time typed structs so external editors/agents can discover
//! required fields, primitive tags, supported alternatives and limits without
//! parsing Rust source.
use crate::recipe::{GENERATOR_VERSION, RECIPE_SCHEMA_VERSION};
use serde_json::{Value, json};

pub const RECIPE_SCHEMA_ID: &str =
    "https://lantern-and-steel.local/schemas/assetgen-recipe-v1.json";
pub const MAX_RECIPE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_COMPONENTS: usize = 256;
pub const MAX_PREVIEW_TRIANGLES: usize = 400_000;

pub const TOP_LEVEL_KEYS: &[&str] = &[
    "schema_version",
    "id",
    "name",
    "category",
    "revision",
    "description",
    "measurements",
    "parameters",
    "parameter_values",
    "materials",
    "texture_sets",
    "components",
    "equipment_rig",
    "budget",
    "metadata",
];
pub const PARAMETER_KEYS: &[&str] = &[
    "label",
    "type",
    "description",
    "unit",
    "min",
    "max",
    "step",
    "default",
];
pub const PARAMETER_TYPES: &[&str] = &["number", "integer", "color"];
pub const MATERIAL_KEYS: &[&str] = &[
    "color",
    "metal",
    "rough",
    "coat",
    "double_sided",
    "texture_set",
    "emissive",
    "emissive_strength",
    "dye_channel",
    "stiffness",
];
pub const COMPONENT_KEYS: &[&str] = &[
    "id",
    "enabled",
    "material",
    "anchor",
    "transform",
    "frame",
    "mirror",
    "geometry",
    "decorations",
    "deformations",
    "rig",
    "fitting",
    "uv",
    "crease_angle_deg",
    "metadata",
    "tags",
];
pub const ANCHOR_KEYS: &[&str] = &[
    "type",
    "joint",
    "region",
    "side",
    "notes",
    "interface_ids",
    "layer",
    "deform_mode",
];
pub const ANCHOR_TYPES: &[&str] = &["anatomical_joint", "anatomical_region"];
pub const TRANSFORM_KEYS: &[&str] = &["translation", "rotation_euler_deg", "scale"];
pub const FRAME_KEYS: &[&str] = &[
    "source",
    "proximal",
    "distal",
    "out_vec",
    "origin_shift",
    "ez_shift",
    "origin_socket",
];
pub const FRAME_SOURCES: &[&str] = &["limb_frame"];
pub const MIRROR_KEYS: &[&str] = &["axis", "as_id"];
pub const MIRROR_AXES: &[&str] = &["x"];
pub const DECORATION_KEYS: &[&str] = &["id", "material", "geometry"];
pub const GEOMETRY_TYPES: &[&str] = &[
    "loft",
    "shell",
    "sweep",
    "sphere",
    "box",
    "coons",
    "rail_panel",
    "surface_conforming_strip",
    "tailored_torso",
    "tailored_lower",
    "tailored_arm",
    "lathe",
    "extrude",
    "chamfer_box",
    "fitted_plate",
];
pub const DECORATION_TYPES: &[&str] = &[
    "sweep",
    "sphere",
    "box",
    "surface_rivets",
    "lathe",
    "extrude",
    "chamfer_box",
];
pub const LOFT_KEYS: &[&str] = &[
    "type",
    "sides",
    "levels",
    "sections",
    "top",
    "bottom",
    "folds",
    "bumps",
    "top_lip",
    "bottom_lip",
    "caps",
    "start_deg",
    "rows_t",
];
pub const SHELL_KEYS: &[&str] = &[
    "type",
    "sides",
    "levels",
    "sections",
    "top",
    "bottom",
    "folds",
    "bumps",
    "thickness",
    "roll",
    "angle_start",
    "angle_span",
    "closed",
    "top_cap",
    "rows_t",
];
pub const SWEEP_KEYS: &[&str] = &["type", "radius", "sides", "path"];
pub const SPHERE_KEYS: &[&str] = &["type", "radius", "seg", "rings", "position"];
pub const BOX_KEYS: &[&str] = &["type", "size", "pos", "rot"];
pub const RIVETS_KEYS: &[&str] = &[
    "type", "surface", "cols", "t_values", "offset", "radius", "seg", "rings",
];
pub const SECTION_SOURCE_OPS: &[&str] = &["torso_enclosing", "torso_shell", "limb_shell"];
pub const TORSO_ENCLOSING_KEYS: &[&str] = &[
    "op",
    "ys",
    "margin",
    "power",
    "band",
    "xlim",
    "extra_margin_above_y",
    "extra_margin",
    "prepend",
    "append",
];
pub const TORSO_SHELL_KEYS: &[&str] = &[
    "op",
    "ys",
    "ease",
    "waist_ease",
    "waist_y_min",
    "waist_y_max",
    "upper_y_min",
    "upper_rx_ease_scale",
    "upper_front_ease_scale",
    "upper_back_ease_scale",
    "power_bias",
    "angular",
    "angular_y_min",
    "angular_y_max",
    "power_min",
    "power_max",
    "first_y_add",
    "extra_rows",
    "widen_y_min",
    "widen_add",
    "back_adjust",
];
pub const LIMB_SHELL_KEYS: &[&str] = &[
    "op",
    "limb",
    "t_min",
    "t_max",
    "ease",
    "front_ease",
    "back_ease",
];
pub const EXTRA_ROW_KEYS: &[&str] = &[
    "y",
    "rx_delta",
    "front_delta",
    "back_delta",
    "cz_delta",
    "from_last",
];
pub const BACK_ADJUST_KEYS: &[&str] = &[
    "y_min",
    "upper_rx_add",
    "upper_front_add",
    "upper_back_add",
    "lower_rx_add",
    "lower_front_add",
    "lower_back_add",
];
pub const PATH_SOURCES: &[&str] = &[
    "loft_meridian",
    "loft_boundary",
    "loft_iso",
    "shell_border",
    "shell_bridge",
];
pub const LOFT_MERIDIAN_KEYS: &[&str] = &[
    "kind",
    "surface",
    "deg",
    "y_start",
    "y_end",
    "clamp_top_margin",
    "offset",
    "samples",
    "min_step",
];
pub const LOFT_BOUNDARY_KEYS: &[&str] = &[
    "kind",
    "surface",
    "edge",
    "lift",
    "offset",
    "samples",
    "deg_start",
    "deg_end",
];
pub const LOFT_ISO_KEYS: &[&str] = &[
    "kind",
    "surface",
    "y",
    "offset",
    "samples",
    "deg_start",
    "deg_end",
];
pub const SHELL_BORDER_KEYS: &[&str] = &[
    "kind",
    "surface",
    "t",
    "offset",
    "samples",
    "col_start",
    "col_end",
    "closed",
];
pub const SHELL_BRIDGE_KEYS: &[&str] = &[
    "kind",
    "front_surface",
    "back_surface",
    "y",
    "front_col",
    "back_col",
    "front_offset",
    "back_offset",
    "mid_x_add",
];

pub const COONS_KEYS: &[&str] = &[
    "type",
    "bottom",
    "top",
    "left",
    "right",
    "columns",
    "rows",
    "u_samples",
    "v_samples",
    "thickness",
    "offset",
];
pub const RAIL_PANEL_KEYS: &[&str] = &[
    "type",
    "left_edge",
    "right_edge",
    "columns",
    "rows",
    "u_samples",
    "v_samples",
    "thickness",
    "offset",
    "center_bulge",
];
pub const SURFACE_CONFORMING_STRIP_KEYS: &[&str] = &[
    "type",
    "target",
    "landmarks",
    "width_mm",
    "clearance_mm",
    "thickness_mm",
    "columns",
    "rows",
    "inherit_skin_weights",
];
pub const FITTING_KEYS: &[&str] = &[
    "mode",
    "clearance_mm",
    "max_iterations",
    "smoothing_iterations",
];
pub const FITTING_MODES: &[&str] = &["off", "detect", "conform_clearance"];
pub const DEFORMATION_KEYS: &[&str] = &[
    "op",
    "center",
    "radius",
    "height",
    "direction",
    "start",
    "end",
    "depth",
    "y_min",
    "y_max",
    "frequency",
    "amplitude",
    "phase_deg",
    "drop",
];
pub const COMPONENT_RIG_KEYS: &[&str] = &[
    "mode",
    "joint",
    "driving_joint",
    "pivot",
    "local_axes",
    "rotation_limits_deg",
    "deform_regions",
    "chains",
    "landmarks",
    "overlap_band_mm",
    "parent_component",
    "notes",
];
pub const RIG_MODES: &[&str] = &[
    "rigid_single_joint",
    "articulated_rigid",
    "flexible_weighted",
    "auxiliary_chain",
    "inherited_body_weights",
];
pub const EQUIPMENT_RIG_KEYS: &[&str] = &[
    "schema_version",
    "contract",
    "base_rig",
    "auxiliary_chains",
    "attachment_sockets",
    "notes",
];
pub const ATTACHMENT_SOCKET_KEYS: &[&str] = &["id", "joint", "socket", "notes"];
pub const AUX_CHAIN_KEYS: &[&str] = &[
    "id",
    "parent",
    "component",
    "spokes",
    "levels",
    "landmarks",
    "radius_scale",
    "notes",
];
pub const TEXTURE_SET_KEYS: &[&str] = &[
    "pattern",
    "size",
    "seed",
    "repeat",
    "base_color",
    "secondary_color",
    "accent_color",
    "roughness",
    "metallic",
    "relief",
    "tile_mm",
    "cells",
    "wear",
    "motif",
];
pub const TEXTURE_PATTERNS: &[&str] = &[
    "weave",
    "fabric_weave",
    "leather",
    "leather_grain",
    "steel",
    "blackened_steel",
    "mail",
    "chainmail",
    "botanical_embroidery",
    "botanical_border",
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
pub const DEFORM_REGION_KEYS: &[&str] = &[
    "joint", "chain", "y_min", "y_max", "x_min", "x_max", "weight", "region",
];

pub const POSITION_SOURCES: &[&str] = &["shell_point", "shell_point_at_y"];
pub const SHELL_POINT_KEYS: &[&str] = &["kind", "surface", "col", "t", "offset"];
pub const SHELL_POINT_AT_Y_KEYS: &[&str] = &["kind", "surface", "col", "y", "offset"];

fn num() -> Value {
    json!({"type": "number"})
}
fn string() -> Value {
    json!({"type": "string"})
}
fn boolean() -> Value {
    json!({"type": "boolean"})
}
fn number_array(len: usize) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": len, "maxItems": len})
}
fn number_array_var() -> Value {
    json!({"type": "array", "items": {"type": "number"}})
}
fn nullable(v: Value) -> Value {
    json!({"anyOf": [v, {"type": "null"}]})
}
fn slug_schema() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": 96, "pattern": "^[A-Za-z0-9._-]+$"})
}
fn row6() -> Value {
    number_array(6)
}
fn row5() -> Value {
    number_array(5)
}
fn row3() -> Value {
    number_array(3)
}
fn row2() -> Value {
    number_array(2)
}
fn rows6() -> Value {
    json!({"type": "array", "items": row6()})
}
fn vec3() -> Value {
    number_array(3)
}

fn param_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["label", "type"],
        "properties": {
            "label": {"type": "string", "minLength": 1},
            "type": {"type": "string", "enum": PARAMETER_TYPES},
            "description": {"type": "string"},
            "unit": {"type": ["string", "null"]},
            "min": nullable(num()),
            "max": nullable(num()),
            "step": nullable(num()),
            "default": {}
        }
    })
}

fn material_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["color"],
        "properties": {
            "color": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 3, "maxItems": 3},
            "metal": {"type": "number", "minimum": 0, "maximum": 1},
            "rough": {"type": "number", "minimum": 0, "maximum": 1},
            "coat": nullable(json!({"type": "number", "minimum": 0, "maximum": 1})),
            "double_sided": {"type": "boolean"},
            "texture_set": nullable(string()),
            "emissive": nullable(vec3()),
            "emissive_strength": nullable(num()),
            "dye_channel": nullable(json!({"type": "integer", "minimum": 0, "maximum": 2})),
            "stiffness": {"enum": ["rigid", "flexible"], "description": "A rigid material may only follow one joint. Declare metal mail flexible."}
        }
    })
}

fn texture_set_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["pattern"],
        "properties": {
            "pattern": {"type": "string", "enum": TEXTURE_PATTERNS},
            "size": {"type": "integer", "minimum": 16, "maximum": 2048},
            "seed": {"type": "integer", "minimum": 0},
            "repeat": row2(),
            "base_color": vec3(),
            "secondary_color": vec3(),
            "accent_color": vec3(),
            "roughness": nullable(num()),
            "metallic": nullable(num()),
            "relief": nullable(num())
        }
    })
}

fn coons_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "bottom", "top", "left", "right"],
        "properties": {
            "type": {"const": "coons"},
            "bottom": {"type": "array", "items": vec3(), "minItems": 2},
            "top": {"type": "array", "items": vec3(), "minItems": 2},
            "left": {"type": "array", "items": vec3(), "minItems": 2},
            "right": {"type": "array", "items": vec3(), "minItems": 2},
            "columns": {"type": "integer", "minimum": 2, "maximum": 512},
            "rows": {"type": "integer", "minimum": 2, "maximum": 512},
            "u_samples": number_array_var(),
            "v_samples": number_array_var(),
            "thickness": {"type": "number", "minimum": 0},
            "offset": num()
        }
    })
}

fn rail_panel_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "left_edge", "right_edge"],
        "properties": {
            "type": {"const": "rail_panel"},
            "left_edge": {"type": "array", "items": vec3(), "minItems": 2},
            "right_edge": {"type": "array", "items": vec3(), "minItems": 2},
            "columns": {"type": "integer", "minimum": 2, "maximum": 512},
            "rows": {"type": "integer", "minimum": 2, "maximum": 512},
            "u_samples": number_array_var(),
            "v_samples": number_array_var(),
            "thickness": {"type": "number", "minimum": 0},
            "offset": num(),
            "center_bulge": num()
        }
    })
}

fn surface_conforming_strip_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "landmarks", "width_mm"],
        "properties": {
            "type": {"const": "surface_conforming_strip"},
            "target": {"type": "string", "enum": ["evaluated_body"]},
            "landmarks": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 2},
            "width_mm": {"type": "number", "exclusiveMinimum": 0},
            "clearance_mm": {"type": "number", "minimum": 0},
            "thickness_mm": {"type": "number", "minimum": 0},
            "columns": {"type": "integer", "minimum": 2, "maximum": 256},
            "rows": {"type": "integer", "minimum": 2, "maximum": 512},
            "inherit_skin_weights": boolean()
        }
    })
}

fn fitting_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["mode"],
        "properties": {
            "mode": {"type": "string", "enum": FITTING_MODES},
            "clearance_mm": nullable(json!({"type": "number", "minimum": 0})),
            "max_iterations": nullable(json!({"type": "integer", "minimum": 1, "maximum": 64})),
            "smoothing_iterations": nullable(json!({"type": "integer", "minimum": 0, "maximum": 16}))
        }
    })
}

fn deformation_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op"],
        "properties": {
            "op": {"type": "string", "enum": ["bulge", "crease", "fold", "sag"]},
            "center": vec3(), "radius": num(), "height": num(), "direction": vec3(),
            "start": vec3(), "end": vec3(), "depth": num(),
            "y_min": num(), "y_max": num(), "frequency": num(), "amplitude": num(),
            "phase_deg": num(), "drop": vec3()
        }
    })
}

fn component_rig_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["mode"],
        "properties": {
            "mode": {"type": "string", "enum": RIG_MODES},
            "joint": nullable(string()),
            "driving_joint": nullable(string()),
            "pivot": nullable(vec3()),
            "local_axes": {"type": "array", "items": vec3(), "minItems": 3, "maxItems": 3},
            "rotation_limits_deg": row2(),
            "deform_regions": {"type": "array", "items": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "joint": nullable(string()), "chain": nullable(string()),
                    "y_min": nullable(num()), "y_max": nullable(num()),
                    "x_min": nullable(num()), "x_max": nullable(num()),
                    "weight": num(), "region": string()
                }
            }},
            "chains": {"type": "array", "items": string()},
            "landmarks": {"type": "array", "items": string()},
            "overlap_band_mm": nullable(num()),
            "parent_component": nullable(string()),
            "notes": string()
        }
    })
}

fn section_source_schema() -> Value {
    json!({
        "oneOf": [
            {"type": "array", "items": row6(), "minItems": 2},
            {"$ref": "#/$defs/section_fit"}
        ]
    })
}

fn section_fit_schema() -> Value {
    json!({
        "type": "object",
        "required": ["op"],
        "properties": {"op": {"type": "string", "enum": SECTION_SOURCE_OPS}},
        "oneOf": [
            {
                "properties": {
                    "op": {"const": "torso_enclosing"},
                    "ys": {"type": "array", "items": {"type": "number"}, "minItems": 1},
                    "margin": num(),
                    "power": {"type": "number", "exclusiveMinimum": 0.5},
                    "band": num(),
                    "xlim": num(),
                    "extra_margin_above_y": nullable(num()),
                    "extra_margin": num(),
                    "prepend": rows6(),
                    "append": rows6()
                },
                "additionalProperties": false,
                "required": ["op", "ys", "margin", "power"]
            },
            {
                "properties": {
                    "op": {"const": "torso_shell"},
                    "ys": {"type": "array", "items": {"type": "number"}, "minItems": 1},
                    "ease": num(),
                    "waist_ease": num(),
                    "waist_y_min": num(),
                    "waist_y_max": num(),
                    "upper_y_min": num(),
                    "upper_rx_ease_scale": num(),
                    "upper_front_ease_scale": num(),
                    "upper_back_ease_scale": num(),
                    "power_bias": num(),
                    "angular": num(),
                    "angular_y_min": num(),
                    "angular_y_max": num(),
                    "power_min": num(),
                    "power_max": num(),
                    "first_y_add": row3(),
                    "extra_rows": {"type": "array", "items": {"$ref": "#/$defs/extra_row"}},
                    "widen_y_min": num(),
                    "widen_add": row3(),
                    "back_adjust": nullable(json!({"$ref": "#/$defs/back_adjust"}))
                },
                "additionalProperties": false,
                "required": ["op", "ys", "ease", "waist_ease", "waist_y_min", "waist_y_max", "upper_y_min", "upper_rx_ease_scale", "upper_front_ease_scale", "upper_back_ease_scale", "power_bias", "angular", "angular_y_min", "angular_y_max", "power_min", "power_max"]
            },
            {
                "properties": {
                    "op": {"const": "limb_shell"},
                    "limb": string(),
                    "t_min": {"type": "number", "minimum": -0.5, "maximum": 1.5},
                    "t_max": {"type": "number", "minimum": 0, "maximum": 1.5},
                    "ease": num(),
                    "front_ease": num(),
                    "back_ease": num()
                },
                "additionalProperties": false,
                "required": ["op", "limb"]
            }
        ]
    })
}

fn path_source_schema() -> Value {
    json!({
        "oneOf": [
            {"type": "array", "items": vec3(), "minItems": 2, "maxItems": 256},
            {"$ref": "#/$defs/generated_path"}
        ]
    })
}

fn generated_path_schema() -> Value {
    json!({
        "type": "object",
        "required": ["kind"],
        "properties": {"kind": {"type": "string", "enum": PATH_SOURCES}},
        "oneOf": [
            {
                "properties": {
                    "kind": {"const": "loft_meridian"},
                    "surface": string(), "deg": num(), "y_start": num(), "y_end": num(),
                    "clamp_top_margin": nullable(num()), "offset": num(),
                    "samples": {"type": "integer", "minimum": 2}, "min_step": num()
                },
                "additionalProperties": false,
                "required": ["kind", "surface", "deg", "y_start", "y_end", "samples"]
            },
            {
                "properties": {
                    "kind": {"const": "loft_boundary"},
                    "surface": string(), "edge": {"type": "string", "enum": ["top", "bottom"]},
                    "lift": num(), "offset": num(),
                    "samples": {"type": "integer", "minimum": 2},
                    "deg_start": num(), "deg_end": num()
                },
                "additionalProperties": false,
                "required": ["kind", "surface", "edge", "samples", "deg_start", "deg_end"]
            },
            {
                "properties": {
                    "kind": {"const": "loft_iso"},
                    "surface": string(), "y": num(), "offset": num(),
                    "samples": {"type": "integer", "minimum": 2},
                    "deg_start": num(), "deg_end": num()
                },
                "additionalProperties": false,
                "required": ["kind", "surface", "y", "samples", "deg_start", "deg_end"]
            },
            {
                "properties": {
                    "kind": {"const": "shell_border"},
                    "surface": string(), "t": num(), "offset": num(),
                    "samples": {"type": "integer", "minimum": 2},
                    "col_start": num(), "col_end": num(), "closed": boolean()
                },
                "additionalProperties": false,
                "required": ["kind", "surface", "t", "samples"]
            },
            {
                "properties": {
                    "kind": {"const": "shell_bridge"},
                    "front_surface": string(), "back_surface": string(), "y": num(),
                    "front_col": num(), "back_col": num(),
                    "front_offset": num(), "back_offset": num(), "mid_x_add": num()
                },
                "additionalProperties": false,
                "required": ["kind", "front_surface", "back_surface", "y", "front_col", "back_col"]
            }
        ]
    })
}

fn sphere_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "radius", "position"],
        "properties": {
            "type": {"const": "sphere"},
            "radius": {"type": "number", "exclusiveMinimum": 0},
            "seg": {"type": "integer", "minimum": 3, "maximum": 256},
            "rings": {"type": "integer", "minimum": 2, "maximum": 256},
            "position": {
                "oneOf": [
                    vec3(),
                    {"$ref": "#/$defs/generated_position"}
                ]
            }
        }
    })
}

fn sweep_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "radius", "path"],
        "properties": {
            "type": {"const": "sweep"},
            "radius": {"type": "number", "exclusiveMinimum": 0},
            "sides": {"type": "integer", "minimum": 3, "maximum": 256},
            "path": {"$ref": "#/$defs/path_source"}
        }
    })
}

fn box_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "size", "pos"],
        "properties": {
            "type": {"const": "box"},
            "size": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 3, "maxItems": 3},
            "pos": vec3(),
            "rot": nullable(vec3())
        }
    })
}

fn loft_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "sections"],
        "properties": {
            "type": {"const": "loft"},
            "sides": {"type": "integer", "minimum": 3, "maximum": 512},
            "levels": {"type": "integer", "minimum": 2, "maximum": 512},
            "sections": {"$ref": "#/$defs/section_source"},
            "top": {"type": "array", "items": row2()},
            "bottom": {"type": "array", "items": row2()},
            "folds": {"type": "array", "items": row6()},
            "bumps": {"type": "array", "items": row5()},
            "top_lip": row2(),
            "bottom_lip": row2(),
            "caps": boolean(),
            "start_deg": num(),
            "rows_t": nullable(number_array_var())
        }
    })
}

fn shell_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "sections", "thickness"],
        "properties": {
            "type": {"const": "shell"},
            "sides": {"type": "integer", "minimum": 3, "maximum": 512},
            "levels": {"type": "integer", "minimum": 3, "maximum": 512},
            "sections": {"$ref": "#/$defs/section_source"},
            "top": {"type": "array", "items": row2()},
            "bottom": {"type": "array", "items": row2()},
            "folds": {"type": "array", "items": row6()},
            "bumps": {"type": "array", "items": row5()},
            "thickness": {"type": "number", "exclusiveMinimum": 0, "maximum": 100},
            "roll": {"type": "number", "exclusiveMinimum": 0, "maximum": 50},
            "angle_start": num(),
            "angle_span": {"type": "number", "exclusiveMinimum": 0, "maximum": 360},
            "closed": nullable(boolean()),
            "top_cap": boolean(),
            "rows_t": nullable(number_array_var())
        }
    })
}

fn rivets_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "surface", "cols", "t_values", "radius"],
        "properties": {
            "type": {"const": "surface_rivets"},
            "surface": string(),
            "cols": {"type": "array", "items": {"type": "number"}, "minItems": 1},
            "t_values": {"type": "array", "items": {"type": "number"}, "minItems": 1},
            "offset": num(),
            "radius": {"type": "number", "exclusiveMinimum": 0},
            "seg": {"type": "integer", "minimum": 3, "maximum": 256},
            "rings": {"type": "integer", "minimum": 2, "maximum": 256}
        }
    })
}

pub fn recipe_schema_json() -> Value {
    let mut schema = base_recipe_schema();
    let defs = &mut schema["$defs"];
    for (name, def) in crate::prop_schema::geometry_defs() {
        let reference = json!({"$ref": format!("#/$defs/{name}")});
        for group in ["geometry", "decoration_geometry"] {
            if let Some(options) = defs[group]["oneOf"].as_array_mut() {
                options.push(reference.clone());
            }
        }
        defs[name] = def;
    }
    for (name, def) in crate::prop_schema::texture_properties() {
        defs["texture_set"]["properties"][name] = def;
    }
    defs["component"]["properties"]["uv"] = crate::prop_schema::uv_schema();
    defs["component"]["properties"]["crease_angle_deg"] = crate::prop_schema::crease_schema();
    schema["properties"]["budget"] = crate::prop_schema::budget_schema();
    schema
}

fn base_recipe_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": RECIPE_SCHEMA_ID,
        "title": "Lantern and Steel Asset Generator recipe schema v1",
        "description": "Deterministic parametric equipment recipe document accepted by las-assetgen. Coordinates in mm, +Y up, +Z front, +X anatomical left; exports convert to metres.",
        "x-schema-version": RECIPE_SCHEMA_VERSION,
        "x-generator-version": GENERATOR_VERSION,
        "x-limits": {
            "max_recipe_bytes": MAX_RECIPE_BYTES,
            "max_components": MAX_COMPONENTS,
            "max_preview_triangles": MAX_PREVIEW_TRIANGLES
        },
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "id", "materials", "components"],
        "properties": {
            "schema_version": {"const": 1},
            "id": slug_schema(),
            "name": string(),
            "category": string(),
            "revision": {"type": "integer", "minimum": 0},
            "description": string(),
            "measurements": {"type": "string"},
            "parameters": {
                "type": "object",
                "propertyNames": slug_schema(),
                "additionalProperties": {"$ref": "#/$defs/parameter"}
            },
            "parameter_values": {"type": "object"},
            "materials": {
                "type": "object",
                "minProperties": 1,
                "propertyNames": slug_schema(),
                "additionalProperties": {"$ref": "#/$defs/material"}
            },
            "texture_sets": {
                "type": "object",
                "propertyNames": slug_schema(),
                "additionalProperties": {"$ref": "#/$defs/texture_set"}
            },
            "equipment_rig": {"$ref": "#/$defs/equipment_rig"},
            "components": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_COMPONENTS,
                "items": {"$ref": "#/$defs/component"}
            },
            "metadata": {}
        },
        "$defs": {
            "parameter": param_schema(),
            "material": material_schema(),
            "component": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id", "material", "geometry"],
                "properties": {
                    "id": slug_schema(),
                    "enabled": boolean(),
                    "material": slug_schema(),
                    "anchor": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["type"],
                        "properties": {
                            "type": {"type": "string", "enum": ANCHOR_TYPES},
                            "joint": string(),
                            "region": string(),
                            "side": string(),
                            "notes": string(),
                            "interface_ids": {"type": "array", "items": string()},
                            "layer": string(),
                            "deform_mode": string()
                        }
                    },
                    "transform": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "translation": vec3(),
                            "rotation_euler_deg": vec3(),
                            "scale": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 3, "maxItems": 3}
                        }
                    },
                    "frame": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["source", "proximal", "distal", "out_vec"],
                        "properties": {
                            "source": {"type": "string", "enum": FRAME_SOURCES},
                            "proximal": string(),
                            "distal": string(),
                            "out_vec": vec3(),
                            "origin_shift": num(),
                            "ez_shift": num(),
                            "origin_socket": nullable(string())
                        }
                    },
                    "mirror": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["as_id"],
                        "properties": {
                            "axis": {"type": "string", "enum": MIRROR_AXES},
                            "as_id": slug_schema()
                        }
                    },
                    "geometry": {"$ref": "#/$defs/geometry"},
                    "deformations": {"type": "array", "items": {"$ref": "#/$defs/deformation"}},
                    "rig": {"$ref": "#/$defs/component_rig"},
                    "fitting": {"$ref": "#/$defs/fitting"},
                    "decorations": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["geometry"],
                            "properties": {
                                "id": nullable(string()),
                                "material": nullable(string()),
                                "geometry": {"$ref": "#/$defs/decoration_geometry"}
                            }
                        }
                    },
                    "metadata": {},
                    "tags": {"type": "array", "items": string()}
                }
            },
            "geometry": {
                "oneOf": [
                    {"$ref": "#/$defs/loft"},
                    {"$ref": "#/$defs/shell"},
                    {"$ref": "#/$defs/sweep"},
                    {"$ref": "#/$defs/sphere"},
                    {"$ref": "#/$defs/box"},
                    {"$ref": "#/$defs/coons"},
                    {"$ref": "#/$defs/rail_panel"},
                    {"$ref": "#/$defs/surface_conforming_strip"},
                    {"$ref": "#/$defs/tailored_torso"},
                    {"$ref": "#/$defs/tailored_lower"},
                    {"$ref": "#/$defs/tailored_arm"},
                    {"$ref": "#/$defs/fitted_plate"}
                ]
            },
            "decoration_geometry": {
                "oneOf": [
                    {"$ref": "#/$defs/sweep"},
                    {"$ref": "#/$defs/sphere"},
                    {"$ref": "#/$defs/box"},
                    {"$ref": "#/$defs/surface_rivets"}
                ]
            },
            "loft": loft_schema(),
            "shell": shell_schema(),
            "coons": coons_schema(),
            "rail_panel": rail_panel_schema(),
            "surface_conforming_strip": surface_conforming_strip_schema(),
            "fitted_plate": fitted_plate_schema(),
            "tailored_lower": {
                "type":"object", "additionalProperties":false,
                "required":["type","layer","clearance_mm","ease_mm","thickness_mm"],
                "properties":{
                    "type":{"const":"tailored_lower"},
                    "layer":{"enum":["trousers","boots"]},
                    "clearance_mm":{"type":"number","minimum":1,"maximum":10},
                    "thickness_mm":{"type":"number","minimum":0.1,"maximum":6},
                    "ease_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":0,"maximum":20},"description":"Bottom, middle and top"},
                    "motion_fit":{"$ref":"#/$defs/motion_fit"}
                }
            },
            "tailored_arm": {
                "type":"object", "additionalProperties":false,
                "required":["type","layer","span","clearance_mm","ease_mm","thickness_mm"],
                "description":"One open tube per arm, fitted to skin and to any sleeve beneath a bracer",
                "properties":{
                    "type":{"const":"tailored_arm"},
                    "layer":{"enum":["sleeve","bracer"]},
                    "span":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":0.15,"maximum":1.97},"description":"Upper and lower opening: 0 shoulder joint, 1 elbow, 2 wrist"},
                    "clearance_mm":{"type":"number","minimum":1,"maximum":10},
                    "thickness_mm":{"type":"number","minimum":0.1,"maximum":8},
                    "ease_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":0,"maximum":25},"description":"Upper opening, middle and lower opening"},
                    "motion_fit":{"$ref":"#/$defs/motion_fit"}
                }
            },
            "tailored_torso": {
                "type":"object", "additionalProperties":false,
                "required":["type","layer","clearance_mm","ease_mm","thickness_mm","strap_width_mm"],
                "properties":{
                    "type":{"const":"tailored_torso"},
                    "layer":{"enum":["linen","gambeson","mail","plate"]},
                    "plate_section":{"enum":["chest","abdomen"],"description":"Optional rigid segment on the plate layer, with articulated_rigid binding"},
                    "clearance_mm":{"type":"number","minimum":1,"maximum":15},
                    "thickness_mm":{"type":"number","minimum":0.1,"maximum":20},
                    "ease_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":0,"maximum":30},"description":"Hem, waist, bust"},
                    "strap_width_mm":{"type":"number","minimum":18,"maximum":42},
                    "motion_fit":{"$ref":"#/$defs/motion_fit"}
                }
            },
            "motion_fit": {
                "type":"object", "additionalProperties":false,
                "description":"Clip-aware correction of flexible tailored garments, solved once when Equipment Studio fits the piece. Omit for the defaults; not allowed on plate.",
                "properties":{
                    "mode":{"enum":["clips","off"],"description":"Default clips. off keeps the resting pattern."},
                    "clearance_mm":{"type":"number","minimum":0,"maximum":5,"description":"Skin gap in sampled poses. Default 1."},
                    "max_offset_mm":{"type":"number","minimum":0,"maximum":40,"description":"Longest correction of any vertex. Default 25."},
                    "press_mm":{"type":"number","minimum":0,"maximum":15,"description":"How far a passing limb the garment does not cover, such as a hand at the hip, may press it inward. Default 6; 0 ignores those contacts."},
                    "falloff":{"type":"number","minimum":0,"maximum":0.9,"description":"Spread to neighbouring vertices. Default 0.35."},
                    "iterations":{"type":"integer","minimum":1,"maximum":64,"description":"Default 48."},
                    "clips":{"type":"array","items":{"type":"string"},"description":"Clip ids to clear. Empty or omitted: all stored clips."}
                }
            },
            "fitting": fitting_schema(),
            "texture_set": texture_set_schema(),
            "deformation": deformation_schema(),
            "component_rig": component_rig_schema(),
            "equipment_rig": {
                "type": "object",
                "additionalProperties": false,
                "required": ["schema_version", "contract", "base_rig"],
                "properties": {
                    "schema_version": {"const": 1},
                    "contract": {"const": "las_equipment_rig_v1"},
                    "base_rig": {"const": "LAS Humanoid v1"},
                    "notes": string(),
                    "auxiliary_chains": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false,
                        "required": ["id", "parent"],
                        "properties": {
                            "id": slug_schema(), "parent": string(), "component": nullable(string()),
                            "spokes": {"type": "integer", "minimum": 1, "maximum": 16},
                            "levels": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 2},
                            "landmarks": {"type": "array", "items": string()},
                            "radius_scale": nullable(num()), "notes": string()
                        }
                    }},
                    "attachment_sockets": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false,
                        "required": ["id", "joint"],
                        "properties": {
                            "id": slug_schema(), "joint": string(),
                            "socket": nullable(string()), "notes": string()
                        }
                    }}
                }
            },
            "sweep": sweep_schema(),
            "sphere": sphere_schema(),
            "box": box_schema(),
            "surface_rivets": rivets_schema(),
            "section_source": section_source_schema(),
            "section_fit": section_fit_schema(),
            "extra_row": {
                "type": "object",
                "additionalProperties": false,
                "required": ["y"],
                "properties": {
                    "y": num(), "rx_delta": num(), "front_delta": num(),
                    "back_delta": num(), "cz_delta": num(), "from_last": boolean()
                }
            },
            "back_adjust": {
                "type": "object",
                "additionalProperties": false,
                "required": ["y_min", "upper_rx_add", "upper_front_add", "upper_back_add", "lower_rx_add", "lower_front_add", "lower_back_add"],
                "properties": {
                    "y_min": num(), "upper_rx_add": num(), "upper_front_add": num(),
                    "upper_back_add": num(), "lower_rx_add": num(),
                    "lower_front_add": num(), "lower_back_add": num()
                }
            },
            "path_source": path_source_schema(),
            "generated_path": generated_path_schema(),
            "generated_position": {
                "type": "object",
                "required": ["kind"],
                "properties": {"kind": {"type": "string", "enum": POSITION_SOURCES}},
                "oneOf": [
                    {
                        "properties": {"kind": {"const": "shell_point"}, "surface": string(), "col": num(), "t": num(), "offset": num()},
                        "additionalProperties": false,
                        "required": ["kind", "surface", "col", "t"]
                    },
                    {
                        "properties": {"kind": {"const": "shell_point_at_y"}, "surface": string(), "col": num(), "y": num(), "offset": num()},
                        "additionalProperties": false,
                        "required": ["kind", "surface", "col", "y"]
                    }
                ]
            }
        }
    })
}

fn fitted_plate_schema() -> Value {
    let range = |lo: f64, hi: f64| json!({"type":"number","minimum":lo,"maximum":hi});
    let pair = |lo: f64, hi: f64, note: &str| json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":lo,"maximum":hi},"description":note});
    json!({
        "type":"object", "additionalProperties":false,
        "description":"Rigid plate. Requires rigid_single_joint or articulated_rigid with one rig.joint. Fits the body and worn layers over all stored poses, seen from that joint.",
        "required":["type","axis","span","columns","rows","clearance_mm","thickness_mm"],
        "properties":{
            "type":{"const":"fitted_plate"},
            "axis":{"type":"object","additionalProperties":false,"required":["from","to"],
                "properties":{"from":string(),"to":string(),"reference":{"enum":["front","back","up"],"description":"Body direction at arc angle 0"}}},
            "span":pair(-1., 2., "Start and end along the axis; joints lie at 0 and 1"),
            "arc_deg":pair(-180., 180., "Angular coverage; default is the full circle"),
            "trim":{"type":"array","items":{"type":"array","minItems":3,"maxItems":3,"items":num()},"description":"Outline as ascending [degrees, start, end], replacing span"},
            "columns":{"type":"integer","minimum":3,"maximum":48},
            "rows":{"type":"integer","minimum":1,"maximum":24},
            "clearance_mm":range(1., 20.),
            "thickness_mm":range(0.5, 10.),
            "ease_mm":pair(0., 40., "Extra room at start and end"),
            "flare_mm":pair(0., 40., "Outward flare at start and end"),
            "ridge_mm":range(0., 30.),
            "dome_deg":range(0., 90.),
            "max_lift_mm":range(0., 40.),
            "relief_mm":{"type":"number","minimum":0,"maximum":80,"description":"How far edges may be cut back where stored motion drives them into the body or a layer beneath; default 0"},
            "stack":{"type":"integer","minimum":0,"maximum":9,"description":"Equipment Studio fits higher pieces over lower ones; ties use slot names"},
            "overlap":{"type":"object","additionalProperties":false,"required":["component","min_mm"],
                "properties":{"component":string(),"min_mm":range(0., 40.)},
                "description":"Earlier plate that must stay covered in every stored pose"}
        }
    })
}

pub fn schema_summary_json() -> Value {
    json!({
        "schema_version": 1,
        "generator_version": GENERATOR_VERSION,
        "recipe_schema_version": RECIPE_SCHEMA_VERSION,
        "recipe_schema_endpoint": "GET /api/asset-generator/schema",
        "schema": recipe_schema_json()
    })
}
