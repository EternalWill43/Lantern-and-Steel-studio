# Character Studio custom targets

`elf_ear_point.L.target` and `elf_ear_point.R.target` are sparse morph targets
on the exact hm08 topology, authored by `tools/author_custom_targets.py` from
the existing CC0 MPFB `ear-shape-pointed` patch plus a stronger upward/back
tip extension and slight outward flare. `manifest.json` pins the hm08 topology
hash, the source `base.obj` hash, source target hashes and output file hashes.

The runtime loads this directory via `--custom-targets` (or automatically from
`art/lab/character-studio/custom_targets` when run from the repository root).
No file in the MPFB asset store is modified.
