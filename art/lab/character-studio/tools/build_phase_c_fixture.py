#!/usr/bin/env python3
"""Build the compact tracked Phase C parity fixture from the full MPFB oracle.

Usage:
  python3 art/lab/character-studio/tools/build_phase_c_fixture.py \
    --oracle art/lab/character-studio/out/oracle/phase_c_profiles.json \
    --metadata /path/to/mpfb/data/mesh_metadata/basemesh_vertex_groups.json \
    --output tools/character-studio/tests/fixtures/mpfb_phase_c_oracle_sample.json

The full oracle stays in ignored out/oracle storage; this samples deterministic
body/helper vertices plus every vertex of curated anatomical joint cubes.
"""
import argparse
import json

SAMPLE_BASE = [
    0, 1, 2, 10, 100, 120, 240, 360, 480, 600, 720, 840, 960, 1000, 1080,
    1200, 1320, 1440, 1560, 1680, 1800, 1920, 2040, 2160, 2280, 2400, 2520,
    2640, 2760, 2880, 3000, 3120, 3240, 3360, 3480, 3600, 3720, 3840, 3960,
    4080, 4200, 4320, 4440, 4560, 4680, 4800, 4920, 5000, 5040, 5160, 5280,
    5400, 5520, 5640, 5760, 5796, 5880, 6000, 6120, 6240, 6360, 6480, 6600,
    6720, 6840, 6960, 7080, 7200, 7320, 7440, 7560, 7680, 7800, 7920, 8040,
    8160, 8280, 8400, 8520, 8640, 8760, 8880, 9000, 9120, 9240, 9360, 9480,
    9600, 9720, 9840, 9960, 10080, 10200, 10320, 10440, 10560, 10680, 10800,
    10920, 11040, 11160, 11280, 11400, 11520, 11640, 11760, 11880, 12000,
    12015, 12120, 12240, 12360, 12480, 12600, 12720, 12840, 12960, 13080,
    13200, 13320, 13379, 13380, 13440, 13560, 13680, 13800, 13920, 14040,
    14160, 14280, 14400, 14520, 14598, 14640, 14669, 14760, 14880, 15000,
    15120, 15240, 15328, 15360, 15480, 15600, 15720, 15840, 15842, 15960,
    16080, 16200, 16320, 16440, 16560, 16680, 16800, 16920, 17040, 17160,
    17280, 17400, 17520, 17640, 17760, 17880, 18000, 18001, 18120, 18240,
    18360, 18480, 18600, 18720, 18722, 18840, 18960, 19080, 19157,
]
CURATED_JOINT_GROUPS = [
    "joint-head", "joint-neck", "joint-pelvis", "joint-spine-1",
    "joint-l-shoulder", "joint-r-shoulder", "joint-l-elbow", "joint-r-elbow",
    "joint-l-hand", "joint-r-hand", "joint-l-upper-leg", "joint-r-upper-leg",
    "joint-l-knee", "joint-r-knee", "joint-l-ankle", "joint-r-ankle",
    "joint-l-foot-1", "joint-r-foot-1", "joint-l-toe-1-1", "joint-r-toe-1-1",
    "joint-l-toe-1-3", "joint-r-toe-1-3", "joint-l-finger-1-1",
    "joint-r-finger-1-1", "joint-l-finger-3-1", "joint-r-finger-3-1",
]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--oracle", required=True)
    ap.add_argument("--metadata", required=True)
    ap.add_argument("--output", required=True)
    args = ap.parse_args()
    oracle = json.load(open(args.oracle))
    metadata = json.load(open(args.metadata))
    indices = set(SAMPLE_BASE)
    for group in CURATED_JOINT_GROUPS:
        for lo, hi in metadata[group]:
            indices.update(range(lo, hi + 1))
    indices = sorted(indices)
    out = {
        "description": "Compact sampled MPFB 2.0.18 Phase C adult macro parity fixture. Canonical LAS (-x,-y,z+0.81824684) evaluated with feet_on_ground=False; CC0 hm08 core positions generated offline from installed MPFB.",
        "canonical_basis": "metres, right-handed, +X anatomical right, +Y forward, +Z up; fixed ground offset 0.81824684 m",
        "max_expected_parity_m": 0.001,
        "sample_vertex_count": len(indices),
        "profiles": {},
    }
    for name, prof in oracle["profiles"].items():
        pts = prof["evaluated_canonical"]
        verts = {
            str(i): [round(pts[i][0], 8), round(pts[i][1], 8), round(pts[i][2], 8)]
            for i in indices
        }
        out["profiles"][name] = {
            "macro": prof["macro"],
            "resolved_stack": prof["resolved_stack"],
            "vertices": verts,
        }
    with open(args.output, "w") as f:
        json.dump(out, f, indent=1, sort_keys=True)
        f.write("\n")
    print("wrote", args.output, "profiles", len(out["profiles"]), "samples/profile", len(indices))


if __name__ == "__main__":
    main()
