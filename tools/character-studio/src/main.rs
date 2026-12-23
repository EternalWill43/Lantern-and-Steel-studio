use anyhow::{Context, Result, bail};
use character_studio::api::{AppState, bind_loopback, serve};
use character_studio::preset::{API_VERSION, MPFB_PACK_LABEL, SCHEMA_VERSION};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::path::PathBuf;

struct Args {
    asset_dir: Option<PathBuf>,
    custom_targets: Option<PathBuf>,
    animation_dir: Option<PathBuf>,
    listen: Option<String>,
    manifest: bool,
    help: bool,
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        asset_dir: std::env::var_os("CHARACTER_STUDIO_MPFB_DATA").map(PathBuf::from),
        custom_targets: None,
        animation_dir: None,
        listen: None,
        manifest: false,
        help: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--asset-dir" => {
                let value = it
                    .next()
                    .context("--asset-dir needs a path to an MPFB data directory")?;
                args.asset_dir = Some(PathBuf::from(value));
            }
            "--custom-targets" => {
                let value = it.next().context("--custom-targets needs a directory")?;
                args.custom_targets = Some(PathBuf::from(value));
            }
            "--animation-dir" => {
                let value = it.next().context("--animation-dir needs a directory")?;
                args.animation_dir = Some(PathBuf::from(value));
            }
            "--listen" => {
                let value = it.next().context("--listen needs host:port")?;
                args.listen = Some(value);
            }
            "--manifest" => args.manifest = true,
            "--help" | "-h" => args.help = true,
            other => bail!("unknown argument '{other}' (try --help)"),
        }
    }
    Ok(args)
}

fn usage() -> &'static str {
    "character-studio — independent local Rust browser character editor\n\n\
Usage:\n  cargo run --release -p character-studio -- --asset-dir <MPFB data dir> [--listen 127.0.0.1:8787]\n\n\
Options:\n  --asset-dir PATH      MPFB data directory containing 3dobjs/base.obj and targets/\n\
  --custom-targets DIR  Custom target directory (default art/lab/character-studio/custom_targets if present)\n\
  --animation-dir DIR   Persistent imported-animation store (default art/lab/character-studio/out/imported_animations or CHARACTER_STUDIO_ANIMATION_DIR)\n\
  --listen HOST:PORT    Loopback listen address (default 127.0.0.1:8787)\n\
  --manifest            Validate asset pack, print asset manifest JSON and exit\n\
  --help                Show this help\n"
}

fn sha256_file(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Some(hex::encode(h.finalize()))
}

fn collect_tree(dir: &std::path::Path) -> (usize, u64, String) {
    fn walk(dir: &std::path::Path, files: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, files);
                } else if p.is_file() {
                    files.push(p);
                }
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    files.sort();
    let mut h = Sha256::new();
    let mut total = 0_u64;
    for p in &files {
        let rel = p
            .strip_prefix(dir)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(p).unwrap_or_default();
        total += bytes.len() as u64;
        let fh = sha256_file(p).unwrap_or_default();
        h.update(rel.as_bytes());
        h.update([0]);
        h.update(bytes.len().to_string().as_bytes());
        h.update([0]);
        h.update(fh.as_bytes());
        h.update(b"\n");
    }
    (files.len(), total, hex::encode(h.finalize()))
}

fn helper_metadata_manifest(pack: &character_studio::assets::AssetPack) -> serde_json::Value {
    let groups_path = pack.root.join("mesh_metadata/basemesh_vertex_groups.json");
    let joint_cubes_ranges = std::fs::read_to_string(&groups_path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("JointCubes").cloned())
        .unwrap_or(serde_json::Value::Null);
    let rigs = [
        "rig.cmu_mb.json",
        "rig.default.json",
        "rig.default_no_toes.json",
        "rig.game_engine.json",
        "rig.game_engine_with_breast.json",
        "rig.mixamo.json",
        "rig.mixamo_unity.json",
        "rig.openpose.json",
    ];
    let mut rig_entries = Vec::new();
    for file in rigs {
        let rel = format!("rigs/standard/{file}");
        let path = pack.root.join(&rel);
        if path.is_file() {
            rig_entries.push(json!({
                "path": rel,
                "sha256": sha256_file(&path),
                "bytes": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            }));
        }
    }
    json!({
        "vertex_group_metadata": {
            "path": "mesh_metadata/basemesh_vertex_groups.json",
            "sha256": sha256_file(&groups_path),
            "bytes": std::fs::metadata(&groups_path).map(|m| m.len()).unwrap_or(0),
            "joint_cubes_ranges": joint_cubes_ranges,
        },
        "upstream_standard_rigs_inspected": rig_entries,
        "joint_cube_groups": pack.group_info.iter().filter(|g| g.name.starts_with("joint-")).count(),
        "joint_cube_vertices": pack.group_vertices.iter().enumerate()
            .filter(|(i, _)| pack.groups[*i].starts_with("joint-"))
            .map(|(_, v)| v.len()).sum::<usize>(),
        "note": "mpfb 2.0.18 helper metadata is read only to map joint-* cube groups and upstream cube_name head/tail references (all strategy=CUBE). These are informational landmarks; Phase D fits the owner's actual Mixamo-rigged FBX skeleton instead of adopting any fixed inventory.",
    })
}

