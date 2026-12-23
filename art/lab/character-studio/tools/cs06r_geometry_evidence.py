"""Collect CS-06R stage 3 QEM/clustering measurements, counts and GLB exports."""
import hashlib, json, math, sys, time, urllib.request
from pathlib import Path
url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/cs06r'); out.mkdir(parents=True, exist_ok=True)
work = Path('art/lab/character-studio/out/cs06r/geometry'); work.mkdir(parents=True, exist_ok=True)
def get(path): return json.load(urllib.request.urlopen(url + path))
def post(path, body, raw=False):
    req = urllib.request.Request(url + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    with urllib.request.urlopen(req) as r:
        data = r.read()
        return (dict(r.headers), data) if raw else json.loads(data)
state = json.loads((out / 'dark_elf_corrected.json').read_text())
clip = get('animations/mixamo_walking')
poses = {
    'neutral': None,
    'grip_hold': {'rig_id': 'las_mixamo_female_v1', 'pose': {}},
    'walking': {'rig_id': 'las_mixamo_female_v1', 'pose': clip['frames'][7]['pose']},
    'shield_raised': {'rig_id': 'las_mixamo_female_v1', 'pose': {
        'mixamorig:LeftArm': {'rotation': [math.sin(math.radians(-35)/2), 0, 0, math.cos(math.radians(-35)/2)]},
        'mixamorig:LeftForeArm': {'rotation': [math.sin(math.radians(-50)/2), 0, 0, math.cos(math.radians(-50)/2)]},
    }},
}
# Full measurement matrix (QEM tiers + rejected clustering baseline at 5000).
tiers = []
for algorithm, targets in [('qem', [7500, 5000, 2500, 1000, 400]), ('clustering', [5000])]:
    for target in targets:
        t0 = time.time()
        m = post('phase-f/reduction', {'state': state, 'target': target, 'algorithm': algorithm})
        elapsed = time.time() - t0
        topology = m.get('topology_summary', {})
        record = {
            'algorithm': algorithm, 'algorithm_label': m.get('algorithm_label'), 'target': target,
            'request_seconds': round(elapsed, 3),
            'canonical_source_humanoid_excl_weapons': m.get('canonical_triangles_excl_weapons'),
            'canonical_visible_submitted_triangles': m.get('canonical_visible_submitted_triangles'),
            'canonical_masked_body_triangles': m.get('canonical_masked_body_triangles'),
            'canonical_hiding_parts': m.get('canonical_hidden_parts'),
            'canonical_category_triangles': {
                'body_source': 27596,
                'hair': m.get('canonical_hair_triangles'), 'clothing': m.get('canonical_clothing_triangles'),
                'armor_worn': m.get('canonical_armor_worn_triangles'),
                'weapon': m.get('canonical_weapon_triangles'), 'shield': m.get('canonical_shield_triangles'),
            },
            'reduced_humanoid_triangles_excl_weapons': m.get('reduced_triangles_excl_weapons'),
            'reduced_untouched_parts': m.get('reduced_untouched_parts'),
            'reduced_untouched_triangles': m.get('reduced_untouched_triangles'),
            'reduced_visible_submitted_triangles': m.get('reduced_visible_submitted_triangles'),
            'reduced_render_vertices': m.get('reduced_render_vertices'),
            'canonical_render_vertices': m.get('canonical_render_vertices'),
            'body_triangles': topology.get('body_triangles'),
            'body_source_triangles': topology.get('body_source_triangles'),
            'body_render_vertices': topology.get('body_render_vertices'),
            'parts': [
                {'part_id': p['part_id'], 'source_triangles': p['source_triangle_count'],
                 'triangles': p['triangle_count'], 'render_vertices': p['render_vertex_count'],
                 'source_vertices': p['source_vertices']}
                for p in topology.get('parts', [])
            ],
            'material_count': m.get('material_count'), 'draw_primitives': m.get('draw_primitives'),
            'texture_bytes': m.get('texture_bytes'),
            'neutral_body_surface_error_m': m.get('neutral_body_surface_error_m'),
            'walking_body_surface_error_m': m.get('walking_body_surface_error_m'),
            'neutral_region_surface_error_m': m.get('neutral_region_surface_error_m'),
            'neutral_part_surface_error_m': m.get('neutral_part_surface_error_m'),
            'neutral_normal_error_deg': m.get('neutral_normal_error_deg'),
            'uv_degenerate_triangles': m.get('uv_degenerate_triangles'),
            'canonical_uv_degenerate_triangles': m.get('canonical_uv_degenerate_triangles'),
            'uv_min_triangle_area': m.get('uv_min_triangle_area'),
            'uv_seam_clusters': m.get('uv_seam_clusters'),
            'uv_nonfinite_components': m.get('uv_nonfinite_components'),
            'all_weights_normalized': m.get('all_weights_normalized'),
            'max_weight_sum_error': m.get('max_weight_sum_error'),
            'unweighted_vertices': m.get('unweighted_vertices'),
            'min_triangle_area_m2': m.get('min_triangle_area_m2'),
            'degenerate_triangles': m.get('degenerate_triangles'),
            'nonmanifold_edges': m.get('nonmanifold_edges'),
            'folded_edge_pairs': m.get('folded_edge_pairs'),
            'flipped_triangles': m.get('flipped_triangles'),
            'topology_memory_bytes': m.get('topology_memory_bytes'),
            'generation_ms': m.get('generation_ms'),
            'glb_static_bytes': m.get('glb_static_bytes'),
            'glb_animated_bytes': m.get('glb_animated_bytes'),
            'notes': m.get('notes'),
        }
        tiers.append(record)
        print('measured', algorithm, target, 'humanoid', record['reduced_humanoid_triangles_excl_weapons'],
              'body err mm', [round(x*1000, 3) for x in record['neutral_body_surface_error_m']],
              'nonmanifold', record['nonmanifold_edges'])
# Preview parity snapshot for each pose (actual payload used by browser renderer/editor).
pose_previews = {}
for pose_name, rig in poses.items():
    pstate = json.loads(json.dumps(state))
    pstate['rig'] = rig
    previews = {}
    for algorithm, target in [('qem', 7500), ('qem', 5000), ('clustering', 5000)]:
        t0 = time.time()
        payload = post('phase-f/reduction', {'state': pstate, 'target': target, 'algorithm': algorithm, 'preview': True})
        previews[f'{algorithm}_{target}'] = {
            'seconds': round(time.time() - t0, 3),
            'preview_total_ms': payload.get('preview_total_ms'),
            'counts': payload['counts'],
            'measurement_summary': {
                k: payload['measurement'].get(k) for k in [
                    'neutral_body_surface_error_m', 'walking_body_surface_error_m',
                    'neutral_region_surface_error_m', 'neutral_normal_error_deg',
                    'nonmanifold_edges', 'degenerate_triangles', 'folded_edge_pairs',
                    'generation_ms', 'topology_memory_bytes',
                ]
            },
            'reduced_mesh_count': len(payload['reduced']),
        }
        print('preview', pose_name, algorithm, target, previews[f'{algorithm}_{target}']['seconds'])
    pose_previews[pose_name] = previews
# Export canonical + selected reduced GLBs, including animated variants and static selection.
def export(fmt, query, name):
    t0 = time.time()
    headers, data = post(f'export?format={fmt}{query}', state, raw=True)
    (work / name).write_bytes(data)
    return {
        'file': str(work / name), 'bytes': len(data),
        'sha256': hashlib.sha256(data).hexdigest(), 'seconds': round(time.time() - t0, 3),
        'headers': {k.lower(): v for k, v in headers.items() if k.lower().startswith('x-character-studio')},
    }
exports = {
    'canonical_static_glb': export('glb', '', 'cs06r_canonical_static.glb'),
    'canonical_animated_glb': export('glb', '&animation=mixamo_walking&variant=both', 'cs06r_canonical_animated.glb'),
    'qem_7500_static_glb': export('glb_reduced', '&target=7500&algorithm=qem', 'cs06r_reduced_7500_qem_static.glb'),
    'qem_7500_animated_glb': export('glb_reduced', '&target=7500&algorithm=qem&animation=mixamo_walking&variant=both', 'cs06r_reduced_7500_qem_animated.glb'),
    'qem_5000_static_glb': export('glb_reduced', '&target=5000&algorithm=qem', 'cs06r_reduced_5000_qem_static.glb'),
    'qem_5000_animated_glb': export('glb_reduced', '&target=5000&algorithm=qem&animation=mixamo_walking&variant=both', 'cs06r_reduced_5000_qem_animated.glb'),
    'clustering_5000_animated_glb': export('glb_reduced', '&target=5000&algorithm=clustering&animation=mixamo_walking&variant=both', 'cs06r_reduced_5000_clustering_animated.glb'),
}
browser_path = out / 'geometry_browser_verification.json'
browser = json.loads(browser_path.read_text()) if browser_path.is_file() else None
measure = {
    'recipe': 'art/preview/character-studio/cs06r/dark_elf_corrected.json',
    'tiers': tiers,
    'pose_previews': pose_previews,
    'exports': exports,
    'browser_workflow': browser,
}
(out / 'geometry_measurements.json').write_text(json.dumps(measure, indent=2) + '\n')
print('CS06R_GEOMETRY_EVIDENCE_OK', {k: v['bytes'] for k, v in exports.items()})
