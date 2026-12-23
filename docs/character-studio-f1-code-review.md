# Character Studio Phase F1 — code review handoff

Purpose: give an external reviewer (for example ChatGPT) a compact, accurate map
of the Phase F1 work, its contracts and verification evidence, plus the known
edge cases and open review questions. This is a documentation/handoff snapshot;
the runnable tool and detailed results remain in the files linked below.

## Snapshot

- Branch: `wip/character-studio` (local only; no remote push).
- Base before F1: `7a2463f` (`checkpoint-phase-e-mixamo-import`).
- Current checkpoint: `e23541d` (`checkpoint-phase-f1-modular-blouse`).
  - `433095f` — initial F1 implementation.
  - `b7424c9` — fix browser modular-part coordinate basis for static + local playback.
  - `e23541d` — raise derived blouse body-mask hem margin to remove hem gaps/holes.
- Scope review diff: `git diff 7a2463f..HEAD -- tools/character-studio art/lab/character-studio/tools docs`.
- F1 is an engineering baseline using one real CC0 MakeHuman/MPFB blouse/tunic.
  It is **not** the production shirt/outfit; owner-reported visual edge cases
  in F1 are accepted baseline limitations for now. F2–F6 were not started.
- No game/server/renderer/gameplay files were changed. Untracked
  `art/lab/mocap/` was left untouched.

Detailed documents already in tree:

- Runtime/API/UI guide: [`tools/character-studio/README.md`](../tools/character-studio/README.md)
- Measured results + verification evidence: [`art/lab/character-studio/results.md`](../art/lab/character-studio/results.md)
- Asset/provenance manifest: [`art/lab/character-studio/manifest.json`](../art/lab/character-studio/manifest.json)
- Browser check output: [`art/lab/character-studio/browser-verification.json`](../art/lab/character-studio/browser-verification.json)
- Phase F roadmap (F2–F6 boundaries): [`docs/character-studio-modular-parts.md`](character-studio-modular-parts.md)
- Asset harvesting track (H0–H2): [`docs/generated-asset-harvesting.md`](generated-asset-harvesting.md)

## Code map — what changed

### Rust authority (`tools/character-studio/src/`)

- **`parts.rs` (new, ~1,790 lines):**
  - `PARTS_SCHEMA_VERSION = 1`; bounded size constants for MHCLO/OBJ/MHMAT and
    vertex/UV/face counts.
  - Strict independent parsers for MHCLO, OBJ (reusing `src/obj.rs`) and the
    supported MHMAT subset: header metadata/license, weighted/direct vertex
    bindings, signed coefficients bounded `[-10, 10]` with sum ≈ 1, offsets,
    per-axis `x_scale`/`y_scale`/`z_scale` refs and `z_depth`, inclusive
    `delete_verts` ranges, `obj_file`/`material`/optional sidecar paths,
    finite values, basemesh `hm08`.
  - Path confinement (`confined_path`: relative only, no `..`/slash escape,
    extension allowlist, file-length bounds) and explicit license validation
    (manifest and MHCLO comment must agree; unknown/missing license rejected;
    never defaults to CC0 beyond a manifest with explicit CC0/CC-BY*).
  - Explicit render-vertex map `(position vertex, UV)` preserving OBJ seams,
    triangle conversion, smooth normals.
  - Fitting `fit_vertex_positions`: weighted sum of unposed morphed canonical
    base/helper positions plus scale-adjusted offsets:
    `fitted = sum(w_i * P_i) + (-dx*x_size, dz*z_size, dy*y_size)`, where
    `x_size = |Δx|/x_scale`, `y_size = |Δz|/y_scale`, `z_size = |Δy|/z_scale`.
  - Weight transfer through the same mapping from canonical rig weights
    (body exact source weights; helper/helper-tights canonical nearest-body
    weights), merged and normalized; current blouse result is 1,810/1,810
    weighted, max 5 influences, sums `0.99999996..1.00000004`, no weights on
    nondeforming joints. Note `MAX_INFLUENCES` parser bound is 64; actual
    current blouse max is 5; GLB trims to strongest 4.
  - Non-destructive mask: a visible body triangle is masked iff all 3
    canonical vertices are in MHCLO `delete_verts`. Stores masked render
    triangle IDs and masked body source-face IDs; body mesh/topology/helpers
    are never modified.
  - `PartLibrary`: loads every part directory sorted, rejects duplicate IDs and
    invalid assets (whole load errors rather than silently substituting);
    collects missing-texture/invalid-texture warnings; validates state part
    instances (`version == revision`, `visible` bool, `#RRGGBB` tint,
    `wireframe`, `apply_body_mask`, unknown fields rejected); evaluates visible
    parts + mask union; exposes rest-fit positions for local playback.
