#!/usr/bin/env python3
"""Extract the owner's Mixamo Walking action into a tracked Character Studio
animation asset (rest-space mapped local pose deltas + root/in-place variants).

Run offline in Blender:
  blender --background --python art/lab/character-studio/tools/extract_mixamo_animation.py -- \
    --fbx "/home/zach/Downloads/Walking (1).fbx" \
    --rig-spec tools/character-studio/assets/rig/las_mixamo_female_v1.json \
    --output tools/character-studio/assets/animations/mixamo_walking_v1.json.gz
"""
import argparse
import gzip
import hashlib
import json
import math
import os
import sys

import bpy
from mathutils import Matrix, Vector

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--fbx", default="/home/zach/Downloads/Walking (1).fbx")
ap.add_argument(
    "--rig-spec",
    default="tools/character-studio/assets/rig/las_mixamo_female_v1.json",
)
ap.add_argument(
    "--output",
    default="tools/character-studio/assets/animations/mixamo_walking_v1.json.gz",
)
args = ap.parse_args(argv)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def rlist(v, n=8):
    return [round(float(x), n) for x in v]


def qnorm_xyzw(q, prev=None):
    # q is mathutils Quaternion (w,x,y,z).
    x, y, z, w = float(q.x), float(q.y), float(q.z), float(q.w)
    n = math.sqrt(x * x + y * y + z * z + w * w)
    if n <= 0 or not math.isfinite(n):
        raise RuntimeError("degenerate animation quaternion")
    x, y, z, w = x / n, y / n, z / n, w / n
    if prev is not None and (x * prev[0] + y * prev[1] + z * prev[2] + w * prev[3]) < 0:
        x, y, z, w = -x, -y, -z, -w
    return [round(x, 8), round(y, 8), round(z, 8), round(w, 8)]


rig_spec = json.load(open(args.rig_spec))
rig_joints = {j["name"]: j for j in rig_spec["joints"]}
root_joint = next(j for j in rig_spec["joints"] if j["parent"] is None)
assert root_joint["name"] == "las_motion_root"
rig_id = rig_spec["rig_id"]


def rest_rot_from_rows(rows):
    # rows 4x4 -> 3x3 Matrix columns in canonical LAS
    return Matrix(
        (
            (rows[0][0], rows[0][1], rows[0][2]),
            (rows[1][0], rows[1][1], rows[1][2]),
            (rows[2][0], rows[2][1], rows[2][2]),
        )
    ).normalized()


R_root = rest_rot_from_rows(root_joint["rest_world"])
R_hips = rest_rot_from_rows(rig_joints["mixamorig:Hips"]["rest_world"])

FBX_PATH = os.path.abspath(args.fbx)
OUT_PATH = os.path.abspath(args.output)
os.makedirs(os.path.dirname(OUT_PATH), exist_ok=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=FBX_PATH)
arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
scene = bpy.context.scene
action = arm.animation_data.action
assert action is not None, "no action on armature"
fps = int(scene.render.fps)
fps_base = float(scene.render.fps_base)
frame_start = int(round(action.frame_range[0]))
frame_end = int(round(action.frame_range[1]))
assert (frame_start, frame_end) == (1, 30), (frame_start, frame_end)
assert fps == 30, fps
timestamps = [round((f - frame_start) / (fps * fps_base), 9) for f in range(frame_start, frame_end + 1)]
duration = timestamps[-1]
bones = list(arm.data.bones)
bone_by_name = {b.name: b for b in bones}
pb_by_name = {pb.name: pb for pb in arm.pose.bones}
source_names = [b.name for b in bones]
leaf_markers = sorted(j["name"] for j in rig_spec["joints"] if j.get("leaf_marker"))
weighted_names = sorted(j["name"] for j in rig_spec["joints"] if j.get("weighted"))
assert set(source_names) == set(weighted_names) | set(leaf_markers)
assert len(source_names) == 65 and len(weighted_names) == 52 and len(leaf_markers) == 13


def rest_world_canonical(name):
    """Canonical rest world from FBX, matching rig spec rows."""
    b = bone_by_name[name]
    m = arm.matrix_world @ b.matrix_local
    loc, rot, _scale = m.decompose()
    # C = diag(-1,-1,1) left-multiply rotation and translation; metres already
    C = Matrix(((-1, 0, 0), (0, -1, 0), (0, 0, 1)))
    R = C @ rot.to_matrix() @ C.inverted() @ C  # = C @ R_b? verify below
    # Explicit canonical rotation C * R_b (not conjugation)
    R = C @ rot.to_matrix()
    # Matrix is 3x3; C is 3x3
    t = C @ loc
    return R, t


