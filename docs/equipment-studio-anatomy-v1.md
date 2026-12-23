# Equipment Studio Anatomical Export — Schema v1

**Schema id:** `las.equipment_studio.anatomy` · **schema_version:** 1
**Producer:** `GET /api/equipment-studio/anatomy` (Character Studio Equipment)
**Machine-readable summary:** `GET /api/equipment-studio/anatomy/schema` and
`tools/character-studio/assets/equipment_studio/anatomical_schema_v1.json`
**Example export (owner dark elf female):**
`tools/character-studio/assets/equipment_studio/anatomical_export.example.json`

Anatomical export v1 is the versioned authoring/reference summary derived from
the actually selected Character Studio character state (never the neutral
fixture when a character config is imported). It is generated unposed without
optional parts; animation/fitting poses are applied by the Studio afterward.
The evaluated hm08/selected body mesh in Character Studio remains authoritative
for live collision/fit diagnostics.

## Units and coordinate systems

| Space | Units | Axes | Use |
|---|---|---|---|
| `anatomical_measurements` | mm | `+X` anatomical **left**, `+Y` up, `+Z` front | Asset Generator recipe fitting ops, all exported anatomical measurements/landmarks/contours/joint frames |
| `studio_canonical` | metres | `+X` anatomical right, `+Y` forward, `+Z` up | Character Studio LAS66 body/rig canonical frame |
| `gltf_export` | metres | `+X` right, `+Y` up, `+Z` front | Derived GLB export |

Conversions recorded in the export:

- `assetgen_mm_to_canonical_m`: `canonical = [-x/1000, z/1000, y/1000]`
- `canonical_m_to_assetgen_mm`: `assetgen = [-x*1000, z*1000, y*1000]`
- `canonical_m_to_gltf_m`: `gltf = [-x, z, y]`
- `assetgen_mm_to_gltf_m`: `gltf = [x/1000, y/1000, z/1000]`

Recipes authored against the Asset Generator schema consume the same
`hm08_canonical_v1` measurement contract in the mm assetgen frame. All values
are finite JSON numbers rounded to practical precision (positions/radii
typically 0.01–0.1 mm; matrices/quaternions full precision).

## Top-level structure

```json
{
  "schema": "las.equipment_studio.anatomy",
  "schema_version": 1,
  "generated_by": "las-character-studio equipment-studio anatomy export v1",
  "units": "mm",
  "coordinate_systems": { "...": "axes, units, conversions" },
  "identity": { "...": "hashes and rig/measurement identity" },
  "character_config": { "...": "preserved config summary" },
  "body_dimensions": { "...": "bounds and dimensions" },
  "torso": { "sections": [], "landmarks": {}, "torso_sample_points_mm": [] },
  "neck_head_ears": { "...": "neck/head joints, head sections, landmarks, ears" },
  "arms": { "...": "upper arm/forearm, wrists, hands, fingers" },
  "legs": { "...": "thigh/shin/feet, knees, ankles, soles, toes" },
  "joints": { "positions_mm": {}, "roles": {}, "frames": [], "sockets": {} },
  "surface_landmarks": [],
  "sampled_contours": { "torso": [], "head": [], "limbs": {} },
  "authoritative_runtime": { "...": "runtime authority note + measurement contract" },
  "limitations": []
}
```

### `identity`

Stable provenance for reproducibility:

| Field | Meaning |
|---|---|
| `asset_pack`, `asset_label` | Canonical MPFB/hm08 asset pack id/label |
| `topology_sha256` | Canonical body topology hash |
| `rig_id`, `rig_name`, `rig_schema_version` | LAS Humanoid v1 rig identity |
| `joint_count`, `weighted_joint_count` | Canonical LAS66 count (66) / weighted subset |
| `rig_spec_sha256`, `rig_weights_gz_sha256`, `rig_weights_source_fbx_sha256`, `rig_identity_hash` | Rig provenance hashes |
| `measurement_schema_version`, `measurement_contract_id`, `measurement_source`, `measurement_source_body_sha256` | Selected-state measurement extraction provenance |
| `config_hash` / `config_sha256` | SHA-256 of the exact imported character config text |
| `body_hash` | SHA-256 over asset pack id + topology hash + evaluated unposed canonical base position bytes |
| `character_name`, `source_label` | Selected character naming |

