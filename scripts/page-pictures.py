"""Makes the smaller pictures that phones load on the landing page, from the full size ones. Needs Pillow.
Run it after changing anything in web/site/board: python3 scripts/page-pictures.py"""
from pathlib import Path
from PIL import Image

BOARD = Path(__file__).resolve().parent.parent / "web/site/board"
SMALL = BOARD / "small"
(SMALL / "apart").mkdir(parents=True, exist_ok=True)


def shrink(name, size, quality=74, **more):
    im = Image.open(BOARD / name).convert("RGB")
    out = SMALL / Path(name).with_suffix(".webp")
    im.resize(size, Image.BOX if more.get("lossless") else Image.LANCZOS).save(out, quality=quality, method=6, **more)


for name in ("hero", "back", "side", "front", "lamps-a", "lamps-b"):
    shrink(f"{name}.webp", (1280, 720))
shrink("flow.webp", (960, 540), lossless=True)  # a map, not a picture: its colours are distances, so nothing may be rounded
shrink("macro.webp", (1280, 720), 70)
for i in range(0, 48, 2):
    shrink(f"apart/{i:02d}.webp", (720, 540), 62)
shrink("apart/still.webp", (720, 540), 74)
print(f"{sum(p.stat().st_size for p in SMALL.rglob('*.webp')) // 1024} KB in {SMALL.relative_to(BOARD.parent.parent)}")
