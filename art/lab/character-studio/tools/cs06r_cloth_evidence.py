"""Collect CS-06R cloth/secondary solver measurements and browser evidence."""
import json, math, sys, urllib.request
from pathlib import Path
url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/cs06r'); out.mkdir(parents=True, exist_ok=True)
raw = Path('art/lab/character-studio/out/cs06r/cloth_review')
def get(path): return json.load(urllib.request.urlopen(url + path))
def post(path, body):
    req = urllib.request.Request(url + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    return json.load(urllib.request.urlopen(req))
st = json.loads((out / 'dark_elf_corrected.json').read_text())
cfg = st['cloth']
clip = get('animations/mixamo_walking')
def max_delta(a, b): return max((x - y) ** 2 for x, y in zip(a, b)) ** 0.5 if a and b else 0.0
def cloth_req(body): return post('phase-f/cloth', body)
# static settle on rest bind
a = cloth_req({'state': st, 'pose_mode': 'static', 'duration_s': 0.9, 'fps': 30, 'cloth_override': cfg})
b = cloth_req({'state': st, 'pose_mode': 'static', 'duration_s': 0.9, 'fps': 30, 'cloth_override': cfg})
f0, fl = a['frames'][0], a['frames'][-1]
settled_max = max_delta(f0['positions'], fl['positions'])
dyn_static = max_delta(fl['positions'], fl['static_positions'])
# looped Walking clip with 2 pre-roll cycles
c = cloth_req({'state': st, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': 0.9667, 'fps': 30, 'preroll_cycles': 2, 'cloth_override': cfg})
d = cloth_req({'state': st, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': 0.9667, 'fps': 30, 'preroll_cycles': 2, 'cloth_override': cfg})
def frame_motion(frames):
    return max(max_delta(x['positions'], y['positions']) for x, y in zip(frames, frames[1:]))
clip_static = max(max((abs(x-y) for x,y in zip(f['positions'], f['static_positions'])), default=0.0) for f in c['frames'])
# variants
variants = {}
for name, overrides in [
    ('no_wind', {'wind': [0, 0, 0]}),
    ('strong_wind', {'wind': [4.0, 0, 0]}),
    ('zero_gravity', {'gravity': 0.0}),
    ('linen', {'profile': 'linen', 'density_g_m2': 180, 'stretch_stiffness': .88, 'bend_stiffness': .38, 'damping': 4.0, 'friction': .45, 'thickness_m': .004, 'wind_response': .9}),
    ('silk', {'profile': 'silk', 'density_g_m2': 95, 'stretch_stiffness': .80, 'bend_stiffness': .22, 'damping': 5.0, 'friction': .30, 'thickness_m': .002, 'wind_response': 1.2}),
    ('leather', {'profile': 'leather', 'density_g_m2': 620, 'stretch_stiffness': .97, 'bend_stiffness': .82, 'damping': 6.0, 'friction': .75, 'thickness_m': .008, 'wind_response': .55}),
]:
    vc = dict(cfg); vc.update(overrides)
    v = cloth_req({'state': st, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': 0.9667, 'fps': 30, 'preroll_cycles': 2, 'cloth_override': vc})
    variants[name] = {
        'diagnostics': v['diagnostics'],
        'max_end_delta_vs_default_m': max_delta(v['frames'][-1]['positions'], c['frames'][-1]['positions']),
        'max_frame_motion_m': frame_motion(v['frames']),
    }
# static posed checks: crouch, side bend + arm raise, twisted torso
def quat_axis(axis, deg):
    a = math.radians(deg) / 2; q = [0.0, 0.0, 0.0, math.cos(a)]; q[axis] = math.sin(a); return q
poses = {
    'rest': {'rig_id': 'las_mixamo_female_v1', 'pose': {}},
    'crouch': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:LeftUpLeg': {'rotation': quat_axis(0, 72)}, 'mixamorig:RightUpLeg': {'rotation': quat_axis(0, 72)},
        'mixamorig:LeftLeg': {'rotation': quat_axis(0, -105)}, 'mixamorig:RightLeg': {'rotation': quat_axis(0, -105)},
        'mixamorig:Hips': {'translation': [0, -0.30, 0]}}},
    'turn_twist': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:Spine1': {'rotation': quat_axis(1, 28)}, 'mixamorig:Spine2': {'rotation': quat_axis(1, 24)},
        'mixamorig:Neck': {'rotation': quat_axis(1, -18)}, 'mixamorig:LeftArm': {'rotation': quat_axis(2, -38)}}},
}
posed = {}
for name, rig in poses.items():
    ps = json.loads(json.dumps(st)); ps['rig'] = rig
    r = cloth_req({'state': ps, 'pose_mode': 'static', 'duration_s': 0.9, 'fps': 30, 'cloth_override': cfg})
    posed[name] = {'diagnostics': r['diagnostics'], 'frames': len(r['frames'])}
# secondary measurements (F4 recipe: ponytail + pouch; corrected recipe pouch only)
sec_recipe = json.loads(Path('art/preview/character-studio/f4/secondary_recipe.json').read_text())
asx = post('phase-f/simulate', {'state': sec_recipe, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': 0.9667, 'fps': 30, 'dynamics_override': sec_recipe['dynamics']})
bsx = post('phase-f/simulate', {'state': sec_recipe, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': 0.9667, 'fps': 30, 'dynamics_override': sec_recipe['dynamics']})
def chain_motion(frames, key):
    pts = [f['chain_points'][key] for f in frames]
    best = 0.0
    for seq in pts:
        for a3, b3 in zip(seq[0], pts[0][0]):
            pass
    for seq in pts:
        for a3, b3 in zip(seq, pts[0]):
            d = sum((x - y) ** 2 for x, y in zip(a3, b3)) ** 0.5
            best = max(best, d)
    return best
sec = {
    'diagnostics': asx['diagnostics'], 'frames': len(asx['frames']),
    'deterministic_exact': asx['frames'] == bsx['frames'],
    'max_ponytail_motion_m': chain_motion(asx['frames'], 'swept_ponytail'),
    'max_pouch_motion_m': chain_motion(asx['frames'], 'belt_pouch'),
    'extension_joint_count': asx['diagnostics']['extension_joint_count'],
}
browser = json.loads((raw / 'verification.json').read_text()) if (raw / 'verification.json').is_file() else None
measure = {
    'recipe': 'art/preview/character-studio/cs06r/dark_elf_corrected.json',
    'topology': {'particles': 221, 'triangles': 384, 'pinned': 15, 'columns': 13, 'rows': 17},
    'static_settle': {
        'frame_count': len(a['frames']), 'deterministic_exact': a['frames'] == b['frames'],
        'diagnostics': a['diagnostics'],
        'max_settle_motion_m': settled_max,
        'max_dynamic_vs_static_m': dyn_static,
        'hem_centroid_static_m': [sum(fl['static_positions'][(16*13+i)*3+k] for i in range(13))/13 for k in range(3)],
        'hem_centroid_dynamic_m': [sum(fl['positions'][(16*13+i)*3+k] for i in range(13))/13 for k in range(3)],
    },
    'walking_clip_looped': {
        'frame_count': len(c['frames']), 'deterministic_exact': c['frames'] == d['frames'],
        'diagnostics': c['diagnostics'],
        'max_frame_motion_m': frame_motion(c['frames']),
        'max_dynamic_vs_static_at_same_time_m': clip_static,
        'frame_visible_body_penetration': [{'time_s': f['time_s'], 'samples': f['visible_body_penetration_samples'], 'max_m': f['max_visible_body_penetration_m']} for f in c['frames'] if f['visible_body_penetration_samples'] > 0],
    },
    'variants': variants,
    'posed_static_settle': posed,
    'secondary_f4': sec,
    'browser_workflow': browser,
}
(out / 'cloth_measurements.json').write_text(json.dumps(measure, indent=2) + '\n')
if browser:
    (out / 'cloth_browser_verification.json').write_text(json.dumps(browser, indent=2) + '\n')
print('CS06R_CLOTH_EVIDENCE_OK',
      'static_ms', round(a['diagnostics']['cost_ms'], 1),
      'clip_ms', round(c['diagnostics']['cost_ms'], 1),
      'static_visible', a['diagnostics']['frames_with_visible_penetration'],
      'clip_visible', c['diagnostics']['frames_with_visible_penetration'],
      'clip_max_vis_mm', round(c['diagnostics']['max_visible_body_penetration_m'] * 1000, 2),
      'clip_vs_static_m', round(clip_static, 4))
