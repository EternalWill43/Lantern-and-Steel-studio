# Phase E animation assets

## `mixamo_walking_v1.json.gz`

Tracked extraction of the owner's Mixamo Walking action from the same FBX used
for the Phase D reference rig:

- Source FBX: `/home/zach/Downloads/Walking (1).fbx` (untouched; SHA-256
  `db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607`)
- Action: `Armature|mixamo.com|Layer0`
- Source timing: frames 1–30, 30 fps, 30 keyframes/channel, duration
  `0.966666667 s`
- 52 weighted Mixamo bones animated (rotations; Hips local vertical/residual
  translation); 13 unweighted leaf markers and the added
  `las_motion_root` are not driven by source fcurves
- Source scales validated `≈1` (max deviation `5.96e-7`); non-Hips source
  translation deltas are zero (`max 0.0 m`)
- Local pose deltas relative to the FBX-imported A-pose rest skeleton;
  rotation quaternions archived `xyzw`; translations converted from armature
  centimetres to metres.

### Variants

- `root_motion`: original Mixamo horizontal travel is decomposed from Hips
  world displacement onto `las_motion_root` in root rest-local axes; Hips keeps
  rotation + residual vertical pelvis translation (bob amplitude `0.0472 m`).
  Forward stride `1.4637 m` over `0.9667 s` (`1.5142 m/s`).
- `in_place`: same rotations and vertical pelvis bob; `las_motion_root` stays at
  origin. Horizontal root travel is removed. Loop seam matches the body pose at
  start/end.

### Regenerate

```sh
blender --background --python art/lab/character-studio/tools/extract_mixamo_animation.py -- \
  --fbx "/home/zach/Downloads/Walking (1).fbx" \
  --rig-spec tools/character-studio/assets/rig/las_mixamo_female_v1.json \
  --output tools/character-studio/assets/animations/mixamo_walking_v1.json.gz
```

The clip is appearance-independent: it references `rig_id` and joint names only;
Character Studio applies pose deltas by joint name to the current fitted
skeleton. Playback interpolation (shortest-path quaternion slerp + linear
translation interpolation) is implemented in both Rust sampling tests and the
browser presentation layer; Rust remains authoritative for rig/pose validation
and skinning.

## Runtime standard-Mixamo FBX import

Character Studio also exposes **Import Mixamo FBX…** in the Animation panel
(`POST /api/animations/import?filename=<name>`, raw `application/octet-stream`
body). The Rust server parses standard Mixamo binary FBX files (7.x, Y-up cm,
`mixamorig:*` limb bones) without Blender/Python, retargets source pose world
rotations onto the canonical 66-joint rig by solving rest-local deltas from
target rest matrices, scales/splits Hips displacement into `las_motion_root`
root motion + Hips vertical/residual translation, and emits a clip with
`root_motion` and `in_place` variants.

Imported clips are **persisted locally** as validated gzip JSON files under
`art/lab/character-studio/out/imported_animations/` by default (override with
`--animation-dir DIR` or `CHARACTER_STUDIO_ANIMATION_DIR`), written atomically
on import and reloaded on server start. Corrupt/invalid persisted files are
skipped with explicit `animation_store_warnings`; duplicate IDs are idempotent.
The source FBX itself is never modified or copied; only derived canonical clip
data is stored. Limits: binary FBX only, standard Mixamo skeleton
names/hierarchy, rotations + Hips translation only, max 4,000 samples, 64 MiB
upload, 64 MiB serialized clip bound.

Validated local inputs and measurements are recorded in
`art/lab/character-studio/results.md` (owner with-skin A-pose/in-place,
stock no-skin T-pose `Walking.fbx`, stock default female/male 30/32-frame
walks, 60 fps with/without-skin `Silly Dancing`).


## `combat_locomotion_shielded_v1.json.gz`

Original authored four-direction shielded combat locomotion validation set
(forward, backward, right strafe, left strafe), generated deterministically by
`art/lab/character-studio/tools/author_shielded_combat_locomotion.py` using only
the tracked LAS Humanoid v1 rig and the original `authored_sword_attack_v1`
guard base. No V2BM, Mixamo clip data or external mocap is used, and no source
clip or rig is modified.

- Four valid `AuthoredClipMeta` clips (`authored_combat_shielded_fwd_v1`,
  `..._back_v1`, `..._right_v1`, `..._left_v1`), 15 unique frames @ 30 fps plus
  loop endpoint (`0.5 s` cycle), 66 joints, FK/IK-baked rotations/translations,
  keyed planted-foot contacts and `contact_correction` metadata.
- `0.40 m` stride, `0.80 m/s` natural speed, `0.60` stance duty, `0.085 m`
  swing lift, `ground_z = 0`; analytical generator slide `0`, loop seam `0`.
- Forward combat facing maintained with small pelvis/hip sway only (no 90°
  pelvis yaw); left strafe is generated from the mirrored right-strafe target
  trajectories/foot roles while preserving the shield-left forward stagger.
- Top-level `source_provenance` records rig/guard SHA-256 and
  `uses_v2bm: false` / `uses_mixamo_clip_data: false`; `diagnostics` records
  per-direction toe height, stance slide, shoulder/pelvis facing yaw and loop
  seam.
- Exposed by `/api/studio/demo` as `combat_locomotion_clip_set` and the
  `shielded_combat` family (`four_cardinal` mode, no upper-body override claims)
  so attention/gaze, shield-hand target and weapon-hand IK remain independent.
  Four-cardinal blending covers diagonal headings before deciding whether
  separate authored diagonal cycles are needed.

Regenerate:

```sh
python3 art/lab/character-studio/tools/author_shielded_combat_locomotion.py
```
