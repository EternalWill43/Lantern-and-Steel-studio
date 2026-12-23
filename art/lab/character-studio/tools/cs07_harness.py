"""Ash Watch tailoring and plate patterns. Generate ordinary hm08 MHCLO assets.
Run from repo root against a Studio with the CS-07 appearance and arms installed.
Pattern dimensions in mm. Offsets are authored in bind space, never in a pose.
"""
import hashlib
import json
import urllib.request
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw
from cs07_fit import evaluate, url
from cs07_recipes import elf, part, out, save, arms
from cs07_forge import swatch

source = json.load(urllib.request.urlopen(url+"mesh"))
tris = np.array(source["render_to_canonical"])[source["indices"][:source["submeshes"][0]["count"]]].reshape(-1,3)
assert source["topology_sha256"] == "276d1527059b69b0b1271dbfba108d4fa0e487280d20c9ab9d750ef72c60b087"
body = evaluate(elf(True))
P = np.array(body["positions"]).reshape(-1, 3)[:13380]*1000
N = np.array(body["normals"]).reshape(-1, 3)[:13380]
F = np.array(evaluate(elf(False))["positions"]).reshape(-1,3)[:13380]*1000
X,Y,Z = P.T
X = abs(X)
kit = {}


def cloth():
    w = np.asarray(swatch([69, 43, 43], False)).astype(float)
    y,x = np.mgrid[:512,:512]
    lines = np.minimum((x+y)%44, (x-y)%44)
    w += (6*np.cos(x*2.1)+6*np.sin(y*2.1)-19*(lines<2)+9*(lines==3))[...,None]
    return Image.fromarray(np.clip(w,0,255).astype("uint8"))


def steel():
    im = swatch([76, 81, 90])
    d = ImageDraw.Draw(im,"RGBA")
    for y in [23, 488]:
        d.line((0,y,512,y), (194,155,101,222),width=7)
        d.line((0,y+7,512,y+7), (44,39,38,200),width=4)
        for x in range(8,512,32):
            d.polygon([(x-5,y),(x,y-6),(x+5,y),(x,y+6)],(43,39,37,245))
    return im


