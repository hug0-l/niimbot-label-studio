#!/usr/bin/env python3
"""NIIMBOT classic-SPP lab (Bluetooth serial, e.g. COM11 on Windows).

The printer exposes a Bluetooth Classic serial profile next to BLE; on Windows
it appears as a COM port once paired. Same packet format as BLE.

Examples:
  python spp_lab.py --port COM11 status
  python spp_lab.py --port COM11 info --type 0x08
  python spp_lab.py --port COM11 rfid
  python spp_lab.py --port COM11 print --image label.png --width 142 --dry-run
  python spp_lab.py --port COM11 print --image label.png --width 142
"""
from __future__ import annotations

import argparse
import sys
import threading
import time
from pathlib import Path

import serial

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from niimbot_frame import Frame, parse_one  # noqa: E402
from niimbot_lab import (  # noqa: E402
    hexs,
    load_rows,
    page_size_payload,
    print_start_payload,
    row_payload,
)

CONNECT = 0xC1
CONNECT_RESP = 0xC2
STATUS = 0xA5
STATUS_RESP = 0xB5
INFO = 0x40
RFID = 0x1A
RFID_RESP = 0x1B
DENSITY = 0x21
LABEL_TYPE = 0x23
PRINT_CLEAR = 0x20
PRINT_START = 0x01
PAGE_START = 0x03
PAGE_SIZE = 0x13
QUANTITY = 0x15
PAGE_END = 0xE3
PRINT_END = 0xF3
PRINT_STATUS = 0xA3

# request opcode -> response opcode (one-way commands are absent)
RESPONSES = {
    CONNECT: CONNECT_RESP,
    STATUS: STATUS_RESP,
    RFID: RFID_RESP,
    DENSITY: 0x31,
    LABEL_TYPE: 0x33,
    PRINT_CLEAR: 0x30,
    PRINT_START: 0x02,
    PAGE_START: 0x04,
    PAGE_SIZE: 0x14,
    PAGE_END: 0xE4,
    PRINT_END: 0xF4,
    PRINT_STATUS: 0xB3,
}


class SerialLink:
    """Frame-aware serial link with a background reader."""

    def __init__(self, port: str, baud: int = 115200):
        self.ser = serial.Serial(port, baud, timeout=0.2, write_timeout=2)
        self.buf = b""
        self.responses: dict[int, list[Frame]] = {}
        self.events: list[Frame] = []
        self.lock = threading.Lock()
        threading.Thread(target=self._read_loop, daemon=True).start()

    def _read_loop(self) -> None:
        while True:
            try:
                chunk = self.ser.read(4096)
            except Exception:  # noqa: BLE001 - port closed
                return
            if not chunk:
                continue
            self.buf += chunk
            while True:
                try:
                    frame, self.buf = parse_one(self.buf)
                except ValueError:
                    break
                with self.lock:
                    self.responses.setdefault(frame.cmd, []).append(frame)
                    self.events.append(frame)

    def write(self, data: bytes) -> None:
        self.ser.write(data)

    def one_way(self, cmd: int, data: bytes = b"") -> None:
        self.write(Frame(cmd, data, 0).to_bytes())

    def request(self, cmd: int, data: bytes = b"", timeout: float = 6.0,
                prefix: bytes = b"", expect: int | None = None) -> Frame:
        want = expect if expect is not None else RESPONSES.get(cmd, cmd)
        frame = Frame(cmd, data, 0, prefix=prefix)
        print(f"-> {hexs(frame.to_bytes())}")
        self.write(frame.to_bytes())
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            with self.lock:
                queue = self.responses.get(want)
                if queue:
                    resp = queue.pop(0)
                    print(f"<- cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")
                    return resp
            time.sleep(0.02)
        raise TimeoutError(f"no response for 0x{cmd:02x} (expected 0x{want:02x})")

    def close(self) -> None:
        self.ser.close()


