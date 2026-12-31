#!/usr/bin/env python3
"""Generate simple PNG icons (teal shield-ish square) + ICO wrapper, pure stdlib."""
import struct, zlib, pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "apps" / "desktop" / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)

def png(size: int, rgb=(20, 184, 166)) -> bytes:
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)  # 8-bit RGB
    raw = b""
    for y in range(size):
        raw += b"\x00"
        for x in range(size):
            # simple meerkat-ish: dark circle center on teal
            dx, dy = x - size/2, y - size/2
            if dx*dx + dy*dy < (size*0.28)**2:
                raw += bytes((11, 18, 32))
            else:
                raw += bytes(rgb)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")

sizes = {32: "32x32.png", 128: "128x128.png", 256: "128x128@2x.png"}
for size, name in sizes.items():
    (OUT / name).write_bytes(png(size))
    print("wrote", name)

# ICO embedding the 256 PNG (Vista+ PNG-in-ICO)
data = png(256)
ico = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(data), 6 + 16)
(OUT / "icon.ico").write_bytes(ico + data)
print("wrote icon.ico")
