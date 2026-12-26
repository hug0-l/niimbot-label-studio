#!/usr/bin/env python3
"""Offline scan of the non-YC firmware images for dispatch-table shapes and
switch tables.

The YC family (D11, D11 Pro, B31, K2, ...) keeps its protocol handler table in
the unpacked RAM-init image (12-byte `{u32 opcode, u32 handler|1, u32 0}`),
see d11_dispatch.py / fw_survey.py.  The other images (0x08000000 / 0x00000000
based, jc_protocol SDK, ...) are checked here for:

  * 12-byte tables `{u32 opcode<=0xff, u32 handler|1 in image, u32 0}`
  * 8-byte tables  `{u32 opcode<=0xff, u32 handler|1 in image}`
  * `tbb/tbh` switch tables (Thumb-2 table branches) and the case count from
    the preceding `cmp rX, #imm`

A candidate table is only reported as "possible handler table" when the
pointed-to targets look like code (not ASCII text / zero padding).

Usage:
  python analysis/tools/fw_table_scan.py [--dir local/firmware] [--detail]
"""
from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "analysis" / "lab"))
from pull_all_firmware import classify_image  # noqa: E402

md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)


def image_base(blob: bytes, info: dict) -> int | None:
    if info.get("format") == "0x18":
        return 0x01010000  # YC 0x18 group (not scanned here)
    if info.get("raw_kind") == "vector-table" and info.get("base"):
        return int(info["base"], 16)
    if info.get("raw_kind") == "thunk-start":
        return 0x01010000
    return None


def is_text(pl: bytes, off: int, n: int = 8) -> bool:
    seg = pl[off:off + n]
    return len(seg) == n and sum(1 for c in seg if 32 <= c < 127) >= n - 1


def scan_tables(pl: bytes, base: int, stride: int, min_run: int = 8):
    n = len(pl)
    out = []
    off = 0
    while off + stride * min_run <= n:
        run = []
        o = off
        while o + stride <= n:
            if stride == 12:
                op, fn, z = struct.unpack_from("<III", pl, o)
                if z != 0:
                    break
            else:
                op, fn = struct.unpack_from("<II", pl, o)
            if op > 0xFF or not (fn & 1) or not (base <= fn < base + n):
                break
            run.append((op, fn & ~1))
            o += stride
        if len(run) >= min_run:
            out.append((base + off, run))
            off = o
        else:
            off += 4
    return out


def table_targets_kind(pl: bytes, base: int, run) -> str:
    kinds = []
    for _op, h in run[:4]:
        o = h - base
        if is_text(pl, o, 8):
            kinds.append("text")
        elif pl[o:o + 4] == b"\x00\x00\x00\x00":
            kinds.append("zero")
        else:
            kinds.append("code?")
    return ",".join(sorted(set(kinds)))


def scan_switches(pl: bytes, base: int):
    out = []
    for i in range(0, len(pl) - 4, 2):
        hw = struct.unpack_from("<H", pl, i)[0]
        if hw != 0xE8DF:
            continue
        hw2 = struct.unpack_from("<H", pl, i + 2)[0]
        if (hw2 & 0xFFE0) != 0xF000:
            continue
        va = base + i
        # look back for the last cmp rX, #imm before the table branch
        last = None
        for j in range(max(0, i - 16), i, 2):
            w = struct.unpack_from("<H", pl, j)[0]
            if (w & 0xF800) == 0x2800:  # cmp rX, #imm8
                last = w & 0xFF
        out.append({"va": va, "tbh": bool(hw2 & 0x10), "cases": last})
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", default=str(ROOT / "local" / "firmware"))
    ap.add_argument("--detail", action="store_true")
    args = ap.parse_args()

    d = Path(args.dir)
    print(f"{'image':24} {'base':10} {'12B':>4} {'8B':>4} {'tbb/tbh':>7}  switch cases (top)")
    for p in sorted(d.glob("*.bin")):
        if "rfid_unlock" in p.name:
            continue
        blob = p.read_bytes()
        info = classify_image(blob)
        if info.get("format") == "0x18":
            continue
        base = image_base(blob, info)
        if base is None:
            print(f"{p.name:24} {'-':10} (format not analysed here)")
            continue
        pl = blob if info.get("format") != "0x18" else blob[0x1C:]
        t12 = scan_tables(pl, base, 12)
        t8 = scan_tables(pl, base, 8)
        sw = scan_switches(pl, base)
        cases = sorted([s["cases"] for s in sw if s["cases"] is not None], reverse=True)
        print(f"{p.name:24} {base:#010x} {len(t12):>4} {len(t8):>4} {len(sw):>7}  {cases[:8]}")
        for tag, tabs in (("12B", t12), ("8B", t8)):
            for addr, run in tabs:
                print(f"    [{tag}] {addr:#010x} n={len(run)} targets={table_targets_kind(pl, base, run)} ops={' '.join('%02x' % o for o, _ in run[:12])}...")
        if args.detail:
            for s in sw:
                print(f"    switch {s['va']:#010x} {'tbh' if s['tbh'] else 'tbb'} cases={s['cases']}")


if __name__ == "__main__":
    main()