# Verify rest world canonical against rig schema for root/hips.
for name in ["las_motion_root", "mixamorig:Hips", "mixamorig:LeftArm", "mixamorig:Head"]:
    if name not in bone_by_name:
        continue
    R_fbx, t_fbx = rest_world_canonical(name)
    Rw = Matrix(rest_rot_from_rows(rig_joints[name]["rest_world"]))
    tw = Vector((rig_joints[name]["rest_world"][0][3], rig_joints[name]["rest_world"][1][3], rig_joints[name]["rest_world"][2][3]))
    rot_err = max(abs(R_fbx[r][c] - Rw[r][c]) for r in range(3) for c in range(3))
    trans_err = (t_fbx - tw).length
    assert rot_err < 1e-4 and trans_err < 1e-4, (name, rot_err, trans_err)


def delta_local(name):
    """Blender parent-relative delta pose matrix inv(rest_local) * pose_local."""
    b = bone_by_name[name]
    p = pb_by_name[name]
    if b.parent:
        rl = b.parent.matrix_local.inverted() @ b.matrix_local
        pl = p.parent.matrix.inverted() @ p.matrix
    else:
        rl = b.matrix_local
        pl = p.matrix
    return rl.inverted() @ pl


def canonical_world_hips(frame):
    scene.frame_set(frame)
    p = pb_by_name["mixamorig:Hips"]
    m = arm.matrix_world @ p.matrix
    loc, rot, _scale = m.decompose()
    C = Matrix(((-1, 0, 0), (0, -1, 0), (0, 0, 1)))
    R = C @ rot.to_matrix()
    t = C @ loc
    M = R.to_4x4()
    M[0][3], M[1][3], M[2][3] = t.x, t.y, t.z
    return M


hip_rest_R, hip_rest_t = rest_world_canonical("mixamorig:Hips")
M_hip_rest = hip_rest_R.to_4x4()
M_hip_rest[0][3], M_hip_rest[1][3], M_hip_rest[2][3] = hip_rest_t.x, hip_rest_t.y, hip_rest_t.z

# Frames
frames = []
prev_quats = {}
raw_hips_world = []
root_motion_translations = []
max_other_translation_m = 0.0
max_scale_dev = 0.0
animated_bones = set()
for f in range(frame_start, frame_end + 1):
    scene.frame_set(f)
    pose = {}
    for name in source_names:
        d = delta_local(name)
        loc, rot, scale = d.decompose()
        max_scale_dev = max(max_scale_dev, max(abs(s - 1.0) for s in scale))
        if name not in animated_bones:
            # detect actual animation channel presence via nonzero delta in any frame later
            pass
        if name in leaf_markers:
            continue
        q = qnorm_xyzw(rot, prev_quats.get(name))
        prev_quats[name] = q
        loc_m = Vector((loc.x * 0.01, loc.y * 0.01, loc.z * 0.01))
        if name == "mixamorig:Hips":
            # Split source Hips horizontal world translation onto motion root;
            # keep rotation and vertical/residual translation on Hips local delta.
            world_disp = R_hips @ loc_m
            d_horiz = Vector((world_disp.x, world_disp.y, 0.0))
            root_local = R_root.transposed() @ d_horiz
            hips_resid = loc_m - (R_hips.transposed() @ d_horiz)
            root_motion_translations.append(rlist(root_local, 8))
            entry = {
                "rotation": q,
                "translation": rlist(hips_resid, 8),
            }
        else:
            if loc_m.length > 1e-5:
                max_other_translation_m = max(max_other_translation_m, loc_m.length)
            # Contract: non-pelvis joints are rotation-only (fixed lengths).
            entry = {"rotation": q}
        pose[name] = entry
    # Convert exact pose world at this frame to verify reconstruction later.
    world = canonical_world_hips(f)
    raw_hips_world.append(rlist(world.translation, 8))
    frames.append({
        "time": timestamps[f - frame_start],
        "root_translation": root_motion_translations[-1],
        "pose": pose,
    })
    # mark animated bones via pose channel deltas (non-identity rotation or Hips trans)
    for name in source_names:
        if name in leaf_markers:
            continue
        d = delta_local(name)
        loc, rot, _scale = d.decompose()
        if (
            name == "mixamorig:Hips"
            or abs(rot.w) < 1.0 - 1e-7
            or loc.length > 1e-4
        ):
            animated_bones.add(name)

