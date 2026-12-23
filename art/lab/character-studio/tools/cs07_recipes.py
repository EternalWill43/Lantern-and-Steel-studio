"""Write editable CS-07 states from pinned hm08 presets."""
import json
from pathlib import Path

root = Path("art/preview/character-studio")
out = root/"cs07"/"recipes"
out.mkdir(parents=True, exist_ok=True)


def save(name, state):
    (out/f"{name}.json").write_text(json.dumps(state, indent=2)+"\n")


def part(tint, **options):
    return dict(version=1, visible=True, tint=tint, hue_shift=0, saturation=1,
                brightness=1, wireframe=False, apply_body_mask=False, **options)


def elf(male):
    s = json.loads((root/"cs06u/recipes/dark_elf_equipment_review.json").read_text())
    s["name"] = "Ash watch · "+("male" if male else "female")
    s["macro"].update(gender=int(male), muscle=.83 if male else .71,
                      weight=.49 if male else .42, proportions=.68,
                      age=.55 if male else .50, height=.57, cupsize=.34)
    s["detail"].update({
        "head/head-diamond": .55, "head/head-scale-horiz-decr-incr": -.18,
        "head/head-fat-decr-incr": -.32, "head/head-invertedtriangular": .22,
        "forehead/forehead-temple-decr-incr": -.23,
        "chin/chin-width-decr-incr": .14 if male else -.16,
        "chin/chin-prominent-decr-incr": .28, "chin/chin-bones-decr-incr": .31,
        "eyebrows/eyebrows-angle-down-up": .35, "eyebrows/eyebrows-trans-down-up": -.24,
        "eyebrows/eyebrows-trans-backward-forward": .22,
        "nose/nose-scale-horiz-decr-incr": -.29, "nose/nose-greek-decr-incr": .35,
        "nose/nose-point-down-up": -.27, "nose/nose-hump-decr-incr": .3,
        "mouth/mouth-angles-down-up": -.25, "mouth/mouth-scale-horiz-decr-incr": .13,
        "mouth/mouth-upperlip-volume-decr-incr": .08, "mouth/mouth-scale-vert-decr-incr": .06,
        "neck/neck-scale-horiz-decr-incr": .21 if male else .12,
        "neck/neck-scale-vert-decr-incr": .12,
        "torso/torso-vshape-decr-incr": .33,
        "torso/measure-shoulder-dist-decr-incr": .19,
        "torso/torso-muscle-dorsi-decr-incr": .28, "stomach/stomach-tone-decr-incr": .4,
        "asym/asym-brown-1-l-r": .23,
    })
    for k, v in {
        "ears/ear-wing-decr-incr": .34, "ears/ear-lobe-decr-incr": -.37,
        "ears/ear-scale-vert-decr-incr": .4, "ears/ear-shape-pointed-triangle": -.37,
        "eyes/eye-corner2-down-up": .42, "eyes/eye-height2-decr-incr": -.23,
        "eyes/eye-eyefold-angle-down-up": .32, "eyes/eye-scale-decr-incr": .09,
        "cheek/cheek-bones-decr-incr": .77, "cheek/cheek-volume-decr-incr": -.48,
        "cheek/cheek-trans-down-up": .28, "arms/upperarm-shoulder-muscle-decr-incr": .27,
        "arms/lowerarm-muscle-decr-incr": .26, "legs/lowerleg-muscle-decr-incr": .31,
    }.items():
        for side in ["left", "right"]:
            s["detail"][k+":"+side] = v
    s["materials"].update(look="deep", skin_srgb="#84879C" if male else "#88879D",
                          eyes_srgb="#FFEBDA")
    s["parts"] = {"ash_swept": part("#ECE4D5", fit_profile="ash_swept.exposed.v1")}
    s["dynamics"]["enabled"] = False
    return s


def arms(s):
    for hand in ["Right", "Left"]:
        sword = hand == "Right"
        key = f"mixamorig:{hand}Hand"
        joints = {key: [2, 0, 8] if sword else [-6, 0, -3]}
        bend = ([(74, 26, 33), (70, 35, 36), (71, 28, 37), (62, 24, 32)] if sword else
                [(63, 32, 44), (64, 36, 48), (60, 31, 45), (43, 28, 38)])
        for digit, angles in zip(["Index", "Middle", "Ring", "Pinky"],
                                 bend):
            for i, x in enumerate(angles):
                joints[f"{key}{digit}{i+1}"] = [x, 0, 0]
        thumb = ([[26, -17, 25], [45, 0, 8], [38, 0, 2]] if sword else
                 [[24, -17, 25], [40, 0, 11], [49, 0, 8]])
        for i, xyz in enumerate(thumb):
            joints[f"{key}Thumb{i+1}"] = xyz if sword else [xyz[0], -xyz[1], -xyz[2]]
        s["parts"]["watch_sword" if sword else "watch_shield"] = part(
            "#FFFFFF", attachment_mode="hand_gripped" if sword else "forearm_strapped",
            finger_closure=1., grip_mode="manual",
            grip_manual_pose=dict(version=1, joint_rotations_deg=joints))
    s["parts"]["watch_sword"]["adjustment"] = dict(offset_m=[0, 0, -.006], rotation_deg=[0,0,0], scale=1)
    s["rig"] = {"rig_id": "las_mixamo_female_v1", "pose": {}}
    return s


if __name__ == "__main__":
    for male in [True, False]:
        save("ash_male" if male else "ash_female", elf(male))
    armed = arms(elf(True))
    armed["name"] = "Ash watch · harness fitting"
    save("arms", armed)
