#!/usr/bin/env python3
"""Map the `tbb/tbh` switch tables of the non-YC firmware images.

Thumb-2 table branches (`tbb [pc, rX]`, `tbh [pc, rX, lsl #1]`) are followed by
a byte/halfword offset table; the switch case count comes from the preceding
`cmp rX, #imm`. This tool lists every switch in the given images (address,
kind, case count, distinct targets, the default target decoded from the branch
after the table) and can dump one switch's case -> target map.

Usage:
  python analysis/tools/fw_switch_map.py                       # summary, all non-0x18 images
  python analysis/tools/fw_switch_map.py --image B203_6.10.bin --va 0x08001a1e --cases 0x2a
"""
from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "analysis" / "lab"))
sys.path.insert(0, str(ROOT / "analysis" / "tools"))
from pull_all_firmware import classify_image  # noqa: E402
from fw_table_scan import image_base, scan_switches  # noqa: E402

md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)


def switch_details(pl: bytes, base: int, va: int, cases: int | None, tbh: bool) -> dict:
    """Decode the case targets and the default target of a tbb/tbh switch."""
    o = va - base
    pc = va + 4
    out = {"va": va, "tbh": tbh, "cases": cases, "targets": [], "default": None}
    if cases is None:
        return out
    span = cases * (2 if tbh else 1)
    if o + 4 + span > len(pl):
        return out
    if tbh:
        offs = struct.unpack_from("<%dH" % cases, pl, o + 4)
    else:
        offs = struct.unpack_from("<%dB" % cases, pl, o + 4)
    out["targets"] = [pc + 2 * e for e in offs]
    # the instruction right after the table is usually the default branch
    doff = o + 4 + span
    ins = next(md.disasm(pl[doff:doff + 4], base + doff), None)
    if ins is not None and ins.mnemonic == "b":
        try:
            out["default"] = ins.operands[0].imm
        except Exception:
            pass
        out["default_insn"] = f"{ins.mnemonic} {ins.op_str}"
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", default=str(ROOT / "local" / "firmware"))
    ap.add_argument("--image")
    ap.add_argument("--va", type=lambda s: int(s, 16))
    ap.add_argument("--cases", type=lambda s: int(s, 16))
    ap.add_argument("--top", type=int, default=4, help="largest N switches per image to show")
    args = ap.parse_args()

    d = Path(args.dir)
    if args.image and args.va is not None:
        blob = (d / args.image).read_bytes()
        info = classify_image(blob)
        base = image_base(blob, info)
        pl = blob if info.get("format") != "0x18" else blob[0x1C:]
        tbh = None
        for s in scan_switches(pl, base):
            if s["va"] == args.va:
                tbh = s["tbh"]
                if args.cases is None:
                    args.cases = s["cases"]
        if tbh is None:
            raise SystemExit(f"no tbb/tbh at {args.va:#x}")
        info = switch_details(pl, base, args.va, args.cases, tbh)
        print(f"{args.image} switch {info['va']:#010x} {'tbh' if info['tbh'] else 'tbb'} cases={info['cases']} default={info['default']}")
        for i, t in enumerate(info["targets"]):
            ins = next(md.disasm(pl[t - base:t - base + 12], t), None)
            txt = f"{ins.mnemonic} {ins.op_str}".strip() if ins else "?"
            print(f"  case {i:2d} -> {t:#010x}  {txt}")
        return

    print(f"{'image':24} {'switches':>8}  top switches (va, kind, cases, distinct targets)")
    for p in sorted(d.glob("*.bin")):
        if "rfid_unlock" in p.name:
            continue
        blob = p.read_bytes()
        info = classify_image(blob)
        if info.get("format") == "0x18":
            continue
        base = image_base(blob, info)
        if base is None:
            continue
        pl = blob
        sw = scan_switches(pl, base)
        rows = []
        for s in sw:
            det = switch_details(pl, base, s["va"], s["cases"], s["tbh"])
            tset = set(det["targets"])
            tset.discard(det["default"])
            rows.append((s["cases"] or 0, s["va"], s["tbh"], len(tset), det["default"]))
        rows.sort(reverse=True)
        top = "; ".join("%#x %s %d cases, %d distinct%s" % (
            va, "tbh" if tbh else "tbb", c, dist, f", default {dflt:#x}" if dflt else "")
            for c, va, tbh, dist, dflt in rows[: args.top])
        print(f"{p.name:24} {len(sw):>8}  {top}")


if __name__ == "__main__":
    main()
