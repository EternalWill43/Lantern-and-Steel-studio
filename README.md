# Lantern and Steel Studio

Private repository of the character, animation and equipment authoring tools for **Lantern and Steel**.

| Page | Route | What it does |
|---|---|---|
| **Character Studio** | `/` | MakeHuman/hm08 character customization on the 66-joint LAS66 rig, modular parts, skinning, GLB export |
| **Animation Studio** | `/animation-studio` | Layered clips, mouse-look combat preview, attention and IK, keyframe authoring, combat timing |
| **Asset Generator** | `/asset-generator` | JSON recipes to procedural meshes and textures: 17 textured medieval props, 50 environment props, GLB/OBJ export |
| **Equipment Studio** | `/equipment-studio` | Dress a character from JSON recipes: fitted cloth, sleeves, rigid plate armor, contact sweeps over 34 clips, 7,500-triangle GLB |

One Rust binary, `character-studio`, serves them all with plain HTML/JS and bundled Three.js. It also serves an
experimental `/custom-models` page. The game itself is not in this repository.

## Quick start

You need [Rust via rustup](https://rustup.rs) (it installs the version pinned in `rust-toolchain.toml`) and a browser
with WebGL. On Windows, rustup also needs the Visual Studio C++ build tools. Python and Blender are not needed.

**Linux, macOS or Git Bash** (needs `curl` and `unzip`):

```sh
git clone https://github.com/bluemangoop/Lantern-and-Steel-studio.git
cd Lantern-and-Steel-studio
scripts/fetch-mpfb-data.sh
scripts/run-studio.sh
```

**Windows PowerShell:**

```powershell
git clone https://github.com/bluemangoop/Lantern-and-Steel-studio.git
cd Lantern-and-Steel-studio
powershell -ExecutionPolicy Bypass -File scripts\fetch-mpfb-data.ps1
powershell -ExecutionPolicy Bypass -File scripts\run-studio.ps1
```

Then open <http://127.0.0.1:8787/>. The repository is private, so cloning needs an account with access.

- The fetch script downloads about 46 MB, checks it, and unpacks 74 MB into the ignored `.vendor/mpfb/data`. To use
  another copy, such as an installed Blender extension, set `CHARACTER_STUDIO_MPFB_DATA` to its `data` folder.
- The run script builds in release mode and takes an optional address, such as `127.0.0.1:9000`. Only loopback addresses work.
- Your imports and saves go to `art/lab/character-studio/out/`, which Git ignores.

### Try it

1. Open `/equipment-studio`. A dark elf stands in a fitted light outfit.
2. Click **Gambeson** and **Mail**. The cuirass and pauldrons refit over them.
3. Select a piece, edit its JSON, and press **Apply & regenerate piece**.
4. Press **Check all clip samples**, then **Export budgeted GLB**.

[**Recipes quickstart**](docs/recipes-quickstart.md) explains the JSON for a garment, a sleeve, an armor plate and a
prop, and how to read the sweep.

## Test

```sh
cargo test --workspace
```

This takes several minutes. Without the MPFB data most Studio tests **skip but still show as passed**, so fetch it
first. The JavaScript parity tests skip the same way without Node. CI runs the suite on Linux, Windows and macOS and
fails when either is missing. [`CLAUDE.md`](CLAUDE.md#tests) lists the individual suites.

## Repository layout

```text
crates/assetgen/               recipe schema, geometry, tailoring, plates, prop textures, export
  recipes/                     medieval props, environment props, fighter equipment
crates/pose-compose/           pose sampling and layer composition, shared with the browser
tools/character-studio/        the Studio server, web pages, assets and tests
  assets/equipment_studio/     garment and armor recipes, clip set, default character
  assets/animations/           clips, combat layers and action library
  web/                         plain HTML/CSS/JS and Three.js r160
art/lab/character-studio/      manifest, custom targets, presets, check and evidence scripts
art/preview/                   recorded measurements and captures
docs/                          see below
scripts/                       data fetch and launch, for Bash and PowerShell
```

## Documents

Current:

- [`CLAUDE.md`](CLAUDE.md) — rules, module map, tests and open problems; read this before changing code
- [`docs/recipes-quickstart.md`](docs/recipes-quickstart.md) — authoring assets in JSON
- [`docs/procedural-tailoring.md`](docs/procedural-tailoring.md) — how garments and plates are fitted, measurements, limits
- [`docs/equipment-studio.md`](docs/equipment-studio.md) and its [anatomy contract](docs/equipment-studio-anatomy-v1.md)
- [`docs/asset-generator.md`](docs/asset-generator.md) — recipe schema, materials, props
- [`docs/animation-studio.md`](docs/animation-studio.md) — combat layers, aim, clip library, APIs
- [`docs/humanoid-rig-standard.md`](docs/humanoid-rig-standard.md) — the LAS66 rig

The other `docs/character-studio-*`, `custom-models-*`, `modular-*` and `procedural-equipment-rd` files are design history
and review records. `docs/classes`, `docs/factions` and `docs/procedural-textures.md` describe the game. All of them
sometimes name files, decision ids and paths from the game's repository.

## Provenance and licenses

- Project code is **MIT OR Apache-2.0**: [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE).
- **MPFB 2.0.18** (GPL-3.0-or-later) is downloaded at setup and never committed.
- **Some assets may not be redistributed.** Two hair pieces are for local evaluation only, and the rig and walk come
  from Mixamo. See [`ASSET-PROVENANCE.md`](packaging/notices/ASSET-PROVENANCE.md) and
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

This is experimental tooling. Nothing here has final visual approval or is cleared for the game.
