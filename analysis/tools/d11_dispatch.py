#!/usr/bin/env python3
"""D11 (203 dpi) 23.11 firmware dispatch-table extractor.

The D11 image `local/firmware/D11_23.11.bin` is a raw dump based at
0x01010000 (no 0x1c header, unlike the D11 Pro download).  Its startup at
0x01010200 sets SP = 0x00030000 and runs the init records at 0x01017FF4:

    {src=0x01028014, dst=0x00020000, len=0x4DC, fn=0x010222B0}  (LZ unpack)
    {src=0x0102823C, dst=0x000204DC, len=0xA214, fn=0x010224F2} (zero fill)

The unpacked 0x4DC bytes at RAM 0x20000..0x204DB contain the protocol
handler table at RAM 0x0002016C: 39 entries of 12 bytes,

    u32 opcode, u32 handler|1, u32 0

(compare the D11 Pro 4.28 table at RAM 0x20188: 47 entries of
{u16 opcode, u16 pad, u32 handler|1, u32 0}).

Usage: python analysis/tools/d11_dispatch.py [firmware.bin] [--json]
"""
from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FW = ROOT / "local" / "firmware" / "D11_23.11.bin"
BASE = 0x01010000
COMPRESSED_SRC = 0x18014     # file offset of VA 0x01028014
RAM_BASE = 0x20000
RAM_LEN = 0x4DC
TABLE_RAM = 0x2016C

NAMES = {
    0x01: "PrintStart", 0x03: "PageStart", 0x0B: "AntiFake",
    0x13: "SetPageSize", 0x15: "PrintQuantity", 0x1A: "RfidInfo",
    0x20: "PrintClear", 0x21: "SetDensity", 0x23: "SetLabelType",
    0x26: "?0x26 (stub 0x00 01)", 0x27: "SetAutoShutdownTime",
    0x28: "PrinterReset", 0x40: "PrinterInfo", 0x50: "?0x50->0x60 (telemetry)",
    0x52: "PrintingHistory", 0x54: "RfidSuccessTimes", 0x58: "SoundSettings",
    0x80: "?0x80->0x81 (ready check)", 0x82: "PowerOff (undoc)",
    0x83: "PrintBitmapRowIndexed", 0x84: "PrintEmptyRow",
    0x85: "PrintBitmapRow", 0x86: "PrinterCheckLine",
    0x8B: "?0x8B->0x8C (ready check + arm)", 0x8E: "LabelPositioningCalibration",
    0x91: "FirmwareCrc", 0x92: "FirmwareCommit", 0x9B: "FirmwareChunk",
    0x9C: "FirmwareNoMoreChunks", 0xA3: "PrintStatus",
    0xA4: "?0xA4->0xB4 (static 150/120)", 0xA5: "PrinterStatusData",
    0xC1: "Connect", 0xC7: "?0xC7->0xC2 (login/connect variant)",
    0xDA: "CancelPrint", 0xDC: "Heartbeat", 0xE3: "PageEnd",
    0xF3: "PrintEnd", 0xF5: "StartFirmwareUpgrade",
}


def unpack(pl: bytes, src: int, out_len: int) -> tuple[bytes, int]:
    """Port of the LZ unpacker at VA 0x010222B0."""
    out = bytearray()
    i = src

    def rb() -> int:
        nonlocal i
        b = pl[i]
        i += 1
        return b

    while len(out) < out_len:
        flags = rb()
        n_lit = flags & 7
        if n_lit == 0:
            n_lit = rb()
        n_run = flags >> 4
        if n_run == 0:
            n_run = rb()
        for _ in range(max(n_lit - 1, 0)):
            out.append(rb())
        if flags & 0x08:
            back = rb()
            idx = len(out) - back
            for _ in range(n_run + 2):
                out.append(out[idx])
                idx += 1
        else:
            out.extend(b"\x00" * n_run)
    return bytes(out), i


def dispatch_table(pl: bytes) -> list[dict]:
    ram, _ = unpack(pl, COMPRESSED_SRC, RAM_LEN)
    off = TABLE_RAM - RAM_BASE
    out = []
    while off + 12 <= len(ram):
        op, fn, zero = struct.unpack_from("<III", ram, off)
        if op > 0xFF or not (fn & 1) or zero != 0:
            break
        out.append({"opcode": op, "handler": fn & ~1, "name": NAMES.get(op, "?")})
        off += 12
    return out


def main() -> None:
    fw = Path(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1] != "--json" else DEFAULT_FW
    table = dispatch_table(fw.read_bytes())
    if "--json" in sys.argv:
        print(json.dumps(table, indent=1))
        return
    print(f"{len(table)} supported opcodes (firmware {fw.name}):")
    for e in table:
        print(f"  0x{e['opcode']:02x}  {e['handler']:08x}  {e['name']}")


if __name__ == "__main__":
    main()
