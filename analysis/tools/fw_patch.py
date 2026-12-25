#!/usr/bin/env python3
"""D11 Pro 4.28 firmware patch builder (offline, reproducible).

Builds a patched `D11_Pro_4.28.bin` for the R5 RFID consumable lock
(analysis/d11pro_rfid_r5.md 4 / 6): applies byte patches to the payload,
recomputes the payload CRC32 (header 0x08..0x0B) and the header CRC32
(0x18..0x1B over 0x00..0x17 with bytes 0x01..0x03 zeroed), and verifies the
result: valid container CRCs, diff limited to the expected file offsets, and a
Capstone disassembly of every patched site.

Container (little-endian), payload mapped at VA 0x01010000:

    0x00  u8   signature 0x18
    0x01  3    random bytes (zeroed for the header CRC)
    0x04  u32  payload length (file size - 0x1C)
    0x08  u32  CRC32 of the payload
    0x0C  u32  0
    0x10  u32  0
    0x14  u16  version (0x01AC = 4.28)
    0x16  u16  model   (0x0210 = 528, D11_H / D11_Pro family image)
    0x18  u32  CRC32 of 0x00..0x17 with bytes 0x01..0x03 zeroed
    0x1C  payload (file offset = 0x1C + VA - 0x01010000)

This tool never talks to a printer. Flashing is a separate, owner-gated step:

    cd rust
    cargo run -p niimbot-cli -- firmware --file ..\\local\\firmware\\<out>.bin --flash --port COM4 --force

Patch notes: the D11 Pro 4.28 error word lives at [0x207EC+0x14]; bit 19
(0x00080000, WriteRfidFail) maps to error code 0x14 in get_error_code()
(0x0101E03C -> 0x0101E054). PrintStart / SetPageSize / PrintQuantity /
PrinterCheckLine abort with 0xDB <code> when get_error_code() != 0.
Bit 19 is set in exactly three places (verified by scanning for the
`lsls rX, rX, #0x13` + `str rX, [rY, #0x14]` pattern in the 4.28 payload):

    0x0101F22E  verify failure (0x0101F1D8 after 3 failed 0x1024C3C reads)
    0x01027562  accounting 0x01027518: used > limit        (event 0x300E)
    0x01027646  history sync 0x0102758C: used > limit      (event 0x300D)

and cleared at 0x0101F16A (tag-ok) and 0x01024B40 (RFID reset).
"""
from __future__ import annotations

import argparse
import struct
import sys
import zlib
from pathlib import Path

BASE = 0x01010000
HEADER_LEN = 0x1C
EXPECTED_SIGNATURE = 0x18

# name -> patch definition. `va` is the payload VA, the file offset is
# HEADER_LEN + (va - BASE). `orig` must match the source image byte-for-byte.
PATCHES: dict[str, dict] = {
    "no_bit19_verify": {
        "va": 0x0101F22C,
        "orig": bytes.fromhex("11 43"),          # orrs r1, r2
        "new": bytes.fromhex("00 00"),           # nop
        "asm": "orrs r1, r2  ->  nop  (error word at [r0+0x14] stays unchanged)",
        "desc": "0x101F1D8 tag-verify failure: never set error-word bit 19 (WriteRfidFail 0x14)",
    },
    "no_bit19_account": {
        "va": 0x01027558,
        "orig": bytes.fromhex("09 48"),          # ldr r0, =0x207EC
        "new": bytes.fromhex("09 E0"),           # b 0x102756E (pop {r4,r5,r6,pc})
        "asm": "ldr r0, =0x207EC  ->  b 0x102756E (pop)",
        "desc": "0x1027518 accounting: used > limit no longer sets bit 19 (skips error word + 0x300E event)",
    },
    "no_bit19_sync": {
        "va": 0x0102763C,
        "orig": bytes.fromhex("08 48"),          # ldr r0, =0x207EC
        "new": bytes.fromhex("09 E0"),           # b 0x1027652 (pop {r3,r4,r5,r6,r7,pc})
        "asm": "ldr r0, =0x207EC  ->  b 0x1027652 (pop)",
        "desc": "0x102758C history sync: used > limit no longer sets bit 19 (skips error word + 0x300D event)",
    },
    "no_tag_writeback": {
        "va": 0x01024F76,
        "orig": bytes.fromhex("01 AD"),          # add r5, sp, #4
        "new": bytes.fromhex("19 E0"),           # b 0x1024FAC (mov r0, r4; r4 = 0)
        "asm": "add r5, sp, #4  ->  b 0x1024FAC (mov r0, r4 -> returns 0)",
        "desc": "0x1024EF4: skip TEA re-encrypt + write blocks 5-6 + readback (tag 'used' never written back)",
    },
    "ignore_errorword": {
        "va": 0x0101E03C,
        "orig": bytes.fromhex("10 B5 00 F0 09 F8"),  # push {r4,lr}; bl 0x101E054
        "new": bytes.fromhex("00 20 70 47 00 BF"),   # movs r0,#0; bx lr; nop
        "asm": "push {r4,lr}; bl 0x101E054  ->  movs r0,#0; bx lr; nop",
        "desc": "0x101E03C get_error_code(): always 0 (blanket bypass of ALL error-word checks, "
                "also masks cover-open / paper-out; NOT in the default preset)",
    },
}

