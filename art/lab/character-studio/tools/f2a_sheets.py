"""Make matched F2/F2A sheets and summarize the Rust anatomical sweep."""
import json
from pathlib import Path
from shutil import copyfile
from PIL import Image, ImageDraw, ImageFont

root = Path('art/lab/character-studio/out/f2a')
out = Path('art/preview/character-studio/f2a')
out.mkdir(exist_ok=True, parents=True)
font = ImageFont.truetype('DejaVuSans.ttf', 18)


def sheet(name, rows, views, width, clay, labels=('F2', 'F2A')):
    height = width + 30
    canvas = Image.new('RGB', (width * len(views) * 2, height * len(rows)), '#17202b')
    draw = ImageDraw.Draw(canvas)
    for y, row in enumerate(rows):
        for x, view in enumerate(views):
            if row == 'turn' and view == 'three':
                view = 'front'
            for n, phase in enumerate(('before', 'after')):
                column = width * (x * 2 + n)
                label = f'{row} / {view} / {labels[n]}'
                draw.text((column + 7, height * y + 4), label, fill='#8de5cb' if n else 'white', font=font)
                file = root / phase / f'{row}-{view}{clay}.png'
                with Image.open(file) as img:
                    canvas.paste(img.resize((width, width), Image.Resampling.LANCZOS), (column, height * y + 30))
    canvas.save(out / f'{name}{clay}.jpg', quality=93, subsampling=0)


def summarize(rows):
    def stats(group):
        return {
            'min_mm': min(r['min_mm'] for r in group),
            'max_mm': max(r['max_mm'] for r in group),
            'worst_gap_excess_mm': max(r['max_gap_excess_mm'] for r in group),
            'worst_depth_mm': max(r['depth_mm'] for r in group),
            **{k: sum(r[k] for r in group) for k in (
                'samples', 'penetrations', 'intentional', 'crossings', 'uncertain_pairs', 'ambiguous', 'gaps')},
        }
    summary = {'cases': len(rows)}
    for key in ('max_edge_mm', 'max_turn_deg', 'min_area_mm2', 'root_depth_mm', 'tie_to_outer_vertex_mm', 'flipped_outer'):
        summary[key] = [op(r[key] for r in rows) for op in (min, max)]
    for side, name in enumerate(('left_ear', 'right_ear')):
        summary[name] = stats([r['fit']['ears'][side] for r in rows])
    for name in rows[0]['fit']['scalp']:
        summary[name] = stats([r['fit']['scalp'][name] for r in rows])
    summary['flagged'] = [r['case'] for r in rows if any(
        v['gaps'] or v['penetrations'] or v['ambiguous'] or v['crossings'] or v['uncertain_pairs']
        for v in [*r['fit']['ears'], *r['fit']['scalp'].values()])]
    summary['ear_min_mm_by_case'] = {
        r['case']: [round(e['min_mm'], 4) for e in r['fit']['ears']] for r in rows}
    (out / 'measurements.json').write_text(json.dumps(summary, indent=2) + '\n')


if __name__ == '__main__':
    assert (root / 'before/cameras.json').read_bytes() == (root / 'after/cameras.json').read_bytes()
    limits = ['wing-min', 'double-point', 'diamond']
    for label in ['opposed', *limits]:
        copyfile(root / f'after/{label}.json', out / f'{label}.json')
    copyfile(root / 'after/cameras.json', out / 'cameras.json')
    for suffix in ('', '-clay'):
        for label, bodies in [('presets', ['human_female', 'human_male', 'dark_elf_female', 'dark_elf_male']),
                              ('morphs', ['opposed', 'tall-head', 'wide-head']), ('limits', limits)]:
            sheet(label, bodies, ['front', 'left', 'right'], 360, suffix)
            sheet(label + '-back', bodies, ['rear', 'three', 'crown'], 360, suffix)
            sheet(label + '-ears', bodies, ['left-ear', 'right-ear'], 520, suffix)
        sheet('motion', ['turn', 'walk25', 'walk75', 'gaze'], ['three', 'left', 'right'], 360, suffix)
    summarize(json.loads((root / 'sweep.json').read_text()))
