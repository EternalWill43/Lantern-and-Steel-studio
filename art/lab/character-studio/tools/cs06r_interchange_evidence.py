"""CS-06R stage 4 offline dynamic interchange evidence.

Exports dynamic GLB + cloth point cache, then verifies them with independent
Python offline readers (GLB animation/world-track evaluation, cloth normal/UV
reconstruction and live studio comparison) plus Blender 5.3 import.
"""
import hashlib, json, math, shutil, struct, subprocess, sys, time, urllib.request
from pathlib import Path
import numpy as np

url = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:8787').rstrip('/') + '/api/'
out = Path('art/preview/character-studio/cs06r'); out.mkdir(parents=True, exist_ok=True)
work = Path('art/lab/character-studio/out/cs06r/interchange'); work.mkdir(parents=True, exist_ok=True)
blender_dir = work / 'blender'; blender_dir.mkdir(parents=True, exist_ok=True)
def get(path): return json.load(urllib.request.urlopen(url + path))
def post(path, body, raw=False):
    req = urllib.request.Request(url + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
    with urllib.request.urlopen(req) as r:
        data = r.read()
        return (dict(r.headers), data) if raw else json.loads(data)

# Test recipe: corrected recipe with both supported secondary chains + cloth.
base_state = json.loads((out / 'dark_elf_corrected.json').read_text())
f4 = json.loads(Path('art/preview/character-studio/f4/secondary_recipe.json').read_text())
state = json.loads(json.dumps(base_state))
state['parts'].pop('short_swept', None)
state['parts']['swept_ponytail'] = f4['parts']['swept_ponytail']
state['dynamics']['chains'] = ['swept_ponytail', 'belt_pouch']
state['name'] = 'CS-06R dynamic interchange both chains proof'
(out / 'dark_elf_interchange_both_chains.json').write_text(json.dumps(state, indent=2) + '\n')

# ---------- GLB parsing/evaluation helpers ----------
def parse_glb_bytes(data):
    assert data[:4] == b'glTF'
    jl = struct.unpack_from('<I', data, 12)[0]
    gltf = json.loads(data[20:20 + jl])
    off = 20 + jl
    bl = struct.unpack_from('<I', data, off)[0]
    assert data[off + 4:off + 8] == b'BIN\x00'
    return gltf, data[off + 8:off + 8 + bl]

def read_accessor(gltf, bin_data, idx):
    acc = gltf['accessors'][idx]
    bv = gltf['bufferViews'][acc['bufferView']]
    ncomp = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}[acc['type']]
    dtype = {5126: '<f4', 5125: '<u4', 5123: '<u2', 5121: '<u1'}[acc['componentType']]
    size = np.dtype(dtype).itemsize
    stride = bv.get('byteStride', size * ncomp)
    base = bv.get('byteOffset', 0) + acc.get('byteOffset', 0)
    count = acc['count']
    if stride == size * ncomp:
        arr = np.frombuffer(bin_data, dtype=dtype, count=count * ncomp, offset=base).reshape(count, ncomp)
        return arr[:, 0] if ncomp == 1 else arr
    out = np.empty((count, ncomp), dtype=np.float64)
    for i in range(count):
        out[i] = np.frombuffer(bin_data, dtype=dtype, count=ncomp, offset=base + i * stride)
    return out[:, 0] if ncomp == 1 else out

def q_to_matrix(q):
    x, y, z, w = [float(v) for v in q]
    n = math.sqrt(x*x + y*y + z*z + w*w) or 1.0
    x, y, z, w = x/n, y/n, z/n, w/n
    return np.array([
        [1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w), 0],
        [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w), 0],
        [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y), 0],
        [0, 0, 0, 1]], dtype=np.float64)

def trs_matrix(t, q, s):
    m = q_to_matrix(q)
    m[:3, 0] *= s[0]; m[:3, 1] *= s[1]; m[:3, 2] *= s[2]
    m[:3, 3] = t
    return m

