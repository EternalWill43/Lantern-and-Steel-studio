# Procedural tailoring: anatomy, equipment and render cost

Updated 2026-12-23. Experimental engineering plan and review record for Asset Generator
and Equipment Studio. [MEC](modular-equipment-production.md) owns fitting and
interoperability. The generator supplies construction, Studio assembles and
tests, and the [native client](native-3d-runtime.md) consumes derived assets.
The owner's current working limit is **7,500 submitted triangles per dressed
character**. Visual acceptance, production promotion and deployment are separate.

## Findings at `dcc77a0`

* The evaluated hm08 mesh, joint frames, landmark and skinning correspondence
  already exist. The measurement JSON is useful for authoring; live evaluated
  skin triangles and weights are authoritative for fitting. Keep the canonical
  mesh, morphs, original recipes and LAS66 bind data intact.
* The revision 3 linen recipe mixes a 64-sided, 32-level enclosing shell with
  absolute millimetre heights and two independently routed shortest-path
  strips. The saved front view shows wavy straps, an abrupt armhole transition
  and a rounded upper rim. A shortest path on triangulated skin can wander
  sideways. Clearance alone cannot specify a seam, tension or silhouette.
  A separate strip can move away from the bodice during deformation.
* The shell costs 8,960 triangles; each closed 9 × 48 strip costs 1,724.
  The 12,408-triangle garment alone exceeds the whole-character limit by
  4,908. [Evidence](../art/preview/equipment-studio/README.md): rest zero
  body pairs, walk 0.233 s 74 bodice / 0 straps, guard 74 bodice, attack
  0.40 s 132 bodice / 31 right strap. These are triangle pairs at isolated
  times. They measure neither exposed pixels nor penetration depth.
* Slots and layer strings identify pieces. `compile_piece` originally received
  only the body and one recipe. A label cannot describe the space already
  occupied by another garment. The reversible preview mask is restricted to
  recognized opaque coverage; ordinary GLB export preserves the full body.
* The earlier fighter was 49,912 triangles including 13,316 equipment; its
  960×720 single-client smoke at 60 FPS cannot establish 1080p/240 crowd cost.
  Existing Studio reduction experiments include QEM and clustering, with known
  defects. Validate the derived asset separately, including ears and fingers.

## Responsibilities and sequence

