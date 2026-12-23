#!/usr/bin/env python3
"""Blender validation of Character Studio animated GLB exports.

Run headless with a running Character Studio server and exported fixtures:
  blender --background --python art/lab/character-studio/tools/verify_animated_glb.py -- \
    --dir art/lab/character-studio/out/animated_glb --url http://127.0.0.1:8788
"""
import argparse, json, math, struct, sys, urllib.request
from pathlib import Path
import bpy
import numpy as np
from mathutils.kdtree import KDTree

argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument('--dir', required=True)
ap.add_argument('--url', default='http://127.0.0.1:8788')
ap.add_argument('--fixtures', default='human_female_blouse,dark_elf_equipped')
ap.add_argument('--body-tolerance', type=float, default=5e-4)
ap.add_argument('--part-tolerance', type=float, default=5e-4)
ap.add_argument('--report', default=None)
args = ap.parse_args(argv)
base = args.url.rstrip('/')
root = Path(args.dir)

def getj(path):
    return json.load(urllib.request.urlopen(base + path))

mesh_info = getj('/api/mesh')
rig_info = getj('/api/rig')
expected_bones = [j['name'] for j in rig_info['joints']]
weighted_names = {j['name'] for j in rig_info['joints'] if j['weighted']}
rmap = mesh_info['render_to_canonical']
part_info_cache = {}

def read_glb_json(path):
    data = Path(path).read_bytes()
    jl = struct.unpack('<I', data[12:16])[0]
    return json.loads(data[20:20 + jl])