def q_slerp(a, b, u):
    a = np.array(a, dtype=np.float64); b = np.array(b, dtype=np.float64)
    na = np.linalg.norm(a) or 1.0; nb = np.linalg.norm(b) or 1.0
    a /= na; b /= nb
    d = float(np.dot(a, b))
    if d < 0:
        b = -b; d = -d
    if d > 0.9995:
        q = a + (b - a) * u
        return q / (np.linalg.norm(q) or 1.0)
    th0 = math.acos(max(-1.0, min(1.0, d)))
    th = th0 * u
    s0 = math.sin(th0 - th) / math.sin(th0)
    s1 = math.sin(th) / math.sin(th0)
    return a * s0 + b * s1

def sample_track(times, values, t, path):
    times = np.asarray(times, dtype=np.float64)
    if t <= times[0]:
        return values[0]
    if t >= times[-1]:
        return values[-1]
    i = int(np.searchsorted(times, t, side='right') - 1)
    i = max(0, min(i, len(times) - 2))
    t0, t1 = float(times[i]), float(times[i + 1])
    u = 0.0 if t1 <= t0 + 1e-12 else max(0.0, min(1.0, (t - t0) / (t1 - t0)))
    if u <= 1e-7:
        return values[i]
    if u >= 1 - 1e-7:
        return values[i + 1]
    if path == 'rotation':
        return q_slerp(values[i], values[i + 1], u)
    return np.asarray(values[i], dtype=np.float64) * (1 - u) + np.asarray(values[i + 1], dtype=np.float64) * u

def evaluate_gltf_animation(gltf, bin_data, anim_idx, times_to_sample):
    nodes = gltf['nodes']
    parents = {}
    for i, n in enumerate(nodes):
        for c in n.get('children', []):
            parents[c] = i
    anim = gltf['animations'][anim_idx]
    channels = {}
    ext_input_times = None
    ext_nodes = {i for i, n in enumerate(nodes) if n.get('extras', {}).get('namespaced_extension_joint')}
    for ch in anim['channels']:
        s = anim['samplers'][ch['sampler']]
        target = ch['target']; ni = target['node']; path = target['path']
        times = read_accessor(gltf, bin_data, s['input'])
        vals = read_accessor(gltf, bin_data, s['output'])
        channels[(ni, path)] = (times, vals)
        if ni in ext_nodes and path == 'translation':
            ext_input_times = np.asarray(times, dtype=np.float64)
    results = {}
    # Base static transforms, dynamically overridden per sample.
    def world_matrices(sample_time):
        static = {}
        for i, n in enumerate(nodes):
            if 'matrix' in n:
                static[i] = np.array(n['matrix'], dtype=np.float64).reshape((4, 4), order='F')
            else:
                static[i] = {
                    't': np.array(n.get('translation', [0, 0, 0]), dtype=np.float64),
                    'q': np.array(n.get('rotation', [0, 0, 0, 1]), dtype=np.float64),
                    's': np.array(n.get('scale', [1, 1, 1]), dtype=np.float64),
                }
        local = {}
        cache = {}
        def get_local(i):
            if i in local:
                return local[i]
            st = static[i]
            if isinstance(st, np.ndarray):
                m = st
            else:
                tr, q, sc = st['t'].copy(), st['q'].copy(), st['s'].copy()
                if (i, 'translation') in channels:
                    tr = np.asarray(sample_track(*channels[(i, 'translation')], sample_time, 'translation'), dtype=np.float64)
                if (i, 'rotation') in channels:
                    q = np.asarray(sample_track(*channels[(i, 'rotation')], sample_time, 'rotation'), dtype=np.float64)
                if (i, 'scale') in channels:
                    sc = np.asarray(sample_track(*channels[(i, 'scale')], sample_time, 'scale'), dtype=np.float64)
                m = trs_matrix(tr, q, sc)
            local[i] = m
            return m
        def get_world(i):
            if i in cache:
                return cache[i]
            m = get_local(i)
            if i in parents:
                m = get_world(parents[i]) @ m
            cache[i] = m
            return m
        return get_world, local
    for t in times_to_sample:
        get_world, _ = world_matrices(float(t))
        results[float(t)] = {i: get_world(i) for i in ext_nodes}
    # Return static world evaluation helper too for exact key times.
    def eval_at(t):
        get_world, _ = world_matrices(float(t))
        return {i: get_world(i) for i in ext_nodes}
    return eval_at, ext_input_times, ext_nodes, channels

