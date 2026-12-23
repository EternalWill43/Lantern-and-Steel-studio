# Custom Models — experimental static-FBX autorig

**Status (2026-12-20):** implemented as an owner-requested Character Studio
experiment; owner visual review pending. Not production art, artist-quality
rigging, D42/R3D asset admission, F2/F3 acceptance or a gameplay change.
Artistic hair/clothing generation remains paused under D41. This experiment
consumes one existing local static FBX; it generates no artwork.

## Input

- Source: `/run/media/zach/Games/lantern-and-steel/art/lab/blackguard test/Meshy_AI_Crimson_Iron_Warlord_20261220_texture_remesh_tri.fbx`
  (local, ignored; never modified or copied by the importer).
- SHA-256: `7bf93624cdfa32b7236d667fbc8c0bed8f8c997df3666ae5de2bf18e4077f752`
  (16,359,084 bytes, binary FBX 7400).
- Contents: one static geometry `Mesh_0`, 4,982 source vertices, 10,000
  triangles, `UVMap`, per-corner normals, no armature and no animation.
  Four PNG images are embedded in the FBX videos: base colour, normal,
  roughness and metallic.
- Reference sheet images in that folder were inspected for intent only; the
  page renders the actual FBX geometry and embedded textures, not the sheets.

## Implementation

### `/custom-models` page

The page is linked from Character Studio and Animation Studio. It provides:

- **Import FBX…** upload and a persisted local model list (the source FBX bytes
  are never copied; derived render data, weights and embedded textures live in
  `art/lab/character-studio/out/custom_models/` by default, or
  `CHARACTER_STUDIO_CUSTOM_MODELS_DIR`).
- Model/report panel: source/render counts, triangles, height, 66 fitted
  joints, weighted-joint count, influence and weight-sum diagnostics, texture
  slots and explicit warnings.
- Local timeline playback of the embedded `mixamo_walking` clip (and any
  imported Mixamo clips), `in_place`/`root_motion` variants, Play/Pause/Reset,
  speed, scrub and local skinning with zero per-frame HTTP.
- Skeleton/points overlay (selected joint marker), wireframe, texture vs clay,
  Front/3-Quarter/Side/Back cameras and orbit/pan/zoom.
- Manual local X/Y/Z joint rotation sliders layered over the selected clip,
  with reset, for checking deformation boundaries.
- Test hooks `window.customModels` (`isReady`, `getState`, `getSolved`,
  `selectModel`, `loadClip`, `setTime`, `setPlaying`, `setManualJoint`,
  `resetManual`).

### Rust autorig and static FBX extraction

[`tools/character-studio/src/custom.rs`](../tools/character-studio/src/custom.rs)
is a bounded extension of the existing binary-FBX reader. It expects one
static geometry; it supports polygon-triangle fan conversion, per-corner
normals/UVs and embedded Video content mapped through FBX material links to
base/normal/roughness/metallic slots. Multiple geometries, missing textures or
unsupported FBX shapes fail explicitly rather than silently substituting data.

Axis detection selects width/depth/height by raw extents, re-centres the mesh
and converts to LAS metres with `+Z` up and front toward `+Y`. The Blackguard
raw axes are already Z-up with character left at `+X`, so the transform is
`(-x, -y, z - min_z)`; the generated model reports its exact conversion.

**Skeleton fit (`geometric_nearest_bone_segment_v1`).**

- Uses the exact embedded LAS Humanoid v1 `RigSpec` names, parents, order,
  roles and 66 joints; it does not create or rename joints.
- Spine/neck/head/leg/foot/toe joints scale the studio reference rest positions
  uniformly by imported height (`1.906 / 1.7968`).
- The studio reference is A-pose; this FBX is T-pose. Shoulder, arm, forearm
  and hand joints are fitted horizontally from the discovered arm span,
  shoulder width, wrist position and reference hand/finger proportions.
  Leaf markers inherit the parent similarity transform. Each fitted joint gets
  bind-local and inverse bind-world matrices with the same bind conventions.
- **Weights:** for every render vertex, segment distance to each weighted studio
  joint gets `1/(d + 0.018)^4`; the strongest four are normalized. No body masks,
  anatomical landmarks, manual weight painting, rigid-plate separation or
  joint-angle correction are applied.

**Browser retargeting.** Clip entries are target-rest-local deltas authored on
the studio A-pose rig. The page converts each clip frame into world-space
rotation deltas using the canonical rest orientations from `/api/rig`, aligns
the custom T-pose rest bone direction to the canonical rest direction for
animated clips (not Bind pose), applies manual local deltas afterwards and
skins with `posed_world × inverse_bind` in the browser. This is an
approximation so the T-pose mesh does not keep its arm span while walking; it
is not a general retargeting solver, IK or deformation corrective.

### API

- `GET /api/custom-models` — model summaries, diagnostics, store path/warnings.
- `POST /api/custom-models/import?filename=<name>` — raw
  `application/octet-stream` static T-pose FBX (64 MiB cap, same-origin checks),
  Rust parse/autorig, persistence and summary.
