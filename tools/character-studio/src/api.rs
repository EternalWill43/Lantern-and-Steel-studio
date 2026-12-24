//! Localhost-only HTTP server and JSON API for Character Studio.

use crate::animation::{AnimationClip, clip_summary};
use crate::assets::AssetPack;
use crate::export::{export_obj, export_state_json};
use crate::glb::{GlbAnimation, export_glb, export_glb_with_animations};
use crate::landmarks::build_landmark_report;
use crate::morph::{Evaluation, evaluate};
use crate::preset::{API_VERSION, CharacterState, SCHEMA_VERSION};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 256 * 1024;
const MAX_IMPORT_BODY_BYTES: usize = 64 * 1024 * 1024;
const MAX_ASSETGEN_BODY_BYTES: usize = las_assetgen::schema::MAX_RECIPE_BYTES + 256 * 1024;

const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLE_CSS: &str = include_str!("../web/style.css");
const APP_JS: &str = include_str!("../web/app.js");
const ANIMATION_STUDIO_HTML: &str = include_str!("../web/animation_studio.html");
const ANIMATION_STUDIO_JS: &str = include_str!("../web/animation_studio.js");
const STUDIO_CSS: &str = include_str!("../web/studio.css");
const COMBAT_LAYERS_JS: &str = include_str!("../web/combat_layers.js");
const POSE_COMPOSE_JS: &str = include_str!("../web/pose_compose.js");
const CUSTOM_MODELS_HTML: &str = include_str!("../web/custom_models.html");
const CUSTOM_MODELS_JS: &str = include_str!("../web/custom_models.js");
const CUSTOM_MODELS_CSS: &str = include_str!("../web/custom_models.css");
const ASSET_GENERATOR_HTML: &str = include_str!("../web/asset_generator.html");
const ASSET_GENERATOR_JS: &str = include_str!("../web/asset_generator.js");
const ASSET_GENERATOR_CSS: &str = include_str!("../web/asset_generator.css");
const EQUIPMENT_STUDIO_HTML: &str = include_str!("../web/equipment_studio.html");
const EQUIPMENT_STUDIO_JS: &str = include_str!("../web/equipment_studio.js");
const EQUIPMENT_STUDIO_CSS: &str = include_str!("../web/equipment_studio.css");
const THREE_JS: &[u8] = include_bytes!("../web/vendor/three.min.js");
const THREE_LICENSE: &str = include_str!("../web/vendor/THREE-LICENSE.txt");

pub struct AppState {
    pub pack: AssetPack,
    /// Uploaded/retargeted Mixamo animation clips (source FBX files remain
    /// untouched; derived clips are mirrored to local gzip JSON files).
    pub imported_animations: Mutex<BTreeMap<String, AnimationClip>>,
    pub animation_store_dir: PathBuf,
    pub animation_store_warnings: Vec<String>,
    /// Local store for original authored clips only; imported clips and tracked
    /// source animations are never written here or overwritten by saves.
    pub authored_clips_dir: PathBuf,
    /// Separate versioned attack-definition store (never source animations).
    pub attack_definitions_dir: PathBuf,
    /// Separate versioned equipment grip/attachment preset store.
    pub equipment_presets_dir: PathBuf,
    /// Derived static meshes auto-fitted to the shared LAS rig.
    pub custom_models: Mutex<BTreeMap<String, crate::custom::CustomModel>>,
    pub custom_models_dir: PathBuf,
    pub custom_model_warnings: Vec<String>,
    /// Local experimental generated-asset recipe store (never canonical parts).
    pub asset_generator_store_dir: PathBuf,
    /// Neutral-body measurements and surface; constant for a loaded pack.
    pub asset_generator_body: OnceLock<(
        las_assetgen::measurements::Measurements,
        Option<las_assetgen::body_surface::BodySurfaceContext>,
    )>,
    /// Equipment Studio in-memory session + persisted outfit assembly store.
    pub equipment_studio: Mutex<crate::equipment_studio::EquipmentStudioState>,
}

pub fn default_animation_store_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHARACTER_STUDIO_ANIMATION_DIR") {
        return PathBuf::from(dir);
    }
    let relative = PathBuf::from("art/lab/character-studio/out/imported_animations");
    if Path::new("tools/character-studio").is_dir() {
        return relative;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../art/lab/character-studio/out/imported_animations")
}

impl AppState {
    pub fn load(asset_dir: &Path, custom_targets_dir: Option<&Path>) -> Result<Arc<Self>> {
        Self::load_with_animation_dir(asset_dir, custom_targets_dir, None)
    }

    pub fn load_with_animation_dir(
        asset_dir: &Path,
        custom_targets_dir: Option<&Path>,
        animation_dir: Option<&Path>,
    ) -> Result<Arc<Self>> {
        let pack = AssetPack::load(asset_dir, custom_targets_dir)?;
        let store_dir = animation_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(default_animation_store_dir);
        let authored_dir = std::env::var_os("CHARACTER_STUDIO_AUTHORED_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                store_dir
                    .parent()
                    .map(|p| p.join("authored_clips"))
                    .unwrap_or_else(|| store_dir.join("authored_clips"))
            });
        let attack_definitions_dir = std::env::var_os("CHARACTER_STUDIO_ATTACK_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                store_dir
                    .parent()
                    .map(|p| p.join("attack_definitions"))
                    .unwrap_or_else(|| store_dir.join("attack_definitions"))
            });
        let equipment_presets_dir = crate::equipment_presets::default_presets_dir(&store_dir);
        let (imported, warnings) = crate::animation::load_imported_clips(
            &store_dir,
            &pack.rig.spec,
            &pack.rig.weights_source_fbx_sha256,
        );
        let custom_dir = crate::custom::default_custom_models_dir(&store_dir);
        let (custom_models, custom_warnings) = crate::custom::load_custom_models(&custom_dir);
        let asset_generator_store_dir = std::env::var_os("CHARACTER_STUDIO_ASSET_GENERATOR_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                store_dir
                    .parent()
                    .map(|p| p.join("asset_generator"))
                    .unwrap_or_else(|| store_dir.join("asset_generator"))
            });
        for w in &custom_warnings {
            eprintln!("custom model store warning: {w}");
        }
        Ok(Arc::new(Self {
            pack,
            imported_animations: Mutex::new(imported),
            animation_store_dir: store_dir,
            animation_store_warnings: warnings,
            authored_clips_dir: authored_dir,
            attack_definitions_dir,
            equipment_presets_dir,
            custom_models: Mutex::new(custom_models),
            custom_models_dir: custom_dir,
            custom_model_warnings: custom_warnings,
            asset_generator_store_dir,
            asset_generator_body: OnceLock::new(),
            equipment_studio: Mutex::new(crate::equipment_studio::EquipmentStudioState::new(
                crate::equipment_studio::default_store_dir(),
            )),
        }))
    }

    fn studio_payload(&self) -> Result<crate::studio::StudioPayload> {
        let clips = self.available_animation_clips();
        let mut payload = crate::studio::build_studio_payload(&self.pack.rig.spec, &clips)?;
        let n = self.pack.rig.spec.joints.len();
        let (saved, warnings) =
            crate::studio::load_authored_clips_from_dir(&self.authored_clips_dir, n);
        for w in warnings {
            eprintln!("authored clip store warning: {w}");
        }
        for meta in saved {
            if let Err(e) = crate::studio::merge_authored_clip_into_payload(&mut payload, meta, n) {
                eprintln!("authored clip store merge rejected: {e}");
            }
        }
        let (attacks, attack_warnings) = crate::studio::load_attack_definitions_from_dir(
            &self.attack_definitions_dir,
            &self.pack.rig.spec,
            &payload.clips,
            &payload.authored_clips,
        );
        for w in attack_warnings {
            eprintln!("attack definition store warning: {w}");
        }
        for def in attacks {
            if let Err(e) = crate::studio::merge_attack_definition_into_payload(
                &mut payload,
                def,
                &self.pack.rig.spec,
            ) {
                eprintln!("attack definition store merge rejected: {e}");
            }
        }
        Ok(payload)
    }

    fn animation_summary(&self) -> Value {
        let mut value = self.pack.animations.list_summary();
        let imported: Vec<Value> = self
            .imported_animations
            .lock()
            .map(|map| {
                map.values()
                    .map(|clip| {
                        let mut summary = clip_summary(clip);
                        if let Some(obj) = summary.as_object_mut() {
                            obj.insert("imported".to_string(), json!(true));
                            obj.insert("persisted".to_string(), json!(true));
                        }
                        summary
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(obj) = value.as_object_mut() {
            if let Some(arr) = obj.get_mut("animations").and_then(Value::as_array_mut) {
                arr.extend(imported.clone());
            }
            obj.insert("imported_count".to_string(), json!(imported.len()));
            obj.insert("persistent_store".to_string(), json!(true));
            obj.insert(
                "animation_store_warnings".to_string(),
                json!(self.animation_store_warnings),
            );
        }
        value
    }

    fn animation_clip(&self, id: &str) -> Option<AnimationClip> {
        if let Some(clip) = self.pack.animations.get(id) {
            return Some(clip.clone());
        }
        self.imported_animations
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned())
    }

    fn available_animation_clips(&self) -> Vec<AnimationClip> {
        let mut clips = self.pack.animations.clips.clone();
        if let Ok(map) = self.imported_animations.lock() {
            for clip in map.values() {
                if !clips.iter().any(|c| c.animation_id == clip.animation_id) {
                    clips.push(clip.clone());
                }
            }
        }
        clips
    }
}

#[derive(Debug)]
struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
    host: String,
}

struct Response {
    status: u16,
    content_type: String,
    extra_headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type: content_type.to_string(),
            extra_headers: Vec::new(),
            body: body.into(),
        }
    }

    fn json(status: u16, value: &Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self::new(status, "application/json; charset=utf-8", body)
    }

    fn error(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self::json(
            status,
            &json!({"api_version": API_VERSION, "error": {"code": code, "message": message.into()}}),
        )
    }

    fn attachment(mut self, filename: &str) -> Self {
        self.extra_headers.push((
            "Content-Disposition".to_string(),
            format!("attachment; filename=\"{filename}\""),
        ));
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_request(stream: &mut TcpStream) -> Result<Request, Response> {
    let mut buf = Vec::<u8>::with_capacity(2048);
    let mut chunk = [0_u8; 2048];
    let header_end;
    loop {
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Err(Response::error(
                431,
                "headers_too_large",
                "request headers too large",
            ));
        }
        let n = stream
            .read(&mut chunk)
            .map_err(|_| Response::error(400, "bad_request", "failed to read request"))?;
        if n == 0 {
            return Err(Response::error(400, "bad_request", "empty request"));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let header_text = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| Response::error(400, "bad_request", "headers are not UTF-8"))?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| Response::error(400, "bad_request", "missing request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| Response::error(400, "bad_request", "missing method"))?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| Response::error(400, "bad_request", "missing path"))?
        .to_string();
    let version = parts
        .next()
        .ok_or_else(|| Response::error(400, "bad_request", "missing HTTP version"))?;
    if !(version == "HTTP/1.1" || version == "HTTP/1.0") {
        return Err(Response::error(
            400,
            "bad_request",
            "unsupported HTTP version",
        ));
    }
    let mut headers = HashMap::<String, String>::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Response::error(400, "bad_request", "malformed header"));
        };
        let key = name.trim().to_ascii_lowercase();
        if headers.contains_key(&key) {
            return Err(Response::error(400, "bad_request", "duplicate header"));
        }
        headers.insert(key, value.trim().to_string());
    }
    let host = headers.get("host").cloned().unwrap_or_default();
    let (path, query) =
        split_target(&target).map_err(|e| Response::error(400, "bad_request", e))?;
    let versioned_inner = api_versioned_path(&path);
    let max_body = if versioned_inner == "/api/animations/import"
        || versioned_inner == "/api/custom-models/import"
    {
        MAX_IMPORT_BODY_BYTES
    } else if matches!(
        versioned_inner.as_str(),
        "/api/asset-generator/generate"
            | "/api/asset-generator/export"
            | "/api/asset-generator/recipes"
            | "/api/asset-generator/validate"
    ) || versioned_inner.starts_with("/api/equipment-studio/")
    {
        MAX_ASSETGEN_BODY_BYTES
    } else {
        MAX_BODY_BYTES
    };

    let content_length = match headers.get("content-length") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| Response::error(400, "bad_request", "invalid Content-Length"))?,
        None => 0,
    };
    if content_length > max_body {
        return Err(Response::error(
            413,
            "payload_too_large",
            format!("request body exceeds {max_body} bytes"),
        ));
    }
    let mut body = Vec::with_capacity(content_length);
    let already = buf.len() - (header_end + 4);
    if already > content_length {
        return Err(Response::error(400, "bad_request", "unexpected body bytes"));
    }
    body.extend_from_slice(&buf[header_end + 4..header_end + 4 + already]);
    while body.len() < content_length {
        let need = content_length - body.len();
        let mut temp = vec![0_u8; need.min(8192)];
        let n = stream
            .read(&mut temp)
            .map_err(|_| Response::error(400, "bad_request", "failed to read request body"))?;
        if n == 0 {
            return Err(Response::error(
                400,
                "bad_request",
                "truncated request body",
            ));
        }
        body.extend_from_slice(&temp[..n]);
    }
    Ok(Request {
        method,
        path,
        query,
        headers,
        body,
        host,
    })
}

fn split_target(target: &str) -> Result<(String, HashMap<String, String>), String> {
    if target.len() > 2048 || target.contains('\0') {
        return Err("request target is too long or invalid".into());
    }
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    if !raw_path.starts_with('/') || raw_path.contains("..") {
        return Err("invalid path".into());
    }
    let path = raw_path.to_string();
    let mut query = HashMap::new();
    for pair in raw_query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        query.insert(url_decode(k)?, url_decode(v)?);
    }
    Ok((path, query))
}

fn url_decode(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err("truncated percent escape in query".into());
                }
                let hex_digit = |b: u8| -> Option<u8> {
                    match b {
                        b'0'..=b'9' => Some(b - b'0'),
                        b'a'..=b'f' => Some(b - b'a' + 10),
                        b'A'..=b'F' => Some(b - b'A' + 10),
                        _ => None,
                    }
                };
                let Some(hi) = hex_digit(bytes[i + 1]) else {
                    return Err("invalid percent escape in query".into());
                };
                let Some(lo) = hex_digit(bytes[i + 2]) else {
                    return Err("invalid percent escape in query".into());
                };
                out.push((hi << 4) | lo);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "query is not valid UTF-8".to_string())
}

