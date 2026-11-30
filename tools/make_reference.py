"""Produce the expected values that the Rust tests compare against.

Runs the livery skill's reference code (the source of truth) on a template PSD and writes
a compact JSON fixture plus labels.npy (piece labels, uint16) into the work directory.

    python -I tools/make_reference.py <skill>/scripts <template.psd> <work dir> <fixture.json>
"""
import hashlib
import json
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, sys.argv[1])
from lmu_livery import Template  # noqa: E402

psd, work, out = sys.argv[2], sys.argv[3], sys.argv[4]
t = Template(psd, work=work)
np.save(os.path.join(work, "labels.npy"), t.labels.astype(np.uint16))
raw = json.load(open(os.path.join(work, "info.json")))  # hidden flags before group propagation

# parent group of each layer: walk top-down, headers open a group, dividers close it
parent, stack = [None] * len(t.info), []
for i in range(len(t.info) - 1, -1, -1):
    sec = t.info[i].get("section", 0)
    if sec == 3:
        if stack:
            stack.pop()
        continue
    parent[i] = stack[-1] if stack else None
    if sec in (1, 2):
        stack.append(i)

layers = []
for i, r in enumerate(t.info):
    rgba_sha = None
    if r.get("file"):
        a = np.asarray(Image.open(os.path.join(work, r["file"])).convert("RGBA"))
        rgba_sha = hashlib.sha256(a.tobytes()).hexdigest()
    layers.append(dict(index=i, name=r["name"], bbox=r["box"], blend=r["blend"], opacity=r["opacity"],
                       hidden_flag=raw[i]["hidden"], hidden=r["hidden"], section=r.get("section", 0),
                       group=parent[i], mask=r["mask"], has_pixels=bool(r.get("file")), rgba_sha256=rgba_sha))

json.dump(dict(psd=os.path.basename(psd), size=t.N, layer_count=len(layers),
               piece_count=int(t.n_islands), axis2=int(t.axis2), axis_score=round(float(t.axis_score), 4),
               layers=layers), open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print("wrote", out, len(layers), "layers")
