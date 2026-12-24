"""Makes the pictures in the site's menu, large for the panel and small for its rows, from the full size ones. Needs Pillow.
The part, the copper and the lamp are drawn from web/site/data and the builder: give the folder they are in, or they are left alone.
Run it after changing anything it reads: python3 scripts/menu-pictures.py [folder]"""
import sys
from pathlib import Path
from PIL import Image

SITE = Path(__file__).resolve().parent.parent / "web/site"
OUT = SITE / "board/menu"
OUT.mkdir(parents=True, exist_ok=True)
LARGE, SMALL = (960, 660), (184, 136)


def crop(name, source, x, y, width, small=None):
    """x, y and width are fractions of the picture: the middle of the crop, and how much of it to keep."""
    if not source.exists():
        return
    im = Image.open(source).convert("RGB")
    for (w, h), (cx, cy, part), out, quality in ((LARGE, (x, y, width), name, 74), (SMALL, small or (x, y, width), f"s-{name}", 80)):
        cw = im.width * part
        ch = min(im.height, cw * h / w)
        cw = ch * w / h
        left = min(max(0, im.width * cx - cw / 2), im.width - cw)
        top = min(max(0, im.height * cy - ch / 2), im.height - ch)
        if name in ("board", "layers", "macro") and out.startswith("s-"):
            continue
        im.resize((w, h), Image.LANCZOS, (left, top, left + cw, top + ch)).save(OUT / f"{out}.webp", quality=quality, method=6)


views, shots, board = SITE / "board/views", SITE / "shots", SITE / "board"
crop("board", views / "studio.webp", 0.53, 0.52, 0.9)
crop("studio", shots / "tour-board.webp", 0.47, 0.41, 0.72, (0.47, 0.41, 0.33))
crop("desktop", shots / "tour-run.webp", 0.5, 0.5, 1, (0.46, 0.4, 0.34))
crop("heat", views / "thermal.webp", 0.52, 0.45, 0.8, (0.53, 0.44, 0.44))
crop("copper", views / "xray.webp", 0.53, 0.52, 0.9, (0.45, 0.42, 0.34))
crop("draw", shots / "tour-draw.webp", 0.47, 0.4, 0.66, (0.52, 0.5, 0.3))
crop("ink", views / "stipple.webp", 0.53, 0.52, 0.9, (0.76, 0.55, 0.3))
crop("layers", board / "apart/still.webp", 0.5, 0.52, 1)
crop("macro", board / "macro.webp", 0.5, 0.5, 0.9)
if len(sys.argv) > 1:
    drawn = Path(sys.argv[1])
    crop("part", drawn / "mp-part.png", 0.5, 0.5, 1, (0.5, 0.5, 0.8))
    crop("gerber", drawn / "mp-gerber.png", 0.5, 0.5, 1, (0.6, 0.42, 0.26))
    crop("lamp", drawn / "mp-lamp.png", 0.5, 0.5, 1, (0.58, 0.5, 0.62))
print(f"{sum(p.stat().st_size for p in OUT.glob('*.webp')) // 1024} KB in {OUT.relative_to(SITE.parent.parent)}")
