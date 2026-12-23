#!/usr/bin/env python3
"""Derive a standalone CC0 long-sleeved blouse/tunic part from the installed
MPFB CC0 `female_elegantsuit01` outfit.

The source outfit has two disconnected mesh components: a long-sleeved blouse
(upper) and a skirt (lower). This script preserves the source untouched and
writes a derived text-only asset (OBJ/MHCLO/MHMAT) with the blouse vertices,
faces, UV remap, correspondence rows and a conservative top-only body coverage
mask derived from the original delete_verts list (body vertices above the
blouse hem). Texture PNGs are copied alongside locally but are ignored by Git.

Usage:
  python3 art/lab/character-studio/tools/derive_mpfb_part.py
"""
import collections
import hashlib
import json
import os
import shutil
import struct
import sys

SRC_DIR = "/home/zach/.config/blender/5.3/extensions/.user/user_default/mpfb/data/clothes/female_elegantsuit01"
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
DST_DIR = os.path.join(ROOT, "tools/character-studio/assets/parts/cc0_elegant_blouse")
BASE_OBJ = "/home/zach/.config/blender/5.3/extensions/user_default/mpfb/data/3dobjs/base.obj"
SRC_NAME = "female_elegantsuit01"
DST_NAME = "cc0_elegant_blouse"
MASK_MIN_RAW_Y = 1.2  # safety margin above blouse hem (raw MH y ~= 0.54) so body remains continuous under the hem with no mask gaps; sleeves/arms have raw y >= 2.1 and stay covered

def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def topology_sha256(obj_path):
    """Byte-for-byte port of `obj::topology_hash` in tools/character-studio/src/obj.rs."""
    nv = nu = 0
    groups = []
    group_ids = {}
    faces = []
    current = 0
    for raw_line in open(obj_path, encoding="utf-8"):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        tokens = line.split()
        kind = tokens[0]
        if kind == "v":
            nv += 1
        elif kind == "vt":
            nu += 1
        elif kind == "g":
            name = line[1:].strip()
            if name:
                if name not in group_ids:
                    group_ids[name] = len(groups)
                    groups.append(name)
                current = group_ids[name]
        elif kind == "f":
            corners = []
            for token in tokens[1:]:
                fields = token.split("/")
                def resolve(raw, count):
                    v = int(raw)
                    return v - 1 if v > 0 else count + v
                vi = resolve(fields[0], nv)
                ui = resolve(fields[1], nu)
                corners.append((vi, ui))
            faces.append((current, corners))
        elif kind in ("vn", "o", "s", "usemtl", "mtllib", "vp"):
            pass
        else:
            raise ValueError(f"unsupported base.obj statement {kind}")
    h = hashlib.sha256()
    h.update(b"hm08-character-studio-topology-v1\0")
    for n in (nv, nu, len(groups), len(faces)):
        h.update(struct.pack("<Q", n))
    for g in groups:
        h.update(struct.pack("<Q", len(g.encode())))
        h.update(g.encode())
    for gid, corners in faces:
        h.update(struct.pack("<I", gid))
        h.update(struct.pack("<I", len(corners)))
        for vi, ui in corners:
            h.update(struct.pack("<I", vi))
            h.update(struct.pack("<I", ui))
    return h.hexdigest()

