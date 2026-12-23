//! Headless Asset Generator validator for scripts and external agents.
//!
//! Usage:
//!   assetgen schema
//!   assetgen validate <recipe.json | -> [--measurements FILE] [--asset-dir DIR]
//!                     [--custom-targets DIR] [--preview] [--pretty]
//!
//! Output is machine-readable JSON on stdout. Exit status: 0 valid, 1 invalid,
//! 2 usage/IO error.
use anyhow::Context as _;
use character_studio::asset_generator::{
    build_body_surface_context, extract_measurements, extract_measurements_for_state,
};
use character_studio::assets::AssetPack;
use las_assetgen::body_surface::BodySurfaceContext;
use las_assetgen::diagnostics::{invalid_utf8_result, validate_recipe_text_with_output_with_body};
use las_assetgen::generator::generate_with_body;
use las_assetgen::measurements::Measurements;
use las_assetgen::recipe::derive_lod_recipe;
use las_assetgen::report::build_report_with_proxy;
use las_assetgen::schema::{MAX_RECIPE_BYTES, recipe_schema_json};
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;
use std::time::Instant;

const FIXTURE_MEASUREMENTS: &str =
    include_str!("../../../../crates/assetgen/tests/fixtures/hm08_measurements.json");

struct Args {
    command: String,
    input: Option<String>,
    measurements: Option<PathBuf>,
    asset_dir: Option<PathBuf>,
    custom_targets: Option<PathBuf>,
    preview: bool,
    pretty: bool,
    factor: Option<f64>,
    omit_details: bool,
    out: Option<PathBuf>,
    glb: Option<PathBuf>,
    preset: Option<String>,
}

fn usage() -> &'static str {
    "usage:\n  assetgen schema [--pretty]\n  assetgen validate <recipe.json | -> [--measurements FILE] [--asset-dir DIR] [--custom-targets DIR] [--preview] [--pretty]\n  assetgen lod <recipe.json> --factor F [--omit-details] [--out FILE] [--pretty]\n  assetgen export <recipe.json> --out FILE.glb|.obj|.json [--measurements FILE] [--asset-dir DIR]\n  assetgen report <recipe.json> --out REPORT.json [--glb FILE.glb] [--measurements FILE] [--asset-dir DIR]\n  assetgen measure <preset-id> [--out FILE] [--asset-dir DIR] [--custom-targets DIR] [--pretty]\n  (validate/export/report/lod accept --measurements FILE; validate/export/report/measure accept --preset ID)"
}

fn default_asset_dir() -> PathBuf {
    std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mpfb/data")
        })
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let command = it.next().ok_or_else(|| usage().to_string())?;
    let mut args = Args {
        command,
        input: None,
        measurements: None,
        asset_dir: None,
        custom_targets: None,
        preview: false,
        pretty: false,
        factor: None,
        omit_details: false,
        out: None,
        glb: None,
        preset: None,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--help" | "-h" => return Err(usage().to_string()),
            "--measurements" => {
                args.measurements = Some(PathBuf::from(
                    it.next().ok_or("--measurements requires a path")?,
                ));
            }
            "--asset-dir" => {
                args.asset_dir = Some(PathBuf::from(
                    it.next().ok_or("--asset-dir requires a path")?,
                ));
            }
            "--custom-targets" => {
                args.custom_targets = Some(PathBuf::from(
                    it.next().ok_or("--custom-targets requires a path")?,
                ));
            }
            "--preview" => args.preview = true,
            "--pretty" => args.pretty = true,
            "--omit-details" => args.omit_details = true,
            "--factor" => {
                args.factor = Some(
                    it.next()
                        .ok_or("--factor requires a number")?
                        .parse()
                        .map_err(|_| "--factor expects a number in (0.05, 1.0]")?,
                );
            }
            "--out" => {
                args.out = Some(PathBuf::from(it.next().ok_or("--out requires a path")?));
            }
            "--glb" => {
                args.glb = Some(PathBuf::from(it.next().ok_or("--glb requires a path")?));
            }
            "--preset" => {
                args.preset = Some(it.next().ok_or("--preset requires a preset id")?);
            }
            other => {
                if other.starts_with('-') && other != "-" {
                    return Err(format!("unknown option '{other}'\n{}", usage()));
                }
                if args.input.is_some() {
                    return Err(format!(
                        "unexpected positional argument '{other}'\n{}",
                        usage()
                    ));
                }
                args.input = Some(other.to_string());
            }
        }
    }
    Ok(args)
}

