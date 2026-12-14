#!/usr/bin/env python3
"""NIIMBOT packet codec, reconstructed from static evidence in the v6.7.2 app.

Framing (main variant), per local SDK class/field names
(com.gengcon.www.jcprintersdk.data.NiimbotSppPacket, printer.NiimbotFrame:
mHead/mCmd/mLength/mData/mEnd, data.DataCheck, util.RemoveHeadAndEndUtil)
and cross-checked against the public NIIMBOT community protocol docs:

    +------+------+------+------+-----------+------+------+------+
    | 0x55 | 0x55 | cmd  | len  | data[len] | bcc  | 0xAA | 0xAA |
    +------+------+------+------+-----------+------+------+------+

    bcc = cmd ^ len ^ data[0] ^ ... ^ data[len-1]

Variants:
  * 16-bit length (cmd | len:u16 BE | data | bcc) - used by 0x8d gray rows.
  * CRC32 firmware frame (cmd | chunk:u16 | len | data | crc32:u32 | tail).
  * Connect (0xC1) request is prefixed with an extra 0x03 before 0x55 0x55.

This file is an independent reimplementation for interoperability testing.
"""
from __future__ import annotations

import binascii
import struct
from dataclasses import dataclass, field

HEAD = b"\x55\x55"
TAIL = b"\xaa\xaa"


@dataclass
class Frame:
    cmd: int
    data: bytes
    bcc: int
    len16: bool = False
    prefix: bytes = b""
    raw: bytes = field(default=b"", repr=False)

    def to_bytes(self) -> bytes:
        n = len(self.data)
        if self.len16:
            body = bytes([self.cmd]) + struct.pack(">H", n) + self.data
        else:
            body = bytes([self.cmd, n]) + self.data
        bcc = 0
        for b in body:
            bcc ^= b
        return self.prefix + HEAD + body + bytes([bcc]) + TAIL


def bcc(body: bytes) -> int:
    v = 0
    for b in body:
        v ^= b
    return v


def parse_one(buf: bytes) -> tuple[Frame, bytes]:
    """Parse the first frame in buf. Returns (frame, remaining bytes).

    Raises ValueError if buf does not start with a valid frame.
    """
    prefix = b""
    i = buf.find(HEAD)
    if i < 0:
        raise ValueError("no 0x55 0x55 header")
    prefix = buf[:i]
    buf = buf[i:]
    if len(buf) < 5:
        raise ValueError("short frame")
    cmd = buf[2]
    # 16-bit length frames are only used by a few commands; prefer the 8-bit
    # interpretation when the resulting frame validates.
    n8 = buf[3]
    if len(buf) >= n8 + 7 and buf[n8 + 5:n8 + 7] == TAIL and buf[n8 + 4] == bcc(buf[2:n8 + 4]):
        f = Frame(cmd=cmd, data=buf[4:4 + n8], bcc=buf[n8 + 4], prefix=prefix,
                  raw=buf[:n8 + 7])
        return f, buf[n8 + 7:]
    if len(buf) >= 5:
        n16 = (buf[3] << 8) | buf[4]
        if len(buf) >= n16 + 8 and buf[n16 + 6:n16 + 8] == TAIL and buf[n16 + 5] == bcc(buf[2:n16 + 5]):
            f = Frame(cmd=cmd, data=buf[5:5 + n16], bcc=buf[n16 + 5], len16=True,
                      prefix=prefix, raw=buf[:n16 + 8])
            return f, buf[n16 + 8:]
    raise ValueError("checksum/tail mismatch")


def parse_firmware(buf: bytes) -> tuple[dict, bytes]:
    """Parse a CRC32 firmware frame: 55 55 cmd idx:u16 len data crc32:u32 aa aa."""
    i = buf.find(HEAD)
    if i < 0:
        raise ValueError("no header")
    buf = buf[i:]
    cmd = buf[2]
    idx = (buf[3] << 8) | buf[4]
    n = buf[5]
    if len(buf) < n + 12:
        raise ValueError("short firmware frame")
    data = buf[6:6 + n]
    crc = struct.unpack(">I", buf[6 + n:10 + n])[0]
    tail = buf[10 + n:12 + n]
    body = buf[2:6 + n]
    if tail != TAIL:
        raise ValueError("bad tail")
    if binascii.crc32(body) & 0xFFFFFFFF != crc:
        raise ValueError("bad crc32")
    return {"cmd": cmd, "index": idx, "data": data, "crc32": crc}, buf[12 + n:]


def selftest() -> None:
    # Publicly documented simple request (RfidInfo): 55 55 1a 01 01 1a aa aa
    f, rest = parse_one(bytes.fromhex("55551a01011aaaaa"))
    assert (f.cmd, f.data, f.bcc, rest) == (0x1A, b"\x01", 0x1A, b""), f
    # Publicly documented simple response (In_SetDensity): 55 55 31 01 01 31 aa aa
    f, _ = parse_one(bytes.fromhex("555531010131aaaa"))
    assert (f.cmd, f.data, f.bcc) == (0x31, b"\x01", 0x31)
    # Connect with 0x03 prefix: 03 55 55 c1 01 01 c1 aa aa
    f, _ = parse_one(bytes.fromhex("035555c10101c1aaaa"))
    assert f.prefix == b"\x03" and f.cmd == 0xC1 and f.bcc == 0xC1
    # 16-bit length grayscale row from public docs:
    # 55 55 8d 00 09 86 01 02 01 00 12 34 56 78 08 aa aa
    f, _ = parse_one(bytes.fromhex("55558d000986010201001234567808aaaa"))
    assert f.len16 and f.cmd == 0x8D and f.data == bytes.fromhex("860102010012345678") and f.bcc == 0x08
    # Round-trip build
    for cmd, data, len16 in ((0x1A, b"\x01", False), (0x8D, bytes.fromhex("860102010012345678"), True)):
        raw = Frame(cmd, data, 0, len16=len16).to_bytes()
        g, _ = parse_one(raw)
        assert (g.cmd, g.data, g.len16) == (cmd, data, len16)
    # Firmware CRC32 frame round-trip
    body = bytes([0x9B]) + struct.pack(">H", 7) + bytes([3]) + b"abc"
    fw = HEAD + body + struct.pack(">I", binascii.crc32(body) & 0xFFFFFFFF) + TAIL
    r, _ = parse_firmware(fw)
    assert r["cmd"] == 0x9B and r["index"] == 7 and r["data"] == b"abc"
    print("selftest OK: 6 vectors (XOR BCC, 16-bit length, 0x03 connect prefix, CRC32 firmware)")


if __name__ == "__main__":
    import sys
    if len(sys.argv) > 1 and sys.argv[1] == "--selftest":
        selftest()
    elif len(sys.argv) > 1:
        data = bytes.fromhex(sys.argv[1])
        f, rest = parse_one(data)
        print(f"cmd=0x{f.cmd:02x} len16={f.len16} data={f.data.hex()} bcc=0x{f.bcc:02x} remaining={rest.hex()}")
    else:
        print(__doc__)
