# Character Studio — independent Rust browser editor

Development-only character customization prototype for **Lantern and Steel**.
It is **not** a game feature, renderer replacement, or production character
pipeline. Rust owns asset import, macro/detail resolution, geometry evaluation,
rig fitting, FK/LBS skinning, validation, state persistence and export; the
browser page is plain HTML/CSS/minimal JavaScript with a locally bundled
Three.js r160 WebGL viewer.

Current scope: **Phase A/B/C verified; owner accepted the core Phase D1–D3
rigging baseline (skeleton extraction, fitting, FK skinning, Rig Inspection,
GLB roundtrip; commit `55bfb90` preserved).** Phase D follow-ups corrected the
deformation diagnostic and verified equipment sockets with attached proxy
objects. **Phase E1–E3, standard Mixamo FBX import/retarget, animated GLB
export with Blender playback verification, and F1 modular blouse import/export
are implemented and locally automated-verified; owner visual reviews remain
separate.** One real CC0 long-sleeved blouse/tunic is parsed independently in
Rust from tracked MHCLO/OBJ/MHMAT, fitted to morphed canonical bodies on the
shared 66-joint rig, previewed/edited in the browser with non-destructive body
masks, and exported as a separate skinned GLB mesh sharing the skeleton. Owner
accepted F1 as a working engineering prototype (prefab blouse not production
asset; clipping logged for F3). Both generated hairstyle pilots are preserved
as experimental evidence only and were not artistically accepted; artistic
hair/clothing generation is suspended and HairDeck remains backup.
F2 adds a controlled scalp and rigid ponytail, bracer, pouch, sword and
shield. F3–F6 (corrections, dynamics, cloth, final export validation)
remain gated. Optional V2BM comparison comes last.
Canonical hm08 topology/vertex identity/helper geometry remains preserved. No
gameplay, server, movement, player UI, production renderer or existing
rig/animation asset was changed.

## Current status (2026-12-19)

