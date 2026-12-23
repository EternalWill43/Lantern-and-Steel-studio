"""Blender 5.3 import verification for CS-06R dynamic/standard interchange GLBs."""
import argparse, json, struct, sys
from pathlib import Path
import bpy
argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument('--path', required=True)
ap.add_argument('--report', required=True)
ap.add_argument('--expect-extension', action='store_true')
ap.add_argument('--expect-animation', action='store_true')
args = ap.parse_args(argv)
path = Path(args.path).resolve()
data = path.read_bytes()
assert data[:4] == b'glTF'
jl = struct.unpack('<I', data[12:16])[0]
gj = json.loads(data[20:20 + jl])
nodes = gj.get('nodes', [])
acc = gj.get('accessors', [])
skin = gj.get('skins', [])[0]
base_names = [nodes[i]['name'] for i in skin['joints']]
gltf_tris = 0
for mesh in gj.get('meshes', []):
    for prim in mesh.get('primitives', []):
        gltf_tris += acc[prim['indices']]['count'] // 3
gltf_ext_nodes = [n['name'] for n in nodes if n.get('extras', {}).get('namespaced_extension_joint')]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(path))
arms = [o for o in bpy.context.scene.objects if o.type == 'ARMATURE']
meshes = [o for o in bpy.context.scene.objects if o.type == 'MESH' and o.name != 'Icosphere']
assert len(arms) == 1, len(arms)
arm = arms[0]
bone_names = [b.name for b in arm.data.bones]
assert len(base_names) == 66, len(base_names)
assert bone_names == base_names, (len(bone_names), len(base_names))
assert len(meshes) >= 2
tris = sum(len(o.data.polygons) for o in meshes)
assert tris == gltf_tris, (tris, gltf_tris)
obj_names = [o.name for o in bpy.context.scene.objects]
extras_scene = sorted([n for n in gltf_ext_nodes if n in obj_names])
if args.expect_extension:
    assert len(gltf_ext_nodes) == 10, gltf_ext_nodes
    assert len(extras_scene) == 10, extras_scene
else:
    assert len(gltf_ext_nodes) == 0, gltf_ext_nodes
if args.expect_animation:
    assert len(bpy.data.actions) >= 2, list(bpy.data.actions)
else:
    assert len(bpy.data.actions) == 0, list(bpy.data.actions)
report = {
    'file': path.name, 'bytes': len(data), 'status': 'pass',
    'armature_bones': len(bone_names), 'base_joint_contract': 66,
    'base_bones_equal_skin_joints': bone_names == base_names,
    'extension_nodes_in_gltf': gltf_ext_nodes,
    'extension_nodes_imported_as_objects': extras_scene,
    'extension_node_count': len(gltf_ext_nodes),
    'gltf_triangles': gltf_tris, 'blender_triangles': tris,
    'mesh_objects': len(meshes), 'materials': len(bpy.data.materials),
    'images': len(bpy.data.images),
    'actions': [a.name for a in bpy.data.actions],
    'gltf_animations': [a.get('name') for a in gj.get('animations', [])],
    'dynamic_interchange': gj.get('asset', {}).get('extras', {}).get('dynamic_interchange'),
    'unsupported_effects': gj.get('asset', {}).get('extras', {}).get('unsupported_effects'),
}
Path(args.report).write_text(json.dumps(report, indent=2) + '\n')
print('CS06R_DYNAMIC_BLENDER_PASS', path.name, tris, 'tris', len(bone_names), 'base bones',
      len(extras_scene), 'extension objects', len(bpy.data.actions), 'actions')
