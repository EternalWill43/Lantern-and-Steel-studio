"""Aggregate matching anatomical samples; leave the original F2A renders intact."""
from pathlib import Path
import json
import statistics
import shutil
import f2a_sheets as sheets

root = Path('art/lab/character-studio/out/clearance')
out = Path('art/preview/character-studio/clearance')
out.mkdir(exist_ok=True, parents=True)
sheets.root, sheets.out = root, out


def distribution(values):
    values = sorted(values)
    q = statistics.quantiles(values, n=100, method='inclusive') if len(values)>1 else values*99
    return [len(values), *[round(v, 3) for v in (values[0], q[49], q[89], q[94], values[-1])]]


def regional(rows):
    result = {}
    for i, side in enumerate(['left','right']):
        groups = {'ear_patch_min': [r['fit']['ears'][i]['min_mm'] for r in rows]}
        for r in rows:
            for k, values in r['fit']['adjacency_mm'][i].items():
                groups.setdefault(k, []).extend(values)
        result[side] = {k: distribution(v) for k,v in groups.items()}
    return result


def report(rows):
    cases = {'all': rows}
    for r in rows:
        name = r['case'].split('/')[1:]
        if name == ['default'] or any(k in r['case'] for k in (
            'opposed=', 'head-diamond=1', 'pointed-triangle:right=-1', 'ear-wing-decr-incr:right=-1')):
            cases[r['case']] = [r]
    return {k: regional(v) for k,v in cases.items()}


if __name__ == '__main__':
    before, after = [json.loads((root / f'{p}.json').read_text()) for p in ('before','after')]
    assert [r['case'] for r in before] == [r['case'] for r in after]
    (out / 'regions.json').write_text(json.dumps(dict(
        columns=['count','min_mm','median_mm','p90_mm','p95_mm','max_mm'],
        before=report(before), after=report(after)), indent=1)+'\n')
    sheets.summarize(after)
    assert (root / 'before/cameras.json').read_bytes() == (root / 'after/cameras.json').read_bytes()
    for f in (root / 'after').glob('*.json'):
        shutil.copyfile(f, out / f.name)
    for label, cases in [('presets', ['human_female','human_male','dark_elf_female','dark_elf_male']),
                         ('limits', ['opposed','double-point','diamond','wing-min'])]:
        sheets.sheet(label, cases, ['left-ear','right-ear'], 520, '', ('v1','v2'))
        sheets.sheet(label, cases, ['left','right','rear'], 340, '-clay', ('v1','v2'))
    sheets.sheet('motion', ['turn','walk25','walk75','gaze'], ['three','left','right'], 320, '', ('v1','v2'))
