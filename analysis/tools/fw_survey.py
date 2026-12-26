#!/usr/bin/env python3
"""Offline survey of the firmware images in local/firmware/.

Classifies every image (0x18 container / raw), reads the 0x18 header fields,
detects the raw layout (Cortex-M vector table base, D11-family thunk-start,
other), finds the YC-family RAM-init record `{src, dst, len, fn}`, unpacks it
with the LZ routine from d11_dispatch and extracts the protocol dispatch table
(opcode set + handler VAs) when present. Also scans for the RFID markers
shared by the YC family (TEA key in the unpacked RAM-init, PWD_AUTH password
0x12345678 as four `movs` immediates, YC SDK / rfid strings).

Usage:
  python analysis/tools/fw_survey.py [--dir local/firmware] [--json out.json]
"""
from __future__ import annotations

import argparse
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "analysis" / "lab"))
sys.path.insert(0, str(ROOT / "analysis" / "tools"))

from pull_all_firmware import classify_image  # noqa: E402
from d11_dispatch import unpack as lz_unpack  # noqa: E402

BASE_APP = 0x01010000
TEA_KEY = bytes.fromhex("a1cc0000b772000058670000c9650000")
YC_STRINGS = [b"yc_wdt.c", b"yc_uart.c", b"yc_bt_mult.c", b"yc_spi.c", b"yc_adc.c", b"YC3122"]


def find_raminit_records(pl: bytes) -> list[tuple[int, int, int, int, int]]:
    """Find `{src, dst, len, fn}` init records in a 0x01010000-based image."""
    out = []
    n = len(pl)
    for i in range(0, n - 16, 4):
        src, dst, length, fn = struct.unpack_from("<IIII", pl, i)
        if (0x20000 <= dst < 0x40000 and 0x100 < length < 0x20000 and
                BASE_APP <= src < BASE_APP + n and BASE_APP <= fn < BASE_APP + n):
            out.append((i, src, dst, length, fn))
    return out


def find_dispatch_tables(ram: bytes, ram_base: int, image_base: int, image_len: int) -> list[tuple[int, int]]:
    """Runs of 12-byte entries {u32 opcode, u32 handler|1, u32 0}; longest first."""
    runs = []
    n = len(ram)
    for off in range(0, n - 12 * 8, 4):
        o = off
        cnt = 0
        while o + 12 <= n:
            op, fn, zero = struct.unpack_from("<III", ram, o)
            if zero != 0 or op > 0xFF or not (fn & 1) or not (image_base <= fn < image_base + image_len):
                break
            cnt += 1
            o += 12
        if cnt >= 8:
            runs.append((cnt, ram_base + off))
    # keep only maximal runs (drop suffixes)
    starts = {a for _, a in runs}
    res = {}
    for cnt, a in runs:
        res.setdefault(a, cnt)
    # a run at address X is a suffix of the run at X-12 if that exists with cnt+1
    maximal = [(cnt, a) for a, cnt in res.items() if res.get(a - 12) != cnt + 1]
    return sorted(maximal, key=lambda t: -t[0])


def read_table(ram: bytes, ram_base: int, table_va: int, image_base: int, image_len: int) -> list[tuple[int, int]]:
    out = []
    o = table_va - ram_base
    while o + 12 <= len(ram):
        op, fn, zero = struct.unpack_from("<III", ram, o)
        if zero != 0 or op > 0xFF or not (fn & 1) or not (image_base <= fn < image_base + image_len):
            break
        out.append((op, fn & ~1))
        o += 12
    return out


def has_pwd_movs(pl: bytes) -> bool:
    """0x12345678 as four `movs rX, #imm` immediates (0x12, 0x34, 0x56, 0x78) in order."""
    n = len(pl) // 2
    hws = struct.unpack_from("<%dH" % n, pl, 0)
    for i, hw in enumerate(hws):
        if (hw & 0xF800) != 0x2000 or (hw & 0xFF) != 0x12:
            continue
        seen = [0x12]
        for j in range(i + 1, min(n, i + 30)):
            h2 = hws[j]
            if (h2 & 0xF800) != 0x2000:
                continue
            v = h2 & 0xFF
            if v in (0x34, 0x56, 0x78) and v not in seen:
                seen.append(v)
                if len(seen) == 4:
                    return True
    return False


