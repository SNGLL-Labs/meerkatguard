#!/usr/bin/env python3
"""Generate Tauri app icons from the MeerkatGuard logo (assets/logo.png).

Requires Pillow: pip install pillow
Outputs: 32x32, 128x128, 128x128@2x, 512x512 PNGs + icon.ico + icon.icns
in apps/desktop/src-tauri/icons/.
"""
import pathlib, sys

try:
    from PIL import Image
except ImportError:
    sys.exit("Pillow not installed: pip install pillow")

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "logo.png"
OUT = ROOT / "apps" / "desktop" / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)

img = Image.open(SRC)
print(f"source: {SRC} size={img.size} mode={img.mode}")
# Center-crop to square (source is square; keep this safe anyway).
w, h = img.size
side = min(w, h)
img = img.crop(((w - side) // 2, (h - side) // 2, (w - side) // 2 + side, (h - side) // 2 + side))
img = img.convert("RGBA")

for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png"), (512, "512x512.png")]:
    img.resize((size, size), Image.LANCZOS).save(OUT / name)
    print("wrote", name)

img.resize((256, 256), Image.LANCZOS).save(
    OUT / "icon.ico", format="ICO",
    sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)
print("wrote icon.ico")

img.resize((512, 512), Image.LANCZOS).save(
    OUT / "icon.icns", format="ICNS",
    sizes=[(16, 16), (32, 32), (64, 64), (128, 128), (256, 256), (512, 512)],
)
print("wrote icon.icns")
