"""Reference composite of a template: the visible layers (wireframe excluded) stacked bottom
to top with Pillow's alpha_composite, written as raw RGBA (size x size x 4) for the Rust tests.

    python -I tools/make_composite.py <skill>/scripts <template.psd> <work dir>   -> <work>/composite.rgba
"""
import os
import sys

from PIL import Image

sys.path.insert(0, sys.argv[1])
from lmu_livery import Template  # noqa: E402

t = Template(sys.argv[2], work=sys.argv[3])
out = Image.new("RGBA", (t.N, t.N), (0, 0, 0, 0))
used = []
for i, r in enumerate(t.info):
    if not r.get("file") or r["hidden"] or r["name"].strip().lower() in ("wire", "wireframe", "uvw"):
        continue
    out.alpha_composite(t.layer(i))
    used.append(i)
open(os.path.join(sys.argv[3], "composite.rgba"), "wb").write(out.tobytes())
out.convert("RGB").resize((1024, 1024), Image.LANCZOS).save(os.path.join(sys.argv[3], "composite_1024.png"))
print("layers composed:", used)
