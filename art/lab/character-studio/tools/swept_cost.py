"""Local release server. Measure part evaluation separately from presentation."""
import json, statistics, sys, urllib.request
from pathlib import Path

url = sys.argv[1]
out = Path('art/preview/character-studio/f2b')
cases = json.load(urllib.request.urlopen(url + '/api/catalog'))['presets']
stats = {}
for part in ['swept_ponytail','short_swept']:
    times = {'changed': [], 'repeat': []}
    for i in range(24):
        st = cases[i % 4]['state'].copy()
        st['parts'] = {part: dict(version=1, visible=True, tint='#A96743')}
        for group in times:
            req = urllib.request.Request(url+'/api/evaluate', json.dumps(
                dict(revision=i, state=st)).encode(), {'Content-Type': 'application/json'})
            ev = json.load(urllib.request.urlopen(req))
            mesh = next(p for p in ev['modular_parts'] if p['id'] == part)
            if i >= 4:
                times[group].append(mesh['skin_ms'])
    stats[part] = {k: dict(samples_ms=v, median_ms=statistics.median(v),
                           p95_ms=sorted(v)[18]) for k,v in times.items()}
    print(part, [(k,d['median_ms'],d['p95_ms']) for k,d in stats[part].items()])
(out/'cost.json').write_text(json.dumps(stats,indent=2)+'\n')
