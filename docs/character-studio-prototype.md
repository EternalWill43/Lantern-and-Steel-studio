# Character Studio — independent Rust browser editor

> **Native 3D integration notice (2026-12-19):** D42 approves native real-time
> 3D characters in the Vulkan client and supersedes the earlier "no production
> renderer change" boundary for the staged R3D programme. R3D-1 consumes an
> existing GLB export as a bounded proof only; this document's Character Studio
> technical evidence, gates, F2–F6 work and provenance remain unchanged, and no
> studio pipeline or artwork change is authorized by R3D-0/R3D-1.
>
> **Retirement note (2026-12-22):** disposable generated previews and
> historical intermediate outputs under retired `art/preview` /
> `art/lab/character-studio/out` paths were archived. The current Studio
> authoring content, saved custom models, equipment presets, canonical rig/
> bodies, selectable parts/pigments and required validation fixtures remain;
> see [Development hygiene](development-hygiene.md).


**Production workflow direction (2026-12-21):** [MEC](modular-equipment-production.md) uses Character Studio for reusable part assembly, fitting, customization, animation and validation rather than individual artistic generation. Initial A/B shell and mask proof only; no new studio features or broad artwork authorized.

Owner request, 2026-12-18. Build an independent Rust character editor with a
simple panel that the owner can open directly in a browser and use to verify
real character customization. PSO2's fine-grained editor is the long-term
quality reference, not a request to copy its UI, models or assets.
First prove a female human can become a blue-grey, pointed-eared dark elf
without regenerating the mesh, losing morphs or changing vertex identity.
This document is an implementation handoff, not an implementation claim.
See [D32](design-decisions.md#character-studio) and
[LAS Humanoid v1](humanoid-rig-standard.md). D31 records the earlier rig/rendering prototype direction; D32 records the
editor and Mixamo-based rig revision. Do not infer a production renderer change from
this editor.

**Revision, 2026-12-18:** the owner reports A/B working and approves the
Phase C/D/E refinements below. The Mixamo-rigged MPFB2 female is the skeletal
reference, not the anatomical master. See the revised [rig contract](humanoid-rig-standard.md).

**CS-06R progress:** Stages 1–4 engineering stages implemented: grip/equipment/
layer, cloth/secondary playback and contact, constrained QEM reduction with
the actual Geometry optimization panel, and offline dynamic interchange (see
[Stage 1](character-studio-modular-parts.md#cs-06r-stage-1-anatomical-grip-and-exterior-layering-2026-12-20-local-checkpoint),
[Stage 2](character-studio-modular-parts.md#cs-06r-stage-2-cloth-and-secondary-playback-synchronization-and-contact-2026-12-20-local-checkpoint),
[Stage 3](character-studio-modular-parts.md#cs-06r-stage-3-constrained-qem-reduction-and-geometry-optimization-panel-2026-12-20-local-checkpoint),
[Stage 4](character-studio-modular-parts.md#cs-06r-stage-4-offline-dynamic-interchange-2026-12-20-local-checkpoint)).
Owner visual/target review is pending; no production artwork or runtime
LOD/physics/consumer authorized. Exact review steps are below.
**CS-06U progress:** Stages A and B are implemented on `wip/character-studio`
(`checkpoint-character-studio-cs06u-performance`,
`checkpoint-character-studio-cs06u-authoring`): headed playback diagnosis/
fix (measured walking 13.54 → 143.74 FPS on RTX 3070 with 0 long tasks and 0
per-frame HTTP), manual equipment/hand authoring with numeric+gizmo parity,
versioned shared item presets, corrected sword/shield review fixtures,
GLB/Blender parity, and cloak-free review recipes while preserving the
experimental opt-in cloak. See
[Stage A](character-studio-modular-parts.md#cs-06u-stage-a--playback-performance-diagnosis-and-fix-2026-12-20-local-checkpoint)
and
[Stage B](character-studio-modular-parts.md#cs-06u-stage-b--manual-equipmenthand-authoring-fixture-alignment-and-cloak-deferral-2026-12-20-local-checkpoint).
Owner visual review is pending; no final artistic hand/shield posture,
production art, runtime LOD/physics/consumer or D41 change is implied.
**Current Phase F review:** F3–F6 engineering checkpoints exist; the
[owner acceptance follow-up](character-studio-phase-f-acceptance.md) governs remaining grip/layering,
cloth playback/contact, reduction preview/quality and dynamic
interchange issues before the final artistic pass. The original
post-F6 Astra handoff remains a proposed downstream scope, not a
claim that these gates have passed.

**Latest owner review:** [CS-06U usability/performance follow-up](character-studio-phase-f-acceptance.md#7-owner-re-review--manual-equipment-authoring-and-viewport-performance) requested fixing the reported
~17 FPS movement preview and adding precise manual equipment/hand
authoring. Engineering stages are now complete and release 8787 serves the
CS-06U build; owner visual review of the corrected sword, shield placement,
manual hand pose, presets and cloak-free recipe remains pending. Cloak
refinement remains deferred until meaningful garments exist; CS-06R
experimental solver/cache/fixtures are preserved but opt-in only. No new
artistic or runtime authorization.

## 0. Scope and ground rules

Read AGENTS.md, current implementation status, decisions, roadmap, this
document, the humanoid rig contract and [mocap handoff](mocap-prototype.md).
Inspect local checkout and existing Pose Studio/asset-review tooling if
present. Preserve working files and do not reset the tree. Work in an isolated
directly on `main` in the primary checkout (or clearly isolated tool
directory inside it; no topic branches/worktrees under D51). No changes to gameplay,
server, movement, player UI, production renderer, existing animation tools or
asset defaults. Character Studio is a development tool, not a game feature.
It must remain useful whether the final game uses sprites or low-poly 3D.
Rust/Vulkan restrictions on the game remain intact; a browser-only preview
using WebGL is not a new game renderer. No Blender or Python required to run
the editor; offline reference generation for tests may use existing MPFB2.
Do not fork or embed MPFB GPL code into the independent application.
No cloud service, account, paid dependency, AI inference or GPU model
download required. Use locally available MPFB installation or pinned public
release data; never overwrite the original asset store. No remote pushes
unless owner authorizes. Follow AGENTS.md checks before commits; report
actual output, failures, missing inputs and owner review.


### Equipment Studio (`/equipment-studio`)

Equipment Studio is an experimental progressive equipment authoring front end
on the same consolidated Character Studio (implemented on `main` under D51).
It imports an owner Character Studio config (owner `dark_elf_female.json`
bundled), evaluates unposed anatomy, exports versioned anatomical JSON v1
(see [anatomy schema](equipment-studio-anatomy-v1.md)), edits/regenerates/
replaces/hides/removes individual Asset Generator JSON recipe pieces
independently, provides per-piece material/dye controls, clip playback,
diagnostics and assembly save/load plus derived GLB and offline authoring
bundle downloads. The default demonstration is the owner's dark elf linen
tunic with surface-conforming shoulder straps constructed against the
evaluated body surface and validated with per-component clearance fitting;
plain tunic/bracers fixtures remain minimal engineering demos, not an outfit
or artistic acceptance. Full details, APIs and limitations:
[Equipment Studio](equipment-studio.md). Owner review is the next gate; no
gameplay/server/runtime/canonical asset changes are implied.

## 1. Deliverable and architectural choices

Suggested workspace member tools/character-studio (crate character-studio;
inspect workspace conventions first). Rust owns all asset import, mesh
evaluation, parameter rules, validation, persistence, fitting and export.
Use a small localhost HTTP server (Axum/Tokio are suggested, reuse existing
compatible dependencies when sensible), Serde JSON and sparse data-oriented
arrays. Browser panel is plain HTML/CSS and minimal JavaScript, a presentation
client only. Use a locally bundled Three.js WebGL viewer or an equivalent
small viewer with verified license. WebGL is chosen for desktop browser
compatibility; no requirement for WebGPU. Do not reimplement morph arithmetic
in JS; Rust is the single geometry authority. No React, Node service, remote
CDN, external fonts or online runtime requests. A build-time JS package
dependency for the viewer is acceptable if pinned and reproducibly bundled.
Keep third-party notices. Use versioned APIs. No separate GUI toolkit or
embedded Blender. Do not implement a second game engine.

Current launch procedure from the single primary checkout (D51):
```sh
cd /run/media/zach/Games/lantern-and-steel
scripts/cargo-cache.sh linux-x86_64-release build --release -p character-studio
# stop any existing Studio process safely before replacing it
scripts/launch-studio.sh 127.0.0.1:8787
```
This one cached release process serves Character Studio (`/`), Animation
Studio (`/animation-studio`), Asset Generator (`/asset-generator`), Dark Elf
Fighter (`/fighter`) and Equipment Studio (`/equipment-studio`), with the
canonical MPFB data, preserved CS07 stores
and `art/preview/character-studio/cs07/motion`. The server binds loopback only
by default, has no public exposure/firewall change, and serves HTML and API
from the same origin. No arbitrary filesystem paths or shell commands from
requests; allowlisted asset IDs, strict request size limits, path traversal
rejection, bounded decompression, finite numeric validation, same-origin write
checks, no permissive CORS. Only read the configured asset root and write
configured output directories if needed. Prefer JSON/GLB browser downloads and
explicit file-picker import for user saves. Do not create separate Studio
source checkouts, branches or worktrees.

Proposed structure:
```text
tools/character-studio/
  Cargo.toml
  src/{main,assets,obj,target,catalog,macro_model,morph,preset,export,api}.rs
  web/{index.html,style.css,app.js,vendor/}
  tests/fixtures/
  README.md
art/lab/character-studio/
  manifest.json
  custom_targets/
  presets/
  results.md
  out/                        # local and ignored
```
Adapt layout without gratuitous abstraction. Avoid copying game assets into
multiple trees. Keep source code, small original fixtures, configs, tests,
license manifest, and compact review evidence tracked; large vendor data,
builds and generated meshes local/ignored. Don't commit third-party data
without appropriate license and explicit owner scope.

## 2. Upstream data: inspect before implementing

Authoritative references:
- https://github.com/makehumancommunity/mpfb2
- https://static.makehumancommunity.org/about/license.html
- https://static.makehumancommunity.org/mpfb/faq/build_other_chargen.html
- https://static.makehumancommunity.org/mpfb/docs/assets/concept_basemesh_and_helpers.html
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/fileformats/target.md
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/fileformats/target_metadata.md
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/services/targetservice.md
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/services/humanservice.md

Upstream documents core graphical assets (base mesh, targets, skins) as CC0;
software is GPL. Independently write Rust from public format specifications,
reuse verified CC0 data, do not translate GPL implementation line-by-line
or link/embed MPFB code. Third-party/community packs and external textures
may have different licenses. Record actual per-pack source, revision/hash,
license, original path, bytes and checksums. If a packaged release contains
assets absent from the source checkout, use that release or installed addon;
do not fabricate missing targets. Discover actual paths rather than assuming
the clone contains generated resources. Pin revision/release and preserve
manifest. Do not claim all installed user assets are CC0.

Asset pack must contain hm08-compatible base mesh (OBJ or documented
equivalent), original vertex order, face groups, UV indices, target data
(.target, .target.gz), target metadata and macro metadata. Record exact
counts, group list, units, axis mapping, topology fingerprint and source
hash. Source may include joint and garment helpers not meant to be visible;
keep them in the canonical geometry so that later skeleton/clothing fitting
works. Hide by explicit face-group masks; never delete/reorder helper
vertices before evaluating targets. Inspect actual eye, teeth, tongue,
eyelash and body groups; render a coherent figure and identify missing
separate assets honestly. Use neutral opaque testing undergarment or
appropriate preview material, not baked skin markings for clothing.

### OBJ and target parser

Parse positions in file order, UVs and face-corner indices independently,
groups/material assignments and polygon topology; handle OBJ 1-based
indices and supported negative indices explicitly, triangulate consistently.
Do not weld, deduplicate, decimate or reorder canonical source vertices.
Render mesh may duplicate vertices at UV seams: preserve explicit
render_vertex -> canonical_vertex map, propagate positions and normals;
keep smooth normals across intended continuous surfaces. Preserve
source face IDs and topology hash. Check bounds and winding after basis
conversion. Reject mismatched base/target fingerprints rather than applying
to arbitrary FBX/GLB exports.

Target files are sparse indexed displacements; documented zero-based
vertex IDs. Accept blank/comment lines, plain and gzip files, finite signed
floats; cap expanded size, reject malformed/out-of-range indices and
duplicates unless a documented explicit policy. .ptarget is for a child
mesh, not the body; exclude from body catalog. The MPFB format document
describes axis order and sign relative to Blender; do not blindly treat
columns as Blender XYZ or divide by ten twice. Establish one canonical
metre-scale right-handed basis compatible with the LAS rig (+Z up, +Y
forward, +X right) using known reference landmarks. Verify OBJ positions and
target offsets through the same linear transform (translation only for
positions); browser viewer convention and GLB basis handled explicitly.
Record scale and axis conversion, use MPFB oracle (see section 7) to check
actual offsets. Keep original vertex IDs for morph application and helper
fitting. No global rescaling/recentering on each slider update.

## 3. Morph model, catalog and character state

Core geometry evaluation:
  P[i] = P0[i] + sum(weight[t] * delta[t,i])
where P0 is the immutable neutral mesh, and resolved weights include macro
and detail targets. Rebuild from base every evaluation initially, not by
accumulating slider deltas. Store flat/contiguous arrays and sorted sparse
targets; deterministic evaluation order. No cumulative drift; do not
modify shared P0. Compute render positions, normals and bounds after
morphing. Reject non-finite outputs and report degenerate geometry.
Weights are not guessed from target filenames alone.

Read target.json categories/labels/side flags/opposites from actual
version. Opposite pair sliders -1..+1: positive uses positive target,
negative uses negative target at abs(value), zero uses neither. One-sided
targets 0..1. Symmetric editing sets L/R appropriately; support unlink and
independent side sliders where matching assets exist. Stable internal
IDs, human-readable display labels, search/filter and expandable body
regions. No fake slider: resolve target existence and affected vertices;
report unavailable controls or omit with explanation. Provide target
coverage report (sections/categories/resolved/missing/unsupported).
Custom targets are separate versioned data with manifest and matching
topology, not edits to upstream files.

Macro traits (sex/gender blend, age, weight, muscle, height, proportions,
etc.) use macro.json and documented interpolation across component bases
and combinations; they are not independent arbitrary signed detail
targets. Inspect actual metadata and required target combinations.
Implement and test macro resolver in a separate phase; no silent
approximation that mislabels a macro. First milestone can use a fixed
verified adult female macro configuration computed independently from
a resolved target-weight manifest exported by a one-time MPFB reference
or from a validated Rust subset. Keep original hm08 base and weights
explicit; do not flatten into a reindexed mesh. If only fixed macro
is supported, label it and disable unsupported macro sliders. Phase 2
requires real adjustable height/weight/muscle and other supported
macro traits with parity tests. Use adult preset bounds in first tool;
fantasy races are LAS presets, not aliases for MakeHuman ancestry macros.
Support corrective combinations where upstream metadata requires them;
unsupported rules remain explicit. Keep face expression tracks separate
from neutral facial anatomy.

Character JSON version 1 (illustrative, actual IDs from asset pack):
```json
{
  "schema_version": 1,
  "asset_pack": "hm08-<pinned-revision>",
  "topology_sha256": "<verified-hash>",
  "name": "Dark elf test",
  "preset": "dark_elf_female",
  "macro": {"adult_female_profile": 1.0},
  "detail": {"ear_point.L": 0.8, "ear_point.R": 0.8},
  "materials": {"skin_srgb": "#566478"},
  "parts": {},
  "rig": null
}
```
Use actual verified macro schema rather than literal illustrative keys.
Separate authored sliders from resolved target weights and evaluated geometry.
Preset is provenance/default parameters, not a destructive operation.
Persist stable IDs, exact finite values, asset pack hash, and optional
rig/part IDs. Preserve user edits when saving. Load/validate version and
asset identity; reject incompatible saves with explanation, not silently
substitute a mesh. JSON save/load, undo/redo, reset individual/all,
explicit preset apply (confirm destructive reset), deterministic output.

## 4. Browser panel — owner verification is the first gate

One page with large interactive shaded 3D viewport plus left/right
collapsible panels. User must be able to rotate, pan and zoom, choose
front/side/back, frame face or whole body, toggle wireframe and optionally
helper/joint overlay, reset camera. Neutral studio lighting, floor grid,
perspective or orthographic toggle, no automatic camera motion obscuring
changes. Show mesh vertex/triangle counts, loaded asset/version, last
evaluation ms, active target count, warnings and loading indicator.
Use stable camera framing as body changes, intentional fit only.
Display a real mesh, not pre-rendered screenshots, silhouette SVG or
a generic procedural humanoid. Preview must work offline after assets
are imported. Handle WebGL unavailable with explicit diagnostic.

Controls: preset picker (Human female / Dark elf female first); skin
color picker and swatches; search; grouped actual morph sliders with
numeric value/reset and bilateral lock. First working detail subset:
nose width/length, jaw/chin, eye spacing/shape, ear size/angle,
at least one body detail (e.g. shoulder/waist), pointed ears custom
target, skin hue. Expose all supported metadata-driven detail categories
after proof, not just a hard-coded demo. Sliders must deform the actual
mesh at runtime. For nose/ears etc use actual verified IDs, not invented
names. Human preset and dark elf preset use same topology and share
same canonical target catalog. Dark elves have blue-grey skin and
pointed ears; example sRGB palette #394655 #566478 #78818A is only a
prototype choice, not canon limits. Materials separate from morphology:
skin albedo tint/colour in correct color space, avoid tinting eyes/teeth,
hair or clothing. Start with neutral material if licensed texture absent;
later layer skin textures/masks and eye/hair controls. Dark elf presets
apply ear morph and skin color, not new model downloads.

### Custom pointed ears

Look for an existing licensed matching ear-point target; if not, author
one on a copy of exact hm08 topology using MPFB MakeTarget/Blender
offline or a small Rust authoring script. Choose verified ear vertex
groups/landmarks by inspection, preserve base attachment, extend upper
rim and taper tip, smoothly blend local vertices; don't stretch entire
head or use nearest sphere guess. Save sparse symmetric left/right
delta files with source hash; demonstrate shape at 0, 0.5, 1 and front,
side and three-quarter views. Optional ear length/angle/pointness as
separate controls later. Check no flipped faces, abrupt seam or stray
vertices. If no suitable authored morph yet, label this milestone
blocked and do not substitute a cone stuck to the head. Owner must
approve appearance. No extra bones needed for static pointed ears.

### API (proposed contracts)

GET /api/health -> version, asset manifest/status.
GET /api/catalog -> actual control IDs, regions, min/max/default, sides,
target availability, supported macro parameters, presets and materials.
GET /api/mesh -> immutable render indices/UVs/group IDs, initial positions
and canonical mapping metadata, or equivalent initial binary response.
POST /api/evaluate -> complete parameter state + request revision;
response contains revision, evaluated positions/normals, bounds, warnings,
active targets, timing; binary Float32 arrays are a later optimization.
POST /api/export -> validated state, allowed format enum; return download.
Browser maintains authoritative editable parameters, Rust validates/evaluates
and returns mesh. No server global mutable character; two tabs independent.
Use request coalescing (one outstanding evaluation, latest state pending,
revision check to discard stale results); show progress, no queue explosion.
Throttle to ~20–30 updates/sec as a starting target, refine from measurements.
Do not resend immutable topology every slider update. Use local browser
buffer geometry updates and recompute bounding volumes as necessary.
No fake performance claims; report end-to-end latency and frame rate.

## 5. Staged implementation (do not attempt everything at once)

Owner review screenshot, 2026-12-18: dark-elf female with pointed ears and
blue-grey skin, 302 controls in 24 regions, 592/592 metadata targets resolved;
19,158 canonical vertices, 18,486 source faces, 27,596 visible triangles;
reported Rust evaluation 1.66 ms, round trip 34.0 ms, viewport 200 fps in
that snapshot. Fixed adult female macro profile and no hair/skin textures
are explicitly displayed. These are screenshot observations, not independent
benchmarks or complete A/B test evidence. Preserve the working implementation,
record local test results and any remaining A/B deficiencies before advancing.

**A — Import and render:** inventory license and data, exact canonical
mesh/UV/groups plus parser tests; serve local panel and real neutral
female preview, rotate/zoom, hide helpers. Save manifest and screen
captures. Gate A: actual visible anatomy, correct scale/axes, fingerprint,
no placeholder geometry. If assets unavailable, stop and request path.
Do not spend time on stylized UI before real mesh loads.

**B — Morph and racial preset:** sparse evaluator, actual metadata-driven
detail controls, one fixed adult female macro profile allowed, independent
pointed-ear target, blue-grey skin, Human/Dark elf presets, save/load,
undo/reset. At least the detail subset in section 4; add all resolvable
detail categories once subset verified. Export unrigged OBJ plus JSON
with correct UVs, visible mesh groups, stable scale (GLB optional at
this gate). Gate B: owner can open localhost and change multiple sliders
in real time, inspect ears close up, switch presets and reload saved
state, see same underlying mesh. Do not mark B complete before actual
browser run and review; screenshot alone does not demonstrate interaction.
This is the immediate requested prototype.

**C — Macro and broad customization:** implement correct macro interpolation
and combinations, validate against MPFB reference. Add height, weight,
muscle, physique and detailed controls across face/body/hands/feet.
Male/adult presets if supported by pinned pack. Add custom target import,
preview and validation, symmetric/asymmetric controls. Material presets,
eyes/hair if licensed and real meshes available. Gate C: morph parity,
no drift on repeated edits, combined extremes visually inspected, stable
topology, reproducible save and export. PSO2-level breadth is iterative,
not one acceptance claim.

C additions: keep all canonical vertices, topology fingerprint and helper
geometry stable, including the hidden joint groups. Inspect the actual
helper-to-joint metadata and expose evaluated anatomical landmark positions
in a versioned debug/export contract; check hip, knee, ankle, shoulder,
elbow, wrist, finger and toe locations at neutral and changed proportions.
Do not assume every helper group is a bone pivot or fit by scaling the
entire skeleton. Preserve a reproducible neutral state and evaluated A-pose
for reference. Validate short/tall, slender/stocky, muscular and male/female
combinations where assets support them. Report unsupported macros. Provide
neutral clay material, adjustable studio lighting and eye/skin/hair material
controls when actual meshes/materials exist. Add a removable opaque basic
undergarment preview as the first part test (keep anatomical mesh untouched);
fitted, skinned modular garments belong to D. Never block macro parity on
unavailable hair/clothing assets; mark their scope/limitations. Keep existing
save schema backwards compatible or provide explicit migrations.

**D — Mixamo-based skeleton and modular parts:** only after C works.
The owner selects their successfully Mixamo-auto-rigged MPFB2 female as the
anatomical skeletal reference, not a guessed 60-bone inventory. Read the
[revised rig contract](humanoid-rig-standard.md). Request the actual
owner-provided full-finger FBX with skin, preferably a neutral T-pose export
from the same selected character, plus the working walk FBX. Do not download
a different character or assume an animation's first frame is the bind pose.
Inspect actual FBX hierarchy, skin clusters/inverse binds, rest transforms,
bone axes, pre/post rotations, scale, finger chains, leaf/end markers and
weights; record source hash, export settings, bone count and exact names.
Preserve source files. If absent, D's reference-specific rigging gate is
blocked, not a reason to invent a substitute skeleton.

D1: extract a data-driven skeletal schema from that reference, preserve
Mixamo names and parent relationships for anatomical bones, add our
nondeforming motion root above hips without changing rest world transforms,
and define semantic aliases for V2BM, controls, sockets and optional twist
helpers. Do not add helper deform bones or change existing weights until
baseline deformation is verified; extra helpers must be versioned and
tested against known-good clips. Keep facial capture independent. Preserve
an actual imported rest/bind pose rather than recalculating arbitrary axes.
No arbitrary fixed 60-bone validator.

D2: fit the reference skeleton to the canonical morphed hm08 mesh using
explicit anatomical landmark correspondence. The editor's A-pose and the
Mixamo bind pose may differ: identify both from data, establish a documented
rest-space mapping (including shoulder/arm/hand rotations), and validate
neutral pose skinning before using animation. Do not bake frame 0 as rest,
replace the canonical mesh with the returned FBX, or transfer weights by
vertex index unless exact correspondence is proven. Use compatible
licensed weight data or explicit surface correspondence with anatomical
region/side constraints; fingers and joints require careful review.
Regenerate inverse binds from fitted rest transforms; keep local rotations
consistent with the reference and explicitly retarget when rest transforms
differ. Test exact reference bind, two distinct body shapes and extreme
morphs, with no unweighted visible vertices, no weights on controls, and
normalized finite weights. Retain unrigged parameter state; same canonical
topology/UVs and morph library remain authoritative. Use Rust for fitting,
skin/evaluation and export; Blender may be used offline as a reference
oracle, not a runtime dependency.

D3: add a live Rig Inspection mode to the browser: mesh/skeleton visibility,
mesh opacity, joint names/axis display, selectable hierarchy, local joint
rotation controls, reset to bind pose, selected-bone weight heatmap and
unweighted/invalid-weight diagnostics. Show fitted joint positions after
morph changes. Test shoulder lift, elbow bend, wrist twist, each finger
curl and thumb opposition, hip/knee/ankle bends, toe roll, deep crouch and
head turn; compare front/side/three-quarter views and report clipping,
collapse, incorrect axes and drift. IK targets and FK/IK controls follow
the rig contract; implement basic FK validation before IK. Do not claim
a static skeleton overlay alone proves skin deformation. Gate D: owner
can inspect and pose the actual skinned mesh in browser, edit proportions
and see the skeleton refit, and inspect the same topology on human and
dark elf presets. Verify a skinned GLB round trip (neutral and test pose)
before expanding the modular library.

Part library: stable ID/version/license, mesh, material slots, fit method,
compatibility and attachment metadata. Categories hair, eyes, clothing,
armor, accessories, weapon proxies. For fitted flexible garment prefer
MPFB/MakeHuman correspondence data (verify .mhclo format and license) or
explicit surface barycentric binding to canonical/helper geometry;
preserve rest offsets, validate deformation and weight transfer.
Rigid parts attach to named socket with local transform, not body morph
weights. Hide covered body faces non-destructively with per-part masks;
don't permanently delete topology. Pointed ears remain continuous head
morph, not detachable object. Start with one compatible hair/accessory
and one simple garment, test on two body shapes, collision/clipping
review. Save part IDs and transforms, not duplicated masters.
Support neutral skin, equipment tint separately. No automatic runtime
clothing physics or universal clothing fit in this milestone.

**E — Animation and export:** integrate Mixamo actions as the known-good
baseline, V2BM capture actions and manual/corrected poses through the same
reference-derived LAS rig contract. Use owner-provided clips. Compare
with-skin and without-skin FBX rest transforms and hierarchy; do not assume
matching names mean direct action compatibility. Validate on the source
body first, retarget rest deltas to morphed characters when needed; preserve
original and in-place variants, then expose named clip selection. Integrate independent
body/hand/face tracks, preview play/pause/scrub, walk in place, backflip
and neutral pose. Animation samples target fitted rest skeleton; do not
simply replay incompatible local transforms. Reuse existing [mocap tests](mocap-prototype.md)
rather than implementing new capture in editor. Skinned GLB with joints,
weights, inverse binds, materials, UVs, named animations, verified
basis and metres. Export stable evaluated geometry and JSON; keep full
authoring topology vs any optional low-poly export remapping separate.
Validate GLB round trip in Blender, pose and deformation; skin-weight
sum and joint count, no extra skin weights on controls. Sprite baker
can use same asset offline. Runtime representation, combat, in-game
character editor and physics are explicitly out of scope.

**E extension — Animation Studio (D33, 2026-12-19):** the dedicated
[workspace design](animation-studio.md) adds full-body locomotion, masked
upper-body actions, movable viewport focus/attention and partial/full-body
overrides, intended to serve both NPC and player animation. Keep existing
E baseline requirements and C/D dependencies. The proposed E1–E5 gates,
priority scheme, procedural IK, combat gait alternatives and interactive
preview are documented for review; implementation requires authorized scope.
No production renderer, gameplay or physics changes. See Q38.

Stop at gate failure and report; no speculative implementation of D/E
before A/B work. Ask owner to review each user-facing gate; do not treat
automated tests as visual sign-off.

## 6. Acceptance tests and performance

Unit tests: tiny original fixture for OBJ groups/UV seams/triangulation,
target parsing plain/gzip, malformed/NaN/infinite/out-of-range/duplicate
rows, topology mismatch, basis and units, opposite slider weights,
left/right linking, additive/zero/reset behavior, deterministic result,
independent sessions, JSON validation, custom target compatibility,
asset path traversal and oversized requests. Test same state after
100 random edits/reset returns same positions within 1e-6 m (proposed
tolerance) and same topology hash. Compare cumulative vs fresh evaluation
only to diagnose errors. Export reimport vertex/face/UV count and bounds
with explicit visible-mesh remap. Do not assume OBJ export retains helpers
or canonical vertex IDs; save separate authoring state.

MPFB parity: generate at least neutral adult female and a few known
detail/macro test states in local Blender+MPFB offline, export raw vertex
positions in original ordering (before modifiers/triangulation or seam
splits). Pin exact source release, record reference coordinate conversions,
compare max and RMS per-vertex error in metres, helper and body groups
separately. Initial target <= 1 mm max for same resolved weights after
coordinate mapping; if larger investigate indexing, units, macros, target
rounding; explain any revised tolerance. Compare macro resolved weights,
not just overall silhouette. No claim of exact full MPFB parity until
tested. Fixtures may be small sampled outputs if license and size permit;
not necessary to vendor Blender or GPL source. Preserve all test scripts.

Browser manual checklist: fresh load without external requests; drag
ear/nose/jaw sliders, verify actual change and independent regions;
zero resets; combine edits; switch Human/Dark elf and confirm same
topology; orbit/face view and wireframe; save/reload exact state;
color change only skin; test bad input, rapid slider motion and two tabs;
export opens in Blender. Use local browser automation if already available
or provide clear manual checklist; report unavailable automation.
Test full-body and face screenshots plus short screen capture demonstrating
changes if possible. Record actual browser and GPU/CPU, release build,
resolution and asset counts, cold import time, per-morph computation
p50/p95, end-to-end slider latency, viewport FPS and memory.
Initial targets: >=30 FPS interactive viewport, p95 Rust evaluation
<=20 ms and visible update p95 <=100 ms on owner's hardware for ordinary
detail edits; macro and export separately measured. Targets are proposed,
not established. No need to meet game's 240 FPS in this tool.
Use cache/precomputed render mapping only if measured; do not sacrifice
canonical correctness for preview speed. Keep server responsive and
report failed gates honestly.

## 7. Reference commands and handoff

Provide reproducible actual setup commands, pinned asset manifests,
third-party notices, launch address, tests and a quick-start README.
Use existing installed asset root when possible; no need to install
Blender again. Only offline reference parity check may use Blender/MPFB.
If user provides an FBX for later animation, keep it untouched and
validate separately. Do not use paid Mixamo service or scrape downloads;
use owner-provided clips when needed.

Report each gate PASS/FAIL/BLOCKED with exact commands, exit codes,
measured values, screenshots/recording paths, asset and license sources,
missing controls and what remains. Update status only for actual evidence.
Run project-required checks per AGENTS.md, plus
cargo test -p character-studio, cargo clippy -p character-studio --all-targets
-- -D warnings, cargo fmt --check; don't silently commit failed tests.
No new game client feature required to pass editor A/B.

### Copyable instruction for OpenCode

Read AGENTS.md, docs/character-studio-prototype.md, and the relevant project
memory. Implement Phase A then Phase B of Character Studio in an isolated
Rust tool. Start by inventorying available MPFB2 core data and pinning the
hm08 mesh/target pack, checking license and coordinate conventions.
Build a localhost browser panel backed by actual Rust geometry evaluation.
Make a female human into a blue-grey pointed-eared dark elf on the same
mesh, with independent face/body detail controls, orbit/zoom, save/reload,
reset and export. Do not use placeholder geometry, fake sliders, cloud
services or require Blender at runtime. Do not modify the game or existing
rig/animation assets. Stop at a failed gate and report evidence; after
B provide the exact launch command, localhost URL and manual review steps.
C through E are subsequent tasks, not prerequisites for the first panel.

## Current status and consolidated completion checklist (2026-12-19)

**Experimental custom-model autorig page (2026-12-20):** `/custom-models` is a
separate test harness for unrigged static binary FBXs using the shared
66-joint LAS Humanoid v1 hierarchy. The owner-supplied Blackguard FBX is
imported locally and auto-fitted; see [Custom Models experiment](custom-models-experiment.md)
for screenshots, limitations, API/page usage and verification. This is an
engineering experiment only, not artist weighting, artwork acceptance, F2
approval, D42/R3D asset admission or a gameplay change.

**Current gate:** the owner functionally accepted Animation Studio including
CA3 and independent actor facing (`1c3bf16`). Motion quality still needs
artistic review. The owner also visually accepted the separate R3D-1 proof
(`43b34bb`). [F2](character-studio-modular-parts.md#f2-review) is implemented
with partial owner visual review; remaining equipment review and anatomical
fit acceptance are open. [F2A / CS-02A](character-studio-modular-parts.md#f2a-review)
is implemented on the exposed-ear ponytail; partial owner review identifies
[excessive ear clearance](character-studio-modular-parts.md#f2a-owner-feedback--clearance-follow-up).
[Coverage v2](character-studio-modular-parts.md#coverage-v2) addresses that feedback. Owner
acceptance still gates F4. Earlier
acceptance notes below record their checkpoint dates.

Owner direction: artistic hair/clothing generation is suspended until Character
Studio's underlying animation functionality is complete ([D41](design-decisions.md#character-studio),
the local decision formerly numbered D34 before reconciliation with upstream
D34 human class roster). Preserve both experimental hairstyles
(`harvested_platinum_bob`, `harvested_gemini_bob`), their controlled comparison
diagnostics, the F1 blouse prototype and all checkpoints. Neither hairstyle has
passed artistic acceptance; HairDeck remains a backup. No production renderer,
gameplay, networking, movement, canonical topology or skeleton changes are
authorized by this tool work.

**Revised sequencing from CA3 owner review (2026-12-19):** V2BM is deferred until the end of Character Studio development and is optional rather than a completion requirement; the authored shielded combat locomotion validation set uses only existing machine-readable FK/IK/contact authoring, and V2BM is not required for CA3 acceptance or F2.

The Animation Studio design ([animation-studio.md](animation-studio.md), D33)
is merged from `origin/main`. Its gates reuse the labels E1–E5, so status text
below keeps **Original Phase E baseline milestones** separate from **Animation
Studio gates**. Where an unqualified E-number is ambiguous, qualify it.

### Original Phase E baseline milestones

| Milestone | State | Evidence / remaining work |
|---|---|---|
| Phase E1 — Mixamo reference clip + retarget | **Automated PASS** | Tracked Walking action (30 keys @30 fps, 0.9667 s, 52 animated weighted bones, separate `root_motion`/`in_place` variants); pure-Rust standard Mixamo binary-FBX import/retarget + persistent local gzip store validated on owner/stock clips. Owner visual review remains separate. |
| Phase E2 — browser playback | **Automated PASS (single clip)** | Play/pause/scrub/loop/speed/bind reset, local Rust-fitted browser LBS with zero per-frame HTTP; root/in-place loop seams measured. Additional clips/backflip/manual pose tracks remain pending. |
| Phase E3 — multi-body preview | **Automated PASS** | Same clip on human female/male, dark-elf, tall/slender and short/stocky; finite 66-joint geometry and fixed lengths. Known foot-contact float/penetration remains a recorded defect (no contact IK yet). |
| Phase E baseline GLB / legacy E6 | **Automated PASS; Blender playback verified** | Animated GLB export includes root-motion and in-place named animations, source timestamps, TRS joint nodes, sign-continuous quaternions, fitted anatomy, textured/tinted materials, body masks and skinned parts. Rust tests + Blender playback verification on human blouse and dark-elf equipped fixtures passed (body max error 0.260 mm from strongest-4 truncation; part max 0.091 mm; root stride 1.463705 m, in-place root 0; 30 fps 0.9667 s actions). Browser animated GLB download check passes (130/130 existing checks). |
| Legacy E4 — additional clips/library management | **Pending** | Backflip, idle/run/turn/extra Mixamo clips and independent hand/face tracks are not authored or validated; current only embedded Walking plus user imports. |
| Legacy E5 — V2BM comparison | **Pending** | V2BM tool selected under D30 but no retargeted/reviewed V2BM clip or comparison exists; needs rights-cleared source. |
| Legacy E7 — manual editing / contact correction / final export validation | **Partial — manual authoring/contact + CA1/CA2 offline combat prototype automated PASS; final export/runtime validation pending** | Local Animation Studio now has FK/IK keyframe authoring, equipment orientation, manual foot-contact markers/correction, authored sword-attack save/reload, CA1 retiming/windows/one-shot events review fixes and CA2 offline collision shapes/sweep/target mannequin + CA2 performance regression fix + CA3 integrated preview/export + CA3 review follow-up + independent actor-facing (141/141 animation checks); authored shielded combat four-direction validation set, upper-body attack default, transitions, live-contact/wrap corrections and visual comparison artifacts reviewed pending owner visual sign-off; final runtime validation remains pending. |

### Animation Studio gates (D33)

| Gate | State | Scope / next checkpoint |
|---|---|---|
| Animation Studio E1 — baseline | **Partially satisfied** | Import/retarget, neutral/walk, fitted rig/sockets and animated GLB roundtrip now have automated + Blender playback evidence; backflip/hand/face previews remain open. |
| Animation Studio E2 — layers | **Automated PASS; OWNER CLEARED TO PROCEED** | Existing Mixamo Walking + original manual upper-body gesture and shield raise/hold/lower poses with procedural `socket_shield.L` proxy implemented in dedicated `/animation-studio` workspace using reusable Rust `pose-compose` library + local JS evaluator. 30/30 Animation Studio checks verify mask isolation, deterministic priorities/ties, override/additive, smooth interruption, unchanged locomotion phase, world-space foot/root/pelvis + lower-body skin invariance (in-place & root-motion, four bodies), deterministic backward scrub/loop/replay/pause, separate stage timings, equipment/proxy following, and Rust/JS parity. Full directional locomotion library, active attention/IK, combat footwork and visual clipping review remain open after owner review. |
| Animation Studio E3 — attention/IK | **Directional locomotion + independent gaze/shield/hand architecture accepted as engineering prototype; derived locomotion placeholders NOT artistically accepted** | Continuous 360° actor-local-velocity directional blend over phase-aligned 4/8 derived validation cycles (placeholder provenance, shared gait phase, 360° smoothstep wrap, integrated distance across velocity keys), 4 containment families (`civilian`, `shielded`, `two_handed`, `dual_wielding`) with per-slot overrides + procedural proxies, circular direction dial/speed/family controls, deterministic attention lookback smoothing, and independent left-arm shield-hand target gizmo/IK beside orange focus target and right-hand contact IK. 72/72 animation checks at that checkpoint; derived cycles remain placeholder validation only. |
| Manual animation authoring / CA1 + CA2 + CA3 offline combat authoring | **Automated PASS (141/141 Animation Studio checks); FUNCTIONALLY ACCEPTED, ARTISTIC REVIEW OPEN** | Original authored `authored_sword_attack_v1` (ready/windup/strike/recovery) with direct shoulder/elbow/wrist FK selection, labeled interactive-DRAG vs informational viewport gizmos, distinct authored-vs-interpolated key strip (6 keys / 25 samples), Replace/insert/duplicate/delete keys, collapsible advanced settings, local FK edit, draggable wrist/shield IK gizmos, interpolation modes, undo/redo, frame scrub/step, editable independent layer/mask, editable equipment grips + shield facing, bounded wrist orientation with separate positional/rotational errors, keyframed/timeline foot-contact markers + claim-aware grounding/leg-IK correction, and separate authored-clip save/reload store. CA1 adds independently adjustable windup/strike/(recovery) duration controls, arbitrary retiming markers, source/retimed seconds+frames, per-segment speed, editable active/cancel/recovery windows, one-shot impact/sound events, `0.7+0.4=1.1 s → 0.7+0.3=1.0 s` retime, deterministic preview/scrub/step/play/pause/cancel/replay/save-reload, half-open window semantics, duplicate-safe boundary event ledger and source fingerprint validation. CA2 adds offline editable collision shapes, adaptive sweep evaluator, target mannequin, scenarios, dense reference comparison and rendered overlays. CA2 review fixes add source-keyframe/retiming/shape-window/time-step seeds, relative target motion, same-timestamp weapon/target refinement, global swept+instant candidate resolution, independent uniform dense reference and uncertain/incomplete budget status. CA3 adds integrated interactive preview (WASD locomotion, mouse-aimed independent targets, target controls, attack/shield/cancel/recovery, movement policy, explicit async sweep) and reproducible composed-animation/attack-definition export. CA2 performance fix adds cached validation/fingerprints with revision invalidation, static-vs-live UI split, pose/camera/overlay dirty tracking with camera-only GPU reuse, stable overlay objects and async Rust sweep evaluation with stale-result rejection; headed GPU 1440×900 shows CA2-after exceeding CA1 across paused orbit/ordinary/attack/overlay views (`237/136/117/106 fps`, no solver long tasks). Rust/JS parity, source-animation immutability and documented machine-readable formats verified; new Rust integration tests; workspace tests/clippy/fmt/zone pass. CA3 integrated preview/export and review follow-up are implemented (default upper-body sword slash, original four-direction shielded combat validation set, 80–150 ms phase-preserving transitions, live-contact/window and timeline-wrap timing fixes, visual comparison artifacts); broader authored combat gait library and production combat remain future gates. |
| Animation Studio E4 — overrides/combat | **Partial — authored shielded combat loco + upper-body attack during locomotion automated PASS; owner visual review pending** | Original four-direction shielded combat validation set replaces rotated-walk validation placeholders for this family; upper-body attack preserves hips/leg motion and allows direction change, while full-body override remains available. Ordinary-vs-combat gait comparison, committed backflip/full-body attack preemption library expansion and production combat remain future work. |
| Animation Studio E5 — preview/export | **Pending** | Interactive input preview, save/reload definitions, evaluated-pose roundtrip, directional sprite preview with stable origin, no duplicated loop endpoint, preserved source clips. |

### Combat Authoring gates (D37, Q39)

Design-only specification: [Combat Authoring](combat-authoring.md). These gates
are prerequisites for, not substitutes for, a separately authorized Combat
Authoring implementation. No production combat, hit detection or gameplay
change is authorized.

| Gate | State | Scope / next checkpoint |
|---|---|---|
| CA1 — Timeline and one attack | **Automated PASS incl. review fixes (141/141 Animation Studio checks); FUNCTIONALLY ACCEPTED, ARTISTIC REVIEW OPEN** | Adjustable retiming markers, independently editable windup/strike/(recovery) durations, `0.7 + 0.4 = 1.1 s → 0.7 + 0.3 = 1.0 s`, source/retimed frames and speed, half-open `[start,end)` windows, exact start/end/adjacent-interval one-shot event ledger with duplicate prevention, cancellation disabling future events and collision eligibility, source revision/content fingerprint validation (`fnv1a64:16efe12129aaa253`), actual-motion active window `[0.3,0.8)` frames 9–24, versioned attack store save/reload/reset. Source keyframes immutable. Visual evidence `animation_studio_combat_authoring_ca1.png`. |
| CA2 — Collision authoring (offline) | **Automated PASS (141/141 Animation Studio checks) incl. performance fix; FUNCTIONALLY ACCEPTED, ARTISTIC REVIEW OPEN** | Editable sphere/capsule/oriented-box volumes on final FK/IK joints, raw sockets and equipment sockets (grip offsets/shield facing); adaptive offline sweep independent of render FPS with contact refinement, dense-reference agreement, budget exhaustion reporting and per-instance hit ledger; procedural target mannequin with position/orientation/proportions/crouch/shield/velocity; rendered shapes/ghost samples/sweep paths/contacts; verified sword contact, reach miss, crouch pass-over, shield interception, moving target, narrow fast swing, one-shot sphere, repeated-hit prevention and FPS independence. No production hit detection/damage/GAS. Artifacts `animation_studio_combat_authoring_ca2.png`, `animation_studio_ca2_*.png`. |
| CA3 — Integrated preview/export | **Automated PASS incl. owner review follow-up + independent actor-facing (141/141 Animation Studio checks); FUNCTIONALLY ACCEPTED, ARTISTIC REVIEW OPEN** | Section 11 interactive preview: default upper-body sword slash (`upper_body_with_locomotion`) preserving hips/leg locomotion through windup/strike/recovery and allowing direction changes; real UI keyboard/mouse controls; original authored four-direction shielded combat validation set (`shielded_combat`, 0.40 m stride / 0.5 s / 0.8 m/s, forward facing, planted-foot contacts, mirror-derived left strafe, no V2BM) with independent gaze/shield/weapon targets; four-cardinal diagonal blending evaluated without extra diagonal clips; adjustable 80–150 ms phase-preserving animation-only transitions (D→W+D→W→W+A→A, reversal, move-to-idle, opposing inputs cancel); live contact restricted to active windows/enabled shapes; attack/shield timing continuous across 600 s wrap; `full_body_override` remains available. Section 12 / `POST /api/studio/export` reproducible `gon.combat_authoring_export.v1`, `gon.composed_animation.v1`, `gon.attack_definition_export.v1` with retimed frames, layers/claims/constraints, equipment/socket transforms, collision windows/shapes/outcomes, impact/sound markers, rig/source fingerprints, cancel/recovery and explicit root-motion policy; save/reload and Rust/browser parity verified. Independent actor-facing layer (gaze-only/target-facing default/travel-facing, smooth NPC rate-limited vs immediate yaw, independent body/gaze/shield/weapon targets + shared convenience, world target conversion with single rigid transform, viewport facing/movement/gaze indicators, off-center strafing upper-body attack+Rust parity/export metadata). Visual evidence `animation_studio_ca3_interactive_preview.png`, `animation_studio_ca3_export.png`, `animation_studio_ca3_followup_strafe_comparison.png`, `animation_studio_ca3_followup_authored_directions.png`, `animation_studio_ca3_followup_actor_facing_angles.png`, `animation_studio_ca3_followup_actor_facing_strafe_attack.png`. No production hit detection/damage/GAS/environment physics; stop for owner visual review before F2. |

### GAS and environmental-physics design proposals (D38–D39, Q40–Q41)

Scope here is Studio only. The separate GA1/GA2 engineering checkpoints are recorded in the [rolling queue](todo.md).

| Proposal | State | Next step if separately authorized |
|---|---|---|
| Gameplay Ability System ([D38](design-decisions.md#gameplay-abilities-and-environmental-physics), [Q40](open-questions.md#technical-and-visual-review)) | **GA1/GA2 lab on `wip/gameplay-abilities`** | Review the first two stages of [GA1–GA4](gameplay-ability-system.md#7-proposed-acceptance-gates-separate-implementation-approval): definitions/tags/effects/costs/cooldowns/cancel, one melee and one guided-projectile fixture, surface effects, then authoring/scale review. |
| Environmental physics ([D39](design-decisions.md#gameplay-abilities-and-environmental-physics), [Q41](open-questions.md#technical-and-visual-review)) | **Design only** | Authorize [EP1–EP4](environmental-physics.md#7-proposed-staged-gates-separate-approval-required): shared-movement ice/traction/knockdown proof, then a bounded Box3D-Rust/Rapier comparison, authoritative prop-impact bridge and optional ragdoll/recovery fixture. No dependency selected. |

### Phase F equipment and physics (after Phase E)

| Work | State |
|---|---|
| F1 fitted CC0 blouse | **Engineering prototype accepted; not production artwork.** Kept unchanged; neckline/shoulder clipping is an F3 regression case. No polish now. |
| F2 hair / rigid equipment | **Implemented — partial owner visual review.** [Controlled scalp, rigid tail, bracer, pouch, sword and shield](character-studio-modular-parts.md#f2-review); ponytail silhouette reasonable but clay-like, and neither procedural nor donor hair respects ear placement. Remaining equipment/persistence review open; two rejected hair pilots retained. |
| F2A anatomical hair fitting (CS-02A) | **Implemented — corrected v2 pending owner review.** [Fit contract and evidence](character-studio-modular-parts.md#coverage-v2): hm08 ear patches, local scalp frames, versioned exposed-ear coverage, adaptive temples and regional diagnostics. Four presets, independent and asymmetric edits, motion, JSON and GLB checked. The original topology and 18 tail rings remain. |
| F2B procedural sculpted hair (CS-02B) | **Implemented — owner review pending.** [Short swept hairstyle proof](character-studio-appearance.md#short-swept-review) reuses the exposed-ear coverage. Four locks, 768 triangles including the closed underlayer, one directional PBR tile, matched clay/solid/textured comparison. No library, dynamics or general art-pause lift. |
| F3 clipping / corrective deformation | **Implemented — owner review pending.** [Checkpoint](character-studio-modular-parts.md#f3-implementation-checkpoint-2026-12-20-local-candidate): F1 rest/pose corrective morph, posed diagnostics API/UI, versioned grip/shield/worn contracts, finger closure, pouch placement. Residual sleeve/shield intersections documented. |
| F4 secondary bone dynamics | **Implemented — owner review pending.** [Checkpoint](character-studio-modular-parts.md#f4-implementation-checkpoint-2026-12-20-local-candidate): deterministic 120 Hz Rust constrained-particle ponytail and articulated pouch chains, optional namespaced extension joints, posed collider proxies, editor controls/overlays and static/dynamic comparison. |
| F5 cloth simulation | **Implemented — owner review pending.** [Checkpoint](character-studio-modular-parts.md#f5-implementation-checkpoint-2026-12-20-local-candidate): knee-cloak 99-particle/160-triangle PBD fixture, UVs/material profiles, pinned neck/shoulders, body proxies, wind/friction/thickness controls, deterministic reset and static-vs-dynamic browser evidence. |
| F6 export/performance validation | **F6A/F6C implemented; F6B bounded proof — owner review pending.** [Checkpoint](character-studio-modular-parts.md#f6-implementation-checkpoint-2026-12-20-local-candidate): complete recipe/canonical animated GLB validated in Blender with explicit unsupported dynamic effects; 5k/2.5k/1k/400 derivative counts achieved but current clustering fails visual quality (face/hands/seams) and is not production LOD0. |

The controlled comparison for the rejected Gemini bob is recorded locally at
`art/lab/generated-asset-harvesting/gemini_bob_pilot/diagnostics/controlled_comparison/report.md`
with matched camera/lighting renders and all intermediates preserved. Its
conclusion is diagnostic only; no part was promoted or regenerated.

## Implementation evidence — 2026-12-18 (Phase A/B prototype)

Local branch `wip/character-studio` implements Phase A/B in
[`tools/character-studio`](../tools/character-studio/README.md) with evidence
in [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md)
and pinned asset/custom-target details in
[`art/lab/character-studio/manifest.json`](../art/lab/character-studio/manifest.json).
This is a local tool prototype, not a game/renderer change and not owner visual
sign-off. Owner clarification (2026-12-18): the default preview must start
nude like MPFB so clothing can be layered later; the earlier temporary
`helper-tights` bodysuit shell is hidden, not shown as an outfit.

- **PASS — Phase A import/render:** read-only MPFB 2.0.18 hm08 data pinned
  (`hm08-mpfb2.0.18-8e761e6624b8`, topology
  `276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087`);
  19,158 canonical vertices, 18,486 quads, 21,334 UVs, 139 groups; 27,596
  visible triangles/15,063 render vertices; localhost-only Rust API + locally
  bundled Three.js r160 WebGL panel renders the real morphing mesh.
- **PASS — Phase B dark-elf proof:** 300 metadata detail controls across 23
  sections (592/592 metadata targets resolved, 0 missing/unsupported) plus 2
  custom pointed-ear controls; fixed verified `adult_female_profile`; Human
  female and Dark elf female presets share the same topology/vertex identity;
  custom pointed-ear sparse target changes only 254 local head vertices;
  blue-grey skin tint is separate from eye/teeth/lash materials; the base body
  starts unclothed like MPFB (`helper-tights` and helper shells hidden) ready
  for later clothing layers;
  search, L/R linking, undo/redo, reset, JSON save/load/rejection and OBJ/JSON
  export work in the browser. MPFB parity max vertex error `5.98e-7 m` over
  all 19,158 vertices; 32/32 automated browser checks passed in headless
  Chromium SwiftShader.
- **Owner review pending:** real-GPU visual/FPS review and approval of the
  unclothed MPFB base-body presentation and custom ear look. **Phase C–E are
  not started** (fixed macro only; no hair/textures/clothing parts/rig/
  animation/GLB/runtime integration).

### Next instruction after A/B review

Preserve the working A/B panel and verify its tests and saves. Execute C
only next: correct macro interpolation and broad customization, preserve
canonical vertex IDs and helper groups, expose fitted landmark diagnostics,
add clay/lighting and basic modular preview as feasible. Use the actual
Mixamo-rigged MPFB2 female FBX as the future D skeletal authority; do not
start D by inventing a 60-bone rig or replacing the hm08 mesh. Obtain the
reference FBX from the owner if not already local. After C's browser review,
execute D1–D3 separately; E follows validated deformation. No game changes.

## Implementation evidence — 2026-12-18 (Phase C)

Local branch `wip/character-studio` extends the preserved A/B prototype with
Phase C only; Phase D (Mixamo-rigged reference fitting/skinning/parts/inspection)
and Phase E (animation/GLB) are **not started**. Canonical hm08 topology,
vertex identity and hidden helper geometry remain unchanged. Full evidence and
commands: [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md);
tool notes: [`tools/character-studio/README.md`](../tools/character-studio/README.md);
pinned manifests/presets: [`art/lab/character-studio/manifest.json`](../art/lab/character-studio/manifest.json).

- **PASS (automated; owner visual review pending) — macros and combinations:**
  11 adult-bounded macro controls (gender, age 0.5–1.0 adult, muscle, weight,
  proportions, height, cupsize, firmness, plus raw Asian/Caucasian/African
  ancestry weights) and 4 presets (human female/male, dark elf female/male).
  Offline MPFB 2.0.18 oracle comparison over 12 adult profiles including
  short/stocky, tall/slender, muscular, male/female, old, extreme and mixed
  ancestry/mid-blended traits: zero resolved-stack target-weight differences,
  full 19,158-vertex worst max error `7.74e-7 m` (tolerance 1 mm). Child/baby
  ages `< 0.5` are explicitly rejected and reported as out of scope rather
  than mislabeled. Repeated mixed edits/reset show zero drift; compact tracked
  fixture has 12 profiles × 383 sampled vertices.
- **PASS — canonical/helper preservation + landmark contract:** all 19,158
  vertices, 139 groups and 125 hidden `joint-*` helper cubes (1,000 vertices,
  8 each) remain stable. Inspected `mesh_metadata/basemesh_vertex_groups.json`
  ranges (all 125 verified) and 8 upstream standard rig metadata files with
  889 `cube_name` head/tail references, all `strategy=CUBE` (informational,
  not a Phase D skeleton). `POST /api/landmarks` and
  `POST /api/export?format=landmarks` expose versioned
  `landmark_schema_version: 1` evaluated centroids for all 125 joint cubes and
  118 curated primary landmarks covering hips/knees/ankles/shoulders/elbows/
  wrists, all finger chains and all toe chains. Neutral and changed-proportion
  tests confirm mirror symmetry, finite positions and movement with tall/short
  proportions. Method caveat: helper centroids are diagnostics, not automatic
  bone-pivot fits and not a fixed 60-bone skeleton.
- **PASS — clay/lighting/materials:** neutral clay mode overrides all visible
  materials without changing geometry/weights; adjustable key/fill/rim/
  exposure sliders with reset are presentation-only. Skin and eye sRGB tints
  validate and apply to separate materials; teeth/eyelashes stay separate.
  No licensed hair mesh/texture exists in the pinned core pack, so hair
  controls are intentionally absent and the limitation is reported honestly
  in API/catalog/UI/manifest (eye tint is uniform eyeball tint; no iris meshes).
- **PASS — removable preview part:** optional opaque
  `basic_undergarment_preview` (shorts + strapless top shell from whole masked
  `helper-tights` quads, 1,728 triangles) is **off by default**; toggling leaves
  anatomical positions/normals/indices untouched; OBJ export includes its
  group/material only when enabled; removes cleanly. Preview-only shell, not
  fitted/skinned clothing; fitted modular garments remain Phase D.
- **PASS — saves/exports/tests:** schema version 1 preserves legacy A/B JSON
  loads (materials default `eyes_srgb`/`look`; old macro fixed profile remains
  valid); new state fields round-trip; validation rejects invalid macro/eyes/
  look/parts/rig/topology. 5 unit + 10 integration Rust tests pass; clippy/fmt
  clean; 53/53 Playwright browser checks pass (headless Chromium SwiftShader)
  including Phase C interactions/screenshots; workspace tests/clippy/zone check
  pass. Headless SwiftShader ~24 fps and automated checks are not owner
  real-GPU visual sign-off.
- **Owner visual review pending before Phase D:** inspect combined macro
  extremes, clay/lighting, undergarment preview scope and landmark JSON; see
  checklist in results.md. The owner's actual Mixamo-rigged MPFB2 female FBX
  remains the future D skeletal authority; no D/E work or fixed skeleton was
  invented.

## Implementation evidence — 2026-12-18 (Phase D1–D3)

Local branch `wip/character-studio` extends the preserved A/B/C prototype with
Phase D1–D3 only; owner visual review of gate D is pending. Modular part-library
expansion (fitted hair/garments), IK/control layer/twist helpers and Phase E
clips/animations are **not started**. Full evidence/commands/screenshots:
[`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md);
launch/review/API details: [`tools/character-studio/README.md`](../tools/character-studio/README.md);
pinned manifest/rig provenance: [`art/lab/character-studio/manifest.json`](../art/lab/character-studio/manifest.json)
and [`tools/character-studio/assets/rig/README.md`](../tools/character-studio/assets/rig/README.md).

- **D1 PASS (automated; owner review pending) — reference-derived schema:**
  inspected owner file `/home/zach/Downloads/Walking (1).fbx` (1,330,384 bytes,
  SHA-256 `db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607`;
  `Walking (2).fbx` verified identical content; unrigged mannequin export also
  inspected). 65 exact Mixamo source bones (52 weighted + 13 unweighted
  leaf/observation markers) preserved with original names/hierarchy, rest
  A-pose matrices, axes/roll after canonical basis conversion; added one
  nondeforming `las_motion_root` above Hips with compensating local transform
  (66 joints total). 66 semantic aliases, 66 V2BM aliases, 66 FK control
  aliases, 58 mirror pairs, 11 nondeforming authoring sockets; no twist helpers
  added. Source Walking take recorded in provenance only and not used as rest.
  Canonical hm08 body face/vertex correspondence proven 13,378/13,378 exact
  face-index lists before weight transfer.
- **D2 PASS (automated) — fitting/weights/Rust skinning:** tracked
  `tools/character-studio/assets/rig/las_mixamo_female_v1.json` +
  `las_mixamo_female_v1_weights.json.gz`. Weighted bones fitted from explicit
  MPFB 2.0.18 `rig.mixamo.json` anatomical landmarks (cube/mean) with minimal
  shortest-arc orientation alignment preserving source roll; leaf markers via
  parent segment similarity; no whole-skeleton scaling. Fit matches extracted
  reference landmarks `<5e-5 m`; rest skinning `<1e-4 m` on human female/male,
  tall/slender, extreme and dark-elf combinations. 19,158 canonical vertices
  fully weighted (body exact source weights max 7 influences; visible
  eyes/teeth/lashes rigid Head; hidden helpers nearest reference body weights;
  sums 1; unweighted 0; weights on root/controls/leaves 0). Character JSON
  schema v1 rig state stores `rig_id` + local pose quaternions (optional
  root/pelvis translation in rest-local axes); legacy `rig: null` saves load.
  FK motions tested left/right for shoulder/elbow/wrist/hip/knee/ankle/toe/head/
  deep crouch plus each finger curl individually (both sides) and thumb
  opposition; no degenerate triangles; inner-elbow/crouch LBS fold normal
  inversions are reported as remaining visual-review item (no corrective
  shapes/twist helpers yet).
- **D3 PASS (automated; owner review pending) — Rig Inspection + skinned GLB:**
  browser rig mode offers mesh/skeleton/names/axes/opacity toggles, selectable
  66-joint hierarchy, local X/Y/Z sliders, 11 FK test presets, bind reset,
  selected-bone weight heatmap, weights diagnostics, live refit under morph
  changes, rigged JSON save/load + invalid rig rejection. `GET /api/rig`,
  `GET /api/rig/weights?bone=...`, `POST /api/evaluate` rig response and
  `POST /api/export?format=glb` implemented. Skinned GLB carries 66 joints,
  inverse binds, 4 materials, UVs, 15,063 render verts / 27,596 tris and
  normalized strongest-4 influences (full max-7 weights remain authoritative;
  measured 4-influence max error `1.43e-7 m` neutral, `2.19e-5 m` test pose).
  Blender roundtrip of neutral and test-pose GLB passes: 66 bones, weights
  normalized max 4, zero unweighted/nonweighted-bone weights, evaluated
  position max error `4.77e-7 m` neutral / `2.19e-5 m` test pose. 5 unit + 14
  integration Rust tests and 82/82 Playwright browser checks pass; headless
  SwiftShader ~28 fps is not hardware sign-off.
- **Owner gate D review pending before expansion:** inspect all FK motions,
  clipping/collapse/axes/drift, heatmap, morph refit, rigged saves and neutral
  + posed GLB in Blender. The existing Phase C undergarment preview remains a
  rough optional preview shell (owner feedback noted: paint-like/blocky, not a
  fitted garment); modular part library/fitted garments/hair, IK controls,
  twist helpers and animation clips remain deferred.

## Implementation evidence — 2026-12-18 (Phase D follow-up and Phase E1–E3)

Owner reviewed the local rigging and accepted the core Phase D skeleton
extraction, automatic fitting, FK skinning and inspection as the working
prototype baseline (commit `55bfb90` preserved as known-good checkpoint).
Modular clothing/MHCLO, IK/twist/corrective tooling and final deformation
quality remain outstanding. Evidence/commands/measurements:
[`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md),
[`tools/character-studio/README.md`](../tools/character-studio/README.md),
animation asset notes:
[`tools/character-studio/assets/animations/README.md`](../tools/character-studio/assets/animations/README.md).

- **D follow-up PASS — corrected deformation diagnostic:** new
  `src/diagnostics.rs` replaces the fixed-world >90° normal metric with
  rotation-aware flips (rest normal rotated by local blended skin rotation),
  triangle area/edge stretch, severe compression (<10% area), severe stretch
  (>2.5× area), degenerate triangles and body self-intersection pairs vs rest
  baseline. Elbow 95° raw >90° count 930/936 is legitimate rotation; corrected
  local-rotation flips is **0**. Remaining real candidates reported: knee ~8–10
  flips, hip flex R 4 flips + 3 compressions, head turn 3 flips, deep crouch 68
  flips + 8 compressions and elevated self-intersections; no degenerate
  triangles. LBS and the 66-joint skeleton were retained; no DQS, twist helpers
  or corrective shapes added without demonstrated visual problem.
- **D follow-up PASS — equipment sockets verified with attached proxy objects:**
  socket evaluation now returns world axes; browser adds 11 simple attached
  proxy meshes via Socket proxies toggle; Rust and Playwright verify fixed
  parent-local offsets, correct world-proxy transforms and follow-parent
  movement under pose (`gripMove 0.362 m`, `shieldMove 0.155 m`, relative error
  ~`7e-18 m`). Screenshot `rig_socket_proxies.png`.
- **E1 PASS (automated) — Walking extraction and rest-space mapping:** owner
  `Walking (1).fbx` action `Armature|mixamo.com|Layer0` extracted untouched into
  tracked `assets/animations/mixamo_walking_v1.json.gz` (30 keyframes @30 fps,
  duration `0.966667 s`, 52 animated weighted bones, 13 static leaf markers,
  source scales ≈1, non-Hips translation 0). Local deltas relative to imported
  A-pose rest map by exact name onto fitted rig
  (`world = parent_world * fitted_rest_local * pose_delta`); source Hips
  horizontal world displacement decomposed onto `las_motion_root`, Hips keeps
  rotation + vertical residual bob (`0.0472 m`). Reconstruction vs source Hips
  world `<1e-4`; root-motion variant preserves original stride `1.463706 m` over
  `0.966667 s` (`1.514178 m/s`); in-place variant keeps root at origin and max
  horizontal pelvis displacement `<1e-4 m`. Source timing/rest/bind/provenance
  stored in asset; animation data independent of appearance/anatomy JSON.
- **E2–E3 PASS (automated; owner review pending) — browser playback and
  multi-body preview:** new Animation (Phase E) panel: clip/variant selects,
  Play, Pause, Reset bind, timeline scrubber with seconds/frame label, Loop
  checkbox, Speed `0.25×–2×`, mapping/status readout; shortest-path slerp +
  translation interpolation drives `rig.pose`; scrubbing/paused states use
  live Rust skinning. Loop seam
  in-place ≤`8e-6 m`; root-motion loop matches after stride shift (`~7e-6 m`);
  non-loop stops at duration; reset bind error `1.2e-7 m`. **Playback smoothness
  follow-up (owner panel feedback, two attempts):** first removed the 33 ms
  throttle with per-frame `POST /api/playback/evaluate` binary responses
  (~519 KB), but real-hardware playback still stuttered because the critical
  path remained a per-frame HTTP round-trip (headless verification was
  rAF-capped near 25 Hz and masked this). Current fix makes live playback fully
  local: fetch static `GET /api/rig/skin-weights` + per-appearance
  `POST /api/rig/playback-bind` (fitted 66-joint bind matrices + base
  positions) once, then each rAF runs the same FK/LBS/smooth-normal math in
  browser with zero per-frame HTTP. Appearance/detail sliders mid-animation
  trigger latest-wins bind refresh while playback continues (~18 ms headless).
  Parity vs Rust at same pose: positions/normals max diff `0`, joints/axes/
  sockets ≤`5e-16`; local skin p50/p95 `1.3/2.6 ms`, applied `39.9 Hz` vs
  headless rAF `40.1 Hz`. Deterministic `render_animation_video.js` pipeline
  captures exact-time frames to MP4/GIF (`out/video/walk_in_place_human_female_60.{mp4,gif}`).
  Hardware 60 Hz confirmation still pending owner panel check; status shows
  live Hz/local skin ms. Prior E1–E3 preserved at tag
  `checkpoint-phase-e1-e3` (`19b087c`). Body preview buttons
  preserve clip/time while switching human female, human male, tall/slender and
  short/stocky; Rust tests include dark elf male too. 66 joints, fixed bone
  lengths `<1e-4 m`, connected chain gaps `<1e-4 m`, finite skinned geometry and
  stable topology on all. Finger animation amplitudes every digit both sides
  (`19.1°–44.9°`). Measured foot-contact limitation: lowest foot Z range
  female `−0.0093..0.0152 m`, male `−0.0086..0.0117 m`, tall/slender
  `0.0105..0.0463 m` (float), short/stocky `−0.0270..0.0040 m` (penetration);
  per-shape ground/foot correction is **not implemented** and is a reported
  owner-review defect. 5 unit + 15 integration Rust tests and 101/101 Playwright
  browser checks pass; headless SwiftShader ~40 fps is not hardware sign-off.
- **Not started:** MHCLO modular clothing, IK/twist/corrective controls,
  E4 additional clips/library management, E5 V2BM comparison, E6 animated GLB
  export, E7 manual editing; current GLB export remains static current-pose
  skinned geometry.

## Implementation evidence — 2026-12-18 (Phase E importer gap + Phase F docs reconciliation)

Owner requested, before Phase F, confirmation that standard Mixamo animation
FBX downloads from default Mixamo humanoid characters can be imported and
automatically retargeted onto the canonical 66-joint skeleton without manual
rigging. This path was missing in Phase E1–E3 (only one offline Blender
extraction of the owner A-pose FBX existed). Implemented and validated now:

- **Rust binary FBX importer + retargeter:** `src/fbx.rs` (bounded binary FBX
  7000–7700 reader; Mixamo armature rest `Lcl Translation`/`Lcl Rotation`/
  `PreRotation` and animation curve extraction) and `src/mixamo_import.rs`
  (world-pose retarget onto canonical rest-local deltas, Hips displacement
  split into root motion + vertical/residual with target/source rest hip-height
  scaling, automatic `root_motion`/`in_place` variants and provenance/metrics).
  No Blender/Python at runtime; source FBX files remain untouched.
- **Workflow:** Animation panel **Import Mixamo FBX…** uploads raw binary FBX
  to `POST /api/animations/import?filename=...`; imported clip appears in the
  selector marked `(imported)` and plays on any supported humanoid through the
  existing local display-rate LBS path. Imported clips are session-local in the
  running server (not persisted across restart). Caps: 4,000 samples, 64 MiB
  upload; standard Mixamo bone names/hierarchy and rotations + Hips translation
  only; binary FBX only; rejected with explicit diagnostics otherwise.
- **Validation:** local read-only downloads tested: owner with-skin A-pose
  `Walking (1).fbx` (reproduces tracked clip rotations ≤`3.9e-6`, root/hips
  ≤`1.1e-7 m`, stride 1.463705 m), owner in-place `Walking (2).fbx` (stride
  2e-8 m), stock no-skin T-pose `Walking.fbx` (rotations ≤`3.9e-6`, scale
  0.995836, stride 1.457611 m), stock no-skin `Walking female.fbx`/`Walking
  male.fbx` (30/32 frames, scale 0.849993, strides 1.377/1.568 m), and stock
  `Silly Dancing*.fbx` no-skin/with-skin (60 fps, 230 frames: rotations agree
  ≤`6e-7`; with-skin rest offset shifts root displacement by ~1.32 cm). Clips
  evaluate finite with 66 joints on human female, human male, dark elf male,
  tall/slender and short/stocky. Browser upload/play/body-switch/reject and
  HTTP endpoint security/idempotency tested.
- **Checks:** 5 unit + 17 integration Rust tests pass; Playwright **105/105**
  checks pass; clippy/fmt/workspace tests/zone check pass. Full measurements:
  [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md).
- **Documentation reconciliation:** added
  [`docs/character-studio-modular-parts.md`](character-studio-modular-parts.md)
  and
  [`docs/generated-asset-harvesting.md`](generated-asset-harvesting.md) from
  `origin/main` unchanged; preserved newer local prototype/rig/results progress
  rather than replacing it with older main-branch versions. No Phase F1/F2–F6
  clothing, hair, physics, IK or secondary motion implementation was started.


## Implementation evidence — 2026-12-18 (Phase F1 fitted CC0 blouse/tunic)

Phase F1 modular clothing is implemented locally and automated-verified; owner
visual review is pending. F2–F6 (hair, rigid equipment, secondary chains/cloth)
remain not started, and no game renderer/gameplay/server files changed.

- **Baseline asset:** tracked derived CC0 blouse/tunic at
  `tools/character-studio/assets/parts/cc0_elegant_blouse/` (OBJ/MHCLO/MHMAT/
  `part.json`/README) isolated from untouched installed MPFB 2.0.18
  `female_elegantsuit01` (explicit CC0 September 2020); 1,810 verts, 2,026
  render verts, 1,732 quads / 3,464 tris, 1,810 correspondence rows.
  Reproducible via `art/lab/character-studio/tools/derive_mpfb_part.py`.
- **Rust authority (`src/parts.rs`):** strict bounded MHCLO/OBJ/MHMAT parser
  (weighted/direct bindings, per-axis scale refs, offsets, inclusive
  `delete_verts` ranges, path confinement, explicit license checks rejecting
  unknown/missing/mismatched licenses), fitting on unposed morphed canonical
  body, weight transfer through mapping (1,810/1,810 weighted, max 5, sum ~1,
  no nondeforming joints), conservative non-destructive body mask (4,016 /
  27,596 visible body triangles; 2,006 source faces; all-3-corners policy +
  safety margin above the hem so body remains continuous under the hem) and
  part evaluation. `/api/parts`, `/api/parts/<id>`, texture routes, state
  validation, `/api/evaluate` `modular_parts`/`body_mask`, and
  `/api/rig/playback-bind` part base positions added.
- **Parity:** offline MPFB 2.0.18 clothing-fit oracle
  (`tools/mpfb_part_oracle.py` + `compare_part_oracle.py`) matches Rust base
  body max `5.98e-7 m`, fitted garment max `5.99e-7 m`, bounds diff
  `2.38e-7 m`.
- **Browser F1:** part picker/equip/unequip, tint, wireframe, body-mask toggle,
  coverage overlay, diagnostics, reset, save/load, multi-body/pose/walk preview
  with local garment skinning parity (`max diff 0` vs Rust at same walk pose).
  Blouse fits human female, dark elf female, human male, tall/slender and
  short/stocky; canonical body topology/helpers unchanged; masks toggle
  non-destructively.
- **GLB:** visible parts append as separate skinned mesh node
  `Part:cc0_elegant_blouse` sharing skin 0 / 66-joint skeleton and inverse
  binds; body mask filters covered triangles; tinted part material; 5
  materials total. Blender 5.3 roundtrip passes neutral + test pose (neutral
  body `4.26e-7 m` / part `3.59e-7 m`; test pose body `1.59e-6 m` / part
  `2.62e-4 m` strongest-4 truncation of 5 authoring influences); legacy Phase
  D body-only roundtrip still passes.
- **Checks:** 5 unit + 20 integration Rust tests, **117/117** Playwright
  browser checks, clippy/fmt clean. Screenshots
  `art/preview/character-studio/f1_blouse_*.png`; evidence in
  [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md).
- **Known limitations:** skinned-only (no cloth simulation/collision/secondary
  motion), derived blouse omits source skirt and uses conservative top-only
  mask, local texture PNGs ignored by Git (missing reported explicitly), posed
  garment clipping not visually signed off; F2–F6 not started. F1 is an
  engineering baseline, not the production shirt. External code-review
  handoff: [`character-studio-f1-code-review.md`](character-studio-f1-code-review.md).

## Implementation evidence — 2026-12-18 (post-F1 review prerequisites + generated-hair pilots / peasant assessment)

Owner accepted F1 as a working engineering prototype (tag
`checkpoint-phase-f1-modular-blouse` preserved) and logged the prefab blouse's
neckline/shoulder clipping as a future F3 regression case (do not polish the
prefab blouse for F1). Before expanding the library, the requested foundation
fixes were implemented and verified; then the H2 generated-hairstyle pilot was
attempted and the owner peasant model inspected. No secondary hair motion,
cloth simulation, skeleton change or production game change was made.

- **Persistent Mixamo imports:** imported/retargeted clips are saved atomically
  as gzip JSON under `art/lab/character-studio/out/imported_animations/`
  (`--animation-dir` / `CHARACTER_STUDIO_ANIMATION_DIR` override), reloaded on
  server start with validation, and corrupt/escaping files are skipped with
  explicit warnings; source FBXs are never copied/modified.
- **Textured/tinted/opacity GLB materials:** embedded diffuse/baseColor, normal
  and AO PNG/JPEG images/textures/samplers; `baseColorFactor` = effective linear
  sRGB tint (optional `hue_shift`/`saturation`/`brightness` HSV controls) with
  alpha = material opacity; `BLEND` mode below 0.999; normal/AO strengths;
  `doubleSided`. Verified by Rust byte/accessor/opacity tests, Blender 5.3
  imported node-graph checks (Principled BSDF, Mix multiply, Normal Map,
  occlusion group, Alpha Math multiply) and rendered previews
  `out/glb/f1_material_preview.png` / `hair_material_preview.png`.
- **Canonical topology fingerprints:** every `part.json` requires matching
  `asset_pack` and `topology_sha256`; tooling/derivation writes them and loader
  rejects missing/mismatched values before fitting.
- **Slots/status/multi-part masks/path hardening:** allowlisted equipment slots
  with visible-part conflict rejection; required `commercial_status`
  (`commercial_approved`/`experimental`, `LOCAL-EVALUATION-ONLY` only for
  experimental); multi-part mask triangle/source-face union diagnostics;
  canonical symlink-safe path confinement rejecting escape/absolute/traversal
  and unsafe texture/sidecar paths; explicit missing optional texture/sidecar
  warnings; tolerant optional part loader skips malformed optional part dirs
  with warnings while strict loader tests still reject.
- **H2 generated hairstyle pilot (experimental/local-only):** local Qwen-Image
  2.1 plates -> keyed 4-view -> Pixal3D multi-view donor (57,789 verts / 79,986
  tris, 156.3 s); extracted 39,901 hair faces decimated to 9,000 tris / 11,007
  verts; MHCLO direct correspondence to canonical hm08 scalp with canonical
  scale refs + rigid `mixamorig:Head` binding; neutral pale strand-detail
  albedo with independent absolute tint + HSV controls. Verified on human
  female and dark elf female (pointed ears, skin `#566478`), colour sweep
  black/brown/red/blonde/silver/white, head turn, walk playback parity exact,
  save/load, and hair GLB Blender roundtrip (neutral `3.0e-8 m`, test pose
  `2.45e-7 m`). Part is `harvested_platinum_bob`, `experimental`,
  `LOCAL-EVALUATION-ONLY`, double-sided open shell, no mask, no dynamics.
  Experiment records/scripts in `art/lab/generated-asset-harvesting/hair_pilot/`.
- **H2b Gemini four-view image-to-3D-to-hair pilot (experimental/local-only):**
  four owner-downloaded Gemini webp plates (front/back/actual left/actual
  right) -> keyed conditioning views -> local Pixal3D multi-view donor
  (57,124 verts / 79,988 tris, 183.1 s). Flaw isolation by stage:
  reconstruction-stage face/shoulder texture artifacts remain non-hair and are
  excluded; default F1 color thresholds missed warm-shaded lower strands
  (24,752 vs 35,960 classified with tuned 0.28/0.28/0.19 thresholds and
  overlays); donor UV-split vertices fragmented the shell until position-welded
  before decimation + OBJ UV dedup (29,354 -> 18,558 -> **5,046 verts /
  9,000 tris / 10,508 render verts**, 2 components, 9.65% boundary edges,
  0 degenerate tris). Fitted `harvested_gemini_bob` rigid Head-bound on
  human female and dark elf (canonical rest bounds x ±0.1025, y
  −0.0545..0.1545, z 1.4055..1.6300 m); residual minor scalp/ear clearance
  penetration (signed min −7.86 mm human / −13.6 mm dark elf), small
  parting/forehead holes and jagged decimated tips are documented. GLB
  roundtrip neutral hair `2.3e-8 m` / test pose `2.43e-7 m`; material preview
  `out/glb/gemini_hair_material_preview.png`; report in
  `art/lab/generated-asset-harvesting/gemini_bob_pilot/diagnostics/flaw_isolation.md`.
- **H0 peasant model assessment:** owner original
  `test/Meshy_AI_peasant_biped_rig_20261212_animate.glb` is one fused
  8,329-vert/10,000-tri single-material atlas shell (one connected shell after
  weld) with no separate garment/rigid layers; local Hunyuan/Trellis/deskirt
  candidates likewise fused single shells. Direct reusable clothing extraction
  rejected; report at
  `art/lab/generated-asset-harvesting/peasant_assessment/peasant_assessment.md`.
- **Checks:** 5 unit + 24 integration Rust tests, 129/129 Playwright browser
  checks, clippy/fmt clean; F1/legacy GLB roundtrips, hair GLB roundtrip,
  opacity/double-sided Blender import verified. New screenshots
  `hair_pilot_human_female.png`, `hair_pilot_blonde.png`,
  `hair_pilot_dark_elf.png`. Full measurements in
  [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md).


## Implementation evidence — 2026-12-19 (animated GLB baseline)

- **Export implementation:** `src/glb.rs` gained `export_glb_with_animations`
  / `GlbAnimation`; static `export_glb` remains backward compatible (matrix
  nodes, no `animations`). Animated exports use explicit joint TRS nodes, rest
  base transforms, named glTF animations (`<clip>__root_motion`,
  `<clip>__in_place`), preserved source times (30 keys @ 30 fps, 0..0.966667 s),
  normalized/sign-continuous quaternion outputs, rotation channels for source
  weighted joints, root translation for root-motion and explicit zero root
  translation for in-place (preventing stale root pose when switching actions),
  plus Hips translation. Materials, textures/tints/opacity, body mask, separate
  skinned modular parts and shared 66-joint skin are retained. Clip/variant
  names, source metadata and root policy are embedded in animation extras.
- **API / UI:** `POST /api/export?format=glb&animation=<id>&variant=both|root_motion|in_place`
  exports animated GLB with validation errors and
  `X-Character-Studio-Animation-Count` / `...-Names` headers. Animation panel
  gained **Export animated GLB** (both variants for current clip); static GLB
  path unchanged.
- **Rust integration test:** new
  `phase_e_animated_glb_export_variants_materials_and_parts` verifies TRS nodes,
  rest base transforms, channel sets, timing accessors, quaternion agreement
  with Rust solve, root stride 1.463706 m vs zero in-place root, identical body
  rotations across variants, textures/images/materials, masked body and two
  equipped parts, static regression, HTTP both/one/error paths. 25 integration
  tests pass.
- **Blender playback verification:** exported local fixtures
  (`human_female_blouse`, `dark_elf_equipped` with blouse + experimental
  platinum hair) via `art/lab/character-studio/tools/export_animated_glb_fixtures.py`,
  then ran `verify_animated_glb.py` in Blender 5.3. Both GLBs imported with 66
  bones, two named actions at frames 0..29 @30 fps, 13,047 rendered body vertices
  / 23,580 body triangles (4,016 masked), textured materials and skinned parts.
  Blender evaluated depsgraph body/part positions matched Rust reference poses
  at frames 0/7/15/22/29: max body error **0.000260 m** (strongest-4 weight
  truncation), blouse max **0.000091 m**, rigid hair max **0.0000008 m**.
  Root-motion Blender root travel **1.463705 m**; in-place **0.0 m**. Report:
  `art/lab/character-studio/out/animated_glb/animated_glb_verification.json`.
- **Browser:** existing Playwright suite now includes animated GLB download
  check (names, TRS nodes, 30-key timing, no matrix nodes) and passes
  **130/130**. Full body animation still has known foot-contact float/penetration
  (unchanged baseline defect; contact correction remains later). No production
  game/renderer/skeleton/topology change.


## Implementation evidence — 2026-12-19 (initial Animation Studio layers)

- **Reusable Rust library:** new workspace crate `crates/pose-compose` (`8`
  unit tests) implements deterministic clip sampling, per-joint masks,
  deterministic priority/tie ordering, override/additive blending, smooth
  envelopes, interruption fade, pure timeline evaluation, full-body
  suspending overrides (locomotion phase resumes without reset), claim-aware
  constraint hooks, and separate clip-sampling/pose-composition timing.
- **Integration/API:** `tools/character-studio/src/studio.rs` adds normalized
  demo clip mapping, original manual clips
  (`assets/animations/manual_studio_clips_v1.json`), demo scenario
  (`assets/animations/studio_demo_walk_gesture_shield_v1.json`),
  `GET /api/studio/demo`, and `POST /api/studio/evaluate` (JSON composed
  pose/claims/conflicts/joint heads/sockets/skinned positions + separate
  `clip_sampling_ms`, `pose_composition_ms`, `rig_fit_ms`, `fk_ms`,
  `skinning_ms`, `socket_updates_ms`). New integration test covers world-space
  feet, root-motion, determinism/loop wrap, priority/interruption, full-body
  suspend, tall-body proportion, timings and HTTP; crate total becomes 5 unit +
  26 integration tests.
- **Dedicated browser workspace:** `/animation-studio` (linked from Character
  Studio topbar) provides sections for full-body locomotion, upper-body
  actions, masks & priorities, timeline playback/scrub, bone selection/pose
  inspection, existing equipment + procedural shield proxy, disabled
  attention/focus placeholder and performance table. Browser module
  `web/pose_compose.js` mirrors the Rust library; live loop fetches bind/clips
  once and runs sampling/composition/FK/skinning/sockets locally with zero
  per-frame HTTP. Existing Character Studio checks still pass **130/130**.
- **First experiment:** `walk_gesture_shield_v1` combines existing Mixamo
  Walking with manual upper-body reach gesture (priority 20) and shield
  raise/hold/lower (priority 40) that interrupts gesture over 0.20 s and
  resolves overlapping Spine1/Spine2 claims to shield. Existing CC0 blouse and
  optional experimental hair parts follow composed pose; procedural shield
  disc follows `socket_shield.L`.
- **Measured verification:** `animation_studio_verify.js` passes **30/30**
  checks; max Rust/JS quaternion angular diff `5.2e-8 rad`, joint heads
  `6.0e-8 m`, sockets `4.4e-16 m`, body/part positions exact (`0`), claims/
  active layers/conflicts equal across demo plus additive, equal-priority tie
  and full-body suspend configs. World-space root/pelvis/leg/foot joints and
  all 6,096 lower-body-weighted canonical vertices have **0 drift** versus solo
  locomotion at composite times 0.62/0.98/1.8/2.85 s (in-place) and
  0.5/0.62/0.98 s (root-motion), on human female, dark elf, tall/slender and
  short/stocky bodies; root-motion moves root `0.7303 m` at t=0.5. Backward
  scrub/replay exact; loop wrap ≤`2.1e-15` quaternion component; pause holds;
  identical trigger events replay identically.
- **Visual review artifacts:** local screenshots
  `art/lab/character-studio/out/review/animation_studio_{gesture,interrupt,shield_hold,shield_lower,dark_elf_shield}.png`
  and mirrored copies under `art/preview/character-studio/`; machine-readable
  evidence `art/lab/character-studio/animation-studio-verification.json`.
- **Limitations / stopped scope:** no active attention/gaze/IK solver or UI, no
  manual keyframe editor/contact correction, no directional locomotion library
  or combat gait comparison, no layered GLB export or interactive play mode;
  procedural shield pose is a simple first-pass demonstration; known foot
  contact float/penetration on walk remains. These wait for owner visual review
  of this checkpoint.


## Implementation evidence — 2026-12-19 (initial attention/focus + contact IK)

- **Library (`crates/pose-compose`):** aim direction/dead-zone/cone/per-axis
  limits, world-axis-to-rest-local delta conversion, rotation-between helpers
  and analytical two-bone IK reach/pole math; **10 unit tests**.
- **Studio/API:** attention profiles `upper_body`/`head_neck`/`eyes_only`
  (last reports missing eye-bone coverage, no fabricated joints), deterministic
  auto-orbit + reaction delay, claim-aware skipping and explicit
  `allow_constraints`; right-hand head-relative 2-bone IK with reach clamp and
  blocked-chain reporting. `/api/studio/demo` includes `attention`/`ik_contact`
  configs; `/api/studio/evaluate` accepts overrides and returns attention/IK
  metadata + `constraints_ms`; playback-bind adds `bind_local_rotation_xyzw`.
  New Rust integration test covers claims, wrist accuracy (`<1e-4 m`), limits,
  loop/determinism, far-target clamp, allow_constraints, timings and HTTP;
  total **5 unit + 27 integration tests**.
- **Workspace UI:** section 6 provides target X/Y/Z fields, presets
  (front/right/left/above/behind/reset), draggable orange target gizmo, auto
  orbit/radius/period/delay, dead zone/cone/max yaw/pitch, profile selector,
  attention status, hand IK enable/offset/weight/status, and a `constraints`
  row in performance profiling. JS mirrors Rust aim/IK math; live playback
  still uses zero per-frame HTTP.
- **Checks (`animation_studio_verify.js`, 44/44):** Rust/JS parity max
  quaternion angle `5.2e-8 rad`, joint head `5.8e-8 m`, body/parts exact,
  attention/IK metadata equal. Gesture claims block all 4 attention joints and
  all 3 right-arm IK bones with `0` pose difference; shield claims skip
  Spine1/Spine2 while Neck/Head aim and right-hand IK reaches the Head-relative
  anchor (`6.9e-16 m` error) with feet drift `0`; behind target clamps to
  -70° yaw / 4.6° pitch from 167.3° raw; dead zone and coincident target return
  neutral; eyes-only unavailable; auto-orbit delay shifts target 0.094 m while
  loop wrap is exact; out-of-reach IK clamps with 2.02 m residual; explicit
  allow_constraints permits both constraints with Rust parity; camera view
  changes do not move target/pose. Existing Character Studio suite still
  130/130.
- **Visual artifacts:** `art/lab/character-studio/out/review/animation_studio_attention_target.png`,
  `animation_studio_shield_attention_ik.png` and mirrored
  `art/preview/character-studio/` copies; verification JSON
  `art/lab/character-studio/animation-studio-verification.json`.
- **Limitations / stopped scope:** no dedicated shield-aim target, no eye-only
  joint support (reported unavailable), no manual keyframe/FK-IK editor,
  contact correction, combat overrides/full-body visual demo, interactive
  input preview, layered export or V2BM. Reaction timing is deterministic
  target-track delay, not stateful smoothing. Owner visual review required
  before the next gate.


## Implementation evidence — 2026-12-19 (directional locomotion + independent targets)

- **Directional locomotion:** `pose-compose` + JS mirror implement an optional
  backward-compatible directional base over actor-local velocity `(vx, vy)`:
  `atan2(vx,vy)` heading (0° forward, 90° right), integrated distance/stride
  phase across velocity keys, 4/8 slot smoothstep weights with 360° wrap and
  shared-phase sampling. `derive_directional_locomotion.py` derives 8
  phase-aligned validation cycles from untouched Mixamo Walking into tracked
  `directional_locomotion_derived_v1.json.gz` (status
  `derived_placeholder_validation`; 8×30 frames, 0.966667 s, stride
  1.46370554 m). Four families × two modes are exposed with validation holds,
  priority-10 arm claims/`allow_constraints` and shield/staff/dual-dagger
  proxies; demo actions still override at P20/P40.
- **Independent targets/smoothing:** section 6 adds deterministic lookback
  smoothing (`τ`) for moving attention targets (static targets unchanged,
  scrub/loop identical), independent shield-hand target left-arm IK (world
  draggable teal gizmo or head-relative offset, weight, claim-aware skip), and
  keeps right-hand contact IK on the existing Head-local anchor. Section 1 adds
  circular direction dial, direction number, speed m/s, family/mode selectors
  and live velocity/weights/phase/provenance readouts.
- **Checks:** `animation_studio_verify.js` **72/72** pass. Parity max
  quaternion `5.2e-8 rad`, joint head `6.0e-8 m`, positions exact; cardinal vs
  eight-slot pose `<1e-6 rad`; 359°↔1° seam `0.00310 rad` / phase diff 0;
  speed-key phase step `0.00218569` vs expected `0.00218623`; 180°/s turn max
  step `0.1844 rad`; forward contact coverage 1.0 / mean stance slide
  `0.00263 m/sample`; diagonal independent attention/IK/shield errors
  `<1e-15 m`; smoothing lag `0.0641 m`, loop target/pose diff `0`/`3.6e-16`;
  local p50/p95 `4.9/6.6 ms` headless SwiftShader. Totals **5 unit + 29
  integration** tests + **13** `pose-compose` unit tests; workspace tests,
  clippy `-D warnings`, fmt, grey_hall zone check pass.
- **Visual artifacts:** local `out/review/animation_studio_directional_diagonal.png`,
  `animation_studio_independent_shield_target.png` and preview copies; JSON
  `art/lab/character-studio/animation-studio-verification.json`.
- **Stop/limitations:** owner visual review pending; directional cycles are
  placeholders without contact correction or authored combat gait; back
  hemisphere uses reversed validation cycles; smoothing is deterministic
  lookback lag, not stateful simulation; no manual keyframes, layered export,
  interactive preview or V2BM. No new artwork, production game, canonical
  skeleton/topology or source clip change.


## Implementation evidence — 2026-12-19 (manual authoring, equipment orientation & contact correction)

- **Manual authoring:** `/animation-studio` sections 7–8 add original authored
  clip editing (`authored_sword_attack_v1`, 6 keyframes/30 fps/1.0 s, original
  labels ready/windup peak/strike/follow-through/recovery/ready end),
  viewport joint picking + anatomical region buttons, local FK Euler edits,
  draggable wrist/shield target gizmos + target fields, insert/duplicate/delete
  keyframes, step/linear/smoothstep interpolation, undo/redo, frame scrub/step,
  and independent authored preview layer with existing mask/priority editor.
  Saving writes only `authored_*` clips to a separate local authored store;
  imported/tracked source animations remain immutable.
- **Equipment orientation + contact correction:** procedural sword/shield
  proxies follow editable grip transforms; global and authored IK support
  bounded world wrist orientation and shield facing (socket Z) with separate
  positional/rotational errors, clamp flags and claim-aware skipping while
  preserving elbow/knee pole. Manual keyframe/timeline foot-contact markers
  drive claim-aware Hips grounding + optional leg-IK anchor locking without
  changing root, directional phase or independent upper-body action.
- **Verification (`animation_studio_verify.js`, 92/92):** authored attack
  right-hand pos error `5.8e-16 m` / rotation `1.7e-6°`; shield pos
  `8.5e-16 m` / rotation/facing `~8.5e-7°`; Rust/JS authored/contact/equipment
  parity true (head `5.8e-8 m`); keyframe edit/undo/redo exact; interpolation
  step holds / linear in-between differs `0.240`; 5° wrist clamp yields
  positional `2.9e-16 m` vs rotational `154.27°`; global IK/shield clamp
  parity passes; contact anchors reduce slide `25 mm → ~0`; directional contact
  correction reduces mean ground error `0.0320 m → ~0` across human/dark-elf/
  tall/short preserving root/phase/upper-body/claims; save/reload persists
  edited keyframe/grips/anchors and delete-override restores tracked original;
  source library stays `mixamo_walking` only with `imported_count=0`. Local
  profile p50/p95 total `3.3/5.5 ms` headless SwiftShader.
- **Rust/tooling:** new integration test
  `animation_studio_manual_authoring_equipment_contact_and_http`;
  `pose-compose` 14 unit tests; character-studio 5 unit + 30 integration tests;
  workspace tests, clippy `-D warnings`, fmt and grey_hall zone check pass.
- **Visual artifacts:** `animation_studio_authored_{windup,strike,recovery}.png`,
  `animation_studio_authoring_panel.png` under local `out/review/` and
  `art/preview/character-studio/`; evidence in
  `art/lab/character-studio/animation-studio-verification.json`.
- **Stop/limitations:** owner visual review pending. CA1 retiming markers,
  synchronized event tracks, collision shapes/sweeps, dedicated combat gait,
  production gameplay/renderer/network changes and artistic asset generation
  remain unstarted. Derived directional cycles remain non-artistic placeholders.

## Implementation evidence — 2026-12-19 (CA1 combat authoring & manual-authoring usability)

- **CA1 attack authoring:** section 9 over immutable `authored_sword_attack_v1`
  and tracked `attack_definition_sword_slash_ca1_v1.json`; independent
  windup/strike/recovery durations, arbitrary retiming markers, source/retimed
  seconds+frames, total duration and per-segment speed, editable active attack
  windows, one-shot impact/sound event markers, cancel/recovery windows,
  deterministic preview (priority 65), play/pause/frame-step/cancel, event log,
  versioned `attack_definitions` store save/reload/reset. `0.7+0.4=1.1 s →
  0.7+0.3=1.0 s` verified (`0.75×→1.0×` strike speed); windows/events remap
  through the same map (`sound_whoosh` 0.8333→0.8 s, impact 1.0333→0.95 s);
  source keyframes unchanged; non-monotonic/out-of-clip maps rejected.
- **CA2 data interface only:** blade capsule, torso hurtbox, shield block box
  and sweep settings validated/persisted with
  `implementation_status: "interface_only_ca1"`, `solver_evaluated: false`,
  `collision_evaluation_implemented: false`; no hit detection, damage or GAS.
- **Usability:** shoulder/elbow/wrist quick FK buttons; solid interactive DRAG
  vs dashed INFO viewport gizmo labels; gold authored keys vs dashed
  interpolated samples strip/summary (6 keys at 0/8/14/18/24/30 vs 25 samples
  out of 31 frames; 6 keyframe-select options) resolving the owner's 30-frame
  confusion; Replace/Duplicate/Insert/Delete actual authored keys; common
  controls outside collapsible advanced settings/diagnostics; documented and
  validated machine-readable authored-clip and attack-definition formats for
  AI-agent authoring.
- **Verification (`animation_studio_verify.js`, 107/107):** preview at baseline
  attack 0.85 s samples source 0.8125 s (frame 24.375); Rust/JS parity max pose
  angle `3.0e-8 rad`, attack metadata equal; deterministic scrub/step/pause/
  replay/cancel/event log (3 one-shot events once per forward run; scrub/pause
  emit none); save/reload persists, Reset restores tracked example, source
  library remains `mixamo_walking` with `imported_count=0`; CA2
  `solver_evaluated=false`; local p50/p95 `3.2/12.1 ms`. New Rust integration
  test `animation_studio_ca1_combat_authoring_retime_events_and_http`;
  `pose-compose` 15 unit, character-studio 5 unit + 31 integration; workspace
  tests, clippy `-D warnings`, fmt and `grey_hall` zone pass.
- **Legacy suite/performance:** repeated with isolated clean animation store;
  all 128 functional checks passed, then retained failed HTTP performance
  target under host load average ~12–24 (`total_p95` `115.2 ms` vs unchanged
  `<=100 ms`; Rust p95 `4.29 ms`); failure kept in
  `out/review/legacy_http_perf_failure_2026-12-19.{log,json}` without relaxing
  the threshold.
- **Artifacts/stop:** `animation_studio_combat_authoring_ca1.png` and earlier
  authored/panel screenshots under `out/review/` + `art/preview/character-studio/`;
  evidence JSON `art/lab/character-studio/animation-studio-verification.json`.
  Owner visual review of CA1 + usability pending; CA2 shape/sweep solver, CA3
  integrated preview/export, authored combat gait and production combat remain
  unstarted. No artwork, renderer/network/rig/topology change.


## Implementation evidence — 2026-12-19 (CA2 offline collision authoring & CA1 review fixes)

- **CA1 review fixes:** half-open `[start,end)` windows for flags/events/shape/
  sweep eligibility; exact start/end/adjacent-interval events fire once
  (`AttackEventLedger`, `(from,to]` + start boundary, inclusive end, no
  duplicates on overlap/replay); cancellation disables future events, collision
  eligibility and sweep queries; source revision + canonical FNV-1a-64 content
  fingerprint validation; active collision window aligned to measured sword
  motion source `[0.3,0.8)` frames 9–24.
- **CA2 implementation:** editable sphere/capsule/oriented-box collision shapes
  attached to final FK/IK joints, raw sockets and equipment sockets (grip
  offsets/shield facing), with dimensions, local transform, role, active
  windows, swept/instant mode, one-shot and instant time. Offline adaptive
  sweep in reusable pose-compose geometry + Rust `collision.rs` + browser mirror
  with contact refinement, dense reference, budget exhaustion reporting,
  block-before-hurtbox policy, per-instance target hit ledger and ignored
  render-FPS metadata. Target mannequin procedural proxies with position/yaw/
  body proportions/crouch/shield/velocity controls; overlays render actual
  shapes, target proxies, ghost samples, base/tip paths and contact points.
- **Verification (`animation_studio_verify.js`, 116/116):** seven scenarios
  (contact hit `0.402992 s`, reach miss, crouch pass-over miss, shield blocked
  `0.382481 s`, moving target hit, narrow fast swing hit `0.41322 s`, instant
  one-shot `0.55 s` 3 samples/3 queries) match Rust with equal sample/query/
  substep counts and dense-reference agreement true; repeated ledger 0 new
  contacts/1 previously-hit suppression (30 duplicates suppressed in first
  run); budget override `max_substeps=2` reports exhaustion (3 samples/9
  queries/2 substeps); 15/30/60/144 fps identical 262 samples/758 queries/247
  substeps and contact time/position; joint-attached transform matches posed
  Spine2; overlays 2 attack shapes/3 target shapes/ghosts/2 paths/contacts.
  Local profile p50/p95 total `3.0/4.8 ms`.
- **Rust/tooling:** new test
  `animation_studio_ca2_collision_sweeps_scenarios_reference_and_http`; updated
  `animation_studio_ca1_review_fixes_retime_fingerprint_events_and_cancel`;
  `pose-compose` 16 unit; character-studio 5 unit + 32 integration; workspace
  tests, clippy `-D warnings`, fmt and `grey_hall` zone pass.
- **Legacy performance:** Character Studio browser suite repeated on clean
  isolated store: 128 functional checks passed, retained failed HTTP perf
  check (`total_p95 106.9 ms` vs unchanged `<=100 ms`, Rust p95 `3.79 ms`, load
  ~20) logged in `out/review/legacy_http_perf_failure_2026-12-19_ca2.{log,json}`.
- **Artifacts/stop:** `animation_studio_combat_authoring_ca2.png`,
  `animation_studio_ca2_{contact_sweep,crouch_miss,shield_block}.png` under
  `out/review/` + `art/preview/character-studio/`; evidence JSON
  `animation-studio-verification.json`. Owner visual review pending; CA3
  integrated preview/export, authored combat gait library and production combat
  remain unstarted.


## Implementation evidence — 2026-12-19 (CA2 viewport/UI performance regression fix)

- **Fix:** cached validation/source fingerprints with version/draft invalidation;
  static-vs-live UI split with write-if-changed helpers; pose/camera/overlay/
  scene dirty flags skipping solve/skinning/upload on paused orbit and idle
  frames; cached gizmo projection and stable overlay objects with recursive
  disposal; async UI sweep via `POST /api/studio/collision/evaluate` with
  `AbortController` + stale revision rejection (local JS parity path retained).
- **Verification (`animation_studio_verify.js`, 120/120):** 116 existing checks
  retained + four perf regression checks (cache hits/invalidation, camera-only
  and idle frame counters, async sweep without rAF stalls + stale rejection,
  overlay stability during playback).
- **Profiling (Playwright Chromium 1440×900 human_female, identical flags/stores,
  2.5 s scenarios):** headed NVIDIA RTX 3070 ANGLE/OpenGL — CA1/CA2-before/
  CA2-after FPS and p50/p95/p99/max frame ms: orbit `73.4 8.3/54.1/66.6/83.4`,
  `43.3 8.3/79.2/91.7/212.6`, `237.5 4.2/4.3/4.3/25.1`; ordinary
  `82.8 8.3/50.0/50.1/87.4`, `42.0 8.3/87.5/100.0/120.9`,
  `135.5 8.2/16.7/25.0/37.6`; attack no overlays
  `74.9 8.3/50.0/62.5/70.9`, `38.2 8.4/79.1/100.0/154.1`,
  `117.0 8.3/16.7/25.1/83.4`; attack overlays
  `67.2 8.3/58.2/70.8/70.9`, `33.4 8.4/75.0/95.8/633.4`,
  `105.9 8.3/20.8/25.1/154.2`. Orbit TaskDuration `3177→445 ms`, Layout
  `1751→20 ms`; attack-overlay long tasks `21→2`. Headless SwiftShader
  CA2-before→after: orbit `20.3→46.3 fps`, ordinary `20.8→21.8`, attack
  `18.1→18.5`, overlays `15.9→17.3` (raster-bound; Task/Layout much lower).
- **Sweeps:** before blocked main thread `350.1 ms` default / `2386.9 ms` dense
  reference (2 long tasks max `384`/`2412 ms`, 2–3 rAF frames/2.5 s); after
  async Rust `59.9–62.1 ms` default / `293.9–334.3 ms` dense, rAF continues
  (14–70 frames), one contact, dense-reference agreement true, stale results
  rejected.
- **Tests/tooling:** 129/129 Animation Studio checks; pose-compose 16 unit;
  character-studio 5 unit + 32 integration; workspace tests, clippy
  `-D warnings`, fmt, `grey_hall` zone pass. Legacy Character Studio suite on
  clean store: 128 functional pass then retained HTTP perf failure
  (`total_p95 113.5 ms` vs `<=100 ms`, Rust p95 `4.32 ms`, load ~23) logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2_perf.{log,json}`.
- **Artifacts/stop:** `out/review/perf_ca2/` harness + before/after JSON,
  `animation-studio-verification.json`; owner performance/visual review pending;
  stopped before CA3.


## Implementation evidence — 2026-12-19 (CA2 owner-environment audit, idle-frame fix & memory evidence)

- **Root cause:** running server 8787 was stale (PID started 14:44:54, deleted executable,
  serving CA2-before JS `9ba210…`/CSS `edabea…`) while perf commit `7f6aad0` landed
  15:13:24. Restarted 8787 now serves latest `4a249…` JS / `90a438…` CSS; owner tab
  needs reload.
- **Owner environment:** system Chromium 159 headed X11 NVIDIA ANGLE OpenGL 4.5.0,
  DPR 1, 1920×1080 window (240 Hz display), canvas 1425×592; Playwright default is
  Chrome for Testing 149 headless SwiftShader 1440×900, 2.5 s scenarios without scroll.
  Old 8787 paused settings scroll: 42 frames/3.5 s p50 125–146 ms, layout 3.6–4.2 s;
  latest: 709–796 frames p50 4.2 ms p95 8.4 ms, 0 long tasks. Suspending old rAF loop
  restored p50 4.2 ms and layout 0.35 s/3 s.
- **Memory audit:** 52 GB used is not a Character Studio leak: Shmem 19.7 GiB is mostly
  tmpfs `/tmp` 17.1 GiB (`/tmp/opencode` scratch), no swap, memory PSI 0; Character
  Studio server PSS 41–93 MB. Full 15.7-min soak kept JS heap 12–15 MB, DOM ~5,017,
  listeners 307–322, WebGL 12/2/8 stable, server ~80 MB; Playwright renderer PSS growth
  traced to CDP `Network.enable` response-body buffering, absent in raw CDP/no-devtools.
- **Fixes/verification:** paused idle stops rAF (0 ticks/render/eval over 130 s), FPS
  instrumentation counts each render once and separates rAF/eval/render rates, pagehide
  disposes WebGL/scene/context. `animation_studio_verify.js` **123/123**; evidence and
  traces under `out/review/perf_ca2/`. Stopped before CA3.


## CA3 integrated interactive preview, export & CA2 review-fix evidence (2026-12-19)

Bounded offline Combat Authoring experiment; owner visual review pending. No
production hit detection, damage rules, GAS, environmental physics, renderer,
networking, canonical skeleton or artistic asset generation.

- **CA2 code-review fixes (Rust + browser parity):** sweep windows now seed
  mandatory samples at source keyframes, retiming boundaries, shape-specific
  active-window boundaries and a bounded `max_time_step_s` interval in addition
  to adaptive weapon/rotation subdivision; subdivision decisions include
  relative target motion; contact refinement samples weapon and target shapes at
  the same intermediate timestamp; all swept and instant candidates are
  collected before chronological resolution (block-before-hit tie order) and
  per-instance ledger suppression; dense-reference validation uses an
  independent uniform time grid (with boundary seeds) rather than the adaptive
  solver; exhausted budgets report `result_status:
  "uncertain_incomplete"`, `uncertain`, `incomplete` and `warnings`/exhausted
  windows. Rust `collision.rs` unit regressions cover out-and-back weapon
  trajectories, fast targets crossing stationary weapons, short shape-specific
  windows, instant-before-swept chronological resolution, budget status and
  independent dense reference; browser parity solver checks mirror the same
  scenarios.
- **CA3 interactive preview (section 11):** clear mode indicator/body highlight;
  WASD actor-local directional locomotion over existing families/modes; mouse-
  aimed independent gaze/shield/weapon targets; toggleable target constraints;
  target mannequin position/yaw/velocity/crouch controls with live overlay;
  Space/button sword attack, F/button shield raise/hold/lower, X/button
  cancel/release, async on-demand full sweep. `AttackDefinition.locomotion_policy`
  (`full_body_override` default or `upper_body_with_locomotion`) drives attack
  event mask/suspend behavior; upper-body policy allowed locomotion time and
  directional velocity to advance during attack while lower-body joints stayed
  unclaimed by the attack layer. Verified live phase/volume overlays and
  current-frame contact (`hit sword_blade_capsule -> target_torso_box` at
  `0.403 s`), claim-aware early shield rejection (`attack_claim_priority`),
  cancel/shield interruption at `0.7 s` (`shield_guard_interrupt`), recovery
  cancellation at `0.73 s`, natural end after `1.0 s` with all four one-shot
  events logged, and explicit async full-sweep separation (0 collision HTTP
  requests during interactive playback; 1 on Analyze; paths/ghosts/contacts
  visible; exit restores demo timeline/layers).
- **CA3 reproducible export/persistence:** `POST /api/studio/export` supports
  modes `bundle` (`gon.combat_authoring_export.v1`), `composed_animation`
  (`gon.composed_animation.v1`) and `attack_definition`
  (`gon.attack_definition_export.v1`). Exports include deterministic 30 fps
  retimed frames (31 frames over 1.0 s, strictly increasing, no duplicate loop
  endpoint), composed rotations/translations, claims/active layers/conflicts,
  attention/IK/shield/authored/contact-correction constraints, equipment proxy
  and 11 socket transforms, joint heads, attack phases/windows/events/world
  collision shapes, impact/sound markers, rig `sha256` fingerprint, immutable
  source revision/content fingerprint (`fnv1a64:16efe12129aaa253`), definition
  fingerprint, cancellation/recovery windows and explicit root-motion policy
  (`preserve_source` or `in_place` stripping linear `las_motion_root`
  translation while preserving rotations/world alignment). Collision outcomes
  include bounded adaptive/dense-reference results with trace-free summary
  counts. Browser/Rust parity at frames 0/12/22/30: max pose quaternion delta
  `5.96e-8 rad`, translation `1.39e-17`, socket `3.11e-15`, equipment
  `6.52e-16`, shape transform `6.66e-16`; event states/timing match; contact
  outcome/position/time match within `1e-4` with dense-reference agreement true;
  root preserve translation `[-0.02793, 0, -0.34991]` vs in_place zero. Save/
  reload preserves `locomotion_policy`, `root_motion_policy` and
  `sweep_interface.max_time_step_s` without touching source clips.
- **Verification/tooling:** `animation_studio_verify.js` **129/129 pass**
  (123 retained + 2 CA2 review + 4 CA3 interactive/export/persistence checks);
  Rust `collision.rs` 6 unit, character-studio 11 lib + 33 integration tests
  (new `animation_studio_ca3_locomotion_policy_and_export_parity_http`),
  `pose-compose` 16 unit; workspace tests, clippy `-D warnings`, fmt and
  `grey_hall` zone check pass. Performance fixes from `7f6aad0` and `7010d78`
  retained; no long soak repeated.
- **Artifacts/stop:** `animation_studio_ca3_interactive_preview.png`,
  `animation_studio_ca3_export.png` (+ preview copies) and updated
  `animation-studio-verification.json`; owner visual review pending; stopped
  before the remaining Character Studio milestones.


## CA3 review follow-up — default upper-body attack, authored shielded combat locomotion, directional transitions & bounded corrections (2026-12-19)

Owner CA3 visual review follow-up; bounded offline authoring experiment only. No
production hit detection, damage, GAS, environmental physics, renderer/network,
canonical skeleton or artistic generation. Owner visual review of this follow-up
remains the stop gate before F2.

- **Upper-body attack composition (review issue 1):** tracked
  `attack_definition_sword_slash_ca1_v1.json` now defaults to
  `locomotion_policy: "upper_body_with_locomotion"`. Real UI verification (not
  direct hooks only) clicks into interactive preview, holds W, presses Space to
  attack, switches W→D during the attack, and checks windup (`0.22 s`),
  strike/recovery (`0.74 s`) and natural completion (`1.05 s`). Hips/leg/foot
  rotations, translations and joint heads match base locomotion at every phase
  (browser lower-body max rotation difference `≈5e-8 rad`, head difference `0`;
  Rust integration `<1e-5`), with no lower-body attack claims. Authored attack
  foot-contact correction is now gated to layers that actually own lower-body
  motion, so it cannot overwrite locomotion with a lower-body policy. Direction
  change during attack advances locomotion/distance/phase immediately; after
  completion the pose matches ordinary locomotion (`maxQ 5.16e-8 rad`, `maxH 0`).
  Selecting `full_body_override` through the real UI still claims hips/legs and
  freezes the locomotion clock for committed actions. Added regression
  `animation_studio_ca3_followup_authored_combat_locomotion_and_upper_body_attack`.
- **Genuine authored combat locomotion (review issue 2):** added
  `tools/character-studio/assets/animations/combat_locomotion_shielded_v1.json.gz`
  and reproducible generator
  `art/lab/character-studio/tools/author_shielded_combat_locomotion.py`.
  Four original `AuthoredClipMeta` cycles (`authored_combat_shielded_{fwd,back,right,left}_v1`,
  15 unique frames @30 fps, `0.5 s`, loop seam, 66 joints) use existing FK,
  analytical two-bone leg/arm IK, guard targets and keyed contact-correction
  metadata. `0.40 m` stride, `0.80 m/s` natural speed, `0.60` stance duty,
  `0.085 m` swing lift, toe ground `0`. No V2BM, Mixamo clip data or external
  mocap is used; provenance hashes are recorded, source clips are untouched.
  Forward/backward/left/right maintain forward combat facing without pelvis
  yaw fakery: authored shoulder yaw `−6.18…−6.84°`, pelvis yaw `±1.49°`
  (forward/back) or `±2.19°` (strafes). Left strafe is derived from the exact
  mirrored right-strafe trajectory (swapped lead foot, shield-left forward
  stagger preserved; runtime mirrored x difference `<3.4e-5 m`). New
  `shielded_combat` family (`original_authored_combat_locomotion_v1`) starts as
  the interactive preview default in `four_cardinal` mode with no upper-body
  override claims: attention/gaze (4 joints), right-hand weapon IK (2) and
  left-hand shield target (2) all solve independently with errors
  `<6e-16 m` and zero base claims/conflicts. Runtime 34-sample/phase checks for
  all four headings: contact coverage `1.0`, swing peak `0.083 m`, planted
  stance slide `0.00184–0.00232 m/sample` (analytic generator slide `0`), loop
  seam `≤3e-8 rad`. Four-cardinal diagonal blending evaluated at 45/135/225/315°:
  two 0.5 weights, shared phase, finite pose, Rust/JS parity max angle
  `4.21e-8 rad` (`dirDiff 1.11e-16`); no authored diagonal cycles were needed
  for this validation set. Old derived families remain honestly labeled
  placeholder validation cycles.
- **Directional transitions (review issue 3):** `DirectionalLocomotionConfig`
  adds adjustable `direction_transition_ms` (default `100 ms`, `0–2000`
  validated) in Rust `pose-compose` + browser mirror; section 1 and interactive
  preview expose 0–300 ms sliders. The transition is animation-only: a
  deterministic 64-sample moving history averages directional weights and
  locomotion weight, while gait phase remains analytic integration of the
  unchanged raw velocity track (no phase reset, direction intent immediate, no
  production movement/physics or input latency change). Interactive WASD records
  step velocity keys at the current wrapped clock and preserves accumulated
  phase/elapsed time through changes and timeline wraps. Verified deterministic
  D→W+D→W→W+A→A sequence max joint step `0.116 rad` at 100 ms vs `0.337 rad` at
  0 ms, phase exact; direct D→A lateral reversal max step `0.295 rad` vs
  `2.358 rad` at 0 ms, shoulder yaw stays within `±6.84°` and pelvis within
  `±2.16°`; movement-to-idle holds phase at `0.80` while locomotion weight
  fades `1→0` over 100 ms (`max step 0.295` vs `2.358` instant), ending identity.
  Real keyboard sequence, A+D & W+S opposing-input cancellation, and UI slider
  values 80/150 ms verified. Rust `pose-compose` unit test added (17 total).
- **Bounded CA3 corrections (review issue 4):** live contact indications now
  require an active attack window, an enabled attack volume, and a matching
  swept/instant shape window, and never report hits after cancellation or for
  inactive windows/shapes (`inactive_attack_window`, `inactive_collision_shape`,
  `inactive_shape_window`, `no_overlap`); real shape-card disable/enable and
  inactive shape-window cases verified. Interactive attack/shield events
  re-anchor to the wrapped timeline using accumulated elapsed time, so timing
  survives the 600 s wrap: attack started at `599.85 s` advances to `0.15 s`,
  `0.73 s` (strike/recovery, one-shot events fired once) and completes after
  wrap; shield started at `599.9 s` remains active at `0.1/1.1 s` and completes
  at `2.4 s`.
- **Review/verification/artifacts:** `animation_studio_verify.js` **134/134**
  checks pass (129 retained + 5 follow-up checks); Rust `pose-compose` 17 unit,
  `collision.rs` 6 unit, character-studio 11 lib + 34 integration; workspace
  tests, clippy `-D warnings`, `cargo fmt --check` and `grey_hall` zone check
  pass. Performance improvements from `7f6aad0`/`7010d78` preserved; no long
  soak repeated. Visual comparison artifacts:
  `animation_studio_ca3_followup_strafe_comparison.png` (old rotated-walk
  placeholder vs authored right strafe at 4 phases),
  `animation_studio_ca3_followup_authored_directions.png` (forward/right/back/left),
  plus single-frame old/new strafes under `out/review/` and `art/preview/character-studio/`.
  Updated `animation-studio-verification.json`; port 8787 release server restarted
  and served JS/CSS hashes verified (see final handoff).
- **Owner revised sequencing:** V2BM is deferred until the end of Character
  Studio development and is optional rather than a completion requirement; it
  is not used by this authored locomotion set. Stopped for owner visual review
  before beginning F2.


## CA3 follow-up — independent actor facing (target-facing / gaze-only / travel-facing) (2026-12-19)

Bounded offline authoring experiment only; no production combat, damage, GAS,
environmental physics, renderer/network, canonical skeleton, movement or new
artistic animation changes. Owner visual review remains the stop gate before F2.

- **Architecture:** separate rigid actor world orientation `Rz(-yaw)` about
  `actor_position`, applied once after FK/skinning/sockets/equipment/joint
  heads/parts/attack collision shapes; anatomical composed pose remains
  actor-local and claims untouched. World gaze/body/shield/weapon targets are
  converted into actor-local solver space; authored targets/contact anchors
  stay actor-local; target mannequin and environment stay world. Modes:
  `gaze_only`, `target_facing` (default interactive combat; WASD actor-local)
  and `travel_facing` (world movement input to actor yaw; gait converted to
  actor-local; gaze independent). Turn styles: immediate player-like yaw or
  rate-limited smooth NPC yaw on shortest 360° arc using explicit
  `previous_yaw_deg`/`turn_dt_s` state; gait phase preserved. Coincident target
  and target-loss flags fall back to base yaw. `DirectionalLocomotionConfig`
  adds `movement_frame`/`actor_yaw_deg` and result `world_velocity`/
  `world_direction_deg`. UI adds independent body target, shared-target
  convenience, turn controls/status, world-mode weapon IK, interactive default
  target-facing/follow-mannequin, blue actor-facing/green movement/orange gaze
  viewport indicators. APIs accept/return `actor_facing` config/result; export
  frames include `actor_facing` and in-place root stripping subtracts rotated
  world shift.
- **Parity/verification:** 8 target-facing angles match Rust/JS at max q
  `4.21e-8 rad`, head `5.79e-8 m`, socket `7.77e-16 m`; local anatomical pose
  invariant `5.16e-8 rad`; world outputs rotate exactly once; gaze-only yaw 0;
  smooth travel 0→90° at 120°/s yields 12° with phase 0.5 equal immediate,
  350°→10° wrap yields 2°; coincident/lost fallback flags verified;
  interactive off-center `[0.5283,1.1332]` target yaw `24.995°`, local strafe
  `90°`, world dir `114.995°`, upper-body attack lower-body `lowerQ 5.16e-8`,
  live hit `0.403 s`, local+remote sweeps hit `0.402504 s`, parity q
  `2.98e-8 rad`; smooth interactive yaw 20→88° with continuous phase; export
  HTTP actor frames/rotated in-place shift verified. `animation_studio_verify.js`
  **141/141** (134 retained + 7 actor-facing); `pose-compose` 20 unit,
  `collision.rs` 6 unit, character-studio 11 lib + 35 integration; workspace
  tests/clippy `-D warnings`/fmt/`grey_hall` zone pass. Artifacts
  `animation_studio_ca3_followup_actor_facing_angles.png`,
  `animation_studio_ca3_followup_actor_facing_strafe_attack.png` + five
  single-angle frames and verification JSON. Owner visual review pending;
  stopped before F2.


## Post-F6 engineering handoff for Astra (2026-12-20)

F3–F6 provide reusable authoring/validation machinery and an engineering
recipe; they do **not** constitute owner visual acceptance or production art.
Astra's bounded final assignment should work inside existing Character
Studio/Animation Studio and the same shared LAS Humanoid v1/hm08 contract,
with no second studio or disconnected workflow:

1. **Dark elf male/female visual refinement** — use
   `art/preview/character-studio/f6/dark_elf_complete.json` and the F3/F4/F5
   review recipes; refine proportions/materials, confirm equipment grip/shield/
   pouch fit and cloak/hair motion, and obtain explicit owner visual review.
2. **Reusable racial morphology controls** — author/validate morphology-driven
   detail controls (face, brow, cheek, ear, posture) using existing sparse
   targets and the F2A/F2B fitting contract; no hard-coded ear masks or second
   skeleton. Goblin anatomy/preset creation is not started and requires new
   morph/target authoring plus collision/proportion validation.
3. **Production sword and shield meshes** — replace procedural proxies while
   retaining `EquipmentContract` semantics (grip anchor/axes, handle dims,
   finger pose, shield attachment modes and support frames); no elastic blade
   deformations or conflicting IK claims.
4. **Starter armor/clothing** — author rights-cleared garments/accessories as
   fitted parts with masks, slot/layer rules, weight/fit checks, equipment
   contracts/collision proxies; retain F3 posed diagnostics and F5 cloth policy
   (rigid metal never cloth).
5. **Hairstyles and texture/UV production** — extend the F2B lock/UV approach
   into an actual reviewable style set only after owner approval; preserve
   directional atlas padding and shading response; do not resume donor
   harvesting or a large library without scope.
6. **Locomotion and combat animation refinement** — author clips/layers in
   Animation Studio/Combat Authoring with existing claims/contacts/collision
   interfaces; verify secondary/cloth compatibility and GLB/cached export.
7. **Complete Blackguard and goblin character proofs** — Blackguard needs
   production rig/art/equipment quality beyond the experimental 10k-triangle
   Custom Models fixture; goblin requires new authorized anatomy/preset
   authoring first. Neither is production-ready.

CS-06R engineering status before production art: (a) constrained QEM is
implemented with actual viewport preview/export and 5000/7500 candidates;
clustering remains rejected. Owner must select acceptable quality/target —
QEM 5000/7500 still show faceted closeup hands/blouse and are not production
acceptance. (b) Offline dynamic interchange is implemented (`glb_dynamic`
baked secondary extension nodes/tracks preserving base 66-joint skin; separate
`las.cloth_point_cache v1` with offline reconstruction; baked-once corrective
metadata) but there is no runtime consumer, live solver or engine deployment
authorized. (c) Residual F3 sleeve/shield and walking blouse intersections and
F1 neckline/cuff issues still need owner-guided fixes; cloth retains a 0.7 mm
one-sample walking residual and extreme-twist residual up to 6.8 mm. (d) Native
Windows graphical/audio validation and owner visual gates remain open. (e) D41
still pauses broad artistic generation outside authorized engineering
fixtures. Do not infer acceptance from automated tests or Blender/count
evidence.


## CS-06R review instructions (pending owner review, 2026-12-20)

The release Character Studio service is restarted at `http://127.0.0.1:8787/`
after a successful release build. Use the normal browser workflow:

1. Open `http://127.0.0.1:8787/` and drag/load
   `art/preview/character-studio/cs06r/dark_elf_corrected.json` with **Load
   JSON** (the status/toast names the loaded file). The left panel contains
   Rig inspection, Animation, Modular parts, Geometry optimization, Secondary
   motion and Cloth sections.
2. **Grip/layering:** click **Play** in Animation (or enable Rig inspection and
   reset to bind) so the Rust anatomical grip pose is active; orbit/zoom to the
   sword hand, use Modular parts grip thumb/seat controls and **Diagnose posed
   clipping**, and inspect bracer/blouse/pouch/cloak layer selects and Fit
   diagnostics. The corrected recipe anchors bracer/pouch/cloak to the blouse
   garment; legacy bare-body fallback remains labelled. For shield/hand motion
   play Walking or use Rig inspection FK presets (guard/hold).
3. **Cloth/secondary:** on load, Cloth shows `READY — DYNAMIC · settled frame`
   (Rust 221-particle/384-triangle fixture). Click **Play with animation** (or
   the Animation Play button) and pause/scrub: body, cloak and pouch stay
   synced to Rust frames; toggle **Static skinned-only comparison** to see the
   same cloak mesh/time without dynamics; edit Wind/Profile to trigger
   invalidation/regeneration; **Regenerate from reset** is explicit. Load
   `art/preview/character-studio/f4/secondary_recipe.json` with Rig/Animation
   Play to inspect ponytail+pouch motion; the F6 baseline recipe should show an
   explicit missing-chain error rather than silently passing.
4. **Geometry optimization:** in the **Geometry optimization** panel choose
   `Constrained QEM (candidate)` (or `Spatial clustering (rejected baseline)`)
   and target `7500`, `5000`, `2500`, `1000` or `400`; click **Generate /
   preview selected**. The viewport replaces the character with actual
   Rust-derived reduced meshes (not a label) and shows progress/stale/error
   states, quality/regional errors, topology/weights and source/visible/
   submitted/category/mask counts. Use viewport orbit/zoom, **Wireframe**,
   **A/B** canonical/reduced toggle and Animation Play (reduced meshes animate
   from Rust topology/weights/local skinning). Click **Export selected reduced
   GLB** only when the selected derivative is ready/current; the GLB matches
   the selected algorithm/target/counts and includes untouched weapons/shield.
   Compare the shipped `art/preview/character-studio/cs06r/geometry_*.jpg`
   sheets and inspect face/ears/fingers/joints/garment detail; choose whether
   QEM 5000 or 7500 (or further work) is acceptable. The panel labels 5000/
   7500 as candidates, clustering as rejected, and 1000/400 as distant
   experimental tiers.
5. **Offline interchange (developer/engineer check):** export with
   `POST /api/export?format=glb_dynamic&animation=mixamo_walking&variant=both`
   from `dark_elf_interchange_both_chains.json` and inspect the GLB extras,
   base 66 joints, 10 `las_ext_*` nodes and tracks; export cloth cache with
   `POST /api/export?format=cloth_cache&animation=mixamo_walking&variant=in_place&preroll_cycles=2`
   from `dark_elf_corrected.json`; run
   `python3 art/lab/character-studio/tools/cs06r_interchange_evidence.py http://127.0.0.1:8787`
   to repeat offline reconstruction/Blender checks.

Known limits to review, not hide: QEM 5000/7500 remain faceted at closeup
(hands/blouse texture stretch); cloth extreme-twist residual up to 6.8 mm and
one 0.7 mm walking sample; F3 sleeve/shield/F1 neckline residual issues remain
for artistic pass; dynamic GLB extension nodes are plain glTF nodes (Blender
imports as animated empties, not skin joints); cloth cache is separate and has
no runtime consumer; pose offsets are studio-only (rest corrective baked once);
no runtime LOD, live physics, gameplay, networking/VPS change or production art
is part of CS-06R. Owner acceptance is pending and not inferred from tests.


## CS-06U review instructions (pending owner review, 2026-12-20)

Release service `http://127.0.0.1:8787/` is rebuilt/restarted from the final
CS-06U release binary and verified (`status: ok`, served `app.js`/`style.css`
hashes match `tools/character-studio/web/`, new equipment-preset endpoints and
review recipe available). Reload the page (hard refresh if your browser cached
the old JS/CSS). Review steps:

1. **Cloak-free review recipe:** Load
   `art/preview/character-studio/cs06u/recipes/dark_elf_equipment_review.json`
   with **Load JSON**. The Modular parts list omits `knee_cloak`, Cloth is
   disabled (`cloth.enabled: false`), and Secondary motion stays enabled for
   the explicit `belt_pouch` chain. The review fixture shows the corrected
   sword (handle centred at the right palm, blade exiting the thumb/radial
   `+X` side) and shield close to the left forearm in `forearm_strapped`
   mode. Legacy `art/preview/character-studio/cs06r/dark_elf_corrected.json`
   still loads with cloak/cloth/dynamics enabled for the opt-in experiment.
2. **Select and transform equipment:** In **Equipment & hand authoring
   (CS-06U)** use the selected-equipment list or click the visible sword or
   shield in the viewport. The viewport gizmo shows labeled local X/Y/Z axes;
   switch Translate/Rotate local axes and drag, or type **Item local
   translation (mm)** / **Item local rotation XYZ (deg)** fields. Confirm
   numeric and gizmo values agree; use **Undo**, **Redo**, **Reset item
   transform** and **Reset item defaults**. Try an out-of-range field (e.g.
   X = 150 mm) to see explicit rejection rather than silent clamping. Toggle
   **Palm / handle / support axes & contact overlay** to inspect contract
   handle/palm/support diagnostics.
3. **Manual wrist/finger/thumb grip:** Select the sword, choose Grip mode
   **Manual override (authored joints win)** (or select a digit/joint and use
   **Set manual joint**). Example authored values: wrist `mixamorig:RightHand`
   XYZ `[8, -6, 4]`, index `mixamorig:RightHandIndex1` `[55, 5, -5]`, thumb
   `mixamorig:RightHandThumb2` `[15, 0, 20]`, middle
   `mixamorig:RightHandMiddle1` `[62, 3, -2]`. The claims/ownership lines
   show which joints are manual vs procedural/animation/rest; **Reset joint**
   releases only that claim, **Reset hand to procedural** clears manual
   overrides, and **Capture resolved hand as manual** seeds editing from the
   procedural result. Entering a wrist value such as `[120, 20, 30]` shows a
   constraint warning ("not clamped") and `reachable: false` instead of
   snapping. Click **Play** in Animation and scrub/pause: claimed wrist/
   finger/thumb joints keep their authored rotations while unclaimed fingers
   and body continue the clip; no per-frame HTTP occurs.
4. **Shield support anchors and modes:** Select `shield_proxy`; switch
   Attachment mode between `forearm_strapped` and `hand_gripped`. The support
   anchor line identifies `mixamorig:LeftForeArm` vs `mixamorig:LeftHand`.
   Edit **Support anchor offset (mm, anchor-local)** / rotation fields (e.g.
   X = 10–15 mm) and watch the shield move close to the forearm/hand; the
   offset is stored per mode and **Reset support anchor** clears only the
   active mode. Inspect front/side/back views for detachment/arm twist.
5. **Reusable item presets:** The shared store ships the tracked examples
   `art/preview/character-studio/cs06u/presets/sword_proxy_sword_manual_review.json`
   and `shield_proxy_shield_forearm_close.json` (server store lists them; if
   starting from a fresh store, save them through the panel). With the sword
   selected, enter a name and click **Save item preset**; select a stored
   preset and click **Apply preset** to apply it. Load
   `art/preview/character-studio/cs06u/recipes/human_female_equipment_review.json`
   and apply the sword preset to verify reuse on compatible human female
   proportions while keeping the character's tint/visibility. Edit a joint
   after applying to confirm the change stays in the recipe and does not
   mutate the shared preset. Applying the sword preset with the shield
   selected should report an explicit `incompatible equipment` rejection.
   **Delete preset** removes only the shared preset file.
6. **Export and Blender check:** Use **Export GLB** (or the API with the
   authored state, e.g. the tracked
   `art/preview/character-studio/cs06u/evidence/cs06u_authored_state.json`),
   and inspect `art/preview/character-studio/cs06u/evidence/blender_parity.json`
   / re-run `python3 art/lab/character-studio/tools/cs06u_blender_verify.py`
   with local exported GLBs; authored transforms, support weights, manual
   joint metadata/channels and 66-bone skeleton should match the Rust API.
7. **Experimental cloak opt-in (not part of CS-06U refinement):** Load
   `art/preview/character-studio/cs06r/dark_elf_corrected.json` or equip
   `knee_cloak` and enable Cloth manually. CS-06R solver/cache/export
   fixtures remain available only in this explicit opt-in mode; the old
   reference looks and clipping/limits in the CS-06R notes remain. Do not
   judge armor/clothing readiness on cloak appearance.

Review evidence: `art/preview/character-studio/cs06u/evidence/`
(`manual_authoring_verification.json`, `blender_parity.json`,
`cs06u_authored_state.json`, `dark_elf_manual_*.png`,
`dark_elf_shield_forearm_*.png`, `manual_authoring_ui.png`),
`art/preview/character-studio/cs06u/perf/` (`performance_summary.json`,
`before_*`/`after_*`, review recipe audit) and recipes/presets above.
Automated checks: 38/38 headed authoring workflow, 132/132 Character Studio,
141/141 Animation Studio (incl. CA preview), 223 workspace tests, strict
Clippy/fmt and Grey Hall zone check. Known limits: no new grip solver or
artwork; manual pose limits are reported, not auto-solved; presets are
item-level shared files separate from character state; fixture corrections are
engineering corrections, not final artistic hand/shield posture; cloak
refinement, QEM target selection, runtime LOD/physics/consumer and D41 remain
separate and owner review is pending, not inferred from tests.

**CS-07 experimental Blackguard salvage (2026-12-21):** the unfinished
procedural blockout, equipment, motions, presets, GLBs and evidence are
preserved at `checkpoint-character-studio-cs07-experimental` on
`wip/character-studio`. The owner does not accept procedural primitive-based
armor as production artwork; this checkpoint is an experimental equipment and
animation proof only, not accepted production art or CS-07 completion. Load
and review steps, construction method, validation and known artistic, fit,
mask, topology and reduction defects are in
[CS-07 experimental Blackguard salvage](character-studio-cs07-experimental.md).
No goblin or Scrapper was started.
