"""Rebuild the Raccoon Racing Club test livery with the skill's own script
(`examples/bmw_raccoon.py`, run unmodified), even when its assets are not on this PC.

The script needs the sponsor logos and two fonts that were only in the sandbox where the livery
was made. This launcher fills the gaps so the livery can still be looked at:
  * a logo missing from <logos dir> is replaced by a magenta frame with its file name;
  * a missing font is replaced by a close Windows font (Arial Black for Archivo Black,
    Segoe UI Bold for Roboto).
Everything substituted is listed at the end. With the real logos and fonts, the output is the
real livery.

    python -I tools/build_test_livery.py <skill dir> <template.psd> <out dir> [logos dir]
"""
import os
import re
import runpy
import shutil
import sys

from PIL import Image, ImageDraw, ImageFont

skill, psd, out = sys.argv[1:4]
user_logos = sys.argv[4] if len(sys.argv) > 4 else None
script = os.path.join(skill, "examples", "bmw_raccoon.py")
source = open(script, encoding="utf-8").read()

# ---- logos: the files the script loads, real ones if present, labelled frames otherwise
needed = sorted(set(re.findall(r'L\("([^"]+\.png)"', source) + re.findall(r'join\(logos, "([^"]+\.png)"\)', source)))
SIZES = {  # width, height of each placeholder
    "plaque_raccoon.png": (940, 200),
    "cd87_tight_140_sharp.png": (140, 140),
    "elf_emblem.png": (300, 300),
    "legrand_icon.png": (300, 300),
}
logos = os.path.join(out, "_logos")
os.makedirs(logos, exist_ok=True)
placeholders = []
for name in needed:
    real = os.path.join(user_logos, name) if user_logos else None
    if real and os.path.isfile(real):
        shutil.copyfile(real, os.path.join(logos, name))
        continue
    w, h = SIZES.get(name, (600, 200))
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    dr.rectangle((0, 0, w - 1, h - 1), fill=(255, 0, 200, 70), outline=(255, 0, 200, 255), width=max(3, h // 30))
    label = name.rsplit(".", 1)[0].split("_")[0].upper()
    font = ImageFont.truetype("C:/Windows/Fonts/arialbd.ttf", max(12, min(h // 2, int(w / max(1, len(label)) * 1.3))))
    dr.text((w / 2, h / 2), label, font=font, fill=(255, 0, 200, 255), anchor="mm")
    im.save(os.path.join(logos, name))
    placeholders.append(name)

# ---- fonts: substitute what is not installed
substituted = {}
_truetype = ImageFont.truetype


def truetype(font=None, size=10, *args, **kwargs):
    if isinstance(font, str) and not os.path.isfile(font):
        fallback = "C:/Windows/Fonts/segoeuib.ttf"
        substituted[os.path.basename(font)] = os.path.basename(fallback)
        font = fallback
    return _truetype(font, size, *args, **kwargs)


ImageFont.truetype = truetype
sys.path.insert(0, os.path.join(skill, "scripts"))
import lmu_livery  # noqa: E402

_find_font = lmu_livery.find_font


def find_font(name_part):
    try:
        return _find_font(name_part)
    except FileNotFoundError:
        fallback = "C:/Windows/Fonts/ariblk.ttf" if "archivo" in name_part.lower() else "C:/Windows/Fonts/arialbd.ttf"
        substituted[name_part] = os.path.basename(fallback)
        return fallback


lmu_livery.find_font = find_font

# ---- run the livery script as it is
sys.argv = [script, psd, logos, out]
runpy.run_path(script, run_name="__main__")

print()
print("livery written to", out, "(customskin.tga, customskin_region.tga, preview.png)")
if placeholders:
    print("logos replaced by labelled frames:", ", ".join(placeholders))
if substituted:
    print("fonts replaced:", ", ".join(f"{k} -> {v}" for k, v in substituted.items()))
if not placeholders and not substituted:
    print("all logos and fonts were found: this is the real livery")
