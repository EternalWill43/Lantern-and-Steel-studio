# Appearance Studio — future character quality proposal

**Status:** exploratory design, documented with owner approval, 2026-12-19
(local time). CS-07 deferred. The [short swept proof](#short-swept-review)
is a bounded exception. D41 artistic pause and D42
native 3D direction remain in force.

## 1. Motivation and reference

The owner supplied four screenshots of their Elder Scrolls Online characters
and asked how Lantern and Steel could move beyond its clay-like hair and
strengthen overall appearances. The screenshots show swept and overlapping
hair sections, directional strand detail, distinct facial silhouettes, dark
eye surrounds and colored irises, scars/markings, cloth weave, weathered metal,
leather and chainmail. The bald dark elf is particularly useful as a reference
for facial identity independent of hairstyle. These are visual observations,
not claims about ESO's internal mesh or shader implementation. Do not copy ESO
assets, character designs, textures or proprietary data; create original
Lantern and Steel art. The screenshots are conversation references, not
repository assets.

Separate anatomical fit from visual quality. The implemented
[F2A / CS-02A proof](character-studio-modular-parts.md#f2a-review) uses the
existing ponytail and an exposed-ear profile. Owner visual review remains
open. Preserve the original F2 checkpoint and both rejected donors.
The following proposals are not adopted decisions.

## 2. Hybrid hair representation and parametric authoring

Candidate layers:
- Anatomically fitted scalp foundation: coverage intent, hairline, scalp
  attachment and volume; reuse the F2A contract where applicable.
- Overlapping opaque sculpted locks: curved, tapered sections establish
  parting, fringe, silhouette and directional flow. Avoid the uniform cap
  appearance. The foundation need not remain a visibly solid helmet.
- Optional fine hair cards: textured thin polygon strips with alpha masks
  soften selected edges and provide strand detail for near views. Avoid
  excessive blended transparency/overdraw; distant representations may omit
  cards and simplify locks.

Explore an editable, versioned hairstyle recipe composed of guide curves and
swept meshes with root/scalp anchors, length, width, thickness, curvature,
taper, twist, cross-section and texture variation. Generate stable topology
and root-to-tip UVs/tangents, with intentional coverage and local fitting.
Evaluate editable control points, lock selection and visual manipulation
alongside machine-readable recipe authoring by coding agents. Preserve
deterministic regeneration, source recipes, anatomical correspondence,
head binding and normal GLB interoperability. Long/loose locks may later
reuse approved secondary motion; do not require new bones for static hair.

Candidate hair materials: directional strand albedo, fine normal detail,
roughness, optional opacity masks, tint variation and directional specular
(anisotropy if supported). Keep color and strand detail separate. Verify the
pinned Bevy/Vulkan renderer, browser preview, tangent conventions and GLB
extension/roundtrip support before adopting anisotropy; do not assume a
feature exists in the project's version or export path. Compare ordinary
PBR and directional highlights under a moving lantern. No emissive fill.

This is an alternative to relying exclusively on opaque generated donor
meshes. Preserve harvesting as a candidate source of usable geometry or
references, including HairDeck as backup, with provenance and licensing
review. No new donor generation or repair is part of this proposal.

### F2B — bounded procedural sculpted hair proof

**CS-02B · original brief, subsequently authorized and [implemented](#short-swept-review).** The owner explored
deliberately sculpted, retro-inspired hair rather than strand realism and
approved documenting the recommendation to finish F2A without rework.
This is not final art-direction approval or a general lifting of D41.
The hybrid/ESO-quality proposal remains an alternative; cards and
anisotropy are not prerequisites.

After the implemented F2A checkpoint, the owner reported excessive
ear clearance, particularly for pointed ears. Begin the next separately
authorized combined handoff with the bounded [F2A clearance correction](character-studio-modular-parts.md#f2a-owner-feedback--clearance-follow-up);
then, if the shared fit is adequate for the experiment, test one original short
swept hairstyle with clear parting and directional silhouette, rather
than another ponytail. The supplied retro RPG screenshot is a visual
reference only, not a repository asset. Build broad opaque curved,
tapered locks from reusable scalp/root anchors and fitted local frames.
A visible scalp underlayer is optional, not a required helmet. Use
deterministic authored recipes with length, width, thickness, curvature,
taper, twist, cross-section, root placement and optional restrained
surface ridges. Reuse the existing swept-mesh concept where appropriate;
preserve the original ponytail recipe, topology version and tail
correspondence. Fitting must not depend on the visible mesh's ring count
or topology.

Prioritize a few broad intentional forms, silhouette, parting and flow.
The owner supplied a Counter-Strike 1.6 screenshot using Dark Messiah
models and stated that this fidelity is acceptable. Treat early-2000s
textured PC RPG characters as a practical visual reference, not a claim
about their actual geometry or shader budgets. Shift emphasis from sculpted
surface complexity to a convincing original directional hair texture.
Procedurally generate flow-aligned root-to-tip UVs for the visible forms,
with deliberate seam placement, consistent orientation, sufficient atlas
padding and usable tangent frames. Validate UVs with a directional test
pattern and final original or rights-cleared painted albedo; restrained
normal/roughness variation may supplement it. Avoid baked scene lighting
that conflicts with moving lanterns. Preserve coherent face/clothing style. Start with opaque standard
PBR and ordinary head binding; no alpha cards, individual strands,
specialized shader or secondary physics. Preserve darkness/light response.
Aim initially at roughly 500 triangles for the short hairstyle (300–800
as an exploratory range). Earlier long-hair/braid estimates are historical
exploration, not production allocations. The owner now prefers roughly
5,000 triangles for a complete humanoid model; see [optimization](character-studio-optimization.md).
The existing 7,104-triangle ponytail is a baseline, not proof of savings.
Measure triangles, draw calls, material cost and representative frame
times before claiming a performance benefit.

Proposed acceptance: demonstrate a distinct geometry consumer of F2A;
compare the original cap and sculpted fixture with matched front, side,
rear, three-quarter and elevated views, both ears, silhouette and parting.
Render the same new mesh in three modes: clay geometry, solid PBR material
and directional textured PBR. Keep camera, geometry, pose and lighting
fixed where possible to isolate the contribution of texture. Inspect UV
seams, direction, distortion, padding and material response; verify
texture/UV preservation through save/load and GLB export. Test four human/dark-elf presets, supported
independent head/ear extremes, head motion and walking, deterministic
recipe regeneration/save/reload, Rust/browser parity and bind/GLB export.
Preserve F2A evidence. Report coverage/penetration by region without
claiming zero clipping from unsigned distance. Owner visual review is
required. No full Hair Studio UI, style library, donor regeneration,
production renderer or facial/clothing art required.

### Short swept review

`wip/character-studio` · `checkpoint-character-studio-f2b`. Engineering
proof only. Owner visual acceptance remains open. Stop at F2B. Broader
art and the complete dark-elf visual proof remain CS-07 deferred.

Open `http://127.0.0.1:8787/`, hard refresh, **Load JSON** →
`art/preview/character-studio/f2b/opposed.json`. Choose **Face**, **Side**,
**3/4**, **Back**; left-drag to the other profile and above the crown,
wheel to zoom. In **Modular parts** equip **Swept ponytail** and then
**Short swept · sculpted** to switch on the same anatomy. Expand the
part for tint and roughness; **Fit diagnostics** shows the profile and
unposed samples. Compare `double-point.json`, `diamond.json` and
`wing-min.json` in this folder. **Save JSON** and load again. In
**Rig inspection**, rotate `mixamorig:Head`. Play Walking, switch body
preview presets and try **Export animated GLB**. Open **Animation Studio**
from the equipped editor. For attention, mute the gesture and shield
guard events, select head/neck and move the target. Restore events to
inspect upper-body animation. The cut has rigid Head weights.

**Matched evidence:** [human female](../art/preview/character-studio/f2b/human_female.jpg),
[human male](../art/preview/character-studio/f2b/human_male.jpg),
[dark elf female](../art/preview/character-studio/f2b/dark_elf_female.jpg),
[dark elf male](../art/preview/character-studio/f2b/dark_elf_male.jpg),
[double point](../art/preview/character-studio/f2b/double-point.jpg),
[opposed](../art/preview/character-studio/f2b/opposed.jpg),
[diamond](../art/preview/character-studio/f2b/diamond.jpg),
[turn](../art/preview/character-studio/f2b/turn.jpg),
[gaze](../art/preview/character-studio/f2b/gaze.jpg),
[walk](../art/preview/character-studio/f2b/walk75.jpg).
Each sheet reads left to right: corrected ponytail, diagnostic arrows,
neutral clay, solid tint, same tint multiplied by directional albedo.
The four short-hair passes reuse the indexed mesh, pose, camera, body,
kit, three directional lights and hemisphere light. All 92 cameras
match the [v2 review](character-studio-modular-parts.md#coverage-v2).
Clay shows where the forelocks cross; solid colour reveals the sharp
temple outline and faceted back. Pigment bands carry the sweep over
the side and rear but also make the convergence at the crown and bends
between rows conspicuous. Inspect the two front tips and the broad,
even nape. The proof leaves those limitations visible.

**Construction.** [Rust generator](../tools/character-studio/src/attachments/swept.rs)
uses the same morphed hm08 chart, v2 exposed-ear policy and normal frames.
`short_swept.exposed.v1` selects a separate immutable recipe. A shifted
part and curved meridians shape the 32-column underlayer, with six outer
rings, three buried rings and a joined rim. Four overlapping elliptical
locks arch along the chart; `LOCKS` controls root azimuth, sweep, length,
width, lift and thickness. Each has four six-point sections, a tapered
profile and two poles. These controls live in source. No new authoring
workspace, joints, masks or dynamics. The attachment uses the common
headgear socket; the coverage report's occipital anchor is unused.

**Texture.** [Original generator](../art/lab/character-studio/tools/swept_texture.py)
uses seeded periodic pigment groups, wisps and root variation. No image
inputs or environmental light. [Tile](../tools/character-studio/assets/swept.png)
SHA-256 `58e6a67541bb6bc8d6f30756a3e729fd1273a1b9fda969c452c4ce62fbd53fad`,
original LAS prototype, 256×512 RGB PNG, 89,167 bytes; 384 KiB RGB8
decoded or 512 KiB RGBA8 (~683 KiB with full mip chain). One opaque
standard PBR primitive, roughness 0.57, metallic 0, editable sRGB tint
`#A96743`. Highlights move with ordinary lighting. No normal map, cards
or special shader. One tile repeats four times around the underlayer and
once per lock with 8-pixel gutters. The lock seam sits on its underside;
pole fans split U, smooth normals share canonical indices. Red squares
to gold arrows mark roots to tips in the [diagnostic](../art/preview/character-studio/f2b/flow.png).
The outer meridians flow from shifted part to hairline, the front locks
cross toward the temple. Return surfaces are deliberately mirrored.
Three.js uses bottom-origin UVs; GLB stores `1−V`.

**Validation.** [Measurements](../art/preview/character-studio/f2b/measurements.json)
cover the same 372 binds as CS-02A. Signed ear minima L/R 0.936/0.945 mm
(dark elf female, corresponding ear-flap control at +1; the additional
[bilateral recipe](../art/preview/character-studio/f2b/flap.json)
reproduces both minima together on the restarted release server),
no detected ear-face crossings, ambiguous samples or unintended scalp
penetrations. Minimum sampled outer residuals: crown 3.05, hairline 1.45,
temples 1.15, rear 1.20 mm. Eleven temple samples on five cases exceed
the local design envelope (up to 0.596 mm); no guarantee between samples.
The sparse return intentionally embeds by 2.02–17.47 mm at centroids.
Initial tests found rear clipping and inconsistent shading at the rim.
Increasing rear offset and shortening the last buried span corrected
those samples. Minimum triangle area 16.30 mm², edge directions paired,
no triangle opposing its summed smooth normals. Across cases the highest
median/p95 UV Jacobian singular-value ratios were 1.98/5.96 (1 is
isotropic); worst 30.04 on the buried return, 21.39 on the outer surface,
7.85 on locks. Pole compression and local stretch remain. Tests check
UV handedness, nondegenerate tangent frames, padding, unit normals,
and identical regeneration after a different bind. Five dark elf male
Walking samples had 3.285–3.449 mm ear minima.

[Blender 5.3.1](../art/preview/character-studio/f2b/animated_glb_verification.json)
verified the 6,330,036-byte GLB, hierarchy, 66 joints, one influence
on hair, six equipped parts, both Walking variants, tint, roughness,
embedded texture hash and dimensions, UV values and reconstructed unit
tangents. Albedo alone needs no exported tangent attribute. Hair maximum
sampled error 0.000633 mm (rounded up), blouse 0.101 mm, body 0.313 mm;
root travel 1.463705/0 m. Existing F1 neckline/sleeve clipping remains.

**Cost.** [Release part timings](../art/preview/character-studio/f2b/cost.json)
cycle four presets (four warmups then 20 samples, including fit diagnostics
and normal generation, excluding HTTP). [SwiftShader timings](../art/preview/character-studio/f2b/render.json)
use the same dark elf male, orthographic 520² camera, kit and lights.
Four warmups then 24 frames per pass; WebGL render plus synchronous
one-pixel readback, separate runs. Milliseconds, median / p95:

| Cut | Triangles / render vertices | Changed bind | Repeat | Hair alone | Equipped |
|---|---:|---:|---:|---:|---:|
| Ponytail v2 | 7,104 / 3,556 | 19.74 / 22.55 | 0.109 / 0.145 | 4.25 / 5.10 | 10.90 / 12.60 |
| Short swept | 768 / 500 | 8.40 / 9.59 | 0.048 / 0.061 | 2.80 / 3.30 | 9.75 / 10.50 |

Each hair costs one draw. Full review scenes submitted 35,916 and
29,580 triangles respectively in ten calls. The short cut has 394
canonical vertices; UV splits add 106, normals stay smooth. The 576
underlayer triangles include 160 buried return and 64 closing strip
triangles; four locks add 192. This retains signed-volume diagnostics
and a shaped hairline near the high end of 300–800. The illustrative
500-triangle slot and 5,000-triangle whole-character target remain F6
work. The two silhouettes and material costs differ; software timing
cannot establish native runtime gains.

**Reproduction.** Start the release editor as in the
[tool README](../tools/character-studio/README.md#run). Use the previous
clearance captures for the ponytail column. From repository root:

```sh
T=art/lab/character-studio/tools
O=art/lab/character-studio/out/f2b
URL=http://127.0.0.1:8787
mkdir -p "$O"
python3 "$T/swept_texture.py"
F2B_REPORT="$PWD/$O/sweep.json" cargo test --offline --release -p character-studio phase_f2b
F2B_REVIEW=1 bun "$T/f2a_review.js" after
python3 "$T/swept_cost.py" "$URL"
F2_MEASURE=1 F2_REVIEW_OUT="$O/pony" bun "$T/f2_review.js"
F2_MEASURE=1 F2B_REVIEW=1 F2_REVIEW_OUT="$O/kit" bun "$T/f2_review.js"
python3 "$T/swept_sheets.py"
python3 "$T/export_animated_glb_fixtures.py" --f2b --url "$URL" --out "$O/export"
blender -b -t 4 --python-exit-code 1 --python "$T/verify_animated_glb.py" -- --dir "$O/export" --url "$URL" --fixtures f2b
```

## 3. Racial anatomy and facial customization

Explore original race-specific defaults using the existing MPFB/hm08 morph
system and common 66-joint rig. For dark elves, candidate controls/defaults:
more angular brow and nasal bridge, higher cheekbones, subtly hollow cheeks,
deeper/narrower eyes, sculpted jaw, adjustable pointed ears, muted lips,
ash-grey skin variation and optional forehead ridges. Allow softer or more
human-like variants rather than imposing a single face. Exact racial
appearance, morph ranges and whether existing morph targets suffice remain
open. No canonical topology/skeleton changes authorized. Evaluate fit and
animation across morph extremes; do not treat a skin tint as a substitute
for racial anatomy.

## 4. Skin, eyes and facial materials

Explore UV-aligned skin albedo, fine normal detail and roughness with
independent complexion/age/weathering, scars/burns, eyebrows/facial hair,
eye surrounds/pigmentation, tattoos/ritual markings/war paint, and
race-specific details. Layer ordering, masking, color-space treatment,
resolution and material packing require a small proof. Consider composing
or baking when appearance changes, not every frame; document any persistent
cache with measurements and invalidation consistent with AGENTS.md.
Use original or rights-cleared textures with recorded provenance.

Eyes merit independent iris texture/color, pupil size, sclera color,
iris rings, corneal highlights and pigmentation. Preserve light response
and darkness rules: red/orange iris color is not automatic emission. Test
eye readability and facial detail without artificial brightness floors.

## 5. Clothing and equipment materials

Explore reusable cloth/linen weave, leather, steel, bronze, bone and
chainmail materials, with consistent scale, UV/tile usage, localized wear,
stitching and fold normal/roughness detail. Geometry should establish
silhouette and major folds; textures can supply finer detail. Support
per-region material assignments and tint where appropriate, avoiding a
unique full texture for every minor variation. Maintain modular fitting,
body-mask/clearance constraints and shared PBR lighting. Do not bypass
F3–F6 or repair the F1 blouse as part of this proposal.

## 6. Candidate Appearance workspace

An eventual Character Studio workspace alongside Animation Studio could
separate anatomy, hair authoring, complexion, eyes, facial markings,
equipment and skin/hair/clothing materials. Candidate viewport controls:
matched angles, clay/material comparison, movable light and lock selection;
hair parameters exposed as editable values and guide points. This is an
interface concept, not a requested UI implementation. Prefer reusable
machine-readable recipes and a consistent Rust/browser evaluation contract.

## 7. Performance exploration

Historical ESO-oriented illustrative ranges below are retained for context,
**superseded as ordinary production targets** by the owner's approximate
5,000-triangle complete humanoid preference (2026-12-20). See
[Character Studio optimization](character-studio-optimization.md) for the active target and proposed
reduction mechanism. These earlier figures are not budgets or measurements:

| Component | Near character | Distant character |
|---|---:|---:|
| Visible body | 15,000–28,000 | 2,000–5,000 |
| Hair | 2,000–6,000 | 300–800 |
| Clothing/armor | 5,000–12,000 | 1,000–3,000 |
| Equipment | 1,000–4,000 | 200–800 |
| Total | 23,000–50,000 | 3,500–9,600 |

Existing F2 cap/tail is 7,104 triangles (historical engineering evidence,
not a production target). Better topology and materials may improve quality
with fewer triangles; verify rather than assume. The ranges above do not
replace [render budget](render-budget.md) or native runtime migration gates.
Measure actual GPU frame/pass times, draw calls/material changes, alpha
overdraw, memory, skinning and LOD behavior with representative visible
crowds at 1080p/240; 240 FPS implies about 4.17 ms per frame. Respect existing
Vulkan safety, darkness, occlusion, server authority and fallback rules.
No new production rendering work is authorized.

## 8. Proposed first artistic proof — only after separate authorization

When the owner lifts the relevant art pause and authorizes a bounded proof,
build one original dark-elf female: silver swept hair, distinct facial
morphs, textured skin, detailed non-emissive eyes and a simple textured
tunic. Compare against the existing prototype under matched studio views
and actual in-game lantern lighting when native integration permits.
Inspect face and hair from front/profile/rear/three-quarter/elevated views,
ear fit, silhouette, material response, head turns and walking; check
morph compatibility, persistence, export, provenance and measurable cost.
Review ordinary and low-light scenes with no unlit fill. Owner decides
whether quality warrants expansion; a passing technical test is not
artistic approval. Do not generate a large hair/clothing library first.

Open decisions: exact lock representation and authoring workflow, coverage
profiles beyond F2A, material map packing and supported lighting model,
racial defaults, LOD tiers, asset rights, and whether the proposed workspace
is useful. No implementation claims or new measurements were provided.
