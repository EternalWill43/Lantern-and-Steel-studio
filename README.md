# Lantern and Steel Studio

Standalone public bundle of the **Lantern and Steel** character and equipment
authoring studios:

| Module | Route | What it does |
|---|---|---|
| **Character Studio** | `/` | Evaluated MakeHuman/hm08 character customization on the 66-joint LAS66 rig, modular parts, skinning and GLB export |
| **Animation Studio** | `/animation-studio` | Clip/layer composition, locomotion, attention/IK, manual FK/IK authoring, combat timing and collision authoring, local browser playback |
| **Asset Generator** | `/asset-generator` | Schema-v1 JSON recipes → deterministic procedural meshes, PBR texture sets, rig bindings, validation and GLB/OBJ export |
| **Equipment Studio** | `/equipment-studio` | Interactive outfit assembly: editable JSON recipes, anatomical fitting, linen/gambeson/mail/articulated-plate layers, trousers and boots, motion sweeps, budgeted GLB |

All four are served by one Rust binary (`character-studio`) with embedded web
assets. This repository contains the Studio code, the `las-assetgen` and
`pose-compose` crates, recipes, fixtures, stored animation evidence and focused
documentation. The game server/client, network stack, zones, gameplay simulation
and deployment pipeline are intentionally excluded. The old standalone **Fighter**
page is omitted; shared rig/clip/preset helpers remain internal.

## Quick start

Requirements: Rust (the pinned toolchain is in `rust-toolchain.toml`), `curl`,
`unzip`, and a modern browser with WebGL. Python and Blender are not required at
runtime.

```sh
git clone https://github.com/bluemangoop/Lantern-and-Steel-studio.git
cd Lantern-and-Steel-studio

scripts/fetch-mpfb-data.sh              # pinned MPFB 2.0.18 data -> .vendor/mpfb/data
export CHARACTER_STUDIO_MPFB_DATA="$PWD/.vendor/mpfb/data"

scripts/run-studio.sh 127.0.0.1:8787
```

Open <http://127.0.0.1:8787/> and use the top navigation, or go directly to
`/animation-studio`, `/asset-generator` or `/equipment-studio`. The server binds
loopback only. `run-studio.sh` builds the release binary and passes the stored
CS-07 clip directory. To use an existing Blender MPFB install instead, point
`CHARACTER_STUDIO_MPFB_DATA` at its `mpfb/data` directory.

### Try the fitted tailoring stack in Equipment Studio

1. Open `/equipment-studio` (defaults to the owner dark elf and a demonstration tunic).
2. Apply **Tailored linen**, then **Gambeson**, **Mail** and **Articulated plate**.
3. Apply **Boots**, then **Trousers** (or the reverse; boots refit automatically).
4. Use **Check all clip samples** and **Export budgeted GLB** at 7,500 triangles.

The six-layer owner outfit totals 2,958 body + 768 hair + 3,774 equipment =
**7,500 triangles**. The full engineering record, contact measurements, defects
and open gates are in [`docs/procedural-tailoring.md`](docs/procedural-tailoring.md).
Review captures are under [`art/preview/equipment-studio`](art/preview/equipment-studio/).

## Test

```sh
export CHARACTER_STUDIO_MPFB_DATA="$PWD/.vendor/mpfb/data"
cargo test --workspace

# Focused fitting / motion / budget tests with diagnostic output
cargo test -p character-studio --test surface_tunic -- --nocapture
cargo test -p character-studio --test equipment_studio -- --nocapture
cargo test -p character-studio --test asset_generator -- --nocapture
```

Tests that require MPFB data skip cleanly when the data directory is absent.
Some historical Character Studio tests also read tracked fixtures under
`art/lab/character-studio` and `art/preview/character-studio`.

## Repository layout

```text
crates/assetgen/               JSON recipe schema, generator, fitting, tailoring, export
crates/pose-compose/           shared pose composition primitives
tools/character-studio/        unified Studio binary, web UI, fixtures, assets and tests
  assets/equipment_studio/     default owner config, anatomy schema and tailoring fixtures
  assets/parts/                CC0-derived MakeHuman clothing/hair/equipment candidate parts
  assets/animations/           tracked authored and imported clip libraries
  web/                         plain HTML/CSS/JS + bundled Three.js r160
art/lab/character-studio/      pinned manifest, custom targets, presets, stored test fixtures
art/preview/character-studio/  stored clips, recipes and verification JSON
art/preview/equipment-studio/  tailoring captures, sweeps and GLB verification JSON
docs/                          engineering design, APIs, provenance and open questions
scripts/                       MPFB data fetch and Studio launch helpers
```

## Helpful documents for contributors and AI agents

- [`CLAUDE.md`](CLAUDE.md) — setup, engineering rules, tests and current priorities
- [`docs/procedural-tailoring.md`](docs/procedural-tailoring.md) — anatomy fitting, layers,
  articulated plate, anatomical trousers/boots, 7,500-triangle export and limitations
- [`docs/equipment-studio.md`](docs/equipment-studio.md) — Equipment Studio workflow and APIs
- [`docs/asset-generator.md`](docs/asset-generator.md) — recipe schema, geometry, materials, rigging
- [`docs/equipment-studio-anatomy-v1.md`](docs/equipment-studio-anatomy-v1.md) — anatomical JSON contract
- [`docs/character-studio-prototype.md`](docs/character-studio-prototype.md) — full Character/Animation
  Studio status, verification and review record
- [`docs/character-studio-optimization.md`](docs/character-studio-optimization.md) — offline reduction/LOD proposal and 7,500-triangle dressed budget
- [`docs/modular-equipment-production.md`](docs/modular-equipment-production.md) — fitting, masks, rigging and asset lifecycle contract

## Provenance and licenses

- **Project code** is licensed under **MIT OR Apache-2.0**; see
  [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).
- **Three.js r160** is bundled under its MIT license in
  `tools/character-studio/web/vendor/THREE-LICENSE.txt`.
- **MPFB 2.0.18** is GPL-3.0-or-later Blender extension software. It is **not**
  redistributed here: `scripts/fetch-mpfb-data.sh` downloads it from Blender
  Extensions into the gitignored `.vendor/` directory. Its core hm08 MakeHuman
  mesh/target data and the derived CC0 parts record their provenance in
  `art/lab/character-studio/manifest.json` and `packaging/notices/`.
- See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and
  [`packaging/notices/ASSET-PROVENANCE.md`](packaging/notices/ASSET-PROVENANCE.md).

This is experimental engineering tooling, not production art or a game client.
Owner visual acceptance, native Vulkan crowd performance and production promotion
remain open gates. No generated GLBs are committed; regenerate them from recipes.