fn write_response(stream: &mut TcpStream, resp: Response) -> std::io::Result<()> {
    let mut out = Vec::new();
    write!(
        out,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'\r\nCache-Control: no-store\r\n",
        resp.status,
        reason(resp.status),
        resp.content_type,
        resp.body.len()
    )
    .unwrap();
    for (k, v) in resp.extra_headers {
        write!(out, "{k}: {v}\r\n").unwrap();
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(&resp.body);
    stream.write_all(&out)?;
    stream.flush()
}

fn require_post_checks(req: &Request) -> Result<(), Response> {
    if req.method != "POST" {
        return Err(Response::error(405, "method_not_allowed", "POST required"));
    }
    if !req
        .headers
        .get("content-type")
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json"))
    {
        return Err(Response::error(
            400,
            "invalid_content_type",
            "Content-Type must be application/json",
        ));
    }
    if let Some(origin) = req.headers.get("origin") {
        let normalized = origin.trim_end_matches('/');
        if req.host.is_empty() || normalized != format!("http://{}", req.host) {
            return Err(Response::error(
                403,
                "cross_origin_blocked",
                "same-origin requests only",
            ));
        }
    }
    if let Some(site) = req.headers.get("sec-fetch-site") {
        if site != "same-origin" {
            return Err(Response::error(
                403,
                "cross_origin_blocked",
                "cross-site writes are rejected",
            ));
        }
    }
    Ok(())
}

fn require_import_checks(req: &Request) -> Result<(), Response> {
    if req.method != "POST" {
        return Err(Response::error(405, "method_not_allowed", "POST required"));
    }
    let content_type = req
        .headers
        .get("content-type")
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();
    if !(content_type.starts_with("application/octet-stream")
        || content_type.starts_with("application/x-fbx")
        || content_type.starts_with("application/fbx"))
    {
        return Err(Response::error(
            400,
            "invalid_content_type",
            "Content-Type must be application/octet-stream for FBX import",
        ));
    }
    if req.body.is_empty() {
        return Err(Response::error(
            400,
            "empty_fbx",
            "FBX upload body is empty",
        ));
    }
    if let Some(origin) = req.headers.get("origin") {
        let normalized = origin.trim_end_matches('/');
        if req.host.is_empty() || normalized != format!("http://{}", req.host) {
            return Err(Response::error(
                403,
                "cross_origin_blocked",
                "same-origin requests only",
            ));
        }
    }
    if let Some(site) = req.headers.get("sec-fetch-site") {
        if site != "same-origin" {
            return Err(Response::error(
                403,
                "cross_origin_blocked",
                "cross-site writes are rejected",
            ));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct EvaluateRequest {
    #[serde(default)]
    revision: u64,
    state: CharacterState,
}

#[derive(Deserialize)]
struct PlaybackEvaluateRequest {
    #[serde(default)]
    revision: u64,
    state: CharacterState,
    animation_id: String,
    variant: String,
    time: f64,
}

#[derive(Deserialize)]
struct AuthoredDeleteRequest {
    clip_id: String,
}

#[derive(Deserialize)]
struct AttackDeleteRequest {
    attack_id: String,
}

#[derive(Deserialize)]
struct EquipmentPresetDeleteRequest {
    preset_id: String,
}

#[derive(Deserialize)]
struct EquipmentPresetApplyRequest {
    preset_id: String,
    #[serde(default)]
    equipment_id: Option<String>,
    #[serde(default)]
    current_part: Option<Value>,
}

#[derive(Deserialize, Default)]
struct CollisionAccuracyRequest {
    #[serde(default)]
    sample_spacing_m: Option<f64>,
    #[serde(default)]
    max_rotation_per_step_deg: Option<f64>,
    #[serde(default)]
    max_substeps: Option<u32>,
    #[serde(default)]
    max_time_step_s: Option<f64>,
}

#[derive(Deserialize)]
struct StudioCollisionRequest {
    #[serde(default)]
    revision: u64,
    state: CharacterState,
    #[serde(default)]
    config_override: Option<pose_compose::CompositionConfig>,
    #[serde(default)]
    attention_override: Option<crate::studio::AttentionConfig>,
    #[serde(default)]
    actor_facing_override: Option<crate::studio::ActorFacingConfig>,
    #[serde(default)]
    ik_override: Option<crate::studio::IkContactConfig>,
    #[serde(default)]
    shield_target_override: Option<crate::studio::ShieldTargetConfig>,
    #[serde(default)]
    equipment_override: Option<crate::studio::EquipmentConfig>,
    #[serde(default)]
    contact_correction_override: Option<crate::studio::ContactCorrectionConfig>,
    #[serde(default)]
    authored_clips_override: Option<BTreeMap<String, crate::studio::AuthoredClipMeta>>,
    #[serde(default)]
    attack_override: Option<crate::studio::AttackDefinition>,
    #[serde(default)]
    target_mannequin_override: Option<crate::collision::TargetMannequinConfig>,
    #[serde(default)]
    accuracy_override: Option<CollisionAccuracyRequest>,
    #[serde(default)]
    compare_reference: Option<bool>,
    #[serde(default)]
    already_hit_keys: Vec<String>,
    #[serde(default)]
    instance_id: Option<String>,
    #[serde(default)]
    canceled: bool,
    #[serde(default)]
    render_fps: Option<f64>,
}

#[derive(Deserialize)]
struct StudioEvaluateRequest {
    #[serde(default)]
    revision: u64,
    state: CharacterState,
    timeline_time: f64,
    #[serde(default)]
    config_override: Option<pose_compose::CompositionConfig>,
    #[serde(default)]
    timeline_duration_s: Option<f64>,
    #[serde(default)]
    timeline_looped: Option<bool>,
    #[serde(default)]
    attention_override: Option<crate::studio::AttentionConfig>,
    #[serde(default)]
    actor_facing_override: Option<crate::studio::ActorFacingConfig>,
    #[serde(default)]
    ik_override: Option<crate::studio::IkContactConfig>,
    #[serde(default)]
    shield_target_override: Option<crate::studio::ShieldTargetConfig>,
    #[serde(default)]
    equipment_override: Option<crate::studio::EquipmentConfig>,
    #[serde(default)]
    contact_correction_override: Option<crate::studio::ContactCorrectionConfig>,
    #[serde(default)]
    authored_clips_override: Option<BTreeMap<String, crate::studio::AuthoredClipMeta>>,
    #[serde(default)]
    attack_override: Option<crate::studio::AttackDefinition>,
}

fn api_versioned_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("/api/v1/") {
        format!("/api/{rest}")
    } else {
        path.to_string()
    }
}

fn slug_name(state: &CharacterState) -> String {
    let base = if !state.name.trim().is_empty() {
        state.name.as_str()
    } else {
        state.preset.as_deref().unwrap_or("character")
    };
    let slug: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let slug = slug.trim_matches('_').to_ascii_lowercase();
    if slug.is_empty() {
        "character".to_string()
    } else {
        slug.chars().take(48).collect()
    }
}

fn mesh_payload(pack: &AssetPack) -> Result<Value, String> {
    let human = CharacterState::human_female(&pack.asset_pack, &pack.topology_sha256);
    let initial = evaluate(pack, &human)?;
    let base_min = pack
        .base_positions
        .iter()
        .fold([f32::INFINITY; 3], |mut m, p| {
            for k in 0..3 {
                m[k] = m[k].min(p[k]);
            }
            m
        });
    let base_max = pack
        .base_positions
        .iter()
        .fold([f32::NEG_INFINITY; 3], |mut m, p| {
            for k in 0..3 {
                m[k] = m[k].max(p[k]);
            }
            m
        });
    let mut value = json!({
        "api_version": API_VERSION,
        "schema_version": SCHEMA_VERSION,
        "asset_pack": pack.asset_pack,
        "asset_label": pack.asset_label,
        "topology_sha256": pack.topology_sha256,
        "canonical_vertex_count": pack.base_positions.len(),
        "source_face_count": pack.parsed_face_count,
        "render_vertex_count": pack.render.render_to_canonical.len(),
        "triangle_count": pack.render.triangle_count,
        "base_bounds": {"min": base_min, "max": base_max},
        "groups": pack.group_info,
        "visible_groups": pack.visible_groups,
        "materials": pack.render.materials,
        "submeshes": pack.render.material_ranges,
        "render_to_canonical": pack.render.render_to_canonical,
        "uvs": pack.render.uvs.iter().flatten().collect::<Vec<_>>(),
        "indices": pack.render.indices,
        "preview_parts": pack.preview_parts.iter().map(|part| {
            let scope = pack.catalog.preview_parts.iter()
                .find(|meta| meta.id == part.id)
                .map(|meta| meta.scope)
                .unwrap_or("removable preview part");
            json!({
                "id": part.id,
                "label": part.label,
                "description": part.description,
                "material_id": part.material_id,
                "default_visible": false,
                "scope": scope,
                "render_vertex_count": part.render_to_canonical.len(),
                "triangle_count": part.triangle_count,
                "render_to_canonical": part.render_to_canonical,
                "uvs": part.uvs.iter().flatten().collect::<Vec<_>>(),
                "indices": part.indices,
            })
        }).collect::<Vec<_>>(),
        "landmarks": pack.catalog.landmarks,
        "initial_state": human,
        "initial_positions": initial.positions,
        "initial_normals": initial.normals,
        "initial_bounds": initial.bounds,
        "warnings": pack.warnings,
    });
    value["api_version"] = json!(API_VERSION);
    Ok(value)
}

fn health_payload(app: &AppState) -> Value {
    let pack = &app.pack;
    json!({
        "api_version": API_VERSION,
        "schema_version": SCHEMA_VERSION,
        "service": "character-studio",
        "version": env!("CARGO_PKG_VERSION"),
        "status": "ok",
        "asset_pack": pack.asset_pack,
        "asset_label": pack.asset_label,
        "topology_sha256": pack.topology_sha256,
        "asset_dir": pack.root.display().to_string(),
        "hashes": pack.hashes,
        "counts": {
            "canonical_vertices": pack.base_positions.len(),
            "source_faces": pack.parsed_face_count,
            "source_uvs": pack.base_uvs.len(),
            "visible_triangles": pack.render.triangle_count,
            "render_vertices": pack.render.render_to_canonical.len(),
            "controls": pack.catalog.controls.len(),
            "sections": pack.catalog.sections.len(),
            "visible_groups": pack.group_info.iter().filter(|g| g.visible_in_preview).count(),
            "hidden_groups": pack.group_info.iter().filter(|g| !g.visible_in_preview).count(),
        },
        "macro_profile": pack.macro_profile,
        "macro_stack": pack.macro_stack,
        "reference_macro_profile": pack.macro_profile,
        "reference_macro_stack": pack.macro_stack,
        "macro_adjustable": true,
        "macro_controls": pack.catalog.macro_controls.controls.len(),
        "preview_parts": pack.catalog.preview_parts.len(),
        "modular_parts": pack.parts.parts.len(),
        "modular_part_ids": pack.parts.parts.iter().map(|p| p.part_id.clone()).collect::<Vec<_>>(),
        "landmark_schema_version": pack.catalog.landmarks.schema_version,
        "custom_targets_loaded": pack.custom_targets_loaded,
        "custom_targets_dir": pack.custom_targets_dir.as_ref().map(|p| p.display().to_string()),
        "coverage": pack.catalog.coverage,
        "ground_offset_m": pack.ground_offset_m,
        "warnings": pack.warnings,
    })
}

enum AssetGeneratorRequest {
    Template(Value),
    Text(String),
    Value(Value),
}

fn asset_generator_request_from_body(
    body: &[u8],
    measurements: &las_assetgen::measurements::Measurements,
) -> Result<AssetGeneratorRequest, Box<las_assetgen::diagnostics::ValidationResult>> {
    let text = std::str::from_utf8(body)
        .map_err(|_| Box::new(las_assetgen::diagnostics::invalid_utf8_result(body)))?;
    let parse_text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed: Value = match serde_json::from_str(parse_text) {
        Ok(v) => v,
        Err(_) => {
            return Err(Box::new(las_assetgen::diagnostics::validate_recipe_text(
                text,
                measurements,
            )));
        }
    };
    if let Some(obj) = parsed.as_object() {
        if let Some(recipe_text) = obj.get("recipe_text").and_then(Value::as_str) {
            return Ok(AssetGeneratorRequest::Text(recipe_text.to_string()));
        }
        if obj.contains_key("template_id")
            && !obj.contains_key("recipe")
            && !obj.contains_key("schema_version")
        {
            return Ok(AssetGeneratorRequest::Template(parsed));
        }
        if let Some(recipe) = obj.get("recipe") {
            return Ok(AssetGeneratorRequest::Value(recipe.clone()));
        }
        return Ok(AssetGeneratorRequest::Text(text.to_string()));
    }
    Ok(AssetGeneratorRequest::Text(text.to_string()))
}

fn run_asset_generator_request(
    request: AssetGeneratorRequest,
    measurements: &las_assetgen::measurements::Measurements,
    body_surface: Option<&las_assetgen::body_surface::BodySurfaceContext>,
    include_preview: bool,
) -> (
    las_assetgen::diagnostics::ValidationResult,
    Option<las_assetgen::generator::GenerationOutput>,
    Option<String>,
) {
    match request {
        AssetGeneratorRequest::Text(text) => {
            let (result, output) =
                las_assetgen::diagnostics::validate_recipe_text_with_output_with_body(
                    &text,
                    measurements,
                    body_surface,
                    include_preview,
                );
            let source = result.ok.then_some(text);
            (result, output, source)
        }
        AssetGeneratorRequest::Value(value) => {
            let (result, output) =
                las_assetgen::diagnostics::validate_recipe_value_with_output_with_body(
                    &value,
                    measurements,
                    body_surface,
                    None,
                    include_preview,
                );
            (result, output, None)
        }
        AssetGeneratorRequest::Template(body) => {
            match crate::asset_generator::resolve_request_recipe(&body) {
                Ok(raw) => {
                    let (result, output) =
                        las_assetgen::diagnostics::validate_recipe_value_with_output_with_body(
                            &raw,
                            measurements,
                            body_surface,
                            None,
                            include_preview,
                        );
                    (result, output, None)
                }
                Err(e) => {
                    let message = format!("{e:#}");
                    let category = if message.contains("parameter") {
                        "parameter_resolution"
                    } else {
                        "recipe_schema"
                    };
                    (
                        las_assetgen::diagnostics::failure_for_message(message, category),
                        None,
                        None,
                    )
                }
            }
        }
    }
}

fn asset_generator_validation_failure(
    result: las_assetgen::diagnostics::ValidationResult,
) -> Response {
    let message = result
        .message
        .clone()
        .unwrap_or_else(|| "recipe validation failed".into());
    let category = result.category.clone();
    let diagnostics = result.diagnostics.clone();
    Response::json(
        422,
        &json!({
            "api_version": API_VERSION,
            "error": {
                "code": "asset_generator_validation_failed",
                "message": message,
                "category": category,
                "diagnostics": diagnostics,
            },
            "validation": result,
        }),
    )
}

fn asset_generator_result_response(
    result: las_assetgen::diagnostics::ValidationResult,
) -> Response {
    let mut value = serde_json::to_value(&result).unwrap_or(Value::Null);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("api_version".to_string(), json!(API_VERSION));
    }
    Response::json(200, &value)
}

fn asset_generator_api(req: &Request, app: &AppState, path: &str) -> Option<Response> {
    if !path.starts_with("/api/asset-generator/") {
        return None;
    }
    if path == "/api/asset-generator/schema" && req.method == "GET" {
        return Some(Response::json(200, &crate::asset_generator::schema_json()));
    }
    if app.asset_generator_body.get().is_none() {
        let measurements = match crate::asset_generator::extract_measurements(&app.pack) {
            Ok(m) => m,
            Err(e) => {
                return Some(Response::error(
                    500,
                    "asset_generator_measurement_failed",
                    format!("{e:#}"),
                ));
            }
        };
        let neutral = CharacterState::human_female(&app.pack.asset_pack, &app.pack.topology_sha256);
        let surface = crate::asset_generator::build_body_surface_context(&app.pack, &neutral).ok();
        // A concurrent first request computes the same value; either may win.
        let _ = app.asset_generator_body.set((measurements, surface));
    }
    let (measurements, body_surface) = app.asset_generator_body.get()?;
    let process = |req: &Request, include_preview: bool| match asset_generator_request_from_body(
        &req.body,
        measurements,
    ) {
        Ok(request) => {
            let (result, output, source_text) = run_asset_generator_request(
                request,
                measurements,
                body_surface.as_ref(),
                include_preview,
            );
            Ok((result, output, source_text))
        }
        Err(result) => Err(result),
    };
    match (req.method.as_str(), path) {
        ("GET", "/api/asset-generator/catalog") => {
            match crate::asset_generator::catalog_json(measurements) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::error(
                    500,
                    "asset_generator_catalog_failed",
                    format!("{e:#}"),
                )),
            }
        }
        ("GET", "/api/asset-generator/schema") => {
            Some(Response::error(405, "method_not_allowed", "GET required"))
        }
        ("POST", "/api/asset-generator/validate") => {
            if let Err(resp) = require_post_checks(req) {
                return Some(resp);
            }
            let include_preview = req
                .query
                .get("preview")
                .is_some_and(|v| v == "1" || v == "true");
            match process(req, include_preview) {
                Ok((result, _, _)) => Some(asset_generator_result_response(result)),
                Err(result) => Some(asset_generator_result_response(*result)),
            }
        }
        ("GET", p) if p.starts_with("/api/asset-generator/templates/") => {
            let id = p.trim_start_matches("/api/asset-generator/templates/");
            if let Err(e) = las_assetgen::recipe::validate_slug(id, "template id") {
                return Some(Response::error(
                    400,
                    "invalid_template_id",
                    format!("{e:#}"),
                ));
            }
            match las_assetgen::recipe::get_builtin_template(id) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::error(404, "not_found", format!("{e:#}"))),
            }
        }
        ("GET", p) if p.starts_with("/api/asset-generator/environment-props/") => {
            let id = p.trim_start_matches("/api/asset-generator/environment-props/");
            match crate::asset_generator::environment_prop_recipe(id) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::error(
                    404,
                    "environment_prop_not_found",
                    format!("{e:#}"),
                )),
            }
        }
        ("GET", p) if p.starts_with("/api/asset-generator/collections/") => {
            let rest = p.trim_start_matches("/api/asset-generator/collections/");
            let Some((slug, id)) = rest.split_once("/recipes/") else {
                return Some(Response::error(
                    404,
                    "collection_recipe_not_found",
                    "expected /api/asset-generator/collections/<slug>/recipes/<id>",
                ));
            };
            match crate::asset_generator::collection_recipe(slug, id) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::error(
                    404,
                    "collection_recipe_not_found",
                    format!("{e:#}"),
                )),
            }
        }
        ("POST", "/api/asset-generator/generate") => {
            if let Err(resp) = require_post_checks(req) {
                return Some(resp);
            }
            match process(req, true) {
                Ok((result, output, _)) => {
                    if !result.ok {
                        return Some(asset_generator_validation_failure(result));
                    }
                    match output {
                        Some(out) => Some(Response::json(
                            200,
                            &las_assetgen::generator::preview_json(&out),
                        )),
                        None => Some(asset_generator_validation_failure(result)),
                    }
                }
                Err(result) => Some(asset_generator_validation_failure(*result)),
            }
        }
        ("POST", "/api/asset-generator/export") => {
            if let Err(resp) = require_post_checks(req) {
                return Some(resp);
            }
            let format_name = req.query.get("format").map(String::as_str).unwrap_or("glb");
            match process(req, false) {
                Ok((result, output, source_text)) => {
                    if !result.ok {
                        return Some(asset_generator_validation_failure(result));
                    }
                    let Some(out) = output else {
                        return Some(asset_generator_validation_failure(result));
                    };
                    let slug = format!(
                        "{}_{}",
                        out.id.replace(|c: char| !c.is_ascii_alphanumeric(), "_"),
                        out.revision
                    );
                    match format_name {
                        "glb" => match las_assetgen::export::glb_bytes(&out) {
                            Ok(bytes) => Some(
                                Response::new(200, "model/gltf-binary", bytes)
                                    .attachment(&format!("{slug}.glb")),
                            ),
                            Err(e) => Some(Response::error(500, "export_failed", format!("{e:#}"))),
                        },
                        "obj" => Some(
                            Response::new(
                                200,
                                "text/plain; charset=utf-8",
                                las_assetgen::export::obj_bytes(&out),
                            )
                            .attachment(&format!("{slug}.obj")),
                        ),
                        "json" => match las_assetgen::export::export_json(&out) {
                            Ok(mut v) => {
                                if let Some(text) = source_text.as_ref() {
                                    if let Some(obj) = v.as_object_mut() {
                                        obj.insert("recipe_text".to_string(), json!(text));
                                        obj.insert(
                                            "recipe_text_sha256".to_string(),
                                            json!(result.input_sha256),
                                        );
                                    }
                                }
                                Some(Response::json(200, &v).attachment(&format!("{slug}.json")))
                            }
                            Err(e) => Some(Response::error(500, "export_failed", format!("{e:#}"))),
                        },
                        "recipe" => {
                            let text = match source_text {
                                Some(text) => text,
                                None => serde_json::to_string_pretty(&out.raw_recipe)
                                    .unwrap_or_else(|_| "{}".to_string()),
                            };
                            Some(
                                Response::new(200, "application/json; charset=utf-8", text)
                                    .attachment(&format!("{slug}.json")),
                            )
                        }
                        other => Some(Response::error(
                            400,
                            "invalid_format",
                            format!("format must be glb, obj, json or recipe (got '{other}')"),
                        )),
                    }
                }
                Err(result) => Some(asset_generator_validation_failure(*result)),
            }
        }
        ("GET", "/api/asset-generator/recipes") => {
            match crate::asset_generator::list_recipes(&app.asset_generator_store_dir) {
                Ok(recipes) => Some(Response::json(
                    200,
                    &json!({
                        "schema_version": 1,
                        "status": "experimental",
                        "store_dir": app.asset_generator_store_dir.display().to_string(),
                        "recipes": recipes,
                    }),
                )),
                Err(e) => Some(Response::error(500, "store_read_failed", format!("{e:#}"))),
            }
        }
        ("POST", "/api/asset-generator/recipes") => {
            if let Err(resp) = require_post_checks(req) {
                return Some(resp);
            }
            match process(req, false) {
                Ok((result, output, _)) => {
                    if !result.ok {
                        return Some(asset_generator_validation_failure(result));
                    }
                    let Some(out) = output else {
                        return Some(asset_generator_validation_failure(result));
                    };
                    match crate::asset_generator::save_recipe_with_body(
                        &app.asset_generator_store_dir,
                        &out.raw_recipe,
                        measurements,
                        body_surface.as_ref(),
                    ) {
                        Ok(v) => Some(Response::json(200, &v)),
                        Err(e) => {
                            Some(Response::error(422, "save_recipe_failed", format!("{e:#}")))
                        }
                    }
                }
                Err(result) => Some(asset_generator_validation_failure(*result)),
            }
        }
        ("GET", p) if p.starts_with("/api/asset-generator/recipes/") => {
            let id = p.trim_start_matches("/api/asset-generator/recipes/");
            if let Err(e) = las_assetgen::recipe::validate_slug(id, "recipe id") {
                return Some(Response::error(400, "invalid_recipe_id", format!("{e:#}")));
            }
            match crate::asset_generator::load_recipe(&app.asset_generator_store_dir, id) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(_) => Some(Response::error(404, "not_found", "saved recipe not found")),
            }
        }
        ("POST", "/api/asset-generator/recipes/delete") => {
            if let Err(resp) = require_post_checks(req) {
                return Some(resp);
            }
            let body = match serde_json::from_slice::<Value>(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return Some(Response::error(
                        400,
                        "invalid_json",
                        format!("invalid JSON body: {e}"),
                    ));
                }
            };
            let id = body
                .get("id")
                .or_else(|| body.get("recipe_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Err(e) = las_assetgen::recipe::validate_slug(id, "recipe id") {
                return Some(Response::error(400, "invalid_recipe_id", format!("{e:#}")));
            }
            match crate::asset_generator::delete_recipe(&app.asset_generator_store_dir, id) {
                Ok(deleted) => Some(Response::json(
                    200,
                    &json!({"ok": true, "deleted": deleted, "id": id}),
                )),
                Err(e) => Some(Response::error(
                    500,
                    "delete_recipe_failed",
                    format!("{e:#}"),
                )),
            }
        }
        _ => Some(Response::error(
            404,
            "not_found",
            "asset generator route not found",
        )),
    }
}

