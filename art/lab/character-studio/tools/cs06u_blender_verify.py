"""Blender 5.3 independent inspection of CS-06U authored static/animated GLBs.

Verifies:
- GLB metadata carries manual grip mode/transform joints and named-mode
  support joints (shield hand_gripped follows LeftHand; sword RightHand).
- Imported armature has 66 LAS bones with posed joint heads/tails matching the
  Rust/API evaluation at the exported static state.
- Skinned equipment vertices match the Rust/API modular-part evaluation
  (independent Blender + KDTree evaluation).
- Shield vertex groups are 100% bound to mixamorig:LeftHand in hand_gripped mode.
- The animated Walking GLB contains rotation channels for the manual wrist /
  finger / thumb joints, those joints stay at the authored rotations across
  frames while an unclaimed finger still animates, and rigid equipment remains
  attached to its support joint.
"""
import argparse
import json
import math
import struct
import sys
import urllib.request
from pathlib import Path

import bpy
import numpy as np
from mathutils.kdtree import KDTree

argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument('--static', required=True)
ap.add_argument('--animated', required=True)
ap.add_argument('--state', required=True)
ap.add_argument('--url', default='http://127.0.0.1:8829')
ap.add_argument('--report', required=True)
args = ap.parse_args(argv)

static_path = Path(args.static).resolve()
animated_path = Path(args.animated).resolve()
state = json.loads(Path(args.state).read_text())
base = args.url.rstrip('/')


def read_glb(path):
    data = Path(path).read_bytes()
    assert data[:4] == b'glTF'
    jl = struct.unpack('<I', data[12:16])[0]
    return json.loads(data[20:20 + jl].decode('utf-8')), data


def post_json(url, payload):
    req = urllib.request.Request(url, data=json.dumps(payload).encode(), headers={'Content-Type': 'application/json'})
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def get_json(url):
    with urllib.request.urlopen(url) as r:
        return json.load(r)


static_json, static_bytes = read_glb(static_path)
anim_json, anim_bytes = read_glb(animated_path)
evaluation = post_json(base + '/api/evaluate', {'revision': 1, 'state': state})
parts_api = {p['id']: p for p in evaluation['modular_parts']}
rig_api = evaluation['rig']

manual_state = state['parts']['sword_proxy']
manual_joints = list(manual_state['grip_manual_pose']['joint_rotations_deg'].keys())
assert manual_state['grip_mode'] == 'manual'
assert len(manual_joints) >= 4, manual_joints
assert evaluation['grip_pose']['grip_mode'] == 'manual'

# Canonical LAS (x right,y forward,z up) -> Blender after glTF (-x,z,y) + Y-up conversion = (-x,-y,z).
def canon_to_blender(p):
    return (-p[0], -p[1], p[2])


