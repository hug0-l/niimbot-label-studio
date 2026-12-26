#!/usr/bin/env python3
"""Find code references to strings in a firmware image (ADR + literal pool).

Thumb `adr` immediates are PC-relative: target = align4(pc) + imm (capstone
reports the raw immediate, so the absolute target must be computed here).
`ldr rX, [pc, #imm]` literal loads are resolved through the literal word.

Usage:
  python analysis/tools/fw_strrefs.py --image P18_2.15.bin --str INQUIRY
  python analysis/tools/fw_strrefs.py --image B203_6.10.bin --all
  python analysis/tools/fw_strrefs.py --image X.bin --base 0x08000000 --str VERSION
"""
from __future__ import annotations

import argparse
import struct
from pathlib import Path

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs
from capstone.arm import ARM_OP_IMM, ARM_OP_MEM, ARM_REG_PC

ROOT = Path(__file__).resolve().parents[2]


def guess_base(blob: bytes) -> int:
    if len(blob) >= 8 and 0x20000000 <= struct.unpack_from("<I", blob, 0)[0] < 0x20060000:
        reset = struct.unpack_from("<I", blob, 4)[0] & ~1
        if reset >= 0x08000000:
            return 0x08000000
        if reset < 0x00080000:
            return 0x00000000
    if len(blob) >= 8 and struct.unpack_from("<I", blob, 0)[0] == 0x00070000:
        return 0x01010000
    # P18/P1S style (no vector table at 0, first word 0x01000212): 0x08000000
    if len(blob) >= 4 and blob[0] == 0x12 and blob[1] == 0x02:
        return 0x08000000
    return 0x08000000


def scan(blob: bytes, base: int):
    """Yield (insn_addr, target_va, kind) for adr and ldr-literal references."""
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    md.detail = True
    n = len(blob)
    for i in range(0, n - 4, 2):
        ins = next(md.disasm(blob[i:i + 4], base + i), None)
        if ins is None:
            continue
        if ins.mnemonic == "adr" and len(ins.operands) >= 2 and ins.operands[1].type == ARM_OP_IMM:
            yield ins.address, ((ins.address + 4) & ~3) + ins.operands[1].imm, "adr"
        elif ins.mnemonic.startswith("ldr") and len(ins.operands) >= 2 and ins.operands[1].type == ARM_OP_MEM \
                and ins.operands[1].mem.base == ARM_REG_PC:
            lit = ((ins.address + 4) & ~3) + ins.operands[1].mem.disp
            lo = lit - base
            if 0 <= lo <= n - 4:
                yield ins.address, struct.unpack_from("<I", blob, lo)[0], "lit"


def cstr(blob: bytes, base: int, va: int, maxlen: int = 64) -> bytes | None:
    o = va - base
    if not (0 <= o < len(blob)):
        return None
    s = blob[o:o + maxlen].split(b"\0")[0]
    return s


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--image", required=True)
    ap.add_argument("--base", type=lambda s: int(s, 16), default=None)
    ap.add_argument("--str", action="append", default=[], help="substring to look for (repeatable)")
    ap.add_argument("--all", action="store_true", help="list every reference to a printable string")
    args = ap.parse_args()

    path = Path(args.image)
    if not path.exists():
        path = ROOT / "local" / "firmware" / args.image
    blob = path.read_bytes()
    if blob[0] == 0x18 and len(blob) > 0x1C:
        blob = blob[0x1C:]
    base = args.base if args.base is not None else guess_base(blob)

    wanted = []
    for w in args.str:
        so = blob.find(w.encode())
        while so >= 0:
            wanted.append((base + so, w))
            so = blob.find(w.encode(), so + 1)
    if args.str and not wanted:
        raise SystemExit("string not found in image")

    print(f"{path.name}: base {base:#010x}, {len(blob)} bytes")
    for addr, tgt, kind in scan(blob, base):
        s = cstr(blob, base, tgt)
        if s is None:
            continue
        if args.all:
            if len(s) >= 4 and all(32 <= c < 127 for c in s[:4]):
                print(f"  {addr:#010x} {kind:3} -> {tgt:#010x} {s[:60]!r}")
        else:
            for va, w in wanted:
                if tgt == va or (tgt <= va < tgt + max(len(s), 1)):
                    print(f"  {addr:#010x} {kind:3} -> {tgt:#010x} {s[:60]!r}")


if __name__ == "__main__":
    main()
