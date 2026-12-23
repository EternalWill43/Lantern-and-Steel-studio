#!/usr/bin/env python3
"""One-time MPFB 2.0.18 reference evaluation for parity checking.

Usage (Blender with the MPFB extension installed):
  blender --background --python art/lab/character-studio/tools/mpfb_oracle_export.py -- \
      --output art/lab/character-studio/out/oracle/neutral_female_evaluated.json

  # Phase C: evaluate all adult-bounded macro profiles with the editor's fixed
  # ground offset (MPFB feet_on_ground=False + canonical offset).
  blender --background --python art/lab/character-studio/tools/mpfb_oracle_export.py -- \
      --all-profiles --output art/lab/character-studio/out/oracle/phase_c_profiles.json

The script is offline reference generation only; Character Studio never
imports MPFB or Blender at runtime. Core hm08 data is CC0.
"""
import argparse
import importlib
import json
import sys

import bpy

CANONICAL_GROUND_OFFSET_M = 0.81824684
BASE_MACRO = {
    "gender": 0.0,
    "age": 0.5,
    "muscle": 0.5,
    "weight": 0.5,
    "proportions": 0.5,
    "height": 0.5,
    "cupsize": 0.5,
    "firmness": 0.5,
}
DEFAULT_RACE = {"asian": 1 / 3, "caucasian": 1 / 3, "african": 1 / 3}
PHASE_C_PROFILES = {
    "female_neutral": {},
    "male_neutral": {"gender": 1.0},
    "short_stocky_f": {"height": 0.0, "weight": 1.0},
    "tall_slender_f": {"height": 1.0, "weight": 0.0, "muscle": 0.0},
    "muscular_m": {"gender": 1.0, "muscle": 1.0, "weight": 0.6, "height": 0.8},
    "old_f": {"age": 1.0, "weight": 0.7, "proportions": 0.0},
    "old_m": {"gender": 1.0, "age": 1.0, "muscle": 1.0, "height": 0.0},
    "extreme_f": {
        "gender": 0.0,
        "age": 1.0,
        "muscle": 1.0,
        "weight": 1.0,
        "proportions": 1.0,
        "height": 0.0,
        "cupsize": 1.0,
        "firmness": 0.0,
    },
    "mid_half": {
        "gender": 0.5,
        "age": 0.75,
        "muscle": 0.25,
        "weight": 0.75,
        "proportions": 0.25,
        "height": 0.25,
        "cupsize": 0.25,
        "firmness": 0.75,
    },
    "race_mix": {"race": {"asian": 0.8, "caucasian": 0.1, "african": 0.1}},
    "asian_f": {"race": {"asian": 1.0, "caucasian": 0.0, "african": 0.0}},
    "african_m": {
        "gender": 1.0,
        "race": {"asian": 0.0, "caucasian": 0.0, "african": 1.0},
        "muscle": 0.8,
        "weight": 0.3,
    },
}


def full_macro(overrides):
    macro = dict(BASE_MACRO)
    macro["race"] = dict(DEFAULT_RACE)
    for key, value in overrides.items():
        if key == "race":
            macro["race"] = dict(value)
        else:
            macro[key] = value
    return macro


def stack_pairs(stack):
    if isinstance(stack, dict):
        return [[k, float(v)] for k, v in stack.items()]
    return [[k, float(v)] for k, v in stack]


def evaluated_points(h, feet_on_ground):
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    ev = h.evaluated_get(dg)
    me = ev.to_mesh()
    pts = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me.vertices]
    ev.to_mesh_clear()
    return pts


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--output", required=True)
    ap.add_argument("--all-profiles", action="store_true")
    ap.add_argument("--profile", default="female_neutral")
    ap.add_argument("--feet-on-ground", action="store_true")
    args = ap.parse_args(argv)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    mod = importlib.import_module("bl_ext.user_default.mpfb")
    prefix = mod.__name__
    hs = importlib.import_module(prefix + ".services.humanservice")
    ts = importlib.import_module(prefix + ".services.targetservice")

    if not args.all_profiles:
        macro = full_macro({} if args.profile == "female_neutral" else PHASE_C_PROFILES[args.profile])
        # Preserve the historical fixed-neutral oracle command by keeping
        # MPFB's default feet_on_ground=True unless explicitly disabled.
        feet = True if not args.feet_on_ground else True
        h = hs.HumanService.create_human(
            mask_helpers=False, macro_detail_dict=macro, feet_on_ground=feet
        )
        pts = evaluated_points(h, feet)
        info = {
            "description": "MPFB 2.0.18 evaluated reference for one macro profile (Blender coordinates; feet_on_ground=True)",
            "macro": macro,
            "resolved_stack": stack_pairs(
                ts.TargetService.calculate_target_stack_from_macro_info_dict(macro)
            ),
            "evaluated_local": pts,
            "nverts": len(pts),
            "bounds": [(min(p[k] for p in pts), max(p[k] for p in pts)) for k in range(3)],
        }
        with open(args.output, "w") as f:
            json.dump(info, f)
        print("WROTE_ORACLE", args.output, len(pts), info["bounds"])
        return

    out = {
        "description": "MPFB 2.0.18 evaluated reference for Phase C adult macro profiles; canonical LAS (-x, -y, z + fixed ground offset) from feet_on_ground=False",
        "canonical_ground_offset_m": CANONICAL_GROUND_OFFSET_M,
        "coordinate_conversion": "Blender (x,y,z) -> canonical LAS (-x, -y, z + 0.81824684); matches editor fixed ground offset for parity comparison",
        "profiles": {},
    }
    for name, overrides in PHASE_C_PROFILES.items():
        macro = full_macro(overrides)
        h = hs.HumanService.create_human(
            mask_helpers=False, macro_detail_dict=macro, feet_on_ground=False
        )
        pts = evaluated_points(h, False)
        canonical = [[-p[0], -p[1], p[2] + CANONICAL_GROUND_OFFSET_M] for p in pts]
        out["profiles"][name] = {
            "macro": macro,
            "resolved_stack": stack_pairs(
                ts.TargetService.calculate_target_stack_from_macro_info_dict(macro)
            ),
            "evaluated_canonical": canonical,
            "nverts": len(canonical),
            "bounds": [
                (min(p[k] for p in canonical), max(p[k] for p in canonical))
                for k in range(3)
            ],
        }
        bpy.data.objects.remove(h, do_unlink=True)
        with open(args.output, "w") as f:
            json.dump(out, f)
        print("DONE_PROFILE", name, len(canonical), flush=True)


if __name__ == "__main__":
    main()
