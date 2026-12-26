"""Prints small copies of some pictures of a run as GitHub notes. A step can have ten notes of 4096
letters each, so one call makes one sheet of at most ten pieces. Usage: notes.py NAME..."""
import base64
import io
import os
import sys

from PIL import Image

tiles = []
for name in sys.argv[1:]:
    try:
        i = Image.open(f"shots/{name}.png").convert("RGB")
        tiles.append(i.resize((260, i.height * 260 // i.width)))
    except OSError:
        print(name, "is missing")
if tiles:
    sheet = Image.new("RGB", (sum(t.width + 10 for t in tiles), max(t.height for t in tiles)))
    for k, t in enumerate(tiles):
        sheet.paste(t, (270 * k, 0))
    for quality in (60, 45, 30, 20, 10, 4):
        out = io.BytesIO()
        sheet.save(out, "WEBP", quality=quality)
        text = base64.b64encode(out.getvalue()).decode()
        if len(text) <= 40000:
            break
    for k in range(0, len(text), 4000):
        print(f"::notice title=picture {sys.argv[1]} {k // 4000}::{text[k:k + 4000]}")
