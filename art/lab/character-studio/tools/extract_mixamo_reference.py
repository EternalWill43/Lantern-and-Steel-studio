#!/usr/bin/env python3
"""Extract the owner's Mixamo-rigged MPFB2 female reference into a tracked,
data-driven Character Studio rig schema + canonical vertex weights.

Run offline in Blender (uses installed MPFB 2.0.18 only as a read-only oracle
for canonical landmark/helper vertex positions):

  blender --background --python art/lab/character-studio/tools/extract_mixamo_reference.py -- \
    --fbx "/home/zach/Downloads/Walking (1).fbx" \
    --mpfb-data /home/zach/.config/blender/5.3/extensions/user_default/mpfb/data \
    --output-dir tools/character-studio/assets/rig

The source FBX is never modified. Outputs:
  las_mixamo_female_v1.json          ordered joints/rest matrices/landmarks/
                                     aliases/mirror map/sockets/provenance
  las_mixamo_female_v1_weights.json.gz  canonical 19,158-vertex weights
                                     (body exact from FBX, visible non-body ->
                                     Head, hidden helpers nearest body surface)
"""
import argparse
import gzip
import hashlib
import importlib
import json
import math
import os
import sys
from collections import Counter

import bpy
from mathutils import Matrix, Vector

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--fbx", default="/home/zach/Downloads/Walking (1).fbx")
ap.add_argument(
    "--mpfb-data",
    default="/home/zach/.config/blender/5.3/extensions/user_default/mpfb/data",
)
ap.add_argument("--output-dir", default="tools/character-studio/assets/rig")
ap.add_argument("--rig-id", default="las_mixamo_female_v1")
args = ap.parse_args(argv)

RIG_ID = args.rig_id
FBX_PATH = os.path.abspath(args.fbx)
MPFB_DATA = os.path.abspath(args.mpfb_data)
OUT_DIR = os.path.abspath(args.output_dir)
os.makedirs(OUT_DIR, exist_ok=True)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def round_list(values, digits=8):
    return [round(float(x), digits) for x in values]


def mat4_rows(m):
    return [[round(float(m[r][c]), 9) for c in range(4)] for r in range(4)]


# Canonical LAS = T @ Blender_world, T = diag(-1,-1,1) (proper 180deg Z rotation).
C = Matrix(((-1.0, 0.0, 0.0, 0.0), (0.0, -1.0, 0.0, 0.0), (0.0, 0.0, 1.0, 0.0), (0.0, 0.0, 0.0, 1.0)))


def canonical_world_matrix(m_world_blender):
    """Convert an armature-world matrix to canonical LAS metres/rotation."""
    loc, rot, _scale = m_world_blender.decompose()
    # Keep source orientation/roll, apply canonical basis rotation, metres.
    R_b = rot.to_matrix().to_4x4()
    # Left-multiply by the basis change: canonical world orientation =
    # C * R_blender_world. Parent-relative local rotations then stay equal to
    # the imported source local rotations, preserving source bone axes/roll.
    R_c = C @ R_b
    t_c = C @ loc
    M = R_c.to_4x4()
    for i in range(3):
        M[i][3] = t_c[i]
    M[3][3] = 1.0
    return M


def mat4_mul(a, b):
    return a @ b


def inv_rigid(m):
    return m.inverted()


def quat_xyzw(q):
    # mathutils Quaternion is (w,x,y,z); archive ordering xyzw.
    return [round(float(q.x), 9), round(float(q.y), 9), round(float(q.z), 9), round(float(q.w), 9)]


def rot_quat_from_matrix(m):
    return m.to_quaternion()


# ---------------------------------------------------------------------------
# 1. Import reference FBX and gather exact skeleton + skin weights.
# ---------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=FBX_PATH)
armature_obj = next(o for o in bpy.data.objects if o.type == "ARMATURE")
mesh_obj = next(o for o in bpy.data.objects if o.type == "MESH")
arm_world_scale = list(armature_obj.scale)
arm_world_rot = list(armature_obj.rotation_euler)
mesh_world_scale = list(mesh_obj.scale)
mesh_world_rot = list(mesh_obj.rotation_euler)
scene = bpy.context.scene
source_scene_fps = int(scene.render.fps)
source_bones = list(armature_obj.data.bones)
source_mesh_local = [list(v.co) for v in mesh_obj.data.vertices]
source_mesh_polys = [list(p.vertices) for p in mesh_obj.data.polygons]
source_vg_names = [g.name for g in mesh_obj.vertex_groups]
source_vg_index_to_name = {i: g.name for i, g in enumerate(mesh_obj.vertex_groups)}
source_weights = []
for v in mesh_obj.data.vertices:
    entries = []
    for g in v.groups:
        if g.weight > 1e-12:
            entries.append((source_vg_index_to_name[g.group], float(g.weight)))
    source_weights.append(entries)
