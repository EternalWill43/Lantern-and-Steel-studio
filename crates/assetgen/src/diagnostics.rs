//! Structured recipe validation pipeline and syntax diagnostics.
//!
//! Validation is split into explicit phases so editor/API/CLI consumers can
//! distinguish malformed JSON, recipe schema violations, parameter resolution,
//! anatomical reference failures, geometry construction errors and final mesh
//! diagnostics. The pipeline never accepts a recipe by weakening the native
//! executor or schema checks.
use crate::body_surface::{BodySurfaceContext, BodySurfaceIndex};
use crate::generator::{GenerationOutput, generate_within, preview_json};
use crate::measurements::Measurements;
use crate::recipe::{RECIPE_SCHEMA_VERSION, validate_slug};
use crate::schema::*;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub category: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejected_value: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub supported_alternatives: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Diagnostic {
    fn simple(category: &str, message: impl Into<String>) -> Self {
        Self {
            category: category.to_string(),
            message: message.into(),
            component: None,
            path: None,
            rejected_value: None,
            supported_alternatives: Vec::new(),
            line: None,
            column: None,
            offset: None,
            line_text: None,
            excerpt: None,
            hint: None,
        }
    }

    fn at_path(
        category: &str,
        path: impl Into<String>,
        component: Option<&str>,
        message: impl Into<String>,
        rejected: Option<&Value>,
        supported: Vec<String>,
    ) -> Self {
        let mut d = Self::simple(category, message);
        d.path = Some(path.into());
        d.component = component.map(str::to_string);
        d.rejected_value = rejected.cloned();
        d.supported_alternatives = supported;
        d
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ValidationResult {
    pub ok: bool,
    pub status: String,
    pub category: Option<String>,
    pub message: Option<String>,
    pub input_bytes: usize,
    pub input_sha256: String,
    pub recipe_id: Option<String>,
    pub recipe_sha256: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Value>,
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

fn category_name(category: &str) -> &'static str {
    match category {
        "json_syntax" => "JSON syntax",
        "recipe_schema" => "Recipe schema",
        "parameter_resolution" => "Parameter resolution",
        "anatomical_references" => "Anatomical references",
        "geometry_generation" => "Geometry generation",
        "mesh_validation" => "Mesh validation",
        _ => "Validation",
    }
}

fn syntax_diagnostic(text: &str, error: &serde_json::Error) -> Diagnostic {
    let line = error.line().max(1);
    let column = error.column().max(1);
    let raw_lines: Vec<&str> = text.split('\n').collect();
    let line_idx = (line - 1).min(raw_lines.len().saturating_sub(1));
    let line_text_full = raw_lines.get(line_idx).copied().unwrap_or("");
    let line_clean = line_text_full.strip_suffix('\r').unwrap_or(line_text_full);
    let chars: Vec<char> = line_clean.chars().collect();
    let col_chars = column.saturating_sub(1);
    let (display_line, caret_col) = if chars.len() <= 240 {
        (line_clean.to_string(), col_chars.min(chars.len()))
    } else {
        let start = col_chars.saturating_sub(90);
        let end = (col_chars + 120).min(chars.len());
        let mut out = String::new();
        if start > 0 {
            out.push('…');
        }
        out.extend(chars[start..end].iter());
        if end < chars.len() {
            out.push('…');
        }
        let caret = col_chars.saturating_sub(start) + usize::from(start > 0);
        (out, caret)
    };
    let mut offset = 0usize;
    for raw in raw_lines.iter().take(line_idx) {
        offset += raw.len() + 1;
    }
    let col_byte = line_clean
        .char_indices()
        .nth(col_chars)
        .map(|(i, _)| i)
        .unwrap_or(line_clean.len());
    offset += col_byte;

    let start = line_idx.saturating_sub(2);
    let end = (line_idx + 2).min(raw_lines.len().saturating_sub(1));
    let mut excerpt = String::new();
    for idx in start..=end {
        let raw = raw_lines.get(idx).copied().unwrap_or("");
        let clean = raw.strip_suffix('\r').unwrap_or(raw);
        let shown = if idx == line_idx {
            display_line.as_str()
        } else if clean.chars().count() > 240 {
            let mut clipped: String = clean.chars().take(240).collect();
            clipped.push('…');
            // Borrowing a temporary string across the branch is awkward; write below instead.
            excerpt.push_str(&format!(" {:>4} | {clipped}\n", idx + 1));
            continue;
        } else {
            clean
        };
        excerpt.push_str(&format!(
            "{}{:>4} | {shown}\n",
            if idx == line_idx { ">" } else { " " },
            idx + 1
        ));
        if idx == line_idx {
            let mut marker = String::new();
            for (ci, ch) in shown.chars().enumerate() {
                if ci >= caret_col {
                    break;
                }
                marker.push(if ch == '\t' { '\t' } else { ' ' });
            }
            excerpt.push_str(&format!("      | {marker}^\n"));
        }
    }
    let mut d = Diagnostic::simple(
        "json_syntax",
        format!(
            "{} syntax error at line {line}, column {column}: {error}",
            category_name("json_syntax")
        ),
    );
    d.line = Some(line);
    d.column = Some(column);
    d.offset = Some(offset);
    d.line_text = Some(display_line);
    d.excerpt = Some(excerpt.trim_end().to_string());
    d.hint = Some(if error.is_eof() {
        "Unexpected end of JSON input; the recipe text may be truncated. Import the complete JSON file directly to bypass clipboard limits.".into()
    } else {
        "Fix the JSON syntax at the marked position, or use Import JSON File / drag-and-drop to load the complete file.".into()
    });
    d
}

fn member_path(base: &str, key: &str) -> String {
    if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        format!("{base}.{key}")
    } else {
        format!("{base}[{}]", serde_json::to_string(key).unwrap_or_default())
    }
}

fn is_placeholder(value: &Value) -> bool {
    value.as_str().is_some_and(|s| s.starts_with('$'))
}

struct Checker {
    allow_placeholders: bool,
    category: &'static str,
    errors: Vec<Diagnostic>,
}

impl Checker {
    fn new(allow_placeholders: bool, category: &'static str) -> Self {
        Self {
            allow_placeholders,
            category,
            errors: Vec::new(),
        }
    }

    fn error(
        &mut self,
        path: &str,
        component: Option<&str>,
        message: impl Into<String>,
        rejected: Option<&Value>,
        supported: Vec<String>,
    ) {
        self.errors.push(Diagnostic::at_path(
            self.category,
            path,
            component,
            message,
            rejected,
            supported,
        ));
    }

    fn skip(&self, value: &Value) -> bool {
        self.allow_placeholders && is_placeholder(value)
    }

    fn check_object<'a>(
        &mut self,
        value: &'a Value,
        path: &str,
        component: Option<&str>,
    ) -> Option<&'a Map<String, Value>> {
        match value {
            Value::Object(map) => Some(map),
            _ => {
                if !self.skip(value) {
                    self.error(
                        path,
                        component,
                        "expected a JSON object",
                        Some(value),
                        vec!["object".into()],
                    );
                }
                None
            }
        }
    }

    fn check_keys(
        &mut self,
        obj: &Map<String, Value>,
        allowed: &[&str],
        path: &str,
        component: Option<&str>,
    ) {
        for key in obj.keys() {
            if !allowed.contains(&key.as_str()) {
                let rejected = Value::String(key.clone());
                self.error(
                    &member_path(path, key),
                    component,
                    format!("unknown property '{key}'"),
                    Some(&rejected),
                    allowed.iter().map(|s| s.to_string()).collect(),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn required_tag<'a>(
        &mut self,
        obj: &'a Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
        missing_message: &str,
        unsupported_message: &str,
        allowed: &[&str],
    ) -> Option<&'a str> {
        let full_path = member_path(path, key);
        match obj.get(key) {
            None => {
                self.error(
                    &full_path,
                    component,
                    missing_message,
                    None,
                    allowed.iter().map(|s| s.to_string()).collect(),
                );
                None
            }
            Some(value) if self.skip(value) => None,
            Some(value) => match value.as_str() {
                Some(s) if allowed.contains(&s) => Some(s),
                Some(_) => {
                    self.error(
                        &full_path,
                        component,
                        unsupported_message,
                        Some(value),
                        allowed.iter().map(|s| s.to_string()).collect(),
                    );
                    None
                }
                None => {
                    self.error(
                        &full_path,
                        component,
                        unsupported_message,
                        Some(value),
                        allowed.iter().map(|s| s.to_string()).collect(),
                    );
                    None
                }
            },
        }
    }

    fn require_key(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
    ) -> Option<Value> {
        match obj.get(key) {
            Some(v) => Some(v.clone()),
            None => {
                self.error(
                    &member_path(path, key),
                    component,
                    format!("missing required property '{key}'"),
                    None,
                    Vec::new(),
                );
                None
            }
        }
    }

    fn check_string(
        &mut self,
        value: &Value,
        path: &str,
        component: Option<&str>,
        allow_empty: bool,
    ) {
        if self.skip(value) {
            return;
        }
        match value.as_str() {
            Some(s) if allow_empty || !s.is_empty() => {}
            Some(_) => self.error(
                path,
                component,
                "expected a non-empty string",
                Some(value),
                vec!["string".into()],
            ),
            None => self.error(
                path,
                component,
                "expected a string",
                Some(value),
                vec!["string".into()],
            ),
        }
    }

    fn check_optional_string(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
        allow_empty: bool,
    ) {
        if let Some(v) = obj.get(key) {
            self.check_string(v, &member_path(path, key), component, allow_empty);
        }
    }

    fn check_bool(&mut self, value: &Value, path: &str, component: Option<&str>) {
        if self.skip(value) {
            return;
        }
        if !value.is_boolean() {
            self.error(
                path,
                component,
                "expected a boolean",
                Some(value),
                vec!["true".into(), "false".into()],
            );
        }
    }

    fn check_optional_bool(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
    ) {
        if let Some(v) = obj.get(key) {
            self.check_bool(v, &member_path(path, key), component);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_number_value(
        &mut self,
        value: &Value,
        path: &str,
        component: Option<&str>,
        min: Option<f64>,
        max: Option<f64>,
        exclusive_min: Option<f64>,
        integer: bool,
    ) {
        if self.skip(value) {
            return;
        }
        let Some(n) = value.as_f64() else {
            self.error(
                path,
                component,
                if integer {
                    "expected an integer"
                } else {
                    "expected a number"
                },
                Some(value),
                vec![if integer {
                    "integer".into()
                } else {
                    "number".into()
                }],
            );
            return;
        };
        if !n.is_finite() {
            self.error(
                path,
                component,
                "expected a finite number",
                Some(value),
                vec!["finite number".into()],
            );
            return;
        }
        if integer && value.as_i64().is_none() && value.as_u64().is_none() {
            self.error(
                path,
                component,
                "expected an integer",
                Some(value),
                vec!["integer".into()],
            );
            return;
        }
        if let Some(lo) = min {
            if n < lo {
                self.error(
                    path,
                    component,
                    format!("value {n} is below minimum {lo}"),
                    Some(value),
                    vec![format!("number >= {lo}")],
                );
                return;
            }
        }
        if let Some(hi) = max {
            if n > hi {
                self.error(
                    path,
                    component,
                    format!("value {n} is above maximum {hi}"),
                    Some(value),
                    vec![format!("number <= {hi}")],
                );
                return;
            }
        }
        if let Some(lo) = exclusive_min {
            if n <= lo {
                self.error(
                    path,
                    component,
                    format!("value {n} must be greater than {lo}"),
                    Some(value),
                    vec![format!("number > {lo}")],
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_optional_number(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
        min: Option<f64>,
        max: Option<f64>,
        exclusive_min: Option<f64>,
        integer: bool,
    ) {
        if let Some(v) = obj.get(key) {
            if v.is_null() && !integer {
                return;
            }
            self.check_number_value(
                v,
                &member_path(path, key),
                component,
                min,
                max,
                exclusive_min,
                integer,
            );
        }
    }

    fn check_array<'a>(
        &mut self,
        value: &'a Value,
        path: &str,
        component: Option<&str>,
    ) -> Option<&'a Vec<Value>> {
        if self.skip(value) {
            return None;
        }
        match value.as_array() {
            Some(a) => Some(a),
            None => {
                self.error(
                    path,
                    component,
                    "expected an array",
                    Some(value),
                    vec!["array".into()],
                );
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_numbers(
        &mut self,
        value: &Value,
        path: &str,
        component: Option<&str>,
        exact_len: Option<usize>,
        min_len: Option<usize>,
        min: Option<f64>,
        exclusive_min: Option<f64>,
    ) {
        let Some(arr) = self.check_array(value, path, component) else {
            return;
        };
        if let Some(n) = exact_len {
            if arr.len() != n {
                self.error(
                    path,
                    component,
                    format!("expected array of {n} numbers, got {}", arr.len()),
                    Some(value),
                    vec![format!("array of {n} numbers")],
                );
                return;
            }
        }
        if let Some(n) = min_len {
            if arr.len() < n {
                self.error(
                    path,
                    component,
                    format!("expected at least {n} items, got {}", arr.len()),
                    Some(value),
                    vec![format!("array with >= {n} items")],
                );
                return;
            }
        }
        for (idx, item) in arr.iter().enumerate() {
            self.check_number_value(
                item,
                &format!("{path}[{idx}]"),
                component,
                min,
                None,
                exclusive_min,
                false,
            );
        }
    }

    fn check_rows(
        &mut self,
        value: &Value,
        path: &str,
        component: Option<&str>,
        width: usize,
        min_rows: usize,
    ) {
        let Some(rows) = self.check_array(value, path, component) else {
            return;
        };
        if rows.len() < min_rows {
            self.error(
                path,
                component,
                format!("expected at least {min_rows} rows, got {}", rows.len()),
                Some(value),
                vec![format!("array of >= {min_rows} rows")],
            );
            return;
        }
        for (ri, row) in rows.iter().enumerate() {
            self.check_numbers(
                row,
                &format!("{path}[{ri}]"),
                component,
                Some(width),
                None,
                None,
                None,
            );
        }
    }

    fn check_optional_rows(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        path: &str,
        component: Option<&str>,
        width: usize,
    ) {
        if let Some(v) = obj.get(key) {
            self.check_rows(v, &member_path(path, key), component, width, 0);
        }
    }

    fn check_slug_value(&mut self, value: &Value, path: &str, component: Option<&str>, what: &str) {
        if self.skip(value) {
            return;
        }
        match value.as_str() {
            Some(s) if validate_slug(s, what).is_ok() => {}
            Some(s) => self.error(
                path,
                component,
                format!("invalid {what} '{s}'"),
                Some(value),
                vec!["slug matching ^[A-Za-z0-9._-]{1,96}$".into()],
            ),
            None => self.error(
                path,
                component,
                format!("expected {what} string"),
                Some(value),
                vec!["slug matching ^[A-Za-z0-9._-]{1,96}$".into()],
            ),
        }
    }

    fn check_string_array(&mut self, value: &Value, path: &str, component: Option<&str>) {
        let Some(arr) = self.check_array(value, path, component) else {
            return;
        };
        for (idx, item) in arr.iter().enumerate() {
            self.check_string(item, &format!("{path}[{idx}]"), component, true);
        }
    }
}

fn check_motion_fit(
    c: &mut Checker,
    geometry: &Map<String, Value>,
    path: &str,
    component: Option<&str>,
) {
    let Some(value) = geometry.get("motion_fit") else {
        return;
    };
    let path = member_path(path, "motion_fit");
    let Some(obj) = c.check_object(value, &path, component) else {
        return;
    };
    let keys = &[
        "mode",
        "clearance_mm",
        "max_offset_mm",
        "press_mm",
        "falloff",
        "iterations",
        "clips",
    ];
    c.check_keys(obj, keys, &path, component);
    if obj.contains_key("mode") {
        c.required_tag(
            obj,
            "mode",
            &path,
            component,
            "missing motion fit mode",
            "unknown motion fit mode",
            &["clips", "off"],
        );
    }
    for (key, hi) in [
        ("clearance_mm", 5.),
        ("max_offset_mm", 40.),
        ("press_mm", 15.),
        ("falloff", 0.9),
    ] {
        c.check_optional_number(obj, key, &path, component, Some(0.), Some(hi), None, false);
    }
    c.check_optional_number(
        obj,
        "iterations",
        &path,
        component,
        Some(1.),
        Some(64.),
        None,
        true,
    );
    if let Some(clips) = obj.get("clips") {
        c.check_string_array(clips, &member_path(&path, "clips"), component);
    }
}

fn validate_parameter_defs(c: &mut Checker, raw: &Value) {
    let Some(params_val) = raw.get("parameters") else {
        return;
    };
    let Some(params) = c.check_object(params_val, "$.parameters", None) else {
        return;
    };
    for (name, def_val) in params {
        let path = member_path("$.parameters", name);
        let Some(def) = c.check_object(def_val, &path, None) else {
            continue;
        };
        c.check_slug_value(&Value::String(name.clone()), &path, None, "parameter id");
        c.check_keys(def, PARAMETER_KEYS, &path, None);
        c.require_key(def, "label", &path, None);
        c.require_key(def, "type", &path, None);
        if let Some(label) = def.get("label") {
            c.check_string(label, &format!("{path}.label"), None, false);
        }
        if let Some(kind) = def.get("type") {
            if !c.skip(kind) && !kind.as_str().is_some_and(|s| PARAMETER_TYPES.contains(&s)) {
                c.error(
                    &format!("{path}.type"),
                    None,
                    "unsupported parameter type",
                    Some(kind),
                    PARAMETER_TYPES.iter().map(|s| s.to_string()).collect(),
                );
            }
        }
        c.check_optional_string(def, "description", &path, None, true);
        c.check_optional_string(def, "unit", &path, None, true);
        for key in ["min", "max", "step"] {
            c.check_optional_number(def, key, &path, None, None, None, None, false);
        }
    }
}

fn validate_materials(c: &mut Checker, raw: &Value) {
    let Some(materials_val) = raw.get("materials") else {
        return;
    };
    let Some(materials) = c.check_object(materials_val, "$.materials", None) else {
        return;
    };
    if materials.is_empty() {
        c.error(
            "$.materials",
            None,
            "recipe must define at least one material",
            Some(materials_val),
            vec!["object with one or more material definitions".into()],
        );
    }
    for (name, mat_val) in materials {
        let path = member_path("$.materials", name);
        let Some(mat) = c.check_object(mat_val, &path, None) else {
            continue;
        };
        c.check_slug_value(&Value::String(name.clone()), &path, None, "material id");
        c.check_keys(mat, MATERIAL_KEYS, &path, None);
        c.require_key(mat, "color", &path, None);
        if let Some(color) = mat.get("color") {
            c.check_numbers(
                color,
                &format!("{path}.color"),
                None,
                Some(3),
                None,
                Some(0.0),
                None,
            );
            if let Some(arr) = color.as_array() {
                if arr.iter().all(|v| v.as_f64().is_some())
                    && arr.iter().any(|v| v.as_f64().is_some_and(|n| n > 1.0))
                {
                    c.error(
                        &format!("{path}.color"),
                        None,
                        "color channels must be in [0, 1] linear RGB",
                        Some(color),
                        vec!["array of 3 numbers in [0, 1]".into()],
                    );
                }
            }
        }
        c.check_optional_number(mat, "metal", &path, None, Some(0.0), Some(1.0), None, false);
        c.check_optional_number(mat, "rough", &path, None, Some(0.0), Some(1.0), None, false);
        c.check_optional_number(mat, "coat", &path, None, Some(0.0), Some(1.0), None, false);
        c.check_optional_bool(mat, "double_sided", &path, None);
        if let Some(ts) = mat.get("texture_set") {
            if !ts.is_null() {
                c.check_string(ts, &format!("{path}.texture_set"), None, false);
            }
        }
        if let Some(em) = mat.get("emissive") {
            if !em.is_null() {
                c.check_numbers(
                    em,
                    &format!("{path}.emissive"),
                    None,
                    Some(3),
                    None,
                    Some(0.0),
                    None,
                );
            }
        }
        c.check_optional_number(
            mat,
            "emissive_strength",
            &path,
            None,
            Some(0.0),
            Some(50.0),
            None,
            false,
        );
        if mat.contains_key("stiffness") {
            c.required_tag(
                mat,
                "stiffness",
                &path,
                None,
                "missing stiffness",
                "unknown stiffness",
                &["rigid", "flexible"],
            );
        }
        if let Some(dye) = mat.get("dye_channel") {
            if !dye.is_null() && !c.skip(dye) && !dye.as_u64().is_some_and(|v| v <= 2) {
                c.error(
                    &format!("{path}.dye_channel"),
                    None,
                    "dye_channel must be an integer in 0..=2 or null",
                    Some(dye),
                    vec!["0".into(), "1".into(), "2".into(), "null".into()],
                );
            }
        }
    }
}

fn validate_generated_path(c: &mut Checker, value: &Value, path: &str, component: Option<&str>) {
    let Some(obj) = c.check_object(value, path, component) else {
        return;
    };
    let Some(kind_str) = c.required_tag(
        obj,
        "kind",
        path,
        component,
        "missing required property 'kind'",
        "unsupported generated path kind",
        PATH_SOURCES,
    ) else {
        return;
    };
    match kind_str {
        "loft_meridian" => {
            c.check_keys(obj, LOFT_MERIDIAN_KEYS, path, component);
            for key in ["surface", "deg", "y_start", "y_end", "samples"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            for key in ["deg", "y_start", "y_end", "offset", "min_step"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            c.check_optional_number(
                obj,
                "clamp_top_margin",
                path,
                component,
                None,
                None,
                None,
                false,
            );
            c.check_optional_number(obj, "samples", path, component, Some(2.0), None, None, true);
        }
        "loft_boundary" => {
            c.check_keys(obj, LOFT_BOUNDARY_KEYS, path, component);
            for key in ["surface", "edge", "samples", "deg_start", "deg_end"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            if let Some(edge) = obj.get("edge") {
                if !c.skip(edge)
                    && !edge
                        .as_str()
                        .is_some_and(|s| ["top", "bottom"].contains(&s))
                {
                    c.error(
                        &format!("{path}.edge"),
                        component,
                        "unsupported loft boundary edge",
                        Some(edge),
                        vec!["top".into(), "bottom".into()],
                    );
                }
            }
            for key in ["lift", "offset", "deg_start", "deg_end"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            c.check_optional_number(obj, "samples", path, component, Some(2.0), None, None, true);
        }
        "loft_iso" => {
            c.check_keys(obj, LOFT_ISO_KEYS, path, component);
            for key in ["surface", "y", "samples", "deg_start", "deg_end"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            for key in ["y", "offset", "deg_start", "deg_end"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            c.check_optional_number(obj, "samples", path, component, Some(2.0), None, None, true);
        }
        "shell_border" => {
            c.check_keys(obj, SHELL_BORDER_KEYS, path, component);
            for key in ["surface", "t", "samples"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            for key in ["t", "offset", "col_start", "col_end"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            c.check_optional_bool(obj, "closed", path, component);
            c.check_optional_number(obj, "samples", path, component, Some(2.0), None, None, true);
        }
        "shell_bridge" => {
            c.check_keys(obj, SHELL_BRIDGE_KEYS, path, component);
            for key in [
                "front_surface",
                "back_surface",
                "y",
                "front_col",
                "back_col",
            ] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "front_surface", path, component, false);
            c.check_optional_string(obj, "back_surface", path, component, false);
            for key in [
                "y",
                "front_col",
                "back_col",
                "front_offset",
                "back_offset",
                "mid_x_add",
            ] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
        }
        _ => {}
    }
}

fn validate_position_source(c: &mut Checker, value: &Value, path: &str, component: Option<&str>) {
    if value.is_array() {
        c.check_numbers(value, path, component, Some(3), None, None, None);
        return;
    }
    let Some(obj) = c.check_object(value, path, component) else {
        return;
    };
    let Some(kind_str) = c.required_tag(
        obj,
        "kind",
        path,
        component,
        "missing required property 'kind'",
        "unsupported generated position kind",
        POSITION_SOURCES,
    ) else {
        return;
    };
    match kind_str {
        "shell_point" => {
            c.check_keys(obj, SHELL_POINT_KEYS, path, component);
            for key in ["surface", "col", "t"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            for key in ["col", "t", "offset"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
        }
        "shell_point_at_y" => {
            c.check_keys(obj, SHELL_POINT_AT_Y_KEYS, path, component);
            for key in ["surface", "col", "y"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            for key in ["col", "y", "offset"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
        }
        _ => {}
    }
}

fn validate_sections(c: &mut Checker, value: &Value, path: &str, component: Option<&str>) {
    if value.is_array() {
        // Section ordering/count is construction validation in geometry_generation;
        // schema still requires each row to be six numbers.
        c.check_rows(value, path, component, 6, 0);
        return;
    }
    let Some(obj) = c.check_object(value, path, component) else {
        return;
    };
    let Some(op_str) = c.required_tag(
        obj,
        "op",
        path,
        component,
        "missing required property 'op' (or provide explicit section rows as an array)",
        "unsupported section fit operation",
        SECTION_SOURCE_OPS,
    ) else {
        return;
    };
    match op_str {
        "torso_enclosing" => {
            c.check_keys(obj, TORSO_ENCLOSING_KEYS, path, component);
            for key in ["ys", "margin", "power"] {
                c.require_key(obj, key, path, component);
            }
            if let Some(ys) = obj.get("ys") {
                c.check_numbers(
                    ys,
                    &format!("{path}.ys"),
                    component,
                    None,
                    Some(1),
                    None,
                    None,
                );
            }
            for key in ["margin", "band", "xlim", "extra_margin"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            c.check_optional_number(obj, "power", path, component, None, None, Some(0.5), false);
            c.check_optional_number(
                obj,
                "extra_margin_above_y",
                path,
                component,
                None,
                None,
                None,
                false,
            );
            c.check_optional_rows(obj, "prepend", path, component, 6);
            c.check_optional_rows(obj, "append", path, component, 6);
        }
        "torso_shell" => {
            c.check_keys(obj, TORSO_SHELL_KEYS, path, component);
            for key in [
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
            ] {
                c.require_key(obj, key, path, component);
            }
            if let Some(ys) = obj.get("ys") {
                c.check_numbers(
                    ys,
                    &format!("{path}.ys"),
                    component,
                    None,
                    Some(1),
                    None,
                    None,
                );
            }
            for key in [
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
                "widen_y_min",
            ] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
            for key in ["first_y_add", "widen_add"] {
                if let Some(v) = obj.get(key) {
                    c.check_numbers(
                        v,
                        &format!("{path}.{key}"),
                        component,
                        Some(3),
                        None,
                        None,
                        None,
                    );
                }
            }
            if let Some(rows) = obj.get("extra_rows") {
                if let Some(arr) = c.check_array(rows, &format!("{path}.extra_rows"), component) {
                    for (i, row) in arr.iter().enumerate() {
                        let p = format!("{path}.extra_rows[{i}]");
                        if let Some(ro) = c.check_object(row, &p, component) {
                            c.check_keys(ro, EXTRA_ROW_KEYS, &p, component);
                            c.require_key(ro, "y", &p, component);
                            c.check_optional_number(
                                ro, "y", &p, component, None, None, None, false,
                            );
                            for k in ["rx_delta", "front_delta", "back_delta", "cz_delta"] {
                                c.check_optional_number(
                                    ro, k, &p, component, None, None, None, false,
                                );
                            }
                            c.check_optional_bool(ro, "from_last", &p, component);
                        }
                    }
                }
            }
            if let Some(back) = obj.get("back_adjust") {
                if !back.is_null() {
                    let p = format!("{path}.back_adjust");
                    if let Some(bo) = c.check_object(back, &p, component) {
                        c.check_keys(bo, BACK_ADJUST_KEYS, &p, component);
                        for key in BACK_ADJUST_KEYS.iter().skip(1) {
                            c.check_optional_number(
                                bo, key, &p, component, None, None, None, false,
                            );
                        }
                        c.require_key(bo, "y_min", &p, component);
                    }
                }
            }
        }
        "limb_shell" => {
            c.check_keys(obj, LIMB_SHELL_KEYS, path, component);
            c.require_key(obj, "limb", path, component);
            c.check_optional_string(obj, "limb", path, component, false);
            for key in ["t_min", "t_max", "ease", "front_ease", "back_ease"] {
                c.check_optional_number(obj, key, path, component, None, None, None, false);
            }
        }
        _ => {}
    }
}

fn validate_geometry_common(
    c: &mut Checker,
    value: &Value,
    path: &str,
    component: Option<&str>,
    allowed_types: &[&str],
) -> Option<String> {
    let obj = c.check_object(value, path, component)?;
    c.required_tag(
        obj,
        "type",
        path,
        component,
        "missing required geometry type discriminator",
        "unsupported geometry type",
        allowed_types,
    )
    .map(str::to_string)
}

fn validate_sweep_fields(
    c: &mut Checker,
    obj: &Map<String, Value>,
    path: &str,
    component: Option<&str>,
) {
    for key in ["radius", "path"] {
        c.require_key(obj, key, path, component);
    }
    c.check_optional_number(obj, "radius", path, component, None, None, Some(0.0), false);
    c.check_optional_number(
        obj,
        "sides",
        path,
        component,
        Some(3.0),
        Some(256.0),
        None,
        true,
    );
    if let Some(path_val) = obj.get("path") {
        let p = format!("{path}.path");
        if path_val.is_array() {
            let Some(arr) = c.check_array(path_val, &p, component) else {
                return;
            };
            if arr.len() < 2 {
                c.error(
                    &p,
                    component,
                    "sweep point path needs at least 2 points",
                    Some(path_val),
                    vec!["array of >= 2 xyz points".into()],
                );
            }
            for (i, pt) in arr.iter().enumerate() {
                c.check_numbers(
                    pt,
                    &format!("{p}[{i}]"),
                    component,
                    Some(3),
                    None,
                    None,
                    None,
                );
            }
        } else {
            validate_generated_path(c, path_val, &p, component);
        }
    }
}

fn check_fitted_plate(
    c: &mut Checker,
    obj: &Map<String, Value>,
    path: &str,
    component: Option<&str>,
) {
    let numbers = [
        ("clearance_mm", 1., 20., false),
        ("thickness_mm", 0.5, 10., false),
        ("ridge_mm", 0., 30., false),
        ("dome_deg", 0., 90., false),
        ("max_lift_mm", 0., 40., false),
        ("relief_mm", 0., 80., false),
        ("columns", 3., 48., true),
        ("rows", 1., 24., true),
        ("stack", 0., 9., true),
    ];
    let pairs = ["span", "arc_deg", "ease_mm", "flare_mm"];
    let mut keys = vec!["type", "axis", "trim", "overlap"];
    keys.extend(numbers.iter().map(|n| n.0));
    keys.extend(pairs);
    c.check_keys(obj, &keys, path, component);
    for key in [
        "axis",
        "span",
        "columns",
        "rows",
        "clearance_mm",
        "thickness_mm",
    ] {
        c.require_key(obj, key, path, component);
    }
    for (key, lo, hi, whole) in numbers {
        c.check_optional_number(obj, key, path, component, Some(lo), Some(hi), None, whole);
    }
    for key in pairs {
        if let Some(v) = obj.get(key) {
            let at = member_path(path, key);
            c.check_numbers(v, &at, component, Some(2), None, None, None);
        }
    }
    if let Some(trim) = obj.get("trim") {
        let at = member_path(path, "trim");
        for (i, row) in c
            .check_array(trim, &at, component)
            .into_iter()
            .flatten()
            .enumerate()
        {
            c.check_numbers(
                row,
                &format!("{at}[{i}]"),
                component,
                Some(3),
                None,
                None,
                None,
            );
        }
    }
    if let Some(axis) = obj.get("axis") {
        let at = member_path(path, "axis");
        if let Some(axis) = c.check_object(axis, &at, component) {
            c.check_keys(axis, &["from", "to", "reference"], &at, component);
            c.require_key(axis, "from", &at, component);
            c.require_key(axis, "to", &at, component);
        }
    }
    if let Some(overlap) = obj.get("overlap") {
        let at = member_path(path, "overlap");
        if let Some(overlap) = c.check_object(overlap, &at, component) {
            c.check_keys(overlap, &["component", "min_mm"], &at, component);
            c.require_key(overlap, "component", &at, component);
            c.require_key(overlap, "min_mm", &at, component);
            let range = (Some(0.), Some(40.));
            c.check_optional_number(
                overlap, "min_mm", &at, component, range.0, range.1, None, false,
            );
        }
    }
}

fn validate_geometry(
    c: &mut Checker,
    value: &Value,
    path: &str,
    component: Option<&str>,
    allowed: &[&str],
) {
    let Some(ty) = validate_geometry_common(c, value, path, component, allowed) else {
        return;
    };
    let Some(obj) = value.as_object() else {
        return;
    };
    match ty.as_str() {
        "loft" => {
            c.check_keys(obj, LOFT_KEYS, path, component);
            c.require_key(obj, "sections", path, component);
            c.check_optional_number(
                obj,
                "sides",
                path,
                component,
                Some(3.0),
                Some(512.0),
                None,
                true,
            );
            c.check_optional_number(
                obj,
                "levels",
                path,
                component,
                Some(2.0),
                Some(512.0),
                None,
                true,
            );
            if let Some(s) = obj.get("sections") {
                validate_sections(c, s, &format!("{path}.sections"), component);
            }
            for key in ["top", "bottom"] {
                if let Some(v) = obj.get(key) {
                    let Some(arr) = c.check_array(v, &format!("{path}.{key}"), component) else {
                        continue;
                    };
                    for (i, p) in arr.iter().enumerate() {
                        c.check_numbers(
                            p,
                            &format!("{path}.{key}[{i}]"),
                            component,
                            Some(2),
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
            if let Some(v) = obj.get("folds") {
                c.check_rows(v, &format!("{path}.folds"), component, 6, 0);
            }
            if let Some(v) = obj.get("bumps") {
                c.check_rows(v, &format!("{path}.bumps"), component, 5, 0);
            }
            for key in ["top_lip", "bottom_lip"] {
                if let Some(v) = obj.get(key) {
                    c.check_numbers(
                        v,
                        &format!("{path}.{key}"),
                        component,
                        Some(2),
                        None,
                        None,
                        None,
                    );
                }
            }
            c.check_optional_bool(obj, "caps", path, component);
            c.check_optional_number(obj, "start_deg", path, component, None, None, None, false);
            if let Some(v) = obj.get("rows_t") {
                if !v.is_null() {
                    c.check_numbers(
                        v,
                        &format!("{path}.rows_t"),
                        component,
                        None,
                        Some(2),
                        None,
                        None,
                    );
                }
            }
        }
        "shell" => {
            c.check_keys(obj, SHELL_KEYS, path, component);
            c.require_key(obj, "sections", path, component);
            c.require_key(obj, "thickness", path, component);
            c.check_optional_number(
                obj,
                "sides",
                path,
                component,
                Some(3.0),
                Some(512.0),
                None,
                true,
            );
            c.check_optional_number(
                obj,
                "levels",
                path,
                component,
                Some(3.0),
                Some(512.0),
                None,
                true,
            );
            if let Some(s) = obj.get("sections") {
                validate_sections(c, s, &format!("{path}.sections"), component);
            }
            for key in ["top", "bottom"] {
                if let Some(v) = obj.get(key) {
                    let Some(arr) = c.check_array(v, &format!("{path}.{key}"), component) else {
                        continue;
                    };
                    for (i, p) in arr.iter().enumerate() {
                        c.check_numbers(
                            p,
                            &format!("{path}.{key}[{i}]"),
                            component,
                            Some(2),
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
            if let Some(v) = obj.get("folds") {
                c.check_rows(v, &format!("{path}.folds"), component, 6, 0);
            }
            if let Some(v) = obj.get("bumps") {
                c.check_rows(v, &format!("{path}.bumps"), component, 5, 0);
            }
            c.check_optional_number(
                obj,
                "thickness",
                path,
                component,
                None,
                Some(100.0),
                Some(0.0),
                false,
            );
            c.check_optional_number(
                obj,
                "roll",
                path,
                component,
                None,
                Some(50.0),
                Some(0.0),
                false,
            );
            c.check_optional_number(obj, "angle_start", path, component, None, None, None, false);
            c.check_optional_number(
                obj,
                "angle_span",
                path,
                component,
                None,
                Some(360.0),
                Some(0.0),
                false,
            );
            if let Some(v) = obj.get("closed") {
                if !v.is_null() {
                    c.check_bool(v, &format!("{path}.closed"), component);
                }
            }
            c.check_optional_bool(obj, "top_cap", path, component);
            if let Some(v) = obj.get("rows_t") {
                if !v.is_null() {
                    c.check_numbers(
                        v,
                        &format!("{path}.rows_t"),
                        component,
                        None,
                        Some(2),
                        None,
                        None,
                    );
                }
            }
        }
        "sweep" => {
            c.check_keys(obj, SWEEP_KEYS, path, component);
            validate_sweep_fields(c, obj, path, component);
        }
        "sphere" => {
            c.check_keys(obj, SPHERE_KEYS, path, component);
            c.require_key(obj, "radius", path, component);
            c.require_key(obj, "position", path, component);
            c.check_optional_number(obj, "radius", path, component, None, None, Some(0.0), false);
            c.check_optional_number(
                obj,
                "seg",
                path,
                component,
                Some(3.0),
                Some(256.0),
                None,
                true,
            );
            c.check_optional_number(
                obj,
                "rings",
                path,
                component,
                Some(2.0),
                Some(256.0),
                None,
                true,
            );
            if let Some(pos) = obj.get("position") {
                validate_position_source(c, pos, &format!("{path}.position"), component);
            }
        }
        "box" => {
            c.check_keys(obj, BOX_KEYS, path, component);
            c.require_key(obj, "size", path, component);
            c.require_key(obj, "pos", path, component);
            if let Some(size) = obj.get("size") {
                c.check_numbers(
                    size,
                    &format!("{path}.size"),
                    component,
                    Some(3),
                    None,
                    None,
                    Some(0.0),
                );
            }
            if let Some(pos) = obj.get("pos") {
                c.check_numbers(
                    pos,
                    &format!("{path}.pos"),
                    component,
                    Some(3),
                    None,
                    None,
                    None,
                );
            }
            if let Some(rot) = obj.get("rot") {
                if !rot.is_null() {
                    c.check_numbers(
                        rot,
                        &format!("{path}.rot"),
                        component,
                        Some(3),
                        None,
                        None,
                        None,
                    );
                }
            }
        }
        "coons" => {
            c.check_keys(obj, COONS_KEYS, path, component);
            for key in ["bottom", "top", "left", "right"] {
                c.require_key(obj, key, path, component);
                if let Some(edge) = obj.get(key) {
                    if let Some(arr) = c.check_array(edge, &format!("{path}.{key}"), component) {
                        if arr.len() < 2 {
                            c.error(
                                &format!("{path}.{key}"),
                                component,
                                "coons boundary needs at least 2 points",
                                Some(edge),
                                vec!["array of >= 2 xyz points".into()],
                            );
                        }
                        for (i, pt) in arr.iter().enumerate() {
                            c.check_numbers(
                                pt,
                                &format!("{path}.{key}[{i}]"),
                                component,
                                Some(3),
                                None,
                                None,
                                None,
                            );
                        }
                    }
                }
            }
            for key in ["columns", "rows"] {
                c.check_optional_number(
                    obj,
                    key,
                    path,
                    component,
                    Some(2.0),
                    Some(512.0),
                    None,
                    true,
                );
            }
            for key in ["u_samples", "v_samples"] {
                if let Some(v) = obj.get(key) {
                    if !v.is_null() {
                        c.check_numbers(
                            v,
                            &format!("{path}.{key}"),
                            component,
                            None,
                            Some(2),
                            None,
                            None,
                        );
                    }
                }
            }
            c.check_optional_number(
                obj,
                "thickness",
                path,
                component,
                Some(0.0),
                None,
                None,
                false,
            );
            c.check_optional_number(obj, "offset", path, component, None, None, None, false);
        }
        "rail_panel" => {
            c.check_keys(obj, RAIL_PANEL_KEYS, path, component);
            for key in ["left_edge", "right_edge"] {
                c.require_key(obj, key, path, component);
                if let Some(edge) = obj.get(key) {
                    if let Some(arr) = c.check_array(edge, &format!("{path}.{key}"), component) {
                        if arr.len() < 2 {
                            c.error(
                                &format!("{path}.{key}"),
                                component,
                                "rail panel edge needs at least 2 points",
                                Some(edge),
                                vec!["array of >= 2 xyz points".into()],
                            );
                        }
                        for (i, pt) in arr.iter().enumerate() {
                            c.check_numbers(
                                pt,
                                &format!("{path}.{key}[{i}]"),
                                component,
                                Some(3),
                                None,
                                None,
                                None,
                            );
                        }
                    }
                }
            }
            for key in ["columns", "rows"] {
                c.check_optional_number(
                    obj,
                    key,
                    path,
                    component,
                    Some(2.0),
                    Some(512.0),
                    None,
                    true,
                );
            }
            for key in ["u_samples", "v_samples"] {
                if let Some(v) = obj.get(key) {
                    if !v.is_null() {
                        c.check_numbers(
                            v,
                            &format!("{path}.{key}"),
                            component,
                            None,
                            Some(2),
                            None,
                            None,
                        );
                    }
                }
            }
            c.check_optional_number(
                obj,
                "thickness",
                path,
                component,
                Some(0.0),
                None,
                None,
                false,
            );
            c.check_optional_number(obj, "offset", path, component, None, None, None, false);
            c.check_optional_number(
                obj,
                "center_bulge",
                path,
                component,
                None,
                None,
                None,
                false,
            );
        }
        "fitted_plate" => check_fitted_plate(c, obj, path, component),
        "tailored_lower" => {
            let keys = &[
                "type",
                "layer",
                "clearance_mm",
                "thickness_mm",
                "ease_mm",
                "motion_fit",
            ];
            c.check_keys(obj, keys, path, component);
            check_motion_fit(c, obj, path, component);
            for &key in &keys[2..5] {
                c.require_key(obj, key, path, component);
            }
            c.required_tag(
                obj,
                "layer",
                path,
                component,
                "missing physical layer",
                "unknown lower layer",
                &["trousers", "boots"],
            );
            for (key, lo, hi) in [("clearance_mm", 1., 10.), ("thickness_mm", 0.1, 6.)] {
                c.check_optional_number(obj, key, path, component, Some(lo), Some(hi), None, false);
            }
            if let Some(ease) = obj.get("ease_mm") {
                c.check_numbers(
                    ease,
                    &format!("{path}.ease_mm"),
                    component,
                    Some(3),
                    None,
                    Some(0.),
                    None,
                );
            }
        }
        "tailored_arm" => {
            let keys = &[
                "type",
                "layer",
                "span",
                "clearance_mm",
                "thickness_mm",
                "ease_mm",
                "motion_fit",
            ];
            c.check_keys(obj, keys, path, component);
            check_motion_fit(c, obj, path, component);
            for &key in &keys[2..6] {
                c.require_key(obj, key, path, component);
            }
            c.required_tag(
                obj,
                "layer",
                path,
                component,
                "missing physical layer",
                "unknown arm layer",
                &["sleeve", "bracer"],
            );
            for (key, lo, hi) in [("clearance_mm", 1., 10.), ("thickness_mm", 0.1, 8.)] {
                c.check_optional_number(obj, key, path, component, Some(lo), Some(hi), None, false);
            }
            if let Some(span) = obj.get("span") {
                let at = format!("{path}.span");
                c.check_numbers(span, &at, component, Some(2), None, Some(0.), None);
            }
            if let Some(ease) = obj.get("ease_mm") {
                c.check_numbers(
                    ease,
                    &format!("{path}.ease_mm"),
                    component,
                    Some(3),
                    None,
                    Some(0.),
                    None,
                );
            }
        }
        "tailored_torso" => {
            let keys = &[
                "type",
                "layer",
                "clearance_mm",
                "thickness_mm",
                "ease_mm",
                "strap_width_mm",
                "plate_section",
                "motion_fit",
            ];
            c.check_keys(obj, keys, path, component);
            check_motion_fit(c, obj, path, component);
            for &key in &keys[2..6] {
                c.require_key(obj, key, path, component);
            }
            if obj.contains_key("plate_section") {
                c.required_tag(
                    obj,
                    "plate_section",
                    path,
                    component,
                    "missing plate section",
                    "unknown plate section",
                    &["chest", "abdomen"],
                );
            }
            c.required_tag(
                obj,
                "layer",
                path,
                component,
                "missing physical layer",
                "unknown torso layer",
                &["linen", "gambeson", "mail", "plate"],
            );
            if let Some(ease) = obj.get("ease_mm") {
                c.check_numbers(
                    ease,
                    &format!("{path}.ease_mm"),
                    component,
                    Some(3),
                    None,
                    Some(0.),
                    None,
                );
            }
            for (key, lo, hi) in [
                ("clearance_mm", 1., 15.),
                ("thickness_mm", 0.1, 20.),
                ("strap_width_mm", 18., 42.),
            ] {
                c.check_optional_number(obj, key, path, component, Some(lo), Some(hi), None, false);
            }
        }
        "surface_conforming_strip" => {
            c.check_keys(obj, SURFACE_CONFORMING_STRIP_KEYS, path, component);
            c.require_key(obj, "landmarks", path, component);
            c.require_key(obj, "width_mm", path, component);
            if let Some(landmarks) = obj.get("landmarks") {
                if !c.skip(landmarks) {
                    if let Some(arr) =
                        c.check_array(landmarks, &format!("{path}.landmarks"), component)
                    {
                        if arr.len() < 2 {
                            c.error(
                                &format!("{path}.landmarks"),
                                component,
                                "surface_conforming_strip needs at least two landmarks",
                                Some(landmarks),
                                vec!["array of >= 2 non-empty anchor names".into()],
                            );
                        }
                        for (i, item) in arr.iter().enumerate() {
                            c.check_string(
                                item,
                                &format!("{path}.landmarks[{i}]"),
                                component,
                                false,
                            );
                        }
                    }
                }
            }
            if let Some(v) = obj.get("target") {
                if !v.is_null() {
                    c.check_string(v, &format!("{path}.target"), component, false);
                    if !c.skip(v) && v.as_str().is_some_and(|s| s != "evaluated_body") {
                        c.error(
                            &format!("{path}.target"),
                            component,
                            "unsupported surface_conforming_strip target",
                            Some(v),
                            vec!["evaluated_body".into()],
                        );
                    }
                }
            }
            c.check_optional_number(
                obj,
                "width_mm",
                path,
                component,
                None,
                None,
                Some(0.0),
                false,
            );
            c.check_optional_number(
                obj,
                "clearance_mm",
                path,
                component,
                Some(0.0),
                None,
                None,
                false,
            );
            c.check_optional_number(
                obj,
                "thickness_mm",
                path,
                component,
                Some(0.0),
                None,
                None,
                false,
            );
            for key in ["columns", "rows"] {
                c.check_optional_number(
                    obj,
                    key,
                    path,
                    component,
                    Some(2.0),
                    Some(if key == "columns" { 256.0 } else { 512.0 }),
                    None,
                    true,
                );
            }
            c.check_optional_bool(obj, "inherit_skin_weights", path, component);
        }
        "surface_rivets" => {
            c.check_keys(obj, RIVETS_KEYS, path, component);
            for key in ["surface", "cols", "t_values", "radius"] {
                c.require_key(obj, key, path, component);
            }
            c.check_optional_string(obj, "surface", path, component, false);
            if let Some(v) = obj.get("cols") {
                c.check_numbers(
                    v,
                    &format!("{path}.cols"),
                    component,
                    None,
                    Some(1),
                    None,
                    None,
                );
            }
            if let Some(v) = obj.get("t_values") {
                c.check_numbers(
                    v,
                    &format!("{path}.t_values"),
                    component,
                    None,
                    Some(1),
                    None,
                    None,
                );
            }
            c.check_optional_number(obj, "offset", path, component, None, None, None, false);
            c.check_optional_number(obj, "radius", path, component, None, None, Some(0.0), false);
            c.check_optional_number(
                obj,
                "seg",
                path,
                component,
                Some(3.0),
                Some(256.0),
                None,
                true,
            );
            c.check_optional_number(
                obj,
                "rings",
                path,
                component,
                Some(2.0),
                Some(256.0),
                None,
                true,
            );
        }
        _ => {}
    }
}

fn validate_component(
    c: &mut Checker,
    comp_val: &Value,
    index: usize,
    materials: &BTreeSet<String>,
    ids: &mut BTreeSet<String>,
    mirror_ids: &mut BTreeSet<String>,
) {
    let path = format!("$.components[{index}]");
    let Some(comp) = c.check_object(comp_val, &path, None) else {
        return;
    };
    let component_id = comp.get("id").and_then(Value::as_str).map(str::to_string);
    let comp_label = component_id.as_deref();
    c.check_keys(comp, COMPONENT_KEYS, &path, comp_label);
    c.require_key(comp, "id", &path, comp_label);
    c.require_key(comp, "material", &path, comp_label);
    c.require_key(comp, "geometry", &path, comp_label);
    if let Some(id_val) = comp.get("id") {
        c.check_slug_value(id_val, &format!("{path}.id"), comp_label, "component id");
        if let Some(id) = id_val.as_str() {
            if !ids.insert(id.to_string()) {
                c.error(
                    &format!("{path}.id"),
                    comp_label,
                    format!("duplicate component id '{id}'"),
                    Some(id_val),
                    vec!["unique component id".into()],
                );
            }
        }
    }
    c.check_optional_bool(comp, "enabled", &path, comp_label);
    if let Some(mat_val) = comp.get("material") {
        let mat_path = format!("{path}.material");
        c.check_string(mat_val, &mat_path, comp_label, false);
        if !c.skip(mat_val) {
            if let Some(mat) = mat_val.as_str() {
                if !materials.contains(mat) {
                    c.error(
                        &mat_path,
                        comp_label,
                        format!("unknown material '{mat}'"),
                        Some(mat_val),
                        materials.iter().cloned().collect(),
                    );
                }
            }
        }
    }
    if let Some(anchor_val) = comp.get("anchor") {
        let p = format!("{path}.anchor");
        if let Some(anchor) = c.check_object(anchor_val, &p, comp_label) {
            c.check_keys(anchor, ANCHOR_KEYS, &p, comp_label);
            c.require_key(anchor, "type", &p, comp_label);
            if let Some(ty) = anchor.get("type") {
                if !c.skip(ty) && !ty.as_str().is_some_and(|s| ANCHOR_TYPES.contains(&s)) {
                    c.error(
                        &format!("{p}.type"),
                        comp_label,
                        "unsupported anchor type",
                        Some(ty),
                        ANCHOR_TYPES.iter().map(|s| s.to_string()).collect(),
                    );
                }
            }
            for key in ["joint", "region", "side", "notes", "layer", "deform_mode"] {
                c.check_optional_string(anchor, key, &p, comp_label, true);
            }
            if let Some(ids_val) = anchor.get("interface_ids") {
                c.check_string_array(ids_val, &format!("{p}.interface_ids"), comp_label);
            }
        }
    }
    if let Some(transform_val) = comp.get("transform") {
        let p = format!("{path}.transform");
        if let Some(tr) = c.check_object(transform_val, &p, comp_label) {
            c.check_keys(tr, TRANSFORM_KEYS, &p, comp_label);
            for key in ["translation", "rotation_euler_deg"] {
                if let Some(v) = tr.get(key) {
                    c.check_numbers(
                        v,
                        &format!("{p}.{key}"),
                        comp_label,
                        Some(3),
                        None,
                        None,
                        None,
                    );
                }
            }
            if let Some(scale) = tr.get("scale") {
                c.check_numbers(
                    scale,
                    &format!("{p}.scale"),
                    comp_label,
                    Some(3),
                    None,
                    None,
                    Some(0.0),
                );
            }
        }
    }
    if let Some(frame_val) = comp.get("frame") {
        let p = format!("{path}.frame");
        if let Some(frame) = c.check_object(frame_val, &p, comp_label) {
            c.check_keys(frame, FRAME_KEYS, &p, comp_label);
            c.require_key(frame, "source", &p, comp_label);
            if let Some(src) = frame.get("source") {
                if !c.skip(src) && !src.as_str().is_some_and(|s| FRAME_SOURCES.contains(&s)) {
                    c.error(
                        &format!("{p}.source"),
                        comp_label,
                        "unsupported frame source",
                        Some(src),
                        FRAME_SOURCES.iter().map(|s| s.to_string()).collect(),
                    );
                }
            }
            for key in ["proximal", "distal", "out_vec"] {
                c.require_key(frame, key, &p, comp_label);
            }
            for key in ["proximal", "distal"] {
                c.check_optional_string(frame, key, &p, comp_label, false);
            }
            if let Some(v) = frame.get("out_vec") {
                c.check_numbers(
                    v,
                    &format!("{p}.out_vec"),
                    comp_label,
                    Some(3),
                    None,
                    None,
                    None,
                );
            }
            for key in ["origin_shift", "ez_shift"] {
                c.check_optional_number(frame, key, &p, comp_label, None, None, None, false);
            }
            if let Some(origin_socket) = frame.get("origin_socket") {
                if !origin_socket.is_null() {
                    c.check_string(
                        origin_socket,
                        &format!("{p}.origin_socket"),
                        comp_label,
                        false,
                    );
                }
            }
        }
    }
    if let Some(mirror_val) = comp.get("mirror") {
        let p = format!("{path}.mirror");
        if let Some(mirror) = c.check_object(mirror_val, &p, comp_label) {
            c.check_keys(mirror, MIRROR_KEYS, &p, comp_label);
            c.require_key(mirror, "as_id", &p, comp_label);
            if let Some(axis) = mirror.get("axis") {
                if !c.skip(axis) && !axis.as_str().is_some_and(|s| MIRROR_AXES.contains(&s)) {
                    c.error(
                        &format!("{p}.axis"),
                        comp_label,
                        "unsupported mirror axis",
                        Some(axis),
                        MIRROR_AXES.iter().map(|s| s.to_string()).collect(),
                    );
                }
            }
            if let Some(as_id) = mirror.get("as_id") {
                c.check_slug_value(
                    as_id,
                    &format!("{p}.as_id"),
                    comp_label,
                    "mirror component id",
                );
                if let Some(s) = as_id.as_str() {
                    if component_id.as_deref() == Some(s) {
                        c.error(
                            &format!("{p}.as_id"),
                            comp_label,
                            "mirror as_id must differ from its component id",
                            Some(as_id),
                            vec!["a different unique component id".into()],
                        );
                    }
                    if !mirror_ids.insert(s.to_string()) || ids.contains(s) {
                        c.error(
                            &format!("{p}.as_id"),
                            comp_label,
                            format!("duplicate/generated mirror component id '{s}'"),
                            Some(as_id),
                            vec!["a different unique component id".into()],
                        );
                    }
                }
            }
        }
    }
    if let Some(geom_val) = comp.get("geometry") {
        validate_geometry(
            c,
            geom_val,
            &format!("{path}.geometry"),
            comp_label,
            GEOMETRY_TYPES,
        );
    }
    if let Some(defs_val) = comp.get("deformations") {
        let p = format!("{path}.deformations");
        if let Some(defs) = c.check_array(defs_val, &p, comp_label) {
            for (di, dv) in defs.iter().enumerate() {
                let dp = format!("{p}[{di}]");
                let Some(def) = c.check_object(dv, &dp, comp_label) else {
                    continue;
                };
                c.check_keys(def, DEFORMATION_KEYS, &dp, comp_label);
                if let Some(op) = c.required_tag(
                    def,
                    "op",
                    &dp,
                    comp_label,
                    "missing required property 'op'",
                    "unsupported deformation op",
                    &["bulge", "crease", "fold", "sag"],
                ) {
                    match op {
                        "bulge" => {
                            for key in ["center", "radius", "height"] {
                                c.require_key(def, key, &dp, comp_label);
                            }
                            if let Some(v) = def.get("center") {
                                c.check_numbers(
                                    v,
                                    &format!("{dp}.center"),
                                    comp_label,
                                    Some(3),
                                    None,
                                    None,
                                    None,
                                );
                            }
                            if let Some(v) = def.get("direction") {
                                c.check_numbers(
                                    v,
                                    &format!("{dp}.direction"),
                                    comp_label,
                                    Some(3),
                                    None,
                                    None,
                                    None,
                                );
                            }
                            c.check_optional_number(
                                def,
                                "radius",
                                &dp,
                                comp_label,
                                None,
                                None,
                                Some(0.0),
                                false,
                            );
                            c.check_optional_number(
                                def, "height", &dp, comp_label, None, None, None, false,
                            );
                        }
                        "crease" => {
                            for key in ["start", "end", "radius", "depth"] {
                                c.require_key(def, key, &dp, comp_label);
                            }
                            for key in ["start", "end", "direction"] {
                                if let Some(v) = def.get(key) {
                                    c.check_numbers(
                                        v,
                                        &format!("{dp}.{key}"),
                                        comp_label,
                                        Some(3),
                                        None,
                                        None,
                                        None,
                                    );
                                }
                            }
                            c.check_optional_number(
                                def,
                                "radius",
                                &dp,
                                comp_label,
                                None,
                                None,
                                Some(0.0),
                                false,
                            );
                            c.check_optional_number(
                                def, "depth", &dp, comp_label, None, None, None, false,
                            );
                        }
                        "fold" => {
                            for key in ["y_min", "y_max", "frequency", "amplitude"] {
                                c.require_key(def, key, &dp, comp_label);
                            }
                            for key in ["y_min", "y_max", "frequency", "amplitude", "phase_deg"] {
                                c.check_optional_number(
                                    def, key, &dp, comp_label, None, None, None, false,
                                );
                            }
                            if let Some(v) = def.get("direction") {
                                c.check_numbers(
                                    v,
                                    &format!("{dp}.direction"),
                                    comp_label,
                                    Some(3),
                                    None,
                                    None,
                                    None,
                                );
                            }
                        }
                        "sag" => {
                            for key in ["center", "radius", "drop"] {
                                c.require_key(def, key, &dp, comp_label);
                            }
                            for key in ["center", "drop"] {
                                if let Some(v) = def.get(key) {
                                    c.check_numbers(
                                        v,
                                        &format!("{dp}.{key}"),
                                        comp_label,
                                        Some(3),
                                        None,
                                        None,
                                        None,
                                    );
                                }
                            }
                            c.check_optional_number(
                                def,
                                "radius",
                                &dp,
                                comp_label,
                                None,
                                None,
                                Some(0.0),
                                false,
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if let Some(rig_val) = comp.get("rig") {
        let p = format!("{path}.rig");
        if let Some(rig) = c.check_object(rig_val, &p, comp_label) {
            c.check_keys(rig, COMPONENT_RIG_KEYS, &p, comp_label);
            c.required_tag(
                rig,
                "mode",
                &p,
                comp_label,
                "missing required property 'mode'",
                "unsupported rig mode",
                RIG_MODES,
            );
            for key in ["joint", "driving_joint", "parent_component"] {
                c.check_optional_string(rig, key, &p, comp_label, true);
            }
            c.check_optional_string(rig, "notes", &p, comp_label, true);
            if let Some(v) = rig.get("pivot") {
                if !v.is_null() {
                    c.check_numbers(
                        v,
                        &format!("{p}.pivot"),
                        comp_label,
                        Some(3),
                        None,
                        None,
                        None,
                    );
                }
            }
            if let Some(v) = rig.get("rotation_limits_deg") {
                c.check_numbers(
                    v,
                    &format!("{p}.rotation_limits_deg"),
                    comp_label,
                    Some(2),
                    None,
                    None,
                    None,
                );
            }
            if let Some(v) = rig.get("local_axes") {
                if let Some(arr) = c.check_array(v, &format!("{p}.local_axes"), comp_label) {
                    if arr.len() != 3 {
                        c.error(
                            &format!("{p}.local_axes"),
                            comp_label,
                            "local_axes needs 3 axis vectors",
                            Some(v),
                            vec!["array of 3 xyz vectors".into()],
                        );
                    }
                    for (ai, av) in arr.iter().enumerate() {
                        c.check_numbers(
                            av,
                            &format!("{p}.local_axes[{ai}]"),
                            comp_label,
                            Some(3),
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
            for key in ["chains", "landmarks"] {
                if let Some(v) = rig.get(key) {
                    c.check_string_array(v, &format!("{p}.{key}"), comp_label);
                }
            }
            c.check_optional_number(
                rig,
                "overlap_band_mm",
                &p,
                comp_label,
                None,
                None,
                None,
                false,
            );
            if let Some(regs) = rig.get("deform_regions") {
                if let Some(arr) = c.check_array(regs, &format!("{p}.deform_regions"), comp_label) {
                    for (ri, rv) in arr.iter().enumerate() {
                        let rp = format!("{p}.deform_regions[{ri}]");
                        if let Some(ro) = c.check_object(rv, &rp, comp_label) {
                            c.check_keys(ro, DEFORM_REGION_KEYS, &rp, comp_label);
                            for key in ["joint", "chain", "region"] {
                                c.check_optional_string(ro, key, &rp, comp_label, true);
                            }
                            c.check_optional_number(
                                ro, "weight", &rp, comp_label, None, None, None, false,
                            );
                            c.check_optional_number(
                                ro, "y_min", &rp, comp_label, None, None, None, false,
                            );
                            c.check_optional_number(
                                ro, "y_max", &rp, comp_label, None, None, None, false,
                            );
                            c.check_optional_number(
                                ro, "x_min", &rp, comp_label, None, None, None, false,
                            );
                            c.check_optional_number(
                                ro, "x_max", &rp, comp_label, None, None, None, false,
                            );
                        }
                    }
                }
            }
        }
    }
    if let Some(fit_val) = comp.get("fitting") {
        let p = format!("{path}.fitting");
        if let Some(fit) = c.check_object(fit_val, &p, comp_label) {
            c.check_keys(fit, FITTING_KEYS, &p, comp_label);
            c.required_tag(
                fit,
                "mode",
                &p,
                comp_label,
                "missing required property 'mode'",
                "unsupported fitting mode",
                FITTING_MODES,
            );
            c.check_optional_number(
                fit,
                "clearance_mm",
                &p,
                comp_label,
                Some(0.0),
                None,
                None,
                false,
            );
            c.check_optional_number(
                fit,
                "max_iterations",
                &p,
                comp_label,
                Some(1.0),
                Some(64.0),
                None,
                true,
            );
            c.check_optional_number(
                fit,
                "smoothing_iterations",
                &p,
                comp_label,
                Some(0.0),
                Some(16.0),
                None,
                true,
            );
        }
    }
    if let Some(decs_val) = comp.get("decorations") {
        let p = format!("{path}.decorations");
        if let Some(decs) = c.check_array(decs_val, &p, comp_label) {
            for (di, dec_val) in decs.iter().enumerate() {
                let dp = format!("{p}[{di}]");
                let Some(dec) = c.check_object(dec_val, &dp, comp_label) else {
                    continue;
                };
                c.check_keys(dec, DECORATION_KEYS, &dp, comp_label);
                c.require_key(dec, "geometry", &dp, comp_label);
                if let Some(id) = dec.get("id") {
                    if !id.is_null() {
                        c.check_string(id, &format!("{dp}.id"), comp_label, false);
                    }
                }
                if let Some(mat) = dec.get("material") {
                    if !mat.is_null() {
                        c.check_string(mat, &format!("{dp}.material"), comp_label, false);
                        if !c.skip(mat) {
                            if let Some(name) = mat.as_str() {
                                if !materials.contains(name) {
                                    c.error(
                                        &format!("{dp}.material"),
                                        comp_label,
                                        format!("unknown decoration material '{name}'"),
                                        Some(mat),
                                        materials.iter().cloned().collect(),
                                    );
                                }
                            }
                        }
                    }
                }
                if let Some(g) = dec.get("geometry") {
                    validate_geometry(
                        c,
                        g,
                        &format!("{dp}.geometry"),
                        comp_label,
                        DECORATION_TYPES,
                    );
                }
            }
        }
    }
    if let Some(tags) = comp.get("tags") {
        c.check_string_array(tags, &format!("{path}.tags"), comp_label);
    }
}

/// Validate a raw or resolved recipe value against the v1 recipe schema.
/// When `allow_placeholders` is true, `$parameter` values are accepted in
/// value positions while structure, keys and discriminator tags are checked.
pub fn validate_recipe_schema_value(raw: &Value, allow_placeholders: bool) -> Vec<Diagnostic> {
    let mut c = Checker::new(allow_placeholders, "recipe_schema");
    let Some(root) = c.check_object(raw, "$", None) else {
        return c.errors;
    };
    c.check_keys(root, TOP_LEVEL_KEYS, "$", None);
    c.require_key(root, "schema_version", "$", None);
    c.require_key(root, "id", "$", None);
    c.require_key(root, "materials", "$", None);
    c.require_key(root, "components", "$", None);
    if let Some(sv) = root.get("schema_version") {
        if !c.skip(sv) && sv.as_u64() != Some(RECIPE_SCHEMA_VERSION as u64) {
            c.error(
                "$.schema_version",
                None,
                format!("unsupported recipe schema_version (expected {RECIPE_SCHEMA_VERSION})"),
                Some(sv),
                vec![RECIPE_SCHEMA_VERSION.to_string()],
            );
        }
    }
    if let Some(id) = root.get("id") {
        c.check_slug_value(id, "$.id", None, "recipe id");
    }
    for key in ["name", "category", "description", "measurements"] {
        c.check_optional_string(root, key, "$", None, true);
    }
    c.check_optional_number(root, "revision", "$", None, Some(0.0), None, None, true);
    validate_parameter_defs(&mut c, raw);
    if let Some(pvs) = root.get("parameter_values") {
        if !pvs.is_object() && !c.skip(pvs) {
            c.error(
                "$.parameter_values",
                None,
                "expected a JSON object mapping parameter names to values",
                Some(pvs),
                vec!["object".into()],
            );
        }
    }
    validate_materials(&mut c, raw);
    let materials: BTreeSet<String> = root
        .get("materials")
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let mut texture_set_names = BTreeSet::new();
    if let Some(ts_val) = root.get("texture_sets") {
        if let Some(ts_map) = c.check_object(ts_val, "$.texture_sets", None) {
            for (name, def_val) in ts_map {
                let path = member_path("$.texture_sets", name);
                texture_set_names.insert(name.clone());
                c.check_slug_value(&Value::String(name.clone()), &path, None, "texture_set id");
                if let Some(def) = c.check_object(def_val, &path, None) {
                    c.check_keys(def, TEXTURE_SET_KEYS, &path, None);
                    c.require_key(def, "pattern", &path, None);
                    if let Some(pat) = def.get("pattern") {
                        if !c.skip(pat)
                            && !pat.as_str().is_some_and(|s| TEXTURE_PATTERNS.contains(&s))
                        {
                            c.error(
                                &format!("{path}.pattern"),
                                None,
                                "unsupported procedural texture pattern",
                                Some(pat),
                                TEXTURE_PATTERNS.iter().map(|s| s.to_string()).collect(),
                            );
                        }
                    }
                    c.check_optional_number(
                        def,
                        "size",
                        &path,
                        None,
                        Some(16.0),
                        Some(2048.0),
                        None,
                        true,
                    );
                    c.check_optional_number(def, "seed", &path, None, Some(0.0), None, None, true);
                    if let Some(rep) = def.get("repeat") {
                        c.check_numbers(
                            rep,
                            &format!("{path}.repeat"),
                            None,
                            Some(2),
                            None,
                            Some(0.001),
                            None,
                        );
                    }
                    for key in ["base_color", "secondary_color", "accent_color"] {
                        if let Some(v) = def.get(key) {
                            c.check_numbers(
                                v,
                                &format!("{path}.{key}"),
                                None,
                                Some(3),
                                None,
                                Some(0.0),
                                None,
                            );
                            if let Some(arr) = v.as_array() {
                                if arr.iter().any(|x| x.as_f64().is_some_and(|n| n > 1.0)) {
                                    c.error(
                                        &format!("{path}.{key}"),
                                        None,
                                        "color channels must be in [0, 1]",
                                        Some(v),
                                        vec!["array of 3 numbers in [0, 1]".into()],
                                    );
                                }
                            }
                        }
                    }
                    for key in ["roughness", "metallic"] {
                        c.check_optional_number(
                            def,
                            key,
                            &path,
                            None,
                            Some(0.0),
                            Some(1.0),
                            None,
                            false,
                        );
                    }
                    c.check_optional_number(
                        def,
                        "relief",
                        &path,
                        None,
                        Some(0.0),
                        Some(10.0),
                        None,
                        false,
                    );
                }
            }
        }
    }
    if let Some(mats) = root.get("materials").and_then(Value::as_object) {
        for (name, mat_val) in mats {
            if let Some(ts) = mat_val.get("texture_set").and_then(Value::as_str) {
                if !c.skip(mat_val.get("texture_set").unwrap()) && !texture_set_names.contains(ts) {
                    let rejected = Value::String(ts.to_string());
                    c.error(
                        &format!("{}.texture_set", member_path("$.materials", name)),
                        None,
                        format!("material '{name}' references unknown texture_set '{ts}'"),
                        Some(&rejected),
                        texture_set_names.iter().cloned().collect(),
                    );
                }
            }
        }
    }
    if let Some(rig_val) = root.get("equipment_rig") {
        if let Some(rig) = c.check_object(rig_val, "$.equipment_rig", None) {
            c.check_keys(rig, EQUIPMENT_RIG_KEYS, "$.equipment_rig", None);
            c.require_key(rig, "schema_version", "$.equipment_rig", None);
            c.require_key(rig, "contract", "$.equipment_rig", None);
            c.require_key(rig, "base_rig", "$.equipment_rig", None);
            if let Some(v) = rig.get("schema_version") {
                if !c.skip(v) && v.as_u64() != Some(1) {
                    c.error(
                        "$.equipment_rig.schema_version",
                        None,
                        "equipment_rig schema_version must be 1",
                        Some(v),
                        vec!["1".into()],
                    );
                }
            }
            for (key, expected) in [
                ("contract", "las_equipment_rig_v1"),
                ("base_rig", "LAS Humanoid v1"),
            ] {
                if let Some(v) = rig.get(key) {
                    if !c.skip(v) && v.as_str() != Some(expected) {
                        c.error(
                            &format!("$.equipment_rig.{key}"),
                            None,
                            format!("{key} must be '{expected}'"),
                            Some(v),
                            vec![expected.into()],
                        );
                    }
                }
            }
            c.check_optional_string(rig, "notes", "$.equipment_rig", None, true);
            if let Some(chains_val) = rig.get("auxiliary_chains") {
                if let Some(chains) =
                    c.check_array(chains_val, "$.equipment_rig.auxiliary_chains", None)
                {
                    for (ci, cv) in chains.iter().enumerate() {
                        let cp = format!("$.equipment_rig.auxiliary_chains[{ci}]");
                        if let Some(ch) = c.check_object(cv, &cp, None) {
                            c.check_keys(ch, AUX_CHAIN_KEYS, &cp, None);
                            for key in ["id", "parent"] {
                                c.require_key(ch, key, &cp, None);
                            }
                            if let Some(id) = ch.get("id") {
                                c.check_slug_value(
                                    id,
                                    &format!("{cp}.id"),
                                    None,
                                    "auxiliary chain id",
                                );
                            }
                            c.check_optional_string(ch, "parent", &cp, None, false);
                            c.check_optional_string(ch, "component", &cp, None, false);
                            c.check_optional_number(
                                ch,
                                "spokes",
                                &cp,
                                None,
                                Some(1.0),
                                Some(16.0),
                                None,
                                true,
                            );
                            if let Some(levels) = ch.get("levels") {
                                c.check_numbers(
                                    levels,
                                    &format!("{cp}.levels"),
                                    None,
                                    None,
                                    Some(2),
                                    Some(0.0),
                                    None,
                                );
                                if let Some(arr) = levels.as_array() {
                                    if arr.iter().any(|x| x.as_f64().is_some_and(|n| n > 1.0)) {
                                        c.error(
                                            &format!("{cp}.levels"),
                                            None,
                                            "chain levels must be normalized 0..1",
                                            Some(levels),
                                            vec!["array of numbers in [0, 1]".into()],
                                        );
                                    }
                                }
                            }
                            if let Some(lm) = ch.get("landmarks") {
                                c.check_string_array(lm, &format!("{cp}.landmarks"), None);
                            }
                            c.check_optional_number(
                                ch,
                                "radius_scale",
                                &cp,
                                None,
                                Some(0.001),
                                None,
                                None,
                                false,
                            );
                            c.check_optional_string(ch, "notes", &cp, None, true);
                        }
                    }
                }
            }
            if let Some(sockets_val) = rig.get("attachment_sockets") {
                if let Some(sockets) =
                    c.check_array(sockets_val, "$.equipment_rig.attachment_sockets", None)
                {
                    for (si, sv) in sockets.iter().enumerate() {
                        let sp = format!("$.equipment_rig.attachment_sockets[{si}]");
                        if let Some(sock) = c.check_object(sv, &sp, None) {
                            c.check_keys(sock, ATTACHMENT_SOCKET_KEYS, &sp, None);
                            for key in ["id", "joint"] {
                                c.require_key(sock, key, &sp, None);
                            }
                            if let Some(id) = sock.get("id") {
                                c.check_slug_value(
                                    id,
                                    &format!("{sp}.id"),
                                    None,
                                    "attachment socket id",
                                );
                            }
                            c.check_optional_string(sock, "joint", &sp, None, false);
                            c.check_optional_string(sock, "socket", &sp, None, false);
                            c.check_optional_string(sock, "notes", &sp, None, true);
                        }
                    }
                }
            }
        }
    }
    if let Some(components_val) = root.get("components") {
        if let Some(comps) = c.check_array(components_val, "$.components", None) {
            if comps.is_empty() {
                c.error(
                    "$.components",
                    None,
                    "recipe must define at least one component",
                    Some(components_val),
                    vec!["array with 1..=256 components".into()],
                );
            } else if comps.len() > MAX_COMPONENTS {
                c.error(
                    "$.components",
                    None,
                    format!(
                        "recipe has {} components, maximum is {MAX_COMPONENTS}",
                        comps.len()
                    ),
                    Some(&json!(comps.len())),
                    vec![format!("at most {MAX_COMPONENTS} components")],
                );
            }
            let mut ids = BTreeSet::new();
            let mut mirror_ids = BTreeSet::new();
            for (i, comp) in comps.iter().enumerate() {
                validate_component(&mut c, comp, i, &materials, &mut ids, &mut mirror_ids);
            }
        }
    }
    c.errors
        .extend(crate::prop_schema::diagnose(raw, allow_placeholders));
    c.errors
}

fn validate_param_value(
    value: &Value,
    def: &Map<String, Value>,
    path: &str,
    errors: &mut Vec<Diagnostic>,
) {
    let kind = def.get("type").and_then(Value::as_str).unwrap_or("number");
    let mut bad = |message: String, supported: Vec<String>| {
        errors.push(Diagnostic::at_path(
            "parameter_resolution",
            path,
            None,
            message,
            Some(value),
            supported,
        ));
    };
    match kind {
        "number" => {
            let Some(n) = value.as_f64() else {
                bad(
                    "parameter value must be a number".into(),
                    vec!["number".into()],
                );
                return;
            };
            if !n.is_finite() {
                bad(
                    "parameter value must be finite".into(),
                    vec!["finite number".into()],
                );
                return;
            }
            check_param_range(value, n, def, path, errors);
        }
        "integer" => {
            let Some(n) = value.as_f64() else {
                bad(
                    "parameter value must be an integer".into(),
                    vec!["integer".into()],
                );
                return;
            };
            if value.as_i64().is_none() && value.as_u64().is_none() {
                bad(
                    "parameter value must be an integer".into(),
                    vec!["integer".into()],
                );
                return;
            }
            check_param_range(value, n, def, path, errors);
        }
        "color" => {
            let Some(arr) = value.as_array() else {
                bad(
                    "color parameter must be an array of 3 linear RGB numbers".into(),
                    vec!["array of 3 numbers in [0, 1]".into()],
                );
                return;
            };
            if arr.len() != 3
                || arr.iter().any(|v| {
                    v.as_f64()
                        .is_none_or(|n| !n.is_finite() || !(0.0..=1.0).contains(&n))
                })
            {
                bad(
                    "color parameter must contain 3 finite numbers in [0, 1]".into(),
                    vec!["array of 3 numbers in [0, 1]".into()],
                );
            }
        }
        other => bad(
            format!("unsupported parameter type '{other}'"),
            PARAMETER_TYPES.iter().map(|s| s.to_string()).collect(),
        ),
    }
}

fn check_param_range(
    value: &Value,
    n: f64,
    def: &Map<String, Value>,
    path: &str,
    errors: &mut Vec<Diagnostic>,
) {
    let min = def.get("min").and_then(Value::as_f64);
    let max = def.get("max").and_then(Value::as_f64);
    if min.is_some_and(|lo| n < lo) || max.is_some_and(|hi| n > hi) {
        let expected = match (min, max) {
            (Some(lo), Some(hi)) => format!("number in [{lo}, {hi}]"),
            (Some(lo), None) => format!("number >= {lo}"),
            (None, Some(hi)) => format!("number <= {hi}"),
            (None, None) => "number".into(),
        };
        errors.push(Diagnostic::at_path(
            "parameter_resolution",
            path,
            None,
            format!("parameter value {n} is outside its declared range"),
            Some(value),
            vec![expected],
        ));
    }
}

fn substitute_with_path(
    value: &mut Value,
    context: &BTreeMap<String, Value>,
    path: &str,
    errors: &mut Vec<Diagnostic>,
) {
    match value {
        Value::String(s) => {
            if let Some(name) = s.strip_prefix('$') {
                if let Some(replacement) = context.get(name) {
                    *value = replacement.clone();
                } else {
                    errors.push(Diagnostic::at_path(
                        "parameter_resolution",
                        path,
                        None,
                        format!("unknown recipe parameter '${name}'"),
                        Some(&Value::String(s.clone())),
                        context.keys().cloned().collect(),
                    ));
                }
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter_mut().enumerate() {
                substitute_with_path(item, context, &format!("{path}[{i}]"), errors);
            }
        }
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                substitute_with_path(item, context, &member_path(path, key), errors);
            }
        }
        _ => {}
    }
}

fn resolve_parameters(raw: &Value) -> Result<Value, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut context = BTreeMap::<String, Value>::new();
    let empty = Map::new();
    let raw_params = raw
        .get("parameters")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    for (name, def_val) in raw_params {
        let path = member_path("$.parameters", name);
        let Some(def) = def_val.as_object() else {
            continue; // schema phase reports malformed definitions first
        };
        let kind = def.get("type").and_then(Value::as_str).unwrap_or("number");
        let default = match def.get("default") {
            Some(v) => v,
            None => {
                errors.push(Diagnostic::at_path(
                    "parameter_resolution",
                    format!("{path}.default"),
                    None,
                    format!("parameter '{name}' has no default value"),
                    None,
                    vec![kind.to_string()],
                ));
                continue;
            }
        };
        let before = errors.len();
        validate_param_value(default, def, &format!("{path}.default"), &mut errors);
        if errors.len() != before {
            continue;
        }
        if let (Some(min), Some(max)) = (
            def.get("min").and_then(Value::as_f64),
            def.get("max").and_then(Value::as_f64),
        ) {
            if min > max {
                errors.push(Diagnostic::at_path(
                    "parameter_resolution",
                    path,
                    None,
                    format!("parameter min {min} is greater than max {max}"),
                    Some(def_val),
                    vec!["min <= max".into()],
                ));
                continue;
            }
        }
        context.insert(name.clone(), default.clone());
    }
    let raw_values = raw.get("parameter_values").and_then(Value::as_object);
    if let Some(values) = raw_values {
        for (name, value) in values {
            let path = member_path("$.parameter_values", name);
            let Some(def_val) = raw_params.get(name) else {
                errors.push(Diagnostic::at_path(
                    "parameter_resolution",
                    &path,
                    None,
                    format!("unknown parameter override '{name}'"),
                    Some(value),
                    context.keys().cloned().collect(),
                ));
                continue;
            };
            let Some(def) = def_val.as_object() else {
                continue;
            };
            let before = errors.len();
            validate_param_value(value, def, &path, &mut errors);
            if errors.len() == before {
                context.insert(name.clone(), value.clone());
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut resolved = raw.clone();
    for (section, path) in [
        ("materials", "$.materials"),
        ("components", "$.components"),
        ("metadata", "$.metadata"),
        ("texture_sets", "$.texture_sets"),
    ] {
        if let Some(value) = resolved.get_mut(section) {
            substitute_with_path(value, &context, path, &mut errors);
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(resolved)
}

fn vec_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn vec_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn vec_len(a: [f64; 3]) -> f64 {
    vec_dot(a, a).sqrt()
}
fn vec3_value(v: &Value) -> Option<[f64; 3]> {
    let arr = v.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}

fn validate_anatomical_references(
    resolved: &Value,
    measurements: &Measurements,
    body: Option<&BodySurfaceContext>,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let joints: Vec<String> = measurements.joints.keys().cloned().collect();
    if let Some(expected) = resolved.get("measurements").and_then(Value::as_str) {
        if !expected.is_empty() && expected != measurements.id {
            errors.push(Diagnostic::at_path(
                "anatomical_references",
                "$.measurements",
                None,
                format!(
                    "recipe expects measurement contract '{expected}', current body provides '{}'",
                    measurements.id
                ),
                Some(&Value::String(expected.to_string())),
                vec![measurements.id.clone()],
            ));
        }
    }
    let Some(comps) = resolved.get("components").and_then(Value::as_array) else {
        return errors;
    };
    for (i, comp) in comps.iter().enumerate() {
        let comp_id = comp.get("id").and_then(Value::as_str);
        let base = format!("$.components[{i}]");
        if let Some(anchor) = comp.get("anchor").and_then(Value::as_object) {
            let kind = anchor.get("type").and_then(Value::as_str).unwrap_or("");
            if let Some(joint) = anchor.get("joint").and_then(Value::as_str) {
                if !measurements.joints.contains_key(joint) {
                    errors.push(Diagnostic::at_path(
                        "anatomical_references",
                        format!("{base}.anchor.joint"),
                        comp_id,
                        format!("unknown anatomical joint '{joint}'"),
                        Some(&Value::String(joint.to_string())),
                        joints.clone(),
                    ));
                }
            } else if kind == "anatomical_joint" {
                errors.push(Diagnostic::at_path(
                    "anatomical_references",
                    format!("{base}.anchor.joint"),
                    comp_id,
                    "anatomical_joint anchor requires a joint name",
                    anchor.get("type"),
                    joints.clone(),
                ));
            }
        }
        if let Some(frame) = comp.get("frame").and_then(Value::as_object) {
            let source = frame.get("source").and_then(Value::as_str).unwrap_or("");
            if source == "limb_frame" {
                let proximal = frame.get("proximal").and_then(Value::as_str);
                let distal = frame.get("distal").and_then(Value::as_str);
                for (key, joint) in [("proximal", proximal), ("distal", distal)] {
                    if let Some(name) = joint {
                        if !measurements.joints.contains_key(name) {
                            errors.push(Diagnostic::at_path(
                                "anatomical_references",
                                format!("{base}.frame.{key}"),
                                comp_id,
                                format!("unknown limb-frame joint '{name}'"),
                                Some(&Value::String(name.to_string())),
                                joints.clone(),
                            ));
                        }
                    }
                }
                if let (Some(a), Some(b)) = (proximal, distal) {
                    if a == b {
                        errors.push(Diagnostic::at_path(
                            "anatomical_references",
                            format!("{base}.frame.distal"),
                            comp_id,
                            "limb_frame proximal and distal joints must differ",
                            Some(&Value::String(b.to_string())),
                            vec!["a different joint from $.frame.proximal".into()],
                        ));
                    } else if let (Some(p0), Some(p1)) =
                        (measurements.joints.get(a), measurements.joints.get(b))
                    {
                        let axis = vec_sub(*p1, *p0);
                        if vec_len(axis) <= 1e-9 {
                            errors.push(Diagnostic::at_path(
                                "anatomical_references",
                                format!("{base}.frame"),
                                comp_id,
                                format!("degenerate limb frame {a}->{b}"),
                                Some(&Value::String(a.to_string())),
                                vec!["two distinct joints with non-zero separation".into()],
                            ));
                        } else if let Some(out) = frame.get("out_vec").and_then(vec3_value) {
                            let out_len = vec_len(out);
                            let axis_len = vec_len(axis);
                            let proj = vec_dot(out, axis) / axis_len;
                            let residual = vec_sub(
                                out,
                                [
                                    axis[0] / axis_len * proj,
                                    axis[1] / axis_len * proj,
                                    axis[2] / axis_len * proj,
                                ],
                            );
                            if out_len <= 1e-9 || vec_len(residual) <= 1e-9 {
                                errors.push(Diagnostic::at_path(
                                    "anatomical_references",
                                    format!("{base}.frame.out_vec"),
                                    comp_id,
                                    "limb frame out_vec is zero or parallel to the proximal->distal joint axis",
                                    frame.get("out_vec"),
                                    vec!["non-zero vector not parallel to the joint axis".into()],
                                ));
                            }
                        }
                    }
                }
            }
        }
        if let Some(geom) = comp.get("geometry").and_then(Value::as_object) {
            if geom.get("type").and_then(Value::as_str) == Some("surface_conforming_strip") {
                if let Some(landmarks) = geom.get("landmarks").and_then(Value::as_array) {
                    if let Some(body) = body {
                        match BodySurfaceIndex::new(body, measurements) {
                            Ok(index) => {
                                for (li, anchor) in landmarks.iter().enumerate() {
                                    if let Some(name) = anchor.as_str() {
                                        if let Err(err) = index.resolve_anchor(name, measurements) {
                                            errors.push(Diagnostic::at_path(
                                                "anatomical_references",
                                                format!("{base}.geometry.landmarks[{li}]"),
                                                comp_id,
                                                format!("{err:#}"),
                                                Some(anchor),
                                                crate::body_surface::SEMANTIC_ANCHORS
                                                    .iter()
                                                    .map(|s| s.to_string())
                                                    .collect(),
                                            ));
                                        }
                                    }
                                }
                            }
                            Err(err) => errors.push(Diagnostic::at_path(
                                "anatomical_references",
                                format!("{base}.geometry"),
                                comp_id,
                                format!("evaluated body surface context invalid: {err:#}"),
                                None,
                                Vec::new(),
                            )),
                        }
                    } else {
                        // Without body context, semantic anchor names are
                        // validated later at generation time; schema still
                        // requires non-empty strings.
                        for (li, anchor) in landmarks.iter().enumerate() {
                            if anchor.as_str().is_some_and(|s| s.trim().is_empty()) {
                                errors.push(Diagnostic::at_path(
                                    "anatomical_references",
                                    format!("{base}.geometry.landmarks[{li}]"),
                                    comp_id,
                                    "surface_conforming_strip landmark must not be empty",
                                    Some(anchor),
                                    Vec::new(),
                                ));
                            }
                        }
                    }
                }
            }
        }
        if let Some(rig) = comp.get("rig").and_then(Value::as_object) {
            for key in ["joint", "driving_joint"] {
                if let Some(j) = rig.get(key).and_then(Value::as_str) {
                    if !measurements.joints.contains_key(j) && !j.starts_with("las_equip.") {
                        errors.push(Diagnostic::at_path(
                            "anatomical_references",
                            format!("{base}.rig.{key}"),
                            comp_id,
                            format!("unknown rig joint '{j}'"),
                            Some(&Value::String(j.to_string())),
                            joints.clone(),
                        ));
                    }
                }
            }
            if let Some(regs) = rig.get("deform_regions").and_then(Value::as_array) {
                for (ri, r) in regs.iter().enumerate() {
                    if let Some(j) = r.get("joint").and_then(Value::as_str) {
                        if !measurements.joints.contains_key(j) && !j.starts_with("las_equip.") {
                            errors.push(Diagnostic::at_path(
                                "anatomical_references",
                                format!("{base}.rig.deform_regions[{ri}].joint"),
                                comp_id,
                                format!("unknown rig deform-region joint '{j}'"),
                                Some(&Value::String(j.to_string())),
                                joints.clone(),
                            ));
                        }
                    }
                }
            }
        }
    }
    errors
}

fn find_component_index(raw: &Value, id: &str) -> Option<usize> {
    raw.get("components")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .position(|c| c.get("id").and_then(Value::as_str) == Some(id))
        })
}

fn component_from_message(message: &str) -> Option<String> {
    let marker = "component '";
    let start = message.find(marker)? + marker.len();
    let rest = &message[start..];
    let end = rest.find('\'')?;
    Some(rest[..end].to_string())
}

fn geometry_error_diagnostic(raw: &Value, err: &anyhow::Error) -> Diagnostic {
    let message = format!("{err:#}");
    let component = component_from_message(&message);
    let path = component
        .as_deref()
        .and_then(|id| find_component_index(raw, id))
        .map(|i| format!("$.components[{i}]"));
    let mut d = Diagnostic::at_path(
        "geometry_generation",
        path.unwrap_or_else(|| "$.components".into()),
        component.as_deref(),
        message,
        None,
        Vec::new(),
    );
    d.hint = Some(
        "Check geometry section rows, fit parameters and generated surface/path references.".into(),
    );
    d
}

fn mesh_validation_diagnostics(out: &GenerationOutput, raw: &Value) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let comp_for = |name: &str| -> Option<(Option<usize>, Option<String>)> {
        let c = out
            .components
            .iter()
            .find(|c| c.meshes.iter().any(|m| m == name));
        c.map(|c| (find_component_index(raw, &c.id), Some(c.id.clone())))
    };
    if !out.validation.ok {
        for diag in &out.validation.per_mesh {
            let mut issues = Vec::new();
            if diag.degenerate_triangles > 0 {
                issues.push(format!(
                    "{} degenerate triangles",
                    diag.degenerate_triangles
                ));
            }
            if diag.nonmanifold_edges > 0 {
                issues.push(format!("{} non-manifold edges", diag.nonmanifold_edges));
            }
            if diag.position_nonfinite > 0 || diag.normal_nonfinite > 0 || diag.uv_nonfinite > 0 {
                issues.push(format!(
                    "non-finite data (position {}, normal {}, uv {})",
                    diag.position_nonfinite, diag.normal_nonfinite, diag.uv_nonfinite
                ));
            }
            for warning in &diag.warnings {
                if !issues.iter().any(|s| s.contains(warning)) {
                    issues.push(warning.clone());
                }
            }
            if issues.is_empty() {
                continue;
            }
            let (idx, component) = comp_for(&diag.name).unwrap_or((None, None));
            let path = idx
                .map(|i| format!("$.components[{i}].geometry"))
                .unwrap_or_else(|| "$.components".into());
            let mut d = Diagnostic::at_path(
                "mesh_validation",
                path,
                component.as_deref(),
                format!(
                    "mesh '{}' failed validation: {}",
                    diag.name,
                    issues.join("; ")
                ),
                None,
                Vec::new(),
            );
            d.hint = Some("Inspect geometry profiles/thickness/tessellation; generated assets must pass mesh validation before preview.".into());
            errors.push(d);
        }
        if errors.is_empty() && !out.validation.warnings.is_empty() {
            errors.push(Diagnostic::at_path(
                "mesh_validation",
                "$.components",
                None,
                format!(
                    "mesh validation failed: {}",
                    out.validation.warnings.join("; ")
                ),
                None,
                Vec::new(),
            ));
        }
        if errors.is_empty() {
            errors.push(Diagnostic::at_path(
                "mesh_validation",
                "$.components",
                None,
                "mesh validation failed",
                None,
                Vec::new(),
            ));
        }
    }
    errors
}

fn failed_result(base: ValidationResult, diagnostics: Vec<Diagnostic>) -> ValidationResult {
    let first = diagnostics.first().cloned();
    let category = first.as_ref().map(|d| d.category.clone());
    let message = first.map(|d| d.message.clone());
    ValidationResult {
        ok: false,
        status: "invalid".into(),
        category,
        message,
        diagnostics,
        ..base
    }
}

fn base_result(input_bytes: usize, input_sha256: String) -> ValidationResult {
    ValidationResult {
        ok: false,
        status: "invalid".into(),
        category: None,
        message: None,
        input_bytes,
        input_sha256,
        recipe_id: None,
        recipe_sha256: None,
        diagnostics: Vec::new(),
        warnings: Vec::new(),
        generated: None,
        preview: None,
    }
}

/// Build a structured failure when a request cannot be resolved before recipe
/// validation (for example an unknown template id).
pub fn failure_for_message(message: impl Into<String>, category: &str) -> ValidationResult {
    let d = Diagnostic::simple(category, message);
    failed_result(base_result(0, String::new()), vec![d])
}

/// Build a JSON syntax failure for a request body that is not valid UTF-8.
pub fn invalid_utf8_result(bytes: &[u8]) -> ValidationResult {
    let mut d = Diagnostic::simple(
        "json_syntax",
        format!("request body is not valid UTF-8 ({} bytes)", bytes.len()),
    );
    d.hint = Some("Recipe JSON files must be UTF-8 encoded.".into());
    failed_result(base_result(bytes.len(), sha256_hex(bytes)), vec![d])
}

/// Validate an already-parsed recipe value. The optional source text is only
/// used for lossless input hashing/echo metadata; validation uses the value.
pub fn validate_recipe_value_with_output(
    raw: &Value,
    measurements: &Measurements,
    source_text: Option<&str>,
    include_preview: bool,
) -> (ValidationResult, Option<GenerationOutput>) {
    validate_recipe_value_with_output_with_body(
        raw,
        measurements,
        None,
        source_text,
        include_preview,
    )
}

pub fn validate_recipe_value_with_output_with_body(
    raw: &Value,
    measurements: &Measurements,
    body: Option<&BodySurfaceContext>,
    source_text: Option<&str>,
    include_preview: bool,
) -> (ValidationResult, Option<GenerationOutput>) {
    validate_over(raw, measurements, body, source_text, include_preview, None)
}

/// Validate and return exactly the fitted output that will be installed.
pub fn validate_over(
    raw: &Value,
    measurements: &Measurements,
    body: Option<&BodySurfaceContext>,
    source_text: Option<&str>,
    include_preview: bool,
    inner: Option<&crate::mesh::RenderMesh>,
) -> (ValidationResult, Option<GenerationOutput>) {
    validate_within(
        raw,
        measurements,
        body,
        source_text,
        include_preview,
        inner,
        None,
    )
}

/// As `validate_over`, with the poses and layers rigid plates must clear.
pub fn validate_within(
    raw: &Value,
    measurements: &Measurements,
    body: Option<&BodySurfaceContext>,
    source_text: Option<&str>,
    include_preview: bool,
    inner: Option<&crate::mesh::RenderMesh>,
    world: Option<&crate::rigid_armor::FitWorld>,
) -> (ValidationResult, Option<GenerationOutput>) {
    let (bytes, hash) = match source_text {
        Some(text) => (text.len(), sha256_hex(text.as_bytes())),
        None => {
            let bytes = serde_json::to_vec(raw).unwrap_or_default();
            (bytes.len(), sha256_hex(&bytes))
        }
    };
    let mut result = base_result(bytes, hash);
    if let Some(id) = raw.get("id").and_then(Value::as_str) {
        result.recipe_id = Some(id.to_string());
    }
    let schema_pre = validate_recipe_schema_value(raw, true);
    if !schema_pre.is_empty() {
        return (failed_result(result, schema_pre), None);
    }
    let resolved = match resolve_parameters(raw) {
        Ok(v) => v,
        Err(errs) => return (failed_result(result, errs), None),
    };
    let schema_full = validate_recipe_schema_value(&resolved, false);
    if !schema_full.is_empty() {
        return (failed_result(result, schema_full), None);
    }
    let anatomical = validate_anatomical_references(&resolved, measurements, body);
    if !anatomical.is_empty() {
        return (failed_result(result, anatomical), None);
    }
    let output = match generate_within(raw, measurements, body, inner, world) {
        Ok(o) => o,
        Err(e) => {
            return (
                failed_result(result, vec![geometry_error_diagnostic(raw, &e)]),
                None,
            );
        }
    };
    let mesh_errors = mesh_validation_diagnostics(&output, raw);
    if !mesh_errors.is_empty() {
        return (failed_result(result, mesh_errors), None);
    }
    result.ok = true;
    result.status = "valid".into();
    result.category = None;
    result.message = None;
    result.recipe_id = Some(output.id.clone());
    result.recipe_sha256 = Some(output.recipe_sha256.clone());
    result.warnings = output
        .validation
        .warnings
        .iter()
        .map(|w| format!("mesh_validation: {w}"))
        .collect();
    let v = &output.validation;
    result.generated = Some(json!({
        "id": output.id,
        "name": output.name,
        "category": output.category,
        "revision": output.revision,
        "generator_version": output.generator_version,
        "recipe_sha256": output.recipe_sha256,
        "meshes": v.meshes,
        "components": v.components,
        "materials": v.materials,
        "triangles": v.total_triangles,
        "vertices": v.total_vertices,
        "bounds_mm": v.bounds_mm,
        "degenerate_triangles": v.total_degenerate_triangles,
        "nonmanifold_edges": v.total_nonmanifold_edges,
        "boundary_edges": v.total_boundary_edges,
        "winding_conflicts": v.total_winding_conflicts,
        "uv_zero_area_triangles": v.total_uv_zero_area_triangles,
        "nonfinite": v.total_nonfinite,
        "validation_ok": v.ok,
        "gates": output.gates,
    }));
    if include_preview {
        result.preview = Some(preview_json(&output));
    }
    (result, Some(output))
}

/// Validate raw recipe JSON text: syntax, schema, parameters, anatomy,
/// geometry generation and mesh validation.
pub fn validate_recipe_text_with_output(
    text: &str,
    measurements: &Measurements,
    include_preview: bool,
) -> (ValidationResult, Option<GenerationOutput>) {
    validate_recipe_text_with_output_with_body(text, measurements, None, include_preview)
}

pub fn validate_recipe_text_with_output_with_body(
    text: &str,
    measurements: &Measurements,
    body: Option<&BodySurfaceContext>,
    include_preview: bool,
) -> (ValidationResult, Option<GenerationOutput>) {
    let parse_text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed = match serde_json::from_str::<Value>(parse_text) {
        Ok(v) => v,
        Err(e) => {
            let result = base_result(text.len(), sha256_hex(text.as_bytes()));
            return (
                failed_result(result, vec![syntax_diagnostic(parse_text, &e)]),
                None,
            );
        }
    };
    validate_recipe_value_with_output_with_body(
        &parsed,
        measurements,
        body,
        Some(text),
        include_preview,
    )
}

pub fn validate_recipe_text(text: &str, measurements: &Measurements) -> ValidationResult {
    validate_recipe_text_with_output(text, measurements, false).0
}

pub fn validate_recipe_value(raw: &Value, measurements: &Measurements) -> ValidationResult {
    validate_recipe_value_with_output(raw, measurements, None, false).0
}

/// Validate a standalone mesh validation report for a recipe-shaped response
/// without regenerating geometry. Useful for tests/consumers classifying
/// precomputed reports.
pub fn classify_mesh_report(
    report: &crate::validate::ValidationReport,
    raw: &Value,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    if report.ok {
        return errors;
    }
    for diag in &report.per_mesh {
        let mut issues = Vec::new();
        if diag.degenerate_triangles > 0 {
            issues.push(format!(
                "{} degenerate triangles",
                diag.degenerate_triangles
            ));
        }
        if diag.nonmanifold_edges > 0 {
            issues.push(format!("{} non-manifold edges", diag.nonmanifold_edges));
        }
        if diag.position_nonfinite > 0 || diag.normal_nonfinite > 0 || diag.uv_nonfinite > 0 {
            issues.push("non-finite data".into());
        }
        if issues.is_empty() {
            continue;
        }
        let component = raw
            .get("components")
            .and_then(Value::as_array)
            .and_then(|comps| {
                comps.iter().find_map(|c| {
                    let id = c.get("id").and_then(Value::as_str)?;
                    (diag.name == id || diag.name.starts_with(&format!("{id}_")))
                        .then(|| id.to_string())
                })
            });
        let mut d = Diagnostic::at_path(
            "mesh_validation",
            "$.components",
            component.as_deref(),
            format!(
                "mesh '{}' failed validation: {}",
                diag.name,
                issues.join("; ")
            ),
            None,
            Vec::new(),
        );
        d.component = component;
        errors.push(d);
    }
    errors
}
