//! Schema for prop-authoring recipe fields: primitives, UV mapping, budgets and
//! texture parameters. The JSON Schema fragments below are both published through
//! `recipe_schema_json` and enforced directly, so they cannot drift apart.
use crate::diagnostics::Diagnostic;
use crate::prop_textures::MOTIFS;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Prop geometry `type` tags.
pub const PROP_GEOMETRY_TYPES: &[&str] = &["lathe", "extrude", "chamfer_box"];

/// Optional recipe-level limits; exceeding any of them fails generation.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BudgetSpec {
    #[serde(default)]
    pub max_triangles: Option<usize>,
    /// Largest allowed texture edge in pixels.
    #[serde(default)]
    pub max_texture_size: Option<u32>,
    /// Limit for the sum of all embedded PNG bytes.
    #[serde(default)]
    pub max_texture_bytes: Option<usize>,
}

fn vector(len: usize) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": len, "maxItems": len})
}

fn points() -> Value {
    json!({"type": "array", "items": vector(2), "minItems": 2, "maxItems": 64})
}

fn object(required: &[&str], properties: Value) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties,
    })
}

/// `$defs` entries for the prop primitives, keyed by geometry type.
pub fn geometry_defs() -> Map<String, Value> {
    let mut out = Map::new();
    let mut lathe = points();
    lathe["description"] = json!("[radius, y] mm points; outside surface upward, inside back down");
    out.insert(
        "lathe".into(),
        object(
            &["type", "profile"],
            json!({
                "type": {"const": "lathe"},
                "profile": lathe,
                "sides": {"type": "integer", "minimum": 3, "maximum": 64, "default": 12},
                "start_deg": {"type": "number", "default": 0},
                "squash": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 2, "maxItems": 2, "description": "X/Z cross-section scale"},
                "pos": vector(3),
                "rot": vector(3)
            }),
        ),
    );
    let mut outline = points();
    outline["minItems"] = json!(3);
    out.insert(
        "extrude".into(),
        object(
            &["type", "outline", "depth"],
            json!({
                "type": {"const": "extrude"},
                "outline": outline,
                "depth": {"type": "number", "exclusiveMinimum": 0},
                "taper": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "maxItems": 64, "description": "Per-point depth multiplier; 0 is a sharp edge"},
                "pos": vector(3),
                "rot": vector(3)
            }),
        ),
    );
    out.insert(
        "chamfer_box".into(),
        object(
            &["type", "size", "chamfer"],
            json!({
                "type": {"const": "chamfer_box"},
                "size": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 3, "maxItems": 3},
                "chamfer": {"type": "number", "exclusiveMinimum": 0},
                "pos": vector(3),
                "rot": vector(3)
            }),
        ),
    );
    out
}

pub fn uv_schema() -> Value {
    object(
        &[],
        json!({
            "projection": {"type": "string", "enum": ["auto", "box", "cylinder", "fit"], "default": "auto"},
            "axis": {"type": "string", "enum": ["x", "y", "z"], "description": "Axis followed by the texture grain (U); the viewing axis for fit"},
            "offset": vector(2),
            "quarter_turn": {"type": "boolean", "default": false, "description": "Turn the texture 90 degrees; ignored by fit"}
        }),
    )
}

pub fn crease_schema() -> Value {
    json!({"type": "number", "minimum": 0, "maximum": 180, "description": "Edges sharper than this shade hard; 0 is fully faceted"})
}

pub fn budget_schema() -> Value {
    object(
        &[],
        json!({
            "max_triangles": {"type": "integer", "minimum": 1},
            "max_texture_size": {"type": "integer", "minimum": 16, "maximum": 2048},
            "max_texture_bytes": {"type": "integer", "minimum": 1}
        }),
    )
}

/// Extra `texture_sets.*` properties understood by the prop patterns.
pub fn texture_properties() -> Map<String, Value> {
    let v = json!({
        "tile_mm": {"type": "array", "items": {"type": "number", "minimum": 1}, "minItems": 2, "maxItems": 2, "description": "Physical size of one tile [along grain, across]; replaces repeat"},
        "cells": {"type": "integer", "minimum": 1, "maximum": 64, "description": "Boards, blocks, strands, threads, dents or growth rings per tile"},
        "wear": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.35},
        "motif": {"type": "string", "enum": MOTIFS, "default": "plain"}
    });
    v.as_object().cloned().unwrap_or_default()
}

struct Check {
    placeholders: bool,
    out: Vec<Diagnostic>,
}

impl Check {
    fn fail(
        &mut self,
        path: &str,
        component: Option<&str>,
        msg: String,
        v: &Value,
        alt: Vec<String>,
    ) {
        self.out.push(Diagnostic {
            category: "recipe_schema".into(),
            message: msg,
            component: component.map(str::to_string),
            path: Some(path.into()),
            rejected_value: Some(v.clone()),
            supported_alternatives: alt,
            line: None,
            column: None,
            offset: None,
            line_text: None,
            excerpt: None,
            hint: None,
        });
    }