PRESETS: dict[str, list[str]] = {
    # surgical RFID unlock + no tag write-back (default)
    "unlock": ["no_bit19_verify", "no_bit19_account", "no_bit19_sync", "no_tag_writeback"],
    # unlock plus the blanket error-word bypass
    "unlock_all": ["no_bit19_verify", "no_bit19_account", "no_bit19_sync", "no_tag_writeback",
                   "ignore_errorword"],
    "limit_only": ["no_bit19_account", "no_bit19_sync"],
    "nowrite": ["no_tag_writeback"],
    "errorword": ["ignore_errorword"],
}


def crc32(data: bytes) -> int:
    return zlib.crc32(data) & 0xFFFFFFFF


def header_crc(data: bytes) -> int:
    head = bytearray(data[:0x18])
    head[1:4] = b"\0\0\0"
    return crc32(bytes(head))


def va_to_file(va: int) -> int:
    return HEADER_LEN + (va - BASE)


def parse(data: bytes) -> dict:
    if len(data) < HEADER_LEN:
        raise ValueError("image shorter than the 0x1C-byte header")
    length, payload_crc, r1, r2 = struct.unpack_from("<IIII", data, 4)
    version, model, hcrc = struct.unpack_from("<HHI", data, 0x14)
    payload = data[HEADER_LEN:HEADER_LEN + length]
    return {
        "signature": data[0],
        "length": length,
        "payload_crc": payload_crc,
        "r1": r1,
        "r2": r2,
        "version": version,
        "model": model,
        "header_crc": hcrc,
        "header_crc_calc": header_crc(data),
        "payload_crc_calc": crc32(payload) if len(payload) == length else None,
        "size": len(data),
        "whole_crc": crc32(data),
    }


def validate(data: bytes) -> list[str]:
    """Return a list of problems (empty = a valid plain 0x18 image)."""
    info = parse(data)
    problems = []
    if info["signature"] != EXPECTED_SIGNATURE:
        problems.append(f"signature {info['signature']:#04x} != 0x18")
    if info["length"] != len(data) - HEADER_LEN:
        problems.append(f"declared payload length {info['length']} != {len(data) - HEADER_LEN}")
    if info["payload_crc_calc"] is None:
        problems.append("payload length out of range")
    elif info["payload_crc_calc"] != info["payload_crc"]:
        problems.append(f"payload CRC32 {info['payload_crc_calc']:#010x} != header {info['payload_crc']:#010x}")
    if info["header_crc_calc"] != info["header_crc"]:
        problems.append(f"header CRC32 {info['header_crc_calc']:#010x} != stored {info['header_crc']:#010x}")
    return problems