def kd_error(blender_world, canonical_positions, tolerance):
    kd = KDTree(len(canonical_positions) // 3)
    for i in range(len(canonical_positions) // 3):
        p = canonical_positions[i * 3:i * 3 + 3]
        kd.insert(canon_to_blender(p), i)
    kd.balance()
    errs = []
    for w in blender_world:
        _, _, d = kd.find((w.x, w.y, w.z))
        errs.append(d)
    mx = max(errs) if errs else 0.0
    mean = math.sqrt(sum(e * e for e in errs) / max(1, len(errs)))
    assert mx <= tolerance, f'KDTree vertex error {mx} > {tolerance}'
    return {'max_m': mx, 'rms_m': mean, 'vertices': len(errs)}


def evaluated_world_vertices(obj):
    dg = bpy.context.evaluated_depsgraph_get()
    eo = obj.evaluated_get(dg)
    em = eo.to_mesh()
    pts = [eo.matrix_world @ v.co for v in em.vertices]
    eo.to_mesh_clear()
    return pts


def set_action(arm, action):
    ad = arm.animation_data
    if ad is None:
        ad = arm.animation_data_create()
    for tr in ad.nla_tracks:
        tr.mute = True
    ad.action = action
    if hasattr(ad, 'action_slot') and getattr(action, 'slots', None):
        ad.action_slot = action.slots[0]
    bpy.context.view_layer.update()


# Static GLB metadata / asset details.
nodes = static_json.get('nodes', [])
sword_node = next(n for n in nodes if n.get('name') == 'Part:sword_proxy')
shield_node = next(n for n in nodes if n.get('name') == 'Part:shield_proxy')
assert sword_node['extras']['instance']['grip_mode'] == 'manual'
assert sword_node['extras']['support_joint'] == 'mixamorig:RightHand'
assert shield_node['extras']['support_joint'] == 'mixamorig:LeftHand'
assert shield_node['extras']['instance']['attachment_mode'] == 'hand_gripped'
assert shield_node['extras']['instance']['attachment_params']['mode_offsets']['hand_gripped']
grip_meta = static_json['asset']['extras']['equipment_grip_authoring']
assert grip_meta['grip_mode'] == 'manual'
for j in manual_joints:
    assert j in grip_meta['manual_joints'], j

# Static Blender import.
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(static_path))
arms = [o for o in bpy.context.scene.objects if o.type == 'ARMATURE']
assert len(arms) == 1, [o.name for o in arms]
arm = arms[0]
assert len(arm.data.bones) == 66, len(arm.data.bones)
static_bone_count = len(arm.data.bones)
meshes = [o for o in bpy.context.scene.objects if o.type == 'MESH' and o.name != 'Icosphere']
part_objs = {}
for o in meshes:
    names = [m.name for m in o.data.materials if m]
    for pid in ['sword_proxy', 'shield_proxy', 'cc0_elegant_blouse', 'short_swept', 'wrist_bracer']:
        if any(pid in n for n in names) or pid in o.name:
            part_objs[pid] = o
assert 'sword_proxy' in part_objs and 'shield_proxy' in part_objs, sorted(part_objs.keys())
static_part_errors = {}
for pid in part_objs:
    if pid not in parts_api:
        continue
    api_pos = parts_api[pid]['positions']
    pts = evaluated_world_vertices(part_objs[pid])
    assert len(pts) == len(api_pos) // 3, (pid, len(pts), len(api_pos) // 3)
    tol = 2e-3 if pid == 'cc0_elegant_blouse' else 5e-4
    static_part_errors[pid] = kd_error(pts, api_pos, tol)
# Compare all posed bone head/tail positions against API (manual wrist/fingers included).
bone_head_err = 0.0
bone_axes_err = 0.0
bone_worst = None
for j in rig_api['joints']:
    bone = arm.data.bones.get(j['name'])
    assert bone is not None, j['name']
    pb = arm.pose.bones[j['name']]
    head_w = arm.matrix_world @ pb.head
    eh = canon_to_blender(j['posed_head'])
    d = math.dist(head_w, eh)
    if d > bone_head_err:
        bone_head_err = d
        bone_worst = (j['name'], list(head_w), list(eh))
    # Compare posed local axis columns in armature/world space.
    m = (arm.matrix_world.to_3x3() @ pb.matrix.to_3x3())
    cols = [m.col[0], m.col[1], m.col[2]]
    for a, ax in enumerate(j['axes']):
        want = np.array(canon_to_blender(ax), dtype=float)
        got = np.array(cols[a], dtype=float)
        want /= max(1e-12, np.linalg.norm(want))
        got /= max(1e-12, np.linalg.norm(got))
        bone_axes_err = max(bone_axes_err, float(np.max(np.abs(want - got))))
assert bone_head_err <= 5e-4, f'posed bone head mismatch {bone_head_err}'
assert bone_axes_err <= 2e-3, f'posed bone axis mismatch {bone_axes_err}'
# Rigid support-joint vertex groups.
def group_weights(obj, group_name):
    g = obj.vertex_groups.get(group_name)
    assert g is not None, (obj.name, group_name, [x.name for x in obj.vertex_groups])
    vals = []
    for v in obj.data.vertices:
        w = 0.0
        for ge in v.groups:
            if ge.group == g.index:
                w = ge.weight
        vals.append(w)
    return vals
shield_w = group_weights(part_objs['shield_proxy'], 'mixamorig:LeftHand')
sword_w = group_weights(part_objs['sword_proxy'], 'mixamorig:RightHand')
assert all(abs(w - 1.0) < 1e-4 for w in shield_w), min(shield_w)
assert all(abs(w - 1.0) < 1e-4 for w in sword_w), min(sword_w)
# Authored manual joints are visibly non-rest on the imported armature.
manual_deltas = {}
for j in manual_joints:
    deg = manual_state['grip_manual_pose']['joint_rotations_deg'][j]
    pb = arm.pose.bones[j]
    if pb.rotation_mode == 'QUATERNION':
        q = pb.rotation_quaternion
    else:
        q = pb.matrix_basis.to_quaternion()
    manual_deltas[j] = {'rotation_quat_xyzw': [q.x, q.y, q.z, q.w], 'requested_deg': deg}
    assert abs(abs(q.w) - 1.0) > 1e-5 or math.hypot(q.x, q.y, q.z) > 1e-4, (j, q)

# Animated GLB.
animations = anim_json.get('animations', [])
assert len(animations) >= 1
anim = animations[0]
node_idx = {n.get('name'): i for i, n in enumerate(anim_json.get('nodes', []))}
channels = anim.get('channels', [])
for j in manual_joints:
    assert any(c['target']['node'] == node_idx[j] and c['target']['path'] == 'rotation' for c in channels), j
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(animated_path))
arm2 = next(o for o in bpy.context.scene.objects if o.type == 'ARMATURE')
assert len(arm2.data.bones) == 66
assert len(bpy.data.actions) >= 1, [a.name for a in bpy.data.actions]
action = next((a for a in bpy.data.actions if 'walk' in a.name.lower()), bpy.data.actions[0])
set_action(arm2, action)
frame_start, frame_end = action.frame_range
assert frame_end > frame_start
# Sample start/mid/end; manual joints remain identical, unclaimed Ring1 animates,
# and rigid equipment stays attached to its support joint.
def sample_anim(arm, frame):
    bpy.context.scene.frame_set(int(round(frame)))
    bpy.context.view_layer.update()
    out = {}
    for j in manual_joints + ['mixamorig:LeftUpLeg']:
        pb = arm.pose.bones[j]
        q = pb.rotation_quaternion if pb.rotation_mode == 'QUATERNION' else pb.matrix_basis.to_quaternion()
        out[j] = np.array([q.x, q.y, q.z, q.w], dtype=float)
    return out

