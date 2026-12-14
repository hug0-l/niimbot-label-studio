#!/usr/bin/env python3
"""Generate the README banner (docs/banner.png).

Run:  python make_banner.py
"""
from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

OUT = Path(__file__).resolve().parent / "banner.png"
W, H = 1600, 400

BG = (15, 17, 21)
PANEL = (23, 27, 34)
BORDER = (38, 44, 56)
TEXT = (231, 234, 240)
MUTED = (138, 147, 166)
ACCENT = (255, 197, 61)
ACCENT_INK = (26, 21, 5)

FONTS = Path(r"C:\Windows\Fonts")


def font(name: str, size: int) -> ImageFont.FreeTypeFont:
    for candidate in (name, "segoeui.ttf", "arial.ttf"):
        path = FONTS / candidate
        if path.exists():
            return ImageFont.truetype(str(path), size)
    return ImageFont.load_default()


def main() -> None:
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)

    # subtle dot grid
    for y in range(40, H, 40):
        for x in range(40, W, 40):
            d.point((x, y), fill=(30, 35, 44))

    # accent bar
    d.rectangle([0, 0, 10, H], fill=ACCENT)

    title_font = font("segoeuib.ttf", 116)
    sub_font = font("segoeui.ttf", 34)
    small_font = font("segoeui.ttf", 24)
    label_font = font("segoeuib.ttf", 26)

    d.text((70, 92), "Label Studio", font=title_font, fill=TEXT)
    d.text((74, 224), "NIIMBOT label editor, protocol toolkit and printer bridge",
           font=sub_font, fill=MUTED)
    d.text((74, 300), "macOS  ·  Windows  ·  BLE  ·  offline-first", font=small_font, fill=MUTED)

    # label card on the right
    card = [980, 80, 1520, 320]
    d.rounded_rectangle(card, radius=24, fill=PANEL, outline=BORDER, width=2)

    # fake barcode
    x = 1020
    widths = [4, 2, 6, 2, 4, 8, 2, 4, 2, 6, 4, 2, 8, 2, 4, 6, 2, 4, 8, 2, 4, 2, 6]
    for i, w in enumerate(widths):
        if i % 2 == 0:
            d.rectangle([x, 120, x + w - 1, 200], fill=TEXT)
        x += w + 3

    # fake QR
    qx, qy, cell, n = 1020, 230, 7, 7
    for r in range(n):
        for c in range(n):
            if (r * 3 + c * 5) % 4 < 2 or (r < 2 and c < 2) or (r < 2 and c > n - 3) or (r > n - 3 and c < 2):
                d.rectangle([qx + c * cell, qy + r * cell, qx + (c + 1) * cell - 1, qy + (r + 1) * cell - 1], fill=TEXT)

    # text lines next to the QR
    d.text((1090, 236), "12 mm × 300 dpi", font=label_font, fill=TEXT)
    d.text((1090, 274), "142 dots · D11 Pro", font=small_font, fill=MUTED)

    # accent tag
    d.rounded_rectangle([1260, 100, 1470, 150], radius=12, fill=ACCENT)
    d.text((1282, 110), "open source", font=label_font, fill=ACCENT_INK)

    img.save(OUT)
    print(f"wrote {OUT} ({W}x{H})")


if __name__ == "__main__":
    main()
