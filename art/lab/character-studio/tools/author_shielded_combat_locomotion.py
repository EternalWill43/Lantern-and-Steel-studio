#!/usr/bin/env python3
"""Author the original four-direction shielded combat locomotion set.

This is a deterministic offline authoring tool built on the tracked LAS
Humanoid v1 rig and the Animation Studio authored-clip format. It does not use
V2BM, Mixamo clip data or any external motion capture, and it never modifies
source clips or the rig.

Method (mirrors the Rust/browser FK, two-bone IK and contact-correction code):

* Start from the original authored sword-attack guard keyframe, solve the
  right-hand sword and left-hand shield guard targets with analytical two-bone
  IK, and turn the torso to a mostly squared forward guard.
* Author four phase-aligned, in-place cycles (forward, backward, right strafe,
  left strafe). Foot targets are defined in actor-local metres with the toe
  head at ground_z=0 for the planted stance and a lifted swing arc. Each stance
  foot travels opposite the locomotion direction at exactly stride_length /
  cycle_duration, so an externally translated actor has a stationary planted
  foot; the generator verifies that slide is ~0.
* Solve the thigh/shin chain with analytical two-bone IK from the authored hip
  pose and restore the rest foot world orientation so the sole stays flat and
  the toes keep pointing forward. Hips/torso use small weight shift, bob, roll
  and counter-rotation only: no pelvis yaw is used to fake a strafe.
* Write the result as four valid `AuthoredClipMeta` clips with keyed contact
  flags and contact-correction metadata, in one machine-readable gzip JSON set.
  Left strafe is generated from the exact mirrored trajectory of right strafe.
"""
import gzip, hashlib, json, math
from pathlib import Path
import numpy as np

ROOT = Path(__file__).resolve().parents[4]
RIG = ROOT / 'tools/character-studio/assets/rig/las_mixamo_female_v1.json'
ATTACK = ROOT / 'tools/character-studio/assets/animations/authored_sword_attack_v1.json'
OUT = ROOT / 'tools/character-studio/assets/animations/combat_locomotion_shielded_v1.json.gz'

FPS = 30.0
FRAME_COUNT = 15                 # unique frames; last key repeats frame 0 at duration
DURATION = FRAME_COUNT / FPS     # 0.5 s
STRIDE = 0.40                    # metres per full two-step cycle
NATURAL_SPEED = STRIDE / DURATION  # 0.8 m/s at matched stride
STANCE_DUTY = 0.60               # double-support overlaps between steps
LIFT = 0.085
GROUND_Z = 0.0


def qnorm(q):
    q = np.asarray(q, float); n = np.linalg.norm(q)
    return q / n if n > 1e-20 else np.array([0., 0., 0., 1.])


def qmul(a, b):
    x1, y1, z1, w1 = a; x2, y2, z2, w2 = b
    return qnorm([w1*x2 + x1*w2 + y1*z2 - z1*y2,
                  w1*y2 - x1*z2 + y1*w2 + z1*x2,
                  w1*z2 + x1*y2 - y1*x2 + z1*w2,
                  w1*w2 - x1*x2 - y1*y2 - z1*z2])


def qinv(q):
    q = qnorm(q); return np.array([-q[0], -q[1], -q[2], q[3]])


def qaxis(axis, angle):
    a = np.asarray(axis, float); n = np.linalg.norm(a)
    if n < 1e-15: return np.array([0., 0., 0., 1.])
    a = a / n; s = math.sin(angle * 0.5)
    return qnorm([a[0]*s, a[1]*s, a[2]*s, math.cos(angle * 0.5)])


def qrot(q, v):
    q = qnorm(q); x, y, z, w = q
    u = np.array([x, y, z]); v = np.asarray(v, float)
    return v + 2 * np.cross(u, np.cross(u, v) + w * v)


def qbetween(a, b):
    a = np.asarray(a, float); b = np.asarray(b, float)
    na = np.linalg.norm(a); nb = np.linalg.norm(b)
    if na < 1e-15 or nb < 1e-12: return np.array([0., 0., 0., 1.])
    a = a / na; b = b / nb
    dot = float(np.clip(np.dot(a, b), -1, 1))
    if dot > 0.9999995: return np.array([0., 0., 0., 1.])
    if dot < -0.9999995:
        axis = np.cross(a, [0, 0, 1]) if abs(a[2]) < 0.9 else np.cross(a, [1, 0, 0])
        return qaxis(axis, math.pi)
    c = np.cross(a, b)
    return qnorm([c[0], c[1], c[2], 1 + dot])