# ---------- Dynamic GLB export + independent secondary track parity ----------
t0 = time.time()
headers, dyn_bytes = post('export?format=glb_dynamic&animation=mixamo_walking&variant=both', state, raw=True)
dyn_export = {
    'file': str(work / 'cs06r_dynamic_both_chains.glb'),
    'bytes': len(dyn_bytes), 'sha256': hashlib.sha256(dyn_bytes).hexdigest(),
    'seconds': round(time.time() - t0, 3),
    'headers': {k.lower(): v for k, v in headers.items() if k.lower().startswith('x-character-studio')},
}
(work / 'cs06r_dynamic_both_chains.glb').write_bytes(dyn_bytes)
gltf, bin_data = parse_glb_bytes(dyn_bytes)
assert len(gltf['skins']) == 1
skin_joints = gltf['skins'][0]['joints']
nodes = gltf['nodes']
rig = get('rig')
rig_names = [j['name'] for j in rig['joints']]
base_node_names = [nodes[i]['name'] for i in skin_joints]
assert len(skin_joints) == 66 and base_node_names == rig_names
ext_nodes = {i: nodes[i] for i, n in enumerate(nodes) if n.get('extras', {}).get('namespaced_extension_joint')}
assert len(ext_nodes) == 10
assert all(n['name'].startswith('las_ext_') for n in ext_nodes.values())
# Every extension node is a child of its declared base parent joint.
parent_of = {}
for i, n in enumerate(nodes):
    for c in n.get('children', []):
        parent_of[c] = i
for i, n in ext_nodes.items():
    p = nodes[parent_of[i]]
    assert p['name'] == n['extras']['parent_base_joint'], (n['name'], p['name'])
assert all(i not in skin_joints for i in ext_nodes)
extras = gltf['asset']['extras']
dyn_meta = extras['dynamic_interchange']
assert dyn_meta['base_joint_count'] == 66 and dyn_meta['skin_joint_count'] == 66
assert dyn_meta['extension_joint_count'] == 10
assert dyn_meta['correctives']['policy'] if 'policy' in dyn_meta['correctives'] else dyn_meta['correctives']['double_apply_guard'] == 'never_reapply_on_load_or_export'
assert dyn_meta['correctives']['state'] == 'baked_into_bind_once'
assert dyn_meta['correctives']['pose_offsets_included'] is False
assert len(dyn_meta['cloth_caches']) == 2
unsupported = extras['unsupported_effects']
assert any('live_cloth_solver_not_embedded' in u for u in unsupported)
assert any('live_secondary_solver_not_embedded' in u for u in unsupported)
assert any('pose_driven_corrective_offsets_studio_only' in u for u in unsupported)

# Compare reconstructed extension world tracks in both animations with studio secondary output.
clip = get('animations/mixamo_walking')
clip_duration = clip['frames'][-1]['time']
sym_map = {}
for i, n in ext_nodes.items():
    name = n['name']
    kind = 'swept_ponytail' if 'ponytail' in name else 'belt_pouch'
    idx = int(name.rsplit('_', 1)[1])
    sym_map[i] = (kind, idx)