- **`assets.rs`:** loads `PartLibrary` from `tools/character-studio/assets/parts`
  (or `CHARACTER_STUDIO_PARTS_DIR`) after rig/animation loading; surfaces part
  warnings through the asset pack.
- **`morph.rs`:** `Evaluation` now carries `modular_parts` and `body_mask`;
  canonical body positions/normals/bounds stay unchanged by parts; parts are
  fitted from unposed canonical positions and then skinned once with the same
  fitted/solved rig; legacy `parts` boolean preview entries still accepted.
- **`api.rs`:**
  - `GET /api/parts`, `GET /api/parts/<id>`, `GET /api/parts/<id>/texture/<kind>`
    for `diffuse|normal|ao` (404 plus explicit missing diagnostic when absent;
    no path input from URL).
  - `/api/evaluate` and `/api/v1/evaluate` include `modular_parts` + `body_mask`;
    part geometry stays canonical basis; invalid states return 422.
  - `POST /api/rig/playback-bind` appends per-part fitted canonical rest
    positions after body positions; metadata `parts[].data_byte_offset` is
    relative to the base-positions start. Existing local playback consumers
    use `base + data_byte_offset`.
  - `/api/export?format=glb` adds part/header reporting:
    `X-Character-Studio-Modular-Part-Count`,
    `X-Character-Studio-Part-Four-Influence-Max-Error-M`; existing body/GLB
    headers retained.
  - Health/manifest include `modular_part_ids`/`modular_parts`; `main.rs`
    `--manifest` includes `parts` library metadata.
- **`glb.rs`:**
  - Filters fully masked body triangles out of body primitive index buffers
    while preserving material groups; body render vertices stay in the
    position accessor.
  - Appends visible part meshes as separate skinned mesh nodes
    `Part:<part_id>` sharing skin 0 / the 66-joint skeleton/inverse binds, with
    one tinted material per part (`part_<part_id>`), UVs, `JOINTS_0`/`WEIGHTS_0`.
    Part material uses instance tint (sRGB→linear) and metadata roughness/metal/
    opacity/double-sided.
  - Truncates full Rust authoring weights to normalized strongest 4 for GLB
    and computes per-part four-influence error at the evaluated pose; records
    part metadata in node extras and `GlbReport`.
- **`lib.rs` / `main.rs`:** export `parts` module; add parts summary to manifest.

### Browser (`tools/character-studio/web/`)

- **`app.js`:**
  - Boot fetches `/api/parts`; normalizes legacy/part state (`normalizeParts`);
    default state has no modular part instances.
  - Modular panel create/equip/unequip, tint, wireframe, body-mask toggle,
    mask overlay, reset/unequip all, diagnostics; undo/redo and save/load use
    the same state validation path.
  - Part meshes/materials created from library summaries; async texture load
    (missing texture marks row and reports through diagnostics/warnings, no
    substitute texture).
  - Static evaluation applies Rust canonical part positions/normals to
    Three.js geometry in viewer basis `(-x, z, y)`, matching
    `fillViewerGeometry` used by the body.
  - Body mask rebuilds body index buffer from unmasked triangles; overlay mesh
    shows masked triangles in wireframe without touching canonical body.
  - Local playback (`solveAndApplyLocalParts`) skins fitted part base positions
    with shared bind matrices/weights from `/api/rig/playback-bind`, computes
    smooth normals, and stores viewer-basis geometry while keeping
    `lastEval.modular_parts` in canonical basis for Rust-parity checks.
  - Test/debug getters: `getParts()`, `getPartViewState()` (visible, triangles,
    renderVertices, finite, tint, wireframe, textureLoaded, samplePosition,
    viewer bounds, mask overlay/body counts, diagnostics).
