#!/usr/bin/env python3
"""One-off pull of an official NIIMBOT firmware image (no telemetry).

The NIIMBOT app posts the printer's machine name and current firmware version
to its public firmware-check endpoint. When a newer image exists the response
contains a download URL under oss-print.niimbot.com. This script performs that
single request, downloads the returned image into local/firmware/ (git
ignored), and validates the 0x18 firmware header and CRC32s.

Usage:
  python analysis/lab/pull_firmware.py                       # D11_Pro, 4.27
  python analysis/lab/pull_firmware.py --machine D11_H --version 4.27
  python analysis/lab/pull_firmware.py --no-download         # metadata only

Firmware files are model/version specific; flashing the wrong image can brick
the printer. This tool only downloads and validates; it never flashes.
"""
from __future__ import annotations

import argparse
import json
import struct
import urllib.request
import zlib
from pathlib import Path

API_URL = "https://print.niimbot.com/api/firmware/machineCascadeDetail"
HEADERS = {
    "Content-Type": "application/json",
    "niimbot-user-agent": "AppVersionName/999.0.0",
}
OUT_DIR = Path(__file__).resolve().parents[2] / "local" / "firmware"


def fetch_metadata(machine: str, version: str) -> dict:
    body = json.dumps({"machineName": machine, "firmVersion": version}).encode()
    request = urllib.request.Request(API_URL, data=body, headers=HEADERS, method="POST")
    with urllib.request.urlopen(request, timeout=15) as response:
        return json.load(response)


def validate_image(data: bytes) -> dict:
    if len(data) < 0x1C or data[0] != 0x18:
        raise ValueError("not a 0x18 firmware image")
    length, payload_crc, _r1, _r2 = struct.unpack_from("<IIII", data, 4)
    version, model, header_crc = struct.unpack_from("<HHI", data, 20)
    head = bytearray(data[:24])
    head[1:4] = b"\0\0\0"
    header_ok = (zlib.crc32(bytes(head)) & 0xFFFFFFFF) == header_crc
    payload = data[0x1C : 0x1C + length]
    payload_ok = len(payload) == length and (zlib.crc32(payload) & 0xFFFFFFFF) == payload_crc
    return {
        "size": len(data),
        "payload_len": length,
        "version": version,
        "model_hex": hex(model),
        "model": model,
        "header_crc_ok": header_ok,
        "payload_crc_ok": payload_ok,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--machine", default="D11_Pro")
    parser.add_argument("--version", default="4.27")
    parser.add_argument("--no-download", action="store_true")
    args = parser.parse_args()

    response = fetch_metadata(args.machine, args.version)
    data = response.get("data") or {}
    print(json.dumps(data, ensure_ascii=False, indent=2))
    if args.no_download or not data.get("url"):
        return

    url = data["url"]
    request = urllib.request.Request(
        url, headers={"niimbot-user-agent": HEADERS["niimbot-user-agent"]}
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        blob = response.read()
    info = validate_image(blob)

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    stem = f"{data.get('hardwareName', args.machine)}_{data.get('version', 'unknown')}"
    path = OUT_DIR / f"{stem}.bin"
    path.write_bytes(blob)
    path.with_suffix(".bin.txt").write_text(
        f"Version: {data.get('version', '')}\n"
        f"Hardware: {data.get('hardwareName', '')}\n"
        f"Description: {data.get('description', '')}\n"
        f"URL: {url}\n",
        encoding="utf-8",
    )
    print(f"saved {path} ({len(blob)} bytes)")
    print(f"validation: {info}")
    if not (info["header_crc_ok"] and info["payload_crc_ok"]):
        raise SystemExit("firmware CRC validation failed")


if __name__ == "__main__":
    main()
