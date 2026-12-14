#!/usr/bin/env python3
"""Reference reimplementation of the NIIMBOT label render pipeline.

Written for the interoperability research report `label_design.md`.
It intentionally implements only the parts of the app pipeline that were
verified from evidence in the shipped v6.7.2 binaries:

  * geometry:  mm -> dots  using  dots = round(dots_per_mm * mm)  (see report)
  * document:  niimbot_template JSON (elements in mm, top-left origin)
  * elements:  text, image, line, graph, table (barcode/QR are placeholders;
               the app uses the embedded Zint engine, see report)
  * 1-bit:     luminance (Rec.601) -> threshold or error-diffusion dither
  * 16-gray:   16-level quantizer with the exact kernel/LUT recovered from
               CRender_Skia::V16GrayData (5/16, 2/16, 6/16, 3/16; LUT = 17*level)
  * packing:   MSB-first rows padded to whole bytes (printer row format)

Usage:
    python label_render.py <template.json> [--dpi 203] [--out out_prefix]
                           [--font path.ttf] [--gray] [--no-dither]

Outputs: <out>.png (preview), <out>.bin (packed rows), <out>.v16.bin (4bpp).
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

MM_PER_INCH = 25.4


# ----------------------------------------------------------------------------
# 1. Geometry (verified: CRender_Skia mm2pixel = round(dpi * min(mm, 5000), 6))
# ----------------------------------------------------------------------------
def dots_per_mm(dpi: int) -> float:
    return dpi / MM_PER_INCH


def mm_to_dots(mm: float, dpi: int) -> int:
    """Exact shape of the native mm2pixel(): round(scale * min(mm, 5000))."""
    return int(round(min(mm, 5000.0) * dots_per_mm(dpi)))


def dots_to_mm(dots: int, dpi: int) -> float:
    return dots / dots_per_mm(dpi)


# ----------------------------------------------------------------------------
# 2. Raster helpers
# ----------------------------------------------------------------------------
def luminance(img: Image.Image) -> np.ndarray:
    """Rec.601 luminance, matching the native weights 29/150/77 over 256."""
    a = np.asarray(img.convert("RGBA"), dtype=np.float64)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    return (29.0 * b + 150.0 * g + 77.0 * r) / 256.0


def error_diffuse(gray: np.ndarray, levels: int = 2, kernel=(5, 2, 6, 3)) -> np.ndarray:
    """Serpentine-free error diffusion.

    levels=2   -> binary 0/255 output (threshold at mid step)
    levels=16  -> the app's V16 path: step = 256/16, output LUT = level*17
    kernel     -> (right, bottom-left, bottom, bottom-right), denominator 16
                  (5,2,6,3) is the exact kernel found in V16GrayData.
    """
    h, w = gray.shape
    buf = gray.astype(np.float64).copy()
    out = np.zeros((h, w), dtype=np.uint8)
    step = 256.0 / levels
    lut = (np.arange(levels) * 255.0 / (levels - 1)).astype(np.uint8) if levels > 1 else np.array([0, 255], np.uint8)
    if levels == 16:
        lut = (np.arange(16) * 17).astype(np.uint8)  # verified LUT at 0xd58a0
    k_r, k_bl, k_b, k_br = kernel
    for y in range(h):
        for x in range(w):
            old = buf[y, x]
            lvl = int(round(old / step))
            lvl = max(0, min(levels - 1, lvl))
            new = int(lut[lvl])
            out[y, x] = new
            err = old - new
            if x + 1 < w:
                buf[y, x + 1] += err * k_r / 16.0
            if y + 1 < h:
                if x > 0:
                    buf[y + 1, x - 1] += err * k_bl / 16.0
                buf[y + 1, x] += err * k_b / 16.0
                if x + 1 < w:
                    buf[y + 1, x + 1] += err * k_br / 16.0
    return out


def binarize(gray: np.ndarray, threshold: int = 128, dither: bool = True) -> np.ndarray:
    if dither:
        return error_diffuse(gray, levels=2, kernel=(7, 3, 5, 1))  # Floyd-Steinberg
    return np.where(gray >= threshold, 255, 0).astype(np.uint8)


def pack_rows(bits: np.ndarray, threshold: int = 128) -> bytes:
    """MSB-first, each row padded to ceil(width/8) bytes. Ink (dark) = 1."""
    h, w = bits.shape
    row_bytes = (w + 7) // 8
    out = bytearray(row_bytes * h)
    ink = bits < threshold
    for y in range(h):
        base = y * row_bytes
        row = ink[y]
        for x in range(w):
            if row[x]:
                out[base + (x >> 3)] |= 0x80 >> (x & 7)
    return bytes(out)


def pack_v16(levels: np.ndarray) -> bytes:
    """4 bits per pixel, high nibble first; rows padded to whole bytes."""
    h, w = levels.shape
    row_bytes = (w + 1) // 2
    out = bytearray(row_bytes * h)
    for y in range(h):
        for x in range(w):
            v = int(levels[y, x]) & 0xF
            i = y * row_bytes + (x >> 1)
            if x & 1:
                out[i] |= v
            else:
                out[i] |= v << 4
    return bytes(out)


# ----------------------------------------------------------------------------
# 3. Element renderers (subset of niimbot_template element types)
# ----------------------------------------------------------------------------
def load_font(path: str | None, px: int) -> ImageFont.FreeTypeFont:
    if path and os.path.exists(path):
        return ImageFont.truetype(path, px)
    return ImageFont.load_default()


def draw_text(layer: ImageDraw.ImageDraw, el: dict, dpi: int, font_path: str | None) -> None:
    x = mm_to_dots(el.get("x", 0), dpi)
    y = mm_to_dots(el.get("y", 0), dpi)
    w = mm_to_dots(el.get("width", 0), dpi)
    h = mm_to_dots(el.get("height", 0), dpi)
    size = max(1, mm_to_dots(el.get("fontSize", 2.5), dpi))
    font = load_font(font_path, size)
    value = str(el.get("value", ""))
    # textAlignHorizonral: 0 left, 1 center, 2 right (observed in templates)
    ha = int(el.get("textAlignHorizonral", 0))
    va = int(el.get("textAlignVertical", 0))
    bbox = layer.textbbox((0, 0), value, font=font)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    tx = x if ha == 0 else (x + (w - tw) / 2 if ha == 1 else x + w - tw)
    ty = y if va == 0 else (y + (h - th) / 2 if va == 1 else y + h - th)
    reverse = bool(el.get("colorReverse") or [])
    if reverse:
        layer.rectangle([x, y, x + w, y + h], fill=0)
        layer.text((tx, ty), value, font=font, fill=255)
    else:
        layer.text((tx, ty), value, font=font, fill=0)


def draw_graph(layer: ImageDraw.ImageDraw, el: dict, dpi: int) -> None:
    x = mm_to_dots(el.get("x", 0), dpi)
    y = mm_to_dots(el.get("y", 0), dpi)
    w = mm_to_dots(el.get("width", 0), dpi)
    h = mm_to_dots(el.get("height", 0), dpi)
    lw = max(1, mm_to_dots(el.get("lineWidth", 0.2), dpi))
    gtype = int(el.get("graphType", 0))
    if gtype == 1:  # ellipse
        layer.ellipse([x, y, x + w, y + h], outline=0, width=lw)
    elif gtype == 2:  # line
        layer.line([x, y, x + w, y + h], fill=0, width=lw)
    else:  # rectangle / rounded rectangle
        r = mm_to_dots(el.get("cornerRadius", 0), dpi)
        if r > 0:
            layer.rounded_rectangle([x, y, x + w, y + h], radius=r, outline=0, width=lw)
        else:
            layer.rectangle([x, y, x + w, y + h], outline=0, width=lw)


def draw_table(layer: ImageDraw.ImageDraw, el: dict, dpi: int, font_path: str | None) -> None:
    x = mm_to_dots(el.get("x", 0), dpi)
    y = mm_to_dots(el.get("y", 0), dpi)
    rows = el.get("rowHeight") or []
    cols = el.get("columnWidth") or []
    lw = max(1, mm_to_dots(el.get("lineWidth", 0.2), dpi))
    # rowHeight/columnWidth are cell sizes in mm; a final cell may be implicit
    ys = [y]
    for r in rows:
        ys.append(ys[-1] + mm_to_dots(r, dpi))
    xs = [x]
    for c in cols:
        xs.append(xs[-1] + mm_to_dots(c, dpi))
    for yy in ys:
        layer.line([xs[0], yy, xs[-1], yy], fill=0, width=lw)
    for xx in xs:
        layer.line([xx, ys[0], xx, ys[-1]], fill=0, width=lw)
    cells = el.get("cells") or []
    for cell in cells:
        r, c = int(cell.get("rowIndex", 0)), int(cell.get("columnIndex", 0))
        if r + 1 < len(ys) and c + 1 < len(xs):
            size = max(1, mm_to_dots(cell.get("fontSize", 2.5), dpi))
            f = load_font(font_path, size)
            layer.text((xs[c] + 2, ys[r] + 2), str(cell.get("value", "")), font=f, fill=0)


def decode_image_element(el: dict) -> Image.Image | None:
    data = el.get("imageData") or ""
    if not data:
        return None
    if data.startswith("data:"):
        data = data.split(",", 1)[1]
    try:
        raw = base64.b64decode(data)
        return Image.open(io.BytesIO(raw)).convert("RGBA")
    except Exception:
        return None


def draw_image(base: Image.Image, el: dict, dpi: int, dither: bool) -> None:
    img = decode_image_element(el)
    x = mm_to_dots(el.get("x", 0), dpi)
    y = mm_to_dots(el.get("y", 0), dpi)
    w = mm_to_dots(el.get("width", 0), dpi)
    h = mm_to_dots(el.get("height", 0), dpi)
    if img is None or w <= 0 or h <= 0:
        return
    img = img.resize((w, h), Image.LANCZOS)
    g = luminance(img)
    g = np.where(np.asarray(img)[..., 3] > 0, g, 255.0)  # transparent -> white
    if dither:
        b = error_diffuse(g, levels=2, kernel=(7, 3, 5, 1))
    else:
        b = np.where(g >= 128, 255, 0).astype(np.uint8)
    ink = Image.fromarray(255 - b, mode="L").convert("1")
    base.paste(0, (x, y, x + w, y + h), ink)


def draw_barcode_placeholder(layer: ImageDraw.ImageDraw, el: dict, dpi: int) -> None:
    """The app renders barcodes with the embedded Zint engine (see report)."""
    x = mm_to_dots(el.get("x", 0), dpi)
    y = mm_to_dots(el.get("y", 0), dpi)
    w = mm_to_dots(el.get("width", 0), dpi)
    h = mm_to_dots(el.get("height", 0), dpi)
    layer.rectangle([x, y, x + w, y + h], outline=0, width=2)
    layer.text((x + 2, y + 2), str(el.get("value", ""))[:24], fill=0)


# ----------------------------------------------------------------------------
# 4. Template -> raster
# ----------------------------------------------------------------------------
def render_template(doc: dict, dpi: int, font_path: str | None, dither: bool) -> tuple[Image.Image, Image.Image]:
    width_mm = float(doc.get("width", 40))
    height_mm = float(doc.get("height", 30))
    w = mm_to_dots(width_mm, dpi)
    h = mm_to_dots(height_mm, dpi)
    base = Image.new("L", (w, h), 255)
    for el in sorted(doc.get("elements", []), key=lambda e: int(e.get("zIndex", 0))):
        t = el.get("type", "text")
        layer = Image.new("L", (w, h), 255)
        d = ImageDraw.Draw(layer)
        if t == "text":
            draw_text(d, el, dpi, font_path)
        elif t in ("graph", "line"):
            draw_graph(d, el, dpi)
        elif t == "table":
            draw_table(d, el, dpi, font_path)
        elif t in ("barcode", "qrcode"):
            draw_barcode_placeholder(d, el, dpi)
        elif t == "image":
            draw_image(base, el, dpi, dither)
            continue
        else:
            continue
        # layer is white except where ink was drawn: use the inverse as mask
        base.paste(0, (0, 0, w, h), layer.point(lambda p: 255 - p))
    preview = base.copy()
    return base, preview


def rotate_output(img: Image.Image, rotate: int) -> Image.Image:
    """Template-level `rotate` (0/90/180/270) - applied clockwise."""
    if rotate % 360 == 0:
        return img
    return img.rotate(-rotate, expand=True)


# ----------------------------------------------------------------------------
# 5. CLI
# ----------------------------------------------------------------------------
def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("template")
    ap.add_argument("--dpi", type=int, default=203)
    ap.add_argument("--out", default=None)
    ap.add_argument("--font", default=None)
    ap.add_argument("--gray", action="store_true", help="also emit the 16-level gray path")
    ap.add_argument("--no-dither", action="store_true")
    ap.add_argument("--canvas-rotate", action="store_true", help="apply the template 'rotate' field")
    args = ap.parse_args(argv)

    doc = json.load(open(args.template, encoding="utf-8"))
    base, preview = render_template(doc, args.dpi, args.font, not args.no_dither)
    if args.canvas_rotate:
        base = rotate_output(base, int(doc.get("rotate", 0)))
        preview = base.copy()

    out = args.out or os.path.splitext(os.path.basename(args.template))[0]
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)

    binary = binarize(np.asarray(base, dtype=np.float64), dither=not args.no_dither)
    packed = pack_rows(binary)
    preview.save(out + ".png")
    with open(out + ".bin", "wb") as f:
        f.write(packed)

    print(f"template     : {args.template}")
    print(f"label        : {doc.get('width')} x {doc.get('height')} mm  @ {args.dpi} dpi")
    print(f"raster       : {base.width} x {base.height} dots")
    print(f"row bytes    : {(base.width + 7) // 8}   packed bytes: {len(packed)}")
    print(f"packed sha256: {hashlib.sha256(packed).hexdigest()}")
    print(f"preview      : {out}.png  data: {out}.bin")

    if args.gray:
        g = luminance(base)
        levels = (error_diffuse(g, levels=16, kernel=(5, 2, 6, 3)) / 17).astype(np.uint8)
        v16 = pack_v16(levels)
        with open(out + ".v16.bin", "wb") as f:
            f.write(v16)
        print(f"v16 sha256   : {hashlib.sha256(v16).hexdigest()}  bytes: {len(v16)}  ({out}.v16.bin)")
        Image.fromarray((levels * 17).astype(np.uint8), "L").save(out + ".v16.png")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
