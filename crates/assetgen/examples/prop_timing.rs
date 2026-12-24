//! Milliseconds per stage for every medieval prop (best of 20):
//! `cargo run --release -p las-assetgen --example prop_timing`
use las_assetgen::{diagnostics, export, generator, measurements::Measurements};
use std::{path::Path, time::Instant};

fn best(mut f: impl FnMut()) -> f64 {
    (0..20)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e3
        })
        .fold(f64::MAX, f64::min)
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &Path| std::fs::read(p).unwrap();
    let meas: Measurements =
        serde_json::from_slice(&read(&root.join("tests/fixtures/hm08_measurements.json"))).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(root.join("recipes/medieval_props"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    println!(
        "{:28} {:>9} {:>9} {:>9} {:>9}",
        "prop", "validate", "generate", "preview", "glb"
    );
    for file in files {
        let raw = serde_json::from_slice(&read(&file)).unwrap();
        let out = generator::generate(&raw, &meas).unwrap();
        println!(
            "{:28} {:9.2} {:9.2} {:9.2} {:9.2}",
            out.id,
            best(|| drop(diagnostics::validate_recipe_value(&raw, &meas))),
            best(|| drop(generator::generate(&raw, &meas).unwrap())),
            best(|| drop(generator::preview_json(&out).to_string())),
            best(|| drop(export::glb_bytes(&out).unwrap())),
        );
    }
}
