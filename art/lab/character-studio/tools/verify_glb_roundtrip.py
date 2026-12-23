#!/usr/bin/env python3
"""Blender roundtrip check for a Character Studio skinned GLB.

Supports both the Phase D body-only GLB and Phase F1 GLB exports with separate
skinned garment mesh(es) sharing the same skeleton and non-destructive body mask.

Run headless in Blender with a running Character Studio server:
  blender --background --python art/lab/character-studio/tools/verify_glb_roundtrip.py -- \
    --glb art/lab/character-studio/out/glb/neutral.glb \
    --state art/lab/character-studio/out/glb/neutral_state.json \
    --url http://127.0.0.1:8787 --tolerance 0.0001
"""
import argparse
import json
import math
import struct
import sys
import urllib.request
from pathlib import Path

import bpy
from mathutils.kdtree import KDTree

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--glb", required=True)
ap.add_argument("--state", required=True)
ap.add_argument("--url", default="http://127.0.0.1:8787")
ap.add_argument("--tolerance", type=float, default=1e-4)
ap.add_argument(
    "--part-tolerance",
    type=float,
    default=5e-4,
    help="part tolerance accounts for Rust 5-influence authoring weights truncated to GLB strongest-4",
)
args = ap.parse_args(argv)

base = args.url.rstrip("/")
state = json.load(open(args.state))
cat = json.load(urllib.request.urlopen(base + "/api/catalog"))
mesh_info = json.load(urllib.request.urlopen(base + "/api/mesh"))
rig_info = json.load(urllib.request.urlopen(base + "/api/rig"))
eval_req = urllib.request.Request(
    base + "/api/evaluate",
    data=json.dumps({"revision": 1, "state": state}).encode(),
    headers={"Content-Type": "application/json"},
)
ev = json.load(urllib.request.urlopen(eval_req))
rmap = mesh_info["render_to_canonical"]
expected_body = [
    [ev["positions"][c * 3], ev["positions"][c * 3 + 1], ev["positions"][c * 3 + 2]]
    for c in rmap
]
expected_body_world = [(-p[0], -p[1], p[2]) for p in expected_body]  # glTF import Blender frame
expected_parts = [p for p in ev.get("modular_parts", []) if p.get("visible")]
mask_info = ev.get("body_mask", {"apply": False, "masked_triangles": []})
masked_count = len(mask_info.get("masked_triangles", [])) if mask_info.get("apply") else 0
expected_body_polys = 27596 - masked_count

def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def rgb_to_hsv(r, g, b):
    mx, mn = max(r, g, b), min(r, g, b)
    d = mx - mn
    if d <= 1e-8:
        h = 0.0
    elif abs(mx - r) <= 1e-8:
        h = (((g - b) / d) % 6.0) / 6.0
    elif abs(mx - g) <= 1e-8:
        h = ((b - r) / d + 2.0) / 6.0
    else:
        h = ((r - g) / d + 4.0) / 6.0
    return h, (0.0 if mx <= 1e-8 else d / mx), mx


def hsv_to_rgb(h, s, v):
    h6 = (h % 1.0) * 6.0
    c = v * s
    x = c * (1.0 - abs((h6 % 2.0) - 1.0))
    m = v - c
    sector = int(h6) % 6
    pairs = [(c, x, 0), (x, c, 0), (0, c, x), (0, x, c), (x, 0, c), (c, 0, x)]
    r, g, b = pairs[sector]
    return r + m, g + m, b + m


def effective_tint_linear(tint, hue_shift, saturation, brightness, opacity):
    hx = tint.lstrip("#")
    r, g, b = (int(hx[i:i + 2], 16) / 255.0 for i in (0, 2, 4))
    h, s, v = rgb_to_hsv(r, g, b)
    h2 = (h + hue_shift / 360.0) % 1.0
    s2 = min(1.0, max(0.0, s * saturation))
    v2 = min(1.0, max(0.0, v * brightness))
    ro, go, bo = hsv_to_rgb(h2, s2, v2)
    return [
        srgb_to_linear(ro),
        srgb_to_linear(go),
        srgb_to_linear(bo),
        min(1.0, max(0.0, opacity)),
    ]


def read_glb_json(path):
    data = Path(path).read_bytes()
    jl = struct.unpack("<I", data[12:16])[0]
    return json.loads(data[20:20 + jl])


