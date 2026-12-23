"""Blender 5.3 import validation for CS-06R canonical/reduced GLBs.

Excludes Blender's importer-generated Icosphere bone display helper from the
mesh triangle count and compares against the GLB accessor count.
"""
import argparse, json, struct, sys
from pathlib import Path
import bpy
argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument('--path', required=True)
ap.add_argument('--report', required=True)
ap.add_argument('--expect-animation', action='store_true')
args = ap.parse_args(argv)
path = Path(args.path).resolve()
data = path.read_bytes()
assert data[:4] == b'glTF'
jl = struct.unpack('<I', data[12:16])[0]
gj = json.loads(data[20:20 + jl])
acc = gj.get('accessors', [])
gltf_tris = 0
for mesh in gj.get('meshes', []):
    for prim in mesh.get('primitives', []):
        assert prim.get('mode', 4) == 4
        gltf_tris += acc[prim['indices']]['count'] // 3
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(path))
arms = [o for o in bpy.context.scene.objects if o.type == 'ARMATURE']
meshes = [o for o in bpy.context.scene.objects if o.type == 'MESH' and o.name != 'Icosphere']
assert len(arms) == 1, len(arms)
arm = arms[0]
assert len(arm.data.bones) == 66, len(arm.data.bones)
assert len(meshes) >= 2
tris = sum(len(o.data.polygons) for o in meshes)
assert tris == gltf_tris, (tris, gltf_tris)
if args.expect_animation:
    assert len(bpy.data.actions) >= 2, list(bpy.data.actions)
else:
    assert len(bpy.data.actions) == 0, list(bpy.data.actions)
report = {
    'file': path.name, 'bytes': len(data), 'status': 'pass',
    'gltf_mesh_objects': len(gj.get('meshes', [])),
    'blender_mesh_objects': len(meshes),
    'armature_bones': len(arm.data.bones),
    'gltf_triangles': gltf_tris, 'blender_triangles': tris,
    'materials': len(bpy.data.materials), 'images': len(bpy.data.images),
    'actions': [a.name for a in bpy.data.actions],
    'gltf_animations': [a.get('name') for a in gj.get('animations', [])],
    'gltf_skins': len(gj.get('skins', [])),
    'extras': gj.get('asset', {}).get('extras', {}),
}
Path(args.report).write_text(json.dumps(report, indent=2) + '\n')
print('CS06R_BLENDER_PASS', path.name, tris, 'triangles', len(arm.data.bones), 'bones', len(bpy.data.actions), 'actions')
