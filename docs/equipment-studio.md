# Equipment Studio

**D54 update:** [procedural tailoring](procedural-tailoring.md) describes the
JSON format, fitted torso layers, full clip sweep and **7,500 triangle**
budgeted derivative. A new session opens in fitted linen, sleeves, trousers,
boots, bracers, cuirass and pauldrons. Garment and armor buttons equip at once.

**Status:** implemented on `main` (D51 single-checkout policy); experimental
authoring tooling, **not** artistic acceptance or production promotion. Owner
review is the next gate.

Equipment Studio (`/equipment-studio`) lets the owner progressively dress a
selected Character Studio character with independently editable Asset
Generator JSON recipes. It imports a Character Studio config, evaluates the
character's unposed anatomy, exports a versioned anatomical JSON reference,
renders a full-body orbit/zoom/pan viewer with animation playback and
diagnostics, edits/regenerates/replaces/hides/removes individual equipment
pieces, saves/restores a versioned outfit assembly, exports a derived GLB and
downloads an offline authoring bundle for external authoring (for example
ChatGPT).

The bundled demonstration uses the owner's `dark_elf_female.json` config
(byte-identical copy at
`tools/character-studio/assets/equipment_studio/owner_dark_elf_female.json`,
SHA-256 `e8a20eb9d3cfd525ed81a70e769b27a19780d9e9533642b9258c9af45fd294b5`)
and opens in a fitted light outfit built from the `tailored_*` and `fitted_*`
fixtures under `tools/character-studio/assets/equipment_studio/fixtures/`. Its
budgeted export is 7,500 triangles by GLB index count. The earlier dark elf linen
tunic, plain tunic and plain bracers stay available as **Load** buttons. They are
not refitted to layers, and the page warns when one cuts through another piece.

## Launch and URL

From the single primary checkout (`/run/media/zach/Games/lantern-and-steel`):

```sh
# Save unsaved work and stop any existing cached Studio before rebuilding.
scripts/cargo-cache.sh linux-x86_64-release build --release -p character-studio
scripts/launch-studio.sh 127.0.0.1:8787
```

Then open **http://127.0.0.1:8787/equipment-studio**. The same consolidated
Studio server serves `/`, `/animation-studio`, `/asset-generator`, `/fighter`
and `/equipment-studio` on loopback only. No VPS/live deployment is involved.

## Character import and evaluation

`POST /api/equipment-studio/character/import` accepts raw Character Studio
config JSON (or a `{ "config": ..., "config_text": ..., "source_label": ... }`
wrapper). The existing Character Studio loader validates the canonical
asset-pack/topology identity and rig config with
`CharacterState::validate_identity` / `Rig::parse_state`.

- The imported config text is preserved **byte-for-byte** for anatomy
  identity, assembly save/load and the authoring bundle.
- Optional `parts` (hair/other parts) are initially ignored for fitting and
  rendering; their ids are recorded under `ignored_parts`.
- Anatomical parameters, `detail`, `materials` (skin/eye colour/look) and rig
  config are preserved. The rig config is validated and recorded; it is not
  applied to the anatomical fitting evaluation. Anatomy/fitting uses the
  selected character state evaluated **unposed** without parts; poses and
  animations are applied afterward in the viewer.
- Fitting/anatomy uses the selected body through the existing
  `extract_measurements_for_state` and fitted LAS66 rig; no new humanoid
  generator or canonical body/rig edit is introduced.
- Import is atomic: if validation/evaluation fails or any existing piece fails
  to refit, the previous successful character + assembly is preserved and the
  API returns `422`.

## Anatomical export

`GET /api/equipment-studio/anatomy` returns the versioned anatomical JSON v1
for the current character; `?download=1` sets an attachment header.
`GET /api/equipment-studio/anatomy/schema` returns the machine-readable schema
summary. The full schema reference is
[`docs/equipment-studio-anatomy-v1.md`](equipment-studio-anatomy-v1.md).
A tracked example export is at
`tools/character-studio/assets/equipment_studio/anatomical_export.example.json`
(schema at `tools/character-studio/assets/equipment_studio/anatomical_schema_v1.json`).

