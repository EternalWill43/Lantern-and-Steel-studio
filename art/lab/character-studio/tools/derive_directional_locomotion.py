#!/usr/bin/env python3
"""Derive the phase-aligned directional validation clip set from existing Walking.

This is a deterministic offline transformation of the tracked in-place Mixamo
Walking clip and rig rest matrices. It does not modify source assets and does
not create finished combat motion: outputs are explicitly marked
derived_placeholder_validation so authored directional clips can replace slots.
"""
import gzip, json, math, hashlib
from pathlib import Path
import numpy as np

ROOT = Path(__file__).resolve().parents[4]
BASE_CLIP = ROOT / 'tools/character-studio/assets/animations/mixamo_walking_v1.json.gz'
RIG = ROOT / 'tools/character-studio/assets/rig/las_mixamo_female_v1.json'
OUT = ROOT / 'tools/character-studio/assets/animations/directional_locomotion_derived_v1.json.gz'

# Direction convention: 0=forward (+Y actor-local), 90=right (+X), 180=back, 270=left.
DIRECTIONS = [
    ('locomotion_walk_fwd_v1', 0.0, 'forward_derived'),
    ('locomotion_walk_fr_v1', 45.0, 'front_right_strafe_yaw_derived'),
    ('locomotion_walk_right_v1', 90.0, 'right_strafe_yaw_derived'),
    ('locomotion_walk_br_v1', 135.0, 'back_right_reversed_yaw_derived'),
    ('locomotion_walk_back_v1', 180.0, 'backward_reversed_derived'),
    ('locomotion_walk_bl_v1', 225.0, 'back_left_reversed_yaw_derived'),
    ('locomotion_walk_left_v1', 270.0, 'left_strafe_yaw_derived'),
    ('locomotion_walk_fl_v1', 315.0, 'front_left_strafe_yaw_derived'),
]
# Reversed 30-frame loop contact alignment shift (4/29 cycles measured from foot
# contact windows of the source clip, see tools/animation_studio_verify.js).
REVERSED_PHASE_OFFSET = 4.0 / 29.0
SPINE_COUNTER = [
    ('mixamorig:Spine', 0.45),
    ('mixamorig:Spine1', 0.30),
    ('mixamorig:Spine2', 0.25),
]

def qmul(a, b):
    x1, y1, z1, w1 = a; x2, y2, z2, w2 = b
    return np.array([
        w1*x2 + x1*w2 + y1*z2 - z1*y2,
        w1*y2 - x1*z2 + y1*w2 + z1*x2,
        w1*z2 + x1*y2 - y1*x2 + z1*w2,
        w1*w2 - x1*x2 - y1*y2 - z1*z2,
    ], dtype=float)

def qnorm(q):
    q = np.asarray(q, dtype=float)
    n = np.linalg.norm(q)
    return q / n if n > 1e-20 else np.array([0.0, 0.0, 0.0, 1.0])

def qinv(q):
    q = qnorm(q)
    return np.array([-q[0], -q[1], -q[2], q[3]], dtype=float)

def qaxis(axis, angle):
    a = np.asarray(axis, dtype=float); a = a / np.linalg.norm(a)
    s = math.sin(angle * 0.5)
    return np.array([a[0]*s, a[1]*s, a[2]*s, math.cos(angle * 0.5)], dtype=float)

def mat_to_quat(m):
    # m: 3x3 rotation matrix -> xyzw quaternion
    t = np.trace(m)
    if t > 0:
        s = math.sqrt(t + 1.0) * 2
        w = 0.25 * s; x = (m[2,1]-m[1,2])/s; y = (m[0,2]-m[2,0])/s; z = (m[1,0]-m[0,1])/s
    elif m[0,0] > m[1,1] and m[0,0] > m[2,2]:
        s = math.sqrt(1.0 + m[0,0] - m[1,1] - m[2,2]) * 2
        w = (m[2,1]-m[1,2])/s; x = 0.25*s; y = (m[0,1]+m[1,0])/s; z = (m[0,2]+m[2,0])/s
    elif m[1,1] > m[2,2]:
        s = math.sqrt(1.0 + m[1,1] - m[0,0] - m[2,2]) * 2
        w = (m[0,2]-m[2,0])/s; x = (m[0,1]+m[1,0])/s; y = 0.25*s; z = (m[1,2]+m[2,1])/s
    else:
        s = math.sqrt(1.0 + m[2,2] - m[0,0] - m[1,1]) * 2
        w = (m[1,0]-m[0,1])/s; x = (m[0,2]+m[2,0])/s; y = (m[1,2]+m[2,1])/s; z = 0.25*s
    return qnorm([x,y,z,w])

