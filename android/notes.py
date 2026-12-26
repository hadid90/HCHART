"""Prints small copies of the pictures of a run as GitHub notes, up to four side by side in each."""
import base64
import glob
import io
import sys

from PIL import Image

files = sorted(f for f in glob.glob(sys.argv[1] + "/*.png") if "sideways" not in f)
step = max(4, -(-len(files) // 10))
for at in range(0, len(files), step):
    part = files[at : at + step]
    tiles = []
    for f in part:
        try:
            i = Image.open(f).convert("RGB")
            tiles.append(i.resize((300, i.height * 300 // i.width)))
        except OSError:
            continue
    if not tiles:
        continue
    sheet = Image.new("RGB", (310 * len(tiles), max(t.height for t in tiles)))
    for k, t in enumerate(tiles):
        sheet.paste(t, (310 * k, 0))
    for quality in (45, 30, 18, 8):
        out = io.BytesIO()
        sheet.save(out, "WEBP", quality=quality)
        text = base64.b64encode(out.getvalue()).decode()
        if len(text) < 60000:
            break
    names = " ".join(f.split("/")[-1][:-4] for f in part)
    print(f"::notice title=picture {names}::{text}")
