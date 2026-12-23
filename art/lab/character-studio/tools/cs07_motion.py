"""Fit original guard keys to LAS v1. Emit Studio authored keys and the same
samples in Character Studio's local animation store format for GLB export."""
import gzip
import json
import math
import numpy as np
import author_shielded_combat_locomotion as las
from cs07_fit import evaluate, out
from cs07_recipes import arms, elf, save

root = out.parent/"motion"
root.mkdir(exist_ok=True)
state = arms(elf(True))
neutral = elf(True)
neutral["rig"] = state["rig"]
rig = evaluate(neutral)["rig"]
for i, j in enumerate(rig["joints"]):
    b = np.eye(4)
    b[:3, :3] = np.array(j["axes"]).T
    b[:3, 3] = j["bind_head"]
    las.bind_head[i] = b[:3, 3]
    las.fit_world[i] = b
    las.bind_world_inv[i] = np.linalg.inv(b)
    p = las.parents[i]
    las.bind_local[i] = las.bind_world_inv[p]@b if p >= 0 else b
    las.bind_local_q[i] = las.matq(las.bind_local[i][:3, :3])


def frame(mode, phase):
    # Contact trajectory and FK conventions shared with the original shielded set.
    walk = mode in ("march", "advance")
    lift = 1 if mode == "advance" else 0
    if mode == "block":
        lift = las.smooth((phase-.10)/.24)*las.smooth((.94-phase)/.27)
    wind = cut = 0
    if mode == "cut":
        wind = las.smooth(phase/.32)*(1-las.smooth((phase-.32)/.26))
        cut = las.smooth((phase-.32)/.26)*(1-las.smooth((phase-.63)/.37))
    wave = math.sin(2*math.pi*phase)
    rot = [np.array([0., 0., 0., 1.]) for _ in las.joints]
    tr = [np.zeros(3) for _ in las.joints]
    dip = .053 + (.011*math.cos(4*math.pi*phase) if walk else .004*wave) + .029*cut
    tr[1] = las.fit_world[1][:3,:3].T@np.array([.018*wave if walk else 0, .037*cut, -dip+.009])
    rot[3] = las.qaxis([0,1,0], .11-.24*wind+.29*cut+.024*wave)
    rot[6] = las.qaxis([0,1,0], -.10+.16*wind-.20*cut)
    contacts = {}

    def aim(i, target):
        _, _, h, q = las.fk(rot, tr)
        las.apply_world_delta(rot, q[i], las.qbetween(las.norm3(h[i+1]-h[i]), las.norm3(target)), i)

    def orient(i, matrix):
        _, _, _, q = las.fk(rot, tr)
        las.apply_world_delta(rot, q[i], las.qmul(las.matq(matrix), las.qinv(q[i])), i)

    for side, leg, sign in [('right',61,1), ('left',56,-1)]:
        toe, planted = las.foot_target(side, phase%1, (0., 1. if walk else 0.))
        if not walk:
            toe[2] = 0.
            planted = True
        toe[0] *= .76
        toe[1] -= .08 if walk else .02
        toe[2] += las.bind_head[leg+3][2]+.009
        contacts[side] = dict(planted=bool(planted), anchor_position=None, ground_z=0.)
        ankle = toe-las.bind_head[leg+3]+las.bind_head[leg+2]
        _, _, h, _ = las.fk(rot, tr)
        knee, foot, *_ = las.two_bone_ik(h[leg], ankle, [sign*.18, 1., -.12],
             np.linalg.norm(h[leg]-h[leg+1]), np.linalg.norm(h[leg+1]-h[leg+2]))
        aim(leg, knee-h[leg])
        aim(leg+1, foot-knee)
        orient(leg+2, las.fit_world[leg+2][:3,:3])

    # +Y follows the forearm. The enarmes sit on -Z; sword is along hand +X.
    for arm, upper, forward, edge in [
        (9, [-.47-.18*cut, .52+.39*lift, -.91+.48*lift],
         [.79+.18*lift, .38-.21*lift, .06+.27*lift], [0,0,-1]),
        (33, [.44+.5*wind-.28*cut, .23+.41*wind+1.08*cut+.10*wave, -1+.66*wind+.68*cut],
         [.09+.43*wind-.40*cut, 1-.56*wind-.54*cut, -.28+.21*lift+1.1*wind-.23*cut],
         [.12-.43*cut, .1+1.05*cut, 1-1.21*cut])]:
        aim(arm, upper)
        y = las.norm3(np.array(forward))
        z = las.norm3(np.cross(edge, y))
        orient(arm+1, np.column_stack([np.cross(y,z), y, z]))
    return rot, tr, contacts


template = json.load(gzip.open(las.OUT))["clips"][0]
for mode, count in [("idle", 60), ("march", 24), ("advance", 24), ("block", 48), ("cut", 33)]:
    name = "watch_"+mode
    loop = mode in ("idle", "march", "advance")
    keys, samples = [], []
    for i in range(count+1):
        p = i/count
        rot, tr, contacts = frame(mode, p)
        t = round(i/30, 9)
        if keys:
            for j, q in enumerate(rot):
                if np.dot(keys[-1]["rotations"][j], q) < 0:
                    rot[j] = -q
        keys.append(dict(frame=i, time_s=t, label=f"{mode} {i}", interpolation="linear",
                         rotations=np.array(rot).tolist(), translations=np.array(tr).tolist(),
                         targets={}, contacts=contacts))
        pose = {j["name"]: dict(rotation=q.tolist()) for j,q in zip(rig["joints"],rot) if j["weighted"]}
        pose["mixamorig:Hips"]["translation"] = tr[1].tolist()
        samples.append(dict(time=t, pose=pose, root_translation=[0, .4*p if mode in ("march","advance") else 0, 0]))
        if (mode, i) in [("idle",0), ("block",24), ("cut",19)]:
            state["name"] = "Watch · "+mode
            state["rig"]["pose"] = pose
            save(name, state)
    label = "Ash Watch · "+mode
    authored = dict(template, clip_id="authored_"+name, name=label, looped=loop,
                    duration_s=count/30, keyframes=keys, notes="Original AS keys fitted to the male Ash Watch preset.")
    authored["equipment"].update(block_rotation_target=None,shield_facing_target=None)
    authored["contact_correction"]["enabled"]=False  # Foot targets already solved in bind space.
    (root/f"authored_{name}.json").write_text(json.dumps(authored, separators=(',',':'))+"\n")
    clip = dict(schema_version=1, version=1, animation_id=name, name=label, rig_id=rig["rig_id"],
                source=dict(fbx_sha256=rig["source_fbx_sha256"], action_name=label, duration_s=count/30,
                            fps=30, frame_start=0, frame_end=count, provenance="Original LAS keys; FBX hash identifies bind rig only"),
                rest_space_mapping=dict(mode="las_bind_local"), metrics={}, frames=samples,
                variants=[dict(id=v, label=label+" "+v, description=v, root_translation_policy=policy)
                          for v,policy in [("in_place","zero"),("root_motion","frame_root_translation")]])
    clip["loop"] = dict(loopable=loop, duration_s=count/30)
    (root/f"{name}.json.gz").write_bytes(gzip.compress(json.dumps(clip).encode(), mtime=0))
