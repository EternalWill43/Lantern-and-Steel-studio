#!/usr/bin/env python3
"""Export neutral + test-pose skinned GLBs for roundtrip verification.

Phase D baseline (body only):
  python3 art/lab/character-studio/tools/export_phase_d_glb.py \
    --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb

Phase F1 (equip a modular part; separate skinned garment mesh + masked body):
  python3 art/lab/character-studio/tools/export_phase_d_glb.py \
    --url http://127.0.0.1:8787 --output-dir art/lab/character-studio/out/glb \
    --part cc0_elegant_blouse --prefix f1_ --tint "#E8D8C8"
"""
import argparse
import json
import math
import os
import urllib.request


def axis_angle(axis, deg):
    half = math.radians(deg) / 2.0
    q = [0.0, 0.0, 0.0, math.cos(half)]
    q[axis] = math.sin(half)
    return q


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="http://127.0.0.1:8787")
    ap.add_argument("--output-dir", default="art/lab/character-studio/out/glb")
    ap.add_argument("--part", action="append", default=[],
                    help="equip modular part id (repeatable); enables body mask")
    ap.add_argument("--tint", default="#E8D8C8", help="tint for --part instances")
    ap.add_argument("--prefix", default="", help="output filename prefix")
    args = ap.parse_args()
    base = args.url.rstrip("/")
    os.makedirs(args.output_dir, exist_ok=True)
    catalog = json.load(urllib.request.urlopen(base + "/api/catalog"))
    rig = json.load(urllib.request.urlopen(base + "/api/rig"))
    parts_lib = json.load(urllib.request.urlopen(base + "/api/parts"))
    part_revisions = {p["part_id"]: p["revision"] for p in parts_lib["parts"]}
    neutral = next(p["state"] for p in catalog["presets"] if p["id"] == "human_female")
    neutral["rig"] = {"rig_id": rig["rig_id"], "pose": {}}
    for pid in args.part:
        assert pid in part_revisions, f"unknown modular part {pid}"
        neutral.setdefault("parts", {})[pid] = {
            "version": part_revisions[pid],
            "visible": True,
            "tint": args.tint,
            "wireframe": False,
            "apply_body_mask": True,
        }
    posed = json.loads(json.dumps(neutral))
    posed["rig"]["pose"] = {
        "mixamorig:LeftArm": {"rotation": axis_angle(0, -60)},
        "mixamorig:LeftForeArm": {"rotation": axis_angle(0, -95)},
        "mixamorig:LeftUpLeg": {"rotation": axis_angle(0, 55)},
        "mixamorig:LeftLeg": {"rotation": axis_angle(0, -75)},
        "mixamorig:Head": {"rotation": axis_angle(1, 55)},
    }
    for label, state in [("neutral", neutral), ("test_pose", posed)]:
        state_path = os.path.join(args.output_dir, f"{args.prefix}{label}_state.json")
        with open(state_path, "w") as f:
            json.dump(state, f, indent=2, sort_keys=True)
        req = urllib.request.Request(
            base + "/api/export?format=glb",
            data=json.dumps(state).encode(),
            headers={"Content-Type": "application/json"},
        )
        resp = urllib.request.urlopen(req)
        data = resp.read()
        glb_path = os.path.join(args.output_dir, f"{args.prefix}{label}.glb")
        with open(glb_path, "wb") as f:
            f.write(data)
        print(
            "WROTE_GLB",
            glb_path,
            "bytes",
            len(data),
            "four_influence_max_error_m",
            resp.headers.get("X-Character-Studio-Four-Influence-Max-Error-M"),
        )


if __name__ == "__main__":
    main()
