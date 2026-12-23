#!/usr/bin/env python3
"""Export animated GLB fixtures and Rust reference poses for Blender validation.

Calls a running Character Studio server; never modifies source assets.
Writes local/ignored fixtures under the chosen output directory.
"""
import argparse, json, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument('--url', default='http://127.0.0.1:8788')
ap.add_argument('--out', default='art/lab/character-studio/out/animated_glb')
ap.add_argument('--animation', default='mixamo_walking')
ap.add_argument('--f2', action='store_true', help='Only export the modular equipment regression fixture')
ap.add_argument('--f2b', action='store_true', help='Export the same kit with the short swept cut')
ap.add_argument('--f6', action='store_true', help='Export the complete F6C engineering character')
args = ap.parse_args()
base = args.url.rstrip('/')
out = Path(args.out); out.mkdir(parents=True, exist_ok=True)

def req(path, body=None, raw=False):
    data = None
    headers = {}
    if body is not None:
        data = json.dumps(body).encode() if not isinstance(body, (bytes, bytearray)) else bytes(body)
        headers['Content-Type'] = 'application/json'
    r = urllib.request.Request(base + path, data=data, headers=headers)
    with urllib.request.urlopen(r) as resp:
        b = resp.read()
        return (dict(resp.headers), b) if raw else json.loads(b)

cat = req('/api/catalog')
parts_info = {p['part_id']: p for p in req('/api/parts')['parts']}
anim = req(f'/api/animations/{args.animation}')
fps = float(anim['source']['fps'])
frames = anim['frames']

def part_cfg(pid, tint, mask):
    p = parts_info[pid]
    return {'version': p['revision'], 'visible': True, 'tint': tint,
            'hue_shift': 0, 'saturation': 1, 'brightness': 1,
            'wireframe': False, 'apply_body_mask': mask}

def preset_state(pid):
    return json.loads(json.dumps(next(p['state'] for p in cat['presets'] if p['id'] == pid)))

fixtures = []
state_h = preset_state('human_female')
state_h['name'] = 'Animated GLB human blouse'
state_h['parts'] = {'cc0_elegant_blouse': part_cfg('cc0_elegant_blouse', '#B68D67', True)}
fixtures.append(('human_female_blouse', state_h))

state_d = preset_state('dark_elf_female')
state_d['name'] = 'Animated GLB dark elf equipped'
state_d['parts'] = {
    'cc0_elegant_blouse': part_cfg('cc0_elegant_blouse', '#7A8FA6', True),
    'harvested_platinum_bob': part_cfg('harvested_platinum_bob', '#C9B7A6', False),
}
fixtures.append(('dark_elf_equipped', state_d))
if args.f6:
    state = preset_state('dark_elf_male')
    state['name'] = 'F6C complete dark elf engineering proof'
    state['parts'] = {
        'short_swept': dict(part_cfg('short_swept', '#A96743', False), fit_profile='short_swept.exposed.v1'),
        'cc0_elegant_blouse': dict(part_cfg('cc0_elegant_blouse', '#B68D67', True), corrections=True),
        'sword_proxy': dict(part_cfg('sword_proxy', '#ADC2DA', False), finger_closure=1.0, attachment_mode='hand_gripped'),
        'shield_proxy': dict(part_cfg('shield_proxy', '#677E98', False), attachment_mode='forearm_strapped'),
        'belt_pouch': part_cfg('belt_pouch', '#97532F', True),
        'wrist_bracer': part_cfg('wrist_bracer', '#C59354', False),
        'knee_cloak': part_cfg('knee_cloak', '#C4D2DF', False),
    }
    state['dynamics'] = {'enabled': True, 'stiffness': 0.72, 'damping': 5.0, 'gravity': 9.81, 'wind': [0.8,0,0], 'collisions': True, 'iterations': 6, 'substeps': 1, 'mass_kg': 0.25, 'collision_radius_m': 0.018, 'max_bend_rad': 1.35, 'chains': ['swept_ponytail','belt_pouch']}
    state['cloth'] = {'enabled': True, 'profile': 'wool', 'density_g_m2': 260.0, 'stretch_stiffness': 0.92, 'bend_stiffness': 0.55, 'damping': 3.5, 'gravity': 9.81, 'wind': [1.2,0,0], 'wind_response': 1.0, 'friction': 0.55, 'thickness_m': 0.006, 'iterations': 8, 'substeps': 2, 'collisions': True}
    fixtures = [('f6', state)]
elif args.f2 or args.f2b:
    state = preset_state('dark_elf_male')
    state['parts'] = {pid: part_cfg(pid, part['material']['default_tint'], pid == 'cc0_elegant_blouse')
                      for pid, part in parts_info.items() if part.get('attachment') or pid == 'cc0_elegant_blouse'}
    state['parts']['swept_ponytail'].update(tint='#782D1A', roughness=0.48, opacity=0.91, alpha_cutoff=0.4)
    if args.f2b:
        del state['parts']['swept_ponytail']
        state['parts']['short_swept']['fit_profile'] = 'short_swept.exposed.v1'
    else:
        state['parts'].pop('short_swept',None)
    state['parts']['wrist_bracer'].update(adjustment=dict(offset_m=[0.001,-0.004,0.002],
                                          rotation_deg=[2,14,-3], scale=1.04), metallic=0.62)
    fixtures = [('f2b' if args.f2b else 'f2',state)]

import math
for name, state in fixtures:
    state_path = out / f'{name}_state.json'
    state_path.write_text(json.dumps(state, indent=2) + '\n')
    headers, glb = req(f'/api/export?format=glb&animation={args.animation}&variant=both', state, raw=True)
    glb_path = out / f'{name}_animated.glb'
    glb_path.write_bytes(glb)
    anim_names = headers.get('X-Character-Studio-Animation-Names', '')
    print('EXPORTED', glb_path, len(glb), 'bytes', anim_names)
    ref = {'animation_id': args.animation, 'fps': fps, 'duration_s': frames[-1]['time'],
           'animations': {}, 'body_mask': None, 'parts': []}
    # reference frames: exact source keys; evaluate Rust at each rig state.
    sample_frame_indices = [0, 7, 15, 22, len(frames) - 1]
    for variant in anim['variants']:
        vid = variant['id']
        ref['animations'][vid] = {}
        for fi in sample_frame_indices:
            frame = frames[fi]
            pose = json.loads(json.dumps(frame['pose']))
            if variant['root_translation_policy'] == 'frame_root_translation':
                rt = frame.get('root_translation', [0, 0, 0])
                pose['las_motion_root'] = {'rotation': [0, 0, 0, 1], 'translation': rt}
            st = json.loads(json.dumps(state))
            st['rig'] = {'rig_id': anim['rig_id'], 'pose': pose}
            ev = req('/api/evaluate', {'revision': fi, 'state': st})
            part_positions = {p['id']: p['positions'] for p in ev.get('modular_parts', []) if p.get('visible')}
            ref['animations'][vid][str(fi)] = {
                'time_s': frame['time'],
                'positions': ev['positions'],
                'parts': part_positions,
                'rig_joints': {j['name']: j['posed_head'] for j in ev['rig']['joints']},
            }
            if fi == sample_frame_indices[0]:
                ref['parts'] = sorted(part_positions.keys())
                ref['body_mask'] = {'apply': ev['body_mask']['apply'],
                                    'masked_triangles': len(ev['body_mask']['masked_triangles'])}
    # Reference world position of socket_shield.L at a sample frame for future use.
    ref_path = out / f'{name}_reference.json'
    ref_path.write_text(json.dumps(ref) + '\n')
    print('WROTE', ref_path)