def parse_status(data: bytes) -> dict:
    """Best-effort fields; the layout varies by model."""
    out: dict = {"raw": hexs(data)}
    if len(data) >= 8:
        out["cache"] = (data[0] << 8) | data[1]
        out["packet_size"] = (data[2] << 8) | data[3]
        out["port_field"] = (data[4] << 8) | data[5]
        out["max_send_size"] = (data[6] << 8) | data[7]
    if len(data) >= 13:
        n = data[11] * 100 + data[12]
        out["protocol_version_raw"] = n
        out["protocol_version"] = (
            3 if 204 <= n < 300 else 4 if 300 <= n < 302 else 5 if n >= 302 else 0
        )
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description="NIIMBOT classic-SPP lab")
    ap.add_argument("--port", default="COM11")
    ap.add_argument("--baud", type=int, default=115200)
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("status", help="connect + printer status")
    info = sub.add_parser("info", help="PrinterInfo query")
    info.add_argument("--type", type=lambda s: int(s, 0), default=0x08)
    sub.add_parser("rfid", help="read the paper RFID tag")

    pr = sub.add_parser("print", help="print an image or the built-in test label")
    pr.add_argument("--image")
    pr.add_argument("--width", type=int, default=142)
    pr.add_argument("--dither", action="store_true")
    pr.add_argument("--density", type=int, default=0)
    pr.add_argument("--label-type", type=lambda s: int(s, 0), default=0)
    pr.add_argument("--copies", type=int, default=1)
    pr.add_argument("--start-variant", type=int, default=7, choices=[1, 2, 7, 9])
    pr.add_argument("--page-size-variant", type=int, default=4, choices=[2, 4, 6])
    pr.add_argument("--count-mode", default="zero", choices=["zero", "total", "split"])
    pr.add_argument("--print-clear", action="store_true")
    pr.add_argument("--poll", type=int, default=20)
    pr.add_argument("--dry-run", action="store_true")

    args = ap.parse_args()
    link = SerialLink(args.port, args.baud)
    try:
        print("connect:", hexs(link.request(CONNECT, b"\x01", prefix=b"\x03").data))
        if args.cmd == "status":
            for key, value in parse_status(link.request(STATUS, b"\x01").data).items():
                print(f"{key}: {value}")
        elif args.cmd == "info":
            resp = link.request(INFO, bytes([args.type]), expect=INFO + args.type)
            print(f"type 0x{args.type:02x} -> cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")
        elif args.cmd == "rfid":
            resp = link.request(RFID, b"\x01")
            print("rfid raw:", hexs(resp.data))
        elif args.cmd == "print":
            rows = load_rows(args.image, args.width, args.dither)
            width = max(8, args.width)
            print(f"{len(rows)} rows x {width} px")
            if args.dry_run:
                print("PrintStart:", hexs(Frame(PRINT_START, print_start_payload(args.start_variant), 0).to_bytes()))
                print("SetPageSize:", hexs(Frame(PAGE_SIZE, page_size_payload(args.page_size_variant, len(rows), width, args.copies), 0).to_bytes()))
                return
            if args.density:
                link.request(DENSITY, bytes([args.density]))
            if args.label_type:
                link.request(LABEL_TYPE, bytes([args.label_type]))
            if args.print_clear:
                link.request(PRINT_CLEAR, b"\x01")
            link.request(PRINT_START, print_start_payload(args.start_variant, pages=1))
            link.request(PAGE_START, b"\x01")
            link.request(PAGE_SIZE, page_size_payload(args.page_size_variant, len(rows), width, args.copies))
            for i, row in enumerate(rows):
                link.one_way(0x85, row_payload(i, row, 1, args.count_mode))
                if i % 32 == 0:
                    time.sleep(0.02)
            link.request(PAGE_END, b"\x01")
            for _ in range(args.poll):
                resp = link.request(PRINT_END, b"\x01")
                if resp.data and resp.data[0] == 0x01:
                    print("print finished")
                    return
                status = link.request(PRINT_STATUS, b"\x01")
                print("  status:", hexs(status.data))
                time.sleep(0.5)
            print("still printing after poll limit")
    finally:
        link.close()


if __name__ == "__main__":
    main()
