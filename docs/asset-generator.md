# Asset Generator — Milestones 1 and 2

**ENV-PROP-01 follow-up:** [Environment props](environment-props.md) documents
the 50-recipe procedural environment prop collection (Gothic city lighting,
architecture, furniture, commerce/industry/agriculture and religious/scholarly
props), its evidence under `art/preview/asset-generator/environment/`, the
data-driven Studio environment-prop selector/endpoint, validation and owner
review stop gate. The built-in character template count remains 6.

**D54 follow-up:** [Procedural tailoring](procedural-tailoring.md) documents
the `tailored_torso` component, editable JSON example, physical layer order,
validation and 7,500-triangle dressed export. The earlier fixtures remain
available as independent comparison inputs.

**Status (consolidated 2026-12-22 under D51):** Asset Generator Milestone 1,
ingestion/validation hardening, completed Milestone 2 geometry/material/rigging,
the Dark Elf Fighter demonstration and the Equipment Studio authoring front end
are integrated into `main` in the single checkout
`/run/media/zach/Games/lantern-and-steel`. Their historical
branches/worktrees (`wip/asset-generator-m1`, `wip/asset-generator-m2`,
`wip/dark-elf-fighter`) were retired after their tips were preserved by
verified commits/tags (`checkpoint-asset-generator-m1-2026-12-22`,
`checkpoint-asset-generator-m1-ingestion-2026-12-22`,
`checkpoint-asset-generator-m2-2026-12-22`,
`checkpoint-dark-elf-fighter-2026-12-22`). Future Asset Generator work occurs
directly on `main`; no new branches/worktrees or duplicate checkouts.

Generated assets remain **experimental**: integration into `main` is not
production promotion, MEC fit/mask/bind acceptance, animation/optimization
sign-off or owner visual acceptance. Do not promote experimental outputs to
canonical game content merely because their implementation is integrated.
Historical checkpoint sections below retain their original evidence and
validation context.

