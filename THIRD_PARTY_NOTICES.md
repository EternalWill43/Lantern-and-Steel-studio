# Third-party notices and provenance

This is the private repository of the Lantern and Steel Studio tooling. Project source is provided under MIT OR Apache-2.0 (see `LICENSE-MIT`
and `LICENSE-APACHE`).

## Runtime dependencies / bundled browser code

- **Three.js r160** (`tools/character-studio/web/vendor/three.min.js`) — MIT
  license, preserved in `tools/character-studio/web/vendor/THREE-LICENSE.txt`.
- **Rust crates** pinned in `Cargo.lock` are downloaded by Cargo and linked into the
  binary; none are vendored here. Their declared licenses are MIT, Apache-2.0, Zlib,
  0BSD, Unlicense and Unicode-3.0, alone or as alternatives. A distributed binary
  needs their notices; this repository does not generate them.

## Asset and data provenance

- **MPFB 2.0.18** (`https://extensions.blender.org/add-ons/mpfb/`) is a
  GPL-3.0-or-later Blender extension. Only its runtime data directory is needed.
  It is not committed to this repository; `scripts/fetch-mpfb-data.sh` (or `.ps1`)
  downloads the pinned official archive into `.vendor/` and verifies its SHA-256.
  Users are responsible for compliance with the extension's license.
- **MakeHuman hm08 canonical body / target data** — CC0 per the source asset
  headers and the provenance manifest in `art/lab/character-studio/manifest.json`.
- **Parts** under `tools/character-studio/assets/parts/` have different licenses,
  recorded in each `part.json`. Only `cc0_elegant_blouse` derives from a CC0
  MakeHuman/MPFB asset. The `watch_*` parts are project patterns. The two
  `harvested_*_bob` hair pieces came from image-generation experiments and are
  marked **`LOCAL-EVALUATION-ONLY`**: do not distribute them.
- **Mixamo-derived data:** the LAS66 rig and skin weights
  (`tools/character-studio/assets/rig/`), `mixamo_walking_v1.json.gz` and
  `directional_locomotion_derived_v1.json.gz`. Exported GLBs carry the rig, and some
  the walk. Review the Mixamo terms before sharing these files. The other clips are
  project-authored.
- **Owner character configuration** (`owner_dark_elf_female.json`) and all
  tailoring fixtures, recipes, procedural geometry and verification evidence are
  project engineering inputs/outputs, not production art.

The file-by-file record, with what could not be verified, is
`packaging/notices/ASSET-PROVENANCE.md`; the generator's research sources are in
`docs/asset-generator-provenance.json`. No proprietary game runtime code,
server, zones, gameplay data or deployment artifacts are included.