- **`index.html`:** Modular Parts (Phase F1) panel markup.

### Asset and offline tooling

- **`tools/character-studio/assets/parts/cc0_elegant_blouse/`:**
  - Tracked derived text asset: `cc0_elegant_blouse.obj` (1,810 verts,
    2,026 render verts after UV seams, 1,732 quads / 3,464 tris),
    `.mhclo` (1,810 correspondence rows, original scale refs, derived
    `delete_verts` 3,229), `.mhmat`, `part.json`, `README.md`.
  - Provenance: installed MPFB 2.0.18 CC0 `female_elegantsuit01` (explicit
    September 2020 CC0 header; source untouched). Upper long-sleeved component
    isolated; omitted source skirt; mask restricted to raw MH `y >= 1.2`
    safety margin above the hem to avoid mask holes while arms (raw y ≥ 2.1)
    stay covered.
  - Local copied texture PNGs are intentionally ignored by Git (global
    `*.png`); if absent, loader emits missing-texture diagnostics and never
    silently substitutes.
- **`art/lab/character-studio/tools/derive_mpfb_part.py`:** reproducible
  derivation; preserves source, copies local textures, writes OBJ/MHCLO/MHMAT
  and prints source hashes.
- **`mpfb_part_oracle.py` + `compare_part_oracle.py`:** offline Blender/MPFB
  2.0.18 clothing-fit oracle and Rust API comparison.
- **`browser_verify.js`:** 117-check Playwright suite; Phase F1 block covers
  metadata, equip/fit/texture, viewer-space bounds/torso placement, tint/
  wireframe, mask toggle/overlay/diagnostics, mask-above-hem margin, shoulder
  pose, tall/slender refit, dark-elf preset, walk local-skin parity vs Rust,
  unequip, save/load, equipped GLB download.
- **`export_phase_d_glb.py`:** added `--part <id> --prefix <prefix> --tint`;
  body-only defaults remain. **`verify_glb_roundtrip.py`:** supports body +
  optional separate part meshes, masked body triangle/vertex checks, shared
  66-bone skeleton, weights ≤4, UV/material checks, `--part-tolerance` for
  strongest-4 truncation.

## Contracts and invariants to review

1. **Basis conversion**
   - Rust canonical: metres, `+X` anatomical right, `+Y` forward, `+Z` up.
   - Three.js viewer: `(-x, z, y)` for both positions and normals. This must
     be used consistently for body, static part updates, and local playback.
   - glTF: canonical→glTF proper rotation `(-x, z, y)` (Y-up); UV `v_gltf =
     1 - v_obj`; Blender importer frame `(-x, -y, z)` expected by verifier.
2. **Part fitting** happens on unposed morphed canonical geometry (including
   helpers) before any pose/skinning; never refit on already posed vertices.
3. **Weights** are transferred from canonical rig weights through MHCLO
   correspondence, normalized, nonnegative in output, no weights on root/leaf/
   nondeforming joints; helper references use validated nearest-body
   canonical helper weights.
4. **Mask** is canonical triangle-ID based, non-destructive, unioned across
   equipped masked parts; disabling mask restores all body triangles;
   diagnostics/overlays still work with masks off.
5. **State** persists part selection/config by ID/revision + tint/wireframe/mask
   toggle; legacy saves without `parts` remain valid. Unknown parts, bad tint,
   wrong revision, bad field types, and unknown fields are rejected.
6. **Export** must not duplicate skeleton/morph masters; parts are separate
   skinned meshes referencing the same skin/joints/inverse binds; full Rust
   weights remain authoritative, GLB carries normalized strongest 4 and
   reports the error.