assert max_scale_dev < 1e-4, max_scale_dev
assert max_other_translation_m < 1e-4, max_other_translation_m

# Mathematical verification of root-motion decomposition against source Hips world.
max_recon_pos_err = 0.0
max_recon_rot_err = 0.0
for i, frame in enumerate(frames):
    h = frame["pose"]["mixamorig:Hips"]
    q = h["rotation"]
    # mathutils quaternion (w,x,y,z)
    Rq = Matrix.Identity(3)
    from mathutils import Quaternion
    Rq = Quaternion((q[3], q[0], q[1], q[2])).to_matrix()
    # Hips world = T(root_world) * M_hip_rest * T(h_resid) * R_hips_rot
    root_world_t = R_root @ Vector(frame["root_translation"])
    hips_rot = R_hips @ Rq
    hips_t = root_world_t + hip_rest_t + (R_hips @ Vector(h["translation"]))
    src = Vector(raw_hips_world[i])
    max_recon_pos_err = max(max_recon_pos_err, (hips_t - src).length)
    src_m = canonical_world_hips(frame_start + i)
    src_R = src_m.to_3x3()
    max_recon_rot_err = max(
        max_recon_rot_err,
        max(abs(hips_rot[r][c] - src_R[r][c]) for r in range(3) for c in range(3)),
    )
assert max_recon_pos_err < 1e-4, max_recon_pos_err
assert max_recon_rot_err < 1e-4, max_recon_rot_err

# Loop continuity of local body pose (excluding root translation).
first = frames[0]["pose"]
last = frames[-1]["pose"]
loop_q = 0.0
loop_t = 0.0
for name in first:
    q0 = first[name]["rotation"]
    q1 = last[name]["rotation"]
    dq = min(
        max(abs(q0[i] - q1[i]) for i in range(4)),
        max(abs(q0[i] + q1[i]) for i in range(4)),
    )
    loop_q = max(loop_q, dq)
    t0 = first[name].get("translation", [0, 0, 0])
    t1 = last[name].get("translation", [0, 0, 0])
    loop_t = max(loop_t, max(abs(t0[k] - t1[k]) for k in range(3)))

root_first = Vector(root_motion_translations[0])
root_last = Vector(root_motion_translations[-1])
root_delta_local = root_last - root_first
root_delta_world = R_root @ root_delta_local
stride = root_delta_world.length
horiz = math.hypot(root_delta_world.x, root_delta_world.y)
avg_speed = stride / duration if duration > 0 else 0.0

# Vertical bob / in-place Hips residual range.
inplace_disp = []
for frame in frames:
    h = frame["pose"]["mixamorig:Hips"]
    Rq = Matrix.Identity(3)
    from mathutils import Quaternion
    Rq = Quaternion((h["rotation"][3], h["rotation"][0], h["rotation"][1], h["rotation"][2])).to_matrix()
    t_world = R_hips @ Vector(h["translation"])
    inplace_disp.append(t_world)
inplace_z = [p.z for p in inplace_disp]
inplace_xy = [math.hypot(p.x, p.y) for p in inplace_disp]
assert max(inplace_xy) < 1e-4, max(inplace_xy)

