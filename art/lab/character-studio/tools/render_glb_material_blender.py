#!/usr/bin/env python3
"""Offline Blender material-appearance preview for an exported Character Studio
GLB (imports the actual GLB, not authoring data).

Usage:
  blender --background --python art/lab/character-studio/tools/render_glb_material_blender.py -- \
    --glb art/lab/character-studio/out/glb/f1_neutral.glb \
    --out art/lab/character-studio/out/glb/f1_material_preview.png \
    [--part-material part_cc0_elegant_blouse] [--engine CYCLES]
"""
import argparse
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--glb", required=True)
ap.add_argument("--out", required=True)
ap.add_argument("--part-material", default="")
ap.add_argument("--engine", default="BLENDER_EEVEE")
ap.add_argument("--size", type=int, default=640)
args = ap.parse_args(argv)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(Path(args.glb).resolve()))
scene = bpy.context.scene
scene.render.resolution_x = args.size
scene.render.resolution_y = args.size
scene.render.resolution_percentage = 100
scene.render.film_transparent = False
scene.render.image_settings.file_format = "PNG"
scene.render.filepath = str(Path(args.out).resolve())
scene.render.engine = args.engine
if args.engine == "CYCLES":
    scene.cycles.samples = 32
    scene.cycles.use_denoising = True
    scene.cycles.device = "CPU"

# Neutral studio world + lights.
world = bpy.data.worlds.new("PreviewWorld")
world.use_nodes = True
bg = world.node_tree.nodes["Background"]
bg.inputs[0].default_value = (0.045, 0.052, 0.064, 1.0)
bg.inputs[1].default_value = 0.8
scene.world = world

def add_light(name, kind, energy, loc, rot):
    data = bpy.data.lights.new(name, kind)
    data.energy = energy
    if kind == "AREA":
        data.size = 2.5
    obj = bpy.data.objects.new(name, data)
    obj.location = loc
    obj.rotation_euler = rot
    scene.collection.objects.link(obj)
    return obj

add_light("Key", "AREA", 450.0, (2.2, -3.0, 2.8), (math.radians(55), 0, math.radians(35)))
add_light("Fill", "AREA", 180.0, (-2.5, -2.2, 1.8), (math.radians(65), 0, math.radians(-45)))
add_light("Rim", "AREA", 220.0, (0.0, 2.8, 2.6), (math.radians(-55), 0, 0))

target = None
if args.part_material:
    for o in bpy.data.objects:
        if o.type == "MESH" and any(m and m.name == args.part_material for m in o.data.materials):
            target = o
            break
if target is None:
    # Prefer a part mesh if present, otherwise the largest skinned body mesh.
    parts = [
        o for o in bpy.data.objects
        if o.type == "MESH" and any(m and m.name.startswith("part_") for m in o.data.materials)
    ]
    if parts:
        target = parts[0]
    else:
        meshes = [o for o in bpy.data.objects if o.type == "MESH" and o.name != "Icosphere"]
        target = max(meshes, key=lambda o: len(o.data.polygons)) if meshes else None
if target is None:
    raise SystemExit("no mesh target found")

dg = bpy.context.evaluated_depsgraph_get()
ev = target.evaluated_get(dg)
pts = [ev.matrix_world @ v.co for v in ev.to_mesh().vertices]
ev.to_mesh_clear()
if not pts:
    raise SystemExit("target has no vertices")
mn = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
mx = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
center = (mn + mx) * 0.5
extent = max((mx - mn).x, (mx - mn).y, (mx - mn).z)

cam_data = bpy.data.cameras.new("Camera")
cam_data.type = "ORTHO"
cam_data.ortho_scale = max(0.35, extent * 1.35)
cam = bpy.data.objects.new("Camera", cam_data)
scene.collection.objects.link(cam)
scene.camera = cam
# Front three-quarter camera in Blender space (-Y is canonical +Y forward).
yaw = math.radians(28)
dist = max(2.0, extent * 4.0)
cam.location = center + Vector((math.sin(yaw) * dist, -math.cos(yaw) * dist, 0.08 * dist))
direction = center - cam.location
cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
bpy.ops.render.render(write_still=True)
print("WROTE_MATERIAL_PREVIEW", args.out, "target", target.name, "extent", round(extent, 4))