## Verification snapshot

Run from repo root with server on `127.0.0.1:8787`:

```sh
cargo test -p character-studio --offline
# 5 unit + 20 integration tests pass (latest run: 20/20 integration).
cargo clippy -p character-studio --all-targets --offline -- -D warnings
cargo fmt --all -- --check

bun art/lab/character-studio/tools/browser_verify.js
# 117/117 checks pass, 0 console/page errors; updates
# art/lab/character-studio/browser-verification.json and preview PNGs.

blender --background --python art/lab/character-studio/tools/mpfb_part_oracle.py -- \
  --output art/lab/character-studio/out/oracle/f1_blouse_oracle.json
python3 art/lab/character-studio/tools/compare_part_oracle.py \
  --url http://127.0.0.1:8787 \
  --oracle art/lab/character-studio/out/oracle/f1_blouse_oracle.json

python3 art/lab/character-studio/tools/export_phase_d_glb.py \
  --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb \
  --part cc0_elegant_blouse --prefix f1_ --tint "#E8D8C8"
blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
  --glb art/lab/character-studio/out/glb/f1_neutral.glb \
  --state art/lab/character-studio/out/glb/f1_neutral_state.json \
  --url http://127.0.0.1:8787 --tolerance 0.0001
# repeat for f1_test_pose.glb/f1_test_pose_state.json
```

Measured evidence at `e23541d`:

- **Part load:** 1,810 verts / 3,464 tris / 2,026 render verts / 1,810
  mappings; weights 1,810/1,810, max 5, 0 unweighted; mask 4,016 / 27,596
  visible body triangles, 2,006 source faces, 3,229 deleted base vertices;
  mask hidden minimum z `0.8896 m` vs blouse hem `0.8645 m` (+2.5 cm margin).
- **MPFB 2.0.18 oracle parity:** base body max error `5.98e-7 m`, garment max
  `5.99e-7 m`, garment bounds max diff `2.38e-7 m` (tolerance `1e-4 m`).
- **Multi-body/pose Rust tests:** human female, dark elf female, human male,
  tall/slender and short/stocky across rest, shoulder lift, elbow bend, hip
  flex, walk t=0.25 s; finite positions/normals, 66 joints, mask 4,016.
- **Rust F1 tests:** `phase_f1_mhclo_part_fit_weights_mask_deformation_and_glb`,
  `phase_f1_part_library_rejects_invalid_assets_explicitly`,
  `phase_f1_http_parts_textures_bind_playback_evaluate_and_glb`.
- **GLB export (F1 checkpoint snapshot; post-F1 textured export is 6,055,768
  bytes neutral / 6,055,748 bytes posed with embedded diffuse/normal/AO PNGs):**
  neutral `1,157,876` bytes, test pose `1,157,856` bytes;
  2 meshes / 5 materials / 68 nodes; masked body 23,580 tris; part 3,464 tris;
  header part four-influence error `5.1e-8 m` neutral / `2.62e-4 m` test pose;
  body four-influence error `1.43e-7 m` neutral / `2.19e-5 m` test pose.
- **Blender 5.3 headless roundtrip:** neutral: 66 bones, 2 skinned meshes,
  body 13,047 imported verts (all 15,063 positions in GLB accessor; Blender
  prunes unreferenced masked verts) / 23,580 polys / 4 materials, part 2,026
  verts / 3,464 polys / 1 material, UV layer each, weights sum
  `0.9999999..1.0000001`, max 4 influences, 0 unweighted/nonweighted;
  body max error `4.26e-7 m`, part max `3.59e-7 m`. Test pose body max
  `1.59e-6 m`, part max `2.62e-4 m` (strongest-4 truncation). Legacy Phase D
  body-only GLB roundtrip still passes (`4.77e-7 m`).
- **Browser:** 117/117 checks; F1 screenshots in
  `art/preview/character-studio/f1_blouse_*.png`; local walk playback part
  geometry parity vs Rust at same pose: positions/normals max diff `0`.

