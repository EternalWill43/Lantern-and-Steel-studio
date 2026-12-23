# LAS Humanoid v1 — prototype rig contract

> **Direction notice (2026-12-19):** this rig contract supports the approved
> native real-time 3D character direction ([D42](design-decisions.md#native-real-time-3d-characters),
> [native 3D runtime](native-3d-runtime.md)) and the retained legacy sprite
> fallback. Runtime integration is staged; R3D-1 is a bounded proof only.


Owner-approved prototype direction, 2026-12-18. [D31](design-decisions.md#offline-animation-authoring).
The owner approved a standardized humanoid rig, independent motion root,
separate facial capture, hands, controls, sockets, and walking/backflip tests.
Revision 2026-12-18 (D32): the owner selects the actual full-finger Mixamo
skeleton from their auto-rigged MPFB2 female as the anatomical reference.
The earlier proposed 60-bone inventory below is retained for historical
semantic coverage only; it is superseded as a required hierarchy/count.
The actual FBX has now been inspected for Character Studio Phase D (owner
`Walking (1).fbx`, SHA-256 `db50d764…`; tracked extracted schema/weights under
`tools/character-studio/assets/rig/` and Phase D evidence in
[Character Studio evidence](character-studio-prototype.md)).
The coordinate conventions, numeric tolerances and file layout are prototype
defaults, not immutable release standards. Version changes explicitly. Native
real-time 3D skeletal characters are now the owner-approved primary runtime
direction ([D42](design-decisions.md#native-real-time-3d-characters),
[native 3D runtime](native-3d-runtime.md)); the legacy sprite/puppet path
remains fallback. R3D-1 proves one fixture only; production adoption remains
staged. Read [execution handoff](mocap-prototype.md).

## 1. Canonical deformation hierarchy

Use the owner-provided Mixamo-rigged MPFB2 female's actual neutral bind
skeleton as the reference. Import the full-finger rig with skin and inspect
skin clusters, inverse binds, rest local/world matrices, FBX pre/post
rotations and axes, units, exact names, hierarchy, endpoint/leaf markers
and actual deform joints. Prefer a neutral T-pose export from the same
character, not the first frame of a walking action. Preserve the source
file and its hash; record the actual inventory rather than assuming a
65- or 60-bone count. If unavailable, request it before finalizing v1.
Use the original hm08 anatomical mesh as the canonical character geometry,
not the returned Mixamo FBX vertex order or its morph-less geometry.

Preserve exact Mixamo anatomical names and hierarchy; add a nondeforming
motion root above hips with compensating local transforms so existing rest
world matrices do not change. Do not insert bones into original anatomical
chains. Keep optional twist/deformation helpers as separately tested
extensions; validate the native skeleton first. Store a versioned semantic
alias table (pelvis, spine, chest, neck, limbs, hand/finger, toe, etc.) for
V2BM, controls, sockets and interchange. The table below describes the
earlier proposed coverage, not mandatory names, parents or counts.
Source-derived rest matrices and explicit mappings take precedence.

### Historical 60-bone proposal (superseded inventory)


| Name | Parent | Count |
|---|---|---:|
| root | none | 1 |
| pelvis | root | 1 |
| spine_01 | pelvis | 1 |
| spine_02 | spine_01 | 1 |
| chest | spine_02 | 1 |
| neck_01 | chest | 1 |
| neck_02 | neck_01 | 1 |
| head | neck_02 | 1 |
| clavicle.S | chest | 2 |
| upper_arm.S | clavicle.S | 2 |
| forearm.S | upper_arm.S | 2 |
| hand.S | forearm.S | 2 |
| thigh.S | pelvis | 2 |
| shin.S | thigh.S | 2 |
| foot.S | shin.S | 2 |
| toe.S | foot.S | 2 |
| upper_arm_twist.S | upper_arm.S | 2 |
| forearm_twist.S | forearm.S | 2 |
| thigh_twist.S | thigh.S | 2 |
| D_01.S | hand.S | 10 |
| D_02.S | D_01.S | 10 |
| D_03.S | D_02.S | 10 |

In the historical table S means L/R and D means thumb, index, middle, ring,
pinky. Full individual finger articulation (three segments per digit) remains
a requirement; verify actual source joints, not assumed names. Thumb chain starts at the metacarpal; fingers use proximal,
middle, distal phalanges. One toe hinge per foot; no individually articulated
toes in v1. Twist joints are generated from swing/twist decomposition of the
relevant limb segment, not independent noisy landmark fits; solve distribution
and weights with deformation tests, document the fraction in rig data.
Never infer bone count from FBX/glTF exporter leaf markers or controls.

## 2. Rest geometry and transforms

Canonical offline coordinate system is right-handed, metres, +Z up, +Y
forward, +X anatomical right (left side X negative in neutral stance).
Root rest head is (0,0,0) on ground below pelvis, tail along +Z; root
has no vertex weights. Use applied object rotation and scale, no negative
scale or shear. Reference T-pose, straight arms lateral, palms down,
fingers gently extended and spaced, feet flat and toes forward; avoid
perfectly locked elbows/knees in IK solve. Use the existing 1.80 m reference
for the first pilot if suitable, but height and limb lengths come from the
mesh, not a fixed global height. Store each character's rest matrices and
joint landmarks. Joint locations must be fitted and inspected against the
mesh (hip sockets, knee centres, ankle, ball of foot, clavicle, shoulder,
elbow, wrist and each finger articulation); do not blindly rescale a generic
armature or assume a landmark equals a bone head. Include heel, toe tip,
finger tips and eye midpoint as nondeforming observation markers.

Preserve reference rest basis/roll after explicit coordinate conversion;
do not recompute source bone roll by the earlier proposed convention.
For newly created helpers only: bone local +Y runs head-to-tail in Blender.
Deterministic roll: project a
declared anatomical reference direction into the perpendicular plane to
define local +Z, construct +X by right-handed cross product; record that
direction and explicit fallback per bone in the schema, not an automatic
roll recalculation on import. Use forward reference for vertical trunk/limbs,
up reference for nearly horizontal arms/feet/fingers, and choose mirrored
anatomical flexion axes explicitly. Store imported/fitted rest matrices as authority; confirm
left/right rotation signs with elbow/knee/finger flexion tests. Align helper
axes to the associated limb. Round-trip canonical transforms through FBX and
GLB using explicit basis conversion; glTF is Y-up. Never swap components by
guessing; verify landmark positions and handedness with a known pose.

Per joint: fixed parent, name, rest transform, semantic role, anatomical
flexion/twist axes, optional local soft/hard limits, deform flag, mirror
partner. Limit values fitted to plausible human range, with review and
overrides; no upright-world constraints and no hard world-axis clamping.
Root may translate and yaw; preserve full 3D motion for the source capture
and define a separate gameplay placement/heading track. Pelvis has local
translation and rotation relative to root. Other joints use rotations with
fixed lengths, no animated scale unless explicitly required outside v1.

### Morph fitting and bind-pose alignment

Evaluate original hm08 vertices and hidden joint/helper groups from the same
morph state. Map validated anatomical landmarks to source skeleton joints;
refit offsets and joint positions per shape without renaming or reparenting.
Distinguish source FBX bind pose from clip frame zero and editor A-pose.
Align these coordinate/rest spaces explicitly; do not reinterpret a posed
mesh as bind geometry. Regenerate inverse binds on each fitted skeleton;
preserve original reference and weights, map canonical vertices by proven
correspondence rather than guessed indices. Verify exact reference pose,
human/dark elf and substantially changed body proportions. Use the revised
[Character Studio Phase D](character-studio-prototype.md#5-staged-implementation-do-not-attempt-everything-at-once)
for live pose, weight and landmark inspection.

## 3. Animation/skin contract

Keep raw observations immutable. Pose rotations are unit quaternions;
archive ordering xyzw, convert explicitly to Blender wxyz. Store timestamps
in seconds (monotonic, source timebase retained), root translation metres,
root rotation, per-bone local delta rotations relative to rest (rest is
identity delta), pelvis local translation, confidence and observed masks.
Specify composition as parent_world * rest_local * pose_delta; pelvis delta
translation is in rest-local axes. Store the inverse bind/rest matrices
and exact joint order separately; document source/target basis and mapping.
For every adjacent quaternion choose the equivalent sign with nonnegative
dot product; retain enough temporal samples to distinguish a full turn from
no turn. Use spherical interpolation or documented equivalent, not
endpoint-only interpolation or Euler averaging. Maintain a sampled continuous
orientation/turn diagnostic for flips. No rest-pose fallback for missing
major body observations without a reported gap.

Mixamo clips are known-good baseline inputs, not guaranteed direct action
compatibility: inspect actual bind matrices, hierarchy and local transforms
for with-skin and without-skin exports. Retarget where necessary. Preserve
original source clips separately from in-place or corrected variants.

**Validated importer (2026-12-18, pre-Phase F):** Character Studio now imports
standard Mixamo binary FBX animation downloads in Rust and retargets them
automatically by copying source pose world rotations to the canonical target
pose and solving target rest-local deltas; source Hips displacement is scaled
by target/source rest hip height and split onto the motion root and Hips.
Validated on owner with-skin A-pose/in-place FBXs, stock no-skin T-pose
`Walking.fbx`/default female/male clips, and 60 fps with-skin/no-skin
`Silly Dancing`; clips evaluate on human/dark-elf female/male and
tall/short bodies. See [Character Studio evidence](character-studio-prototype.md)
and `art/lab/character-studio/results.md`.

Each deform vertex has finite nonnegative weights normalized to 1;
no unweighted mesh vertices or weights on root/controls/sockets. Never send
unrecognized weights to pelvis silently. Preserve source mesh and weights;
bind a duplicate if needed. Keep the full authoring weights; for a possible
runtime export test a four-influence normalized variant and report visible
error rather than degrading the master. Check seam, elbow, shoulder,
wrist, finger, groin, knee, ankle, toe and twisting deformation with a plain
mannequin and wireframe. Test deep flexion with no mesh inversion or gross
collapse. More corrective shapes are optional; no mandatory face weights.

## 4. Authoring controls and sockets

The control rig can be Rigify or custom Blender constraints, independent of
the canonical deform layer. Provide master placement, pelvis, spine,
neck/head, bilateral hand and foot IK targets, elbow/knee poles, heel/ball/toe
roll, finger curl/spread and individual phalanx articulation, FK and IK/FK
switching with pose matching. Establish explicit constraint ownership and
evaluation order (body FK, contact/prop IK, twist helpers, then final bake);
avoid dependency cycles. World-space ground contact applies only to observed
support intervals. Airborne feet and hands remain free; a hand contact event
is independent of feet. Bake evaluated deform transforms for interchange,
not Rigify MCH/ORG/CTRL bones. Validate a control-pose bake round-trip.

Nondeforming sockets/empties (names and semantic parent; resolve actual
Mixamo joint through the alias table):
socket_grip.L/R on hand.L/R; socket_shield.L/R on forearm.L/R;
socket_hip.L/R on pelvis; socket_back on chest; socket_quiver on chest;
socket_neck on neck_01; socket_headgear on head; socket_eye on head.
Each stores local position and orientation in the mesh's proportions.
Test grip axis and offset by attaching a neutral proxy to each grip;
two-handed props use one primary attachment plus a secondary hand IK target,
never two competing parent transforms. Eye socket is an authoring reference,
not authority over existing first-person camera physics. No requirement to
build actual equipment or weapons during the first milestone.

## 5. Independent capture streams

Body: root, pelvis, spine, limbs, neck/head rotation. Hands: 30 finger
channels and confidence, attached to body wrists; optional separate close-up
or prerecorded grip pose. Face: independent timestamped ARKit-compatible
52 named expression coefficients (optional; mapped to shape keys or facial
controls) and masks. No facial bones or blendshapes required for body-only.
An absent face track is valid, neutral face; no automatic facial mesh
generation when disabled. Head orientation belongs to body; optional
head refinement must be explicit and never overwrite acrobatics by default.
Wrist transforms belong to body; hand capture refines local fingers, not
root or wrist world position. For separately recorded takes, require explicit
offset/time-warp/clip selection; do not assume they synchronize automatically.
Composition order: body, local fingers, facial expression, constraints,
bake. Keep per-channel ownership, masks, confidence and provenance; disabled
channels do not load or inherit cached data. Facial capture integration can
be implemented after the body pipeline; design separation now.

## 6. Machine-readable deliverables

Suggested implementation under art/lab/mocap/ (source-only tracked;
weights, large binaries and licensed footage local/ignored):
- spec/skeleton_v1.json: actual reference-derived ordered names, parents, roles, axes,
  rest matrices/landmarks for reference, mirror map and units/version.
- spec/joint_limits.json, attachments.json, capture_mapping.json,
  expression_mapping.json: explicit axes/limits, socket matrices, source
  mappings and optional face channel map.
- blender/generate_rig.py, bind_reference.py, validate_rig.py,
  bake_action.py: deterministic headless tools; non-destructive by default.
- adapters/v2bm/: small versioned adapter or patches on pinned upstream;
  map semantic source joints to target rest frames and report coverage.
- tests/: synthetic fixtures and validation tests. See execution handoff.

A generator may use a reference mesh's fitted landmarks rather than bake
universal absolute bone lengths into the schema. Validate JSON structure,
unique names, acyclic hierarchy, all required source-derived joints and semantic roles,
side symmetry
for the reference, finite transforms, positive lengths, applied scale,
weights and socket parents, no accidental extra deform bones. Suggested
initial tolerances: weight sum within 1e-4, quaternion norm within 1e-4,
rest-pose interchange joint position error <=1 mm on reference, orientation
error <=0.5 degrees; report actuals and justify changed thresholds.
No visual sign-off from numeric validation alone. Version changes with
migration notes; don't force existing working assets to conform until the
new reference passes.

## 7. Scope

Humanoids only. No nonhuman skeleton families, runtime renderer redesign,
combat overhaul or race-specific rigs in the initial authoring prototype.
No mandatory facial capture, facial modeling, or hand-detail capture in the
walk/backflip tests. No assumption that V2BM's canonical skeleton is our
contract. The existing [2D puppet contract](puppet-rig.md) remains separate
for the sprite path. No rig or clip has been built by this document.
