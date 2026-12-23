"""Collect F5 cloth fixture measurements and write the review recipe."""
import json, sys, urllib.request
from pathlib import Path
url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/f5'); out.mkdir(parents=True, exist_ok=True)
def get(path): return json.load(urllib.request.urlopen(url + path))
def post(path, body):
    req = urllib.request.Request(url + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    return json.load(urllib.request.urlopen(req))
cat = get('catalog'); parts = get('parts')['parts']; info = {p['part_id']:p for p in parts}
st = next(p['state'] for p in cat['presets'] if p['id'] == 'dark_elf_male')
st['name'] = 'F5 dark elf cloak cloth fixture'; st['preset'] = None
st['parts'] = {}
for pid in ['short_swept','cc0_elegant_blouse','sword_proxy','shield_proxy','belt_pouch','wrist_bracer']:
    c = info[pid]['material']['default_tint']
    st['parts'][pid] = {'version':1,'visible':True,'tint':c,'hue_shift':0,'saturation':1,'brightness':1,'wireframe':False,'apply_body_mask':pid=='cc0_elegant_blouse'}
st['parts']['short_swept'].update(tint='#A96743',apply_body_mask=False,fit_profile='short_swept.exposed.v1')
st['parts']['cc0_elegant_blouse']['corrections'] = True
st['parts']['knee_cloak'] = {'version':1,'visible':True,'tint':'#C4D2DF','hue_shift':0,'saturation':1,'brightness':1,'wireframe':False,'apply_body_mask':False}
cfg = {'enabled':True,'profile':'wool','density_g_m2':260,'stretch_stiffness':0.92,'bend_stiffness':0.55,'damping':3.5,'gravity':9.81,'wind':[1.2,0,0],'wind_response':1.0,'friction':0.55,'thickness_m':0.006,'iterations':8,'substeps':2,'collisions':True}
st['cloth'] = cfg
(out / 'cloak_recipe.json').write_text(json.dumps(st, indent=2) + '\n')
def sim(config, duration=1.5):
    return post('phase-f/cloth', {'state':st,'clip_id':'mixamo_walking','variant':'in_place','duration_s':duration,'fps':30.0,'cloth_override':config})
a = sim(cfg); b = sim(cfg)
def max_delta(u, v): return max((x-y)**2 for x,y in zip(u,v))**.5
f0, fl = a['frames'][0], a['frames'][-1]
def bottom_centroid(frame, which='positions'):
    p = frame[which]
    rows = [p[(16*13+i)*3:(16*13+i)*3+3] for i in range(13)]
    return [sum(r[k] for r in rows)/13 for k in range(3)]
measure = {'config': cfg, 'diagnostics': a['diagnostics'], 'frame_count': len(a['frames']),
           'deterministic_exact': all(x['positions']==y['positions'] and x['normals']==y['normals'] for x,y in zip(a['frames'],b['frames'])),
           'profiles': get('phase-f/cloth/profiles'),
           'max_motion_first_last_m': max_delta(f0['positions'], fl['positions']),
           'max_dynamic_vs_static_final_m': max_delta(fl['positions'], fl['static_positions']),
           'hem_centroid_static_final_m': bottom_centroid(fl,'static_positions'),
           'hem_centroid_dynamic_final_m': bottom_centroid(fl,'positions'),
           'variants': {}}
for name, overrides in [('linen', {'profile':'linen','density_g_m2':180,'stretch_stiffness':0.88,'bend_stiffness':0.38,'damping':4.0,'friction':0.45,'thickness_m':0.004,'wind_response':0.9}),
                        ('silk', {'profile':'silk','density_g_m2':95,'stretch_stiffness':0.80,'bend_stiffness':0.22,'damping':5.0,'friction':0.30,'thickness_m':0.002,'wind_response':1.2}),
                        ('leather', {'profile':'leather','density_g_m2':620,'stretch_stiffness':0.97,'bend_stiffness':0.82,'damping':6.0,'friction':0.75,'thickness_m':0.008,'wind_response':0.55}),
                        ('no_wind', {'wind':[0,0,0]}), ('no_collision', {'collisions':False}), ('soft', {'stretch_stiffness':0.55,'bend_stiffness':0.25})]:
    c = dict(cfg); c.update(overrides); r = sim(c)
    measure['variants'][name] = {'diagnostics': r['diagnostics'], 'end_delta_vs_default_m': max_delta(r['frames'][-1]['positions'], fl['positions'])}
(out / 'measurements.json').write_text(json.dumps(measure, indent=2) + '\n')
print('F5 measurements written; exact=',measure['deterministic_exact'],'stretch=',round(a['diagnostics']['max_stretch_ratio'],3),'collisions=',a['diagnostics']['collision_events'],'cost_ms=',round(a['diagnostics']['cost_ms'],1))
