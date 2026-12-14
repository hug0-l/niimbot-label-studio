#!/usr/bin/env python3
"""Batch label generator / printer for NIIMBOT (QR, barcode, Data Matrix).

Two modes:
  * data mode: Excel column, text list or inline values -> one label per value,
    rendered from a small layout JSON (millimetres).
  * image mode: a directory of PNG/JPG files -> printed in name order.

Dry run (default) writes <name>.png and <name>.bin (packed 1-bit rows) per label.
--print sends them over BLE, one label per job, reusing the lab session.

Examples:
  python batch_print.py --excel demo.xlsx --column A --dry-run
  python batch_print.py --values "A001,A002" --dry-run --outdir out
  python batch_print.py --images imgs --dry-run
  python batch_print.py --excel demo.xlsx --column A --print --address <BLE-ADDR>

Layout JSON (all values in mm):
  {"width_mm": 12, "height_mm": 10,
   "fields": [
     {"kind": "text", "x": 0.4, "y": 0.2, "w": 11.2, "h": 2.6,
      "font_size_mm": 2.0, "align": "center"},
     {"kind": "qr", "x": 1.2, "y": 3.2, "w": 9.6, "h": 6.4},
     {"kind": "barcode", "sym": "code128", "x": 0, "y": 4, "w": 30, "h": 8},
     {"kind": "datamatrix", "x": 1, "y": 1, "w": 8, "h": 8}]}
"""
from __future__ import annotations

import argparse
import asyncio
import json
import re
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

DEFAULT_LAYOUT = {
    "width_mm": 12,
    "height_mm": 10,
    "fields": [
        {"kind": "text", "x": 0.4, "y": 0.2, "w": 11.2, "h": 2.6,
         "font_size_mm": 2.0, "align": "center"},
        {"kind": "qr", "x": 1.2, "y": 3.2, "w": 9.6, "h": 6.4},
    ],
}


# ---------------------------------------------------------------------------
# rendering
# ---------------------------------------------------------------------------

def mm_to_px(v: float, dpi: int) -> int:
    return int(round(v * dpi / 25.4))


def _box(f: dict, dpi: int) -> tuple[int, int, int, int]:
    return (mm_to_px(f["x"], dpi), mm_to_px(f["y"], dpi),
            mm_to_px(f["w"], dpi), mm_to_px(f["h"], dpi))


def _font(size_px: int, font_path: str | None = None) -> ImageFont.FreeTypeFont:
    candidates = [font_path] if font_path else []
    candidates += [r"C:\Windows\Fonts\arial.ttf", r"C:\Windows\Fonts\segoeui.ttf",
                   "/System/Library/Fonts/Helvetica.ttc"]
    for c in candidates:
        if c and Path(c).exists():
            return ImageFont.truetype(c, size_px)
    return ImageFont.load_default()


