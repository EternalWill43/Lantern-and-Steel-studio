"""Matched Studio captures; the same posed body landmarks fix every camera."""
import json
from pathlib import Path
from shutil import copyfile
from PIL import Image, ImageDraw, ImageFont
from clearance import report

root = Path('art/lab/character-studio/out')
out = Path('art/preview/character-studio/f2b')
original = root/'clearance/after'
current = root/'f2b/after'
assert (original/'cameras.json').read_bytes() == (current/'cameras.json').read_bytes()
for path in current.glob('*.json'):
    if path.stem not in ('draws','kit'):
        copyfile(path,out/path.name)
font = ImageFont.truetype('DejaVuSans.ttf', 17)


def sheet(case, views, size):
    modes = ['ponytail v2', 'flow', 'clay', 'solid', 'textured']
    image = Image.new('RGB',(size*len(modes), (size+28)*len(views)), '#17202b')
    for j,view in enumerate(views):
        for i,mode in enumerate(modes):
            x,y=i*size,j*(size+28)
            name = case+'-'+view
            source = original/(name+'.png') if i==0 else current/(name+'-'+mode+'.png')
            ImageDraw.Draw(image).text((x+6,y+3),view+' / '+mode,fill='#9ae6da',font=font)
            with Image.open(source) as src:
                image.paste(src.resize((size,size), Image.Resampling.LANCZOS),(x,y+28))
    image.save(out/(case+'.jpg'),quality=94,subsampling=0)


for case in ['human_female','human_male','dark_elf_female','dark_elf_male','opposed',
             'wing-min','double-point','diamond','wide-head','tall-head']:
    sheet(case,['front','three','left','right','rear','crown','left-ear','right-ear'],420)
for case in ['turn','walk25','walk75','gaze']:
    sheet(case,['front' if case=='turn' else 'three','left','right'],360)

rows = json.loads((root/'f2b/sweep.json').read_text())
assert len(rows)==372
regions = {}
for name in ['left_ear','right_ear',*rows[0]['fit']['scalp']]:
    group = [r['fit']['ears'][int(name=='right_ear')] if name.endswith('_ear')
             else r['fit']['scalp'][name] for r in rows]
    regions[name] = {k: sum(g[k] for g in group) for k in (
        'samples','crossings','penetrations','intentional','ambiguous','uncertain_pairs','gaps')}
    regions[name].update(min_mm=min(g['min_mm'] for g in group),max_mm=max(g['max_mm'] for g in group),
                         worst_excess_mm=max(g['max_gap_excess_mm'] for g in group))
summary = dict(cases=len(rows),regions=regions,flipped=sum(r['flipped'] for r in rows),
               render_vertices=rows[0]['render_vertices'],min_area_mm2=min(r['min_area_mm2'] for r in rows),
               worst_median_p95_max_stretch=[max(r['stretch'][i] for r in rows) for i in range(3)],
               max_stretch={name:max(r['max_by_surface'][i] for r in rows)
                            for i,name in enumerate(['return','strip','outer','locks'])},
               flags=[r['case'] for r in rows if any(g['gaps'] for g in r['fit']['scalp'].values())],
               columns=['count','min_mm','median_mm','p90_mm','p95_mm','max_mm'], adjacency=report(rows))
(out/'measurements.json').write_text(json.dumps(summary,indent=1)+'\n')

kit = root/'f2b/kit'
if (kit/'render.json').exists() and (root/'f2b/pony/render.json').exists():
    copyfile(kit/'review.json',out/'review.json')
    render = {key: json.loads((root/'f2b'/name/'render.json').read_text())
              for key,name in [('short_swept','kit'),('swept_ponytail','pony')]}
    (out/'render.json').write_text(json.dumps(render,indent=2)+'\n')
    canvas = Image.new('RGB',(4*420,700),'#17202b')
    draw = ImageDraw.Draw(canvas)
    for i,phase in enumerate(['windup','contact','strike','shield']):
        draw.text((i*420+8,4),phase,fill='white',font=font)
        for j,suffix in enumerate(['','-head']):
            with Image.open(kit/(phase+suffix+'.png')) as src:
                image = src.resize((420,420),Image.Resampling.LANCZOS)
                if j==0:
                    image = image.crop((0,45,420,300))
                canvas.paste(image,(i*420,25+j*255))
    canvas.save(out/'upper-body.jpg',quality=94,subsampling=0)
