# Character Studio — Phase F acceptance follow-up

**Owner review, December 20 conversation; CS-06R proposed bounded
engineering follow-up.** Baseline `wip/character-studio` F6
`114051b106401fe6b103a489293a9ba1f9c44867`. Preserve F3
`97bee7b`, F4 `1820234`, F5 `669acb6`, F6 and earlier tags.
Companion specifications: [modular parts](character-studio-modular-parts.md),
[optimization](character-studio-optimization.md), [editor](character-studio-prototype.md),
[rig](humanoid-rig-standard.md), [animation](animation-studio.md),
[combat authoring](combat-authoring.md).

## 1. Review and boundaries

Owner's supplied screenshots and description: shield substantially better
but imperfect; sword better but fingers still look unnatural; pouch
placement okay as a basic test, with clipping. Pouch is intended to
attach to exterior clothing, belt or equipment, not necessarily bare
skin. Cloak looks like a rug on the back, clips thighs/knees and seems
not to have real physics. Hair looks unchanged from F2B. After loading
`art/preview/character-studio/f6/dark_elf_complete.json`, most concerns
remain, plus bracer through shirt. Owner reports 27.5k physical tris
and no visible reduced model. Do not infer the exact solver mode,
loaded clip, selected recipe state or meaning of HUD count from
screenshots. Review is partial; no final acceptance of F3–F6.

F6 engineering evidence: 218 workspace tests, 132/132 Character Studio
and 141/141 Animation Studio checks, Blender-valid canonical/reduced
GLBs. Existing clustering 4,974/2,501/998/400 humanoid triangles
demonstrates counts but fails production visual quality. Existing F5
99-particle/160-triangle fixture uses 120 Hz Rust PBD and baked preview
frames; static export is not live dynamics. Existing F4 chain solver
and F3 pose corrections are not fully represented in GLB. Tests do not
overrule the owner's observations.

Priority: make the existing studio reliably usable for later artistic
work, not create a new suite or production asset library. D41 pause,
D42 native direction, D32/D33 rig and composition, D37 combat authoring
remain. Documentation approval alone does not authorize implementation
or owner visual sign-off. No runtime renderer/physics/LOD, gameplay,
networking, deployment or new racial anatomy in this scope.

## 2. Grip and exterior equipment layering

Reproduce F6C and the reported close-up grip in the actual browser.
Audit EquipmentContract, attachment transforms, palm frame, wrist
IK/constraint claims and finger skinning. A closed fist is not proof
of a grip. Use actual handle axis/radius/length, hand scale and
anatomical local joint limits; derive or author plausible thumb
opposition and independent finger joint curls. Keep handle rigid.
Check contact versus penetration around palm, digits, thumb, guard
and pommel; local-frame fold/compression diagnostics and matched
close-ups on both sides. Preserve existing full-finger skeleton,
animations and IK ownership; no duplicate hand solver. Support
versioned recipe grip parameters and export equivalent tracks.
Test human/dark elf sexes and supported extremes, walking, sword
attack and shield hold/raise/lower. Report unreachable grip or
unresolved skinning defects, not fake contact or hidden fingers.
Shield alignment refinement is bounded to existing hand-gripped and
forearm-strapped contracts; final artistry deferred.

Worn items need explicit layer/parent attachment semantics: belt,
garment or armor anchor when available; bare-body socket fallback
only as labeled test. Stable part identity, local frame and offset;
validate missing parent, invalid cycles, conflict, removal/replacement
and save/reload. Do not silently hide parts or deform rigid bracer.
Reproduce bracer-through-sleeve, distinguish intended underlayer
coverage from visible poke-through, correct fit clearance/placement
or localized compatible mask/corrective with unmasked diagnostics.
Pouch clipping is lower priority than grip, bracer and cloth; prove
a reusable exterior attachment using existing fixtures, not perfect
a naked-body accessory. Record remaining F1 sleeve/neckline and
shield/sleeve intersections; fix bounded regressions where practical.

## 3. Cloth and secondary playback/contact