source_actions = []
for a in bpy.data.actions:
    source_actions.append({
        "name": a.name,
        "frame_range": [float(a.frame_range[0]), float(a.frame_range[1])],
    })

# Topological stable ordering: root first, then source bone order with parents
# guaranteed before children.
ordered_source = []
remaining = list(source_bones)
while remaining:
    progressed = False
    for b in list(remaining):
        if b.parent is None or b.parent.name in ordered_source:
            ordered_source.append(b.name)
            remaining.remove(b)
            progressed = True
    if not progressed:
        raise RuntimeError("cycle or disconnected source bone hierarchy")
assert len(ordered_source) == len(source_bones)

# Canonical rest world transforms for source bones.
canonical_rest_world = {}
source_rest_heads = {}
source_rest_tails = {}
for b in source_bones:
    m_world = armature_obj.matrix_world @ b.matrix_local
    m_c = canonical_world_matrix(m_world)
    canonical_rest_world[b.name] = m_c
    head_w = C @ (armature_obj.matrix_world @ b.head_local)
    tail_w = C @ (armature_obj.matrix_world @ b.tail_local)
    source_rest_heads[b.name] = head_w
    source_rest_tails[b.name] = tail_w

# Add our nondeforming motion root above Hips with a compensating local
# transform so Hips rest world is unchanged. Root local +Y = canonical +Z
# (root tail up), local +X = canonical +X, local +Z = canonical -Y.
ROOT_NAME = "las_motion_root"
ROOT_LENGTH = 0.25
root_R = Matrix(((1.0, 0.0, 0.0), (0.0, 0.0, -1.0), (0.0, 1.0, 0.0)))  # columns X=(1,0,0),Y=(0,0,1),Z=(0,-1,0)
root_world = Matrix.Identity(4)
for r in range(3):
    for c in range(3):
        root_world[r][c] = root_R[r][c]
root_head = [0.0, 0.0, 0.0]
root_tail = [0.0, 0.0, ROOT_LENGTH]

# Fit definitions from MPFB standard rig metadata (explicit anatomical landmarks).
mpfb_rig_path = os.path.join(MPFB_DATA, "rigs/standard/rig.mixamo.json")
mpfb_rig = json.load(open(mpfb_rig_path))["bones"]
mpfb_rig_sha = sha256_file(mpfb_rig_path)
weighted_names = set(source_vg_names)
assert weighted_names == set(mpfb_rig.keys()), (
    "source weighted bones do not match MPFB mixamo landmark metadata",
    sorted(weighted_names - set(mpfb_rig.keys())),
    sorted(set(mpfb_rig.keys()) - weighted_names),
)


def landmark_def(entry):
    strategy = entry.get("strategy")
    if strategy == "CUBE":
        return {
            "kind": "cube_centroid",
            "source_group": entry["cube_name"],
            "source_metadata": "MPFB 2.0.18 rigs/standard/rig.mixamo.json",
        }
    if strategy == "MEAN":
        return {
            "kind": "vertex_mean",
            "indices": [int(i) for i in entry.get("vertex_indices", [])],
            "source_metadata": "MPFB 2.0.18 rigs/standard/rig.mixamo.json",
        }
    raise RuntimeError(f"unsupported landmark strategy {strategy} for {entry}")

# Provenance of exact body topology / index correspondence against hm08 base.obj.
base_obj_path = os.path.join(MPFB_DATA, "3dobjs/base.obj")
base_vertices_raw = []
body_faces = []
group = ""
with open(base_obj_path) as f:
    for line in f:
        parts = line.split()
        if not parts:
            continue
        if parts[0] == "v":
            base_vertices_raw.append(tuple(float(x) for x in parts[1:4]))
        elif parts[0] == "g":
            group = " ".join(parts[1:])
        elif parts[0] == "f" and group == "body":
            body_faces.append([int(tok.split("/")[0]) - 1 for tok in parts[1:]])
assert len(body_faces) == len(source_mesh_polys), (len(body_faces), len(source_mesh_polys))
face_match = sum(1 for a, b in zip(body_faces, source_mesh_polys) if a == b)
assert face_match == len(body_faces), f"body face correspondence failed {face_match}/{len(body_faces)}"
canonical_face_blob = "\n".join(",".join(map(str, f)) for f in body_faces)
reference_face_blob = "\n".join(",".join(map(str, f)) for f in source_mesh_polys)

