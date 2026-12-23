"""Collect F6A/F6B/F6C complete-character export and reduction evidence."""
import hashlib, json, sys, urllib.request
from pathlib import Path
url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/f6'); out.mkdir(parents=True, exist_ok=True)
work = Path('art/lab/character-studio/out/f6'); work.mkdir(parents=True, exist_ok=True)
def get(p): return json.load(urllib.request.urlopen(url + p))
def post(p, body, raw=False):
    req = urllib.request.Request(url + p, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    with urllib.request.urlopen(req) as r:
        data = r.read(); return (dict(r.headers), data) if raw else json.loads(data)
cat = get('catalog'); info = {p['part_id']: p for p in get('parts')['parts']}
st = next(p['state'] for p in cat['presets'] if p['id'] == 'dark_elf_male')
st['name'] = 'F6C complete dark elf engineering proof'; st['preset'] = None
st['parts'] = {}
for pid in ['short_swept','cc0_elegant_blouse','sword_proxy','shield_proxy','belt_pouch','wrist_bracer','knee_cloak']:
    tint = {'short_swept':'#A96743','cc0_elegant_blouse':'#B68D67','sword_proxy':'#ADC2DA','shield_proxy':'#677E98','belt_pouch':'#97532F','wrist_bracer':'#C59354','knee_cloak':'#C4D2DF'}[pid]
    base = {'version':1,'visible':True,'tint':tint,'hue_shift':0,'saturation':1,'brightness':1,'wireframe':False,'apply_body_mask':pid in ('cc0_elegant_blouse',)}
    if pid == 'short_swept': base['fit_profile']='short_swept.exposed.v1'
    if pid == 'cc0_elegant_blouse': base['corrections']=True
    if pid == 'sword_proxy': base.update(finger_closure=1.0, attachment_mode='hand_gripped')
    if pid == 'shield_proxy': base['attachment_mode']='forearm_strapped'
    st['parts'][pid] = base
st['dynamics'] = {'enabled': True, 'stiffness': 0.72, 'damping': 5.0, 'gravity': 9.81, 'wind': [0.8,0,0], 'collisions': True, 'iterations': 6, 'substeps': 1, 'mass_kg': 0.25, 'collision_radius_m': 0.018, 'max_bend_rad': 1.35, 'chains': ['swept_ponytail','belt_pouch']}
st['cloth'] = {'enabled': True, 'profile': 'wool', 'density_g_m2': 260.0, 'stretch_stiffness': 0.92, 'bend_stiffness': 0.55, 'damping': 3.5, 'gravity': 9.81, 'wind': [1.2,0,0], 'wind_response': 1.0, 'friction': 0.55, 'thickness_m': 0.006, 'iterations': 8, 'substeps': 2, 'collisions': True}
(out / 'dark_elf_complete.json').write_text(json.dumps(st, indent=2) + '\n')
def export(fmt, query, name):
    t = __import__('time').time()
    headers, data = post(f'export?format={fmt}{query}', st, raw=True)
    (work / name).write_bytes(data)
    return {'file': name, 'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest(), 'seconds': round(__import__('time').time()-t, 3), 'headers': {k:v for k,v in headers.items() if k.lower().startswith('x-character-studio')}}
exports = {
    'canonical_static_glb': export('glb', '', 'f6_canonical_static.glb'),
    'canonical_animated_glb': export('glb', '&animation=mixamo_walking&variant=both', 'f6_canonical_animated.glb'),
    'reduced_5000_static_glb': export('glb_reduced', '&target=5000', 'f6_reduced_5000_static.glb'),
    'reduced_5000_animated_glb': export('glb_reduced', '&target=5000&animation=mixamo_walking&variant=both', 'f6_reduced_5000_animated.glb'),
    'reduced_2500_animated_glb': export('glb_reduced', '&target=2500&animation=mixamo_walking&variant=both', 'f6_reduced_2500_animated.glb'),
    'reduced_1000_animated_glb': export('glb_reduced', '&target=1000&animation=mixamo_walking&variant=both', 'f6_reduced_1000_animated.glb'),
    'reduced_400_animated_glb': export('glb_reduced', '&target=400&animation=mixamo_walking&variant=both', 'f6_reduced_400_animated.glb'),
}
(out / 'exports.json').write_text(json.dumps(exports, indent=2) + '\n')
tiers = []
for tier in [5000, 2500, 1000, 400]:
    m = post('phase-f/reduction', {'state': st, 'target': tier})
    ts = m.get('topology_summary', {})
    parts = [{'part_id': p['part_id'], 'source_triangles': p['source_triangle_count'], 'reduced_triangles': p['triangle_count'], 'render_vertices': p['render_vertex_count'], 'primitives': len(p['primitives'])} for p in ts.get('parts', [])]
    tiers.append({
        'tier': tier,
        'canonical_triangles_excl_weapons': m['canonical_triangles_excl_weapons'],
        'reduced_triangles_excl_weapons': m['reduced_triangles_excl_weapons'],
        'body_triangles': ts.get('body_triangles'), 'reduced_render_vertices': m['reduced_render_vertices'],
        'canonical_render_vertices': m['canonical_render_vertices'],
        'material_count': m['material_count'], 'draw_primitives': m['draw_primitives'],
        'texture_bytes': m['texture_bytes'],
        'neutral_body_surface_error_m': m['neutral_body_surface_error_m'],
        'walking_body_surface_error_m': m['walking_body_surface_error_m'],
        'neutral_part_surface_error_m': m['neutral_part_surface_error_m'],
        'min_triangle_area_m2': m['min_area_ratio'],
        'all_weights_normalized': m['all_weights_normalized'], 'unweighted_vertices': m['unweighted_vertices'],
        'generation_ms': m['generation_ms'], 'glb_static_bytes': m['glb_static_bytes'], 'glb_animated_bytes': m['glb_animated_bytes'],
        'parts': parts, 'notes': m['notes'],
    })
(out / 'reduction.json').write_text(json.dumps(tiers, indent=2) + '\n')
print('F6 evidence written', [(t['tier'], t['reduced_triangles_excl_weapons'], t['body_triangles']) for t in tiers])
print('exports', {k: v['bytes'] for k,v in exports.items()})