Read this with [AGENTS.md](../AGENTS.md), [D48](design-decisions.md#asset-generator-milestone-1-2026-12-22),
[MEC](modular-equipment-production.md), [ASSET-01 R&D](procedural-equipment-rd.md),
and the [provenance manifest](asset-generator-provenance.json).


## Milestone 2 — advanced geometry, PBR textures, equipment rigging, Invoker/full-plate experiments and LOD (2026-12-22)

**Scope delivered (owner-directed M2).** Milestone 2 extends the same native
Rust/Studio generator without changing M1 recipe compatibility or the default
output of M1 recipes when no M2 fields are present.

- **AG2-A — advanced procedural apparel geometry:** generic boundary-controlled
  `coons` patches (four independent curves, configurable/custom `u_samples`/
  `v_samples`, thickness/offset and closed non-degenerate rims), irregular
  `rail_panel` patches (independent left/right rails, configurable rows,
  absolute-mm `center_bulge`), generic `deformations` (`bulge`, `crease`, `fold`,
  `sag`) applied after construction with normal refresh, and existing
  thickness/roll/hem/seam/rivet/sweep support. Geometry stays generic; apparel
  semantics live only in JSON recipes and anchors.
- **AG2-B — deterministic procedural PBR materials:** versioned `texture_sets`
  and material `texture_set`/`emissive`/`emissive_strength` references generate
  reusable deterministic PNG base-colour (sRGB), tangent-space normal and
  metallic/roughness maps for `weave`, `leather`, `steel`, `blackened_steel`,
  `mail` and `botanical_embroidery`/`botanical_border` patterns. No AI inference,
  network service or external model weights are used. GLB embeds the PNGs and
  texture/material references, applies texture-set repeat to exported
  `TEXCOORD_0` (glTF has no implicit sampler repeat), includes normal and
  metallic/roughness maps, and records hashes/provenance in reports and JSON
  metadata. Studio preview renders the same generated maps with repeat.
- **AG2-C — versioned equipment rigging contract `las_equipment_rig_v1`:**
  compatible with LAS Humanoid v1/LAS66 and MEC ownership. Every recipe with
  component rigs must declare `equipment_rig` (`schema_version: 1`,
  `contract: "las_equipment_rig_v1"`, `base_rig: "LAS Humanoid v1"`). The
  exported skin preserves the canonical LAS66 hierarchy/names (66 joints) and
  adds namespaced auxiliary chains `las_equip.<chain>.root` /
  `las_equip.<chain>.s<spoke>.l<level>` generated from a component's bounds and
  levels. Components support `rigid_single_joint`, `articulated_rigid` (pivots
  and overlap bands; explicit rigid pivots must coincide with the exported
  joint within 0.5 mm), `flexible_weighted` (y-region joint weights) and
  `auxiliary_chain` (radial/linear chains blended toward the parent near the
  attachment). All 66 canonical joints plus auxiliary joints are exported as
  glTF nodes/skin joints with inverse bind matrices, `JOINTS_0`/`WEIGHTS_0`
  (maximum 4 normalized influences; current recipes top out at 2), normalized
  weights and rest-pose identity. Metadata (`component_rigs`, pivots, limits,
  parent components, chains, weight summaries) is distinguished from the actual
  exported skin. Validation tests every generated mesh by rotating an
  influencing joint 20 degrees: rest identity, at least one moved vertex,
  rigid distance preservation and zero movement on unrelated meshes; report
  payloads include the isolated-test results. Studio preview carries rigging
  data and overlays for bones, pivots, dominant-joint/weight colours and
  attachment bounds.
- **AG2-D — improved Invoker court regalia:** new built-in template
  `dress.invoker_court` (`crates/assetgen/templates/dress_invoker_court.json`)
  extends the baseline `/home/zach/dress.invoker_court.json` recipe into 45
  source components (47 output including mirrored bust/sleeve pieces): shaped
  black corset with independent curved burgundy bust panels, sweetheart
  neckline trim, standing collar with gold borders, necklace + pendant setting +
  auxiliary-swing ruby, fitted leather upper-arm bands with buckles, open
  bell/rail-panel detached sleeves hanging from forearm aux chains, layered
  underskirt/overskirt/tabards/pointed panels, surface-relative botanical leaf
  ornaments, gold boning/trims, leather belt layers/buckle/pouches, four
  procedural texture sets and full equipment skinning (47 component rigs:
  17 rigid, 4 articulated, 12 flexible, 14 auxiliary; 66 canonical + 41
  auxiliary joints). The design is a garment/regalia interpretation of the
  supplied concept + prior recipe; it does not implement the concept
  illustration's head, hands, boots, staff, props or armor kit, and
  `art/preview/asset-generator/m2/reports/concept_alignment.json` records the
  qualitative feature mapping and limitations. The owner concept reference is
  not copied into tracked evidence (local path/hash recorded there).
- **AG2-E — full plate armor experiment:** new built-in template
  `armor.plate_full` (`crates/assetgen/templates/armor_plate_full.json`) builds
  a 39-source/62-output-component harness over gambeson and mail underlayers:
  closed helmet as a dome + rear/side shell + lower face visor with a real open
  front eye slit between visor top y=1478 and dome bottom y=1508 (30 mm gap)
  plus brass/visor trims, gorget, shaped front/rear cuirass (rigid to Spine2),
  articulated pauldron lames, rerebraces, couters, vambraces, gauntlet cuffs,
  palm/thumb/finger plate lames on actual hand/finger joints, mail/gambeson
  underlayers, three fauld lames, auxiliary-chain tassets, cuisses, poleyns
  with bosses, greaves and sabatons. Six procedural texture sets cover forged
  and blackened steel, gold, leather, padded weave and mail. The 62 component
  rigs use all four modes (28 rigid, 25 articulated, 7 flexible, 2 auxiliary;
  66 canonical + 8 auxiliary tasset joints). Rest-pose/interference/clearance
  diagnostics and isolated pose tests are recorded; MEC fit/mask/bind and
  animation compatibility remain unproven.
- **AG2-F — direct LOD variants, reports, renders and owner evidence:**
  `derive_lod_recipe(raw, factor, omit_details)` / `assetgen lod` derives
  reduced variants directly from recipe tessellation controls (sides, levels,
  columns, rows, seg, rings, `v_samples`/`u_samples`, texture size, optional
  omission of tiny rivet/sphere details), never destructive triangle
  decimation. Checked-in variants:
  `crates/assetgen/recipes/m2/dress_invoker_court_lod45.json` (factor 0.45,
  32,382 tris, -56.44%) and
  `crates/assetgen/recipes/m2/armor_plate_full_lod40.json` (factor 0.40,
  62,794 tris, -75.80%), both preserving the rig contract, 66 canonical joints,
  textures and clean mesh diagnostics. `las_assetgen::report` plus
  `assetgen report` produce machine-readable validation, BVH triangle-
  interference, AABB/measurement-proxy clearance, rig validation/isolated
  motion, GLB binary checks, timing and peak-RSS reports. Actual exported GLBs,
  reports, matched clay/textured-neutral/lantern renders, rig demos, M1
  baseline comparisons, texture atlases and Studio overlay screenshots are
  under `art/preview/asset-generator/m2/`.

### M2 recipe schema additions

`schema.rs` / `diagnostics.rs` validate the new tagged alternatives and recipe
keys while preserving M1 recipes:

| Field/type | Purpose |
|---|---|
| `geometry.type: "coons"` | `bottom`, `top`, `left`, `right` boundary curves, `columns`, `rows`, optional `u_samples`/`v_samples`, `thickness`, `offset` |
| `geometry.type: "rail_panel"` | `left_edge`, `right_edge`, `columns`, `rows`, optional samples, `thickness`, `offset`, `center_bulge` (mm) |
| `deformations[]` | `bulge` (`center`,`radius`,`height`,`direction`), `crease` (`start`,`end`,`radius`,`depth`,`direction`), `fold` (`y_min`,`y_max`,`frequency`,`amplitude`,`phase_deg`,`direction`), `sag` (`center`,`radius`,`drop`) |
| `texture_sets{}` | `pattern`, `size`, `seed`, `repeat`, optional `base_color`/`secondary_color`/`accent_color`/`roughness`/`metallic`/`relief` |
| material `texture_set`, `emissive`, `emissive_strength` | reusable PBR texture reference and optional emission |
| `equipment_rig` | `schema_version`, `contract`, `base_rig`, `notes`, `auxiliary_chains[]` (`id`,`parent`,`component`,`spokes`,`levels`,`landmarks`,`radius_scale`) |
| component `rig` | `mode`, optional `joint`/`driving_joint`/`pivot`/`local_axes`/`rotation_limits_deg`, `overlap_band_mm`, `parent_component`, `chains`, `deform_regions[]` (`joint`/`chain`/`weight`/`y_min`/`y_max`/`region`) |

`schema.rs` exposes these through `GET /api/asset-generator/schema` and
`assetgen schema`; diagnostics reject malformed definitions in the same
six-phase pipeline as M1. `assetgen lod`, `assetgen export` and
`assetgen report` are new headless commands. The Studio catalog now lists 6
templates (4 M1 + 2 M2) and the Asset Generator page loads generated base/
normal/ORM maps, material emission and rig overlays (Bones, Pivots, Weights,
Attachments) in addition to the M1 view toggles.

### M2 quantitative evidence (canonical hm08 fixture, deterministic)

Reports: `art/preview/asset-generator/m2/reports/{invoker_high,invoker_lod45,armor_high,armor_lod40}_report.json`,
combined in [`summary.json`](../art/preview/asset-generator/m2/reports/summary.json).
All four outputs validate with zero warnings, zero degenerate triangles, zero
non-manifold edges, zero winding conflicts and zero UV zero-area triangles;
all four GLBs passed structural/binary re-import checks (weights, joint indices,
inverse binds, embedded PNGs, material maps, UV repeats and recipe hash).

| Variant | Triangles | Vertices | Components / meshes | Texture sets | Rig joints (LAS66 + aux) | Component modes (R/A/F/X)* | Max influences | Isolated tests moved | Interference mesh pairs / triangle pairs (without overlap metadata) | GLB bytes | Report wall ms / peak RSS KiB |
|---|---:|---:|---:|---:|---:|---|---:|---:|---|---:|---|
| `invoker_high` | 74,336 | 42,197 | 47 / 58 | 4 | 66 + 41 = 107 | 17 / 4 / 12 / 14 | 2 | 58 / 58 | 88 / 12,587 (13) | 4,297,944 | 205.7 / 35,448 |
| `invoker_lod45` | 32,382 | 19,317 | 47 / 54 | 4 | 66 + 41 = 107 | 17 / 4 / 12 / 14 | 2 | 54 / 54 | 83 / 7,612 (14) | 1,920,632 | 81.1 / 19,124 |
| `armor_high` | 259,504 | 147,784 | 62 / 106 | 6 | 66 + 8 = 74 | 28 / 25 / 7 / 2 | 2 | 106 / 106 | 105 / 21,388 (0) | 12,110,260 | 423.4 / 85,968 |
| `armor_lod40` | 62,794 | 39,074 | 62 / 90 | 6 | 66 + 8 = 74 | 28 / 25 / 7 / 2 | 2 | 90 / 90 | 88 / 10,522 (0) | 3,296,048 | 92.6 / 28,148 |

\* R = `rigid_single_joint`, A = `articulated_rigid`, F = `flexible_weighted`,
X = `auxiliary_chain`. Rigid distance error across all tested rigid meshes is
≤4.9e-13 mm; rest skinning identity error is ≤3.6e-5 mm; GLB binary weight-sum
max error is ≤3e-8. The interference report uses a BVH of triangle-triangle
tests across distinct components; it records raw crosses including deliberate
trim/layer overlaps, and `0` without overlap metadata on armor reflects
explicit overlap declarations, not zero geometric overlaps. Armor's 105
intersecting mesh pairs remain part of owner review. Measurement-proxy
clearance (nearest sampled vertex to hm08 torso sample cloud) is recorded per
torso-band component; it is not a full body-mesh collision proof.

Prior asset comparison (`reports/prior_asset_comparison.json`): M1 Invoker
baseline 50,604 tris/28,089 verts became M2 high 74,336/42,197 (1.47×) with new
panels, textures and skinning; M1 `armor.steel` 122,236/70,205 became M2
`armor.plate_full` 259,504/147,784 (2.12×) because the harness adds helmet
slit/dome/backside, gorget, articulated arms/gauntlets, faulds, tassets,
cuisses, poleyns, greaves, sabatons and underlayers. These are standalone
equipment counts, not a complete-character budget.

### M2 visual/Studio evidence and owner review

- [`m2_overview.png`](../art/preview/asset-generator/m2/comparisons/m2_overview.png)
  — clay/textured-neutral/textured-lantern overview for both M2 assets.
- `comparisons/{invoker,armor}_high_views_contact_sheet.png` — matched
  front/side/rear/3-quarter clay and textured-neutral views plus lantern views.
- `comparisons/{invoker,armor}_high_lod_contact_sheet.png` — matched high vs
  direct-procedural LOD comparisons.
- `comparisons/{invoker,armor}_m1_vs_m2_comparison.png` — prior M1 baseline
  vs M2 under identical front camera/lights.
- `comparisons/{invoker,armor}_high_rig_demo_sheet.png` — rest/bones, two
  posed skinning demonstrations and skeleton-only views.
- `textures/{invoker,armor}_high_texture_atlas.png` — extracted generated
  base/normal/metallic-roughness maps from the exported GLBs.
- `comparisons/m2_studio_invoker.png` and `m2_studio_armor_rig.png` — live
  Character Studio browser smoke in headless Chromium: M2 templates generated
  with 3D texture maps and bone/pivot/attachment/weight overlays, zero console
  or page errors.
- `reports/concept_alignment.json` — qualitative mapping from the local Invoker
  concept reference (hash recorded; image not copied) to M2 components and
  explicit limits.
- `exports/` — actual GLBs for all four variants plus M1 baseline GLBs used for
  matched comparison; importable recipes are the checked-in templates and
  `crates/assetgen/recipes/m2/` JSONs.

**Repository gates (M2 worktree, 2026-12-22):** `cargo fmt --all -- --check`
passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo
test --workspace` passed **362 passed / 0 failed / 2 ignored** (including 6
`crates/assetgen/tests/m2.rs` tests and 5 Character Studio asset-generator
tests); all 8 `data/zones/*.ron` files validated OK (including
`grey_hall.ron`). Ignored Character Studio fixture assets missing from the
clean worktree were restored non-destructively with `scripts/restore_assets.py
--apply` (233 files + 12,871 preserved-tree files, 0 mismatches; 7 mutable
owner-store files absent and not auto-restored), remain untracked and were not
committed. Studio browser smoke used the worktree server on loopback with
temporary stores (no primary store/Studio PID or Prisma lab modified) and
Playwright/Chromium headless with SwiftShader WebGL: both M2 templates loaded,
textures/overlays rendered, zero console/page errors. Managed cache bucket
`/run/media/zach/Games/lantern-and-steel-build-cache/lantern-and-steel-asset-generator-m2/1.100.1/bucket=m2-dev`
was used and measured at ~1.4 GiB at checkpoint; tracked/unique M2 evidence is
~62 MiB (GLBs, reports, PNGs). No commit/merge to `main`, deployment or
runtime integration was performed.

**Owner review stop gate:** inspect the overview/contact sheets, high/low and
M1 comparisons, rig demos, texture atlases, Studio screenshots, reports and
concept alignment. Visual/artistic acceptance, clipping/overlap review,
animation compatibility, MEC fit/mask/bind, canonical part promotion, runtime
integration and merge to `main` are explicitly not implied by tests, counts or
this checkpoint. Documentation approval is separate from code approval.


## Milestone 1 scope and direction (preserved)

Milestone 1 delivers:

- a native Rust construction kernel and recipe executor in `crates/assetgen`
  (`las-assetgen`), compiled into Character Studio;
- versioned JSON data recipes for the two Prisma dress references (`dress.kirtle`,
  `dress.dark_elf`) and the two modular armor kits (`armor.steel`,
  `armor.gothic`) with editable parameters, components, anchors, frames,
  transforms, mirroring, materials and decorations;
- current-body anatomical measurement extraction (`hm08_canonical_v1`) from
  Character Studio's canonical neutral hm08 body and embedded LAS Humanoid v1
  rig, reusing the MEC-oriented shared measurement contract;
- a `/asset-generator` Studio page and local structured HTTP APIs for
  deterministic preview, JSON editing, local recipe save/list/load/delete, and
  GLB/OBJ/JSON export, including lossless Import JSON File and drag-and-drop
  ingestion, categorized validation diagnostics and preservation of the last
  successful preview on failure;
- a local experimental generated-recipe store only. Canonical part promotion is
  explicit future work and is not implemented;
- a machine-readable recipe schema (`GET /api/asset-generator/schema` and
  `assetgen schema`) plus a headless `assetgen validate` command for scripts
  and external agents;
- provenance, golden tests, visual parity renders and this reconciliation.

Out of scope for M1: AI inference, external network/model dependencies, MEC
fitting/masking/binding/coverage/interoperability work, animation attachment,
new cloth solver, optimization/LOD production work, texture baking/material
asset production, canonical part-library writes, Character Studio equipping,
game-runtime integration or VPS/gameplay changes.

## Provenance, licensing and reference isolation

The independent Prisma laboratory remains preserved read-only at
`/home/zach/prisma-experiment`; it is not moved, modified, vendored or made a
build/runtime dependency. [`asset-generator-provenance.json`](asset-generator-provenance.json)
records hashes for the Prisma research scripts used as behavioural references,
Prisma upstream commit `c374342efb09bf59c88adceba9667b06a87ed877`, its
Apache-2.0 LICENSE/NOTICE/THIRD_PARTY files, the local `engine.patch`, reference
metrics/measurements and the selected retained renders.

The Rust kernel is an original implementation written from the Lantern and
Steel research scripts; no Prisma C++/Python source, binary or local engine
patch is copied into this repository. Upstream wording/binary redistribution
is explicitly deferred and is not part of this milestone. Sixteen retained
Prisma reference renders were copied to `art/preview/asset-generator/reference/`
for review only; reference metrics are in
`crates/assetgen/tests/fixtures/reference_metrics.json`, and the measurement
fixture is `crates/assetgen/tests/fixtures/hm08_measurements.json`.

The canonical body/rig inputs remain owned by Character Studio. Runtime
measurement extraction reads the evaluated neutral female asset pack; it does
not edit canonical meshes, morphs, weights, rigs, parts or presets.

## Architecture

### Generic geometry kernel vs fit/template data

`crates/assetgen` separates reusable geometry from apparel semantics:

| Module | Responsibility |
|---|---|
| `math`, `surface` | Deterministic vector math and exact behavioral port of the research `boundary_curve`, `SurfaceBase`, `LoftSurface`, `ShellSurface` operations |
| `mesh` | Generic mesh builders/operations: loft and shell with UVs/lips/caps/rims, sweep/tube, sphere, box, mirror, component transforms |
| `validate` | Deterministic bounds, triangle/vertex counts, degeneracy, boundary/non-manifold edges, winding conflicts, normal/winding agreement, UV/non-finite diagnostics and experimental gates |
| `measurements` | Versioned `hm08_canonical_v1` shared measurement record and fit operations (`torso_enclosing`, `torso_shell`, limb frames) |
| `recipe` | Versioned recipe schema, `$parameter` substitution, validation and built-in template lookup |
| `generator` | Recipe execution, component frames/transforms/mirrors, generated paths/surfaces/rivets, metadata and deterministic hashing |
| `export` | Deterministic GLB (metres, Y-up, +Z front), OBJ and structured JSON exports with embedded recipe/provenance/gates |

Recipes are versioned data (`crates/assetgen/templates/*.json`), not hardcoded
finished models. Geometry is a tagged primitive enum, so future construction
primitives can be added without invalidating existing recipes or replacing the
editor/API shape. The M1 primitives are `loft`, `shell`, `sweep`, `sphere` and
`box`, plus decoration operations `sweep`, `sphere`, `box` and
`surface_rivets`. Components can use explicit section rows or current-body fit
sources (`torso_enclosing`, `torso_shell`), `limb_frame` anatomical frames,
local transforms, anatomical joint/region anchors, material assignments, exact
X mirroring (`mirror` + `as_id`) and interface/layer/deformation metadata.
Profiles/boundary curves/components remain fully editable in Recipe JSON—the
M1 sliders are only generated conveniences for declared recipe parameters.

### Recipe schema v1

Each recipe carries `schema_version: 1`, stable `id`, `name`, `category`,
`revision`, `description`, `measurements` contract id, typed `parameters`,
`parameter_values`, `materials`, `components` and `metadata`. Parameters may
be `number`, `integer` or linear-RGB `color`; `$parameter` placeholders
substitute into materials/components/metadata and unknown overrides are
rejected. Components declare an `id`, `material`, `anchor`, optional `frame`,
optional `transform`, optional `mirror` (`axis: "x"`, `as_id`) and `geometry`.
Limits include at most 256 components, 4 MiB (`4,194,304` bytes) recipe/request
body and 400,000 preview triangles; invalid schema/values, unknown materials/parameters,
duplicate component IDs, unsupported mirror axes and malformed section rows are
rejected with structured errors.

### Measurements contract

`tools/character-studio/src/asset_generator.rs` evaluates the current canonical
neutral human female pack and extracts torso sections/sample points, head
sections, limb frames/rows, 66 joint positions/roles, topology hash and source
body hash into `hm08_canonical_v1`. The tests verify exact agreement with the
retained reference extraction for torso sections, 1,435 torso sample points
(set equality), head sections and joint roles; limbs/joints agree within
serialized rounding tolerances (≤0.11 mm; joints ≤0.011 mm). Template
generation from the freshly extracted current body reproduces reference counts
and bounds. MEC retains ownership of fitting, masking, binding, coverage,
layer/interoperability validation and production acceptance; this contract is
shared input, not a competing equipment architecture.

## Character Studio integration

- **Page:** `/asset-generator` (`tools/character-studio/web/asset_generator.{html,js,css}`)
  with navigation links from Character Studio, Animation Studio and Custom
  Models. It loads built-in templates, generates controls from recipe
  parameters, edits/imports/downloads Recipe JSON, generates previews locally
  with Three.js, shows component/validation/status/gate information and
  categorized validation diagnostics, imports complete JSON files through the
  Import JSON File button or drag-and-drop (and accepts re-importing exported
  JSON wrappers containing `recipe_text`), preserves the exact imported text
  for lossless download, keeps the previous successful preview and applied
  recipe when a new recipe fails validation, switches camera/front/side/back/
  3-4/fit, wireframe, clay and UV-checker views, manages the local experimental
  store, and exports GLB/OBJ/JSON. No AI controls or inference exist.
- **Preview/export frame:** recipes and measurements use millimetres, `+Y` up,
  `+Z` front, `+X` anatomical left; GLB/OBJ export metres with Y-up/+Z front.
  GLB embeds the versioned recipe, generator metadata, measurements, validation
  and `status: "experimental"` plus all pending gates.
- **Local store:** default `asset_generator` sibling of the animation store
  parent directory; override with `CHARACTER_STUDIO_ASSET_GENERATOR_DIR`.
  Saves validate/generate the recipe first and atomically write `<id>.json`
  plus `<id>.meta.json` with hashes/validation/gates. It never writes canonical
  parts or assets. Recipe IDs must be safe slugs; store operations reject
  symlinked store paths and oversized documents.
- **HTTP API (localhost Studio origin, versioned `/api/asset-generator/*`):**

| Endpoint | Purpose |
|---|---|
| `GET /api/asset-generator/catalog` | Generator/measurement metadata, 4 template summaries, limits, validation phases, experimental gates and endpoint list |
| `GET /api/asset-generator/schema` | Machine-readable JSON Schema (draft 2020-12) for recipe schema v1 with limits and supported alternatives |
| `POST /api/asset-generator/validate?preview=0\|1` | Validate raw recipe JSON (or wrapper) through all six phases; returns `ok`, category, structured diagnostics, input byte count/SHA-256, generation summary and optional preview; HTTP 200 validation result (exit/inspect `ok`) |
| `GET /api/asset-generator/templates/<id>` | Full built-in recipe document |
| `POST /api/asset-generator/generate` | Accept raw recipe JSON as the request body, or `{ "recipe_text": "..." }`, `{ "recipe": {...} }`, or `{ "template_id": ..., "parameter_values": {...} }`; return preview mesh JSON or HTTP 422 structured validation failure |
| `POST /api/asset-generator/export?format=glb\|obj\|json\|recipe` | Same request body; download GLB/OBJ/structured JSON (with exact `recipe_text` when raw input was supplied) or exact `format=recipe` recipe document |
| `GET /api/asset-generator/recipes` | List local experimental store recipes and store path |
| `POST /api/asset-generator/recipes` | Validate/generate and atomically save a recipe locally (raw recipe body or wrapper accepted) |
| `GET /api/asset-generator/recipes/<id>` | Load one saved recipe |
| `POST /api/asset-generator/recipes/delete` | Delete one saved recipe by `{ "id": ... }` |

Raw recipe JSON bodies are read as UTF-8 bytes without wrapper escaping, so
the `input_bytes`/`input_sha256` fields describe the exact submitted document.
Optional UTF-8 BOMs and CRLF formatting are accepted; pure recipe text is not
reformatted for validation, generation or `format=recipe` export.

Requests pass through the same localhost Studio server, JSON limits and POST
checks as existing Studio endpoints. Errors are structured
`{api_version, error: {code, message}}` responses. This is a deterministic
local API suitable for external agents; no model/AI service is called.

## Ingestion investigation and validation hardening (2026-12-22 follow-up)

The editor failures `Expected double-quoted property name in JSON at position
1270` and `Expected ',' or '}' after property value in JSON at position 1000`
are browser `JSON.parse` syntax messages, not geometry or server errors. The
investigation found no editor/transport truncation or mutation in the old path:
the textarea had no length limit, `applyRecipeJson` parsed its complete value,
`fetch` sent the full body, and the server read exactly `Content-Length` bytes.
A request above the old 512 KiB transport limit returned an explicit HTTP 413
rather than a syntax error. The malformed/truncated text already existed in the
pasted editor content (for example truncating the compact 32,198-byte recipe at
1,000 characters reproduces the line 1 column ~1000 failure); the old UI had no
file-import path and surfaced raw browser messages without context. The
follow-up removes clipboard dependence, raises lossless raw-body support to
4 MiB, preserves exact raw recipe text, and makes Rust the authoritative syntax
and schema validator.

- **Import paths:** Recipe JSON section has `Import JSON File` (hidden file
  input with button, no clipboard involved), and dropping a `.json` file on the
  workspace/recipe drop zone imports it. Drag/drop and file import show the
  active drop zone and load the complete file text; `normalizeImportedText`
  unwraps exported JSON wrappers via `recipe_text` without altering pure
  recipes. `Download recipe` and `GET ...?format=recipe` return the exact
  imported bytes; `export?format=json` includes `recipe_text` and its SHA-256
  for wrapper re-import.
- **Validation phases:** every ingestion runs the same native pipeline and
  returns a `category` plus per-diagnostic `category`:
  1. `json_syntax` — UTF-8/JSON parse errors with `line`, `column`, `offset`,
     offending `line_text`, multi-line `excerpt` with context/caret, and a
     truncation hint when input ends unexpectedly;
  2. `recipe_schema` — required/unknown properties, types, ranges, tagged
     primitive discriminators, material/component IDs and duplicates; each
     diagnostic includes `component`, `path`, `rejected_value` and
     `supported_alternatives`;
  3. `parameter_resolution` — missing/invalid defaults, unknown overrides,
     declared type/range checks, unknown `$parameter` paths and substitution
     errors;
  4. `anatomical_references` — measurement contract mismatch, unknown
     anchor/limb-frame joints, missing required joint names, degenerate limb
     frames; includes joint alternatives;
  5. `geometry_generation` — section ordering/counts, fit failures, unknown
     surface/path references and mesh builder errors, mapped to the component;
  6. `mesh_validation` — final diagnostic mesh failures (degenerate,
     non-manifold, non-finite, winding/normal issues) mapped to components.
  The pipeline stops at the first failing phase and never weakens the
  executor's existing geometry checks; unknown properties/values are rejected
  with actionable alternatives.
- **Preview preservation:** a failed import or `Apply JSON & generate` renders
  diagnostic cards in Validation & status, keeps the previous mesh, validation
  panel and `state.output` unchanged, leaves the last valid recipe applied
  (`state.recipe`/`recipeText`), and explicitly shows “Previous successfully
  generated preview retained.” The editor keeps the rejected raw text (for
  imports) so it can be corrected; a successful import replaces the preview
  atomically and clears stale diagnostics.
- **Headless/agent surfaces:** `GET /api/asset-generator/schema` (and
  `assetgen schema`) expose the machine-readable schema; `POST
  /api/asset-generator/validate` and the CLI output the same structured result.
  CLI usage from the repository/worktree:

  ```sh
  cargo run -p character-studio --bin assetgen -- schema --pretty
  cargo run -p character-studio --bin assetgen -- validate recipe.json --pretty
  cargo run -p character-studio --bin assetgen -- validate - --measurements crates/assetgen/tests/fixtures/hm08_measurements.json --pretty
  ```

  `assetgen validate` accepts a file or `-` stdin, defaults to current
  canonical-body extraction via `--asset-dir`/`CHARACTER_STUDIO_MPFB_DATA`
  (falling back to the retained reference fixture with a warning), supports
  `--measurements FILE`, `--preview`, and exits `0` valid / `1` invalid /
  `2` usage or IO error. JSON output includes `measurement_contract`,
  `measurement_source`, `input_bytes`, `input_sha256`, `category`, diagnostics,
  warnings and generation summary.
- **Lossless verification:** Rust tests and a headless Chromium run ingest
  exact recipe files of **1,024 / 10,240 / 102,400 / 256,000 / 1,048,576 bytes**
  and confirm byte-for-byte text length/equality plus SHA-256 (HTTP validation,
  file-input browser state, no diagnostics). Browser round-trip checks also
  verified the 32,198-byte `armor.steel_full_coverage.compact.json` recipe
  (51,552 triangles, 32,426 vertices, 55 meshes), odd-formatting/Unicode
  recipe round-trip import → generate → `Download recipe` exact bytes →
  `Export JSON` `recipe_text` → wrapper re-import, syntax line 54/truncated
  1,000-character diagnostics with preview retention, and schema error cards
  with component/path/rejected/alternatives plus preview retention. New
  screenshots: [`asset_generator_imported.png`](../art/preview/asset-generator/ui/asset_generator_imported.png),
  [`asset_generator_diagnostics.png`](../art/preview/asset-generator/ui/asset_generator_diagnostics.png).

## Validation and evidence

- **Rust tests:** `crates/assetgen/tests/m2.rs` adds M2 geometry (coons/rail panels, deformations), deterministic textures, rig contract/weights/GLB skinning, rest/IBM identity, isolated rigid/auxiliary deformation, M2 templates, direct LOD and full report validation. M1 tests remain below. `crates/assetgen/tests/generation.rs` covers schema resolution,
  golden counts/vertices/bounds, determinism (preview JSON, GLB bytes, OBJ
  bytes), parameter overrides, invalid recipes, GLB structure/extras/gates,
  generic primitive composition, mirror symmetry, diagnostics and normal/face
  winding agreement. `crates/assetgen/tests/validation.rs` covers the six
  validation categories, syntax line/excerpt/truncation diagnostics, schema
  component/path/rejected/alternatives, parameter/anatomical/geometry/mesh
  reporting, machine-readable schema and exact-size 1 KB–1 MB lossless
  ingestion. `tools/character-studio/tests/asset_generator.rs` covers
  current-body measurement parity, template generation, catalog shape, local
  recipe store round trip, raw HTTP validation/generation/export/re-import at
  all required sizes and categorized HTTP failures. Exact golden results with the canonical measurements:

| Template | Triangles | Vertices | Components/meshes | Notes |
|---|---:|---:|---:|---|
| `dress.kirtle` | 50,920 | 25,918 | 3 | Bounds within 0.5 mm of reference |
| `dress.dark_elf` | 79,588 | 41,104 | 5 | Bounds within 0.5 mm of reference |
| `armor.steel` | 122,236 | 70,205 | 13 output components (8 source + mirrors) | Component/bounds within 1.0 mm of reference |
| `armor.gothic` | 137,276 | 78,737 | 13 output components (8 source + mirrors) | Component/bounds within 1.0 mm of reference |

  All four validate with zero degenerates/non-manifold edges in tests;
  generated outputs report `status: "experimental"` and false/pending gates.
- **Visual parity:** 16 matched comparison triplets are in
  `art/preview/asset-generator/parity/` with
  [`contact_sheet.png`](../art/preview/asset-generator/parity/contact_sheet.png)
  and [`parity_metrics.json`](../art/preview/asset-generator/parity/parity_metrics.json).
  Each triplet shows the retained Prisma reference render, the retained Prisma
  reference GLB rendered in a matched Blender/Cycles setup, and the Rust
  Asset Generator GLB rendered with identical camera, lights and materials.
  Across all 16 cases, matched-render mean absolute pixel difference is
  ≤0.916/255 (min PSNR 29.66 dB; silhouette IoU at background threshold 12 is
  ≥0.9848, at threshold 2 ≥0.993). The dresses/clay comparisons are nearly
  exact (IoU 1.0, PSNR 70–79 dB); armor material cases differ slightly because
  retained Prisma UV exports carry inward winding on sphere trims while the Rust
  generator intentionally fixes outward winding (gold rivets vs dark under
  matched Blender lighting) and minor tessellation/anti-aliasing differences.
  Visually inspect the retained reference panels and the contact sheet; numbers
  do not replace owner artistic acceptance.
- **Studio/browser smoke:** headless Chromium on a local Character Studio
  instance verified initial `dress.kirtle` generation, all four templates,
  parameter override, JSON apply, store save/list/delete, GLB/JSON download
  verification, camera/view toggles and zero console/page errors; follow-up
  import/drag-drop, lossless sizes, diagnostics, preview retention and
  export/re-import checks passed as well. Screenshots:
  [`asset_generator.png`](../art/preview/asset-generator/ui/asset_generator.png),
  [`asset_generator_imported.png`](../art/preview/asset-generator/ui/asset_generator_imported.png),
  [`asset_generator_diagnostics.png`](../art/preview/asset-generator/ui/asset_generator_diagnostics.png).
- **Repository gates (2026-12-22, worktree branch):** `cargo fmt --all --
  --check` passed; `cargo clippy --workspace --all-targets -- -D warnings`
  passed; `cargo test --workspace` passed **355 passed / 0 failed / 2 ignored**
  (including 16 `las-assetgen` tests and 4 Character Studio asset-generator
  tests, adding validation-phase, exact-size ingestion and HTTP lossless
  round-trip coverage); `data/zones/grey_hall.ron` and all 8 `data/zones/*.ron` files
  validated OK. Ignored Character Studio fixture assets missing from the clean
  worktree were restored non-destructively with `scripts/restore_assets.py
  --apply` (233 files + 12,871 preserved-tree files, 0 hash mismatches); they
  remain untracked and were not committed. No primary checkout, running Studio
  PID 2976145, Prisma lab or untracked primary `art/lab` work was modified.

## Dark Elf Fighter demonstration (2026-12-22, integrated into `main`; owner review stop gate)

Owner-directed small playable demonstration originally developed on historical
worktree `/run/media/zach/Games/lantern-and-steel-dark-elf-fighter` / branch
`wip/dark-elf-fighter` from M2 checkpoint `e35606f`, merging current `main`
`a53de75`, then fast-forwarded into `main` at `cfca6cb` during the 2026-12-22
consolidation (D51; worktree/branch/cache retired, tag
`checkpoint-dark-elf-fighter-2026-12-22` preserved). Not deployed; no live
server/canonical anatomy/LAS66/Prisma changes; the consolidated Studio serves
`/fighter` from the primary checkout. One canonical `dark_elf_male`
body + existing `harvested_gemini_bob` hair, fitted to the **actual selected
state** (not the neutral female fixture): body hash differs from neutral;
report records joint max delta 137.88 mm, limb 56.6 mm
and torso max delta 103.7 mm. All new equipment is editable JSON under
`crates/assetgen/recipes/fighter/` (`fighter.underlayer.json`,
`fighter.cuirass.json`, `fighter.bracers.json`, `fighter.trousers.json`,
`fighter.boots.json`, `fighter.arming_sword.json`,
`dark_elf_fighter.assembly.json`) and generated by the native Rust Asset
Generator; no Blender/manual meshes, hardcoded equipment geometry, image-to-3D
or old imported `watch_*` equipment were used for the outfit.

- **Reusable Asset Generator extensions added for the fit pipeline:** measured `LimbRow.center_x`
  + robust-enclosing `limb_shell` fit op (negative/top and heel/toe ranges;
  adjacent shin/foot/thigh roles at joints) and all-skin torso sample set for
  `torso_enclosing`; measured `FrameSpec::origin_socket`;
  `EquipmentRigSpec.attachment_sockets`; material `dye_channel` (0..2) with
  `apply_dye_palette` and GLB base-colour dyeing; optional x-bounded
  `flexible_weighted` deform regions; public mesh–mesh
  `count_triangle_intersections`; degenerate loft-cap UV fix. Legacy neutral
  `extract_measurements` output/fixture compatibility is preserved; selected
  states use `extract_measurements_for_state`.
- **Character Studio integration:** `fighter.rs` assembly/GLB/report/preview
  pipeline, state-aware measurement extraction and extra skinned
  mesh/material/socket GLB export support; headless `fighter` CLI; reusable
  existing sword-contract finger grip pose applied across clips; new
  `/fighter` Studio page with orbit/zoom/pan, 4-clip playback (neutral idle,
  Mixamo walking in-place, authored sword guard, authored sword attack through
  Animation Studio composition/IK/contact), clay/wireframe, tracked
  shoulder/elbow/hip/knee/boot/grip/clipping close-ups, 3 live dye channels
  (no geometry regeneration) and baked export. APIs:
  `GET /api/fighter/assembly|preview|export` (optional `dye0..2` linear RGB
  query; export returns derived GLB). Navigation links added to Studio,
  Animation Studio, Asset Generator and Custom Models.
- **Derived output (`art/preview/dark-elf-fighter/dark_elf_fighter_animated.glb`, 4,823,404 bytes):**
  49,912 total submitted triangles; 49,220 worn character (body 27,596, hair
  9,000, armor 7,824, clothing 4,800) + sword 692; equipment 13,316 generated
  from recipes (reduced from 28,144 by recipe tessellation only). The
  provisional 7,500 worn target is **not met** and reported honestly because
  canonical body+hair alone are 36,596 triangles; no destructive body
  reduction or body replacement was performed. GLB validation `ok`: 109
  nodes, 32 meshes (30 generated equipment meshes), 21 materials, 49 images,
  66 skin joints, 4 animations; `socket_grip.R` parented to
  `mixamorig:RightHand`; recipe validation warnings none. Max animated
  grip-socket error 5.67e-13 mm; recipe check matches measured socket origin.
  Selected-state socket is recipe-declared and all equipment uses only
  canonical LAS66 joints (no auxiliary equipment bones needed).
- **Clearance/visual evidence:** rest raw BVH body/equipment pairs 459:
  underlayer 0, cuirass 0, bracers 0, trousers 0; boots 116 are hidden internal
  foot/shaft ankle overlap inside opaque boot shafts; sword 343 are expected
  closed-hand grip contact. Sampled animated raw pairs are reported in
  `body_clearance.pose_samples` (walk 941, guard 641, attack 0.30/0.50/0.67 =
  959/868/801) with known-limitation notes; rendered walk/guard/attack frames
  and close-ups show no severe visible clipping. Evidence:
  [`art/preview/dark-elf-fighter/README.md`](../art/preview/dark-elf-fighter/README.md),
  `fighter_report.json`, `measurements_dark_elf.json`, `fighter_state.json`,
  `renders/` (turnaround, close-ups, animation sheets), `studio/` (textured tall
  panel with stats, walk/guard/attack, clay, wireframe, live dye recolor,
  tracked close-ups), `studio_interaction_smoke.json` (headless Chromium CDP:
  playback advances, play/pause, orbit/zoom, live dye updates material/export
  href with no mesh rebuild, clay/wire, tracked grip close-up error 0), and
  `native3d/` (existing release client loaded the GLB in Grey Hall via
  `--native-3d` with walk/guard/attack screenshots and logs: 109 nodes, 32
  meshes, 1 skin, 21 materials, 4 animations, 35 skinned entities, 49,912
  triangles, 60 fps at 960×720; temporary asset copy removed afterwards).
- **Validation gates at the original checkpoint:** `cargo fmt --all -- --check` pass;
  strict workspace Clippy (`--workspace --all-targets -- -D warnings`) pass;
  `cargo test --workspace` **366 passed / 0 failed / 2 ignored** (includes new
  `fighter_fit_ops_sockets_and_dye_channels_generate` in `las-assetgen` and 2
  new `tools/character-studio/tests/fighter.rs` pipeline/HTTP tests); all 9
  `data/zones/*.ron` validate `ok`. Previous M1/M2 branches, tags, checkpoints
  and primary checkout untouched. Worktree/build-cache/evidence status is
  recorded in [development hygiene](development-hygiene.md).
- **Stop gate:** this is one demonstration, not a finalized class, Blackguard,
  progression system or production asset; owner visual review of Studio views,
  renders, native-3D captures and report is required before any polish,
  promotion or follow-up authorization.

## Surface-conforming construction and body-clearance fitting (2026-12-22 follow-up)

Owner-directed focused engineering improvement on `main` (D51): the original
hand-authored shoulder straps of the owner's dark-elf linen tunic sank into the
evaluated body because a measurement-derived `rail_panel` cannot follow the
actual curved shoulder surface. The fix is surface-aware construction plus an
optional fitting/validation pass, **not** more measurement fields.

### Optional evaluated body surface context

Asset Generator generation/validation now accepts an optional
`BodySurfaceContext` (`las_assetgen::body_surface`, schema version 1):

- evaluated unposed canonical body positions and outward normals in the
  Asset Generator mm construction frame;
- visible evaluated skin-surface triangles;
- canonical LAS66 joint names and per-vertex top-4 normalized body skin weights;
- evaluated helper/surface landmarks in mm;
- asset pack, topology hash and body hash for reproducibility.

Existing measurement-only recipes and `generate(recipe, measurements)` remain
unchanged. `generate_with_body` / `validate_recipe_with_output_with_body`
accept the optional context. Equipment Studio passes the selected evaluated
character's body; the standalone Asset Generator API and headless `assetgen`
CLI use the canonical neutral hm08 evaluated body context (or `--preset` with
CLI). Surface-aware operations or explicit fitting modes fail with an explicit
`evaluated_body surface context` diagnostic when no context is supplied.
`BodySurfaceContext` metadata is recorded in recipe output metadata, component
reports, Equipment Studio reports and anatomical export
(`authoritative_runtime.evaluated_body_surface_context`).

### `surface_conforming_strip`

New geometry type `surface_conforming_strip`:

```json
{
  "type": "surface_conforming_strip",
  "target": "evaluated_body",
  "landmarks": ["left_upper_bust", "left_shoulder_top", "left_upper_back"],
  "width_mm": 28,
  "clearance_mm": 3.0,
  "thickness_mm": 1.5,
  "columns": 9,
  "rows": 48,
  "inherit_skin_weights": true
}
```

Semantics:

- `landmarks` is an ordered route across the evaluated skin surface. Supported
  semantic anchors are `left_upper_bust`/`right_upper_bust`,
  `left_shoulder_top`/`right_shoulder_top`,
  `left_upper_back`/`right_upper_back` (and `*_L`/`*_R` aliases), plus any
  canonical helper landmark supplied by the body context (`shoulder_L`,
  `clavicle_L`, `spine_3`, `wrist_L`, etc.). Anchors resolve to the nearest
  evaluated skin surface point.
- The generator finds a surface path over the skin mesh graph (Dijkstra),
  smooths/resamples it as a surface-projected polyline, samples rows along the
  route, projects each width column onto the evaluated skin surface and builds
  a two-layer strip: outer surface at `clearance_mm + thickness_mm`, inner
  skin-facing surface at `clearance_mm`, closed rim when thickness > 0, with
  outward/high-quality normals and UVs.
- `inherit_skin_weights: true` interpolates body skin weights from the
  underlying evaluated skin triangle (barycentric, top-4 normalized, canonical
  LAS66 names). Use `rig.mode: "inherited_body_weights"` or omit `rig` so the
  generator selects inherited weights automatically. The rig contract remains
  `las_equipment_rig_v1` with 66 canonical joints; isolated deformation
  validation runs as for all recipes.
- Surface strips are constructed in body space; they currently require
  identity transform, no frame and no same-component decorations. General
  `surface_conforming_patch`/panels and larger fitted garments are future work.

The three construction methods coexist per recipe component:
**surface-conforming** strips (fitted straps/trims and future patches),
**independently shaped** loft/shell/coons/rail_panel geometry (skirts, loose
sleeves, cloaks) and **rigid anatomical shells** (breastplates, bracers etc.).
Slots/layers do not assert compatibility.

### Per-component fitting and validation

Each component may declare optional fitting settings:

```json
"fitting": {
  "mode": "conform_clearance",
  "clearance_mm": 3.0,
  "max_iterations": 4,
  "smoothing_iterations": 2
}
```

- `off`: no fitting pass.
- `detect`: queries the evaluated body surface and reports clearance/body
  triangle-intersection counts without moving geometry or rejecting.
- `conform_clearance`: projects only vertices closer than `clearance_mm` to the
  nearest body surface along the radial outward direction, applies constrained
  smoothing with clearance re-projection, recomputes normals, then reruns body
  triangle-intersection and minimum-clearance checks. **Unresolved body
  intersections or below-clearance vertices reject generation** for
  `surface_conforming_strip` and `conform_clearance` components. Omitted
  `fitting` on a strip implicitly enforces `conform_clearance` using the
  strip's clearance.
- Per-component fitting reports (before/after body intersection pairs,
  vertices below clearance before/after, min signed clearance, moved vertices,
  max correction, iterations, smoothing, rejected flag) are emitted in
  `ComponentInfo.fitting` and mirrored into output metadata/Equipment Studio
  validation/report JSON. Loose/rigid components are unaffected unless they
  explicitly opt in.
- Fitting is geometry/clearance validation, not animation/cloth simulation;
  animation-related clipping remains a separate validation gate.

### Demonstration success case: dark elf linen tunic

The owner's active `clothing.dark_elf.linen_bodice` recipe was captured before
restart and retained as
`tools/character-studio/assets/equipment_studio/fixtures/dark_elf_linen_tunic.json`
(revision 3): the existing bodice shell is preserved and the two hand-authored
`rail_panel` shoulder straps are replaced by two `surface_conforming_strip`
components (`left_*`/`right_*` routes, width 28 mm, clearance 3 mm, thickness
1.5 mm, columns 9, rows 48, inherited LAS66 weights; 1,724 triangles per
strap, 12,408 total with the 8,960-triangle bodice). On the owner
`dark_elf_female` config:

- body context hash matches the selected evaluated body
  (`03ac7afdcec59033...`);
- strap route resolves `upper_bust -> shoulder_top -> upper_back` over the
  evaluated skin (route length ~446.3 mm per side);
- fitting reports move 651 vertices per strap (max correction ~0.100 mm) to
  raise minimum clearance from ~2.900 mm to 3.0 mm, with 0 body/equipment
  triangle intersection pairs after fitting;
- rest raw body/equipment intersections are **0** for bodice and both straps
  (skin-surface rest check 0; Studio full-body render rest pairs 0);
- inherited weights include shoulder/spine/clavicle influences, normalized
  max-4; isolated LAS66 deformation validation passes;
- walking in the Studio keeps the straps on the shoulders (no skin sinking);
  raw animation-sample BVH intersections are reported honestly with
  per-component breakdown: neutral idle 0, walk @0.233 s 74 all on the
  unchanged bodice shell and **0 on both surface-conforming straps**, guard 74
  all bodice, sword attack @0.40 s 163 (bodice 132, right strap 31). The
  existing bodice shell was left unchanged; animation-clip compatibility
  remains a separate validation gate and owner visual review is required.
- Tests: `crates/assetgen/tests/surface_conforming.rs` (synthetic evaluated
  sphere body context: strip clearance/weights/missing-context/fitting
  detect/reject/schema) and `tools/character-studio/tests/surface_tunic.rs`
  (owner selected body: tunic rest zero intersections, fitting reports,
  inherited weights, fitting modes/rejection).

## Equipment Studio authoring front end (2026-12-22, integrated into `main`; owner review stop gate)

Owner-directed progressive character-equipment authoring tool on the existing
consolidated Character Studio, developed directly on `main` under D51. It adds
`/equipment-studio`, `tools/character-studio/src/equipment_studio.rs`, API
routes under `/api/equipment-studio/*`, UI `web/equipment_studio.{html,js,css}`,
and bundled owner config / plain engineering fixtures under
`tools/character-studio/assets/equipment_studio/`. No new branch/worktree,
separate Studio process, canonical body/rig/part edit, new humanoid generator,
animation system, cloth system or VPS deployment was introduced.

- **Character import/anatomy:** imports the owner
  `dark_elf_female.json` config through the existing Character Studio loader
  and canonical hm08/LAS66; preserves macro/detail/skin/eye/rig config and exact
  raw config text; ignores optional `parts` initially; evaluates unposed
  anatomy for fit. Versioned anatomical JSON v1 (`las.equipment_studio.anatomy`)
  exports coordinate conversions, config/body/topology/rig hashes, body
  dimensions, torso sections/landmarks (shoulders/bust/underbust/waist/abdomen/
  hips), neck/head/ear estimates, upper arm/forearm/wrist/hand/finger
  landmarks/chains, thigh/shin/knee/ankle/foot/sole contours/toe landmarks,
  66 fitted joint frames, sockets, canonical helper surface landmarks and
  sampled torso/head/limb rings. Schema/docs:
  [`docs/equipment-studio-anatomy-v1.md`](equipment-studio-anatomy-v1.md),
  `tools/character-studio/assets/equipment_studio/anatomical_schema_v1.json`;
  example export `anatomical_export.example.json`.
- **Independent recipes/assembly:** each piece (slot key) keeps exact recipe
  text/SHA-256/revision, layer/attachment/rigging metadata, equipped/hidden
  state and material overrides. Apply validates through the Asset Generator
  six-phase validator and regenerates **only that piece**; failed generation
  preserves the previous piece/assembly. Equip/hide/material-override state
  changes do not regenerate geometry. Versioned outfit assembly
  (`las.equipment_studio.outfit_assembly`) embeds exact config/recipe text and
  is saved/loaded atomically; failed import/load preserves the prior session.
  Slots/geometry components/layers are distinguished; measured outer bounds/
  layer info are exposed and slot assignment explicitly does not establish
  compatibility.
- **Rigging/animation/mask:** reuses `las_equipment_rig_v1`, selected evaluated
  LAS66 rig and existing idle/walk/guard/attack clips; rigid/flexible modes
  preview directly, auxiliary chains are conservatively remapped to canonical
  parents and reported as unsupported deformation. Full body preserved;
  conservative body mask is a reversible preview-only toggle derived from
  recognized opaque `torso_enclosing`/`limb_shell` coverage regions and never
  edits the canonical body/GLB.
- **UI/API/artifacts:** `/equipment-studio` provides character config
  import, anatomical export links, orbit/zoom/pan, front/side/rear/3-4 views,
  piece selection, recipe JSON import/drop/edit/validate/regenerate,
  equip/unequip/hide/remove, independent material/dye controls, clip playback,
  clay/textured/wireframe, body-mask toggle, bone/pivot/attachment/clipping
  diagnostics, selected close-up, assembly save/load, report/GLB export and
  authoring bundle ZIP download. APIs: `/api/equipment-studio/{index,preview,
  character/import,anatomy,anatomy/schema,pieces/apply,pieces/state,
  pieces/remove,assembly,assembly/save,assembly/load,assemblies,assemblies/<id>,
  report,export,bundle}`. Minimal demonstration uses plain fitted tunic and
  bracers fixtures on `dark_elf_female`; **no complete outfit or artistic
  acceptance** is attempted. Offline authoring bundle contains exact character
  config, evaluated state, anatomical export/schema/docs, current Asset
  Generator schema, outfit assembly, selected exact recipes, machine-readable
  fit/validation/clipping/rig/GLB report, docs and manifest.
- **Evidence/gates:** `tools/character-studio/tests/equipment_studio.rs`
  backend + HTTP tests; browser CDP smoke under `art/preview/equipment-studio/`;
  full workspace validation recorded in [development hygiene](development-hygiene.md).
  **Stop gate:** owner review of the tooling, plain demonstration, anatomical
  export/bundle usability, diagnostics and limitations; no deploy, canonical
  promotion, artistic sign-off or full outfit work authorized.

## Environment prop collection — ENV-PROP-01 (experimental, 2026-12-22)

Fifty distinct, independently editable procedural JSON recipes for a prosperous
medieval dark-elf Gothic city live under
`crates/assetgen/recipes/environment/<folder>/<NN>_<slug>.json` with
`manifest.json` (5 batches of 10: A lighting/civic, B architecture/street
furniture, C furniture/interior, D commerce/industry/agriculture, E religious/
scholarly/civic). Recipes are authoritative, `schema_version: 1`, stable ids,
4–6 meaningful parameters each, authored deterministically by
`art/tools/build_environment_props.py` using only existing geometry/material
ops (no vertex arrays, image-to-3D, external models or kernel expansion).
Static props omit humanoid rig/equipment/body/frame/fitting usage; units are
recipe mm / Y-up / +Z front and GLB metres, with floor base `y = 0`,
wall-mounted mounting plane `z = 0` extending `+Z`, and hanging suspension top
`y = 0`. Emissive lantern/ember/flame materials are visual only and create no
gameplay lighting.

- **Evidence:** `art/preview/asset-generator/environment/` holds
  `catalog.json`, `metrics.json`, 50 GLBs in `exports/` (+ 4 optional derived
  `.lod50` samples), 50 validate + 50 report JSONs and summary/parameter-edit/
  palette/LOD reports in `reports/`, 124 neutral/lantern/detail renders in
  `renders/`, and 16 labeled contact sheets in `sheets/` (5 categories × 2
  lighting modes, all-50 overviews, detailed and close-up sheets). See the
  evidence [README](../art/preview/asset-generator/environment/README.md).
- **Validation:** 50/50 schedule/GLB validation ok, deterministic re-export,
  placement conventions, and 100 parameter-edit checks (one geometry + one
  colour/glow per asset) with 0 failures; 77,070 total triangles (276–3,568);
  tiers 4 small / 22 ordinary / 21 ornate / 3 showcase (26 bed, 42 censer, 47
  hourglass, each justified in [environment props](environment-props.md));
  GLBs total 11.5 MB. Reproducible through
  `art/tools/build_environment_evidence.py` and
  `art/tools/render_environment_evidence.py`.
- **Studio:** catalog responses include a data-driven `environment_props` list
  of 50 summaries plus a generic `collections` list read through the embedded
  `crates/assetgen/recipes/collections.json` registry (updated by the generic
  pipeline); `GET /api/asset-generator/environment-props/<id>` and
  `GET /api/asset-generator/collections/<slug>/recipes/<id>` return one
  allow-listed recipe (no path joins); `/asset-generator` adds a select +
  **Load environment prop** button that ingests the recipe into the existing
  editor/preview/export path. Built-in `templates` stays at 6 (tests assert
  both). No new built-in template or character workflow was added.
- **Generic pipeline:** `art/tools/collection_pipeline.py` driven by
  `collections/environment_props.json` generalizes this production machinery
  (incremental hash caching, resumable state, structured failure reports,
  `--only` single-asset reruns, docs table regeneration); the original
  `build_environment_evidence.py` and `render_environment_evidence.py` are
  thin wrappers preserving their flags. See
  [collection pipeline](collection-pipeline.md).
- **Status:** experimental pending owner visual acceptance; no production-zone
  placement, blockers/lighting, deploy, live-server restart or runtime
  promotion. **Stop gate:** owner review of contact sheets, catalog/metrics,
  validation/parameter reports, limitations and Studio selector/load. Full
  details, per-asset table, palette, limitations/unsuccessful experiments and
  reproduction commands: [Environment props](environment-props.md).

## Textured low-triangle props — PROP-KIT-01 (experimental, 2026-12-24)

Seventeen textured medieval props live in `crates/assetgen/recipes/medieval_props/`.
They are ordinary schema v1 recipes: edit the JSON, or pick one from the second
group of the Studio prop selector
(`GET /api/asset-generator/collections/medieval_props/recipes/<id>`). Each
exposes `size`, `wear`, `seed` and most expose colours. To add one, write the
recipe file and an entry in `recipes/collections.json`; a test checks that the
two agree. The six built-in templates are unchanged.

| Recipe | Triangles | Texture sets (128 px) | PNG KiB | GLB KiB |
|---|---:|---:|---:|---:|
| `prop.crate` | 236 | 2 | 56 | 100 |
| `prop.barrel` | 280 | 2 | 77 | 103 |
| `prop.torch` | 131 | 3 | 106 | 133 |
| `prop.lantern` | 160 | 2 | 74 | 100 |
| `prop.chest` | 228 | 2 | 67 | 103 |
| `prop.table` | 168 | 2 | 57 | 88 |
| `prop.stool` | 120 | 2 | 64 | 85 |
| `prop.round_shield` | 254 | 3 | 101 | 127 |
| `prop.heater_shield` | 288 | 3 | 128 | 156 |
| `prop.arming_sword` | 176 | 3 | 136 | 159 |
| `prop.bearded_axe` | 112 | 3 | 142 | 161 |
| `prop.flanged_mace` | 272 | 3 | 138 | 176 |
| `prop.spear` | 110 | 3 | 112 | 135 |
| `prop.bucket` | 204 | 3 | 136 | 159 |
| `prop.signpost` | 115 | 3 | 116 | 139 |
| `prop.stone_well` | 206 | 4 | 175 | 210 |
| `prop.grain_sack` | 162 | 2 | 98 | 115 |

Triangles are GLB index counts. A texture set is three 128 px RGB PNGs: base
colour, normal, and occlusion/roughness/metallic packed together.

### Recipe fields for props

All fields are optional; recipes that omit them keep their previous geometry
and UVs.

| Field | Purpose |
|---|---|
| `geometry.type: "lathe"` | `profile` of `[radius, y]` (outside upward, inside back down), `sides`, `start_deg`, `squash` (X/Z), `pos`, `rot` |
| `geometry.type: "extrude"` | XY `outline`, Z `depth`, per-point `taper` (0 = sharp edge), `pos`, `rot` |
| `geometry.type: "chamfer_box"` | `size`, `chamfer`, `pos`, `rot`; 44 triangles |
| component `crease_angle_deg` | edges sharper than this shade hard (new primitives default to 50) |
| component `uv` | `projection` (`auto`, `box`, `cylinder`, `fit`), `axis` for the grain, `offset` in tiles, `quarter_turn` |
| `texture_sets.*.tile_mm` | physical size of one tile `[along grain, across]`; bakes UVs at constant density even after scaling; excludes `repeat` |
| `texture_sets.*.cells`, `wear`, `motif` | boards/blocks/strands per tile; 0–1 weathering; `plain`, `pale`, `quarterly`, `bend`, `chevron`, `cross` for painted wood |
| `budget` | `max_triangles`, `max_texture_size`, `max_texture_bytes`; generation fails when exceeded |

Seamless patterns: `wood_grain`, `wood_planks`, `painted_wood`, `forged_metal`,
`brushed_metal`, `rusted_metal`, `worn_leather`, `cloth_weave`, `rough_stone`,
`stone_blocks`, `rope_twist`, `leaded_glass`. Grain runs along U; use
`quarter_turn` to course `stone_blocks` around a lathe. `$parameters` work
inside `texture_sets`. `metadata.prop_report` records triangles, texture bytes
and texel density when a recipe uses `budget` or `tile_mm`.

### Texture fixes that affect older recipes

- Generated normal maps had an inverted green channel for glTF, so relief lit
  upside down. Normal PNGs and their hashes change for older textured recipes;
  their other exported data does not.
- The Studio preview redraws after textures decode, matches GLB image
  orientation, applies occlusion and emission maps, and has a small neutral
  environment so metal is not black.
- LOD derivation no longer raises a count authored below its minimum.

### Generation time

Texture sets are generated on one thread each. On the 32-thread development PC
(shared with other work), a kit prop generates in about 14 ms, down from 29 ms
when sets ran in sequence. PNG encoding is the largest cost; the fastest
compression setting would halve it again but grows GLBs by 17%. Measure with
`cargo run --release -p las-assetgen --example prop_timing`. The server also caches the
neutral-body context it used to rebuild on every request; a full generate request
now averages about 50 ms instead of 105 ms.

Limits: the older patterns (`weave`, `leather`, `steel`, …) are not seamless;
OBJ export carries no materials or textures. Owner visual review and in-engine
checks are pending.

## Gates, owner review and retirement

Generated assets are deliberately marked experimental with gates reporting
`fit_validated`, `binding_validated`, `animation_validated`,
`optimization_validated`, `owner_visual_acceptance` false. The next action is
**owner visual review** of the comparison contact sheet, individual parity
triplets, UI screenshot and tests. Promotion, MEC fitting/binding/masking,
animation, optimization/LOD, runtime integration and Milestone 2 equipping
require explicit owner acceptance and separate authorization.

Worktree/build-cache/evidence status is recorded in
[development hygiene](development-hygiene.md). All historical Asset Generator
branches/worktrees were integrated into `main` and retired on 2026-12-22 under
D51; their tips are preserved by verified tags and their duplicate cache
buckets were removed. Future work occurs directly on `main` in the primary
checkout. Reference images and parity contact sheets are tracked evidence
(force-added despite the generic image ignore rule); generated test exports are
not tracked.
