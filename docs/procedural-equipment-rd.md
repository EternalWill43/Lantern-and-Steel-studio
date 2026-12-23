# Procedural equipment R&D and production ownership

**Owner priority (2026-12-21): functional clothing and armor are the highest
development priority, ahead of other tracks.** ASSET-01 is the authorized
procedural construction R&D programme; **ASSET-01A is executed and reported** in
[the ASSET-01A research report](asset-01a-research-report.md). Later ASSET-01
stages are not authorized by this document or checkpoint. [MEC](modular-equipment-production.md)
remains the equipment architecture; ASSET-01 is a construction supplier to it,
not a competing architecture.

> **Access note.** The owner referenced GitHub issue #2 for the full ASSET-01
> direction and roadmap. This environment has no authenticated GitHub issue
> client (`gh` is absent and unauthenticated API access returns 404 for the
> private repository). ASSET-01A was ran from the owner task text and the
> existing MEC document. Issue-only wording, later gate names and any extra
> acceptance criteria need owner/automation reconciliation before ASSET-01B.

## Responsibilities and boundary

| Area | Owner | Responsibility |
| --- | --- | --- |
| Equipment construction R&D | **ASSET-01** | Offline procedural garment and armor construction methods, mathematical surface tools, material recipes, high/low-resolution generation experiments and build measurements. |
| Fitting, binding, coverage and interoperability | **[MEC](modular-equipment-production.md)** | Independent-shell extraction, MHCLO/direct/three-reference fitting, morph and pose validation, conservative body coverage masks, material-aware binding (flexible vs rigid), anatomical interface bands, layer conflicts, loadable recipes and GLB validation. |
| Assembly and user workflow | **Character Studio** | Customization, equipment selection/removal/recoloring, fitting previews, animation, reduced export and validation. Not a new renderer or runtime dependency. |
| Runtime / gameplay | **Game** | Unchanged Rust/Vulkan client and authoritative server. No runtime LOD, physics, materials, gameplay or VPS change in ASSET-01. |

Rigid plates must be fitted to morphology (pose-neutral) and then attached to
named joints/sockets without animation bending. Fabric/mail may use transferred
or validated custom skin weights. Morphological fit and animation deformation
are separate operations and remain MEC gates.

## What is approved, proposed, implemented or accepted

- **Owner-approved direction:** functional equipment priority; original
  construction is preferred over recurring manual sculpting/Astra sessions;
  evaluate the three named external sources; do not repeat the rejected CS-07
  combined-primitives methodology; preserve canonical hm08 and LAS Humanoid v1;
  rights-cleared inputs only; no new runtime or gameplay.
- **Implemented research (ASSET-01A):** isolated offline evaluations of
  GarmentCode, Shardplate Generator and Erindale's actual free `.blend`;
  reproducible scripts/configs, five GarmentCode construction/simulation runs
  (plus body-determinism and box-mesh resolution probes), six Shardplate
  fixtures and an undecorated Erindale graph render; measured
  topology/resource/licence findings in `art/preview/asset-01/`. This is
  research infrastructure and evidence, not game functionality or production
  art. A supplemental analytical [Warp/Newton replacement audit](asset-01a-warp-newton-audit.md)
  (2026-12-21) examined the restricted fork vs official Apache-2.0 Warp/Newton;
  it adds no implementation or dependency adoption.
- **Implemented Asset Generator Milestone 1 (2026-12-22, experimental —
  owner visual review pending):** owner selected native Rust inside Character
  Studio, a shared generic loft/shell construction kernel and versioned data
  recipes for the Prisma dress/armor references, deterministic preview/export,
  and a local generated store with explicit promotion later. `crates/assetgen`
  (`las-assetgen`) and `/asset-generator` in Character Studio implement the
  hm08/LAS66 shared measurement extraction (`hm08_canonical_v1`), recipe schema
  v1 with composable tagged primitives/components, current-body fit operations,
  GLB/OBJ/JSON exports, validation and experimental gates. Outputs remain
  experimental and are not fitted/bound/masked/animated/optimization-approved,
  accepted artwork, canonical parts or runtime content. See
  [Asset Generator Milestone 1](asset-generator.md) and
  [provenance](asset-generator-provenance.json). This is a bounded
  owner-directed M1, not authorization for MEC gates, ASSET-01C–H, donor
  materials or production outfits.