def _draw_matrix(d: ImageDraw.ImageDraw, matrix, box) -> None:
    x, y, w, h = box
    m = len(matrix)
    if not m:
        return
    cell = max(1, min(w // m, h // m))
    ox, oy = x + (w - cell * m) // 2, y + (h - cell * m) // 2
    for r, row in enumerate(matrix):
        for c, v in enumerate(row):
            if v:
                d.rectangle([ox + c * cell, oy + r * cell,
                             ox + (c + 1) * cell - 1, oy + (r + 1) * cell - 1], fill=0)


def _barcode(value: str, sym: str, box, dpi: int) -> tuple[Image.Image, tuple[int, int]]:
    from barcode import get_barcode_class
    from barcode.writer import ImageWriter
    x, y, w, h = box
    try:
        bc = get_barcode_class(sym)(value, writer=ImageWriter())
    except Exception:
        from barcode import Code128
        bc = Code128(value, writer=ImageWriter())
    img = bc.render({"module_width": 0.25,
                     "module_height": max(2.0, h * 25.4 / dpi * 0.6),
                     "quiet_zone": 1.0, "font_size": 0, "text_distance": 0.5,
                     "write_text": False, "dpi": dpi}).convert("L")
    scale = min(w / img.width, h / img.height)
    nw, nh = max(1, int(img.width * scale)), max(1, int(img.height * scale))
    return img.resize((nw, nh), Image.NEAREST), (x + (w - nw) // 2, y + (h - nh) // 2)


def render_label(value: str, layout: dict, dpi: int,
                 font_path: str | None = None) -> Image.Image:
    img = Image.new("L", (mm_to_px(layout["width_mm"], dpi),
                          mm_to_px(layout["height_mm"], dpi)), 255)
    d = ImageDraw.Draw(img)
    for f in layout["fields"]:
        kind, box = f.get("kind", "text"), _box(f, dpi)
        if kind == "text":
            text = f.get("text", "{value}").replace("{value}", value)
            size = max(6, mm_to_px(f.get("font_size_mm", 2.0), dpi))
            anchor = {"left": "la", "center": "ma", "right": "ra"}.get(
                f.get("align", "left"), "la")
            tx = box[0] if anchor[0] == "l" else box[0] + box[2] // 2 if anchor[0] == "m" else box[0] + box[2]
            for i, line in enumerate(text.split("\n")):
                d.text((tx, box[1] + i * size), line, font=_font(size, font_path),
                       fill=0, anchor=anchor)
        elif kind == "qr":
            import segno
            _draw_matrix(d, segno.make(value, error=f.get("error", "M"),
                                       micro=False).matrix, box)
        elif kind == "datamatrix":
            from ppf.datamatrix import DataMatrix
            _draw_matrix(d, DataMatrix(value).matrix, box)
        elif kind == "barcode":
            bimg, pos = _barcode(value, f.get("sym", "code128"), box, dpi)
            img.paste(bimg, pos)
        else:
            raise SystemExit(f"unknown field kind: {kind}")
    return img


def pack_rows(img: Image.Image, dither: bool = False) -> list[bytes]:
    """Packed rows, MSB first, 1 = black dot."""
    if dither:
        bw = img.convert("1", dither=Image.Dither.FLOYDSTEINBERG)
    else:
        bw = img.point(lambda p: 255 if p >= 128 else 0).convert(
            "1", dither=Image.Dither.NONE)
    stride = (bw.width + 7) // 8
    data = bw.tobytes()
    return [bytes(b ^ 0xFF for b in data[y * stride:(y + 1) * stride])
            for y in range(bw.height)]


# ---------------------------------------------------------------------------
# sources
# ---------------------------------------------------------------------------

def _col_index(col: str) -> int:
    if col.isdigit():
        return int(col)
    n = 0
    for ch in col.upper():
        n = n * 26 + (ord(ch) - 64)
    return n


def read_values(args) -> list[str]:
    if args.excel:
        import openpyxl
        wb = openpyxl.load_workbook(args.excel, read_only=True, data_only=True)
        ws = wb[args.sheet] if args.sheet else wb.active
        col = _col_index(args.column)
        vals = []
        for i, row in enumerate(ws.iter_rows(min_col=col, max_col=col, values_only=True)):
            if i == 0 and not args.no_header:
                continue
            v = row[0]
            if v is None or not str(v).strip():
                continue
            vals.append(str(v).strip())
        return vals
    if args.list:
        return [ln.strip() for ln in Path(args.list).read_text(encoding="utf-8").splitlines()
                if ln.strip() and not ln.strip().startswith("#")]
    if args.values:
        return [v.strip() for v in args.values.split(",") if v.strip()]
    return []


def read_images(args) -> list[Path]:
    exts = {".png", ".jpg", ".jpeg", ".bmp"}
    return sorted(p for p in Path(args.images).iterdir() if p.suffix.lower() in exts)


def safe_name(value: str, idx: int) -> str:
    s = re.sub(r"[^A-Za-z0-9._-]+", "_", value)[:60].strip("_")
    return f"{idx:03d}_{s or 'label'}"


# ---------------------------------------------------------------------------
# printing
# ---------------------------------------------------------------------------

async def print_jobs(args, jobs: list[tuple[str, list[bytes], int]]) -> None:
    from bleak import BleakClient
    from niimbot_lab import Printer, open_session, print_job

    if not args.address:
        raise SystemExit("--address is required with --print")
    async with BleakClient(args.address, timeout=20) as client:
        p = Printer(client, mtu=args.mtu)
        await p.open()
        await open_session(p, args.mtu)
        for i, (name, rows, width) in enumerate(jobs, 1):
            print(f"[{i}/{len(jobs)}] {name} ({len(rows)} rows x {width} px)")
            await print_job(p, rows, width,
                            start_variant=args.start_variant,
                            page_size_variant=args.page_size_variant,
                            count_mode=args.count_mode, density=args.density,
                            speed=args.speed, poll=args.poll)
            await asyncio.sleep(args.interval)


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main() -> None:
    ap = argparse.ArgumentParser(description="NIIMBOT batch label generator/printer")
    src = ap.add_argument_group("source (pick one)")
    src.add_argument("--excel", help="xlsx file")
    src.add_argument("--sheet", help="sheet name (default: active)")
    src.add_argument("--column", default="A", help="column letter or 1-based index")
    src.add_argument("--no-header", action="store_true", help="do not skip the first row")
    src.add_argument("--list", help="text file, one value per line")
    src.add_argument("--values", help="comma-separated values")
    src.add_argument("--images", help="directory of PNG/JPG labels (image mode)")

    ap.add_argument("--layout", help="layout JSON (default: 12x10 mm text + QR)")
    ap.add_argument("--dpi", type=int, default=300, help="D11 Pro = 300, D11/D110 = 203")
    ap.add_argument("--dither", action="store_true")
    ap.add_argument("--outdir", default="batch_out")
    ap.add_argument("--start", type=int, default=1, help="1-based first item")
    ap.add_argument("--limit", type=int, default=0, help="0 = all")

    ap.add_argument("--print", action="store_true", dest="do_print")
    ap.add_argument("--dry-run", action="store_true", help="write PNG/BIN only (default)")
    ap.add_argument("--address", help="BLE address/UUID")
    ap.add_argument("--mtu", type=int, default=244)
    ap.add_argument("--interval", type=float, default=0.5, help="seconds between labels")
    ap.add_argument("--start-variant", type=int, default=7, choices=[1, 2, 7, 9])
    ap.add_argument("--page-size-variant", type=int, default=4, choices=[2, 4, 6])
    ap.add_argument("--count-mode", default="zero", choices=["zero", "total", "split"])
    ap.add_argument("--density", type=int, default=0)
    ap.add_argument("--speed", type=int, default=0)
    ap.add_argument("--poll", type=int, default=30)
    args = ap.parse_args()

    jobs: list[tuple[str, list[bytes], int]] = []
    if args.images:
        for i, path in enumerate(read_images(args), 1):
            img = Image.open(path).convert("L")
            jobs.append((safe_name(path.stem, i), pack_rows(img, args.dither), img.width))
    else:
        values = read_values(args)
        if not values:
            raise SystemExit("no values: use --excel/--list/--values/--images")
        layout = DEFAULT_LAYOUT
        if args.layout:
            layout = json.loads(Path(args.layout).read_text(encoding="utf-8"))
        for i, value in enumerate(values, 1):
            img = render_label(value, layout, args.dpi)
            jobs.append((safe_name(value, i), pack_rows(img, args.dither), img.width))

    jobs = jobs[args.start - 1:]
    if args.limit:
        jobs = jobs[:args.limit]
    if not jobs:
        raise SystemExit("nothing to do after --start/--limit")

    if args.do_print and args.dry_run:
        raise SystemExit("--print and --dry-run are mutually exclusive")
    if args.do_print:
        asyncio.run(print_jobs(args, jobs))
        return

    out = Path(args.outdir)
    out.mkdir(parents=True, exist_ok=True)
    total = sum(len(r) for _, rows, _ in jobs for r in rows)
    for name, rows, width in jobs:
        (out / f"{name}.bin").write_bytes(b"".join(rows))
        # rebuild the preview from the packed rows (validates the packing)
        stride = (width + 7) // 8
        raw = b"".join(r.ljust(stride, b"\x00") for r in rows)
        # PIL mode "1": bit 1 = white, so invert back for the preview
        Image.frombytes("1", (stride * 8, len(rows)),
                        bytes(b ^ 0xFF for b in raw)).convert("L").save(out / f"{name}.png")
        print(f"{name}: {len(rows)} rows x {width} px -> {out / (name + '.png')}")
    print(f"{len(jobs)} labels, {total} bytes packed (dry run; use --print to send)")


if __name__ == "__main__":
    main()