glb_json = read_glb_json(args.glb)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=args.glb)
arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
meshes = [
    o
    for o in bpy.data.objects
    if o.type == "MESH" and any(m.type == "ARMATURE" for m in o.modifiers)
]


def is_part_mesh(o):
    return any(m and m.name.startswith("part_") for m in o.data.materials)


part_objs = [o for o in meshes if is_part_mesh(o)]
body_objs = [o for o in meshes if not is_part_mesh(o)]
assert len(body_objs) == 1, f"expected one skinned body mesh, got {[m.name for m in body_objs]}"
assert len(part_objs) == len(expected_parts), (
    f"expected {len(expected_parts)} skinned part mesh(es), got {[m.name for m in part_objs]}"
)
assert len(meshes) == 1 + len(expected_parts), [m.name for m in meshes]

expected_bones = [j["name"] for j in rig_info["joints"]]
actual_bones = [b.name for b in arm.data.bones]
assert set(actual_bones) == set(expected_bones), "bone name set mismatch"
assert len(actual_bones) == 66, len(actual_bones)
weighted_names = {j["name"] for j in rig_info["joints"] if j["weighted"]}


def validate_weights(obj):
    vg_names = [g.name for g in obj.vertex_groups]
    unweighted = 0
    max_infl = 0
    min_sum = 10.0
    max_sum = 0.0
    bad_sum = 0
    unweighted_bone_weights = 0
    for v in obj.data.vertices:
        gs = [(vg_names[g.group], g.weight) for g in v.groups if g.weight > 1e-8]
        if not gs:
            unweighted += 1
            continue
        s = sum(w for _, w in gs)
        min_sum = min(min_sum, s)
        max_sum = max(max_sum, s)
        if abs(s - 1.0) > 5e-4:
            bad_sum += 1
        max_infl = max(max_infl, len(gs))
        for name, w in gs:
            if name not in weighted_names:
                unweighted_bone_weights += 1
    return {
        "unweighted": unweighted,
        "bad_sum": bad_sum,
        "max_infl": max_infl,
        "min_sum": min_sum,
        "max_sum": max_sum,
        "unweighted_bone_weights": unweighted_bone_weights,
    }


def world_positions_and_error(obj, expected_world):
    dg = bpy.context.evaluated_depsgraph_get()
    ev_obj = obj.evaluated_get(dg)
    ev_mesh = ev_obj.to_mesh()
    kd = KDTree(len(expected_world))
    for i, p in enumerate(expected_world):
        kd.insert(p, i)
    kd.balance()
    errs = []
    zmin = math.inf
    zmax = -math.inf
    for v in ev_mesh.vertices:
        w = ev_obj.matrix_world @ v.co
        zmin = min(zmin, w.z)
        zmax = max(zmax, w.z)
        _co, _idx, dist = kd.find((w.x, w.y, w.z))
        errs.append(dist)
    ev_obj.to_mesh_clear()
    max_err = max(errs) if errs else 0.0
    rms = math.sqrt(sum(e * e for e in errs) / len(errs)) if errs else 0.0
    return max_err, rms, zmin, zmax


obj = body_objs[0]
me = obj.data
if masked_count == 0:
    assert len(me.vertices) == 15063, len(me.vertices)
else:
    # Blender's glTF importer drops vertices unreferenced after masked triangles
    # are filtered out of the glTF index buffer; all remaining body vertices must
    # still coincide with the Rust-evaluated canonical render positions.
    assert 0 < len(me.vertices) <= 15063, len(me.vertices)
assert len(me.polygons) == expected_body_polys, (len(me.polygons), expected_body_polys)
assert len(me.uv_layers) == 1
body_mat_names = [m.name for m in me.materials if m]
assert body_mat_names == ["skin", "eyes", "teeth", "lashes"], body_mat_names
assert any(m.type == "ARMATURE" and m.object == arm for m in obj.modifiers)
body_w = validate_weights(obj)
assert body_w["unweighted"] == 0, body_w
assert body_w["bad_sum"] == 0, body_w
assert body_w["max_infl"] <= 4, body_w
assert body_w["unweighted_bone_weights"] == 0, body_w
body_max, body_rms, body_zmin, body_zmax = world_positions_and_error(obj, expected_body_world)
assert body_max <= args.tolerance, (body_max, args.tolerance)

