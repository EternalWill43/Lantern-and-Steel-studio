# CC0 elegant blouse/tunic (Phase F1 baseline part)

Derived from the installed MPFB 2.0.18 MakeHuman system asset
`clothes/female_elegantsuit01` (explicitly released CC0 in September 2020;
see the source MHCLO/MHMAT headers). The source asset is left untouched.

The source outfit contains two disconnected mesh components: a long-sleeved
blouse/tunic (upper) and a skirt (lower). `art/lab/character-studio/tools/derive_mpfb_part.py`
extracts the upper component into a standalone real garment with:

- `cc0_elegant_blouse.obj` — 1,810 vertices, 2,026 UVs, 1,732 quads (3,464 triangles)
- `cc0_elegant_blouse.mhclo` — original weighted three-vertex correspondence rows for
  the retained vertices, original per-axis scale references, and a conservative
  top-only `delete_verts` mask (original coverage restricted to raw MH y >= 1.2; safety margin above the hem avoids mask holes while keeping arms covered)
- `cc0_elegant_blouse.mhmat` — CC0 material parameters referencing copied local
  diffuse/normal/AO PNGs (PNG files are ignored by Git; missing textures are
  reported explicitly, never silently replaced)
- original source SHA-256 hashes in `part.json`

Regenerate text assets with:

```sh
python3 art/lab/character-studio/tools/derive_mpfb_part.py
```

Source license: CC0. Source provenance is recorded in `part.json`; the
derived asset is local/authorized for this lab and is not a production
wardrobe commitment.

## Verification record (2026-12-18)

- Derived hashes: OBJ `bbf06f81cd6fe613ca752d7541547b858204b72fa87cd3a00b6d81b117cd34c9`,
  MHCLO `78312b9e5ab6beace796aa676047d3c34f3ce7d76b727d4e919f1d95b6a01e94`,
  MHMAT `2960bcfb15ac801c0eea11915a3d0faca449b4d00bfeda3b8527767f9e9998c`.
- MPFB 2.0.18 oracle fit parity (`art/lab/character-studio/tools/mpfb_part_oracle.py`
  + `compare_part_oracle.py`): fitted garment max error `5.99e-7 m`, bounds
  diff `2.38e-7 m`; base body `5.98e-7 m`.
- Transferred weights: 1,810/1,810 weighted, max 5 influences, sums
  `0.99999996..1.00000004`, 0 unweighted, no shin/foot/toe/nondeforming-joint
  weights. Body mask: 4,016/27,596 visible body tris, 2,006 source faces
  (all-3-corners policy, top-only derived mask).
- Local texture PNGs are intentionally ignored by Git; if absent, the loader
  reports explicit missing-texture diagnostics and never silently substitutes.