# Build joints: root + source bones.
joints = []
joint_index = {}
root_joint = {
    "index": 0,
    "name": ROOT_NAME,
    "source_name": None,
    "parent": None,
    "role": "motion_root",
    "semantic_alias": "root",
    "deform": False,
    "weighted": False,
    "leaf_marker": False,
    "mirror": None,
    "rest_world": mat4_rows(root_world),
    "rest_local": mat4_rows(root_world),
    "rest_head": round_list(root_head),
    "rest_tail": round_list(root_tail),
    "rest_orientation_xyzw": quat_xyzw(rot_quat_from_matrix(root_world)),
    "length": ROOT_LENGTH,
    "fit": {
        "kind": "fixed_root",
        "note": "Ground origin (0,0,0), local +Y along canonical +Z (yaw), nondeforming placement root.",
    },
    "limits": None,
}
joints.append(root_joint)
joint_index[ROOT_NAME] = 0

# Role / semantic alias helpers.
FINGER_ALIAS = {
    "Thumb": "thumb",
    "Index": "index",
    "Middle": "middle",
    "Ring": "ring",
    "Pinky": "pinky",
}


def classify_bone(name):
    short = name.split(":")[-1]
    side = None
    if short.startswith("Left"):
        side = ".L"
        core = short[4:]
    elif short.startswith("Right"):
        side = ".R"
        core = short[5:]
    else:
        core = short
    if core == "Hips":
        return "pelvis", "pelvis", side
    if core == "Spine":
        return "spine_01", "spine_01", side
    if core == "Spine1":
        return "spine_02", "spine_02", side
    if core == "Spine2":
        return "chest", "chest", side
    if core == "Neck":
        return "neck_01", "neck_01", side
    if core == "Head":
        return "head", "head", side
    if core == "HeadTop_End":
        return "head_top_observation_marker", "head_top_marker", side
    if core == "Shoulder":
        return "clavicle", "clavicle" + (side or ""), side
    if core == "Arm":
        return "upper_arm", "upper_arm" + (side or ""), side
    if core == "ForeArm":
        return "forearm", "forearm" + (side or ""), side
    if core == "Hand":
        return "hand", "hand" + (side or ""), side
    if core in ("UpLeg",):
        return "thigh", "thigh" + (side or ""), side
    if core in ("Leg",):
        return "shin", "shin" + (side or ""), side
    if core == "Foot":
        return "foot", "foot" + (side or ""), side
    if core == "ToeBase":
        return "toe", "toe" + (side or ""), side
    if core == "Toe_End":
        return "toe_tip_observation_marker", "toe_tip_marker" + (side or ""), side
    for finger, fname in FINGER_ALIAS.items():
        prefix = "Hand" + finger
        if core.startswith(prefix):
            seg = core[len(prefix):]
            if seg in ("1", "2", "3"):
                return f"{fname}_{int(seg):02d}", f"{fname}_{int(seg):02d}" + (side or ""), side
            if seg == "4":
                return f"{fname}_tip_observation_marker", f"{fname}_tip_marker" + (side or ""), side
    return "reference_bone", short.lower() + (side or ""), side


def mirror_name(name):
    short = name.split(":")[-1]
    if short.startswith("Left"):
        candidate = name.rsplit(":", 1)[0] + ":Right" + short[4:] if ":" in name else "Right" + short[4:]
    elif short.startswith("Right"):
        candidate = name.rsplit(":", 1)[0] + ":Left" + short[5:] if ":" in name else "Left" + short[5:]
    else:
        return None
    return candidate if candidate in weighted_names or candidate in source_rest_heads else None


source_bone_by_name = {b.name: b for b in source_bones}
for name in ordered_source:
    b = source_bone_by_name[name]
    parent = ROOT_NAME if b.parent is None else b.parent.name
    role, alias, _side = classify_bone(name)
    is_weighted = name in weighted_names
    is_leaf = not is_weighted
    if name in mpfb_rig:
        fit = {
            "kind": "landmarks",
            "head": landmark_def(mpfb_rig[name]["head"]),
            "tail": landmark_def(mpfb_rig[name]["tail"]),
        }
    else:
        fit = {
            "kind": "leaf_from_parent_segment",
            "parent": parent,
            "note": "Unweighted observation/leaf marker; fitted by the parent's local head/tail similarity transform, preserving source rest local orientation ratio.",
        }
    m_c = canonical_rest_world[name]
    parent_m = root_world if b.parent is None else canonical_rest_world[b.parent.name]
    local_m = inv_rigid(parent_m) @ m_c
    joints.append({
        "index": len(joints),
        "name": name,
        "source_name": name,
        "parent": parent,
        "role": role,
        "semantic_alias": alias,
        "deform": bool(is_weighted),
        "weighted": bool(is_weighted),
        "leaf_marker": bool(is_leaf),
        "mirror": mirror_name(name),
        "rest_world": mat4_rows(m_c),
        "rest_local": mat4_rows(local_m),
        "rest_head": round_list(source_rest_heads[name]),
        "rest_tail": round_list(source_rest_tails[name]),
        "rest_orientation_xyzw": quat_xyzw(rot_quat_from_matrix(m_c)),
        "length": round(float((source_rest_tails[name] - source_rest_heads[name]).length), 9),
        "fit": fit,
        "limits": None,
    })
    joint_index[name] = len(joints) - 1