1. **Anatomical templates.** Keep schema-v1 components and low-level operations.
   Add compact design controls referring to anatomical regions. Resolve heights
   relative to fitted joints. Use constrained torso contours and smooth shoulder
   sections with common seam vertices. Bridge concavities where fabric spans the
   skin; model garment ease separately from mandatory clearance. Reserve more
   loops for the shoulder crest, bust, openings and bends. First test a single
   sleeveless tunic (500–800 triangles), then changed morphology, then layers.
   [Lower-body patterns](#anatomical-trousers-and-boots) extend this to trousers
   and boots. Extend later to sleeves, gloves, structured collars and hanging
   panels with explicit support ranges. No universal projection for loose cloth.
2. **Binding and safety.** Transfer normalized strongest-four LAS66 weights
   for flexible pieces from surface correspondence. Preserve seam continuity.
   Rigid pieces follow a single joint; segmented plates need individual pivots
   and allowed overlap bands. Use auxiliary bones only where preview and export
   can both deform them. Reject invalid fit before replacing a good assembly.
   Run full sampled clip sweeps separately from cheap interactive snapshots.
   Record the worst frame, affected pieces and raw body/inter-layer pairs.
   Extend with depth, exposed area and pose correctives at shoulders/hips as
   evidence warrants. Frames between samples and transitions require review.
3. **Layers.** Resolve skin → linen → gambeson → mail → rigid protection →
   accessories by region. Use actual underlying fitted surfaces or conservative
   bounds and verify against geometry. Refit affected outer pieces transactionally
   on geometry or equip changes. Keep source JSON unchanged and independent;
   dyes never move vertices. Distinguish hiding for inspection from unequipping.
   Reject unsupported stacks. Later add bounded padding compression, sleeves,
   cuff/gauntlet overlap and explicit compatibility exceptions.
4. **Structured armor.** Begin with fitted rigid torso protection, preserve
   silhouette through motion, then test articulated abdominal plates, shoulders
   and bracers. Author hard edges, thickness where visible, and overlap stops.
   Use textures for chain links, quilting, weave, rivets and embroidery unless
   their outline is visible. Test layered and unlayered alternatives.
5. **Rendering.** Fit at full resolution, generate low-density garment topology
   directly, and derive the body against the remaining budget. Count all visible
   primitives including head, eyes, hair, clothing, armor and worn accessories.
   Report separate weapons/shields in total scene cost. Retain original indices;
   omit only proven opaque coverage with safety bands at neckline, slits,
   armholes, cuffs and hem. Inspect mask-off, mask-on and unequip. Alpha alone
   saves no triangles. Validate each LOD independently; proposed distance targets
   4,000 / 2,000 / 750 require visual testing. Never reduce meshes in the tick.
6. **Runtime.** Use the existing GLB/Vulkan path, shared skeleton, GPU skinning,
   real lighting and depth. Perform construction, fitting, reduction and clip
   sweeps offline or on equipment changes. Profile before introducing batching,
   atlas/material consolidation, instancing, culling, distance-based animation
   rates or caching. Compare 0/1/20/40/100/200 visible actors with different
   animation phases at fixed 1080p settings, moving camera, mixed distances,
   close clusters and paired light/dark scenes. Report CPU/GPU frame times,
   p95/p99, draws, triangles, render vertices, passes, residency and load stalls.
   240 Hz gives 4.167 ms for the entire frame. 40 × 7,500 = 300,000 triangles
   before additional passes. Neither this arithmetic nor a capped run proves FPS.

## Acceptance checklist

Compare with the same character, camera and clip. Inspect front, side, back,
wireframe, shoulders, hem and openings in motion. Check deterministic output,
normalized weights, rest intersections, inversion, silhouette, edge separation,
rigid distances, masked holes, imported shape changes, equip order, invalid
edits, exact save/reload, and animated export parity. Start with the owner dark
elf and neutral body, then thin/heavy, bust, waist, shoulder, height and race
variants. Exercise idle, walk, guard and attack; add run, crouch, twisting,
arm raises and joint extremes when supported. Record skipped inputs. Never
trade visible clipping or holes for a smaller count. A passing budget check
only admits a candidate for visual and runtime review.

## Authoring and reproduction

Use the consolidated Equipment Studio. Save any work before replacing a slot.
The existing revision 3 tunic stays available for comparison. Click **Tailored
linen**, inspect the JSON and **Apply & regenerate piece**. Repeat with
**Gambeson**, **Mail**, **Articulated plate**, **Trousers** and **Boots** in separate slots. **Single
plate** replaces the articulated piece in the same slot for comparison. These are fit studies
using a shared pattern. The materials are simple PBR swatches. Editing the
display layer string does not alter the physical order. The new JSON is a
normal schema-v1 component and works with the existing recipe editor, CLI and
authoring ZIP. Example complete recipe:

```json
{
  "schema_version": 1, "id": "clothing.linen", "name": "Linen tunic",
  "materials": {"cloth": {"color": [0.085, 0.09, 0.105], "rough": 0.91,
                           "metal": 0, "double_sided": true}},
  "equipment_rig": {"schema_version": 1, "contract": "las_equipment_rig_v1",
                    "base_rig": "LAS Humanoid v1"},
  "components": [{
    "id": "linen", "material": "cloth",
    "anchor": {"type":"anatomical_joint","joint":"mixamorig:Spine2",
               "region":"torso","layer":"linen"},
    "geometry": {"type": "tailored_torso", "layer": "linen",
                 "clearance_mm": 3, "ease_mm": [7,4,4],
                 "thickness_mm": 1.5, "strap_width_mm": 28},
    "rig": {"mode":"inherited_body_weights"}
  }]
}
```

| Geometry field | Contract |
|---|---|
| `layer` | `linen`, `gambeson`, `mail`, `plate` in increasing order; at most one equipped pattern per physical layer. |
| `clearance_mm` | 1–15. Minimum signed vertex clearance against skin after fitting. Also contributes to the offset from the adjacent inner layer. |
| `ease_mm` | Three numbers in 0–30: hem, waist, bust. Interpolated along the torso. |
| `thickness_mm` | 0.1–20. Adds occupied space; the visible fabric uses a single surface. Articulated plates also turn their edges inward by this distance. |
| `strap_width_mm` | 18–42. Target across the shoulder; width blends into the sewn ends. The shorter rigid chest band omits straps. |
| `plate_section` | Optional, only for `plate`. Use `chest` or `abdomen` with `articulated_rigid`. Omit for the original one-piece cuirass. |
| `motion_fit` | Optional, flexible layers and `tailored_lower` only. See [Fitting to stored clips](#fitting-to-stored-clips). On by default. |

The flexible pattern uses inherited weights. The rigid fixture uses
`{"mode":"rigid_single_joint","joint":"mixamorig:Spine2","driving_joint":"mixamorig:Spine2"}`.
Construct in body space with no mirror, local transforms, frame, decorations,
deformations or separate fitting override. Use independent components for trim.
Supply a live evaluated body. A measurements-only invocation cannot fit this
pattern. Standalone generator validation fits to skin; Equipment Studio handles
the stack. The original pattern JSON stays unchanged through refits.

The kernel samples horizontal skin sections with heights relative to hips
and shoulders, fits convex supports along 32 directions, relaxes eleven vertical
intervals, shapes the openings, and constructs two shoulder arches from
sagittal sections. Each arch uses 18 spans and shares the torso seam vertices.
The 704 torso triangles plus two 36-triangle straps give 776. The rigid band
uses six intervals (384 triangles). Sparse face and edge probes supplement vertex
projection and the triangle intersection test. These are finite samples,
not a guaranteed continuous minimum distance. A compatible next layer
uses corresponding inner vertices and outward normals. Reject crossed layers
and reversed correspondence at rest. At the armhole, a narrow facing tapers
up to 90% of the added flexible layer's bulk while retaining the clearance
term. Width and ease are targets; the occupied surface of a lower layer takes
precedence. UVs mirror front/back and over the crest for repeating swatches;
unique emblems will need separate UV islands. Other operations remain independently
editable; arbitrary shell/loft pieces and trim do not participate in automatic
layer fitting.

* `POST /api/equipment-studio/pieces/apply` returns `rebuilt_slots`. Affected
   outer patterns refit in physical order within each region even if the assembly JSON was
  stored in another order. Failed edits keep the prior assembly. Hiding a piece
  preserves its physical space. Unequipping or removing it releases the space.
* **Check all clip samples** downloads `GET /api/equipment-studio/sweep`.
  Inspect frame time, body roles, counts and up to 64 affected face IDs per
  contact. It checks the full authoring body, visible inter-slot pairs and
  distinct articulated plate sections in the same slot. Contacts carry
  `max_depth_mm`, `fit_depth_mm` and `submerged_faces`. It excludes imported
  optional parts, other same-slot collisions and time between
  recorded frames. The ordinary report retains fast single-frame checks.
* **Export budgeted GLB** calls `GET /api/equipment-studio/export?budget=7500`.
  Comparison limits: `5000`, `4000`. Visible generated pieces and configured
  modular parts (even hair absent from the fitting preview) reserve their
   actual counts after removing the middle six bands of each flexible torso pattern
   hidden by another visible flexible torso pattern (384 triangles per covered
  piece). Rigid plate never authorizes omission of fabric. Keep the hem,
  armholes and straps. Reduce the remaining body via constrained QEM, using the
   central flexible torso coverage, enclosed lower skin and existing part masks.
   Recheck reduced body vs tailored garments at rest. Reject over-budget artifacts with HTTP 422.
  Check `X-Dressed-Triangles` and `X-Body-Triangles`. The ordinary export
  remains available at original resolution. Regenerate after an equipment
  change. A lower tier can fail if protected detail cannot be reduced enough.
  The GLB stores the breakdown at `asset.extras.generated_equipment_bridge.budget`.
  Its motion summary checks the skinned reduced body against the submitted
  generated equipment. Use the full sweep for contacts between pieces.
   When flexible contacts occur in motion, trace involved reduced
   body vertices to their source clusters, lock those original skin points and
  simplify once more within the same budget. Use the retry only if it passes
  rest validation, reduces the flexible contact total and increases neither
  rest nor aggregate sampled contacts. The original candidate remains available
  if the second pass fails. `initial_flexible_pairs` and `final_flexible_pairs`
  are sums across all samples. `locked_source_vertices` counts extra locks on
  the chosen candidate. Rigid pieces and unrelated shells do not trigger locks.
* The canonical body, source JSON and existing GLB route remain intact.
  Studio sweep and budget reduction are explicit offline operations; they
  can hold the editing session while running. No fitting runs per game frame.

```sh
scripts/cargo-cache.sh linux-x86_64-dev test -p character-studio --test surface_tunic -- --nocapture
scripts/cargo-cache.sh linux-x86_64-dev run -q -p character-studio --bin assetgen -- validate tools/character-studio/assets/equipment_studio/fixtures/tailored_linen.json --preset dark_elf_female
```

## Results and review gates

2026-12-22, `checkpoint-procedural-tailoring-2026-12-22`, starting at
`dcc77a0`. [Studio captures](../art/preview/equipment-studio/tailoring.jpg)
and [GLB and motion results](../art/preview/equipment-studio/tailoring_smoke.json).
The four independent [fixtures](../tools/character-studio/assets/equipment_studio/fixtures/)
are first-party engineering inputs. No imported cloth library or simulation.
The existing owner character, skeletal data, animations and fighter recipes
are unchanged. The previews show the authoring body; the GLB numbers below
come from counting indices on the separately exported derivative.

**Construction.** The flexible piece fell from 12,408 to 776 triangles
(93.7% fewer), with 452 shared vertices. A first 712-triangle version passed
rest but contacted the upper arms in walk and attack. Moving the neckline
without another loop cut across the bust even with clear vertices. Holding
the bust loop, tightening the shoulder paths, lowering the armholes and
tapering the added padding at their edges eliminated the measured flexible
contacts. The side view still shows a gap at the front neckline and shoulder.
The hem and straps have no modeled edge thickness. Inspect those details,
the low armhole and the mirrored UVs before investing in material work.

**Authoring sweep, owner dark elf.** Peak triangle pairs at stored samples,
including body and all visible cross-slot combinations with masks off:

| Configuration | Idle (2) | Walk (30) | Guard (2) | Attack (31) |
|---|---:|---:|---:|---:|
| Linen | 0 | 0 | 0 | 0 |
| Linen + gambeson + mail | 0 | 0 | 0 | 0 |
| Plus rigid plate | 0 | 218 | 290 | 504 |

All four pieces fit together at rest. The peak attack at 0.60 s includes
90 plate/body, 99 plate/linen, 148 plate/padding and 167 plate/mail pairs.
The torso twists relative to Spine2 and the arm enters the upper edge.
**Single plate fails the motion gate.** The articulated variant below targets
0.60 s, walk 0.767 s and guard 0 s. Inflating the whole plate to encompass
the motion would undermine a close fit. A clean sweep still leaves interpolation,
transitions, other poses and self-intersection untested.

**Budgeted derivatives.** Every successful sample used the existing 66-joint
rig and four clips. Only submitted triangles count. The body column includes
the head and visible facial geometry. The default owner config has no hair.

| Export | Body | Hair | Generated equipment | Total |
|---|---:|---:|---:|---:|
| Linen, 7,500 | 6,723 | 0 | 776 | 7,499 |
| Linen, 5,000 comparison | 4,223 | 0 | 776 | 4,999 |
| Linen, 4,000 comparison | 3,223 | 0 | 776 | 3,999 |
| Linen + gambeson + mail | 5,939 | 0 | 1,560 | 7,499 |
| Four torso layers | 5,555 | 0 | 1,944 | 7,499 |
| Linen + fighter trousers and boots | 2,651 | 768 | 4,080 | 7,499 |
| Four layers + lighter trousers and boots | 2,995 | 768 | 3,736 | 7,499 |

The reduced linen body had zero measured contacts at 7,500. For all three
flexible layers, the first pass had 28 pairs over the sweep and a peak of
six in attack. Preserving 68 source points in the second pass removed all
28 while retaining the same count of 7,499 triangles. At 5,000, preserving
94 points removed all 158 sampled linen pairs. At 4,000 the retry with
70 points reduced 306 pairs to eight, with a peak of two in attack.
Four layers omitted 711 source body faces and 768 covered fabric triangles;
the reduced body alone hit the plate in attack (peak 58). The rigid plate
still crosses the fabric; changing the body topology cannot resolve that.
Review every derivative independently for holes, face and hand detail, normals,
skin deformation and opening edges. Triangle limits cannot certify any of these.

The five browser exports also passed binary checks for index bounds, finite
positions, unit normals, joint range and normalized nonnegative weights.
Counting each position accessor once gave 9,935 / 7,823 / 6,586 render
vertices for the three linen tiers, 10,210 for the flexible stack and
10,120 for the four-layer torso.
UV splits and retained vertices in masked pieces still cost memory. Measure
vertex traffic and draw calls before assuming proportional speedups. Compact
unreferenced vertices and evaluate UV seam reduction as separate follow-ups
if profiling shows they matter.

For the two dressed accounting checks, enable `short_swept` and its mask.
The final row modifies only in-memory copies of `fighter.trousers.json` and
`fighter.boots.json`: set every component to 12 sides and 5 levels. This
reduces their cost from 1,256 + 2,048 to 480 + 1,312. Keeping both original
recipes with all four layers left just 1,484 body triangles available and
was rejected for reduced skin crossing linen. The original trousers/boots
had 8/104 raw body pairs at rest; the lighter variants had 8/112. These
legacy lower-body shells need separate fitting work. Against the reduced body,
generated gear in the two dressed exports had 70 and 79 pairs at rest and
peaks of 302 and 289 in walk. With less budget left for body detail, even
the flexible torso can clip: the two dressed exports accumulated 462 and
eight flexible pairs across the sweep. For the first, a retry increased
rest intersections with the tunic and was discarded. No outfit is approved.

**Other builds and regressions.** The documented example and four fixtures
passed standalone CLI validation on the default body and `dark_elf_female`,
`dark_elf_male`, `human_female`, `human_male` with zero degenerate or zero-UV-area
triangles, nonmanifold edges or winding conflicts. Tests refit the entire
stack after changing owner height/weight from 0.68/0.17 to 0.50/0.40.
They cover reversed assembly order, exact source preservation, removal,
hide/equip, invalid edits, duplicate layers, selective rebuilds, budget
rejection and actual GLB index counts. Extreme morphs remain unqualified.
The browser smoke used a temporary loopback Studio on 8788; the existing
session on 8787 kept the same character and pieces. Native crowd performance
remains unmeasured: another game occupied the GPU. No runtime LOD, client,
gameplay or live deployment changes.

## Articulated plate experiment

2026-12-23, `checkpoint-articulated-plate-2026-12-23`, starting at `2ee0801`.
[Editable recipe](../tools/character-studio/assets/equipment_studio/fixtures/articulated_plate.json)
· [Studio views](../art/preview/equipment-studio/articulated_plate.jpg)
· [Export and sweep data](../art/preview/equipment-studio/articulated_plate_smoke.json).

The single plate rotates with `mixamorig:Spine2` even at the waist.
Measuring the animated mail vertices in each candidate joint's local frame
showed less movement near the waist on `Spine` and around the ribs on
`Spine1`. The new recipe uses two `articulated_rigid` components in one
physical slot. Each vertex has exactly one joint at weight 1. No new bones,
corrective poses or per-frame fitting. JSON selects each joint and sets
clearance (14 mm chest, 10 mm abdomen), thickness (2 mm) and ease.

The generator cuts front and back panels from the common torso grid, retaining
the inner layer's vertex correspondence. The chest extends 45% of a row below
the waist seam. Local flare, a tapered rear abdominal lip and a narrower back
near the shoulder blades allow the two joints to rotate independently. These
shape allowances are experimental constants in `tailoring.rs`. Open sides
leave the mail exposed for arm movement. A shared inward rim gives the
outline visible thickness without a second full inside surface. The 282
chest and 176 abdominal triangles include 204 rim triangles. The earlier
single shell stays at 384. No plate hides fabric or skin for budgeting.

Each section must clear the body and all lower layers. Duplicate sections,
mixing a whole plate with a section, a non-plate section, a wrong binding
mode or sections intersecting at rest reject the edit. The animation sweep
also tests the pair inside the plate slot. This matters: the initial split
cleared walk but still had 12 pairs in guard between the plates and 116
total pairs at the worst attack sample. A later iteration cleared the
reduced body while still crossing mail on the back. Checking only body
collisions would have missed both problems.

**Measured motion.** Each row uses 2 idle, 30 walk, 2 guard and 31 attack
samples, with body masks off. The first four numeric columns count the peak
of all intersecting pairs per clip. The last counts the peak involving
either articulated section across all samples. The owner's customized
dark elf and the catalog preset with the same name are different builds.

| Four-layer build | Idle | Walk | Guard | Attack | Plate peak |
|---|---:|---:|---:|---:|---:|
| Owner dark elf | 0 | 0 | 0 | 0 | 0 |
| `dark_elf_female`, `human_female` (each) | 0 | 66 | 0 | 27 | 0 |
| `dark_elf_male`, `human_male` (each) | 0 | 15 | 0 | 55 | 0 |

The remaining preset contacts are between flexible clothing and skin. The
same-slot regression deliberately rebinds the chest to `Spine2` and detects
plate collisions. All five standalone CLI validation contexts listed above
passed with zero nonfinite, degenerate, zero UV area, nonmanifold or winding
defects. The 102 boundary edges are the open inside of the turned rims.

**Export.** Chromium applied the four recipes and exported the owner body
on a temporary development instance (8788), with zero browser errors. Actual
GLB index counts: 5,481 body + 392 linen + 392 gambeson + 776 mail + 282
chest + 176 abdomen = **7,499**. Locking 94 source vertices removed 220
flexible contacts; the reduced body cleared all equipment at rest and across
the sweep. The GLB retained 66 joints and four clips. Reconstructing joint
transforms from the GLB and comparing every posed plate edge length with
its bind length gave maximum drift under 0.000012 mm in 65 samples.

With `short_swept` and the lighter trousers and boots described above,
the regression counts 2,921 body + 768 hair + 3,810 gear = **7,499**.
This remains an accounting example: 79 reduced body/gear pairs at rest,
284 peak in walk, 92 guard and 103 attack. The retry reduced cumulative
flexible torso pairs from 508 to 24. It cannot fix the lower-body fit.

**Review gates.** The side view shows a sizable gap behind the shoulder,
open flanks and no visible connection between front and back. The plates
can look suspended. Compare fasteners, curved returns, back contour and
coverage against the arm path. Check subframes, transitions, masked skin,
the reduced silhouette and additional builds. The adjustable JSON fixture
and six review views are reusable evidence; regenerate the GLB as needed.
The release Studio, gameplay, client and live server remain unchanged.

**Checkpoint validation.** 380 workspace tests passed, 2 ignored; strict
Clippy, formatting, eight zones, fixture hashes and changed links passed.
The local uncommitted `collections.json` had five collections, which failed
the independent catalog test expecting one. The full run used the committed
registry in a private mount namespace. All five `surface_tunic` tests also
passed with the local registry. Managed build cache: about 31 GiB, previously
30 GiB. No native crowd benchmark was run.

## Anatomical trousers and boots

2026-12-23, `checkpoint-anatomical-lower-2026-12-23`, starting at `0593853`.
[Trousers](../tools/character-studio/assets/equipment_studio/fixtures/tailored_trousers.json)
and [boots](../tools/character-studio/assets/equipment_studio/fixtures/tailored_boots.json)
are independently editable first-party engineering fixtures. Apply either
first. `tailored_lower` requires evaluated skin and inherited weights. Its
geometry object for trousers is:

```json
{"type":"tailored_lower","layer":"trousers","clearance_mm":2,
 "ease_mm":[3,6,1],"thickness_mm":1}
```

`layer` selects `trousers` or `boots`. All dimensions are millimetres:
clearance 1–10, thickness 0.1–6 and three ease values 0–20, interpolated from
bottom through middle to top. Thickness adds space to a single surface.
The leather example uses 2 clearance, 3 thickness and `[5,5,3]` ease.
The same body-space restrictions as flexible torso patterns apply.
Neither operation alters measurement-only fighter recipes.

**Construction.** Intersect evaluated skin at heights relative to hip, knee
and ankle joints. A midline slice locates the crotch. Each contour samples
support planes around an ellipse and distributes vertices along radial rays.
Edge and face probes correct chords cutting through the skin. The five
24-point pelvis rings join two legs of thirteen 16-point rings each. Three
additional vertices bridge the midline. Both sides share this saddle and
split its combined thigh influence equally to avoid snapping to whichever
leg happened to be nearest. A dense front strip follows the kneecap;
longer panels behind the knee span the fold. Extra room at the seat tapers
before the waist. A deeper saddle improved some stock fits but reintroduced
thigh crossings on the owner build. The current drop is 6.5% of hip-to-knee
height. The profile constants in `tailoring/lower.rs` remain experimental.

Each boot connects a foot outline, instep and calf without a separate
floating shaft. The toe box uses the low foot's projected footprint;
transverse sole strips bend near the toe joint. A fan triangulated from
the arch produced 69 raw walk pairs against feet and toes. The new strips
removed those contacts. The sole extends below bare foot level by clearance
plus thickness. Check floor placement separately. Mirrored UVs support
repeating surfaces; there is no authored seam or hardware detail.

**Assembly and export.** Changing equipped trousers regenerates the boots
around the actual trouser sections. Hiding preserves their occupancy.
Unequipping or removing trousers fits boots against skin. Torso geometry
is independent. Rest validation checks containment and triangle crossings
at boot cuffs and under the shirt, rejecting an incompatible edit before
committing the assembly. The offline body mask casts horizontal rays and
requires all three skin vertices inside one garment. It retains a 20 mm
band at open edges and all lower garment faces. The canonical body and
full-resolution export remain complete. Lower clothing contacts trigger
QEM locks on pelvis, thigh, shin, foot and toe skin. Finger contacts still
count, but locking finger geometry cannot correct the incoming arm path.
`cumulative_pairs_by_mesh` in each reduced clip separates the contributions.

**Reading the sweep.** `hand_hip_pairs` compares the original posed hands
and fingers against pelvis and thigh faces, classified by the dominant
joint at all three vertices. `peak_hand_hip_pairs` summarizes each clip.
These pairs are separate from equipment totals. They help identify a
source animation problem without suppressing any clothing contacts.
The sweep still excludes general self-collisions, including folds within
one trouser mesh, and samples only the stored poses. With the corrected walk
the hand/hip count is now zero, and so are the owner's trouser contacts below.

**Measurements.** [Studio views](../art/preview/equipment-studio/anatomical_lower.jpg)
and [sweeps, fixture hashes and GLB results](../art/preview/equipment-studio/anatomical_lower_smoke.json).
Each row includes linen, gambeson, mail and articulated plate. Columns show
peak intersecting triangle pairs per clip with masks off. The final two
columns isolate the lower garments and the bare hand/hip diagnostic.

| Authoring build | Idle | Walk | Guard | Attack | Lower peak | Hand/hip peak |
|---|---:|---:|---:|---:|---:|---:|
| Owner with original fighter trousers and boots | 531 | 955 | 575 | 578 | 955 | unmeasured |
| Owner with fitted lower pieces | 0 | 78 | 0 | 0 | 78 | 94 |
| `dark_elf_female`, `human_female` each | 0 | 237 | 0 | 27 | 171 | 120 |
| `dark_elf_male`, `human_male` each | 0 | 56 | 0 | 55 | 56 | 0 |

Original lower pieces cost 3,304 triangles. The fitted pair costs **1,756**
(1,024 trousers, 732 boots), a 47% reduction. All fitted assemblies clear
rest. Across all five builds and 65 poses each, boots and inter-piece
pairs were zero. On the owner, only the left hand and thumb hit trousers.
The four affected walk samples all have hand/hip overlap on the source body:

| Time (s) | Hand/hip pairs | Hand/trouser pairs |
|---|---:|---:|
| 0.100 | 31 | 47 |
| 0.133 | 34 | 62 |
| 0.433 | 94 | 78 |
| 0.467 | 93 | 57 |

Stock builds still have inner thigh contacts,
plus hand contacts on the female builds. A walk peak of 56 on the stock
male builds with zero hand/hip pairs shows why arm correction alone will
leave work at the inseam.

| Reduced build | Body | Hair | Gear | Total | Walk peak | Attack peak |
|---|---:|---:|---:|---:|---:|---:|
| Owner | 3,726 | 0 | 3,774 | 7,500 | 35 | 0 |
| Owner with `short_swept` | 2,958 | 768 | 3,774 | 7,500 | 32 | 0 |
| Female presets each | 3,725 | 0 | 3,774 | 7,499 | 103 | 21 |
| Male presets each | 3,725 | 0 | 3,774 | 7,499 | 15 | 55 |

The owner mask omits 7,532 source faces before simplification. Reduced
counts compare submitted body to gear. Rest, idle and guard were
zero on all six exports. With hair, locking 123 source vertices reduced
cumulative flexible contacts from 268 to 106; all remaining pairs involved
trousers in walk. Without hair, 94 locks reduced 336 to 116, also confined
to trousers in walk. The covered inner thighs disappear from the reduced
body, so a lower count there cannot certify authoring fit. Hair counts
toward geometry cost but is outside the contact sweep. The ordinary
Equipment Studio export retains all 27,596 body and 4,542 equipment
triangles (32,138 total); it omitted modular hair even when configured.
Use the budgeted route for dressed accounting. Direct GLB checks
verified index counts and bounds, finite positions, unit normals, normalized
nonnegative weights, 66 joints and four clips. Both standalone fixtures
passed on the default and all four presets with zero nonfinite, degenerate,
zero-UV-area, nonmanifold or winding defects. The 56/32 open edges correspond
to the waist and leg openings / boot cuffs.

**Next gates.** Compare an isolated walk correction for hand clearance with
the original clip, keeping the skeleton and source animation intact. Test
adaptive inner thigh spacing on the four stock builds with the full skin
visible. Inspect the sharp crease at the saddle, boot toe and cuff shapes,
sole contact with the floor, fabric at openings, reduced hands and faces,
interpolated poses and transitions. These fixtures use plain color swatches.
They have no visual approval or measured native crowd performance.

**Checkpoint validation.** 382 workspace tests passed, 2 ignored. Strict
Clippy, formatting, eight zones, the fixture hashes and changed links passed.
The workspace run used the committed collection and texture registries in a
private mount namespace, leaving local art changes in place. All six
`surface_tunic` tests also passed with the local registries. Two unrelated
Studio HTTP tests timed out on a busy first run; both passed individually
and in the final suite with eight test threads. Chromium on isolated loopback
applied six recipes, exported the GLB and completed the sweep with no browser
errors. A second capture took longer than the harness's ten-second browser
shutdown deadline after saving results; the temporary processes exited.
The release Studio stayed running. Managed build cache: approximately 31 GiB.

## Fitting to stored clips

2026-12-24. A garment that clears skin at rest can still cut into it once both
are skinned. Equipment Studio now corrects flexible patterns against every
stored clip sample when a piece is fitted. The result is an ordinary bind mesh
with the same vertices, faces and weights. Nothing runs per frame.

```json
"motion_fit": {"mode": "clips", "clearance_mm": 1, "max_offset_mm": 25,
               "press_mm": 6, "falloff": 0.35, "iterations": 48, "clips": []}
```

These are the defaults, used when the field is absent. Existing recipes keep
validating and gain the correction. `{"mode":"off"}` restores the resting fit.

| Field | Contract |
|---|---|
| `mode` | `clips` or `off`. |
| `clearance_mm` | 0–5. Gap wanted above posed skin. The resting `clearance_mm` is separate and unchanged. |
| `max_offset_mm` | 0–40. Furthest any bind vertex may move. |
| `press_mm` | 0–15. How far a passing hand or arm may push cloth inward. |
| `falloff` | 0–0.9. How strongly neighbours follow a moved vertex. |
| `iterations` | 1–64 per pass. |
| `clips` | Clip ids to use. Empty means all. An unknown id rejects the edit. |

**Method** (`tools/character-studio/src/motion_fit.rs`). Pose skin and cloth at
each sample and measure signed distance on a grid over every panel. Pull each
violation back through the blended skinning matrix to a bind-space offset, and
keep a step only if it lowers the total violation. Skin the garment covers
pushes it out; the layer below does too. Other limbs may only press it inward,
since growing a garment around a passing hand would hide a contact by inflating
the fit. Hems, cuffs and waistbands stay level. Samples where the bare body
leaves no space for cloth are conceded. The result must still pass the resting
skin, fold and layer checks, or it is scaled back. Each piece records what
happened in `validation.motion_fit`.

Three resting faults were fixed on the way. Leg panels take weights from their
own leg instead of the nearer thigh. Panel support continues on a finer grid
while a panel still crosses skin; before, boots were rejected outright on a
tall, muscular male body. The boot footprint is now measured from the foot's
own floor level.

**Reading depth.** `max_depth_mm` is the deepest sampled gear point below skin.
`fit_depth_mm` counts only points whose resting space above the covered skin is
still free in that pose, so the garment is at fault. The remainder is the body
folding, or another limb closing that space. `submerged_faces` counts panels
wholly below skin, which intersect nothing and so have no pairs.

**Measurements.** These predate the wider clip set and corrected arms, and are kept for
the comparison; [Clips and the arms](#clips-and-the-arms) has the current ones.
Linen, gambeson, mail, trousers and boots with `motion_fit`
off and on. Pairs are summed over the clip; depth is the maximum in
millimetres. Idle, guard, rest and garment-to-garment contacts are zero in
every row. Reproduce with
`cargo test -p character-studio --test garment_motion -- --nocapture`.

| Body | Walk pairs | Walk depth | Attack pairs | Attack depth | Attack `fit_depth_mm` |
|---|---:|---:|---:|---:|---:|
| Owner | 244 → 252 | 11.15 → 10.26 | 0 → 0 | 0 → 0 | 0 → 0 |
| Female presets | 1348 → 1048 | 12.64 → 12.64 | 7 → 3 | 2.33 → 0.50 | 0 → 0 |
| Male presets | 249 → 7 | 4.37 → 0.67 | 127 → 105 | 19.11 → 9.06 | 1.01 → 1.84 |
| Heavy female | 2656 → 1885 | 14.61 → 14.61 | 25 → 3 | 6.88 → 0.61 | 1.30 → 0 |
| Tall, muscular male | 253 → 0 | 6.07 → 0 | 182 → 168 | 18.46 → 14.59 | 0 → 0.38 |
| Lean male | 14 → 2 | 1.29 → 0.01 | 102 → 68 | 18.25 → 9.57 | 1.53 → 0.49 |

Two later changes moved these numbers. Straps now run at 0.19 of the shoulder
width instead of 0.235 and are 24 mm wide instead of 28, which keeps them out of
the crease of a raised arm. Before that, the fitted attack pairs were 6, 222,
40, 216 and 212 for the five lower rows, with `fit_depth_mm` up to 11.46.
`fit_depth_mm` also changed: it now counts ray crossings to find how much free
room there is above the skin. The old nearest-surface test misread skin folded
over itself, and blamed garments for up to 12 mm that no garment could avoid.
Part of the drop in that column is therefore the metric, not the cloth.

The human and dark elf presets differ only at the ears. The last three rows are
the human presets with changed macro weight, muscle and height. The dressed
female export is 7,499 triangles by GLB index count.

**Still open.**

* `sword_attack` from 0.20 to 0.30 s on male bodies. The raised arm folds the
  shoulder onto itself and leaves 0 to 5 mm above most of the crest, so the
  strap still touches skin there. At most 1.84 mm of it counts as fit.
* Inner thighs of fuller figures in the walk.
* Poses between samples, transitions and appearance have not been reviewed.

## Sleeves and bracers

`tailored_arm` builds one open tube per arm from sections across the limb. The
planes turn through the elbow. `layer` is `sleeve` or `bracer`; a bracer fits
over an equipped sleeve, and rigid vambraces and pauldrons refit over both.

```json
{"type":"tailored_arm","layer":"sleeve","span":[0.38,1.78],
 "clearance_mm":2,"thickness_mm":1.5,"ease_mm":[2,5,1]}
```

| Field | Contract |
|---|---|
| `span` | Upper and lower opening. 0 is the shoulder joint, 1 the elbow, 2 the wrist. Between 0.15 and 1.97. |
| `clearance_mm`, `thickness_mm` | 1–10 and 0.1–8. |
| `ease_mm` | Upper opening, middle, lower opening; 0–25 each. |
| `motion_fit` | As above. |

`arm_patterns_follow_the_bending_arm` measures the two fixtures on all six
bodies. Idle is clean and `fit_depth_mm` stays under 1.5 mm in walk and guard.
In the attack the elbow closes fully, the skin folds onto itself and the sleeve
folds with it: up to 5,664 cumulative pairs, 9.5 mm deep, of which at most
6.5 mm counts as fit. A few specks of skin show inside the closed elbow on the
male body. The sleeve fixture now allows the clip correction 8 mm, which clears the heavy
female body's sleeves of the linen and changes the owner build little. Gloves and collars have no fitted pattern yet.

A recipe with none of the fitted geometry types keeps the shape it was authored
with. Equipment Studio now lists what such a piece cuts through at rest, both
skin and other worn pieces, as a warning on the piece and an error toast when it
is applied. `armor_gothic`, `armor_steel`, `dress_dark_elf` and `dress_kirtle`
have no `equipment_rig` and are refused with that reason. Equipment Studio does
not list them; they remain Asset Generator models.

## Clips and the arms

Garments, plates, the sweep and the reduced export use the clips a character will
actually play. `assets/equipment_studio/clip_set.json` lists them in groups: the four
basic clips, normal and guarded gaits in eight directions, the combat sequences, and
stances held while the look travels round its limits. That is 34 clips and 1,884
samples instead of 4 and 65. Add an id to a group to have it listed, fitted and swept.

`walk` and `sword_attack` are derived: the source clip with the upper arms turned clear
of this body and this outfit. [How the turns work](animation-studio.md#arms-clear-of-the-body).
`walk_source` and `sword_attack_source` are the same two untouched, for comparison.
Heavier bodies and bulkier outfits hold the arms wider, so the clips are rebuilt when
the outfit changes.

**Fitting.** Cloth is fitted to the 40 most different poses for that piece, out of all
1,884, plus rest. Plates also take every sample of the basic clips. Using 400 poses gave
nearly the same contacts at five times the cost. A plate that these poses would cut back
until it touches the resting body is fitted to fewer; `swept_samples` says how many.

**Sweeping.** `clip_sweep.rs` checks every sample on all cores. Guarded and combat clips
also carry a sword and shield, reported as `weapon_contacts` and never added to the gear
totals. The report also counts bare hands against hips, legs against each other, and arms
against the head.

**Result.** On all seven bodies tested, and in both outfits below on six of them,
hand/hip, leg, arm/head, sword and shield contacts are **zero in every clip**. Before, the
source walk had 252 hand/hip pairs on the owner, 463 on the female and 717 on the heavy female.
Two library poses were changed to get the sword clear: the wind-up of the thrust and
the end of the first light swing. Plates stay rigid (edge change under 0.001 mm).

Linen, gambeson, mail, trousers and boots, before (`main` at 2768eb3) and after. Pairs are
summed over the clip, depth is the maximum in millimetres:

| Body | Walk pairs | Walk depth | Attack pairs | Attack depth | New clips without contact | Deepest in new clips |
|---|---:|---:|---:|---:|---:|---:|
| Owner | 252 → 0 | 10.3 → 0.0 | 0 → 0 | 0.0 → 0.0 | 26 of 30 | 4.7, `seq_block_swing_recover` |
| Female | 1048 → 36 | 12.6 → 1.3 | 3 → 0 | 0.5 → 0.0 | 24 of 30 | 7.0, `seq_block_swing_recover` |
| Male | 7 → 3 | 0.7 → 0.2 | 105 → 60 | 9.1 → 0.9 | 21 of 30 | 7.7, `seq_block_swing_recover` |
| Heavy female | 1885 → 350 | 14.6 → 5.0 | 3 → 0 | 0.6 → 0.0 | 23 of 30 | 9.9, `seq_block_swing_recover` |
| Tall muscular male | 0 → 0 | 0.0 → 0.0 | 168 → 180 | 14.6 → 17.5 | 18 of 30 | 1.7, `look_walk` |
| Lean male | 2 → 2 | 0.0 → 0.0 | 68 → 0 | 9.6 → 0.0 | 22 of 30 | 3.8, `seq_block_swing_recover` |

The two kinds of contact in the sweep:

* `body_self_pairs`: the bare skin under the gear has less free space there than the
  material alone needs. The body touches itself and nothing can fit. Where the skin a
  garment covers folds onto itself, as inside a closed elbow, two layers of material count.
* `equipment_pairs`: everything else, which a better fit or another motion could resolve.
  `equipment_depth_mm` is the deepest of these.

A point past an open rim, such as an armhole, is beside the garment, not inside it, and
no longer counts as depth. Before that, a sleeve passing the linen's armhole read as 25 to
34 mm deep on the owner build.

Linen, trousers, boots, sleeves, bracers and the fitted plate kit, equipment pairs and
deepest equipment contact in millimetres, over all 34 clips. "Before" is the same clips at
10099d6 with the split added:

| Body | Guarded gaits | Look limits | Attack | Sequences | All equipment pairs | All pairs, both kinds |
|---|---:|---:|---:|---:|---:|---:|
| Owner | 0 → 0 | 835 → 186, 23.5 → 5.6 | 2282 → 2255, 24.8 → 22.0 | 6662 → 4630, 34.1 → 8.5 | 9779 → 7071 | 16975 → 15965 |
| Female | 1887 → 0, 3.1 → 0 | 2132 → 914, 53.8 → 1.9 | 1610 → 1369, 5.2 → 5.0 | 12790 → 7256, 24.4 → 22.0 | 18583 → 9697 | 25688 → 19999 |
| Male | 1185 → 0, 0.4 → 0 | 16907 → 2480, 15.5 → 11.9 | 2904 → 2115, 17.6 → 16.8 | 18795 → 4963, 29.4 → 16.8 | 39885 → 9602 | 58680 → 29246 |
| Heavy female | 5107 → 7, 23.1 → 0.8 | 9277 → 1120, 79.9 → 3.6 | 1696 → 1102, 12.8 → 6.7 | 25592 → 4586, 34.2 → 25.0 | 42573 → 7422 | 53743 → 20061 |
| Tall muscular male | 30 → 30, 0 → 0 | 14410 → 1335, 24.4 → 8.3 | 2499 → 2358, 26.1 → 24.3 | 13886 → 7765, 20.3 → 20.4 | 30842 → 11505 | 42560 → 29420 |
| Lean male | 0 → 0 | 15268 → 1576, 13.0 → 11.1 | 2661 → 1999, 16.9 → 15.0 | 16185 → 4258, 29.3 → 18.6 | 34187 → 7882 | 48459 → 22856 |

Part of the drop in equipment pairs is the two-layer rule moving elbow folds to the other
column, and part of the drop in depth is the rim rule. The last column counts both kinds
and does not depend on either. Without plate, equipment pairs went from 3349 to 1968 on the
heavy female, 1230 to 590 on the male and 513 to 464 on the female body; the others are
unchanged or within 13 pairs. The heavy female gained 3 pairs, 0.7 mm, in the attack.

**What changed.**

* *Guard arms.* The outward turn of the arms on guard, blocking and looking is measured
  from the worn outfit as it already was for the walk. It is 0° on the owner and male
  bodies and up to 3.3° and 6.8° for the shield arm on the female and heavy female in plate.
* *Look limits.* Side straps, breast and back plate may lift further (`max_lift_mm`), and the
  gorget is lower in front (`trim`), so the chin has room when the head dips and turns.
* *Mirrored plates* meet every chosen pose left for right too, so both sides are cut alike:
  the shoulder caps lose 12 mm on both sides where only the right one did.
  Overlapping cuts from successive rounds no longer add up past `relief_mm`.

**What is left, and why.**

* *Sleeves and bracers at the bent elbow.* Still most plate-kit pairs. The source attack
  bends the right elbow to 149°, where the skin itself passes through itself. Opening the
  sleeve there would show, and limiting the elbow would change the swing. Not done.
* *Right arm across the breastplate* on the follow-through of a swing, about four samples in
  each of three sequences: sleeve and upper arm enter the breastplate corner by up to 25 mm
  on the heavy female and 16 mm on the male body. The sword arm would have to swing wider.
* *Vambrace against sleeve and forearm* in the attack, 22 mm on the owner, for the same
  149° elbow. Starting the vambrace lower cut the depth to 14 mm but left a thin wristband.
* *Gorget and jaw* on male bodies at the look limits, up to 12 mm. The neck joint is only
  42 mm long there against 68 mm on the owner.
* *Shoulder caps* keep a slightly uneven edge and cut into the plate below by up to 2 mm.
  More lift clears that but makes the caps stand off the shoulder.
* *Inner thighs* on female and heavy female bodies still touch in the walk.
* *Tall, muscular male attack.* Arm and strap contacts of up to 24 mm. The body folds there.

**Cost** (release build, best of four, all five garments and the plate kit worn; the PC was
in use and its speed varied by about half during the day). Times are the fast and slow
readings where both were taken:

| | Before | After |
|---|---:|---:|
| Import a character, seconds | 1.2–1.4 | 0.6–1.0 |
| Trousers, heavy female | 1.7 | 1.0–1.4 |
| Sleeves, heavy female | 1.8 | 0.8–1.3 |
| Linen, heavy female | 1.2 | 0.65–0.9 |
| Cuirass, heavy female | 0.85 | 0.5–0.7 |
| Full sweep, 1,884 samples | 43–57 | 3–5 |

"Before" was read in the fast state. In the slow state trousers and sleeves are over a second on every body.
Surfaces posed many times share one search tree, queries stop at the distance
that matters, and a plate whose surroundings did not change is not refitted.

Reproduce with `cargo run --release -p character-studio --example clip_sweep_report -- out.json`.
[Before](../art/preview/equipment-studio/clip-sweep/before.json),
[after, per clip and body](../art/preview/equipment-studio/clip-sweep/after.json),
[walk](../art/preview/equipment-studio/clip-sweep/walk-front.jpg) and
[attack](../art/preview/equipment-studio/clip-sweep/attack.jpg), source above and corrected below, and plate on the
[owner](../art/preview/equipment-studio/clip-sweep/plate-owner.jpg),
[female](../art/preview/equipment-studio/clip-sweep/plate-female.jpg),
[heavy female](../art/preview/equipment-studio/clip-sweep/plate-heavy-female.jpg) and
[male](../art/preview/equipment-studio/clip-sweep/plate-male.jpg) bodies.
Not reviewed by the owner. Poses between samples and transitions are not swept.

## Fitted rigid plates

`fitted_plate` geometry covers breast and back plates, lames, pauldrons,
vambraces, greaves, gorget and helmet. A plate follows exactly one LAS66 joint,
so animation can move it but cannot bend it. Recipes that bind it any other way
are rejected. The shape is solved once, when a piece is equipped or refitted:

1. A convex contour is taken over the evaluated body and everything worn
   beneath, then raised until it clears that support by `clearance_mm` plus
   `thickness_mm`.
2. The chosen poses ([Clips and the arms](#clips-and-the-arms)) are expressed in the plate joint's frame. The plate is
   raised over that swept surface by at most `max_lift_mm`. Demands beyond twice
   that limit are treated as limbs passing in front and ignored.
3. `overlap` measures how much of the neighbouring plate stays covered over all
   poses, and lengthens the edge (up to 60 mm) until `min_mm` holds.
4. `relief_mm` lets an edge be cut back where motion drives it into the body or
   a layer beneath. It defaults to 0. Plates on the centre line are cut the same
   on both sides, and so is a mirrored pair. A relieved edge steps at most 4 mm per column.

```json
{"id":"lame","material":"steel",
 "anchor":{"type":"anatomical_joint","joint":"mixamorig:Spine"},
 "geometry":{"type":"fitted_plate",
  "axis":{"from":"mixamorig:Hips","to":"mixamorig:Spine1","reference":"front"},
  "span":[0.48,0.95],"arc_deg":[-180,180],"columns":16,"rows":2,
  "clearance_mm":3,"thickness_mm":2,"max_lift_mm":20,
  "overlap":{"component":"fauld","min_mm":6},"stack":2},
 "rig":{"mode":"articulated_rigid","joint":"mixamorig:Spine"}}
```

`span` runs between the two axis joints, and `trim` replaces it with an outline
of `[degrees, start, end]` points. `stack` orders pieces from inner to outer.
`mirror` fits the other side over its own support, with the poses of both sides.
A change to a layer refits the plates that rest on or touch it; a plate that cannot clear its support
at rest rejects the whole edit and keeps the previous outfit.

Materials accept `"stiffness": "rigid"` or `"flexible"`. A rigid material on a
component that would deform is an error. Metal without the field that is bound
`flexible_weighted` gets a warning, except mail. `/api/equipment-studio/sweep`
reports edge change, strain and deviation from a solid for every mesh, under
`rigidity` in each clip.

The examples are `fitted_cuirass`, `fitted_pauldrons`, `fitted_vambraces`,
`fitted_greaves` and `fitted_helmet` in the Equipment Studio fixtures.

### Shoulder pivots

A plate may also name `las_equip.LeftShoulderPivot` or its right counterpart.
Each pivot hangs from the clavicle, sits at the arm joint and takes 70% of the
upper arm's rotation, so a shoulder cap travels between the two joints and stays
rigid. LAS66 is unchanged. The preview adds two bones. The GLB gives capped
meshes a second skin of 68 joints with the pivot animation baked per clip, and
the body keeps its 66-joint skin.

### Measurements

Reproduce with `cargo test -p character-studio --test rigid_armor -- --nocapture`.

| | Edge change | Peak pairs in attack |
|---|---:|---:|
| `fighter.cuirass`, skinned | 34.69 mm (40.27 before band fading) | 186 (246) |
| Fitted kit, 16 plates, owner build, before shoulder caps | under 0.001 mm | 116 |
| Fitted kit, 16 plates, owner build | under 0.001 mm | 173 |

The first row is the old cuirass alone; the second is the cuirass, pauldrons,
vambraces, greaves, gorget and helmet together over linen, trousers and boots.
The test covers six outfits: the owner build with linen alone and with gambeson
and mail added, and each stock preset with one of those two sets. Idle, walk and guard
have no plate contacts in any of them, and the attack peaks at 80 pairs. Trunk plates and greaves never touch a garment or each other in any sample. The dressed budget export has 7,500 triangles, 66
canonical joints, two shoulder pivots and four clips. Replaying its own skinning data gives an edge change below
0.001 mm.

### Still open

* The stored attack puts the bare right arm 12 to 33 mm into the bare head. The
  corrected attack played by default clears it; the source clip still does it.
* The right shoulder cap covers skin that was bare before, and the raised arm
  folds into it: up to 58 pairs in one sample, 22 mm deep on the worst body, of
  which at most 2 mm counts as fit. It also dips up to 10 mm into the plate below it.
* The owner's follow-through touches the breastplate in two samples, by 7 mm over
  linen and 12 mm over gambeson and mail.
* The cuirass has side straps but no shoulder straps, buckles or hinges. The
  breast and back plates stop below the neckline and shoulders.
* Sweeps cover the stored samples, not the frames between them or transitions.
* Older `flexible_weighted` recipes still fit without regard to inner layers.
  Their bands now fade over 30 mm. On the old linen tunic that cuts the largest
  edge change from 55–60 to 33–36 mm and contacts by 7 to 15%; the plain tunic
  changes by a few percent either way.
* None of this has had visual review by the owner.