Character Studio is the local Rust/browser development tool; it is not a game
runtime or production renderer change. Phase A/B/C, owner-accepted core Phase D
rigging, Mixamo import/retarget, F1 blouse prototype, textured/skinned modular
part GLB export and single-clip local playback are implemented with automated
evidence in [`art/lab/character-studio/results.md`](../../art/lab/character-studio/results.md).
Both experimental hairstyle pilots are preserved but have not passed artistic
acceptance; artistic hair/clothing generation is suspended and HairDeck remains
a backup. The animated GLB baseline, initial layered Animation Studio experiment,
attention/focus + contact IK, continuous directional locomotion with
independent gaze/shield/hand targets, manual animation authoring with
equipment orientation/contact correction/original sword attack, Combat
Authoring CA1 review fixes (half-open windows, boundary/duplicate-safe
one-shot events, source fingerprint validation, cancellation disabling events
and collision eligibility), and CA2 offline collision authoring (editable
sphere/capsule/oriented-box volumes, adaptive sweep evaluator, target
mannequin, scenarios, dense reference comparison) are implemented and
verified through CA3 and independent actor facing (141/141 Animation Studio
checks). The owner accepted the functionality; artistic review remains open.
The `/animation-studio` workspace has directional locomotion, layers,
masks/priorities, timeline/inspection/equipment, attention/IK/shield targets,
manual keyframe/FK/IK authoring, equipment grips/contact correction, CA1
combat timing/events, CA2 collision/sweep/target authoring and performance
sections with local playback and zero per-frame HTTP; production combat/GAS,
and a full animation library remain future gates. CA3 interactive preview and
export are available. See the consolidated checklist in
[`docs/character-studio-prototype.md`](../../docs/character-studio-prototype.md#current-status-and-consolidated-completion-checklist-2026-12-19).

### Experimental Custom Models page

`/custom-models` (linked from Character Studio and Animation Studio) is a
separate test harness for static T-pose binary FBX meshes with embedded
textures. **Import FBX…** extracts one mesh, textures and auto-fits the shared
66-joint LAS Humanoid v1 hierarchy in Rust; original FBX bytes are untouched
and derived geometry/weights/textures persist under the local custom-model
store (`art/lab/character-studio/out/custom_models/` by default). The page
offers clip playback (embedded Walking plus imported clips), variants, model
and skeleton inspection, texture/clay/wireframe toggles, manual joint rotation
and camera views. This is a geometric autorig experiment, not artist weighting,
production art admission or a change to F2–F6. See
[Custom Models experiment](../../docs/custom-models-experiment.md) for the
Blackguard results and defects.

### F2 review

**F2A:** New ponytails use `swept_ponytail.exposed.v2`.
Explicit v1 profiles retain the original opening; older JSON without a profile
selects v2 on save/load. [Compare the two openings](../../docs/character-studio-modular-parts.md#coverage-v2).
**Fit diagnostics** lists signed bind-space samples and ear triangle
crossings. See [matched views and measurement definitions](../../docs/character-studio-modular-parts.md#f2a-review).

**F2B:** Choose **Short swept · sculpted** in the same hair slot, or load
`art/preview/character-studio/f2b/opposed.json`. **Face** → **Side**, then
orbit around both ears and over the crown. The existing tint and roughness
controls act on the opaque textured material. [Matched comparisons](../../docs/character-studio-appearance.md#short-swept-review)
separate shape, UV direction and material. This is an engineering fixture.

Under **Modular parts**, equip **Swept ponytail** and the four rigid
accessories. Open each disclosure for finish or placement. **Save JSON**
persists the overrides. **Animation Studio** opens a snapshot with the
equipped parts. See [F2 evidence, controls and limitations](../../docs/character-studio-modular-parts.md#f2-review).
Stop for owner visual review before F3.

### F3 equipment and clipping review

After loading a character with modular equipment, **Modular parts → Placement
& finish** exposes attachment mode, finger closure, pivot and local
translation/rotation/scale. **Diagnose posed clipping** posts the current state
to `/api/phase-f/diagnose` and lists body-part samples/depth, part-pair
triangle intersections, boundary edges and compression/flip diagnostics. The
blouse has a persisted **Local pose corrective morph (blouse.fit.v1)** toggle.
Recipe examples and matched evidence are under
`art/preview/character-studio/f3/`; `art/lab/character-studio/tools/f3_review.js`
and `f3_evidence.py` regenerate the views and diagnostics.

### F4 secondary motion preview

Equip **Swept ponytail** (and optionally **Belt pouch**), open **Secondary
motion (F4)**, enable secondary dynamics and press **Simulate from reset**.
The panel calls `POST /api/phase-f/simulate` (Rust fixed 120 Hz solver, 30 fps
returned frames), applies the dynamic mesh positions in the viewport, and
draws optional chain/collider overlays. Sliders change solver parameters;
**Play baked frames**, time scrub, **Static skinned-only comparison** and
**Reset / t=0** use the same Rust result. Recipe and evidence are under
`art/preview/character-studio/f4/`; `f4_evidence.py` and `f4_review.js`
reproduce the measurements and browser screenshots.

### F5 cloth fixture

Equip **Knee cloak · wool fixture**, open **Cloth simulation (F5)** and enable
cloth simulation; choose wool/linen/silk/leather and edit stretch, bend,
damping, gravity, wind, friction, thickness and iterations. **Simulate from
reset** calls `POST /api/phase-f/cloth` (Rust 120 Hz PBD, 30 fps frames),
**Play baked frames** / scrub display Rust output locally, and **Static
skinned-only comparison** switches to the fitted skinned mesh. The live cloth
solver is a Character Studio lab feature and is not claimed to survive
standard GLB export; F6 reports it explicitly.

### F6 export, reduction and post-F6 handoff

`art/preview/character-studio/f6/dark_elf_complete.json` is the complete F6C
engineering recipe. `f6_evidence.py` exports canonical and reduced GLBs via
`POST /api/export?format=glb&animation=mixamo_walking&variant=both` and
`POST /api/export?format=glb_reduced&target=5000&animation=mixamo_walking&variant=both`,
collects `POST /api/phase-f/reduction` metrics and writes `exports.json` /
`reduction.json`. `f6_review.js` renders matched canonical/reduced views;
`verify_animated_glb.py` and `verify_reduced_glb.py` validate in Blender.
Standard GLB reports omitted live cloth/secondary/pose-driver effects in
`asset.extras.unsupported_effects` and HTTP headers. The reduction counts are
an offline proof only; current face/hand/seam quality is not production-ready.

### Phase F acceptance status

The F6 checkpoint is an engineering proof, not final visual acceptance.
See [Phase F acceptance follow-up](../../docs/character-studio-phase-f-acceptance.md) for reported
grip/layering and cloak problems, reduced-preview gap and planned
dynamic interchange. Existing cloth simulation requires generation and
playback of Rust frames; the owner session's active state has not been
verified. Current reduction is an offline API/export proof, not a
production-ready interactive geometry selector.

### Latest owner review

See [CS-06U follow-up](../../docs/character-studio-phase-f-acceptance.md#7-owner-re-review--manual-equipment-authoring-and-viewport-performance) for proposed performance
profiling, precise manual equipment/hand authoring and cloak deferral.
The CS-06R controls remain implemented; new authoring controls are not
yet implemented by this documentation change. Existing cloth remains
experimental and opt-in; no claim of final visual acceptance.


### Equipment Studio page

`/equipment-studio` is the experimental progressive character-equipment
authoring tool on this same cached Studio process. It imports a Character
Studio config (the bundled owner `dark_elf_female.json` by default; the default
piece is the owner's dark elf linen tunic with surface-conforming shoulder
straps), evaluates
unposed anatomy, downloads versioned anatomical JSON v1/schema, lets the owner
edit/import/drop/apply/regenerate one Asset Generator recipe piece at a time
(without rebuilding the rest of the outfit), equip/hide/remove/replace pieces
independently, adjust per-piece material/dye overrides, play idle/walk/guard/
attack clips, inspect bones/pivots/attachments/clipping diagnostics, toggle
clay/textured/wireframe and a reversible conservative body mask, save/load
versioned outfit assemblies, export a derived GLB and download an offline
authoring bundle ZIP. Recipes may use `surface_conforming_strip` and
per-component clearance fitting against the selected evaluated body surface
(`docs/asset-generator.md`); the tunic shoulder-strap success case is the
default demo; plain tunic/bracers fixtures remain available. This is focused
tooling, not a complete outfit or artistic acceptance. See
[`docs/equipment-studio.md`](../../docs/equipment-studio.md) and
[`docs/equipment-studio-anatomy-v1.md`](../../docs/equipment-studio-anatomy-v1.md).

## Run

From the single primary repository root `/run/media/zach/Games/lantern-and-steel`
(D51; no branches/worktrees or checkout-local `target/`):

```sh
scripts/cargo-cache.sh linux-x86_64-release build --release -p character-studio
# stop any existing Studio process safely before replacing the binary
scripts/launch-studio.sh 127.0.0.1:8787
```

Open `http://127.0.0.1:8787/` (Character Studio), `/animation-studio`,
`/asset-generator` or `/equipment-studio` (Equipment Studio). The cached release binary runs from the
primary working directory against the canonical MPFB data and preserved CS07
stores. The server binds loopback only;
non-loopback `--listen` addresses are rejected. Custom targets are found
automatically from `art/lab/character-studio/custom_targets` when present;
pass `--custom-targets DIR` to override. `--manifest` validates the pack,
prints the pinned asset manifest and exits.

Asset source: locally installed **MPFB 2.0.18** extension data (read-only; GPL
software not linked or embedded). Core hm08 mesh/target data are CC0 from
MakeHuman Community. Phase D reference: owner-provided
`/home/zach/Downloads/Walking (1).fbx` (Mixamo-rigged MPFB2 female with skin,
1,330,384 bytes, SHA-256
`db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607`; source
untouched). See
[`art/lab/character-studio/manifest.json`](../../art/lab/character-studio/manifest.json)
for hashes, counts, coordinate conventions, custom-target provenance, helper
metadata hashes and rig provenance. No Blender or Python is required at
runtime.

## What works

### Phase A/B/C foundations (preserved)

- Real hm08 OBJ import preserving canonical vertex order (19,158 vertices,
  18,486 quad faces, 21,334 UVs, 139 groups), hidden helper/joint geometry
  masks, sparse target parser, canonical LAS basis, MPFB 2.0.18 macro/detail
  parity, 302 detail controls + 11 adult-bounded macro controls, 4 presets
  (human/dark-elf female/male), custom pointed-ear target, clay/skin/eye
  materials, lighting sliders, optional rough undergarment preview, versioned
  landmark/helper metadata contract, undo/redo, search, L/R link, legacy A/B
  save compatibility, OBJ/JSON/landmarks export and loopback/same-origin/CSP API
  hardening. See Phase C evidence in
  [`art/lab/character-studio/results.md`](../../art/lab/character-studio/results.md).

### Phase D1–D3 rig/skinning/inspection (owner-accepted core baseline)

- **Reference-derived schema:** extracted from the owner's Mixamo-rigged MPFB2
  female FBX into tracked
  [`assets/rig/las_mixamo_female_v1.json`](assets/rig/las_mixamo_female_v1.json)
  and `las_mixamo_female_v1_weights.json.gz` (see
  [`assets/rig/README.md`](assets/rig/README.md)). 65 source bones are preserved
  with exact Mixamo names/parent hierarchy (52 weighted deform bones + 13
  unweighted leaf/observation markers); one nondeforming `las_motion_root` is
  added above `mixamorig:Hips` with a compensating local transform so Hips rest
  world is unchanged. Total 66 joints. Rest A-pose matrices/axes/roll are
  preserved from the FBX rest import (`Walking` frame 0 is not used as rest).
  Includes 66 semantic aliases, 66 V2BM aliases, 66 FK control aliases, 58
  mirror mappings, 11 nondeforming authoring sockets (grip/shield/hip/back/
  quiver/neck/headgear/eye), and explicitly no twist helper bones yet.
- **Proven correspondence / weights:** source FBX body mesh and canonical hm08
  `body` group have identical 13,380 vertices and 13,378 quad face vertex-index
  lists in identical order (face-list SHA-256 match), proving exact vertex
  identity for weight transfer. Body weights preserve full source skin weights
  (normalized, max 7 influences); visible eyes/teeth/eyelashes are rigid to
  Head; hidden helpers transfer nearest reference body weights. All 19,158
  canonical vertices have finite nonnegative weights summing to 1; zero weights
  on root/controls/leaf markers.
- **Explicit-landmark fitting:** each weighted bone is fitted from MPFB 2.0.18
  `rig.mixamo.json` anatomical landmarks (joint cube centroids or mean canonical
  vertex positions), so joint positions track canonical morphs; leaf markers
  follow their parent segment similarity. Bone rest orientation applies only a
  minimal shortest-arc alignment from source direction to fitted direction,
  preserving source axes/roll rather than recomputing arbitrary roll. No
  whole-skeleton scaling. Refit works on human female/male, dark-elf female/male,
  short/stocky, tall/slender and extreme morphs; rest-pose skinning reproduces
  canonical morph positions within `1e-4 m`.
- **Rust FK + LBS skinning:** Character JSON schema 1 now optionally carries
  `rig: { "rig_id": "...", "pose": { "<joint>": { "rotation": [x,y,z,w],
  "translation": [x,y,z] optional root/pelvis } } }` while legacy `rig: null`
  saves remain valid. Pose rotations are unit quaternions in rest-local axes;
  composition is `world_i = world_parent * rest_local_i * pose_delta_i`;
  optional root/pelvis translation is in rest-local axes. Evaluation returns
  posed skinned positions/normals/bounds plus fitted joint heads/tails/world
  axes/sockets and skin timing. Bind state stays in canonical morph space.
- **Rig Inspection browser mode:** enable/disable rig mode; toggle mesh,
  skeleton, joint names, local axes, mesh opacity; selectable 66-row hierarchy
  tree; local X/Y/Z rotation sliders with degrees; 11 FK motion test presets
  (bind, shoulder lift, elbow bend, wrist twist, finger curl, thumb opposition,
  hip flex, knee bend, ankle bend, toe roll, deep crouch, head turn); reset
  selected joint or all pose to bind; selected-bone weight heatmap (canonical
  weights fetched from `/api/rig/weights?bone=...`); weight/unweighted
  diagnostics; live refit when proportions change while posed; save/load rigged
  state with rejection of invalid rig JSON. FK only: IK targets/controls and
  twist helpers are deferred until after basic FK validation (per rig contract).
- **Skinned GLB export:** `POST /api/export?format=glb` (and topbar Export GLB)
  writes glTF 2.0 binary with 66 joint nodes, inverse bind matrices, shared
  attributes (`POSITION`, `NORMAL`, `TEXCOORD_0`, `JOINTS_0`, `WEIGHTS_0`),
  four visible material primitives (skin/eyes/teeth/lashes), 15,063 render
  vertices / 27,596 triangles. Bind-pose vertex positions + node pose transforms
  follow standard glTF skin semantics; full up-to-7-influence weights remain
  authoritative in Rust while the GLB carries the normalized strongest 4
  influences (measured max vertex error `1.43e-7 m` neutral and `2.19e-5 m`
  posed, reported in `asset.extras` and response headers). Canonical→glTF
  basis is explicitly `(-x, z, y)` (Y-up, proper rotation); UV conversion
  `v_gltf = 1 - v_obj`. Blender roundtrip verified neutral + test pose (see
  below). The rough optional undergarment preview is not included in GLB yet;
  fitted modular clothing belongs to the post-gate part library work.

### Phase D follow-up (owner review items addressed)

- **Corrected deformation diagnostic:** replaced the misleading fixed-world
  "rest-frame normal >90°" inversion count with rotation-aware diagnostics in
  `src/diagnostics.rs`: local-rotation flipped triangles (posed triangle normal
  vs rest normal rotated by blended local skin rotation), triangle area ratio,
  severe compression (<10% area), severe stretch (>2.5× area), max/min edge
  stretch, degenerate triangles and body self-intersection pair count with rest
  baseline. At 95° elbow bend the raw fixed-frame metric reported ~930/936
  triangles >90° but the corrected local-rotation flip count is **0** — those
  were legitimate joint rotation, not inversion. Actual remaining artifacts
  are small and reported: knee bends ~8–10 local flips, hip flex R 4 flips +
  3 severe compressions, head turn 3 flips, deep crouch 68 local flips + 8
  severe compressions; no degenerate triangles. LBS was retained; no DQS/twist
  helpers/corrective shapes introduced without demonstrated visual problem.
- **Equipment socket proxy verification:** `RigSocketEvaluation` now includes
  attached world axes; browser **Socket proxies** toggle renders 11 simple
  attached proxy meshes (grip, shield, hip, back, quiver, neck, headgear, eye).
  Rust + Playwright checks verify proxy positions equal socket transforms,
  socket offsets remain fixed in parent-local space, and grip/shield proxies
  follow arm pose (`gripMove 0.362 m`, `shieldMove 0.155 m`, relative error
  ~`7e-18 m`). Screenshot `rig_socket_proxies.png`.

### Phase E1–E3 animation extraction, playback and multi-body preview

- **E1 extraction:** owner Mixamo Walking action
  `Armature|mixamo.com|Layer0` extracted from untouched `Walking (1).fbx` into
  tracked `assets/animations/mixamo_walking_v1.json.gz` (see
  [`assets/animations/README.md`](assets/animations/README.md); extraction
  script `art/lab/character-studio/tools/extract_mixamo_animation.py`).
  30 keyframes at 30 fps, duration `0.966666667 s`; 52 animated weighted bones
  (rotations + Hips residual translation), 13 leaf markers static; source
  scales ≈1; non-Hips translation zero. Source timing/bind-pose/provenance
  preserved in file.
- **Explicit rest-space mapping:** per-frame local pose deltas
  `inv(source_rest_local) * source_pose_local` in canonical rig-local axes
  (`xyzw`, metres, rotation-only non-pelvis), applied as
  `world = parent_world * fitted_rest_local * pose_delta`. Exact Mixamo names
  map 1:1; added `las_motion_root` receives source Hips horizontal world
  displacement in root rest-local axes; Hips retains source rotation + vertical
  bob. Reconstruction against source Hips world trajectory max error `<1e-4`
  (actual stored in asset; 0.0472 m vertical bob, zero in-place horizontal
  pelvis displacement). Same clip contributes independent pose deltas to any
  body configuration; morphology remains Character JSON.
- **Root motion vs in-place:** `root_motion` variant preserves original
  forward travel on `las_motion_root`: stride `1.463706 m` over `0.966667 s`,
  average speed `1.514178 m/s` (canonical +Y), with vertical bob `0.047206 m`.
  `in_place` keeps root at origin and removes horizontal root motion while
  preserving all rotations and vertical pelvis bob. Rust + JS interpolation use
  shortest-path quaternion slerp + linear translations.
- **E2 browser playback:** new **Animation (Phase E)** section: clip/variant
  selects, Play/Pause/Reset bind, timeline scrubber with seconds/frame label,
  Loop checkbox, Speed slider `0.25×–2×`, mapping/status readout. Playback drives
  the live Rust-evaluated skinned rig; scrub updates pose immediately; non-loop
  stops at clip end; looping wraps seamlessly (in-place seam `~5e-6 m` evaluated
  vertices; root-motion body pose matches after stride shift ~`7e-6 m`). Reset
  bind clears pose without dropping rig mode. **Smooth playback fix (local
  display-rate LBS):** the first fix removed the 33 ms throttle via per-frame
  `POST /api/playback/evaluate`, but the owner still saw staggered motion on
  real hardware because every frame still required a ~520 KB HTTP round-trip
  plus Rust evaluation/serialization. Live playback now has **zero per-frame
  HTTP requests**: once per appearance change the browser fetches the canonical
  skin weights (`GET /api/rig/skin-weights`, 238,797 bytes) and the
  Rust-fitted bind skeleton + base positions (`POST /api/rig/playback-bind`,
  293,716 bytes: 66 fitted rest-local/world-inverse matrices, 11 sockets,
  diagnostics, 57,474 base-position floats). Each `requestAnimationFrame`
  samples the clip with slerp/lerp, performs the same FK/LBS and smooth-normal
  pass in JavaScript, and updates the WebGL buffers locally. Appearance/detail
  slider edits still work mid-animation: `requestLocalBindRefresh()` coalesces
  one latest-wins bind fetch while playback continues smoothly on the previous
  bind and swaps to the updated body when it arrives (~18–27 ms headless).
  Measured headless parity vs Rust at the same pose: positions/normals max
  difference `0`, joints `~4e-16 m`, axes `~5e-16`, sockets `~1e-16 m`. Local
  skinning p50/p95 `1.3/2.6 ms`; playback applied `39.9 Hz` vs headless rAF
  `40.1 Hz` (99.3% cadence), with only two API requests during play. Panel
  status shows live Hz and local skin ms. No stepped 30 fps/2D look simulation.
- **Deterministic animation video/GIF pipeline:** added
  `art/lab/character-studio/tools/render_animation_video.js` (Playwright frame
  stepping through exact clip times -> PNG sequence -> ffmpeg H.264 MP4 + GIF;
  supports presets, `in_place`/`root_motion`, fps/loops/gif-width). Demo output
  local: `art/lab/character-studio/out/video/walk_in_place_human_female_60.{mp4,gif}`
  (60 fps, 2 loops, 116 frames, clean viewport capture).
- **E3 multi-body preview:** UI body preset buttons (Human female, Human male,
  Tall/slender, Short/stocky) keep the same clip/time/playing state while
  swapping appearance/macro configuration. Rust tests also evaluate the clip on
  female, male, tall/slender, short/stocky and dark-elf male states: finite
  skinned output, 66-joint skeleton, fixed bone lengths (<1e-4), connected chain
  gaps (<1e-3), preserved topology. Finger rotations are animated on every digit
  (max amplitudes e.g. Left Thumb 43.9°, Index 19.1°, Middle 20.3°, Ring 32.4°,
  Pinky 19.1°; Right 30.9/20.3/41.3/44.9/44.0°).
- **Foot-contact measurements / defects:** lowest foot height over cycle:
  human female `-0.0093..0.0152 m`, human male `-0.0086..0.0117 m`,
  tall/slender `0.0105..0.0463 m` (feet float up to 4.6 cm; fixed ground offset
  and longer legs), short/stocky `-0.0270..0.0040 m` (up to 2.7 cm ground
  penetration). Continuous motion max per-frame vertex step `0.13–0.22 m`;
  in-place loop seam `≤8e-6 m`; root-motion stride constant across all body
  shapes because animation data is anatomy-independent. Ground-contact correction
  per body shape is **not yet implemented** (reported defect for owner review;
  no foot IK yet).

### Phase E importer/retarget gap fix — standard Mixamo FBX

The Phase E1–E3 tracked clip came from one offline Blender extraction of the
owner A-pose FBX; there was no browser/API import path and stock Mixamo T-pose
FBXs failed the old rest-equality assertions. Added a pure-Rust binary FBX
reader (`src/fbx.rs`), automatic retargeter (`src/mixamo_import.rs`), API
endpoint and Animation panel upload workflow (no Blender/Python at runtime):

- **Import workflow:** **Import Mixamo FBX…** file picker (or
  `POST /api/animations/import?filename=<name>` raw `application/octet-stream`)
  accepts standard Mixamo binary FBX 7000–7700 (Y-up/+Z front/+X right, cm
  units). It ignores mesh/skin arrays, reads `mixamorig:*` `LimbNode` Model
  rest transforms (`Lcl Translation`/`Lcl Rotation`/`PreRotation`), animation
  curves (`Lcl Translation` on Hips + `Lcl Rotation` on weighted bones), and
  preserves source timing/keyframe timestamps (30/60 fps and variable frame
  counts supported; max 4,000 samples; Hips translations only, non-Hips
  animated translation >1e-4 m rejected).
- **Retargeting math:** source pose world rotations (converted from FBX
  armature space to canonical LAS) become target posed world rotations; each
  target local pose delta is `inv(target_rest_local) * inv(parent_pose_world)
  * source_pose_world`. This automatically handles stock Mixamo T-pose rest
  skeletons and the owner A-pose rest skeleton without changing canonical rig
  names/hierarchy/weights. Source Hips world displacement is uniformly scaled
  by `target_hips_rest_height / source_hips_rest_height` (e.g. owner 1.0000,
  stock Y-Bot-like 0.9958, default taller Mixamo characters 0.8500), then split
  into horizontal root motion on `las_motion_root` (root rest-local axes) and
  vertical/residual translation on Hips (Hips rest-local axes). Every import
  produces `root_motion` and `in_place` variants and tracks source FBX
  filename/SHA-256/size/timing/rest metrics/retarget scale.
- **Validated local inputs (all retained untouched):** owner with-skin A-pose
  `Walking (1).fbx` reproduces tracked `mixamo_walking` rotations within
  `3.9e-6` quaternion component and root/hips translations within `1.1e-7 m`
  (30 f @30 fps, stride 1.463705 m, scale ~1.0, import ~14 ms); owner in-place
  `Walking (2).fbx` gives stride `2e-8 m`; stock no-skin T-pose
  `Walking.fbx` reproduces the same walking rotations within `3.9e-6` with
  scale 0.995836 and stride 1.457611 m (import ~4 ms); stock no-skin
  `Walking female.fbx` (30 f) and `Walking male.fbx` (32 f) retarget at scale
  0.849993 with strides 1.377264 m / 1.568428 m; stock no-skin and with-skin
  60 fps `Silly Dancing*.fbx` (230 f, 3.816667 s, in-place stride 0) retarget
  with identical rotations (`6e-7` max quat diff; with-skin rest skeleton has a
  1.55 cm forward rest offset producing ~1.32 cm root displacement difference,
  reported honestly). Retargeted clips evaluate finite with 66 joints and
  19,158 skinned vertices on human female, human male, dark elf male,
  tall/slender and short/stocky bodies. Browser UI upload/play/body-switch and
  invalid-FBX rejection verified; imported clips are session-local in the
  running server (source FBX never modified or copied).
- **Runtime/API limits:** binary FBX only (ASCII rejected with explicit
  message); standard Mixamo humanoid bone names/hierarchy required; arbitrary
  non-Mixamo skeletons or non-Hips translation animation are rejected, not
  guessed; source file upload limit 64 MiB (other endpoints remain 256 KiB);
  imports are stored in memory for the server session, not persisted across
  server restart. Optional exact matrix file not present locally: owner-rigged
  character **without skin** (stock no-skin and owner with-skin are both
  validated; no additional file is required to unblock).

### Phase F1 fitted modular garment (MHCLO/OBJ/MHMAT blouse)

- **Tracked CC0 baseline asset:** `tools/character-studio/assets/parts/cc0_elegant_blouse/`
  (`part.json`, `cc0_elegant_blouse.{obj,mhclo,mhmat}`, `README.md`). Derived
  from the installed MPFB 2.0.18 CC0 outfit
  `clothes/female_elegantsuit01` (explicit CC0 September 2020 header; source
  left untouched) by `art/lab/character-studio/tools/derive_mpfb_part.py`.
  The source outfit's upper long-sleeved component is isolated:
  **1,810 vertices, 2,026 render vertices, 1,732 quads / 3,464 triangles,
  1,810 weighted correspondence rows**; original per-axis scale references
  and UVs are preserved. Source hashes are recorded in `part.json`; copied
  texture PNGs are local/ignored by Git and missing textures are reported
  explicitly (never silently substituted). Unknown/missing/disagreeing
  licenses, unsupported basemesh/keys, path traversal, bad bounds/weights
  and mapping-count mismatch are rejected explicitly.
- **Strict bounded Rust loader + fit (`src/parts.rs`):** independent parser
  for MHCLO vertex sections (direct single-index and weighted 3-vertex rows
  with signed coefficients bounded `[-10,10]`, sum ≈1; offsets bounded),
  scale references (`x_scale`/`y_scale`/`z_scale` with `z_depth`), inclusive
  `delete_verts` ranges, OBJ corner/UV remapping and explicit render-vertex
  map, and an MHMAT subset with material parameters and explicit missing
  texture diagnostics. Fitted position uses unposed morphed canonical body
  (including helpers) before skinning:
  `sum(w_i * P_i) + (-dx*x_size, dz*z_size, dy*y_size)`. Offline MPFB 2.0.18
  oracle parity (`mpfb_part_oracle.py` + `compare_part_oracle.py`): base body
  max error `5.98e-7 m`, derived garment max error `5.99e-7 m`, bounds diff
  `2.38e-7 m` (tolerance `1e-4 m`).
- **Weight transfer:** canonical body/helper rig weights interpolated through
  the MHCLO correspondence, merged/normalized per joint, max 5 influences
  (1,810/1,810 weighted, 0 unweighted, sums `0.99999996..1.00000004`), no
  weights on nondeforming root/leaf controls; helper-tights references use
  validated canonical nearest-body rig weights. Transferred part weights are
  nonnegative; lower-leg/foot/toe influences are zero for this blouse.
- **Non-destructive body mask:** policy hides a visible body triangle iff all
  3 canonical vertices are in MHCLO `delete_verts`; derived blouse mask
  covers **4,016 / 27,596** visible body triangles (2,006 source faces,
  3,229 deleted base vertices; conservative raw-MH `y >= 1.2` safety margin
  above the blouse hem so body skin remains continuous under the hem with no
  mask holes, and legs under the omitted skirt remain visible). Masks combine across equipped parts;
  unequip restores full body; body/helpers/topology remain intact. Mask
  toggle, coverage overlay and diagnostics work with masks disabled.
- **Browser viewer basis:** modular part canonical geometry/normals are
  converted to the same Three.js viewer basis as the body (`(-x, z, y)`) in
  static evaluation and local playback; browser regression checks assert
  viewer-space fitted bounds/torso position (fixed owner-reported collapsed
  garment rendering).
- **Browser F1 panel:** part picker/list with equip/unequip, material tint,
  wireframe, visibility, body-mask toggle, mask overlay, reset/unequip all,
  fitted/weight/mask diagnostics, plus local playback skinning of the fitted
  garment via `/api/rig/playback-bind` part base positions + static weights
  (bit-exact parity vs Rust at the same walk pose). Previewed on human
  female, dark elf female, human male, tall/slender and short/stocky; poses
  include shoulder lift, elbow bend, hip flex, walk; save/load round-trips
  part config (default parts object absent for legacy saves).
- **GLB export:** separate skinned garment mesh node `Part:cc0_elegant_blouse`
  sharing the single 66-joint skin/skeleton and inverse binds; masked body
  index filtering (23,580 body tris) + part mesh (3,464 tris), 5 materials
  (tinted part material uses instance tint), UVs, `JOINTS_0`/`WEIGHTS_0`.
  Authoring weights stay up to 5 influences in Rust; GLB carries normalized
  strongest 4 and reports part four-influence error in headers (neutral
  `5.1e-8 m`, test pose `2.62e-4 m`; body error `2.19e-5 m` test pose).
  Browser download check verified 2 meshes / 5 materials / 68 nodes / masked
  body extras / tint.
- **Blender 5.3 headless roundtrip:** `export_phase_d_glb.py --part
  cc0_elegant_blouse --prefix f1_` + updated `verify_glb_roundtrip.py`:
  neutral and test-pose F1 GLBs import with 66 bones, 2 skinned meshes,
  5 materials, normalized weights max 4, no unweighted/nonweighted-bone
  weights, UVs and armature modifiers. Neutral max error body `4.26e-7 m` /
  part `3.59e-7 m`; test pose body `1.59e-6 m` / part `2.62e-4 m`
  (strongest-4 truncation of 5 authoring influences; body masked triangles
  removed; Blender drops unused masked-body vertices to 13,047). Legacy
  Phase D body-only GLB roundtrip still passes (`4.77e-7 m`).
- **Checks:** 5 unit + 20 integration Rust tests pass (F1 test covers part
  load/schema/counts/masks/fit oracle bounds/weight transfer/multi-body and
  multi-pose finite deformation/GLB structures/skin reconstruction/state
  validation; invalid-asset rejection test; F1 HTTP test covers
  `/api/parts`, textures, bind part payload, evaluate, GLB export/tint and
  invalid state). Playwright **117/117** checks pass. Screenshots in
  `art/preview/character-studio/`: `f1_blouse_equipped.png`,
  `f1_blouse_mask_overlay.png`, `f1_blouse_shoulder_pose.png`,
  `f1_blouse_tall_slender.png`, `f1_blouse_dark_elf.png`,
  `f1_blouse_walk.png`, `f1_blouse_loaded_saved.png`.

### Post-F1 review prerequisites (implemented before expanding the library)

Owner accepted F1 as a working engineering prototype and requested five
foundation fixes before expanding the asset library; these are now implemented
and regression-tested:

- **Persistent Mixamo imports:** uploaded/retargeted clips are written atomically
  as validated gzip JSON under `art/lab/character-studio/out/imported_animations/`
  (override with `--animation-dir DIR` or `CHARACTER_STUDIO_ANIMATION_DIR`) and
  reloaded when the server starts. `GET /api/animations` reports
  `persistent_store: true`, `imported_count` and `animation_store_warnings`;
  corrupt/escaping persisted files are skipped with explicit warnings and
  duplicate IDs remain idempotent. The source FBX is never copied/modified.
- **Textured/tinted/opacity GLB materials:** part materials embed PNG/JPEG
  bufferViews for diffuse/baseColor, normal and AO maps with `baseColorTexture`,
  `normalTexture` (intensity scale) and `occlusionTexture` (AO strength), plus a
  linear sampler. `baseColorFactor` combines instance sRGB `tint` with optional
  HSV `hue_shift`/`saturation`/`brightness` and material opacity alpha;
  `alphaMode` is `BLEND` when opacity < 0.999; `doubleSided` follows MHMAT.
  Rust tests verify embedded bytes/accessors/factors; Blender 5.3 import
  verification checks the Principled BSDF, multiply tint Mix node, image
  textures/normal map/occlusion nodes and renders `f1_material_preview.png` from
  the actual imported GLB.
- **Canonical topology fingerprints:** every `part.json` must declare matching
  `asset_pack` and 64-hex `topology_sha256` fields; mismatch/missing values are
  rejected before any correspondence/fit is loaded. The F1 derivation script
  computes and writes these fingerprints.
- **Slots, asset status and multi-part masks:** `slots` are validated against a
  bounded allowlist (`head/hair/torso/arms/hands/waist/legs/feet/back/accessory`)
  and two visible parts sharing a slot are rejected as a conflict.
  `commercial_status` is required (`commercial_approved` or `experimental`);
  `license: LOCAL-EVALUATION-ONLY` is accepted only for experimental assets
  (never as commercial approval). Multi-part masks/diagnostics compute the
  union of masked body triangles and source faces rather than a max count.
- **Path confinement and optional assets:** part files are resolved with
  canonical path checks rejecting symlink escapes, absolute/`..` paths and bad
  extensions; unsafe texture/sidecar paths fail the part. Well-formed but absent
  optional textures or weight sidecars are reported explicitly and do not crash
  loading. `PartLibrary::load_optional` (used by the server asset pack) skips a
  malformed optional part directory with a warning while the strict loader and
  tests continue to reject invalid assets.

### Gemini four-view image-to-3D-to-hair pilot (H2b, experimental)

- **Inputs:** four owner-downloaded Gemini webp plates (`~/Downloads`,
  untouched): front, back, actual left profile and actual right profile of a
  shoulder-length layered silver bob; keyed to RGBA conditioning views with
  source hashes recorded (`art/lab/generated-asset-harvesting/gemini_bob_pilot/`).
- **Reconstruction/flaw isolation:** local Pixal3D multi-view produced a
  57,124-vert / 79,988-tri donor (2048² basecolor, 183.1 s). Stage isolation
  found: non-hair face/shoulder texture smearing left in the donor (excluded);
  default F1 color thresholds missed warm-shaded lower strands (24,752 vs
  35,960 classified with Gemini-tuned `min_value=0.28`, `max_saturation=0.28`,
  `max_warmth=0.19`, proven with classification overlays); donor UV-split
  vertices fragmented the shell unless welded (`extract_hair.py` now
  position-welds before decimation and deduplicates OBJ UVs).
- **Part:** `tools/character-studio/assets/parts/harvested_gemini_bob/` —
  **5,046 verts / 9,000 tris / 10,508 render verts**, 2 components / 9.65%
  boundary edges / 0 degenerate tris; MHCLO direct correspondence with rigid
  `mixamorig:Head`; canonical rest bounds x ±0.1025, y −0.0545..0.1545,
  z 1.4055..1.6300 m; neutral strand-detail diffuse texture local/ignored,
  independent tint + HSV controls; `experimental`, `LOCAL-EVALUATION-ONLY`;
  no body mask, no secondary motion/collision.
- **Verification:** human female + dark elf female checks and screenshots
  `hair_gemini_human.png` / `hair_gemini_dark_elf.png`; head-turn/walk parity;
  GLB roundtrip neutral hair `2.3e-8 m` / test pose `2.43e-7 m` with embedded
  diffuse texture and material preview `out/glb/gemini_hair_material_preview.png`.
  Residual minor scalp/ear clearance penetration, parting/forehead holes and
  jagged decimated tips are recorded in
  `art/lab/generated-asset-harvesting/gemini_bob_pilot/diagnostics/flaw_isolation.md`.

### Generated-asset-harvesting hair pilot (H2, experimental)

- **Pipeline:** existing local ComfyUI Qwen-Image 2.1 (`qwen_turbo`) produced
  front/back/right bust plates of a short platinum bob (768², 8 steps, seeds
  424251–424253); `key_views.py` keyed the slate-blue backdrop to RGBA and
  mirrored the right profile for the left conditioning slot; existing local
  Pixal3D multi-view runner produced a 57,789-vert / 79,986-tri donor GLB
  (156 s); `extract_hair.py` classified/textured-extracted 39,901 hair faces,
  decimated to **9,000 tris / 11,007 verts**, neutralized the hair albedo to
  pale strand-detail grayscale (no donor skin atlas pixels mapped), and wrote
  the tracked experimental part
  `tools/character-studio/assets/parts/harvested_platinum_bob/`.
- **Fit/binding:** MHCLO direct correspondence to nearest canonical hm08 head
  vertex (4,001 candidates z ≥ 1.40) with canonical scale refs and
  `rigid_joint: mixamorig:Head`; canonical rest bounds x ±0.1025, y
  −0.0769..0.1769, z 1.3699..1.6300 m; no body mask; double-sided material.
- **Colour:** independent absolute sRGB tint + HSV `hue_shift`/`saturation`/
  `brightness` state and UI sliders (browser sweeps black/brown/red/blonde/
  silver/white); separate from skin/eyes. Human female and dark elf female
  screenshots `hair_pilot_human_female.png`, `hair_pilot_blonde.png`,
  `hair_pilot_dark_elf.png`; head-turn and walk local-skinning parity exact;
  save/load and GLB export/roundtrip pass (`3.0e-8 m` neutral / `2.45e-7 m`
  test pose hair error in Blender). Status `experimental`, license
  `LOCAL-EVALUATION-ONLY`; no secondary motion/collision/cloth.
- **Experiment records:** `art/lab/generated-asset-harvesting/hair_pilot/`
  (scripts, `donor/recipe.json`, reports; generated PNG/GLB/raw files local and
  ignored by Git; local texture PNG ignored with explicit missing warning).
- **Peasant model assessment (H0):** owner original
  `test/Meshy_AI_peasant_biped_rig_20261212_animate.glb` is one fused
  8,329-vert/10,000-tri single-material atlas shell (one connected shell after
  weld), with no separable clothing/rigid layers; local Hunyuan/Trellis/deskirt
  candidates are likewise fused single shells. Verdict and report:
  `art/lab/generated-asset-harvesting/peasant_assessment/peasant_assessment.md`
  — direct garment extraction rejected; isolated donor views/template
  authoring would be needed if revisited.

## Owner Phase D / Phase E / F1 review checklist

1. Launch and open `http://127.0.0.1:8787`; scroll to **Rig inspection (Phase D)**.
2. Check the box **Enable rig inspect / FK pose**. Confirm the 66-joint
   skeleton overlays the unchanged bind body; toggle **Names**, **Axes**,
   **Mesh**, **Skeleton** and opacity; select joints in the hierarchy tree.
3. Click each **FK motion test preset** (shoulder lift, elbow bend, wrist twist,
   finger curl, thumb opposition, hip flex, knee bend, ankle bend, toe roll,
   deep crouch, head turn). Inspect front/side/3/4 views for clipping, collapse,
   wrong axes or drift. Select individual bones and drag local X/Y/Z sliders.
4. Select a weighted bone and enable **Weight heatmap**; select a leaf marker
   or `las_motion_root` and confirm it reports no weights.
5. With a pose active, change macro sliders (e.g. tall/slender, male, dark elf
   male) and confirm the fitted skeleton refits and skinning stays coherent.
   Test **Reset to bind pose**, Save JSON → reload, and invalid rig JSON reject.
6. Click **Export GLB** in neutral/bind and in a test pose; inspect in Blender
   (66 joints, skin weights normalized max 4, 4 materials, UVs, deformation at
   the pose). Confirm the skinned GLB roundtrip before expanding modular parts.
7. Scroll to **Animation (Phase E)**: Play/Pause, scrub timeline, toggle Loop,
   change Speed, reset to bind; switch **root_motion** vs **in_place** and
   confirm forward stride vs origin-stay. Toggle **Socket proxies** and inspect
   the 11 attached proxy objects.
8. Use the four **Body preview** buttons while walking and compare Human female,
   Human male, Tall/slender and Short/stocky; check foot contact/float/penetration,
   finger motion, limb alignment and loop continuity. Report any visual defects
   before E4–E7 / modular clothing work.
9. Click **Import Mixamo FBX…** and choose a standard Mixamo binary FBX
   (for example `Walking.fbx`); confirm it appears as an imported clip, plays
   with local display-rate LBS on the current body, switches to another body
   preview, and that invalid files are rejected cleanly.
10. Scroll to **Modular parts (Phase F1)**, equip the CC0 long-sleeved
    blouse/tunic; check tint, wireframe, body-mask toggle and mask overlay,
    diagnostics, and that unequip restores the full body. Test shoulder lift,
    elbow bend, crouch/walk and human female/dark elf/tall-slender/short-stocky
    bodies; save/load and Export GLB with the blouse equipped. Inspect the
    GLB in Blender for separate garment mesh + masked body sharing 66-joint
    skeleton, then report visible clipping/deformation issues.

Evidence/screenshots: [`art/lab/character-studio/results.md`](../../art/lab/character-studio/results.md),
local screenshots under `art/preview/character-studio/`. External code-review
handoff for Phase F1: [`docs/character-studio-f1-code-review.md`](../../docs/character-studio-f1-code-review.md).

## API (v1)

Routes are available at `/api/...` and `/api/v1/...`; responses include
`api_version: 1` and `schema_version: 1`.

| Method | Route | Purpose |
|---|---|---|
| GET | `/api/health` | service, asset pack, hashes, counts, macro/coverage/part/landmark status, warnings |
| GET | `/api/custom-models` | experimental auto-rig test store list (static FBX-derived models, diagnostics, texture URLs) |
| POST | `/api/custom-models/import?filename=<name>` | raw `application/octet-stream` static T-pose binary FBX (64 MiB cap) → Rust mesh/texture extraction, geometric 66-joint auto-fit and nearest-segment weights; persists derived data/textures locally without copying the source FBX |
| GET | `/api/custom-models/<id>` | derived geometry, UVs, indices, 66 fitted joints/matrices, four-influence weights and texture URLs |
| GET | `/api/custom-models/<id>/texture/<base\|normal\|roughness\|metallic>` | embedded extracted texture bytes |
| GET | `/api/catalog` | sections, 302 controls, 4 presets, 11 macro controls, material controls/palettes, preview part, landmark contract, coverage |
| GET | `/api/mesh` | immutable render topology (indices, UVs, material ranges), canonical map, groups, preview part geometry, landmark info, initial state/positions/normals |
| POST | `/api/evaluate` | body `{revision, state}` → evaluated positions/normals/bounds/targets/parts, optional `rig` skinned joint/socket evaluation, `modular_parts` fitted/skinned part geometry, `body_mask` covered triangle IDs, timing |
| GET | `/api/rig` | owner Mixamo-reference rig summary/schema metadata, joint hierarchy, aliases, sockets, provenance, weight diagnostics |
| GET | `/api/rig/weights?bone=...` | canonical per-vertex weight map for a joint name or semantic alias (19,158 floats; zeros for nondeforming bones) |
| GET | `/api/parts` | Phase F1 modular part library summaries (metadata, mesh/UV/indices, weights, mask, material/texture URLs, fit info) and warnings |
| GET | `/api/parts/<part_id>` | one modular part summary; `GET /api/parts/<part_id>/texture/<diffuse\|normal\|ao>` serves a local texture (404 + explicit missing diagnostic when absent) |
| GET | `/api/animations` | animation library summary: clip metadata, 30-frame/30 fps timing, root/in-place variants, rest-space mapping, metrics |
| GET | `/api/animations/<id>` | full clip frames (local pose deltas, per-frame root translation, variants/provenance); includes session-imported clips |
| POST | `/api/animations/import?filename=<name>` | raw `application/octet-stream` standard Mixamo binary FBX → Rust parse + automatic retarget to canonical rig; adds clip with `root_motion`/`in_place` variants, persists gzip JSON locally and returns summary (64 MiB upload cap) |
| GET | `/api/rig/skin-weights` | binary `skin-weights-v1`: canonical per-vertex weights (43,723 influences), joint indices, counts for display-rate local browser LBS |
| POST | `/api/rig/playback-bind` | body `{revision, state}` → metadata JSON (66 fitted bind matrices/sockets, per-part fitted rest positions metadata) + Float32 canonical and part base positions for local browser LBS after appearance changes |
| POST | `/api/playback/evaluate` | body `{revision, state, animation_id, variant, time}` → metadata JSON (bounds/rig/time) + binary `playback-float32-v1` canonical positions/normals, sampled in Rust (single-frame Rust-sampled playback API; browser live playback now uses local LBS) |
| POST | `/api/landmarks` | body CharacterState → versioned landmark/helper metadata report (schema v1, evaluated from canonical/posed positions) |
| POST | `/api/export?format=obj\|json\|landmarks\|glb` | validated CharacterState → attachment (OBJ, state JSON, landmark JSON, or skinned GLB; GLB includes visible modular part meshes sharing the skeleton, tinted part materials and body-mask filtering). Add `&animation=<id>&variant=both\|root_motion\|in_place` for animated glTF 2.0 export with TRS joint nodes and named animation samplers (default static export unchanged). OBJ includes preview part only when enabled. |
| GET | `/api/studio/demo` | normalized Animation Studio payload: joints, demo timeline/config, embedded + imported clip variants, 8 derived directional validation cycles + provenance, original authored sword attack + `authored_clips` drafts, manual gesture/shield/family holds, `directional`, families/templates, `attention`, `actor_facing`, `ik_contact`, `shield_target`, `equipment`, `contact_correction`, event labels and procedural proxy metadata |
| GET | `/api/studio/authored-clips` | list original authored clips saved in the separate local authored store (never imported/tracked source clips) |
| POST | `/api/studio/authored-clips` | validate/save an `original_authored_validation` `authored_*` clip (keyframes, targets, equipment grips/facing, contacts) to the separate authored store; rejects non-authored IDs/status |
| POST | `/api/studio/authored-clips/delete` | body `{clip_id}` → delete only an `authored_*` store override (tracked originals remain) |
| POST | `/api/studio/evaluate` | body `{revision, state, timeline_time, config_override?, timeline_duration_s?, timeline_looped?, attention_override?, actor_facing_override?, ik_override?, shield_target_override?, equipment_override?, contact_correction_override?, authored_clips_override?}` → Rust `pose-compose` + actor-facing/authored/contact/equipment/attention/IK/shield evaluation (deterministic), composed local pose/claims/layers/conflicts, actor-facing/directional/authored/contact/equipment results, world joint heads/sockets, skinned body/part positions, separate `timings_ms` stages (`clip_sampling_ms`, `pose_composition_ms`, `constraints_ms`, `contact_correction_ms`, `equipment_ms`, `rig_fit_ms`, `fk_ms`, `skinning_ms`, `socket_updates_ms`, `total_ms`) |

POST requests require JSON content type (except `/api/animations/import`, which
requires `application/octet-stream` for the raw FBX body); cross-origin
`Origin`/cross-site writes are rejected; bodies over 256 KiB are refused on
normal endpoints (import has a bounded 64 MiB limit); same-origin static and
API responses share the server origin. Character state is held per browser
tab; imported clips live only in the running server's memory.

## Tests and reference tools

```sh
cargo test -p character-studio --offline
cargo clippy -p character-studio --all-targets --offline -- -D warnings
cargo fmt --all -- --check
```

The 5 unit + 24 integration tests cover asset/catalog, A/B oracle, detail/custom
ears, validation/export, all metadata targets, HTTP security/endpoints,
12-profile Phase C parity/stacks, macros/extremes/no drift, materials/parts/
legacy saves, landmarks/helper metadata, Phase D rig schema/fit/rest skinning,
FK motion/finger curls/sockets/weights/refit with corrected rotation-aware
deformation diagnostics, skinned GLB semantics, Phase D HTTP endpoints/GLB
export, Phase E animation extraction/mapping/interpolation/root-motion vs
in-place/loop/finger/multi-body preview/HTTP animation endpoints, automatic
standard Mixamo binary-FBX import/retarget across owner/stock with-skin/no-skin
files and multi-body evaluation, import HTTP endpoint security/idempotency, and Phase F1 modular
part parsing/fit oracle bounds/weight transfer/mask policy/multi-body/multi-pose
deformation/GLB part skinning/state validation/invalid-asset rejection/HTTP
parts+textures+bind+evaluate+GLB endpoints; post-F1 animation persistence
(restart reload/corrupt-skip), topology/slot/status/path/optional-part rules,
multi-part mask union, textured/tinted/opacity/double-sided GLB materials,
the generated-donor hair pilot fit/rigid/colour/human-dark-elf/GLB behavior and
the Gemini four-view welded hair pilot fit/rigid/human-dark-elf/head-turn/walk
behavior.
Local Mixamo files under `/home/zach/Downloads` are read-only test inputs and
are skipped when absent. The local MPFB data path can be overridden with
`CHARACTER_STUDIO_MPFB_DATA`; absent data prints a skip message.

Reference tools (all preserve source files):

- `art/lab/character-studio/tools/extract_mixamo_reference.py` — offline
  Blender+MPFB extraction of the tracked rig schema/weights from the owner FBX.
- `art/lab/character-studio/tools/mpfb_oracle_export.py` / `oracle_compare.py`
  / `build_phase_c_fixture.py` — Phase C MPFB oracle/fixtures.
- `art/lab/character-studio/tools/export_phase_d_glb.py` — export neutral and
  test-pose GLBs through a running server; `--part <id> --prefix f1_` equips
  a modular part (masked body + separate skinned garment mesh).
- `art/lab/character-studio/tools/verify_glb_roundtrip.py` — Blender headless
  roundtrip verifier (body + optional part meshes sharing 66 bones; weights
  max 4/normalized, unweighted 0, UVs/materials, masked body triangle count,
  evaluated position errors vs Rust evaluation; `--part-tolerance` accounts
  for strongest-4 truncation).
- `art/lab/character-studio/tools/derive_mpfb_part.py` — reproducible offline
  derivation of the CC0 blouse/tunic from untouched MPFB `female_elegantsuit01`.
- `art/lab/character-studio/tools/mpfb_part_oracle.py` /
  `compare_part_oracle.py` — offline MPFB 2.0.18 clothing-fit oracle and Rust
  comparison (base/part max/RMS/bounds).
- `art/lab/character-studio/tools/render_glb_material_blender.py` — render a
  Cycles/EEVEE preview from the imported GLB material for actual appearance
  verification (saved locally under `out/glb/`).
- `art/lab/generated-asset-harvesting/hair_pilot/{generate_hair_views,key_views,reconstruct_hair_donor,extract_hair}.py`
  — reproducible H2 generated-donor hair pilot (local Qwen-Image 2.1 + Pixal3D
  + Blender extraction/fitting).
- `art/lab/generated-asset-harvesting/gemini_bob_pilot/{prepare_views,reconstruct_gemini_bob,analyze_gemini_bob}.py`
  — reproducible H2b Gemini four-view donor keying/reconstruction, flaw-isolation
  metrics, and stage-by-stage report (`diagnostics/flaw_isolation.md`).
- `art/lab/generated-asset-harvesting/peasant_assessment/inspect_peasant.py` —
  read-only donor mesh/material/separability inventory.
- `art/lab/character-studio/tools/extract_mixamo_animation.py` — offline
  Blender extraction of the tracked Walking action into root-motion/in-place
  animation asset.
- `art/lab/character-studio/tools/render_animation_video.js` — deterministic
  offline animation capture (exact frame stepping -> PNG sequence -> ffmpeg MP4
  + GIF) for visual review independent of realtime playback cadence.
- `art/lab/character-studio/tools/browser_verify.js` — Playwright/Chromium
  interaction suite: **129 checks** including Phase C, Phase D rig inspection,
  FK presets, heatmap, opacity, socket proxies (attached proxy objects), refit,
  save/load, invalid rig rejection, skinned GLB download, and Phase E clip
  metadata, timeline scrub, play/pause/speed/loop/non-loop/bind reset,
  display-rate local LBS cadence vs rAF with zero per-frame HTTP, local-vs-Rust
  pose parity, mid-animation slider edit, root-motion vs in-place, four-body
  walking previews, standard Mixamo FBX UI import/play/body-switch/reject, and
  Phase F1 blouse metadata/equip/tint/wireframe/mask+overlay/pose/body
  refit/dark elf/walk local-skin parity/unequip/save-load/GLB download checks,
  plus persistent animation status, H2 harvested hair human/dark-elf/colour/
  head-turn/walk/save-load/GLB checks and H2b Gemini welded-hair
  human/dark-elf/fit checks. Run against a clean animation store
  (`--animation-dir` / `CHARACTER_STUDIO_ANIMATION_DIR`) for the fresh-library
  counts. Run with
  `bun art/lab/character-studio/tools/browser_verify.js` against the running
  server. Results: `art/lab/character-studio/browser-verification.json`.

Reproduce glb roundtrip:

```sh
python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/neutral.glb \
  --state art/lab/character-studio/out/glb/neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# repeat with test_pose.glb / test_pose_state.json

# F1 blouse + masked body (separate skinned garment mesh, 5 materials):
python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb \
  --part cc0_elegant_blouse --prefix f1_ --tint "#E8D8C8"
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/f1_neutral.glb \
  --state art/lab/character-studio/out/glb/f1_neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# repeat with f1_test_pose.glb / f1_test_pose_state.json
# hair pilot (experimental):
python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb \
  --part harvested_platinum_bob --prefix hair_ --tint "#D9C48A"
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/hair_neutral.glb \
  --state art/lab/character-studio/out/glb/hair_neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# Gemini four-view hair pilot (experimental):
python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb \
  --part harvested_gemini_bob --prefix gemini_hair_ --tint "#D9C48A"
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/gemini_hair_neutral.glb \
  --state art/lab/character-studio/out/glb/gemini_hair_neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# repeat with gemini_hair_test_pose.glb / gemini_hair_test_pose_state.json
blender --background --python art/lab/character-studio/tools/render_glb_material_blender.py -- \
  --glb art/lab/character-studio/out/glb/gemini_hair_neutral.glb \
  --out art/lab/character-studio/out/glb/gemini_hair_material_preview.png \
  --part-material part_harvested_gemini_bob --engine CYCLES
# actual imported material render preview:
blender --background --python art/lab/character-studio/tools/render_glb_material_blender.py -- \
  --glb art/lab/character-studio/out/glb/f1_neutral.glb \
  --out art/lab/character-studio/out/glb/f1_material_preview.png \
  --part-material part_cc0_elegant_blouse --engine CYCLES
```

Offline oracle parity (Blender + installed MPFB 2.0.18):

```sh
blender --background --python art/lab/character-studio/tools/mpfb_part_oracle.py -- \
  --output art/lab/character-studio/out/oracle/f1_blouse_oracle.json
python3 art/lab/character-studio/tools/compare_part_oracle.py \
  --url http://127.0.0.1:8787 \
  --oracle art/lab/character-studio/out/oracle/f1_blouse_oracle.json
```

## Limitations / deferred work

- **F1/F3 regression case:** owner-supplied video review recorded neckline and
  shoulder clipping in the prefab CC0 blouse; it is deliberately not being
  polished during F1 and must be captured as a before/after F3 regression case.
  The blouse is an engineering baseline, not a production garment.
- **Gemini four-view hair pilot (H2b):** experimental local-evaluation-only
  donor rights (`LOCAL-EVALUATION-ONLY`, not commercial approval); open thin
  double-sided shell with residual minor scalp/ear clearance penetration
  (human female signed min −7.9 mm; dark elf −13.6 mm at pointed-ear region),
  small parting/forehead holes and jagged decimated strand tips; no scalp cap,
  secondary motion/collision or cloth simulation; local texture PNG ignored by
  Git with explicit missing warning.
- **Generated hair pilot (H2):** experimental local-evaluation-only donor
  rights (`LOCAL-EVALUATION-ONLY`, not commercial approval); open thin
  double-sided shell with decimated jagged strand tips; no scalp cap,
  secondary hair motion, chain collision or cloth simulation; bbox + nearest
  canonical head fit may need bounded corrections for extreme skull/ear shapes;
  local texture PNG ignored by Git with explicit missing warning.
- **Peasant donor (H0):** original Meshy file and local Hunyuan/Trellis/deskirt
  candidates are fused single-shell/single-atlas assets; no reusable separate
  tunic/apron/boots/lantern extraction was possible without major manual
  reconstruction. Revisit only with isolated garment donor plates or template
  authoring.
- **Animation store:** default persistent store
  `art/lab/character-studio/out/imported_animations/` is local/ignored;
  imported clip files are gzip JSON derived data, source FBX never copied.
  Corrupt/invalid files are skipped with warnings; read-only storage causes
  import HTTP 500 with explicit error.
- **Part schema migration:** modular parts now require canonical `asset_pack` +
  `topology_sha256`, explicit `commercial_status` and validated slots; older
  F1 prototype part manifests without these fields are rejected explicitly
  (the tracked blouse was migrated). `LOCAL-EVALUATION-ONLY` is restricted to
  experimental assets.


- **No IK controls/targets, pole controls, finger curl/spread controllers or
  twist helpers yet.** Basic FK and skinned deformation are validated first, as
  required. Equipment sockets are verified with attached proxy objects only;
  no prop/socket authoring workflow or collision review yet.
- **Phase F1 modular garment scope:** one real CC0 blouse/tunic is implemented
  and validated (strict MHCLO/OBJ/MHMAT import, fit/weight transfer/masks,
  browser controls/diagnostics, separate skinned GLB mesh); owner accepted F1
  as a working engineering prototype, but it is not the production shirt and
  its observed neckline/shoulder clipping is a recorded future F3 regression
  case (do not spend F1 time polishing the prefab blouse). It is skinned only:
  no cloth simulation, collision, secondary motion, garment-to-garment clipping
  checks or fit limits beyond canonical mapping; shoulder/elbow/crouch clipping
  and the conservative top-only mask (derived outfit omits the skirt so legs
  remain visible) require owner visual review. Local texture PNGs are ignored
  by Git and reported explicitly if missing; unknown/unlicensed parts are
  rejected. Full authoring weights (max 5 here) remain in Rust; GLB truncates
  to normalized strongest 4 and reports part four-influence error (~`2.2e-5 m`
  test pose). The Phase C basic undergarment preview remains a rough masked
  `helper-tights` shell (preview only, not a fitted library part/included in
  GLB). F2–F6 (hair, rigid equipment, secondary chains/cloth) are not started.
- **No hair mesh/texture** in the pinned core pack; no iris meshes/skin
  textures; eye tint is uniform eyeball tint. No facial capture/bones required
  for body-only.
- **Corrected deformation diagnostic findings (remaining review items):** fixed
  world-frame >90° normal counts were false alarms for legitimate elbow
  rotation (raw ~930/936 at 95° elbow, corrected local flips 0). Rotation-aware
  diagnostics found no degenerate triangles; remaining local flips/severe
  compression: knee bends ~8–10 flips, hip flex R 4 flips + 3 compressions,
  head turn 3 flips, deep crouch 68 flips + 8 compressions, self-intersection
  pairs above rest baseline (103) notably deep crouch 316 total. LBS retained;
  no DQS/twist/correctives without demonstrated visual need.
- **Phase E scope / importer status:** scrubbing/paused evaluation uses Rust;
  live playback uses Rust-fitted bind data + canonical weights and local browser
  LBS at display cadence with zero per-frame HTTP (parity verified vs Rust);
  standard Mixamo binary-FBX import + automatic retarget is implemented and
  validated (see section above); imports are session-local, binary FBX only,
  require standard Mixamo humanoid names/hierarchy and rotations + Hips
  translation, cap at 4,000 frames/64 MiB upload, and do not persist across
  server restart. Non-Mixamo skeletons, general FBX rigs, animation library
  persistence, V2BM captures comparison, animated GLB export, retargeting/
  gameplay root-motion extraction, manual editing/IK and final foot-contact
  correction are not implemented. Headless SwiftShader cadence (~30–40 Hz) is
  not hardware visual sign-off. Foot ground clearance in
  in-place walk: female `-0.0093..0.0152 m`, male `-0.0086..0.0117 m`,
  tall/slender `0.0105..0.0463 m` (float), short/stocky `-0.0270..0.0040 m`
  (penetration); fixed ground offset causes body-shape contact mismatch. Tall/
  short foot contact correction (foot IK or per-shape vertical offset policy)
  is a reported defect pending owner review. GLB export remains static posed
  geometry with 4-influence normalized weights; no animations in GLB yet. OBJ
  export writes posed skinned geometry when rig active but is unrigged.
- Reference FBX is the owner's rigged Walking (1) export; a separate neutral
  T-pose FBX was not provided. Rest/bind is the imported rest skeleton (A-pose),
  not animation frame zero. Walking source timing/frames are preserved in the
  tracked animation asset (30 keys @30 fps, duration 0.966667 s).
- Owner visual/real-GPU review remains required; automated checks and headless
  SwiftShader FPS are not hardware visual sign-off. Character Studio is not
  production game runtime or an approved renderer.

## Third-party

- `web/vendor/three.min.js` — Three.js r160, MIT licence; see
  `web/vendor/THREE-LICENSE.txt`. Bundled locally for offline use. No CDN,
  Node service, React, external fonts or runtime network calls are used.
- MPFB 2.0.18 / MakeHuman hm08 core data and metadata — software
  GPL-3.0-or-later (not linked/embedded); core mesh/target data CC0. The
  independent Rust code was written from public format documents, not
  translated from GPL source.
- Owner-provided Mixamo-rigged MPFB2 female FBX (`Walking (1).fbx`) is local
  read-only input; derived skeleton schema/weights are tracked with source
  hash/provenance. No Mixamo service/download or third-party runtime code used.
- Phase F1 blouse derived from locally installed MPFB 2.0.18 MakeHuman system
  asset `clothes/female_elegantsuit01` (explicit CC0 September 2020 header;
  source untouched). Derived text assets/provenance hashes are tracked; copied
  texture PNGs stay local/ignored.


### Animated GLB baseline (2026-12-19)

- **Animation panel Export animated GLB** downloads the selected clip with both
  `root_motion` and `in_place` named animations, fitted body, materials/textures,
  body mask and all equipped skinned parts. Live browser playback remains local
  (no per-frame HTTP); animated GLB export is an explicit on-demand server call.
- `POST /api/export?format=glb&animation=<id>&variant=both|root_motion|in_place`
  validates clip/variant, emits TRS joint nodes (no `matrix` on animated nodes),
  preserves source timestamps (30 keys @30 fps, 0.966667 s), sign-continuous
  normalized quaternions, explicit zero in-place root translation, root-motion
  stride and Hips translation, and returns animation count/name headers.
- Verified by Rust integration tests, Playwright download checks (130/130) and
  Blender 5.3 import/playback (`art/lab/character-studio/tools/verify_animated_glb.py`)
  on human-female blouse and dark-elf equipped fixtures: body max error
  `0.000260 m` (strongest-4 truncation), blouse `0.000091 m`, rigid hair
  `0.0000008 m`, root travel `1.463705 m` (in-place `0`), all at source timing.
  Local evidence: `art/lab/character-studio/out/animated_glb/`.


## Animation Studio workspace (initial layered experiment, 2026-12-19)

Launch the same server and open `/animation-studio` (also linked from the
Character Studio topbar). The focused workspace has separate sections for
full-body locomotion, upper-body actions, masks/priorities, timeline/scrub,
bone/pose inspection, equipment + procedural shield proxy, disabled
attention/focus placeholder and performance instrumentation. Live playback is
fully local after the initial bind/clips fetch (zero per-frame HTTP).

- **Reusable library:** `crates/pose-compose` (8 unit tests) – deterministic
  clip sampling, per-bone masks, priorities with deterministic tie-break
  (`priority`, `order`, id), override/additive blending, smooth envelopes,
  interruption-group fade, pure timeline evaluation, full-body suspending
  overrides, claim-aware constraint hooks, separate sampling/composition
  timing.
- **Demo (`walk_gesture_shield_v1`):** existing Mixamo Walking (in-place or
  root-motion) + original manually authored upper-body reach gesture
  (`manual_upper_gesture_reach_v1`) + shield raise/hold/lower
  (`manual_shield_raise_hold_lower_v1`) with procedural shield disc on
  `socket_shield.L`. Source files:
  `assets/animations/manual_studio_clips_v1.json`,
  `assets/animations/studio_demo_walk_gesture_shield_v1.json`.
- **Checks:** `bun art/lab/character-studio/tools/animation_studio_verify.js`
  (server on `--url`, default `CHARACTER_STUDIO_URL` or localhost:8788) passes
  **30/30** checks. Evidence: `art/lab/character-studio/animation-studio-verification.json`;
  screenshots under `art/lab/character-studio/out/review/animation_studio_*.png`
  and `art/preview/character-studio/`. Existing Character Studio suite remains
  **130/130** checks. New Rust integration test covers world-space foot paths,
  root-motion, deterministic scrub/loop/replay, priority/interruption,
  full-body suspend, tall-body proportion, separate timings and HTTP endpoints.
- **Measured parity/behavior:** Rust/JS max quaternion angle `5.2e-8 rad`,
  joint head `6.0e-8 m`, socket `4.4e-16 m`, body/part positions exact, claims
  and active layers equal. World-space root/pelvis/leg/foot joints and all
  6,096 lower-body-weighted canonical vertices match solo locomotion with zero
  drift in-place and root-motion across human female, dark elf, tall/slender
  and short/stocky. Backward scrub/replay exact; loop wrap ≤`2.1e-15`
  quaternion component; pause stable. Separate stage timings are shown in the
  workspace and returned by `/api/studio/evaluate`.
- **Current stop gate:** owner visual review of the initial layered experiment.
  Attention/gaze/IK solvers, directional locomotion library/backflip/hand/face
  preview, manual keyframe/contact correction, layered GLB export, interactive
  input preview and combat gait comparison are intentionally not implemented
  in this milestone. Known walk foot-contact limitation remains. No production
  game or artwork change.


### Attention/focus + hand contact IK (2026-12-19)

- Workspace section 6 is now active: enable/disable procedural attention;
  profile select (`upper_body`, `head_neck`, honest unavailable `eyes_only` –
  no eye bones in LAS Humanoid v1); X/Y/Z target fields and presets
  (front/right/left/above/behind/reset); draggable orange target gizmo in the
  viewport independent of camera/orbit; deterministic auto-orbit target,
  reaction delay, dead zone, cone half-angle and max yaw/pitch; status line
  with yaw/pitch, applied/skipped claimed joints, clamp/dead-zone flags and
  notes. `upper_body` distributes Spine1 .12 / Spine2 .18 / Neck .25 / Head
  .45; `head_neck` uses Neck .35 / Head .65. Claimed joints are skipped unless
  the winning layer sets `allow_constraints`.
- Hand-relative contact IK: enable right-hand contact to a Head-local anchor
  (editable offset + weight), using analytical two-bone IK with reach clamp
  and wrist/target error reporting; skipped as a whole chain when any solved
  arm bone (UpperArm/ForeArm/Hand) is claimed without permission.
- New hooks/controls are mirrored in `web/pose_compose.js` and
  `/api/studio/evaluate`; playback remains zero per-frame HTTP. Performance
  table reports a separate `constraints` stage in addition to clip sampling,
  pose composition, FK, skinning and socket updates.
- Verification `animation_studio_verify.js`: **44/44** checks pass (new Rust
  integration test; `pose-compose` 10 unit tests; Character Studio 5 unit + 27
  integration tests; existing browser suite 130/130). Evidence/screens:
  `art/lab/character-studio/animation-studio-verification.json`,
  `out/review/animation_studio_attention_target.png`,
  `out/review/animation_studio_shield_attention_ik.png` and preview copies.
- **Current stop gate:** owner visual review of attention/focus + contact IK.
  Shield-aim IK separation, manual FK/IK keyframe authoring, contact
  correction, combat overrides/full-body visual demo, interactive input
  preview, layered export and V2BM remain future gates. Reaction timing is a
  deterministic target-track delay, not stateful smoothing.


### Directional locomotion + independent gaze/shield/hand targets (2026-12-19)

- **Directional locomotion (section 1):** continuous actor-local velocity
  `(vx right, vy forward)`; direction `atan2(vx, vy)` (0° forward, 90° right),
  gait phase advanced by integrated distance / `1.46370554 m` stride across
  velocity keys, shared phase sampled from 4-cardinal or 8-directional
  phase-aligned clips with smoothstep angular blending and 360° wrap. Eight
  validation cycles are deterministically derived (no new artwork) into
  `assets/animations/directional_locomotion_derived_v1.json.gz` by
  `art/lab/character-studio/tools/derive_directional_locomotion.py`; every
  clip/template is labelled `derived_placeholder_validation` (not finished
  combat animation). Families `civilian`, `shielded`, `two_handed`,
  `dual_wielding` supply validation hold overrides (priority-10 arm claims,
  optional per-slot clip overrides, `allow_constraints`) and procedural
  shield/staff/dual-dagger proxies. Controls: family/mode selectors, draggable
  circular direction dial, direction number, speed m/s, velocity/weights/
  phase/status readouts.
- **Independent target tracks (section 6):** deterministic target-track
  smoothing (`τ`, fixed lookback exponential average; static targets unchanged,
  loop/scrub deterministic) for attention; independent shield-hand target
  (left-arm 2-bone IK; world position with draggable teal gizmo or Head-relative
  offset; weight) separate from the orange gaze gizmo and right-hand contact
  IK. All are claim-aware (`allow_constraints`) and mirrored by the local JS
  evaluator; live playback remains zero per-frame HTTP.
- **Verification:** `animation_studio_verify.js` **72/72** checks pass
  (Rust/JS parity max `5.2e-8 rad` / `6.0e-8 m` head; 4-vs-8 cardinal
  `<1e-6 rad`; 359°↔1° seam pose `0.00310 rad` / phase diff 0; speed-key phase
  step `0.00218569` vs expected `0.00218623`; 180°/s turn max step `0.1844 rad`;
  forward contact coverage 1.0, mean stance slide `0.00263 m/sample`; families
  claims/proxies/action override parity; diagonal independent target errors
  `<1e-15 m`; smoothing lag `0.0641 m`, loop diff 0; local p50/p95 `4.9/6.6 ms`
  headless SwiftShader). Rust tests: `pose-compose` 13 unit; Character Studio
  5 unit + 29 integration; workspace tests, clippy `-D warnings`, fmt and
  grey_hall zone check pass. Artifacts:
  `out/review/animation_studio_directional_diagonal.png` and
  `out/review/animation_studio_independent_shield_target.png` (+ preview
  copies) and `art/lab/character-studio/animation-studio-verification.json`.
- **Stop gate:** owner visual review pending. Derived cycles are validation
  placeholders without contact correction; no authored combat gait, manual
  FK/IK keyframes, interactive preview, layered export or V2BM. No new artwork,
  production game, canonical skeleton/topology or source clip change.


### Manual animation authoring, equipment orientation & contact correction (2026-12-19)

- **Authoring workspace (section 7):** load/edit original
  `authored_sword_attack_v1` (tracked JSON, 6 keyframes/30 fps/1.0 s:
  ready/windup peak/strike/follow-through/recovery/ready end). Controls:
  preview as independent keyed layer (priority 60, root excluded, suspends
  locomotion during preview), frame slider/step, keyframe selector,
  insert/duplicate/delete, step/linear/smoothstep interpolation, label,
  anatomical region buttons, viewport joint picking, local FK XYZ Euler,
  right-hand/shield target fields + draggable magenta/teal gizmos, keyframed
  foot-contact markers/anchors, undo/redo (Ctrl+Z/Y) and save/reload to the
  separate local authored store. Imported/tracked animations are never
  modified.
- **Equipment & contact (section 8 + section 6):** editable sword/shield grip
  local translation/rotation, shield-facing target, procedural sword/shield
  proxies driven by equipment evaluation; global IK/shield orientation/facing
  fields with separate positional/rotational error diagnostics and bounded
  max rotation; claim-aware; timeline contact markers + enabled/max
  corrections with Hips grounding and optional leg-IK anchor lock, preserving
  root policy, gait phase and upper-body action.
- **Verification:** `animation_studio_verify.js` **92/92** checks pass:
  authored/contact/equipment Rust/JS parity true (head `5.8e-8 m`, pose exact),
  authored right-hand pos/rot error `5.8e-16 m`/`1.7e-6°`, shield
  `8.5e-16 m`/`~8.5e-7°`; keyframe edit/undo/redo exact, step vs linear
  in-between diff `0.240`, 5° wrist clamp pos `2.9e-16 m` vs rot `154.27°`;
  anchor slide `25 mm → ~0`; multi-body directional contact ground error mean
  `0.0320 m → ~0` with root/phase/upper-body/claims unchanged; save/reload
  persists and delete override restores tracked original; local p50/p95 total
  `3.3/5.5 ms` headless SwiftShader. Rust: `pose-compose` 14 unit;
  character-studio 5 unit + 30 integration; workspace tests, clippy
  `-D warnings`, fmt and grey_hall zone check pass. Artifacts:
  `out/review/animation_studio_authored_{windup,strike,recovery}.png`,
  `out/review/animation_studio_authoring_panel.png` (+ preview copies) and
  `art/lab/character-studio/animation-studio-verification.json`.
- **Historical stop gate (superseded by CA1 below):** manual authoring
  checkpoint evidence retained above; CA1 retiming/windows/events are now
  implemented below. Authored combat gait, interactive preview/export and V2BM
  remain future work. No artistic asset generation, canonical skeleton/topology
  change or production gameplay/renderer/network change.


### CA1 combat authoring & manual-authoring usability (2026-12-19; historical, superseded by CA2 below)

`/animation-studio` section 9 implements Combat Authoring gate CA1 over the
immutable `authored_sword_attack_v1` source clip using the versioned
`attack_definition_sword_slash_ca1_v1.json` definition. Independently editable
windup/strike/(optional recovery) durations drive a monotonic piecewise-linear
source-to-attack retiming map without editing source keyframes; the documented
`0.7 s + 0.4 s = 1.1 s → 0.7 s + 0.3 s = 1.0 s` retime is demonstrated with
source/retimed seconds and frames, actual per-segment playback speed, arbitrary
retiming markers, editable active/cancel/recovery windows and one-shot
impact/sound event markers. Scrub/step/play/pause/cancel/replay are
deterministic; events cross once on forward playback and never on scrub/pause.
Attack definitions save/reload through a separate versioned store
(`GET/POST /api/studio/attack-definitions`,
`POST /api/studio/attack-definitions/delete`), including CA2 collision shape /
sweep data fields marked `interface_only_ca1` with
`collision_evaluation_implemented=false` (no hit detection, damage or GAS).

Bounded manual-authoring usability fixes: quick shoulder/elbow/wrist bone
buttons + direct viewport selection, labeled viewport gizmos distinguishing
solid interactive DRAG targets from dashed informational markers, a gold
authored-keyframe vs dashed interpolated-sample frame strip and explicit
summary (6 authored keys at 0/8/14/18/24/30 vs 25 interpolated samples out of
31 frames), intuitive Insert/Replace/Duplicate/Delete actual authored keys, and
common controls separated from collapsible advanced settings/diagnostics. The
machine-readable authored-animation format is documented in
`docs/animation-studio.md` and validated on save/evaluate in Rust and browser.

Verification: `bun art/lab/character-studio/tools/animation_studio_verify.js`
passes **107/107** checks (evidence
`art/lab/character-studio/animation-studio-verification.json`; new screenshot
`animation_studio_combat_authoring_ca1.png`). Rust: new integration test
`animation_studio_ca1_combat_authoring_retime_events_and_http`; `pose-compose`
15 unit, character-studio 5 unit + 31 integration; workspace tests, clippy
`-D warnings`, fmt and `grey_hall` zone check pass. The legacy Character Studio
browser suite repeated under host load average ~12–24 passed all 128 functional
checks then retained a failed HTTP performance check (`total_p95` `115.2 ms` vs
unchanged `100 ms` threshold; Rust p95 `4.29 ms`), logged in
`art/lab/character-studio/out/review/legacy_http_perf_failure_2026-12-19.log`.
Owner visual review of CA1 + usability remains pending; CA2 solver, CA3
integrated export and production combat are not started.


### CA2 offline collision authoring, sweep evaluator & target mannequin (2026-12-19)

`/animation-studio` section 10 implements Combat Authoring gate CA2 as an
**offline collision-authoring experiment** over the final composed FK/IK and
equipment proxies (no UI/renderer/network/mesh-skinning coupling in the
collision math; no production hit detection, damage, GAS or environment
physics).

- **CA1 review fixes:** active windows are explicitly half-open
  `[start,end)` everywhere (sample/window flags, shape windows and sweep
  contact eligibility); sweep paths include exact boundary poses to resolve
  crossings before `end`. One-shot event scheduling fires exact start-boundary
  events once via `AttackEventLedger.start`, forward crossings over
  `(from, to]` (end inclusive), prevents duplicates across overlapping/replayed
  intervals, and cancellation disables future events, collision eligibility and
  sweep queries (`samples/queries = 0`). Attack definitions require
  `source_revision` and canonical FNV-1a-64
  `source_content_fingerprint`; stale/missing fingerprints are rejected by
  Rust and browser validation. The validation attack's active collision
  interval was aligned to measured sword motion (`source [0.3,0.8)` frames
  9–24) instead of illustrative labels.
- **Editable shapes & attachments:** sphere, capsule and oriented box volumes
  with enabled, role (`attack_volume`/`hurtbox`/`block_volume`/`world_proxy`),
  dimensions, local translation/orientation, active source windows,
  `swept`/`instant` event modes, one-shot flag and instant time. Attachments
  support final posed joints, raw named sockets and equipment sockets with
  grip/shield-facing transforms. Tracked example: blade capsule + disabled
  one-shot impact sphere attached at `socket_grip.R`; attacker shield block box
  at `socket_shield.L`.
- **Offline sweep evaluator:** Rust `collision.rs` + browser mirror evaluate
  active windows independently of render FPS with adaptive subdivision on
  translation and rotation thresholds (`sample_spacing_m`,
  `max_rotation_per_step_deg`, bounded `max_substeps`/window), primitive
  sphere/capsule/box intersection geometry in reusable `pose-compose` (+ JS
  mirror), contact-time bisection refinement, block-before-hurtbox tie policy,
  target-level per-instance hit ledger/duplicate suppression, instant one-shot
  volumes, dense-reference comparison (8× spacing / 4× rotation / bounded
  substeps) and honest budget-exhaustion reporting. Results report contacts
  (time/source time/position/normal/penetration), sample/query/refinement/
  substep counts, budget exhaustion, solve cost, sweep samples/paths and
  ledger keys. `render_fps` is echoed only as ignored metadata; results are
  identical at 15/30/60/144 fps. New endpoint `POST
  /api/studio/collision/evaluate`; browser local evaluator maintains parity
  with identical contact/query/sample counts and contact positions within
  `~5e-10 m`.
- **Target mannequin & controls:** procedural proxy (lower/torso boxes, head
  sphere, optional shield block box) with position, yaw, height/width scale,
  crouch, shield blocking and linear velocity. UI provides scenario presets,
  overlay toggles, shape cards, accuracy controls, diagnostics and rendered
  actual shapes, target proxies, ghost sample points, base/tip sweep paths and
  contact points with normals. Demo scenarios: sword contact, reach miss,
  crouch pass-over, shield interception (`blocked` at shield before torso),
  moving target (stationary miss vs moving hit), narrow fast swing, one-shot
  impact sphere and repeated-hit prevention via `already_hit_keys`.
- **Verification (`animation_studio_verify.js`, 116/116):** CA1 review checks
  pass (half-open boundaries, exact start/end/adjacent events, duplicates,
  cancellation, fingerprint tamper rejection, source immutability); CA2 UI/edit
  checks pass including joint-attached world transform matching posed
  `mixamorig:Spine2` and windows add/delete; seven scenario local/Rust parity
  checks pass with dense-reference agreement true (contact hit `0.402992 s`,
  shield blocked `0.382481 s`, reach/crouch miss, moving hit, narrow hit
  `0.41322 s`, instant hit `0.55 s` with 3 samples/3 queries); repeated ledger
  gives 0 new contacts / 1 previously-hit suppression (30 duplicate sweep
  contacts suppressed in first run); budget override `max_substeps=2` reports
  exhaustion with 3 samples/9 queries/2 substeps; 15/30/60/144 fps produce
  identical 262 samples/758 queries/247 substeps and contact
  `0.4029919386 s`; overlays report 2 attack shapes, 3 target shapes, ghosts,
  2 paths and contacts visible. Local stage profile p50/p95 total `3.0/4.8 ms`.
  Local evidence: `art/lab/character-studio/animation-studio-verification.json`;
  screenshots `animation_studio_combat_authoring_ca2.png`,
  `animation_studio_ca2_contact_sweep.png`,
  `animation_studio_ca2_crouch_miss.png`,
  `animation_studio_ca2_shield_block.png` (+ preview copies).
- **Rust/tooling:** new integration test
  `animation_studio_ca2_collision_sweeps_scenarios_reference_and_http` and
  updated `animation_studio_ca1_review_fixes_retime_fingerprint_events_and_cancel`;
  `pose-compose` 16 unit, character-studio 5 unit + 32 integration; workspace
  tests, clippy `-D warnings`, fmt and `grey_hall` zone check pass.
- **Legacy Character Studio suite repeated under host load:** all 128
  functional checks passed on a clean isolated store, then the retained HTTP
  performance check failed (`total_p95 106.9 ms` vs unchanged `<=100 ms`;
  Rust p95 `3.79 ms`; load average ~20), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2.{log,json}`. Threshold
  not relaxed.
- **Stop gate:** owner visual review of CA2 + CA1 review fixes pending; CA3
  integrated preview/export, authored combat gait library, production combat
  and GAS/environmental physics remain unstarted.


## Independent actor-facing preview (CA3 follow-up, 2026-12-19)

Bounded offline authoring support only; no production movement, combat, GAS,
renderer/network, canonical skeleton or artistic animation changes. Owner
visual review remains the stop gate before F2.

- `ActorFacingConfig`/`ActorFacingResult` (Rust + JS mirror) adds a rigid
  actor world transform `Rz(-yaw)` about `actor_position` applied once after
  FK/skinning/sockets/equipment/joint heads/parts/attack collision shapes.
  Local composed pose and claims stay actor-local; world gaze/body/shield/
  weapon targets convert into solver space; authored targets/contact anchors
  stay local; target mannequin and environment stay world. Modes: `gaze_only`,
  `target_facing` (default interactive combat; WASD actor-local) and
  `travel_facing` (world movement input; local gait conversion; independent
  gaze). Turn styles: immediate player yaw or rate-limited smooth NPC yaw on
  the shortest 360° arc via deterministic `previous_yaw_deg`/`turn_dt_s`
  state with preserved gait phase. Coincident/lost targets flag and fall back
  to base yaw. `DirectionalLocomotionConfig` adds `movement_frame` and
  `actor_yaw_deg`; results add `world_velocity`/`world_direction_deg`.
- Section 6 has actor-facing controls, independent body/gaze/shield/weapon
  targets (including world-mode IK + gizmo) and shared-target convenience;
  section 11 defaults to target-facing and follows the target mannequin;
  viewport shows blue actor-facing arrow, green world-movement arrow and orange
  gaze ray. `/api/studio/demo`, `/api/studio/evaluate`,
  `/api/studio/collision/evaluate`, `/api/studio/export` carry
  `actor_facing`/`actor_facing_override`; export frames include `actor_facing`
  and in-place root stripping subtracts the rotated world shift.
- Verified: `animation_studio_verify.js` **141/141** checks (134 retained + 7
  actor-facing); 8-angle Rust/JS parity max q `4.21e-8 rad`, head `5.79e-8 m`,
  socket `7.77e-16 m`, local invariant `5.16e-8 rad`; smooth travel 0→90° at
  120°/s dt 0.1 s → 12° with phase 0.5 equal immediate, 350°→10° wrap → 2°;
  off-center interactive `[0.5283,1.1332]` target yaw `24.995°`, local strafe
  `90°`, world dir `114.995°`, upper-body attack lower-body unchanged
  (`lowerQ 5.16e-8 rad`, `lowerH 0`), live/local/Rust sweep hits at `0.403` /
  `0.402504 s`, parity q `2.98e-8 rad`; export HTTP actor frames + rotated
  in-place root shift. `pose-compose` 20 unit, `collision.rs` 6 unit,
  character-studio 11 lib + 35 integration; workspace tests, clippy
  `-D warnings`, fmt and `grey_hall` zone pass. Artifacts
  `animation_studio_ca3_followup_actor_facing_angles.png`,
  `animation_studio_ca3_followup_actor_facing_strafe_attack.png` + angle
  frames and verification JSON. Owner visual review pending; stopped before F2.
