#!/usr/bin/env python3
"""NIIMBOT NTAG213 label-tag payload tool (D11 Pro / D11, TEA + CRC32).

The printer's roll tag holds a 120-byte (0x78) payload in pages 5..34,
TEA-ECB encrypted in 8-byte blocks with the key at RAM 0x207A8:

    k0 = 0x0000CCA1, k1 = 0x000072B7, k2 = 0x00006758, k3 = 0x000065C9

(NTAG213 PWD_AUTH password 0x12345678, PACK 0x5555).  Decrypted layout
(see analysis/d11pro_rfid_r5.md and the NIIMBOT wiki):

    0x00..0x01  reserved
    0x02..0x03  used count (u16 LE)      <- the "RFID lock" counter
    0x04..0x07  CRC32(payload[0x00..0x03]) (u32 LE)
    0x08..0x0e  UUID (0x88 + UID[0..5]) + 0x0f
    0x10..0x1f  serial (ASCII, 0-terminated)
    0x28..0x34  barcode (ASCII)
    0x42..0x43  limit (u16 LE)
    0x44        paper type
    0x45        density
    0x46..0x59  paper name (ASCII)
    0x5a        width mm
    0x5b        height mm
    0x5c        print limit
    0x5f        gap mm
    0x74..0x77  CRC32(payload[0x08..0x73]) (u32 LE)

Usage:
  python analysis/tools/rfid_tag_tool.py decrypt <240-hex>     # raw pages 5..34 (encrypted)
  python analysis/tools/rfid_tag_tool.py encrypt <240-hex>     # plaintext 120 bytes -> ciphertext
  python analysis/tools/rfid_tag_tool.py show <240-hex>        # decrypt + print fields
  python analysis/tools/rfid_tag_tool.py reset <240-hex> [used] # decrypt, set used, re-CRC, encrypt
  python analysis/tools/rfid_tag_tool.py make <used> <limit> <type> <serial> <barcode> <uuidhex>
"""
from __future__ import annotations

import struct
import sys
import zlib

DELTA = 0x9E3779B9
KEY = (0x0000CCA1, 0x000072B7, 0x00006758, 0x000065C9)


def _tea_encrypt_block(block: bytes) -> bytes:
    v0, v1 = struct.unpack("<II", block)
    s = 0
    for _ in range(32):
        s = (s + DELTA) & 0xFFFFFFFF
        v0 = (v0 + (((v1 << 4) + KEY[0]) ^ (v1 + s) ^ ((v1 >> 5) + KEY[1]))) & 0xFFFFFFFF
        v1 = (v1 + (((v0 << 4) + KEY[2]) ^ (v0 + s) ^ ((v0 >> 5) + KEY[3]))) & 0xFFFFFFFF
    return struct.pack("<II", v0, v1)


def _tea_decrypt_block(block: bytes) -> bytes:
    v0, v1 = struct.unpack("<II", block)
    s = (DELTA * 32) & 0xFFFFFFFF
    for _ in range(32):
        v1 = (v1 - (((v0 << 4) + KEY[2]) ^ (v0 + s) ^ ((v0 >> 5) + KEY[3]))) & 0xFFFFFFFF
        v0 = (v0 - (((v1 << 4) + KEY[0]) ^ (v1 + s) ^ ((v1 >> 5) + KEY[1]))) & 0xFFFFFFFF
        s = (s - DELTA) & 0xFFFFFFFF
    return struct.pack("<II", v0, v1)


def encrypt(payload: bytes) -> bytes:
    assert len(payload) == 0x78
    return b"".join(_tea_encrypt_block(payload[i:i + 8]) for i in range(0, 0x78, 8))


def decrypt(cipher: bytes) -> bytes:
    assert len(cipher) == 0x78
    return b"".join(_tea_decrypt_block(cipher[i:i + 8]) for i in range(0, 0x78, 8))


def crc32(b: bytes) -> int:
    return zlib.crc32(b) & 0xFFFFFFFF