def build(src: bytes, patch_names: list[str], bump_version: bool = False) -> tuple[bytes, list[tuple[str, int]]]:
    problems = validate(src)
    if problems:
        raise SystemExit("source image is not a valid 0x18 container: " + "; ".join(problems))
    out = bytearray(src)
    applied: list[tuple[str, int]] = []
    seen: set[int] = set()
    for name in patch_names:
        if name not in PATCHES:
            raise SystemExit(f"unknown patch {name!r} (see `list`)")
        p = PATCHES[name]
        off = va_to_file(p["va"])
        if off in seen:
            continue
        cur = bytes(out[off:off + len(p["orig"])])
        if cur != p["orig"]:
            raise SystemExit(
                f"patch {name}: source bytes at VA {p['va']:#010x} (file {off:#06x}) are "
                f"{cur.hex(' ')} but expected {p['orig'].hex(' ')} — wrong firmware version?"
            )
        out[off:off + len(p["new"])] = p["new"]
        applied.append((name, off))
        seen.add(off)
    if bump_version:
        struct.pack_into("<H", out, 0x14, parse(src)["version"] + 1)
    # Recompute both CRCs: payload first, then the header (which covers 0x00..0x17).
    struct.pack_into("<I", out, 0x08, crc32(bytes(out[HEADER_LEN:])))
    struct.pack_into("<I", out, 0x18, header_crc(bytes(out)))
    return bytes(out), applied


def _disasm_at(va: int, code: bytes, count: int = 4) -> list[str]:
    try:
        from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs
    except Exception:  # capstone is optional
        return []
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    lines = []
    for ins in md.disasm(code, va):
        lines.append(f"{ins.address:#010x}: {ins.bytes.hex():<10} {ins.mnemonic} {ins.op_str}".rstrip())
        if len(lines) >= count:
            break
    return lines