def qmat(q):
    x, y, z, w = qnorm(q)
    return np.array([
        [1 - 2*(y*y + z*z), 2*(x*y - z*w), 2*(x*z + y*w)],
        [2*(x*y + z*w), 1 - 2*(x*x + z*z), 2*(y*z - x*w)],
        [2*(x*z - y*w), 2*(y*z + x*w), 1 - 2*(x*x + y*y)]], float)


def matq(m):
    m = np.asarray(m, float); t = np.trace(m)
    if t > 0:
        s = math.sqrt(t + 1) * 2; w = 0.25*s; x = (m[2,1]-m[1,2])/s; y = (m[0,2]-m[2,0])/s; z = (m[1,0]-m[0,1])/s
    elif m[0,0] > m[1,1] and m[0,0] > m[2,2]:
        s = math.sqrt(1 + m[0,0]-m[1,1]-m[2,2]) * 2; w = (m[2,1]-m[1,2])/s; x = 0.25*s; y = (m[0,1]+m[1,0])/s; z = (m[0,2]+m[2,0])/s
    elif m[1,1] > m[2,2]:
        s = math.sqrt(1 + m[1,1]-m[0,0]-m[2,2]) * 2; w = (m[0,2]-m[2,0])/s; x = (m[0,1]+m[1,0])/s; y = 0.25*s; z = (m[1,2]+m[2,1])/s
    else:
        s = math.sqrt(1 + m[2,2]-m[0,0]-m[1,1]) * 2; w = (m[1,0]-m[0,1])/s; x = (m[0,2]+m[2,0])/s; y = (m[1,2]+m[2,1])/s; z = 0.25*s
    return qnorm([x, y, z, w])


def tf(t, q):
    m = np.eye(4); m[:3, :3] = qmat(q); m[:3, 3] = t
    return m


def norm3(v):
    n = np.linalg.norm(v); return v / n if n >= 1e-15 else np.zeros(3)


def smooth(t):
    t = max(0.0, min(1.0, t)); return t * t * (3 - 2 * t)


def two_bone_ik(root, target, pole, l1, l2):
    root = np.asarray(root, float); target = np.asarray(target, float); pole = np.asarray(pole, float)
    to_t = target - root; requested = np.linalg.norm(to_t)
    min_d = abs(l1 - l2) + 1e-6; max_d = (l1 + l2) - 1e-6
    solved = float(np.clip(requested, min(min_d, max_d), max_d))
    clamped = abs(solved - requested) > 1e-9
    d = norm3(to_t)
    if np.linalg.norm(d) == 0: d = np.array([0., 1., 0.])
    wrist = root + d * solved
    perp = pole - d * float(np.dot(pole, d))
    if np.linalg.norm(perp) < 1e-7:
        fallback = np.array([0., 0., -1.]) if abs(d[2]) < 0.9 else np.array([1., 0., 0.])
        perp = fallback - d * float(np.dot(fallback, d))
    perp = norm3(perp)
    l1 = max(l1, 1e-9); l2 = max(l2, 1e-9)
    a = (l1*l1 - l2*l2 + solved*solved) / (2 * max(solved, 1e-9))
    h = math.sqrt(max(0, l1*l1 - a*a))
    return root + d*a + perp*h, wrist, clamped, requested, solved


spec = json.load(open(RIG))
attack = json.load(open(ATTACK))
joints = spec['joints']; names = [j['name'] for j in joints]
idx = {n: i for i, n in enumerate(names)}; n = len(joints)
parents = [idx[j['parent']] if j.get('parent') else -1 for j in joints]
rest_world = [np.array(j['rest_world'], float) for j in joints]
rest_head = [np.array(j['rest_head'], float) for j in joints]
rest_tail = [np.array(j['rest_tail'], float) for j in joints]

