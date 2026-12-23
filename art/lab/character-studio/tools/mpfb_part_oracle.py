#!/usr/bin/env python3
"""Generate MPFB 2.0.18 clothing-fit oracle for the Phase F1 derived blouse.

Offline reference only (Blender + installed MPFB extension); Character Studio
never imports MPFB or Blender at runtime.

Usage:
  blender --background --python art/lab/character-studio/tools/mpfb_part_oracle.py -- \
      --output art/lab/character-studio/out/oracle/f1_blouse_oracle.json
"""
import argparse
import json
import sys

import bpy
from bl_ext.user_default.mpfb.entities.clothes.mhclo import Mhclo
from bl_ext.user_default.mpfb.services.clothesservice import ClothesService
from bl_ext.user_default.mpfb.services.humanservice import HumanService
from bl_ext.user_default.mpfb.services.targetservice import TargetService

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--output", required=True)
args = ap.parse_args(argv)

SOURCE_MHCLO = "/home/zach/.config/blender/5.3/extensions/.user/user_default/mpfb/data/clothes/female_elegantsuit01/female_elegantsuit01.mhclo"
DERIVED_MHCLO = "/run/media/zach/Games/lantern-and-steel/tools/character-studio/assets/parts/cc0_elegant_blouse/cc0_elegant_blouse.mhclo"

bpy.ops.wm.read_factory_settings(use_empty=True)
macro = TargetService.get_default_macro_info_dict()
macro["gender"] = 0.0
macro["race"] = {"asian": 1.0 / 3.0, "caucasian": 1.0 / 3.0, "african": 1.0 / 3.0}
base = HumanService.create_human(
    mask_helpers=False,
    detailed_helpers=True,
    extra_vertex_groups=True,
    feet_on_ground=True,
    scale=0.1,
    macro_detail_dict=macro,
)
bpy.context.view_layer.update()
dg = bpy.context.evaluated_depsgraph_get()
ev = base.evaluated_get(dg)
em = ev.to_mesh()
base_co = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in em.vertices]
ev.to_mesh_clear()
out = {
    "description": "MPFB 2.0.18 fitted clothing oracle for F1 derived blouse; raw Blender coords with feet_on_ground=True scale=0.1; canonical LAS = (-x, -y, z)",
    "macro": macro,
    "base": base_co,
    "source": None,
    "derived": None,
}
for label, path in [("source", SOURCE_MHCLO), ("derived", DERIVED_MHCLO)]:
    mhclo = Mhclo()
    mhclo.load(path)
    clothes = mhclo.load_mesh(bpy.context)
    ClothesService.fit_clothes_to_human(clothes, base, mhclo)
    bpy.context.view_layer.update()
    out[label] = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in clothes.data.vertices]
    bpy.data.objects.remove(clothes, do_unlink=True)
with open(args.output, "w") as f:
    json.dump(out, f)
print("WROTE_F1_ORACLE", args.output, "base", len(out["base"]), "source", len(out["source"]), "derived", len(out["derived"]))
for label in ["base", "derived"]:
    pts = out[label]
    bounds = [[min(p[i] for p in pts), max(p[i] for p in pts)] for i in range(3)]
    print("F1_ORACLE_BOUNDS", label, bounds)