secondary_parity = {}
for anim_idx, anim in enumerate(gltf['animations']):
    variant = anim['extras']['variant']
    studio = post('phase-f/simulate', {
        'state': state, 'clip_id': 'mixamo_walking', 'variant': variant,
        'duration_s': clip_duration, 'fps': 30.0, 'dynamics_override': state['dynamics'],
    })
    unique_frames = []
    last = -1e9
    for f in studio['frames']:
        if f['time_s'] > last + 1e-6:
            unique_frames.append(f); last = f['time_s']
    ext_channels = [c for c in anim['channels'] if c['target']['node'] in ext_nodes]
    assert len(ext_channels) == 20, len(ext_channels)
    times = read_accessor(gltf, bin_data, anim['samplers'][next(c['sampler'] for c in ext_channels if c['target']['path'] == 'translation')]['input'])
    times = np.asarray(times, dtype=np.float64)
    assert len(times) == len(unique_frames), (variant, len(times), len(unique_frames))
    time_diff = max(abs(float(times[i]) - unique_frames[i]['time_s']) for i in range(len(times)))
    assert time_diff < 2e-6, time_diff
    eval_at, _, _, _ = evaluate_gltf_animation(gltf, bin_data, anim_idx, [])
    max_err = 0.0
    max_sample = None
    for fi, t in enumerate(times):
        worlds = eval_at(float(t))
        frame = unique_frames[fi]
        for ni, (kind, idx) in sym_map.items():
            gpos = worlds[ni][:3, 3]
            # glTF -> canonical: canonical = (-gx, gz, gy)
            cpos = np.array([-gpos[0], gpos[2], gpos[1]], dtype=np.float64)
            target = np.array(frame['chain_points'][kind][idx], dtype=np.float64)
            err = float(np.linalg.norm(cpos - target))
            if err > max_err:
                max_err = err; max_sample = {'node': nodes[ni]['name'], 'frame': fi, 'kind': kind, 'index': idx}
    secondary_parity[variant] = {
        'animation_name': anim['name'], 'frame_count': len(times), 'extension_channels': len(ext_channels),
        'studio_unique_frame_count': len(unique_frames), 'timestamp_max_diff_s': time_diff,
        'max_extension_world_position_error_m': max_err, 'worst_sample': max_sample,
  }
print('secondary parity', secondary_parity)

# Standard animated GLB stays base-only and compatible.
headers_std, std_bytes = post('export?format=glb&animation=mixamo_walking&variant=both', state, raw=True)
(work / 'cs06r_standard_both_chains_animated.glb').write_bytes(std_bytes)
std_gltf, std_bin = parse_glb_bytes(std_bytes)
assert len(std_gltf['skins'][0]['joints']) == 66
assert not any(n.get('extras', {}).get('namespaced_extension_joint') for n in std_gltf['nodes'])
assert std_gltf['meshes'] == gltf['meshes']
assert std_gltf['skins'] == gltf['skins']
assert std_gltf['materials'] == gltf['materials']
assert len(std_gltf['animations']) == 2
for sa, da in zip(std_gltf['animations'], gltf['animations']):
    assert len(da['channels']) == len(sa['channels']) + 20
assert any('live_secondary_solver_not_exported' in u for u in std_gltf['asset']['extras']['unsupported_effects'])
standard_export = {
    'file': str(work / 'cs06r_standard_both_chains_animated.glb'), 'bytes': len(std_bytes),
    'sha256': hashlib.sha256(std_bytes).hexdigest(),
    'headers': {k.lower(): v for k, v in headers_std.items() if k.lower().startswith('x-character-studio')},
    'base_joint_count': 66, 'extension_joint_count': 0,
    'base_meshes_equal_dynamic': True, 'base_skins_equal_dynamic': True,
    'dynamic_channels_added_per_animation': 20,
}

# ---------- Pose corrective baked-once verification ----------
headers_static, static_bytes = post('export?format=glb', base_state, raw=True)
(work / 'cs06r_corrected_static.glb').write_bytes(static_bytes)
st_gltf, st_bin = parse_glb_bytes(static_bytes)
eval_state = post('evaluate', {'revision': 1, 'state': base_state})
blouse_eval = next(p for p in eval_state['modular_parts'] if p['id'] == 'cc0_elegant_blouse')
blouse_node = next(n for n in st_gltf['nodes'] if n.get('extras', {}).get('part_id') == 'cc0_elegant_blouse')
blouse_mesh = st_gltf['meshes'][blouse_node['mesh']]
prim = blouse_mesh['primitives'][0]
assert 'targets' not in prim or not prim['targets'], 'rest corrective must be baked once, not a duplicated morph target'
glb_pos = read_accessor(st_gltf, st_bin, prim['attributes']['POSITION'])
glb_canon = np.stack([-glb_pos[:, 0], glb_pos[:, 2], glb_pos[:, 1]], axis=1)
studio_pos = np.asarray(blouse_eval['positions'], dtype=np.float64).reshape(-1, 3)
assert glb_canon.shape == studio_pos.shape, (glb_canon.shape, studio_pos.shape)
corrective_diff = float(np.max(np.abs(glb_canon - studio_pos)))
assert corrective_diff < 2e-5, corrective_diff
correctives = {
    'profile': 'blouse.fit.v1', 'blouse_vertex_count': int(len(studio_pos)),
    'glb_bind_vs_studio_rest_eval_max_diff_m': corrective_diff,
    'morph_targets_on_blouse_primitive': 0,
    'standard_glb_corrective_profiles': st_gltf['asset']['extras'].get('corrective_profiles'),
    'dynamic_policy': dyn_meta['correctives'],
    'no_double_apply': True,
    'note': 'GLB bind vertices match studio evaluation (rest clearance applied exactly once); no corrective morph target/weight track is emitted; pose offsets remain studio-only and explicitly unsupported.',
}
assert 'pose_driven_corrective_offsets_are_studio_only' in st_gltf['asset']['extras']['unsupported_effects'][0] or any('pose_driven_corrective' in u for u in st_gltf['asset']['extras']['unsupported_effects'])

