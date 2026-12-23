# Character Studio — Phase F: modular clothing, hair and secondary motion

> **Fallback/historical note (2026-12-19):** Character Studio remains the
> authoring tool for the approved native real-time 3D characters (D42,
> [native 3D runtime](native-3d-runtime.md)); its earlier renderer-choice wording
> (D31/sprite-or-3D-open) is historical. F2 awaits [owner review](#f2-review).
> F3–F6 remain gated. Artistic hair/clothing generation remains paused.


**Production follow-up (2026-12-21):** [MEC](modular-equipment-production.md) builds on these fitting, immutable topology, mask and deformation contracts; initial two-fixture extraction/coverage proof only. No replacement of Phase F or production art acceptance.

Owner-approved documentation request, 2026-12-18. This is a staged prototype
handoff, not an implementation claim or permission to change the game.
Complete the current Phase E animation work before starting F. Read
[Character Studio](character-studio-prototype.md), [humanoid rig](humanoid-rig-standard.md),
[motion capture](mocap-prototype.md), AGENTS.md and the current local results.
The user's goal is clothing and hair that behave like separate physical
materials, not painted-on body textures, while retaining one reusable
character and motion library. Native real-time 3D characters are now the approved primary direction (D42);
the lab also retains legacy offline sprite baking as a fallback option.

## 0. Baseline and boundaries

Preserve the local working branch, Phase D checkpoint 55bfb90 (owner-reported
local commit), and subsequent Phase E work. Do not reset, overwrite or
force-push. Reconcile documentation with the newer local checkout instead
of replacing local results with older main-branch records.
The Phase D report describes 65 source Mixamo joints plus one nondeforming
motion root, 52 weighted bones, 13 leaf/observation markers, exact hm08 body
face-index correspondence, LBS skinning and working skinned GLB export.
Owner visually reviewed the core rig and found it good so far; final
deformation quality, fitted parts, IK and secondary simulation remain open.
Treat those numbers as reported local evidence; inspect actual code/spec
and current tests. Keep canonical vertex identities, hidden helper geometry,
base rig names/hierarchy and source animation files intact. No fixed
character skeleton modifications for every hairstyle or garment.
Phase F is a development-tool experiment. No gameplay, collision authority,
networking, production renderer, Rust/Vulkan architecture changes, or
runtime simulation commitment. No new cloud dependencies. Keep Rust the
geometry/simulation authority, browser a preview/control client. Blender
may be used offline for asset authoring, parity checks and cloth references,
not required to run the editor. Work in small local commits, preserve
results, obey AGENTS.md test and GPU safety rules, report failures.
Do not push local branches unless owner authorizes.

## 1. Separate fit, primary deformation and secondary motion

Every part has an immutable source mesh with stable topology, materials
and fitting data. Instantiate it for the character's current morphology;
evaluate it through the current body pose; optionally solve dynamic motion
afterward. Never fit a garment independently to a new AI image each frame.

| Mode | Suitable examples | Behavior |
|---|---|---|
| Rigid attachment | Helmet, breastplate, weapon, solid jewelry | Transform by named joint/socket and optional articulated pivot; no bending |
| Skinned | Fitted tunic, trousers, boots, gloves, leather, chainmail | Follow shared skeletal deformation, with corrections if needed |
| Secondary chains | Ponytail, braid, straps, hanging pouches, loose sleeves, robe panels | Driven by body motion plus damped secondary motion, collision proxies |
| Cloth | Loose cloak, skirt, long robes, flowing fabric | Pinned zones plus constrained flexible surface; inertia, gravity and collisions |

Mode is per part or region; a garment may have a skinned torso and
simulated hem. A pauldron may pivot at a shoulder while remaining rigid.
Do not model armor as elastic cloth or assume all hair strands need their
own physical solver. Use grouped hair locks/cards/meshes and chains.
Fitted/skinned alone does NOT provide cloth collisions, wrinkle simulation
or momentum. A loose sleeve needs space for elbow bending; a body mask
cannot fix self-intersection, cloth-to-cloth clipping or exposed seams.

## 2. Part library and persistence

Versioned records (suggested fields, use actual local schema):
- part_id, revision, display_name, category, slot(s), compatible anatomy,
  asset-pack ID/topology fingerprint, source and license manifest.
- mesh/UV/material slots, fitting method, source vertex correspondence,
  scale/offset rules, optional custom skin weights, body coverage mask,
  layer/priority and conflicts, fit limits and supported body range.
- socket/attachment local transform (for rigid pieces), optional namespaced
  extension joints/chains, parent semantic joint/socket, binding and
  optional constraints; no collisions with base joint IDs.
- deformation mode, pinned region/anchor IDs and simulation profile;
  optional corrective morph IDs with drivers and applicability.
- material parameters: base color/texture, roughness, metallic,
  opacity/cutout where needed; distinct from dynamic fabric properties.
  Optional fabric presets are authoring defaults, not measured material
  constants. Store physical quantities/units, solver settings and bounds.
- instance overrides: part ID/version, compatible tint/material choice,
  fit overrides, permitted local transform, physics profile.
Character saves reference parts by IDs and version, not duplicate bodies,
and retain old saves with empty parts. Validate schema, finite parameters,
missing assets and incompatible slots. Do not silently substitute a
different outfit or hide missing texture errors. Use versioned IDs and
explicit migrations. Keep original part meshes and full authoring weights;
optional export simplification is separate and recorded.
Store source assets only if licensed and authorized; record provenance
per mesh, correspondence, texture and weights (community assets are not
automatically CC0). Local-only cache/generated output ignored. No GPL
implementation copied into the independent Rust tool.

## 3. F1 — fitted garments, MHCLO import, masks

Start with one real long-sleeved tunic, not the rough Phase C shell.
Prefer an existing suitable licensed MakeHuman/MPFB garment or author an
original mesh in Blender/MakeClothes offline. Require actual geometry,
UVs and correspondence data; no fake sliders or painted-on garment.
Read the pinned asset version and public formats:
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/fileformats/mhclo.md
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/fileformats/weights.md
- https://github.com/makehumancommunity/mpfb2/blob/master/docs/ui/create_assets/makeclothes.md
- https://static.makehumancommunity.org/mpfb/docs/assets/concept_clothes_hair_bodyparts.html
Use these references to implement independently; confirm parity against
the installed MPFB version (Phase D reported 2.0.18). Do not assume master
documentation exactly matches local assets.

Implement strict, bounded parser for MHCLO + OBJ + supported MHMAT subset.
Validate asset/basemesh identity, mesh vertex order/count, all reference
indices and mapping rows, finite coefficients/offsets and path confinement.
Support direct vertex references and weighted three-vertex bindings;
honor per-axis scaling references and coordinate/unit conversion. Fit in
the documented source basis (or equivalent canonical transform verified
against MPFB), before skinning. Conceptually, fitted position is weighted
sum of morphed canonical positions plus source offset adjusted by the
asset's scale rules. Don't assume offsets are along normals or all scale
uniformly; handle actual format. Preserve original OBJ corner/UV mapping
and explicit render-vertex map at seams. Read delete_verts inclusive ranges
and z_depth/layer metadata; document any unsupported records, and reject
incompatible assets explicitly. Support valid section boundaries/comments
and optional weight sidecars if used; don't reproduce upstream parser
defects such as silently assuming unknown license is CC0. Validate asset
paths and licenses independently.

Fit using unposed morphed body geometry (including helpers). Map garment
weights using the same correspondence, interpolating the referenced
canonical body weight distributions then merging/normalizing per joint.
For mappings to helpers, verify anatomical coverage; don't rely on
arbitrary nearest weights around fingers, opposite legs or overlapping
surfaces. Use validated custom weights if provided; resolve source joint
names through actual rig aliases. Rigid attachments use one explicit
joint/socket transform, not blended body weights. No second skinning pass
on positions already posed. Verify inverse binds and shared skeleton
reference; no weights on nondeforming root/leaf/control joints. Full weights
remain authoritative; compare strongest-four export variant on actual
posed parts.

Mask fully covered body regions non-destructively by canonical face IDs
derived from delete_verts/coverage data, with a documented face inclusion
policy and boundary review. Body and helpers still exist for fitting,
skinning and collision even when not rendered. Combine masks by equipped
part and layer; removing a part restores its coverage unless another
part still covers it. Do not hide exposed skin at neckline, sleeve cuffs
or openings, or hide skin under transparent fabric. Layer conflict rules
must be explicit; z_depth is metadata, not permission to turn off 3D depth
testing. Show mask toggle and coverage diagnostic overlay; collision
diagnostics must also work with masks disabled. No permanent deletion
or topology changes to canonical body. Prefer conservative mask over
large holes. Garment-to-garment fitting/clipping is a separate check.

Browser F1: part picker, equip/unequip, material tint, visibility, wireframe,
mask toggle, orbit and close-up, fit diagnostics, reset and save/reload.
Preview neutral, elbow bend, shoulder lift, crouch and walk on at least
female human, dark elf and one different proportion (tall/slender or
stocky). Check actual posed sleeve and knee clearance, not just bind pose.
Compare garment rest fit against installed MPFB offline for same input
shape with measured vertex max/RMS error; record basis and tolerance.
Export body and garment as distinct mesh nodes referencing one compatible
joint hierarchy/skin (separate skins if necessary with same joints and
correct inverse binds). Do not duplicate skeleton, morph masters or bake
a garment into body geometry. Round-trip skinned GLB in Blender for neutral
and posed states. Verify weights, UVs, materials and body masks.
Gate F1: working fitted tunic visible in browser, preserved body identity,
deterministic fit, separate mesh, sensible deformation across shapes,
unequip restores body, reproducible saved configuration and GLB evidence.
Owner reviews actual motion; note remaining clipping honestly.

## 4. F2 — hair and rigid equipment

Add one fitted hair mesh or scalp/cap plus long ponytail mesh in static
or primary-skinned mode first. Hair root/cap follows head and morph shape;
test pointed ears and head-size variations. Keep hairline fitted and avoid
covering eyes/ears inadvertently. Hair tint is separate from skin. Alpha
cutout/material handling must be explicit and inspected from back and side.
Add one rigid proxy (e.g. bracer or belt pouch) and socket-bound hand prop
using existing reference-derived socket data. Correct local orientation,
scale and offsets for morphed body; test wrist twist and bending.
Separate rigid plates by anatomical pivot when articulation is needed;
do not deform them with inappropriate cloth weights. Provide preview
of socket axes, editable bounded transforms and collision visibility.
Gate F2: independently equip/unequip/tint parts; preserve body/clip;
correct orientation, no unintended deformation, save/export and restore.
Do not implement a full armor inventory or weapon gameplay.

### F2 review

**2026-12-19 · `wip/character-studio` · `checkpoint-character-studio-f2`.**
Partial owner visual review recorded below; fitting acceptance remains open. The parent is the functionally accepted CA3
actor-facing checkpoint `1c3bf16`. This is original geometry generated by
[`attachments.rs`](../tools/character-studio/src/attachments.rs). The two
experimental bobs, their evidence, the blouse, imported animation files and
the rig assets are unchanged. The Gemini variants had crown openings and
the platinum fringe sat away from the forehead. Neither is a geometry source.

| Part | Existing socket / weighted parent | Bind fit |
|---|---|---|
| Swept ponytail | `socket_headgear` / Head | Fixed reference scalp triangle IDs and barycentric coordinates, refitted on the morphed head |
| Wrist bracer | `socket_shield.R` / RightForeArm | Taper using two forearm sections, 45–88% of bone length |
| Belt pouch | `socket_hip.R` / Hips | Right waist vertex 4276, tangent toward 4275, pelvis up |
| Sword proxy | `socket_grip.R` / RightHand | Palm depth, handle along local Y, guard beyond fingers |
| Shield proxy | `socket_shield.L` / LeftForeArm | Disc and mount, face along socket +Z |

The scalp is a closed return shell with 80 samples per ring, 19 rings
per side and a single pole per side. The separate closed tail overlaps
the occipital surface at the tie. Its 18 root-to-tip `[first,count]`
rings are stable indices for F4. No extra bones, dynamics or cloth.
The combined part is 3,556 vertices and 7,104 triangles. No F2 part
removes body faces or changes canonical vertex IDs. Each vertex has one
unit influence. Fitting runs in unposed LAS metres; normal playback uses
`posed_parent × inverse_bind`. Animation Studio applies the authored
grip/aim delta from the raw socket once. Visual offsets do not change
CA3 target solving, collision volumes, timing or gameplay.

**Owner pass**

1. Open `http://127.0.0.1:8787/` and **Load JSON** →
   `art/preview/character-studio/f2/review.json`. Use **Face**, **Side**,
   **Back**, **3/4**; orbit above the crown and under the tie. Try **Full body**.
2. Under **Modular parts**, switch between the ponytail and either
   experimental hair to check replacement. Toggle the bracer, pouch,
   sword and shield separately. Use **Finish & transparency**: opacity
   0.48, cutoff 0 blends; cutoff 0.60 discards the whole part. This is
   uniform alpha without strand textures. Reset to inspect opaque hair.
3. Try **Placement & finish** (local XYZ ±100 mm, XYZ ±180°, uniform
   0.75–1.25), tint, metallic and roughness. **Reset adjustments** resets
   one part. **Unequip all** clears the part instances. Save and reload
   JSON. **Fit diagnostics**, wireframe and **Rig inspection → Socket
   proxies + XYZ axes** expose the raw mounts, surface and masks.
4. Use the walking preview body selector to retain parts across body
   changes. Test human and dark-elf male/female, short/heavy/muscular
   and tall/thin with all three head scales at the corresponding extremes.
   Check shoulder lift, crouch and right wrist rotation in Rig inspection.
5. Click **Animation Studio** in the editor for a snapshot in a new tab.
   The direct URL keeps the standalone demo. Inspect gaze and shield/weapon
   targets; in section 11 enter interactive preview, hold **D**, use
   **Space** to slash and **F** after recovery for shield guard. Toggle
   current shapes to compare the authored volumes with the visual meshes.

**Inspected evidence.** Tracked review directory `art/preview/character-studio/f2/`;
the generated fixture and JSON verification evidence are tracked under
`art/lab/character-studio/out/f2/` for this review.
The review harness re-renders the actual named browser meshes in fixed
orthographic views with the same lights. Framing tracks the part bounds.
Clay replaces the material only. `editor.png` and `animation.png` are
the normal UI. Full-resolution PNGs accompany these sheets:

- `scalp.jpg` and `clay.jpg`: closed crown in the six inspected bodies,
  ears and eyes visible, pointed ear tips very near the temple edge.
  The swept cap still reads as a smooth solid shape with a hard hairline,
  some uneven highlights and a pronounced bend below the tie. The tail
  stayed connected during gaze changes. `alpha.jpg` shows the interior
  overlap at partial opacity, particularly at the rear tie.
- `equipment.jpg`, `poses.jpg`, `neckline.png`: moving the guard beyond
  the fingers and shortening the pommel improved the initial wrist crossing.
  Fingers remain open. The sleeve breaks through the cuff in some poses
  and on wide arms; the blocky pouch tilts with the waist. The F1 collar
  and shoulder remain regression cases; no garment correction was applied.
- `actions.jpg`: walking, redirected gaze, right strafe at 0.8 m/s with
  layered attack and shield guard. During the slash the authored shield
  aim can turn the face across the forearm, exposing the hand through the
  disc. The sword can come close to the crown and pouch. Contact-window
  and segment labels differ: the 0.41 s attack sample is in windup, and
  0.73 s reports recovery with `in_strike` true. Review these before F3.

**Verification.** From the repository root with the release editor running:

```sh
bun art/lab/character-studio/tools/f2_review.js
python3 art/lab/character-studio/tools/f2_sheets.py
python3 art/lab/character-studio/tools/export_animated_glb_fixtures.py --f2 --url http://127.0.0.1:8787 --out art/lab/character-studio/out/f2
blender -b -t 4 --python-exit-code 1 --python art/lab/character-studio/tools/verify_animated_glb.py -- --dir art/lab/character-studio/out/f2 --url http://127.0.0.1:8787 --fixtures f2
```

The dark-elf male Walking fixture includes the blouse, modified cuff,
hair tint/alpha and all equipment. Rust reconstructs the posed GLB with
inverse binds and LAS→glTF `(-x,z,y)` conversion. Blender 5.3.1 verified the
66-bone hierarchy, single-parent vertex groups on the shared skin, material
values and posed positions for root-motion and in-place actions. Max sampled
errors: F2 parts 0.000876 mm, blouse 0.101 mm, body 0.313 mm. Root travel
1.463705 m / 0 m. Placements are baked into the bind vertices; extras carry
attachment and recipe metadata. Use JSON for editing. GLB does not reproduce
interactive targeting, attack logic or future secondary simulation.

Short release measurements (20 samples after four warmups, local machine):
varying height across five values with the saved outfit gave median/p95
0.463/0.685 ms summed across the five part evaluations, 4.36/5.62 ms
whole Rust evaluation. Equipped Chromium/SwiftShader local pose solves
measured 4.35/7.20 ms median/p95 in one run and 3.00/4.40 ms in the final
run, excluding draw and presentation. In Character Studio the short local
walk with a cuff scale edit used two binds (initial and refresh, 10.4 ms
for the refresh); local skinning median/p95 was 3.4/20.3 ms including warmup.
These samples do not establish a frame-rate budget.

The F2 browser check exercises replacement, removal, reset, saved overrides,
an equipment change during walking, dark-elf body changes during playback,
the handoff and composed animation. All six visible part meshes matched
Rust coordinates at the sampled walk and turned, targeted poses. Release
checks passed 132/132 Character Studio cases (the original 130 plus both
dark-elf walking previews) and 141/141 Animation Studio cases. The existing
40-edit benchmark measured Rust p95 2.32 ms and round-trip p95 64 ms.
Use a fresh server with a different `--animation-dir` for
each suite: the first imports a test clip, the second expects zero imports.
One shared-store run failed that precondition. Two runs missed browser
timing assertions (two animation frames during an async sweep; 14 callbacks
for 12 renders). The isolated Animation Studio rerun passed unchanged.

Workspace: 208 passed, 2 ignored, 0 failed; strict all-target Clippy,
formatting and Grey Hall validation passed. Release Vulkan `--demo` with
785 frames, 120 FPS cap, 120 s hard timeout and engine capture reached
sector 4, grounded at 0.60 m. The lamp was off at capture time; the HUD
and log confirmed the landing. No runtime code changed.

### F2 owner feedback — anatomical hair fitting follow-up

Owner visual feedback (2026-12-19, side-view screenshot): the procedural
ponytail has a reasonably shaped overall silhouette, but reads as clay rather
than hair. More importantly, neither the donor hairstyles nor the procedural
cap respects ear placement. This is a shared fitting deficiency, distinct
from surface/art quality. Preserve checkpoint `40112b1` and the subsequently
tracked review evidence at `e07ddf0`. F2 is an implemented attachment
foundation with partial owner review, not final artistic acceptance or a
claim that the owner tested every equipment/save/export case.

**Bounded follow-up (CS-02A): anatomically aware hair fitting.**
The owner subsequently authorized F2A only. [Implementation and review](#f2a-review)
follow the original requirements below. Fit acceptance precedes F4.
Donor reconstruction and production artwork remain deferred.

**Geometry-independent fitting clarification (2026-12-20):** finish F2A
within its existing scope; no restart or artistic rework is needed for the
sculpted-hair proposal. Separate fitted anatomy and semantic scalp/ear
surface frames, style coverage intent/attachment anchors/local clearance,
and visible hairstyle construction. The current exposed-ear ponytail is
a validation consumer, not mandatory geometry for all future styles.
Preserve its existing recipe and F4 tail correspondence. Do not hard-code
the reusable fitting policy to the 80-sample/19-ring cap, or build a full
hair authoring framework in F2A. Future grouped locks or donor meshes may
consume the same fitted-space contract with their own geometry and
style-specific diagnostics. [F2B](character-studio-appearance.md#short-swept-review)
uses the same fitting contract in a separately authorized geometry proof.

- Reuse the canonical hm08 vertex identities and fitted anatomical landmarks.
  Derive left/right ear attachment/root, upper tip, lower lobe, anterior and
  posterior boundaries, temple and surrounding scalp on the *morphed* head.
  Inspect existing landmark/ear morph data before selecting additional
  semantic surface anchors. Do not invent fixed universal ear coordinates
  or modify the base topology or 66-joint skeleton.
- Separate scalp conformity from the intended hair coverage. A versioned
  per-style fit profile may describe exposed ears, partial coverage, full
  coverage or tuck-behind-ear intent. These are candidate authoring modes,
  not a mandate to build four complete hairstyles. First prove an exposed-ear
  profile using the existing controlled ponytail, including pointed dark-elf
  ears; permit deliberate coverage only where the style declares it.
- Replace or adapt fixed angular temple/hairline boundaries relative to actual
  anatomical landmarks. Maintain continuous boundary geometry and scalp
  attachment when ear position, size or shape changes independently of head
  size. Use local scalp normals/tangent frames for offsets where appropriate,
  with consistent orientation and conservative clearance. Ear tips, lobes
  and root folds must not accidentally become scalp projection anchors.
- Use a small, region-specific ear clearance diagnostic against the actual
  morphed ear surface or a validated proxy. Distinguish legitimate hair
  coverage from unintended penetration, detached hair or gaps. Do not use
  an unsigned distance as proof of non-penetration, or a global signed
  distance from an open mesh as ground truth. Never hide an ear by deleting
  body faces, masking it without an authored intent, shrinking the ear, or
  inflating the entire hair cap. Preserve the scalp shell, winding, topology
  and tail attachment/ring correspondence where feasible; version any
  changed topology and keep the old asset/evidence reproducible.
- Fit in unposed LAS metres when morphology/style changes, then use normal
  head attachment and existing pose evaluation. Keep fitting distinct from
  F4 collision/secondary dynamics. Persist style/profile revision and any
  supported overrides, with backwards-compatible existing recipes and
  validated bind/GLB export. No separate browser-only fitting algorithm.

**Acceptance evidence:** compare the original F2 cap and revised fit in
matched front/side/rear/three-quarter and elevated clay/material views,
including ear close-ups on both sides. Use all four human/dark-elf presets,
independent supported ear and head morph extremes, asymmetric ears if the
existing controls permit them, head turns and gaze, and walking. Check
clearance and boundary continuity, crown closure, hairline, stable tail root,
body/rig preservation, recipe save/reload, Rust/browser parity and export.
Report intentional contacts, actual clearance/penetration and ambiguous
measurements by region; no arbitrary universal millimetre threshold or
claim of zero clipping. Owner must inspect images; automated mesh statistics
cannot replace that review.

**Art work remains deferred (CS-07):** see the separate [Appearance Studio proposal](character-studio-appearance.md) for the candidate later quality pipeline. Sculpted/grouped locks, meaningful
UVs and texture/strand direction, anisotropic-looking highlights (within
supported PBR rendering), taper and irregular hairline transition are later
artistic problems. The cap need not look like finished hair to prove fitting.
Retain rejected platinum/Gemini donors, do not repair or regenerate them in
this task. HairDeck remains backup. Reuse the eventual fit-profile contract
for future harvested and authored hair rather than a ponytail-only hack.

**Other F2 findings retained:** open sword grip, shield/forearm or hand
intersection, cuff/sleeve and F1 neckline/shoulder clipping, alpha overlap,
blocky pouch, and mismatched visual placement versus combat volumes.
Reusable grip/hand poses and a consistent equipment transform contract
for visible mesh and authoritative collision are later bounded combat
integration requirements, not solved by hair clearance. F3 retains local
deformation/clipping work; F4–F6 remain gated. No production renderer,
GAS, combat, physics, new artwork or V2BM change authorized here.

### F2A review

**2026-12-20 · `wip/character-studio` · `checkpoint-character-studio-f2a` ·
partial owner visual review; see [subsequent correction](#coverage-v2).** This checkpoint extends `e653bac`. The
original F2 implementation (`40112b1`), tracked evidence (`e07ddf0`),
donors, hm08 topology, 66-joint rig and equipment remain available.

**Owner pass.** Start with [both ears](../art/preview/character-studio/f2a/presets-ears.jpg),
[asymmetry in clay](../art/preview/character-studio/f2a/morphs-ears-clay.jpg)
and [motion](../art/preview/character-studio/f2a/motion.jpg). Each pair
shows F2 on the left, F2A on the right. The [review folder](../art/preview/character-studio/f2a/)
also contains front, anatomical left/right, rear, three-quarter, elevated
crown and corresponding clay sheets. Framing uses body vertices 881/5266
or 12364/5767, never hair bounds. All 92 camera transforms matched across
builds; the same three directional lights and hemisphere light illuminate
the actual Studio meshes. Each camera has normal material and clay renders.
[Limit views](../art/preview/character-studio/f2a/limits-ears.jpg)
and corresponding JSON isolate the right wing minimum
(`wing-min`), an elf with a second point morph (`double-point`) and the
male human `diamond` gap case. In the second row, the opening above the
long right tip is narrow and the boundary turns sharply. Check this
side in profile and from behind. The four saved recipes reproduced the
corresponding Rust sweep reports on the restarted release server.

1. Open `http://127.0.0.1:8787/`, hard refresh, **Load JSON** →
   `art/preview/character-studio/f2a/opposed.json`. Click **Face** then
   **Side**. Orbit to the other side, above the crown and behind the tie.
   Compare the large raised pointed left ear to the small lowered right ear.
2. Uncheck **Link left / right sides**. Change one ear's translation, scale
   or point, then head width and depth. Inspect **Modular parts → Fit
   diagnostics**. Distances here are unposed; changing a pose will not
   recalculate a different cap. Try **Save JSON** and reload.
3. Load the original `art/preview/character-studio/f2/review.json` to test
   migration. It now uses F2A. Use the walking body buttons for both sexes
   and races, then play Walking. For a head turn use **Rig inspection** →
   `mixamorig:Head`. Open **Animation Studio** from the editor, mute the
   gesture and shield guard events so they do not claim the head, and move
   the head/neck attention target. Check the ear outlines and tie.

The human outline curves around the ear instead of ending in a sharp
ledge. The elf opening rises toward the point, including in the tall and
wide head cases. The cap still reads as a solid shell. The opposed example
has a small irregularity ahead of the large ear and wide exposed skin
above the small one. The tie stayed joined and the crown closed in the
inspected views. Review the fit independently of surface quality. F1
neckline/shoulder and cuff/sleeve clipping, the grip, shield and existing
transparent overlap remain open. No secondary motion or new hairstyle.

**Three responsibilities.**

- [`hair_fit.rs`](../tools/character-studio/src/hair_fit.rs) uses pinned
  hm08 correspondence. The `joint-*` helper report lacks helix and lobe
  detail. MPFB 2.0.18's full-displacement ear translation islands identify
  zero-based left `12011–12142,12163–12367` and right
  `5412–5543,5566–5770`. Each has 337 vertices, 648 triangles and a
  24-vertex root loop. Evaluate the loop centroid, upper/lower and
  front/back support points, temples 7576/871 and upper scalp 7682/987
  on the morphed mesh. Brow 220, occiput 5389 and the parietal axis
  establish a head frame. Exclude **every** triangle touching either
  island from scalp rays and normal accumulation. First outward hits
  return a position, interpolated area-weighted normal and tangent frame.
- `Coverage::exposed` defines the `swept_ponytail.exposed.v1` fitting
  profile. Forehead, temple, root and nape landmarks shape the boundary
  on each side. Limit it by the actual ear and surrounding exclusion loop.
  The upper helix also casts onto the lateral scalp: radial clearance
  alone left elf tips visually tangent in profile. The nominal 6 mm
  opening scales with parietal width. A five-tap angular filter rounds
  the join. The occipital anchor is independent of the temple curve.
  These are fixture choices. Other consumers can sample the surface and
  boundary at any density. Only exposed ears are implemented.
- [`attachments.rs`](../tools/character-studio/src/attachments.rs) owns
  the particular shell, taper, ridges and tail. The 3,556 vertices, 7,104
  triangles, two crown poles, winding, 18 tail rings, part revision 1,
  `socket_headgear` and unit Head influence are preserved. Offsets use
  fitted normals; the tie frame follows the local surface with vertical
  hang. No ear edits or new masks. One unposed bind and report per
  immutable profile are reused only for identical canonical float arrays.
  Playback takes Rust bind data and applies ordinary FK/LBS. Older JSON
  without `fit_profile` selects this revision; both editors and JSON export
  retain the profile, unknown values fail validation. GLB attachment
  extras include the profile; placements remain baked in bind space.

**Measurements.** [Regional totals and per-case ear minima](../art/preview/character-studio/f2a/measurements.json)
cover 372 evaluations: four presets × (default, both endpoints of all 45
`head/`, `ears/`, `asym/asym-ear*` and `custom/elf-ear*` controls, and
two opposed translation/scale/point combinations). Some endpoints repeat
the preset. This is not a Cartesian sweep of combined edits.

| Region | Signed samples (mm) | Unintended inside / ambiguous | Gap flags |
|---|---:|---:|---:|
| Left ear | minimum 5.508 | 0 / 0 | exposure intended |
| Right ear | minimum 5.470 | 0 / 0 | exposure intended |
| Forehead/hairline | 0.873…16.447 | 0 / 0 | 0 |
| Left temple | 0.672…16.367 | 0 / 0 | 1 |
| Right temple | 0.672…15.898 | 0 / 0 | 2 |
| Crown | 9.316…17.456 | 0 / 0 | 0 |
| Rear | 0.687…16.271 | 0 / 0 | 0 |
| Inner return | −3.782…−0.796 | 0 / 0 | 0 |

Ear samples use nearest triangle distance with a sign from oriented
half-ray crossings of the closed hair solid. Edge hits, invalid winding
or near contact are ambiguous. Separately, separating-axis tests compare
actual ear faces with hair faces after bounds rejection. No proper
crossing or uncertain pair was found. This sign requires a closed,
consistently oriented consumer; open donor geometry would need its own
diagnostic. Neither ear patch is treated as a closed volume. Minima are
vertex samples, not exact continuous surface minima. Both lowest values
occurred on the human male with the corresponding wing control at −1.
Default left/right minima were 9.99/9.99 (human female), 9.49/9.49
(human male), 11.13/11.13 (elf female), 11.15/11.15 (elf male) mm.

Scalp values are local normal components at facet centroids plus outer
rim vertices and edge midpoints. Multiple outward depths, missed rays,
grazing or near-zero residuals are ambiguous. The local gap check uses
the designed thickness plus 1 mm of width-scaled allowance; the return
must stay inside. All 1,101,120 sampled return centroids were intentionally
embedded. The closing strip traverses skin by design. At `head-diamond=1`
the human male exceeded the envelope by 0.0023 mm left and 0.0938 mm
right, and the elf male by 0.0061 mm right (rounded up). These three
flags remain visible. Samples cannot exclude unsampled scalp clipping.
The longest outer rim edge was 17.534 mm, largest turn 69.78° on the
female elf with the additional pointed shape at −1. Minimum triangle area
0.592 mm², no flipped outer facets; both shells have paired opposing
edges. Root pole to tie 8.64–13.33 mm; tie to nearest outer vertex
8.49–12.85 mm. The rigid root intentionally overlaps the cap.

The preserved dark-elf male in-place Walking frames 0/7/15/22/29 gave
10.23–10.37 mm F2 versus 11.01–11.24 mm F2A across side minima.
Neither had detected crossings. Lowering the same fitted shell 32 mm in
a negative test produced crossings and negative samples on both ears.
The matched motion sheets use an additional 42° head turn, 0.25/0.75 s
walking and 0.62 s gaze with verified Head participation.

**Checks and cost.** Workspace 212 passed, 2 ignored, strict all-target
Clippy, formatting and all five zones passed. Character Studio 132/132
and Animation Studio 141/141 passed on separate empty stores. The
Character Studio 40-edit check gave Rust p95 3.28 ms and round trip
p95 90 ms. Separately, 20 release requests after four warmups cycling
five horizontal head scales on `opposed.json` measured ponytail
evaluation (including diagnostics) median/p95 21.80/25.53 ms on changes
versus 0.126/0.260 ms on immediate repeats. This difference motivates
the single-entry bind reuse. The browser never fits during frame playback.
The equipped browser pass matched Rust coordinates for all six visible
meshes (maximum difference 0 at the sampled walk and targeted pose).
The short SwiftShader walk used two binds including one cuff edit, 13
local frames at 30.8 Hz and local skin median/p95 3.0/21.6 ms including
warmup. The 20-sample equipped Animation Studio solve was 2.85/4.80 ms.
These timings exclude presentation and do not establish a hardware budget.

[Blender 5.3.1 report](../art/preview/character-studio/f2a/animated_glb_verification.json):
6,450,084-byte GLB, one 66-joint skin, all six parts, both Walking actions.
Maximum sampled position differences: hair 0.000634 mm, other rigid parts
≤0.000876 mm, blouse 0.101 mm and body 0.313 mm (upper bounds). Root travel
1.463705 m / 0 m. The release Vulkan `--demo` with OBS closed, 120 s hard
kill timeout, 120 FPS cap and engine screenshot at frame 785 reached sector
4 grounded at 0.60 m and exited normally. Two initial swapchain `Outdated`
warnings recovered. No client changes.

**Reproduce.** Use separate ports for the pre-change release (`e653bac`,
unchanged F2 generator) and the F2A release. Run these from the F2A
checkout; point the first command to the older server. Keep the original
`f2/` outputs intact.

```sh
CHARACTER_STUDIO_URL=http://127.0.0.1:8790 bun art/lab/character-studio/tools/f2a_review.js before
bun art/lab/character-studio/tools/f2a_review.js after
F2A_REPORT="$PWD/art/lab/character-studio/out/f2a/sweep.json" cargo test --offline -p character-studio phase_f2a -- --nocapture
python3 art/lab/character-studio/tools/f2a_sheets.py
F2_REVIEW_OUT=art/lab/character-studio/out/f2a/kit bun art/lab/character-studio/tools/f2_review.js
python3 art/lab/character-studio/tools/export_animated_glb_fixtures.py --f2 --url http://127.0.0.1:8787 --out art/lab/character-studio/out/f2a/export
blender -b -t 4 --python-exit-code 1 --python art/lab/character-studio/tools/verify_animated_glb.py -- --dir art/lab/character-studio/out/f2a/export --url http://127.0.0.1:8787 --fixtures f2
```

### F2A owner feedback — clearance follow-up

Owner visual feedback (2026-12-20, two editor profile screenshots): the
fit is coming along, but the hair gives ears an excessive amount of
clearance, especially pointed ears. This is partial review, not full
F2A acceptance; the existing F2A implementation and all evidence at
`44d5daa` / `checkpoint-character-studio-f2a` remain preserved.

The recorded minimum ear clearance (5.508/5.470 mm across the sampled
sweep; default elf minima approximately 11.1 mm) and absence of detected
crossings do not establish natural fit. The existing scalp gap flags
measure departure from a designed thickness envelope, not the visual
size of the ear opening. Do not confuse those separate measurements.
The owner did not specify a universal clearance target in millimetres.

**Proposed bounded correction, first part of the next F2B handoff
(CS-02A remains open):** before generating the new hairstyle, determine
whether the excessive opening is due to the coverage allowance, ear
exclusion geometry, temple boundary construction or the ponytail's
specific topology. Report local hairline-to-ear-root/adjacent-scalp
clearance and relevant ear-patch distances by side and region, with
distribution (e.g. median, upper quantiles and maximum where meaningful)
and matched visual evidence. Distances to exposed free ear tips or lobes
are not inherently hairline defects; restrict the gap metric to intended
adjacency and explain sample definitions. Inspect pointed, asymmetric
and extreme morphs, including the existing `double-point` and
`diamond` fixtures. Prefer the smallest reusable correction to coverage
or boundary policy supported by measurements; if the issue is specific
to the cap, identify that rather than changing shared fitting arbitrarily.
Do not tune only for the minimum separation, trade excessive clearance
for penetration, shrink ears, hide anatomy, or overhaul the ponytail
for artistic quality. Preserve the current profile/revision and migration
compatibility; version changed behavior and preserve prior evidence.

Keep the existing F2A regression, negative-crossing test, bind/export,
motion, parity and persistence requirements. Show matched before/after
views of both ears on all four presets and affected morph extremes.
Re-review the clearance visually; numerical tests do not constitute
acceptance. The proposed combined next session may proceed from the
bounded correction to the separately authorized F2B fixture, but must
stop/report if a shared fitting defect remains that prevents meaningful
F2B validation. Final F2A visual acceptance and the F4 gate remain open.
No implementation authorization is inferred from this documentation.

### Coverage v2

`checkpoint-character-studio-f2a-clearance` · CS-02A follow-up, visual
review open. See [profiles](../art/preview/character-studio/clearance/presets.jpg),
[limits](../art/preview/character-studio/clearance/limits.jpg),
[motion](../art/preview/character-studio/clearance/motion.jpg) and
[distributions](../art/preview/character-studio/clearance/regions.json).
Each pair is v1 then v2. Load `clearance/opposed.json` and the preserved
`f2a/opposed.json` for the same comparison in Studio. Explicit v1 recipes
regenerate v1; new equips and pre-profile JSON use `swept_ponytail.exposed.v2`.
Part revision, tail indices and socket stay fixed. Bind reuse is keyed
by profile as well as body floats. GLB extras record the selected profile.

In v1 the free helix cast a second exclusion onto the head in profile.
The angular shoulders spread that high point across the root, and even a
small ear left the high temple control in place. In v2 the temple control
can descend another 0.31 rad, shoulder rounding is 0.055 instead of 0.10
rad, and the additional profile projection is gone. Keep the surrounding
scalp exclusion loop and its 6 mm scaled allowance: reducing it to 3.5 or
4.7 mm left ambiguous samples on four opposed female cases. For the ear
itself use 3.5 mm, relaxing the angular constraint twice as fast as the
helix extends beyond 8 mm lateral to the root (all width-scaled). This
lets hair pass behind a raised tip. These are settings for this coverage
policy. The ear mesh, scalp query, cap connectivity and angular sampling
are unchanged. No anatomical masks.

For each of the original 372 binds measure shortest 3D distances to the
closed polyline halfway through the actual rim strip. Sample the upper
half of each root loop and its adjacent excluded-face scalp loop, split
about the root centroid in head coordinates: top where absolute forward
offset is below 0.55 × height, front/back elsewhere. These are chord
distances, not surface lengths. No free tip or lobe enters these groups.
Pooled median / p95 / maximum (mm, left and right separately):

| Region | L v1 | L v2 | R v1 | R v2 |
|---|---|---|---|---|
| Root front |19.53/30.56/39.22|13.84/23.45/30.16|19.53/30.56/39.22|13.84/23.45/30.16|
| Root top |12.75/15.43/19.24|11.83/12.82/14.19|12.75/15.43/19.24|11.82/12.82/14.19|
| Root back |17.90/35.13/41.95|12.40/27.53/33.66|17.90/35.20/41.95|12.43/27.52/33.66|
| Scalp front |14.56/27.63/36.62|7.64/19.43/27.31|14.56/27.63/36.62|7.68/19.48/27.31|
| Scalp top |5.11/12.61/17.92|4.27/6.37/10.31|5.11/12.61/17.92|4.27/6.37/10.31|
| Scalp back |16.02/37.41/44.74|10.56/28.36/34.33|16.02/37.39/44.74|10.57/28.61/34.33|

Default rear-root medians fell 12.49→11.26 and 13.42→12.10 mm on human
female/male, 21.78→12.85 and 23.50→14.57 on dark elves. Double-point
right 21.55→12.80, opposed left/right 20.78/18.65→8.58/12.11 and
human male diamond 13.00→11.86. Across both sides minimum signed
ear samples reached 2.08 mm. No detected crossings, ambiguous samples,
unintended penetration or flipped outer triangles; three local gap flags
remain ([measurements](../art/preview/character-studio/clearance/measurements.json)).
Some lower posterior samples still have substantial gaps. Review the
sideburn, projecting ear silhouette and rear in clay before acceptance.

Reproduce using the F2A commands above with `out/clearance` instead of
`out/f2a`. Generate `before.json` with `F2A_LEGACY=1` and `after.json`
without it via `F2A_REPORT`; copy the preserved `out/f2a/after` renders
to `out/clearance/before`. Set `F2A_REVIEW_ROOT=art/lab/character-studio/out/clearance`
for `f2a_review.js after`, then run `python3 art/lab/character-studio/tools/clearance.py`.

## 5. F3 — clipping and corrective deformation

Start with measurements and targeted fixes, not a replacement skinning
algorithm. Existing LBS is the interoperable baseline. Rest-space normal
dot products in world coordinates cannot diagnose inversion alone: a
legitimate elbow rotation can reverse the dot product. Use local or
transported reference frames, triangle area/edge compression, degenerate
triangles, fold/self-intersection tests and visual checks. Report region
and pose, not a misleading total. Recompute normals after deformation.
Where possible measure signed clearance/penetration against posed body
surface or validated proxy volumes, nearest-triangle distance, contact
count, maximum depth, time duration and exposed area. An open/non-watertight
mesh does not provide a reliable global inside/outside sign; use known
closed volumes or explicit sided checks, report ambiguous cases.
Distinguish intentional contacts, skin hidden by masks, visible
poke-through, clothing interpenetration, exposed seams, body compression
and garment folds. A mask does not establish collision-free fit.

Suggested correction order: verify binding/units/weight mapping, adjust
rest clearance and weights, correct body-mask boundaries, author local
pose-driven corrective morphs, then consider twist helpers only for a
demonstrated deformation problem. Corrections are separate from anatomy
morphs, driven by anatomical joint-angle measurements in local frames;
apply at a documented pre-skin or post-skin stage, not twice. For pre-skin
shape corrections compatible with glTF, store morph target deltas and
weights. More complex post-skin results require separate bake strategy.
Preserve old baseline and compare exact same inputs. Do not change global
skeleton or switch to DQS merely because a diagnostic is noisy. DQS may
be an optional measured lab comparison, not default or a standard GLB
feature. Test elbows, knees, shoulders, wrist twist, deep crouch, walk,
run, inversion/backflip and garment combinations as clips become available.
Owner visually approves; thresholds are pilot proposals, not proof of
zero clipping.

### F3 implementation checkpoint (2026-12-20, local candidate)

**Owner-reported equipment deficiencies, reconciled with this implementation.**
The owner inspected the current dark elf with sword, shield, pouch and bracer and
reported that the hand did not properly grip the sword hilt, the shield posture
was unnatural, the pouch intersected the wrist/bracer in the displayed pose,
the equipment was not yet sufficient for a believable game-ready character,
and no suitable goblin presets exist. These are product/engineering findings,
not artistic acceptance. The bounded response below is reusable equipment and
clipping functionality for Astra; production goblin anatomy, presets and
production equipment artwork were not started.

**F3A diagnostics and corrective deformation.**
`tools/character-studio/src/f3.rs` plus `POST /api/phase-f/diagnose` analyse
actual posed body, garment and equipment meshes: nearest posed body triangle
distance/depth from blouse/equipment samples using outward posed normals; open
meshes are explicitly sided with ambiguous samples counted, not assigned a
global inside/outside sign. It also counts triangle-triangle intersections
between visible parts (clothing/equipment categories), exposed part boundary
edges/length, degenerate/severely compressed/local-flipped part triangles,
part self-intersections and body deformation via committed rotation-aware
diagnostics. Intentional body/hair/equipment contact is separated from
unintended penetration. Masks are never used as collision proof. The editor
adds **Diagnose posed clipping** in Modular parts; detailed results are in
[F3 diagnostics](../art/preview/character-studio/f3/diagnostics.json).

`cc0_elegant_blouse` now consumes the versioned, pose-independent pre-skin
correction profile `blouse.fit.v1`: a bounded 2.5 mm rest-clearance lift
(maximum 14 mm per vertex) against the nearest morphed body triangle, followed
by small local shoulder/elbow/neck angle driven offsets (maximum 3.5/2.5 mm).
The correction runs once in fitted bind space before ordinary LBS, is cached
by anatomy/rest content, is persisted per part as `corrections`, and is baked
into exported bind geometry with the profile recorded (never re-applied on
load). The original baseline remains available with `corrections: false`.
LBS, canonical hm08 vertices and the 66-joint rig are unchanged.

Across rest, guard, attack, crouch and five Walking frames, blouse body
penetration samples fell from 354/391/398/361/368–426 to
11/18/55/18/31–88 (max depth 5.98→2.42 mm rest, 8.23→4.10 mm attack). Local
flip/compression samples remain in some walking/attack poses and exposed
blouse boundary edges remain (open neckline/cuffs); these are documented
limitations, not a claim of zero clipping. The bracer is intentionally worn
over the sleeve (621 layered triangle intersections at rest); shield/sleeve
triangle intersections were reduced from 208 to 19 at rest (112 in Walking
frame 22) by shifting the strapped shield outward, and remain a review item.

**F3B versioned equipment contracts and worn placement.**
`tools/character-studio/src/equipment.rs` defines
`EquipmentContract` v1: semantic, attachment types/default, primary socket,
named mode frames, grip anchor/axes, handle length/radius, hand compatibility,
two-handed/secondary-anchor fields, finger-pose joint rotations, fit
restrictions, collision proxy, intended-contact and incompatible-part
metadata. Contracts serialize on part attachments and are included in part
API responses and GLB extras. Settings persist per part: `attachment_mode`,
`finger_closure`, `pivot_m` and `adjustment` (offset/rotation/scale);
invalid modes/fields/ranges reject explicit recipes. Editor **Placement &
finish** exposes attachment mode, finger closure, pivot, translation/rotation/
scale and rough/metal sliders, while the close-up evidence shows the actual
hand/hilt and shield/forearm relation.

- **Sword `sword_proxy`:** hand-gripped contract; handle is reoriented across
  the palm rather than along the fingers, and bounded procedural right-hand
  finger/thumb closure curls all full-finger joints. Closure default 1 and
  slider 0..1; authored finger rotations compose once (`authored * curl`).
  Baseline open-hand placement had an open hand/blade mismatch; corrected
  fingertips are 30–51 mm from the handle axis (contract handle radius 17 mm
  plus finger thickness; within the 40 mm bounded contact-zone check), with
  2.8 mm intended palm contact. The sword remains rigid; no blade scaling or
  bone distortion. The Rust evaluator, Character Studio local playback, GLB
  animation channels and Animation Studio JS evaluator apply the same pose.
- **Shield `shield_proxy`:** supports `forearm_strapped` (default) and
  `hand_gripped` named frames. The strapped frame places the plate outside
  the left forearm and rotates it toward a lateral/forward guard normal
  (12.8 cm anchor-to-forearm distance); the hand-gripped frame moves it to
  the left palm with bounded finger closure. Existing Animation Studio
  shield-target IK, claim priorities and socket aiming remain authoritative;
  the contract does not add conflicting constraints. A shield following a
  socket is not by itself acceptance: diagnostics report the mode, support
  distance and residual intersections.
- **Pouch and bracer:** the pouch default placement is now a reusable
  outward/upward/backward adjustment with an editable pivot; the legacy
  placement reproduced 12 body penetration samples and 39 blouse-pouch
  triangle intersections at rest, while the corrected default has 0 and 0
  across rest and sampled Walking frames. No permanent hiding was used. The
  bracer remains a rigid forearm fit.

**Evidence and tests.** Matched before/after sheets:
[body views](../art/preview/character-studio/f3/after_before_after.jpg),
[grip/shield/pouch close-ups](../art/preview/character-studio/f3/before_after_closeups.jpg),
[hand-gripped shield mode](../art/preview/character-studio/f3/hand_shield.jpg).
Recipes: [`before.json`](../art/preview/character-studio/f3/before.json),
[`after.json`](../art/preview/character-studio/f3/after.json),
[`hand_shield.json`](../art/preview/character-studio/f3/hand_shield.json).
Reproduce with `art/lab/character-studio/tools/f3_review.js` and
`f3_evidence.py` against the release server. F3 passed the Character Studio
Rust suite, strict Clippy/formatting, strict workspace/engine regressions and
existing browser/Animation Studio verification (details in
[results](../art/lab/character-studio/results.md)); owner visual review of the
equipment fit and residual intersections remains pending. No production
goblin presets, character artwork, native runtime or gameplay changes.

## 6. F4 — secondary bone motion

Entry gate: F2/F3 foundations and owner acceptance of the bounded
[F2A / CS-02A anatomical fitting follow-up](#f2-owner-feedback--anatomical-hair-fitting-follow-up).
Static fit must be established before secondary motion; dynamics are not a
substitute for an anatomically correct bind-space hairline.

First dynamic test: ponytail, then loose strap/pouch or a small robe panel.
Use optional per-part joint chains in a namespaced extension rig; anchor
at the existing head/torso/socket. Base 66-joint schema and animation
channels remain unchanged. Part chains have rest lengths, local axes,
weights, limits, collision radius, mass/stiffness or compliance, damping,
gravity influence and optional wind. Resolve actual parent bone and
rest-space mapping after body fit. No weights on disabled extension.
Use a fixed simulation timestep and bounded substeps in Rust; choose
a simple stable constrained-particle or damped rotational spring solver
with distance/angular constraints. Suggested lab starting point 120 Hz
with documented iterations and hard caps; measure before choosing.
Chain root kinematic from current body pose; free joints lag behind
movement, preserve length and bend smoothly. Solve in a consistent
coordinate space with gravity and actual actor/root acceleration (avoid
double movement from extracted root motion). Support optional preview
movement/wind input so in-place animation can still be tested realistically;
never pretend missing world acceleration was captured. Anchor velocities
derived from time samples; reset/warm-up on discontinuity, teleport,
part/morph change, clip switch or explicit reset. Clamp unreasonable
steps/velocities; no NaNs, explosions or unbounded energy.

Use conservative fitted head sphere, torso and limb capsules with
documented local bone offsets/radii; update colliders from current pose.
Exclude inappropriate self/anchor pairs, resolve contacts and friction
approximately, and report limitations. Hair should not pass through
head/shoulders in representative motion, but no guarantee of exact
hair/cloth self-collision. Store secondary rest axes, transforms and
solver data independently of base rig. Convert resulting chain transforms
to skin pose, then skin part mesh. Never drive original body bones from
cosmetic chain dynamics.

Browser: enable/disable/reset physics, play/pause, time/speed, stiffness,
damping, gravity/wind, collision toggles, chain/collider overlays,
fixed vs dynamic A/B, per-frame diagnostic. Sliders must control actual
solver state, not cosmetic mockups. When paused freeze solver. Timeline
scrubbing must reset/replay from checkpoint or use baked samples;
stateful simulation is not a pure function of one animation time.
Document loop warm-up and whether repeated cycles converge.
Gate F4: ponytail reacts plausibly to turns, walking/running, crouch,
stop, and available inversion, returns to rest, does not stretch
unreasonably or explode. Replay same fixed-step inputs deterministically
within documented floating point tolerance, record max length error,
collision penetrations and CPU time. Validate visible results at several
angles and body proportions.

### F4 implementation checkpoint (2026-12-20, local candidate)

`tools/character-studio/src/secondary.rs` implements a bounded fixed-step
120 Hz Rust chain solver for the existing swept ponytail and an articulated
hanging-pouch test (`belt_pouch`). It is a deterministic constrained-particle
solver: kinematic root anchor from the evaluated pose, rest-length stretch
constraints, skip-one bend constraints with angular limit, gravity, optional
wind (m/s² equivalent per mass), damping, mass, collision radius, fixed
iterations/substeps and an explicit bounded configuration. Base 66-joint LAS
Humanoid v1 is untouched; extension joints are reported separately as
`las_ext_ponytail_01…` / `las_ext_pouch_01…` (10 optional extension joints in
the dual-chain fixture) and never replace body joints or animation channels.
No hair/cloth self-collision or live gameplay physics is implemented.

Conservatively posed head sphere, torso capsule and shoulder spheres come from
the solved rig each step. Anchors follow the actual evaluated head/pouch mount,
including body/root motion once (there is no second application of extracted
root motion). State resets on every request from t=0; clip/parameter changes
re-run from t=0 and return baked output frames at 30 fps. Parameters persist in
`CharacterState.dynamics` and are validated (stiffness 0–1, damping 0–40,
gravity ±20, wind ±50, iterations 1–32, substeps 1–8, mass/radius/bend bounds).
The Character Studio **Secondary motion (F4)** panel exposes enable, chain
selection, stiffness/damping/gravity/wind/iterations, collision toggle,
chain/collider overlays, static skinned-only comparison, time scrub, play
baked frames and reset. The browser consumes Rust frames and does not run a
second solver.

**Fixture measurements** ([measurements](../art/preview/character-studio/f4/measurements.json),
[recipe](../art/preview/character-studio/f4/secondary_recipe.json),
[browser verification](../art/preview/character-studio/f4/browser_verification.json),
[matched sheet](../art/preview/character-studio/f4/dynamic_vs_static.jpg)):
walking 1.5 s at 120 Hz (181 internal steps, 46 output frames) with both chains,
default stiffness 0.72/damping 5/gravity 9.81/wind X 0.8 gives exact
determinism between two runs, maximum segment length error 3.83 mm (final
1.05 mm), maximum bend excess 0.305 rad over the 1.35 rad limit, collision
pushes 2,987 (maximum resolved pre-push penetration 18.88 mm), chain movement
76.6 mm ponytail / 32.5 mm pouch, and 590 ms total cost for 181 evaluated
steps (Rust release build, includes pose evaluation). Soft stiffness 0.25
raised length error to 20.1 mm, damping 14 changed end motion by 0.246 m,
gravity-off by 0.331 m, collision-off removed all pushes, and wind slider
changed the browser result by 26.5 mm. These numbers are validation ranges,
not an assertion that every artistic pose clips zero. Owner visual review is
pending; F3/F2 checkpoints remain unchanged.

## 7. F5 — cloth simulation

First actual cloth test: knee-length cloak, pinned across neck/shoulders,
with free lower hem. Keep skinned tunic as comparison. Begin offline
Blender cloth reference if useful (https://docs.blender.org/manual/en/latest/physics/cloth/index.html);
independent Rust preview can use a small low-resolution constrained
particle mesh (position-based or XPBD), explicit inverse masses, pin
weights, rest edge lengths, stretch and bend constraints, damping,
gravity, friction and simplified body collisions. Choose solver after
small prototype; do not implement every cloth technique at once.
Simulate a coarse proxy and bind render mesh to it if beneficial.
Retain rest geometry, attachment positions, thickness/clearance and
material profile. A pin follows its posed anchor; a free point responds
to force and constraints. Use fixed-step iterations, bounded work,
continuous/swept checks or additional substeps for rapid motion where
needed; discrete collision alone can tunnel at high speed. Self-collision
and layered cloth are opt-in later milestones with separate performance
gates. Report when unsupported, not fake physics.
Do not skin simulated world-space vertices again. Recompute normals on
final mesh and preserve UVs. Reset/replay on timeline changes as in F4.
No stateful dynamics in the authoritative game sim; lab only.

Material presets: initial wool/linen/silk/leather are authored profiles,
not scientific material claims. Expose mass or density, stretch and
bend stiffness/compliance, damping, friction, collision thickness and
wind response with units and sane bounds. Separate metal rigid pieces.
Compare pinned cloak to skinned-only on same walk/turn/stop, crouch and
backflip if available. Evaluate contact with shoulders, elbows, thighs,
knees, other garments as appropriate. Test rest sag, oscillation decay,
rapid changes, self-intersection and reset. Report known cases where
collision proxies are inadequate. Gate F5: convincing visible cloth
motion with stable constraints and measured clipping/cost; owner review
before any expansion to robes, skirts or long sleeves.

### F5 implementation checkpoint (2026-12-20, local candidate)

`tools/character-studio/src/cloth.rs` adds a bounded coarse PBD cloth
validation fixture: `knee_cloak` (99 particles, 160 triangles, 9×11 grid,
one index/vertex set, UVs with padding, 11 pinned neck/shoulder-row particles,
free lower hem, thickness/clearance, double-sided woven material tile
[`cloak.png`](../tools/character-studio/assets/cloak.png) generated by
`cloak_texture.py`; source hash tracked). The part is weighted to
Spine2/Spine1/Hips/thighs for the static skinned-only comparison; the dynamic
solver works on world-space proxy/render vertices and does **not** skin them a
second time. Normals are recomputed from the final triangle positions while
UVs are preserved. Rigid metal is not routed through cloth.

`ClothConfig` persists on `CharacterState.cloth` and validates:
profile (`wool`/`linen`/`silk`/`leather` authored defaults, not measured
textile claims), density g/m², stretch/bend stiffness, damping, gravity, wind
and wind response, friction, collision thickness, iterations 1–32 and substeps
1–8 (fixed 120 Hz internal step). Collisions use conservative posed head,
torso, shoulder, arm, thigh and shin proxies expanded by configured thickness,
with midpoint + endpoint checks per substep and bounded per-substep movement.
Pinned anchors follow the actual evaluated pose each step; reset/replay starts
from t=0 and returns deterministic Rust frames at the requested output fps.
No layered cloth or self-collision is implemented. Standard GLB does not carry
this live solver; static/posed cloak geometry is exportable and the limitation
is reported in F6/export metadata.

**Fixture measurements** ([measurements](../art/preview/character-studio/f5/measurements.json),
[recipe](../art/preview/character-studio/f5/cloak_recipe.json),
[browser verification](../art/preview/character-studio/f5/browser_verification.json),
[matched static/dynamic sheet](../art/preview/character-studio/f5/dynamic_vs_static.jpg)):
walking 1.5 s at 120 Hz (181 steps, 46 output frames), wool profile with wind
X 1.2, stretch stiffness 0.92, bend 0.55, damping 3.5, friction 0.55,
thickness 0.006 m gives exact determinism between runs, maximum stretch ratio
1.063, maximum compression 1.027, maximum constraint error 3.23 mm, collision
pushes 14,251 (maximum resolved pre-push 50.6 mm), dynamic-vs-static final
maximum vertex difference ~0.12 m and 1.67–1.78 s total Rust release cost for
181 evaluated steps (~9 ms/step including pose evaluation). Profile variants
all remained stable (max stretch 1.049–1.07); wind-off/gravity/collision
variants produced distinct end states; browser wind slider changed the last
frame by 0.209 m. The editor **Cloth simulation (F5)** panel exposes enable,
profile, stretch/bend/damping/gravity/wind/friction/thickness/iterations,
collision toggle, static comparison, time scrub, baked-frame playback and
reset; all controls call the Rust solver rather than a JS physics clone.
Owner visual review is pending; limitations include coarse proxy contacts,
high pre-push contact depth under the conservative torso proxy, no
self-collision, no layered cloth and no gameplay cloth physics.

## 8. Evaluation order, persistence and export

For a sampled animation time:
1. Evaluate canonical anatomy morphs and fitted joint rest transforms;
   fit modular meshes and their bind weights from the unposed anatomy.
2. Sample body/hand/face tracks, resolve FK/IK and applicable corrections;
   evaluate body pose and skin body; update sockets and collision proxies.
3. Evaluate rigid/skinned part primary motion; update extension chain
   anchors and pinned cloth points. Apply part corrections.
4. Advance dynamic chains and cloth at fixed timestep; skin chain
   parts and map cloth simulation to render mesh. Avoid double transforms.
5. Compute final normals/bounds, body coverage masks and material passes;
   render or bake. Diagnostics use unmasked geometry.
Recompute fitting only when anatomy/equipment changes; preserve clear
ownership of derived buffers and avoid stale caches. Current Rust
geometry evaluation stays the authority, no parallel JS solver.
Save authored part selections and solver configuration; optional baked
simulation/cache keyed by input shape, clip, part, solver version and
settings. Do not store a live particle state as the canonical character.
Provide clear invalidation/reset on changes.

F6 export and evaluation:
- Include a separately authorized offline [geometry reduction proof](character-studio-optimization.md)
  for an approximately 5,000-triangle complete humanoid, preserving the
  canonical anatomy, fit, weights, UVs, material boundaries and bind/export
  contracts. Derived meshes only; runtime LOD selection belongs to R3D-6.
- Standard glTF 2.0 supports LBS skinning and keyed joint transforms or
  morph weights, not a portable cloth solver or arbitrary vertex cache.
  See https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html .
- Rigid parts may parent to joint nodes; skinned garments share body
  joints and correct inverse binds. Secondary chains can be baked as
  joint animation on extension nodes and exported if validated.
- For cloth, retain offline mesh/point cache or Blender bake for sprite
  rendering; test a bounded morph/mesh-cache interchange only if needed.
  Do not claim a cloth simulation survives GLB export. Standard GLB
  may contain static rest/posed cloth or an explicitly supported baked
  approximation; mark omitted dynamics. Preserve full precision source.
- Sprite trial: evaluate full animation and dynamic motion first,
  then render directional frames using existing scale/origin rules,
  including preroll and consistent loop state. No per-frame recentering.
- Possible low-poly 3D trial: use same parts and clips with skinned
  cloth/secondary chains or separately scoped simulation; compare
  CPU/GPU costs with existing sprite baseline. This is not permission
  to implement production runtime physics, LOD or combat.
- Round-trip actual equipped GLB in Blender, compare neutral and posed
  positions/materials/UVs, verify root/part hierarchy and weights,
  baked animation when supported. Export/import separate authoring
  recipe and report unsupported effects.

### F6 implementation checkpoint (2026-12-20, local candidate)

**F6A export/interchange.** Standard GLB export now carries versioned
equipment contracts (attachment modes, sockets, grip metadata, finger-pose
profiles), baked rest clearance and procedural finger closure channels for all
animated clips, and explicit `asset.extras` fields:
`corrective_profiles`, `cloth_representation`, `secondary_extension_joint_count`
and `unsupported_effects` (also surfaced in HTTP `X-Character-Studio-Unsupported-Effects`).
The complete F6C recipe (`dark_elf_complete.json`, dark-elf male with short
swept hair, corrected blouse, hand-gripped sword, forearm-strapped shield,
pouch, bracer and knee cloak) exported as 6,286,372-byte static GLB and
6,368,012-byte animated GLB (root-motion + in-place Walking, seven parts,
66 joints, 11 materials, five embedded images). Blender 5.3.1 imported and
validated both Walking actions, hierarchy, all part vertices/polygons,
strongest-four weights, texture presence and extra metadata; body maximum
sampled error 1.057 mm (strongest-four truncation with gripped fingers),
blouse 1.438 mm (rest clearance baked; studio-only pose corrective offsets are
reported in `unsupported_effects`), rig/other rigid parts within tolerances.
Cloth is exported as static skinned geometry, not live PBD; secondary solver
extension joints (`las_ext_*`, ten in dual-chain fixture) are lab/baked API
data and are explicitly not represented as live glTF physics. Recipes persist
`dynamics` and `cloth` fields alongside existing equipment state.

**F6B offline geometry reduction proof.** `tools/character-studio/src/reduce.rs`
implements a deterministic attribute-aware spatial-clustering derivative:
canonical hm08, part source topology, rig/joints, weights and morph targets
remain untouched; reduced topologies store source vertex membership, averaged
normalized weights (strongest four for GLB), original UV corners per surviving
triangle, material primitives and stable cluster remapping reusable across
compatible morphs. Body head/hand/foot regions get finer protected cells;
weapon/shield rigid proxies stay separate from the humanoid budget. Four
offline tiers on the F6C character (humanoid excluding sword/shield; canonical
source 32,692 triangles in those reduced parts) generated exactly near-target
derivatives:

| Tier | Reduced tris | Body tris | Render verts | Materials / draws | Neutral body surface error p95 / max (m) | Walking body p95 / max (m) | Static / animated GLB |
|---|---:|---:|---:|---:|---:|---:|---:|
| 5,000 (LOD0) | 4,974 | 2,574 | 6,592 | 6 / 6 | 0.0125 / 0.0807 | 0.0117 / 0.0557 | 2,539,284 / 2,614,788 B |
| 2,500 (LOD1) | 2,501 | 1,200 | 3,917 | 6 / 6 | 0.0150 / 0.0751 | 0.0149 / 0.0587 | — / 2,450,140 B |
| 1,000 (LOD2) | 998 | 480 | 1,822 | 6 / 6 | 0.0290 / 0.1105 | 0.0230 / 0.1802 | — / 2,323,764 B |
| 400 (LOD3) | 400 | 192 | 787 | 6 / 6 | 0.0288 / 0.0806 | 0.0316 / 0.0542 | — / 2,262,200 B |

All tiers have normalized weights, zero unweighted vertices, finite geometry
and 66-joint animated GLBs imported by Blender 5.3.1; canonical source/state
hash/positions are unchanged by reduction. **Quality verdict: the triangle
counts achieve the provisional tier targets, but the current clustering
simplifier is not acceptable as production geometry.** Matched
[views](../art/preview/character-studio/f6/canonical_vs_reduced.jpg),
[face/hand detail](../art/preview/character-studio/f6/detail_views.jpg) and
[clay](../art/preview/character-studio/f6/clay_comparison.jpg) show that even
the 5,000-triangle derivative blocks facial features/ears/fingers, collapses
UV-dense garment regions and creates stretched/missing surface patches;
1,000 and 400 tiers are unusable for gameplay closeups. Blocking regions are
the face/ears/fingers, joint loops and UV seam/material-dense clothing. The
recommended next reduction approach is constrained QEM (with silhouette,
normal, UV/seam, material, weight and morph-aware boundary locks) or a
reusable authored low-poly topology with stable canonical correspondence;
neither runtime LOD selection nor renderer integration (F6 boundary/R3D-6) was
implemented. Canonical assets remain the authoring baseline. Metrics and
exports: [reduction.json](../art/preview/character-studio/f6/reduction.json),
[exports.json](../art/preview/character-studio/f6/exports.json), Blender
reports under `art/preview/character-studio/f6/*_verification.json`, scripts
`f6_evidence.py`, `f6_review.js`, `verify_reduced_glb.py`.

**F6C complete equipped engineering character.** Recipe
[`dark_elf_complete.json`](../art/preview/character-studio/f6/dark_elf_complete.json)
and [matched capture](../art/preview/character-studio/f6/complete_character.jpg)
assemble an existing dark-elf validation character with all F3–F5 systems:
short swept hair, corrected blouse, hand-gripped sword (closed fingers),
forearm-strapped shield, corrected pouch, bracer, knee cloak, saved dynamics
and wool cloth parameters. All equipment placement/grip/material and dynamics/
cloth controls are editable in the browser without modifying Rust/Blender
source; F6A canonical and reduced animated GLBs are reproducible via API.
Remaining visual limits from F3–F5 (residual sleeve/shield intersections,
walking blouse samples/flips, dark coarse cloak/collider depth, simplified
grip/shield artwork) remain open for owner/Astra review; no production
artwork, goblin presets or runtime integration is claimed.

**F6 validation (local, 2026-12-20).** `cargo fmt --check`, strict
`cargo clippy --workspace --all-targets -- -D warnings`, workspace tests
**218 passed / 0 failed / 2 ignored**, all `data/zones/*.ron` validator runs,
Character Studio `browser_verify.js` **132/132**, and Animation Studio
`animation_studio_verify.js` **141/141** passed after F6 changes. New Rust
tests cover F6A complete export metadata/effects/recipe persistence and F6B
tier counts, weight normalization, morph reuse, GLB validation and HTTP
endpoints. Browser verification used fresh animation stores; no tracked
preview/reference source was overwritten.

### Owner review and Phase F acceptance follow-up

The owner reports improved but imperfect sword grip and shield posture,
acceptable provisional pouch placement with residual clipping, bracer
intersection with shirt, and a cloak that looks flat and clips thighs/
knees. Hair looks unchanged from F2B. The reduced model was not visible
in the normal review workflow; the displayed count was about 27.5k
physical triangles. This is partial visual acceptance, not proof that
the F5 solver failed or that reduction was executed. See the
[acceptance follow-up](character-studio-phase-f-acceptance.md) for reproduction, bounded corrections,
interactive reduction and dynamic interchange gates. Preserve F3–F6
checkpoints and D41; no production artwork authorized.

### CS-06R Stage 1 — anatomical grip and exterior layering (2026-12-20 local checkpoint)

Reproduced the owner F6C state in the actual browser workflow: the F6
sword fingers formed a closed fist away from the handle (solver digits did
not wrap the shaft; authored walking-clip finger curl was additionally
stacked on top), the bracer let shirt poke through (621 diagnosed pairs at
rest under the historical intersection test), the shield clipped the sleeve
at 19 rest / up to 112 walking pairs, and the pouch had no exterior parent
semantics. CS-06R changes:

- `equipment.rs`: versioned `GripProfile` (`anatomical_handle_v1`) and
  per-part `GripParameters` (`version`, `thumb_opposition`,
  `handle_seat_offset_m`) in `EquipmentContract` v1. The solver uses the
  actual fitted hand/finger chains, handle centre/axis/radius/length,
  finite-cylinder wrap targets, anatomical flexion limits, a separate
  thumb opposition/flexion solve, deterministic coordinate refinement and a
  keyed cache. It returns local finger/thumb quaternions only; the gripping
  digits replace stacked authored finger curl so walking/action clips do not
  overcurl the solved grip, while non-gripping hand animation, socket/IK
  claims and the full-finger skeleton are preserved. Grip reports expose
  per-finger angles/distances/contact/penetration, reachability/unresolved
  states and handle centre/axis/guard-pommel clearance.
- `attachments.rs`: palm mount now seats the handle on the distal palmar
  surface from the fitted MCP landmarks and canonical hand mesh (shared by
  positions, diagnostics and grip solving); sword grip profile targets
  finger/thumb pads; bracer limb fit has clearance plus a bounded blouse
  sleeve-tuck corrective (clamped by rest body clearance) so the sleeve sits
  under the rigid cuff; shield `forearm_strapped` frame shifted outward to
  clear the sleeve in rest and sampled walking poses.
- `parts.rs`/contracts: explicit `attachment_parent` plus
  `garment_anchor`/`armor_anchor`/`equipment_anchor` modes and wear-layer
  metadata for bracer, pouch and cloak; validation rejects missing/hidden
  parents, self-parent, cycles, incompatible parent slots and implicit
  bare-body anchor modes, while legacy modes remain loadable as explicitly
  labelled fallback tests. Evaluation reports resolved parent part/joint,
  surface distance and local anchor offset. Corrected recipe:
  `art/preview/character-studio/cs06r/dark_elf_corrected.json` anchors
  bracer, pouch and cloak to the blouse garment (Rust resolves blouse
  anchors to RightForeArm/Hips).
- `f3.rs`: fixed a false-positive edge test in the triangle-triangle
  intersection helper (the third segment case tested the ray extending away
  from the segment); historical F3/F6 counts stay in their evidence files.
  Added posed hand/finger mesh contact diagnostics around the finite handle
  cylinder, per-region contact/penetration and local hand triangle
  edge-ratio compression/fold diagnostics.
- Web: versioned grip parameters and parent/layer selectors in Modular parts,
  layer labels in diagnostics, and Rust-authored grip quaternions supplied
  through `/api/rig/playback-bind` metadata for Character Studio local
  playback and Animation Studio (no duplicate JS grip solver; legacy
  contracts fall back to contract curls only when no bind metadata exists).

Measured on `dark_elf_corrected.json` (rest, corrected intersection test):
palm handle penetration 0 vertices; digits 18/1333 vertices within 1.49 mm
of the handle surface with 101 contact vertices; thumb 16/228 within 1.98 mm
with 43 contact vertices; all four fingers and thumb reachable, no
penetrating joint centres; identical contact counts across sampled Walking
frames. Rest bracer×blouse 0 pairs (all sampled walking frames except one
with 36 residual sleeve/LBS crossings), shield×blouse 0 rest pairs and no
body shield contact through sampled Walking frames; pouch×cloak remains
75/83 etc. pending the cloth redesign. Legacy fallback remains labelled.
Evidence: [`grip_equipment.json`](../art/preview/character-studio/cs06r/grip_equipment.json),
[`grip_before_after.jpg`](../art/preview/character-studio/cs06r/grip_before_after.jpg),
[`layering_before_after.jpg`](../art/preview/character-studio/cs06r/layering_before_after.jpg).
Browser workflow regressions passed (Character Studio 132/132, Animation
Studio 141/141; workspace tests and strict Clippy/fmt green). Owner visual
acceptance remains pending.


### CS-06R Stage 2 cloth and secondary playback, synchronization and contact (2026-12-20 local checkpoint)

Reproduced the owner-visible cloth behavior in the actual browser and API
against the F6 recipe. The cloth checkbox could be enabled while zero frames
were generated; ordinary animation playback never advanced the cloak; an old
playback path ran an independent unsynchronized loop; evaluation could
overwrite the cloak geometry; and the F6 recipe requested `swept_ponytail`
while only `short_swept` was visible, producing a silent-looking no-op for the
configured secondary chain. CS-06R changes:

- `attachments.rs`/`cloth.rs`: replaced the flat 99-particle / 160-triangle
  cloak sheet with a folded, shoulder-wrapped curved A-line drape using a
  13×17 grid (221 particles, 384 triangles, 15 pinned shoulder/corner
  vertices) and UVs sampled from the existing woven cloth texture. The Rust
  PBD solver retains 120 Hz fixed substeps, stretch/shear/bend constraints and
  deterministic output; it now uses a lightweight rigid-cloak pose sampler,
  multi-capsule posed-body colliders (torso, chest, waist, pelvis, shoulders,
  arms, hips, thighs, knees, shins), swept + multi-pass endpoint projection,
  and separate diagnostics for pre-push overlap, final proxy penetration and
  posed skinned-body visible penetration. `/api/phase-f/cloth` accepts
  `pose_mode:"static"` (settle on the current rig pose) and
  `preroll_cycles` (0–4) for looped clip frames.
- Web workflow: cloth and secondary simulations now share one Rust-frame
  state machine with explicit `disabled`, `generating`, `ready` (labelled
  `READY — DYNAMIC`), `playing`, `stale`, `error` and `static_comparison`
  states. Loading the corrected recipe auto-settles the static-pose cloak and
  shows the settled frame; normal animation Play awaits generation and
  interpolates cloak/secondary frames at the current clip time (no duplicate
  JS solver, no double skinning); pause/scrub/replay/static comparison/reset
  and invalidation on morphology, clip, equipment or settings changes are
  wired; stale and failed generations are explicit. Missing configured chain
  parts now report an actionable error instead of silently passing. The
  corrected recipe uses `dynamics.chains:["belt_pouch"]`; the separate F4
  recipe keeps `swept_ponytail` + `belt_pouch`. F2B `short_swept` geometry
  remains unchanged (394 vertices / 768 triangles).

Measured on `dark_elf_corrected.json` (Rust solver, 30 fps output):
static settle 28 frames, 0 frames with visible posed-body penetration, final
proxy residual 0, max stretch 1.146, compression 1.214, constraint error
13.7 mm, ~228 ms; Walking in-place with 2 pre-roll cycles 31 frames, pre-push
collision depth up to 47.8 mm, final proxy residual 0, 1/31 frame with one
visible residual sample 0.7 mm deep (0.033 s total) at the side hem, max
stretch 1.227, constraint error 7.9 mm, ~493 ms. Rest and crouch static
settles have 0 visible penetration; an extreme spine twist + arm raise pose
retains 3 initial frames up to 6.8 mm visible chest/waist residual. Cloth
profile/wind/gravity variants change the settled drape; `linen` retains 1
frame up to 4.7 mm and `silk` 2 frames up to 1.0 mm, while no-wind,
strong-wind, zero-gravity and leather variants report 0 visible penetration.
The single sampled visible residual in Walking is recorded rather than masked.

Actual browser verification (`cs06r_cloth_review.js`,
`cs06r_secondary_review.js`): displayed rest cloak matches the Rust solver
exactly; static comparison matches solver static positions exactly and differs
from dynamic by 0.070 m; displayed clip cloak matches interpolated Rust frames
exactly at scrub time 0.5 s; a wind edit changes the drape by 0.0838 m after
automatic regeneration; crouch settles in ~277 ms. F4 secondary review on
`secondary_recipe.json` measured 31 frames ready, ponytail motion 0.198 m and
pouch motion 0.236 m during playback, displayed-vs-interpolated Rust frame
error ≤5.9e-8 m, static comparison deltas 0.0746 m / 0.1286 m, and the F6
baseline reports an explicit missing-`swept_ponytail` error.

Evidence: [`cloth_measurements.json`](../art/preview/character-studio/cs06r/cloth_measurements.json),
[`cloth_browser_verification.json`](../art/preview/character-studio/cs06r/cloth_browser_verification.json),
[`secondary_browser_verification.json`](../art/preview/character-studio/cs06r/secondary_browser_verification.json),
matched [`cloth_rest_static_vs_dynamic.jpg`](../art/preview/character-studio/cs06r/cloth_rest_static_vs_dynamic.jpg),
[`cloth_walk_static_vs_dynamic.jpg`](../art/preview/character-studio/cs06r/cloth_walk_static_vs_dynamic.jpg),
[`cloth_crouch_static_vs_dynamic.jpg`](../art/preview/character-studio/cs06r/cloth_crouch_static_vs_dynamic.jpg),
short [`motion_walk_dynamic.gif`](../art/preview/character-studio/cs06r/motion_walk_dynamic.gif)
and [`motion_walk_dynamic_strip.jpg`](../art/preview/character-studio/cs06r/motion_walk_dynamic_strip.jpg).
Workspace tests (220), strict Clippy/fmt, Grey Hall zone check, Character
Studio 132/132 and Animation Studio 141/141 passed. Owner visual acceptance
remains pending; QEM/editor preview and offline interchange remain next.


### CS-06R Stage 3 constrained QEM reduction and Geometry optimization panel (2026-12-20 local checkpoint)

Added a constrained attribute-aware QEM edge-collapse path (`qem.rs`) and a
real **Geometry optimization** panel in Character Studio; preserved the F6
clustering algorithm/evidence as an explicitly rejected comparison baseline.
The canonical hm08 mesh, rig, source parts and recipe are untouched. QEM
protects head/face/ear/temple, fingers/hands, feet and joint-loop regions with
weighted quadrics, locks boundary/material-boundary vertices, enforces the
manifold link condition, rejects flips/degeneracy and keeps original per-face
materials and per-corner UVs. Reduced vertices carry linear source maps over
canonical vertices so compatible morphs, normalized strongest-four weights and
animation reuse the derivative. Stable garment coverage masks omit 4,016
hidden body source triangles before body reduction while preserving the
existing canonical mask; rigid weapons/shields remain untouched. The preview
payload now includes actual reduced/untouched mesh arrays with rest positions,
normals, UVs and weights, and reduced GLB export includes untouched rigid
parts plus algorithm/target/count/unsupported-effect metadata.

Measured on `dark_elf_corrected.json` (canonical visible submitted 29,964 =
23,580 body after 4,016 masked of 27,596 body source + 6,384 parts; 18,712
render vertices): QEM 7500 = 7,500 humanoid / 8,564 submitted triangles,
10,348 render vertices, body error mean/p95/max 0.140/0.535/1.400 mm, walking
0.155/0.559/1.433 mm; QEM 5000 = 5,000 humanoid / 6,064 submitted, 8,342
render vertices, body error 0.273/0.951/2.632 mm, walking 0.294/1.026/3.809 mm;
QEM 2500 = 2,500 / 3,564; QEM 1000 = 1,000 / 2,064; QEM 400 stops early at 634
humanoid due to locked boundaries (distant experiment). Clustering 5000
remains 4,970 / 6,034 but has 279 non-manifold edges, 217 folded edge pairs,
drops eye/teeth/lash shells and 30.4 mm mean body surface error (QEM 5000:
0 non-manifold, 0 degenerate, 53 folded pairs, 0.27 mm mean). QEM 5000 region
errors (mean/mm): head/face 1.02, ears/temples 1.01, hands/fingers 1.29,
feet 1.95, torso/limbs 1.06; normal unsigned nearest-face error 19.43/56.58/
89.82° mean/p95/max (QEM 7500 16.14/45.90/89.39°; clustering 35.61/81.49/90°).
QEM weights are normalized with 0 unweighted vertices; UV non-finite 0, UV
seam clusters retained (2,024 at 7500, 1,370 at 5000); source UV-degenerate
triangles (1,768, zero-UV rigid accessories/weapons) are not newly introduced.

Browser workflow (`cs06r_geometry_review.js`, actual UI): generate button
shows GENERATING/progress then READY — REDUCED (B); viewport swaps to actual
Rust reduced meshes; counts match payload (6,064 / 8,564 displayed triangles);
wireframe and A/B canonical/reduced toggles work; reduced animation uses the
synchronized local skinning path and moved 0.048 m between samples; selection
change shows STALE then auto-regenerates; synthetic failure shows explicit
ERROR with canonical shown and no reduced fallback; selected QEM 7500 export
GLB comes from the same algorithm/target and matches 8,564 triangles
(2,778,840 bytes, 0.98 s). Export sizing: canonical static/animated 6.30/6.38
MB; QEM 7500 2.78/2.82–2.85 MB; QEM 5000 2.65/2.69–2.73 MB. Blender 5.3
imported canonical and QEM 7500/5000 static/animated GLBs with 66 bones,
exact 29,964 / 8,564 / 6,064 triangles and two actions. Actual preview
round-trip is ~2.4–2.8 s (Rust topology ~0.7–0.8 s); status bar now explains
canonical source/visible/submitted/category counts rather than the old
ambiguous "27,596 visible tris" label.

Evidence under `art/preview/character-studio/cs06r/`:
[`geometry_measurements.json`](../art/preview/character-studio/cs06r/geometry_measurements.json),
[`geometry_browser_verification.json`](../art/preview/character-studio/cs06r/geometry_browser_verification.json),
[`geometry_blender_verification.json`](../art/preview/character-studio/cs06r/geometry_blender_verification.json),
[`geometry_canonical_vs_qem.jpg`](../art/preview/character-studio/cs06r/geometry_canonical_vs_qem.jpg),
[`geometry_detail_views.jpg`](../art/preview/character-studio/cs06r/geometry_detail_views.jpg),
[`geometry_clustering_vs_qem.jpg`](../art/preview/character-studio/cs06r/geometry_clustering_vs_qem.jpg),
[`geometry_poses_clay.jpg`](../art/preview/character-studio/cs06r/geometry_poses_clay.jpg),
[`geometry_poses_textured.jpg`](../art/preview/character-studio/cs06r/geometry_poses_textured.jpg),
[`geometry_tier_comparison.jpg`](../art/preview/character-studio/cs06r/geometry_tier_comparison.jpg),
[`geometry_editor_workflow.jpg`](../art/preview/character-studio/cs06r/geometry_editor_workflow.jpg),
[`geometry_editor_panels.jpg`](../art/preview/character-studio/cs06r/geometry_editor_panels.jpg).
QEM 5000/7500 remain owner-review candidates, not production acceptance
(hands and blouse stripe stretching are still visibly faceted at closeup);
reduced preview/export omits live cloth/secondary solvers; no runtime LOD.
Workspace tests (221), strict Clippy/fmt, Grey Hall zone validation, Character
Studio 132/132 and Animation Studio 141/141 checks pass.


### CS-06R Stage 4 offline dynamic interchange (2026-12-20 local checkpoint)

Added `interchange.rs` + API export formats without changing standard `glb` /
`glb_reduced` outputs or adding a runtime consumer:

- **`glb_dynamic`** (`POST /api/export?format=glb_dynamic&animation=<clip>&variant=both|in_place|root_motion`):
  standard glTF 2.0 binary with the existing 66-joint base skin/IBM/weights,
  meshes, materials and base animation channels unchanged; secondary chains
  from `state.dynamics` are simulated in Rust and baked as plain namespaced
  extension joint nodes (`las_ext_ponytail_01..08`, `las_ext_pouch_01..02`)
  parented under their base anchor joints (`Head`, `Hips`) with local
  translation+rotation tracks per animation variant. Extension nodes are not
  in `skin.joints`; no glTF extension is required. `asset.extras.
  dynamic_interchange` records schema `las.character_studio.dynamic_glb v1`,
  base/skin 66-joint contract, extension node definitions, baked solver config
  hash, cloth-cache identities (separate-file pointers), corrective policy and
  explicit `unsupported_effects` (live cloth solver not embedded, secondary
  baked not live physics, pose-driven corrective offsets studio-only, no
  runtime R3D-6 LOD).
- **`cloth_cache`** (`POST /api/export?format=cloth_cache&animation=<clip>&variant=in_place|root_motion&preroll_cycles=2`):
  separate versioned JSON `las.cloth_point_cache v1` (not a GLB extension).
  Carries units (`metres`), canonical LAS space (+X right/+Y forward/+Z up),
  clip/variant root-motion policy, recipe/clip/cloth-config/solver hashes and
  invalidation cache key, 13×17 topology (221 vertices / 384 triangles / UVs /
  15 pins), material/tint/texture SHA-256, 19-capsule posed proxy sets per
  frame, diagnostics, strictly increasing frame timestamps and float32
  positions+normals. `parse_and_reconstruct_cloth_cache` is a Rust offline
  reader/validator; an independent Python/numpy reader in the evidence script
  also reconstructs normals from positions+triangles and compares UVs.
- **Pose correctives:** `blouse.fit.v1` rest clearance remains baked once into
  bind positions; dynamic GLB metadata states `state=baked_into_bind_once`,
  `pose_offsets_included=false`, `double_apply_guard=never_reapply_on_load_or_export`,
  and no corrective morph target/weight track is emitted. Offline check
  compared GLB blouse bind POSITION vertices to studio rest evaluation with
  max diff `0.0 m` (no double application); pose offsets remain studio-only
  and explicitly unsupported.

Measured on the two-chain test recipe
`art/preview/character-studio/cs06r/dark_elf_interchange_both_chains.json`
(corrected recipe with `swept_ponytail` + `belt_pouch` + cloth): dynamic GLB
6,531,672 bytes (1.21 s), Blender/offline reader both see 66 base joints +
10 extension nodes outside skin, 2 animations with +20 extension channels per
variant; independent Python GLB evaluator reconstructed extension world
positions and matched studio secondary chain points to max **4.13e-8 m**
(in_place) and **3.97e-8 m** (root_motion), timestamps within 2.78e-8 s.
Standard animated GLB for the same state stays 6,497,416 bytes, 66 joints, no
extension nodes, identical meshes/skins/materials and explicit unsupported
flags. Blender 5.3 imported dynamic GLB with 66 base bones, 10 animated
`las_ext_*` empties and 2 actions; standard GLB with 66 bones, 0 extension
nodes and 2 actions (triangle counts 36,300 including both haircut variants).

Cloth cache: 1,038,645 bytes (0.48 s), 30 frames, 221/384/15 topology,
19-capsule proxy lists, texture SHA matches `cloak.png`; independent reader UV
diff 2.55e-8, reconstructed vs stored normals max 1.46e-6, cache vs fresh
studio solver positions max 5.93e-8 m and normals 2.98e-8 (deterministic);
changing wind changes cache key (`34cd2796…` → `d1fb09b4…`) and positions by
0.1037 m; checksum tamper is rejected by the Rust offline reader. Evidence:
[`dynamic_interchange_verification.json`](../art/preview/character-studio/cs06r/dynamic_interchange_verification.json),
[`dark_elf_interchange_both_chains.json`](../art/preview/character-studio/cs06r/dark_elf_interchange_both_chains.json).
Local export artifacts live under `art/lab/character-studio/out/cs06r/interchange/`.
Limitations: extension nodes are plain glTF nodes/tracks (Blender imports as
empties, not extra skin joints); no live cloth/secondary solver or runtime
consumer; cloth cache is separate from standard GLB; no pose-corrective morph
driver; no R3D-6/runtime LOD implementation. Owner review pending. Final
checks on this checkout: 222 workspace tests, strict Clippy/fmt, Grey Hall zone
check, Character Studio 132/132 and Animation Studio 141/141 pass; release
service rebuilt/restarted and verified at `127.0.0.1:8787`.

### CS-06R owner re-review and usability follow-up

[CS-06U usability/performance follow-up](character-studio-phase-f-acceptance.md#7-owner-re-review--manual-equipment-authoring-and-viewport-performance) records reversed sword, imperfect fingers/thumb, shield too
far from arm, improved bracer, still-unconvincing clipping cloak and
approximately 17 FPS movement playback in the owner's Character Studio.
Prioritize actual headed-browser profiling and editable persistent grip/
attachment controls. Defer cloak refinement, retain experimental
solver/fixtures, preserve prior checkpoints; no new solver or artwork.

### CS-06U Stage A — playback performance diagnosis and fix (2026-12-20 local checkpoint)

**Checkpoint:** `checkpoint-character-studio-cs06u-performance` on
`wip/character-studio`. Actual headed reproduction and after-measurement used
Chromium 159.0.8154.112 on X11 `:0`, ANGLE/NVIDIA GeForce RTX 3070 (OpenGL
4.5.0), 1920×1080 display/DPR 1/144 Hz, both panels expanded, the
`art/preview/character-studio/cs06r/dark_elf_corrected.json` recipe, Walking
in-place, canonical geometry, cloth+secondary enabled and overlays off. The
before service was the CS-06R `c9d51a3` release build; the after service was
the final CS-06U release binary loopback server with the same asset pack,
topology fingerprint and recipe. Host background load varied and is recorded
in the evidence JSON files.

**Measured cause and fix.** Walking before was **13.54 FPS** (frame p95
95.8 ms / p99 95.9 ms; `LayoutDuration` 3.391 s over the 4 s window,
`LayoutCount` 290; 17 long tasks). Idle (141.65) and orbit (143.85) were
already fast, and cloth/secondary-off (13.84), body-only (14.96), QEM 5000
(13.80) and overlays (13.72) stayed slow, ruling out triangle count, local
skinning, cloth/dynamics and GPU draw load as the dominant cause. The large
visible left panel was being rewritten every frame / ~50 ms during local
playback, forcing continuous style/layout work; the frame trace/profile
showed DOM/layout churn rather than solver/skinning cost. The fix uses
write-if-changed UI updates plus a trailing 190 ms coalesced/deferred panel
flush during continuous drag/scrub (immediate flush if >350 ms elapsed, and
`waitForIdle` flushes before inspection), a contained fixed-height playback
HUD line, a delayed loading badge (avoids layout flashes on fast evaluations),
static bind/cache handling instead of per-frame recomputation, and no
per-frame HTTP. Animation time, deformation, lighting, materials, camera,
resolution, selected geometry and explicitly enabled cloth/secondary are
unchanged; FPS is not faked or clamped.

**Matched after (final audit with Stage B authoring UI enabled):** walking
**143.74 FPS** (frame p50 8.3 ms / p95 12.5 ms / p99 12.6 ms;
`LayoutDuration` 0.009 s / `LayoutCount` 46; 0 long tasks; 0 API requests);
idle 142.08; orbit 143.80; scrub 122.93 (p95 16.7 ms; 8 evaluation requests);
pose edit 112.40 (p95 29.1 ms; 15 evaluation requests); cloth+secondary off
143.63; body-only 143.95; QEM 5000 143.99; overlays 143.99; Animation Studio
idle 240.41 / playing 134.73. Clean walking/pose/scrub windows are separate
from the profile/trace window. The cloak-free review recipe produced walking
143.99 FPS (p95 8.4 ms), scrub 82.49 and pose edit 115.41 in a separate audit.
All measured editing/playback scenarios exceed the 60 FPS target on this
machine; this is evidence for the recorded host/hardware, not a claim for
lower-end machines or software rendering.

Evidence: [`performance_summary.json`](../art/preview/character-studio/cs06u/perf/performance_summary.json),
[`performance_before.json`](../art/preview/character-studio/cs06u/perf/performance_before.json),
[`performance_after.json`](../art/preview/character-studio/cs06u/perf/performance_after.json),
`before_*`/`after_*` screenshots and
[`review_recipe_performance_after.json`](../art/preview/character-studio/cs06u/perf/review_recipe_performance_after.json).
Tracked harness: [`cs06u_perf_audit.js`](../art/lab/character-studio/tools/cs06u_perf_audit.js).
Local ignored traces/profiles: `art/lab/character-studio/out/cs06u/perf/before_walking_profile_trace.json`
and `after_walking_profile_trace.json`.

### CS-06U Stage B — manual equipment/hand authoring, fixture alignment and cloak deferral (2026-12-20 local checkpoint)

**Checkpoint:** `checkpoint-character-studio-cs06u-authoring` on
`wip/character-studio`. Reuses the existing `EquipmentContract`,
`anatomical_handle_v1`, named sockets/support modes, full-finger 66-joint LAS
rig, Animation Studio claim precedence and GLB pipeline. No new autonomous
grip solver, artwork, racial preset, runtime LOD/physics/consumer or gameplay
change.

**Frames and fixture alignment.** Item-local transform (`Adjustment` offset/
rotation/scale), contract handle frame (`grip_anchor_m`/`grip_axes`), palm
mount and per-mode support frame remain distinct and are composed once in
`Attachment::item_frame_with`. Versioned `AttachmentParams` mode offsets
(`mode_offsets[mode] = {offset_m, rotation_deg}`) are relative to the named
mode's actual joint mount; item transforms remain separate. Existing review
fixtures were corrected without changing canonical bind skeleton or meshes:
sword `default_adjustment` offset `[-0.058, 0, 0]`, rotation `[0, 0, -90]`
centres the handle at the palm and puts the blade on the thumb/radial `+X`
side; shield `forearm_strapped` now sits close to the forearm (translation
`[-0.045676, 0.183635, -0.032076]`, quaternion
`[0.1649242, 0.8286378, 0.3173488, -0.4306382]`) and `hand_gripped` follows
`mixamorig:LeftHand` (translation `[0.011508, 0.038869, -0.002283]`,
quaternion `[0.6470746, 0.6470746, 0.2851217, -0.2851217]`); shield grip
anchor `[0, 0, 0.035]`, length `0.11 m`, radius `0.017 m`. Forearm-strapped
mode follows `mixamorig:LeftForeArm`. Bracer, QEM preview, materials, F2B
hair, exterior garment-anchor semantics and existing Animation Studio/Combat
Authoring behavior are preserved.

**Manual hand authoring.** Parts gain `grip_mode` (`procedural` or `manual`)
and versioned `grip_manual_pose.joint_rotations_deg` local Euler XYZ angles
for the wrist plus 3 joints on each of four fingers and thumb (16 editable
joints). Manual claims replace procedural and animation values for exactly
those joints; the procedural pose still fills unclaimed digits; conflicting
manual claims across items are rejected; limit violations (e.g. ±90° wrist
checks) are reported as constraint warnings, never silently clamped or
snapped. Reports expose per-joint owner (`manual_override`,
`procedural_grip`, `animation_pose`, `rest`), manual/procedural/animation/rest
claim counts, reachability, unresolved constraints and handle/support
diagnostics. Manual values survive evaluation, local playback, stop/scrub,
save/reload and GLB export; they do not overwrite an explicit higher-priority
animation claim on unclaimed joints.

**Browser UI.** New **Equipment & hand authoring (CS-06U)** panel provides
viewport click selection of visible equipment, local XYZ translate/rotate
gizmo with labeled axes and numeric parity (mm / degrees), item-transform
undo/redo and reset placement/defaults, optional palm/handle/support axes and
contact overlay, per-mode shield support offset/rotation fields with reset,
grip mode selector, digit/joint selector, numeric local joint angles, set/reset
single joint, capture resolved hand as manual, reset hand, ownership/claims/
constraint diagnostics, and preset name/save/apply/delete controls.
Authoring panel updates are write-if-changed/deferred so the Stage A walking
and editing budgets remain above 60 FPS.

**Versioned presets.** `equipment_presets::EquipmentPreset` schema version 1
(single JSON file per preset in a shared store outside character recipes,
default sibling `equipment_presets/` of the animation store or
`CHARACTER_STUDIO_EQUIPMENT_PRESETS_DIR`; overwrite increments
`preset_revision`) records equipment ID/revision/contract/semantic, rig/mode/
types/hand/required-joint compatibility, item adjustment, support params, grip
parameters, finger closure, grip mode, manual pose and constraints. Character
specific overrides stay in the recipe part state plus optional `preset_ref`;
editing a character after applying a preset does not mutate the shared preset.
API: `GET/POST /api/equipment-presets`, plus `/validate`, `/apply`, `/delete`.
Validation rejects non-finite/out-of-range values, missing joints, incompatible
equipment/rig/revision/mode/hand and unsupported poses with explicit 422
messages (never silent coercion). Legacy recipes without the new fields load
unchanged.

**Export and independent verification.** Existing GLB export carries authored
item transforms, manual grip mode/joint metadata and evaluated manual joint
rotation channels, plus named-mode support weights (shield `hand_gripped`
100% `LeftHand`; sword 100% `RightHand`). Blender 5.3 import of the authored
static/walking exports confirmed 66 bones, posed bone head error 7.07e-7 m,
axis component error 2.66e-6, sword/shield vertex KDTree errors 4.05e-7 /
6.76e-7 m (bracer 2.68e-7 m, hair 2.40e-7 m; blouse 1.54 mm max from
strongest-4 weight truncation), manual joints constant across animated frames
(drift 1.1e-16) while unclaimed body joints animate. Tracked browser workflow
(`cs06u_manual_authoring_verify.js`) passed 38/38 checks headed on Chromium
159/NVIDIA RTX 3070 and headless, covering numeric/gizmo parity, undo/redo/
reset, out-of-range rejection, manual wrist/finger/thumb overrides during
Walking without drift, shield mode/support offsets, preset save/reload/apply
on compatible human female proportions, incompatible/missing-joint/unsupported-
pose rejection, legacy cloak preservation and no console errors.

**Cloak deferral.** No cloak shape/draping/contact/cloth-interchange work was
done. CS-06R solver/cache/export/fixtures remain available as explicit
experimental opt-in. New review recipes
[`dark_elf_equipment_review.json`](../art/preview/character-studio/cs06u/recipes/dark_elf_equipment_review.json)
and
[`human_female_equipment_review.json`](../art/preview/character-studio/cs06u/recipes/human_female_equipment_review.json)
omit `knee_cloak`, set `cloth.enabled: false`, and preserve explicitly requested
pouch secondary dynamics. The historical
`art/preview/character-studio/cs06r/dark_elf_corrected.json` remains
unmodified and still loads with cloak/cloth/dynamics enabled. To inspect the
experimental cloak, load that old recipe or equip `knee_cloak` and enable Cloth
manually; default authoring does not enable it.

**Evidence and limits.** Recipes above; shared presets
[`sword_proxy_sword_manual_review.json`](../art/preview/character-studio/cs06u/presets/sword_proxy_sword_manual_review.json)
and
[`shield_proxy_shield_forearm_close.json`](../art/preview/character-studio/cs06u/presets/shield_proxy_shield_forearm_close.json);
authored state
[`cs06u_authored_state.json`](../art/preview/character-studio/cs06u/evidence/cs06u_authored_state.json);
verification
[`manual_authoring_verification.json`](../art/preview/character-studio/cs06u/evidence/manual_authoring_verification.json),
[`blender_parity.json`](../art/preview/character-studio/cs06u/evidence/blender_parity.json)
and screenshots under `art/preview/character-studio/cs06u/evidence/`.
`phase_cs06u_manual_grip_presets_shield_and_glb` covers the Rust contract.
Final checks: 223 workspace tests, strict Clippy/fmt, Grey Hall zone check,
Character Studio 132/132, Animation Studio 141/141 (including CA checks) and
CS-06U authoring 38/38 pass. Owner visual review remains pending: fixture
corrections and controls are engineering/authoring capability, not final
artistic hand/shield posture or acceptance; QEM target, cloak redesign,
runtime LOD/physics/consumer and D41 artistic authorization remain separate.

## 9. Test matrix and reporting

Keep small original parser/weight/solver fixtures and use rights-verified
assets. Unit tests: direct and weighted binding, axis offsets/scales,
bad mappings and topology hashes, normalized weights, seam propagation,
mask union/removal, layer conflicts, slot validation, source path safety,
save reload and backward compatibility, shared skeleton and sockets,
fixed-step constraint stability, deterministic replay and resets.
Test current walking clip, static bend poses, available run/turn/stop
and inversion on at least three body configurations. Include both
human/dark elf presets, extreme proportions, close-up elbows/shoulders,
hair/ears, crouch knees and garment boundaries. Record screenshots,
synchronized videos and mask/collider overlays; compare before/after
rather than claiming zero clipping. Track asset import/fitting time,
skin/simulation per-step p50/p95/p99, browser end-to-end latency,
viewport fps, geometry/joint counts, memory and export size. Separate
body-only, equipped skinned and dynamics costs; same hardware, camera,
resolution and clip. Initial pilot aim is a responsive >=30 FPS editor
viewport; report actual data, not game's 240 FPS requirement. Later
runtime evaluation requires separately authorized representative crowd
and cave-scene benchmarks against render-budget.md. Do not infer
performance from headless software renderer or one frame.

Phase gates in order: F1 fitted tunic, F2 hair/rigid parts, F3 clipping
diagnostics/corrections, F4 spring chains, F5 cloth, F6 export/performance
review. Stop on failed gate, preserve prior working state. A failed
secondary simulation is not reason to abandon the entire editor.
Document commands, code version, asset manifest/license, tests, metrics,
known defects and owner visual review. Record implementation status
only with evidence. Preserve the local Phase E branch; no remote push
without owner authorization.

## 10. OpenCode handoff (after Phase E review)

Read this document and current local results. Reconcile remote docs without
overwriting newer work. Begin F1 only: implement verified MHCLO-compatible
fitting, skin weights, separate real long-sleeved tunic, non-destructive
coverage mask, material and part picker, save/load, skinned GLB and browser
review across poses/body shapes. Use Rust; Blender only as offline asset
authoring/reference. Do not implement spring chains or full cloth until
the preceding gates pass. Later F2–F6 follow individually with owner review.
No change to production game, rendering decision or primary animation
library. If a reference asset is unavailable, report it and request a
suitable licensed asset rather than building a placeholder and claiming
completion.