fn read_input(path: &str) -> Result<Vec<u8>, String> {
    if path == "-" {
        let mut bytes = Vec::new();
        std::io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read stdin: {e}"))?;
        return Ok(bytes);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read '{path}': {e}"))?;
    if bytes.len() > MAX_RECIPE_BYTES {
        return Err(format!(
            "recipe file is {} bytes, maximum is {MAX_RECIPE_BYTES} bytes",
            bytes.len()
        ));
    }
    Ok(bytes)
}

fn load_measurements(
    args: &Args,
) -> Result<(Measurements, &'static str, Option<BodySurfaceContext>), String> {
    if let Some(path) = args.measurements.as_ref() {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("read measurements '{}': {e}", path.display()))?;
        let meas: Measurements = serde_json::from_slice(&bytes)
            .map_err(|e| format!("parse measurements '{}': {e}", path.display()))?;
        meas.validate()
            .map_err(|e| format!("invalid measurements: {e:#}"))?;
        return Ok((meas, "explicit_measurements_file", None));
    }
    let asset_dir = args.asset_dir.clone().unwrap_or_else(default_asset_dir);
    let custom = args.custom_targets.clone().or_else(|| {
        let p = PathBuf::from("art/lab/character-studio/custom_targets");
        p.is_dir().then_some(p)
    });
    let loaded = AssetPack::load(&asset_dir, custom.as_deref());
    let result = match (&loaded, args.preset.as_deref()) {
        (Ok(pack), Some(preset_id)) => pack
            .catalog
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .context(format!("unknown character preset '{preset_id}'"))
            .and_then(|p| {
                let meas = extract_measurements_for_state(pack, &p.state)?;
                let body = build_body_surface_context(pack, &p.state)?;
                Ok((meas, Some(body)))
            }),
        (Ok(pack), None) => {
            let state = character_studio::preset::CharacterState::human_female(
                &pack.asset_pack,
                &pack.topology_sha256,
            );
            let meas = extract_measurements(pack).map_err(|e| format!("{e:#}"))?;
            let body = build_body_surface_context(pack, &state).map_err(|e| format!("{e:#}"))?;
            Ok((meas, Some(body)))
        }
        (Err(e), _) => Err(anyhow::anyhow!("{e:#}")),
    };
    match result {
        Ok((meas, body)) => Ok((
            meas,
            if args.preset.is_some() {
                "selected_character_preset"
            } else {
                "current_canonical_hm08_body"
            },
            body,
        )),
        Err(e) => {
            let meas: Measurements = serde_json::from_str(FIXTURE_MEASUREMENTS)
                .map_err(|pe| format!("parse embedded fixture: {pe}"))?;
            meas.validate()
                .map_err(|ve| format!("invalid fixture: {ve:#}"))?;
            eprintln!(
                "warning: canonical body extraction unavailable ({e:#}); using retained reference measurement fixture"
            );
            Ok((meas, "reference_fixture_fallback", None))
        }
    }
}

