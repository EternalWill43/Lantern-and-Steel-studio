"""Collect F3 posed diagnostics and compose matched review sheets. Requires release server."""
import json, math, sys, urllib.request
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/f3')
raw = Path('art/lab/character-studio/out/f3/review')

def post(path, state):
    req = urllib.request.Request(url + path, json.dumps({'state': state, 'revision': 1}).encode(), {'Content-Type': 'application/json'})
    return json.load(urllib.request.urlopen(req))

def quat(axis, deg):
    a = math.radians(deg); h = math.sin(a / 2); c = math.cos(a / 2)
    return [h if axis == 0 else 0, h if axis == 1 else 0, h if axis == 2 else 0, c]

recipes = {k: json.loads((out / (k + '.json')).read_text()) for k in ['before', 'after', 'hand_shield']}
anim = json.load(urllib.request.urlopen(url + 'animations/mixamo_walking'))
poses = {
    'rest': {'rig_id': 'las_mixamo_female_v1', 'pose': {}},
    **{f'walk_{i}': {'rig_id': 'las_mixamo_female_v1', 'pose': anim['frames'][i]['pose']} for i in [0, 7, 15, 22, 29]},
    'guard': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:LeftArm': {'rotation': quat(0, -50)},
        'mixamorig:LeftForeArm': {'rotation': quat(2, -70)},
        'mixamorig:LeftShoulder': {'rotation': quat(1, -20)}}},
    'attack': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:RightArm': {'rotation': quat(2, 65)},
        'mixamorig:RightForeArm': {'rotation': quat(0, -45)},
        'mixamorig:Spine1': {'rotation': quat(1, -25)}}},
    'crouch': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:LeftUpLeg': {'rotation': quat(0, 72)}, 'mixamorig:RightUpLeg': {'rotation': quat(0, 72)},
        'mixamorig:LeftLeg': {'rotation': quat(0, -105)}, 'mixamorig:RightLeg': {'rotation': quat(0, -105)},
        'mixamorig:Hips': {'translation': [0, -0.30, 0]}}},
}
result = {'workloads': list(poses), 'states': {}}
for label in ['before', 'after']:
    cases = {}
    for pname, rig in poses.items():
        st = json.loads(json.dumps(recipes[label])); st['rig'] = rig
        d = post('phase-f/diagnose', st)
        body = {c['part_id']: c for c in d['body_part_contacts']}
        parts = {p['part_id']: p for p in d['parts']}
        bl, pou = body.get('cc0_elegant_blouse'), body.get('belt_pouch')
        bp = parts['cc0_elegant_blouse']
        cases[pname] = {
            'blouse_penetration_samples': bl['penetration_samples'] if bl else 0,
            'blouse_sample_count': bl['sample_count'] if bl else 0,
            'blouse_max_depth_mm': round(bl['max_depth_m'] * 1000, 3) if bl else 0,
            'blouse_ambiguous': bl['ambiguous'] if bl else 0,
            'blouse_degenerate': bp['degenerate_triangles'],
            'blouse_compression': bp['severe_compression_triangles'],
            'blouse_local_flips': bp['local_flipped_triangles'],
            'blouse_boundary_edges': bp['boundary_edges'],
            'pouch_body_penetration_samples': pou['penetration_samples'] if pou else 0,
            'pouch_max_depth_mm': round(pou['max_depth_m'] * 1000, 3) if pou else 0,
            'pair_intersections': {f"{p['a']} x {p['b']}": p['intersecting_pairs'] for p in d['part_pair_intersections']},
            'equipment': {e['part_id']: {k: e.get(k) for k in ['attachment_mode', 'within_handle_zone', 'fingertip_handle_distance_max_m', 'arm_anchor_distance_m']} for e in d['equipment']},
        }
    result['states'][label] = cases
st = json.loads(json.dumps(recipes['hand_shield'])); st['rig'] = {'rig_id': 'las_mixamo_female_v1', 'pose': {}}
d = post('phase-f/diagnose', st)
result['hand_gripped_shield_rest'] = {e['part_id']: e for e in d['equipment'] if e['part_id'] == 'shield_proxy'}
ev = post('evaluate', st)
bl = next(p for p in ev['modular_parts'] if p['id'] == 'cc0_elegant_blouse')
result['after_rest_evaluation'] = {'evaluation_ms': ev['evaluation_ms'], 'blouse_correction': bl.get('correction'), 'grip_pose': ev.get('grip_pose')}
(out / 'diagnostics.json').write_text(json.dumps(result, indent=2) + '\n')

if raw.is_dir() and any(raw.glob('after-grip.png')):
    font = ImageFont.truetype('DejaVuSans.ttf', 20)
    def sheet(name, rows, views, size=400):
        labels = ['before'] + rows
        im = Image.new('RGB', (len(views) * size + size, (len(rows) + 1) * size + 30), '#17202b')
        d = ImageDraw.Draw(im)
        for x, v in enumerate(views):
            d.text(((x + 1) * size + 7, 5), v, fill='#9ae6da', font=font)
            for y, label in enumerate(labels):
                im.paste(Image.open(raw / f'{label}-{v}.png').resize((size, size), Image.Resampling.LANCZOS), ((x + 1) * size, y * size + 30))
        for y, label in enumerate(labels):
            d.text((7, y * size + 35), label, fill='white', font=font)
        im.save(out / (name + '.jpg'), quality=94, subsampling=0)
    sheet('after_before_after', ['after'], ['front', 'three', 'side', 'rear'])
    sheet('hand_shield', ['hand_shield'], ['front', 'three', 'side', 'rear'])
    im = Image.new('RGB', (6 * 460, 460 + 30), '#17202b'); d = ImageDraw.Draw(im)
    for i, v in enumerate(['grip', 'shield', 'pouch']):
        for j, label in enumerate(['before', 'after']):
            d.text(((i * 2 + j) * 460 + 6, 4), f'{v} / {label}', fill='#9ae6da', font=font)
            im.paste(Image.open(raw / f'{label}-{v}.png').resize((460, 460), Image.Resampling.LANCZOS), ((i * 2 + j) * 460, 30))
    im.save(out / 'before_after_closeups.jpg', quality=94, subsampling=0)
print('F3 diagnostics written; rest blouse samples', result['states']['after']['rest']['blouse_penetration_samples'])