- **Implemented Asset Generator Milestone 2 (2026-12-22, experimental —
  owner visual review pending):** on isolated `wip/asset-generator-m2` from
  `e266ef0`, `crates/assetgen` adds generic Coons/rail-panel geometry,
  bulge/crease/fold/sag deformation fields, deterministic procedural PBR
  texture sets (weave, leather, steel/blackened steel, mail, botanical
  embroidery) embedded in GLB, and versioned `las_equipment_rig_v1` actual
  equipment skinning/auxiliary chains. New `dress.invoker_court` and
  `armor.plate_full` recipes, direct-LOD recipes, `assetgen lod|export|report`,
  Studio textures/rig overlays, reports and matched renders are recorded in
  [Asset Generator M2](asset-generator.md#milestone-2--advanced-geometry-pbr-textures-equipment-rigging-invokerfull-plate-experiments-and-lod-2026-12-22)
  and [provenance](asset-generator-provenance.json). Outputs remain
  experimental: no merge to `main`, MEC fit/mask/bind acceptance, production
  outfit, runtime integration, canonical promotion or owner visual acceptance.
- **Still parked proposals:** optional AI-assisted donor transfer for unusual
  relief remains parked (procedural PBR generation is implemented in M2
  without AI); later direct high/low production criteria beyond M2 recipes;
  MEC-only independent shell fixture handoff. None is adopted beyond the
  explicit checkpoints.
- **Visually accepted:** no ASSET-01 output is production-accepted. The owner
  reviews [actual rendered evidence](../art/preview/asset-01/) and decides
  whether any method proceeds.

## ASSET-01A outcome summary

| Candidate | Executed result | Recommendation |
| --- | --- | --- |
| **GarmentCode** | Real pattern construction + GPU cloth simulation succeeded headlessly for an upstream shirt and four custom variations (including a plain sleeveless open-neck top and a fitted V-neck). Clean single-shell garment surfaces, four intentional boundary loops (neck, two armholes, hem), zero zero-area UVs, no self-intersections in custom runs; 1,910–15,712 triangles depending on resolution. | **Retain the pattern/sewing terminology and research reference; do not adopt the current dependency stack.** The custom NVIDIA Warp fork is NVSCL non-commercial-only and needed CUDA-13 compatibility patching; CGAL is GPLv3+; GarmentMeasurements data is GPL-3.0; average body assets have SMPL/own-model terms; there is no direct hm08 measurement/body path. The MIT parameter-pattern and box-mesh/UV ideas are worth examining for an independent or lawfully separated cloth pipeline. |
| **Shardplate Generator** | Real headless Blender generation of vambrace, breastplate and segmented pauldron at detail 0 and 2 (22 unit tests passed). Outputs are disconnected Boolean primitives: breastplate 8 components/308 tris with its curved shell missing, pauldron 7 components/1,516 tris/102 self-intersection pairs, vambrace 2 or 5 components. | **Reject the geometry construction and Shardplate aesthetic/IP.** Retain at most fixture/config measurement scaffolding as a negative reference. It independently confirms the CS-07 finding: combined primitives do not produce believable production armor. |
| **Erindale Nodevember `08 Bejewelled.blend`** | Actual public/free `.blend` obtained without account or payment, inspected in Blender 5.3.1. Its real Geometry Nodes graph uses a 102-node `Bi-Rail Loft` (rails, resampled profile curves, Closure + Float Curve interpolation, grid sampling, Blur smoothing, UVMap). Setting all six `Decor` inputs off removes gems/filigree and leaves credible conventional blackened-steel armor silhouettes (breastplate, layered pauldrons, gorget, skirt plates, bracers): **666,198 triangles**, 1,762 components, 28 boundary loops and 128,392 self-intersection pairs. | **Retain the mathematical construction approach; independently implement a much lighter offline lofting kernel.** Do not adopt the `.blend` or copy its graph: no redistribution licence is stated, Blender 5.0 Closures are required, and raw base tessellation is ~89× the 7,500 humanoid budget. The design principle (formed multi-profile surfaces first, separate optional ornament branches) is the strongest candidate for conventional armor. |

Detailed measurements, commands, licensing and visual evidence are in the
[ASSET-01A research report](asset-01a-research-report.md); the solver-replacement
analysis is in the [Warp/Newton audit](asset-01a-warp-newton-audit.md).

## Viability of the prospective architecture

The architecture is **technically plausible only after substantial
replacement**, not by adopting all three tools:

1. **Shared measurements:** extract a versioned measurement/landmark record
   from neutral hm08 + LAS66 (circumferences, lengths, widths, shoulder/hip
   slopes, joint centres, wrist/neck openings) at MEC-01A/B time. GarmentCode's
   26-field YAML is a useful checklist, not an hm08 contract. Both ASSET-01B
   construction and MEC fitting consume one record; neither copies private
   per-tool measurement numbers.
2. **Fabric construction:** use a clean parametric pattern/loft model (MIT
   GarmentCode concepts as reference, but replace GPL/non-commercial runtime
   dependencies or isolate them lawfully) to author fitted fabric layers.
   Simulation studies may use a rights-cleared solver or remain offline
   reference. MEC owns flexible skinning, coverage, layers and motion tests.
3. **Armor construction:** independently implement Erindale-style bi-rail and
   multi-profile lofting with explicit curve controls, resolution/spacing
   controls, thickness/edge closure, UV parameterization and clear boundary
   labelling. Add rigid segment pivots/overlap logic at MEC interface stage,
   not by blind skin-weight transfer. Shardplate's primitive Boolean approach
   is not the base.
4. **High/low generation:** generate both resolutions directly from the same
   recipe (profile/rail resolution and segment counts), not by destructive
   decimation. The provisional ~7,500-humanoid target (weapons/shields excluded)
   remains a nearby artistic target, not a production runtime budget; measure
   submitted triangles after MEC masks.
5. **Materials:** minimal supported glTF PBR materials first; procedural/PBR
   textures and baked normal/AO are later MEC-02 proposals. AI-generated donor
   meshes are optional relief/artistic candidates, not prerequisites for
   ordinary equipment, and require rights/hardware validation.
6. **Pipeline flow:** ASSET-01 produces neutral authored shells + semantic
   labels/UVs → MEC fits, binds, masks, validates coverage/layers and emits
   loadable parts → Character Studio assembles, customizes, animates and
   exports. Rigid plates stay rigid; fabric/mail flexible.

No external project becomes a production dependency from ASSET-01A.

## Gates

- **ASSET-01A — completed research checkpoint:** documentation, three-tool
  report, actual renders/wireframes, measured topology/resources, licence
  findings and recommendations. No implementation code in the game runtime.
- **Asset Generator Milestone 1 — implemented experimental checkpoint
  (2026-12-22):** owner-authorized bounded delivery of the shared measurement
  contract/extraction, native Rust loft/shell kernel, dress and modular armor
  data recipes, versioned recipe executor, `/asset-generator` preview/editor/
  export UI and local APIs, local experimental recipe store, golden/measurement
  tests and 16 matched visual-parity triplets. Stops at owner visual review.
  MEC fitting/binding/masking/coverage, canonical promotion, animation,
  optimization, production equipment and Milestone 2 equipping remain
  unauthorized. See [Asset Generator Milestone 1](asset-generator.md).
- **Asset Generator Milestone 2 — implemented experimental checkpoint
  (2026-12-22):** owner-directed M2 extends the construction supplier with
  advanced geometry, procedural PBR textures, `las_equipment_rig_v1`
  skinning/auxiliary chains, improved Invoker/full-plate recipes, direct LOD,
  reports and matched visual evidence. Stops at owner visual review; no merge
  to `main`, canonical promotion, MEC fit/mask/bind, production art, runtime or
  full-character equipping. See
  [Asset Generator M2](asset-generator.md#milestone-2--advanced-geometry-pbr-textures-equipment-rigging-invokerfull-plate-experiments-and-lod-2026-12-22).
- **ASSET-01B — scope partly satisfied by Asset Generator M1/M2; remaining MEC
  handoff proposed/not authorized:** coordinate with **MEC-01A/B**. The M1
  work supplies the shared measurement extraction and generic kernel/recipes;
  the following bounded MEC fixture handoff remains proposed and separately
  gated:
  1. a joint, versioned **hm08/LAS66 measurement JSON contract** shared with
     MEC-01A/B (MEC owns the fitting-side extraction; ASSET-01B consumes the
     same neutral record) covering neck, shoulder, bust/chest, underbust,
     waist, hip, torso lengths, arm (shoulder–elbow–wrist), forearm and wrist
     circumference, leg (hip–knee–ankle), calf and foot dimensions, with
     units, pose, source topology hash and supported morph range;
  2. an **independent offline bi-rail/multi-profile loft kernel** with two
     rails, ≥2 interpolated profiles, curve blending, separate resolution/
     spacing controls, direct high/low outputs, thickness/rim option,
     UV mapping and labelled intentional boundary loops;
  3. **two plain test shells** coordinated with MEC-01A/B fixture spaces: a
     forearm bracer shell and an upper-torso cuirass shell (no ornament,
     texture, hero art, or full outfit), validated for manifold/thickness/UV/
     resolution and visually compared against the Erindale base reference;
  4. explicit handoff data for MEC: local anatomical axes, opening labels,
     rigid segment proposals and triangle totals. MEC alone decides fitting,
     masks, binding, deformation and compatibility.
  Stop at neutral visual/technical review. Do not start materials, donors,
  production full outfits or runtime. No large replacement implementation is
  authorized until ASSET-01B is separately approved.
- **ASSET-01C–H — gated/not authorized:** the owner issue owns the eventual
  sequence. Preserve MEC-01C/D and MEC-02/03 gates as written; do not bypass
  them with ASSET-01 or Asset Generator M1. Any contradiction between issue #2
  and this reconciliation must be resolved by the owner before later stages.

## Repository and track status

- Preserve `wip/character-studio` checkpoints (`checkpoint-character-studio-cs06u-*`
  and `checkpoint-character-studio-cs07-experimental`). CS-07 remains
  experimental salvage only; no regeneration or goblin/Scrapper was started.
- Preserve MEC's exact fitting/coverage/interoperability gates in
  [modular-equipment-production.md](modular-equipment-production.md). The
  Asset Generator M1 is a construction supplier only; it does not perform or
  weaken MEC fitting, masking, binding, animation or promotion gates.
- Asset Generator M1 evidence lives in `crates/assetgen/`,
  `tools/character-studio/` (`/asset-generator` plus local API/store),
  `docs/asset-generator.md`, `docs/asset-generator-provenance.json`,
  `art/preview/asset-generator/reference/`, and
  `art/preview/asset-generator/parity/`. M2 evidence lives in the same crate/
  Studio surfaces, `crates/assetgen/templates/{dress_invoker_court,armor_plate_full}.json`,
  `crates/assetgen/recipes/m2/`, and
  `art/preview/asset-generator/m2/{exports,reports,renders,comparisons,textures}/`.
  The independent Prisma lab remains read-only isolation research, not a
  dependency or production input.
- Unrelated tracks (release, gameplay abilities, navigation, environmental
  physics, economy, R3D-2–7, animation research, legacy sprite fallback) are
  deferred behind the functional-equipment priority rather than deleted.
- ASSET-01A external material lives outside production source in ignored
  `art/lab/asset-01/out/`; scripts/configs and permitted previews are in
  `art/lab/asset-01/` and `art/preview/asset-01/`.
