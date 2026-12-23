//! Extracted owner Mixamo animation clips (Phase E1–E3).
//!
//! Clips store local pose deltas relative to the preserved source rest pose in
//! canonical LAS rig-local axes. They are independent of character appearance
//! and anatomy parameters and are applied to the fitted rig by joint name.

use crate::rig::{RigPoseEntry, RigState};
use anyhow::{Context, Result, bail, ensure};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const ANIMATION_SCHEMA_VERSION: u32 = 1;
pub const ANIMATION_GZ: &[u8] = include_bytes!("../assets/animations/mixamo_walking_v1.json.gz");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationClip {
    pub schema_version: u32,
    pub animation_id: String,
    pub version: u32,
    pub name: String,
    pub rig_id: String,
    pub source: Value,
    pub rest_space_mapping: Value,
    pub variants: Vec<AnimationVariant>,
    #[serde(rename = "loop")]
    pub loop_info: Value,
    pub metrics: Value,
    pub frames: Vec<AnimationFrame>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationVariant {
    pub id: String,
    pub label: String,
    pub description: String,
    pub root_translation_policy: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationFrame {
    pub time: f64,
    #[serde(default)]
    pub root_translation: [f64; 3],
    pub pose: BTreeMap<String, ClipPoseEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipPoseEntry {
    pub rotation: [f64; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<[f64; 3]>,
}

pub struct AnimationLibrary {
    pub clips: Vec<AnimationClip>,
    pub embedded_gz_sha256: String,
    pub embedded_gz_bytes: usize,
}

impl AnimationLibrary {
    pub fn load_embedded(rig_spec: &crate::rig::RigSpec, source_fbx_sha256: &str) -> Result<Self> {
        let mut decoder = GzDecoder::new(ANIMATION_GZ);
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .context("failed to decompress embedded animation library")?;
        let clip: AnimationClip =
            serde_json::from_str(&text).context("invalid embedded animation JSON")?;
        validate_clip(&clip, rig_spec, source_fbx_sha256)?;
        let mut h = Sha256::new();
        h.update(ANIMATION_GZ);
        Ok(Self {
            clips: vec![clip],
            embedded_gz_sha256: hex::encode(h.finalize()),
            embedded_gz_bytes: ANIMATION_GZ.len(),
        })
    }

    pub fn get(&self, animation_id: &str) -> Option<&AnimationClip> {
        self.clips.iter().find(|c| c.animation_id == animation_id)
    }

    pub fn list_summary(&self) -> Value {
        let items: Vec<Value> = self.clips.iter().map(clip_summary).collect();
        json!({
            "schema_version": ANIMATION_SCHEMA_VERSION,
            "embedded_gz_sha256": self.embedded_gz_sha256,
            "embedded_gz_bytes": self.embedded_gz_bytes,
            "animations": items,
            "note": "Animation clips are stored separately from Character JSON appearance/morph parameters and map onto fitted rig joints by preserved rest-local pose deltas.",
        })
    }
}

/// Persist a derived imported clip as bounded gzip JSON. The source FBX itself
/// is never copied or modified; only the retargeted canonical clip data is
/// written, with an atomic temp-file rename.
pub fn write_imported_clip_gz(dir: &Path, clip: &AnimationClip) -> Result<PathBuf> {
    let id = &clip.animation_id;
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        bail!("invalid animation_id '{id}' for persistent storage");
    }
    std::fs::create_dir_all(dir)
        .with_context(|| format!("cannot create animation store directory {}", dir.display()))?;
    let path = dir.join(format!("{id}.json.gz"));
    let bytes = serde_json::to_vec(clip).context("serialize imported animation clip")?;
    if bytes.len() > 64 * 1024 * 1024 {
        bail!("serialized imported clip exceeds 64 MiB persistence bound");
    }
    let tmp = dir.join(format!(".{id}.{}.tmp", std::process::id()));
    {
        let file = std::fs::File::create(&tmp)
            .with_context(|| format!("cannot create temporary clip file {}", tmp.display()))?;
        let mut encoder = GzEncoder::new(file, Compression::default());
        encoder
            .write_all(&bytes)
            .context("write compressed imported animation clip")?;
        let file = encoder
            .finish()
            .context("finish compressed animation clip")?;
        file.sync_all().context("sync compressed animation clip")?;
    }
    std::fs::rename(&tmp, &path)
        .with_context(|| format!("cannot commit persistent animation clip {}", path.display()))?;
    Ok(path)
}

/// Load previously persisted imported clips from a directory. Invalid/corrupt
/// files are skipped with explicit warnings rather than failing server start
/// or silently substituting a different clip.
pub fn load_imported_clips(
    dir: &Path,
    rig_spec: &crate::rig::RigSpec,
    source_fbx_sha256: &str,
) -> (BTreeMap<String, AnimationClip>, Vec<String>) {
    let mut clips = BTreeMap::new();
    let mut warnings = Vec::new();
    if !dir.is_dir() {
        return (clips, warnings);
    }
    let canonical_dir = match dir.canonicalize() {
        Ok(p) => p,
        Err(e) => {
            warnings.push(format!(
                "animation store {} could not be resolved: {e}",
                dir.display()
            ));
            return (clips, warnings);
        }
    };
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&canonical_dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".json.gz") && !n.starts_with('.'))
            })
            .collect(),
        Err(e) => {
            warnings.push(format!(
                "animation store {} could not be read: {e}",
                dir.display()
            ));
            return (clips, warnings);
        }
    };
    files.sort();
    for path in files {
        let canonical = match path.canonicalize() {
            Ok(p) if p.starts_with(&canonical_dir) => p,
            Ok(_) => {
                warnings.push(format!(
                    "skipped animation store entry escaping store directory: {}",
                    path.display()
                ));
                continue;
            }
            Err(e) => {
                warnings.push(format!(
                    "skipped unresolvable animation store entry {}: {e}",
                    path.display()
                ));
                continue;
            }
        };
        let read_one = (|| -> Result<AnimationClip> {
            let file = std::fs::File::open(&canonical)
                .with_context(|| format!("cannot open {}", canonical.display()))?;
            let mut decoder = GzDecoder::new(file);
            let mut text = String::new();
            decoder
                .read_to_string(&mut text)
                .context("invalid gzip animation clip")?;
            ensure!(
                text.len() <= 64 * 1024 * 1024,
                "decompressed animation clip exceeds 64 MiB bound"
            );
            let clip: AnimationClip =
                serde_json::from_str(&text).context("invalid imported animation JSON")?;
            validate_clip(&clip, rig_spec, source_fbx_sha256)?;
            let expected_name = format!("{}.json.gz", clip.animation_id);
            ensure!(
                canonical
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == expected_name),
                "persisted animation filename does not match animation_id"
            );
            Ok(clip)
        })();
        match read_one {
            Ok(clip) => {
                if clips.contains_key(&clip.animation_id) {
                    warnings.push(format!(
                        "skipped duplicate persisted animation_id '{}' in {}",
                        clip.animation_id,
                        canonical.display()
                    ));
                } else {
                    clips.insert(clip.animation_id.clone(), clip);
                }
            }
            Err(e) => warnings.push(format!(
                "skipped invalid persisted animation {}: {e:#}",
                canonical.display()
            )),
        }
    }
    (clips, warnings)
}

