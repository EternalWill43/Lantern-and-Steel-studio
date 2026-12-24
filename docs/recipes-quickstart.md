# Recipes quickstart

Every garment, plate and prop is a JSON recipe. The Studio builds geometry, textures and GLBs from it,
so you edit JSON and never the mesh. This page has one example of each kind. Full references:
[tailoring and plates](procedural-tailoring.md), [Asset Generator schema](asset-generator.md).

| Kind | `geometry.type` | Start from | Open in |
|---|---|---|---|
| Garment | `tailored_torso`, `tailored_lower` | [`fixtures/`](../tools/character-studio/assets/equipment_studio/fixtures/)`tailored_*.json` | Equipment Studio |
| Sleeve, bracer | `tailored_arm` | `fixtures/tailored_sleeves.json`, `tailored_bracers.json` | Equipment Studio |
| Rigid armor | `fitted_plate` | `fixtures/fitted_*.json` | Equipment Studio |
| Prop | `lathe`, `extrude`, `chamfer_box`, `sweep`, … | [`recipes/medieval_props/`](../crates/assetgen/recipes/medieval_props/) | Asset Generator |

All lengths are millimetres. Colours are linear RGB from 0 to 1. Unknown fields are rejected, and the error names
the field and the allowed values. The complete machine-readable schema is `cargo run -p character-studio --bin assetgen -- schema --pretty`.

## 1. Garment: a linen torso

All of [`tailored_linen.json`](../tools/character-studio/assets/equipment_studio/fixtures/tailored_linen.json):

```json
{
  "schema_version": 1,
  "id": "clothing.tailored_linen",
  "name": "Tailored charcoal linen",
  "revision": 2,
  "materials": {"linen": {"color": [0.085,0.09,0.105], "rough": 0.91, "metal": 0, "double_sided": true, "dye_channel": 0}},
  "equipment_rig": {"schema_version": 1, "contract": "las_equipment_rig_v1", "base_rig": "LAS Humanoid v1"},
  "components": [{
    "id": "linen",
    "material": "linen",
    "anchor": {"type": "anatomical_joint", "joint": "mixamorig:Spine2", "region": "torso", "layer": "linen"},
    "geometry": {
      "type": "tailored_torso",
      "layer": "linen",
      "clearance_mm": 3,
      "ease_mm": [7,4,4],
      "thickness_mm": 1.5,
      "strap_width_mm": 24
    },
    "rig": {"mode": "inherited_body_weights"}
  }]
}
```

