# Lantern and Steel Studio — contributor notes

Private repository of the standalone Studio for **Lantern and Steel**: character anatomy, LAS66
rigging and animation, a deterministic JSON-driven Asset Generator, and Equipment Studio. The game
itself (client, server, zones, simulation, deployment) is not here. Docs that mention `D42`, `Q38`,
`/run/media/zach/…`, worktrees or tags quote the game repository's history; those files do not exist here.

## Setup and run

Needs Rust via rustup (version pinned in `rust-toolchain.toml`). Works on Windows, Linux and macOS.

```sh
scripts/fetch-mpfb-data.sh            # once; pinned MPFB data into .vendor/mpfb/data (GPL, never commit)
scripts/run-studio.sh 127.0.0.1:8787  # release build and start, loopback only
```

PowerShell: `powershell -ExecutionPolicy Bypass -File scripts\fetch-mpfb-data.ps1`, then `run-studio.ps1`
the same way. Pages: `/`, `/animation-studio`, `/asset-generator`, `/equipment-studio`, `/custom-models`.
In a second worktree, set `CHARACTER_STUDIO_MPFB_DATA` to an existing `mpfb/data` instead of fetching again.

Web files, fixtures and four docs are compiled in (`include_str!`): rebuild to see changes. Do not move
`docs/{equipment-studio,equipment-studio-anatomy-v1,asset-generator,procedural-tailoring}.md`.
Imports and saves go to the ignored `art/lab/character-studio/out/`, never to tracked folders.

## Layout

- `crates/assetgen` — recipe schema, validation, geometry, textures, export. Knows no clips or HTTP.
  - `src/tailoring.rs` (torso), `src/tailoring/lower.rs` (trousers, boots), `arm.rs` (sleeves, bracers),
    `motion.rs` (`motion_fit` settings only)
  - `src/rigid_armor.rs` — solves the `fitted_plate` shape
  - `src/prop_geometry.rs`, `prop_schema.rs`, `prop_textures.rs` — textured low-triangle props
  - `recipes/medieval_props/`, `recipes/environment/`, `recipes/collections.json` (registry), `templates/`
- `crates/pose-compose` — pose sampling and layers (`src/layers.rs`), mirrored by hand in `web/pose_compose.js`;
  parity tests compare the two, so change both.
- `tools/character-studio` — the one server binary, plus the `assetgen` CLI.
  - `src/api.rs`, `src/main.rs` — HTTP server and stores
  - `src/equipment_studio.rs` — sessions, outfit assembly, refitting, budgeted GLB
  - `src/motion_fit.rs` — cloth correction against clip samples; `src/rigid_armor.rs` — poses, layers and
    refits for plates
  - `src/motion_set.rs` with `assets/equipment_studio/clip_set.json` — the clips fitted against and swept;
    `src/arm_carriage.rs` — arms held clear per body; `src/clip_sweep.rs` — contact report
  - `src/action_library.rs`, `web/combat_layers.js`, `assets/animations/combat_*_v1.json` — combat clips and layers
  - `src/asset_generator.rs`, `src/animation.rs`, `src/studio.rs`, `src/fighter.rs` (shared presets and clips)
  - `src/reduce.rs`, `src/qem.rs` — offline mesh reduction
  - `assets/equipment_studio/fixtures/` — garment and armor recipes; `web/` — plain HTML/CSS/JS, Three.js r160
- `art/lab/character-studio` — manifest, custom targets, presets, scripts; `art/preview` — recorded evidence.

## Rules

- hm08 anatomy, LAS66 rig and stored animations are read-only. Fit and reduce derived garments, never the sources.
- JSON recipes are authoritative; geometry, GLBs and reports are derived. No fitting, simulation or HTTP per frame.
- Edits are transactional: a failed fit leaves the previous outfit intact. Hidden pieces keep their space,
  unequipped ones release it.
- The **fully dressed** character stays within 7,500 triangles (comparison tiers 5,000 and 4,000), counted from GLB indices.
- Check contacts with the clip sweep, not bounding boxes. Never claim owner visual acceptance from numbers.
- Browser checks run headless and offscreen. Never open a visible window. Use `clip_sweep_verify.js` and
  `combat_layers_verify.js` in `art/lab/character-studio/tools/` (running Studio, Node 22+, `CHROME=<chromium or edge>`).
  The older scripts there have fixed Linux paths, and some open windows.
- Tracked text is LF on every platform, because files are hashed and embedded. Keep evidence small and reproducible.

## Tests

```sh
cargo test --workspace                                       # several minutes
cargo test -p las-assetgen                                   # generation, m2, props, rigid_armor, surface_conforming, validation
cargo test -p character-studio --test equipment_studio       # sessions, assembly, HTTP
cargo test -p character-studio --test garment_motion -- --nocapture   # cloth against the basic clips
cargo test -p character-studio --test rigid_armor -- --nocapture      # plates stay rigid and clear
cargo test -p character-studio --test clip_sweep -- --nocapture       # whole clip set, seven bodies
cargo test -p character-studio --test surface_tunic -- --nocapture    # torso, trousers, boots, budget
cargo test -p character-studio --test combat_layers          # layers, aim, clips, JS parity
cargo test -p character-studio --test asset_generator        # recipes and props over HTTP
cargo test -p character-studio --test character_studio       # body, rig, parts, export
```

**A green run can be empty:** without MPFB data most Studio tests return early and still count as passed. The same goes
for the JavaScript parity tests without `node`, and the FBX import tests without files in `.vendor/mixamo`. CI
(`.github/workflows/ci.yml`) fails if data or Node is missing. Clippy runs clean of errors with one warning. The tree
is not rustfmt-clean, so format only what you touch.

## Open gates

Details in `docs/procedural-tailoring.md` ("What is left, and why", "Still open") and `docs/animation-studio.md` ("Known gaps").

1. Sleeve and bracer contacts: closed elbow, and right sleeve into the chest layer in swings.
2. Guard pose too narrow for fuller figures in plate: left vambrace overlaps the breastplate.
3. Looking to the limits: side strap cuts the lame; gorget meets the neck on male bodies.
4. Right shoulder cap in the raised-arm attack; torso strap on tall, muscular males.
5. Inner thighs of female and heavy female bodies in the walk.
6. Plates lack shoulder straps, buckles and hinges, and stop below the neckline. Gloves and collars have no fitted pattern.
7. Not checked: frames between samples, transitions, reduced-body deformation, crowd performance in the game client.
8. Animation: no relaxed armed carry, runs, jumps or two-handed actions; the stored forward walk slides its foot; mouse
   capture untested.
9. No owner visual review of any of the above.