pub fn clip_summary(clip: &AnimationClip) -> Value {
    let duration = clip.frames.last().map(|f| f.time).unwrap_or(0.0);
    json!({
        "animation_id": clip.animation_id,
        "version": clip.version,
        "name": clip.name,
        "rig_id": clip.rig_id,
        "duration_s": duration,
        "frame_count": clip.frames.len(),
        "fps": clip.source.get("fps").and_then(Value::as_f64).unwrap_or(0.0),
        "source_action": clip.source.get("action_name"),
        "source_fbx_filename": clip.source.get("fbx_filename"),
        "source_fbx_sha256": clip.source.get("fbx_sha256"),
        "source_frame_range": [clip.source.get("frame_start"), clip.source.get("frame_end")],
        "variants": clip.variants,
        "loop": clip.loop_info,
        "metrics": clip.metrics,
        "rest_space_mapping": {
            "mode": clip.rest_space_mapping.get("mode"),
            "units": clip.rest_space_mapping.get("units"),
            "axes": clip.rest_space_mapping.get("axes"),
            "rotation_order": clip.rest_space_mapping.get("rotation_order"),
        },
        "source_sampling": clip.source.get("sampling"),
        "source_rest_pose": clip.source.get("source_rest_pose"),
        "reconstruction_against_source_hips_max_position_error_m": clip.source.get("reconstruction_against_source_hips_max_position_error_m"),
        "reconstruction_against_source_hips_max_rotation_matrix_error": clip.source.get("reconstruction_against_source_hips_max_rotation_matrix_error"),
        "reconstruction_against_source_world_rotation_max_deg": clip.source.get("reconstruction_against_source_world_rotation_max_deg"),
        "translation_scale_factor": clip.metrics.get("translation_scale_factor"),
    })
}

