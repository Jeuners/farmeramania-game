#!/usr/bin/env python3
"""Erzeugt das Windows-Symbol (crates/farm-client/windows/icon.ico): grüne Kachel mit Ähre und Münze, eigene Zeichnung."""
from pathlib import Path
from PIL import Image, ImageDraw

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((32, 32, S - 32, S - 32), radius=220, fill=(46, 107, 62, 255))
d.rounded_rectangle((32, S // 2, S - 32, S - 32), radius=220, fill=(37, 90, 51, 255))
d.rectangle((32, S // 2, S - 32, S // 2 + 230), fill=(37, 90, 51, 255))
# Ähre: Stiel und sieben Körner
cx = S // 2
d.rounded_rectangle((cx - 22, 430, cx + 22, 900), radius=22, fill=(229, 170, 58, 255))
for i in range(4):
    y = 250 + i * 120
    d.ellipse((cx - 150, y, cx - 20, y + 110), fill=(244, 223, 140, 255))
    d.ellipse((cx + 20, y, cx + 150, y + 110), fill=(244, 223, 140, 255))
d.ellipse((cx - 55, 150, cx + 55, 330), fill=(244, 223, 140, 255))
# Münze unten rechts
d.ellipse((620, 620, 940, 940), fill=(229, 170, 58, 255), outline=(150, 100, 20, 255), width=18)
d.ellipse((676, 676, 884, 884), outline=(150, 100, 20, 255), width=14)
out = Path(__file__).resolve().parent.parent / "crates/farm-client/windows/icon.ico"
img.save(out, sizes=[(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (16, 16)])
print(out)
