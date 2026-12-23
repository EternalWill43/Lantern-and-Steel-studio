//! Bundle all five authoring samples with the two existing Studio exporters.
use anyhow::{Context, Result, ensure};
use character_studio::{
    animation::load_imported_clips,
    assets::AssetPack,
    glb::{GlbAnimation, export_glb_with_animations},
    morph::evaluate,
    reduce::{ReducedAnimation, build_topology, export_reduced_glb},
};
use std::{fs, path::Path};

fn main() -> Result<()> {
    let root = Path::new("art/preview/character-studio/cs07");
    let data = std::env::args_os()
        .nth(1)
        .context("expected MPFB data directory")?;
    let pack = AssetPack::load(
        Path::new(&data),
        Some(Path::new("art/lab/character-studio/custom_targets")),
    )?;
    let state = serde_json::from_slice(&fs::read(root.join("recipes/blackguard.json"))?)?;
    let ev = evaluate(&pack, &state).map_err(anyhow::Error::msg)?;
    let (clips, warnings) = load_imported_clips(
        &root.join("motion"),
        &pack.rig.spec,
        &pack.rig.weights_source_fbx_sha256,
    );
    ensure!(warnings.is_empty(), "{warnings:?}");
    let mut specs = Vec::new();
    for id in [
        "watch_idle",
        "watch_march",
        "watch_advance",
        "watch_block",
        "watch_cut",
    ] {
        let clip = clips.get(id).context(id)?;
        specs.push(GlbAnimation {
            name: id.into(),
            clip,
            variant_id: "in_place",
        });
    }
    let reduced: Vec<_> = specs
        .iter()
        .map(|s| ReducedAnimation {
            name: &s.name,
            clip: s.clip,
            variant_id: s.variant_id,
        })
        .collect();
    let topo = build_topology(&pack, &state, 7500)?;
    let full = export_glb_with_animations(&pack, &state, &ev, &specs)?;
    let low = export_reduced_glb(&pack, &state, &topo, &reduced)?;
    fs::write(root.join("blackguard.glb"), full.bytes)?;
    fs::write(root.join("blackguard_qem.glb"), low.bytes)?;
    Ok(())
}
