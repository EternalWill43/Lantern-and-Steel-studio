"""Inspect hand landmarks in each item's actual local frame after manual claims."""
import json
import os
import urllib.request
import numpy as np
from cs07_recipes import out

url = os.getenv("CHARACTER_STUDIO_URL", "http://127.0.0.1:8797")+"/api/"


def post(path, data, raw=False):
    req = urllib.request.Request(url+path, json.dumps(data).encode(), {"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req) as r:
            return r.read() if raw else json.load(r)
    except urllib.error.HTTPError as e:
        raise ValueError(e.read().decode()[:1000]) from e


def evaluate(s):
    return post("evaluate", {"state": s})


if __name__ == "__main__":
    import sys
    s = json.loads((out/f"{sys.argv[1]}.json").read_text())
    x = evaluate(s)
    for r in x["equipment_reports"]:
        w = np.array(r["item_world_matrix_cols"]).reshape(4, 4)
        print(r["part_id"], r["manual_constraints"], w.round(3))
        for j in x["rig"]["joints"]:
            if r["hand"] in j["name"] and not j["leaf_marker"]:
                print(j["name"][10:], np.round((j["posed_head"]-w[3, :3])@w[:3, :3].T*1000),
                      np.round((j["posed_tail"]-w[3, :3])@w[:3, :3].T*1000))