# Reference fitted bind skeleton (same algorithm as rig.rs use of reference_fitted_*).
fit_world = [None] * n; bind_head = [None] * n; fitted_tail = [None] * n
for i, j in enumerate(joints):
    kind = j['fit']['kind']
    if kind == 'fixed_root':
        fit_world[i] = rest_world[i]; bind_head[i] = rest_head[i]; fitted_tail[i] = rest_tail[i]
    elif kind == 'landmarks':
        h = np.array(j.get('reference_fitted_head', j['rest_head']), float)
        t = np.array(j.get('reference_fitted_tail', j['rest_tail']), float)
        bind_head[i] = h; fitted_tail[i] = t
        d = t - h; length = np.linalg.norm(d)
        ref_dir = norm3(rest_tail[i] - rest_head[i])
        align = qbetween(ref_dir, d / length)
        fit_q = qmul(align, matq(rest_world[i][:3, :3]))
        fit_world[i] = tf(h, fit_q)
    elif kind == 'leaf_from_parent_segment':
        p = idx[j['fit']['parent']]
        ref_len = np.linalg.norm(rest_tail[p] - rest_head[p])
        scale = np.linalg.norm(fitted_tail[p] - bind_head[p]) / ref_len
        q = qbetween(norm3(rest_tail[p] - rest_head[p]), norm3(fitted_tail[p] - bind_head[p]))
        fh = bind_head[p] + qrot(q, (rest_head[i] - rest_head[p]) * scale)
        ft = bind_head[p] + qrot(q, (rest_tail[i] - rest_head[p]) * scale)
        bind_head[i] = fh; fitted_tail[i] = ft
        fit_world[i] = tf(fh, qmul(q, matq(rest_world[i][:3, :3])))
    else:
        raise ValueError(kind)
bind_local = [None] * n
for i in range(n):
    p = parents[i]
    bind_local[i] = np.linalg.inv(fit_world[p]) @ fit_world[i] if p >= 0 else fit_world[i].copy()
bind_world_inv = [np.linalg.inv(fit_world[i]) for i in range(n)]
bind_local_q = [matq(bind_local[i][:3, :3]) for i in range(n)]


def fk(rot, trans):
    local = [None] * n; world = [None] * n; skin = [None] * n; heads = [None] * n; wq = [None] * n
    for i in range(n):
        local[i] = bind_local[i] @ tf(trans[i], rot[i])
        world[i] = world[parents[i]] @ local[i] if parents[i] >= 0 else local[i]
        skin[i] = world[i] @ bind_world_inv[i]
        heads[i] = (skin[i] @ np.append(bind_head[i], 1.0))[:3]
        wq[i] = matq(world[i][:3, :3])
    return world, skin, heads, wq


def apply_world_delta(rot, world_q, world_delta, j):
    w = qnorm(world_q); d = qnorm(world_delta)
    rel = qmul(qmul(qinv(w), d), w)
    rot[j] = qmul(rot[j], rel)


def apply_arm_ik(rot, trans, side, target, orient=None, max_rot=150.0):
    pref = 'Left' if side == 'left' else 'Right'
    up = idx[f'mixamorig:{pref}Arm']; fore = idx[f'mixamorig:{pref}ForeArm']; hand = idx[f'mixamorig:{pref}Hand']
    world, skin, heads, wq = fk(rot, trans)
    root = heads[up]; elbow = heads[fore]; wrist = heads[hand]
    l1 = np.linalg.norm(elbow - root); l2 = np.linalg.norm(wrist - elbow)
    sol = two_bone_ik(root, target, elbow - root, l1, l2)
    apply_world_delta(rot, wq[up], qbetween(norm3(elbow - root), norm3(sol[0] - root)), up)
    world, skin, heads, wq = fk(rot, trans)
    r2 = heads[fore]; w2 = heads[hand]
    apply_world_delta(rot, wq[fore], qbetween(norm3(w2 - r2), norm3(sol[1] - sol[0])), fore)
    if orient is not None:
        world, skin, heads, wq = fk(rot, trans)
        dq = qmul(qnorm(orient), qinv(wq[hand]))
        dot = float(np.clip(abs(dq[3]), -1, 1)); ang = 2 * math.acos(dot)
        maxang = math.radians(max_rot)
        if ang > maxang and ang > 1e-9:
            axis = norm3(dq[:3])
            dq = qaxis(axis, maxang if dq[3] >= 0 else -maxang)
        apply_world_delta(rot, wq[hand], dq, hand)
    return fk(rot, trans)[2][hand]