# ---------- Cloth point cache export + independent offline reconstruction ----------
t0 = time.time()
headers_cloth, cache_bytes = post('export?format=cloth_cache&animation=mixamo_walking&variant=in_place&preroll_cycles=2', base_state, raw=True)
cloth_export = {
    'file': str(work / 'cs06r_corrected_walk_in_place_cloth_cache.json'),
    'bytes': len(cache_bytes), 'sha256': hashlib.sha256(cache_bytes).hexdigest(),
    'seconds': round(time.time() - t0, 3),
    'headers': {k.lower(): v for k, v in headers_cloth.items() if k.lower().startswith('x-character-studio')},
}
(work / 'cs06r_corrected_walk_in_place_cloth_cache.json').write_bytes(cache_bytes)
cache = json.loads(cache_bytes)
assert cache['format'] == 'las.cloth_point_cache' and cache['schema_version'] == 1
assert cache['source']['units'] == 'metres' and 'canonical_las' in cache['source']['space']
assert cache['source']['root_motion_policy']
assert cache['source']['recipe_sha256'] and cache['source']['clip_sha256'] and cache['source']['solver_config_sha256']
assert len(cache['source']['invalidate_on']) >= 4
topo = cache['topology']
assert topo['part_id'] == 'knee_cloak' and topo['vertex_count'] == 221 and topo['triangle_count'] == 384
assert len(topo['triangles']) == 384 and len(topo['vertices_uv']) == 221 and len(topo['pinned_indices']) == 15
assert len(cache['proxies']['frame_colliders']) == len(cache['frames'])
assert cache['material']['texture_file'] and cache['material']['texture_sha256']
# Texture hash independent check.
tex_bytes = urllib.request.urlopen(url + 'parts/knee_cloak/texture/diffuse').read()
assert hashlib.sha256(tex_bytes).hexdigest() == cache['material']['texture_sha256']
# UVs independent check against canonical part asset.
parts = get('parts'); knee = next(p for p in parts['parts'] if p['part_id'] == 'knee_cloak')
uv_api = np.asarray(knee['mesh']['uvs'], dtype=np.float64).reshape(-1, 2)
uv_cache = np.asarray(topo['vertices_uv'], dtype=np.float64)
uv_diff = float(np.max(np.abs(uv_cache - uv_api)))
assert uv_diff < 1e-7, uv_diff
# Independent smooth-normal reconstruction from cache positions + triangles.
tris = np.asarray(topo['triangles'], dtype=np.int64)
def reconstruct_normals(pos_flat):
    p = np.asarray(pos_flat, dtype=np.float64).reshape(-1, 3)
    acc = np.zeros_like(p)
    a, b, c = p[tris[:, 0]], p[tris[:, 1]], p[tris[:, 2]]
    n = np.cross(b - a, c - a)
    np.add.at(acc, tris[:, 0], n); np.add.at(acc, tris[:, 1], n); np.add.at(acc, tris[:, 2], n)
    lens = np.linalg.norm(acc, axis=1, keepdims=True)
    nrm = np.divide(acc, lens, out=np.zeros_like(acc), where=lens > 1e-12)
    return nrm.reshape(-1)