`config_hash` changes with the owner config; `body_hash` changes with evaluated
body geometry (morphs/details/materials parts-independent base). Containers and
authors should reference both when storing an outfit assembly.

### `character_config`

Preserves config schema version, name/preset, asset pack/topology identity,
`macro_profile`, full `detail` map, `materials` (skin/eye colour/look),
`ignored_parts` (optional parts excluded during initial import), whether the
rig config is preserved, and the rig config pose joint count. The exact raw
config text is available through `GET /api/equipment-studio/anatomy` callers
via assembly/bundle (`character_config.json`), not duplicated in this JSON.

### `body_dimensions`

Units mm in the anatomical frame: evaluated render-vertex `bounds_mm`
(`min`/`max`), `size_mm`, `height_mm`, `ground_y_mm`, `head_top_y_mm`,
`shoulder_width_mm` (LeftArm/RightArm joint separation), `hip_width_mm`,
`waist_width_mm`, `bust_depth_mm`, `evaluated_skin_vertex_count` and
`render_vertex_count`.

## Regional references

### `torso`

- `sections`: measured torso `TorsoRow` entries (y, rx, front, back, center_z,
  center_x, superellipse power, sample count, extents).
- `landmarks`: named section metrics for **shoulders, bust, underbust, waist,
  abdomen, hips**. Each contains `y_mm`, center offsets, `rx_mm`, `front_mm`,
  `back_mm`, `power`, widths/depth, approximate ellipse circumference,
  `source_row_index`, method description and `sampled_ring_mm` (16-point
  superellipse ring in mm). Selection methods are deterministic:
  - shoulders: torso section nearest average LeftArm/RightArm joint height;
  - bust: maximum front extent in y 1150..1380 mm;
  - underbust: section at bust.y − 55 mm;
  - waist: minimum rx in y 1010..1210 mm;
  - abdomen: midpoint section between waist and hips;
  - hips: maximum rx in y 820..1050 mm.
- `torso_sample_points_mm`: skin sample points used by enclosing fits.

### `neck_head_ears`

- `neck_joint_mm`, `head_joint_mm`, `head_top_joint_mm`.
- `head_sections`: measured head sections; if the fixed measurement sampler
  produced fewer than six rows for a stylized/short character, Equipment Studio
  adds adaptive evaluated head-section rows (schema-identical) from head skin.
- `head_landmarks`: head base/top, neck, jaw and eye helper landmarks.
- `ears.left` / `ears.right`: conservative evaluated surface estimates in the
  ear band relative to the head joint: `max_lateral_point_mm`,
  `lateral_extent_mm`, `ear_band_bounds_mm`, vertex count and note.
  `elf_ear_point_detail` records preserved custom ear-point detail values.
  hm08 is a human base mesh with custom ear detail, so there is no separate
  ear topology/geometry export.

### `arms` and `legs`

Each limb segment (`upper_arm_L/R`, `forearm_L/R`, `thigh_L/R`, `shin_L/R`,
`foot_L/R`) contains `length_mm`, `axis`, `ez`, `ex`, `proximal_mm`,
`distal_mm` and measured `rows` (`t`, `y_local_mm`, radii/front/back/center
offsets, power, sample count, plus a 12-point `contour_ring_mm`).
Reconstruction uses the limb frame: origin at proximal joint, `axis` toward
distal, local cross-section coordinates from each row.