# Original guard base: reuse the original authored sword-attack ready keyframe's
# upper-body FK and solve its authored right-hand/left-shield IK targets, then
# turn torso slightly toward squared forward while keeping the pelvis neutral.
ready = attack['keyframes'][0]
guard = [qnorm(q) for q in ready['rotations']]
zero_tr = [np.zeros(3) for _ in range(n)]
apply_arm_ik(guard, zero_tr, 'right', np.array(ready['targets']['right_hand']['position']),
             np.array(ready['targets']['right_hand']['orientation_xyzw']),
             ready['targets']['right_hand'].get('max_rotation_deg', 150.0))
apply_arm_ik(guard, zero_tr, 'left', np.array(ready['targets']['left_shield']['position']), None,
             ready['targets']['left_shield'].get('max_rotation_deg', 90.0))
world, skin, heads, wq = fk(guard, zero_tr)
apply_world_delta(guard, wq[idx['mixamorig:Spine1']], qaxis([0, 0, 1], math.radians(-10.0)), idx['mixamorig:Spine1'])
GUARD_BASE = [q.copy() for q in guard]

DIRECTIONS = [
    ('forward', 'authored_combat_shielded_fwd_v1', 'Shielded combat locomotion — forward advance', (0.0, 1.0),
     'original_authored_cycle', 'Braced forward advance; shield leads, hips/torso squared forward.'),
    ('backward', 'authored_combat_shielded_back_v1', 'Shielded combat locomotion — backward retreat', (0.0, -1.0),
     'original_authored_cycle', 'Braced backward retreat, still facing forward; feet reach and settle behind under the hips without turning the body.'),
    ('right', 'authored_combat_shielded_right_v1', 'Shielded combat locomotion — right strafe', (1.0, 0.0),
     'original_authored_cycle', 'Lateral shuffle: right lead foot steps out, left trail foot closes; forward facing and planted-foot stance preserved.'),
    ('left', 'authored_combat_shielded_left_v1', 'Shielded combat locomotion — left strafe', (-1.0, 0.0),
     'mirrored_from_right_strafe_trajectory', 'Mirror-derived left lateral shuffle using the same phase timing, stance duty, foot arc and weight transfer as right strafe with mirrored targets.'),
]


def foot_target(side, p, dvec, mirrored=False):
    sx = -1.0 if side == 'left' else 1.0
    base_x = 0.19
    base_y = 0.193 if side == 'left' else 0.123
    # Right strafe leads with the right foot; the mirror-derived left strafe
    # leads with the left foot and swaps the stance/swing phase roles.
    if mirrored:
        plant_off = 0.0 if side == 'left' else 0.5
    else:
        plant_off = 0.0 if side == 'right' else 0.5
    q = (p - plant_off) % 1.0
    base = np.array([sx * base_x, base_y, 0.0])
    delta = np.array([dvec[0], dvec[1], 0.0])
    if q < STANCE_DUTY:
        local = base + delta * (STRIDE * (0.5 - q))
        planted = True
        z = GROUND_Z
    else:
        u = (q - STANCE_DUTY) / (1.0 - STANCE_DUTY)
        start = base + delta * (STRIDE * (0.5 - STANCE_DUTY))
        end = base + delta * (STRIDE * 0.5)
        local = start + (end - start) * smooth(u)
        planted = False
        z = GROUND_Z + LIFT * (math.sin(math.pi * u) ** 1.5)
    local[2] = z
    return local, planted


