#!/usr/bin/env python3
"""Compare Character Studio /api/evaluate output with MPFB 2.0.18 oracle JSON.

Usage (single neutral A/B oracle):
  python3 art/lab/character-studio/tools/oracle_compare.py \
      --url http://127.0.0.1:8787 \
      --oracle art/lab/character-studio/out/oracle/neutral_female_evaluated.json

Usage (Phase C all-profiles oracle):
  python3 art/lab/character-studio/tools/oracle_compare.py \
      --url http://127.0.0.1:8787 \
      --oracle art/lab/character-studio/out/oracle/phase_c_profiles.json
"""
import argparse
import json
import math
import urllib.request

ap = argparse.ArgumentParser()
ap.add_argument("--url", default="http://127.0.0.1:8787")
ap.add_argument("--oracle", required=True)
ap.add_argument("--tolerance", type=float, default=0.001)
ap.add_argument("--profile", default=None, help="Only compare one named profile in a multi-profile oracle")
args = ap.parse_args()

base = args.url.rstrip("/")
catalog = json.load(urllib.request.urlopen(base + "/api/catalog"))
human = next(p["state"] for p in catalog["presets"] if p["id"] == "human_female")


def evaluate_state(state):
    req = urllib.request.Request(
        base + "/api/evaluate",
        data=json.dumps({"revision": 1, "state": state}).encode(),
        headers={"Content-Type": "application/json"},
    )
    return json.load(urllib.request.urlopen(req))


def compare_points(expected, pos):
    errors = []
    for i, (ex, ey, ez) in enumerate(expected):
        ax, ay, az = pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]
        errors.append(math.sqrt((ax - ex) ** 2 + (ay - ey) ** 2 + (az - ez) ** 2))
    return max(errors), math.sqrt(sum(e * e for e in errors) / len(errors))


def compare_stack(oracle_stack, active_targets):
    expected = {name: float(weight) for name, weight in oracle_stack}
    actual = {t["target"]: float(t["weight"]) for t in active_targets}
    keys = set(expected) | set(actual)
    diffs = [k for k in sorted(keys) if abs(expected.get(k, 0.0) - actual.get(k, 0.0)) > 1e-12]
    return diffs


oracle = json.load(open(args.oracle))
if "profiles" in oracle:
    names = [args.profile] if args.profile else list(oracle["profiles"].keys())
    worst = 0.0
    failed = False
    for name in names:
        if name not in oracle["profiles"]:
            raise SystemExit(f"profile '{name}' not in oracle")
        od = oracle["profiles"][name]
        state = json.loads(json.dumps(human))
        state["macro"] = od["macro"]
        state["name"] = name
        result = evaluate_state(state)
        max_err, rms = compare_points(od["evaluated_canonical"], result["positions"])
        stack_diffs = compare_stack(od["resolved_stack"], result["active_targets"])
        ok = max_err <= args.tolerance and not stack_diffs
        failed = failed or not ok
        worst = max(worst, max_err)
        print(
            f"profile={name} vertices={len(od['evaluated_canonical'])} "
            f"max_error_m={max_err:.9f} rms_error_m={rms:.9f} "
            f"stack_targets={len(od['resolved_stack'])} stack_total_weight="
            f"{sum(float(w) for _, w in od['resolved_stack']):.9f} stack_diffs={len(stack_diffs)} "
            f"tolerance_m={args.tolerance:.6f} eval_ms={result['evaluation_ms']:.3f} "
            f"{'PASS' if ok else 'FAIL'}"
        )
        for k in stack_diffs[:5]:
            print("  stack diff:", k)
    print(f"profiles={len(names)} worst_max_error_m={worst:.9f}")
    raise SystemExit(1 if failed else 0)

# Preserve the original single-profile oracle contract.
result = evaluate_state(human)
expected = [(-p[0], -p[1], p[2]) for p in oracle["evaluated_local"]]
max_err, rms = compare_points(expected, result["positions"])
print(
    f"vertices={len(expected)} max_error_m={max_err:.9f} rms_error_m={rms:.9f} "
    f"tolerance_m={args.tolerance:.6f} eval_ms={result['evaluation_ms']:.3f}"
)
raise SystemExit(0 if max_err <= args.tolerance else 1)
