# Character Studio — derived low-poly meshes and LOD proposal

**Current (2026-12-22, D54): 7,500 triangles for the fully dressed character.**
See [procedural tailoring](procedural-tailoring.md) for budget enforcement and
the reduced GLB experiment. The 5,000 figures below remain historical proposals
and a comparison tier.

**2026-12-20.** Owner preference: target approximately 5,000 triangles per
model and provide a downgrading mechanism. Documentation authorized only.
The Dark Messiah model screenshot in Counter-Strike 1.6 establishes an
acceptable visual reference, not the actual polygon count of those models
or a final art-style decision. F2A remains unchanged; see [F2B texture/UV
proof](character-studio-appearance.md#f2b--bounded-procedural-sculpted-hair-proof). D41 and D42 remain in force.

## 1. Target and accounting

Interpret the approximate target as the complete visible ordinary humanoid
LOD0, not just the unclothed body. Include head, hair, garments, armor and
worn accessories. Independent weapons/shields have separate tracked
budgets, but include them in total visible scene cost. Count exported
triangles after triangulation and masking, across all visible primitives;
also report render vertices (including UV/normal splits), joints, material
primitives, draw calls and texture memory. This accounting and the flexible
allocation below are proposed, not a hard per-slot cap or admission rule.

| Component | Illustrative LOD0 triangles |
|---|---:|
| Body and head | 2,500 |
| Clothing and armor | 1,500 |
| Hair | 500 |
| Worn accessories | 500 |
| Total | 5,000 |

Reallocate as needed: fully covered armor need not retain an invisible
body underneath, subject to validated coverage/masks and equipment changes.
Preserve source anatomy and do not remove visible regions to conceal bad
fit. The current 27,596 visible-triangle hm08 body and 7,104-triangle F2
hair are authoring/engineering baselines, not runtime targets. The 10,000
triangle Custom Models Blackguard is an experimental external asset, not
accepted rig/art quality. At 40 visible 5,000-triangle actors the nominal
character geometry is 200,000 triangles before weapons and additional
passes; this is arithmetic, not a measured frame rate.

The [F2B short swept fixture](character-studio-appearance.md#short-swept-review)
submits 768 triangles, 500 render vertices and one textured primitive.
This exceeds the illustrative hair allocation by 268 triangles while
remaining within the exploratory 300–800 range. It has a different
silhouette from the ponytail. No full-character reduction or LOD was
performed; keep F6 and R3D-6 separately gated.

## 2. Preserve authoring authority

Keep hm08 vertex identity, canonical topology, morph data, anatomical
landmarks, MHCLO correspondence, rig hierarchy/local axes, sockets, full
precision weights, recipes and existing checkpoints unchanged. Fit anatomy,
parts, masks and corrective deformation in the existing canonical authoring
contract. Export derived render geometry with its own versioned topology,
source fingerprint, mapping and provenance. Never destructively decimate
the canonical asset. Support regeneration when the recipe changes; no
per-frame mesh reduction, or arbitrary topology changes during animation.
External compatible rigged assets may use a separate reduction path;
do not assume they have hm08 correspondence.

## 3. Candidate offline reduction mechanisms

Compare two approaches on one representative dressed humanoid:

- Attribute-aware quadric error metric simplification: evaluate geometric
  error with constraints/penalties for silhouettes, boundaries, UV seams,
  normals, material boundaries, anatomical regions, skinning and morph
  correspondence. Weld only where semantically safe; preserve split
  render vertices at real seams.
- Reusable low-poly humanoid topology with stable canonical surface
  correspondence: author/derive once, map positions and weights from
  the fitted source, and reuse across compatible recipes. Test whether
  repeatable deformation and morph handling justify the extra authoring.

No library or algorithm selected. Use Rust for project tooling consistent
with AGENTS.md; any external offline comparison is not a runtime
dependency. Protect face/ears, fingers and knuckles, joint loops at
shoulder/elbow/hip/knee/ankle, silhouette and hard armor edges; reduce
large flat or gently curved surfaces more aggressively. Preserve
material/UV boundaries, fit/coverage, intentional gaps and normals.
Independent part simplification must not introduce new seams or exposed
body holes. Rigid armor remains rigid, not blended indiscriminately.

Derive normalized skin weights using source correspondence or a validated
attribute transfer, with strongest-four export rule and no unweighted
vertices; preserve correct fitted inverse binds and skeleton/socket
contract. Transfer/recompute normals and tangents appropriately; preserve
UV texture orientation and seams, or explicitly rebake to a new atlas if
needed. Optional high-to-low normal/material detail baking is a candidate,
not a requirement. Do not bake environmental light into albedo. For
dynamic cloth, corrective shapes or secondary chains, prove correspondence
and supported export representation; do not imply arbitrary cloth
simulation survives GLB. If a reduced part cannot preserve required
motion, reject or retain a higher-detail exception pending owner review.

## 4. Proposed LOD tiers and runtime boundary

| Tier | Candidate triangles per complete character |
|---|---:|
| LOD0 nearby ordinary gameplay | 5,000 |
| LOD1 medium | 2,500 |
| LOD2 distant | 1,000 |
| LOD3 far crowd | 400 |

These are candidate tiers, not adopted thresholds. Generate and validate
meshes offline; runtime R3D-6 selects precomputed assets by measured
projected screen size with hysteresis, not live decimation. Preserve
actor root, scale, rig/socket alignment, animation phase, equipment
identity, lighting and occlusion. Evaluate transition popping,
silhouette loss and memory residency; no gameplay or collision authority
changes with visual LOD. Existing fallback remains intact. Measure before
selecting thresholds, batching or instancing policy.

## 5. Proposed bounded proof and acceptance

Add offline reduction validation to F6/CS-06 when separately authorized.
Do not block F2A, F2B, F3–F5 on optimization. Compare canonical and reduced
variants under matched cameras, clay/material and actual lantern lighting
when the runtime stage permits. Test human and dark-elf male/female and
supported morphology extremes; use walking, running where available,
crouch, shield raise, sword attack, finger closure and head/ear motion.
Inspect front/side/rear/three-quarter, face/hands closeups, joints, hairline,
clothing fit, silhouette, UV texture seams and rigid armor. Compare
neutral and animated surface error by region; report penetration,
degenerate/inverted triangles, weight normalization, missing surfaces,
material/texture integrity and ambiguous cases. No arbitrary universal
error threshold or claim of zero clipping; owner visual review decides.
Verify reproducible output, recipe save/reload, bind and GLB roundtrip,
animation compatibility and source hashes unchanged.

Record triangle counts, render vertices, material primitives, texture
memory and offline processing cost; later R3D-6 measures representative
moving crowds (including 20–40 actors and larger stress cases where
appropriate), CPU/GPU frame and pass times, draw calls, skinning,
overdraw, allocations, LOD switching and memory at 1080p/240 against
[render budget](render-budget.md). No guarantee of 240 FPS from triangle
counts alone.

A future optimization workspace may show source/reduced views, selectable
triangle targets, protected regions, skin-weight diagnostics and animation
preview before export. This is a UI proposal, not authorized work.


## 6. F6B proof result (2026-12-20)

The bounded offline proof is recorded in the
[F6 checkpoint](character-studio-modular-parts.md#f6-implementation-checkpoint-2026-12-20-local-candidate)
and [reduction.json](../art/preview/character-studio/f6/reduction.json).
Attribute-preserving spatial clustering produced 4,974 / 2,501 / 998 / 400
humanoid triangles (excluding rigid weapons/shields) with normalized weights,
UV corner preservation, stable morph remapping and 66-joint animated GLBs
imported by Blender. However, matched canonical/reduced renders show visually
unacceptable facial, ear, finger, garment-seam and surface-patch degradation
at every tier, including 5,000. The target counts are demonstrated but the
simplifier is **not accepted as production LOD0**; the blocker is topology
collapse across feature/UV/joint loops. Candidate next step is constrained QEM
or a reusable authored low-poly humanoid with canonical correspondence,
protected face/ears/fingers/joint loops and weight/UV/material constraints.
No runtime LOD selection, crowd benchmark or R3D-6 integration was done.

## 7. Owner review — quality and interactive preview follow-up

The owner could not find a reduced model in the editor and saw about
27.5k physical triangles after loading the complete recipe. This is a
reported HUD value, not a verified equipped/reduced count. The existing
API/export proof is insufficient for interactive authoring. Follow
[Phase F acceptance](character-studio-phase-f-acceptance.md#4-quality-preserving-reduction-and-interactive-preview)
for constrained QEM or reusable correspondence-based topology, matched
regional/pose quality checks, actual reduced viewport geometry, clear
body/parts/equipment/masked/submitted counts and explicit export of the
selected derivative. Preserve the clustering result as rejected baseline;
no runtime LOD or production-quality claim from hitting a count.

## 8. CS-06R Stage 3 constrained QEM and Geometry optimization panel (2026-12-20)

**Status:** candidate derivative and interactive preview implemented; owner
target/quality selection remains pending. The F6 clustering evidence is
preserved and the original clustering implementation remains selectable in the
API/panel with an explicit **rejected comparison baseline** label. No runtime
LOD/R3D-6 integration was done.

### Algorithm and protections

New Rust module `qem.rs` implements deterministic constrained quadric-error
edge collapse with no new dependency. Tri/quad face planes accumulate
area-weighted quadrics scaled by protected-region importance (head/face 8x plus
ear/temple guard, fingers up to 12x, hands 2x, blended joint loops 1–5x, feet
3.5x, eyes/teeth/lashes 6x, rigid parts 2.5x). Boundary and material-boundary
vertices are locked; collapses enforce the manifold link condition, reject
non-manifold edges and reject any collapse that degenerates or folds an
affected face. The edge-optimal point lies on the collapsed edge, so every
reduced vertex carries a normalized linear source map over canonical hm08
vertices. Surviving faces keep material assignment and original per-corner UVs
(so UV seams stay split in render primitives). The canonical mesh, source part
geometry, rig, morph targets and recipe are never modified.

The stable equipment-specific blouse body mask (4,016 canonical body source
triangles) is applied before body QEM: hidden skin is omitted only under the
existing validated garment coverage, exposed mask-boundary vertices are locked,
and hidden skin can no longer poke through an independently simplified
garment. This is the documented equipment-mask exception in section 1, not
canonical anatomy deletion. Rigid weapons/shields remain untouched and are
included in both preview and reduced GLB. Eyes/teeth/eyelash helper shells are
preserved in the QEM body (clustering dropped them).

### Measurements on `dark_elf_corrected.json`

Canonical accounting clarified: body source is **27,596 body render triangles**
(skin + eyes/teeth/lashes), not collision faces or the submitted total. Of
those, **4,016** are hidden by the blouse mask, leaving 23,580 submitted body
triangles; visible parts are 6,384 triangles (hair 768, clothing 3,848,
armor/worn 704, weapon 232, shield 832). Canonical visible submitted total is
**29,964 render triangles** (33,980 source body+parts before mask); 15,063 body
render vertices + 3,649 part render vertices = 18,712. The old HUD label and
new status line/panel now explain this explicitly.

| Candidate | Humanoid tris (excl. weapon/shield) | Visible submitted tris | Body tris | Render vertices | Body surface error mean/p95/max (mm) | Walking error mean/p95/max (mm) | Nonmanifold edges | Folded edge pairs | Generation ms |
|---|---:|---:|---:|---:|---|---|---:|---:|---:|
| QEM 7500 closeup candidate | 7500 | 8564 | 4272 | 10348 | 0.140 / 0.535 / 1.400 | 0.155 / 0.559 / 1.433 | 0 | 45 | 751 |
| QEM 5000 balanced target | 5000 | 6064 | 2784 | 8342 | 0.273 / 0.951 / 2.632 | 0.294 / 1.026 / 3.809 | 0 | 53 | 713 |
| QEM 2500 mid-distance | 2500 | 3564 | 1350 | 5394 | 0.611 / 1.885 / 5.555 | 0.629 / 1.950 / 5.555 | 0 | 81 | 712 |
| QEM 1000 distant | 1000 | 2064 | 538 | 2569 | 1.411 / 5.294 / 9.076 | 1.370 / 5.180 / 12.192 | 0 | 87 | 722 |
| QEM 400 distant | 634* | 1698 | 340 | 1733 | 6.511 / 7.032 / 148.190 | 9.946 / 7.032 / 229.361 | 0 | 57 | 803 |
| Clustering 5000 rejected | 4970 | 6034 | 2482 | 7101 | 30.364 / 187.480 / 260.572 | 29.327 / 179.354 / 276.587 | 279 | 217 | 50 |

*QEM 400 stops at 634 because boundary-lock constraints prevent further valid
collapses; it is a distant experiment, not an exact-count claim. QEM targets
7500/5000/2500/1000 hit exactly; weapons/shields (1,064 triangles) are
untouched in every reduced submission and excluded from the humanoid budget.

QEM 5000 region source→derivative errors (mean/p95/max mm): head/face
1.02/2.63/4.54, ears/temples 1.01/2.53/4.53, hands/fingers 1.29/3.21/6.88,
feet 1.95/4.85/9.83, torso/limbs 1.06/2.78/9.04. QEM 7500: head/face
0.70/1.68/2.82, ears 0.72/1.74/2.64, hands 0.81/2.00/5.51. Normal error
(unsigned angle to nearest reduced face normal, mean/p95/max): QEM 7500
16.14/45.90/89.39°, QEM 5000 19.43/56.58/89.82°, clustering 35.61/81.49/90.0°.
All QEM tiers report 0 non-manifold edges, 0 degenerate triangles, 0 non-finite
UVs, 0 unweighted vertices and normalized strongest-four weights (max sum error
<1e-4); UV seam clusters are retained (2,024 at 7500, 1,370 at 5000) with
per-corner UVs copied from surviving source faces. Reduced/source UV-degenerate
triangles are 604/1768 at 7500 and 466/1768 at 5000; the 1,768 source
degenerate UV triangles belong to zero-UV rigid prototype accessories and
untouched weapon/shield meshes, not new seams. Topology JSON memory is ~973 KB
at 7500 / ~810 KB at 5000.

### Interactive Geometry optimization panel and export

The real browser panel replaces the viewport with Rust-derived reduced meshes
(actual topology/UV/weights, not a label over the canonical model), supports
orbit/zoom through the existing camera, wireframe toggle, A/B canonical/reduced
toggle with the same camera, reduced animation playback using the same local
pose/skin matrices, progress/elapsed state, explicit **STALE** on
state/selection changes, explicit **ERROR · canonical shown (no reduced
fallback)** and disabled export on failure, and a candidate-quality/count/
diagnostic panel. The old HUD line now reads canonical visible submitted/
category/mask counts and adds the selected reduced count when staged. Export
button downloads the selected algorithm/target GLB only when the matching
derivative is current; reduced GLB metadata records algorithm, target,
humanoid/submitted counts, untouched parts and unsupported live cloth/
secondary effects.

Measured browser workflow (`cs06r_geometry_review.js`): generation ~2.78 s
including click-to-ready; QEM 5000 preview 2.42 s round-trip (Rust topology
~0.71 s); QEM 7500 preview 2.64 s; displayed triangles 6,064 / 8,564 and
displayed body render-vertex counts match payload exactly; reduced animation
delta 0.048 m between sampled frames with finite coordinates; A/B and wireframe
visibility pass; stale label captured on algorithm change; synthetic 500 shows
explicit error/canonical state with export disabled and no silent fallback;
export QEM 7500 GLB 2,778,840 bytes in 0.98 s with 8,564 GLB triangles matching
preview counts.

Exports: canonical static/animated 6.30/6.38 MB; QEM 7500 static/animated
2.78/2.82 MB (measurement path) / 2.85 MB both-variant export; QEM 5000
2.65/2.69 MB measurement / 2.73 MB both-variant; clustering 2.65 MB animated.
Blender 5.3 imported canonical and QEM 7500/5000 static+animated GLBs with 66
bones, exact triangle counts (29,964 / 8,564 / 6,064 after excluding Blender's
importer-generated bone-display Icosphere) and two actions (`walk_in_place`,
`walk_root_motion`). Evidence:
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

### Limits and pending decision

QEM 5000 is materially better than clustering (no missing eyes/lashes, intact
ears/fingers, no skin patches through the blouse, 0 non-manifold edges and
~50x smaller mean surface error), but it is still visibly faceted at closeup,
especially hands/fingers and blouse stripe stretching; it is a candidate for
owner review, not production acceptance. QEM 7500 is the best defensible
higher-count closeup candidate in this pass. QEM 1000/400 are distant tiers
only. Reduced preview/export does not run live cloth/secondary solvers; the
reduced cloak is static and weapons/shields are untouched. Interactive preview
round-trip is ~2.4–2.8 s (one Rust topology build plus measurements), with
~0.7–0.8 s Rust topology work; no streaming progress from the server. Owner
must choose the acceptable target/quality (or request further routing/baking)
before any production LOD admission.