fn equipment_studio_api(req: &Request, app: &AppState, path: &str) -> Option<Response> {
    let is_root = path == "/api/equipment-studio" || path == "/api/equipment-studio/";
    if !is_root && !path.starts_with("/api/equipment-studio/") {
        return None;
    }
    let method = req.method.as_str();
    let require_post = |req: &Request| -> Option<Response> { require_post_checks(req).err() };
    // GET endpoints
    if method == "GET" {
        if is_root {
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let store_dir = guard.store_dir.clone();
            return Some(match guard.ensure(&app.pack) {
                Ok(session) => Response::json(
                    200,
                    &crate::equipment_studio::index_json(session, &store_dir),
                ),
                Err(e) => Response::error(500, "equipment_studio_init_failed", format!("{e:#}")),
            });
        }
        match path {
            "/api/equipment-studio/preview" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(
                    match guard.ensure(&app.pack).and_then(|session| {
                        crate::equipment_studio::build_preview_json(&app.pack, session)
                    }) {
                        Ok(v) => Response::json(200, &v),
                        Err(e) => Response::error(
                            500,
                            "equipment_studio_preview_failed",
                            format!("{e:#}"),
                        ),
                    },
                );
            }
            "/api/equipment-studio/clips" | "/api/equipment-studio/clip" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let id = req.query.get("id").map_or("", |s| s.as_str());
                let found = guard.ensure(&app.pack).and_then(|session| {
                    if path.ends_with("clips") {
                        crate::equipment_studio::clip_listing(&app.pack, session).map(Some)
                    } else {
                        crate::equipment_studio::clip_samples(&app.pack, session, id)
                    }
                });
                return Some(match found {
                    Ok(Some(v)) => Response::json(200, &v),
                    Ok(None) => Response::error(404, "unknown_clip", format!("no clip '{id}'")),
                    Err(e) => {
                        Response::error(500, "equipment_studio_clip_failed", format!("{e:#}"))
                    }
                });
            }
            "/api/equipment-studio/anatomy" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(match guard.ensure(&app.pack) {
                    Ok(session) => {
                        let body = serde_json::to_vec_pretty(&session.character.anatomy)
                            .unwrap_or_default();
                        let mut resp = Response::new(200, "application/json; charset=utf-8", body);
                        if req
                            .query
                            .get("download")
                            .is_some_and(|v| v == "1" || v == "true")
                        {
                            resp = resp.attachment("anatomical_export.json");
                        }
                        resp
                    }
                    Err(e) => {
                        Response::error(500, "equipment_studio_init_failed", format!("{e:#}"))
                    }
                });
            }
            "/api/equipment-studio/anatomy/schema" => {
                return Some(Response::json(
                    200,
                    &crate::equipment_studio::anatomy_schema_json(),
                ));
            }
            "/api/equipment-studio/assembly" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(match guard.ensure(&app.pack) {
                    Ok(session) => {
                        let doc =
                            crate::equipment_studio::build_assembly_document(session, None, None);
                        let mut resp = Response::json(200, &doc);
                        if req
                            .query
                            .get("download")
                            .is_some_and(|v| v == "1" || v == "true")
                        {
                            resp = resp.attachment("outfit_assembly.json");
                        }
                        resp
                    }
                    Err(e) => {
                        Response::error(500, "equipment_studio_init_failed", format!("{e:#}"))
                    }
                });
            }
            "/api/equipment-studio/assemblies" => {
                let guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let store_dir = guard.store_dir.clone();
                return Some(Response::json(
                    200,
                    &crate::equipment_studio::list_assemblies(&store_dir),
                ));
            }
            p if p.starts_with("/api/equipment-studio/assemblies/") => {
                let id = p.trim_start_matches("/api/equipment-studio/assemblies/");
                let guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let store_dir = guard.store_dir.clone();
                let id = match crate::equipment_studio::safe_id_public(id) {
                    Ok(id) => id,
                    Err(e) => {
                        return Some(Response::error(
                            400,
                            "invalid_assembly_id",
                            format!("{e:#}"),
                        ));
                    }
                };
                let path_file = store_dir.join("assemblies").join(format!("{id}.json"));
                return Some(match std::fs::read_to_string(&path_file) {
                    Ok(text) => match serde_json::from_str::<Value>(&text) {
                        Ok(v) => Response::json(200, &v),
                        Err(e) => Response::error(500, "assembly_parse_failed", format!("{e}")),
                    },
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        Response::error(404, "not_found", format!("assembly '{id}' not found"))
                    }
                    Err(e) => Response::error(
                        500,
                        "assembly_read_failed",
                        format!("{}: {e}", path_file.display()),
                    ),
                });
            }
            "/api/equipment-studio/sweep" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(
                    match guard
                        .ensure(&app.pack)
                        .and_then(|s| crate::equipment_studio::sweep_clips(&app.pack, s))
                    {
                        Ok(result) => {
                            Response::json(200, &result).attachment("outfit_clip_sweep.json")
                        }
                        Err(e) => Response::error(422, "outfit_sweep_failed", format!("{e:#}")),
                    },
                );
            }
            "/api/equipment-studio/report" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(
                    match guard.ensure(&app.pack).and_then(|session| {
                        crate::equipment_studio::build_full_report(&app.pack, session)
                    }) {
                        Ok(v) => {
                            let mut resp = Response::json(200, &v);
                            if req
                                .query
                                .get("download")
                                .is_some_and(|v| v == "1" || v == "true")
                            {
                                resp = resp.attachment("fit_validation_report.json");
                            }
                            resp
                        }
                        Err(e) => {
                            Response::error(500, "equipment_studio_report_failed", format!("{e:#}"))
                        }
                    },
                );
            }
            "/api/equipment-studio/export" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(
                    match guard.ensure(&app.pack).and_then(|session| {
                        let started = Instant::now();
                        let glb = if let Some(limit) = req.query.get("budget") {
                            crate::equipment_studio::export_budget_glb(
                                &app.pack,
                                session,
                                limit.parse()?,
                            )?
                        } else {
                            crate::equipment_studio::export_session_glb(&app.pack, session)?
                        };
                        let count = session
                            .pieces
                            .iter()
                            .filter(|p| p.equipped && !p.hidden)
                            .count();
                        let bytes = glb.bytes.len();
                        let mesh_count = glb.report.generated_equipment_count;
                        Ok::<_, anyhow::Error>((glb, count, bytes, mesh_count, started.elapsed()))
                    }) {
                        Ok((glb, count, bytes, mesh_count, elapsed)) => {
                            let mut resp = Response::new(200, "model/gltf-binary", glb.bytes)
                                .attachment("equipment_studio_outfit.glb");
                            resp.extra_headers.push((
                                "X-Dressed-Triangles".into(),
                                glb.report.triangle_count.to_string(),
                            ));
                            resp.extra_headers.push((
                                "X-Body-Triangles".into(),
                                glb.report.body_triangle_count.to_string(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Equipment-Studio-Pieces".to_string(),
                                count.to_string(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Equipment-Studio-Meshes".to_string(),
                                mesh_count.to_string(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Equipment-Studio-Bytes".to_string(),
                                bytes.to_string(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Equipment-Studio-Build-Ms".to_string(),
                                format!("{:.1}", elapsed.as_secs_f64() * 1000.0),
                            ));
                            resp
                        }
                        Err(e) => Response::error(
                            if req.query.contains_key("budget") {
                                422
                            } else {
                                500
                            },
                            "equipment_studio_export_failed",
                            format!("{e:#}"),
                        ),
                    },
                );
            }
            "/api/equipment-studio/bundle" => {
                let mut guard = app
                    .equipment_studio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                return Some(
                    match guard.ensure(&app.pack).and_then(|session| {
                        crate::equipment_studio::build_authoring_bundle(&app.pack, session)
                    }) {
                        Ok(bytes) => {
                            let mut resp = Response::new(200, "application/zip", bytes)
                                .attachment("equipment_studio_authoring_bundle.zip");
                            resp.extra_headers.push((
                            "X-Character-Studio-Equipment-Studio-Bundle".to_string(),
                            "zip-store; manifest + config + anatomy + schemas + assembly + recipes + report + docs".to_string(),
                        ));
                            resp
                        }
                        Err(e) => {
                            Response::error(500, "equipment_studio_bundle_failed", format!("{e:#}"))
                        }
                    },
                );
            }
            _ => {
                return Some(Response::error(
                    404,
                    "not_found",
                    "equipment studio route not found",
                ));
            }
        }
    }
    if method != "POST" {
        return Some(Response::error(
            405,
            "method_not_allowed",
            "GET or POST required for equipment studio endpoints",
        ));
    }
    if let Some(resp) = require_post(req) {
        return Some(resp);
    }
    match path {
        "/api/equipment-studio/character/import" => {
            let raw = match std::str::from_utf8(&req.body) {
                Ok(s) => s,
                Err(_) => {
                    return Some(Response::error(
                        400,
                        "invalid_utf8",
                        "character config must be UTF-8 JSON",
                    ));
                }
            };
            let parsed: Value = match serde_json::from_str(raw) {
                Ok(v) => v,
                Err(e) => {
                    return Some(Response::error(
                        400,
                        "invalid_json",
                        format!("character config JSON parse failed: {e}"),
                    ));
                }
            };
            let (config_text, source_label) =
                if parsed.get("schema_version").is_none() && parsed.get("config").is_some() {
                    let label = parsed
                        .get("source_label")
                        .and_then(Value::as_str)
                        .unwrap_or("imported character config")
                        .to_string();
                    let text = if let Some(ct) = parsed.get("config_text").and_then(Value::as_str) {
                        ct.to_string()
                    } else {
                        match serde_json::to_string_pretty(&parsed["config"]) {
                            Ok(t) => t,
                            Err(e) => {
                                return Some(Response::error(
                                    400,
                                    "invalid_config",
                                    format!("cannot serialize config: {e}"),
                                ));
                            }
                        }
                    };
                    (text, label)
                } else {
                    let label = req
                        .query
                        .get("source")
                        .cloned()
                        .unwrap_or_else(|| "imported character config".to_string());
                    (raw.to_string(), label)
                };
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let _ = guard.ensure(&app.pack);
            let session = guard.session.as_mut().expect("initialized");
            match session.import_character(&app.pack, &config_text, &source_label) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::json(
                    422,
                    &json!({
                        "ok": false,
                        "error": {
                            "code": "character_import_rejected",
                            "message": format!("{e:#}"),
                            "preserved_previous_session": true
                        }
                    }),
                )),
            }
        }
        "/api/equipment-studio/pieces/apply" => {
            let req_piece =
                match serde_json::from_slice::<crate::equipment_studio::SetPieceRequest>(&req.body)
                {
                    Ok(r) => match r.normalized() {
                        Ok(r) => r,
                        Err(e) => {
                            return Some(Response::error(
                                400,
                                "invalid_piece_request",
                                format!("{e:#}"),
                            ));
                        }
                    },
                    Err(e) => {
                        return Some(Response::error(
                            400,
                            "invalid_piece_request",
                            format!("{e}"),
                        ));
                    }
                };
            let slot = req_piece.slot.clone();
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let _ = guard.ensure(&app.pack);
            let session = guard.session.as_mut().expect("initialized");
            match session.set_piece(&app.pack, req_piece) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::json(
                    422,
                    &json!({
                        "ok": false,
                        "scope": "single_piece",
                        "slot": slot,
                        "preserved_previous_assembly": true,
                        "error": {
                            "code": "piece_rejected",
                            "message": format!("{e:#}")
                        }
                    }),
                )),
            }
        }
        "/api/equipment-studio/pieces/state" => {
            let parsed: Result<crate::equipment_studio::SetPieceStateRequest, _> =
                serde_json::from_slice(&req.body);
            let req_state = match parsed {
                Ok(r) => r,
                Err(e) => {
                    return Some(Response::error(
                        400,
                        "invalid_piece_state_request",
                        format!("{e}"),
                    ));
                }
            };
            let slot = req_state.slot.clone();
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let _ = guard.ensure(&app.pack);
            let session = guard.session.as_mut().expect("initialized");
            match session.set_piece_state(&app.pack, req_state) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::json(
                    422,
                    &json!({
                        "ok": false,
                        "scope": "single_piece_state_only",
                        "slot": slot,
                        "preserved_previous_assembly": true,
                        "error": {"code": "piece_state_rejected", "message": format!("{e:#}")}
                    }),
                )),
            }
        }
        "/api/equipment-studio/pieces/remove" => {
            let parsed: Result<Value, _> = serde_json::from_slice(&req.body);
            let slot = match parsed {
                Ok(v) => v
                    .get("slot")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                Err(e) => {
                    return Some(Response::error(400, "invalid_json", format!("{e}")));
                }
            };
            if slot.trim().is_empty() {
                return Some(Response::error(
                    400,
                    "invalid_slot",
                    "request requires non-empty 'slot'",
                ));
            }
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let _ = guard.ensure(&app.pack);
            let session = guard.session.as_mut().expect("initialized");
            match session.remove_piece(&slot) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::json(
                    422,
                    &json!({
                        "ok": false,
                        "error": {"code": "piece_remove_rejected", "message": format!("{e:#}")},
                        "preserved_previous_assembly": true
                    }),
                )),
            }
        }
        "/api/equipment-studio/assembly/save" => {
            let body: Value = if req.body.is_empty() {
                json!({})
            } else {
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(e) => {
                        return Some(Response::error(400, "invalid_json", format!("{e}")));
                    }
                }
            };
            let id = body.get("id").and_then(Value::as_str);
            let name = body.get("name").and_then(Value::as_str);
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let store_dir = guard.store_dir.clone();
            let _ = guard.ensure(&app.pack);
            let session = guard.session.as_ref().expect("initialized");
            match crate::equipment_studio::save_assembly(session, &store_dir, id, name) {
                Ok(v) => Some(Response::json(200, &v)),
                Err(e) => Some(Response::error(
                    422,
                    "assembly_save_failed",
                    format!("{e:#}"),
                )),
            }
        }
        "/api/equipment-studio/assembly/load" => {
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return Some(Response::error(400, "invalid_json", format!("{e}")));
                }
            };
            let mut guard = app
                .equipment_studio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let store_dir = guard.store_dir.clone();
            let _ = guard.ensure(&app.pack);
            let loaded = if let Some(id) = body
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .filter(|_| {
                    body.get("assembly").is_none()
                        && body.get("schema").is_none()
                        && body.get("pieces").is_none()
                }) {
                crate::equipment_studio::load_assembly_by_id(&app.pack, &store_dir, id)
            } else {
                crate::equipment_studio::load_assembly_document(&app.pack, &store_dir, &body)
            };
            match loaded {
                Ok((new_session, summary)) => {
                    guard.session = Some(new_session);
                    let session = guard.session.as_ref().expect("loaded");
                    Some(Response::json(
                        200,
                        &json!({
                            "ok": true,
                            "loaded": true,
                            "assembly_summary": summary,
                            "character": session.character_summary(),
                            "revision": session.revision,
                        }),
                    ))
                }
                Err(e) => Some(Response::json(
                    422,
                    &json!({
                        "ok": false,
                        "loaded": false,
                        "preserved_previous_assembly": true,
                        "error": {"code": "assembly_load_rejected", "message": format!("{e:#}")}
                    }),
                )),
            }
        }
        _ => Some(Response::error(
            404,
            "not_found",
            "equipment studio route not found",
        )),
    }
}