    /// Interpret the small JSON Schema subset used by the fragments above.
    fn run(&mut self, schema: &Value, v: &Value, path: &str, comp: Option<&str>) {
        if self.placeholders && v.as_str().is_some_and(|s| s.starts_with('$')) {
            return;
        }
        let kind = schema["type"].as_str().unwrap_or("");
        let matches = match kind {
            "object" => v.is_object(),
            "array" => v.is_array(),
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            "integer" => v.is_u64() || v.is_i64(),
            "number" => v.as_f64().is_some_and(f64::is_finite),
            _ => true,
        };
        if !matches {
            return self.fail(path, comp, format!("expected {kind}"), v, vec![kind.into()]);
        }
        if let Some(options) = schema["enum"].as_array() {
            if !options.contains(v) {
                let alt = options.iter().filter_map(Value::as_str).map(Into::into);
                self.fail(path, comp, "unsupported value".into(), v, alt.collect());
            }
        }
        if let Some(n) = v.as_f64() {
            let limit = |k: &str| schema[k].as_f64();
            let bad = if let Some(lo) = limit("minimum").filter(|lo| n < *lo) {
                Some(format!("number >= {lo}"))
            } else if let Some(hi) = limit("maximum").filter(|hi| n > *hi) {
                Some(format!("number <= {hi}"))
            } else {
                limit("exclusiveMinimum")
                    .filter(|lo| n <= *lo)
                    .map(|lo| format!("number > {lo}"))
            };
            if let Some(alt) = bad {
                self.fail(
                    path,
                    comp,
                    format!("value {n} is out of range"),
                    v,
                    vec![alt],
                );
            }
        }
        if let Some(items) = v.as_array() {
            let (lo, hi) = (schema["minItems"].as_u64(), schema["maxItems"].as_u64());
            let n = items.len() as u64;
            if lo.is_some_and(|lo| n < lo) || hi.is_some_and(|hi| n > hi) {
                let alt = format!(
                    "array of {}..={} items",
                    lo.unwrap_or(0),
                    hi.unwrap_or(4096)
                );
                self.fail(path, comp, format!("got {n} items"), v, vec![alt]);
            }
            for (i, item) in items.iter().enumerate() {
                self.run(&schema["items"], item, &format!("{path}[{i}]"), comp);
            }
        }
        if let (Some(obj), Some(props)) = (v.as_object(), schema["properties"].as_object()) {
            for key in schema["required"].as_array().into_iter().flatten() {
                let key = key.as_str().unwrap_or("");
                if !obj.contains_key(key) {
                    let msg = format!("missing required property '{key}'");
                    self.fail(&format!("{path}.{key}"), comp, msg, &Value::Null, vec![]);
                }
            }
            for (key, item) in obj {
                match props.get(key) {
                    Some(s) => self.run(s, item, &format!("{path}.{key}"), comp),
                    None => {
                        let alt = props.keys().cloned().collect();
                        let msg = format!("unknown property '{key}'");
                        self.fail(&format!("{path}.{key}"), comp, msg, &json!(key), alt);
                    }
                }
            }
        }
    }
}

/// Validate every prop-authoring field in a recipe document.
pub fn diagnose(raw: &Value, placeholders: bool) -> Vec<Diagnostic> {
    let mut c = Check {
        placeholders,
        out: Vec::new(),
    };
    if let Some(b) = raw.get("budget") {
        c.run(&budget_schema(), b, "$.budget", None);
    }
    let props = texture_properties();
    for (name, set) in raw["texture_sets"].as_object().into_iter().flatten() {
        let path = format!("$.texture_sets.{name}");
        for (key, schema) in &props {
            if let Some(v) = set.get(key) {
                c.run(schema, v, &format!("{path}.{key}"), None);
            }
        }
        if set.get("tile_mm").is_some() && set.get("repeat").is_some() {
            c.fail(
                &format!("{path}.repeat"),
                None,
                "tile_mm and repeat are mutually exclusive".into(),
                &set["repeat"],
                vec!["remove repeat to use physical tiling".into()],
            );
        }
    }
    let defs = geometry_defs();
    for (i, comp) in raw["components"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let path = format!("$.components[{i}]");
        let id = comp["id"].as_str();
        if let Some(uv) = comp.get("uv") {
            c.run(&uv_schema(), uv, &format!("{path}.uv"), id);
        }
        if let Some(v) = comp.get("crease_angle_deg") {
            c.run(&crease_schema(), v, &format!("{path}.crease_angle_deg"), id);
        }
        let geometries = std::iter::once((format!("{path}.geometry"), &comp["geometry"])).chain(
            comp["decorations"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(d, dec)| {
                    (
                        format!("{path}.decorations[{d}].geometry"),
                        &dec["geometry"],
                    )
                }),
        );
        for (path, geometry) in geometries {
            if let Some(schema) = geometry["type"].as_str().and_then(|t| defs.get(t)) {
                c.run(schema, geometry, &path, id);
            }
        }
    }
    c.out
}
