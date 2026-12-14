#!/usr/bin/env python3
"""Reference reimplementation of the NIIMBOT label render pipeline.

Written for the interoperability research report `label_design.md`.
It intentionally implements only the parts of the app pipeline that were
verified from evidence in the shipped v6.7.2 binaries:

  * geometry:  mm -> dots  using  dots = round(dots_per_mm * mm)  (see report)
  * document:  niimbot_template JSON (elements in mm, top-left origin)
  * elements:  text, image, line, graph, table, barcode, qrcode
  * barcode:   real 1D symbologies via `python-barcode` (codeType -> symbology
               follows BarcodeHelper::CovBarCodeType; unknown -> Code128)
  * qrcode:    real QR via `segno` (correctLevel 0..3 -> L/M/Q/H)
  * 1-bit:     luminance (Rec.601) -> threshold or error-diffusion dither
  * 16-gray:   16-level quantizer with the exact kernel/LUT recovered from
               CRender_Skia::V16GrayData (5/16, 2/16, 6/16, 3/16; LUT = 17*level)
  * packing:   MSB-first rows padded to whole bytes (printer row format)

Usage:
    python label_render.py <template.json> [--dpi 203] [--out out_prefix]
                           [--font path.ttf] [--gray] [--no-dither]
                           [--canvas-rotate] [--assets ASSETS_DIR]
    python label_render.py --list-templates [--assets ASSETS_DIR]
    python label_render.py --render-corpus analysis/out/corpus --dpi 203

Outputs: <out>.png (preview), <out>.bin (packed rows), <out>.v16.bin (4bpp,
only with --gray).

Dependencies: numpy, pillow; optional `python-barcode` (1D) and `segno` (QR).
When a symbology cannot be encoded the element falls back to Code128 (or is
skipped for QR if segno is missing).

The assets directory (xapk/base/apktool/assets) is located automatically from
this script's position; --assets or NIIMBOT_ASSETS overrides it.  Bundled fonts
are indexed from there so --font is no longer required.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
import math
import os
import re
import sys
import urllib.parse

import numpy as np
from PIL import Image, ImageDraw, ImageFont

MM_PER_INCH = 25.4

# Fonts used when the template does not name one.  ZT001.ttf (the app default)
# is downloaded from the font service and not bundled; ZT063 is the bundled ZT
# font, followed by the CJK-capable faces.
DEFAULT_FONT_ORDER = [
    "ZT001", "ZT063", "ZT825", "Harmony", "Korean", "kmf", "Thai",
    "Arabic", "emoji", "ZT842", "NotoSansKhmer-Regular",
]
MISSING_GLYPH = "\U0010FFFD"

# app codeType -> python-barcode class (BarcodeHelper::CovBarCodeType, report 5.5)
CODE_TYPE_TO_SYMBOLOGY = {
    16: "gs1_128",
    17: "code128",
    18: "code128",
    19: "code128",
    20: "code128",
    21: "upca",
    22: "upca",     # UPC-E is not provided by python-barcode -> Code128 fallback
    23: "ean13",
    24: "ean13",
    25: "code128",  # Code 93 unsupported -> fallback
    26: "code39",
    27: "codabar",
    28: "itf",
}


# ----------------------------------------------------------------------------
# 1. Geometry (verified: CRender_Skia mm2pixel = round(dpi * min(mm, 5000), 6))
# ----------------------------------------------------------------------------
def dots_per_mm(dpi: int) -> float:
    return dpi / MM_PER_INCH


def mm_to_dots(mm: float, dpi: int) -> int:
    """Exact shape of the native mm2pixel(): round(scale * min(mm, 5000))."""
    return int(round(min(float(mm), 5000.0) * dots_per_mm(dpi)))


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
# 3. Line styles (lineType/dashwidth shared by line, graph and table)
# ----------------------------------------------------------------------------
def draw_styled_line(layer: ImageDraw.ImageDraw, p0, p1, width: int,
                     line_type: int = 0, dash_mm=(), dpi: int = 203) -> None:
    """lineType is taken as 0 solid / 1 dashed / 2 dotted (NetalLineType).

    dashwidth[] is a mm pattern; defaults are used when it is empty.
    """
    if line_type <= 0 or not dash_mm:
        layer.line([p0, p1], fill=0, width=width)
        return
    dx, dy = p1[0] - p0[0], p1[1] - p0[1]
    length = math.hypot(dx, dy)
    if length <= 0:
        return
    pattern = [max(1, mm_to_dots(d, dpi)) for d in dash_mm if d and d > 0]
    if not pattern:
        pattern = [3, 3] if line_type == 1 else [1, 2]
    pos, i, on = 0.0, 0, True
    while pos < length:
        seg = pattern[i % len(pattern)]
        end = min(length, pos + seg)
        if on:
            a, b = pos / length, end / length
            layer.line([(p0[0] + dx * a, p0[1] + dy * a),
                        (p0[0] + dx * b, p0[1] + dy * b)], fill=0, width=width)
        pos = end
        i += 1
        on = not on


def draw_styled_rect(layer, box, width, line_type, dash_mm, dpi):
    x0, y0, x1, y1 = box
    draw_styled_line(layer, (x0, y0), (x1, y0), width, line_type, dash_mm, dpi)
    draw_styled_line(layer, (x1, y0), (x1, y1), width, line_type, dash_mm, dpi)
    draw_styled_line(layer, (x1, y1), (x0, y1), width, line_type, dash_mm, dpi)
    draw_styled_line(layer, (x0, y1), (x0, y0), width, line_type, dash_mm, dpi)


# ----------------------------------------------------------------------------
# 4. Fonts (bundled under xapk/base/apktool/assets, listed by fontConfig.json)
# ----------------------------------------------------------------------------
def find_assets_dir() -> str | None:
    env = os.environ.get("NIIMBOT_ASSETS")
    if env and os.path.isdir(env):
        return env
    root = os.path.dirname(os.path.abspath(__file__))
    for _ in range(8):
        cand = os.path.join(root, "xapk", "base", "apktool", "assets")
        if os.path.isdir(cand):
            return cand
        parent = os.path.dirname(root)
        if parent == root:
            break
        root = parent
    return None


def build_font_index(assets_dir: str | None) -> dict[str, str]:
    """family (lower-case stem) -> font path; shallowest copy wins."""
    index: dict[str, str] = {}
    if not assets_dir:
        return index
    for root, _dirs, files in os.walk(assets_dir):
        for fn in files:
            stem, ext = os.path.splitext(fn)
            if ext.lower() not in (".ttf", ".otf", ".ttc"):
                continue
            path = os.path.join(root, fn)
            key = stem.lower()
            if key not in index or len(path) < len(index[key]):
                index[key] = path
    return index


class FontBook:
    """Picks the first bundled font that covers the text (no --font needed)."""

    def __init__(self, assets_dir: str | None, override: str | None = None,
                 used_fonts: dict | None = None):
        self.override = override if override and os.path.exists(override) else None
        self.index = build_font_index(assets_dir)
        self.used = used_fonts or {}
        self._fonts: dict[tuple[str, int], ImageFont.FreeTypeFont] = {}
        self._sig: dict[tuple[str, int, str], bytes] = {}
        self._cov: dict[tuple[str, int, str], bool] = {}
        self._order = self._candidate_order()

    def _candidate_order(self) -> list[str]:
        names: list[str] = []

        def add(n):
            if n and n.lower() not in [x.lower() for x in names]:
                names.append(n)
        add(os.path.splitext(str(self.used.get("fontDefault", "")))[0])
        for n in DEFAULT_FONT_ORDER:
            add(n)
        for n in self.index:
            add(n)
        return names

    def _load(self, path: str, size: int) -> ImageFont.FreeTypeFont:
        key = (path, size)
        if key not in self._fonts:
            self._fonts[key] = ImageFont.truetype(path, size)
        return self._fonts[key]

    def _glyph_sig(self, font: ImageFont.FreeTypeFont, ch: str) -> bytes:
        key = (font.path, font.size, ch)
        if key not in self._sig:
            size = max(8, font.size)
            im = Image.new("L", (size * 2 + 4, size * 2 + 4), 0)
            ImageDraw.Draw(im).text((2, 2), ch, font=font, fill=255)
            self._sig[key] = im.tobytes()
        return self._sig[key]

    def _has_glyph(self, font: ImageFont.FreeTypeFont, ch: str) -> bool:
        key = (font.path, font.size, ch)
        if key not in self._cov:
            self._cov[key] = self._glyph_sig(font, ch) != self._glyph_sig(font, MISSING_GLYPH)
        return self._cov[key]

    def _coverage(self, font: ImageFont.FreeTypeFont, text: str) -> int:
        return sum(1 for ch in set(text) if not ch.isspace() and self._has_glyph(font, ch))

    def pick(self, text: str, family: str | None, size: int) -> ImageFont.FreeTypeFont:
        size = max(1, size)
        if self.override:
            return self._load(self.override, size)
        candidates: list[str] = []
        fam = (family or "").strip().lower()
        if fam in self.index:
            candidates.append(self.index[fam])
        for name in self._order:
            path = self.index.get(name.lower())
            if path and path not in candidates:
                candidates.append(path)
        wanted = len({ch for ch in text if not ch.isspace()})
        best, best_cov = None, -1
        for path in candidates:
            font = self._load(path, size)
            cov = self._coverage(font, text)
            if cov >= wanted:
                return font
            if cov > best_cov:
                best, best_cov = font, cov
        if best is not None:
            return best
        return ImageFont.load_default(size)


# ----------------------------------------------------------------------------
# 5. Element renderers (subset of niimbot_template element types)
# ----------------------------------------------------------------------------
def draw_text_block(layer: ImageDraw.ImageDraw, value: str, font, fill: int,
                    x: int, y: int, w: int, h: int, ha: int, va: int,
                    line_gap: int = 0, letter_sp: int = 0, word_sp: int = 0) -> None:
    """Multiline text with the template's alignment (0 start/1 center/2 end).

    w/h <= 0 means auto-size (the text box grows to the text).
    """
    if not value:
        return
    if letter_sp == 0 and word_sp == 0:
        bbox = layer.multiline_textbbox((0, 0), value, font=font, spacing=line_gap)
        tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
        bw, bh = (w if w > 0 else tw), (h if h > 0 else th)
        tx = x - bbox[0] + (0 if ha == 0 else ((bw - tw) / 2 if ha == 1 else bw - tw))
        ty = y - bbox[1] + (0 if va == 0 else ((bh - th) / 2 if va == 1 else bh - th))
        layer.multiline_text((tx, ty), value, font=font, fill=fill, spacing=line_gap)
        return
    lines = value.split("\n")
    ascent, descent = font.getmetrics()
    line_h = ascent + descent
    widths = [
        sum(font.getlength(ch) for ch in line)
        + letter_sp * max(0, len(line) - 1)
        + word_sp * line.count(" ")
        for line in lines
    ]
    tw = max(widths) if widths else 0
    th = line_h * len(lines) + line_gap * max(0, len(lines) - 1)
    bw, bh = (w if w > 0 else tw), (h if h > 0 else th)
    ox = x + (0 if ha == 0 else ((bw - tw) / 2 if ha == 1 else bw - tw))
    oy = y + (0 if va == 0 else ((bh - th) / 2 if va == 1 else bh - th))
    for i, line in enumerate(lines):
        lx = ox + (0 if ha == 0 else ((tw - widths[i]) / 2 if ha == 1 else tw - widths[i]))
        baseline = oy + i * (line_h + line_gap) + ascent
        for ch in line:
            layer.text((lx, baseline), ch, font=font, fill=fill, anchor="ls")
            lx += font.getlength(ch) + letter_sp
            if ch == " ":
                lx += word_sp


def _el_geom(el: dict, dpi: int) -> tuple[int, int, int, int]:
    return (mm_to_dots(el.get("x", 0), dpi), mm_to_dots(el.get("y", 0), dpi),
            mm_to_dots(el.get("width", 0), dpi), mm_to_dots(el.get("height", 0), dpi))


def draw_text(layer: ImageDraw.ImageDraw, el: dict, dpi: int, fonts: FontBook) -> None:
    x, y, w, h = _el_geom(el, dpi)
    value = str(el.get("value", ""))
    if not value:
        return
    size = max(1, mm_to_dots(el.get("fontSize") or 2.5, dpi))
    font = fonts.pick(value, el.get("fontFamily") or el.get("fontCode"), size)
    ha = int(el.get("textAlignHorizonral", 0) or 0)
    va = int(el.get("textAlignVertical", 0) or 0)
    line_gap = mm_to_dots(el.get("lineSpacing") or 0, dpi)
    letter = mm_to_dots(el.get("letterSpacing") or 0, dpi)
    word = mm_to_dots(el.get("wordSpacing") or 0, dpi)
    fill = 0
    if bool(el.get("colorReverse") or 0):
        layer.rectangle([x, y, x + max(w, 1), y + max(h, 1)], fill=0)
        fill = 255
    draw_text_block(layer, value, font, fill, x, y, w, h, ha, va, line_gap, letter, word)


def draw_graph(layer: ImageDraw.ImageDraw, el: dict, dpi: int) -> None:
    x, y, w, h = _el_geom(el, dpi)
    lw = max(1, mm_to_dots(el.get("lineWidth") or 0.2, dpi))
    gtype = int(el.get("graphType", 0) or 0)
    line_type = int(el.get("lineType", 0) or 0)
    dash = el.get("dashwidth") or []
    if gtype == 1:  # ellipse
        layer.ellipse([x, y, x + w, y + h], outline=0, width=lw)
    elif gtype == 2:  # line
        draw_styled_line(layer, (x, y), (x + w, y + h), lw, line_type, dash, dpi)
    else:  # rectangle / rounded rectangle
        r = mm_to_dots(el.get("cornerRadius") or 0, dpi)
        if r > 0:
            layer.rounded_rectangle([x, y, x + w, y + h], radius=r, outline=0, width=lw)
        else:
            draw_styled_rect(layer, (x, y, x + w, y + h), lw, line_type, dash, dpi)


def _distribute(start: int, sizes_mm, n: int, total: int, dpi: int) -> list[int]:
    """Build n+1 grid edges from mm cell sizes; missing cells share the rest."""
    sizes = [mm_to_dots(s, dpi) for s in sizes_mm if s]
    sizes = sizes[:n]
    if len(sizes) < n:
        remaining = max(0, total - sum(sizes)) if total > 0 else 0
        fill = remaining // (n - len(sizes)) if n > len(sizes) else 0
        sizes += [fill] * (n - len(sizes))
    edges = [start]
    for s in sizes:
        edges.append(edges[-1] + s)
    return edges


def draw_table(layer: ImageDraw.ImageDraw, el: dict, dpi: int, fonts: FontBook) -> None:
    x, y, w, h = _el_geom(el, dpi)
    cells = el.get("cells") or []
    combines = el.get("combineCells") or []
    rows_mm = el.get("rowHeight") or []
    cols_mm = el.get("columnWidth") or []
    max_r = max((int(c.get("rowIndex", 0) or 0) for c in cells), default=-1) + 1
    max_c = max((int(c.get("columnIndex", 0) or 0) for c in cells), default=-1) + 1
    n_rows = max(int(el.get("row") or 0), len(rows_mm), max_r)
    n_cols = max(int(el.get("column") or 0), len(cols_mm), max_c)
    if n_rows <= 0 or n_cols <= 0:
        return
    ys = _distribute(y, rows_mm, n_rows, h, dpi)
    xs = _distribute(x, cols_mm, n_cols, w, dpi)
    lw = max(1, mm_to_dots(el.get("lineWidth") or 0.2, dpi))
    line_type = int(el.get("lineType", 0) or 0)
    dash = el.get("dashwidth") or []

    combine_map: dict[str, dict] = {str(c.get("id", "")): c for c in combines}
    groups: dict[str, list[tuple[int, int]]] = {}
    for cell in cells:
        cid = str(cell.get("combineId") or "")
        if cid:
            groups.setdefault(cid, []).append(
                (int(cell.get("rowIndex", 0) or 0), int(cell.get("columnIndex", 0) or 0)))
    regions = []
    for cid, members in groups.items():
        rs = [m[0] for m in members]
        cs = [m[1] for m in members]
        data = combine_map.get(cid) or {}
        if not str(data.get("value", "")):
            data = dict(data)
            data["value"] = " ".join(
                str(c.get("value", "")) for c in cells
                if str(c.get("combineId") or "") == cid and c.get("value"))
        regions.append((min(rs), min(cs), max(rs), max(cs), data))
    for cell in cells:
        if str(cell.get("combineId") or ""):
            continue
        r = int(cell.get("rowIndex", 0) or 0)
        c = int(cell.get("columnIndex", 0) or 0)
        regions.append((r, c, r, c, cell))

    def inside_merge(r0: int, c0: int, r1: int, c1: int) -> bool:
        return any(mr0 <= r0 and r1 <= mr1 and mc0 <= c0 and c1 <= mc1
                   for (mr0, mc0, mr1, mc1, _d) in regions)

    # outer border
    draw_styled_rect(layer, (xs[0], ys[0], xs[-1], ys[-1]), lw, line_type, dash, dpi)
    # inner grid, skipping segments hidden by a merged cell
    for c in range(n_cols - 1):
        for r in range(n_rows):
            if inside_merge(r, c, r + 1, c + 1):
                continue
            draw_styled_line(layer, (xs[c + 1], ys[r]), (xs[c + 1], ys[r + 1]),
                             lw, line_type, dash, dpi)
    for r in range(n_rows - 1):
        for c in range(n_cols):
            if inside_merge(r, c, r + 1, c + 1):
                continue
            draw_styled_line(layer, (xs[c], ys[r + 1]), (xs[c + 1], ys[r + 1]),
                             lw, line_type, dash, dpi)

    # cell text
    for (r0, c0, r1, c1, data) in regions:
        if r0 >= len(ys) - 1 or c0 >= len(xs) - 1:
            continue
        rx0, ry0 = xs[c0], ys[r0]
        rx1, ry1 = xs[min(c1 + 1, len(xs) - 1)], ys[min(r1 + 1, len(ys) - 1)]
        value = str(data.get("value", ""))
        if not value:
            continue
        size = max(1, mm_to_dots(data.get("fontSize") or 2.5, dpi))
        font = fonts.pick(value, data.get("fontFamily"), size)
        ha = int(data.get("textAlignHorizonral", 0) or 0)
        va = int(data.get("textAlignVertical", 0) or 0)
        pad = max(1, lw)
        draw_text_block(layer, value, font, 0, rx0 + pad, ry0 + pad,
                        max(0, rx1 - rx0 - 2 * pad), max(0, ry1 - ry0 - 2 * pad),
                        ha, va,
                        mm_to_dots(data.get("lineSpacing") or 0, dpi),
                        mm_to_dots(data.get("letterSpacing") or 0, dpi),
                        mm_to_dots(data.get("wordSpacing") or 0, dpi))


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
    x, y, w, h = _el_geom(el, dpi)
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


# ----------------------------------------------------------------------------
# 6. Barcode / QR
# ----------------------------------------------------------------------------
def _make_barcode(name: str, value: str):
    """Return (binary module string, human readable text) or None."""
    try:
        import barcode
    except ImportError:
        return None
    try:
        if name == "code39":
            from barcode.codex import Code39
            bc = Code39(value, add_checksum=False)
        else:
            bc = barcode.get(name, value)
        built = bc.build()
    except Exception:
        return None
    binary = built[0] if isinstance(built, (list, tuple)) else built
    full = bc.get_fullcode() if hasattr(bc, "get_fullcode") else value
    return binary, str(full)


def encode_1d(code_type: int, value: str):
    """codeType -> symbology with Code128 fallback (report 5.5 table)."""
    digits = re.sub(r"\D", "", value)
    name = CODE_TYPE_TO_SYMBOLOGY.get(code_type, "code128")
    if code_type in (23, 24):
        name = "ean8" if len(digits) == 8 else "ean13"
    elif code_type == 21:
        name = "upca"
    attempts = [name] + (["code128"] if name != "code128" else [])
    for attempt in attempts:
        result = _make_barcode(attempt, value)
        if result:
            return result
    return None


def draw_barcode(layer: ImageDraw.ImageDraw, el: dict, dpi: int, fonts: FontBook) -> None:
    x, y, w, h = _el_geom(el, dpi)
    value = str(el.get("value", ""))
    if not value or w <= 0 or h <= 0:
        return
    code_type = int(el.get("codeType", 20) or 20)
    encoded = encode_1d(code_type, value)
    if not encoded:
        layer.rectangle([x, y, x + w, y + h], outline=0, width=1)
        layer.text((x + 2, y + 2), value[:32], fill=0)
        return
    binary, full = encoded
    text_h = mm_to_dots(el.get("textHeight") or 0, dpi)
    text_h = min(text_h, max(0, h - 4))
    bar_h = max(1, h - text_h)
    pos = int(el.get("textPosition", 0) or 0)
    bar_y = y + text_h if pos == 1 and text_h else y
    n = len(binary)
    module = w / n
    for i, bit in enumerate(binary):
        if bit != "1":
            continue
        x0 = int(round(x + i * module))
        x1 = int(round(x + (i + 1) * module))
        if x1 > x0:
            layer.rectangle([x0, bar_y, x1 - 1, bar_y + bar_h - 1], fill=0)
    if text_h > 4:
        size = max(1, mm_to_dots(el.get("fontSize") or 1.8, dpi))
        font = fonts.pick(full, None, size)
        text_y = y if (pos == 1) else y + bar_h
        draw_text_block(layer, full, font, 0, x, text_y, w, text_h, 1, 1)


def draw_qrcode(layer: ImageDraw.ImageDraw, el: dict, dpi: int) -> None:
    x, y, w, h = _el_geom(el, dpi)
    value = str(el.get("value", ""))
    if not value or w <= 0 or h <= 0:
        return
    try:
        import segno
    except ImportError:
        layer.rectangle([x, y, x + w, y + h], outline=0, width=1)
        layer.text((x + 2, y + 2), value[:32], fill=0)
        return
    level = {0: "l", 1: "m", 2: "q", 3: "h"}.get(int(el.get("correctLevel", 0) or 0), "l")
    try:
        qr = segno.make_qr(value, error=level)
    except Exception:
        qr = segno.make_qr(value, error="m")
    matrix = qr.matrix
    n = len(matrix)
    side = min(w, h)
    ox = x + (w - side) // 2
    oy = y + (h - side) // 2
    bounds = [int(round(i * side / n)) for i in range(n + 1)]
    for r in range(n):
        row = matrix[r]
        for c in range(n):
            if row[c] and bounds[c + 1] > bounds[c] and bounds[r + 1] > bounds[r]:
                layer.rectangle([ox + bounds[c], oy + bounds[r],
                                 ox + bounds[c + 1] - 1, oy + bounds[r + 1] - 1], fill=0)


# ----------------------------------------------------------------------------
# 7. Template -> raster
# ----------------------------------------------------------------------------
def render_template(doc: dict, dpi: int, font_path: str | None, dither: bool,
                    assets_dir: str | None = None) -> Image.Image:
    width_mm = float(doc.get("width", 40))
    height_mm = float(doc.get("height", 30))
    w = mm_to_dots(width_mm, dpi)
    h = mm_to_dots(height_mm, dpi)
    fonts = FontBook(assets_dir, font_path, doc.get("usedFonts") or {})
    base = Image.new("L", (w, h), 255)
    for el in sorted(doc.get("elements", []), key=lambda e: int(e.get("zIndex", 0) or 0)):
        t = el.get("type", "text")
        layer = Image.new("L", (w, h), 255)
        d = ImageDraw.Draw(layer)
        if t == "text":
            draw_text(d, el, dpi, fonts)
        elif t in ("graph", "line"):
            draw_graph(d, el, dpi)
        elif t == "table":
            draw_table(d, el, dpi, fonts)
        elif t == "barcode":
            draw_barcode(d, el, dpi, fonts)
        elif t == "qrcode":
            draw_qrcode(d, el, dpi)
        elif t == "image":
            draw_image(base, el, dpi, dither)
            continue
        else:
            continue
        # layer is white except where ink was drawn: use the inverse as mask
        base.paste(0, (0, 0, w, h), layer.point(lambda p: 255 - p))
    return base


def rotate_output(img: Image.Image, rotate: int) -> Image.Image:
    """Template-level `rotate` (0/90/180/270) - applied clockwise."""
    if rotate % 360 == 0:
        return img
    return img.rotate(-rotate, expand=True)


# ----------------------------------------------------------------------------
# 8. Template discovery / corpus
# ----------------------------------------------------------------------------
def iter_templates(assets_dir: str | None):
    """Yield (path, doc) for every bundled JSON that has an elements array."""
    if not assets_dir:
        return
    for root, _dirs, files in os.walk(assets_dir):
        for fn in sorted(files):
            if not fn.lower().endswith(".json"):
                continue
            path = os.path.join(root, fn)
            try:
                with open(path, encoding="utf-8") as f:
                    doc = json.load(f)
            except Exception:
                continue
            if isinstance(doc, dict) and isinstance(doc.get("elements"), list):
                yield path, doc


def template_display_name(path: str) -> str:
    stem = os.path.splitext(os.path.basename(path))[0]
    stem = urllib.parse.unquote(stem)
    return re.sub(r'[<>:"/\\|?*]', "_", stem)


def render_and_save(template_path: str, doc: dict, out: str, args) -> dict:
    base = render_template(doc, args.dpi, args.font, not args.no_dither, args.assets)
    if args.canvas_rotate:
        base = rotate_output(base, int(doc.get("rotate", 0) or 0))
    binary = binarize(np.asarray(base, dtype=np.float64), dither=not args.no_dither)
    packed = pack_rows(binary)
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    preview_path = out + ".png"
    base.save(preview_path)
    with open(out + ".bin", "wb") as f:
        f.write(packed)
    info = {
        "template": template_path,
        "raster": (base.width, base.height),
        "row_bytes": (base.width + 7) // 8,
        "packed": packed,
        "preview_sha": hashlib.sha256(open(preview_path, "rb").read()).hexdigest(),
    }
    if args.gray:
        g = luminance(base)
        levels = (error_diffuse(g, levels=16, kernel=(5, 2, 6, 3)) / 17).astype(np.uint8)
        v16 = pack_v16(levels)
        with open(out + ".v16.bin", "wb") as f:
            f.write(v16)
        Image.fromarray((levels * 17).astype(np.uint8), "L").save(out + ".v16.png")
        info["v16"] = v16
    return info


def print_info(info: dict, out: str) -> None:
    w, h = info["raster"]
    packed = info["packed"]
    print(f"template     : {info['template']}")
    print(f"raster       : {w} x {h} dots")
    print(f"row bytes    : {info['row_bytes']}   packed bytes: {len(packed)}")
    print(f"packed sha256: {hashlib.sha256(packed).hexdigest()}")
    print(f"png sha256   : {info['preview_sha']}")
    print(f"preview      : {out}.png  data: {out}.bin")
    if "v16" in info:
        v16 = info["v16"]
        print(f"v16 sha256   : {hashlib.sha256(v16).hexdigest()}  bytes: {len(v16)}  ({out}.v16.bin)")


# ----------------------------------------------------------------------------
# 9. CLI
# ----------------------------------------------------------------------------
def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("template", nargs="?", help="template JSON (omitted with --list-templates/--render-corpus)")
    ap.add_argument("--dpi", type=int, default=203)
    ap.add_argument("--out", default=None, help="output prefix (default: template basename)")
    ap.add_argument("--font", default=None, help="override font for all text")
    ap.add_argument("--gray", action="store_true", help="also emit the 16-level gray path")
    ap.add_argument("--no-dither", action="store_true")
    ap.add_argument("--canvas-rotate", action="store_true", help="apply the template 'rotate' field")
    ap.add_argument("--assets", default=None, help="assets dir (default: auto-detect xapk/base/apktool/assets)")
    ap.add_argument("--list-templates", action="store_true", help="list bundled templates with an elements array")
    ap.add_argument("--render-corpus", metavar="DIR", default=None,
                    help="render every bundled template into DIR/<name>_<dpi>.png/.bin")
    args = ap.parse_args(argv)
    args.assets = args.assets or find_assets_dir()

    if args.list_templates:
        if not args.assets:
            print("assets directory not found; pass --assets", file=sys.stderr)
            return 2
        for path, doc in iter_templates(args.assets):
            types = sorted({str(e.get("type", "?")) for e in doc["elements"]})
            print(f"{template_display_name(path):28s} {doc.get('width')}x{doc.get('height')}mm "
                  f"rot={doc.get('rotate', 0)} elements={len(doc['elements'])} [{', '.join(types)}]")
            print(f"    {path}")
        return 0

    if args.render_corpus:
        if not args.assets:
            print("assets directory not found; pass --assets", file=sys.stderr)
            return 2
        os.makedirs(args.render_corpus, exist_ok=True)
        for path, doc in sorted(iter_templates(args.assets)):
            out = os.path.join(args.render_corpus, f"{template_display_name(path)}_{args.dpi}")
            info = render_and_save(path, doc, out, args)
            w, h = info["raster"]
            packed = info["packed"]
            print(f"{os.path.basename(out):32s} {w}x{h} dots  row={info['row_bytes']}B  "
                  f"packed={len(packed)}B  bin={hashlib.sha256(packed).hexdigest()[:16]}  "
                  f"png={info['preview_sha'][:16]}")
        return 0

    if not args.template:
        ap.error("a template JSON is required (or use --list-templates / --render-corpus)")

    with open(args.template, encoding="utf-8") as f:
        doc = json.load(f)
    out = args.out or os.path.splitext(os.path.basename(args.template))[0]
    info = render_and_save(args.template, doc, out, args)
    print(f"label        : {doc.get('width')} x {doc.get('height')} mm  @ {args.dpi} dpi")
    print_info(info, out)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