| Field | Meaning | Range |
|---|---|---|
| `layer` | `linen`, `gambeson`, `mail` or `plate`, inner to outer | |
| `clearance_mm` | Gap to the skin or the layer below | 1–15 |
| `ease_mm` | Extra room at hem, waist, bust | 0–30 each |
| `thickness_mm` | Space the cloth itself takes | 0.1–20 |
| `strap_width_mm` | Shoulder strap | 18–42 |
| `motion_fit` | Optional correction against the clips; on by default for cloth | [fields](procedural-tailoring.md#fitting-to-stored-clips) |

Cloth uses `inherited_body_weights`, so it bends with the skin. Try `"ease_mm": [12,6,4]` for a looser hem: the
cuirass and pauldrons over it refit by themselves. Trousers and boots work the same way with
`tailored_lower`, `layer` `trousers` or `boots`.

## 2. Sleeve or bracer

The geometry of [`tailored_sleeves.json`](../tools/character-studio/assets/equipment_studio/fixtures/tailored_sleeves.json);
the rest of the file has the same shape as above:

```json
{
  "type": "tailored_arm",
  "layer": "sleeve",
  "span": [0.38, 1.78],
  "clearance_mm": 2,
  "ease_mm": [2,5,1],
  "thickness_mm": 1.5,
  "motion_fit": {"mode": "off"}
}
```

- `span` is where the tube starts and ends: 0 is the shoulder joint, 1 the elbow, 2 the wrist. It must cover at least 0.2;
  the start lies in 0.15–1.8 and the end in 0.4–1.97. `[0.38, 0.9]` makes a short sleeve.
- `layer` is `sleeve` or `bracer`. A bracer fits over an equipped sleeve.
- `clearance_mm` 1–10, `thickness_mm` 0.1–8, `ease_mm` 0–25 at the upper opening, middle and lower opening.
- One component makes both arms. Do not add `mirror`.

## 3. Rigid armor: a vambrace

The material and component of [`fitted_vambraces.json`](../tools/character-studio/assets/equipment_studio/fixtures/fitted_vambraces.json):

```json
"materials": {
  "steel": {"color": [0.33,0.36,0.41], "rough": 0.36, "metal": 0.88, "double_sided": true, "stiffness": "rigid"}
},
"components": [{
  "id": "vambrace_L",
  "material": "steel",
  "anchor": {"type": "anatomical_joint", "joint": "mixamorig:LeftForeArm", "region": "forearm", "layer": "plate"},
  "mirror": {"axis": "x", "as_id": "vambrace_R"},
  "geometry": {
    "type": "fitted_plate",
    "axis": {"from": "mixamorig:LeftForeArm", "to": "mixamorig:LeftHand"},
    "span": [0.36, 0.78],
    "relief_mm": 30,
    "columns": 10,
    "rows": 2,
    "clearance_mm": 2,
    "thickness_mm": 2,
    "flare_mm": [2, 1],
    "stack": 4
  },
  "rig": {"mode": "articulated_rigid", "joint": "mixamorig:LeftForeArm"}
}]
```

- A plate follows exactly one joint, `rig.joint`, and never bends. Use `articulated_rigid` or `rigid_single_joint`.
  `"stiffness": "rigid"` makes it an error to bind the material to anything that deforms.
- `span` runs along `axis`: 0 and 1 are the two joints, and values from −1 to 2 may go past them.
- `clearance_mm` 1–20 and `thickness_mm` 0.5–10 set the resting fit. `max_lift_mm` (0–40, default 12) limits how far
  motion may push the plate out. `relief_mm` (0–80, default 0) limits how far an edge may be cut back.
- `stack` 0–9: a higher number is worn over a lower one.
- `columns` 3–48 and `rows` 1–24 set the triangle cost. The whole dressed character has 7,500.
- Also available: `arc_deg`, `trim`, `ease_mm`, `ridge_mm`, `dome_deg`, `overlap`.
  See [Fitted rigid plates](procedural-tailoring.md#fitted-rigid-plates) and the cuirass and helmet fixtures.

## 4. Textured prop: a bucket

Excerpts from [`14_bucket.json`](../crates/assetgen/recipes/medieval_props/14_bucket.json):

```json
"parameters": {
  "wear": {"label": "Wear", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.35}
},
"budget": {"max_triangles": 250, "max_texture_size": 128, "max_texture_bytes": 240000},
"texture_sets": {
  "staves": {
    "pattern": "wood_planks", "size": 128, "seed": "$seed", "wear": "$wear",
    "base_color": "$wood_color", "tile_mm": [420, 250], "cells": 4
  }
},
"materials": {
  "staves": {"color": [0.5,0.5,0.5], "texture_set": "staves", "double_sided": false}
},
"components": [{
  "id": "staves",
  "material": "staves",
  "transform": {"scale": ["$size", "$size", "$size"]},
  "geometry": {
    "type": "lathe",
    "profile": [[0,0],[128,0],[164,290],[152,290],[118,22],[0,22]],
    "sides": 12
  }
}]
```

- `parameters` become sliders in the Studio. `"$wear"` anywhere below uses the value. The real file also defines
  `size`, `seed`, `wood_color` and `metal_color`.
- `lathe` spins a `[radius, y]` outline: up the outside, over the rim, down the inside. That gives the bucket real inner walls.
- `tile_mm` is the physical size of one texture tile, so texture density stays constant when the prop is scaled.
- Generation fails when the result exceeds `budget`.
- [All prop fields and patterns](asset-generator.md#recipe-fields-for-props).

To add a prop to the kit, save the file in `crates/assetgen/recipes/medieval_props/`, add its entry to
`crates/assetgen/recipes/collections.json` and raise `asset_count`. A test checks that the two agree.

## Load it in the Studio

Start the server with `scripts/run-studio.sh` (or `scripts\run-studio.ps1`).

**Equipment Studio** (`/equipment-studio`), for garments, sleeves and armor:

1. Click a ready-made piece, or choose **Import recipe file**, or paste into the recipe box.
2. Set **Slot key**. One slot holds one piece. The built-in slots are `torso`, `padding`, `mail`, `plate`, `legs`, `feet`,
   `sleeves`, `bracers`, `cuirass`, `shoulders`, `forearms`, `shins` and `head`.
3. Press **Apply & regenerate piece**. Pieces worn over it refit. If the recipe is invalid or cannot fit, the
   message says why and the previous outfit stays.
4. **Download recipe** keeps your edit. **Save assembly** stores the outfit under the ignored
   `art/lab/character-studio/out/`.

**Asset Generator** (`/asset-generator`), for props: pick one under **Prop recipe**, or **Import JSON File**, then
**Apply JSON & generate**. The sliders and **New texture variation** change parameters without editing JSON.

The page's buttons use recipes compiled into the binary: restart the Studio after editing a file in the repository.

Without a browser:

```sh
cargo run --release -p character-studio --bin assetgen -- validate my_recipe.json --preset dark_elf_female --pretty
```

It exits with 0 when valid and 1 when not. It checks the recipe and builds it on that body at rest. It does not know the
clips or the other layers, so finish in Equipment Studio.

## Read the sweep

**Check all clip samples** poses the dressed character in every sample of every clip and reports what cuts through what.
The default outfit gives:

```text
22 of 34 clips have no contacts (1884 samples).
Sword attack: 24.8 mm deepest, sleeves into linen at 0.63 s; one worn piece against another
Look around while guarding: 8.7 mm deepest, side_strap_L into lame at 3.07 s; one worn piece against another
Parry, then heavy overhead: 9.6 mm deepest, bracers into body at 1.10 s; the body closes the space there (pose)
```

Each line names the clip, its single deepest contact, the two components, and the time to scrub to. The ending says what to do:

| Ending | Meaning | Try |
|---|---|---|
| `… mm where the garment had room (fit)` | The garment is at fault | More `clearance_mm` or `ease_mm`; `motion_fit` on |
| `the body closes the space there (pose)` | Skin folds or a limb leaves no room | Usually nothing in the recipe; perhaps a shorter `span` |
| `one worn piece against another` | Two pieces collide; fit is not judged | Thinner inner piece, shorter `span`, plate `relief_mm` or `stack` |
| `weapon: …` | Sword or shield touches the character | Usually the clip, not the garment |
| `the bare hand cuts the hip`, `the bare legs cut each other`, `the bare arm cuts the head` | The clip itself is at fault | Nothing in the recipe |

A clean clip only counts in the first line. Frames between samples are not checked, and zero contacts says
nothing about how it looks. The downloaded report has every contact, plus `rigidity` for plates.
Then use **Export budgeted GLB** and check that the total stays within 7,500 triangles.