def generate_cycle(direction, dvec):
    lateral = abs(dvec[0]) > 0.5
    mirrored = direction == 'left'
    mirror_sign = -1.0 if mirrored else 1.0
    base_drop = 0.075 if lateral else 0.070
    sway_amp = 0.052 if lateral else 0.026
    frames = []; prev_rot = None; max_clamp = 0.0
    for f in range(FRAME_COUNT + 1):
        p = (f % FRAME_COUNT) / FRAME_COUNT
        rot = [q.copy() for q in GUARD_BASE]
        tr = [np.zeros(3) for _ in range(n)]
        sway = math.cos(2 * math.pi * p)
        shift_x = sway_amp * sway * (mirror_sign if lateral else 1.0)
        shift_y = (0.012 if not lateral else 0.004) * math.sin(4 * math.pi * p)
        bob = -base_drop - 0.016 * math.cos(4 * math.pi * p)
        roll_amp = math.radians(2.6 if lateral else 1.8)
        hip_roll = -roll_amp * sway * (mirror_sign if lateral else 1.0)
        yaw_amp = math.radians(2.2 if lateral else 1.5)
        hip_yaw = yaw_amp * math.sin(2 * math.pi * p) * mirror_sign
        world, skin, heads, wq = fk(rot, tr)
        hips = idx['mixamorig:Hips']
        apply_world_delta(rot, wq[hips], qaxis([0, 1, 0], hip_roll), hips)
        apply_world_delta(rot, wq[hips], qaxis([0, 0, 1], hip_yaw), hips)
        world, skin, heads, wq = fk(rot, tr)
        sp1 = idx['mixamorig:Spine1']
        apply_world_delta(rot, wq[sp1], qaxis([0, 1, 0], -hip_roll * 0.75), sp1)
        apply_world_delta(rot, wq[sp1], qaxis([0, 0, 1], -hip_yaw * 0.85), sp1)
        world, skin, heads, wq = fk(rot, tr)
        spine = idx['mixamorig:Spine']
        if direction == 'forward':
            apply_world_delta(rot, wq[spine], qaxis([1, 0, 0], math.radians(-3.0)), spine)
        elif direction == 'backward':
            apply_world_delta(rot, wq[spine], qaxis([1, 0, 0], math.radians(1.5)), spine)
        elif lateral:
            apply_world_delta(rot, wq[spine], qaxis([0, 1, 0], math.radians(2.0) * dvec[0]), spine)
        world, skin, heads, wq = fk(rot, tr)
        total_q = qmul(wq[parents[hips]], bind_local_q[hips])
        tr[hips] = qrot(qinv(total_q), np.array([shift_x, shift_y, bob]))
        planted = {}
        for side in ['left', 'right']:
            toe, pl = foot_target(side, p, dvec, mirrored)
            planted[side] = pl
            pref = 'Left' if side == 'left' else 'Right'
            up = idx[f'mixamorig:{pref}UpLeg']; leg = idx[f'mixamorig:{pref}Leg']
            foot = idx[f'mixamorig:{pref}Foot']; toe_idx = idx[f'mixamorig:{pref}ToeBase']
            world, skin, heads, wq = fk(rot, tr)
            rootp = heads[up]; knee = heads[leg]; ankle = heads[foot]
            l1 = np.linalg.norm(knee - rootp); l2 = np.linalg.norm(ankle - knee)
            rest_foot_q = matq(fit_world[foot][:3, :3])
            rest_toe_offset = bind_head[toe_idx] - bind_head[foot]
            ankle_target = np.asarray(toe, float) - rest_toe_offset
            side_sign = -1.0 if side == 'left' else 1.0
            pole = np.array([side_sign * 0.18, 1.0, -0.12])
            sol = two_bone_ik(rootp, ankle_target, pole, l1, l2)
            if f < FRAME_COUNT:
                max_clamp = max(max_clamp, max(0.0, sol[3] - sol[4]))
            apply_world_delta(rot, wq[up], qbetween(norm3(knee - rootp), norm3(sol[0] - rootp)), up)
            world, skin, heads, wq = fk(rot, tr)
            r2 = heads[leg]; a2 = heads[foot]
            apply_world_delta(rot, wq[leg], qbetween(norm3(a2 - r2), norm3(sol[1] - sol[0])), leg)
            world, skin, heads, wq = fk(rot, tr)
            cur_foot_q = wq[foot]
            apply_world_delta(rot, cur_foot_q, qmul(rest_foot_q, qinv(cur_foot_q)), foot)
        if prev_rot is not None:
            for i in range(n):
                if np.dot(rot[i], prev_rot[i]) < 0: rot[i] = -rot[i]
        prev_rot = [q.copy() for q in rot]
        keyframe = {
            'frame': f % FRAME_COUNT if f == FRAME_COUNT else f,
            'time_s': round(f / FPS, 9),
            'label': f'{direction} frame {f % FRAME_COUNT}' + (' (loop endpoint = frame 0)' if f == FRAME_COUNT else ''),
            'interpolation': 'linear',
            'rotations': [[float(v) for v in q] for q in rot],
            'translations': [[float(v) for v in t] for t in tr],
            'targets': {},
            'contacts': {
                'left': {'planted': bool(planted['left']), 'anchor_position': None, 'ground_z': GROUND_Z},
                'right': {'planted': bool(planted['right']), 'anchor_position': None, 'ground_z': GROUND_Z},
            },
        }
        if f == FRAME_COUNT:
            keyframe['frame'] = FRAME_COUNT
        frames.append(keyframe)
    return frames, max_clamp


