"""Collect F4 secondary solver measurements and write the review recipe."""
import json, sys, time, urllib.request
from pathlib import Path
url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/f4'); out.mkdir(parents=True, exist_ok=True)
def get(path): return json.load(urllib.request.urlopen(url + path))
def post(path, body):
    req = urllib.request.Request(url + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    return json.load(urllib.request.urlopen(req))
cat = get('catalog')
st = next(p['state'] for p in cat['presets'] if p['id'] == 'dark_elf_male')
st['name'] = 'F4 dark elf secondary dynamics validation'; st['preset'] = None
st['parts'] = {
    'swept_ponytail': {'version': 1, 'visible': True, 'tint': '#88442C', 'hue_shift': 0, 'saturation': 1, 'brightness': 1, 'wireframe': False, 'apply_body_mask': False, 'fit_profile': 'swept_ponytail.exposed.v2'},
    'belt_pouch': {'version': 1, 'visible': True, 'tint': '#97532F', 'hue_shift': 0, 'saturation': 1, 'brightness': 1, 'wireframe': False, 'apply_body_mask': True},
    'cc0_elegant_blouse': {'version': 1, 'visible': True, 'tint': '#B68D67', 'hue_shift': 0, 'saturation': 1, 'brightness': 1, 'wireframe': False, 'apply_body_mask': True, 'corrections': True},
}
cfg = {'enabled': True, 'stiffness': 0.72, 'damping': 5.0, 'gravity': 9.81, 'wind': [0.8, 0.0, 0.0], 'collisions': True, 'iterations': 6, 'substeps': 1, 'mass_kg': 0.25, 'collision_radius_m': 0.018, 'max_bend_rad': 1.35, 'chains': ['swept_ponytail', 'belt_pouch']}
st['dynamics'] = cfg
(out / 'secondary_recipe.json').write_text(json.dumps(st, indent=2) + '\n')
def sim(config, duration=1.5):
    return post('phase-f/simulate', {'state': st, 'clip_id': 'mixamo_walking', 'variant': 'in_place', 'duration_s': duration, 'fps': 30.0, 'dynamics_override': config})
a = sim(cfg); b = sim(cfg)
measure = {'config': cfg, 'diagnostics': a['diagnostics'], 'frame_count': len(a['frames']),
           'deterministic_exact': a['frames'] == b['frames'],
           'extension_joint_names': [j['name'] for j in a['frames'][0]['extension_joints']],
           'max_chain_motion_m': {cid: max(sum((x-y)**2 for x,y in zip(p,q))**.5 for p,q in zip(a['frames'][0]['chain_points'][cid], a['frames'][-1]['chain_points'][cid])) for cid in cfg['chains']},
           'max_mesh_motion_m': {cid: max(abs(x-y) for x,y in zip(a['frames'][0]['dynamic_part_positions'][cid], a['frames'][-1]['dynamic_part_positions'][cid])) for cid in cfg['chains']},
           'variants': {}}
for name, overrides in [('stiff', {'stiffness': 0.98}), ('soft', {'stiffness': 0.25}), ('damped', {'damping': 14.0}), ('gravity_off', {'gravity': 0.0}), ('no_collision', {'collisions': False}), ('no_wind', {'wind': [0,0,0]})]:
    c = dict(cfg); c.update(overrides); r = sim(c)
    end = r['frames'][-1]['chain_points']['swept_ponytail']; base = a['frames'][-1]['chain_points']['swept_ponytail']
    delta = max(sum((x-y)**2 for x,y in zip(p,q))**.5 for p,q in zip(end, base))
    measure['variants'][name] = {'diagnostics': r['diagnostics'], 'end_chain_delta_vs_default_m': delta}
(out / 'measurements.json').write_text(json.dumps(measure, indent=2) + '\n')
print('F4 measurements written; exact deterministic=', measure['deterministic_exact'], 'cost_ms=', round(a['diagnostics']['cost_ms'],1))
