# Equipment Studio / surface-conforming construction evidence (updated 2026-12-23)

Developed directly on `main` in the single primary checkout under D51; no
branch/worktree/duplicate checkout, new Studio, separate source checkout,
VPS/deploy or canonical asset/body/rig/animation edit.

## Whole clip set, before and after

`clip-sweep/` holds [before](clip-sweep/before.json) (10099d6, with contacts split into
body self-contact and equipment conflicts) and [after](clip-sweep/after.json) for six bodies in two outfits: pairs, depth and
fit depth per clip, equip and sweep times, arm angles.
[Walk](clip-sweep/walk-front.jpg) and [attack](clip-sweep/attack.jpg) show the default outfit with the
source clip above and the corrected one below; look at the hands beside the hips and the
raised arm beside the head. [Page](clip-sweep/equipment-studio.jpg) after **Check all clip samples**.
Full plate in guard, walk and attack on the [owner](clip-sweep/plate-owner.jpg),
[female](clip-sweep/plate-female.jpg), [heavy female](clip-sweep/plate-heavy-female.jpg) and
[male](clip-sweep/plate-male.jpg) bodies. Look at the shield forearm beside the breastplate, the
gorget under the chin and whether the two shoulder caps match.
Remake with the `clip_sweep_report` example and `clip_sweep_verify.js` and
`plate_fit_sheet.js` in `art/lab/character-studio/tools`.
[Interpretation](../../../docs/procedural-tailoring.md#clips-and-the-arms). Not reviewed by the owner.

## Experimental tailoring comparison (D54)

[Anatomical trousers and boots](anatomical_lower.jpg) shows the owner
character wearing the four-layer articulated assembly. Chromium authoring
captures: front, side, back and boot detail; outfit, two walk poses and attack.
Look at the saddle crease and the left hand crossing the hip.
[Measurements](anatomical_lower_smoke.json) include the original fighter
comparison (`old`), customized owner with and without hair and four stock
presets. The two new JSON recipes are original project engineering fixtures.
Their file hashes, body hashes and derivative hashes are in the measurements.
These use the existing owner character, LAS66 rig and stored CS-07 motion.
Retain the recipes and review evidence; regenerate GLBs on demand.

[Articulated plate](articulated_plate.jpg) shows the same character with
linen, gambeson and mail beneath `articulated_plate.json`. Top: front, side
and back. Bottom: walk, guard and attack. Inspect the large open sides,
clearance behind the shoulders and the unfastened panel edges. The engineering
fixture has no buckles or side straps. [Sweep and export](articulated_plate_smoke.json)
measure the Studio assembly and its separately reduced GLB.

[Contact sheet](tailoring.jpg) from Chromium on loopback, using the same
owner character and the four `tailored_*.json` fixtures. Top: linen front,
side, back, walk. Bottom: attack, shoulder detail, all four at rest, all four
at 0.60 s of sword attack. The last frame shows the plate clipping through
the soft layers. These are authoring previews. [Smoke data](tailoring_smoke.json)
records separate GLB index counts, rig, clips, reduction metadata and motion
peaks. [Reproduction, accounting and interpretation](../../../docs/procedural-tailoring.md).
Keep the JSON inputs and these review artifacts. Regenerate derived GLBs on
demand. No production promotion.

## Default demonstration: owner dark elf linen tunic

Default `/equipment-studio` demo: owner `dark_elf_female` config +
`tools/character-studio/assets/equipment_studio/fixtures/dark_elf_linen_tunic.json`
(revision 3, `clothing.dark_elf.linen_bodice`). The existing bodice shell is
preserved; the two hand-authored rail-panel shoulder straps that sank into the
skin are replaced by `surface_conforming_strip` components:

- `left/right_upper_bust -> left/right_shoulder_top -> left/right_upper_back`;
- 28 mm width, 3 mm clearance, 1.5 mm thickness, 9 columns, 48 rows,
  inherited LAS66 body skin weights (`rig.mode: inherited_body_weights`);
- 1,724 triangles per strap; 12,408 total with the 8,960-triangle bodice;
- rest body/equipment intersections: **0** for bodice and both straps;
- fitting (`conform_clearance`): 651 vertices moved per strap (max 0.100 mm),
  minimum clearance 2.900 -> 3.000 mm, 0 intersections/below-clearance after;
- Studio raw animation samples (per-component report): neutral idle 0; walk
  @0.233 s **74 on unchanged bodice shell, 0 on both straps**; guard 74
  bodice/0 straps; sword attack @0.40 s 163 (bodice 132, right strap 31).
  Rest/closeup/walk screenshots confirm straps remain on the shoulders without
  sinking; owner visual review is still required.

New screenshots: `studio/surface_tunic_rest.png`,
`studio/surface_tunic_shoulders_closeup.png`,
`studio/surface_tunic_walk.png`, `studio/surface_tunic_diagnostics.png`,
`studio/surface_tunic_restored.png`, `studio/surface_tunic_final.png`.
Earlier `equipment_studio_*.png` screenshots are preserved from the initial
Equipment Studio checkpoint (plain tunic/bracers fixtures) as history.

## Implementation/artifacts

- `crates/assetgen/src/body_surface.rs`: optional evaluated `BodySurfaceContext`,
  BVH nearest-surface queries, skin-graph surface path, `surface_conforming_strip`
  construction, inherited LAS66 weights, clearance fitting pass.
- Schema/validation/recipe/generator/rigging updates for
  `surface_conforming_strip`, `fitting {mode, clearance_mm, max_iterations,
  smoothing_iterations}` and `rig.mode: inherited_body_weights`; existing
  measurement-only recipes/geometry remain compatible.
- Equipment Studio passes selected evaluated body context, reports body-aware
  component/fitting data, per-component clipping breakdown and rejects
  unresolved conforming clearances while preserving previous assembly.
- Docs: `docs/asset-generator.md` (surface-conforming section),
  `docs/equipment-studio.md`, `docs/equipment-studio-anatomy-v1.md`.

## Smoke/validation

- `studio_smoke.json` — headless Chromium Equipment Studio interaction smoke:
  default tunic rest 0 pairs/fitting reports, walk playback, views/closeup/
  orbit/zoom, modes/body-mask reversible, diagnostics overlays, adding
  independent bracer fixture, torso strap clearance edit 3->4 mm changing only
  torso (forearms untouched, new min clearance 4 mm/0 pairs), failed edit
  preserving previous piece, material override, hide/show/unequip/requip/
  remove/restore two-piece baseline, failed+valid character drops, final
  restoration to one-piece default, anatomy/report/GLB/bundle APIs; zero
  browser errors (expected 422 validation rejections logged separately).
- `all_studio_smoke.json` — all five Studio pages pass with zero errors.
- `validation_summary.json` — fmt pass, strict workspace Clippy pass, workspace
  tests **374 passed / 0 failed / 2 ignored**, 8/8 zones valid, release Studio
  rebuilt/restarted on 127.0.0.1:8787 (health 0.0.7 ok).
- New tests: `crates/assetgen/tests/surface_conforming.rs` (synthetic evaluated
  sphere: clearance/weights/zero intersections/missing context/fitting
  detect+reject/schema validation), `body_surface` closest-point unit test,
  `tools/character-studio/tests/surface_tunic.rs` (owner tunic rest/fitting/
  weights/modes), updated Equipment Studio backend/HTTP tests.

## Limits / owner review stop gate

Route-based `surface_conforming_strip` only (no general surface patches yet);
identity transform/no frame/no same-component decorations; fitting is geometric
clearance validation, not animation/cloth simulation; raw animation body
intersections are reported honestly; no complete outfit, artistic acceptance,
canonical promotion, VPS/deploy or runtime integration. Existing plain
tunic/bracers fixtures remain available. Stop for owner review of the tunic
straps in rest/walk and the surface-conforming/fitting behavior.