First reproduce with actual released local service and F6C recipe.
Audit enabled flags, generated Rust frames, clip/pose/time selection,
static comparison toggle, invalidation and render buffer application.
Existing README requires enable, Simulate from reset, Play baked
frames. Determine whether owner's view is static, stale, a playback
sync defect or inadequate solver/geometry. Do not assume any answer
before evidence. Provide clear visible state (disabled/static,
generating, ready/dynamic, playing/paused, stale/error); ordinary
preview playback should show the selected valid dynamic result when
enabled, with explicit reset/regeneration and static comparison.
Avoid silent fallback and duplicate JS solver; preserve Rust authority,
bounded work, deterministic cache keys, pose/time synchronization,
pause, scrub/replay, reset and invalidation on morphology, clip,
equipment or settings changes.

Improve the existing cloak fixture's neck/shoulder anchors, draping
and contact with posed torso/hips/thighs/knees as needed. Inspect
front/side/rear and occluded views, rest sag, walk, turn, stop, crouch
and available rapid/inverted motion. Compare same mesh static/dynamic
at same time, verify displayed vertices match solver results and no
double skinning. Measure final residual penetration, depth/duration,
constraint error, collision corrections, cost and stability; distinguish
pre-push penetration from remaining visible clipping. Small proxy
refinement/substeps or bounded topology refinement are candidates if
justified; no unrestricted layered cloth/self-collision system.
Do not disguise clipping with dark lighting or masks. Hair looks
unchanged; preserve F2B visual geometry. Validate F4 ponytail/pouch
motion actually displays when enabled and shares timeline; do not
redesign short swept hair or add unnecessary dynamics to it.
Record what cannot be fixed within the bounded fixture.

## 4. Quality-preserving reduction and interactive preview

Current spatial clustering is rejected for production even at 5k.
Preserve its original evidence as a comparison. Evaluate constrained
attribute-aware QEM edge collapse or reusable authored/derived low-poly
topology with stable canonical surface correspondence. Select based on
measured quality, not merely exact target counts. Rust tool consistent
with AGENTS; no new runtime dependency. Preserve original hm08 vertices,
source part geometry and rig. Protect eyelids/nose/lips/ears/fingers,
joint loops, silhouette, normals, UV seams, material/hard boundaries,
weight/morph variation and attachment/coverage relationships. Reduce
flat/gently curved regions preferentially. Avoid independent per-pose
or per-morph topology changes, nonmanifold/degenerate/folded surfaces,
unweighted vertices, lost UVs, collapsed fingers and invalid seams.
Transfer normalized strongest-four export weights and validate
anatomical correspondence, morph reuse, skinning and GLB parity.
Consider explicitly derived garment-covered body omission only with
stable equipment-specific masks and exposed-boundary proof; never
delete canonical anatomy to reach budget. If 5k is too aggressive,
show best defensible higher count and explain region budget tradeoffs.
2.5k/1k/400 are candidate distant tiers, not closeup acceptance goals.

Add a usable **Geometry optimization** panel in the existing studio:
canonical and selectable candidate tiers/target, algorithm/quality
status, actual reduced mesh preview with orbit, zoom, wireframe and
animation, matched A/B (toggle or side by side), regeneration progress
and error/stale state. Use actual Rust-derived topology and attributes
in the viewport, not a label over the canonical model. Validate
selected derivative through normal preview and export; preserve canonical
recipe state. Clearly label experimental/rejected candidates. Show
source, current visible/submitted, body, hair/clothing/armor/worn
parts, separate weapon/shield and render-vertex counts, and mask/
hidden-surface accounting. Determine what the old physical tris label
counts; do not conflate physical collision geometry, source faces and
render submissions. Export selection must correspond to preview or
explicitly report unsupported combinations. No silent fallback.

Validate same F6C character plus compatible morphs in neutral,
walking and grip/shield poses, matched cameras and clay/textured
views, regional face/ear/finger/joint/silhouette/garment detail.
Measure source-to-derivative error by region and both directions
where useful, normal/UV/weight/skin errors, count, generation time,
memory and export sizes. Compare clustering and chosen candidate at
comparable counts, visual defects and animation. A Blender import or
triangle target alone is not visual acceptance. Owner selects acceptable
quality and target; no runtime LOD/R3D-6 implementation.

