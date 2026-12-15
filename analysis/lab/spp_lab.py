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

Verified on the D11 Pro (protocol v5, COM11):
  python spp_lab.py --port COM11 print --width 144 --page-rows 472 \
      --density 3 --label-type 1 --start-variant 9 --page-size-variant 13 \
      --no-page-start --status-first --count-mode split --row-delay 0.01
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
    QUANTITY: 0x16,
    PAGE_END: 0xE4,
    PRINT_END: 0xF4,
    PRINT_STATUS: 0xB3,
    0x2C: 0x3C,
    0xC3: 0xC4,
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
        out["unverified_cache"] = (data[0] << 8) | data[1]
        out["unverified_packet_size"] = (data[2] << 8) | data[3]
        out["unverified_port_field"] = (data[4] << 8) | data[5]
        out["unverified_max_send_size"] = (data[6] << 8) | data[7]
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

    raw = sub.add_parser("raw", help="send one raw command")
    raw.add_argument("--opcode", type=lambda s: int(s, 0), required=True)
    raw.add_argument("--data", default="", help="hex payload")
    raw.add_argument("--expect", type=lambda s: int(s, 0), default=None)

    pr = sub.add_parser("print", help="print an image or the built-in test label")
    pr.add_argument("--image")
    pr.add_argument("--width", type=int, default=142)
    pr.add_argument("--dither", action="store_true")
    pr.add_argument("--density", type=int, default=0)
    pr.add_argument("--label-type", type=lambda s: int(s, 0), default=0)
    pr.add_argument("--print-mode", type=lambda s: int(s, 0), default=0,
                    help="0x2c: 1 thermal, 2 heat transfer")
    pr.add_argument("--copies", type=int, default=1)
    pr.add_argument("--start-variant", type=int, default=7, choices=[1, 2, 7, 9])
    pr.add_argument("--page-size-variant", type=int, default=4, choices=[2, 4, 6, 13])
    pr.add_argument("--count-mode", default="zero", choices=["zero", "total", "split"])
    pr.add_argument("--print-clear", action="store_true")
    pr.add_argument("--no-page-start", action="store_true")
    pr.add_argument("--status-first", action="store_true",
                    help="send PrintStatus one-way before SetPageSize (D110M_V4 task)")
    pr.add_argument("--send-all", type=int, default=0, help="13-byte PageSize sendAll flag")
    pr.add_argument("--no-heartbeat", action="store_true")
    pr.add_argument("--no-free", action="store_true")
    pr.add_argument("--solid-rows", type=int, default=0,
                    help="print a solid black block of N rows instead of an image")
    pr.add_argument("--page-rows", type=int, default=0,
                    help="pad the page with blank rows up to N rows")
    pr.add_argument("--quantity", type=int, default=0,
                    help="send PrintQuantity before the rows (D110 task)")
    pr.add_argument("--row-delay", type=float, default=0.0,
                    help="seconds to wait after every row (printer packet interval)")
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
        elif args.cmd == "raw":
            data = bytes.fromhex(args.data.replace(" ", "")) if args.data else b""
            if args.expect is not None:
                resp = link.request(args.opcode, data, expect=args.expect)
                print(f"response: cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")
            else:
                link.one_way(args.opcode, data)
                time.sleep(0.5)
                with link.lock:
                    frames = list(link.events)
                for frame in frames:
                    print(f"event: cmd=0x{frame.cmd:02x} data={hexs(frame.data)}")
        elif args.cmd == "print":
            width = max(8, args.width)
            if args.solid_rows:
                rows = [b"\xff" * ((width + 7) // 8)] * args.solid_rows
            else:
                rows = load_rows(args.image, args.width, args.dither)
            if args.page_rows > len(rows):
                rows += [bytes((width + 7) // 8)] * (args.page_rows - len(rows))
            print(f"{len(rows)} rows x {width} px")
            if args.page_size_variant == 13:
                size_data = (len(rows).to_bytes(2, "big") + width.to_bytes(2, "big")
                             + args.copies.to_bytes(2, "big") + (0).to_bytes(2, "big")
                             + b"\x00\x00" + bytes([args.send_all]) + (0).to_bytes(2, "big"))
            else:
                size_data = page_size_payload(args.page_size_variant, len(rows), width, args.copies)
            if args.dry_run:
                print("PrintStart:", hexs(Frame(PRINT_START, print_start_payload(args.start_variant), 0).to_bytes()))
                print("SetPageSize:", hexs(Frame(PAGE_SIZE, size_data, 0).to_bytes()))
                return
            if args.density:
                link.request(DENSITY, bytes([args.density]))
            if args.label_type:
                link.request(LABEL_TYPE, bytes([args.label_type]))
            if args.print_mode:
                link.one_way(0x2C, bytes([args.print_mode]))
                time.sleep(0.2)
            if args.print_clear:
                link.request(PRINT_CLEAR, b"\x01")
            link.request(PRINT_START, print_start_payload(args.start_variant, pages=1))
            if not args.no_page_start:
                link.request(PAGE_START, b"\x01")
            if args.status_first:
                link.one_way(PRINT_STATUS, b"\x01")
            link.request(PAGE_SIZE, size_data)
            if args.quantity:
                link.request(QUANTITY, args.quantity.to_bytes(2, "big"))
            for i, row in enumerate(rows):
                link.one_way(0x85, row_payload(i, row, 1, args.count_mode))
                if args.row_delay:
                    time.sleep(args.row_delay)
                elif i % 32 == 0:
                    time.sleep(0.02)
            link.request(PAGE_END, b"\x01")
            # D110M_V4: poll status until print and feed reach 100%, then PrintEnd.
            for _ in range(args.poll):
                try:
                    st = link.request(PRINT_STATUS, b"\x01", timeout=2)
                except TimeoutError:
                    print("  status: no response")
                    break
                data = st.data
                print("  status:", hexs(data))
                # Completion needs the completed-page counter, not just the
                # percentages: right after PageEnd the printer still reports
                # its idle state (page 0, print 100, feed 100) before the page
                # starts, and PrintEnd at that moment aborts the job.
                page = (data[0] << 8) | data[1] if len(data) >= 2 else 0
                if len(data) >= 4 and page >= 1 and data[2] == 100 and data[3] == 100:
                    break
                time.sleep(0.5)
            resp = link.request(PRINT_END, b"\x01")
            print("print end:", hexs(resp.data))
            if not args.no_heartbeat:
                link.one_way(0xDC, b"\x01")
                time.sleep(0.1)
            if not args.no_free:
                link.request(0xC3, b"\x01")
            print("print finished")
    finally:
        link.close()


if __name__ == "__main__":
    main()