assert len(joints) == 66, len(joints)
assert len([j for j in joints if j["weighted"]]) == 52
assert len([j for j in joints if j["leaf_marker"]]) == 13

semantic_aliases = {j["semantic_alias"]: j["name"] for j in joints}
mirror_map = {j["name"]: j["mirror"] for j in joints if j["mirror"]}

# ---------------------------------------------------------------------------
# 2. Canonical human-female evaluation via installed MPFB (read-only oracle)
#    for helper landmark positions / hidden-helper weight transfer.
# ---------------------------------------------------------------------------
# Remove FBX scene objects first; MPFB create_human adds its own.
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o, do_unlink=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
mod = importlib.import_module("bl_ext.user_default.mpfb")
prefix = mod.__name__
hs = importlib.import_module(prefix + ".services.humanservice")
base_macro = {
    "gender": 0.0,
    "age": 0.5,
    "muscle": 0.5,
    "weight": 0.5,
    "proportions": 0.5,
    "height": 0.5,
    "cupsize": 0.5,
    "firmness": 0.5,
    "race": {"asian": 1 / 3, "caucasian": 1 / 3, "african": 1 / 3},
}
h = hs.HumanService.create_human(mask_helpers=False, macro_detail_dict=base_macro)
bpy.context.view_layer.update()
dg = bpy.context.evaluated_depsgraph_get()
ev = h.evaluated_get(dg)
me = ev.to_mesh()
canonical_human = [[-float(v.co.x), -float(v.co.y), float(v.co.z)] for v in me.vertices]
ev.to_mesh_clear()
assert len(canonical_human) == 19158, len(canonical_human)
# Remove MPFB human before later distance calculations (KDTree is standalone).
bpy.data.objects.remove(h, do_unlink=True)

# Helper ranges from MPFB metadata.
vg_meta_path = os.path.join(MPFB_DATA, "mesh_metadata/basemesh_vertex_groups.json")
vg_meta = json.load(open(vg_meta_path))
vg_meta_sha = sha256_file(vg_meta_path)
joint_cube_ranges = vg_meta.get("JointCubes", [])


def ranges_to_indices(ranges):
    out = []
    for lo, hi in ranges:
        out.extend(range(int(lo), int(hi) + 1))
    return out


for j in joints:
    j["canonical_vertex_ids"] = None  # filled below for joints with cube landmarks if desired

# ---------------------------------------------------------------------------
# 3. Fit reference skeleton to the canonical human_female oracle landmarks.
#    This also verifies the landmark definitions before writing the schema.
# ---------------------------------------------------------------------------
from mathutils.kdtree import KDTree

group_indices_cache = {}


def group_indices(name):
    if name not in group_indices_cache:
        group_indices_cache[name] = ranges_to_indices(vg_meta.get(name, []))
    return group_indices_cache[name]


def eval_landmark(defn, positions):
    if defn["kind"] == "cube_centroid":
        idx = group_indices(defn["source_group"])
        if not idx:
            raise RuntimeError("missing helper group " + defn["source_group"])
        n = float(len(idx))
        return Vector((
            sum(positions[i][0] for i in idx) / n,
            sum(positions[i][1] for i in idx) / n,
            sum(positions[i][2] for i in idx) / n,
        ))
    if defn["kind"] == "vertex_mean":
        idx = defn["indices"]
        if not idx:
            raise RuntimeError("empty landmark vertex indices")
        n = float(len(idx))
        return Vector((
            sum(positions[i][0] for i in idx) / n,
            sum(positions[i][1] for i in idx) / n,
            sum(positions[i][2] for i in idx) / n,
        ))
    raise RuntimeError("unknown landmark kind " + defn["kind"])


def align_rotation(direction):
    # Minimal rotation from local +Y to `direction`; right-handed.
    d = direction.normalized()
    y = Vector((0.0, 1.0, 0.0))
    if (d - y).length < 1e-10:
        return Matrix.Identity(4)
    if (d + y).length < 1e-10:
        return Matrix.Rotation(math.pi, 4, Vector((1.0, 0.0, 0.0)))
    q = y.rotation_difference(d)
    return q.to_matrix().to_4x4()


