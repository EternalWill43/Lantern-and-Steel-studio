# Character Studio — Phase A/B/C/D/E/F1 results (2026-12-18, updated F1 follow-up + H2/Gemini hair pilots)

**Status update (2026-12-19):** Artistic hair/clothing generation is suspended pending core animation functionality. Both experimental hairstyles remain preserved but are not artistically accepted; F1 blouse remains an engineering prototype (clipping logged for F3). Animated GLB baseline is verified and the initial layered Animation Studio experiment is automated-verified with owner visual review pending; details and remaining gates are in the consolidated checklist in [`docs/character-studio-prototype.md`](../../../docs/character-studio-prototype.md#current-status-and-consolidated-completion-checklist-2026-12-19). Historical table rows below keep their dated automated evidence; where they say owner review pending for hair, the later owner decision is rejection/experimental-only/suspended.

Implementation handoff: [`docs/character-studio-prototype.md`](../../../docs/character-studio-prototype.md).
Tool: [`tools/character-studio/README.md`](../../../tools/character-studio/README.md).
F1 code-review handoff: [`docs/character-studio-f1-code-review.md`](../../../docs/character-studio-f1-code-review.md).
Branch: `wip/character-studio` (local commits only; based on `main` and preserving
`wip/las-humanoid-mocap`). No game/server/renderer/rig/animation asset changed.

## Gate summary

| Gate | Verdict | Evidence |
|---|---|---|
| A — asset import + real mesh browser preview | **PASS (owner visual review pending)** | 19,158 canonical verts / 18,486 quads / 21,334 UVs / 139 groups; 27,596 visible tris, 15,063 render verts; real shaded WebGL figure, orbit/pan/zoom, front/side/back/3/4, face/body framing, wireframe, ortho/perspective, grid/studio lighting. |
| B — Dark elf morph/materials + interactive editor | **PASS (owner visual review pending)** | Human female → Dark elf on identical topology; 300 metadata controls + 2 custom controls; 592/592 metadata targets resolved; ear 0/0.5/1 local 254-vertex morph; separate skin tint; save/load/undo/reset/export; browser checks pass. |
| C — adjustable macros, materials, lighting, preview part, landmarks | **PASS (owner tested/exported; undergarment preview feedback noted as preview-only limitation)** | 11 adult-bounded macro controls (8 traits + 3 raw ancestry weights) validated against MPFB 2.0.18 on 12 profiles incl. short/stocky, tall/slender, muscular, male/female, old, extreme and mixed ancestry; worst full-mesh error `7.74e-7 m`, zero resolved-stack differences. 4 presets. Canonical 19,158 verts / 139 groups / 125 hidden joint cubes preserved. Versioned landmark JSON contract (schema v1) exposes evaluated joint-cube centroids plus inspected helper metadata. Clay, skin/eye tints, lighting sliders; removable undergarment preview off by default; legacy A/B saves load. 15 Rust tests and 53/53 browser checks pass. |
| D1–D3 — owner Mixamo skeleton, fitting/skinning, Rig Inspection, skinned GLB | **OWNER-ACCEPTED CORE BASELINE (commit `55bfb90` preserved)** | Owner FBX `Walking (1).fbx` (SHA-256 `db50d764…`) extracted to tracked rig schema: 66 joints (65 preserved Mixamo names + nondeforming `las_motion_root`; 52 weighted, 13 leaf markers), 11 sockets, 66 semantic/V2BM/control aliases, 58 mirror pairs. 19,158 canonical vertices fully weighted (body exact source skin weights; face-list identity 13,378/13,378), max 7 influences, unweighted 0, weights on root/controls/leaves 0. Explicit MPFB landmark fit matched extracted fit `<5e-5 m`; rest skinning `<1e-4 m`; 11 FK presets + all 10 finger curls + thumb opposition tested; browser 82/82 checks; neutral + test-pose skinned GLB verified by Blender roundtrip (`4.77e-7 m` / `2.19e-5 m` max error), four-influence error `1.43e-7 m` / `2.19e-5 m`. |
| D follow-up — diagnostics + socket proxies | **PASS (automated)** | Rotation-aware deformation diagnostic corrected (elbow raw >90° 930/936 vs true local flips 0; remaining local flips/compression/crouch/self-intersection reported). 11 equipment socket proxies verified attached/following parent joints. LBS/66-joint skeleton retained. |
| D part library expansion / IK / deformation polish | **F1 clothing delivered below; IK/deformation polish outstanding** | Owner accepted core rigging; Phase F1 delivers fitted MHCLO garment + body masks + separate skinned GLB mesh below. IK/twist/corrective controls and final deformation polish remain not started. |
| E1–E3 — Walking extraction, mapping, playback, root/in-place, multi-body preview | **AUTOMATED PASS — OWNER VISUAL REVIEW PENDING** | Walking action extracted 30 keys @30 fps (0.9667 s), 52 animated bones + separate root_motion/in_place variants; rest-space mapping verified; browser Play/Pause/scrub/loop/speed/bind reset; same clip on female/male/tall-slender/short-stocky; loop seam ~5e-6 m, stride 1.4637 m @1.514 m/s, joints aligned, fingers animated; foot-contact float/penetration defect reported; live playback moved to local display-rate browser LBS after per-frame HTTP still stuttered on owner hardware (bit-exact Rust parity, zero per-frame HTTP; checkpoint tag `checkpoint-phase-e1-e3` preserves prior `19b087c`); deterministic MP4/GIF capture tool added. 101/101 browser checks. |
| E importer gap — standard Mixamo FBX import + automatic retarget | **PASS (automated; owner visual review pending)** | Pure-Rust binary FBX 7.x parser + world-pose retargeter + UI/API upload. Owner with-skin A-pose and in-place files reproduce tracked clip (rotation diff ≤8.5e-6, root/hips ≤1.1e-7 m); stock no-skin T-pose `Walking.fbx` matches rotations ≤3.9e-6 at scale 0.995836; stock female/male and 60 fps `Silly Dancing` with/without skin retarget; all evaluate finite on 5 body configs; 105/105 browser checks. Phase F1 not started. |
| Post-F1 review prerequisites | **PASS (automated)** | Persistent gzip JSON Mixamo import store + restart reload/corrupt-skip; textured/tinted/opacity GLB material export with embedded diffuse/normal/AO maps verified by Rust byte/accessor tests and Blender import (Principled BSDF/Mix/Normal/Occlusion/Alpha Math nodes + rendered material preview); required canonical `asset_pack`/`topology_sha256` fingerprints; allowlisted slots + conflict rejection; explicit `commercial_status` + `LOCAL-EVALUATION-ONLY` restricted to experimental; multi-part mask triangle/source-face union diagnostics; canonical/symlink path confinement + optional missing texture/sidecar warnings + tolerant optional part loader. 5 unit + 23 integration tests, 126 browser checks. |
| H2 — generated donor hairstyle pilot | **Automated evidence retained; OWNER ARTISTIC REJECTION; EXPERIMENTAL / SUSPENDED** | Local Qwen-Image 2.1 front/back/right plates -> keyed 4-view -> Pixal3D multiview 57,789 verts/79,986 tris donor; hair-extraction 9,000 tris/11,007 verts fitted to canonical hm08 scalp via MHCLO direct correspondence + rigid `mixamorig:Head`; neutral strand-detail albedo + absolute tint/HSV controls; human female + dark elf female screenshots and head-turn/walk parity; hair GLB Blender roundtrip (neutral max 3.0e-8 m, test pose 2.45e-7 m); `LOCAL-EVALUATION-ONLY` experimental status. |
| H2b — Gemini four-view image-to-3D-to-hair pilot | **Automated evidence retained; OWNER ARTISTIC REJECTION; EXPERIMENTAL / SUSPENDED** | Four owner-downloaded Gemini webp plates (front/back/actual left/actual right) -> local Pixal3D multi-view 57,124 verts/79,988 tris donor; flaw isolation separated reconstruction face/seam artifacts (non-hair), default color-threshold haircut loss (fixed with tuned 0.28/0.28/0.19 thresholds, overlays), and UV-split vertex fragmentation (fixed with pre-decimation position weld + UV dedup: 29,354 -> 18,558 welded -> 5,046 verts/9,000 tris/10,508 render verts, 2 components, 9.65% boundary edges, 0 degenerate tris). Fitted `harvested_gemini_bob` rigid Head-bound, human female + dark elf, GLB roundtrip neutral hair `2.3e-8 m` / test pose `2.43e-7 m`; `LOCAL-EVALUATION-ONLY` experimental status. |
| H0 — peasant donor separability assessment | **COMPLETE — direct garment extraction rejected** | Owner original `test/Meshy_AI_peasant_biped_rig_20261212_animate.glb` is one 8,329-vert/10,000-tri single-material fused shell (5,000 verts/1 component after 0.5 mm weld) with one atlas; no separate garment objects/materials/layers or recoverable hidden surfaces. Local Hunyuan/Trellis/deskirt candidates likewise single fused shells (one no-UV/untextured). Assessment report + scripts under `art/lab/generated-asset-harvesting/peasant_assessment/`. |
| F1 — fitted long-sleeved tunic, MHCLO, masks, browser controls, skinned GLB | **Automated PASS; OWNER ACCEPTED AS ENGINEERING PROTOTYPE ONLY** | Tracked CC0 MPFB blouse/tunic derived from `female_elegantsuit01` (1,810 verts / 2,026 render verts / 3,464 tris / 1,810 correspondence rows); strict Rust MHCLO/OBJ/MHMAT parser rejects invalid license/path/basemesh/mapping; fit parity vs MPFB 2.0.18 oracle base `5.98e-7 m`, part `5.99e-7 m`; transferred weights 1,810/1,810, max 5, sum ~1; mask 4,016/27,596 body tris (2,006 source faces); browser equip/tint/wireframe/mask/overlay/pose/body-refit/walk local-skin parity/save-load; GLB 2 skinned meshes sharing 66-joint skeleton, 5 materials, masked body 23,580 tris; Blender roundtrip neutral body `4.26e-7 m`/part `3.59e-7 m`, test pose body `1.59e-6 m`/part `2.62e-4 m` (strongest-4 truncation); 117/117 browser checks, 5 unit + 20 integration Rust tests. Cloth simulation/collision/F2–F6 not started. |
| E6 — animated GLB baseline | **AUTOMATED + BLENDER PLAYBACK PASS** | Animated GLB exports both root-motion and in-place named animations with source timestamps, TRS joints, quaternion sign continuity, textures/materials, body mask and equipped skinned parts. Rust test + HTTP both/single/error paths pass; Blender 5.3 playback verified on human-female blouse and dark-elf equipped fixtures: 66 bones, actions frames 0–29 @30 fps, body max error 0.000260 m (strongest-4 truncation), blouse 0.000091 m, rigid hair 0.0000008 m, root stride 1.463705 m vs in-place 0; browser checks 130/130. |
| Animation Studio initial layered experiment (D33) | **AUTOMATED PASS — OWNER CLEARED TO PROCEED** | Reusable Rust `pose-compose` crate (8 unit tests) + `/animation-studio` workspace + local JS evaluator. `walk_gesture_shield_v1` uses existing Mixamo Walking + original manual upper-body reach + shield raise/hold/lower with procedural `socket_shield.L` disc. 30/30 animation-studio checks + new Rust integration test pass: Rust/JS parity max 5.2e-8 rad / 6.0e-8 m joint / 4.4e-16 m socket, body & blouse positions exact; world-space root/pelvis/leg/foot joints + all 6,096 lower-body-weighted vertices have 0 drift vs solo walk in-place and root-motion across human/dark-elf/tall/short; deterministic backward scrub/replay exact, loop wrap ≤2.1e-15, pause stable; separate clip-sampling/pose-composition/FK/skinning/socket timings; zero per-frame HTTP. Existing Character Studio 130/130 pass. Attention/IK, directional library, combat gait, manual keyframe/contact correction, layered GLB export and interactive preview not implemented. |
| Animation Studio E3 initial attention/focus + hand contact IK | **AUTOMATED PASS — OWNER VISUAL REVIEW PENDING** | Focus target gizmo + X/Y/Z/presets, draggable in viewport independent of camera; upper_body/head_neck profiles and honest unavailable eyes_only; dead zone/cone/max yaw/pitch; deterministic auto-orbit + reaction delay; claim-aware skipping + allow_constraints; right-hand Head-relative 2-bone IK with reach clamp/error; section-6 UI/status + constraints timing. 44/44 Animation Studio checks and new Rust integration test pass: parity max 5.2e-8 rad / 5.8e-8 m joint, attention/IK metadata equal; gesture claims block all 4 attention + 3 IK bones with 0 pose diff; shield skips Spine1/Spine2 while Neck/Head aim and IK target error 6.9e-16 m; feet remain 0 drift; behind target clamps -70° yaw/4.6° pitch from 167.3°; deadzone/coincident neutral; eyes-only unavailable; far IK clamps with 2.02 m error; allow_constraints permits both with parity. Existing Character Studio 130/130 pass. Shield-aim separation, manual keyframe/FK-IK authoring, contact correction, combat overrides, interactive preview/export and V2BM remain. |
| E4/E5/E7 — extra clips, V2BM, manual editing/IK | **Partial / deferred** | Later CA1–CA3 evidence below supersedes the initial layered-experiment gate; additional animation library and final validation remain open. V2BM is optional and deferred. |
| F2 — fitted hair and rigid equipment | **Implemented; partial owner visual review** | [F2 engineering evidence](../../../docs/character-studio-modular-parts.md#f2-review), checkpoint `40112b1`, tracked evidence `e07ddf0`. Owner reports reasonable silhouette but clay-like surface and inadequate ear-aware fitting in both donor and procedural hair. Remaining equipment and persistence review open. |
| F2A / CS-02A — anatomical hair fitting | **Corrected; owner re-review pending** | [F2A v2 measurements](../../../docs/character-studio-modular-parts.md#coverage-v2); inspect [matched views](../../preview/character-studio/clearance/) before F4. |
| F2B / CS-02B — short swept proof | **Engineering complete; owner visual review pending** | [Measurements and review instructions](../../../docs/character-studio-appearance.md#short-swept-review); [matched clay, solid and textured views](../../preview/character-studio/f2b/). |
| F3 — clipping/correctives and equipment attachment | **Implemented; owner review pending** | [F3 checkpoint](../../../docs/character-studio-modular-parts.md#f3-implementation-checkpoint-2026-12-20-local-candidate): posed diagnostics, `blouse.fit.v1`, grip/shield/pouch contracts, finger closure, matched before/after sheets. Residual sleeve/shield and walking blouse intersections retained. |
| F4 — secondary chain dynamics | **Implemented; owner review pending** | [F4 checkpoint](../../../docs/character-studio-modular-parts.md#f4-implementation-checkpoint-2026-12-20-local-candidate): deterministic 120 Hz ponytail+articulated pouch chains, optional extension joints, posed colliders, UI controls/overlays, [evidence](../../preview/character-studio/f4/). |
| F5 — cloth validation fixture | **Implemented; owner review pending** | [F5 checkpoint](../../../docs/character-studio-modular-parts.md#f5-implementation-checkpoint-2026-12-20-local-candidate): knee cloak 99 particles/160 triangles, deterministic 120 Hz PBD, 4 profiles, pinned neck/shoulders, proxies/substeps, UI/static comparison, [evidence](../../preview/character-studio/f5/). |
| F6 — export/interchange, reduction proof and complete recipe | **F6A/F6C implemented; F6B target counts achieved but visual quality rejected — owner review pending** | [F6 checkpoint](../../../docs/character-studio-modular-parts.md#f6-implementation-checkpoint-2026-12-20-local-candidate): Blender-validated complete animated GLB, explicit unsupported effects, 4,974/2,501/998/400 tri derivatives with normalized weights/morph reuse but blocking face/hand/seam artifacts; [evidence](../../preview/character-studio/f6/). Runtime LOD/R3D-6 not implemented. |

## Asset inventory and pin

Read-only source: `/home/zach/.config/blender/5.3/extensions/user_default/mpfb/data`
(MPFB **2.0.18** extension; GPL software not embedded/linked). Core graphical
assets are documented CC0; `3dobjs/base.obj` header declares the September 2020
CC0 release. Optional local archive
`/home/zach/Downloads/makehuman_system_assets_cc0.zip` (268 MiB; SHA-256
`b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107`)
is **not loaded**.

Pinned manifest: [`manifest.json`](manifest.json).

- `asset_pack`: `hm08-mpfb2.0.18-8e761e6624b8`
- topology SHA-256: `276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087`
- `base.obj`: 1,749,303 bytes, SHA-256 `8e761e6624b8f54536409135d1636da63b32486a90d4897f84e121d144f6fb4c`
- `targets/target.json`: 160,626 bytes, SHA-256 `ef93e754554f8ac0cc783802522e1dcc2a2efd9203aa449ada216d23927f939b`
- `targets/macrodetails/macro.json`: 4,356 bytes, SHA-256 `5b6dfabced7b7912df45d3c39f6ef34bca55a72cb6de8ee6c8d66c371de4447c`
- targets tree: 1,477 files / 38,662,831 bytes aggregate
  `3d9f2c9e28223ea132cae313579a37c0d16ef3c11fcb79c04b53f446e55ed510`
  (includes 1,258 `.target`/`.target.gz` files; all metadata targets parsed)
- `mesh_metadata/basemesh_vertex_groups.json`: 81,984 bytes, SHA-256
  `8cb1417bc55ae5ec8aa99f90734e81ed5fbb556511ff6a2c00e0534b70911444`;
  `JointCubes` ranges `[13606,14597]` and `[19150,19157]`.
- 8 upstream MPFB standard rig metadata files inspected read-only for helper
  cube references (all 889 `cube_name` references use `strategy=CUBE`), hashes in
  `manifest.json` under `helper_metadata`. These are informational metadata only,
  **not** the Phase D skeleton.
- Canonical basis: metres, right-handed, +X right, +Y forward, +Z up;
  source `(x,y,z) → (-0.1x, 0.1z, 0.1y) + ground Z`; target `(idx f1 f2 f3) → (-0.1f1, 0.1f3, 0.1f2)`.
  Ground offset `0.81824684 m` is fixed from the adult-female reference so
  proportional edits do not re-ground/re-center the character.
- Preview visibility: 9 visible anatomical groups (`body`, eyes, teeth,
  eyelashes); `helper-tights`, helper shells and 125 `joint-*` cube groups stay
  in canonical geometry, hidden by explicit masks, so the figure starts
  unclothed like MPFB.

## Custom pointed-ear target (preserved from B)

Existing CC0 MPFB `ear-shape-pointed` was subtle (and upstream
`ear-shape-pointed-triangle` orders negative=pointed, positive=triangle).
`tools/author_custom_targets.py` authored `custom_targets/elf_ear_point.L/R.target`
on exact hm08 topology from the existing CC0 ear patch: scale 1.65, slight
outward flare (`0.22 × dz`), 127 vertices per side, max displacement
`0.039562 m`, symmetric. Custom manifest pins source/output hashes; dark-elf
presets apply both sides at 1.0; morph changes only 254 head vertices and is
monotonic at 0 / 0.5 / 1 (`0 / 0.019781 / 0.039562 m`).

## Phase C implementation evidence

### Macro resolver and combinations

- 11 macro controls exposed in the UI and `/api/catalog`: `gender`, adult
  `age` (`0.5..1.0` only), `muscle`, `weight`, `proportions`, `height`,
  `cupsize`, `firmness`, plus three raw MPFB ancestry weights (`race.asian`,
  `race.caucasian`, `race.african`, default equal thirds). All 8 traits plus
  ancestry resolve through actual `macro.json` metadata; unsupported child/baby
  ages (`< 0.5`) are rejected explicitly rather than mislabeled.
- Four presets: `human_female`, `human_male`, `dark_elf_female`,
  `dark_elf_male`; checked-in JSON under [`presets/`](presets/).
- Offline Blender/MPFB 2.0.18 oracle (`tools/mpfb_oracle_export.py --all-profiles`,
  `feet_on_ground=False` + fixed canonical offset) generated 12 adult profiles.
  Full 19,158-vertex comparison via `tools/oracle_compare.py`:

| profile | resolved targets | max error (m) | stack weight diffs |
|---|---:|---:|---:|
| female_neutral | 4 | 0.000000359 | 0 |
| male_neutral | 4 | 0.000000360 | 0 |
| short_stocky_f (height 0, weight 1) | 7 | 0.000000389 | 0 |
| tall_slender_f (height 1, weight/muscle 0) | 9 | 0.000000596 | 0 |
| muscular_m | 8 | 0.000000478 | 0 |
| old_f (age 1, proportions 0) | 9 | 0.000000353 | 0 |
| old_m | 9 | 0.000000388 | 0 |
| extreme_f (all extremes) | 21 | 0.000000431 | 0 |
| mid_half (gender/age/traits blended) | 84 | 0.000000774 | 0 |
| race_mix (0.8/0.1/0.1) | 4 | 0.000000361 | 0 |
| asian_f | 2 | 0.000000360 | 0 |
| african_m | 5 | 0.000000358 | 0 |

Worst full-mesh error is `7.74e-7 m` against the `1e-3 m` target; every
profile keeps all 19,158 canonical vertices and 139 groups/topology hash intact.
Compact tracked fixture: `tools/character-studio/tests/fixtures/mpfb_phase_c_oracle_sample.json`
(12 profiles × 383 sampled vertices incl. all vertices of 26 curated joint cubes;
built by `tools/build_phase_c_fixture.py`). Original A/B neutral parity remains
`5.98e-7 m`.

### Canonical geometry, helper metadata and landmark contract

- 125 `joint-*` helper cube groups (1,000 canonical vertices, 8 per cube) stay
  in the canonical mesh and morph with the body. Their `basemesh_vertex_groups.json`
  ranges were checked against parsed canonical group vertices (all 125 match).
- Upstream MPFB standard rig metadata contains 889 cube-to-bone head/tail
  references, all `strategy=CUBE`; the landmark report includes per-cube
  references and summary metadata, explicitly marked informational.
- `POST /api/landmarks` (body = CharacterState) and
  `POST /api/export?format=landmarks` return versioned
  `landmark_schema_version: 1` JSON containing:
  - 125 `joint_groups` centroids with source group, region, 8 canonical
    vertex IDs and evaluated position;
  - 118 `primary_landmarks` covering head/neck/spine/pelvis, eyes, shoulder
    girdle, hip, knee, ankle, foot, wrist/hand, both all 5 finger chains (4
    segments each) and both all 5 toe chains (4 segments each);
  - `helper_joint_metadata` with metadata ranges/upstream cube refs and a
    summary with JointCubes ranges and inspected rig files;
  - explicit method caveat: centroids of evaluated canonical helper cubes for
    diagnostics, not an automatic bone-pivot fit and not a fixed skeleton.
- Verified at neutral vs tall/slender vs short/stocky: mirrors left/right across
  canonical X, all positions finite, and landmarks move with proportions
  (head base +0.662 m, left knee +0.158 m, shoulder/elbow/wrist/hip/fingers/toes
  all track their evaluated cube vertices). Face/eye/teeth/lash geometry is
  unchanged by materials.

### Materials, lighting and removable preview part

- Material look: `skin` (default skin tint + separate eyes/teeth/eyelash
  materials; skin and eye sRGB validated separately) and `clay` (uniform neutral
  matte `#B8B3A8` over all visible materials). Clay changes presentation only:
  positions, normals, active targets and bounds are identical.
- **Hair is honestly unavailable**: no licensed hair mesh/texture is loaded in
  the pinned core pack; hair controls are intentionally absent and the UI/config
  reports why (`hair_available: false`). Eye tint is uniform eyeball tint; no
  separate iris meshes.
- Adjustable studio lighting: key/fill/rim intensity and exposure sliders with
  reset; renderer/lighting stays presentation-only and does not alter character
  state or mesh geometry.
- Optional `basic_undergarment_preview` part derived from whole masked
  `helper-tights` quads (1,728 triangles / opaque shorts + strapless top band
  preview shell), **off by default**, toggled in UI and `state.parts`; canonical
  anatomical mesh/indices/normals/positions are untouched. OBJ export adds
  `g basic_undergarment_preview` + `usemtl undergarment` only when enabled
  (29,324 faces / 10 groups vs 27,596 / 9 off). Fitted/skinned garments remain
  Phase D; rough preview cutoff edges are expected.
- Save schema remains `schema_version: 1`; legacy A/B Character JSON (materials
  with only `skin_srgb`, fixed macro) loads with default `eyes_srgb`/`look` and
  evaluates identically. New fields saved/loaded round-trip; invalid macro,
  eyes, look, part or rig values are rejected with explanation.

## Automated checks (actual runs)

All commands exited 0 unless noted.

```sh
cargo test -p character-studio --offline
# 5 unit + 10 integration tests passed:
# asset/catalog, A/B oracle, detail/custom ears, validation/export,
# all metadata targets parse, HTTP security/endpoints, 12-profile Phase C
# parity + stacks, macro validation/extremes/no drift, materials/parts/
# export/legacy saves, landmarks/helper metadata.

cargo clippy -p character-studio --all-targets --offline -- -D warnings
# clean

cargo fmt --all -- --check
# clean

cargo build --release -p character-studio --offline
# clean

target/release/character-studio --asset-dir /home/zach/.config/blender/5.3/extensions/user_default/mpfb/data --manifest
# manifest.json regenerated; 11 macro controls, 4 presets, 125 helper cubes,
# 1,000 helper cube vertices, 8 upstream rig metadata files hashed.

python3 art/lab/character-studio/tools/oracle_compare.py \
  --url http://127.0.0.1:8787 \
  --oracle art/lab/character-studio/out/oracle/phase_c_profiles.json
# 12 profiles PASS; worst_max_error_m=0.000000774; stack_diffs=0 all.

python3 art/lab/character-studio/tools/oracle_compare.py \
  --url http://127.0.0.1:8787 \
  --oracle art/lab/character-studio/out/oracle/neutral_female_evaluated.json
# A/B neutral retained: max_error_m=0.000000598
```

Saved mesh evaluation timings (warm Rust timings, headless this machine; macro
target cache preloaded): female 0.98/1.38 ms p50/p95, male 0.91/1.22,
tall_slender 1.30/1.63, short_stocky 1.16/1.43, muscular 1.18/1.53,
old 1.21/1.63, extreme 1.64/2.16, blended mid_half 3.67/4.02. OBJ export with
preview part p50 32.1 ms / p95 35.6 ms (1,763,306 bytes); landmarks export
p50 6.0 ms / p95 6.8 ms (291,346 bytes).

Workspace checks run before commit: `cargo test --workspace --offline --locked`,
`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`,
`cargo fmt --all -- --check`, and zone check
`cargo run -q -p tools --offline --locked -- data/zones/grey_hall.ron`.

## Browser verification

Playwright 1.59.1 + local Chromium 1228 headless SwiftShader, 1440×900; script
[`tools/browser_verify.js`](tools/browser_verify.js); compact output
[`browser-verification.json`](browser-verification.json):
**53/53 checks passed**, 0 console/page errors, same-origin 8 requests.

Phase C browser checks include: 11 macro sliders/adult bounds; 4 presets
(human male, dark elf male); live tall/slender (9 targets, bounds top 2.293 m)
and short/stocky (7 targets, top 1.234 m) edits; child age load rejected;
clay mode uniform and geometry-preserving; skin/eye/teeth/lash material
separation; studio key/fill/rim/exposure sliders and reset; undergarment
preview off by default, toggles without geometry drift, exports OBJ group only
when on, removes cleanly; landmark endpoint schema v1 (125 groups / 1000 verts /
889 upstream refs), JSON download and changed-proportion landmark tracking
(head +0.662 m, knee +0.158 m); dark elf male; legacy A/B save load; all prior
A/B interaction/security/save/load/export/two-tab/WebGL-fallback checks.

Measured this run (headless Chromium SwiftShader; not hardware GPU sign-off):
cold load to ready `830 ms`; detail-edit evaluation p50 `1.35 ms` / p95 `1.81 ms`
Rust, end-to-end round-trip p50 `33.3 ms` / p95 `37.8 ms`; headless SwiftShader
viewport ~`24 fps` (software; owner hardware review required for ≥30 FPS
interactive visual sign-off).

Preview screenshots (local ignored media under
[`art/preview/character-studio/`](../../art/preview/character-studio/)):
`human_full.png`, `human_male_full.png`, `dark_elf_full.png`,
`dark_elf_face_threeq.png`, `dark_elf_face_side.png`,
`macro_tall_slender.png`, `macro_short_stocky.png`,
`macro_tall_with_landmarks.png`, `clay_body.png`, `eye_tint_face.png`,
`studio_lighting_adjusted.png`, `undergarment_preview_full.png`,
`undergarment_preview_threeq.png`, `ear_point_sheet.png` plus A/B interaction
screens `human_edited.png`, `ear_point_0/05/1.png`, `landmarks_neutral.json`,
`undergarment_export.obj`, `legacy_ab_save.json`.

## Owner review items before Phase D

1. Open `http://127.0.0.1:8787` (release launch in README), load fresh.
2. Check combined extremes visually: short/stocky, tall/slender, muscular male,
   old adult, blended ancestry; verify no distracting mesh pinching/collapse
   and that fixed ground offset feels right.
3. Check clay look/lighting/eye tint and confirm no-hair limitation is
   acceptable for Phase C.
4. Toggle optional undergarment preview and confirm rough basic shell scope is
   acceptable (fitted modular garments are Phase D).
5. Download landmarks JSON and confirm schema v1 fields suffice as Phase D
   diagnostic input; remember these are helper-cube centroids, not yet the
   Mixamo skeleton.
6. Give visual sign-off/feedback; Phase D remains unstarted until then. Owner
   Mixamo-rigged FBX candidates are preserved untouched locally.


## Phase D1–D3 implementation evidence (2026-12-18)

Owner Phase C feedback: undergarment preview was observed as paint-like/blocky
with slight geometry poke-through; treated as an acceptable known limitation of
the rough Phase C preview-only shell (no garment fit standard yet). It remains
optional/off by default and is not expanded into a fitted library part here.
Owner tested/exported Phase C and authorized starting Phase D.

### D1 — reference inspection and data-driven schema

- Reference source inspected untouched: `/home/zach/Downloads/Walking (1).fbx`
  (1,330,384 bytes, SHA-256
  `db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607`).
  `Walking (2).fbx` was verified identical in bone rest/pose, mesh, weights and
  polygons (different file hash only). `/home/zach/female mannequin.fbx` is the
  unrigged 13,380-vertex mannequin export. A separate neutral T-pose FBX was not
  present; source rest is the FBX-imported A-pose skeleton (Walking action is
  not baked as rest).
- FBX inspection (Blender 5.3 import): 65 source bones exact Mixamo names,
  parent hierarchy/leaf endpoints, 52 weighted deform bones + 13 unweighted
  leaf/observation markers (`HeadTop_End`, 10 finger `*4`, 2 `Toe_End`);
  body mesh 13,380 verts / 13,378 quads / 52 vertex groups; unweighted 0,
  max 7 influences, sums ~1; armature import scale `0.01` + X rotation 90°,
  mesh import scale 100 + X rotation -90°; source Walking action recorded
  (frame range 1–30, scene 30 fps) for provenance only.
- Canonical conversion `p_canonical = (-x, -y, z)` (proper 180° Z rotation,
  metres, scale removed), source bone rest orientation/roll retained via
  left-multiplied basis change; parent-relative local rotations remain source
  local rotations. Body face-index correspondence proof: 13,378/13,378 exact
  matches, canonical/reference face-list SHA-256
  `181236e87811ffc32736683c9a0cbbd0b1872662b87a4df6d465170a9639866e`.
- Tracked schema: `tools/character-studio/assets/rig/las_mixamo_female_v1.json`
  (spec embedded SHA-256
  `223cddd1ef4b5a67d89f41a439903b53448ca967fdec50af3d3bd6f207c1b226`) and
  `las_mixamo_female_v1_weights.json.gz` (embedded SHA-256
  `23931e8987703d624b8d7857abc7db4766b893d43509f829285b092dbac53962`).
  Extraction script: `tools/extract_mixamo_reference.py`.
- 66 joints = nondeforming `las_motion_root` (ground origin; local +X=world +X,
  +Y=world +Z/yaw, +Z=world -Y; compensating local transform leaves Hips rest
  world unchanged) + 65 exact Mixamo names. 66 semantic aliases, 66 V2BM
  aliases, 66 FK control aliases, 58 mirror mappings, 11 nondeforming
  authoring sockets (grip/shield/hip/back/quiver/neck/headgear/eye), explicit
  no twist helper bones yet. Source `Fbx` hash/bytes/topology proof and MPFB
  landmark metadata hash recorded in manifest and `/api/rig`.

### D2 — explicit-landmark fitting, weights and Rust skinning

- Weighted bones fitted from MPFB 2.0.18 `rig/standard/rig.mixamo.json`
  anatomical landmarks (joint cube centroids or mean canonical vertex indices,
  explicit per joint); leaf markers fitted by parent-segment local similarity.
  Bone orientation applies only shortest-arc alignment from source direction
  to fitted direction (preserves source axes/roll; no universal roll
  recomputation; no whole-skeleton scaling). Extracted reference fitted
  positions compared in tests: max head/tail mismatch `< 5e-5 m` (threshold),
  rest-pose skinning error `< 1e-4 m`, bones > `1e-4 m` length.
- Weights: 19,158 canonical vertices fully weighted; 52 weighted joints; max
  influences 7; histogram `1:2788, 2:9957, 3:4832, 4:1420, 5:124, 6:34, 7:3`;
  weight sums `0.99999999..1.00000001`; unweighted 0; weights on
  root/controls/leaf markers 0. Body 13,380 vertices preserve exact source
  weights; 530 visible eye/teeth/lash vertices rigid to Head; 5,248 hidden
  helper vertices transfer nearest reference body weights.
- Pose/schema v1: `rig: {rig_id, pose: {joint: {rotation:[x,y,z,w],
  translation?}}}`; legacy `rig: null` saves remain valid. Unit quaternions,
  composition `world = parent_world * rest_local * pose_delta`, translation in
  rest-local axes allowed only root/pelvis (`|t|<=2 m`). Rust evaluation fits
  current canonical morph, solves pose, LBS-skins all canonical vertices, then
  computes normals/bounds from posed geometry. Dark elf male + ear morph + skin
  tint + rig pose and tall/slender refit tested; topology hash unchanged.
- FK motion tests (Rust, both L/R where relevant; all finite; no degenerate
  triangles): shoulder lift, elbow 95°, wrist twist 70°, hip flex 55°, knee
  75°, ankle 25°, toe roll 35°, head turn 55°, deep crouch (with pelvis local
  translation −0.30 m; bounds top lowered to 1.291 m), each of 5 finger chains
  X 3 segments individually both sides, thumb opposition Z −45/−45/−35
  (tip moves ~0.08 m across palm). Deformation metrics table (max/min edge
  stretch, inverted triangle-normal count relative rest):
  shoulder L 2.108/0.339/0; R 2.626/0.536/0; elbow L 1.468/0.386/930; R 1.430/0.327/936;
  wrist 1.558/0.594/0; hip L 2.282/0.168/0; R 2.699/0.037/11; knee L 1.759/0.262/25;
  R 1.844/0.346/24; ankle 1.139/0.806/0; toe 1.126/0.612/0; head turn 1.863/0.333/7;
  deep crouch 1.979/0.105/112. **Correction after owner review (2026-12-18):**
  the original fixed-world normal >90° count was misleading because legitimate
  joint rotation also rotates normals. The corrected rotation-aware diagnostic
  in `src/diagnostics.rs` compares posed normals against rest normals rotated
  by blended local skin rotations and reports compression/stretch/self-
  intersection separately; see “Phase D follow-up” below. LBS/skeleton were
  not changed.

### D3 — browser Rig Inspection + skinned GLB roundtrip

- Browser mode: rig enable toggle, mesh/skeleton visibility, mesh opacity,
  joint names overlay, local axes RGB overlay, selectable 66-row hierarchy,
  local X/Y/Z rotation sliders, 11 FK test preset buttons, reset joint/reset
  bind pose, selected-bone weight heatmap (`/api/rig/weights?bone=...`),
  weights diagnostics, live skeleton refit on proportions while posed,
  rigged JSON save/load and invalid rig JSON rejection. Weighted bone heatmap
  verified (Head: 5,610 nonzero canonical verts, max 1.0; material colors set
  white while heatmap colors render on mesh), root and leaf markers report
  0 weights/nondeforming.
- Skinned GLB (`POST /api/export?format=glb`, topbar Export GLB): glTF 2.0
  binary with 66 joint nodes, 66 inverse binds, 15,063 render verts / 27,596
  tris, 4 materials (skin/eyes/teeth/lashes), UVs, shared attributes plus
  JOINTS_0/WEIGHTS_0; bind-pose POSITION/NORMAL + node pose transforms; full
  authoring weights stay in Rust, normalized strongest 4 influences exported.
  Canonical→glTF `(-x,z,y)` (Y-up proper rotation), UV `v_gltf = 1-v_obj`.
  Neutral export 1,046,164 bytes (four-influence max error 1.43e-7 m), test
  pose 1,046,148 bytes (2.19e-5 m). Rust GLB semantics reconstruction max error
  `1.60e-7 m` neutral / `1.59e-5 m` posed.
- Blender 5.3 headless import roundtrip (script
  `tools/export_phase_d_glb.py` + `tools/verify_glb_roundtrip.py`): both GLBs
  pass: 66 bones, 15,063 verts / 27,596 polys, 4 materials, 1 UV layer,
  unweighted 0, sums `0.9999999..1.0000001`, max influences 4, no weights on
  nonweighted bones; evaluated world positions vs Rust evaluation max error
  `4.77e-7 m` neutral (`z 0..1.5905`) and `2.19e-5 m` test pose (`z 0..1.6794`).
  Blender importer creates an unrelated non-skinned `Icosphere` display helper
  which the verifier ignores.

## Automated checks (Phase D actual runs)

```sh
cargo test -p character-studio --offline
# 5 unit + 14 integration tests pass (Phase D tests include rig schema/fit/
# rest skinning, FK/finger/socket/weight/refit/GLB semantics, HTTP rig/GLB).

python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/neutral.glb \
  --state art/lab/character-studio/out/glb/neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# GLB_ROUNDTRIP_PASS neutral ... max_error_m 0.000000477 rms_m 0.000000126
# GLB_ROUNDTRIP_PASS test_pose ... max_error_m 0.000021876 rms_m 0.000000345
```

Warm Phase D timings (headless local Rust via /api/evaluate): rig rest
eval p50/p95 1.60/1.89 ms (LBS skin 0.24/0.39 ms); shoulder lift 1.60/2.07;
deep crouch 1.59/2.05; tall posed 1.88/2.80; dark elf male turn 1.68/2.14;
GLB export p50/p95 6.67/7.57 ms (1,046,160 bytes shoulder pose).
Playwright final run: **82/82 checks passed**, 0 console/page errors; cold load
789 ms; detail round-trip p95 35.1 ms; headless SwiftShader ~28 fps. Phase D
screenshots in `art/preview/character-studio/`: `rig_bind_front.png`,
`rig_skeleton_names_axes.png`, `rig_shoulder_lift_ui.png`, all
`rig_<preset>.png` motion tests, `rig_heatmap_head.png`, `rig_heatmap_opacity.png`,
`rig_tall_slender_posed.png`, `rig_dark_elf_male_head_turn.png`.

## Phase D follow-up — corrected deformation diagnostics and socket proxies

Owner accepted the core Phase D rigging baseline (`55bfb90` preserved as
known-good checkpoint) and requested two follow-ups before/with animation work.

### Rotation-aware deformation diagnostics

New library diagnostic `tools/character-studio/src/diagnostics.rs` and test
integration replace the misleading fixed-frame "inverted" count. It reports:
legacy raw rest-frame normal >90° count (informational), corrected
local-rotation-flipped triangles (posed normal vs rest normal rotated by local
blended skin rotation), min/max edge stretch, min/max triangle area ratio,
severe compression (<10% rest area), severe stretch (>2.5× rest area),
degenerate triangles, and body self-intersection pairs (spatial-grid triangle
test, rest baseline **103 pairs** on unchanged A-pose mesh).

Actual values (visible triangles 27,596; degenerate 0 for all poses):

| Pose | Raw >90° | Corrected local flips | Severe compression | Severe stretch | Area ratio min/max | Self-intersection pairs (rest 103) |
|---|---:|---:|---:|---:|---:|---:|
| Shoulder lift L | 0 | 0 | 0 | 1 | 0.332 / 2.670 | 93 |
| Shoulder lift R | 0 | 0 | 0 | 3 | 0.510 / 2.945 | 100 |
| Elbow bend L 95° | 930 | **0** | 0 | 0 | 0.133 / 1.483 | 99 |
| Elbow bend R 95° | 936 | **0** | 0 | 0 | 0.124 / 1.442 | 101 |
| Wrist twist L | 0 | 0 | 0 | 0 | 0.657 / 1.253 | 94 |
| Hip flex L | 0 | 0 | 0 | 0 | 0.138 / 1.569 | 102 |
| Hip flex R | 11 | 4 | 3 | 0 | 0.034 / 2.159 | 131 |
| Knee bend L | 25 | 10 | 0 | 0 | 0.216 / 1.811 | 100 |
| Knee bend R | 24 | 8 | 0 | 0 | 0.206 / 1.915 | 101 |
| Ankle bend L/R | 0 / 0 | 0 / 0 | 0 | 0 | 0.709 / 1.140, 0.724 / 1.136 | 97 / 104 |
| Toe roll L/R | 0 / 0 | 0 / 0 | 0 | 0 | 0.515 / 1.097, 0.528 / 1.108 | 105 / 105 |
| Head turn 55° | 7 | 3 | 0 | 0 | 0.118 / 2.322 | 101 |
| Deep crouch (+Hips −0.30 m) | 112 | 68 | 8 | 0 | 0.038 / 2.104 | 316 |

Conclusion: elbow 95° normal rotation is legitimate articulation (corrected
local flips 0), not inversion. Remaining real artifact candidates are small
counts at knee/hip/head and 68 local flips + 8 severe compressions + elevated
self-intersections in deep crouch (plus expected shoulder/groin stretch).
LBS, 66-joint skeleton and weights were retained; no DQS, twist helpers or
corrective shapes added without a demonstrated visual problem. Motion presets
screenshots (`rig_*.png`) remain visual reference; owner review will judge
whether these numerical artifacts need targeted fixes.

### Equipment socket proxy verification

- `RigSocketEvaluation` now carries attached world axes (parent posed rotation
  × socket local rotation) alongside position.
- Browser Rig Inspection adds **Socket proxies** toggle with 11 simple
  attached proxy meshes: grip cylinders, shield plates, hip boxes, back/chest
  box, quiver cylinder, neck torus, headgear cone, eye marker sphere.
- Rust test verifies all 11 sockets finite/orthonormal, fixed parent-relative
  offsets and movement with parent joints (grip/shield/headgear/eye) under pose.
- Playwright verifies proxy world positions equal evaluated socket transforms
  (`<1e-3 m`), grip remains fixed relative to hand (`-6.9e-18 m` error) while
  moving `0.362 m` with elbow pose, shield moves `0.155 m`; screenshot
  `rig_socket_proxies.png`.

## Phase E1–E3 implementation evidence

### E1 — source Walking extraction and mapping

- Tracked asset: `tools/character-studio/assets/animations/mixamo_walking_v1.json.gz`
  (36,424 bytes) generated by
  `art/lab/character-studio/tools/extract_mixamo_animation.py` from untouched
  owner `Walking (1).fbx` (hash `db50d764…`). See
  `tools/character-studio/assets/animations/README.md`.
- Source action `Armature|mixamo.com|Layer0`: **30 keyframes/channel at 30 fps**,
  frames 1–30, timestamps `(frame-1)/30`, duration **0.966666667 s**.
  52 weighted bones animated; 13 leaf markers static; max source scale
  deviation `5.96e-7`; non-Hips translation `0.0 m` (rotation-only contract).
- Rest-space mapping: per-frame local pose delta relative to FBX-imported A-pose
  rest (`inv(rest_local) * pose_local`), archived xyzw quaternions, metres,
  canonical LAS axes; exact Mixamo name mapping onto fitted rig by joint name.
  Source Hips world translation is decomposed: horizontal world displacement →
  `las_motion_root` rest-local translation; Hips keeps source rotation + vertical
  residual pelvis translation (bob amplitude **0.04720641 m**). Reconstruction
  against source Hips world trajectory in extraction script has max position /
  rotation-matrix error `<1e-4` (recorded in asset; exact values in manifest).
- Image/bind info preserved: source FBX hash/path/bytes/action/frame timing,
  source rest pose description, static leaf list, raw canonical Hips world
  trajectory, mapping equations and units are all stored in the animation asset.
- Two variants:
  - `root_motion`: preserves original Mixamo forward travel on
    `las_motion_root`. Root world delta from first to last frame:
    stride **1.46370554 m** (canonical +Y), duration 0.966667 s → average speed
    **1.51417814 m/s**.
  - `in_place`: `las_motion_root` stays at origin; same rotations and vertical
    pelvis bob; max in-place horizontal pelvis displacement `<1e-4 m`.
- Loop continuity: start/end body pose max quaternion component difference
  `1.333e-4` (~0.015°); evaluated in-place loop seam **≤8e-6 m** on all tested
  bodies; root-motion loop matches after applying stride shift (`~7e-6 m`).

### E2 — browser playback

- New **Animation (Phase E)** panel with clip & variant selectors, Play, Pause,
  Reset bind, timeline scrubber + seconds/frame label, Loop checkbox, Speed
  slider `0.25×–2×`, mapping note/status line.
- Playback runs via requestAnimationFrame and pushes sampled pose deltas into
  `state.rig.pose`; Rust validates/evaluates/skins each update. Scrub applies
  immediate pose; Play/Pause hold time steady; Loop wraps; non-loop stops at
  duration 0.966667 s; Reset bind clears pose exactly (max rest error
  `1.2e-7 m`) without leaving rig mode.
- Shortest-path quaternion slerp + translation lerp implemented consistently in
  Rust `AnimationClip::sample_pose` and browser presentation; animation data is
  separate from Character JSON appearance/anatomy state.
- **Playback smoothness attempts (owner panel feedback, 2026-12-18):**
  1. *First fix (commit `f25008e`):* removed the generic 33 ms interactive
     evaluation throttle via `POST /api/playback/evaluate` (Rust-sampled
     metadata JSON + binary Float32 positions/normals, ~519 KB/response).
     Headless applied cadence matched headless rAF (`25.1/25.8 Hz`), but the
     owner still saw staggered motion on real hardware. Root cause: headless
     SwiftShader itself was rAF-capped near 25 Hz, masking the fact that a
     ~520 KB HTTP round-trip + JSON decode + Rust eval/serialization per frame
     still misses real 60 Hz vsyncs; playback was still coupled to network.
  2. *Second fix (current):* moved live playback off HTTP entirely using
     Rust-fitted data + local browser LBS. New endpoints:
     - `GET /api/rig/skin-weights`: binary `skin-weights-v1` (19,158 vertices,
       43,723 influences, max 7; counts Uint8 + joint indices Uint8 + weights
       Float32; 238,797 bytes).
     - `POST /api/rig/playback-bind` body `{revision, state}`: binary
       `playback-bind-v1` metadata JSON plus Float32 base positions (293,716
       bytes total for human female; 66 fitted joints with column-major
       `bind_local` + `bind_world_inv` matrices, 11 sockets, bind fit
       ~1.5 ms, HTTP ~2.9 ms).
     Browser playback now: at Play start (or appearance change) fetch/refresh
     weights + fitted bind; each `requestAnimationFrame` samples JS slerp/lerp
     pose, runs the same FK/local-pose-delta/LBS/smooth-normal math in JS
     (f64 math for matrices/skin, Float32 outputs), and updates WebGL buffers
     with **zero API requests per frame**. Slider edits mid-animation call
     `requestLocalBindRefresh()`: one latest-wins bind fetch loops while the
     state changes, keeping each fetched bind usable immediately while playback
     continues on the previous bind until the new one arrives. Scrub/pause end
     still resync authoritative Rust evaluation.
  3. *Verification (browser suite):* `101/101` checks pass. Local playback
     applied `39.9 Hz` vs headless rAF `40.1 Hz` (99.3% cadence); only
     `/api/rig/skin-weights` + `/api/rig/playback-bind` requested during play
     (zero `/api/evaluate` or `/api/playback/evaluate`); local JS solve+skin+
     normals p50/p95 `1.3/2.6 ms` on the test host (huge headroom vs 16.7 ms
     frame budget; hardware 60 Hz still needs owner panel check). Bit-level
     parity snapshot vs Rust `/api/evaluate` at same pose: positions max `0`,
     normals max `0`, joints `4.19e-16 m`, axes `4.96e-16`, local rotations
     `2.22e-16`, sockets `1.11e-16 m`. Mid-animation macro slider edit kept
     playing, refreshed bind (`bindFetchCount 1→2`, ~18.4 ms), geometry finite,
     pose keys 52. Rust HTTP tests also validate both new binary endpoints
     (layout, weight sums, 43,723 influences, rigid matrices, base positions
     bit-exact vs direct evaluate, method/origin checks). No stepped 30 fps/2D
     mode added; source 30 fps timing preserved, interpolation per display frame.
- **Deterministic video/GIF pipeline:** added
  `art/lab/character-studio/tools/render_animation_video.js` — launches the
  panel headlessly, sets body preset/variant, hides UI overlays, steps exact
  clip times through Rust evaluation, captures viewport PNGs, then encodes with
  ffmpeg H.264 MP4 + palette-optimized GIF. Demo generated locally:
  `art/lab/character-studio/out/video/walk_in_place_human_female_60.{mp4,gif}`
  (60 fps, 2 loops, 116 frames, 273,554-byte MP4 / 2,230,475-byte GIF; plus
  30 fps sample). Useful for independent visual review without playback-timing
  variables.

### E3 — same walking clip across body configurations

Rust tests evaluate all 30 frames on human female, human male, tall/slender
(height 1/weight 0/muscle 0), short/stocky (height 0/weight 1/muscle 0.5) and
dark-elf male. All finite, 19,158×3 positions, 66 joints, topology hash stable.
Joint alignment: fixed bone lengths error `<1e-4 m`; connected chain head/tail
gaps `<1.0e-4 m`; fingers animated every digit both sides (max rotation
amplitudes): Left Thumb 43.9°, Index 19.1°, Middle 20.3°, Ring 32.4°, Pinky
19.1°; Right Thumb 30.9°, Index 20.3°, Middle 41.3°, Ring 44.9°, Pinky 44.0°.
Browser body preview buttons preserve clip time/variant and pose; screenshots
`anim_walk_{human_female,human_male,tall_slender,short_stocky}.png`, plus
`anim_in_place_phase.png` and `anim_root_motion_phase.png`.

Measured per-body animation metrics:

| Body config | In-place loop seam (m) | Max per-frame vertex step (m) | Lowest foot Z range over cycle (m) |
|---|---:|---:|---:|
| Human female | 0.000005 | 0.157 | −0.0093 .. 0.0152 |
| Human male | 0.000006 | 0.177 | −0.0086 .. 0.0117 |
| Tall / slender | 0.000008 | 0.221 | 0.0105 .. 0.0463 |
| Short / stocky | 0.000005 | 0.133 | −0.0270 .. 0.0040 |
| Dark elf male | 0.000006 | 0.177 | −0.0086 .. 0.0117 |

**Remaining defects / review items:** fixed ground offset + body-shape leg
proportions cause tall/slender feet to float 1.0–4.6 cm and short/stocky feet to
penetrate up to 2.7 cm in the in-place walk; human/adult male deviations are
within ~1.5 cm. Foot/ground correction (per-shape vertical policy or foot IK)
is not implemented yet. In-place feet slide backward ~1.4 m/s during stance as
expected without root motion; root-motion forward speed is 1.514 m/s. Finger
and arm motion appears smooth in screenshots; visual review required for any
clipping/foot issues. Root-motion looping resets root translation to cycle
origin (stride repeats); in-place loops seamlessly. No animation in GLB yet
(E6); current GLB export remains static current pose.

### Phase E importer/retarget verification (pre-Phase F gate)

Owner requested confirmation that standard Mixamo FBX animation downloads from
default humanoid characters can be imported and automatically retargeted onto
the canonical 66-joint skeleton without manual rigging. The Phase E1–E3
tracked asset alone did not provide this: it was extracted offline in Blender
from the owner A-pose FBX and the old extraction asserted source rest matrices
equaled the target rig, so stock Mixamo T-pose files failed. This gap is now
implemented in Rust (`tools/character-studio/src/fbx.rs`,
`src/mixamo_import.rs`) with API `POST /api/animations/import` and browser
**Import Mixamo FBX…** file picker; no Blender/Python at runtime.

**Source FBX inventory (local read-only inputs; all hashes retained):**

| File | SHA-256 prefix | Type | Rest/proportions | FPS / frames | Retarget scale | Root stride |
|---|---|---|---:|---:|---:|---:|
| `Walking (1).fbx` | `db50d764` | owner MPFB Mixamo, with skin | A-pose, hip height 0.8863 m | 30 / 30 | 1.000000 | 1.463705 m |
| `Walking (2).fbx` | `cb18e12b` | owner MPFB Mixamo, in-place | A-pose, hip height 0.8863 m | 30 / 30 | 1.000000 | 2e-8 m |
| `Walking.fbx` | `8e8e066a` | stock Mixamo humanoid, no skin | T-pose, hip height 0.8900 m | 30 / 30 | 0.995836 | 1.457611 m |
| `Walking female.fbx` | `be06ec7e` | stock Mixamo default, no skin | T-pose, hip height 1.0427 m | 30 / 30 | 0.849993 | 1.377264 m |
| `Walking male.fbx` | `19bb17b6` | stock Mixamo default, no skin | T-pose, hip height 1.0427 m | 30 / 32 | 0.849993 | 1.568428 m |
| `Silly Dancing (1).fbx` | `51cd2aa2` | stock Mixamo default, no skin | T-pose, hip height 1.0427 m | 60 / 230 | 0.849993 | 0 (in-place) |
| `Silly Dancing.fbx` | `76835d02` | stock Mixamo default, with skin | T-pose, hip height 1.0427 m | 60 / 230 | 0.849993 | 0 (in-place) |

**Retarget algorithm verified:**
- Binary FBX reader parses armature Model hierarchy/rest transforms
  (`Lcl Translation`, `Lcl Rotation`, `PreRotation` XYZ), `AnimationCurveNode`
  connections and key times/values on a bounded tree (no mesh/skin import).
- Source pose world rotations are converted from Mixamo armature space
  (Y-up/+Z front/+X right cm) to canonical LAS; target local pose delta =
  `inv(target_rest_local) * inv(parent_pose_world) * source_pose_world`,
  preserving canonical rest skeleton and handling arbitrary T-pose/A-pose source
  rests automatically.
- Source Hips world displacement is scaled by target/source rest hip height,
  split into horizontal root motion on `las_motion_root` in root rest-local
  axes and vertical/residual translation on Hips; `root_motion` and `in_place`
  variants generated for every imported clip. Source timing, action/stack name,
  SHA-256/size, rest metrics, reconstruction errors and scale factor are stored
  in the clip; source FBX never rewritten.

**Validation measurements:**
- Owner with-skin `Walking (1).fbx` vs tracked clip: max quaternion component
  diff `3.89e-6`, Hips translation diff `5e-8 m`, root translation diff
  `1.1e-7 m`, stride `1.46370548 m`; import ~14 ms debug build.
- Owner in-place `Walking (2).fbx`: rotation diff `8.45e-6`, stride `2e-8 m`.
- Stock no-skin T-pose `Walking.fbx` vs tracked clip rotations: max diff
  `3.90e-6`, scale `0.99583641`, stride `1.45761125 m`; import ~4 ms.
- Stock female/male 30 frames (`Walking female.fbx`, 1.377 m stride) and 32
  frames (`Walking male.fbx`, 1.568 m stride) at scale 0.849993; rotations
  reconstruction vs source world rotation ≤`4.18e-6°`.
- `Silly Dancing (1).fbx` (no skin) and `Silly Dancing.fbx` (with skin), both
  60 fps/230 frames/3.816667 s: rotations agree within `6e-7`; with-skin rest
  skeleton has 1.55 cm forward offset while pose translation curves are
  identical, producing ~`1.32 cm` root displacement difference (reported, not
  hidden).
- Retargeted female/male/Silly clips evaluated finite, 66 joints, 19,158
  vertices on human female, human male, dark elf male, tall/slender and
  short/stocky bodies; topology preserved.
- Browser UI test uploads stock `Walking.fbx`, selects imported clip, plays
  through local LBS, switches to tall/slender at 0.25 s (top 2.238 m, 66
  joints, finite), and rejects invalid FBX without changing the library.
- HTTP test covers 64 MiB import limit (371 KB stock file accepted), idempotent
  re-import, imported clip GET/playback endpoint, wrong content type 400,
  malformed FBX 422, cross-origin 403, GET 405. Other endpoints retain 256 KiB
  request limit. Imported clips are in-memory for the server session only;
  binary FBX only, standard Mixamo bone names/hierarchy, rotations + Hips
  translation only, max 4,000 samples. Not started: Phase F1 clothing/MHCLO,
  hair, rigid parts, cloth/secondary dynamics, IK/twist/correctives, V2BM,
  animated GLB, manual editing.

**Documentation reconciliation:** fetched `origin/main`; added missing
`docs/character-studio-modular-parts.md` and
`docs/generated-asset-harvesting.md` unchanged, while preserving local
`docs/character-studio-prototype.md` / `docs/humanoid-rig-standard.md` /
results progress (origin/main copies there lacked local Phase A–E evidence).
No Phase F implementation started; no game renderer changes.

### Phase E checks/timings

- `cargo test -p character-studio --offline`: **5 unit + 17 integration tests**
  pass (includes `phase_e_walking_animation_mapping_loop_and_body_preview`,
  `mixamo_standard_fbx_import_retarget`, `mixamo_fbx_import_http_endpoint`,
  and animation HTTP endpoints in Phase D HTTP test).
- Playwright final suite: **105/105 checks passed**, 0 console/page errors.
  Phase E checks cover metadata, scrub, play advance, speed/loop controls,
  non-loop stop, loop wrap, pause hold, reset bind, display-rate local LBS
  cadence vs rAF with zero per-frame HTTP, local-vs-Rust parity at the same
  pose, mid-animation slider edit with bind refresh, root-motion stride vs
  in-place origin, same-clip four-body previews and data independence, plus
  browser upload/import of stock Mixamo `Walking.fbx`, imported clip local
  playback on human female and tall/slender body, and invalid-FBX rejection.
  Headless SwiftShader ~`30–40 Hz` rAF benchmark (not hardware sign-off); cold
  load ~`1 s`; detail round-trip p95 ~`35 ms`. Local skinning p50/p95
  `1.4/2–3 ms`; parity positions/normals exact, joints/axes/sockets ≤`5e-16`.
  Bind fetch ~`18–31 ms` headless; imported stock clip stride 1.4576 m. Browser
  import metric saved in `browser-verification.json`.
- Rust HTTP test `phase_d_http_rig_endpoints_and_glb_export` validates both new
  local-playback endpoints plus the single-frame playback API:
  `/api/rig/skin-weights` layout/sums/43,723 influences; `/api/rig/playback-bind`
  metadata, 66 rigid matrices, base-positions bit-exact vs direct `evaluate`,
  method/origin checks; `/api/playback/evaluate` binary layout/alignment,
  metadata fields, bit-exact positions/normals at `t=0.25`, root-motion output
  at clip end, unknown clip 404, invalid variant 422, cross-origin 403, GET 405.
- Screenshots in `art/preview/character-studio/`: `anim_in_place_phase.png`,
  `anim_root_motion_phase.png`, `anim_walk_human_female.png`,
  `anim_walk_human_male.png`, `anim_walk_tall_slender.png`,
  `anim_walk_short_stocky.png`, `rig_socket_proxies.png`,
  `anim_imported_mixamo_stock_tall.png`.

## Phase F1 implementation evidence — CC0 long-sleeved blouse/tunic

### Asset, license and derivation

- Source (read-only, untouched): installed MPFB 2.0.18 MakeHuman system asset
  `clothes/female_elegantsuit01` at
  `/home/zach/.config/blender/5.3/extensions/.user/user_default/mpfb/data/clothes/female_elegantsuit01`
  (explicit CC0 release September 2020 header). Source hashes in `part.json`:
  OBJ `3b46cef6…`, MHCLO `8ed657db…`, MHMAT `a0b1708e…`.
- Derived baseline tracked at
  `tools/character-studio/assets/parts/cc0_elegant_blouse/`:
  `cc0_elegant_blouse.obj` (SHA-256 `bbf06f81…`, 1,810 verts, 2,026 UVs,
  1,732 quads / 3,464 tris), `.mhclo` (`78312b9e…`, 1,810 original weighted
  correspondence rows, original per-axis scale refs, conservative derived
  `delete_verts` 3,229), `.mhmat` (`2960bcfb…`), `part.json`, `README.md`.
  Reproduce with `art/lab/character-studio/tools/derive_mpfb_part.py`; copied
  texture PNGs stay local/ignored by Git and missing textures are reported
  explicitly, never silently substituted.
- Derived asset is the upper long-sleeved component only; the source outfit's
  disconnected skirt component is omitted, and mask `delete_verts` is the
  original coverage restricted to raw MH `y >= 1.2` so legs remain visible and
  a conservative safety margin keeps body skin continuous under the blouse hem
  (no mask holes/jagged cutouts below the hem).

### Parser, fit parity, weights and mask

- `tools/character-studio/src/parts.rs` independently parses MHCLO + OBJ +
  supported MHMAT subset with bounds, finite checks, path confinement and
  explicit license agreement validation. Unknown/missing/disagreeing licenses,
  unknown MHCLO keys, bad basemesh, path traversal, mapping count mismatch,
  out-of-range indices, bad weight sums and bad metadata are rejected in tests.
- Offline MPFB 2.0.18 oracle (`tools/mpfb_part_oracle.py` +
  `tools/compare_part_oracle.py`, oracle JSON
  `out/oracle/f1_blouse_oracle.json`, local/ignored):

| Check | Vertices/scope | Max error (m) | RMS error (m) |
|---|---|---:|---:|
| Base body canonical positions | 19,158 | `0.000000598` | `0.000000258` |
| Derived garment fitted positions | 1,810 source → 2,026 render | `0.000000599` | `0.000000276` |
| Garment bounds diff | 3 axes min/max | `0.000000238` | — |

  Fit formula: `sum(weight * morphed canonical position) + canonical offset`
  with per-axis scale sizes from MHCLO `x_scale`/`y_scale`/`z_scale`
  references and canonical conversion `(-dx*x_size, dz*z_size, dy*y_size)`.
- Weight transfer through correspondence: 1,810/1,810 garment vertices
  weighted, 0 unweighted, max 5 influences (min 1), sums
  `0.9999999579..1.0000000419`, nonnegative; no shin/foot/toe influences (only
  limited hem `LeftUpLeg`/`RightUpLeg` influences from nearest-body helper
  weights); nondeforming joints never weighted.
- Mask policy: hide visible body triangle iff all 3 canonical vertices are in
  `delete_verts`; **4,016 / 27,596** visible body triangles (2,006 source
  faces) hidden with mask enabled, derived from 3,229 deleted base verts.
  Mask lower boundary starts above the blouse hem: minimum hidden-triangle
  canonical z is `0.8896 m` vs hem `0.8645 m` (+2.5 cm rest margin; verified
  across human female/dark elf/male/tall/short rest bodies), so body skin
  remains continuous under the hem and no see-through mask holes/jagged
  cutouts appear below it. Body remains 19,158 canonical verts / 27,596 tris
  and topology hash unchanged
  with garment equipped; mask toggle restores all body triangles; overlay and
  diagnostics work with masks disabled. Unequip removes part state and mask.

### Browser and multi-body/pose evaluation

- Rust tests evaluate the fitted garment on human female, dark elf female,
  human male, tall/slender (z `1.316..1.992 m` rest) and short/stocky
  (z `0.617..1.039 m` rest) across rest, shoulder lift, elbow bend, hip flex
  and Walking t=0.25 s: finite 2,026×3 positions/normals, 66 joints, mask
  4,016 each; shoulder lift moves garment up to ~0.396 m from rest. Static
  human female rest bounds `[-0.440196..0.442020, -0.087000..0.191978,
  0.864542..1.366687] m`; Walk pose z `0.797..1.313 m` (hem follows legs).
- Browser F1 controls verified: metadata, equip/texture load, tint
  (`#AABBCC`), wireframe, mask on/off + coverage overlay (`bodyIndexTriangles`
  27,596 ↔ 23,580), shoulder pose deformation, tall/slender refit (z
  `1.243..1.984 m`) keeping part equipped through body preview, dark elf
  female preset (part resets to unequipped on preset then re-equips, skin
  `#566478`, topology unchanged), walk playback local LBS garment skinning
  parity positions/normals max diff `0`, mask 4,016, unequip restores full
  body, save/load round-trips `#CC8844` + mask, GLB download while equipped.
- Viewer basis regression check: browser modular part geometry is converted from
  Rust canonical basis `(x,y,z)` to the same Three.js viewer basis as the body
  `(-x,z,y)` for both static evaluation and local playback; browser checks now
  assert fitted viewer bounds and torso-height sample position (owner-reported
  collapsed-garment bug caught and fixed before sign-off).
- Local playback `/api/rig/playback-bind` includes fitted part rest positions
  (1,810×3 floats after base positions; metadata `parts`); test confirms
  parity with `/api/evaluate` expanded positions (`max_diff=0`).
- Screen captures (local preview links): `f1_blouse_equipped.png`,
  `f1_blouse_mask_overlay.png`, `f1_blouse_shoulder_pose.png`,
  `f1_blouse_tall_slender.png`, `f1_blouse_dark_elf.png`,
  `f1_blouse_walk.png`, `f1_blouse_loaded_saved.png` in
  `art/preview/character-studio/` (owner visual review pending).

### GLB export and Blender roundtrip

- `POST /api/export?format=glb` (and browser Export GLB) with the blouse
  equipped emits 2 meshes: body with masked triangles filtered
  (23,580 tris, 4 materials) and separate skinned garment mesh node
  `Part:cc0_elegant_blouse` (3,464 tris, 2,026 render verts, 1 tinted
  `part_cc0_elegant_blouse` material → 5 materials total), both referencing
  skin 0 with the same 66 joints/inverse binds; 68 nodes incl. 66 joints +
  body + part. GLB extras record license `CC0`, apply mask flag, body
  `masked_body_triangles: 4016`; headers report GLB bytes, body/part
  four-influence error and modular part count.
- Neutral F1 GLB `6,055,768` bytes (`#E8D8C8` tint, embedded diffuse/normal/AO
  PNG textures); test pose `6,055,748` bytes. Rust GLB semantics test (shoulder pose) reconstructs part vertices
  from exported GLB skin max error `5.2e-5 m`; full test-pose export header
  body four-influence error `2.19e-5 m`, part four-influence error
  `2.62e-4 m` (5 authoring influences truncated to strongest 4).
- Blender 5.3.1 headless roundtrip (`export_phase_d_glb.py --part
  cc0_elegant_blouse --prefix f1_` + updated `verify_glb_roundtrip.py`):
  - Neutral: 66 bones, 2 skinned meshes, body 13,047 verts (Blender prunes
    unreferenced masked-body verts; glTF carries 15,063 positions) / 23,580
    polys / 4 materials, part 2,026 verts / 3,464 polys / 1 material, 1 UV
    layer each, weights sums `0.9999999..1.0000001`, max influences 4,
    unweighted 0, nonweighted-bone weights 0; body max error `4.26e-7 m`
    (RMS `1.19e-7`), part max `3.59e-7 m` (RMS `1.57e-7`), part z
    `0.8645..1.3667 m`.
  - Test pose (shoulder/elbow/hip/knee/head): body max error `1.59e-6 m`
    (RMS `2.99e-7`), part max `2.62e-4 m` (RMS `9.79e-6`), part z
    `0.8629..1.5302 m`. Part error reflects strongest-4 truncation; script
    `--part-tolerance 5e-4 m` vs body `1e-4 m`.
  - Legacy Phase D body-only roundtrip still passes (`4.77e-7 m` neutral).

### Phase F1 checkpoint review (owner, 2026-12-18)

Owner reviewed the owner-supplied video and GitHub implementation at `79110ca`
and **accepted F1 as a working engineering prototype**. The
`checkpoint-phase-f1-modular-blouse` tag is preserved. The prefab CC0 blouse is
explicitly **not the production shirt**; no further effort is to be spent on its
visual polish. Owner-observed **neckline and shoulder clipping** in the video is
recorded here as the first **future F3 regression case** (alongside the already
fixed viewer-basis collapse and mask-hem hole regressions); future F3 work must
capture before/after front/side/back shots on human female, dark elf, tall and
short bodies across shoulder lift, elbow bend, crouch and walk.

### Phase F1 checks/limitations

- At initial F1 checkpoint: **5 unit + 20 integration tests** passed; F1 tests
  covered asset load/schema/counts/fit bounds/weights/masks/multi-body poses/
  GLB semantics/state validation, invalid-asset rejection and F1 HTTP
  `/api/parts` + textures + bind payload + evaluate + GLB export/tint.
- Initial F1 Playwright suite: **117/117 checks passed** (later expanded to
  **129/129** with post-F1 prerequisites + H2/Gemini hair pilot checks below), 0
  console/page errors; results in
  `art/lab/character-studio/browser-verification.json`.
- Honest limitations / review items: skinned garment only (no cloth collision,
  secondary motion or garment-to-garment clipping checks); skirt omitted from
  derived outfit and mask restricted to blouse coverage; local textures are
  ignored by Git and missing ones are reported; 5 authoring influences vs 4
  GLB influences gives `2.62e-4 m` posed part vertex error; owner visual review
  of sleeve/hem/knee clearance across poses and body shapes is still required.
  No F2–F6 work (hair, rigid equipment, secondary chains/cloth) or game
  renderer changes were made.

## Post-F1 review prerequisites (implemented 2026-12-18)

Owner accepted F1 as a working engineering prototype (preserving
`checkpoint-phase-f1-modular-blouse`) and requested five foundational fixes
before expanding the asset library. All are implemented and regression tested:

1. **Persistent Mixamo imports:** `src/api.rs`/`src/animation.rs` now write each
   uploaded/retargeted clip atomically as gzip JSON (`<animation_id>.json.gz`)
   to `art/lab/character-studio/out/imported_animations/` by default
   (`--animation-dir` / `CHARACTER_STUDIO_ANIMATION_DIR` override) and reload it
   on `AppState` start with `validate_clip`. Source FBXs are never copied or
   modified. Invalid/corrupt/escaping persisted files are skipped with explicit
   `animation_store_warnings`; source hash/rig/frame validation applies on load.
   HTTP test proves upload persists, a fresh `AppState` load recovers the clip
   with no FBX and skips a corrupt file with a warning. Browser status/mapping
   text reports local persistence.
2. **Textured GLB materials:** `src/glb.rs` embeds PNG/JPEG images/textures/
   samplers for diffuse/baseColor, normal and AO maps; `baseColorFactor` =
   effective sRGB tint (absolute `#RRGGBB` + HSV `hue_shift`/`saturation`/
   `brightness`, converted to linear) with alpha = material opacity; `alphaMode`
   switches to `BLEND` below 0.999 opacity; normal/AO strengths are parsed from
   MHMAT (`normalmapIntensity`/`aomapIntensity`) and exported in
   `normalTexture.scale` / `occlusionTexture.strength`; `doubleSided` preserved.
   Rust tests verify embedded texture bytes equal source PNGs, accessor/material
   references and opacity/double-sided/HSV factors on a temporary modified asset.
   Blender 5.3 headless import verifier checks the reused GLB material node
   graph (Principled BSDF, Mix multiply tint factor, Normal Map, Separate Color/
   occlusion group, image nodes 2048², Alpha Math node opacity, backface/alpha
   mode) for textured blouse, opacity-0.65 test and hair; rendered
   `out/glb/f1_material_preview.png` and `hair_material_preview.png` from the
   imported GLBs (local evidence). F1 neutral/test-pose GLBs are now 6,055,768 /
   6,055,748 bytes with embedded textures and still pass Blender geometry
   roundtrip (`4.26e-7 m` body / `3.59e-7 m` part neutral; `1.59e-6` / `2.62e-4`
   test pose) and legacy body-only roundtrip.
3. **Canonical topology fingerprints:** `part.json` requires matching
   `asset_pack` and 64-hex `topology_sha256`; `PartLibrary::load_one_part`
   rejects missing/mismatched fingerprints before fitting. The blouse
   derivation script now computes the hash from `base.obj` and writes them;
   both modular parts carry the canonical `276d1527…` fingerprint and
   `hm08-mpfb2.0.18-8e761e6624b8` pack id. Invalid-asset tests cover missing/
   wrong fingerprints.
4. **Slots, status, multi-part masks:** validated allowlist of equipment slots
   (`head/hair/torso/arms/hands/waist/legs/feet/back/accessory`), duplicate/
   unknown slots rejected, and two visible parts sharing a slot are rejected
   with `equipment slot conflict`. Required `commercial_status`
   (`commercial_approved` or `experimental`); `license: LOCAL-EVALUATION-ONLY`
   is allowed only with `experimental` (rejected as commercial approval).
   `BodyMaskEvaluation` now returns the union of masked triangles and source
   faces (`masked_source_faces` + count) across visible masked parts; test with
   two parts having disjoint masks confirms union counts exceed each part and
   match exact set union. Diagnostics label the union explicitly.
5. **Path confinement + optional assets:** canonical path resolution rejects
   symlink escapes/absolute/traversal/bad extensions for all part files,
   textures and sidecars; unsafe texture/sidecar references fail the part.
   Well-formed missing optional textures or weight sidecars are explicit
   warnings/notes, never silent substitution. `PartLibrary::load_optional`
   (used by `AssetPack`) skips malformed optional part directories with
   warnings while strict `PartLibrary::load` stays hard-fail for validation
   tests; browser UI shows commercial status, slots, rigid/weight binding,
   status counts and library warnings.

## Generated-asset harvesting experiment (2026-12-18)

### H2 — one donor hairstyle pilot (experimental, local evaluation only)

Experiment under `art/lab/generated-asset-harvesting/hair_pilot/` using the
existing local generation pipeline (no new paid dependencies, no production
changes):

- **Plates:** ComfyUI Qwen-Image 2.1 base + Qwen3-VL 8B (`qwen_turbo` graph,
  768×768, 8 steps, cfg 1.0, turbo LoRA) generated front/back/right bust views
  of a short chin-length layered platinum bob (seeds 424251/424252/424253;
  front text-only, back ref front, right refs front+back). `key_views.py`
  flood-fills the flat slate-blue backdrop to alpha; right profile mirrored
  into left conditioning slot (documented same assumption as mannequin pilot).
- **Donor reconstruction:** local Pixal3D standalone multi-view pipeline
  (TRELLIS 2 shape/texture + DINOv3 NAF conditioning, 2048 texture, 80k face
  target, 1024 target resolution, 512 remesh, seed 56, fov 20) ran in 156.3 s,
  producing a 57,789-vertex / 79,986-triangle textured head/shoulder donor
  (`donor/pixal3d_hair_donor.glb`, local/ignored; SHA-256
  `f469e147…`). ComfyUI needed restart after an OOM during first attempt; the
  second run completed without code changes to ComfyUI.
- **Extraction/fitting:** `extract_hair.py` (Blender + PIL/numpy) sampled donor
  texture per face, classified 39,953 platinum-neutral hair faces, kept
  components ≥24 faces (39,474 + 190 + 154 + 46 + 37 faces), decimated to
  **9,000 triangles / 11,007 vertices** preserving UVs, neutralized hair texture
  to pale strand-detail grayscale (hair UV pixels dilated 3 px; all non-hair
  atlas pixels neutral gray — no donor face/skin pixels remain). Aligned hair
  bbox width 0.205 m, top z 1.630 m, depth centre −0.050 m; every vertex mapped
  by MHCLO direct correspondence to nearest canonical hm08 head vertex (4,001
  candidates z ≥ 1.40) with stored canonical offsets, head scale refs
  (x refs 12038/5439, y-up 818/881, z-depth 962/297), and `rigid_joint:
  mixamorig:Head`. Resulting canonical rest bounds x ±0.1025, y
  −0.0769..0.1769, z 1.3699..1.6300 m. Part: `harvested_platinum_bob`, 11,007
  verts / 9,000 tris / 27,000 render verts, `category: hair`, `slots: ["hair"]`,
  `commercial_status: experimental`, `license: LOCAL-EVALUATION-ONLY`,
  double-sided MHMAT, no body mask.
- **Colour:** state supports independent absolute sRGB `tint` plus HSV
  `hue_shift`/`saturation`/`brightness`; browser sweep verifies black (`#151311`),
  brown (`#5A3A22`), red (`#8E3B24`), blonde (`#D9C48A`), silver (`#C8CDD2`)
  and white (`#F2F0EA`) material updates and HSV slider effect (`#D9C48A` +
  hue 90/sat 1.2/bright 0.8 → effective `#62AE74`). Skin/eyes remain
  independent.
- **Compatibility/verification:** human female and dark elf female (pointed
  ears, skin `#566478`) browser screenshots `hair_pilot_human_female.png`,
  `hair_pilot_blonde.png`, `hair_pilot_dark_elf.png`; canonical topology hash
  unchanged; 0 body-mask changes; head-turn pose moves rigid hair 0.143 m with
  preserved pairwise distances; walk playback local hair skinning parity vs
  Rust positions/normals max diff `0`; save/load roundtrip; GLB export has
  separate Head-bound hair mesh + embedded diffuse texture + tint material.
  Blender 5.3 hair GLB roundtrip: neutral body `4.77e-7 m`, hair `3.0e-8 m`;
  test pose body `2.19e-5 m`, hair `2.45e-7 m`; hair material preview rendered
  from imported GLB (`out/glb/hair_material_preview.png`). Rust hair test
  `phase_f2_hair_pilot_fit_rigid_bind_colour_and_human_dark_elf` covers
  metadata/fingerprint/rigid binding/human+dark elf/head turn/walk/GLB
  texture/tint.
- **Limitations:** experimental local-evaluation-only donor rights
  (Qwen/Pixal3D provenance recorded in `donor/recipe.json`; not commercial
  approval); open thin hair shell with decimated jagged strand tips; no scalp
  cap, no secondary motion/collision/cloth (F4 deferred by owner); bbox+nearest
  head fit may need bounded corrections for extreme shapes; local texture PNG
  ignored by Git with explicit missing warning if absent.

### H2b — Gemini four-view image-to-3D-to-hair pilot (experimental, flaw isolation)

Owner downloaded four Gemini-generated webp plates directly to `~/Downloads`
(originals read-only): front `4c0b4ad3…`, back `58a72439…`, actual right
profile `2b0c1716…`, actual left profile `90b85e17…` (864×1152 each; SHA-256
prefixes `9a559dba`/`224d8667`/`a6de8369`/`200e7e38` in
`art/lab/generated-asset-harvesting/gemini_bob_pilot/donor/views_manifest.json`).
Pipeline scripts and reports live under
`art/lab/generated-asset-harvesting/gemini_bob_pilot/`; derived donor GLB and
overlay PNGs are local/ignored.

- **Input plates / reconstruction:** real left and right profiles were
  supplied (no mirrored slot, unlike the earlier Qwen pilot), keyed cleanly
  from the slate-blue backdrop. Local Pixal3D multi-view produced a
  57,124-vert / 79,988-tri donor (2048² basecolor, 183.1 s, GLB SHA-256
  `aef75dea…`). Hair silhouette/fringe/ear opening/bob length are coherent;
  donor face texture/geometry smearing around eyes/nose/lips and shoulder skin
  seams are reconstruction-stage flaws isolated to non-hair regions and
  excluded from the hair shell.
- **Extraction classifier flaw:** default F1 thresholds (`value>=0.33`,
  `saturation<=0.22`, `warmth r-b<=0.10`) classified only 24,752 faces (24,645
  kept) and missed warm-shaded lower bob/side strands (overlays under
  `diagnostics/classification/`). Gemini-tuned thresholds (`min_value=0.28`,
  `max_saturation=0.28`, `max_warmth=0.19`) classified **35,960** faces
  (**35,891** kept, components 35,860/31/17/12/7 plus dropped <24-face wisps)
  with clean lower/back coverage and no skin false positives
  (`diagnostics/classification_final/`). Flaw = classifier threshold
  generalization, not missing donor geometry.
- **Topology flaw:** donor UV-split vertices fragmented the extracted shell
  when unwelded (721 components / 56.8% boundary edges, mirroring the earlier
  pilot's 771 / 57.5%). `extract_hair.py` now position-welds before decimation
  (29,354 -> 18,558 welded verts) and deduplicates OBJ UV values:
  **5,046 verts / 9,000 tris / 10,508 render verts**, measured 2 connected
  components, 1,368 boundary edges (9.65%), 1 non-manifold edge, 0 degenerate
  triangles. Flaw = extraction preparation, fixed.
- **Fit/binding/runtime:** MHCLO direct correspondence to nearest canonical
  hm08 head vertex (4,001 candidates z ≥ 1.40) + canonical scale refs, rigid
  `mixamorig:Head` single influence weight 1.0; canonical rest bounds x
  ±0.1025, y −0.0545..0.1545, z 1.4055..1.6300 m. Approximate nearest
  head-vertex-normal clearance diagnostic: human female mean 0.0200 m, signed
  min −7.86 mm, 3.59% slightly negative, 0.25% below −5 mm; dark elf female
  signed min −13.6 mm, 4.82% negative, 0.81% below −5 mm (pointed-ear region,
  x max 0.1086 m). Residual minor penetration, small parting/forehead holes
  and jagged decimated tips are isolated to fit-clearance/decimation, not
  donor identity. Canonical body geometry/topology unchanged; no body mask.
- **Part/verification:** `tools/character-studio/assets/parts/harvested_gemini_bob`
  (`experimental`, `LOCAL-EVALUATION-ONLY`, `slots: ["hair"]`, double-sided,
  neutral pale strand-detail diffuse texture local/ignored with explicit
  missing diagnostic). Browser checks human female + dark elf screenshots
  `hair_gemini_human.png` / `hair_gemini_dark_elf.png`; GLB export/Blender
  roundtrip neutral hair `2.3e-8 m` / test pose `2.43e-7 m` (body
  `4.77e-7 m` / `2.19e-5 m`), embedded diffuse texture verified, material
  preview `out/glb/gemini_hair_material_preview.png`. Rust test
  `phase_h2_gemini_bob_pilot_fit_rigid_colour_and_human_dark_elf` covers
  metadata/fingerprint/welded counts/rigid binding/human+dark elf/head-turn/
  walk. Flaw-isolation report:
  `art/lab/generated-asset-harvesting/gemini_bob_pilot/diagnostics/flaw_isolation.md`.

### H0 — owner peasant model inspection / garment extractability

Inspected owner's local peasant donor and candidates with
`art/lab/generated-asset-harvesting/peasant_assessment/inspect_peasant.py`
(read-only Blender):
`test/Meshy_AI_peasant_biped_rig_20261212_animate.glb` (46,699,012 bytes,
SHA-256 `902b5679…`) is one mesh/material: 8,329 verts / 10,000 tris, one UV
layer, one 4096² base-colour atlas pair + 2048² map, 24 skin groups, four
actions; after 0.5 mm weld = 5,000 verts / 10,000 tris / **one connected
shell** with no separate garment objects, materials or hidden layers.
Hunyuan/Trellis/deskirt local candidates are likewise single fused
shells/materials (Hunyuan untextured/unwelded; Trellis/deskirt ~700k tris one
material). Verdict: **direct reusable garment extraction rejected** — one
fused atlas shell cannot recover independent tunic sleeves/apron/boots/lantern
or occluded under-layers without major manual reconstruction. Full report:
`art/lab/generated-asset-harvesting/peasant_assessment/peasant_assessment.md`.

### Phase F1/F2-pilot checks (latest)

- `cargo test -p character-studio --offline`: **5 unit + 24 integration tests**
  pass (new: persistent animation reload/corrupt-skip, topology/slots/status/
  path/optional tests, multi-part mask union/rigid/GLB texture-tint-opacity
  tests, H2 hair fit/colour/human-dark-elf/GLB test, H2b Gemini four-view
  welded hair fit/rigid/human-dark-elf/head-turn/walk test).
- Playwright final suite: **129/129 checks pass**, 0 console/page errors;
  results in `art/lab/character-studio/browser-verification.json`.
- Blender 5.3 roundtrips: F1 textured body+blouse neutral/test pose, hair
  neutral/test pose, legacy body-only; opacity/double-sided test GLB imported
  with Principled Alpha Math multiply 0.65 and BLENDED mode; material preview
  renders saved locally.
- Owner review checkpoint: F1 accepted as engineering prototype; H2 hair pilot,
  H2b Gemini four-view hair pilot and H0 peasant assessment are at the next
  review checkpoint. Secondary hair
  motion/cloth simulation (F4/F5) explicitly not started; canonical skeleton
  and anatomical geometry unchanged.

## Owner Phase D review items

1. Enable Rig Inspection and inspect bind skeleton overlay, names, axes,
   hierarchy selection, opacity, local rotation sliders.
2. Run all FK presets (shoulder/elbow/wrist/finger/thumb/hip/knee/ankle/toe/
   crouch/head) in front/side/3/4 and report clipping/collapse/axis issues.
3. Check weight heatmap on weighted and unweighted joints; refit while posed
   on tall/male/dark-elf-male; check reset-to-bind zero drift.
4. Save/load rigged JSON, reject bad rig JSON, export GLB neutral + test pose
   and inspect in Blender.
5. Confirm Phase D gate before modular part library expansion / fitted garments
   / hair / IK controls / Phase E clips.


## Owner Phase E1–E3 review items

1. Open **Animation (Phase E)**, press Play/Pause, scrub timeline, test Loop
   off/on, speed slider, Reset bind.
2. Compare **Walking — root motion** (forward travel ~1.46 m/cycle) vs **Walking —
   in place** (origin fixed, vertical bob ~4.7 cm); confirm loop restart in
   root-motion is acceptable for preview or whether camera follow is preferred.
3. Use body preview buttons (Human female, Human male, Tall/slender, Short/
   stocky) while playing/paused; inspect foot contact/float/penetration (tall
   float up to 4.6 cm, short penetration up to 2.7 cm), limb alignment, hands/
   fingers and clipping in front/side/3/4.
4. Review corrected deformation diagnostics + equipment socket proxies.
5. Decide whether to proceed to MHCLO modular clothing and/or foot-ground
   correction before E4–E7 animation expansion and animated GLB export.
6. In **Animation (Phase E)**, click **Import Mixamo FBX…** and upload a
   standard Mixamo binary FBX such as `Walking.fbx`; confirm it appears as
   `(imported)`, plays on the current body and after switching body previews,
   and inspect the auto scale/stride in the mapping note. Optional exact
   matrix file not required: owner-rigged character exported **Without Skin**
   (FBX Binary, 30 FPS, Keyframe Reduction None, In Place unchecked) would
   duplicate the stock no-skin + owner with-skin coverage already tested.


## Owner Phase F1 review items

1. Launch the server, open **Modular parts (Phase F1)**, equip the CC0
   long-sleeved blouse/tunic; check real fitted geometry/texture on human
   female, then try tint, wireframe, mask on/off, mask coverage overlay and
   diagnostics.
2. Preview shoulder lift, elbow bend, hip flex/crouch and Walking playback in
   front/side/3/4; check sleeve/elbow/shoulder/hem clipping and note whether
   the skinned-only fit is acceptable before any later cloth/secondary work.
3. Switch body previews (tall/slender, short/stocky), dark elf female preset
   and human male; confirm part refits sensibly, canonical body topology/
   helpers stay preserved, and unequip restores the full body.
4. Save JSON and reload; export GLB with the blouse equipped and inspect in
   Blender (separate garment mesh + masked body sharing one 66-joint skeleton,
   tinted material, weights max 4, UVs).
5. Report any visual defects before F2–F6 (hair, rigid equipment, cloth/
   secondary dynamics) or IK/twist/corrective work begins.


## Animated GLB baseline evidence (2026-12-19)

Implemented `export_glb_with_animations` in `tools/character-studio/src/glb.rs`,
API query support `POST /api/export?format=glb&animation=<id>&variant=both|root_motion|in_place`,
and the Animation panel **Export animated GLB** control. Both variants are
exported as separate named glTF animations with exact source frame timestamps
(30 keys @ 30 fps, 0.966667 s), normalized sign-continuous quaternion channels,
root translation (root-motion stride or explicit zero in-place), Hips
translation, TRS joint nodes, rest base pose, embedded materials/textures, body
mask and separate skinned parts sharing the 66-joint skeleton.

- Rust: new `phase_e_animated_glb_export_variants_materials_and_parts` test
  verifies GLB JSON/channels/accessors/TRS/rest transforms/quaternions/stride,
  materials/images/parts, static regression and HTTP paths. Full crate tests:
  **25 integration + 5 unit pass**; clippy/fmt clean.
- Blender 5.3: `art/lab/character-studio/tools/export_animated_glb_fixtures.py`
  exported `human_female_blouse` and `dark_elf_equipped` (blouse + experimental
  hair) fixtures; `verify_animated_glb.py` imported and played both named
  actions at frames 0/7/15/22/29. Results:
  - 66 bones, two actions named `mixamo_walking__root_motion` and
    `mixamo_walking__in_place`, frame range 0..29 @ 30 fps.
  - Body 13,047 vertices / 23,580 triangles (4,016 masked); max pose error vs
    Rust reference **0.000260 m** (strongest-4 weight truncation).
  - `cc0_elegant_blouse`: 2,026 verts / 3,464 tris, 3 textures, max error
    **0.000091 m**; `harvested_platinum_bob`: 27,000 verts / 9,000 tris, 1
    texture, max error **0.0000008 m**.
  - Root-motion Blender root travel **1.463705 m**; in-place **0.0 m**.
  - Evidence: `art/lab/character-studio/out/animated_glb/animated_glb_verification.json`
    (local/ignored).
- Browser: Playwright suite includes animated GLB download semantics check;
  **130/130 pass**.
- Scope note: known body foot-contact float/penetration from E2–E3 remains
  unchanged (later contact/IK milestone). No production files changed.


## Initial Animation Studio layered experiment (2026-12-19)

Implemented reusable `crates/pose-compose` library and dedicated `/animation-studio`
workspace with local browser playback (no per-frame HTTP):

- **Compositor semantics:** joint-indexed clips, per-joint masks, priority with
  deterministic tie-break (`priority`, `order`, id), override + additive,
  smooth blend in/out, interruption-group fade, pure timeline evaluation,
  full-body override suspending locomotion phase and resuming without reset,
  claim-aware constraint hooks; 8 unit tests.
- **Character Studio integration:** original manual clips
  (`assets/animations/manual_studio_clips_v1.json`), demo scenario
  (`studio_demo_walk_gesture_shield_v1.json`), `GET /api/studio/demo`,
  `POST /api/studio/evaluate`, shared JS `web/pose_compose.js`, dedicated
  `/animation-studio` page with locomotion, actions, masks/priorities, timeline,
  bone inspection, equipment/shield proxy, disabled attention placeholder and
  separate stage timing table. New integration test adds world-foot, root-motion,
  determinism, full-body, tall-body, timing and HTTP coverage.
- **First experiment:** `walk_gesture_shield_v1`: Walking (in-place/root-motion)
  + right-arm manual reach gesture at priority 20 (start 0.15, blend 0.25/0.25)
  + left-arm manual shield raise/hold/lower at priority 40 (start 0.85,
  interrupt group `upper_body`, 0.20 s fade, blend 0.25/0.30), procedural shield
  disc on `socket_shield.L`; optional CC0 blouse and experimental hair parts
  follow composed pose.
- **Verification (`animation_studio_verify.js`, 30/30):**
  - Rust/JS parity at t=0/0.25/0.62/0.98/1.8/2.85/3.9/4.62: max quaternion
    angular diff `5.16e-8 rad`, translation `0`, joint heads `5.96e-8 m`,
    socket `4.44e-16 m`, skinned body positions `0`, blouse render positions `0`,
    claims/active layers/conflicts equal.
  - Custom config parity: additive mode, equal-priority tie (gesture order 5
    beats shield order 2 on Spine2), full-body suspend (locomotion held at 1.0
    through t=1.25, resumed at 1.5 by t=2.0).
  - World-space feet: full composite vs solo locomotion at t=.62/.98/1.8/2.85
    (in-place) and t=.5/.62/.98 (root-motion): max joint head diff `0`, max
    lower-body skinned vertex diff `0` across 6,096 vertices; root-motion root
    moves `0.7303 m` at t=.5. Same zero drift on dark-elf, tall/slender,
    short/stocky.
  - Determinism: forward/backward scrub exact; loop wrap at 4.62/8.62 differs
    ≤`2.05e-15` quaternion component and 0 positions; replay exact; pause holds
    time; UI scrub identical; replaying identical trigger event at t=0.3
    identical.
  - Demo: gesture active at t=.62 (RightArm claim, blouse moves 0.7368 m);
    t=.98 gesture envelope .28175 + shield .52998, Spine1/Spine2 conflicts
    resolved to shield while RightArm remains gesture; guard hold moves
    `socket_shield.L` 0.3529 m and proxy viewer error 0; blouse differs
    `0.7540 m` between gesture and hold; lower socket z 1.236 < hold 1.293;
    t=3.5 no active actions and locomotion 3.5 s.
  - Instrumentation: browser per-frame stage stats separate sampling /
    composition / FK / skinning / sockets / total; sample headless p50 total
    ~1.9–3.4 ms with skinning ~1.7–3.1 ms dominant, other stages sub-ms. Rust
    `/api/studio/evaluate` reports separate timings (sample run: sampling
    .003 ms, composition 0 ms, fit .10 ms, FK .018 ms, skinning 2.54 ms incl.
    parts, sockets .005 ms, total 6.4 ms incl. JSON/geometry). Headless
    SwiftShader numbers are not hardware FPS or runtime budget evidence.
  - Existing Character Studio browser suite re-run: **130/130 pass** including
    animated GLB download. Crate: **5 unit + 26 integration tests**;
    `pose-compose` 8 unit tests.
- **Visual evidence:** local `out/review/animation_studio_*.png` and preview
  copies `art/preview/character-studio/animation_studio_{gesture,interrupt,shield_hold,shield_lower,dark_elf_shield}.png`;
  results in `animation-studio-verification.json`.
- **Stop/limitations:** owner visual review pending; no active attention/IK
  solver, directional locomotion library/backflip/hand/face preview, manual
  keyframe editor/contact correction, layered GLB export, interactive input
  preview or combat gait comparison yet. Walking foot-contact defect remains.
  No new artwork, production game or canonical skeleton/topology change.


## Attention/focus + hand-relative contact IK evidence (2026-12-19)

- **Library/API/UI:** added aim/deadzone/cone/per-axis limits, world-axis to
  rest-local delta conversion, rotation-between and two-bone IK reach/pole
  helpers to `crates/pose-compose` (10 unit tests). `studio.rs` implements
  `upper_body`/`head_neck` attention, unavailable `eyes_only` (no eye bones),
  deterministic auto-orbit + reaction delay, claim skipping + `allow_constraints`,
  right-hand Head-relative contact IK with reach clamping/blocked-chain
  reporting, and separate `constraints_ms`. `/api/studio/demo` exposes
  `attention`/`ik_contact`; `/api/studio/evaluate` accepts overrides and returns
  `attention`, `ik_contact`, timings; playback-bind exposes
  `bind_local_rotation_xyzw`. Workspace section 6 adds target fields/presets,
  draggable orange gizmo, orbit/delay/limits controls and IK controls/status;
  performance table adds `constraints`.
- **Verification (`animation_studio_verify.js`, 44/44):**
  - Rust/JS parity across demo times and attention/IK configs: max quaternion
    angle `5.2e-8 rad`, joint head `5.8e-8 m`, body/blouse positions `0`,
    attention/IK metadata equal (flags, applied/skipped lists, notes, target/
    wrist errors).
  - Default attention: target `[0.45,0.55,1.62]`, yaw -41.95°, pitch 17.78°,
    applied Spine1/Spine2/Neck/Head; gizmo viewer pos `[-0.45,1.62,0.55]`.
  - Gesture at t=.62 claims all 4 attention joints + 3 right-arm IK bones:
    attention/IK applied 0, IK pose diff 0. Shield at t=1.8: attention applied
    Neck+Head / skipped Spine1+Spine2; IK applied RightArm+RightForeArm,
    target error `6.87e-16 m`, wrist-target diff `6.87e-16 m`, reachable, feet
    drift 0 across 6,096 lower-body vertices.
  - Moving target/reaction delay: 0.2 s delay shifts target 0.0939 m; t=.62 vs
    4.62 loop target diff 0; parity `attOk/ikOk` true.
  - Limits/edge: straight-ahead dead zone and coincident target both neutral;
    behind raw 167.3° clamps to yaw -70° / pitch 4.61° with cone+limit flags;
    eyes-only honest unavailable; head_neck applies Neck+Head; world far target
    clamps with 2.02 m miss; allow_constraints permits both constraints with
    Rust parity; camera view switch leaves target/gizmo/pose unchanged.
  - Stage profiling includes constraints: local headless p50 constraints ~0.3
    ms, skinning ~1.8 ms, total ~2.4 ms; Rust endpoint reports constraints_ms
    separately.
- **Artifacts:** `out/review/animation_studio_attention_target.png`,
  `animation_studio_shield_attention_ik.png` (+ previous phase shots) and
  `art/preview/character-studio/` copies; `animation-studio-verification.json`.
- **Scope stop:** owner visual review pending; no shield-aim IK separation,
  manual keyframes/FK-IK editor, contact correction, combat overrides/full-body
  visual demo, interactive preview, layered export or V2BM. No new artwork,
  production game or canonical skeleton/topology change.


## Directional locomotion + independent gaze/shield/hand targets evidence (2026-12-19)

- **Derived validation cycles:** reproducible script
  `tools/derive_directional_locomotion.py` derives 8 phase-aligned cycles from
  existing tracked Mixamo Walking (`directional_locomotion_derived_v1.json.gz`:
  8×30 frames, 0.966667 s cycle, 1.46370554 m stride, status
  `derived_placeholder_validation`, source SHA-256 recorded; no source clip or
  rig modification). Front/side cycles use hip yaw + spine counter-rotation;
  back hemisphere uses reversed phase-aligned cycles. These are placeholders,
  not finished combat animation.
- **Shared directional evaluator:** `pose-compose` + JS mirror add actor-local
  velocity `(vx, vy)` → direction `atan2(vx,vy)`, integrated distance/stride
  phase with Simpson integration across velocity keys, 4/8 slot smoothstep
  weights with 360° wrap, shared-phase sampling, idle speed blend, family
  overrides and per-slot overrides. Unit tests 13 (3 new). Character Studio has
  4 containment families × 2 modes with procedural validation holds and
  shield/staff/dual-dagger proxies; claims priority 10; higher-priority actions
  override.
- **Controls/API:** circular direction dial (pointer + keyboard), direction
  number and speed m/s controls, family/mode selectors, velocity/weights/phase
  readouts; independent shield-hand target (left-arm 2-bone IK, draggable teal
  world gizmo or head-relative offset) plus deterministic attention lookback
  smoothing; `/api/studio/demo` and `/api/studio/evaluate` expose
  `directional`, `locomotion_families/templates`, `shield_target`,
  `shield_target_override`, smoothing metadata; local JS parity + zero
  per-frame HTTP.
- **Verification (`animation_studio_verify.js`, 72/72):** parity max
  `5.2e-8 rad` / `6.0e-8 m` head; 4-cardinal vs 8-slot agree `<1e-6 rad`;
  359°↔1° seam pose diff `0.00310 rad`, phase diff 0; speed-key phase step
  `0.00218569` vs expected `0.00218623`; 180°/s turn max step `0.1844 rad`
  (0.0125 s samples); forward contact coverage 1.0 with mean stance slide
  `0.00263 m/sample` (all 8 headings coverage 1.0, slide 0.0059–0.0066).
  Families civilian/shielded/two_handed/dual_wielding claims + proxies +
  action-override parity pass. Diagonal movement with attention 4 bones, right
  IK error `3.0e-16 m`, shield target error `5.6e-16 m`, gizmo
  `[0.4,1.16,0.34]`; claim independence and family `allow_constraints` pass.
  Smoothing lag `0.0641 m`, loop target/pose diff `0`/`3.6e-16`, no seam jump;
  local evaluation p50 `4.9 ms` / p95 `6.6 ms` headless SwiftShader.
- **Rust/tooling:** 5 unit + 29 integration tests, `pose-compose` 13 unit;
  workspace tests, clippy `-D warnings`, fmt and `grey_hall` zone check pass.
  Visual artifacts: `animation_studio_directional_diagonal.png`,
  `animation_studio_independent_shield_target.png` (out/review + preview).
- **Gate stop:** owner visual review pending. Derived placeholders have no
  contact correction; no finished combat gait, manual keyframes, interactive
  preview, layered export or V2BM. No new artwork/production/skeleton change.


## Manual animation authoring, equipment orientation & contact correction evidence (2026-12-19)

- **Authored clip & UI:** tracked original `authored_sword_attack_v1.json`
  (6 keyframes, 30 fps, 1.0 s, ready/windup peak/strike/follow-through/
  recovery/ready end, labels + interpolation, IK targets, equipment grips/
  facing, manual foot-contact markers). Sections 7/8 add frame step/scrub,
  keyframe insert/duplicate/delete, interpolation modes, FK Euler editing,
  region buttons + viewport joint picking, target fields + wrist/shield gizmos,
  undo/redo, equipment grip/shield-facing controls, contact markers and
  save/reload to a separate authored store (`/api/studio/authored-clips`).
- **Equipment/contact:** procedural sword/shield proxies follow grip transforms;
  wrist orientation and shield facing (socket Z) are bounded world deltas with
  separate positional/rotational errors and claim-aware skipping. Contact
  correction applies Hips vertical grounding (root untouched, gait phase
  unchanged) plus optional claim-aware leg IK anchor locking.
- **Verification (`animation_studio_verify.js`, 92/92):** authored attack
  right hand pos error `5.8e-16 m` / rotation `1.7e-6°`; shield pos
  `8.5e-16 m` / rotation `8.5e-7°`; Rust/JS authored/contact/equipment parity
  all true (head diff `5.8e-8 m`, max pose diff `0` at strike). FK edit/undo/
  redo exact; step vs linear in-between diff `0.240`; wrist 5° clamp gives
  positional error `2.9e-16 m` vs rotational `154.27°`; global unclamped
  orientation/facing `<1e-15 m` / `0°` with Rust parity. Contact anchors reduce
  planted-slide mean `25.0 mm → ~0`; directional contact correction reduces
  mean ground error `0.0320 m → ~0` across human/dark-elf/tall/short with
  root/phase/upper-body/claims identical. Save/reload persists edits; source
  animation library remains `mixamo_walking` only (`imported_count=0`);
  deleting store override restores tracked original. Local profile p50/p95
  total `3.3/5.5 ms` (contact corr. `0/1.0 ms`, equipment `0/0.1 ms`).
- **Tests/tooling:** new Rust integration test `animation_studio_manual_authoring_equipment_contact_and_http`;
  `pose-compose` 14 unit (interpolation modes), character-studio 5 unit + 30
  integration; workspace tests, clippy `-D warnings`, fmt and grey_hall zone
  check pass. Visual artifacts: `animation_studio_authored_{windup,strike,recovery}.png`,
  `animation_studio_authoring_panel.png` (out/review + preview copies),
  `animation-studio-verification.json`.
- **Gate stop:** owner visual review pending. CA1 retiming markers, event
  tracks, collision shapes/sweeps, combat gait library, interactive preview/
  export and V2BM remain future work. No artistic asset generation, canonical
  rig/topology change or production game/renderer/network change.


## CA1 combat authoring & manual-authoring usability evidence (2026-12-19)

- **CA1 section 9:** tracked `attack_definition_sword_slash_ca1_v1.json` over
  immutable `authored_sword_attack_v1`; independent windup/strike/(recovery)
  durations, arbitrary retiming markers, source/retimed seconds+frames,
  per-segment playback speed, active/cancel/recovery windows, one-shot
  impact/sound events, deterministic preview (priority 65), play/pause/frame
  step/cancel, one-shot forward-only event log, versioned separate attack store
  (`/api/studio/attack-definitions`, delete) with save/reload/reset.
  Documented `0.7+0.4=1.1 s → 0.7+0.3=1.0 s` retime verified (`0.75×→1.0×`);
  windows/events remap through same map (`sound_whoosh` 0.8333→0.8 s,
  impact 1.0333→0.95 s); source keyframes identical before/after; bad maps
  rejected. CA2 collision shapes (blade capsule, torso hurtbox, shield box) and
  sweep settings are data-interface only (`interface_only_ca1`,
  `solver_evaluated=false`, `collision_evaluation_implemented=false`); no hit
  detection, damage or GAS.
- **Manual-authoring usability:** shoulder/elbow/wrist FK buttons and viewport
  joint picking; solid interactive DRAG vs dashed INFO gizmo labels; gold
  authored-key vs dashed interpolated-sample frame strip and summary (6 keys at
  0/8/14/18/24/30, 25 interpolated samples, 31 frames; 6 keyframe-select
  options) resolving the owner's 30-frame confusion; Replace/Duplicate/Insert/
  Delete actual authored keys; common controls visible, advanced settings/
  diagnostics collapsible; documented+validated machine-readable authored-clip
  and attack-definition formats for AI-agent authoring.
- **Verification (`animation_studio_verify.js`, 107/107):** baseline attack
  0.85 s samples source 0.8125 s (source frame 24.375); Rust/JS CA1 parity max
  pose angle `3.0e-8 rad`, attack metadata equal; deterministic scrub/step/
  playback/pause/replay/cancel/event log (3 one-shot events once per forward
  run, none on scrub/pause); recovery phase/custom markers; attack save/reload
  persists and Reset restores tracked example; `/api/animations` stays 1
  embedded/0 imported; local p50/p95 `3.2/12.1 ms` headless SwiftShader.
- **Tests/tooling:** new Rust integration test
  `animation_studio_ca1_combat_authoring_retime_events_and_http`; `pose-compose`
  15 unit, character-studio 5 unit + 31 integration; workspace tests, clippy
  `-D warnings`, fmt and `grey_hall` zone check pass.
- **Legacy Character Studio suite repeated under host load:** all 128
  functional checks passed from a clean isolated animation store; legacy HTTP
  performance check failed again (`total_p95` `115.2 ms` vs unchanged `<=100 ms`
  threshold; `rust_p95` `4.29 ms`; host load average ~12–24). Failure retained in
  `out/review/legacy_http_perf_failure_2026-12-19.log` and `.json`; threshold not
  relaxed. Tracked `browser-verification.json` still records the earlier
  130/130 isolated pass.
- **Artifacts/gate:** `animation_studio_combat_authoring_ca1.png` (+ earlier
  authored/panel screenshots) under `out/review/` and
  `art/preview/character-studio/`; `animation-studio-verification.json`.
  Owner visual review of CA1 + usability pending; CA2 solver, CA3 integrated
  export, authored combat gait and production combat unstarted.


## CA2 offline collision authoring + CA1 review fixes evidence (2026-12-19)

- **CA1 review:** half-open `[start,end)` active windows; exact start/end and
  adjacent-interval one-shot events fire once (`AttackEventLedger`, `(from,to]`
  + start boundary, duplicate-safe); cancellation disables future events,
  collision eligibility and sweep queries; source revision/content fingerprint
  validation (`fnv1a64:16efe12129aaa253`); active collision window aligned to
  measured blade motion `[0.3,0.8)` frames 9–24.
- **CA2 offline sweep:** editable sphere/capsule/oriented-box volumes attached
  to final FK/IK joints, raw sockets and equipment sockets (grip offsets/shield
  facing); adaptive sweep with sample/rotation limits + bounded substeps in
  Rust `collision.rs`/pose-compose + browser mirror, contact refinement, dense
  reference, block-before-hurtbox, per-instance hit ledger, ignored render FPS
  metadata, `POST /api/studio/collision/evaluate`; procedural target mannequin
  with position/yaw/proportions/crouch/shield/velocity; rendered shapes, target
  proxies, ghost samples, paths and contact points/normals.
- **Verification (`animation_studio_verify.js`, 116/116):** seven scenarios
  (contact hit `0.402992 s` 262 samples/758 queries/247 substeps; reach miss;
  crouch pass-over miss; shield blocked `0.382481 s`; moving target hit; narrow
  fast swing hit `0.41322 s`; instant one-shot `0.55 s` 3 samples/3 queries)
  match Rust counts and dense-reference agreement true. Repeated ledger 0 new
  contacts/1 previously-hit suppression (30 duplicates suppressed first run);
  budget override `max_substeps=2` reports 3 samples/9 queries/2 substeps
  exhausted; 15/30/60/144 fps identical results; joint-attached shape matches
  posed Spine2; overlays 2 attack shapes/3 target shapes/ghosts/2 paths/
  contacts. Local p50/p95 `3.0/4.8 ms`.
- **Tests/tooling:** new Rust test
  `animation_studio_ca2_collision_sweeps_scenarios_reference_and_http` + updated
  CA1 review test; pose-compose 16 unit; character-studio 5 unit + 32
  integration; workspace tests, clippy `-D warnings`, fmt, grey_hall zone pass.
- **Legacy suite/perf:** repeated on clean isolated store under load ~20: 128
  functional checks pass, retained failed HTTP perf check (`total_p95 106.9 ms`
  vs unchanged `<=100 ms`; Rust p95 `3.79 ms`), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2.{log,json}`.
- **Artifacts/stop:** `animation_studio_combat_authoring_ca2.png`,
  `animation_studio_ca2_{contact_sweep,crouch_miss,shield_block}.png` (+
  preview copies), `animation-studio-verification.json`. Owner visual review of
  CA2 + CA1 fixes pending; CA3 integrated preview/export, combat gait library
  and production combat unstarted.


## CA2 viewport/UI performance regression fix evidence — 2026-12-19 (CA2 viewport/UI performance regression fix)

Bounded offline authoring performance fix; no collision/animation accuracy,
viewport resolution or visual-quality reduction, and no production combat,
GAS, environmental physics or artistic asset change.

- **Diagnosis:** CA2 repeated full attack/collision validation and canonical
  FNV-1a-64 source fingerprints during UI syncs, rewrote static panels and DOM
  every 120 ms, solved the pose and uploaded GPU geometry on every rAF even
  for camera-only or idle frames, rebuilt overlay objects/read layout each
  frame, and ran the full JS collision sweep synchronously on the browser main
  thread (dense reference blocked 2.39–2.62 s; default sweep 0.35–0.36 s).
- **Fix (`tools/character-studio/web/animation_studio.js`):** source-content
  version + attack-draft revision invalidation with cached source fingerprints
  and cached attack validation; static attack/collision/authoring sync split
  from throttled lightweight live indicators with write-if-changed text/value/
  HTML; `poseDirty`/`cameraDirty`/`overlayDirty`/`sceneDirty` tracking skips
  solve/skinning/upload on paused orbit and idle frames while playback still
  evaluates every advancing frame; cached gizmo projection (no per-frame
  `getBoundingClientRect`) and changed-only DOM writes; overlay objects reused
  by shape id + geometry key with recursive disposal and stable counts;
  diagnostics updated only while open; UI full sweep/scenario evaluation now
  uses async `POST /api/studio/collision/evaluate` with `AbortController` and
  request/draft/source/cancel revision checks rejecting stale in-flight
  results, while local JS parity remains available via
  `evaluateAttackCollisionForParity`/`runCollisionSweepLocal`.
- **Verification (`animation_studio_verify.js`, 120/120):** all 116 CA1/CA2
  checks retained plus four performance regression checks: cached validation/
  fingerprint avoids repeated hashing and invalidates on draft/source changes
  (0 validation/0 fingerprint over 25 repeated reads; 1 validation after draft
  edit; 1 validation + 1 fingerprint after source invalidation); camera-only
  and idle paused frames perform 0 solve/eval/upload/validation/fingerprint
  while camera orbit still renders (1 render) and playback evaluates/uploads/
  renders; async dense-reference sweep returns via `rust_async_endpoint`
  (about 328 ms wall, 22 rAF frames, max rAF gap 50.1 ms) and an in-flight
  target mutation rejects the stale result without overwriting target state;
  overlay attack/target/ghost/path/contact counts remain stable across
  playback with no per-frame geometry churn.
- **Profiling method:** Playwright Chromium 1440×900 `human_female` with
  identical flags and isolated stores for CA1 (`87c65fc`), CA2-before
  (`26e8598`) and CA2-after; separate 2.5 s scenarios for paused camera orbit,
  ordinary playback, attack playback without overlays, attack playback with
  collision overlays, and default/dense-reference full sweeps (plus internal
  frame-stage timers). Measured both headless SwiftShader and headed NVIDIA
  RTX 3070 (ANGLE/OpenGL 4.5). Host load was ~9–12 for final GPU runs and
  ~11–20 for earlier SwiftShader runs; report distributions rather than single
  FPS samples.
- **Headed GPU frame distributions (fps; p50/p95/p99/max ms):**
  - CA1: orbit `73.4` (`8.3/54.1/66.6/83.4`), ordinary `82.8`
    (`8.3/50.0/50.1/87.4`), attack no overlays `74.9`
    (`8.3/50.0/62.5/70.9`), attack overlays `67.2`
    (`8.3/58.2/70.8/70.9`).
  - CA2-before: orbit `43.3` (`8.3/79.2/91.7/212.6`), ordinary `42.0`
    (`8.3/87.5/100.0/120.9`), attack no overlays `38.2`
    (`8.4/79.1/100.0/154.1`), attack overlays `33.4`
    (`8.4/75.0/95.8/633.4`).
  - CA2-after: orbit `237.5` (`4.2/4.3/4.3/25.1`), ordinary `135.5`
    (`8.2/16.7/25.0/37.6`), attack no overlays `117.0`
    (`8.3/16.7/25.1/83.4`), attack overlays `105.9`
    (`8.3/20.8/25.1/154.2`).
  - Main-thread CDP time per 2.5 s sample: orbit TaskDuration `3177→445 ms`
    and Layout `1751→20 ms`; ordinary Task `2699→1765 ms` and Layout
    `1522→242 ms`; attack overlays Task `3403→2584 ms`, Layout
    `1514→358 ms`, long tasks `21→2`, p99 `95.8→25.1 ms`, max
    `633.4→154.2 ms`. CA1 baseline had `1045–1199 ms` layout per sample and
    1–4 long tasks of `50–67 ms`; CA2-after exceeds CA1 across all four
    interactive views.
- **Headless SwiftShader (CA2-before → after, same settings):** orbit
  `20.3→46.3 fps` (p50 `49.9→16.7 ms`, Task `1080→261 ms`, Layout `79→8 ms`);
  ordinary `20.8→21.8 fps` (p50 `49.9→33.4 ms`, p95 `66.7→50.1 ms`, Layout
  `75→25 ms`; raster-bound); attack no overlays `18.1→18.5 fps` (Task
  `1074→660 ms`, Layout `74→26 ms`, p95 `50.1→66.6 ms` raster/host jitter);
  attack overlays `15.9→17.3 fps` (p99 `214.4→149.9 ms`, max
  `433.3→306.8 ms`, Task `1537→687 ms`, Layout `81→27 ms`). CA1 SwiftShader
  baseline was `15.9/20.3/18.0/17.7 fps` for those four views.
- **Full sweep (main-thread blocking removed):** CA2-before default sweep
  blocked the page `350.1 ms` (2 long tasks max `384 ms`, 3 rAF frames in
  2.5 s) and dense reference blocked `2386.9 ms` (2 long tasks max `2412 ms`,
  2 frames); CA2-after async Rust is `59.9 ms` round-trip headless / `62.1 ms`
  headed for default (`262` samples, 1 contact), and `334.3 ms` headless /
  `293.9 ms` headed for dense reference (`reference_agreement=true`), with
  rAF continuing (14–70 frames per 2.5 s sample) and no solver-caused long
  task. Stale in-flight mutations are rejected; measurements are independent
  of render FPS and collision results unchanged.
- **After-fix internal frame stages (headed GPU, 2.5 s):** orbit 110 frames,
  0 solve/eval/upload/validation/fingerprint, total p50/p95 `0.50/1.10 ms`,
  render `0.50/1.00 ms`; ordinary 315 evals, total `3.10/13.40 ms`, solve
  `2.20/3.50 ms`, upload `0.20/0.30 ms`, UI `0/0.30 ms`, render
  `0.50/0.90 ms`; attack overlays 294 evals/295 renders, total
  `4.40/13.40 ms`, solve `3.10/4.60 ms`, upload `0.20/0.30 ms`, UI
  `0/0.40 ms`, overlay `0/0.10 ms`, render `0.80/1.60 ms`; validation and
  fingerprint computations during playback were 0 (2 static syncs, 19–20
  throttled live UI updates).
- **Tests/tooling:** Animation Studio verification `120/120`; `pose-compose`
  16 unit; character-studio 5 unit + 32 integration; workspace tests, clippy
  `-D warnings`, fmt and `grey_hall` zone check pass. Legacy Character Studio
  browser suite on a clean isolated store: 128 functional checks passed, then
  the retained failed HTTP performance check (`total_p95 113.5 ms` vs unchanged
  `<=100 ms`; Rust p95 `4.32 ms`, host load ~23), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2_perf.{log,json}`;
  threshold not relaxed.
- **Artifacts/stop:** profiling harness and before/after distributions under
  `art/lab/character-studio/out/review/perf_ca2/`; updated
  `art/lab/character-studio/animation-studio-verification.json`. Owner
  performance and visual review pending; **stop before CA3**.


## CA2 owner-environment audit, idle-frame fix & memory evidence — 2026-12-19 (CA2 owner-environment audit, idle-frame fix & memory evidence)

Owner reported Animation Studio still sluggish across the whole page even paused. Short
controlled diagnostics identified a stale server process rather than a rendering-backend
or memory-leak cause; followed by low-cost accessibility fixes.

- **Stale server (primary cause):** `127.0.0.1:8787` PID `1734516` started 14:44:54,
  executable `(deleted)`, served pre-fix CA2-before `animation_studio.js` `9ba210…`
  (338,987 B) and `studio.css` `edabea…` (12,330 B); CA2 perf commit `7f6aad0`
  landed 15:13:24. `Cache-Control: no-store`. Server restarted on 8787 now serves
  latest `4a249…` JS / `90a438…` CSS. Owner tab requires reload.
- **Browser/environment comparison:** owner `/usr/lib/chromium/chromium` 159.0.8154.58
  headed X11 NVIDIA ANGLE OpenGL 4.5.0, WebGL2, DPR 1, 1920×1080 window on 240 Hz
  primary display, canvas client/drawing buffer 1425×592; Playwright verification uses
  Chrome for Testing 149 headless SwiftShader 1440×900, 2.5 s scenarios, no scroll test;
  manual headed benchmark uses same hardware backend/DPR class.
- **Paused settings scroll (system Chromium, 1920×1080):** old 8787 page 42 frames/3.5 s,
  p50 125–146 ms, p95 146–171 ms, LayoutDuration 3.6–4.2 s/3 s (trace: 28 main frames,
  281 layouts/2.90 s, 742 ms JS callbacks, 141k events); latest page 709–796 frames,
  p50 4.2 ms, p95 4.3–8.4 ms, 0 long tasks, paused 0 WebGL renders. Suspending the old
  page's rAF loop immediately restored scroll p50 146→4.2 ms, frames 31→481/3 s,
  layout 3.6→0.35 s. Trace of latest paused scroll: 225 compositor swaps, no Blink
  layout in top events; live UI update p95 0.3–0.4 ms; shadows on/off 117 vs 119 fps,
  render p50 0.4 ms both.
- **System resource audit:** `/proc/meminfo` MemTotal 62.7 GiB, MemAvailable ~10–11 GiB,
  AnonPages ~31 GiB, **Shmem 19.7 GiB**, no swap, memory PSI 0.00, CPU PSI ~0.4–0.6%.
  Shmem is mostly tmpfs `/tmp` 17.1 GiB of stale `/tmp/opencode` scratch trees
  (`v8_clean*` ~1.1 GB each, rustup-home 742 MB, etc); `/dev/shm` 864 MB. PSS:
  ESO 5.4 GB, ComfyUI 3.6 GB, Brave 6.0 GB, Steam/Wine/ESO helpers 5.0 GB,
  Chromium 2.0 GB total (GPU process 483 MB PSS/574 MB RSS, 159 MiB VRAM),
  Character Studio server 41–93 MB. Not a Character Studio leak.
- **15.7-minute soak (124 samples):** JS heap 12–15 MB, DOM ~5,017 nodes
  (5,070 during live UI), listeners 307–322, WebGL 12 geometries/2 textures/8 programs
  baseline and 33/2/11 in attack overlays remained stable across 414 sweeps
  (0 failures, p50 107.7/p95 118.5 ms, overlay counts stable) and 242 body/equipment
  cycles; server PSS ~80 MB (93 MB after repeated Character Studio navigation);
  renderer/GPU release on extra-page close (renderer count 7→6, renderer PSS
  331→186 MB, GPU 138→129 MB). Apparent Playwright renderer PSS growth was proven
  a CDP Network-domain response-body buffering artifact (raw fetch loop with
  `Network.enable`: 82→150 MB retained after GC; without it 66.7→68.3 MB; clean
  raw-CDP soak stable ~125–160 MB).
- **Fixes:** paused idle now stops scheduling rAF entirely (0 rAF/render/eval over
  130 s); rendered-frame counter increments exactly once per `renderer.render()` with
  separate `rafHz`/`poseHz`/`fps`; pagehide disposes WebGL objects/scene/context and
  cancels pending work; diagnostic hooks report renderer/WebGL counters and dispose.
  `animation_studio_verify.js` **123/123 pass** (3 added checks); existing collision
  accuracy/visual quality unchanged.
- **Artifacts:** profiling harness/JSON, traces, soak and isolation logs under
  `art/lab/character-studio/out/review/perf_ca2/`; updated verification JSON.
  Owner review pending; stopped before CA3.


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
  `grey_hall` zone check pass. Legacy Character Studio browser suite repeated
  on a clean isolated store: 128 functional checks passed, then the retained
  unchanged HTTP performance check failed (`total_p95 108.7 ms` vs `<=100 ms`,
  Rust p95 `3.92 ms`, host load ~24), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca3.{log,json}`; threshold not
  relaxed. Performance fixes from `7f6aad0` and `7010d78` retained; no long
  soak repeated.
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
- **Review/verification/artifacts (CA3 follow-up checkpoint):**
  `animation_studio_verify.js` **134/134** checks pass (superseded by 141/141
  after independent actor-facing follow-up); Rust `pose-compose` 17 unit,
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

- **Implementation:** separate rigid actor world orientation (`Rz(-yaw)` about
  `actor_position`) applied once after FK/skinning/sockets/equipment/joint
  heads/modular parts/attack collision shapes; anatomical composed pose stays
  actor-local with claims untouched. World gaze/body/shield/weapon targets are
  converted to actor-local solver space; authored animation targets and foot
  contact anchors remain actor-local; target mannequin/environment stay world.
  Three modes: `gaze_only` (actor facing unchanged), `target_facing` (default
  interactive combat; actor faces independent body target while WASD remains
  actor-local) and `travel_facing` (actor faces world movement input; gait
  converts to actor-local; gaze independent). Turn styles: immediate
  player-like yaw or rate-limited smooth NPC yaw on shortest arc via explicit
  deterministic `previous_yaw_deg`/`turn_dt_s` state; gait phase never reset.
  Coincident target (`<1e-4 m` horizontal) and target loss (`null`) flag and
  fall back to base yaw. `DirectionalLocomotionConfig` adds `movement_frame`
  and `actor_yaw_deg`; results add `world_velocity`/`world_direction_deg`.
  Section 6 adds independent body target, shared-target convenience, turn
  controls/status and world-mode weapon IK; section 11 defaults to
  target-facing and follows the target mannequin; viewport adds blue actor
  facing arrow, green world movement arrow and orange gaze ray. Demo/evaluate/
  collision/export APIs accept/return `actor_facing`/`actor_facing_override`;
  export frames include `actor_facing` and in-place root stripping subtracts
  rotated world root translation.
- **Parity/invariants:** 8 target-facing angles (0–315°): Rust/JS max quaternion
  `4.21e-8 rad`, head `5.79e-8 m`, socket `7.77e-16 m`, positions exact; local
  anatomical invariant `5.16e-8 rad`; world outputs rotate once
  (`≤4.2e-15 m`); IK/shield target errors `<7e-16 m`; gaze-only yaw 0 with
  attention `-33.13°`; travel smooth 0→90° at 120°/s dt 0.1 s yields 12° delta
  78°, local gait 78°, phase 0.5 equal immediate, 350°→10° wrap yields 2°;
  coincident/lost fallback 15° with flags; offset origin yaw 90°. Interactive
  off-center target `[0.5283,1.1332]` yields yaw `24.995°`; right strafe local
  dir `90°`, world dir `114.995°`, world velocity `[0.7251,-0.3380]`;
  upper-body attack lower-body `lowerQ 5.16e-8 rad`, `lowerH 0`, live contact
  `sword_blade_capsule→target_torso_box` at `0.403 s`; local and Rust async
  sweeps hit at `0.402504 s`; interactive parity q `2.98e-8 rad`, head
  `5.91e-8 m`, socket `6.94e-16 m`; smooth interactive yaw 20→88° with
  continuous phase. Export HTTP test verifies yaw 90° frames and rotated in-place
  root shift.
- **Verification/artifacts:** `animation_studio_verify.js` **141/141** checks
  pass (134 retained + 7 actor-facing); `pose-compose` **20** unit (3 new),
  `collision.rs` 6 unit, character-studio 11 lib + **35** integration (new
  `animation_studio_ca3_followup_actor_facing_angles_strafe_attack_and_export`);
  workspace tests, clippy `-D warnings`, `cargo fmt --check`, `grey_hall` zone
  pass. Performance work preserved; no long soak repeated. Artifacts:
  `animation_studio_ca3_followup_actor_facing_angles.png`,
  `animation_studio_ca3_followup_actor_facing_strafe_attack.png`, five
  single-angle frames and updated `animation-studio-verification.json`.
  Owner visual review pending; stopped before F2.

## F2 attachment foundation and F2A owner review (2026-12-19)

The later [F2 engineering review](../../../docs/character-studio-modular-parts.md#f2-review)
supersedes the historical stop-before-F2 notes above. Preserve checkpoint
`40112b1` (`checkpoint-character-studio-f2`) and tracked review evidence
`e07ddf0`. Review assets: [F2 previews](../../preview/character-studio/f2/).
The recorded F2 release checks were 132/132 Character Studio and 141/141
Animation Studio cases; workspace 208 passed, 2 ignored, 0 failed. Blender
5.3.1 sampled F2 part position error was at most 0.000876 mm in the dark-elf
male Walking fixture. These are historical F2 results, not F2A results or
owner visual acceptance. See the owning review for timing caveats, fixture
conditions, equipment intersections, alpha overlap and F1 clipping.

Owner feedback: the procedural ponytail has a reasonable overall silhouette
but reads as clay; neither the donor hairstyles nor procedural cap respects
ear placement. The earlier visible-ear render observations do not establish
anatomically correct clearance. Full F2 equipment/save/export acceptance
remains open. The two rejected donor hairstyles and all diagnostic evidence
remain unchanged.

**2026-12-20 · [F2A / CS-02A](../../../docs/character-studio-modular-parts.md#f2a-review).**
`checkpoint-character-studio-f2a` replaces the fixed reference boundary
with separate morphed anatomy, coverage and mesh generation. The initial
angular fit cleared the ear surface numerically while the tips still met
the hair silhouette in profile. Adding lateral projections of the upper
helix opened the profile. See [measurements](../../preview/character-studio/f2a/measurements.json)
for all 372 evaluations, including three residual temple gap flags on
male diamond heads. Original F2 and revised F2A have no detected ear
crossings at the five sampled dark-elf male Walking frames. Owner review
of the new shape and motion is pending.
Artistic hair work remains deferred under D41/CS-07.

**CS-02A clearance follow-up · `checkpoint-character-studio-f2a-clearance`.**
[Coverage v2](../../../docs/character-studio-modular-parts.md#coverage-v2)
lets the pointed helix project in front of hair. Compare [both ears](../../preview/character-studio/clearance/presets.jpg)
and [limits](../../preview/character-studio/clearance/limits.jpg): the sideburn
extends lower and the pointed tip no longer carves a matching notch.
The angular shell and some bare scalp remain apparent. 372 binds per
version, 92 matched cameras × two materials, zero detected ear crossings.
Equipped browser Walking and targeted pose matched Rust coordinates
(maximum difference zero); saved/reloaded JSON and Blender 5.3.1
[both Walking variants](../../preview/character-studio/clearance/animated_glb_verification.json)
passed. Workspace 212 pass / 2 ignored; strict Clippy, formatting and
five zones passed. Visual acceptance pending. Shared fit usable for the
single authorized F2B experiment; no gameplay changes.

**CS-02B · `checkpoint-character-studio-f2b` · 2026-12-20.**
[Short swept review](../../../docs/character-studio-appearance.md#short-swept-review):
one procedural cut, 768 triangles with closed return and four overlapping
locks. 372 morph cases, 92 matched cameras × four short-hair materials,
animated [GLB](../../preview/character-studio/f2b/animated_glb_verification.json)
and [upper-body sequence](../../preview/character-studio/f2b/upper-body.jpg).
Workspace 213 passed, two ignored; strict Clippy, formatting and five
zone checks passed. Character Studio 132/132 and Animation Studio 141/141
on isolated stores. The equipped browser matched all six Rust part
position arrays exactly during sampled Walking and a targeted pose.
One subsequent Animation Studio run failed the existing CA3 smooth
travel-facing assertion at `animation_studio_verify.js:4129`. Eight samples
advanced from 21.98728° to 90° actor yaw, while local direction decreased
from 68.01272° through 6.02072° to 359.99999999999994° (zero modulo 360).
The assertion compares absolute unwrapped values. The verifier and CA3
code remain unchanged. This timing-sensitive check should compare
circular distances in a separate CA3 change.
Another repeat observed 14 animation callbacks for 12 evaluated and
rendered frames in the 260 ms playback window (`:2574`, allows at most
one excess callback). The profile counters agreed; the single-frame
and camera-only samples each had one callback. No thresholds changed.
Twenty equipped Animation Studio solves measured 2.30/3.40 ms median/p95;
13 local Walking skin frames 2.70/13.40 ms including warmup and a bracer
edit. These timings exclude presentation. No gameplay or native renderer
changes. D41 remains in effect; visual acceptance and F3 onward are open.


**F3 · `checkpoint-character-studio-f3` · 2026-12-20.**
[F3 checkpoint](../../../docs/character-studio-modular-parts.md#f3-implementation-checkpoint-2026-12-20-local-candidate):
posed geometry diagnostics (body/part, part-pair, boundaries, compression,
degenerate/flipped/self-intersection with intentional/ambiguous separation)
and `blouse.fit.v1` pre-skin rest+pose corrective. Versioned equipment
contracts add hand-gripped sword finger closure, forearm-strapped or
hand-gripped shield modes, configurable pivot/mode/closure, and reusable
pouch placement. Matched before/after [views](../../preview/character-studio/f3/after_before_after.jpg)
and [close-ups](../../preview/character-studio/f3/before_after_closeups.jpg)
plus [diagnostics](../../preview/character-studio/f3/diagnostics.json).
Rest blouse penetration 354→11 samples (5.98→2.42 mm), pouch body 12→0 and
blouse-pouch 39→0; sword grip open-hand→curled, shield strapped normal and
outward placement. Residual walking blouse clipping/flips and shield/sleeve
intersections remain; no artwork/goblin/native changes.


**F4 · `checkpoint-character-studio-f4` · 2026-12-20.**
[F4 secondary solver](../../../docs/character-studio-modular-parts.md#f4-implementation-checkpoint-2026-12-20-local-candidate)
adds `secondary.rs` 120 Hz constrained-particle ponytail and articulated pouch
chains, bounded controls/validation, posed head/torso/shoulder colliders,
optional `las_ext_*` extension joints, deterministic reset and Character Studio
controls/overlays/static comparison. Walking 1.5 s fixture: 3.83 mm max length
error, 0.305 rad bend excess, 2,987 collision pushes (18.88 mm max pre-push),
590 ms for 181 steps, wind slider delta 26.5 mm; browser verification passed.
Limits: simplified proxies, no self-collision, no live runtime physics;
extension joints not yet baked into standard GLB skin (F6).


**F5 · `checkpoint-character-studio-f5` · 2026-12-20.**
[F5 cloth fixture](../../../docs/character-studio-modular-parts.md#f5-implementation-checkpoint-2026-12-20-local-candidate)
delivers `knee_cloak` (99 particles/160 tris/11 pinned, UVs, woven tile) and a
deterministic 120 Hz PBD solver with wool/linen/silk/leather profiles, stretch/
bend/damping/gravity/wind/friction/thickness controls, posed body proxies,
substeps/midpoint checks, reset and browser static/dynamic comparison. 1.5 s
walking fixture: max stretch 1.063, compression 1.027, constraint error 3.23
mm, 14,251 collision pushes (max pre-push 50.6 mm), ~1.7 s / 181 steps; browser
wind delta 0.209 m. Limits: coarse proxies, no self/layered collision, no
gameplay physics, no live solver in standard GLB.


**F6 · `checkpoint-character-studio-f6` · 2026-12-20.**
[F6 checkpoint](../../../docs/character-studio-modular-parts.md#f6-implementation-checkpoint-2026-12-20-local-candidate).
F6A/F6C complete recipe and canonical animated GLB validated in Blender 5.3.1
(6,368,012 bytes, 7 parts, 66 joints, 11 materials, 5 embedded images;
visible 5+ root-motion/in-place actions; body max error 1.057 mm, blouse
1.438 mm due strongest-4 + studio-only pose correction); GLB extras and HTTP
headers visibly report omitted live cloth/secondary/pose-driver effects.
F6B clustering achieves 4,974/2,501/998/400 humanoid triangles (excluding
rigid weapons/shields), normalized weights, stable morph remapping and
Blender-valid 66-joint animated GLBs, but matched [renders](../../preview/character-studio/f6/canonical_vs_reduced.jpg)
and [faces/hands](../../preview/character-studio/f6/detail_views.jpg) are
visually unacceptable as production LOD0; QEM/reusable topology is the
blocking next step. Post-F6 Astra handoff and blockers documented. No runtime
LOD, gameplay, native or production artwork changes.

**CS-06R Stage 4 — offline dynamic interchange · `checkpoint-character-studio-cs06r-interchange` · 2026-12-20.**
New `glb_dynamic` export adds baked secondary chains as namespaced plain glTF
extension joint nodes (`las_ext_ponytail_01..08`, `las_ext_pouch_01..02`)
parented under Head/Hips with local TRS tracks, preserving the base 66-joint
skin/IBM/weights and base meshes/animations exactly; `cloth_cache` exports a
separate versioned `las.cloth_point_cache v1` JSON cache with topology/UVs/
pins/proxies/material/texture hash/timestamps/units/space/source hashes and
cache key, plus Rust offline reader/reconstruction and independent Python/numpy
reader. Dynamic GLB 6,531,672 bytes (1.21 s); offline GLB evaluator matched
studio secondary chain world positions to max 4.13e-8 m (in_place) / 3.97e-8 m
(root_motion), timestamps within 2.78e-8 s; Blender 5.3 imported it with 66
base bones, 10 `las_ext_*` empties and 2 actions. Standard animated GLB stays
66 joints/no extension nodes/explicit unsupported effects. Cloth cache
1,038,645 bytes/30 frames; independent reader UV diff 2.55e-8, normal
reconstruction vs stored 1.46e-6, vs fresh studio positions 5.93e-8 m/normals
2.98e-8; wind invalidation changes key and moves 0.1037 m; tamper rejected.
Blouse rest corrective baked once: GLB bind positions match studio rest eval
max 0.0 m, no morph targets, policy never-reapply; pose offsets studio-only.
Evidence `art/preview/character-studio/cs06r/{dynamic_interchange_verification.json,
dark_elf_interchange_both_chains.json}`; scripts `cs06r_interchange_evidence.py,
cs06r_dynamic_blender_verify.py`; local exports under
`art/lab/character-studio/out/cs06r/interchange/`. No live solver/runtime
consumer/R3D-6 LOD. Owner review pending; CS-06R engineering stages complete.
Final checks: 222 workspace tests, strict Clippy/fmt, Grey Hall zone check,
Character Studio 132/132 and Animation Studio 141/141 pass; release service
rebuilt/restarted and verified at `http://127.0.0.1:8787/` (Geometry panel and
new interchange endpoints served).

**CS-06R Stage 3 — constrained QEM + Geometry optimization panel · `checkpoint-character-studio-cs06r-geometry` · 2026-12-20.**
New `qem.rs` constrained attribute-aware edge collapse (protected head/face/
ear/temple, hands/fingers, feet and joint loops; locked boundaries/material
boundaries; manifold link condition; flip/degenerate rejection; per-corner UVs
and materials; linear source maps over canonical vertices; normalized
strongest-four weights) and actual browser panel. Stable blouse mask omits
4,016 hidden body source triangles before body QEM (canonical source 27,596
body render tris includes eyes/teeth/lashes; canonical visible submitted 29,964
= 23,580 body + 6,384 parts; old HUD count explained/clarified); weapons/shields
(1,064 tris) remain untouched in preview/export. QEM 7500: 7,500 humanoid /
8,564 submitted, 10,348 render verts, body error 0.140/0.535/1.400 mm,
walking 0.155/0.559/1.433 mm; QEM 5000: 5,000 / 6,064, 8,342 render verts,
body error 0.273/0.951/2.632 mm, walking 0.294/1.026/3.809 mm, regions
head/face 1.02, ears 1.01, hands 1.29, feet 1.95, torso 1.06 mm mean; QEM 2500
2,500/3,564; QEM 1000 1,000/2,064; QEM 400 stops at 634 due to boundaries
(distant experimental). All QEM tiers 0 non-manifold/degenerate, weights
normalized, UV non-finite 0; QEM 5000 53 folded pairs vs clustering 279
non-manifold/217 folded and 30.4 mm mean error (clustering still drops eye/
teeth/lash shells and pokes skin through garments). Browser verified actual
viewport replacement, 6,064/8,564 displayed triangles, wireframe, A/B,
synchronized reduced animation (0.048 m motion), stale transition, explicit
synthetic-error canonical fallback label, and QEM 7500 export parity
(2,778,840 bytes/8,564 tris, 0.98 s); preview ~2.42–2.64 s (Rust ~0.71 s).
Blender 5.3 validated canonical/QEM 7500/5000 static+animated GLBs exactly
(29,964/8,564/6,064 tris, 66 bones, 2 actions). Evidence
`art/preview/character-studio/cs06r/{geometry_measurements.json,
geometry_browser_verification.json,geometry_blender_verification.json,
geometry_*.jpg}`. QEM 5000/7500 remain owner review candidates (closeup
hands/blouse still visibly faceted); no runtime LOD. Offline dynamic
interchange next.

**CS-06R Stage 2 — cloth/secondary playback, sync and contact · `checkpoint-character-studio-cs06r-cloth` · 2026-12-20.**
Reproduced the F6 cloth/secondary defects in the released browser workflow:
cloth could stay visually static with zero generated frames, normal animation
playback never advanced the cloak, an old path ran an unsynchronized loop and
evaluation could overwrite cloak geometry; the F6 recipe requested an
invisible ponytail chain. New 13×17 (221 particle / 384 triangle / 15 pinned)
folded UV-mapped cloak with multi-capsule posed colliders, swept + endpoint
projection and lightweight pose sampling; `/api/phase-f/cloth` static-settle
and looped pre-roll modes; shared Rust-frame UI state machine with explicit
disabled/generating/ready-dynamic/playing/stale/error/static-comparison states,
auto static settle on load, clip-synced play/scrub interpolation, static
comparison, invalidation and honest missing-chain errors. Static settle 28
frames ~228 ms, 0 visible penetration, final proxy 0, stretch 1.146;
Walking in-place + 2 pre-roll 31 frames ~493 ms, pre-push depth 47.8 mm,
final proxy 0, 1/31 frame one 0.7 mm visible residual sample, stretch 1.227,
constraint error 7.9 mm. Extreme twist pose retains up to 6.8 mm; linen/silk
variants 4.7/1.0 mm. Browser verified displayed rest/clip cloak matches Rust
solver/interpolation (0 m), static compare differs 0.070 m, wind edit changes
0.0838 m; F4 ponytail+pouch motion 0.198/0.236 m with ≤5.9e-8 m frame parity
and explicit missing-chain error on F6 baseline. Evidence
`art/preview/character-studio/cs06r/{cloth_measurements.json,
cloth_browser_verification.json,secondary_browser_verification.json,
cloth_*_static_vs_dynamic.jpg,motion_walk_dynamic.gif,
motion_walk_dynamic_strip.jpg}`. 220 workspace tests, strict Clippy/fmt, Grey
Hall, Character Studio 132/132 and Animation Studio 141/141 pass (one
timing-sensitive Animation Studio rerun needed under host load). Owner
acceptance pending; QEM/preview and dynamic interchange next.

**CS-06R Stage 1 — grip/equipment/layers · `checkpoint-character-studio-cs06r-grip` · 2026-12-20.**
Anatomical handle grip solver using fitted hand/finger chains and handle
dimensions: palm handle penetration 0 vertices; digits 18/1333 vertices
≤1.49 mm residual, thumb 16/228 ≤1.98 mm, 101/43 contact vertices, no
penetrating joint centres, consistent across Walking; authored walking
finger curl no longer stacks on the grip. Bracer sleeve tuck + clearance
reduces rest bracer×blouse to 0 pairs (historical 621; residual 36 in one
sampled walking frame). Shield rest/sampled walking sleeve contact cleared.
Explicit exterior parent/layer semantics validated (missing/hidden parent,
cycle, self-parent, slot conflict) with legacy fallback labelled.
Evidence `art/preview/character-studio/cs06r/{grip_equipment.json,
grip_before_after.jpg,layering_before_after.jpg,
dark_elf_corrected.json}`. Historical intersection test false-positive fixed
in F3; old evidence retained. Owner acceptance pending.

**CS-06U Stage A — Character Studio playback performance · `checkpoint-character-studio-cs06u-performance` · 2026-12-20.**
Headed reproduction on Chromium 159.0.8154.112/X11/ANGLE NVIDIA RTX 3070
(OpenGL 4.5.0), 1920×1080 DPR 1/144 Hz display, both panels expanded, with
`cs06r/dark_elf_corrected.json` and Walking in-place: before (CS-06R
`c9d51a3` release build) Walking was 13.54 FPS (p95 95.8/p99 95.9 ms,
`LayoutDuration` 3.391 s/290 layouts over 4 s, 17 long tasks), while idle
141.65/orbit 143.85 were fast and cloth+secondary-off 13.84, body-only 14.96,
QEM 5000 13.80 and overlays 13.72 stayed slow. Cause: per-frame/~50 ms
left-panel DOM/text/layout churn during local playback, not triangles,
skinning, cloth/dynamics or GPU draw load. Fixed with write-if-changed UI
updates, trailing 190 ms coalesced panel flush during drag/scrub (immediate
if >350 ms elapsed, `waitForIdle` flush), contained fixed-height playback HUD,
delayed loading badge, static bind/cache handling and no per-frame HTTP;
animation timing/deformation/lighting/materials/camera/geometry and explicit
cloth/secondary are preserved and FPS is not faked. Final after (with Stage B
authoring UI enabled): Walking 143.74 FPS (p50 8.3/p95 12.5/p99 12.6 ms,
layout 0.009 s/46 layouts, 0 long tasks, 0 API requests), idle 142.08, orbit
143.80, scrub 122.93 (p95 16.7; 8 eval requests), pose edit 112.40 (p95 29.1;
15 eval requests), cloth+secondary off 143.63, body-only 143.95, QEM 5000
143.99, overlays 143.99, Animation Studio idle 240.41/playing 134.73; clean
windows separated from profile/trace. Cloak-free review recipe: Walking
143.99 FPS (p95 8.4), scrub 82.49, pose edit 115.41. Evidence
`art/preview/character-studio/cs06u/perf/{performance_summary.json,
performance_before.json,performance_after.json,
review_recipe_performance_after.json,before_*.png,after_*.png}`; trace/profile
files in ignored `art/lab/character-studio/out/cs06u/perf/`. Host load varied
and is recorded; measurements apply to the recorded host/hardware, not a
lower-end-hardware guarantee. Owner review pending.

**CS-06U Stage B — manual equipment/hand authoring, presets, fixture alignment and cloak defer · `checkpoint-character-studio-cs06u-authoring` · 2026-12-20.**
Reuses EquipmentContract/`anatomical_handle_v1`/sockets/66-joint LAS rig/
Animation Studio claim precedence. Adds `grip_mode` (`procedural`/`manual`)
and versioned `grip_manual_pose.joint_rotations_deg` local Euler XYZ overrides
for 16 editable wrist/finger/thumb joints: manual claims replace procedural
and animation values for claimed joints, procedural fills unclaimed digits,
claim conflicts and limit violations are reported (not clamped), ownership
reports list manual/procedural/animation/rest counts, and manual values
survive Walking playback, reload and GLB export. Browser **Equipment & hand
authoring (CS-06U)** panel provides viewport selection, labeled local XYZ
translate/rotate gizmo + numeric parity (mm/deg), undo/redo/reset, optional
palm/handle/support/contact overlay, shield mode/support-anchor fields,
digit/joint editor and preset save/apply/delete. `Attachment::item_frame_with`
composes item-local, contract handle, palm and per-mode support frames once;
versioned `AttachmentParams` stores per-mode support offsets. Review fixture
corrections: sword default offset `[-0.058,0,0]`, rotation `[0,0,-90]`
(handle at palm, blade exits thumb/radial +X); shield forearm translation
`[-0.045676,0.183635,-0.032076]`, quat
`[0.1649242,0.8286378,0.3173488,-0.4306382]`; shield hand_gripped translation
`[0.011508,0.038869,-0.002283]`, quat
`[0.6470746,0.6470746,0.2851217,-0.2851217]`; grip anchor `[0,0,0.035]`,
length `0.11 m`, radius `0.017 m`; shield modes follow `LeftForeArm`/
`LeftHand`. Versioned `EquipmentPreset` schema v1 (incrementing
`preset_revision`, shared store separate from character recipes via
`CHARACTER_STUDIO_EQUIPMENT_PRESETS_DIR` or sibling `equipment_presets/`)
stores equipment id/revision/contract/semantic, rig/mode/types/hand/required
joints compatibility, attachment params, grip manual pose and constraints;
character-specific edits remain in recipe state + optional `preset_ref` and
do not mutate the shared preset. API GET/POST `/api/equipment-presets` plus
validate/apply/delete; invalid values/missing joints/incompatible
equipment/rig/mode/hand/unsupported poses return explicit 422 errors. Legacy
recipes load unchanged. Cloak refinement deferred: CS-06R solver/cache/
fixtures remain explicit opt-in; new recipes
`art/preview/character-studio/cs06u/recipes/{dark_elf_equipment_review,
human_female_equipment_review}.json` omit `knee_cloak`, disable cloth and
preserve explicit pouch dynamics; old `cs06r/dark_elf_corrected.json`
unchanged. Tracked presets `art/preview/character-studio/cs06u/presets/
{sword_proxy_sword_manual_review,shield_proxy_shield_forearm_close}.json`.
Headed browser workflow `cs06u_manual_authoring_verify.js` passed 38/38
(Chromium 159/NVIDIA RTX 3070; numeric+gizmo parity, undo/redo/reset,
out-of-range rejection, manual joints surviving Walking, shield support
modes, presets reload/apply on compatible human female, explicit rejection of
incompatible/missing-joint/unsupported-pose presets, legacy cloak preserved,
no console errors). Blender 5.3 verified authored exports: 66 bones, support
weights 100% RightHand/LeftHand, posed bone head error 7.07e-7 m, axes
2.66e-6, equipment vertex errors sword 4.05e-7 / shield 6.76e-7 / bracer
2.68e-7 / hair 2.40e-7 m (blouse 1.54 mm from strongest-4 truncation),
manual joints constant across animated frames (drift 1.1e-16) while body
joints animate. Evidence `art/preview/character-studio/cs06u/evidence/`
(`manual_authoring_verification.json`, `blender_parity.json`,
`cs06u_authored_state.json`, screenshots) and `perf/` above. Final checks:
223 workspace tests, strict Clippy/fmt, Grey Hall zone check, Character
Studio 132/132, Animation Studio 141/141 (incl. CA preview), CS-06U headed
authoring 38/38; release 8787 rebuilt/restarted verified. Owner visual
review pending; no final artistic hand/shield posture claim, new solver,
artwork, goblin/racial preset, runtime LOD/physics/consumer, gameplay/
networking/VPS change; D41 remains.

**CS-07 experimental Blackguard salvage · `checkpoint-character-studio-cs07-experimental` · 2026-12-21.**
Preserves the unfinished CS-07 pass from `32cfcbf` as an experimental modular
equipment and animation proof. **The owner rejects procedural primitive-based
armor as an established production artwork methodology; this is not accepted
artwork or CS-07 completion.** No goblin anatomy, Scrapper, new studio feature,
generator, replacement modelling or runtime/gameplay work was added; art was
not regenerated. [Detailed construction, load/review steps and defects](../../../docs/character-studio-cs07-experimental.md)
are in the topic document. Evidence is under
`art/preview/character-studio/cs07/` (`manifest.json` hashes, recipes, presets,
authored/playback clips, canonical and QEM animated GLBs, review sheets,
`geometry.json`, `motion-checks.json`, `blender.json`, `perf/`, `regressions/`).
Checks after release rebuild: **224** workspace tests, strict Clippy/fmt, Grey
Hall `ok`, Character Studio **132/132** and Animation Studio **141/141** fresh
isolated stores, headed CS-06U manual authoring **38/38** (its earlier failure
was the external 220 s shell timeout closing Playwright during final
screenshots, not an assertion or CS-06U code regression), and Blender 5.3.1
import of both GLBs (66 bones, five actions, 32 manual channels, normalized
weights ≤4, max bone-axis error 2.36e-6, equipment error 5.76e-7 m, max
bind-product error 3.58e-7). Reduced GLB now uses parent-local skeleton
transforms and a single root like canonical; Rust and Blender checks agree.
Canonical 5,105,728 B / 34,354 submitted triangles; QEM 3,940,488 B / 9,692
submitted triangles (7,500 humanoid excluding 1,148 sword + 1,044 shield).
Motion: 194 samples, fixed planted targets (drift ≤6.62e-16 m), shield raise
1.194→1.357 m; offline attack sweep complete with one hit at 0.560 s and
dense-reference agreement. Bounded headed 3 s audit on RTX 3070/Chromium
159: idle 144.35→143.74, orbit 143.57→143.86 and Walking 143.99→144.28 FPS
(clean playback stays at the 144 Hz cap, 0 long tasks/API); heavier complete
recipe scrub 132.02→85.12 and pose edit 138.39→82.10 FPS, Animation Studio
playing 133.99→126.34 with no console errors (different end-to-end recipes,
high varying host load; not a production budget claim). Known defects were
not resolved: primitive armor/materials/hair and unapproved poses/grips;
17,822/27,596 canonical body triangles hidden by a broad mask; rigid/cloth
clipping risk; QEM part errors up to 0.203 m gloves, 0.364 m hose, 0.050 m
gambeson, 0.026 m cuirass and 188 folded edge pairs; portable outfit folders
duplicate the 1024² atlas, deduplicated at load to five unique texture files
(~25.5 MiB unpacked RGBA8 base levels). Release service and remote branch/tag
verified after handoff; production art remains rejected and stopped.
