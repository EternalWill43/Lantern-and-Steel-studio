# Procedural environment textures

> **Game environment, not Studio:** describes the game's tile pipeline; the scripts and textures it names are not in this repository. For Studio textures see [asset-generator.md](asset-generator.md).

A second way to make tileable environment surfaces, alongside direct
ComfyUI-to-tile generation (`docs/environment-textures.md`). Instead of asking
the image model to paint a whole 2 m tile, generate small reusable **components**
(individual stones, bricks, planks, shingles) and let an offline script assemble
them into one continuous surface. Only after the surface exists is it cut into
tiles.

This document records the cobblestone pilot, why it exists, how to reproduce it,
what the measured cost was, and where this technique does and does not fit.

For textures generated inside Asset Generator recipes, see
[textured low-triangle props](asset-generator.md#textured-low-triangle-props--prop-kit-01-experimental-2026-12-24).

## Why: the edge-compatibility problem

Direct generation makes one tile look good by itself. It does not make different
variants interchangeable.

Measured on the four AI-generated `floor_cobble_round_a..d` tiles:

| Boundary | Colour discontinuity vs ordinary interior pixel step |
|---|---:|
| A tile adjoining itself (rolled seam fix) | ~0.6× |
| One variant adjoining a different variant | **~3.4×** |

Each variant was self-seamless, but its stones were cut independently at the
edges. Mixing variants on a grid produced visible mismatched cuts at every
boundary where two variants met (`art/textures/candidates/core/cobble_street_mixed.png`;
the road mockups in `art/textures/candidates/core/cobble_road_2x100_random.png` show the
same thing in first person).

A second problem is cost: generating a new 256 × 256 tile is ~90–100 s on this
machine. A 4 m × 200 m road is 200 tiles, or 200 independent generations.

The procedural approach fixes both:

- **Continuity:** paving is laid out continuously at 128 px/m on one master
  canvas. Tile boundaries are cut afterwards, so a stone that crosses a
  boundary is split identically on both sides. Any cut boundary is ordinary
  adjacent pixels, not a seam.
- **Reuse:** eight stone sprites were stamped 8,419 times. Adding one more
  sprite improves every road length and every future layout that uses the
  library.
- **Control:** stone size, spacing, rotation, colour distribution, cracks and
  wear are explicit layout parameters rather than prompt luck.

The trade-off is scope: this only works cleanly for materials made of discrete,
reusable pieces. Natural rock walls and painted focal art still want the direct
generation pipeline.

## How the cobblestone pipeline works

### 1. Generate individual components

`art/tools/cobble_stones.py`

- Uses the existing Qwen-Image 2.1 8-step turbo graph in
  `art/tools/texture_gen.py`, 1024 × 1024 raw.
- Prompt: one hand-painted cobblestone lying flat, top-down, isolated on a flat
  solid pure white background, with shared style wording
  (`flat even diffuse albedo`, 5 value bands, subtle dithering, retro 90s RPG).
- Shared negative additions forbid piles, paving scenes, walls, ground, shadows,
  reflections, perspective and backgrounds.
- Eight briefs cover different stone colours and wear:
  `stone_01` smooth grey, `stone_02` warm brown, `stone_03` pale limestone,
  `stone_04` dark blue-grey, `stone_05` red-brown, `stone_06` chipped/cracked
  grey, `stone_07` cream-grey, `stone_08` speckled granite.
- Seeds are 5101–5108.

**Matte pass** (inside `cobble_stones.py`): estimate background from the image
border, key out low-chroma pixels close to that background, flood the connected
exterior so any pockets inside the stone stay solid, erode the edge to drop the
white fringe, soften with a sub-pixel alpha curve, crop to the bounding box, and
resize in premultiplied alpha to 200 px on the long side. Output is RGBA.

Outputs:

- `art/source/cobbles/raw/stone_XX.png` — raw 1024² draws
- `art/source/cobbles/stones/stone_XX.png` — transparent RGBA sprites
- `art/source/cobbles/stones_atlas.png` — labelled sheet of all stones
- `art/source/cobbles/runs/<utc>-stones.json` — prompts, seeds, timings, matte
  bbox and size

`--rematte` reruns only the matte step on existing raw draws.

### 2. Harmonise the palette

The raw stones include bright orange, blue and red examples that would pop out
of the muted Lantern and Steel palette. Before assembly, `cobble_paving.py`
processes each sprite:

- convert to float RGB, separate luma from chroma;
- multiply chroma by 0.24 and clamp to ±0.06 around luma;
- warm tint `[1.035, 1.0, 0.94]` at constant luminance;
- clamp chroma again;
- gently equalise brightness toward mean luma 0.43, including alpha coverage.

This is deliberately conservative so the stones stay readable as grey, brown,
ochre and blue-grey stones without becoming neon.

### 3. Lay one continuous surface

`art/tools/cobble_paving.py`

- **Surface:** 4 m × 200 m at 128 px/m = **512 × 25,600 px** master.
  This is also exactly **2 × 100** tiles at 2 m / 256 px per tile.
- **Mortar base:** dark warm earth `[0.21, 0.185, 0.155]` with coarse
  low-frequency variation and fine grain.
- **Layout:** staggered irregular rows 36–45 px high; each row starts at a
  random negative offset and runs past the right edge so road edges are cut
  naturally. Within a row stones are 36–45 px high with width scaled by sprite
  aspect ratio and small jitter; horizontal gap 1.4–2.7 px, vertical row gap
  1.4–2.8 px. Each stone gets ±4° rotation, small position jitter, brightness
  0.88–1.07 and slight warm/cool tint. Deterministic seed `424242`.
- **Sprites:** weighted selection (common greys and cream, rarer blue/red/
  speckled) with transformed sprites cached by `(sprite, w, h, angle)` —
  2,310 cached transforms for 8,419 stamps.
- **Compositing:** soft contact shadow under each stone darkens the mortar and
  edge, then the RGBA stone is alpha-composited with its instance tint and
  brightness.
- No tile boundaries are consulted during placement.

Output:

- `art/source/cobbles/procedural_road_2x100.png` — continuous master
  (22.2 MB PNG)
- `art/textures/candidates/core/cobble_procedural_tile_grid.png` — first 2 × 4 tiles with
  yellow cut lines and tile labels; stones visibly cross the cut lines
- `art/source/cobbles/assembly_stats.json` — timings and seam metrics

The 2 × 100 tiles implied by the master are **mutually edge-compatible by
construction**: any neighbouring pair shares raw adjacent pixels from one
continuous image. They are currently kept as the master rather than exported as
200 separate files.

### 4. Preview under the game camera

`art/tools/preview_cobble_road.py`

- Builds a 10-level mip chain of the master road and a mip chain of the curb
  texture.
- Ray-casts the road plane and side curbs from eye height 1.65 m, vertical FOV
  45°, pitch −6°, same distance darkening and vignette as the earlier road
  mockups; 1280 × 720.
- Curbs use the existing `wall_curb_granite.png`; the gutter strip is not placed
  in this view.
- Writes `art/textures/candidates/core/cobble_road_2x100_procedural.png` and a side-by-side
  comparison `art/textures/candidates/core/cobble_road_random_vs_procedural.png` against the
  old four-variant random-cell road.

This is an offline verification render, not an engine screenshot: the engine
does not yet have material slots or variant assignment for this pack.

## Measured results

### Continuity

- Old independent variants adjoining each other: **~3.4×** interior pixel jump.
- Continuous master cut at 2 m tile boundaries: boundary jump is **0.99–1.01×**
  local interior variation (horizontal and vertical). The raw mean-jump ratios
  in `assembly_stats.json` are 0.985 / 1.231; the vertical figure swings because
  a row boundary can happen to fall on a stone-edge phase. Structurally there
  is no discontinuity: the tile boundary is plain adjacent pixels of a single
  image.
- There is no fixed 2 m repeat sequence; any repeat is the stone library and
  row distribution repeating at larger scales.

### Cost (RTX 3070 8 GB, ComfyUI 0.47, `--novram`)

ComfyUI runs under `/home/zach/comfy/ComfyUI/.venv` on port 8189 with
`--novram` because desktop/GPU memory pressure left too little free VRAM for the
full 1024² graph. The newer ComfyUI instance on 8188 lacks the GGUF custom node.

| Stage | Time |
|---|---:|
| 8 individual stone generations | **763.1 s total** — mean 95.4 s/stone, range 87.3–117.6 s |
| Matte per stone | 0.8–1.2 s (one-time test matte ~0.3 s before the alpha fix; rematte 1.2 s) |
| Procedural assembly | 2.89 s (mortar 0.46 s, stamping 8,419 stones 2.30 s) |
| Master PNG save | 4.18 s |
| Tile-grid preview | 0.15 s |
| Road mips + preview render | 0.89 s mips + 0.11 s render |
| **Total generation wall time** | **~12 min 51 s** |

The assembly and preview stages together are under 10 seconds. Once the eight
stones exist, new roads of any length in this style cost seconds to build.
Generation time is dominated by ComfyUI text-to-image time, not layout.

### Artifacts and limitations

- Eight sprites means repeated stone silhouettes are still visible, especially
  at distance; more sprites (or sprite variants/flips/shape deformers) would
  reduce this directly.
- The layout is still fairly regular row-based cobble; fan patterns, mixed stone
  sizes, wear paths, dirt patches and broken/missing stones are not in the
  generator yet.
- The master is 22 MB and 2 × 100 unique tiles. A huge open world should slice
  it into chunks and stream them, or build a small reusable edge-coded (Wang)
  tile set, rather than load a single giant master.
- A constant 2 × N road is easy. Arbitrary road widths, intersections, curbs
  turning corners and transitioning to dirt need more layout grammar.
- Raw stones carry some painted directional shading; palette harmonisation is
  approximate. Mortar is procedural noise, contact shadows are simple blur
  blobs, and there is no dirt/wear path overlay yet.
- Not integrated into the runtime: `assets/textures/core/` still contains the
  earlier generated tile pack; the engine has no per-sector material names,
  texture arrays or mipmapped DDS loading exercised by this demo. The previews
  come from the Python ray-caster.

## What this is good for — and what it is not

### Good fit

Discrete-piece materials with lots of repetition where boundaries matter and
components are reusable:

- **Cobblestone streets, plazas and dungeon floors** — proven by this pilot.
- **Flagstone paving** — irregular polygon layout with painted stone faces.
- **Brick, block and ashlar masonry** — procedural course/bond layout; individual
  brick/block faces generated as components (different sizes/cultures/finishes).
- **Roofs** — clay tiles, slate shingles, wooden shingles, thatch bundles
  (rows with overlap and jitter).
- **Wooden floors, walls and ceilings** — procedural board layout with knots,
  grain and nail/wear masks on generated board sprites.
- **Mosaics and tiled floors** — tesserae/hex/clay tiles with controlled
  pattern layouts.
- **Rubble and dry-stone walls** — individual rocks packed with varied sizes and
  rotations; more irregular than row-based cobble.
- **Large repetitive surfaces in towns, keeps, sewers and forges** where a
  fixed 2 m tile repeats too visibly.
- **Prefab building kits** — shared plank/brick/stone component libraries so
  buildings have coherent materials and interchangeable variation.
- **Terrain transitions and trims** (cobble-to-dirt strips, curbs, gutter
  blocks) built from the same component library and cut as part of the same
  master.

### Poor fit — use another method

- **Continuous natural rock and geology** — cave limestone walls, flowstone,
  marble veining, slate, gneiss, obsidian, lava-tube glaze, crystal, ice. These
  are continuous masses, not assembled pieces; stamping stone sprites would
  look like a collage. Keep direct AI generation + flatten-light/roll-blend
  seam post + macro variation and overlays.
- **Soft or granular surfaces** — dirt, sand, silt, clay mud, moss, fungal
  films, algae, ash. Better as direct generated tiles blended stochastically
  with a low-frequency macro mask, or as base tile + overlay masks.
- **Biological growth forms** — fungal shelves, mycelium networks, roots,
  lichen colonies, coral/tube crusts. Direct generation or painted overlays;
  procedural stamping quickly reads as cookie-cutter.
- **Hero / unique art** — murals, ritual circles, heraldic mosaics, carved frieze
  centrepieces, signs, unique floor emblems. Author or generate directly.
- **Overlays, emissive masks, decals and alpha layers** — separate layer; do not
  bake them into component assembly.
- **One-off low-visibility assets** — not worth building a component library
  for a single tile seen briefly; direct generation is cheaper.
- **Anything needing gameplay meaning** — textures stay purely visual; sector
  light, collision and simulation state stay in the zone and sim as before.

## Tool and output map

| Path | Role |
|---|---|
| `art/tools/cobble_stones.py` | Generate and matte individual stone sprites |
| `art/tools/cobble_paving.py` | Harmonise palette, assemble 4 × 200 m continuous master, cut-grid preview, seam stats |
| `art/tools/preview_cobble_road.py` | Mipmapped first-person ray-cast road preview and old-vs-new comparison |
| `art/tools/texture_gen.py` | Shared Qwen-Image ComfyUI client; `COMFY_HOST` env var, `negative_extra` support |
| `art/source/cobbles/stones_atlas.png` | Individual stone library sheet |
| `art/source/cobbles/stones/stone_XX.png` | RGBA sprites |
| `art/source/cobbles/procedural_road_2x100.png` | 512 × 25,600 continuous master road |
| `art/textures/candidates/core/cobble_procedural_tile_grid.png` | 2 × 4 tiles with cut lines and labels |
| `art/textures/candidates/core/cobble_road_2x100_procedural.png` | Final first-person procedural road |
| `art/textures/candidates/core/cobble_road_random_vs_procedural.png` | Side-by-side comparison |
| `art/source/cobbles/runs/` | Generation timing and prompt provenance |
| `art/source/cobbles/assembly_stats.json` | Assembly timings and seam ratios |

## Runtime use: the Test Road

`data/zones/test_road.ron` now paves the kilometre between Road's End and
Lantern Rest with a 4 m cobbled strip (two 2 m tiles across). It uses four
selected tiles from the overnight batch, copied unchanged into
`assets/textures/road/`:

- `floor_cobble_dark_basalt_04` (-500..-251)
- `floor_cobble_cool_slate_02` (-249..-1)
- `floor_cobble_warm_grey_04` (1..249)
- `floor_cobble_pale_limestone_02` (251..500)

The palette moves from cool dark stone at Road's End to pale warm limestone at
Lantern Rest. The four stretches meet directly; there are no gutter bands. Each
selected cobble is now a 768 x 768 seamless 6 m macro sheet (nine 2 m cells),
generated from the same individual stone sprites and palette by
`art/tools/cobble_macro.py`. `Zone::paving` carries `repeat: 3`, and the engine
maps the strips on the world UV grid scaled accordingly, so the road repeats
every 6 m instead of every 2 m. Strips share one draw call per texture.

At both town centres the road lands on a 10 m cobblestone roundabout
(`Zone::paving_discs`, a 64-segment disc on the same UV grid). The road strip
sits at y = 0.02, the disc at y = 0.03, and the cave floor at y = 0, so the
roundabout layers over the road and the whole cobbled network layers over the
cave floor without z-fighting. A `fountain_placeholder` prop sits at each
centre with a 1.75 m half-extent blocker and a cool point light so the
placeholder reads in the dark. The model is built by
`art/blender/tools/build_fountain_placeholder.py`.

Paving boundaries are finished with flush stone edging (`Zone::edging`): a
polyline strip with U following path length in 2 m repeats. It supports
`Miter` (with configurable `miter_limit` and bevel fallback), `Bevel` and
`Round` joins, including closed loops and curved boundaries. The road and both
roundabouts are enclosed by one continuous closed contour (bottom arc, right
shoulder, top arc, left shoulder) so corners share vertices instead of
overlapping separate strips; each fountain has its own closed ring. The edging
texture is `assets/textures/road/cobble_edging.png` (256 x 64 px = 2 m x
0.5 m, generated by `art/tools/edging_strip.py`). All edging sits at y = 0.05,
above the road and roundabout layers.

## Cobblestone normal and height maps (experiment)

`art/tools/cobble_macro.py` now also writes `<name>_height.png` (grayscale,
white = stone crown), `<name>_depth.png` (inverted for Bevy's `depth_map`,
black = top) and `<name>_normal.png` (tangent-space linear normal map) for
each road macro sheet. The height of each stone is a rounded interior-distance
profile (iterative erosion of the sprite silhouette, rising from mortar to a
crown) with per-stone height variation and subtle surface noise, not a flat
platform and not derived from diffuse brightness. The normal map is the
wrapped central difference of that height field with a physically scaled
strength. A flat neutral texture `debug_neutral.png` is generated for
isolating dynamic shading from painted albedo.

The client loads the sidecars in linear color space (`is_srgb = false`),
generates tangents on the flat paving/roundabout meshes, and enables
`StandardMaterial` normal mapping plus parallax occlusion mapping on the road
cobble materials. It logs `cobble maps: N material(s)` at startup.

Per-material POM authoring metadata lives in `assets/textures/road/pom.ron`:
apparent relief is authored in world-space centimetres on the 6 m sheet
(`depth_cm`, 6.0-7.0 cm for the cobbles) and converted to Bevy's
UV-relative `parallax_depth_scale` as `depth_cm / 600`. Author maximum layers
and the intended 4 m full / 12 m fade falloff distances are stored per material.

Global quality presets (F2 in game, `--pom-quality` on the CLI): `off` (normal
mapping only), `low` (8 max layers), `medium` (16), `high` (24), `ultra` (32).
The effective layer count is `min(material.max_layers, preset_cap)`.

Live diagnostics:

- `M` cycles diffuse / normal / POM; the overlay shows the active mode.
- `F2` cycles the POM quality preset.
- `-` / `=` adjusts a per-session depth override from 0.0 to 0.1 UV
  (0-60 cm); default uses each material's authored `depth_cm`.
- `V` toggles the neutral albedo; `B` cycles debug map views Off / Height /
  NormalMap / Surface (surface = neutral albedo + normal map, for use with the
  graze light); `G` toggles a low-angle white directional debug light.

CLI equivalents: `--cobble-mode diffuse|normal|pom`,
`--pom-quality off|low|medium|high|ultra`, `--cobble-depth <0..0.1>`,
`--neutral-diffuse`, `--graze-light`, `--cobble-view off|height|normal|surface`.
Screenshot benchmarks report `gpu_frame_ms` percentiles from render diagnostics
(run with `--fps-cap 0` for uncapped comparison).

`python3 art/tools/pom_validate.py` captures pixel-aligned, overlay-free
screenshots of each mode and writes 6x-amplified difference images and
statistics under `art/preview/road/pom_validation/`.
`python3 art/tools/pom_bench.py` benchmarks the release client at 1920x1080,
4x MSAA, uncapped, across scenarios and quality presets and writes
`art/preview/road/pom_bench.json`.

The current implementation uses Bevy's built-in parallax path: layer count
adapts to view steepness, and the depth scale/layer cap are configurable.
The authored 4-12 m distance falloff and optional POM self-shadowing still
need a custom material shader extension and are not enforced in this pass.

The sloped road uses `karst` by default. Rebuild its
8 m sediment, wall, roof and 4 m radial mineral mappings, normal maps and
offline mip chains with `python3 art/tools/texture_gen.py --karst`.
This leaves the paving and the chamber's shared PNGs alone.

The original comparison cavern uses a dedicated `cave` texture pack under
`assets/textures/cave/`: a 768 x 768 seamless 3x3 macro sheet (6 m, nine 2 m
cells) generated by `art/tools/dirt_tile.py --size 768` for the floor, so the
packed dirt and pebbles repeat every 6 m instead of every 2 m. The sheet is one
continuous periodic surface rather than nine independently rotated tiles,
because rotating independent tiles would put a visible seam at every cell
boundary. The directional limestone cave-floor candidates read as wall strata
from ground level. `wall_mossy_limestone_a` covers the damp limestone walls
and `ceil_limestone_fractured_b` the ceiling. A pack's optional `pack.ron` with
`floor_repeat: 3` tells the client to map the floor tile over 6 m; houses and
props keep their own models and materials.

Road lamps in the generator are now one per 100 m instead of 50 m, alternating
banks at x = ±2.86 with the lantern arm reaching in over the road edge.

## Registry and candidates

All generated candidates, previews and comparison images live together under
`art/textures/candidates/core/`. `art/preview/core/` is retired.

`art/textures/registry.json` is the curation record: every texture, procedural
set and growth component has a status (`approved`, `candidate`, `needs_redo`,
`superseded` or `rejected`), paths to its source/master/cut tiles and previews,
and notes. The approved mycelium walls and the approved procedural cobblestone
set are listed there; old rejected/superseded tiles (including
`wall_mycelium_veined_rock` and the old AI cobble variant tiles) remain visible
in the registry so they are not accidentally reused. See
`art/textures/README.md` for the folder rules.

Use the local review workbench to browse textures and prop 3D models and record
decisions with reasons / next actions:

```sh
python3 art/tools/review_server.py
# http://127.0.0.1:8770/
```

Decisions update the registries and append to `art/review/log.jsonl`; see
`art/review/README.md`.

## Reproduce

```sh
cd /home/zach/lantern-and-steel

# ComfyUI 0.47 with ComfyUI-GGUF, already running on 8189 with --novram.
# If it needs restarting:
#   cd /home/zach/comfy/ComfyUI
#   nohup setsid .venv/bin/python main.py --listen 127.0.0.1 --port 8189 --novram \
#     > /tmp/opencode/comfy-old.log 2>&1 < /dev/null &

# 1. Generate the eight stone sprites (about 13 minutes)
COMFY_HOST=http://127.0.0.1:8189 python3 art/tools/cobble_stones.py

# To redo only the matte step from existing raw draws (seconds, no ComfyUI):
python3 art/tools/cobble_stones.py --rematte

# 2. Assemble the continuous road, layout preview and stats
python3 art/tools/cobble_paving.py

# 3. Render the first-person road and old-vs-new comparison
python3 art/tools/preview_cobble_road.py
```

Note: `cobble_stones.py` with no `--only` regenerates all stones into the same
files; `--only stone_01,stone_02` limits the run. Seeds are fixed per brief.


## Spore chamber: surface and volumetric growth

The organism laboratory extends this room with an optional
registry-generated gallery. See the provisional catalogue
for species, harvestable components and proposed uses.

```sh
cargo build --release -p client
timeout -s KILL 120 target/release/client --zone data/zones/growth_chamber.ron --texture-pack grotto --lit
```

This is a 12 × 14 × 5.4 m dark test room, split through both horizontal
colonies. The `.growth` RON sidecar is presentation data, loaded by the client
next to the zone. `--no-props` removes this layer; `--no-lights` disables both
types of spill, leaving emissive bodies and the independent player lantern.
`--colony-seed` changes the variant and placement seed. Subtle bloom is enabled by default (the dev gallery has an F3 toggle).

**What changed from the card experiment.** The old wall path selected edges
by length, then chose height from `floor_y + size/2 + 0.2 + random*1.2`.
Overlapping wall cards were all 6 cm off the wall; the flat ceiling cards
were all 10 cm below it. They used depth-tested alpha masks, not sorted
blending. Equal depth and single-level nearest-sampled outlines were two
separate sources of instability. The gray circles were in the albedo and
emission of the ellipse-based substrate, not a light hitting the rock.

* `crates/client/src/placement.rs` samples the actual merged triangles,
  including risers and lintels but excluding the open space of portals.
  `anchor: Anywhere` proposes points over the full projection facing a given
  normal, rejecting holes. `At((x,y,z))` snaps within 15 cm for directed
  placement. The chamber uses authored seeps at the fissures of the 8 m
  `grotto` wall sheet. U follows the world wall tangent, V follows world
  height; splitting a plane doesn't change the UV phase.
* `spread` is the patch's tangent-space half-width and half-height in metres.
  Members are `("fungus.lanterncap", 0.43)` (species ID, nominal radius in
  metres), in priority order. Each has
  a separate seed, a root support test and an exclusion ellipse. Place on
  the assembled scene before splitting render batches, not per chunk.
  Brackets require vertical rock, stemmed species floors or ceilings, and
  nodules use their habitat's mounts. The wall patch grows along the vertical fissure.
* `growth/fungi.rs` sweeps asymmetric, rippled profiles. Adjust `data/organisms/forms.ron` for
  crown rise, lip thickness, stem length/girth, bend, phase and resolution.
  Stems and fan backs penetrate rock; angular seams duplicate UVs but share
  normals. The four opaque skins and stem material each use one static mesh.
  `python3 art/tools/growth_skins.py` rebuilds the 256² UV paintings and
  linear-light DDS mip chains down to 1². Magnification is nearest; reduction
  blends samples and mip levels. The clamped lichen guard stays black.
* The wall's second UV channel samples a luminous lichen film on the rock
  itself. There is no extra quad, alpha pass, cloudy mat or depth bias.
  `Baked` scatters light from the placed mushrooms into a 128² linear
  irradiance map once at scene construction. Bevy multiplies it by the
  receiver's diffuse color. `Point` gives the first rooted luminous member
  with a positive `radius_m` one
  short-range, shadowless light. `None` only draws the organisms.
* Proof limits: one UV1 chart per combined receiving mesh (film **or** bake),
  flat receivers, no bounce occlusion, no simulation or NPC detection changes.
  Multiple receivers need chart packing or spatial batches before cavern use.
  This is a near-field mesh budget; distant LOD and 70 m movement still need
  evaluation. The earlier comparison scene is available via
  `python3 art/tools/gen_road_zone.py --legacy`.

`python3 art/tools/growth_review.py` captures the release build serially
with the built-in screenshot path. Use a 1920 × 1080 primary display:
window decorations can reduce a requested 1080p window to 1052 rows.
The script verifies the PNG dimensions and Vulkan backend. It records the
last 121 frames of 320 before requesting readback, with MSAA 4, uncapped,
simulation and overlay disabled. See `art/preview/growth/review.png`,
the full-size pairs, emission-only controls and `bench.json`.

### Chamber measurements — RTX 3070, Vulkan, 2026-12-15

28 rooted placements, 8,384 triangles, five opaque prop batches, two static
lightmaps and one 2.85 m point light. Bloom off. Each column pair is lantern
off / on. One capture per view and state; these are chamber timings.

| View | FPS | frame p95 (ms) | GPU pass sum p95 (ms) |
|---|---:|---:|---:|
| Floor | 474 / 479 | 2.69 / 2.80 | 0.511 / 0.479 |
| Brackets | 529 / 529 | 2.66 / 2.50 | 0.461 / 0.463 |
| Ceiling | 564 / 520 | 2.71 / 2.64 | 0.484 / 0.443 |
| Lichen | 536 / 549 | 2.58 / 2.37 | 0.455 / 0.453 |
| Side | 533 / 499 | 2.61 / 2.75 | 0.465 / 0.463 |
| Room | 467 / 507 | 3.01 / 2.57 | 0.433 / 0.396 |

The lit room without growth measured 558 FPS, 2.36 ms frame p95 and 0.388 ms
GPU p95. In the dark ceiling pair, switching on the bake brightened 647,255
pixels by over 5/255 in at least one channel. The upper-left 100² stayed black.

A separate stability check faced the wall straight on at z = −1.75 m, x =
−1.45 m (film) and 1.28 m (brackets), lantern and spill off. Move the eye
laterally by ±2 projected wall pixels (±3.45 mm), register the three captures
by translating back, and ignore ten columns at each edge. The lichen's maximum
endpoint difference was 3/255. At the middle position, zero film pixels and
five bracket pixels out of 2,052,000 exceeded both endpoints or fell below
both by more than 32/255 in any channel. Protruding geometry has parallax;
this checks for large unstable patches, not all aliasing under motion.

## Earlier Test Road experiment: emissive ceiling and wall cards

The first uniform "cave stars" pass (`emissive_clusters` + `art/tools/emissive_clusters.py`) remains
available as an optional far-field starfield. The legacy Test Road used sparse layered fungal
colonies generated by `art/tools/emissive_colonies.py` and authored in the zone by
`art/tools/gen_road_zone.py`:

- **Substrate patches**: irregular dark moss/fungal mats with faint over-body emission and pores.
- **Organism families** (2 retro 128 px variants each, transparent albedo + aligned linear emissive map):
  hanging glow caps, shelf/bracket fungi, and bead/nodule clusters.
- **Ceiling distribution**: 140 deterministic ecological patches (down from 420) with broad
  sinusoidal density zones leaving bare stretches. Each patch has a substrate, one dominant colony,
  3-5 support clusters and 5-10 satellites on one flat ceiling sector. Hanging dominant/support
  clusters also get crossed vertical drop cards. Only a fraction (`hero_light_fraction: 0.06`,
  capped at 8) of dominant colonies get weak real point lights (0.20 intensity, 11 m radius); the
  rest are emissive-only, keeping the cavern dark.
- **Wall distribution** (`wall_colonies`): 84 selective patches along solid sector walls, biased by
  the same broad wet-zone variation; vertical substrate + organism cards positioned near floor
  height for close readability, with only 1-2 weak hero lights. Same species library, separate
  schema instance.
- **Tuning controls**: `--ceiling-density`, `--wall-density`, `--colony-emission`,
  `--hero-fraction`, `--hero-intensity`, `--hero-radius`, `--colony-seed` apply deterministic
  multipliers/overrides at startup. Zone defaults live in `ceiling_colonies` / `wall_colonies`.
- **Lighting/bloom**: albedo bodies respond to lantern, graze light (which now has an upward
  companion for ceilings), and hero point lights; emissive accents remain visible in darkness.
  Subtle bloom is enabled by default; `--bloom` keeps it on at startup and the dev gallery's F3 toggles it.
- `art/preview/clusters/colony_v3_*.png` records the sparse ceiling, wall and distant views.