- `GET /api/custom-models/<id>` — render geometry/UV/normals/indices, fitted
  joints and matrices, four-influence weights and texture URLs.
- `GET /api/custom-models/<id>/texture/<base|normal|roughness|metallic>` —
  extracted embedded image bytes.
- Static `/custom-models`, `/custom-models.js`, `/custom-models.css`.

## Blackguard result

Local model id from the user-supplied filename:
`meshy_ai_crimson_iron_warlord_20261220_texture_remesh_tri`.

| Measurement | Result |
|---|---|
| Source vertices / triangles | 4,982 / 10,000 |
| Render vertices after normal/UV corner splits | 9,211 |
| Embedded textures recovered | 4 (base, normal, roughness, metallic) |
| Fitted skeleton | 66 joints; exact studio names/parents/order |
| Weighted studio joints with at least one vertex | 45 of 52 |
| Max influences per vertex | 4 |
| Unweighted vertices / weight-sum range | 0 / `0.99999996..1.00000004` |
| Fitted height / T-pose arm span | 1.9056 m / 1.8909 m |
| Fitted shoulder / wrist outer positions | ±0.2080 m / ±0.8005 m |
| Max Walking displacement from bind (0.25 s, in-place) | 0.897 m |
| Max posed bone-length drift (local retarget math) | 2.1e-8 m |
| Representative local solve/skin timings | ~0.2–0.8 ms solve, 0.8–4 ms skin (SwiftShader headless desktop) |

### Observed result — give it a go, as requested

The bind pose (T-pose) preserves the armored silhouette, embedded PBR look and
all four textures cleanly; the skeleton overlay sits over the torso, legs and
arms. Mixamo Walking deforms the full model with no exploded vertices, and the
A-pose alignment prevents the T-pose arms from staying horizontal during
walking.

It is clearly **not artist-quality rigging**:

- Fingers are sparse and pinch into small pointed/claw clusters, especially on
  the hand close-ups and during arm swing; several finger-joint influences are
  tiny (4–9 vertices or zero).
- Arm/shoulder armor deforms with smooth blended weights; rigid pauldrons and
  bracers bend or slightly collapse at joints instead of behaving as rigid
  plates.
- The skirt/tassets and hanging cloth are weighted by proximity to the pelvis
  and thighs, so walking shows stretching/overlap and possible thigh clipping.
- The geometric height scaling and horizontal T-pose arm fit do not account
  for armor thickness, limb thickness, neck/head pose or exact anatomical
  joints; the body proportions are approximate by construction.
- The walking retarget was checked only for the embedded clip and imported clip
  mechanics; no combat, crouch, shield, hand IK, cloth, secondary motion, GLB
  export, custom bone remap or runtime integration is implemented for custom
  models.
- Only one static geometry with embedded textures and a T-pose assumption is
  supported. This is not a replacement for the Character Studio hm08 pipeline,
  F2 equipment, or future production asset admission.

## Review and verification

Start the release editor (the current local release server can be used):

```sh
target/release/character-studio \
  --asset-dir /home/zach/.config/blender/5.3/extensions/user_default/mpfb/data \
  --listen 127.0.0.1:8787
```

Open `http://127.0.0.1:8787/custom-models`. The Blackguard model is already in
the local store after import; otherwise click **Import FBX…** and choose the
file in `art/lab/blackguard test/`. Select **Mixamo Walking**, scrub 0–0.97 s,
toggle Skeleton/Wireframe/Texture (texture off = clay), switch Front/3-Quarter/
Side/Back, choose `mixamorig:LeftArm` or `LeftHand` and use manual Local Y/Z to
probe deformation, then reset.

Fresh-store browser/API verification (20 checks):

```sh
# fresh server with isolated stores
target/debug/character-studio \
  --asset-dir /home/zach/.config/blender/5.3/extensions/user_default/mpfb/data \
  --animation-dir /tmp/opencode/cmverify/imported_animations \
  --listen 127.0.0.1:8797

CHARACTER_STUDIO_URL=http://127.0.0.1:8797 \
  bun art/lab/character-studio/tools/custom_models_verify.js
```

Review previews are under `art/preview/character-studio/custom-models/`
(`contact-sheet.jpg` plus `blackguard-{bind,walk25,walk50,walk75,walk25-side,walk25-back,wire,clay,editor}.png`).
Detailed verification output is written locally to
`art/lab/character-studio/out/custom-models-review/`:
`custom-models-verification.json` and the same PNG captures.
The harness checks import rejection for wrong content type/malformed FBX,
embedded textures, exact 66-joint studio hierarchy, bounds/fit, normalized
four-influence weights, finite bind/walk local skinning, rigid bone lengths,
paused/playing state, manual joint rotation/reset and error-free console.

Implemented alongside the page: `custom::tests` unit test for shared
hierarchy/normalized weights; no game, canonical rig, hm08, F2 assets or prior
checkpoint files were changed.