## Known edge cases, limitations and review questions

These are honest gaps/risks to review rather than claims of completeness:

1. **Owner visual edge cases remain in F1.** The blouse is an engineering
   baseline, not the target production shirt. Open hem/collar/cuff edges,
   single-sided authored material (MHMAT `backfaceCull`), sleeve/shoulder/
   elbow folds, and skin/garment clipping under extreme poses are not solved
   by skinning + mask. F3 owns formal clearance/corrective work; a different
   production garment will need its own fit/clearance/weights/mask review.
2. **Mask is per-asset heuristic + discrete triangles.** Policy hides a body
   triangle only when all 3 vertices are in the derived `delete_verts`. The
   blouse's raw-y `1.2` margin is asset-specific; changing the garment or
   body extremes may expose holes or leave body visible where the garment is
   open. Multi-part mask combines by union of triangle IDs; source-face count
   currently uses `max` rather than a union/sum metric, and layer/slot conflict
   rules are not yet enforced because only one part exists.
3. **No collision/cloth/correctives.** Skinning only; no signed clearance
   diagnostics, collision proxies, corrective morphs, twist helpers, cloth
   solver, or secondary motion. Mask toggle/overlay are visual diagnostics,
   not collision proof.
4. **Influence truncation.** Rust authoring transfer retains full entries
   (current blouse max 5; parser cap 64); GLB clips to normalized strongest 4
   and reports `2.62e-4 m` max part error at the test pose. Check whether a
   future export should retain >4 influences via multiple sets or enforce a
   lower authoring cap.
5. **Textures/provenance.** PNGs are local ignored files; a fresh clone has
   no textures (loader explicitly reports missing) and the blouse renders
   untextured until the CC0 PNGs are copied. Derived asset is only the upper
   component of `female_elegantsuit01`; source skirt is omitted.
6. **Part-state UX/contracts.** Preset application resets `parts` while body
   preview buttons preserve them; legacy preview boolean and new part objects
   share `state.parts`. `normalizeParts`/`parse_instance` are strict
   (unknown fields/revisions rejected), which is intentional but should be
   reviewed against future migration/layer needs.
7. **Failure policy.** Any invalid part makes `PartLibrary::load` fail the
   asset pack load (explicit rejection rather than partial library). Review
   whether future libraries want skip-with-diagnostic behavior for one broken
   optional pack item versus strict fail; current F1 tests assert explicit
   rejection.
8. **Browser/local playback.** Viewer basis conversion is easy to regress:
   static evaluation and local playback both convert canonical→viewer while
   preserving canonical `lastEval` for parity. Getters/diagnostics and
   screenshot checks cover bounds/torso position, but review the live
   `lastEval.modular_parts` buffer reuse and async bind refresh edge cases.
9. **Manifest/grep hygiene.** `.gitignore` now explicitly un-ignores derived
   `assets/parts/**/*.obj` while source OBJs/PNGs stay ignored; verify this
   pattern is intended for future parts.
10. **Offline oracle path.** `derive_mpfb_part.py` and the oracle scripts use
    the local installed MPFB 2.0.18 data path; they are reproducible here but
    not portable without adjusting those paths. Runtime never requires
    Blender/MPFB.

### Suggested reviewer focus

- Parser strictness/bounds/path+license rejection and any malformed-but-
  accepted MHCLO/OBJ/MHMAT input.
- Correctness of scale/offset basis mapping and weight transfer, especially
  helper references and signed correspondence coefficients.
- Mask boundary math and multi-part mask semantics.
- State validation/defaults/backward compatibility and browser/server
  agreement on part schema.
- GLB primitive/accessor/index/skin correctness, body mask filtering,
  material/tint handling, and four-influence reporting.
- Local playback part skinning parity, basis conversions, and bind refresh
  behavior.
- Whether tests adequately cover malformed assets, feature-combination
  matrix (body × pose × part), and regression cases around the mask/hem and
  viewer-basis fixes.
