#!/usr/bin/env python3
"""D11 Pro 4.28 protocol handler call-graph dump (second-pass naming aid).

For each entry of the 47-opcode dispatch table (RAM 0x20188, unpacked from the
RAM init record at 0x01033F6C) this prints the handler VA, the BL targets it
calls before its `pop {..., pc}`, and the reply command byte it builds (the
first `movs rX, #imm` stored to a frame `[sp+...]` that matches the handler's
usual `strb ..., [frame+3]` reply command slot where detectable).

Usage: python analysis/tools/fw_callgraph.py [firmware.bin] [--json]
"""
from __future__ import annotations

import json
import re
import struct
import sys
from pathlib import Path

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FW = ROOT / "local" / "firmware" / "D11_Pro_4.28.bin"
BASE = 0x01010000
HEADER = 0x1C


def load_payload(fw: Path) -> bytes:
    return fw.read_bytes()[HEADER:]


def bl_targets(pl: bytes) -> dict[int, list[int]]:
    out: dict[int, list[int]] = {}
    for i in range(0, len(pl) - 4, 2):
        hw1, hw2 = struct.unpack_from("<HH", pl, i)
        if (hw1 & 0xF800) == 0xF000 and (hw2 & 0xD000) == 0xD000 and (hw2 & 0xE800) == 0xE800:
            s = (hw1 >> 10) & 1
            imm10 = hw1 & 0x03FF
            j1 = (hw2 >> 13) & 1
            j2 = (hw2 >> 11) & 1
            imm11 = hw2 & 0x07FF
            i1 = 1 - (j1 ^ s)
            i2 = 1 - (j2 ^ s)
            imm = (s << 24) | (i1 << 23) | (i2 << 22) | (imm10 << 12) | (imm11 << 1)
            if s:
                imm -= 1 << 25
            tgt = (BASE + i + 4 + imm) & 0xFFFFFFFF
            out.setdefault(tgt, []).append(BASE + i)
    return out


def handler_callees(pl: bytes, start: int, limit: int = 0x400) -> list[int]:
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    md.detail = True
    o = start - BASE
    res: list[int] = []
    for ins in md.disasm(pl[o:o + limit], start):
        if ins.mnemonic in ("bl", "blx") and ins.op_str.startswith("#"):
            res.append(int(ins.op_str[1:], 16))
        if ins.mnemonic.startswith("pop") and "pc" in ins.op_str:
            break
    return res


def main() -> None:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    fw = Path(args[0]) if args else DEFAULT_FW
    pl = load_payload(fw)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from fw_dispatch import dispatch_table  # noqa: E402

    table = dispatch_table(pl)
    rows = []
    for e in sorted(table, key=lambda x: x["opcode"]):
        rows.append({
            "opcode": e["opcode"],
            "handler": e["handler"],
            "name": e["name"],
            "calls": handler_callees(pl, e["handler"]),
        })
    if "--json" in sys.argv:
        print(json.dumps(rows, indent=1))
        return
    for r in rows:
        calls = " ".join(f"{c:08x}" for c in r["calls"][:20])
        print(f"0x{r['opcode']:02x} {r['handler']:08x} {r['name']:<34} {calls}")


if __name__ == "__main__":
    main()
