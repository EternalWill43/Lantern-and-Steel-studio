# CS-07 experimental Blackguard evidence

**Experimental modular equipment/animation proof only.** The owner rejects
procedural primitive-based armor as a production artwork methodology. This
directory is a preserved salvage checkpoint, not accepted production artwork
or CS-07 completion. See
[`docs/character-studio-cs07-experimental.md`](../../../../docs/character-studio-cs07-experimental.md)
for construction, loading/review instructions, validation and known defects.

- `recipes/`: appearance, neutral fitting (male/female with masks on/off),
  static block/cut guard snapshots and the complete `blackguard.json`.
- `equipment/`: schema-v1 manual grip presets for `watch_sword` and
  `watch_shield`.
- `motion/`: five Animation Studio `authored_watch_*.json` clips and five
  Character Studio `watch_*.json.gz` playback stores.
- `blackguard.glb` / `blackguard_qem.glb`: canonical and QEM 7500 variants,
  each with idle/march/advance/block/cut `in_place` clips.
- `attack_watch_cut.json`: offline Combat Authoring definition, fitted to the
  fixed manual wrist/forearm; not gameplay collision.
- `manifest.json`: provenance, slots, texture sizes and SHA-256 hashes;
  `geometry.json`, `motion-checks.json` and `blender.json`: bounded checks.
- `*.jpg`: turnaround, appearance, fit, closeups, lighting/action sheets.
- `perf/`: bounded headed CS-06U-vs-CS-07 host comparison.
- `regressions/`: workspace, Character Studio, Animation Studio, Blender and
  headed CS-06U manual-authoring command logs from the salvage checkpoint.

Load instructions and the required service environment variables are in the
topic document. Do not rerun generators to revise the art; this checkpoint is
closed to further CS-07 production.