## 5. Offline dynamic interchange

Retain standard GLB compatibility and explicit unsupported effects.
Prove bounded baked secondary chain animation as namespaced extension
joint nodes and tracks where appropriate, preserving base 66-joint
contract and normalized weights. Prove supported pose-corrective
morph deltas/weight tracks or a documented baked equivalent; do not
apply the same correction twice. Validate sampled frame correspondence
with studio output and independent Blender evaluation. For cloth,
choose a bounded separate versioned mesh/point cache interchange or
supported baked approximation; identify topology, frame timestamps,
units/space, root/in-place convention, source recipe/clip/solver hashes,
pin/proxy/material data and invalidation. Demonstrate actual offline
reader/reconstruction and compare positions/normals/UVs; not just a
metadata promise. Export reusable solver parameters only as documented
data, not a claim of native runtime support. Preserve ordinary static/
animated GLB and explicit fallback/unsupported flags. No new runtime
consumer or live solver integration. If a representation is not viable,
report precise limitation and preserve working baseline.

## 6. Execution and review gates

Proposed bounded sequence: reproduce owner issues; grip/layering
corrections; cloth playback/contact; reducer and interactive preview;
offline dynamic interchange. Separate checkpoint commits/tags and
tests at each successful stage. Stop/report if a substantial unresolved
defect blocks downstream work, preserve previous checkpoints. Keep
one task/worktree, no unrelated branch merges. Test actual browser
workflow, not just API; regress Character Studio 132 and Animation
Studio 141 checks and existing CA/GLB evidence, add targeted tests.
Run AGENTS workspace/Clippy/fmt/zone checks, report actual failures and
timings. Use GPU safety rules if applicable. Restart loopback service
only after a successful release build; verify served build/version
and owner reload instructions. Preserve untracked experiments.

Produce matched before/after screenshots and short synchronized motion
evidence; numerical diagnostics and reproducible recipes; canonical and
selected reduced exports; dynamic interchange verification; actual
editor latency/cost. List known limitations and exact steps to inspect
grip, cloak and reduction in normal UI. Record owner review pending,
not acceptance inferred from tests. No production artwork, goblin
presets, full appearance suite, runtime LOD/physics, new gameplay,
VPS changes or automatic progression into Astra's artistic assignment.


## 7. Owner re-review — manual equipment authoring and viewport performance

**2026-12-20 conversation; proposed bounded task CS-06U.** Baseline
`wip/character-studio` CS-06R interchange `c9d51a383969ebf589ce55cf04fbe6048d134200`.
Preserve CS-06R grip `68ce78b`, cloth `abe5886`, geometry `4a88d3f`
and interchange tags, F1–F6 and all preceding work. This is owner review
and proposed engineering scope, not an implementation claim.