def survey_image(path: Path) -> dict:
    blob = path.read_bytes()
    info = classify_image(blob)
    rec = {"file": path.name, **info}
    off0 = 0x1C if info["format"] == "0x18" else 0
    pl = blob[off0:]
    rec["strings"] = {
        "rfid": pl.count(b"rfid") + pl.count(b"RFID") + pl.count(b"Rfid"),
        "yc": [s.decode() for s in YC_STRINGS if s in pl],
    }
    rec["pwd_12345678_movs"] = has_pwd_movs(pl)
    rec["tea_key_plaintext"] = pl.find(TEA_KEY) >= 0

    # YC-family RAM-init unpack (0x01010000-based images: 0x18 payloads of the
    # YC group + raw thunk-start images; other bases are skipped).
    yc = False
    if info["format"] == "0x18":
        # YC 0x18 containers start with SP=0x70000 / Reset=0x010100cd; others
        # start with an 0x08...... vector table and are not 0x01010000-based.
        if len(pl) >= 8 and struct.unpack_from("<I", pl, 0)[0] == 0x00070000:
            yc = True
    elif info.get("raw_kind") == "thunk-start":
        yc = True
    rec["yc_family"] = yc
    if not yc:
        return rec

    recs = find_raminit_records(pl)
    rec["raminit_records"] = [{"file_off": hex(i), "src": hex(s), "dst": hex(d), "len": hex(l), "fn": hex(f)}
                              for i, s, d, l, f in recs]
    if recs:
        i, src, dst, length, fn = recs[0]
        try:
            ram, _ = lz_unpack(pl, src - BASE_APP, length)
        except Exception as exc:
            rec["raminit_error"] = str(exc)
            return rec
        rec["raminit_len"] = len(ram)
        rec["raminit_tea_key_off"] = hex(dst + ram.find(TEA_KEY)) if TEA_KEY in ram else None
        tabs = find_dispatch_tables(ram, dst, BASE_APP, len(pl))
        rec["dispatch_tables"] = [{"ram": hex(a), "entries": c} for c, a in tabs]
        if tabs:
            cnt, va = tabs[0]
            table = read_table(ram, dst, va, BASE_APP, len(pl))
            rec["dispatch_va"] = hex(va)
            rec["dispatch_count"] = len(table)
            rec["opcodes"] = [op for op, _ in table]
            rec["handlers"] = {f"{op:02x}": f"{fn:#010x}" for op, fn in table}
    return rec


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", default=str(ROOT / "local" / "firmware"))
    ap.add_argument("--json", help="write the survey result as JSON")
    ap.add_argument("--summary", action="store_true", help="print the compact summary only")
    args = ap.parse_args()

    d = Path(args.dir)
    results = []
    for p in sorted(d.glob("*.bin")):
        if "rfid_unlock" in p.name:
            continue
        results.append(survey_image(p))

    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=1), encoding="utf-8")

    print(f"{'file':26} {'fmt':4} {'kind/base':26} {'ver':5} {'model':6} yc  tea  pwd  rfid  table")
    for r in results:
        kind = r.get("raw_kind", "") or ""
        base = r.get("base", "") or ""
        print(f"{r['file']:26} {r['format']:4} {(kind + ' ' + base).strip():26} "
              f"{r.get('version', '-'):5} {r.get('model_hex', '-'):6} "
              f"{'Y' if r.get('yc_family') else '-':4}{'Y' if (r.get('raminit_tea_key_off') or r.get('tea_key_plaintext')) else '-':4} "
              f"{'Y' if r.get('pwd_12345678_movs') else '-':4} {r['strings']['rfid']:5} "
              f"{r.get('dispatch_va', '-')} ({r.get('dispatch_count', '-')})")
    if args.summary:
        return

    print("\nYC-family dispatch tables (opcode sets, u32 opcode / u32 handler|1 / u32 0):")
    pro = next((r for r in results if r["file"] == "D11_H_4.28.bin"), None)
    pro_ops = set(pro.get("opcodes", [])) if pro else set()
    for r in results:
        if r.get("opcodes"):
            s = set(r["opcodes"])
            print(f"  {r['file']:22} va={r['dispatch_va']} n={len(r['opcodes']):2} "
                  f"new={[f'{x:02x}' for x in sorted(s - pro_ops)]} "
                  f"missing_vs_D11Pro={[f'{x:02x}' for x in sorted(pro_ops - s)]}")
    print("\nshared hashes (identical files):")
    by = {}
    for r in results:
        by.setdefault(r["sha256"], []).append(r["file"])
    for sha, names in by.items():
        if len(names) > 1:
            print(f"  {sha}: {', '.join(names)}")


if __name__ == "__main__":
    main()