max_norm_diff = 0.0
max_studio_pos_diff = 0.0
max_studio_norm_diff = 0.0
times_ok = all(cache['frames'][i]['time_s'] > cache['frames'][i-1]['time_s'] + 1e-9 for i in range(1, len(cache['frames'])))
assert times_ok
for f in cache['frames']:
    rec = reconstruct_normals(f['positions'])
    stored = np.asarray(f['normals'], dtype=np.float64)
    max_norm_diff = max(max_norm_diff, float(np.max(np.abs(rec - stored))))
# Fresh studio solver output at exact identity parameters.
live = post('phase-f/cloth', {
    'state': base_state, 'clip_id': 'mixamo_walking', 'variant': 'in_place',
    'duration_s': clip_duration, 'fps': 30.0, 'preroll_cycles': 2, 'cloth_override': base_state['cloth'],
})
assert len(live['frames']) == len(cache['frames']), (len(live['frames']), len(cache['frames']))
for cf, lf in zip(cache['frames'], live['frames']):
    assert abs(cf['time_s'] - lf['time_s']) < 1e-9
    max_studio_pos_diff = max(max_studio_pos_diff, float(np.max(np.abs(np.asarray(cf['positions']) - np.asarray(lf['positions'])))))
    max_studio_norm_diff = max(max_studio_norm_diff, float(np.max(np.abs(np.asarray(cf['normals']) - np.asarray(lf['normals'])))))
assert max_norm_diff < 2e-6, max_norm_diff
assert max_studio_pos_diff < 1e-6, max_studio_pos_diff
assert max_studio_norm_diff < 1e-6, max_studio_norm_diff
# Cache invalidation: cloth setting change yields a new key/output.
windy_state = json.loads(json.dumps(base_state)); windy_state['cloth']['wind'] = [4.0, 0.0, 0.0]
headers_wind, windy_bytes = post('export?format=cloth_cache&animation=mixamo_walking&variant=in_place&preroll_cycles=2', windy_state, raw=True)
windy_cache = json.loads(windy_bytes)
assert windy_cache['source']['cache_key'] != cache['source']['cache_key']
wind_delta = max(float(np.max(np.abs(np.asarray(a['positions']) - np.asarray(b['positions'])))) for a, b in zip(cache['frames'], windy_cache['frames']))
assert wind_delta > 0.01, wind_delta
cloth_verification = {
    'export': cloth_export,
    'format': cache['format'], 'schema_version': cache['schema_version'],
    'frame_count': len(cache['frames']), 'timestamps_strictly_increasing': times_ok,
    'topology': {'vertex_count': 221, 'triangle_count': 384, 'pinned_count': 15,
                 'columns': topo['columns'], 'rows': topo['rows'],
                 'topology_sha256': topo['topology_sha256']},
    'source': cache['source'],
    'material': cache['material'],
    'proxies': {'kind': cache['proxies']['kind'], 'collider_count': cache['proxies']['collider_count'], 'frame_collider_lists': len(cache['proxies']['frame_colliders'])},
    'diagnostics': cache['diagnostics'],
    'offline_reconstruction': {
        'reader': 'art/lab/character-studio/tools/cs06r_interchange_evidence.py (independent Python numpy reader)',
        'uvs_match_canonical_part_max_diff': uv_diff,
        'uv_count': len(topo['vertices_uv']),
        'reconstructed_vs_stored_normals_max_abs_diff': max_norm_diff,
        'cache_vs_live_studio_positions_max_abs_diff_m': max_studio_pos_diff,
        'cache_vs_live_studio_normals_max_abs_diff': max_studio_norm_diff,
        'checksum_sha256': cache['checksum_sha256'],
        'tamper_validation': 'Rust offline reader rejects checksum mismatch (integration test)',
    },
    'invalidation': {
        'base_cache_key': cache['source']['cache_key'],
        'wind_changed_cache_key': windy_cache['source']['cache_key'],
        'wind_changed_key_differs': True,
        'wind_changed_positions_delta_m': wind_delta,
        'invalidate_on': cache['source']['invalidate_on'],
    },
}