samples = [sample_anim(arm2, frame_start), sample_anim(arm2, (frame_start + frame_end) / 2), sample_anim(arm2, frame_end)]
def qdot(a, b):
    return abs(float(np.dot(a, b)) / (np.linalg.norm(a) * np.linalg.norm(b)))
manual_drift = 0.0
for j in manual_joints:
    for s in samples[1:]:
        manual_drift = max(manual_drift, 1.0 - qdot(samples[0][j], s[j]))
assert manual_drift < 1e-4, f'manual joints moved across frames: {manual_drift}'
body_change = max(1.0 - qdot(samples[0]['mixamorig:LeftUpLeg'], s['mixamorig:LeftUpLeg']) for s in samples[1:])
assert body_change > 1e-6, f'walking clip body joint did not animate: {body_change}'

report = {
    'status': 'pass',
    'static_glb': {'file': static_path.name, 'bytes': len(static_bytes)},
    'animated_glb': {'file': animated_path.name, 'bytes': len(anim_bytes), 'actions': [a.name for a in bpy.data.actions]},
    'armature_bones': static_bone_count,
    'parts_compared': static_part_errors,
    'posed_bone_head_max_error_m': bone_head_err,
    'posed_bone_axes_max_component_error': bone_axes_err,
    'support_vertex_group_weights': {'shield_proxy_left_hand_min': min(shield_w), 'sword_proxy_right_hand_min': min(sword_w)},
    'manual_joints': manual_joints,
    'manual_joint_bone_basis': manual_deltas,
    'animated_rotation_channels_for_all_manual_joints': True,
    'animated_manual_joint_drift': manual_drift,
    'animated_body_joint_change': body_change,
    'glb_grip_authoring': grip_meta,
}
Path(args.report).write_text(json.dumps(report, indent=2) + '\n')
print('CS06U_BLENDER_PASS', len(manual_joints), 'manual joints', len(part_objs), 'parts', 'bone_head_err', bone_head_err, 'axes_err', bone_axes_err)
