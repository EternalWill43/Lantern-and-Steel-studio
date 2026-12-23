"""blender -b -t 4 --factory-startup --python-exit-code 1 -P this_file"""
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import struct
import urllib.request
import bpy
import numpy as np
from mathutils import Matrix,Quaternion,Vector
from mathutils.kdtree import KDTree

root=Path("art/preview/character-studio/cs07").resolve()
recipe=json.load(open(root/"recipes/blackguard.json"))
manual=set()
for part in recipe["parts"].values():
    manual.update(part.get("grip_manual_pose",{}).get("joint_rotations_deg",{}))
assert len(manual)==32
url=os.getenv("CHARACTER_STUDIO_URL","http://127.0.0.1:8797")+"/api/evaluate"


def expected(clip,i):
    recipe["rig"]["pose"]=clip["frames"][i]["pose"]
    req=urllib.request.Request(url,json.dumps({"state":recipe}).encode(),{"Content-Type":"application/json"})
    return json.load(urllib.request.urlopen(req))


def world(v):
    return Vector((-v[0],-v[1],v[2]))


def verify(file):
    data=file.read_bytes()
    end=20+struct.unpack_from("<I",data,12)[0]
    g=json.loads(data[20:end])
    skin=g["skins"][0]
    nodes=g["nodes"]
    binds={}
    ibm=g["accessors"][skin["inverseBindMatrices"]]
    offset=end+8+g["bufferViews"][ibm["bufferView"]].get("byteOffset",0)+ibm.get("byteOffset",0)
    inv=np.frombuffer(data,dtype="<f4",count=66*16,offset=offset).reshape(66,4,4).transpose(0,2,1)
    for i in skin["joints"]:
        node=nodes[i]
        x,y,z,w=node["rotation"]
        parent=next((k for k,n in enumerate(nodes) if i in n.get("children",[])),None)
        mat=Matrix.LocRotScale(Vector(node["translation"]),Quaternion((w,x,y,z)),Vector(node["scale"]))
        binds[i]=mat if parent is None else binds[parent]@mat
    error=max(np.abs(np.array(binds[i])@inv[j]-np.eye(4)).max() for j,i in enumerate(skin["joints"]))
    assert error<1e-5,error
    prim=[p for m in g["meshes"] for p in m["primitives"]]
    tris=[g["accessors"][p["indices"]]["count"]//3 for p in prim]
    for a in g["animations"]:
        targets={nodes[c["target"]["node"]]["name"] for c in a["channels"] if c["target"]["path"]=="rotation"}
        assert manual<=targets,manual-targets
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene=bpy.context.scene
    scene.render.fps=30
    bpy.ops.import_scene.gltf(filepath=str(file))
    arm,=[o for o in scene.objects if o.type=="ARMATURE"]
    assert len(arm.data.bones)==66 and len(bpy.data.actions)==5
    # Blender 5.3 adds an unskinned Icosphere bone display helper.
    meshes=[o for o in scene.objects if o.type=="MESH" and o.name!="Icosphere"]
    assert len(meshes)==len(g["meshes"])
    assert sum(len(o.data.polygons) for o in meshes)==sum(tris)
    max_weight_error=0.
    equipment={}
    for o in meshes:
        for v in o.data.vertices:
            weights=[g.weight for g in v.groups if g.weight>0]
            assert 1<=len(weights)<=4
            max_weight_error=max(max_weight_error,abs(sum(weights)-1))
        for item,j in [("watch_sword","mixamorig:RightHand"),("watch_shield","mixamorig:LeftForeArm")]:
            if any(item in m.name for m in o.data.materials):
                equipment[item]=o
                assert min(o.vertex_groups[j].weight(v.index) for v in o.data.vertices)>.9999
    assert max_weight_error<1e-5 and len(equipment)==2
    assert len(bpy.data.materials)==20 and len(bpy.data.images)==5
    assert all(any(n.type=="BSDF_PRINCIPLED" for n in m.node_tree.nodes) for m in bpy.data.materials)
    report=dict(bytes=len(data),sha256=hashlib.sha256(data).hexdigest(),bones=66,manual_channels=32,
        max_weight_error=max_weight_error,max_bind_error=float(error),primitives=len(prim),triangles=sum(tris),
        render_vertices=sum(g["accessors"][p["attributes"]["POSITION"]]["count"] for p in prim),
        materials={g["materials"][p["material"]]["name"]:t for p,t in zip(prim,tris)},
        textures={im.name:list(im.size) for im in bpy.data.images},actions={})
    for track in arm.animation_data.nla_tracks:
        track.mute=True
    for a in g["animations"]:
        name=a["name"]
        action=next(act for act in bpy.data.actions if name in act.name)
        arm.animation_data.action=action
        arm.animation_data.action_slot=action.slots[0]
        clip=json.load(gzip.open(root/f"motion/{name}.json.gz"))
        last=len(clip["frames"])-1
        assert abs(action.frame_range[1]-action.frame_range[0]-last)<.01
        head_err=axis_err=mesh_err=0.
        for i in sorted({0,last//2,last,19 if name=="watch_cut" else last//4}):
            scene.frame_set(round(action.frame_range[0])+i)
            bpy.context.view_layer.update()
            ev=expected(clip,i)
            for j in ev["rig"]["joints"]:
                pb=arm.pose.bones[j["name"]]
                mat=arm.matrix_world@pb.matrix
                head_err=max(head_err,math.dist(mat.translation,world(j["posed_head"])))
                for k,vec in enumerate(j["axes"]):
                    axis_err=max(axis_err,math.dist(mat.to_3x3().col[k],world(vec)))
            for item,obj in equipment.items():
                coords=next(p["positions"] for p in ev["modular_parts"] if p["id"]==item)
                tree=KDTree(len(coords)//3)
                for k,v in enumerate(np.array(coords).reshape(-1,3)):
                    tree.insert(world(v),k)
                tree.balance()
                eo=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
                mesh_err=max(mesh_err,max(tree.find(eo.matrix_world@v.co)[2] for v in eo.data.vertices))
        print(file.name,name,head_err,axis_err,mesh_err,flush=True)
        assert max(head_err,axis_err,mesh_err)<.0005
        report["actions"][name]=dict(frames=last+1,max_head_m=head_err,max_axis_difference=axis_err,max_item_m=mesh_err)
    return report


results={p.name:verify(p) for p in sorted(root.glob("blackguard*.glb"))}
assert len(results)==2
(root/"blender.json").write_text(json.dumps(dict(version=bpy.app.version_string,files=results),indent=2)+"\n")
