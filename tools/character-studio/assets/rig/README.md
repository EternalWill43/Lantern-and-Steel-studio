# LAS Humanoid v1 — extracted reference skeleton (Phase D)

These tracked data files are derived read-only from the owner's Mixamo-rigged
MPFB2 female FBX:

- Source: `/home/zach/Downloads/Walking (1).fbx`
  - bytes: 1,330,384
  - SHA-256: `db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607`
  - full-finger Mixamo skeleton (65 source bones: 52 weighted + 13
    unweighted leaf/observation markers) + 13,380-vertex / 13,378-quad body
    mesh with skin weights and a Walking take (not baked as rest).
  - `Walking (2).fbx` is an identical-content duplicate (same skeleton, pose,
    mesh, weights, polygons).
  - `/home/zach/female mannequin.fbx` is the unrigged 13,380-vertex mannequin
    export; body face vertex lists match canonical hm08 body 13,378/13,378.
- `las_mixamo_female_v1.json`: ordered 66-joint schema = added nondeforming
  `las_motion_root` above `mixamorig:Hips` + 65 preserved source bones;
  canonical LAS rest world/local matrices, source axes/roll preserved after
  basis conversion, semantic/V2BM/control aliases, mirror map, 11 nondeforming
  authoring sockets, explicit landmark fitting definitions (MPFB 2.0.18
  `rigs/standard/rig.mixamo.json` cube/mean landmarks for weighted bones;
  parent-segment local similarity for unweighted leaf markers), provenance.
- `las_mixamo_female_v1_weights.json.gz`: canonical 19,158-vertex weights
  (body 0..13379 exact from FBX normalized; visible eyes/teeth/lashes rigid
  to Head; hidden helpers transfer nearest reference body weights; max 7
  influences; all normalized; zero weights on root/controls/leaf markers).

Regenerate from the untouched FBX + read-only MPFB data:

```sh
blender --background --python art/lab/character-studio/tools/extract_mixamo_reference.py -- \
  --fbx "/home/zach/Downloads/Walking (1).fbx" \
  --mpfb-data /home/zach/.config/blender/5.3/extensions/user_default/mpfb/data \
  --output-dir tools/character-studio/assets/rig
```

The source FBX is never modified. Embedded copies in the Rust binary are
hash-checked against the schema provenance at load.
