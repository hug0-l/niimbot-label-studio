#!/usr/bin/env python3
"""Static inspection helpers for NIIMBOT D11 Pro firmware images.

Reads a plain 0x18 firmware file (header + payload), prints the vector-table
candidates, searches for BLE / D11 strings and NIIMBOT UUID encodings, and can
disassemble a Thumb region with Capstone. Read-only; nothing is flashed.
"""
from __future__ import annotations

import argparse
import re
import struct
from pathlib import Path

HEADER_LEN = 0x1C
NIIMBOT_SVC = "e7810a71-73ae-499d-8c15-faa9aef0c3f2"
NIIMBOT_CHR = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f"


def load_payload(path: str | Path) -> bytes:
    data = Path(path).read_bytes()
    if len(data) < HEADER_LEN or data[0] != 0x18:
        raise SystemExit("not a 0x18 firmware image")
    return data[HEADER_LEN:]


def cmd_vectors(payload: bytes, count: int = 64) -> None:
    print("offset  word      thumb?   note")
    for i in range(0, min(count * 4, len(payload)), 4):
        w = struct.unpack_from("<I", payload, i)[0]
        note = ""
        if 0x01000000 <= w <= 0x01040000:
            note = "code address in 0x0101xxxx range" if w & 1 else "word in code range"
        elif w == 0:
            note = "zero"
        elif w >= 0x00020000 and w < 0x00080000 and i <= 4:
            note = "SRAM / stack candidate"
        print(f"{i:04x}    {w:08x}  {bool(w & 1)!s:<5}  {note}")


def cmd_strings(payload: bytes, keywords: str) -> None:
    keys = [k for k in keywords.split(",") if k]
    seen = set()
    for m in re.finditer(rb"[ -~]{4,}", payload):
        s = m.group().decode("ascii", "ignore")
        low = s.lower()
        if any(k.lower() in low for k in keys) and len(s) <= 180:
            key = (m.start(), s)
            if key not in seen:
                seen.add(key)
                print(f"{m.start():06x}  {s!r}")


def cmd_uuid(payload: bytes) -> None:
    for name, uuid in (("service", NIIMBOT_SVC), ("characteristic", NIIMBOT_CHR)):
        raw = bytes.fromhex(uuid.replace("-", ""))
        variants = {
            "big-endian bytes": raw,
            "reversed bytes": raw[::-1],
            "16-bit LE uuid 0xf2c3 etc (last 4 bytes reversed)": raw[-4:][::-1],
            "16-bit BE short uuid": raw[-4:],
        }
        print(f"{name} {uuid}")
        for label, needle in variants.items():
            offsets = [m.start() for m in re.finditer(re.escape(needle), payload)]
            print(f"  {label}: {[hex(o) for o in offsets[:10]]} count={len(offsets)}")


def cmd_disasm(payload: bytes, offset: int, size: int, base: int, thumb: bool) -> None:
    try:
        from capstone import Cs, CS_ARCH_ARM, CS_MODE_ARM, CS_MODE_THUMB
    except ImportError as exc:
        raise SystemExit(f"capstone not installed: {exc}")
    mode = CS_MODE_THUMB if thumb else CS_MODE_ARM
    md = Cs(CS_ARCH_ARM, mode)
    md.detail = False
    chunk = payload[offset : offset + size]
    for insn in md.disasm(chunk, base + offset):
        print(f"{insn.address:08x}: {insn.mnemonic:<8} {insn.op_str}")


def cmd_xrefs(payload: bytes, needle: str) -> None:
    """Find string offset and literal-pool references to its address.

    Assumes the image is loaded at base 0x01010000 and uses little-endian
    literal words (Cortex-M Thumb LDR literal). Useful for locating BLE code.
    """
    base = 0x01010000
    raw = needle.encode()
    pos = payload.find(raw)
    if pos < 0:
        print("string not found")
        return
    for m in re.finditer(re.escape(raw), payload):
        addr = base + m.start()
        print(f"string at payload+0x{m.start():x} file+0x{HEADER_LEN + m.start():x} va=0x{addr:08x}")
        for size, fmt in ((4, "<I"), (4, ">I")):
            needle_bytes = struct.pack(fmt, addr)
            hits = [x.start() for x in re.finditer(re.escape(needle_bytes), payload)]
            print(f"  literal {fmt} refs: {[hex(h) for h in hits[:12]]}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("firmware")
    parser.add_argument("--vectors", action="store_true")
    parser.add_argument("--strings", metavar="KEYWORDS", help="comma separated")
    parser.add_argument("--uuid", action="store_true")
    parser.add_argument("--xrefs", metavar="STRING")
    parser.add_argument("--disasm", nargs=2, type=lambda v: int(v, 0), metavar=("OFFSET", "SIZE"))
    parser.add_argument("--base", type=lambda v: int(v, 0), default=0x01010000)
    parser.add_argument("--arm", action="store_true", help="disassemble ARM instead of Thumb")
    args = parser.parse_args()
    payload = load_payload(args.firmware)
    if args.vectors:
        cmd_vectors(payload)
    if args.strings:
        cmd_strings(payload, args.strings)
    if args.uuid:
        cmd_uuid(payload)
    if args.xrefs:
        cmd_xrefs(payload, args.xrefs)
    if args.disasm:
        cmd_disasm(payload, args.disasm[0], args.disasm[1], args.base, not args.arm)


if __name__ == "__main__":
    main()