pub(crate) fn validate_clip(
    clip: &AnimationClip,
    rig_spec: &crate::rig::RigSpec,
    source_fbx_sha256: &str,
) -> Result<()> {
    if clip.schema_version != ANIMATION_SCHEMA_VERSION {
        bail!(
            "unsupported animation schema_version {}; expected {ANIMATION_SCHEMA_VERSION}",
            clip.schema_version
        );
    }
    if clip.rig_id != rig_spec.rig_id {
        bail!(
            "animation rig_id '{}' does not match loaded rig '{}'",
            clip.rig_id,
            rig_spec.rig_id
        );
    }
    let src_hash = clip
        .source
        .get("fbx_sha256")
        .and_then(Value::as_str)
        .unwrap_or("");
    let retargeted_mode = clip.rest_space_mapping.get("mode").and_then(Value::as_str)
        == Some("world_pose_retarget_from_source_rest");
    if src_hash.is_empty()
        || (!retargeted_mode && !src_hash.eq_ignore_ascii_case(source_fbx_sha256))
    {
        bail!("animation source FBX hash is missing or does not match rig reference source hash");
    }
    if retargeted_mode && (src_hash.len() != 64 || !src_hash.chars().all(|c| c.is_ascii_hexdigit()))
    {
        bail!("retargeted animation source_sha256 must be a 64-character hex digest");
    }
    if clip.frames.is_empty() {
        bail!("animation has no frames");
    }
    let joints: std::collections::HashSet<&str> =
        rig_spec.joints.iter().map(|j| j.name.as_str()).collect();
    let weighted: std::collections::HashSet<&str> = rig_spec
        .joints
        .iter()
        .filter(|j| j.weighted)
        .map(|j| j.name.as_str())
        .collect();
    let mut prev_time = -1.0_f64;
    for (fi, frame) in clip.frames.iter().enumerate() {
        if !frame.time.is_finite() || frame.time < 0.0 {
            bail!("invalid animation frame time at {fi}");
        }
        if frame.time <= prev_time && fi > 0 {
            bail!("non-increasing animation timestamps at frame {fi}");
        }
        prev_time = frame.time;
        if !frame.root_translation.iter().all(|v| v.is_finite()) {
            bail!("non-finite root translation at frame {fi}");
        }
        if frame.pose.len() != weighted.len() {
            bail!(
                "animation frame {fi} has {} posed joints; expected weighted bone count {}",
                frame.pose.len(),
                weighted.len()
            );
        }
        for (name, entry) in &frame.pose {
            if !joints.contains(name.as_str()) {
                bail!("animation frame {fi} references unknown joint '{name}'");
            }
            if name != "mixamorig:Hips" && !weighted.contains(name.as_str()) {
                bail!("animation frame {fi} references non-weighted joint '{name}'");
            }
            if !entry.rotation.iter().all(|v| v.is_finite()) {
                bail!("non-finite rotation for {name} at frame {fi}");
            }
            let n = entry.rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !n.is_finite() || (n - 1.0).abs() > 1e-4 {
                bail!("non-unit rotation for {name} at frame {fi} (norm {n})");
            }
            if let Some(t) = entry.translation {
                if !t.iter().all(|v| v.is_finite()) {
                    bail!("non-finite translation for {name} at frame {fi}");
                }
                if name != "mixamorig:Hips" && t.iter().any(|v| v.abs() > 1e-9) {
                    bail!("non-hips translation on {name} at frame {fi} is unsupported");
                }
            }
        }
    }
    let duration = clip.frames.last().unwrap().time;
    if (duration - clip.source["duration_s"].as_f64().unwrap_or(-1.0)).abs() > 1e-6 {
        bail!("animation duration does not match source metadata");
    }
    let variant_ids: Vec<&str> = clip.variants.iter().map(|v| v.id.as_str()).collect();
    if !variant_ids.contains(&"root_motion") || !variant_ids.contains(&"in_place") {
        bail!("animation must provide root_motion and in_place variants");
    }
    for v in &clip.variants {
        match v.root_translation_policy.as_str() {
            "frame_root_translation" | "zero" => {}
            other => bail!("unsupported animation root_translation_policy '{other}'"),
        }
    }
    Ok(())
}