fn print_json(value: &Value, pretty: bool) -> Result<(), String> {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
    .map_err(|e| format!("serialize result: {e}"))?;
    println!("{text}");
    Ok(())
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    match args.command.as_str() {
        "schema" => {
            let schema = recipe_schema_json();
            if let Err(e) = print_json(&schema, args.pretty) {
                eprintln!("{e}");
                std::process::exit(2);
            }
        }
        "validate" => {
            let Some(input) = args.input.as_deref() else {
                eprintln!("validate requires <recipe.json | ->\n{}", usage());
                std::process::exit(2);
            };
            let bytes = match read_input(input) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let (measurements, measurement_source, body_surface) = match load_measurements(&args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let (result, _) = match std::str::from_utf8(&bytes) {
                Ok(text) => validate_recipe_text_with_output_with_body(
                    text,
                    &measurements,
                    body_surface.as_ref(),
                    args.preview,
                ),
                Err(_) => (invalid_utf8_result(&bytes), None),
            };
            let mut value = serde_json::to_value(&result).unwrap_or(Value::Null);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("measurement_contract".to_string(), json!(measurements.id));
                obj.insert("measurement_source".to_string(), json!(measurement_source));
                obj.insert("schema_endpoint".to_string(), json!("assetgen schema"));
                if let Some(errors) = obj.get_mut("diagnostics").and_then(Value::as_array_mut) {
                    for err in errors {
                        if let Some(e) = err.as_object_mut() {
                            e.insert(
                                "phase".to_string(),
                                json!(e.get("category").cloned().unwrap_or(Value::Null)),
                            );
                        }
                    }
                }
            }
            let ok = result.ok;
            if let Err(e) = print_json(&value, args.pretty) {
                eprintln!("{e}");
                std::process::exit(2);
            }
            if !ok {
                std::process::exit(1);
            }
        }
        "lod" => {
            let Some(input) = args.input.as_deref() else {
                eprintln!("lod requires <recipe.json>\n{}", usage());
                std::process::exit(2);
            };
            let factor = args.factor.unwrap_or(0.5);
            let bytes = match read_input(input) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let text = match std::str::from_utf8(&bytes) {
                Ok(t) => t,
                Err(_) => {
                    eprintln!("recipe is not valid UTF-8");
                    std::process::exit(2);
                }
            };
            let raw: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid recipe JSON: {e}");
                    std::process::exit(2);
                }
            };
            let lod = match derive_lod_recipe(&raw, factor, args.omit_details) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("LOD derivation failed: {e:#}");
                    std::process::exit(1);
                }
            };
            let out_text = if args.pretty {
                serde_json::to_string_pretty(&lod)
            } else {
                serde_json::to_string(&lod)
            }
            .map_err(|e| format!("serialize LOD: {e}"));
            match out_text {
                Ok(t) => {
                    if let Some(out) = args.out.as_ref() {
                        if let Err(e) = std::fs::write(out, t + "\n") {
                            eprintln!("write {}: {e}", out.display());
                            std::process::exit(2);
                        }
                        println!("{}", out.display());
                    } else {
                        println!("{t}");
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
        }
        "export" => {
            let Some(input) = args.input.as_deref() else {
                eprintln!(
                    "export requires <recipe.json> and --out FILE.glb|.obj|.json\n{}",
                    usage()
                );
                std::process::exit(2);
            };
            let Some(out) = args.out.clone() else {
                eprintln!("export requires --out FILE.glb|.obj|.json");
                std::process::exit(2);
            };
            let bytes = match read_input(input) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let text = match std::str::from_utf8(&bytes) {
                Ok(t) => t,
                Err(_) => {
                    eprintln!("recipe is not valid UTF-8");
                    std::process::exit(2);
                }
            };
            let raw: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid recipe JSON: {e}");
                    std::process::exit(2);
                }
            };
            let (measurements, _source, body_surface) = match load_measurements(&args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let generated = match generate_with_body(&raw, &measurements, body_surface.as_ref()) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("generation failed: {e:#}");
                    std::process::exit(1);
                }
            };
            let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("");
            let data: Vec<u8> = match ext {
                "glb" => match las_assetgen::export::glb_bytes(&generated) {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("GLB export failed: {e:#}");
                        std::process::exit(1);
                    }
                },
                "obj" => las_assetgen::export::obj_bytes(&generated),
                "json" => match las_assetgen::export::export_json(&generated)
                    .and_then(|v| serde_json::to_vec_pretty(&v).map_err(Into::into))
                {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("JSON export failed: {e:#}");
                        std::process::exit(1);
                    }
                },
                _ => {
                    eprintln!("--out extension must be .glb, .obj or .json");
                    std::process::exit(2);
                }
            };
            if let Some(parent) = out.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&out, data) {
                eprintln!("write {}: {e}", out.display());
                std::process::exit(2);
            }
            println!(
                "wrote {} ({} bytes, {} tris, {} components)",
                out.display(),
                std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0),
                generated.validation.total_triangles,
                generated.components.len()
            );
        }
        "report" => {
            let arm_start = Instant::now();
            let Some(input) = args.input.as_deref() else {
                eprintln!("report requires <recipe.json>\n{}", usage());
                std::process::exit(2);
            };
            let Some(out) = args.out.clone() else {
                eprintln!("report requires --out REPORT.json");
                std::process::exit(2);
            };
            let bytes = match read_input(input) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let text = match std::str::from_utf8(&bytes) {
                Ok(t) => t,
                Err(_) => {
                    eprintln!("recipe is not valid UTF-8");
                    std::process::exit(2);
                }
            };
            let raw: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid recipe JSON: {e}");
                    std::process::exit(2);
                }
            };
            let (measurements, source, body_surface) = match load_measurements(&args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let generated = match generate_with_body(&raw, &measurements, body_surface.as_ref()) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("generation failed: {e:#}");
                    std::process::exit(1);
                }
            };
            let glb = match las_assetgen::export::glb_bytes(&generated) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("GLB export failed: {e:#}");
                    std::process::exit(1);
                }
            };
            let wall_ms = arm_start.elapsed().as_secs_f64() * 1000.0;
            let mut report = match build_report_with_proxy(
                &generated,
                &glb,
                wall_ms,
                None,
                &measurements.torso_points_mm,
            ) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("report failed: {e:#}");
                    std::process::exit(1);
                }
            };
            if let Some(obj) = report.as_object_mut() {
                obj.insert("measurement_source".into(), json!(source));
                obj.insert(
                    "measurements_asset_pack".into(),
                    json!(measurements.asset_pack),
                );
            }
            if let Some(glb_path) = args.glb.as_ref() {
                if let Some(parent) = glb_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(glb_path, &glb) {
                    eprintln!("write {}: {e}", glb_path.display());
                    std::process::exit(2);
                }
            }
            let report_text = match serde_json::to_string_pretty(&report) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("serialize report: {e}");
                    std::process::exit(2);
                }
            };
            if let Some(parent) = out.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&out, report_text + "\n") {
                eprintln!("write {}: {e}", out.display());
                std::process::exit(2);
            }
            let summary = json!({
                "report": out.display().to_string(),
                "glb": args.glb.as_ref().map(|p| p.display().to_string()),
                "triangles": generated.validation.total_triangles,
                "components": generated.components.len(),
                "interference_pairs": report["interference"]["mesh_pairs_with_intersections"],
                "weights_valid": report["glb"]["checks"]["binary_weights_valid"],
                "wall_ms": wall_ms,
            });
            match print_json(&summary, args.pretty) {
                Ok(()) => {}
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
        }
        "measure" => {
            let preset_id = args
                .preset
                .clone()
                .or_else(|| args.input.clone())
                .unwrap_or_else(|| "dark_elf_female".to_string());
            let args2 = Args {
                preset: Some(preset_id),
                ..args
            };
            let (meas, source, _body_surface) = match load_measurements(&args2) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let mut value = serde_json::to_value(&meas).unwrap_or(Value::Null);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("measurement_source".into(), json!(source));
            }
            let text = if args2.pretty {
                serde_json::to_string_pretty(&value)
            } else {
                serde_json::to_string(&value)
            };
            match text {
                Ok(t) => {
                    if let Some(out) = args2.out.as_ref() {
                        if let Some(parent) = out.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Err(e) = std::fs::write(out, t + "\n") {
                            eprintln!("write {}: {e}", out.display());
                            std::process::exit(2);
                        }
                        println!("{}", out.display());
                    } else {
                        println!("{t}");
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
        }
        other => {
            eprintln!("unknown command '{other}'\n{}", usage());
            std::process::exit(2);
        }
    }
}