fn manifest_json(app: &AppState) -> serde_json::Value {
    let pack = &app.pack;
    let engine_targets = pack.catalog.coverage.resolved_targets;
    let (target_files, target_bytes, target_aggregate) = collect_tree(&pack.targets_root);
    let custom_info = pack.custom_targets_dir.as_ref().map(|dir| {
        let (files, bytes, aggregate) = collect_tree(dir);
        json!({
            "directory": dir.display().to_string(),
            "manifest_sha256": sha256_file(&dir.join("manifest.json")),
            "files": files,
            "bytes": bytes,
            "aggregate_sha256": aggregate,
        })
    });
    json!({
        "api_version": API_VERSION,
        "schema_version": SCHEMA_VERSION,
        "asset_pack": pack.asset_pack,
        "asset_label": MPFB_PACK_LABEL,
        "source": {
            "type": "locally installed MPFB extension data (read-only)",
            "original_path": pack.root.display().to_string(),
            "software": "MPFB 2.0.18 (GPL-3.0-or-later; not linked or embedded)",
            "core_graphical_assets_license": "CC0 (base.obj embedded header declares September 2020 CC0 release; target/skin data documented CC0 by MakeHuman Community)",
            "files": {
                "base_obj": "3dobjs/base.obj",
                "target_metadata": "targets/target.json",
                "macro_metadata": "targets/macrodetails/macro.json",
                "targets_root": "targets/",
            },
            "bytes": {
                "base_obj": std::fs::metadata(pack.root.join("3dobjs/base.obj")).map(|m| m.len()).unwrap_or(0),
                "target_json": std::fs::metadata(pack.root.join("targets/target.json")).map(|m| m.len()).unwrap_or(0),
                "macro_json": std::fs::metadata(pack.root.join("targets/macrodetails/macro.json")).map(|m| m.len()).unwrap_or(0),
            },
            "hashes": pack.hashes,
            "targets_tree": {
                "files": target_files,
                "bytes": target_bytes,
                "aggregate_sha256": target_aggregate,
                "note": "all files under targets/ (including .target/.target.gz, metadata and thumbnails); aggregate hash is over sorted relative path + size + per-file sha256",
            },
            "optional_local_archive_not_loaded": "External MakeHuman system CC0 archive (268 MiB clothes/skins/hair pack; not required and not read by Character Studio)",
        },
        "canonical_basis": {
            "units": "metres",
            "handedness": "right-handed",
            "axes": "+X anatomical right, +Y forward, +Z up",
            "source_conversion": "raw OBJ (x,y,z) -> (-0.1*x, 0.1*z, 0.1*y) + ground Z translation",
            "target_conversion": "target file (index f1 f2 f3) -> (-0.1*f1, 0.1*f3, 0.1*f2) metres",
            "ground_offset_m": pack.ground_offset_m,
            "ground_offset_note": "computed by applying the fixed adult-female macro and setting the lowest body vertex (canonical source index < 13380) to Z=0, matching MPFB feet_on_ground",
        },
        "geometry": {
            "canonical_vertices": pack.base_positions.len(),
            "source_faces": pack.parsed_face_count,
            "source_uvs": pack.base_uvs.len(),
            "groups": pack.groups.len(),
            "visible_triangles": pack.render.triangle_count,
            "render_vertices": pack.render.render_to_canonical.len(),
            "topology_sha256": pack.topology_sha256,
            "visible_groups": pack.visible_groups,
            "hidden_helper_group_count": pack.group_info.iter().filter(|g| !g.visible_in_preview).count(),
        },
        "catalog": {
            "sections": pack.catalog.sections.len(),
            "categories": pack.catalog.coverage.categories,
            "metadata_targets": pack.catalog.coverage.metadata_targets,
            "resolved_targets": engine_targets,
            "controls": pack.catalog.controls.len(),
            "missing_targets": pack.catalog.coverage.missing_targets.len(),
            "unsupported_categories": pack.catalog.coverage.unsupported_categories.len(),
        },
        "macro": {
            "adjustable": pack.catalog.macro_controls.adjustable,
            "adult_age_bounds": pack.catalog.macro_controls.adult_age_bounds,
            "controls": pack.catalog.macro_controls.controls,
            "unsupported_macros": pack.catalog.macro_controls.unsupported_macros,
            "notes": pack.catalog.macro_controls.notes,
            "reference_default_profile": pack.macro_profile,
            "reference_default_stack": pack.macro_stack,
        },
        "material_controls": pack.catalog.material_controls,
        "preview_parts": pack.catalog.preview_parts,
        "parts": {
            "schema_version": character_studio::parts::PARTS_SCHEMA_VERSION,
            "library": pack.parts.parts.iter().map(|p| p.manifest_info()).collect::<Vec<_>>(),
            "warnings": pack.parts.warnings,
            "endpoints": {
                "list": "GET /api/parts",
                "detail": "GET /api/parts/<part_id>",
                "texture": "GET /api/parts/<part_id>/texture/<diffuse|normal|ao>",
            },
            "note": "F1 MHCLO garments and experimental parts from tools/character-studio/assets/parts (override with CHARACTER_STUDIO_PARTS_DIR), plus built-in F2 scalp and rigid attachments. All fit in Rust; missing local textures are reported.",
        },
        "landmarks": pack.catalog.landmarks,
        "helper_metadata": helper_metadata_manifest(pack),
        "rig": {
            "rig_id": pack.rig.spec.rig_id,
            "schema_version": pack.rig.spec.schema_version,
            "name": pack.rig.spec.name,
            "units": pack.rig.spec.units,
            "source_fbx_path": pack.rig.spec.provenance["source_fbx_path"],
            "source_fbx_sha256": pack.rig.weights_source_fbx_sha256,
            "source_fbx_bytes": pack.rig.spec.provenance["source_fbx_bytes"],
            "source_mesh_vertices": pack.rig.spec.provenance["source_mesh_vertices"],
            "source_mesh_faces": pack.rig.spec.provenance["source_mesh_faces"],
            "source_armature_bones": pack.rig.spec.provenance["source_armature_bones"],
            "topology_proof": pack.rig.spec.provenance["topology_proof"],
            "joint_count": pack.rig.spec.joints.len(),
            "weighted_joint_count": pack.rig.diagnostics.weighted_joints,
            "leaf_marker_joint_count": pack.rig.diagnostics.leaf_marker_joints,
            "motion_root": pack.rig.spec.joints[0].name,
            "semantic_alias_count": pack.rig.spec.semantic_aliases.len(),
            "v2bm_alias_count": pack.rig.spec.v2bm_aliases.len(),
            "control_alias_count": pack.rig.spec.control_aliases.len(),
            "mirror_pair_count": pack.rig.spec.mirror_map.len(),
            "twist_helpers": pack.rig.spec.twist_helpers,
            "sockets": pack.rig.spec.sockets.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
            "weights_file": format!("tools/character-studio/assets/rig/{}", pack.rig.spec.provenance["weights_file"].as_str().unwrap_or("")),
            "weights_embedded_gz_sha256": pack.rig.weights_gz_sha256,
            "spec_embedded_sha256": pack.rig.spec_sha256,
            "weights_diagnostics": pack.rig.diagnostics,
            "notes": pack.rig.spec.notes,
        },
        "animations": {
            "library": pack.animations.list_summary(),
            "persistent_store": {
                "enabled": true,
                "dir": app.animation_store_dir.display().to_string(),
                "loaded_imported_count": app.imported_animations.lock().map(|m| m.len()).unwrap_or(0),
                "warnings": app.animation_store_warnings,
            },
            "endpoints": {
                "list": "GET /api/animations",
                "clip": "GET /api/animations/<animation_id>",
                "import": "POST /api/animations/import?filename=<name> (raw application/octet-stream binary Mixamo FBX -> automatic retarget onto canonical rig, persisted as local gzip JSON; source FBX untouched)",
                "playback": "POST /api/playback/evaluate -> metadata JSON + binary playback-float32-v1 positions/normals (Rust-sampled single-frame endpoint)",
                "local_skin_weights": "GET /api/rig/skin-weights -> binary skin-weights-v1 canonical weights for display-rate local browser LBS",
                "local_playback_bind": "POST /api/rig/playback-bind -> metadata JSON (fitted bind skeleton matrices/sockets) + Float32 base positions for display-rate local browser LBS",
            },
        },
        "rig_export_formats": {
            "character_json": "rig field stores rig_id + local pose quaternions/optional root-pelvis translations (schema v1, legacy null saves remain valid)",
            "glb": "POST /api/export?format=glb: skinned glTF 2.0 with joints, inverse binds, normalized strongest-4 influences, materials, UVs; full authoring weights remain in Rust",
        },
        "custom_models": {
            "enabled": true,
            "experimental": true,
            "dir": app.custom_models_dir.display().to_string(),
            "loaded_count": app.custom_models.lock().map(|m| m.len()).unwrap_or(0),
            "warnings": app.custom_model_warnings,
            "endpoints": {
                "list": "GET /api/custom-models",
                "import": "POST /api/custom-models/import?filename=<name> (raw application/octet-stream static T-pose binary FBX; geometric autorig to shared LAS Humanoid v1 66-joint hierarchy; derived data/textures persist locally; source FBX untouched)",
                "detail": "GET /api/custom-models/<model_id>",
                "texture": "GET /api/custom-models/<model_id>/texture/<base|normal|roughness|metallic>",
                "page": "GET /custom-models",
            },
            "note": "Experimental auto-rig testing only: geometric T-pose fit, nearest-segment four-influence weights, approximate retargeting. Not artist weights, production art admission or gameplay.",
        },
        "custom_targets": {
            "loaded": custom_info,
            "controls": app.pack.custom_targets_loaded,
            "pointed_ears": "custom/elf-ear-point left/right authored on exact hm08 topology from existing CC0 MPFB ear-shape-pointed patch with stronger upward/back tip and slight outward flare",
            "usage": "Dark elf preset sets both custom/elf-ear-point sided controls to +1.0",
        },
        "preview_material": {
            "body": "unclothed hm08 base body surface shown nude by default, matching MPFB's base starting point; helper-tights shell stays hidden unless the optional removable basic undergarment preview part is enabled; skin tint and eye tint are separate; neutral clay mode overrides all visible materials for morph inspection",
            "eyes_teeth_lashes": "built-in hm08 helper meshes shown with separate materials; eye tint is preview-only uniform eyeball tint (no separate iris meshes)",
            "hair": "Modular parts: fitted swept ponytail and directional-textured short swept proof; core body has no hair material",
            "optional_preview_part": "removable opaque basic shorts + top preview shell derived from masked helper-tights faces; anatomical body mesh and canonical topology stay untouched; fitted/skinned garments belong to Phase D",
            "helpers_hidden": "all 130 helper/joint groups stay in canonical geometry and are available to landmarks/morphs; joint-* cubes are preserved for evaluated anatomical landmark diagnostics",
        },
        "warnings": pack.warnings,
    })
}