payload = {
    "schema_version": 1,
    "animation_id": "mixamo_walking",
    "version": 1,
    "name": "Mixamo Walking",
    "rig_id": rig_id,
    "source": {
        "fbx_path": FBX_PATH,
        "fbx_sha256": sha256_file(FBX_PATH),
        "fbx_bytes": os.path.getsize(FBX_PATH),
        "action_name": action.name,
        "frame_start": frame_start,
        "frame_end": frame_end,
        "fps": fps,
        "fps_base": fps_base,
        "keyframes_per_channel": 30,
        "sample_count": len(frames),
        "duration_s": round(duration, 9),
        "timestamps_s": timestamps,
        "sampling": "Exact integer source keyframes 1..30 sampled at 30 fps; local pose deltas relative to source A-pose rest; translation armature cm -> metres; all source scale channels validated 1 within 1e-4; 52 weighted bones animated, 13 leaf markers and added motion root identity where not driven.",
        "source_bone_count": len(source_names),
        "animated_bone_count": len(animated_bones),
        "static_leaf_markers": leaf_markers,
        "source_rest_pose": "FBX-imported A-pose rest skeleton (not animation frame zero)",
        "max_source_scale_deviation": round(max_scale_dev, 9),
        "max_non_hips_translation_m": round(max_other_translation_m, 9),
        "reconstruction_against_source_hips_max_position_error_m": round(max_recon_pos_err, 9),
        "reconstruction_against_source_hips_max_rotation_matrix_error": round(max_recon_rot_err, 9),
        "raw_hips_world_trajectory_canonical": raw_hips_world,
        "root_stride_vector_world_canonical": rlist(root_delta_world, 8),
        "root_stride_horizontal_m": round(horiz, 8),
        "root_average_speed_m_s": round(avg_speed, 8),
        "in_place_vertical_bob_range_m": [round(min(inplace_z), 8), round(max(inplace_z), 8)],
        "in_place_vertical_bob_amplitude_m": round(max(inplace_z) - min(inplace_z), 8),
        "in_place_max_horizontal_pelvis_displacement_m": round(max(inplace_xy), 9),
        "loop_body_pose_max_quaternion_component_diff": round(loop_q, 9),
        "loop_body_pose_max_translation_diff_m": round(loop_t, 9),
    },
    "rest_space_mapping": {
        "mode": "local_pose_delta_relative_to_source_rest",
        "description": "Source Mixamo bone names match target rig names for all 65 source bones. Per-frame local pose delta matrices are computed as inv(source_rest_local) * source_pose_local. Target evaluation applies the same delta in the preserved target rest-local axes: pose_world = parent_pose_world * fitted_rest_local * pose_delta. Rotations are unit quaternions archived xyzw. Non-pelvis joints are rotation-only. Source Hips horizontal world translation is decomposed onto the target nondeforming las_motion_root in root rest-local axes; target Hips keeps source Hips rotation plus vertical/residual rest-local translation, preserving source world pose exactly.",
        "source_to_target_bone_mapping": "exact name match for 65 source bones; las_motion_root is added motion root driven by decomposed source Hips horizontal root translation in root-motion variant and identity in in-place variant",
        "rotation_order": "xyzw",
        "units": "metres",
        "axes": "canonical LAS right-handed +X anatomical right, +Y forward, +Z up (same as rig schema)",
        "hips_decomposition": "world_disp = R_hips_rest * source_hips_local_translation; horizontal_world = (world_disp.x, world_disp.y, 0); root_translation_local = R_motion_root^T * horizontal_world; hips_residual_local = source_hips_local_translation - R_hips_rest^T * horizontal_world",
        "loop_duration_s": round(duration, 9),
    },
    "variants": [
        {
            "id": "root_motion",
            "label": "Walking — root motion",
            "description": "Preserves original Mixamo horizontal travel on las_motion_root (frame.root_translation); all rotations and vertical pelvis bob preserved. Looping resets root translation to the cycle origin.",
            "root_translation_policy": "frame_root_translation",
        },
        {
            "id": "in_place",
            "label": "Walking — in place",
            "description": "las_motion_root stays at origin; horizontal root motion removed; all bone rotations and vertical pelvis bob preserved. Loop wraps seamlessly in body pose.",
            "root_translation_policy": "zero",
        },
    ],
    "loop": {
        "loopable": True,
        "duration_s": round(duration, 9),
        "note": "Frames 1 and 30 have matching local body pose within the recorded tiny float tolerance; root_motion frame 30 differs by the full forward stride so root-motion loops restart at cycle origin while in-place wraps at origin; interpolation uses shortest-path quaternion slerp and latest sample at t=duration.",
    },
    "metrics": {
        "root_stride_horizontal_m": round(horiz, 8),
        "root_average_speed_m_s": round(avg_speed, 8),
        "in_place_vertical_bob_amplitude_m": round(max(inplace_z) - min(inplace_z), 8),
        "loop_body_pose_max_quaternion_component_diff": round(loop_q, 9),
        "max_non_hips_translation_m": round(max_other_translation_m, 9),
        "max_scale_deviation": round(max_scale_dev, 9),
    },
    "frames": frames,
}
# Keep output deterministic; gzip with mtime=0.
with gzip.GzipFile(OUT_PATH, "wb", mtime=0) as gf:
    gf.write(json.dumps(payload, separators=(",", ":"), sort_keys=True).encode())
print("WROTE_ANIMATION", OUT_PATH, "frames", len(frames), "bytes", os.path.getsize(OUT_PATH))
print("ANIMATION_SOURCE", FBX_PATH, payload["source"]["fbx_sha256"])
print("ANIMATION_METRICS", json.dumps(payload["metrics"], sort_keys=True))