part_reports = []
for exp in expected_parts:
    pid = exp["id"]
    matches = []
    for o in part_objs:
        mats = [m.name for m in o.data.materials if m]
        if mats == [f"part_{pid}"] or o.name == f"Part:{pid}":
            matches.append(o)
    assert len(matches) == 1, (pid, [m.name for m in matches])
    pobj = matches[0]
    pme = pobj.data
    part_info = json.load(urllib.request.urlopen(base + f"/api/parts/{pid}"))
    assert len(pme.vertices) == part_info["mesh"]["render_vertex_count"], len(pme.vertices)
    assert len(pme.polygons) == part_info["mesh"]["triangle_count"], len(pme.polygons)
    assert len(pme.uv_layers) == 1
    assert [m.name for m in pme.materials if m] == [f"part_{pid}"]
    assert any(m.type == "ARMATURE" and m.object == arm for m in pobj.modifiers)
    pw = validate_weights(pobj)
    assert pw["unweighted"] == 0, pw
    assert pw["bad_sum"] == 0, pw
    assert pw["max_infl"] <= 4, pw
    assert pw["unweighted_bone_weights"] == 0, pw
    pp = exp["positions"]
    assert len(pp) == len(pme.vertices) * 3, (len(pp), len(pme.vertices))
    expected_part_world = [
        (-pp[i * 3], -pp[i * 3 + 1], pp[i * 3 + 2]) for i in range(len(pme.vertices))
    ]
    pmax, prms, pzmin, pzmax = world_positions_and_error(pobj, expected_part_world)
    assert pmax <= args.part_tolerance, (pmax, args.part_tolerance)
    materials_info = part_info["material"]
    mat = pme.materials[0]
    nt = mat.node_tree
    assert nt is not None, f"{pid}: imported material has no nodes"
    bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
    assert bsdf is not None, f"{pid}: no Principled BSDF after Blender import"
    opacity = float(materials_info["opacity"])
    glb_mat = next(
        (m for m in glb_json.get("materials", []) if m.get("name") == f"part_{pid}"), None
    )
    assert glb_mat is not None, f"{pid}: GLB JSON material missing"
    glb_factor = glb_mat["pbrMetallicRoughness"]["baseColorFactor"]
    assert abs(float(glb_factor[3]) - opacity) < 1e-5, (pid, glb_factor, opacity)
    expected_alpha_mode = "BLEND" if opacity < 0.999 else "OPAQUE"
    assert glb_mat.get("alphaMode", "OPAQUE") == expected_alpha_mode, (
        pid,
        glb_mat.get("alphaMode"),
        expected_alpha_mode,
    )
    assert bool(glb_mat.get("doubleSided", False)) == bool(materials_info["double_sided"])
    alpha_in = bsdf.inputs["Alpha"]
    if alpha_in.is_linked:
        # Blender importer multiplies texture alpha by factor alpha via a Math node.
        linked = alpha_in.links[0].from_node
        assert linked.type == "MATH" and linked.operation == "MULTIPLY", (
            pid,
            linked.type,
            getattr(linked, "operation", None),
        )
        factors = [float(i.default_value) for i in linked.inputs if not i.is_linked]
        assert any(abs(v - opacity) < 1e-4 for v in factors), (pid, factors, opacity)
        assert getattr(mat, "surface_render_method", "") in ("BLENDED", "BLEND"), (
            pid,
            getattr(mat, "surface_render_method", None),
        )
    else:
        assert abs(alpha_in.default_value - opacity) < 1e-4, (
            pid,
            alpha_in.default_value,
            opacity,
        )
    assert abs(bsdf.inputs["Roughness"].default_value - float(materials_info["roughness"])) < 1e-4
    assert abs(bsdf.inputs["Metallic"].default_value - float(materials_info["metallic"])) < 1e-4
    assert bool(mat.use_backface_culling) == (not bool(materials_info["double_sided"])), (
        pid,
        mat.use_backface_culling,
        materials_info["double_sided"],
    )
    expected_kinds = sorted(materials_info.get("textures", {}).keys())
    image_nodes = [n for n in nt.nodes if n.type == "TEX_IMAGE"]
    if expected_kinds:
        assert len(image_nodes) == len(expected_kinds), (
            pid,
            "imported image texture nodes",
            [n.image.name if n.image else None for n in image_nodes],
            expected_kinds,
        )
        for n in image_nodes:
            assert n.image is not None, f"{pid}: empty image node"
            assert n.image.size[0] > 0 and n.image.size[1] > 0, (
                pid,
                n.image.name,
                tuple(n.image.size),
            )
            assert n.image.has_data or n.image.packed_file is not None, (
                pid,
                n.image.name,
                "imported image has no pixel/packed data",
            )
        if "diffuse" in expected_kinds:
            mix = next((n for n in nt.nodes if n.type == "MIX"), None)
            assert mix is not None and mix.blend_type == "MULTIPLY", f"{pid}: missing tint Mix node"
            b_rgba = next(i for i in mix.inputs if i.name == "B" and i.type == "RGBA")
            inst = (state.get("parts") or {}).get(pid) or {}
            tint = str(inst.get("tint") or materials_info["default_tint"]).upper()
            hue_shift = float(inst.get("hue_shift", 0.0))
            saturation = float(inst.get("saturation", 1.0))
            brightness = float(inst.get("brightness", 1.0))
            expected_factor = effective_tint_linear(
                tint, hue_shift, saturation, brightness, opacity
            )
            got = list(b_rgba.default_value)
            # Blender keeps texture/factor alpha in a separate Alpha Math node;
            # compare RGB tint factor here and opacity above.
            assert max(abs(got[k] - expected_factor[k]) for k in range(3)) < 1e-4, (
                pid,
                "tint factor mismatch after Blender import",
                got,
                expected_factor,
            )
            assert bsdf.inputs["Base Color"].is_linked, f"{pid}: Base Color texture not linked"
        if "normal" in expected_kinds:
            nm = next((n for n in nt.nodes if n.type == "NORMAL_MAP"), None)
            assert nm is not None and bsdf.inputs["Normal"].is_linked, f"{pid}: normal map not linked"
        if "ao" in expected_kinds:
            assert any(n.type == "SEPARATE_COLOR" for n in nt.nodes), f"{pid}: AO node missing"
            assert any(n.type == "GROUP" for n in nt.nodes), f"{pid}: glTF occlusion group missing"
    else:
        assert len(image_nodes) == 0, pid
    part_reports.append(
        {
            "id": pid,
            "verts": len(pme.vertices),
            "polys": len(pme.polygons),
            "max_error_m": pmax,
            "rms_m": prms,
            "z": (pzmin, pzmax),
            "weights": pw,
            "materials": {
                "textures": expected_kinds,
                "images": [
                    [n.image.name, list(n.image.size)] for n in image_nodes if n.image
                ],
                "alpha": opacity,
                "double_sided": bool(materials_info["double_sided"]),
            },
        }
    )