**Implementation status (2026-12-20):** engineering stages implemented on
`wip/character-studio` at `checkpoint-character-studio-cs06u-performance` and
`checkpoint-character-studio-cs06u-authoring`; see
[Stage A](character-studio-modular-parts.md#cs-06u-stage-a--playback-performance-diagnosis-and-fix-2026-12-20-local-checkpoint)
and
[Stage B](character-studio-modular-parts.md#cs-06u-stage-b--manual-equipmenthand-authoring-fixture-alignment-and-cloak-deferral-2026-12-20-local-checkpoint)
for measurements, controls, fixtures, presets and limits. Owner visual review
is pending and not implied by automated checks; cloak refinement remains
deferred as recorded below.

### 7.1 Review and priorities

Owner reports the sword is backwards; finger/thumb grip is closer but
still poor. Shield is far away from the arm. Bracer looks better
(positive partial review, not all layering accepted). Cloak still looks
like a suspended rug and intersects knees, with little/no perceived
improvement. Owner would rather defer cloak until credible clothing and
armor exist, and may need to set the equipment/hand poses personally
with better studio controls. Movement animation in Character Studio
viewport drops to approximately 17 FPS (owner observation; about
58.8 ms/frame, not independently profiled). Do not confuse this with
Animation Studio or assume a specific hardware/renderer cause. No new
visual judgment of QEM quality or dynamic export from this review.

Prioritize responsive editing and reusable manual equipment authoring,
not another automatic grip solver, cloak solver, reducer or art pass.
The following are proposed bounded engineering gates. Documentation
approval alone does not authorize code, artistic production or runtime
adoption. D41/D42, LAS Humanoid v1 and existing animation/CA contracts
remain. No changes to gameplay, networking, VPS or runtime physics.

### 7.2 Performance — reproduce before changing

Use the actual release service and headed browser on the owner machine.
Verify current served JS/CSS/build identity and hardware acceleration
(the prior CA2 stale service/layout issue is documented in
[Animation Studio](animation-studio.md#implementation-evidence--2026-12-19-ca2-owner-environment-audit-idle-frame-fix--memory-evidence)).
Record browser, GPU/driver/backend, display refresh, canvas dimensions,
DPR, viewport settings, build/recipe/clip, selected geometry tier and
active equipment/dynamics/diagnostics. Do not presume software rendering
or that the slowdown is caused by triangle count. Reproduce with
`dark_elf_corrected.json` and the owner's movement playback, or report
the exact closest reproduction if the original configuration is unknown.

Measure matched idle, orbit, walking, pose editing and timeline scrub,
body-only/canonical-equipped/QEM candidate, cloth/secondary off/on
where supported, overlays and diagnostics off/on; compare Character
Studio and Animation Studio where relevant. Capture frame intervals,
median/p95/p99, CPU/GPU trace or available profiling evidence, memory,
allocations, long tasks, and stage timings. Isolate animation/pose
composition, skinning, normal work, fitting/corrections, diagnostic
intersection queries, dynamic-frame interpolation, geometry regeneration,
buffer allocation/upload, draw calls, DOM/layout and HTTP. Check for
duplicate animation loops, stale frames, repeated topology reconstruction,
unnecessary per-frame static fitting, hidden panels and cache invalidation.

Fix measured bottlenecks only. Reuse prior CA2 dirty-state and
write-if-changed approaches where useful. Separate immutable topology/
bind data from pose-dependent updates; invalidate expensive derived
data when actual inputs change. Keep diagnostics explicit/on-demand or
bounded without changing their numerical meaning; do not silently
disable selected effects or fake FPS. Preserve actual animation time,
interpolation, deformation, lighting/materials, camera/resolution and
selected geometry. Avoid replacing Rust authority or duplicating
solvers; do not introduce new production renderer work. No per-frame
HTTP for normal playback. If a larger architectural change is needed,
document evidence and stop for a separate decision.

Proposed interactive target: sustained 60 FPS (16.7 ms frame budget)
or better at matched owner settings where hardware permits; original
30 FPS pilot minimum is not a satisfactory outcome for ordinary
editing if the observed regression can be removed. Measure before/
after on actual headed hardware, not SwiftShader alone. Report
achieved FPS and p95/p99 frame times, bottleneck, and remaining gaps;
do not claim 60 FPS if unavailable. Preserve reduced preview/export,
pose parity, dynamics when explicitly enabled, and existing UI/CA
performance regressions. If editing remains unusable, stop before
claiming readiness for Astra.

### 7.3 Manual equipment/hand authoring

Reuse existing EquipmentContract, anatomical_handle_v1, named sockets,
versioned recipes, full-finger LAS rig, Animation Studio FK/IK and
claim/constraint semantics. Procedural grip is an editable starting
pose; not the final authority over authored grip. No new autonomous
grip algorithm. Expose a practical viewport equipment selection and
translation/rotation gizmo with clearly labeled local axes, numerical
XYZ translation/rotation fields, units, reset and undo/redo. Support
precise movement via fields as well as drag. Keep item and grip frames
distinct, convert coordinate systems once, and avoid changing canonical
bind skeleton or mesh. Allow user to correct reversed sword orientation
and reposition handle, using actual selected item's anchor and grip
contract. Preserve rigid geometry and show useful palm/handle axes
and contact/penetration diagnostics as optional overlays.

Provide editable wrist orientation and individual finger/thumb joint
rotations (all applicable existing articulated joints, including thumb
opposition), selection by joint or digit, numeric local angles, useful
reset to procedural/rest and optional copy/mirror only if anatomically
validated. Use existing joint limits/conventions; report unreachable
constraints rather than silently snapping. A user-authored grip pose
must survive automatic recomputation, playback, save/reload and
ordinary supported clip transitions, subject to explicit animation
claims. Define modes such as procedural starting grip versus manual
override, precedence with authored clips/IK, ownership and clear
indication when a higher-priority animation owns a joint. No hidden
solver overwriting manual edits. Reuse editor infrastructure rather
than create another studio or parallel pose evaluator. Support both
hands where compatible; no new two-handed combat system.

For existing shield modes, expose explicit hand-grip and forearm
support anchors/offsets, rotation and adjustment relative to actual
arm, with visible reference and reachable contact diagnostics.
Demonstrate bringing the shield close to the forearm and correcting
orientation without detaching from the hand, unreasonable arm twist,
or silently disabling IK. Preserve distinct strapped and hand-gripped
semantics. Correct baseline reversed sword orientation and excessive
shield offset for the existing review fixture, without changing
unrelated assets or claiming final artistic posture.

Persist reusable versioned grip/attachment presets with equipment
ID/revision, compatibility, local transform and wrist/finger overrides,
mode and relevant constraints. Separate shared item preset from
character-specific overrides, define load/apply/reset behavior and
preserve legacy recipes. Validate finite values, missing joints,
incompatible equipment and unsupported poses explicitly. Export
the authored transforms and finger channels through existing GLB
pipeline and demonstrate consistent results after reload and independent
Blender inspection. No source editing required by owner.

Acceptance: actual browser interaction (select sword, rotate to correct
orientation, move handle, curl individual fingers/thumb, save preset,
reload/apply to compatible character, play Walking and attack/guard
where supported; adjust shield arm offset and inspect from front/side/
rear). Demonstrate numeric and gizmo parity, undo/reset, no unwanted
animation overrides, no drift or double transforms, clear constraint
conflicts, legacy compatibility. Record matched closeups/recipes and
export comparisons. Test representative human/dark elf proportions.
Owner may tune final pose; success is usable controls and correct
persistence/evaluation, not a claim of perfect artistic hand pose.
Preserve bracer improvement and QEM preview; no arbitrary new assets.

### 7.4 Defer cloak; preserve experiments

Do not refine cloak shape, draping, contact solver or cloth interchange
in this task. Keep F5/CS-06R solver, cache/export, fixtures and evidence
available as explicitly experimental opt-in. Default normal authoring
preview and new review recipe should omit cloak/disable cloth unless
explicitly selected/enabled. Do not destructively remove existing cloak
from saved recipes or silently discard requested dynamics; preserve
legacy load semantics and explicit state. Provide a cloak-free equipped
review recipe, retain old comparisons, and document how to opt into
experimental cloth. Do not count cloak appearance as a gate for
starting armor/clothing authoring; revisit with credible fitted garment
and meaningful anchors in separately authorized scope. No broader
cloth/secondary solver work.

### 7.5 Checkpoints and handoff

Two bounded stages: performance diagnosis/fix, then manual equipment
authoring and fixture alignment; preserve separate checkpoints and
results. Run AGENTS workspace tests, strict Clippy, fmt, zone validation,
Character Studio/Animation Studio/CA regressions and new real-browser
tests, plus relevant GLB/Blender parity checks. Record matched timings,
trace paths, screenshots, review recipe/preset paths, exact UI steps,
unresolved limitations and owner review pending. Safely rebuild and
restart release loopback service, verify served assets/build, and
provide reload instructions. Push only scoped commits/tags as authorized.
Stop on material blocker rather than expand architecture. No production
art, goblin presets, runtime LOD/physics, unrelated merges, gameplay,
networking or deployment. D41 remains pending separate artistic
authorization; QEM visual target/quality and runtime interchange
consumption remain separate decisions.