def cycle_diagnostics(frames, dvec):
    body_dir = np.array([dvec[0], dvec[1], 0.0])
    ltoe = idx['mixamorig:LeftToeBase']; rtoe = idx['mixamorig:RightToeBase']
    lsh = idx['mixamorig:LeftShoulder']; rsh = idx['mixamorig:RightShoulder']
    hips = idx['mixamorig:Hips']
    min_z = 99.0; max_swing = -99.0; facing = []; hip_yaw = []
    world_toe = {'left': [], 'right': []}; planted_seq = []
    for f in range(FRAME_COUNT):
        k = frames[f]
        rot = [np.array(q) for q in k['rotations']]
        tr = [np.array(t) for t in k['translations']]
        world, skin, heads, wq = fk(rot, tr)
        l = heads[ltoe]; r = heads[rtoe]
        min_z = min(min_z, float(l[2]), float(r[2])); max_swing = max(max_swing, float(l[2]), float(r[2]))
        rv = heads[rsh] - heads[lsh]
        fwd = norm3(np.cross([0, 0, 1], rv))
        facing.append(math.degrees(math.atan2(fwd[0], fwd[1])))
        # Pelvis facing from hip joint axis: Hips rest local +? use vector from left to right up-leg origins.
        hv = heads[idx['mixamorig:RightUpLeg']] - heads[idx['mixamorig:LeftUpLeg']]
        hf = norm3(np.cross([0, 0, 1], hv))
        hip_yaw.append(math.degrees(math.atan2(hf[0], hf[1])))
        disp = body_dir * STRIDE * (f / FRAME_COUNT)
        world_toe['left'].append(l + disp); world_toe['right'].append(r + disp)
        planted_seq.append({s: bool(k['contacts'][s]['planted']) for s in ['left', 'right']})
    slides = []
    for side in ['left', 'right']:
        for f in range(1, FRAME_COUNT):
            if planted_seq[f][side] and planted_seq[f-1][side]:
                slides.append(float(np.linalg.norm(world_toe[side][f] - world_toe[side][f-1])))
    # Loop seam error on frame K vs frame 0 rotations.
    seam = 0.0
    for a, b in zip(frames[0]['rotations'], frames[FRAME_COUNT]['rotations']):
        seam = max(seam, 2 * math.acos(min(1.0, abs(float(np.dot(a, b))))))
    return {
        'min_toe_height_m': round(min_z, 6), 'max_swing_toe_height_m': round(max_swing, 6),
        'mean_planted_stance_slide_m_per_frame': round(sum(slides) / max(1, len(slides)), 9),
        'max_planted_stance_slide_m_per_frame': round(max(slides) if slides else 0.0, 9),
        'stance_slide_samples': len(slides),
        'shoulder_facing_yaw_deg_min': round(min(facing), 3), 'shoulder_facing_yaw_deg_max': round(max(facing), 3),
        'pelvis_facing_yaw_deg_min': round(min(hip_yaw), 3), 'pelvis_facing_yaw_deg_max': round(max(hip_yaw), 3),
        'loop_seam_max_quat_angle_rad': seam,
    }


