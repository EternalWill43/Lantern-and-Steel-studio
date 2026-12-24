# Lantern and Steel Studio — contributor notes

This repository is the public, standalone Studio bundle for **Lantern and Steel**:
evaluated character anatomy, LAS66 rigging and animation, a deterministic procedural
Asset Generator, Character Studio, Animation Studio and Equipment Studio. The game
client/server, networking, zones, gameplay simulation and deployment are deliberately
not part of this repository.

## Quick start

```sh
scripts/fetch-mpfb-data.sh          # fetches pinned MPFB 2.0.18 data into .vendor/mpfb/data (GPL extension; not committed)
export CHARACTER_STUDIO_MPFB_DATA="$PWD/.vendor/mpfb/data"
cargo build --release -p character-studio --bin character-studio
cargo test --workspace
scripts/run-studio.sh 127.0.0.1:8787
```

The server binds loopback only. Open `http://127.0.0.1:8787/` (Character Studio),
`/animation-studio`, `/asset-generator` and `/equipment-studio`. The old Fighter
demonstration page is intentionally omitted here; shared preset, rig and clip
constructors still live in `tools/character-studio/src/fighter.rs` because Equipment
Studio and Animation Studio use them.

## Layout

- `crates/assetgen` — schema v1 JSON recipe validation and deterministic geometry/material
  generation, surface fitting, tailoring patterns, reporting and GLB/OBJ export.
- `crates/pose-compose` — pose composition primitives shared with the browser.
- `tools/character-studio` — one Rust binary serving all Studio pages:
  - `src/api.rs`, `src/main.rs` — loopback HTTP server and embedded web assets.
  - `src/asset_generator.rs` — Asset Generator API, templates and collections.
  - `src/equipment_studio.rs` — Equipment Studio session, recipe refitting, outfit assembly,
    clip sweep, body masks and budgeted GLB derivative.
  - `src/animation.rs`, `src/studio.rs`, `web/animation_studio.*` — Animation Studio.
  - `src/action_library.rs`, `web/combat_layers.js`, `assets/animations/combat_*_v1.json` —
    locomotion/action/aim layers, mouse look and the combat clip library.
  - `src/tailoring` — torso and lower-body pattern construction.
  - `src/reduce.rs`, `src/qem.rs` — offline constrained QEM and source-vertex locking.
  - `web/` — plain HTML/CSS/JS with bundled Three.js r160.
  - `assets/` — standalone fixtures, rig, animations and CC0-derived parts.
- `art/lab/character-studio` — pinned manifest, custom targets and presets.
- `art/preview/character-studio` and `art/preview/equipment-studio` — stored clips, recipes,
  sweeps and evidence.
- `docs/procedural-tailoring.md` — current engineering findings, layer order, articulated
  plate, anatomical trousers/boots, 7,500-triangle dressed export and open gates.
- `docs/equipment-studio.md`, `docs/asset-generator.md`, `docs/equipment-studio-anatomy-v1.md` —
  formats, APIs and workflows.

## Engineering rules

- Treat canonical hm08 anatomy, LAS66 rig/animation data and existing measurement-only
  recipes as read-only. Fit and simplify derived garments; never mutate source assets.
- JSON recipes are authoritative. Geometry, GLBs and reports are derived outputs.
  Keep recipe validation and fitting outside the per-frame rendering path.
- Preserve transactional edits: a failed validation/refit must leave the previous assembled
  outfit intact. Hidden pieces keep their physical space; unequipped/removed pieces release it.
- Keep the 7,500-triangle **fully dressed** budget (body, head, hair, clothing, armor and worn
  parts), with 5,000 and 4,000 comparison tiers. Check actual GLB index counts and contact
  sweeps, not just bounding assumptions.
- The asset source is MPFB 2.0.18 data (fetch it; do not commit `.vendor/`). Core hm08 data
  are CC0 MakeHuman assets; rendered/derived materials and added code are project code.
- No runtime cloth simulation, per-frame HTTP, server authority, production promotion or
  artistic sign-off is implied by this engineering bundle.

## Tests

```sh
export CHARACTER_STUDIO_MPFB_DATA="$PWD/.vendor/mpfb/data"
cargo test --workspace
cargo test -p character-studio --test surface_tunic -- --nocapture   # tailoring / plate / trousers / boots / budget
cargo test -p character-studio --test equipment_studio -- --nocapture
cargo test -p character-studio --test asset_generator -- --nocapture
```

Tests that need the MPFB data skip cleanly when `CHARACTER_STUDIO_MPFB_DATA` points nowhere.

## Current open engineering gates

See `docs/procedural-tailoring.md`, `docs/character-studio-optimization.md` and the acceptance sections in `docs/character-studio-prototype.md`. In particular:

1. Isolated walk hand/hip clearance on the owner build; remaining thumb-trouser contacts occur
   where the source hand penetrates bare pelvis/thigh.
2. Adaptive inner-thigh spacing for stock presets; flexible torso contacts also remain there.
3. Plate fasteners, side coverage, back contour and neckline/shoulder visuals.
4. Reduced-body deformation review (hands/face/openings) and subframe/transition validation.
5. Native Vulkan crowd performance with the 7,500-triangle budget (not benchmarked here).

Do not claim owner visual acceptance from numeric gate passes. Keep generated evidence small,
recorded and reproducible.