fn handle_api(req: &Request, app: &AppState) -> Response {
    let path = api_versioned_path(&req.path);
    if let Some(response) = equipment_studio_api(req, app, &path) {
        return response;
    }
    if let Some(response) = asset_generator_api(req, app, &path) {
        return response;
    }
    match (req.method.as_str(), path.as_str()) {
        ("GET", "/api/health") => Response::json(200, &health_payload(app)),
        ("GET", "/api/catalog") => {
            let mut value = serde_json::to_value(&app.pack.catalog).unwrap_or(Value::Null);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("api_version".to_string(), json!(API_VERSION));
            }
            Response::json(200, &value)
        }
        ("GET", "/api/mesh") => match mesh_payload(&app.pack) {
            Ok(v) => Response::json(200, &v),
            Err(e) => Response::error(500, "mesh_failed", e),
        },
        ("GET", "/api/rig") => {
            let mut value = app.pack.rig.summary();
            if let Some(obj) = value.as_object_mut() {
                obj.insert("api_version".to_string(), json!(API_VERSION));
            }
            Response::json(200, &value)
        }
        ("GET", "/api/rig/skin-weights") => {
            let rig = &app.pack.rig;
            let vertex_count = rig.weights.len();
            let total_influences: usize = rig.weights.iter().map(Vec::len).sum();
            let mut weights = Vec::with_capacity(total_influences);
            let mut joint_indices = Vec::with_capacity(total_influences);
            let mut counts = Vec::with_capacity(vertex_count);
            for entries in &rig.weights {
                counts.push(entries.len() as u8);
                for &(jidx, w) in entries {
                    weights.push(w);
                    joint_indices.push(jidx as u8);
                }
            }
            let meta = json!({
                "api_version": API_VERSION,
                "format": "skin-weights-v1",
                "rig_id": rig.spec.rig_id,
                "vertex_count": vertex_count,
                "joint_count": rig.spec.joints.len(),
                "max_influences": rig.diagnostics.max_influences,
                "total_influences": total_influences,
                "weights_float_count": weights.len(),
                "joint_indices_byte_count": joint_indices.len(),
                "counts_byte_count": counts.len(),
                "weights_diagnostics": rig.diagnostics,
            });
            let meta_bytes = match serde_json::to_vec(&meta) {
                Ok(b) => b,
                Err(e) => {
                    return Response::error(500, "skin_weights_serialize_failed", e.to_string());
                }
            };
            let padded = (meta_bytes.len() + 3) & !3;
            let weights_offset = 4 + padded;
            let joint_offset = weights_offset + weights.len() * 4;
            let counts_offset = joint_offset + joint_indices.len();
            let mut out = Vec::with_capacity(counts_offset + counts.len());
            out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(&meta_bytes);
            out.resize(weights_offset, 0);
            for v in &weights {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&joint_indices);
            out.extend_from_slice(&counts);
            let mut resp = Response::new(200, "application/octet-stream", out);
            resp.extra_headers.push((
                "X-Character-Studio-SkinWeights".to_string(),
                "skin-weights-v1".to_string(),
            ));
            resp
        }
        ("POST", "/api/rig/playback-bind") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let start = Instant::now();
            let parsed: EvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let mut state = parsed.state;
            state.rig = None;
            let base = match evaluate(&app.pack, &state) {
                Ok(ev) => ev,
                Err(e) => return Response::error(422, "evaluation_failed", e),
            };
            let mut part_bind_meta = Vec::new();
            let mut part_bind_data = Vec::<u8>::new();
            let body_base_bytes = base.positions.len() * 4;
            let fitted = match app.pack.rig.fit(&base.positions) {
                Ok(f) => f,
                Err(e) => return Response::error(422, "rig_fit_failed", e),
            };
            for part in &app.pack.parts.parts {
                if !base.modular_parts.iter().any(|p| p.id == part.part_id) {
                    continue;
                }
                let part_positions = match app.pack.parts.fit_part_rest_positions(
                    part,
                    &state.parts,
                    &base.positions,
                    &fitted,
                    Some(&app.pack.render),
                ) {
                    Ok(p) => p,
                    Err(e) => return Response::error(422, "part_bind_failed", e),
                };
                let float_count = part_positions.len();
                let byte_offset = body_base_bytes + part_bind_data.len();
                part_bind_meta.push(json!({
                    "part_id": part.part_id,
                    "hair_fit": base.modular_parts.iter().find(|p|p.id==part.part_id).and_then(|p|p.hair_fit.as_ref()),
                    "vertex_count": float_count / 3,
                    "data_byte_offset": byte_offset,
                    "base_positions_float_count": float_count,
                }));
                for v in part_positions {
                    part_bind_data.extend_from_slice(&v.to_le_bytes());
                }
            }
            let rig = &app.pack.rig;
            let joints: Vec<Value> = fitted
                .joints
                .iter()
                .map(|j| {
                    let local = j.bind_local.to_cols_array();
                    let world_inv = j.bind_world.inverse().to_cols_array();
                    let (_, bind_local_q, _) = j.bind_local.to_scale_rotation_translation();
                    json!({
                        "index": j.index,
                        "name": j.name,
                        "parent_index": j.parent_index,
                        "parent": j.parent_index.map(|p| rig.spec.joints[p].name.clone()),
                        "role": j.role,
                        "semantic_alias": j.semantic_alias,
                        "weighted": j.weighted,
                        "deform": j.deform,
                        "leaf_marker": j.leaf_marker,
                        "mirror": j.mirror,
                        "bind_head": [j.bind_head.x, j.bind_head.y, j.bind_head.z],
                        "bind_tail": [j.bind_tail.x, j.bind_tail.y, j.bind_tail.z],
                        "bind_local_cols": local,
                        "bind_local_rotation_xyzw": [bind_local_q.x, bind_local_q.y, bind_local_q.z, bind_local_q.w],
                        "bind_world_inv_cols": world_inv,
                    })
                })
                .collect();
            let sockets: Vec<Value> = rig
                .spec
                .sockets
                .iter()
                .map(|s| {
                    json!({
                        "name": s.name,
                        "parent": s.parent,
                        "parent_index": rig.joint_by_name.get(&s.parent).copied(),
                        "local_translation": s.local_translation,
                        "local_rotation_xyzw": s.local_rotation_xyzw,
                    })
                })
                .collect();
            let mut grip_state = crate::rig::RigState::rest(&rig.spec.rig_id);
            let (grip_pose, equipment_reports) =
                match crate::equipment::apply_grip_pose_with_authoring(
                    &app.pack,
                    &state,
                    &mut grip_state,
                    Some(&fitted),
                    Some(&base.positions),
                ) {
                    Ok((g, reports)) => (g, reports),
                    Err(e) => return Response::error(422, "grip_pose_failed", e),
                };
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            let meta = json!({
                "api_version": API_VERSION,
                "revision": parsed.revision,
                "format": "playback-bind-v1",
                "rig_id": rig.spec.rig_id,
                "schema_version": rig.spec.schema_version,
                "source_fbx_sha256": rig.weights_source_fbx_sha256,
                "skinned_vertex_count": rig.weights.len(),
                "base_positions_float_count": base.positions.len(),
                "base_positions_byte_length": base.positions.len() * 4,
                "parts": part_bind_meta,
                "bind_ms": elapsed,
                "joints": joints,
                "sockets": sockets,
                "grip_pose": grip_pose,
                "equipment_reports": equipment_reports,
                "weights_diagnostics": rig.diagnostics,
                "warnings": rig.spec.notes,
            });
            let meta_bytes = match serde_json::to_vec(&meta) {
                Ok(b) => b,
                Err(e) => return Response::error(500, "bind_serialize_failed", e.to_string()),
            };
            let padded = (meta_bytes.len() + 3) & !3;
            let mut out =
                Vec::with_capacity(4 + padded + base.positions.len() * 4 + part_bind_data.len());
            out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(&meta_bytes);
            out.resize(4 + padded, 0);
            for v in &base.positions {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&part_bind_data);
            let mut resp = Response::new(200, "application/octet-stream", out);
            resp.extra_headers.push((
                "X-Character-Studio-Bind".to_string(),
                "playback-bind-v1".to_string(),
            ));
            resp
        }
        ("GET", "/api/rig/weights") => {
            let Some(bone) = req.query.get("bone").filter(|s| !s.is_empty()) else {
                return Response::error(
                    400,
                    "missing_bone",
                    "query parameter 'bone' is required (joint name or semantic alias)",
                );
            };
            match app.pack.rig.bone_weights(bone) {
                Ok(map) => match serde_json::to_value(map) {
                    Ok(mut value) => {
                        if let Some(obj) = value.as_object_mut() {
                            obj.insert("api_version".to_string(), json!(API_VERSION));
                        }
                        Response::json(200, &value)
                    }
                    Err(e) => Response::error(500, "rig_weights_failed", e.to_string()),
                },
                Err(e) => Response::error(404, "unknown_bone", e),
            }
        }
        ("GET", path) if path.starts_with("/api/pigment/") => {
            let key = &path["/api/pigment/".len()..];
            match crate::preset::pigment(key).and_then(|p| std::fs::read(p).ok()) {
                Some(bytes) => Response::new(
                    200,
                    if key == "skin" {
                        "image/jpeg"
                    } else {
                        "image/png"
                    },
                    bytes,
                ),
                None => Response::error(404, "not_found", "unknown pigment"),
            }
        }
        ("GET", "/api/parts") => Response::json(
            200,
            &json!({
                "api_version": API_VERSION,
                "schema_version": crate::parts::PARTS_SCHEMA_VERSION,
                "parts": app.pack.parts.summaries(),
                "warnings": app.pack.parts.warnings,
                "note": "Phase F1 modular part library: MHCLO+OBJ+MHMAT parsed independently in Rust; fitted from unposed morphed canonical body positions; full transferred authoring weights remain in Rust and GLB carries strongest-4 normalized weights.",
            }),
        ),
        ("GET", path) if path.starts_with("/api/parts/") => {
            let rest = path.trim_start_matches("/api/parts/");
            let segs: Vec<&str> = rest.split('/').collect();
            if segs.len() == 3 && segs[1] == "texture" {
                let id = segs[0];
                let kind = segs[2];
                if !matches!(kind, "diffuse" | "normal" | "ao") {
                    return Response::error(404, "not_found", "part texture kind not found");
                }
                match app.pack.parts.texture_path(id, kind) {
                    Some(path) => match std::fs::read(path) {
                        Ok(bytes) => {
                            let lower = path.to_string_lossy().to_ascii_lowercase();
                            let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                                "image/jpeg"
                            } else {
                                "image/png"
                            };
                            let mut resp = Response::new(200, mime, bytes);
                            resp.extra_headers
                                .push(("Cache-Control".to_string(), "no-store".to_string()));
                            resp
                        }
                        Err(_) => Response::error(404, "not_found", "part texture unreadable"),
                    },
                    None => Response::error(404, "not_found", "part texture not available"),
                }
            } else if segs.len() == 1 && !segs[0].is_empty() {
                match app.pack.parts.get(segs[0]) {
                    Some(p) => Response::json(200, &p.summary()),
                    None => Response::error(404, "not_found", "part not found"),
                }
            } else {
                Response::error(404, "not_found", "part route not found")
            }
        }
        ("GET", "/api/animations") => {
            let mut value = app.animation_summary();
            if let Some(obj) = value.as_object_mut() {
                obj.insert("api_version".to_string(), json!(API_VERSION));
            }
            Response::json(200, &value)
        }
        ("POST", "/api/animations/import") => {
            if let Err(r) = require_import_checks(req) {
                return r;
            }
            let raw_name = req
                .query
                .get("filename")
                .map(String::as_str)
                .unwrap_or("mixamo_clip.fbx");
            let filename: String = raw_name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("mixamo_clip.fbx")
                .chars()
                .filter(|c| !c.is_control())
                .take(180)
                .collect();
            let filename = if filename.trim().is_empty() {
                "mixamo_clip.fbx".to_string()
            } else {
                filename
            };
            match crate::mixamo_import::import_mixamo_fbx(&app.pack.rig, &req.body, &filename) {
                Ok((clip, summary)) => {
                    let id = clip.animation_id.clone();
                    let already = match app.imported_animations.lock() {
                        Ok(map) => map.contains_key(&id),
                        Err(_) => {
                            return Response::error(
                                500,
                                "animation_store_failed",
                                "imported animation store lock poisoned",
                            );
                        }
                    };
                    if let Err(e) =
                        crate::animation::write_imported_clip_gz(&app.animation_store_dir, &clip)
                    {
                        return Response::error(500, "animation_persist_failed", format!("{e:#}"));
                    }
                    match app.imported_animations.lock() {
                        Ok(mut map) => {
                            map.entry(id.clone()).or_insert(clip);
                        }
                        Err(_) => {
                            return Response::error(
                                500,
                                "animation_store_failed",
                                "imported animation store lock poisoned",
                            );
                        }
                    }
                    Response::json(
                        200,
                        &json!({
                            "api_version": API_VERSION,
                            "imported": true,
                            "already_loaded": already,
                            "persisted": true,
                            "animation_id": id,
                            "summary": summary,
                        }),
                    )
                }
                Err(e) => Response::error(422, "mixamo_import_failed", format!("{e:#}")),
            }
        }
        ("GET", path) if path.starts_with("/api/animations/") => {
            let id = path.trim_start_matches("/api/animations/");
            if id == "import" {
                return Response::error(405, "method_not_allowed", "method not allowed");
            }
            if id.contains('/') || id.is_empty() {
                return Response::error(404, "not_found", "animation not found");
            }
            match app.animation_clip(id) {
                Some(clip) => match serde_json::to_value(&clip) {
                    Ok(mut value) => {
                        if let Some(obj) = value.as_object_mut() {
                            obj.insert("api_version".to_string(), json!(API_VERSION));
                        }
                        Response::json(200, &value)
                    }
                    Err(e) => Response::error(500, "animation_serialize_failed", e.to_string()),
                },
                None => Response::error(404, "not_found", "animation not found"),
            }
        }
        ("GET", "/api/custom-models") => {
            let models = app.custom_models.lock().unwrap();
            let items: Vec<Value> = models.values().map(|m| m.summary()).collect();
            Response::json(
                200,
                &json!({
                    "api_version": API_VERSION,
                    "schema_version": crate::custom::CUSTOM_MODEL_SCHEMA_VERSION,
                    "models": items,
                    "store_dir": app.custom_models_dir.display().to_string(),
                    "warnings": app.custom_model_warnings,
                    "note": "Experimental auto-rig for static meshes onto the shared 66-joint LAS rig. No artist weights or production acceptance.",
                }),
            )
        }
        ("POST", "/api/custom-models/import") => {
            if let Err(r) = require_import_checks(req) {
                return r;
            }
            let raw_name = req
                .query
                .get("filename")
                .map(String::as_str)
                .unwrap_or("custom_model.fbx");
            let filename: String = raw_name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("custom_model.fbx")
                .chars()
                .filter(|c| !c.is_control())
                .take(180)
                .collect();
            let filename = if filename.trim().is_empty() {
                "custom_model.fbx".to_string()
            } else {
                filename
            };
            match crate::custom::import_custom_fbx(&app.pack.rig.spec, &req.body, &filename) {
                Ok(model) => {
                    if let Err(e) = crate::custom::save_custom_model(&app.custom_models_dir, &model)
                    {
                        return Response::error(
                            500,
                            "custom_model_persist_failed",
                            format!("{e:#}"),
                        );
                    }
                    let summary = model.summary();
                    let id = model.id.clone();
                    let source_sha = model.source_sha256.clone();
                    match app.custom_models.lock() {
                        Ok(mut map) => {
                            map.insert(id.clone(), model);
                        }
                        Err(_) => {
                            return Response::error(
                                500,
                                "custom_model_store_failed",
                                "custom model store lock poisoned",
                            );
                        }
                    }
                    Response::json(
                        200,
                        &json!({
                            "api_version": API_VERSION, "imported": true, "persisted": true,
                            "autorig": true, "model_id": id, "source_sha256": source_sha, "model": summary,
                        }),
                    )
                }
                Err(e) => Response::error(422, "custom_model_import_failed", format!("{e:#}")),
            }
        }
        ("GET", path) if path.starts_with("/api/custom-models/") => {
            let rest = path.trim_start_matches("/api/custom-models/");
            let parts: Vec<&str> = rest.split('/').collect();
            let (id, texture_map) = match parts.as_slice() {
                [id] if !id.is_empty() => (*id, None),
                [id, "texture", map] if !id.is_empty() && !map.is_empty() => (*id, Some(*map)),
                _ => return Response::error(404, "not_found", "custom model route not found"),
            };
            let models = app.custom_models.lock().unwrap();
            let Some(model) = models.get(id) else {
                return Response::error(404, "not_found", format!("custom model '{id}' not found"));
            };
            if let Some(map) = texture_map {
                return match crate::custom::serve_texture_bytes(model, map) {
                    Some((bytes, mime)) => Response::new(200, mime, bytes.to_vec()),
                    None => Response::error(404, "not_found", format!("texture '{map}' not found")),
                };
            }
            Response::json(200, &model.detail())
        }
        ("POST", "/api/playback/evaluate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let start = Instant::now();
            let parsed: PlaybackEvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            if !parsed.time.is_finite() {
                return Response::error(422, "invalid_playback_time", "time must be finite");
            }
            let Some(clip) = app.animation_clip(&parsed.animation_id) else {
                return Response::error(
                    404,
                    "unknown_animation",
                    format!("unknown animation '{}'", parsed.animation_id),
                );
            };
            let rig_state = match clip.sample_pose(&parsed.variant, parsed.time) {
                Ok(s) => s,
                Err(e) => return Response::error(422, "invalid_playback_variant", e),
            };
            let mut state = parsed.state;
            state.rig = Some(rig_state.to_value());
            match evaluate(&app.pack, &state) {
                Ok(Evaluation {
                    positions,
                    normals,
                    bounds,
                    active_targets,
                    parts_visible,
                    modular_parts,
                    body_mask,
                    rig,
                    pre_rig_positions: _,
                    warnings,
                    grip_pose: _,
                    equipment_reports: _,
                }) => {
                    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                    let vertex_count = positions.len() / 3;
                    let meta = json!({
                        "api_version": API_VERSION,
                        "revision": parsed.revision,
                        "evaluation_ms": elapsed,
                        "binary_format": "playback-float32-v1",
                        "canonical_vertex_count": vertex_count,
                        "positions_float_count": positions.len(),
                        "normals_float_count": normals.len(),
                        "playback_animation_id": clip.animation_id,
                        "playback_variant": parsed.variant,
                        "playback_time_s": parsed.time.clamp(0.0, clip.duration_s()),
                        "playback_duration_s": clip.duration_s(),
                        "bounds": bounds,
                        "active_targets": active_targets,
                        "active_target_count": active_targets.len(),
                        "parts_visible": parts_visible,
                        "modular_parts": modular_parts,
                        "body_mask": body_mask,
                        "rig": rig,
                        "warnings": warnings,
                    });
                    let meta_bytes = match serde_json::to_vec(&meta) {
                        Ok(b) => b,
                        Err(e) => {
                            return Response::error(
                                500,
                                "playback_serialize_failed",
                                e.to_string(),
                            );
                        }
                    };
                    let padded_meta_len = (meta_bytes.len() + 3) & !3;
                    let total = 4 + padded_meta_len + positions.len() * 4 + normals.len() * 4;
                    let mut out = Vec::with_capacity(total);
                    out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
                    out.extend_from_slice(&meta_bytes);
                    out.resize(4 + padded_meta_len, 0);
                    for v in &positions {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                    for v in &normals {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                    let mut resp = Response::new(200, "application/octet-stream", out);
                    resp.extra_headers.push((
                        "X-Character-Studio-Playback".to_string(),
                        "binary-float32-v1".to_string(),
                    ));
                    resp
                }
                Err(e) => Response::error(422, "evaluation_failed", e),
            }
        }
        ("POST", "/api/phase-f/reduction") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            #[derive(Deserialize)]
            struct RedReq {
                state: CharacterState,
                target: usize,
                #[serde(default)]
                preview: bool,
                #[serde(default)]
                algorithm: Option<String>,
            }
            let parsed: RedReq = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            if !crate::reduce::TIERS.contains(&parsed.target) {
                return Response::error(
                    422,
                    "invalid_target",
                    "target must be one of 7500, 5000, 2500, 1000, 400",
                );
            }
            let algorithm = match parsed.algorithm.as_deref() {
                None => crate::reduce::ReductionAlgorithm::Qem,
                Some(value) => match crate::reduce::ReductionAlgorithm::parse(value) {
                    Ok(a) => a,
                    Err(e) => return Response::error(422, "invalid_algorithm", e.to_string()),
                },
            };
            if parsed.preview {
                match crate::reduce::reduction_preview(
                    &app.pack,
                    &parsed.state,
                    parsed.target,
                    algorithm,
                ) {
                    Ok(value) => Response::json(200, &value),
                    Err(e) => Response::error(500, "reduction_preview_failed", format!("{e:#}")),
                }
            } else {
                let clip = app.animation_clip("mixamo_walking");
                match crate::reduce::measure_reduction_with_algorithm(
                    &app.pack,
                    &parsed.state,
                    parsed.target,
                    clip.as_ref(),
                    algorithm,
                ) {
                    Ok(measure) => {
                        Response::json(200, &serde_json::to_value(measure).unwrap_or(Value::Null))
                    }
                    Err(e) => Response::error(500, "reduction_failed", format!("{e:#}")),
                }
            }
        }
        ("POST", "/api/phase-f/cloth") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            #[derive(Deserialize)]
            struct ClothReq {
                state: CharacterState,
                #[serde(default)]
                clip_id: Option<String>,
                #[serde(default)]
                variant: Option<String>,
                #[serde(default)]
                duration_s: Option<f64>,
                #[serde(default)]
                fps: Option<f64>,
                #[serde(default)]
                cloth_override: Option<crate::cloth::ClothConfig>,
                #[serde(default)]
                pose_mode: Option<String>,
                #[serde(default)]
                preroll_cycles: Option<u32>,
            }
            let parsed: ClothReq = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let cfg = parsed
                .cloth_override
                .clone()
                .or_else(|| parsed.state.cloth.clone())
                .unwrap_or_else(|| crate::cloth::ClothConfig {
                    enabled: true,
                    ..Default::default()
                });
            let cfg = if cfg.enabled {
                cfg
            } else {
                crate::cloth::ClothConfig {
                    enabled: true,
                    ..cfg
                }
            };
            let fps = parsed.fps.unwrap_or(30.0);
            let duration = parsed.duration_s.unwrap_or(1.5);
            let pose_mode = parsed.pose_mode.as_deref().unwrap_or("clip");
            let result = match pose_mode {
                "static" => crate::cloth::simulate_cloth_static(
                    &app.pack,
                    &parsed.state,
                    duration,
                    fps,
                    &cfg,
                ),
                "clip" => {
                    let clip_id = parsed.clip_id.as_deref().unwrap_or("mixamo_walking");
                    let Some(clip) = app.animation_clip(clip_id) else {
                        return Response::error(
                            404,
                            "unknown_animation",
                            format!("unknown animation '{clip_id}'"),
                        );
                    };
                    let variant = parsed.variant.as_deref().unwrap_or("in_place");
                    let preroll = parsed.preroll_cycles.unwrap_or(0);
                    if preroll > 0 {
                        crate::cloth::simulate_cloth_looped(
                            &app.pack,
                            &parsed.state,
                            &clip,
                            variant,
                            duration,
                            fps,
                            &cfg,
                            preroll,
                        )
                    } else {
                        crate::cloth::simulate_cloth(
                            &app.pack,
                            &parsed.state,
                            &clip,
                            variant,
                            duration,
                            fps,
                            &cfg,
                        )
                    }
                }
                other => {
                    return Response::error(
                        400,
                        "invalid_pose_mode",
                        format!("unsupported pose_mode '{other}'"),
                    );
                }
            };
            match result {
                Ok(res) => Response::json(200, &serde_json::to_value(res).unwrap_or(Value::Null)),
                Err(e) => Response::error(422, "cloth_simulation_failed", e),
            }
        }
        ("GET", "/api/phase-f/cloth/profiles") => {
            Response::json(200, &crate::cloth::profiles_json())
        }
        ("POST", "/api/phase-f/simulate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            #[derive(Deserialize)]
            struct SimReq {
                state: CharacterState,
                #[serde(default)]
                clip_id: Option<String>,
                #[serde(default)]
                variant: Option<String>,
                #[serde(default)]
                duration_s: Option<f64>,
                #[serde(default)]
                fps: Option<f64>,
                #[serde(default)]
                dynamics_override: Option<crate::secondary::SecondaryConfig>,
            }
            let parsed: SimReq = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let cfg = parsed
                .dynamics_override
                .clone()
                .or_else(|| parsed.state.dynamics.clone())
                .unwrap_or_else(|| crate::secondary::SecondaryConfig {
                    enabled: true,
                    ..Default::default()
                });
            let cfg = if cfg.enabled {
                cfg
            } else {
                crate::secondary::SecondaryConfig {
                    enabled: true,
                    ..cfg
                }
            };
            let clip_id = parsed.clip_id.as_deref().unwrap_or("mixamo_walking");
            let Some(clip) = app.animation_clip(clip_id) else {
                return Response::error(
                    404,
                    "unknown_animation",
                    format!("unknown animation '{clip_id}'"),
                );
            };
            let variant = parsed.variant.as_deref().unwrap_or("in_place");
            let duration = parsed.duration_s.unwrap_or(1.5);
            let fps = parsed.fps.unwrap_or(30.0);
            match crate::secondary::simulate(
                &app.pack,
                &parsed.state,
                &clip,
                variant,
                duration,
                fps,
                &cfg,
            ) {
                Ok(res) => Response::json(200, &serde_json::to_value(res).unwrap_or(Value::Null)),
                Err(e) => Response::error(422, "secondary_simulation_failed", e),
            }
        }
        ("POST", "/api/phase-f/diagnose") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: EvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match evaluate(&app.pack, &parsed.state) {
                Ok(ev) => {
                    let report = crate::f3::diagnose(&app.pack, &parsed.state, &ev);
                    Response::json(200, &serde_json::to_value(report).unwrap_or(Value::Null))
                }
                Err(e) => Response::error(422, "diagnostics_failed", e),
            }
        }
        ("POST", "/api/evaluate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let start = Instant::now();
            let parsed: EvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match evaluate(&app.pack, &parsed.state) {
                Ok(Evaluation {
                    positions,
                    normals,
                    bounds,
                    active_targets,
                    parts_visible,
                    modular_parts,
                    body_mask,
                    rig,
                    pre_rig_positions: _,
                    warnings,
                    grip_pose,
                    equipment_reports,
                }) => {
                    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                    Response::json(
                        200,
                        &json!({
                            "api_version": API_VERSION,
                            "revision": parsed.revision,
                            "evaluation_ms": elapsed,
                            "positions": positions,
                            "normals": normals,
                            "bounds": bounds,
                            "active_targets": active_targets,
                            "active_target_count": active_targets.len(),
                            "parts_visible": parts_visible,
                            "modular_parts": modular_parts,
                            "body_mask": body_mask,
                            "rig": rig,
                            "grip_pose": grip_pose,
                            "equipment_reports": equipment_reports,
                            "warnings": warnings,
                        }),
                    )
                }
                Err(e) => Response::error(422, "evaluation_failed", e),
            }
        }
        ("POST", "/api/landmarks") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let state: CharacterState = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match evaluate(&app.pack, &state) {
                Ok(evaluation) => {
                    match build_landmark_report(&app.pack, &state, &evaluation.positions) {
                        Ok(report) => Response::json(
                            200,
                            &serde_json::to_value(report).unwrap_or(Value::Null),
                        ),
                        Err(e) => Response::error(500, "landmark_failed", e),
                    }
                }
                Err(e) => Response::error(422, "landmark_validation_failed", e),
            }
        }
        ("GET", "/api/studio/demo") => match app.studio_payload() {
            Ok(payload) => {
                let mut value = crate::studio::studio_payload_json(&payload);
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("api_version".to_string(), json!(API_VERSION));
                }
                Response::json(200, &value)
            }
            Err(e) => Response::error(500, "studio_demo_failed", format!("{e:#}")),
        },
        ("GET", "/api/studio/layers") => match crate::action_library::layers_payload() {
            Ok(v) => Response::json(200, &v),
            Err(e) => Response::error(500, "layer_library_failed", format!("{e:#}")),
        },
        // Asked once per change of body or outfit, never during playback.
        ("POST", "/api/studio/arm-clearance") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: EvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let found = app.studio_payload().and_then(|p| {
                crate::motion_set::timeline_turns(&app.pack, &parsed.state, &p.clips)
            });
            match found {
                Ok(v) => Response::json(200, &v),
                Err(e) => Response::error(422, "arm_clearance_failed", format!("{e:#}")),
            }
        }
        ("POST", "/api/studio/layers/validate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let model: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match crate::action_library::validate_model(&model) {
                Ok(errors) => Response::json(200, &json!({ "errors": errors })),
                Err(e) => Response::error(500, "layer_library_failed", format!("{e:#}")),
            }
        }
        // Reference evaluation for parity checks, never called during playback.
        ("POST", "/api/studio/layers/simulate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match crate::action_library::simulate(&body) {
                Ok(v) => Response::json(200, &v),
                Err(e) => Response::error(422, "layer_simulation_failed", format!("{e:#}")),
            }
        }
        ("GET", "/api/studio/authored-clips") => {
            let n = app.pack.rig.spec.joints.len();
            let (clips, warnings) =
                crate::studio::load_authored_clips_from_dir(&app.authored_clips_dir, n);
            Response::json(
                200,
                &json!({
                    "api_version": API_VERSION,
                    "authored_store": true,
                    "source_animations_immutable": true,
                    "store_dir": app.authored_clips_dir.display().to_string(),
                    "clips": clips,
                    "warnings": warnings,
                }),
            )
        }
        ("POST", "/api/studio/authored-clips") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let meta: crate::studio::AuthoredClipMeta = match serde_json::from_slice(&req.body) {
                Ok(m) => m,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let n = app.pack.rig.spec.joints.len();
            match crate::studio::save_authored_clip_to_dir(&app.authored_clips_dir, meta, n) {
                Ok(meta) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "saved": true,
                        "source_animations_immutable": true,
                        "clip_id": meta.clip_id,
                        "keyframe_count": meta.keyframes.len(),
                        "clip": meta,
                    }),
                ),
                Err(e) => Response::error(422, "authored_clip_rejected", e),
            }
        }
        ("POST", "/api/studio/authored-clips/delete") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: AuthoredDeleteRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            if !parsed.clip_id.starts_with("authored_")
                || parsed.clip_id.contains('/')
                || parsed.clip_id.contains('\\')
                || parsed.clip_id.contains("..")
            {
                return Response::error(
                    400,
                    "invalid_authored_clip_id",
                    "only original authored_* clips can be deleted",
                );
            }
            let path = app
                .authored_clips_dir
                .join(format!("{}.json", parsed.clip_id));
            let deleted = match std::fs::remove_file(&path) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => return Response::error(500, "authored_delete_failed", e.to_string()),
            };
            Response::json(
                200,
                &json!({"deleted": deleted, "clip_id": parsed.clip_id, "source_animations_immutable": true}),
            )
        }
        ("GET", "/api/studio/attack-definitions") => {
            let clips = app.available_animation_clips();
            let mut payload = match app.studio_payload() {
                Ok(p) => p,
                Err(e) => return Response::error(500, "studio_demo_failed", format!("{e:#}")),
            };
            let _ = &clips;
            let tracked: crate::studio::AttackDefinition =
                match serde_json::from_str(crate::studio::ATTACK_DEFINITIONS_JSON) {
                    Ok(def) => def,
                    Err(e) => {
                        return Response::error(
                            500,
                            "tracked_attack_invalid",
                            format!("parse tracked attack definition: {e}"),
                        );
                    }
                };
            let (saved, warnings) = crate::studio::load_attack_definitions_from_dir(
                &app.attack_definitions_dir,
                &app.pack.rig.spec,
                &payload.clips,
                &payload.authored_clips,
            );
            for def in saved {
                let _ = crate::studio::merge_attack_definition_into_payload(
                    &mut payload,
                    def,
                    &app.pack.rig.spec,
                );
            }
            Response::json(
                200,
                &json!({
                    "api_version": API_VERSION,
                    "attack_store": true,
                    "source_animations_immutable": true,
                    "store_dir": app.attack_definitions_dir.display().to_string(),
                    "default_attack_id": payload.attack_definition_id,
                    "tracked_example": tracked,
                    "definitions": payload.attack_definitions,
                    "warnings": warnings,
                }),
            )
        }
        ("POST", "/api/studio/attack-definitions") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let def: crate::studio::AttackDefinition = match serde_json::from_slice(&req.body) {
                Ok(d) => d,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let payload = match app.studio_payload() {
                Ok(p) => p,
                Err(e) => return Response::error(500, "studio_demo_failed", format!("{e:#}")),
            };
            match crate::studio::save_attack_definition_to_dir(
                &app.attack_definitions_dir,
                def,
                &app.pack.rig.spec,
                &payload.clips,
                &payload.authored_clips,
            ) {
                Ok(def) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "saved": true,
                        "source_animations_immutable": true,
                        "attack_id": def.attack_id,
                        "schema_version": def.schema_version,
                        "definition": def,
                    }),
                ),
                Err(e) => Response::error(422, "attack_definition_rejected", e),
            }
        }
        ("POST", "/api/studio/attack-definitions/delete") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: AttackDeleteRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            if !parsed.attack_id.starts_with("attack_")
                || parsed.attack_id.contains('/')
                || parsed.attack_id.contains('\\')
                || parsed.attack_id.contains("..")
            {
                return Response::error(
                    400,
                    "invalid_attack_id",
                    "only versioned attack_* definitions can be deleted",
                );
            }
            let path = app
                .attack_definitions_dir
                .join(format!("{}.json", parsed.attack_id));
            let deleted = match std::fs::remove_file(&path) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => return Response::error(500, "attack_delete_failed", e.to_string()),
            };
            Response::json(
                200,
                &json!({
                    "deleted": deleted,
                    "attack_id": parsed.attack_id,
                    "source_animations_immutable": true,
                }),
            )
        }
        ("GET", "/api/equipment-presets") => {
            let (presets, warnings) = crate::equipment_presets::load_equipment_presets_from_dir(
                &app.equipment_presets_dir,
                &app.pack,
            );
            Response::json(
                200,
                &json!({
                    "api_version": API_VERSION,
                    "equipment_presets": true,
                    "schema_version": crate::equipment_presets::EQUIPMENT_PRESET_SCHEMA_VERSION,
                    "store_dir": app.equipment_presets_dir.display().to_string(),
                    "shared_item_presets": true,
                    "character_overrides_location": "character recipe parts[id] fields",
                    "presets": presets,
                    "warnings": warnings,
                }),
            )
        }
        ("POST", "/api/equipment-presets") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let mut preset: crate::equipment_presets::EquipmentPreset =
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::error(400, "invalid_json", e.to_string()),
                };
            if preset.source.trim().is_empty() {
                preset.source = "character_studio_ui".into();
            }
            match crate::equipment_presets::save_equipment_preset_to_dir(
                &app.equipment_presets_dir,
                &app.pack,
                preset,
            ) {
                Ok(saved) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "saved": true,
                        "shared_item_preset": true,
                        "character_state_untouched": true,
                        "preset_id": saved.preset_id,
                        "preset_revision": saved.preset_revision,
                        "preset": saved,
                    }),
                ),
                Err(e) => Response::error(422, "equipment_preset_rejected", e),
            }
        }
        ("POST", "/api/equipment-presets/validate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let preset: crate::equipment_presets::EquipmentPreset =
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::error(400, "invalid_json", e.to_string()),
                };
            match crate::equipment_presets::validate_equipment_preset(&app.pack, &preset) {
                Ok(()) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "valid": true,
                        "compatible_equipment": preset.item.equipment_id,
                        "preset_id": preset.preset_id,
                        "preset_revision": preset.preset_revision,
                    }),
                ),
                Err(e) => Response::error(422, "equipment_preset_rejected", e),
            }
        }
        ("POST", "/api/equipment-presets/apply") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: EquipmentPresetApplyRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let preset = match crate::equipment_presets::get_equipment_preset_from_dir(
                &app.equipment_presets_dir,
                &app.pack,
                &parsed.preset_id,
            ) {
                Ok(p) => p,
                Err(e) => return Response::error(422, "equipment_preset_apply_failed", e),
            };
            let target = parsed
                .equipment_id
                .as_deref()
                .unwrap_or(&preset.item.equipment_id);
            let patch = match crate::equipment_presets::apply_equipment_preset(
                &app.pack, &preset, target,
            ) {
                Ok(p) => p,
                Err(e) => return Response::error(422, "equipment_preset_incompatible", e),
            };
            let Some(asset) = app.pack.parts.get(target) else {
                return Response::error(
                    404,
                    "unknown_equipment",
                    format!("unknown equipment '{target}'"),
                );
            };
            let merged = match crate::equipment_presets::apply_patch_to_part_value(
                parsed.current_part.as_ref(),
                asset,
                &patch,
            ) {
                Ok(v) => v,
                Err(e) => return Response::error(422, "equipment_preset_apply_failed", e),
            };
            // Verify the resulting per-part state against the part library's
            // strict parser (finite fields, mode/contract/joint compatibility).
            if let Err(e) = app.pack.parts.parse_instance(asset, &merged) {
                return Response::error(422, "equipment_preset_apply_failed", e);
            }
            Response::json(
                200,
                &json!({
                    "api_version": API_VERSION,
                    "applied": true,
                    "preset_id": preset.preset_id,
                    "preset_revision": preset.preset_revision,
                    "equipment_id": target,
                    "shared_item_preset_preserved": true,
                    "character_overrides": "recipe parts[id]; subsequent character edits do not mutate the stored preset",
                    "part_patch": patch,
                    "merged_part": merged,
                }),
            )
        }
        ("POST", "/api/equipment-presets/delete") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: EquipmentPresetDeleteRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            match crate::equipment_presets::delete_equipment_preset_from_dir(
                &app.equipment_presets_dir,
                &parsed.preset_id,
            ) {
                Ok(deleted) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "deleted": deleted,
                        "preset_id": parsed.preset_id,
                        "shared_item_preset": true,
                        "character_state_untouched": true,
                    }),
                ),
                Err(e) => Response::error(400, "equipment_preset_delete_failed", e),
            }
        }
        ("POST", "/api/studio/collision/evaluate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: StudioCollisionRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let mut payload = match app.studio_payload() {
                Ok(p) => p,
                Err(e) => return Response::error(500, "studio_demo_failed", format!("{e:#}")),
            };
            let n = app.pack.rig.spec.joints.len();
            if let Some(overrides) = &parsed.authored_clips_override {
                for meta in overrides.values() {
                    if let Err(e) = crate::studio::merge_authored_clip_into_payload(
                        &mut payload,
                        meta.clone(),
                        n,
                    ) {
                        return Response::error(422, "studio_evaluation_failed", e);
                    }
                }
            }
            if let Some(def) = &parsed.attack_override {
                if let Err(e) = crate::studio::merge_attack_definition_into_payload(
                    &mut payload,
                    def.clone(),
                    &app.pack.rig.spec,
                ) {
                    return Response::error(422, "studio_evaluation_failed", e);
                }
            }
            let def = match parsed.attack_override.clone() {
                Some(def) => def,
                None => match payload
                    .attack_definitions
                    .get(&payload.attack_definition_id)
                    .cloned()
                    .or_else(|| payload.attack_definitions.values().next().cloned())
                {
                    Some(def) => def,
                    None => {
                        return Response::error(
                            404,
                            "attack_definition_missing",
                            "no attack definition available",
                        );
                    }
                },
            };
            let target_cfg = parsed
                .target_mannequin_override
                .clone()
                .unwrap_or_else(|| def.target_mannequin.clone());
            let mut accuracy = crate::collision::SweepAccuracy {
                sample_spacing_m: def.sweep_interface.sample_spacing_m,
                max_rotation_per_step_deg: def.sweep_interface.max_rotation_per_step_deg,
                max_substeps: def.sweep_interface.max_substeps,
                max_time_step_s: def.sweep_interface.max_time_step_s,
            };
            if let Some(a) = &parsed.accuracy_override {
                if let Some(v) = a.sample_spacing_m {
                    accuracy.sample_spacing_m = v;
                }
                if let Some(v) = a.max_rotation_per_step_deg {
                    accuracy.max_rotation_per_step_deg = v;
                }
                if let Some(v) = a.max_substeps {
                    accuracy.max_substeps = v;
                }
                if let Some(v) = a.max_time_step_s {
                    accuracy.max_time_step_s = v;
                }
            }
            let options = crate::collision::SweepOptions {
                instance_id: parsed
                    .instance_id
                    .clone()
                    .unwrap_or_else(|| "attack_instance_preview".into()),
                already_hit_keys: parsed.already_hit_keys.clone(),
                canceled: parsed.canceled,
                compare_reference: parsed.compare_reference.unwrap_or(false),
                render_fps: parsed.render_fps,
            };
            let config = parsed.config_override.as_ref().unwrap_or(&payload.config);
            let base_contact = parsed
                .contact_correction_override
                .as_ref()
                .unwrap_or(&payload.contact_correction);
            let actor_facing = parsed
                .actor_facing_override
                .as_ref()
                .unwrap_or(&payload.actor_facing);
            let extras = crate::studio::StudioExtras {
                authored_clips: Some(&payload.authored_clips),
                contact_correction: Some(base_contact),
                equipment: Some(&payload.equipment),
                equipment_override: parsed.equipment_override.as_ref(),
                attack: Some(&def),
                actor_facing: Some(actor_facing),
            };
            let attention = parsed
                .attention_override
                .as_ref()
                .unwrap_or(&payload.attention);
            let ik = parsed.ik_override.as_ref().unwrap_or(&payload.ik_contact);
            let shield = parsed
                .shield_target_override
                .as_ref()
                .unwrap_or(&payload.shield_target);
            match crate::studio::evaluate_attack_collision_for_definition(
                &app.pack,
                &parsed.state,
                &payload.clips,
                config,
                Some(attention),
                Some(ik),
                Some(shield),
                &extras,
                &def,
                &target_cfg,
                accuracy,
                &options,
            ) {
                Ok(evaluation) => Response::json(
                    200,
                    &json!({
                        "api_version": API_VERSION,
                        "revision": parsed.revision,
                        "attack_definition_id": def.attack_id,
                        "source_content_fingerprint": def.source_content_fingerprint,
                        "accuracy": accuracy,
                        "evaluation": evaluation,
                    }),
                ),
                Err(e) => Response::error(422, "collision_evaluation_failed", e),
            }
        }
        ("POST", "/api/studio/export") => handle_studio_export(req, app),
        ("POST", "/api/studio/evaluate") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let parsed: StudioEvaluateRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            let mut payload = match app.studio_payload() {
                Ok(p) => p,
                Err(e) => return Response::error(500, "studio_demo_failed", format!("{e:#}")),
            };
            let n = app.pack.rig.spec.joints.len();
            if let Some(overrides) = &parsed.authored_clips_override {
                for meta in overrides.values() {
                    if let Err(e) = crate::studio::merge_authored_clip_into_payload(
                        &mut payload,
                        meta.clone(),
                        n,
                    ) {
                        return Response::error(422, "studio_evaluation_failed", e);
                    }
                }
            }
            if let Some(def) = &parsed.attack_override {
                if let Err(e) = crate::studio::merge_attack_definition_into_payload(
                    &mut payload,
                    def.clone(),
                    &app.pack.rig.spec,
                ) {
                    return Response::error(422, "studio_evaluation_failed", e);
                }
            }
            let config = parsed.config_override.as_ref().unwrap_or(&payload.config);
            let duration = parsed
                .timeline_duration_s
                .unwrap_or(payload.timeline.duration_s);
            let looped = parsed.timeline_looped.unwrap_or(payload.timeline.looped);
            let attention = parsed
                .attention_override
                .as_ref()
                .unwrap_or(&payload.attention);
            let ik_contact = parsed.ik_override.as_ref().unwrap_or(&payload.ik_contact);
            let shield_target = parsed
                .shield_target_override
                .as_ref()
                .unwrap_or(&payload.shield_target);
            let attack_def = parsed.attack_override.as_ref().or_else(|| {
                payload
                    .attack_definitions
                    .get(&payload.attack_definition_id)
            });
            let actor_facing = parsed
                .actor_facing_override
                .as_ref()
                .unwrap_or(&payload.actor_facing);
            let extras = crate::studio::StudioExtras {
                authored_clips: Some(&payload.authored_clips),
                contact_correction: Some(
                    parsed
                        .contact_correction_override
                        .as_ref()
                        .unwrap_or(&payload.contact_correction),
                ),
                equipment: Some(&payload.equipment),
                equipment_override: parsed.equipment_override.as_ref(),
                attack: attack_def,
                actor_facing: Some(actor_facing),
            };
            match crate::studio::evaluate_studio_full(
                &app.pack,
                &parsed.state,
                &payload.clips,
                config,
                duration,
                looped,
                parsed.timeline_time,
                Some(attention),
                Some(ik_contact),
                Some(shield_target),
                Some(&extras),
            ) {
                Ok(result) => {
                    let mut value = match serde_json::to_value(&result) {
                        Ok(v) => v,
                        Err(e) => {
                            return Response::error(500, "studio_serialize_failed", e.to_string());
                        }
                    };
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert("api_version".to_string(), json!(API_VERSION));
                        obj.insert("revision".to_string(), json!(parsed.revision));
                    }
                    Response::json(200, &value)
                }
                Err(e) => Response::error(422, "studio_evaluation_failed", e),
            }
        }
        ("POST", "/api/export") => {
            if let Err(r) = require_post_checks(req) {
                return r;
            }
            let format = req.query.get("format").map(String::as_str).unwrap_or("");
            if format != "obj"
                && format != "json"
                && format != "landmarks"
                && format != "glb"
                && format != "glb_reduced"
                && format != "glb_dynamic"
                && format != "cloth_cache"
            {
                return Response::error(
                    400,
                    "invalid_format",
                    "format must be 'obj', 'json', 'landmarks', 'glb', 'glb_reduced', 'glb_dynamic' or 'cloth_cache'",
                );
            }
            let animation_id = req
                .query
                .get("animation")
                .map(String::as_str)
                .filter(|s| !s.is_empty());
            let animation_variant = req
                .query
                .get("variant")
                .map(String::as_str)
                .unwrap_or("both");
            if animation_id.is_some()
                && !matches!(animation_variant, "both" | "root_motion" | "in_place")
            {
                return Response::error(
                    400,
                    "invalid_animation_variant",
                    "variant must be 'both', 'root_motion' or 'in_place'",
                );
            }
            let state: CharacterState = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(e) => return Response::error(400, "invalid_json", e.to_string()),
            };
            // Validate the complete state and refs before exporting.
            let evaluation = match evaluate(&app.pack, &state) {
                Ok(e) => e,
                Err(e) => return Response::error(422, "export_validation_failed", e),
            };
            let slug = slug_name(&state);
            if format == "json" {
                match export_state_json(&state) {
                    Ok(text) => Response::new(200, "application/json; charset=utf-8", text)
                        .attachment(&format!("{slug}.json")),
                    Err(e) => Response::error(500, "export_failed", e.to_string()),
                }
            } else if format == "landmarks" {
                match build_landmark_report(&app.pack, &state, &evaluation.positions)
                    .and_then(|r| serde_json::to_string_pretty(&r).map_err(|e| e.to_string()))
                {
                    Ok(text) => Response::new(200, "application/json; charset=utf-8", text)
                        .attachment(&format!("{slug}_landmarks.json")),
                    Err(e) => Response::error(500, "export_failed", e),
                }
            } else if format == "glb_dynamic" {
                let Some(anim_id) = animation_id else {
                    return Response::error(
                        422,
                        "animation_required",
                        "glb_dynamic requires animation=<clip_id>",
                    );
                };
                let Some(clip) = app.animation_clip(anim_id) else {
                    return Response::error(
                        404,
                        "unknown_animation",
                        format!("unknown animation '{anim_id}'"),
                    );
                };
                let requested_variants: Vec<&str> = if animation_variant == "both" {
                    clip.variants.iter().map(|v| v.id.as_str()).collect()
                } else if animation_variant == "root_motion" {
                    vec!["root_motion"]
                } else {
                    vec!["in_place"]
                };
                for variant_id in &requested_variants {
                    if clip.variant(variant_id).is_none() {
                        return Response::error(
                            422,
                            "invalid_animation_variant",
                            format!(
                                "animation '{}' has no variant '{}'",
                                clip.animation_id, variant_id
                            ),
                        );
                    }
                }
                let Some(cfg) = state.dynamics.clone() else {
                    return Response::error(
                        422,
                        "secondary_config_required",
                        "glb_dynamic requires state.dynamics secondary configuration",
                    );
                };
                if let Err(e) = cfg.validate() {
                    return Response::error(422, "invalid_secondary_config", e);
                }
                if !cfg.enabled {
                    return Response::error(
                        422,
                        "secondary_disabled",
                        "glb_dynamic requires enabled secondary dynamics",
                    );
                }
                let specs: Vec<crate::glb::GlbAnimation<'_>> = requested_variants
                    .iter()
                    .map(|variant_id| crate::glb::GlbAnimation {
                        name: format!("{}__{}", clip.animation_id, variant_id),
                        clip: &clip,
                        variant_id,
                    })
                    .collect();
                match crate::interchange::export_glb_dynamic(
                    &app.pack,
                    &state,
                    &evaluation,
                    &specs,
                    &cfg,
                ) {
                    Ok(export) => {
                        let mut resp = Response::new(200, "model/gltf-binary", export.bytes)
                            .attachment(&format!("{slug}_dynamic.glb"));
                        resp.extra_headers.push((
                            "X-Character-Studio-Dynamic-Schema".into(),
                            format!(
                                "{} v{}",
                                crate::interchange::DYNAMIC_GLB_SCHEMA,
                                crate::interchange::DYNAMIC_GLB_SCHEMA_VERSION
                            ),
                        ));
                        resp.extra_headers
                            .push(("X-Character-Studio-Base-Joints".into(), "66".into()));
                        resp.extra_headers.push((
                            "X-Character-Studio-Dynamic-Base-Joint-Contract".into(),
                            "66".into(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Dynamic-Extension-Joints".into(),
                            export.report.secondary_extension_joint_count.to_string(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Unsupported-Effects".into(),
                            export.report.unsupported_effects.join(" | "),
                        ));
                        resp
                    }
                    Err(e) => Response::error(500, "dynamic_glb_export_failed", format!("{e:#}")),
                }
            } else if format == "cloth_cache" {
                let Some(anim_id) = animation_id else {
                    return Response::error(
                        422,
                        "animation_required",
                        "cloth_cache requires animation=<clip_id>",
                    );
                };
                let Some(clip) = app.animation_clip(anim_id) else {
                    return Response::error(
                        404,
                        "unknown_animation",
                        format!("unknown animation '{anim_id}'"),
                    );
                };
                let variant = if animation_variant == "root_motion" {
                    "root_motion"
                } else {
                    "in_place"
                };
                if clip.variant(variant).is_none() {
                    return Response::error(
                        422,
                        "invalid_animation_variant",
                        format!(
                            "animation '{}' has no variant '{}'",
                            clip.animation_id, variant
                        ),
                    );
                }
                let Some(cfg) = state.cloth.clone() else {
                    return Response::error(
                        422,
                        "cloth_config_required",
                        "cloth_cache requires state.cloth configuration",
                    );
                };
                if !cfg.enabled {
                    return Response::error(
                        422,
                        "cloth_disabled",
                        "cloth_cache requires enabled cloth simulation",
                    );
                }
                let fps: f64 = req
                    .query
                    .get("fps")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(30.0);
                let duration: f64 = req
                    .query
                    .get("duration_s")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| clip.duration_s());
                let preroll: u32 = req
                    .query
                    .get("preroll_cycles")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(crate::interchange::INTERCHANGE_DEFAULT_PREROLL_CYCLES);
                match crate::interchange::export_cloth_cache(
                    &app.pack, &state, &clip, variant, duration, fps, preroll, &cfg,
                ) {
                    Ok(cache) => match serde_json::to_vec_pretty(&cache) {
                        Ok(bytes) => {
                            let mut resp =
                                Response::new(200, "application/json; charset=utf-8", bytes)
                                    .attachment(&format!(
                                        "{slug}_{}_{}_cloth_cache.json",
                                        clip.animation_id, variant
                                    ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Cloth-Cache-Format".into(),
                                format!("{} v{}", cache.format, cache.schema_version),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Cloth-Cache-Key".into(),
                                cache.source.cache_key.clone(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Cloth-Cache-Checksum".into(),
                                cache.checksum_sha256.clone(),
                            ));
                            resp.extra_headers.push((
                                "X-Character-Studio-Cloth-Cache-Frames".into(),
                                cache.frames.len().to_string(),
                            ));
                            resp
                        }
                        Err(e) => {
                            Response::error(500, "cloth_cache_serialize_failed", e.to_string())
                        }
                    },
                    Err(e) => Response::error(422, "cloth_cache_export_failed", format!("{e:#}")),
                }
            } else if format == "glb_reduced" {
                let target: usize = req
                    .query
                    .get("target")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(5000);
                if !crate::reduce::TIERS.contains(&target) {
                    return Response::error(
                        422,
                        "invalid_target",
                        "target must be one of 7500, 5000, 2500, 1000, 400",
                    );
                }
                let algorithm = match req.query.get("algorithm").map(String::as_str) {
                    None => crate::reduce::ReductionAlgorithm::Qem,
                    Some(value) => match crate::reduce::ReductionAlgorithm::parse(value) {
                        Ok(a) => a,
                        Err(e) => return Response::error(422, "invalid_algorithm", e.to_string()),
                    },
                };
                let topo = match crate::reduce::build_topology_with_algorithm(
                    &app.pack, &state, target, algorithm,
                ) {
                    Ok(t) => t,
                    Err(e) => return Response::error(500, "reduction_failed", format!("{e:#}")),
                };
                let clip_opt = animation_id.and_then(|id| app.animation_clip(id));
                if animation_id.is_some() && clip_opt.is_none() {
                    return Response::error(
                        404,
                        "unknown_animation",
                        animation_id.unwrap_or("").to_string(),
                    );
                }
                let anims = if let Some(clip) = &clip_opt {
                    let variants: Vec<&str> = if animation_variant == "both" {
                        clip.variants.iter().map(|v| v.id.as_str()).collect()
                    } else if animation_variant == "root_motion" {
                        vec!["root_motion"]
                    } else {
                        vec!["in_place"]
                    };
                    variants
                        .into_iter()
                        .filter_map(|v| {
                            clip.variant(v).map(|_| crate::reduce::ReducedAnimation {
                                name: if v == "in_place" {
                                    "walk_in_place"
                                } else {
                                    "walk_root_motion"
                                },
                                clip,
                                variant_id: v,
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                match crate::reduce::export_reduced_glb(&app.pack, &state, &topo, &anims) {
                    Ok(export) => {
                        let mut resp =
                            Response::new(200, "model/gltf-binary", export.bytes).attachment(
                                &format!("{slug}_reduced_{}_{}.glb", target, algorithm.as_str()),
                            );
                        resp.extra_headers.push((
                            "X-Character-Studio-Reduced-Triangles".into(),
                            topo.total_humanoid_triangles.to_string(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Reduction-Target".into(),
                            target.to_string(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Reduction-Algorithm".into(),
                            algorithm.as_str().to_string(),
                        ));
                        resp
                    }
                    Err(e) => Response::error(500, "reduced_export_failed", format!("{e:#}")),
                }
            } else if format == "glb" {
                let glb_result = if let Some(anim_id) = animation_id {
                    let Some(clip) = app.animation_clip(anim_id) else {
                        return Response::error(
                            404,
                            "unknown_animation",
                            format!("unknown animation '{anim_id}'"),
                        );
                    };
                    let requested_variants: Vec<&str> = if animation_variant == "both" {
                        clip.variants.iter().map(|v| v.id.as_str()).collect()
                    } else {
                        vec![animation_variant]
                    };
                    for variant_id in &requested_variants {
                        if clip.variant(variant_id).is_none() {
                            return Response::error(
                                422,
                                "invalid_animation_variant",
                                format!(
                                    "animation '{}' has no variant '{}'",
                                    clip.animation_id, variant_id
                                ),
                            );
                        }
                    }
                    let specs: Vec<GlbAnimation<'_>> = requested_variants
                        .iter()
                        .map(|variant_id| GlbAnimation {
                            name: format!("{}__{}", clip.animation_id, variant_id),
                            clip: &clip,
                            variant_id,
                        })
                        .collect();
                    export_glb_with_animations(&app.pack, &state, &evaluation, &specs)
                } else {
                    export_glb(&app.pack, &state, &evaluation)
                };
                match glb_result {
                    Ok(export) => {
                        let mut resp = Response::new(200, "model/gltf-binary", export.bytes)
                            .attachment(&format!("{slug}.glb"));
                        resp.extra_headers.push((
                            "X-Character-Studio-Glb-Bytes".to_string(),
                            export.report.file_bytes.to_string(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Four-Influence-Max-Error-M".to_string(),
                            format!("{:.9}", export.report.four_influence_max_error_m),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Part-Four-Influence-Max-Error-M".to_string(),
                            format!("{:.9}", export.report.part_four_influence_max_error_m),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Modular-Part-Count".to_string(),
                            export.report.modular_part_count.to_string(),
                        ));
                        resp.extra_headers.push((
                            "X-Character-Studio-Animation-Count".to_string(),
                            export.report.animation_count.to_string(),
                        ));
                        if !export.report.unsupported_effects.is_empty() {
                            resp.extra_headers.push((
                                "X-Character-Studio-Unsupported-Effects".to_string(),
                                export.report.unsupported_effects.join(" | "),
                            ));
                        }
                        if !export.report.animations.is_empty() {
                            resp.extra_headers.push((
                                "X-Character-Studio-Animation-Names".to_string(),
                                export
                                    .report
                                    .animations
                                    .iter()
                                    .map(|a| a.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(","),
                            ));
                        }
                        resp
                    }
                    Err(e) => Response::error(500, "export_failed", e.to_string()),
                }
            } else {
                match export_obj(&app.pack, &state, &evaluation) {
                    Ok(text) => Response::new(200, "text/plain; charset=utf-8", text)
                        .attachment(&format!("{slug}.obj")),
                    Err(e) => Response::error(500, "export_failed", e.to_string()),
                }
            }
        }
        ("GET", "/api/export")
        | ("GET", "/api/landmarks")
        | ("POST", "/api/health")
        | ("POST", "/api/catalog")
        | ("POST", "/api/mesh")
        | ("POST", "/api/rig")
        | ("POST", "/api/rig/weights")
        | ("POST", "/api/rig/skin-weights")
        | ("GET", "/api/rig/playback-bind")
        | ("POST", "/api/parts")
        | ("POST", "/api/animations")
        | ("POST", "/api/studio/demo")
        | ("GET", "/api/studio/evaluate")
        | ("GET", "/api/studio/export")
        | ("GET", "/api/playback/evaluate") => {
            Response::error(405, "method_not_allowed", "method not allowed")
        }
        ("POST", path) if path.starts_with("/api/animations/") => {
            Response::error(405, "method_not_allowed", "method not allowed")
        }
        ("POST", path) if path.starts_with("/api/parts/") => {
            Response::error(405, "method_not_allowed", "method not allowed")
        }
        _ => Response::error(404, "not_found", "API route not found"),
    }
}

#[derive(Deserialize, Default)]
struct ExportAccuracyRequest {
    #[serde(default)]
    sample_spacing_m: Option<f64>,
    #[serde(default)]
    max_rotation_per_step_deg: Option<f64>,
    #[serde(default)]
    max_substeps: Option<u32>,
    #[serde(default)]
    max_time_step_s: Option<f64>,
}

#[derive(Deserialize)]
struct StudioExportRequest {
    #[serde(default)]
    revision: u64,
    state: CharacterState,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    sample_fps: Option<f64>,
    #[serde(default)]
    root_motion_policy: Option<String>,
    #[serde(default)]
    include_collision: Option<bool>,
    #[serde(default)]
    compare_reference: Option<bool>,
    #[serde(default)]
    config_override: Option<pose_compose::CompositionConfig>,
    #[serde(default)]
    attention_override: Option<crate::studio::AttentionConfig>,
    #[serde(default)]
    actor_facing_override: Option<crate::studio::ActorFacingConfig>,
    #[serde(default)]
    ik_override: Option<crate::studio::IkContactConfig>,
    #[serde(default)]
    shield_target_override: Option<crate::studio::ShieldTargetConfig>,
    #[serde(default)]
    equipment_override: Option<crate::studio::EquipmentConfig>,
    #[serde(default)]
    contact_correction_override: Option<crate::studio::ContactCorrectionConfig>,
    #[serde(default)]
    authored_clips_override: Option<BTreeMap<String, crate::studio::AuthoredClipMeta>>,
    #[serde(default)]
    attack_override: Option<crate::studio::AttackDefinition>,
    #[serde(default)]
    target_mannequin_override: Option<crate::collision::TargetMannequinConfig>,
    #[serde(default)]
    accuracy_override: Option<ExportAccuracyRequest>,
}

fn handle_studio_export(req: &Request, app: &AppState) -> Response {
    if let Err(r) = require_post_checks(req) {
        return r;
    }
    let parsed: StudioExportRequest = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => return Response::error(400, "invalid_json", e.to_string()),
    };
    let mode = parsed.mode.clone().unwrap_or_else(|| "bundle".into());
    if !matches!(
        mode.as_str(),
        "bundle" | "composed_animation" | "attack_definition"
    ) {
        return Response::error(
            400,
            "invalid_export_mode",
            "mode must be 'bundle', 'composed_animation' or 'attack_definition'",
        );
    }
    let sample_fps = parsed.sample_fps.unwrap_or(30.0);
    if !sample_fps.is_finite() || sample_fps < 1.0 || sample_fps > 120.0 {
        return Response::error(
            422,
            "invalid_sample_fps",
            "sample_fps must be finite in 1..=120",
        );
    }
    let mut payload = match app.studio_payload() {
        Ok(p) => p,
        Err(e) => return Response::error(500, "studio_demo_failed", format!("{e:#}")),
    };
    let n = app.pack.rig.spec.joints.len();
    if let Some(overrides) = &parsed.authored_clips_override {
        for meta in overrides.values() {
            if let Err(e) =
                crate::studio::merge_authored_clip_into_payload(&mut payload, meta.clone(), n)
            {
                return Response::error(422, "studio_export_failed", e);
            }
        }
    }
    if let Some(def) = &parsed.attack_override {
        if let Err(e) = crate::studio::merge_attack_definition_into_payload(
            &mut payload,
            def.clone(),
            &app.pack.rig.spec,
        ) {
            return Response::error(422, "studio_export_failed", e);
        }
    }
    let def = match parsed.attack_override.clone() {
        Some(def) => def,
        None => match payload
            .attack_definitions
            .get(&payload.attack_definition_id)
            .cloned()
            .or_else(|| payload.attack_definitions.values().next().cloned())
        {
            Some(def) => def,
            None => {
                return Response::error(
                    404,
                    "attack_definition_missing",
                    "no attack definition available",
                );
            }
        },
    };
    let root_motion_policy = parsed
        .root_motion_policy
        .clone()
        .unwrap_or_else(|| def.root_motion_policy.clone());
    if !matches!(root_motion_policy.as_str(), "preserve_source" | "in_place") {
        return Response::error(
            422,
            "invalid_root_motion_policy",
            "root_motion_policy must be preserve_source or in_place",
        );
    }
    let total = def.total_duration_s();
    if !total.is_finite() || total <= 0.0 {
        return Response::error(
            422,
            "invalid_attack_duration",
            "attack duration must be positive",
        );
    }
    let frame_count = (total * sample_fps).ceil() as usize + 1;
    if frame_count > 4096 {
        return Response::error(
            422,
            "export_too_large",
            "sample_fps produces more than 4096 frames; lower sample_fps",
        );
    }
    let joint_names: Vec<String> = app
        .pack
        .rig
        .spec
        .joints
        .iter()
        .map(|j| j.name.clone())
        .collect();
    let root_idx = joint_names.iter().position(|n| n == "las_motion_root");
    // Strip any transient interactive/attack-preview events and add the
    // canonical retimed attack layer for deterministic composed export.
    let base_config = parsed.config_override.as_ref().unwrap_or(&payload.config);
    let mut export_config = base_config.clone();
    export_config.events.retain(|ev| {
        ev.clip_id != def.source_clip_id
            && !ev.id.starts_with("attack_timeline_")
            && !ev.id.starts_with("interactive_attack_")
    });
    let mut extras_attacks = def.clone();
    if root_motion_policy == "in_place" {
        // The attack layer root is already zero-masked; explicit policy
        // still applies to the sampled composed root translation below.
        extras_attacks.root_motion_policy = root_motion_policy.clone();
    }
    let exported_config =
        crate::studio::ensure_attack_event(&export_config, &extras_attacks, &joint_names);
    let base_contact = parsed
        .contact_correction_override
        .as_ref()
        .unwrap_or(&payload.contact_correction);
    let base_equipment = parsed
        .equipment_override
        .as_ref()
        .unwrap_or(&payload.equipment);
    let actor_base = parsed
        .actor_facing_override
        .as_ref()
        .unwrap_or(&payload.actor_facing);
    let extras = crate::studio::StudioExtras {
        authored_clips: Some(&payload.authored_clips),
        contact_correction: Some(base_contact),
        equipment: Some(&payload.equipment),
        equipment_override: Some(base_equipment),
        attack: Some(&extras_attacks),
        actor_facing: Some(actor_base),
    };
    let attention = parsed
        .attention_override
        .as_ref()
        .unwrap_or(&payload.attention);
    let ik = parsed.ik_override.as_ref().unwrap_or(&payload.ik_contact);
    let shield = parsed
        .shield_target_override
        .as_ref()
        .unwrap_or(&payload.shield_target);

    let mut frames = Vec::with_capacity(frame_count);
    let mut export_prev_yaw: Option<f64> = actor_base.previous_yaw_deg;
    for i in 0..frame_count {
        let t = ((i as f64) / sample_fps).min(total);
        let mut frame_extras = crate::studio::StudioExtras {
            authored_clips: extras.authored_clips,
            contact_correction: extras.contact_correction,
            equipment: extras.equipment,
            equipment_override: extras.equipment_override,
            attack: extras.attack,
            actor_facing: None,
        };
        let frame_actor_cfg = if actor_base.turn_style == "smooth" {
            let mut c = actor_base.clone();
            c.previous_yaw_deg = Some(export_prev_yaw.unwrap_or(actor_base.base_yaw_deg));
            c.turn_dt_s = Some(if i == 0 { 0.0 } else { 1.0 / sample_fps });
            Some(c)
        } else {
            None
        };
        frame_extras.actor_facing = Some(frame_actor_cfg.as_ref().unwrap_or(actor_base));
        let mut evaluation = match crate::studio::evaluate_studio_full(
            &app.pack,
            &parsed.state,
            &payload.clips,
            &exported_config,
            total,
            false,
            t,
            Some(attention),
            Some(ik),
            Some(shield),
            Some(&frame_extras),
        ) {
            Ok(ev) => ev,
            Err(e) => return Response::error(422, "studio_export_failed", e),
        };
        export_prev_yaw = Some(evaluation.actor_facing.yaw_deg);
        if root_motion_policy == "in_place" {
            if let Some(ri) = root_idx {
                let local_shift = evaluation.composed.translations[ri];
                evaluation.composed.translations[ri] = [0.0, 0.0, 0.0];
                let shift = evaluation.actor_facing.local_to_world_dir(local_shift);
                if shift.iter().any(|v| v.abs() > 1e-12) {
                    for p in &mut evaluation.joint_heads {
                        p[0] -= shift[0] as f32;
                        p[1] -= shift[1] as f32;
                        p[2] -= shift[2] as f32;
                    }
                    for s in &mut evaluation.sockets {
                        s.position[0] -= shift[0];
                        s.position[1] -= shift[1];
                        s.position[2] -= shift[2];
                    }
                    for proxy in [
                        &mut evaluation.equipment.sword,
                        &mut evaluation.equipment.shield,
                    ] {
                        proxy.position[0] -= shift[0];
                        proxy.position[1] -= shift[1];
                        proxy.position[2] -= shift[2];
                        if let Some(tip) = &mut proxy.tip {
                            tip[0] -= shift[0];
                            tip[1] -= shift[1];
                            tip[2] -= shift[2];
                        }
                    }
                    if let Some(attack) = &mut evaluation.attack {
                        for sh in &mut attack.collision_shapes {
                            if let Some(pos) = &mut sh.world_position {
                                pos[0] -= shift[0];
                                pos[1] -= shift[1];
                                pos[2] -= shift[2];
                            }
                        }
                    }
                }
            }
        }
        let attack_frame_meta = evaluation.attack.as_ref().map(|a| {
            json!({
                "attack_id": a.attack_id,
                "attack_time_s": a.attack_time_s,
                "source_time_s": a.source_time_s,
                "attack_frame": a.attack_frame,
                "source_frame": a.source_frame,
                "segment_index": a.segment_index,
                "segment_label": a.segment_label,
                "segment_role": a.segment_role,
                "playback_speed": a.playback_speed,
                "in_windup": a.in_windup,
                "in_strike": a.in_strike,
                "in_recovery": a.in_recovery,
                "can_cancel": a.can_cancel,
                "canceled": a.canceled,
                "events_enabled": a.events_enabled,
                "collision_eligible": a.collision_eligible,
                "active_windows": a.active_windows,
                "cancel_windows": a.cancel_windows,
                "recovery_windows": a.recovery_windows,
                "events": a.events,
                "collision_shapes": a.collision_shapes,
                "target_shapes": a.target_shapes,
                "target_mannequin": a.target_mannequin,
                "active_window_semantics": a.active_window_semantics,
            })
        });
        frames.push(json!({
            "index": i,
            "timeline_time_s": t,
            "actor_facing": evaluation.actor_facing,
            "attack": attack_frame_meta,
            "composed_pose": {
                "rotations": evaluation.composed.rotations,
                "translations": evaluation.composed.translations,
            },
            "claims": evaluation.claims,
            "active_layers": evaluation.active_layers,
            "conflicts": evaluation.conflicts,
            "constraints": {
                "attention": evaluation.attention,
                "ik_contact": evaluation.ik_contact,
                "shield_target": evaluation.shield_target,
                "authored": evaluation.authored,
                "contact_correction": evaluation.contact_correction,
            },
            "equipment": evaluation.equipment,
            "sockets": evaluation.sockets,
            "joint_heads": evaluation.joint_heads,
        }));
    }
    let def_value = match serde_json::to_value(&def) {
        Ok(v) => v,
        Err(e) => return Response::error(500, "studio_export_failed", e.to_string()),
    };
    let source_clip = payload.clips.get(&def.source_clip_id);
    let source_animation = json!({
        "clip_id": def.source_clip_id,
        "revision": def.source_revision,
        "content_fingerprint": def.source_content_fingerprint,
        "preserved_immutable": true,
        "owned_by_attack_definition": false,
        "duration_s": source_clip.map(|c| c.duration_s),
        "frame_count": source_clip.map(|c| c.frames.len()),
        "fps": def.source_fps,
        "source_start_s": def.source_start_s,
        "source_end_s": def.source_end_s,
    });
    let rig = json!({
        "rig_id": app.pack.rig.spec.rig_id,
        "content_fingerprint": crate::studio::rig_content_fingerprint(&app.pack.rig.spec),
        "joint_count": joint_names.len(),
        "joint_names": joint_names,
        "socket_names": payload.socket_names,
    });
    let definition_fingerprint = crate::studio::attack_definition_content_fingerprint(&def);
    let sample_eval = def.sample_at(0.0);
    let event_markers: Vec<Value> = sample_eval
        .events
        .iter()
        .map(|ev| {
            json!({
                "id": ev.id, "label": ev.label, "kind": ev.kind, "one_shot": ev.one_shot,
                "payload": ev.payload, "source_time_s": ev.source_time_s, "attack_time_s": ev.attack_time_s,
                "source_frame": ev.source_frame, "attack_frame": ev.attack_frame,
            })
        })
        .collect();
    let windows = json!({
        "active": sample_eval.active_windows,
        "cancel": sample_eval.cancel_windows,
        "recovery": sample_eval.recovery_windows,
    });
    let composed = json!({
        "format": "gon.composed_animation.v1",
        "schema_version": 1,
        "reproducible": true,
        "rig": rig,
        "source_animation": source_animation,
        "attack_definition_id": def.attack_id,
        "attack_definition_fingerprint": definition_fingerprint,
        "root_motion_policy": root_motion_policy,
        "sample_fps": sample_fps,
        "sample_count": frames.len(),
        "duration_s": total,
        "frames": frames,
        "events": event_markers,
        "windows": windows,
    });
    let attack_export = json!({
        "format": "gon.attack_definition_export.v1",
        "schema_version": 1,
        "reproducible": true,
        "rig": composed["rig"],
        "source_animation": composed["source_animation"],
        "definition_fingerprint": definition_fingerprint,
        "attack_definition": def_value,
    });
    let include_collision = parsed.include_collision.unwrap_or(true);
    let collision_evaluation = if include_collision && mode != "attack_definition" {
        let target_cfg = parsed
            .target_mannequin_override
            .clone()
            .unwrap_or_else(|| def.target_mannequin.clone());
        let mut accuracy = crate::collision::SweepAccuracy {
            sample_spacing_m: def.sweep_interface.sample_spacing_m,
            max_rotation_per_step_deg: def.sweep_interface.max_rotation_per_step_deg,
            max_substeps: def.sweep_interface.max_substeps,
            max_time_step_s: def.sweep_interface.max_time_step_s,
        };
        if let Some(a) = &parsed.accuracy_override {
            if let Some(v) = a.sample_spacing_m {
                accuracy.sample_spacing_m = v;
            }
            if let Some(v) = a.max_rotation_per_step_deg {
                accuracy.max_rotation_per_step_deg = v;
            }
            if let Some(v) = a.max_substeps {
                accuracy.max_substeps = v;
            }
            if let Some(v) = a.max_time_step_s {
                accuracy.max_time_step_s = v;
            }
        }
        let options = crate::collision::SweepOptions {
            instance_id: format!("export_{}", parsed.revision),
            already_hit_keys: Vec::new(),
            canceled: false,
            compare_reference: parsed.compare_reference.unwrap_or(false),
            render_fps: None,
        };
        match crate::studio::evaluate_attack_collision_for_definition(
            &app.pack,
            &parsed.state,
            &payload.clips,
            &exported_config,
            Some(attention),
            Some(ik),
            Some(shield),
            &extras,
            &def,
            &target_cfg,
            accuracy,
            &options,
        ) {
            Ok(ev) => {
                let mut val = serde_json::to_value(&ev).unwrap_or(Value::Null);
                if let Some(obj) = val.as_object_mut() {
                    let sample_count = ev.sweep_samples.len();
                    let path_count = ev.sweep_paths.len();
                    obj.remove("sweep_samples");
                    obj.remove("sweep_paths");
                    obj.insert("sweep_sample_count".into(), json!(sample_count));
                    obj.insert("sweep_path_count".into(), json!(path_count));
                }
                Some(val)
            }
            Err(e) => return Response::error(422, "studio_export_failed", e),
        }
    } else {
        None
    };
    let response = match mode.as_str() {
        "composed_animation" => composed,
        "attack_definition" => attack_export,
        _ => json!({
            "format": "gon.combat_authoring_export.v1",
            "schema_version": 1,
            "reproducible": true,
            "root_motion_policy": root_motion_policy,
            "rig": composed["rig"],
            "source_animation": composed["source_animation"],
            "sample_fps": sample_fps,
            "attack_definition_id": def.attack_id,
            "attack_definition_fingerprint": definition_fingerprint,
            "attack_definition": def_value,
            "composed_animation": {
                "format": "gon.composed_animation.v1",
                "schema_version": 1,
                "sample_count": composed["sample_count"],
                "duration_s": composed["duration_s"],
                "frames": composed["frames"],
                "events": composed["events"],
                "windows": composed["windows"],
            },
            "collision_evaluation": collision_evaluation.unwrap_or(Value::Null),
            "api_version": API_VERSION,
        }),
    };
    Response::json(200, &response)
}

fn handle_request(req: Request, app: &AppState) -> Response {
    if req.method != "GET" && req.method != "POST" {
        return Response::error(405, "method_not_allowed", "GET or POST required");
    }
    if req.path.starts_with("/api/") {
        return handle_api(&req, app);
    }
    if req.method != "GET" {
        return Response::error(405, "method_not_allowed", "static routes are GET only");
    }
    if !req.body.is_empty() {
        return Response::error(400, "bad_request", "GET request must not have a body");
    }
    match req.path.as_str() {
        "/" | "/index.html" => Response::new(200, "text/html; charset=utf-8", INDEX_HTML),
        "/style.css" => Response::new(200, "text/css; charset=utf-8", STYLE_CSS),
        "/pigment.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            include_str!("../web/pigment.js"),
        ),
        "/app.js" => Response::new(200, "application/javascript; charset=utf-8", APP_JS),
        "/animation-studio" | "/animation-studio/" => {
            Response::new(200, "text/html; charset=utf-8", ANIMATION_STUDIO_HTML)
        }
        "/animation-studio.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            ANIMATION_STUDIO_JS,
        ),
        "/custom-models" | "/custom-models/" => {
            Response::new(200, "text/html; charset=utf-8", CUSTOM_MODELS_HTML)
        }
        "/custom-models.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            CUSTOM_MODELS_JS,
        ),
        "/custom-models.css" => Response::new(200, "text/css; charset=utf-8", CUSTOM_MODELS_CSS),
        "/asset-generator" | "/asset-generator/" => {
            Response::new(200, "text/html; charset=utf-8", ASSET_GENERATOR_HTML)
        }
        "/asset-generator.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            ASSET_GENERATOR_JS,
        ),
        "/asset-generator.css" => {
            Response::new(200, "text/css; charset=utf-8", ASSET_GENERATOR_CSS)
        }
        "/equipment-studio" | "/equipment-studio/" => {
            Response::new(200, "text/html; charset=utf-8", EQUIPMENT_STUDIO_HTML)
        }
        "/equipment-studio.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            EQUIPMENT_STUDIO_JS,
        ),
        "/equipment-studio.css" => {
            Response::new(200, "text/css; charset=utf-8", EQUIPMENT_STUDIO_CSS)
        }
        "/studio.css" => Response::new(200, "text/css; charset=utf-8", STUDIO_CSS),
        "/pose-compose.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            POSE_COMPOSE_JS,
        ),
        "/combat-layers.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            COMBAT_LAYERS_JS,
        ),
        "/vendor/three.min.js" => Response::new(
            200,
            "application/javascript; charset=utf-8",
            THREE_JS.to_vec(),
        ),
        "/vendor/THREE-LICENSE.txt" => {
            Response::new(200, "text/plain; charset=utf-8", THREE_LICENSE)
        }
        _ => Response::error(404, "not_found", "asset or route not found"),
    }
}

pub fn serve(app: Arc<AppState>, listener: TcpListener) -> Result<()> {
    for incoming in listener.incoming() {
        match incoming {
            Ok(mut stream) => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                    let response = match read_request(&mut stream) {
                        Ok(req) => handle_request(req, &app),
                        Err(resp) => resp,
                    };
                    let _ = write_response(&mut stream, response);
                });
            }
            Err(e) => eprintln!("accept error: {e}"),
        }
    }
    Ok(())
}

pub fn bind_loopback(addr: SocketAddr) -> Result<TcpListener> {
    if !addr.ip().is_loopback() {
        anyhow::bail!(
            "refusing to bind non-loopback address {addr}; Character Studio binds loopback only by default"
        );
    }
    TcpListener::bind(addr).with_context(|| format!("failed to bind http://{addr}"))
}
