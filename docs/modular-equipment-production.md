# Modular equipment production (MEC)

**Owner-approved direction, 2026-12-21.** Documentation and bounded local engineering handoff: MEC-01A/B only. This is not production artwork acceptance, a broad D41 exception, or authorization for later gates, runtime integration or deployment. Preserve CS-06U and the [CS-07 experimental checkpoint](character-studio-cs07-experimental.md). Read AGENTS.md and inspect local changes before implementation.

## Coordination with ASSET-01

Owner priority (2026-12-21): functional clothing and armor are the highest
development priority, ahead of unrelated tracks (deferred, not deleted). The
[procedural equipment R&D programme](procedural-equipment-rd.md) owns
construction research and offline generators; MEC remains the single equipment
architecture for fitting, binding, coverage, interoperability and validation;
Character Studio remains assembly, customization and export. ASSET-01A
research is recorded in the [ASSET-01A report](asset-01a-research-report.md)
and does not replace or weaken any MEC gate. ASSET-01B is only a proposed,
unauthorized bounded handoff coordinated with MEC-01A/B; both use one shared
hm08/LAS66 measurement extraction, and ASSET-01 supplies neutral shells/UVs/
opening labels for MEC to fit, bind, mask and validate. No competing equipment
architecture, runtime path or production art is authorized.