def expected_world_positions(canonical_positions, canonical_indices=None):
    if canonical_indices is None:
        idxs = range(len(canonical_positions) // 3)
    else:
        idxs = canonical_indices
    return [(-canonical_positions[i * 3], -canonical_positions[i * 3 + 1], canonical_positions[i * 3 + 2]) for i in idxs]

def world_error(obj, expected_world):
    dg = bpy.context.evaluated_depsgraph_get()
    eo = obj.evaluated_get(dg)
    em = eo.to_mesh()
    kd = KDTree(len(expected_world))
    for i, p in enumerate(expected_world):
        kd.insert(p, i)
    kd.balance()
    errs = []
    for v in em.vertices:
        w = eo.matrix_world @ v.co
        _, _, dist = kd.find((w.x, w.y, w.z))
        errs.append(dist)
    eo.to_mesh_clear()
    return (max(errs) if errs else 0.0, math.sqrt(sum(e * e for e in errs) / max(1, len(errs))))

def validate_weights(obj):
    vg_names = [g.name for g in obj.vertex_groups]
    unweighted = 0; max_infl = 0; min_sum = 10.0; max_sum = 0.0; bad_sum = 0; bad_bone = 0
    for v in obj.data.vertices:
        gs = [(vg_names[g.group], g.weight) for g in v.groups if g.weight > 1e-8]
        if not gs:
            unweighted += 1; continue
        s = sum(w for _, w in gs)
        min_sum = min(min_sum, s); max_sum = max(max_sum, s)
        if abs(s - 1.0) > 5e-4: bad_sum += 1
        max_infl = max(max_infl, len(gs))
        for name, _ in gs:
            if name not in weighted_names: bad_bone += 1
    return {'unweighted': unweighted, 'bad_sum': bad_sum, 'max_infl': max_infl,
            'min_sum': min_sum, 'max_sum': max_sum, 'nonweighted_bone_weights': bad_bone}

def set_action(arm, action):
    ad = arm.animation_data
    if ad is None:
        ad = arm.animation_data_create()
    for tr in ad.nla_tracks:
        tr.mute = True
    ad.action = action
    # Blender 4.4+/5.x slotted actions
    if hasattr(ad, 'action_slot') and getattr(action, 'slots', None):
        ad.action_slot = action.slots[0]
    bpy.context.view_layer.update()

reports = []
for fixture in [x.strip() for x in args.fixtures.split(',') if x.strip()]:
    glb_path = root / f'{fixture}_animated.glb'
    state_path = root / f'{fixture}_state.json'
    ref_path = root / f'{fixture}_reference.json'
    assert glb_path.is_file() and state_path.is_file() and ref_path.is_file(), fixture
    state = json.loads(state_path.read_text())
    ref = json.loads(ref_path.read_text())
    glb_json = read_glb_json(glb_path)
    expected_part_ids = ref['parts']
    expected_masked = 0 if not ref['body_mask']['apply'] else ref['body_mask']['masked_triangles']
    expected_body_polys = mesh_info['triangle_count'] - expected_masked

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = int(round(ref['fps']))
    bpy.context.scene.render.fps_base = 1.0
    bpy.ops.import_scene.gltf(filepath=str(glb_path))
    arm = next(o for o in bpy.data.objects if o.type == 'ARMATURE')
    meshes = [o for o in bpy.data.objects if o.type == 'MESH' and any(m.type == 'ARMATURE' for m in o.modifiers)]
    actual_bones = [b.name for b in arm.data.bones]
    assert len(actual_bones) == 66 and set(actual_bones) == set(expected_bones), (fixture, len(actual_bones))
    if fixture in ('f2','f2b','f6'):
        for joint in rig_info['joints']:
            parent = arm.data.bones[joint['name']].parent
            assert (parent.name if parent else None) == joint['parent'], joint['name']
    def is_part(o): return any(m and m.name.startswith('part_') for m in o.data.materials)
    part_objs = [o for o in meshes if is_part(o)]
    body_objs = [o for o in meshes if not is_part(o)]
    assert len(body_objs) == 1, (fixture, [o.name for o in body_objs])
    assert len(part_objs) == len(expected_part_ids), (fixture, [o.name for o in part_objs], expected_part_ids)
    body = body_objs[0]
    assert len(body.data.vertices) <= 15063 and len(body.data.vertices) > 0
    assert len(body.data.polygons) == expected_body_polys, (fixture, len(body.data.polygons), expected_body_polys)
    body_w = validate_weights(body)
    assert body_w['unweighted'] == 0 and body_w['bad_sum'] == 0 and body_w['max_infl'] <= 4 and body_w['nonweighted_bone_weights'] == 0, (fixture, body_w)

    # GLB JSON animation checks.
    anims = glb_json.get('animations', [])
    names = [a['name'] for a in anims]
    expected_names = [f"{ref['animation_id']}__root_motion", f"{ref['animation_id']}__in_place"]
    assert names == expected_names, (fixture, names, expected_names)
    for a in anims:
        assert a['channels'] and a['samplers']
        for s in a['samplers']:
            assert s['interpolation'] == 'LINEAR'
        acc = glb_json['accessors'][a['samplers'][0]['input']]
        assert acc['count'] == 30
        assert abs(acc['min'][0] - 0.0) < 1e-7
        assert abs(acc['max'][0] - ref['duration_s']) < 1e-5
    action_map = {a.name: a for a in bpy.data.actions}
    for name in expected_names:
        assert name in action_map, (fixture, name, list(action_map))
        fr = tuple(action_map[name].frame_range)
        assert abs(fr[0]) < 1e-5 and abs(fr[1] - round(ref['duration_s'] * ref['fps'])) < 1e-4, (fixture, name, fr)
    # Materials/images preserved.
    assert len(glb_json.get('images', [])) >= 1
    # Part objects/materials/weights.
    part_report = {}
    for pid in expected_part_ids:
        matches = [o for o in part_objs if any(m and m.name == f'part_{pid}' for m in o.data.materials)]
        assert len(matches) == 1, (fixture, pid, [o.name for o in part_objs])
        po = matches[0]
        pi = part_info_cache.setdefault(pid, getj(f'/api/parts/{pid}'))
        assert len(po.data.vertices) == pi['mesh']['render_vertex_count'], (fixture, pid, len(po.data.vertices))
        assert len(po.data.polygons) == pi['mesh']['triangle_count'], (fixture, pid, len(po.data.polygons))
        pw = validate_weights(po)
        if pi.get('attachment') and pid != 'knee_cloak':
            assert pw['max_infl'] == 1
            assert all(po.vertex_groups[g.group].name == pi['rigid_joint']
                       for v in po.data.vertices for g in v.groups if g.weight > 0)
            mat = po.data.materials[0]
            saved = state['parts'][pid]
            bsdf = next(n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
            for field in ['metallic', 'roughness']:
                value = saved.get(field, pi['material'][field])
                assert abs(bsdf.inputs[field.title()].default_value - value) < 1e-5
            expected = [int(saved['tint'][i:i+2], 16)/255 for i in (1,3,5)]
            expected = [v/12.92 if v <= 0.04045 else ((v+.055)/1.055)**2.4 for v in expected]
            if pid not in ('short_swept','knee_cloak'):
                assert max(abs(x-y) for x,y in zip(expected,bsdf.inputs['Base Color'].default_value)) < 1e-5
            node = next(n for n in glb_json['nodes'] if n.get('name') == f'Part:{pid}')
            assert node['extras']['instance'] == saved
            assert node['extras']['attachment']['socket'] == pi['attachment']['socket']
            if pid == 'short_swept':
                import hashlib
                assert node['extras']['attachment']['fit_profile']==saved['fit_profile']
                prim, = glb_json['meshes'][node['mesh']]['primitives']
                pbr = glb_json['materials'][prim['material']]['pbrMetallicRoughness']
                assert max(abs(x-y) for x,y in zip(expected,pbr['baseColorFactor'])) < 1e-5
                assert bsdf.inputs['Base Color'].is_linked
                tex = glb_json['textures'][pbr['baseColorTexture']['index']]
                blob = glb_path.read_bytes()
                start = 28 + struct.unpack_from('<I',blob,12)[0]
                def view(i):
                    v = glb_json['bufferViews'][i]
                    a = start + v.get('byteOffset',0)
                    return blob[a:a+v['byteLength']]
                image = view(glb_json['images'][tex['source']]['bufferView'])
                assert hashlib.sha256(image).hexdigest() == pi['source_hashes']['swept.png']
                uv = glb_json['accessors'][prim['attributes']['TEXCOORD_0']]
                coords = np.frombuffer(view(uv['bufferView']),dtype='<f4').reshape(-1,2)
                original = np.array(pi['mesh']['uvs']).reshape(-1,2)
                original[:,1]=1-original[:,1]
                assert np.max(np.abs(coords-original))<1e-6
                assert po.data.uv_layers.active
                po.data.calc_tangents()
                assert all(abs(loop.tangent.length-1)<1e-4 for loop in po.data.loops)
        assert pw['unweighted'] == 0 and pw['bad_sum'] == 0 and pw['max_infl'] <= 4 and pw['nonweighted_bone_weights'] == 0, (fixture, pid, pw)
        if pid == 'knee_cloak':
            assert pw['unweighted'] == 0 and pw['max_infl'] <= 4
            node_c = next(n for n in glb_json['nodes'] if n.get('name') == 'Part:knee_cloak')
            assert node_c['extras']['attachment']['socket'] == pi['attachment']['socket']
            prim_c, = glb_json['meshes'][node_c['mesh']]['primitives']
            pbr_c = glb_json['materials'][prim_c['material']]['pbrMetallicRoughness']
            assert 'baseColorTexture' in pbr_c
            assert pi['mesh']['vertex_count'] == 99 and pi['mesh']['triangle_count'] == 160
        imgs = [n for m in po.data.materials if m and m.node_tree for n in m.node_tree.nodes if n.type == 'TEX_IMAGE' and n.image]
        if pid == 'short_swept':
            assert len(imgs)==1 and list(imgs[0].image.size)==[256,512]
        for n in imgs:
            assert n.image.size[0] > 0 and n.image.size[1] > 0
        part_report[pid] = {'verts': len(po.data.vertices), 'polys': len(po.data.polygons),
                            'textures': len(imgs), 'weights': pw}

    sample_errors = {}
    for variant in ['root_motion', 'in_place']:
        action = action_map[f"{ref['animation_id']}__{variant}"]
        set_action(arm, action)
        vrep = {}
        for fi_s, entry in ref['animations'][variant].items():
            fi = int(fi_s)
            bpy.context.scene.frame_set(fi)
            bpy.context.view_layer.update()
            body_expected = expected_world_positions(entry['positions'], rmap)
            bmax, brms = world_error(body, body_expected)
            assert bmax <= args.body_tolerance, (fixture, variant, fi, 'body', bmax)
            preports = {}
            for pid in expected_part_ids:
                po = next(o for o in part_objs if any(m and m.name == f'part_{pid}' for m in o.data.materials))
                pp = entry['parts'][pid]
                w = expected_world_positions(pp)
                pmax, prms = world_error(po, w)
                assert pmax <= args.part_tolerance, (fixture, variant, fi, pid, pmax)
                preports[pid] = {'max_error_m': pmax, 'rms_m': prms}
            # Record root bone pose translation and posed body z bounds.
            root_pose = arm.matrix_world @ arm.pose.bones['las_motion_root'].matrix
            dg = bpy.context.evaluated_depsgraph_get()
            eo = body.evaluated_get(dg); em = eo.to_mesh()
            ws = [eo.matrix_world @ v.co for v in em.vertices]
            zmin = min(p.z for p in ws); zmax = max(p.z for p in ws)
            eo.to_mesh_clear()
            vrep[str(fi)] = {'time_s': entry['time_s'], 'body_max_error_m': bmax, 'body_rms_m': brms,
                             'parts': preports, 'root_pos': [root_pose.translation.x, root_pose.translation.y, root_pose.translation.z],
                             'z_bounds': [zmin, zmax]}
        root0 = np.array(vrep['0']['root_pos']); root29 = np.array(vrep[str(29)]['root_pos'])
        root_travel = float(np.linalg.norm(root29 - root0))
        if variant == 'root_motion':
            assert abs(root_travel - 1.46370554) < 5e-3, (fixture, 'root travel', root_travel)
        else:
            assert root_travel < 1e-3, (fixture, 'in_place root travel', root_travel)
        # Confirm actual animated geometry changes over the cycle (not static).
        z0 = np.array(vrep['0']['root_pos']); zmid = np.array(vrep['15']['root_pos'])
        assert np.linalg.norm(zmid - z0) > 1e-4 or abs(vrep['0']['z_bounds'][1] - vrep['15']['z_bounds'][1]) > 1e-4
        sample_errors[variant] = {'frames': vrep, 'root_travel_m': root_travel}
    reports.append({'fixture': fixture, 'glb_bytes': glb_path.stat().st_size, 'bones': len(actual_bones),
                    'body_vertices': len(body.data.vertices), 'body_polygons': len(body.data.polygons),
                    'masked_body_triangles': expected_masked, 'body_weights': body_w,
                    'images': len(glb_json.get('images', [])), 'materials': len(glb_json.get('materials', [])),
                    'parts': part_report, 'animations': sample_errors})
    print('ANIMATED_GLB_FIXTURE_PASS', fixture, 'body_max', max(max(v['body_max_error_m'] for v in sample_errors[x]['frames'].values()) for x in ['root_motion','in_place']),
          'root_travel', sample_errors['root_motion']['root_travel_m'], 'in_place_root', sample_errors['in_place']['root_travel_m'])

out_path = Path(args.report) if args.report else root / 'animated_glb_verification.json'
out_path.write_text(json.dumps({'status': 'pass', 'fixtures': reports}, indent=2) + '\n')
print('ANIMATED_GLB_VERIFY_PASS', out_path, len(reports), 'fixtures')