def place_matrix(rot4, translation):
    m = rot4.copy()
    for i in range(3):
        m[i][3] = translation[i]
    m[3][3] = 1.0
    return m


def fit_skeleton(positions):
    """Reference-driven fit using explicit landmarks + local leaf transforms."""
    rest_ref = {j["name"]: Matrix(j["rest_world"]) for j in joints}
    out = {}
    out[ROOT_NAME] = {
        "head": Vector(root_head),
        "tail": Vector(root_tail),
        "world": root_world.copy(),
        "length": ROOT_LENGTH,
    }
    # weighted bones first in topological order
    for j in joints[1:]:
        if j["fit"]["kind"] != "landmarks":
            continue
        head = eval_landmark(j["fit"]["head"], positions)
        tail = eval_landmark(j["fit"]["tail"], positions)
        d = tail - head
        length = max(d.length, 1e-6)
        align = align_rotation(d)
        # Preserve reference rest orientation/roll, applying only the minimal
        # shortest-arc basis change from source bone direction to fitted form.
        ref_dir = (source_rest_tails[j["name"]] - source_rest_heads[j["name"]]).normalized()
        ref_world = rest_ref[j["name"]]
        ref_R = ref_world.to_3x3()
        q_align_ref = ref_dir.rotation_difference(d.normalized()).to_matrix().to_4x4()
        fit_R = q_align_ref @ ref_R.to_4x4()
        world = place_matrix(fit_R, head)
        out[j["name"]] = {"head": head, "tail": tail, "world": world, "length": length}
    # leaf markers via parent local similarity
    for j in joints[1:]:
        if j["fit"]["kind"] != "leaf_from_parent_segment":
            continue
        parent = j["fit"]["parent"]
        pf = out[parent]
        ref_p = rest_ref[parent]
        ref_head_p = Vector(source_rest_heads[parent])
        ref_tail_p = Vector(source_rest_tails[parent])
        ref_len = (ref_tail_p - ref_head_p).length
        fit_len = pf["length"]
        scale = fit_len / ref_len
        ref_dir = (ref_tail_p - ref_head_p).normalized()
        fit_dir = (pf["tail"] - pf["head"]).normalized()
        q = ref_dir.rotation_difference(fit_dir).to_matrix().to_4x4()
        ref_leaf = rest_ref[j["name"]]
        leaf_head_ref = Vector(source_rest_heads[j["name"]])
        leaf_tail_ref = Vector(source_rest_tails[j["name"]])
        rel_h = ref_leaf.to_translation()
        rel_t = leaf_tail_ref
        # Transform offsets relative to parent ref head by q and uniform scale.
        fit_head = pf["head"] + q.to_3x3() @ ((leaf_head_ref - ref_head_p) * scale)
        fit_tail = pf["head"] + q.to_3x3() @ ((leaf_tail_ref - ref_head_p) * scale)
        fit_R = q @ ref_leaf.to_3x3().to_4x4()
        world = place_matrix(fit_R, fit_head)
        out[j["name"]] = {"head": fit_head, "tail": fit_tail, "world": world, "length": (fit_tail - fit_head).length}
    return out


fitted_ref = fit_skeleton(canonical_human)
# Expose fitted reference positions / lengths in schema for review.
# Also compute helper cube landmark IDs on each joint where used.
for j in joints:
    f = fitted_ref[j["name"]]
    j["reference_fitted_head"] = round_list(f["head"])
    j["reference_fitted_tail"] = round_list(f["tail"])
    j["reference_fitted_length"] = round(float(f["length"]), 9)
    fit = j["fit"]
    if fit["kind"] == "landmarks":
        for end in ("head", "tail"):
            if fit[end]["kind"] == "cube_centroid":
                fit[end]["canonical_vertex_ids"] = group_indices(fit[end]["source_group"])

# ---------------------------------------------------------------------------
# 4. Nondeforming authoring sockets (schema-only; no IK/prop implementation).
# ---------------------------------------------------------------------------
def fitted_world_pos(name, which="head"):
    return fitted_ref[name][which].copy()


def local_offset_in_parent(parent_name, target_world):
    r = fitted_ref[parent_name]["world"].to_3x3()
    t = fitted_ref[parent_name]["head"]
    return r.transposed() @ (Vector(target_world) - t)


def cube_centroid_eval(group):
    return eval_landmark({"kind": "cube_centroid", "source_group": group}, canonical_human)


sockets = []


