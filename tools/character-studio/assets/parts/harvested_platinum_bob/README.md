# Harvested platinum bob hairstyle (local experimental pilot)

Derived from a locally generated donor head/shoulder reconstruction
(`art/lab/generated-asset-harvesting/hair_pilot`), generated through the
existing local ComfyUI Qwen-Image 2.1 + Pixal3D multi-view pipeline.
Provenance, prompts, seeds, model files, settings and hashes are recorded in
`donor/recipe.json` and `donor/extraction/extraction_report.json`.

- License/status: **`LOCAL-EVALUATION-ONLY`**, `commercial_status:
  experimental` — not commercially approved; generated donor/source files stay
  local/ignored.
- Mesh: 11,007 vertices / 9,000 triangles / 27,000 render vertices after UV
  splits; extracted hair shell only (no donor face/body geometry).
- Fit: MHCLO direct correspondence to nearest canonical hm08 head vertex
  (canonical scale refs; 4,001 head candidates z ≥ 1.40); aligned bbox canonical
  x ±0.1025, y −0.0769..0.1769, z 1.3699..1.6300 m at human female.
- Binding: `rigid_joint: mixamorig:Head` (single influence, weight 1.0; no
  weights on nondeforming joints).
- Material: double-sided; neutral pale strand-detail diffuse texture
  `harvested_platinum_bob_diffuse.png` (local/ignored by Git; absent file is
  reported explicitly), independent absolute sRGB tint + HSV hue/saturation/
  brightness controls.
- Slots: `["hair"]`; no body coverage mask.
- Limitations: open thin shell with decimated strand tips; no scalp patch,
  secondary motion, collision or cloth simulation; experimental pilot only.