- Wrists: `joint_mm` + helper `landmark_mm`.
- Hands: `joint_mm`, evaluated hand/finger skin `bounds` (`available`,
  `bounds_mm`, `size_mm`, vertex count), finger helper landmarks and canonical
  finger joint chains (`Thumb`, `Index`, `Middle`, `Ring`, `Pinky`; joints
  1–4 per side).
- Knees/ankles: joint + helper landmark.
- Feet: measured foot limb rows plus `foot_sole_landmarks` per side:
  `sole_plane_y_mm`, `centroid_xz_mm`, sole vertex count, 12-sector sole
  `contour_xz_mm` (outermost sole-surface point per angular sector) and bounds.
  `toe_foot_landmarks` includes canonical toe/foot helper landmarks.

### `joints`

- `positions_mm`: canonical joint name → rest position (mm assetgen frame).
- `roles`: canonical joint name → rig role.
- `frames`: 66 fitted joint frames from the selected evaluated body:
  index/name/parent/role/semantic alias/weighted/deform/leaf/mirror,
  `head_mm`, `tail_mm`, `length_mm`, canonical metres equivalents,
  `orientation_quat_xyzw`, `axes_columns_mm_frame` and canonical bind world
  matrix columns.
- `sockets`: measured nondeforming rig sockets (`socket_grip.R`, etc.) with
  parent, rest `position_mm` and local axes columns in mm frame.

### `surface_landmarks`

Canonical hm08 joint-helper group centroids evaluated on the selected body and
converted to mm construction frame: primary landmarks (head/neck/pelvis/spine/
shoulders/elbows/wrists/hands/hips/knees/ankles/feet/big toes) and all
`joint-*` helper groups (facial, finger, toe, foot, etc.). These are diagnostic
reference points, **not** additional deform bones.

### `sampled_contours`

- `torso`: array of section entries with y/centers/radii/power/sample count and
  16-point `points_mm` ring.
- `head`: same for head sections.
- `limbs`: per limb array of row entries with 12-point `points_mm` ring.
- `torso_surface_points_mm`: evaluated torso skin sample cloud.

### `authoritative_runtime`

Contains the embedded `hm08_canonical_v1` measurements contract plus notes that
the evaluated body mesh in Character Studio remains authoritative for live
collision/fit diagnostics and that recipes consume Asset Generator schema v1
(`GET /api/asset-generator/schema`).

`authoritative_runtime.evaluated_body_surface_context` summarizes the live
evaluated-body context available to surface-aware generation and fitting:
schema version, body hash, canonical vertex count, skin-surface triangle count,
joint count and a note. The anatomical JSON remains the versioned
measurement/landmark summary; `surface_conforming_strip` and component fitting
consume the live evaluated skin triangles/normals/LAS66 weights from the
selected body (for example through Equipment Studio or `assetgen --preset`).

## Offline authoring workflow

1. Use `identity` hashes to bind authored recipes/outfits to the exact character
   and body.
2. Use `torso`, `arms`, `legs`, `joints.frames`, `surface_landmarks` and
   `sampled_contours` to author fitting/attachment geometry in the mm
   construction frame.
3. Validate recipes against `asset_generator_schema.json` and
   `equipment_rig.contract = "las_equipment_rig_v1"` with canonical LAS66
   joints; avoid auxiliary chains where conservative remapping is unwanted.
4. Return recipe/assembly JSON to Equipment Studio for validation,
   per-piece regeneration, preview/clip inspection and derived GLB/export.

## Versioning and limitations

- Breaking structural/computational changes require a new `schema_version`
  and documentation update; additions may be backward-compatible within v1
  when noted.
- Export is a measurement/reference summary, not body geometry; collision
  diagnostics always use the evaluated body mesh.
- Ear points are surface estimates; hm08 has no separate ear topology.
- Helper landmarks come from preserved canonical helper groups and are
  references, not extra skeleton bones.
- Values depend on selected character config/morphs/details; the committed
  example is the owner `dark_elf_female.json` copy and will differ for other
  characters.
