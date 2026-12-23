# Harvested Gemini bob hairstyle (local experimental pilot)

Derived from four owner-downloaded Gemini webp plates (front, back, actual left
profile, actual right profile; 864×1152) reconstructed with the existing local
Pixal3D multi-view pipeline and processed by
`art/lab/generated-asset-harvesting/hair_pilot/extract_hair.py`. Source plates
and generated donor GLB remain local/ignored; source hashes and provenance are
in `part.json` and
`art/lab/generated-asset-harvesting/gemini_bob_pilot/donor/recipe.json`.

- License/status: **`LOCAL-EVALUATION-ONLY`**, `commercial_status:
  experimental` — local evaluation only, not commercially approved.
- Mesh: 5,046 vertices / 9,000 triangles / 10,508 render vertices after UV
  splits; hair shell only (no donor face/body geometry). Topology-cleaned by
  welding donor UV-split duplicate positions before decimation and deduplicating
  OBJ UV values (2 connected components, 1,368 boundary edges, 0 degenerate
  triangles, 1 non-manifold edge in the diagnostic export).
- Fit: MHCLO direct correspondence to nearest canonical hm08 head vertex
  (canonical scale refs; 4,001 head candidates z ≥ 1.40); aligned bbox canonical
  x ±0.1025, y −0.0539..0.1539, z 1.4050..1.6300 m at human female.
- Binding: `rigid_joint: mixamorig:Head` (single influence, weight 1.0; no
  weights on nondeforming joints).
- Material: double-sided; neutral pale strand-detail diffuse texture
  `harvested_gemini_bob_diffuse.png` (local/ignored by Git; absent file reported
  explicitly), independent sRGB tint + HSV hue/saturation/brightness controls.
- Slots: `["hair"]`; no body coverage mask.
- Known flaws: small forehead/part-line holes, decimated jagged strand tips,
  approximate scalp/ear clearance (signed clearance min −7.9 mm human female /
  −13.6 mm dark elf in nearest-head-normal diagnostic; ~0.25% / 0.81% beyond
  5 mm), no scalp cap/secondary motion/collision. See
  `art/lab/generated-asset-harvesting/gemini_bob_pilot/diagnostics/flaw_isolation.md`.