def main():
    clip = json.loads(gzip.open(BASE_CLIP, 'rt').read())
    spec = json.loads(RIG.read_text())
    joints = spec['joints']; n = len(joints)
    name_to_idx = {j['name']: i for i, j in enumerate(joints)}
    parents = [name_to_idx[j['parent']] if j['parent'] else -1 for j in joints]
    rest_local_q = []
    rest_world_inv_q = []
    for j in joints:
        rl = np.array(j['rest_local'], dtype=float)[:3,:3]
        rw = np.array(j['rest_world'], dtype=float)[:3,:3]
        rest_local_q.append(mat_to_quat(rl))
        rest_world_inv_q.append(qinv(mat_to_quat(rw)))

    def base_pose(frame):
        rot = [[0.0,0.0,0.0,1.0] for _ in range(n)]
        tr = [[0.0,0.0,0.0] for _ in range(n)]
        for name, e in frame['pose'].items():
            idx = name_to_idx[name]
            rot[idx] = qnorm(e['rotation'])
            if 'translation' in e and e['translation'] is not None:
                tr[idx] = list(e['translation'])
        # root translation not used in in-place source; keep zero
        return [np.array(q, dtype=float) for q in rot], tr

    def world_rotations(rot):
        w = [None]*n
        for i in range(n):
            loc = qmul(rest_local_q[i], rot[i])
            w[i] = qmul(w[parents[i]], loc) if parents[i] >= 0 else loc
        return w

    def apply_world(joint_idx, world_delta, rot):
        w = world_rotations(rot)[joint_idx]
        rot[joint_idx] = qnorm(qmul(qmul(qmul(rot[joint_idx], qinv(w)), world_delta), w))

    def derive_frame(src_frame, yaw_deg):
        rot, tr = base_pose(src_frame)
        # Hips yaw + spine counter-rotation distribute twist while keeping upper
        # body facing actor-forward and lower body heading in movement direction.
        yaw = math.radians(yaw_deg)
        apply_world(name_to_idx['mixamorig:Hips'], qaxis([0,0,1], yaw), rot)
        for name, frac in SPINE_COUNTER:
            apply_world(name_to_idx[name], qaxis([0,0,1], -yaw * frac), rot)
        return {
            'rotations': [[float(v) for v in q] for q in rot],
            'translations': [[float(v) for v in t] for t in tr],
        }

    duration = float(clip['frames'][-1]['time'])
    clips = {}
    for clip_id, angle, derivation in DIRECTIONS:
        theta = math.radians(angle)
        front = math.cos(theta) >= -0.25
        if front:
            source_frames = clip['frames']
            # Rotation about +Z maps forward +Y toward -X for positive angles, so
            # actor-local rightward (+X/+90°) requires a negative world-Z yaw.
            yaw_deg = -angle
            phase_offset = 0.0
            reversed_order = False
        else:
            source_frames = list(reversed(clip['frames']))
            # Reversed frames simulate backpedal opposite the lower-body facing.
            yaw_deg = -(angle - 180.0)
            phase_offset = REVERSED_PHASE_OFFSET
            reversed_order = True
        frames = []
        for fi, src in enumerate(source_frames):
            pose = derive_frame(src, yaw_deg)
            frames.append({
                'time': float(clip['frames'][fi]['time']),
                'rotations': pose['rotations'],
                'translations': pose['translations'],
            })
        clips[clip_id] = {
            'clip_id': clip_id,
            'direction_deg': angle,
            'derivation': derivation,
            'status': 'derived_placeholder_validation',
            'phase_offset_cycles': phase_offset,
            'reversed_frame_order': reversed_order,
            'yaw_offset_deg': yaw_deg,
            'duration_s': duration,
            'joint_count': n,
            'frames': frames,
        }
    out = {
        'schema_version': 1,
        'clip_set_id': 'walking_directional_derived_v1',
        'status': 'derived_placeholder_validation',
        'description': 'Eight phase-aligned directional validation cycles procedurally derived from existing tracked Mixamo Walking in-place clip. These are placeholder cycles for architecture/contact validation, not finished combat animations. Replace slots with authored clips as available.',
        'source_clip': 'mixamo_walking',
        'source_sha256': hashlib.sha256(BASE_CLIP.read_bytes()).hexdigest(),
        'direction_convention': '0=forward(+Y actor-local), 90=right(+X), 180=back, 270=left; angle=atan2(vx,vy)',
        'cycle_duration_s': duration,
        'stride_length_m': 1.46370554,
        'reversed_phase_offset_cycles': REVERSED_PHASE_OFFSET,
        'spine_counter_fractions': [list(x) for x in SPINE_COUNTER],
        'clips': clips,
    }
    raw = json.dumps(out, separators=(',', ':')).encode()
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with gzip.open(OUT, 'wb', compresslevel=9) as f:
        f.write(raw)
    print('WROTE', OUT, 'raw', len(raw), 'gz', OUT.stat().st_size)

if __name__ == '__main__':
    main()