The export includes `authoritative_runtime.evaluated_body_surface_context`
(summary/hash of the live evaluated skin surface used by surface-conforming
construction/fitting) alongside: identity/config/body/topology/rig hashes; coordinate
conventions and conversions; evaluated body dimensions; torso sections and
named shoulders/bust/underbust/waist/abdomen/hips landmarks with sampled rings;
neck/head/ear landmarks and preserved elf-ear detail; upper arm/forearm and
wrist/hand/finger landmarks + joint chains; thigh/shin/ankle/foot/sole contours
and toe/foot landmark helpers; all 66 fitted joint positions, roles,
orientations, axes and bind matrices; nondeforming rig sockets; canonical
hm08 helper surface landmarks; sampled torso/head/limb rings and torso sample
points; and an embedded measurement contract. The evaluated body mesh in
Character Studio remains authoritative for live collision/fit diagnostics.

## Equipment recipe editing and independent regeneration

Each equipment piece is an entry in an ordered slot map with its own exact
recipe text, SHA-256, recipe revision, equipped/hidden state, layer label,
attachment/rigging metadata and per-material overrides. Recipes are
authoritative Asset Generator JSON (schema v1); derived geometry/GLB are
generated from them.

The UI supports:

- Selecting a piece; editing its recipe JSON directly; importing/dropping a
  recipe JSON file over the editor; formatting; downloading the exact recipe.
- Loading the plain tunic/bracers fixtures into the editor as minimal
  demonstrations.
- **Apply & regenerate piece** — validates through the six-phase Asset
  Generator validator and regenerates that piece and any dependent fitted
  outer torso layers with the selected
  character's measurements. On failure the previous successful piece and the
  rest of the outfit remain unchanged.
- Equip/unequip, hide/show and remove selected piece; replace a slot by
  editing/applying it.
- Independent per-piece material controls (colour, metallic, roughness) that
  do not regenerate geometry; overrides are stored in the assembly and
  honoured in preview/GLB. Resetting clears the piece's overrides.

### Surface-conforming recipes and fitting