def main():
    os.makedirs(DST_DIR, exist_ok=True)
    src_obj = os.path.join(SRC_DIR, SRC_NAME + ".obj")
    src_mhclo = os.path.join(SRC_DIR, SRC_NAME + ".mhclo")
    src_mhmat = os.path.join(SRC_DIR, SRC_NAME + ".mhmat")

    verts = []
    uvs = []
    faces = []
    obj_header = []
    for line in open(src_obj, encoding="utf-8"):
        if line.startswith("#"):
            obj_header.append(line.rstrip("\n"))
            continue
        if line.startswith("v "):
            verts.append(line.rstrip("\n"))
        elif line.startswith("vt "):
            uvs.append(line.rstrip("\n"))
        elif line.startswith("f "):
            face = []
            for token in line.split()[1:]:
                parts = token.split("/")
                face.append((int(parts[0]) - 1, int(parts[1]) - 1 if len(parts) > 1 and parts[1] else None))
            faces.append(face)
    n = len(verts)
    parent = list(range(n))
    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    def union(a, b):
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[rb] = ra
    for f in faces:
        for c in f[1:]:
            union(f[0][0], c[0])
    comps = collections.defaultdict(list)
    for i in range(n):
        comps[find(i)].append(i)
    # Upper component has the widest X extent (arms/sleeves) and highest max Y.
    upper_root = max(comps, key=lambda r: max(v[1] for v in
        [[float(x) for x in verts[i].split()[1:4]] for i in comps[r]]))
    upper = set(comps[upper_root])
    upper_faces = [f for f in faces if all(c[0] in upper for c in f)]
    used_v = sorted({c[0] for f in upper_faces for c in f})
    used_uv = sorted({c[1] for f in upper_faces for c in f if c[1] is not None})
    vmap = {old: i for i, old in enumerate(used_v)}
    uvmap = {old: i for i, old in enumerate(used_uv)}

    # Parse MHCLO preserving comments/metadata, vertex mapping rows and delete list.
    mhclo_lines = open(src_mhclo, encoding="utf-8").read().splitlines()
    header_comments = []
    params = {}
    vert_rows = {}
    delete_verts = set()
    mode = None
    vn = 0
    last = None
    for line in mhclo_lines:
        w = line.split()
        if not w:
            mode = None
            continue
        if w[0].startswith("#"):
            if mode is None:
                header_comments.append(line)
            continue
        if w[0] == "verts":
            mode = "v"
            continue
        if w[0] == "delete_verts":
            mode = "d"
            continue
        if mode == "v":
            try:
                int(w[0])
            except ValueError:
                mode = None
            else:
                vert_rows[vn] = line
                vn += 1
                continue
        if mode == "d":
            try:
                int(w[0])
            except ValueError:
                mode = None
            else:
                start = None
                for tok in w:
                    if tok == "-":
                        start = last
                    else:
                        val = int(tok)
                        if start is not None:
                            delete_verts.update(range(start, val + 1))
                            start = None
                        else:
                            delete_verts.add(val)
                        last = val
                continue
        if w[0] in ("x_scale", "y_scale", "z_scale", "z_depth"):
            params[w[0]] = line
        elif w[0] == "material":
            params["material"] = line

    # Base mesh raw coords for conservative top-only delete mask.
    base_y = []
    for line in open(BASE_OBJ, encoding="utf-8"):
        if line.startswith("v "):
            base_y.append(float(line.split()[2]))  # raw MH y = up
    assert len(base_y) == 19158, len(base_y)
    mask = sorted(v for v in delete_verts if v < len(base_y) and base_y[v] >= MASK_MIN_RAW_Y)

    # Compress mask into inclusive ranges.
    ranges = []
    for v in mask:
        if ranges and v == ranges[-1][1] + 1:
            ranges[-1][1] = v
        else:
            ranges.append([v, v])
    mask_tokens = []
    for a, b in ranges:
        mask_tokens.extend([str(a), " - ", str(b), " "])

    digest = hashlib.sha256()
    for old in used_v:
        digest.update(verts[old].encode())
    digest.update(str(len(upper_faces)).encode())
    uuid_hex = digest.hexdigest()[:32]
    uuid = f"{uuid_hex[0:8]}-{uuid_hex[8:12]}-{uuid_hex[12:16]}-{uuid_hex[16:20]}-{uuid_hex[20:32]}"

    obj_out = os.path.join(DST_DIR, DST_NAME + ".obj")
    with open(obj_out, "w", encoding="utf-8") as f:
        f.write("# Derived CC0 MakeHuman/MPFB mesh: upper long-sleeved component of\n")
        f.write("# female_elegantsuit01 (see README.md; source left untouched).\n")
        for line in obj_header:
            f.write(line + "\n")
        f.write("g cc0_elegant_blouse\n")
        for old in used_v:
            f.write(verts[old] + "\n")
        for old in used_uv:
            f.write(uvs[old] + "\n")
        for face in upper_faces:
            corners = []
            for vi, ti in face:
                corners.append(f"{vmap[vi] + 1}/{uvmap[ti] + 1}" if ti is not None else f"{vmap[vi] + 1}")
            f.write("f " + " ".join(corners) + "\n")

    mhclo_out = os.path.join(DST_DIR, DST_NAME + ".mhclo")
    with open(mhclo_out, "w", encoding="utf-8") as f:
        for line in header_comments:
            f.write(line + "\n")
        f.write("# Derived part: upper long-sleeved component of female_elegantsuit01\n")
        f.write("# Source asset explicitly CC0 (September 2020 MakeHuman system assets).\n")
        f.write("# license CC0\n")
        f.write(f"# description Long-sleeved tunic/blouse derived from CC0 MPFB {SRC_NAME} upper component\n")
        f.write("basemesh hm08\n")
        f.write(f"name {DST_NAME}\n")
        f.write(f"uuid {uuid}\n")
        f.write(f"obj_file {DST_NAME}.obj\n")
        for key in ("x_scale", "y_scale", "z_scale", "z_depth"):
            f.write(params[key].strip() + "\n")
        f.write(f"material {DST_NAME}.mhmat\n")
        f.write("verts 0\n")
        for old in used_v:
            f.write(vert_rows[old].rstrip() + "\n")
        f.write("\ndelete_verts\n")
        f.write("".join(mask_tokens).rstrip() + "\n")

    mhmat_src = open(src_mhmat, encoding="utf-8").read().splitlines()
    mhmat_out = os.path.join(DST_DIR, DST_NAME + ".mhmat")
    with open(mhmat_out, "w", encoding="utf-8") as f:
        for line in mhmat_src:
            if line.startswith("name "):
                f.write(f"name {DST_NAME}\n")
            else:
                f.write(line + "\n")
        f.write("# Derived part of CC0 MPFB female_elegantsuit01 (upper component)\n")

    # Copy textures locally next to derived material (ignored by Git).
    copied = []
    for tex in ("female_elegantsuit01_diffuse.png", "female_elegantsuit01_normal.png", "female_elegantsuit01_ao.png"):
        src = os.path.join(SRC_DIR, tex)
        if os.path.exists(src):
            shutil.copyfile(src, os.path.join(DST_DIR, tex))
            copied.append(tex)
    base_asset_pack = "hm08-mpfb2.0.18-" + sha256(BASE_OBJ)[:12]
    topo = topology_sha256(BASE_OBJ)
    part_manifest = {
        "schema_version": 1,
        "part_id": DST_NAME,
        "revision": 1,
        "display_name": "CC0 long-sleeved elegant blouse/tunic",
        "category": "clothing",
        "slots": ["torso", "arms"],
        "asset_pack": base_asset_pack,
        "topology_sha256": topo,
        "commercial_status": "experimental",
        "commercial_notes": "CC0 MakeHuman/MPFB baseline engineering prototype accepted for Phase F1; not approved as a production shirt.",
        "license": "CC0",
        "source": "MPFB 2.0.18 MakeHuman system assets clothes/female_elegantsuit01 (explicitly CC0, September 2020); upper long-sleeved blouse component isolated, source untouched",
        "source_asset": SRC_NAME,
        "derivation_script": "art/lab/character-studio/tools/derive_mpfb_part.py",
        "source_hashes": {
            SRC_NAME + ".obj": sha256(src_obj),
            SRC_NAME + ".mhclo": sha256(src_mhclo),
            SRC_NAME + ".mhmat": sha256(src_mhmat),
        },
        "mhclo": DST_NAME + ".mhclo",
        "material": DST_NAME + ".mhmat",
        "default_tint": "#FFFFFF",
        "notes": "Derived F1 baseline asset: real fitted long-sleeved blouse/tunic with original MHCLO correspondence, UVs and CC0 material textures. Body mask is original delete_verts restricted to the blouse coverage region with a safety margin above the hem (raw MH y >= 1.2) so body skin stays continuous under the hem (no mask holes) and legs under the omitted skirt remain visible. Texture PNGs are copied locally and ignored by Git.",
    }
    with open(os.path.join(DST_DIR, "part.json"), "w", encoding="utf-8") as f:
        json.dump(part_manifest, f, indent=2)
        f.write("\n")
    print("DERIVED", DST_NAME, "verts", len(used_v), "uvs", len(used_uv), "faces", len(upper_faces),
          "tris", sum(len(f) - 2 for f in upper_faces), "delete_verts", len(mask),
          "mask_ranges", len(ranges), "textures_copied", copied, "topology", topo, "asset_pack", base_asset_pack)
    print("SOURCE_SHA256", SRC_NAME, "obj", sha256(src_obj), "mhclo", sha256(src_mhclo), "mhmat", sha256(src_mhmat))

if __name__ == "__main__":
    main()
