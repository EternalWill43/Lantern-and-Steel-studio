"""Collect measured review evidence after the browser and Blender checks."""
from pathlib import Path
import hashlib
import json
import math
import urllib.request
from PIL import Image,ImageDraw,ImageFont
from cs07_fit import post,out,url

root=out.parent
raw=Path("art/lab/character-studio/out/cs07")


def sheet(name,columns,frames):
    result=Image.new("RGB",(columns*520,math.ceil(len(frames)/columns)*554),"#1c222b")
    d=ImageDraw.Draw(result)
    font=ImageFont.truetype("DejaVuSans.ttf",18)
    for i,frame in enumerate(frames):
        x,y=i%columns*520,i//columns*554
        result.paste(Image.open(raw/(frame+".png")),(x,y))
        d.text((x+14,y+525),frame.replace("_"," ").replace("-"," / "),font=font,fill="#ebdfc7")
    result.save(root/(name+".jpg"),quality=94,subsampling=0)


sheet("turnaround",4,[f"{model}-{view}" for model in ["blackguard","qem"]
    for view in ["front","three","profile","rear"]])
sheet("fit",4,[f"fitting_{sex}{mask}-{view}" for view in ["front","rear"]
    for sex in ["male","female"] for mask in ["","_raw"]])
sheet("hands",4,[f"blackguard-watch_{item}-{i}" for item in ["sword","shield"] for i in range(4)]+
      [f"arms-watch_shield-{i}" for i in range(4)])
sheet("finish",3,["blackguard-three","blackguard-dark","blackguard-clay",
     "blackguard-collar","blackguard-belt","qem-clay","qem-collar","qem-belt","blackguard-rear"])
sheet("action",4,[f"motion-{clip}-{i}" for clip,frames in [
    ("idle",[0,20]),("march",[4,16]),("advance",[4,16]),("block",[0,11,24,39,48]),
    ("cut",[0,10,15,19,26])] for i in frames])
Image.open(raw/"combat.png").convert("RGB").save(root/"combat.jpg",quality=91)
state=json.load(open(out/"blackguard.json"))
stats=post("phase-f/reduction",dict(state=state,target=7500,algorithm="qem"))
assert abs(stats["reduced_triangles_excl_weapons"]-7500)<=2
(root/"geometry.json").write_text(json.dumps({k:v for k,v in stats.items()
    if k not in ("topology","generation_ms","glb_static_bytes","glb_animated_bytes") and len(str(v))<12000},indent=2)+"\n")
assets=Path("tools/character-studio/assets")
images={}
for name in ["deep_skin.jpg","deep_eyes.png","ash.png","forge.jpg","parts/watch_belt/watch.jpg"]:
    path=assets/name
    w,h=Image.open(path).size
    images[name]=dict(width=w,height=h,bytes=path.stat().st_size,rgba8_base_bytes=w*h*4)
files=[assets/n for n in images]+list((assets/"parts").glob("watch_*/*"))
files+=[Path("art/lab/character-studio/tools")/p.name for p in Path(__file__).parent.glob("cs07_*.*")]
files+=list(Path("tools/character-studio/src/attachments").glob("*.rs"))
files+=[Path("tools/character-studio/web/pigment.js"),Path("tools/character-studio/examples/cs07_export.rs"),
        Path("docs/character-studio-cs07-experimental.md")]
files+=list(root.rglob("*"))
assert all(not p.is_absolute() for p in files)
catalog=json.load(urllib.request.urlopen(url+"parts"))["parts"]
manifest=dict(source="Script-generated original LAS experiment. hm08 MPFB 2.0.18 CC0 fitted surface, canonical UVs and existing LAS v1 rig; no third-party textures or animations.",
    status="Experimental modular equipment and animation proof only. Procedural primitive-based armor is not accepted production artwork. Existing bind-rig rights and distribution gates still apply.",
    pack=state["asset_pack"],topology=state["topology_sha256"],images=images,
    slots={p["part_id"]:p["slots"] for p in catalog if p["part_id"] in state["parts"]},
    sha256={str(p):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(set(files))
            if p.is_file() and p.name!="manifest.json"})
(root/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