def add_socket(name, parent, target_world, note):
    local = local_offset_in_parent(parent, target_world)
    sockets.append({
        "name": name,
        "parent": parent,
        "kind": "nondeforming_authoring_socket",
        "local_translation": round_list(local),
        "local_rotation_xyzw": [0.0, 0.0, 0.0, 1.0],
        "reference_world_position": round_list(target_world),
        "note": note,
    })


hand_L = semantic_aliases["hand.L"]
hand_R = semantic_aliases["hand.R"]
forearm_L = semantic_aliases["forearm.L"]
forearm_R = semantic_aliases["forearm.R"]
pelvis = semantic_aliases["pelvis"]
chest = semantic_aliases["chest"]
neck = semantic_aliases["neck_01"]
head = semantic_aliases["head"]

add_socket("socket_grip.L", hand_L, cube_centroid_eval("joint-l-hand-2"), "Primary grip in left palm")
add_socket("socket_grip.R", hand_R, cube_centroid_eval("joint-r-hand-2"), "Primary grip in right palm")
add_socket("socket_shield.L", forearm_L, 0.5 * (fitted_world_pos(forearm_L, "head") + fitted_world_pos(forearm_L, "tail")), "Forearm shield mount")
add_socket("socket_shield.R", forearm_R, 0.5 * (fitted_world_pos(forearm_R, "head") + fitted_world_pos(forearm_R, "tail")), "Forearm shield mount")
add_socket("socket_hip.L", pelvis, cube_centroid_eval("joint-l-upper-leg"), "Left hip prop mount")
add_socket("socket_hip.R", pelvis, cube_centroid_eval("joint-r-upper-leg"), "Right hip prop mount")
add_socket("socket_back", chest, fitted_world_pos(chest, "head") + Vector((0.0, -0.13, 0.05)), "Back mount on chest")
add_socket("socket_quiver", chest, fitted_world_pos(chest, "head") + Vector((0.07, -0.12, 0.04)), "Back-right quiver mount")
add_socket("socket_neck", neck, fitted_world_pos(neck, "head"), "Neck accessory mount")
add_socket("socket_headgear", head, cube_centroid_eval("joint-head-2"), "Headgear top mount")
eye_l = cube_centroid_eval("joint-l-eye")
eye_r = cube_centroid_eval("joint-r-eye")
add_socket("socket_eye", head, 0.5 * (eye_l + eye_r), "Eye midpoint authoring reference (not first-person authority)")

# Authoring control aliases: FK controls map 1:1 onto deform joints; IK targets
# are intentionally not created until basic FK is validated (Phase D3).
control_aliases = {f"fk.{alias}": joint for alias, joint in semantic_aliases.items()}
control_aliases.update({
    "control_root_placement": ROOT_NAME,
    "control_pelvis": pelvis,
})

# ---------------------------------------------------------------------------
# 5. Canonical 19,158-vertex weights for the rig.
#    Body 0..13379 = exact FBX weights (face-index correspondence proven above).
#    Visible eyes/teeth/eyelashes -> Head. Hidden helpers -> nearest body
#    surface vertex in canonical coordinates (deterministic transfer).
# ---------------------------------------------------------------------------
canonical_weighted = {name: name for name in weighted_names}
# verify every source weight group maps to weighted schema joint
for name in weighted_names:
    assert name in joint_index and joints[joint_index[name]]["weighted"]

# Normalize source body weights; record diagnostics.
body_weights = []
for vi, entries in enumerate(source_weights):
    if not entries:
        raise RuntimeError(f"reference body vertex {vi} unweighted")
    cleaned = []
    for name, w in entries:
        if w < 0 or not math.isfinite(w):
            raise RuntimeError(f"bad source weight at vertex {vi}")
        if name not in weighted_names:
            raise RuntimeError(f"weight on non-weighted bone {name}")
        if w > 1e-8:
            cleaned.append((joint_index[name], float(w)))
    total = sum(w for _, w in cleaned)
    if total <= 0:
        raise RuntimeError(f"zero weight sum at vertex {vi}")
    cleaned = [(idx, w / total) for idx, w in cleaned]
    cleaned.sort(key=lambda x: (-x[1], x[0]))
    body_weights.append([[idx, round(w, 8)] for idx, w in cleaned])

# Build KD-tree of reference body vertices in canonical coords for helper transfer.
ref_body_canonical = [Vector((-p[0], -p[1], p[2])) for p in source_mesh_local]
kd = KDTree(len(ref_body_canonical))
for i, p in enumerate(ref_body_canonical):
    kd.insert(p, i)
kd.balance()

