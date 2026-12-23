# Third-party notices and provenance

This repository is a public engineering bundle of the Lantern and Steel Studio
tooling. Project source is provided under MIT OR Apache-2.0 (see `LICENSE-MIT`
and `LICENSE-APACHE`).

## Runtime dependencies / bundled browser code

- **Three.js r160** (`tools/character-studio/web/vendor/three.min.js`) — MIT
  license, preserved in `tools/character-studio/web/vendor/THREE-LICENSE.txt`.

## Asset and data provenance

- **MPFB 2.0.18** (`https://extensions.blender.org/add-ons/mpfb/`) is a
  GPL-3.0-or-later Blender extension. Only its runtime data directory is needed.
  It is not committed to this repository; `scripts/fetch-mpfb-data.sh` downloads
  the pinned official archive into `.vendor/` and verifies its SHA-256.
  Users are responsible for compliance with the extension's license.
- **MakeHuman hm08 canonical body / target data** — CC0 per the source asset
  headers and the provenance manifest in `art/lab/character-studio/manifest.json`.
- **CC0-derived parts** under `tools/character-studio/assets/parts/` were
  derived from MakeHuman/MPFB CC0 system assets; per-part README/provenance
  fields record source hashes and licenses.
- **Pose and animation clips** under `tools/character-studio/assets/animations/`
  and `art/preview/character-studio/` include project-authored/derived data and
  retargeted clips originating from a Mixamo rig. Review the upstream Mixamo
  terms before redistributing or using those clips outside this research bundle.
- **Owner character configuration** (`owner_dark_elf_female.json`) and all
  tailoring fixtures, recipes, procedural geometry and verification evidence are
  project engineering inputs/outputs, not production art.

The historical provenance record is in `packaging/notices/ASSET-PROVENANCE.md`
and `docs/asset-generator-provenance.json`. No proprietary game runtime code,
server, zones, gameplay data or deployment artifacts are included.