pub fn slerp_xyzw(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let mut b = b;
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    let raw = if dot > 0.9995 {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    } else {
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin_t = theta.sin();
        let w0 = ((1.0 - t) * theta).sin() / sin_t;
        let w1 = (t * theta).sin() / sin_t;
        [
            a[0] * w0 + b[0] * w1,
            a[1] * w0 + b[1] * w1,
            a[2] * w0 + b[2] * w1,
            a[3] * w0 + b[3] * w1,
        ]
    };
    let n = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2] + raw[3] * raw[3]).sqrt();
    if n > 0.0 {
        [raw[0] / n, raw[1] / n, raw[2] / n, raw[3] / n]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

impl AnimationClip {
    pub fn duration_s(&self) -> f64 {
        self.frames.last().map(|f| f.time).unwrap_or(0.0)
    }

    pub fn variant(&self, variant_id: &str) -> Option<&AnimationVariant> {
        self.variants.iter().find(|v| v.id == variant_id)
    }

    /// Sample a clip at time `t` in seconds (clamped to [0, duration]) with
    /// shortest-path quaternion slerp and linear translation interpolation.
    pub fn sample_pose(&self, variant_id: &str, time_s: f64) -> Result<RigState, String> {
        let variant = self
            .variant(variant_id)
            .ok_or_else(|| format!("unknown animation variant '{variant_id}'"))?;
        if !time_s.is_finite() {
            return Err("animation sample time must be finite".to_string());
        }
        let t = time_s.clamp(0.0, self.duration_s());
        let mut idx = 0usize;
        while idx + 1 < self.frames.len() && self.frames[idx + 1].time <= t + 1e-12 {
            idx += 1;
        }
        let (f0, f1, alpha) = if idx + 1 < self.frames.len() {
            let a = &self.frames[idx];
            let b = &self.frames[idx + 1];
            let span = (b.time - a.time).max(1e-12);
            (a, b, ((t - a.time) / span).clamp(0.0, 1.0))
        } else {
            let a = self.frames.last().unwrap();
            (a, a, 0.0)
        };
        let mut pose = BTreeMap::new();
        for (name, e0) in &f0.pose {
            let Some(e1) = f1.pose.get(name) else {
                return Err(format!("animation frame missing joint '{name}'"));
            };
            let rotation = slerp_xyzw(e0.rotation, e1.rotation, alpha);
            let t0 = e0.translation.unwrap_or([0.0; 3]);
            let t1 = e1.translation.unwrap_or([0.0; 3]);
            let trans = lerp3(t0, t1, alpha);
            let entry = RigPoseEntry {
                rotation,
                translation: trans,
            };
            pose.insert(name.clone(), entry);
        }
        if variant.root_translation_policy == "frame_root_translation" {
            let root_t = lerp3(f0.root_translation, f1.root_translation, alpha);
            pose.insert(
                "las_motion_root".to_string(),
                RigPoseEntry {
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    translation: root_t,
                },
            );
        }
        Ok(RigState {
            rig_id: self.rig_id.clone(),
            pose,
        })
    }
}