def check(payload: bytes) -> tuple[bool, bool]:
    c1 = crc32(payload[0x00:0x04])
    c2 = crc32(payload[0x08:0x74])
    return c1 == struct.unpack_from("<I", payload, 0x04)[0], c2 == struct.unpack_from("<I", payload, 0x74)[0]


def fix_crc(payload: bytearray) -> None:
    struct.pack_into("<I", payload, 0x04, crc32(bytes(payload[0x00:0x04])))
    struct.pack_into("<I", payload, 0x74, crc32(bytes(payload[0x08:0x74])))


def cstr(b: bytes) -> str:
    return b.split(b"\0", 1)[0].decode("ascii", "replace")


def show(payload: bytes) -> None:
    used, = struct.unpack_from("<H", payload, 0x02)
    limit, = struct.unpack_from("<H", payload, 0x42)
    ok1, ok2 = check(payload)
    print(f"used={used} limit={limit} type={payload[0x44]} density={payload[0x45]}")
    print(f"uuid={payload[0x08:0x10].hex(' ')}")
    print(f"serial={cstr(payload[0x10:0x20])!r} barcode={cstr(payload[0x28:0x35])!r}")
    print(f"paper={cstr(payload[0x46:0x5a])!r} width={payload[0x5a]} height={payload[0x5b]} "
          f"print_limit={payload[0x5c]} gap={payload[0x5f]}")
    print(f"crc1_ok={ok1} crc2_ok={ok2} crc1=0x{struct.unpack_from('<I', payload, 4)[0]:08x} "
          f"crc2=0x{struct.unpack_from('<I', payload, 0x74)[0]:08x}")
    print("raw:", payload.hex())


def make(used: int, limit: int, ptype: int, serial: str, barcode: str, uuid_hex: str) -> bytes:
    p = bytearray(0x78)
    struct.pack_into("<H", p, 0x02, used)
    u = bytes.fromhex(uuid_hex.replace(" ", ""))
    p[0x08:0x08 + len(u[:8])] = u[:8]
    p[0x0f] = 0x80
    s = serial.encode()[:15]
    p[0x10:0x10 + len(s)] = s
    b = barcode.encode()[:12]
    p[0x28:0x28 + len(b)] = b
    struct.pack_into("<H", p, 0x42, limit)
    p[0x44] = ptype
    p[0x45] = 3
    name = b"T14x40"
    p[0x46:0x46 + len(name)] = name
    p[0x5a] = 14
    p[0x5b] = 40
    p[0x5c] = 0
    p[0x5f] = 2
    fix_crc(p)
    return bytes(p)


def main() -> None:
    if len(sys.argv) < 3:
        print(__doc__)
        return
    cmd = sys.argv[1]
    if cmd == "make":
        used, limit, ptype = int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
        serial, barcode, uuid = sys.argv[5], sys.argv[6], sys.argv[7]
        p = make(used, limit, ptype, serial, barcode, uuid)
        show(p)
        print("encrypted:", encrypt(p).hex())
        return
    raw = bytes.fromhex(sys.argv[2].replace(" ", ""))
    if len(raw) != 0x78:
        raise SystemExit(f"need 120 bytes (240 hex), got {len(raw)}")
    if cmd == "decrypt":
        p = decrypt(raw)
        print(p.hex())
        show(p)
    elif cmd == "encrypt":
        print(encrypt(raw).hex())
    elif cmd == "show":
        show(decrypt(raw))
    elif cmd == "reset":
        used = int(sys.argv[3]) if len(sys.argv) > 3 else 0
        p = bytearray(decrypt(raw))
        print(f"old used={struct.unpack_from('<H', p, 2)[0]}")
        struct.pack_into("<H", p, 0x02, used)
        if "--new-uuid" in sys.argv:
            p[0x0f] ^= 0x01
            print(f"uuid flipped -> {p[0x08:0x10].hex(' ')} (new printer history record)")
        fix_crc(p)
        show(bytes(p))
        print("new encrypted pages 5..34:", encrypt(bytes(p)).hex())
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
