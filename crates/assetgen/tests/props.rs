//! Textured low-triangle prop pipeline: textures, UVs, budgets and GLB output.
use las_assetgen::diagnostics::validate_recipe_value;
use las_assetgen::export::glb_bytes;
use las_assetgen::generator::{GenerationOutput, generate, preview_json};
use las_assetgen::measurements::Measurements;
use las_assetgen::recipe::{derive_lod_recipe, resolve_recipe_value, validate_recipe};
use serde_json::{Value, json};
use std::path::PathBuf;

fn measurements() -> Measurements {
    serde_json::from_str(include_str!("fixtures/hm08_measurements.json")).unwrap()
}

fn kit() -> Vec<Value> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("recipes/medieval_props");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap())
        .collect()
}

fn build(raw: &Value) -> GenerationOutput {
    generate(raw, &measurements()).unwrap_or_else(|e| panic!("{}: {e:#}", raw["id"]))
}

fn split_glb(glb: &[u8]) -> (Value, &[u8]) {
    let word = |at: usize| u32::from_le_bytes(glb[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&glb[..4], b"glTF");
    assert_eq!(word(4), 2);
    assert_eq!(word(8), glb.len());
    let json_len = word(12);
    let doc = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    let bin = 20 + json_len;
    assert_eq!(&glb[bin + 4..bin + 8], b"BIN\0");
    assert_eq!(word(bin), glb.len() - bin - 8);
    (doc, &glb[bin + 8..])
}

fn view<'a>(doc: &Value, bin: &'a [u8], index: &Value) -> &'a [u8] {
    let v = &doc["bufferViews"][index.as_u64().unwrap() as usize];
    let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
    &bin[start..start + v["byteLength"].as_u64().unwrap() as usize]
}

/// Decode an 8-bit PNG into (edge, channels, pixels).
fn decode(bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.width, info.height);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    (info.width as usize, info.color_type.samples(), buf)
}

#[test]
fn collection_registry_matches_recipe_files() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read =
        |p: PathBuf| -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() };
    let registry = read(root.join("recipes/collections.json"));
    for collection in registry["collections"].as_array().unwrap() {
        let assets = collection["assets"].as_array().unwrap();
        assert_eq!(collection["asset_count"], assets.len());
        for asset in assets {
            let path = asset["recipe"].as_str().unwrap();
            assert_eq!(
                read(root.join("../..").join(path))["id"],
                asset["id"],
                "{path}"
            );
        }
    }
    let listed = registry["collections"][1]["assets"].as_array().unwrap();
    assert_eq!(listed.len(), kit().len());
}

/// A textured box recipe with the given texture set.
fn boxed(texture: Value) -> Value {
    json!({
        "schema_version": 1, "id": "test.box", "name": "Box", "category": "prop.test",
        "revision": 1, "description": "", "measurements": "",
        "parameters": {}, "parameter_values": {},
        "texture_sets": {"t": texture},
        "materials": {"m": {"color": [0.5, 0.5, 0.5], "texture_set": "t"}},
        "components": [{"id": "body", "material": "m",
            "geometry": {"type": "box", "size": [1000, 500, 250], "pos": [0, 0, 0]}}],
        "metadata": {}
    })
}

fn wood() -> Value {
    json!({"pattern": "wood_planks", "size": 64, "seed": 3, "tile_mm": [500, 250]})
}

#[test]
fn kit_meets_triangle_and_texture_budgets_without_warnings() {
    let kit = kit();
    assert_eq!(kit.len(), 17);
    for raw in &kit {
        let out = build(raw);
        let id = &raw["id"];
        let budget = raw["budget"]["max_triangles"].as_u64().unwrap() as usize;
        let tris: usize = out.meshes.iter().map(|m| m.mesh.faces.len()).sum();
        assert!(budget <= 300, "{id} budget {budget}");
        assert!(tris <= budget, "{id}: {tris} > {budget}");
        assert!(
            out.validation.warnings.is_empty(),
            "{id}: {:?}",
            out.validation.warnings
        );
        let report = &out.metadata["prop_report"];
        assert_eq!(report["triangles"], tris, "{id}");
        assert!(
            report["largest_texture_px"].as_u64().unwrap() <= 128,
            "{id}"
        );
        for (mesh, d) in report["texel_density_px_per_m"].as_object().unwrap() {
            let d = d.as_f64().unwrap();
            assert!((40.0..4000.0).contains(&d), "{id}/{mesh}: {d} px/m");
        }
    }
}

