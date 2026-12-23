#!/usr/bin/env python3
"""Author the local custom elf-ear-point target on exact hm08 topology.

Uses the existing CC0 MPFB `ear-shape-pointed` target as the smooth base patch,
strengthens the upward/back tip displacement and adds a small outward flare so
the dark-elf silhouette reads clearly from front and side views. Output stays
as sparse plain `.target` files with explicit topology/source hashes; the MPFB
asset store is only read.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
from pathlib import Path

SCALE = 1.65
OUTWARD_FRACTION = 0.22


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def parse_target(path: Path):
    rows = []
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt") as f:
        for line in f:
            s = line.strip()
            if not s or s.startswith("#") or s.startswith('"'):
                continue
            parts = s.split()
            idx = int(parts[0])
            f1, f2, f3 = map(float, parts[1:4])
            # canonical delta = (-f1*.1, f3*.1, f2*.1)
            rows.append((idx, -f1 * 0.1, f3 * 0.1, f2 * 0.1))
    return rows


def fmt_canonical(idx: int, dx: float, dy: float, dz: float) -> str:
    # inverse of canonical delta conversion: f1=-dx*10, f2=dz*10, f3=dy*10
    f1, f2, f3 = -dx * 10.0, dz * 10.0, dy * 10.0
    return f"{idx} {f1:.5f} {f2:.5f} {f3:.5f}"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--mpfb-data", required=True)
    ap.add_argument("--output-dir", required=True)
    ap.add_argument("--topology-sha256", required=True)
    args = ap.parse_args()
    data = Path(args.mpfb_data)
    out = Path(args.output_dir)
    out.mkdir(parents=True, exist_ok=True)
    base = data / "3dobjs/base.obj"
    ears = data / "targets/ears"
    existing = {
        "left": ears / "l-ear-shape-pointed.target.gz",
        "right": ears / "r-ear-shape-pointed.target.gz",
    }
    metadata = {
        "schema_version": 1,
        "topology_sha256": args.topology_sha256,
        "source_base_obj_sha256": sha256_file(base),
        "source_existing_targets": {},
        "targets": [],
    }
    outputs = {}
    for side in ("left", "right"):
        rows = parse_target(existing[side])
        metadata["source_existing_targets"][side] = {
            "path": str(existing[side].relative_to(data)),
            "sha256": sha256_file(existing[side]),
        }
        out_rows = []
        outward = -1.0 if side == "left" else 1.0  # LAS left is -X
        for idx, dx, dy, dz in rows:
            sdx = dx * SCALE
            sdy = dy * SCALE
            sdz = dz * SCALE
            if sdz > 0.0:
                sdx += outward * OUTWARD_FRACTION * sdz
            out_rows.append((idx, sdx, sdy, sdz))
        out_rows.sort()
        filename = f"elf_ear_point.{'L' if side == 'left' else 'R'}.target"
        path = out / filename
        with path.open("w") as f:
            f.write("# Character Studio custom target on hm08 exact topology\n")
            f.write(f"# topology_sha256 {args.topology_sha256}\n")
            f.write(f"# derived from MPFB CC0 ears/{existing[side].name}, scale={SCALE}, outward={OUTWARD_FRACTION}\n")
            for idx, dx, dy, dz in out_rows:
                f.write(fmt_canonical(idx, dx, dy, dz) + "\n")
        outputs[side] = path
        max_mag = max((dx * dx + dy * dy + dz * dz) ** 0.5 for _, dx, dy, dz in out_rows)
        metadata["targets"].append({
            "side": side,
            "file": filename,
            "sha256": sha256_file(path),
            "vertices": len(out_rows),
            "max_displacement_m": round(max_mag, 6),
        })
    manifest = {
        "schema_version": 1,
        "id": "custom/elf-ear-point",
        "label": "Elf ear point (custom)",
        "section": "custom",
        "section_label": "Custom targets",
        "category": "elf-ear-point",
        "description": "Symmetric custom pointed-ear target authored on exact hm08 topology; stronger upward/back tip extension and slight outward flare.",
        "authoring": {
            "script": "art/lab/character-studio/tools/author_custom_targets.py",
            "base_asset": "hm08 base.obj",
            "source_base_obj_sha256": metadata["source_base_obj_sha256"],
            "existing_cc0_target_used_as_patch": metadata["source_existing_targets"],
            "scale": SCALE,
            "outward_fraction": OUTWARD_FRACTION,
        },
        "controls": [
            {
                "id": "custom/elf-ear-point:left",
                "section": "custom",
                "section_label": "Custom targets",
                "category": "elf-ear-point",
                "label": "Elf ear point (custom) (L)",
                "side": "left",
                "min": 0.0,
                "max": 1.0,
                "default": 0.0,
                "positive_file": "elf_ear_point.L.target",
                "negative_file": None,
            },
            {
                "id": "custom/elf-ear-point:right",
                "section": "custom",
                "section_label": "Custom targets",
                "category": "elf-ear-point",
                "label": "Elf ear point (custom) (R)",
                "side": "right",
                "min": 0.0,
                "max": 1.0,
                "default": 0.0,
                "positive_file": "elf_ear_point.R.target",
                "negative_file": None,
            },
        ],
        "topology_sha256": args.topology_sha256,
        "targets": metadata["targets"],
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print("wrote", out, [(t["side"], t["vertices"], t["max_displacement_m"]) for t in metadata["targets"]])


if __name__ == "__main__":
    main()
