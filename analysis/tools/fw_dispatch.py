#!/usr/bin/env python3
"""D11 Pro 4.28 firmware command dispatch table extractor.

The firmware's RAM initial image is stored compressed at VA 0x01033F8C and is
unpacked by 0x01011356 (init record at 0x01033F6C: src=0x01033F8C,
dst=0x00020004, len=0x7C4).  The unpacked image contains the protocol handler
table:

    RAM 0x000203C8  -> table pointer (0x00020188)
    RAM 0x000203CC  -> entry count   (0x2F = 47)
    entry (12 bytes): u16 opcode, u16 pad, u32 handler|1, u32 0

0x0101C8E0 fills the 256-byte opcode->index array at RAM 0x000203D0 from this
table at boot; 0x0101570C dispatches a received frame by that index.

Usage: python analysis/tools/fw_dispatch.py [firmware.bin] [--json]
"""
from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FW = ROOT / "local" / "firmware" / "D11_Pro_4.28.bin"
BASE = 0x01010000
HEADER = 0x1C
COMPRESSED_SRC = 0x23F8C   # payload offset of VA 0x01033F8C
RAM_BASE = 0x20004
RAM_LEN = 0x7C4
TABLE_PTR_RAM = 0x203C8
TABLE_COUNT_RAM = 0x203CC

NAMES = {
    0x01: "PrintStart", 0x03: "PageStart", 0x05: "PrinterLog", 0x07: "PrinterConfig2",
    0x09: "GetKeyFunction", 0x0B: "AntiFake", 0x13: "SetPageSize", 0x15: "PrintQuantity",
    0x1A: "RfidInfo", 0x20: "PrintClear", 0x21: "SetDensity", 0x23: "SetLabelType",
    0x27: "SetAutoShutdownTime", 0x28: "PrinterReset", 0x40: "PrinterInfo",
    0x50: "?0x50->0x60 (undoc, 8-byte state)", 0x52: "PrintingHistory",
    0x54: "RfidSuccessTimes", 0x58: "SoundSettings", 0x59: "GetPaperInfo (stub 00 24 00 24)",
    0x5A: "PrintTestPage (stub, uninit byte)", 0x80: "?0x80->0x81 (undoc state query)",
    0x82: "PowerOff (undoc, plays power_off_song)", 0x83: "PrintBitmapRowIndexed",
    0x84: "PrintEmptyRow", 0x85: "PrintBitmapRow", 0x86: "PrinterCheckLine",
    0x8A: "PrintBitmapRowDoubleColor", 0x8B: "?0x8B->0x8C (undoc state query)",
    0x8D: "PrintBitmapRowGray", 0x8E: "LabelPositioningCalibration",
    0x91: "FirmwareCrc", 0x92: "FirmwareCommit", 0x9B: "FirmwareChunk",
    0x9C: "FirmwareNoMoreChunks", 0xA3: "PrintStatus", 0xA4: "?0xA4->0xB4 (undoc, 00DC/0078)",
    0xA5: "PrinterStatusData", 0xA6: "Pause", 0xAF: "GetPrinterCapabilities",
    0xC1: "Connect", 0xC3: "PrinterFree", 0xDA: "CancelPrint",
    0xDC: "Heartbeat", 0xE3: "PageEnd", 0xF3: "PrintEnd", 0xF5: "StartFirmwareUpgrade",
}


def unpack(pl: bytes, src: int, out_len: int) -> tuple[bytes, int]:
    """Port of the IAR-style unpacker at VA 0x01011356."""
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
            out.append(pl[i])
            i += 1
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
    ptr = struct.unpack_from("<I", ram, TABLE_PTR_RAM - RAM_BASE)[0]
    count = struct.unpack_from("<I", ram, TABLE_COUNT_RAM - RAM_BASE)[0]
    off = ptr - RAM_BASE
    out = []
    for n in range(count):
        op, pad, fn, zero = struct.unpack_from("<HHII", ram, off + n * 12)
        out.append({"opcode": op, "handler": fn & ~1, "name": NAMES.get(op, "?")})
    return out


def main() -> None:
    fw = Path(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1] != "--json" else DEFAULT_FW
    pl = fw.read_bytes()[HEADER:]
    table = dispatch_table(pl)
    if "--json" in sys.argv:
        print(json.dumps(table, indent=1))
        return
    print(f"{len(table)} supported opcodes (firmware {fw.name}):")
    for e in sorted(table, key=lambda x: x["opcode"]):
        print(f"  0x{e['opcode']:02x}  {e['handler']:08x}  {e['name']}")
    supported = {e["opcode"] for e in table}
    documented = {0x01, 0x03, 0x05, 0x07, 0x09, 0x0B, 0x0D, 0x0F, 0x13, 0x15, 0x17, 0x19,
                  0x1A, 0x1C, 0x20, 0x21, 0x22, 0x23, 0x26, 0x27, 0x28, 0x2C, 0x2D, 0x2E,
                  0x2F, 0x40, 0x52, 0x54, 0x58, 0x59, 0x5A, 0x5C, 0x70, 0x83, 0x84, 0x85,
                  0x86, 0x87, 0x8A, 0x8D, 0x8E, 0xA1, 0xA2, 0xA3, 0xA5, 0xA6, 0xA7, 0xAF,
                  0xC1, 0xC3, 0xDA, 0xDC, 0xE3, 0xF3, 0xF5}
    print("documented but NOT in this firmware's table:",
          ", ".join(f"0x{x:02x}" for x in sorted(documented - supported)))


if __name__ == "__main__":
    main()
