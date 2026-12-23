"""Sample the complete fitted motion, then exercise Combat Authoring offline."""
import gzip
import json
import re
import urllib.request
import numpy as np
from author_shielded_combat_locomotion import matq
from cs07_fit import url, post, evaluate, out

root = out.parent
state = json.load(open(out/"blackguard.json"))
summary = {}
blade = []
for file in sorted((root/"motion").glob("watch_*.json.gz")):
    clip = json.load(gzip.open(file))
    name = clip["animation_id"]
    keys = json.load(open(root/f"motion/authored_{name}.json"))["keyframes"]
    previous = {}
    slide, sole, shield, tip = [], [], [], []
    for key, sample in zip(keys,clip["frames"],strict=True):
        state["rig"]["pose"] = sample["pose"]
        e = evaluate(state)
        joints = e["rig"]["joints"]
        parts = {p["id"]:p for p in e["modular_parts"] if p["visible"]}
        assert len(parts)==16 and len(joints)==66
        for side,foot in [("left",58),("right",63)]:
            if not key["contacts"][side]["planted"]:
                previous.pop(side,None)
                continue
            p = np.array(joints[foot]["posed_head"])+sample["root_translation"]
            if side in previous:
                slide.append(np.linalg.norm(p-previous[side]))
            previous[side]=p
            sole.append(parts["watch_boot_"+side[0].upper()]["bounds"]["min"][2])
        for r in e["equipment_reports"]:
            assert len(r["manual_joints"])==16 and not r["manual_constraints"]
            m = np.array(r["item_world_matrix_cols"]).reshape(4,4).T
            if r["part_id"]=="watch_shield":
                shield.append([m[2,3], m[1,2]])
            else:
                tip.append((m @ [0,.874,0,1])[:3])
                if name=="watch_cut":
                    # CA2 evaluates before editor wrist overrides. The locked
                    # hand means the actual blade has a constant forearm frame.
                    arm = np.eye(4)
                    arm[:3,:3]=np.array(joints[34]["axes"]).T
                    arm[:3,3]=joints[34]["posed_head"]
                    blade.append(np.linalg.inv(arm)@m)
    summary[name]=dict(samples=len(keys),max_planted_ankle_step_m=max(slide),
        sole_z_m=[min(sole),max(sole)],shield_height_and_forward=[shield[i] for i in (0,len(keys)//2,-1)],
        blade_tip_max_forward_m=max(p[1] for p in tip))
    print(name,summary[name],flush=True)
assert np.max(np.abs(np.array(blade)-blade[0]))<1e-6
state = json.load(open(out/"blackguard.json"))
demo = json.load(urllib.request.urlopen(url+"studio/demo"))
attack = json.load(open("tools/character-studio/assets/animations/attack_definition_sword_slash_ca1_v1.json"))
attack.update(attack_id="attack_watch_cut",source_clip_id="authored_watch_cut",source_end_s=1.1,
    name="Ash Watch · descending cut",locomotion_policy="full_body_override",root_motion_policy="in_place",
    notes="Offline CA2. Capsule in right forearm space for the Blackguard manual wrist and Watch sword. Refit after any change to rig, wrist or grip.",
    markers=[dict(id="m_"+role,label=role,role=role,source_time_s=t,attack_time_s=t)
             for role,t in [("windup",0),("strike",.4),("recovery",.7),("end",1.1)]],
    cancel_windows=[], recovery_windows=[dict(id="recover",label="Recover guard",source_start_s=.7,source_end_s=1.1)])
attack["target_mannequin"]["position_m"]=[0,1.12,0]
attack["active_windows"][0].update(source_start_s=.4,source_end_s=.7,label="Blade descent 12–21")
attack["events"]=attack["events"][:2]
for event,time in zip(attack["events"],[.44,.59]):
    event["source_time_s"]=time
shape = attack["collision_shapes"][0]
attack["collision_shapes"]=[shape]
shape.update(attachment_kind="joint",socket=None,attachment_joint="mixamorig:RightForeArm",
             local_translation=(blade[0]@[0,.507,0,1])[:3].tolist(),
             local_rotation_xyzw=matq(blade[0][:3,:3]).tolist(),dimensions_m=[.021,.734,.021],
             source_windows=[dict(attack["active_windows"][0],id="edge")])
req=dict(state=state,attack_override=attack,compare_reference=True,
         attention_override=dict(demo["attention"],enabled=False),
         config_override=dict(demo["config"],events=[],directional=None,locomotion_clip_id="authored_watch_idle"))
# Bind the newly authored definition to the Studio's canonical fingerprint.
try:
    result=post("studio/collision/evaluate",req)
except ValueError as err:
    match=re.search(r"expected (fnv1a64:[a-f0-9]+)",str(err))
    if not match:
        raise
    attack["source_content_fingerprint"]=match[1]
    result=post("studio/collision/evaluate",req)
ev=result["evaluation"]
print(ev.keys(),str(ev.get("contacts"))[:350])
summary["combat"]={k:v for k,v in ev.items() if len(str(v))<2000}
(root/"attack_watch_cut.json").write_text(json.dumps(attack,indent=2)+"\n")
(root/"motion-checks.json").write_text(json.dumps(summary,indent=2)+"\n")