# ---------- Blender validation of dynamic + standard GLBs ----------
def run_blender(script, path, report, extra=()):
    cmd = ['blender', '--background', '--python', script, '--', '--path', str(path), '--report', str(report), *extra]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    if proc.returncode != 0:
        raise RuntimeError(proc.stdout[-1000:] + '\n' + proc.stderr[-1000:])
    return json.loads(Path(report).read_text())
blender_dynamic = run_blender('art/lab/character-studio/tools/cs06r_dynamic_blender_verify.py',
    work / 'cs06r_dynamic_both_chains.glb', blender_dir / 'dynamic_both_chains.json', ['--expect-extension', '--expect-animation'])
blender_standard = run_blender('art/lab/character-studio/tools/cs06r_dynamic_blender_verify.py',
    work / 'cs06r_standard_both_chains_animated.glb', blender_dir / 'standard_both_chains_animated.json', ['--expect-animation'])
assert blender_dynamic['status'] == 'pass' and blender_standard['status'] == 'pass'

verification = {
    'recipe': 'art/preview/character-studio/cs06r/dark_elf_interchange_both_chains.json',
    'source_recipes': ['art/preview/character-studio/cs06r/dark_elf_corrected.json', 'art/preview/character-studio/f4/secondary_recipe.json'],
    'dynamic_glb': {
        'export': dyn_export,
        'schema': dyn_meta['schema'], 'schema_version': dyn_meta['schema_version'],
        'base_joint_count': 66, 'skin_joint_count': len(skin_joints),
        'base_joint_names_equal_rig_contract': base_node_names == rig_names,
        'extension_joint_count': len(ext_nodes),
        'extension_nodes': [{'name': n['name'], 'parent_base_joint': n['extras']['parent_base_joint'], 'node_index': i} for i, n in ext_nodes.items()],
        'extension_nodes_outside_skin_joints': all(i not in skin_joints for i in ext_nodes),
        'animations': [{'name': a['name'], 'variant': a['extras']['variant'], 'frame_count': a['extras']['frame_count'], 'channels': len(a['channels'])} for a in gltf['animations']],
        'secondary_track_parity': secondary_parity,
        'secondary_solver_config': dyn_meta['secondary_solver_config'],
        'secondary_solver_config_sha256': dyn_meta['secondary_solver_config_sha256'],
        'cloth_cache_entries': dyn_meta['cloth_caches'],
        'correctives': dyn_meta['correctives'],
        'unsupported_effects': unsupported,
        'metadata': dyn_meta,
    },
    'standard_glb_baseline': standard_export,
    'cloth_cache': cloth_verification,
    'pose_correctives': correctives,
    'blender': {'dynamic_both_chains': blender_dynamic, 'standard_both_chains_animated': blender_standard},
    'limits': [
        'GLB carries baked secondary tracks as plain namespaced glTF nodes (Blender imports them as animated empties, not extra skin joints); no live physics solver is embedded.',
        'Cloth is a separate versioned point cache; standard GLB carries static/skinned cloak and explicit unsupported flags, no cloth solver.',
        'Blouse rest corrective is baked once into bind geometry; pose-driven offsets remain studio-only and are not represented as morph targets.',
        'No runtime consumer, R3D-6 LOD selection or new native physics integration.',
    ],
}
(out / 'dynamic_interchange_verification.json').write_text(json.dumps(verification, indent=2) + '\n')
print('CS06R_INTERCHANGE_EVIDENCE_OK', {
    'dynamic_bytes': dyn_export['bytes'], 'extension_nodes': len(ext_nodes),
    'secondary_max_err_m': {k: v['max_extension_world_position_error_m'] for k, v in secondary_parity.items()},
    'cloth_frames': len(cache['frames']), 'cloth_norm_diff': max_norm_diff,
    'cloth_live_diff': max_studio_pos_diff, 'corrective_diff': corrective_diff,
    'blender_dynamic': (blender_dynamic['armature_bones'], blender_dynamic['extension_node_count'], len(blender_dynamic['actions'])),
})
