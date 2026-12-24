# Asset provenance

What this repository contains, where it says it came from, and what could not be checked. Checked against
the tree on 2026-12-24. Earlier versions of this file described the game's player archive; none of those
files are here.

The repository is private. Entries marked **restricted** need clearing before it, or anything built
from them, is distributed.

## Not included

- **MPFB 2.0.18** (GPL-3.0-or-later Blender extension). `scripts/fetch-mpfb-data.*` downloads the pinned archive
  into the ignored `.vendor/` and checks each data file against `docs/asset-restoration-manifests/mpfb-data.sha256`.

## Included

| Files | Recorded origin | Recorded license |
|---|---|---|
| `tools/character-studio/assets/parts/cc0_elegant_blouse/` | MakeHuman system asset `female_elegantsuit01` from MPFB 2.0.18, with its three textures | CC0 |
| `tools/character-studio/assets/parts/harvested_gemini_bob/` | Hair shell reconstructed with Pixal3D from four Gemini-generated images | **Restricted:** `LOCAL-EVALUATION-ONLY` |
| `tools/character-studio/assets/parts/harvested_platinum_bob/` | Hair shell from a Qwen-Image 2.1 and Pixal3D experiment | **Restricted:** `LOCAL-EVALUATION-ONLY` |
| `tools/character-studio/assets/parts/watch_*/` | Project patterns fitted to the CC0 hm08 body | "Original LAS" |
| `tools/character-studio/assets/{ash,cloak,swept,deep_eyes}.png`, `{deep_skin,forge}.jpg` | Project scripts `cs07_pigment.py`, `cloak_texture.py`, `swept_texture.py`, `cs07_forge.py` | Project |
| `tools/character-studio/assets/rig/` | Skeleton and skin weights extracted from the owner's Mixamo-rigged MPFB body (`Walking (1).fbx`) | **Restricted:** Mixamo terms, see below |
| `tools/character-studio/assets/animations/mixamo_walking_v1.json.gz` | Mixamo Walking, from the same file | **Restricted:** Mixamo terms, see below |
| `tools/character-studio/assets/animations/directional_locomotion_derived_v1.json.gz` | Derived from the Mixamo walk | **Restricted:** Mixamo terms, see below |
| Other files in `tools/character-studio/assets/animations/` | Project-authored recipes and clips. At run time the combat layers also play the Mixamo walk | Project |
| `art/preview/character-studio/cs07/motion/` | Watch clips authored by `cs07_motion.py` | Project |
| `art/preview/character-studio/cs07/*.glb` | Studio exports: hm08 body, Mixamo-derived rig, Watch parts and clips | That of their parts |
| `art/lab/character-studio/out/f2/f2_animated.glb` | Studio export: hm08 body, CC0 blouse, project props, Mixamo walk | **Restricted:** contains the Mixamo clip |
| `art/lab/character-studio/custom_targets/` | Pointed ears, extended from the CC0 MPFB `ear-shape-pointed` target | CC0 source; project changes |
| `crates/assetgen/recipes/`, `templates/`, Equipment Studio fixtures | Project recipes; geometry and textures are generated | Project |
| Images under `art/preview/equipment-studio/` | Studio captures | That of their parts |

Per-file SHA-256 hashes and sources are in each `part.json`, `tools/character-studio/assets/rig/README.md`,
`tools/character-studio/assets/animations/README.md` and `art/lab/character-studio/manifest.json`.
The research behind the generator is in `docs/asset-generator-provenance.json`. It records that no code from
Prisma (Apache-2.0) was copied.

## Not verified

These rest on records in the repository. The source files are not here to check.

- That the CC0 releases of hm08 and `female_elegantsuit01` are as the asset headers state.
- That the Mixamo terms allow the extracted rig, weights and clips to be shared as data files, even privately with a
  second developer.
- Commercial rights to the two harvested hair pieces, or the terms of the models and images behind them.
- That project-made textures, clips and patterns had no outside input, and that the Prisma statement is complete.
- Which parts appear in each captured image. The GLB contents above were read from the files.
- Paths under `art/lab/generated-asset-harvesting/` and `/home/zach/` named by some records. They are not in this repository.