#[test]
fn kit_glb_textures_materials_and_uvs_are_consistent() {
    for raw in &kit() {
        let id = &raw["id"];
        let out = build(raw);
        let glb = glb_bytes(&out).unwrap();
        let (doc, bin) = split_glb(&glb);
        let images = doc["images"].as_array().unwrap();
        for image in images {
            assert_eq!(image["mimeType"], "image/png");
            let (edge, channels, _) = decode(view(&doc, bin, &image["bufferView"]));
            assert_eq!((edge, channels), (128, 3), "{id} {}", image["name"]);
        }
        for t in doc["textures"].as_array().unwrap() {
            assert!((t["source"].as_u64().unwrap() as usize) < images.len());
        }
        let mut textured = 0;
        for prim in doc["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["primitives"].as_array().unwrap())
        {
            let material = &doc["materials"][prim["material"].as_u64().unwrap() as usize];
            let accessor = |v: &Value| doc["accessors"][v.as_u64().unwrap() as usize].clone();
            let (pos, uv) = (
                accessor(&prim["attributes"]["POSITION"]),
                accessor(&prim["attributes"]["TEXCOORD_0"]),
            );
            assert_eq!(uv["type"], "VEC2", "{id}");
            assert_eq!(uv["count"], pos["count"], "{id}");
            let floats: Vec<f32> = view(&doc, bin, &uv["bufferView"])
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            assert!(floats.iter().all(|v| v.is_finite()), "{id}");
            let pbr = &material["pbrMetallicRoughness"];
            if pbr["baseColorTexture"].is_object() {
                textured += 1;
                let index = |v: &Value| v["index"].as_u64().unwrap();
                let orm = index(&pbr["metallicRoughnessTexture"]);
                assert_ne!(orm, index(&pbr["baseColorTexture"]));
                assert_ne!(orm, index(&material["normalTexture"]));
                assert_eq!(orm, index(&material["occlusionTexture"]));
            }
        }
        assert!(textured > 0, "{id}");
    }
}

#[test]
fn same_recipe_is_byte_identical_and_seed_changes_only_textures() {
    for raw in &kit() {
        let a = glb_bytes(&build(raw)).unwrap();
        assert_eq!(a, glb_bytes(&build(raw)).unwrap(), "{}", raw["id"]);
    }
    let raw = kit().remove(0);
    let mut other = raw.clone();
    other["parameter_values"]["seed"] = json!(8);
    let (a, b) = (build(&raw), build(&other));
    // The seed reaches texture_sets through `$seed` substitution.
    assert_ne!(
        a.texture_sets["planks"].base_color.png,
        b.texture_sets["planks"].base_color.png
    );
    for (x, y) in a.meshes.iter().zip(&b.meshes) {
        assert_eq!(x.mesh.verts, y.mesh.verts);
        assert_eq!(x.mesh.uvs, y.mesh.uvs);
    }
}

#[test]
fn prop_patterns_tile_seamlessly() {
    for pattern in [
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
    ] {
        let mut t = wood();
        t["pattern"] = json!(pattern);
        let out = build(&boxed(t));
        let set = &out.texture_sets["t"];
        for (map, bytes) in [
            ("base", &set.base_color.png),
            ("normal", &set.normal.png),
            ("orm", &set.metallic_roughness.png),
        ] {
            let (n, ch, px) = decode(bytes);
            assert_eq!(n, 64);
            // Mean step between neighbouring lines; index n-1 is the wrap seam.
            let steps = |along_u: bool| -> Vec<f64> {
                let at = |line: usize, i: usize, c: usize| {
                    let (x, y) = if along_u { (line, i) } else { (i, line) };
                    px[(y * n + x) * ch + c] as f64
                };
                (0..n)
                    .map(|l| {
                        (0..n * ch)
                            .map(|k| {
                                (at(l, k / ch, k % ch) - at((l + 1) % n, k / ch, k % ch)).abs()
                            })
                            .sum::<f64>()
                            / (n * ch) as f64
                    })
                    .collect()
            };
            for along_u in [true, false] {
                let s = steps(along_u);
                let interior = s[..n - 1].iter().cloned().fold(0.0, f64::max);
                assert!(
                    s[n - 1] <= interior * 1.25 + 1.0,
                    "{pattern} {map} seam {:.2} vs interior {interior:.2}",
                    s[n - 1]
                );
            }
        }
    }
}

#[test]
fn tile_mm_sets_physical_density_independent_of_scale() {
    let density = |raw: &Value| {
        build(raw).metadata["prop_report"]["texel_density_px_per_m"]["body"]
            .as_f64()
            .unwrap()
    };
    let mut raw = boxed(json!({
        "pattern": "rough_stone", "size": 64, "tile_mm": [250, 250]
    }));
    assert_eq!(density(&raw), 256.0);
    raw["components"][0]["transform"] = json!({"scale": [2, 2, 2]});
    assert_eq!(density(&raw), 256.0);
}

#[test]
fn squat_lathe_unwraps_around_its_own_axis() {
    // Wider than tall: the texture must still wrap the revolve axis.
    let mut raw = boxed(wood());
    raw["components"][0]["geometry"] =
        json!({"type": "lathe", "profile": [[400, 0], [400, 250]], "sides": 12});
    let spread = |raw: &Value| {
        let out = build(raw);
        let m = &out.meshes[0].mesh;
        let at = |top: bool, k: usize| -> Vec<f64> {
            let y = m.verts.iter().map(|v| v[1]).fold(f64::MIN, f64::max);
            m.verts
                .iter()
                .zip(&m.uvs)
                .filter(|(v, _)| (v[1] > y - 1.0) == top)
                .map(|(_, t)| t[k])
                .collect()
        };
        let range = |v: Vec<f64>| {
            v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
        };
        [range(at(true, 0)), range(at(true, 1))]
    };
    let [u, v] = spread(&raw);
    assert!(
        u < 1e-9 && v > 0.8,
        "rim must be a line of constant U: {u} {v}"
    );
    raw["components"][0]["uv"] = json!({"quarter_turn": true});
    let [u, v] = spread(&raw);
    assert!(v < 1e-9 && u > 0.8, "quarter_turn courses around: {u} {v}");
}

#[test]
fn budgets_reject_oversized_recipes() {
    for (key, limit, want) in [
        ("max_triangles", 11, "triangles"),
        ("max_texture_size", 32, "64px"),
        ("max_texture_bytes", 100, "texture bytes"),
    ] {
        let mut raw = boxed(wood());
        raw["budget"] = json!({ key: limit });
        let e = format!("{:#}", generate(&raw, &measurements()).err().unwrap());
        assert!(e.contains("budget exceeded") && e.contains(want), "{e}");
    }
    let mut raw = boxed(wood());
    raw["budget"] = json!({"max_triangles": 12});
    build(&raw);
}

#[test]
fn invalid_prop_fields_are_rejected() {
    assert!(validate_recipe_value(&boxed(wood()), &measurements()).ok);
    let texture = |k: &str, v: Value| {
        let mut t = wood();
        t[k] = v;
        boxed(t)
    };
    let component = |k: &str, v: Value| {
        let mut r = boxed(wood());
        r["components"][0][k] = v;
        r
    };
    let mut unknown_budget = boxed(wood());
    unknown_budget["budget"] = json!({"max_tris": 5});
    let cases = [
        ("pattern", texture("pattern", json!("lava"))),
        ("cells", texture("cells", json!(0))),
        ("wear", texture("wear", json!(1.5))),
        ("motif", texture("motif", json!("dragon"))),
        ("tile_mm", texture("tile_mm", json!([0, 10]))),
        ("repeat clash", texture("repeat", json!([2, 2]))),
        ("texture key", texture("tilemm", json!(1))),
        ("budget key", unknown_budget),
        ("uv axis", component("uv", json!({"axis": "w"}))),
        ("uv turn", component("uv", json!({"quarter_turn": 1}))),
        ("crease", component("crease_angle_deg", json!(200))),
        (
            "lathe sides",
            component(
                "geometry",
                json!({"type": "lathe", "profile": [[1, 0], [1, 5]], "sides": 2}),
            ),
        ),
        (
            "lathe key",
            component(
                "geometry",
                json!({"type": "lathe", "profile": [[1, 0], [1, 5]], "side": 8}),
            ),
        ),
        (
            "chamfer",
            component(
                "geometry",
                json!({"type": "chamfer_box", "size": [10, 10, 10], "chamfer": 6}),
            ),
        ),
        (
            "crossing outline",
            component(
                "geometry",
                json!({"type": "extrude", "depth": 5, "outline": [[0, 0], [10, 10], [10, 0], [0, 12]]}),
            ),
        ),
    ];
    for (name, raw) in cases {
        let result = validate_recipe_value(&raw, &measurements());
        assert!(!result.ok, "{name} accepted");
    }
}

#[test]
fn lod_never_raises_an_authored_count() {
    let mut raw = boxed(wood());
    raw["components"][0]["geometry"] =
        json!({"type": "lathe", "profile": [[50, 0], [50, 90]], "sides": 4});
    let base = build(&raw).validation.total_triangles;
    let lod = derive_lod_recipe(&raw, 0.5, false).unwrap();
    assert_eq!(build(&lod).validation.total_triangles, base);
}

#[test]
fn preview_and_untextured_recipes() {
    let preview = preview_json(&build(&boxed(wood())));
    assert_eq!(preview["textures"]["t"]["masks_emission"], true);
    // Recipes using none of the prop fields carry no prop report.
    let raw = boxed(json!({"pattern": "steel", "size": 64}));
    let (recipe, _) = resolve_recipe_value(&raw).unwrap();
    validate_recipe(&recipe).unwrap();
    assert!(build(&raw).metadata.get("prop_report").is_none());
}