assert len(body_mat_names) + len(part_reports) == (4 if not part_reports else 5)
print(
    "GLB_ROUNDTRIP_PASS",
    args.glb,
    "bones",
    len(actual_bones),
    "skinned_meshes",
    len(meshes),
    "body_verts",
    len(me.vertices),
    "body_polys",
    len(me.polygons),
    "masked_body_tris",
    masked_count,
    "materials",
    len(body_mat_names) + len(part_reports),
    "body_weights",
    f"sum={body_w['min_sum']:.7f}..{body_w['max_sum']:.7f}",
    "max_influences",
    body_w["max_infl"],
    "unweighted",
    body_w["unweighted"],
    "nonweighted_bone_weights",
    body_w["unweighted_bone_weights"],
    "z",
    f"{body_zmin:.4f}..{body_zmax:.4f}",
    "max_error_m",
    f"{body_max:.9f}",
    "rms_m",
    f"{body_rms:.9f}",
)
for pr in part_reports:
    print(
        "GLB_ROUNDTRIP_PART",
        pr["id"],
        "verts",
        pr["verts"],
        "polys",
        pr["polys"],
        "weights_sum",
        f"sum={pr['weights']['min_sum']:.7f}..{pr['weights']['max_sum']:.7f}",
        "max_influences",
        pr["weights"]["max_infl"],
        "unweighted",
        pr["weights"]["unweighted"],
        "z",
        f"{pr['z'][0]:.4f}..{pr['z'][1]:.4f}",
        "max_error_m",
        f"{pr['max_error_m']:.9f}",
        "rms_m",
        f"{pr['rms_m']:.9f}",
        "materials",
        json.dumps(pr["materials"], separators=(",", ":")),
    )