atlas = Image.new("RGB",(1024,1024))
for i,tile in enumerate([steel(),swatch([91,53,32],False),swatch([187,148,95]),cloth()]):
    atlas.paste(tile, (512*(i%2),512*(i//2)))
base = Path("tools/character-studio/assets/parts")


def unit(v):
    return v/np.linalg.norm(v)


def surface(name,slot,material,joint=None):
    global points, faces, mapped, mask, info
    points, faces, mapped, mask = [], [], [], set()
    info = ("watch_"+name, slot, material, joint)


def vert(p, ref=None):
    points.append(np.array(p))
    mapped.append(ref)
    return len(points)-1


def uv(tile,u,v):
    return ((tile%2+.014+.972*u)/2, 1-(tile//2+.014+.972*v)/2)


def rings(rows,tile=0):
    """Loft bevels, facings and articulated lames with an explicit UV seam."""
    prev = []
    for j,row in enumerate(rows):
        curr = [vert(p) for p in row]
        n = len(curr)
        if j:
            for i in range(n):
                k = (i+1)%n
                ids = [prev[i],prev[k],curr[k],curr[i]]
                coords = [uv(tile,(i+a)/n,(j-1+b)/(len(rows)-1)) for a,b in [(0,0),(1,0),(1,1),(0,1)]]
                faces.append((ids, coords))
        prev = curr


def tube(center, axis, profile, tile, n=12, ridge=0):
    z = unit(np.array(axis,float))
    x = unit(np.cross([0,1,0] if abs(z[1])<.95 else [0,0,1],z))
    y = np.cross(z,x)
    rows = []
    for h,w,d in profile:
        row = []
        for a in np.arange(n)*2*np.pi/n:
            r = max(np.sin(a),0)**22
            row.append(center+x*w*np.cos(a)+y*(d*np.sin(a)+ridge*r)+z*(h-r*ridge))
        rows.append(row)
    rings(rows,tile)


def band(c,axis,r,d,height,tile=2,n=12):
    h=height*.5
    tube(c,axis,[(-h,r-5,d-5),(-h,r,d),(h,r,d),(h,r-5,d-5)],tile,n)


def rivet(c,r=6):
    tube(c,[0,1,0],[(-4,r,r),(2,r,r),(5,.7,.7)],2,6)


def panel(row,tile=0,n=16):
    # Dimensions: height, half-width, front depth, back depth, central point drop.
    rows = []
    for h,r,f,b,drop in row:
        section=[]
        for a in np.arange(n)*2*np.pi/n:
            s=np.sin(a)
            x=r*np.cos(a)
            section.append([x, .5*(f-b)+.5*(f+b)*s+max(s,0)**24*10,h-drop*abs(s)**16])
        rows.append(section)
    rings(rows,tile)


def tailor(region,offset,tile,smooth):
    # Transfer the contiguous pattern pieces directly to canonical anchors.
    # Keep only interior faces in the delete set, with a complete border loop.
    selected = tris[region[tris].all(axis=1)]
    border = np.unique(tris[~region[tris].all(axis=1)])
    mask.update(set(np.unique(selected))-set(border))
    ref = {}
    fit = P + offset*N
    for _ in range(smooth):
        new = np.zeros_like(fit)
        count = np.zeros(len(fit))
        for i in range(3):
            np.add.at(new,tris[:,i],fit[tris[:,(i+1)%3]])
            np.add.at(count,tris[:,i],1)
        fit = .5*fit + .5*new/count[:,None]
    for i in np.unique(selected):
        p = fit[i]
        if tile==3:
            p = p+N[i]*(2.2*np.sin(p[2]*.096+.036*p[0]) + 1.6*np.cos(.05*p[1]+p[2]*.042))
            # Relaxing a convex thigh can pull it inside the fitting surface.
            p = p+N[i]*max(0,5.-np.dot(p-P[i],N[i]))
        ref[i] = vert(p,i)
    u = np.asarray(source["uvs"]).reshape(-1,2)[np.array(source["indices"][:len(tris)*3]).reshape(-1,3)]
    for tri,coords in zip(selected,u[region[tris].all(axis=1)]):
        faces.append(([ref[i] for i in tri], [uv(tile,a,b) for a,b in coords]))


def finish():
    name,slot,material,joint=info
    folder=base/name
    folder.mkdir(exist_ok=True)
    rough,metal = {"plate":(.46,.51),"leather":(.76,.03),"cloth":(.92,0)}[material]
    atlas.save(folder/"watch.jpg",quality=89)
    (folder/"watch.mhmat").write_text(f"name {name}\ndiffuseTexture watch.jpg\nroughness {rough}\nmetallic {metal}\nbackfaceCull False\n")
    lines = ["# license Original LAS","basemesh hm08","obj_file watch.obj","material watch.mhmat"]
    center = np.mean(points,axis=0)
    if joint:
        # One reference patch and three physical dimension measurements keep
        # all points of each plate on the same rigid bone during animation.
        near = np.argsort(np.linalg.norm(P-center,axis=1))[:120]
        ratio = [.91,.92,.92]
        if "Spine" in joint or "Hips" in joint:
            ratio = [.92,1.,.92]
        if "Foot" in joint:
            ratio = [.90,.86,.95]
        for k,axis in enumerate(["x","z","y"]):
            a,b = np.triu_indices(len(near),1)
            a,b=near[a],near[b]
            diff = abs(P[a,k]-P[b,k])
            score = abs(abs(F[a,k]-F[b,k])/np.maximum(diff,1)-ratio[k])+1/np.maximum(diff,1)
            t = score.argmin()
            lines.append(f"{axis}_scale {a[t]} {b[t]} {diff[t]/1000:.9f}")
        patch=near[:3]
        if "Spine" in joint or "Hips" in joint:
            i = np.argmin(np.linalg.norm(P-[0,140,center[2]],axis=1))
            j = np.argmin(np.linalg.norm(P-[0,-90,center[2]],axis=1))
            patch=[i,j,j]
        if "Foot" in joint:
            patch=near[np.argsort(P[near,2])[:3]]
    lines.append("verts 0")
    obj=["g pattern"]
    for p,ref in zip(points,mapped):
        if ref is not None:
            ids=[ref]*3
        elif joint:
            ids=patch
        else:
            ids=np.argsort(np.linalg.norm(P-p,axis=1))[:3]
        a,b,c=ids
        x,y,z=(p-(P[a]*.5+P[b]*.25+P[c]*.25))/1000
        lines.append(f"{a} {b} {c} .5 .25 .25 {-x:.8f} {z:.8f} {y:.8f}")
        obj.append("v %.7f %.7f %.7f"%(-p[0]/100,p[2]/100,p[1]/100))
    if mask:
        lines.extend(["", "delete_verts"])
        ids=sorted(mask)
        lines.extend(" ".join(map(str,ids[i:i+24])) for i in range(0,len(ids),24))
    tex={}
    for ids,coords in faces:
        for t in coords:
            if t not in tex:
                tex[t]=len(tex)+1
                obj.append("vt %.8f %.8f"%t)
        obj.append("f "+" ".join(f"{i+1}/{tex[t]}" for i,t in zip(ids,coords)))
    (folder/"watch.obj").write_text("\n".join(obj)+"\n")
    (folder/"watch.mhclo").write_text("\n".join(lines)+"\n")
    meta=dict(schema_version=1,part_id=name,revision=1,display_name="Watch · "+name[6:].replace("_"," "),
              category="armor" if material=="plate" else "clothing",slots=[slot],
              asset_pack=source["asset_pack"],topology_sha256=source["topology_sha256"],
              commercial_status="experimental",license="Original LAS",rigid_joint=joint,
              source="Original LAS pattern; hm08 MPFB 2.0.18 CC0 fitting surface and UV correspondence",
              derivation_script=__file__.split("lantern-and-steel/")[-1],
              source_hashes={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(folder.glob("watch.*"))},
              mhclo="watch.mhclo",material="watch.mhmat",default_tint="#FFFFFF")
    (folder/"part.json").write_text(json.dumps(meta,indent=2)+"\n")
    tint = {"watch_hose":"#939DAA","watch_gloves":"#AB9786"}.get(name,"#FFFFFF")
    kit[name] = part(tint)
    kit[name]["apply_body_mask"]=bool(mask)


# Underlayers, fitted separately. The wrist and ankle splices lie under cuffs.
surface("gambeson","torso","cloth")
tailor((Z>945)&(Z<1551)&((X<420)|(Y<176)), 9, 3, 4)
panel([(879,211,158,149,24),(897,210,160,146,24),(978,197,158,136,12),(1048,171,156,108,0)],3)
panel([(1486,118,112,93,32),(1535,89,104,67,0),(1568,82,99,58,0),(1571,76,95,53,0)],3)
finish()
surface("hose","legs","cloth")
tailor((Z<1035)&(X<242)&(Z>204),7,3,3)
finish()
surface("gloves","gloves","leather")
tailor((X>443)&(Y>111),1.7,1,0)
finish()

surface("cuirass","armor.chest","plate","mixamorig:Spine2")
panel([(1126,153,163,95,8),(1141,157,166,96,10),(1230,174,171,105,20),
       (1319,209,182,145,25),(1386,223,180,150,28),(1450,225,157,145,44),
       (1508,186,135,118,24),(1525,155,126,103,24)])
for i in range(3):
    h=1103+i*61
    w=162+i*11
    f=177+i*6
    b=109+i*11
    panel([(h,w-6,f-6,b-5,25),(h+4,w,f,b,25),(h+13,w,f,b,25),
           (h+74,w+4,f-2,b-3,27),(h+77,w-2,f-6,b-8,27)])
# Gorget and paired chevron ribs echo the shield.
panel([(1497,151,132,101,70),(1509,153,133,103,70),(1541,99,111,83,26),(1553,94,106,75,19)])
for side in [-1,1]:
    for k in range(2):
        row=[]
        for t in np.linspace(0,1,9):
            x=side*t*157
            y=30+163*np.sqrt(1-(x/200)**2)
            z=1320+52*k+83*t
            row.append([[x,y-9,z-7],[x,y+4,z-7],[x,y+7,z+2],[x,y-9,z+8]])
        rings(row,2 if k else 0)
    for x in [45,104,151]:
        rivet([side*x,33+166*np.sqrt(1-(x/200)**2),1371+x*.53])
    # Leather shoulder suspension, passing over the gorget and down the back.
    straps=[]
    for x,y,z in [(10,199,1334),(80,190,1414),(118,141,1473),(122,85,1510),
                  (122,10,1533),(123,-69,1515),(116,-128,1451),(57,-151,1380),(0,-155,1312)]:
        straps.append([[side*x+dx,y+dy,z+dz] for dx,dy,dz in
                       [(-14,-3,-3),(14,-3,-3),(14,4,4),(-14,4,4)]])
    rings(straps,1)
    rivet([side*82,193,1415],7)
finish()

surface("belt","belt","leather","mixamorig:Hips")
panel([(1016,186,163,113,0),(1022,191,169,119,0),(1078,186,171,116,0),(1084,179,166,113,0)],1,24)
for x in [-42,42]:
    band([x,185,1050],[0,0,1],7,9,72)
for z in [1018,1082]:
    band([0,185,z],[1,0,0],7,9,91)
for x in [-145,-103,-68,68,103,145]:
    rivet([x,28+151*np.sqrt(1-(x/190)**2),1050],7)
# Three overlapping, pointed tassets sit outside the gambeson.
for side in [-1,1]:
    for tier in range(3):
        rows=[]
        for h,lip in [(0,0),(7,6),(16,6),(83,0)]:
            row=[]
            for a in np.linspace(-.38,1.46,10):
                r=197+17*tier+lip
                row.append([side*r*np.cos(a),21+(r-41)*np.sin(a),
                            955-54*tier+h-37*max(0,np.cos((a-.53)*1.8))**4])
            rows.append(row+[[x*.96,y*.96,z] for x,y,z in reversed(row)])
        rings(rows,0)
    rivet([side*114,166,959])
finish()

for sign,side,arm in [(-1,"L","Left"),(1,"R","Right")]:
    surface("pauldron_"+side,"armor.shoulder."+side,"plate","mixamorig:"+arm+"Arm")
    axis=unit(np.array([-sign*.65,0,.76]))
    c=np.array([sign*235,17,1423])
    for h,r in [(-157,83),(-111,93),(-67,104)]:
        tube(c,axis,[(h,r-6,r-5),(h+5,r,r+5),(h+17,r,r+6),(h+71,r-4,r+2)],0,12,11)
    tube(c,axis,[(-35,112,121),(-31,121,126),(-18,121,126),(26,112,115),
                 (63,95,99),(99,54,57),(121,4,4)],0,16,18)
    band(c-axis*23,axis,124,129,11,2,16)
    for x in [-65,0,65]:
        rivet(c+[x,129-abs(x)*.31,-13],8)
    finish()
    surface("bracer_"+side,"wrist."+side,"plate","mixamorig:"+arm+"ForeArm")
    axis=unit(np.array([-sign*138,-196,131]))
    c=np.array([sign*526,214,1113])
    tube(c,axis,[(15,41,40),(20,45,45),(68,48,48),(179,64,63),(215,66,66),(222,58,59)],0)
    for h,r in [(31,47),(193,67)]:
        band(c+axis*h,axis,r,r,15,1)
    finish()
    surface("greave_"+side,"armor.shin."+side,"plate","mixamorig:"+arm+"Leg")
    axis=unit(np.array([-sign*48,17,452]))
    c=np.array([sign*201,11,74])
    tube(c,axis,[(31,58,64),(58,58,62),(130,60,70),(266,83,108),(318,84,107),
                 (389,78,94),(416,74,84)],0,12,12)
    for h,r in [(80,65),(340,87)]:
        band(c+axis*h,axis,r,r+20,20,1)
    tube(c+axis*446+[0,64,0], [0,1,0],[(-55,77,76),(10,84,88),(24,77,81),(49,11,19)],0,8)
    rivet(c+axis*446+[0,113,0],8)
    finish()
    surface("boot_"+side,"boot."+side,"leather","mixamorig:"+arm+"Foot")
    for tile,profile in [(1,[(-9,2,2,71),(-9,63,153,71),(8,65,155,71),(49,63,152,71),
                            (66,57,143,71),(92,54,90,28),(131,54,64,6),(179,57,64,6),(179,47,55,6)]),
                         (0,[(13,68,83,151),(23,70,84,151),(57,65,82,151),(72,48,68,151),(79,2,5,151)])]:
        rings([[[sign*201+w*np.cos(a),y+d*np.sin(a),z] for a in np.arange(12)*np.pi/6]
               for z,w,d,y in profile],tile)
    band([sign*201,8,102],[0,0,1],60,74,17,2)
    mask.update(np.where((Z<146)&(P[:,0]*sign>0))[0])
    finish()

for name in ["idle","cut","block"]:
    s=json.loads((out/f"watch_{name}.json").read_text())
    s["parts"].update(kit)
    s["name"]="Blackguard · "+name
    save("blackguard" if name=="idle" else "blackguard_"+name,s)
for male in [True,False]:
    s=arms(elf(male))
    s["parts"].update({k:v.copy() for k,v in kit.items()})
    s["name"]="Watch · "+("male" if male else "female")+" neutral"
    save("fitting_male" if male else "fitting_female",s)
    for item in s["parts"].values():
        item["apply_body_mask"]=False
    s["name"]+=" · masks off"
    save("fitting_male_raw" if male else "fitting_female_raw",s)