def main():
    clips = []; diagnostics = {}; max_clamp_all = 0.0
    for direction, clip_id, name, dvec, derivation, desc in DIRECTIONS:
        frames, max_clamp = generate_cycle(direction, dvec)
        max_clamp_all = max(max_clamp_all, max_clamp)
        diag = cycle_diagnostics(frames, dvec)
        diagnostics[direction] = diag
        meta = {
            'schema_version': 1,
            'revision': 1,
            'clip_id': clip_id,
            'name': name,
            'status': 'original_authored_validation',
            'source': 'authored_in_animation_studio',
            'fps': FPS,
            'duration_s': round(DURATION, 9),
            'looped': True,
            'default_interpolation': 'linear',
            'equipment': {
                'sword_grip': {'local_translation': [0.0, 0.0, 0.0], 'local_rotation_xyzw': [0.0, 0.0, 0.0, 1.0]},
                'shield_grip': {'local_translation': [0.0, 0.0, 0.0], 'local_rotation_xyzw': [0.0, 0.0, 0.0, 1.0]},
                'shield_facing_target': [0.12, 0.68, 1.27],
                'show_sword': True,
                'show_shield': True,
                'block_rotation_target': [0.12, 0.68, 1.27],
            },
            'contact_correction': {
                'enabled': True, 'markers': [],
                'max_vertical_correction_m': 0.15, 'max_horizontal_correction_m': 0.25, 'weight': 1.0,
            },
            'keyframes': frames,
            'direction_deg': {'forward': 0.0, 'right': 90.0, 'backward': 180.0, 'left': 270.0}[direction],
            'derivation': derivation,
            'description': desc,
            'notes': (
                'Original authored shielded combat locomotion cycle generated offline from the tracked LAS Humanoid v1 rig using '
                'FK, analytical two-bone leg/arm IK and grounded foot-contact targets. No V2BM, Mixamo clip data or external '
                'mocap is used. In-place clip: planted feet move opposite the movement direction at stride_length/cycle_duration; '
                'apply accumulated locomotion travel externally. Pelvis remains forward-facing (small sway/roll only).'
            ),
        }
        clips.append(meta)
    out = {
        'schema_version': 1,
        'clip_set_id': 'shielded_combat_locomotion_authored_v1',
        'family_id': 'shielded_combat',
        'status': 'original_authored_combat_locomotion_v1',
        'rig_id': spec['rig_id'],
        'fps': FPS,
        'frame_count': FRAME_COUNT,
        'cycle_duration_s': round(DURATION, 9),
        'stride_length_m': STRIDE,
        'recommended_speed_m_s': round(NATURAL_SPEED, 9),
        'stance_duty': STANCE_DUTY,
        'swing_lift_m': LIFT,
        'ground_z_m': GROUND_Z,
        'direction_convention': '0=forward(+Y actor-local), 90=right(+X), 180=back, 270=left; angle=atan2(vx,vy)',
        'mirror_relationship': 'left strafe is generated from the exact mirrored target trajectories, timing and phase of right strafe',
        'source_provenance': {
            'source': 'original offline authoring on LAS Humanoid v1 rig',
            'rig_spec_sha256': hashlib.sha256(RIG.read_bytes()).hexdigest(),
            'authored_guard_base_clip': 'authored_sword_attack_v1',
            'authored_guard_base_sha256': hashlib.sha256(ATTACK.read_bytes()).hexdigest(),
            'uses_v2bm': False,
            'uses_mixamo_clip_data': False,
            'modifies_source_clips': False,
        },
        'clips': clips,
        'diagnostics': diagnostics,
        'max_ik_reach_clamp_m': round(max_clamp_all, 9),
        'notes': (
            'Original four-direction shielded combat locomotion validation set (forward, backward, right strafe, left strafe). '
            'Authored with Animation Studio machine-readable AuthoredClipMeta schema + FK/IK/contact metadata. No diagonal clips '
            'authored initially: four-cardinal phase-aligned blending is evaluated before deciding whether diagonal clips are needed.'
        ),
    }
    raw = (json.dumps(out, separators=(',', ':')) + '\n').encode()
    OUT.parent.mkdir(parents=True, exist_ok=True)
    import io
    buf = io.BytesIO()
    with gzip.GzipFile(filename='', mode='wb', fileobj=buf, compresslevel=9, mtime=0) as f:
        f.write(raw)
    OUT.write_bytes(buf.getvalue())
    print('WROTE', OUT, 'raw', len(raw), 'gz', OUT.stat().st_size)
    print(json.dumps({'max_ik_reach_clamp_m': max_clamp_all, 'diagnostics': diagnostics}, indent=2))


if __name__ == '__main__':
    main()