# Visible helper group names from Phase A/B.
visible_nonbody_groups = [
    "helper-l-eye", "helper-r-eye",
    "helper-upper-teeth", "helper-lower-teeth",
    "helper-l-eyelashes-1", "helper-l-eyelashes-2",
    "helper-r-eyelashes-1", "helper-r-eyelashes-2",
]
visible_nonbody_vertices = set()
for g in visible_nonbody_groups:
    visible_nonbody_vertices.update(group_indices(g))

head_joint_idx = joint_index[semantic_aliases["head"]]
all_weights = []
hidden_transfer_cache = {}
for vi in range(19158):
    if vi < 13380:
        entries = body_weights[vi]
    elif vi in visible_nonbody_vertices:
        entries = [[head_joint_idx, 1.0]]
    else:
        # Transfer weights from nearest reference body vertex; cache by body id.
        _co, body_idx, _dist = kd.find(Vector(canonical_human[vi]))
        if body_idx not in hidden_transfer_cache:
            hidden_transfer_cache[body_idx] = body_weights[body_idx]
        entries = hidden_transfer_cache[body_idx]
    all_weights.append(entries)

# Validate weights on all canonical vertices.
infl_hist = Counter()
max_infl = 0
min_sum = 10.0
max_sum = 0.0
weighted_used = set()
for vi, entries in enumerate(all_weights):
    assert entries, f"vertex {vi} unweighted"
    s = sum(w for _, w in entries)
    min_sum = min(min_sum, s)
    max_sum = max(max_sum, s)
    assert abs(s - 1.0) <= 1e-4, (vi, s)
    assert all(w >= 0.0 and math.isfinite(w) for _, w in entries)
    infl_hist[len(entries)] += 1
    max_infl = max(max_infl, len(entries))
    for idx, _w in entries:
        j = joints[idx]
        assert j["weighted"], f"weight on non-weighting joint {j['name']}"
        weighted_used.add(idx)
assert weighted_used == {j["index"] for j in joints if j["weighted"]}
# Root / leaf markers / sockets carry no weights.
for j in joints:
    if j["name"] == ROOT_NAME or j["leaf_marker"] or j["deform"] is False:
        assert j["index"] not in weighted_used

weights_payload = {
    "schema_version": 1,
    "rig_id": RIG_ID,
    "source_fbx_sha256": sha256_file(FBX_PATH),
    "canonical_vertex_count": 19158,
    "joint_order": [j["name"] for j in joints],
    "weighted_joint_count": len(weighted_used),
    "max_influences": max_infl,
    "influence_histogram": {str(k): int(v) for k, v in sorted(infl_hist.items())},
    "note": "Body vertices 0..13379 preserve exact FBX skin weights mapped one-to-one (same 13,378 body face vertex lists proven). Visible non-body eye/teeth/lash vertices are rigid to Head. Hidden helper vertices transfer weights from nearest reference body surface vertex for complete normalized rig diagnostics.",
    "weights": all_weights,
}
weights_path = os.path.join(OUT_DIR, f"{RIG_ID}_weights.json.gz")
with gzip.GzipFile(weights_path, "wb", mtime=0) as gf:
    gf.write(json.dumps(weights_payload, separators=(",", ":"), sort_keys=True).encode())