def verify(orig: bytes, patched: bytes, applied: list[tuple[str, int]], bump_version: bool = False) -> bool:
    ok = True
    problems = validate(patched)
    if problems:
        ok = False
        print("FAIL  container validation: " + "; ".join(problems))
    else:
        print("ok    container CRCs valid (header + payload)")
    a, b = parse(orig), parse(patched)
    for key in ("signature", "length", "model", "r1", "r2"):
        if a[key] != b[key]:
            ok = False
            print(f"FAIL  header field {key} changed: {a[key]:#x} -> {b[key]:#x}")
    if bump_version:
        if b["version"] != a["version"] + 1:
            ok = False
            print(f"FAIL  version not bumped: {a['version']:#x} -> {b['version']:#x}")
        else:
            print(f"ok    version bumped {a['version']:#06x} -> {b['version']:#06x}")
    elif b["version"] != a["version"]:
        ok = False
        print(f"FAIL  version changed unexpectedly: {a['version']:#x} -> {b['version']:#x}")
    if a["size"] != b["size"]:
        ok = False
        print("FAIL  image size changed")
    for key in ("payload_crc", "header_crc"):
        print(f"info  {key}: {a[key]:#010x} -> {b[key]:#010x}")
    print(f"info  whole-file CRC32: {a['whole_crc']:#010x} -> {b['whole_crc']:#010x}")

    # Every patch must be present at its VA.
    for name, off in applied:
        p = PATCHES[name]
        cur = patched[off:off + len(p["new"])]
        if cur != p["new"]:
            ok = False
            print(f"FAIL  patch {name}: bytes at {off:#06x} are {cur.hex(' ')}")
            continue
        print(f"ok    {name} @ VA {p['va']:#010x} file {off:#06x}: {p['orig'].hex(' ')} -> {p['new'].hex(' ')}")
        print(f"      {p['asm']}")
        for line in _disasm_at(p["va"], patched[off:off + 16]):
            print(f"      disasm {line}")

    # Diff must be limited to the patch bytes + the CRC fields (+ version if bumped).
    allowed: set[int] = set()
    for _name, off in applied:
        p = PATCHES[_name]
        allowed.update(range(off, off + len(p["new"])))
    allowed.update(range(0x08, 0x0C))
    allowed.update(range(0x18, 0x1C))
    if bump_version:
        allowed.update(range(0x14, 0x16))
    diffs = [i for i in range(min(len(orig), len(patched))) if orig[i] != patched[i]]
    unexpected = [i for i in diffs if i not in allowed]
    if unexpected:
        ok = False
        print("FAIL  unexpected byte changes at " + ", ".join(hex(i) for i in unexpected[:20]))
    else:
        print(f"ok    diff limited to {len(diffs)} byte(s): {len(applied)} patch site(s) + CRC fields"
              + (" + version" if bump_version else ""))
    # Show the raw byte diff (compact runs).
    runs = []
    for i in diffs:
        if runs and i == runs[-1][-1] + 1:
            runs[-1].append(i)
        else:
            runs.append([i])
    for run in runs:
        s, e = run[0], run[-1] + 1
        print(f"diff  {s:#06x}..{e - 1:#06x}: {orig[s:e].hex(' ')} -> {patched[s:e].hex(' ')}")
    return ok


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("list", help="list patches and presets")

    bp = sub.add_parser("build", help="build a patched image and verify it")
    bp.add_argument("--in", dest="src", default="local/firmware/D11_Pro_4.28.bin")
    bp.add_argument("--out", dest="out", required=True)
    bp.add_argument("--preset", choices=sorted(PRESETS), default="unlock")
    bp.add_argument("--patch", action="append", default=[], help="extra patch name (repeatable)")
    bp.add_argument("--only", action="store_true", help="use only --patch entries, ignore the preset")
    bp.add_argument("--bump-version", action="store_true",
                    help="write version 4.29 (0x01AD) instead of 4.28, in case the printer refuses an equal-version flash")
    bp.add_argument("--no-verify", action="store_true")

    vp = sub.add_parser("verify", help="verify an existing patched image against the original")
    vp.add_argument("--orig", default="local/firmware/D11_Pro_4.28.bin")
    vp.add_argument("--image", required=True)
    vp.add_argument("--preset", choices=sorted(PRESETS), default="unlock")
    vp.add_argument("--patch", action="append", default=[])
    vp.add_argument("--only", action="store_true")
    vp.add_argument("--bump-version", action="store_true")

    args = ap.parse_args(argv)

    if args.cmd == "list":
        print("patches:")
        for name, p in PATCHES.items():
            print(f"  {name:18} VA {p['va']:#010x} file {va_to_file(p['va']):#06x}  {p['orig'].hex(' ')} -> {p['new'].hex(' ')}")
            print(f"  {'':18} {p['desc']}")
        print("presets:")
        for name, names in PRESETS.items():
            print(f"  {name:12} {' + '.join(names)}")
        return 0

    if args.cmd == "build":
        names = [] if args.only else list(PRESETS[args.preset])
        for n in args.patch:
            if n not in names:
                names.append(n)
        if not names:
            raise SystemExit("no patches selected")
        src = Path(args.src).read_bytes()
        out, applied = build(src, names, bump_version=args.bump_version)
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_bytes(out)
        print(f"wrote {args.out} ({len(out)} bytes); patches: {', '.join(n for n, _ in applied)}")
        print(f"source whole-file CRC32 {parse(src)['whole_crc']:#010x} -> {parse(out)['whole_crc']:#010x}")
        if args.no_verify:
            return 0
        return 0 if verify(src, out, applied, bump_version=args.bump_version) else 1

    if args.cmd == "verify":
        names = [] if args.only else list(PRESETS[args.preset])
        for n in args.patch:
            if n not in names:
                names.append(n)
        src = Path(args.orig).read_bytes()
        img = Path(args.image).read_bytes()
        applied = [(n, va_to_file(PATCHES[n]["va"])) for n in names]
        return 0 if verify(src, img, applied, bump_version=args.bump_version) else 1

    return 2


if __name__ == "__main__":
    sys.exit(main())