Equipment Studio passes the selected character's evaluated body-surface
context (`positions/normals/skin triangles/LAS66 weights/landmarks`, body
hash) into Asset Generator validation/generation for every piece. The
`surface_conforming_strip` operation constructs geometry directly on that
evaluated skin surface (geodesic surface route between named landmarks,
surface-projected width, outward clearance/thickness, inherited body weights).
Per-component `fitting` (`detect` or `conform_clearance`) reports
before/after body intersections and minimum clearance; unresolved body
intersections or below-clearance vertices reject piece generation and preserve
the previous successful piece/assembly. The bundled tunic's two straps use
`left/right_upper_bust -> left/right_shoulder_top -> left/right_upper_back`
routes with 28 mm width, 3 mm clearance and 1.5 mm thickness. See
[Asset Generator surface-conforming construction](asset-generator.md#surface-conforming-construction-and-body-clearance-fitting-2026-12-22-follow-up).

For independent pieces the API scopes make independence explicit:
`POST /api/equipment-studio/pieces/apply` returns
`scope: "single_piece"` and only compiles the supplied slot;
`POST /api/equipment-studio/pieces/state` returns
`scope: "single_piece_state_only", geometry_regenerated: false` for
equip/hide/material overrides. Other pieces' recipe hashes/text and compiled
geometry are untouched.

`tailored_torso` geometry has a separate physical `layer`. An equipped change
can return `scope: "dependent_layers"` and `rebuilt_slots`; dependents
refit in order, keeping their exact JSON. Hide/show preserves fitted space.
Failed application, character import and load keep the previous good session.
**Articulated plate** loads the chest and abdomen into one `plate` slot.
Both follow their own LAS66 joints and refit together over the inner clothing.
**Check all clip samples** includes collisions between these two components.
It lists each clip with an equipment conflict, then names the clips where only the
body touches itself and nothing can fit.
**Single plate** loads the earlier rigid shell into the same slot for comparison.

### Slots vs geometry components vs layers

- **Slots** (`torso`, `forearms`, etc.) are organizational assembly keys.
  Slot assignment does **not** establish fit or rig compatibility.
- **Geometry components** are the Asset Generator components inside each
  recipe; each piece exposes `component_reports` (geometry type, material,
  anchor, triangles, vertices, bounds, layer/region, warnings).
- **Layers** from recipe anchors (`underlayer`, `outer`, ...) are exposed per
  piece and in `assembly_layers`, with component counts, geometry types,
  triangle counts, envelope-support flags for shell/loft ops and measured
  outer bounds. Clothing-under-armor/envelope support is reported where
  implemented by the recipe fit ops; no hidden compatibility claim is made.
- Per-piece rigging reports include `las_equipment_rig_v1` contract,
  canonical LAS66 joint count, auxiliary joint/chain counts, component rig
  modes (rigid/articulated/flexible/auxiliary), weight normalization/max-4
  validation, attachment socket checks and unsupported-deformation notes.
- The full body is always preserved. The **Body mask** toggle is a reversible
  conservative preview mask: it lists only body triangles whose three
  render vertices lie in shrunk recognized opaque `torso_enclosing` /
  `limb_shell` regions with matching body role or inside the central band of
  a tailored flexible torso. The standard export retains the full body.
  Budgeted export omits the tailored central band and configured part masks
  before reduction. Inspect the derived mesh separately.

### Rigging, animation and unsupported deformation

Equipment uses the selected character's evaluated LAS66 rig and
`las_equipment_rig_v1` weights. The viewer reuses existing tracked clips:
neutral idle, Mixamo walk in-place, authored sword guard and sword attack,
with play/pause/restart/loop/scrub/speed controls. No new animation or cloth
system is introduced. Auxiliary chains are parsed and reported; if a recipe
declares auxiliary equipment joints, preview/GLB conservatively remap their
weights to the nearest canonical LAS66 parent and report
`auxiliary_deformation_unsupported` / `unsupported_auxiliary_deformation_slots`
rather than claiming full auxiliary-chain simulation.

Rigid armor uses `fitted_plate` components, each bound to one joint and refitted
over the layers beneath it. See
[Fitted rigid plates](procedural-tailoring.md#fitted-rigid-plates).

## Viewer and diagnostics

- Full-body orbit, wheel zoom and right-drag/Shift-drag pan.
- Views: Front, Side, Rear, 3/4, Full, Auto-orbit, selected-piece close-up.
- Modes: Clay, Textured, Wireframe, reversible Body mask on/off.
- Diagnostics toggles: **Bones** (skeleton helper), **Pivots** (joint markers/
  axes and selected piece component pivots), **Attachments** (rig sockets and
  recipe attachment socket checks), **Clipping** (red measured-outer-bounds
  highlight for pieces with non-zero rest body/equipment triangle intersection
  pairs, cyan outline for selected zero-intersection piece).
- Diagnostics/report panel shows skeleton, triangle counts, piece validation,
  rest raw body/equipment intersection pairs, auxiliary remap slots, body-mask
  count, measured outer bounds and layer information.
- `GET /api/equipment-studio/report` returns a machine-readable full report:
  character/anatomy identity and evaluated body-surface context,
  assembly/layers/measured outer surfaces, per-piece
  validation/rigging/components/fitting reports, clipping rest + animation
  samples (idle, walk, guard, attack) via BVH triangle intersection with
  per-component breakdown, body-mask details, derived GLB report/hash/validation
  and limitations.

## Outfit assembly save/load

`GET /api/equipment-studio/assembly` returns the current versioned outfit
assembly JSON (`schema: las.equipment_studio.outfit_assembly`, schema v1) and
`?download=1` downloads it. It embeds:

- exact character config text + config/body/anatomical hashes;
- every piece's exact `recipe_text`, SHA-256, recipe id/revision, quoted
  character measurement contract, ordered geometry components, layer,
  attachment, rigging metadata, equipped/hidden flags and material overrides;
- layer summary/assembly measured outer bounds and derived GLB reference;
- reproducibility notes.

`POST /api/equipment-studio/assembly/save` with `{ "id": "...", "name": "..." }`
saves under `art/lab/character-studio/out/equipment_studio/assemblies/<id>.json`
(or `CHARACTER_STUDIO_EQUIPMENT_STUDIO_DIR`). `GET /api/equipment-studio/assemblies`
lists saves; `GET /api/equipment-studio/assemblies/<id>` returns one.
`POST /api/equipment-studio/assembly/load` accepts `{ "id": "..." }` or a full
assembly JSON document. Loading recompiles every piece independently against
the embedded character config and **only swaps the in-memory session after all
pieces succeed**. Failed load/import preserves the previous successful
assembly.

## Derived GLB export

`GET /api/equipment-studio/export` downloads a derived animated GLB for the
equipped, non-hidden pieces: canonical LAS66 body + equipment skinned meshes
using the selected evaluated character and existing clips, with embedded
generated textures, material overrides, sockets and recipe/assembly metadata.
The GLB is derived; assembly/config/recipe JSON remains authoritative. The
canonical body is not edited or masked in the standard GLB.

## Offline authoring bundle

`GET /api/equipment-studio/bundle` downloads
`equipment_studio_authoring_bundle.zip` (stored ZIP, no external tooling
needed). It contains:

- `README.md`, `manifest.json` (schema versions + file/recipe hashes);
- `character_config.json` (exact imported character config text);
- `character_evaluated.json` (unposed evaluation state used for fit);
- `anatomical_measurements.json` (full anatomical export v1);
- `anatomical_schema.json` + `docs/equipment-studio-anatomy-v1.md`;
- `asset_generator_schema.json` (current Asset Generator recipe schema);
- `outfit_assembly.json`;
- `recipes/<slot>.json` (exact editable recipe text per piece);
- `reports/fit_validation_report.json`;
- `docs/equipment-studio.md` and `docs/asset-generator.md`.

This bundle is usable offline by ChatGPT or another author: inspect the
anatomy/coordinates/landmarks and schema, edit individual recipes, and return
edited recipe/assembly JSON for validation/regeneration in Equipment Studio.

## API summary

| Endpoint | Purpose |
|---|---|
| `GET /equipment-studio` | Equipment Studio UI page |
| `GET /api/equipment-studio` | Index, character/assembly summary, endpoints, schema pointer |
| `GET /api/equipment-studio/preview` | Full viewer payload: body, skeleton, materials, pieces, clips, mask, diagnostics |
| `GET /api/equipment-studio/clips` | Clip names, groups and arm angles for the current outfit, without samples |
| `GET /api/equipment-studio/clip?id=<clip>` | Samples of one clip, fetched when it is first chosen; 404 `unknown_clip` |
| `GET /api/equipment-studio/sweep` | Every sample of every swept clip; body, cross-slot and weapon pairs, split into `equipment_pairs` and `body_self_pairs`, affected faces, penetration depth and worst frames |
| `GET /api/equipment-studio/export?budget=7500` | Experimental dressed GLB with reduced body; 5000 and 4000 comparison tiers; HTTP 422 on rejection |
| `POST /api/equipment-studio/character/import` | Atomic character config import/evaluation (raw config JSON body) |
| `GET /api/equipment-studio/anatomy` | Versioned anatomical export v1 (`?download=1`) |
| `GET /api/equipment-studio/anatomy/schema` | Machine-readable anatomical schema summary |
| `POST /api/equipment-studio/pieces/apply` | Validate/regenerate/replace a single piece |
| `POST /api/equipment-studio/pieces/state` | Equip/hide/layer/material overrides; changes to physical occupancy refit affected patterns |
| `POST /api/equipment-studio/pieces/remove` | Remove a piece |
| `GET /api/equipment-studio/assembly` | Current outfit assembly JSON (`?download=1`) |
| `POST /api/equipment-studio/assembly/save` | Save assembly locally |
| `POST /api/equipment-studio/assembly/load` | Load assembly by id or full document |
| `GET /api/equipment-studio/assemblies` | List saved assemblies |
| `GET /api/equipment-studio/assemblies/<id>` | Get saved assembly JSON |
| `GET /api/equipment-studio/report` | Machine-readable fit/validation/clipping/rigging/GLB report |
| `GET /api/equipment-studio/export` | Derived animated GLB download |
| `GET /api/equipment-studio/bundle` | Offline authoring bundle ZIP |

All write endpoints require `Content-Type: application/json` and same-origin
checks from the existing API server; requests are bounded and loopback-only.
No arbitrary filesystem paths, shell commands, cloud services, AI inference or
canonical asset writes are possible.

## Implementation and tests

- Backend module: `tools/character-studio/src/equipment_studio.rs`; API routes
  in `tools/character-studio/src/api.rs`; UI in
  `tools/character-studio/web/equipment_studio.{html,js,css}`; fixtures and
  owner config copy under `tools/character-studio/assets/equipment_studio/`.
- Tests: `tools/character-studio/tests/equipment_studio.rs` cover anatomical
  export richness/hashes, body preservation/mask, four clips, single-piece
  regeneration + untouched other recipes, failed piece/character/assembly
  preservation, per-piece material override/equip/hide/remove, assembly
  save/load exact text reproduction, full report/clipping samples, GLB export,
  bundle contents and HTTP route/static smoke.
- Reuses existing Asset Generator validation/generation, Character Studio
  evaluation/measurements/rig fitting, `fighter.rs` clip/preview helpers and
  `glb.rs` extras export. No canonical body/rig/part asset was modified.
- Validation at the surface-conforming follow-up checkpoint: `cargo fmt --all
  -- --check` pass; strict workspace Clippy pass; workspace tests **374 passed
  / 0 failed / 2 ignored** (new synthetic body-surface tests, dark elf tunic
  surface tests and body-surface unit test); all 8 `data/zones/*.ron` validate;
  cached release Studio rebuilt/restarted on `127.0.0.1:8787`; headless
  Chromium CDP smoke of all five Studio pages and Equipment Studio surface-tunic
  interactions passed with zero browser errors (expected 422
  validation-rejection logs recorded separately). Evidence:
  `art/preview/equipment-studio/`.

## Known limitations (explicit)

- Focused surface-conforming tunic demonstration only; no complete outfit,
  class kit or artistic acceptance is attempted. Plain fixtures remain
  engineering examples.
- `surface_conforming_strip` currently covers route-based strips (straps,
  trims); general surface patches/larger fitted panels are future work. Strips
  require identity transform, no frame and no same-component decorations.
- Fitting/clearance validation is geometric rest-pose clearance; animation
  clipping remains a separate validation gate. Raw animation sample
  intersections are reported honestly with per-component breakdown.
- Optional hair/parts in imported configs are ignored initially; only the
  preserved config records them.
- Auxiliary equipment-chain deformation is not simulated; remapped to canonical
  parents and reported as unsupported. No cloth simulation is included.
- Slot/layer labels, envelope flags and measured outer surfaces are
  organizational/reporting metadata, **not** proof of garment compatibility.
- The reversible preview mask recognizes `torso_enclosing`, `limb_shell`
  and flexible tailored torsos. Only the budgeted export uses tailored
  coverage to reduce submitted body geometry.
- Raw BVH triangle intersections include expected internal contact/overlap;
  reported honestly and require visual/owner review.
- Character Studio/Equipment Studio remain development tools; no gameplay,
  server, VPS/live deployment, canonical promotion or runtime integration
  change occurred.