# ---------------------------------------------------------------------------
# 6. Write skeleton spec JSON.
# ---------------------------------------------------------------------------
spec = {
    "schema_version": 1,
    "rig_id": RIG_ID,
    "name": "LAS Humanoid v1 — owner Mixamo-rigged MPFB2 female reference",
    "units": "metres",
    "basis": {
        "coordinate_system": "canonical LAS right-handed, +X anatomical right, +Y forward, +Z up",
        "canonical_from_blender_world": "(-x, -y, z); proper 180-degree rotation about Z; armature import scale removed",
        "rest_pose": "A-pose rest/bind skeleton preserved from FBX import; not animation frame zero",
    },
    "provenance": {
        "source_fbx_path": FBX_PATH,
        "source_fbx_sha256": sha256_file(FBX_PATH),
        "source_fbx_bytes": os.path.getsize(FBX_PATH),
        "source_reference_name": "Owner Mixamo-rigged MPFB2 female mannequin with skin + Walking take (duplicate Walking (2).fbx verified identical skeleton/weights/mesh)",
        "source_mesh_vertices": len(source_mesh_local),
        "source_mesh_faces": len(source_mesh_polys),
        "source_armature_bones": len(source_bones),
        "source_armature_object_scale": round_list(arm_world_scale),
        "source_armature_object_rotation_euler_xyz": round_list(arm_world_rot),
        "source_mesh_object_scale": round_list(mesh_world_scale),
        "source_mesh_object_rotation_euler_xyz": round_list(mesh_world_rot),
        "source_scene_fps": source_scene_fps,
        "source_actions": source_actions,
        "weighted_source_bones": len(weighted_names),
        "unweighted_source_leaf_markers": len(source_bones) - len(weighted_names),
        "added_motion_root": ROOT_NAME,
        "total_joints": len(joints),
        "landmark_metadata_path": "rigs/standard/rig.mixamo.json",
        "landmark_metadata_sha256": mpfb_rig_sha,
        "vertex_group_metadata_path": "mesh_metadata/basemesh_vertex_groups.json",
        "vertex_group_metadata_sha256": vg_meta_sha,
        "joint_cubes_ranges": joint_cube_ranges,
        "topology_proof": {
            "description": "Reference FBX body mesh and canonical hm08 body group have identical 13,380 vertices / 13,378 quad face vertex-index lists in identical order (0..13379), proving one-to-one vertex identity for weight transfer.",
            "body_faces_matched": face_match,
            "body_face_count": len(body_faces),
            "canonical_face_list_sha256": sha256_text(canonical_face_blob),
            "reference_face_list_sha256": sha256_text(reference_face_blob),
        },
        "weights_file": f"{RIG_ID}_weights.json.gz",
        "weights_file_sha256": sha256_file(weights_path),
        "weights_file_bytes": os.path.getsize(weights_path),
        "weights_diagnostics": {
            "canonical_vertices": 19158,
            "body_exact_vertices": 13380,
            "visible_nonbody_to_head_vertices": len(visible_nonbody_vertices),
            "hidden_helper_nearest_body_vertices": 19158 - 13380 - len(visible_nonbody_vertices),
            "max_influences": max_infl,
            "influence_histogram": {str(k): int(v) for k, v in sorted(infl_hist.items())},
            "weight_sum_min": round(min_sum, 9),
            "weight_sum_max": round(max_sum, 9),
            "unweighted_vertices": 0,
            "weights_on_root_controls_or_leaf_markers": 0,
        },
        "notes": [
            "Original Mixamo names and parent hierarchy are preserved for all 65 source bones; one nondeforming las_motion_root was added above mixamorig:Hips with a compensating local transform so Hips rest world is unchanged.",
            "13 unweighted leaf/end bones are preserved as observation markers and are not deform joints in our schema.",
            "Source bone rest orientation/roll is preserved after canonical basis conversion; fitting applies only a minimal shortest-arc alignment from source bone direction to fitted landmark direction (no universal roll recomputation).",
            "Weighted-bone fitting uses explicit anatomical landmarks from MPFB 2.0.18 standard rig metadata (joint cube centroids or mean canonical vertex positions), which track canonical morphs; leaf markers follow their parent segment similarity transform. No whole-skeleton scaling is used.",
            "Source carry animation take is recorded for provenance only; it is not baked as bind/rest and animation integration is Phase E.",
            "No optional twist helpers or extra deform bones were added; baseline native skeleton deformation is validated first.",
        ],
    },
    "coordinate_conversion": {
        "from_fbx_imported_blender_world_to_canonical": "p_canonical = (-p.x, -p.y, p.z) metres",
        "rest_matrices": "4x4 row-major matrices with canonical world translation and orthonormal source-derived rotation; rest_local is parent-relative",
        "pose_composition": "world_i = world_parent * rest_local_i * pose_delta_i (local rotations in each bone's rest-local axes; pose quaternions stored xyzw)",
        "root_axes": "local +X = canonical +X, local +Y = canonical +Z (yaw/up along root tail), local +Z = canonical -Y",
    },
    "joints": joints,
    "semantic_aliases": semantic_aliases,
    "v2bm_aliases": semantic_aliases,
    "control_aliases": control_aliases,
    "mirror_map": mirror_map,
    "sockets": sockets,
    "twist_helpers": [],
    "notes": [
        "Reference bind pose is the FBX imported rest skeleton (A-pose); source walking keyframes are not used as rest.",
        "D3/editor FK validates local rotations before any IK/control layer is added.",
    ],
}
spec_path = os.path.join(OUT_DIR, f"{RIG_ID}.json")
with open(spec_path, "w") as f:
    json.dump(spec, f, indent=2, sort_keys=True)
    f.write("\n")

print("WROTE_SPEC", spec_path, "joints", len(joints), "sockets", len(sockets))
print("WROTE_WEIGHTS", weights_path, "sha", weights_payload["source_fbx_sha256"], "max_infl", max_infl)
print("SOURCE_FBX", FBX_PATH, sha256_file(FBX_PATH))
print("TOPOLOGY_PROOF", face_match, "/", len(body_faces))