fn main() -> Result<()> {
    let args = parse_args()?;
    if args.help {
        print!("{}", usage());
        return Ok(());
    }
    let Some(asset_dir) = args.asset_dir else {
        bail!(
            "no asset directory configured; pass --asset-dir /path/to/mpfb/data (or set CHARACTER_STUDIO_MPFB_DATA)"
        );
    };
    if !asset_dir.is_dir() {
        bail!("asset directory does not exist: {}", asset_dir.display());
    }
    let custom_dir = match args.custom_targets {
        Some(p) => Some(p),
        None => {
            let cwd_path = PathBuf::from("art/lab/character-studio/custom_targets");
            let built_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../art/lab/character-studio/custom_targets");
            if cwd_path.join("manifest.json").is_file() {
                Some(cwd_path)
            } else if built_path.join("manifest.json").is_file() {
                Some(built_path)
            } else {
                None
            }
        }
    };
    if let Some(dir) = &custom_dir {
        if !dir.is_dir() {
            bail!("custom target directory does not exist: {}", dir.display());
        }
    }
    let app = AppState::load_with_animation_dir(
        &asset_dir,
        custom_dir.as_deref(),
        args.animation_dir.as_deref(),
    )
    .with_context(|| format!("failed to load asset pack from {}", asset_dir.display()))?;
    if args.manifest {
        println!("{}", serde_json::to_string_pretty(&manifest_json(&app))?);
        return Ok(());
    }
    let listen = args
        .listen
        .as_deref()
        .unwrap_or("127.0.0.1:8787")
        .parse::<SocketAddr>()
        .context("invalid --listen address; expected host:port")?;
    let listener = bind_loopback(listen)?;
    let addr = listener.local_addr()?;
    println!("Character Studio {}", env!("CARGO_PKG_VERSION"));
    println!(
        "asset pack: {} ({})",
        app.pack.asset_label, app.pack.asset_pack
    );
    println!("topology: {}", app.pack.topology_sha256);
    println!(
        "mesh: {} canonical verts, {} source faces, {} visible triangles, {} controls, {} sections",
        app.pack.base_positions.len(),
        app.pack.parsed_face_count,
        app.pack.render.triangle_count,
        app.pack.catalog.controls.len(),
        app.pack.catalog.sections.len()
    );
    for w in &app.pack.warnings {
        println!("warning: {w}");
    }
    println!(
        "imported animation store: {}",
        app.animation_store_dir.display()
    );
    for w in &app.animation_store_warnings {
        println!("animation store warning: {w}");
    }
    println!("open http://{addr}");
    serve(app, listener)?;
    Ok(())
}
