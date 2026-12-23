"""Compose CS-06R geometry matched comparison sheets from local captures."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
raw = Path('art/lab/character-studio/out/cs06r/geometry_review/offscreen')
ui = Path('art/lab/character-studio/out/cs06r/geometry_review')
out = Path('art/preview/character-studio/cs06r'); out.mkdir(parents=True, exist_ok=True)
font = ImageFont.truetype('DejaVuSans.ttf', 17)

def tile(path, size):
    im = Image.open(path).convert('RGB')
    return im.resize((size, size), Image.Resampling.LANCZOS)

def sheet(name, rows, cols, size=360, ui_mode=False):
    im = Image.new('RGB', (size * len(cols), (size + 28) * len(rows)), '#17202b')
    d = ImageDraw.Draw(im)
    for ci, label in enumerate(cols):
        d.text((ci * size + 7, 5), label, fill='#9ae6da', font=font)
    for ri, (row_label, files) in enumerate(rows):
        y = ri * (size + 28) + 28
        d.text((6, y + 6), row_label, fill='#ffffff', font=font)
        for ci, f in enumerate(files):
            if f and Path(f).is_file():
                im.paste(tile(f, size), (ci * size, y))
            else:
                d.text((ci * size + 10, y + 10), f'missing {Path(f).name if f else ""}', fill='#ff7a7a', font=font)
    im.save(out / name, quality=92, subsampling=0)
    print('wrote', name, im.size)

def f(tag, view, mode='clay'):
    return raw / f'{tag}-{view}-{mode}.png'

# Matched canonical vs QEM candidate vs rejected clustering.
sheet('geometry_canonical_vs_qem.jpg', [
    ('canonical', [f('neutral-canonical', 'front', 'textured'), f('neutral-canonical', 'threeq', 'textured'), f('neutral-canonical', 'front'), f('neutral-canonical', 'threeq')]),
    ('QEM 7500', [f('neutral-qem7500', 'front', 'textured'), f('neutral-qem7500', 'threeq', 'textured'), f('neutral-qem7500', 'front'), f('neutral-qem7500', 'threeq')]),
    ('QEM 5000', [f('neutral-qem5000', 'front', 'textured'), f('neutral-qem5000', 'threeq', 'textured'), f('neutral-qem5000', 'front'), f('neutral-qem5000', 'threeq')]),
    ('clustering 5000 rejected', [f('neutral-clustering5000', 'front', 'textured'), f('neutral-clustering5000', 'threeq', 'textured'), f('neutral-clustering5000', 'front'), f('neutral-clustering5000', 'threeq')]),
], ['front textured', '3/4 textured', 'front clay', '3/4 clay'], 380)

sheet('geometry_detail_views.jpg', [
    ('canonical', [f('neutral-canonical', 'face'), f('neutral-canonical', 'ear'), f('neutral-canonical', 'hands'), f('neutral-canonical', 'garment', 'textured'), f('neutral-canonical', 'knee')]),
    ('QEM 7500', [f('neutral-qem7500', 'face'), f('neutral-qem7500', 'ear'), f('neutral-qem7500', 'hands'), f('neutral-qem7500', 'garment', 'textured'), f('neutral-qem7500', 'knee')]),
    ('QEM 5000', [f('neutral-qem5000', 'face'), f('neutral-qem5000', 'ear'), f('neutral-qem5000', 'hands'), f('neutral-qem5000', 'garment', 'textured'), f('neutral-qem5000', 'knee')]),
    ('clustering 5000 rejected', [f('neutral-clustering5000', 'face'), f('neutral-clustering5000', 'ear'), f('neutral-clustering5000', 'hands'), f('neutral-clustering5000', 'garment', 'textured'), f('neutral-clustering5000', 'knee')]),
], ['face clay', 'ear/temple clay', 'sword hand clay', 'garment textured', 'knee/cloak clay'], 340)

sheet('geometry_clustering_vs_qem.jpg', [
    ('QEM 7500', [f('neutral-qem7500', 'front', 'textured'), f('neutral-qem7500', 'face'), f('neutral-qem7500', 'ear'), f('neutral-qem7500', 'hands')]),
    ('QEM 5000', [f('neutral-qem5000', 'front', 'textured'), f('neutral-qem5000', 'face'), f('neutral-qem5000', 'ear'), f('neutral-qem5000', 'hands')]),
    ('clustering 5000 rejected', [f('neutral-clustering5000', 'front', 'textured'), f('neutral-clustering5000', 'face'), f('neutral-clustering5000', 'ear'), f('neutral-clustering5000', 'hands')]),
], ['front textured', 'face clay', 'ear/temple clay', 'sword hand clay'], 380)

for mode, fname in [('clay', 'geometry_poses_clay.jpg'), ('textured', 'geometry_poses_textured.jpg')]:
    rows = []
    for pose, label in [('grip_hold', 'grip/shield hold'), ('walking', 'walking'), ('shield_raised', 'shield raised')]:
        rows.append((label, [f(f'{pose}-canonical', 'threeq', mode), f(f'{pose}-qem7500', 'threeq', mode), f(f'{pose}-qem5000', 'threeq', mode)]))
    sheet(fname, rows, ['canonical', 'QEM 7500', 'QEM 5000'], 400)

sheet('geometry_tier_comparison.jpg', [
    ('canonical', [f('neutral-canonical', 'front'), f('neutral-canonical', 'face'), f('neutral-canonical', 'hands'), f('neutral-canonical', 'threeq', 'textured')]),
    ('QEM 7500', [f('neutral-qem7500', 'front'), f('neutral-qem7500', 'face'), f('neutral-qem7500', 'hands'), f('neutral-qem7500', 'threeq', 'textured')]),
    ('QEM 5000', [f('neutral-qem5000', 'front'), f('neutral-qem5000', 'face'), f('neutral-qem5000', 'hands'), f('neutral-qem5000', 'threeq', 'textured')]),
    ('QEM 2500 mid-distance', [f('neutral-qem2500', 'front'), f('neutral-qem2500', 'face'), f('neutral-qem2500', 'hands'), f('neutral-qem2500', 'threeq', 'textured')]),
    ('QEM 1000 distant experimental', [f('neutral-qem1000', 'front'), f('neutral-qem1000', 'face'), f('neutral-qem1000', 'hands'), f('neutral-qem1000', 'threeq', 'textured')]),
], ['front clay', 'face clay', 'sword hand clay', '3/4 textured'], 350)

# Actual browser UI captures (screenshots taken by cs06r_geometry_review.js).
ui_rows = []
ui_defs = [
    ('canonical (A)', 'ui-canonical-viewport.png'),
    ('reduced QEM 5000 (B)', 'ui-reduced-qem5000-viewport.png'),
    ('wireframe QEM 5000', 'ui-reduced-wireframe-viewport.png'),
    ('A/B toggle -> canonical (A)', 'ui-ab-canonical-viewport.png'),
    ('reduced clustering 5000 (rejected)', 'ui-reduced-clustering5000-viewport.png'),
    ('reduced QEM 7500 (quality candidate)', 'ui-reduced-qem7500-viewport.png'),
]
if all((ui / p).is_file() for _, p in ui_defs):
    sheet('geometry_editor_workflow.jpg', [(label, [ui / p]) for label, p in ui_defs], ['viewport'], 480, ui_mode=True)
    panel_files = [ui / 'ui-panel-qem5000.png', ui / 'ui-panel-qem7500.png']
    if all(p.is_file() for p in panel_files):
        h = 980; w = 390
        im = Image.new('RGB', (w * len(panel_files), h), '#17202b')
        for i, p in enumerate(panel_files):
            src = Image.open(p).convert('RGB')
            scale = min(w / src.width, h / src.height)
            resized = src.resize((int(src.width * scale), int(src.height * scale)), Image.Resampling.LANCZOS)
            im.paste(resized, (i * w, 0))
        im.save(out / 'geometry_editor_panels.jpg', quality=92, subsampling=0)
        print('wrote geometry_editor_panels.jpg')