**Asset Generator Milestone 1 reconciliation (2026-12-22, owner-directed):**
[Asset Generator M1](asset-generator.md) is implemented in native Rust/Studio
as a bounded construction/preview/export supplier and stops at owner visual
review. It reuses the shared current-body hm08/LAS66 measurement extraction
(`hm08_canonical_v1`), but does not implement MEC fitting, binding, coverage
masks, layers/interoperability, animation, optimization or canonical part
promotion. Generated recipes/assets explicitly report experimental pending
gates. MEC-01A/B fixture scope, MEC-01C/D and MEC-02/03 gates are unchanged;
see [D48](design-decisions.md#asset-generator-milestone-1-2026-12-22).

**Asset Generator Milestone 2 reconciliation (2026-12-22, owner-directed):**
[Asset Generator M2](asset-generator.md#milestone-2--advanced-geometry-pbr-textures-equipment-rigging-invokerfull-plate-experiments-and-lod-2026-12-22)
extends M1 experimentally on isolated `wip/asset-generator-m2` with Coons/
rail geometry, deformations, deterministic procedural PBR textures, actual
`las_equipment_rig_v1` exported skinning (canonical LAS66 hierarchy/names plus
namespaced auxiliary chain bones and max-4 normalized weights), improved
Invoker/regalia and full-plate harness recipes, direct-LOD variants and
interference/clearance/rig/GLB reports. It remains a construction/preview/
export supplier only: it does not implement MEC fitting, coverage masks,
body blending, interface/layer acceptance, full character equipping,
animation/cloth runtime, optimization or canonical part promotion. M2's
reported overlaps/clearance are diagnostic inputs for later MEC review, not
acceptance; MEC-01A/B, MEC-01C/D, MEC-02/03 and all MEC gates remain
unchanged. See [D49](design-decisions.md#asset-generator-milestone-2-2026-12-22).

## Purpose

Build repeatable equipment without manual sculpting or recurring Astra sessions. CS-07 demonstrated body-face extraction for cloth, primitive armor, MHCLO fitting, single-joint plates, masks and animated export, but failed artistic acceptance; broad masks and severe QEM defects remain. Reuse the [Phase F contracts](character-studio-modular-parts.md), EquipmentContract, existing fitting diagnostics, recipes and exporters. Character Studio is the assembly, customization, animation and validation tool. Offline scripts/Blender may author assets without Blender becoming a runtime dependency.

## Construction and morph contract

- Preserve complete canonical hm08 geometry (including helpers), topology, vertex and face identities, morph targets, UVs, weights and LAS Humanoid v1 66-joint hierarchy. Never cut or stitch clothing into the master.
- Copy selected canonical faces by stable IDs/anatomical landmarks into an independent shell. Retain extraction provenance. Allow independent topology, thickness, flares, openings, trim, smoothing and UVs; rebuild and validate correspondence after edits.
- Templates describe coverage, anatomical landmarks, allowed interface bands, openings, layer, clearance, material/deformation mode, anchors, supported morphology, units and source hashes. Inventory slots and physical components are distinct. Exact boundaries and numeric tolerances are not yet adopted.
- Evaluate anatomy morphs before fitting; use existing MHCLO direct/three-reference weighted correspondence and documented offset scaling. Fit on unposed anatomy (and relevant underlying layers when supported); animate afterward. Preserve part topology and UVs across refits; detect inversion, distortion and invalid mapping.
- Fabric/mail uses flexible transferred or validated custom skin weights. Leather may need bounded stiffness/correctives. Fit rigid plates to morphology then attach to named joint/socket without animation bending; articulated plates remain individually rigid with explicit pivots. No blind body-weight transfer to metal. Loose garments and dynamics remain separate; cloak deferred.
- Universal, race-adapted and race-specific assets are possible; shared topology does not establish fit. Reject unsupported morphology instead of silently distorting parts. Goblin anatomy remains unimplemented and out of scope.

## Coverage and interoperability

Derive conservative canonical face masks from final opaque garment coverage, not merely its extraction region. Keep exposed neckline/cleavage, armholes, cuffs, slits and transparent regions visible; retain a safety margin at openings. Recompute or revise coverage after geometry changes and where morphology demands it. Whole-face omission must not produce visible holes; no sub-face precision claim without implementation. Hidden source geometry remains available for fitting and diagnostics. Combine equipped masks and restore faces when no remaining part covers them. Alpha masking alone does not reduce submitted triangles.

Inspect mask-off first, then mask-on. Report covered/hidden counts, incorrectly hidden exposed faces and penetration at boundaries. If a common mask is not conservative over supported shapes/poses, narrow the supported range or use conservative per-fit masks. Masks do not cure equipment-to-equipment clipping.

Later interface work defines anatomical overlap bands instead of demanding identical seam lines. Specify body, inner garment, flexible protection, rigid protection and exterior attachment layers; loose outerwear deferred. Define inner clearance, outer envelope, allowed overlap versus forbidden penetration; verify neighboring parts during motion and reject incompatible combinations. No universal thickness or clearance adopted; keep real depth testing.

## Staged work and stop gates

### MEC-01A/B — bounded initial engineering proof

DeepSeek; offline local authoring with existing studio formats. Inspect prior extraction/mask code including cs07_harness.py before writing; reuse rather than duplicate. Only two deliberately plain fixtures:
1. Fitted sleeveless garment with open/low neckline: coverage, bust/waist morphing and flexible deformation.
2. Rigid forearm bracer: thickness, circumference, wrist clearance, morph-aware fitting and rigid attachment.

A: deterministic anatomical extraction, independent shell and refitting. B: conservative final coverage and morphology/pose validation. Provide scripts/parameters, selection provenance, bindings, masks, loadable recipes and neutral preview of both fixtures. Stop if basic construction is wrong; early owner visual checkpoint before expanding validation. No artistic quality claim.

Test available male/female human and dark elf presets, thin/heavy, muscularity, height, bust and waist changes; report actual supported ranges and failures. Use existing neutral, walk, crouch, shoulder lift, elbow bend and wrist rotation poses where applicable. Record topology identity, binding validity, clearance/penetration depth and counts, coverage/boundary errors, rigid shape preservation and submitted triangles. Declare fixture tolerances and rationale before measuring; visible exposed-skin holes, unintended rigid bending and severe clipping fail review. Include mask-on/off, wireframe, neckline/wrist closeups, source/fitted and posed views. Verify repeat generation, equip/unequip, save/reload and animated GLB parity with existing tools. Do not alter canonical anatomy or rig.

No CS-07 regeneration, general studio UI, new solver/reducer, full outfit, goblin, new animation, production art, donor generation, gameplay, runtime or VPS changes. Run mandatory AGENTS.md checks locally before implementation commits; preserve earlier checkpoints. Stop at A/B owner review and report unresolved defects.

### MEC-01C/D — gated

C: generalize material-aware rigid, flexible and articulated construction from accepted fixtures. D: test neighboring sleeve/glove and bracer, padding, wrist/elbow motion, layering and compatibility; expand interface definitions only as evidence requires. Both require separate authorization.

### MEC-02A/B — gated artistic feasibility

A: compare plain shell, isolated generated artistic donor, and shell with projected base color and baked normal/AO on the same bracer. Align donor to shell; use appropriate bake cages/ray distances, protect openings and interfaces. Inspect projection artifacts, seams, baked lighting contamination, UV distortion across morphs and actual lantern-light appearance. Normal maps cannot fix silhouette or fit. B: only after A, test bounded donor relief/silhouette transfer, rejecting invalid geometry, interior collisions or altered interfaces. Record commands, seeds, versions, hardware/time/VRAM, provenance and licenses. Verify worldwide commercial rights of models, weights, dependencies, inputs and outputs before production. TripoSR and original TRELLIS are candidates only; InstantMesh upstream licensing unresolved, Hunyuan3D-2mini territorial restrictions and Cube hardware requirements make them unsuitable under current constraints. No installations or donor runs authorized here.

### MEC-03 — gated reproducibility

After earlier gates and separate approval, reproduce a new equipment variant from region/template and rights-cleared reference through construction, artistic transfer, fitting, validation and reusable part registration without Astra or manual sculpting. Owner reviews visual quality and gameplay-distance geometry before any complete Blackguard or other outfit. No runtime integration implied.

## Geometry and acceptance

Preserve source geometry; reduction is derived export. Provisional nearby artistic target approximately 7,500 humanoid triangles including worn gear, excluding held sword/shield; not a fixed per-slot or proven runtime budget. Measure submitted triangles after masking and held items separately. CS-07 glove/hose distortion and folded edges show counts alone are insufficient. Assess silhouette, openings, UVs, seams, weights and posed error; reject destructive reduction. No QEM repair or runtime LOD in A/B. Use existing glTF PBR, provenance and darkness rules; no artificial visibility floor.

## Agent expenditure

DeepSeek defaults to pipeline engineering. Reserve Astra for bounded high-value artistic judgment, reusable material/hair techniques and successful procedural classes such as mushrooms and cobblestones; not a categorical ban on agentic generation. Review early visual results before expensive downstream validation or expansion. Honor cancellation and scope stops. Production equipment should be reproducible without Astra. Owner decides artistic acceptance; tests do not imply it.
