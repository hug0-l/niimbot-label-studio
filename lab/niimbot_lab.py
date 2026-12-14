#!/usr/bin/env python3
"""NIIMBOT BLE packet lab (bleak) - bring-up tool for the D11 Pro and friends.

Interoperability research on hardware owned by the researcher. Opcodes and
payload layouts follow the NIIMBOT Community Wiki
(https://printers.niim.blue/interfacing/proto/) and the frame codec in
../analysis/niimbot_frame.py, which was reconstructed from the v6.7.2 app.

Examples (Windows / macOS):

    python niimbot_lab.py scan
    python niimbot_lab.py status --address <BLE-ADDR>
    python niimbot_lab.py info --address <BLE-ADDR> --type 0x08
    python niimbot_lab.py print --address <BLE-ADDR>            # built-in test label
    python niimbot_lab.py print --address <BLE-ADDR> --image label.png --dry-run
    python niimbot_lab.py raw --address <BLE-ADDR> --cmd 0xa5 --data 01

Model-specific variants (PrintStart 1/2/7/9 bytes, SetPageSize 2/4/6/9 bytes)
are exposed as flags; defaults target a modern D-series printer.
"""
from __future__ import annotations

import argparse
import asyncio
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "analysis"))
from niimbot_frame import Frame, parse_one  # noqa: E402

from bleak import BleakClient, BleakScanner  # noqa: E402
from PIL import Image, ImageDraw  # noqa: E402

# Public GATT pair for NIIMBOT BLE models (model-dependent; used as fallback).
KNOWN_CHAR = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f"

# Opcodes (wiki "List of packet commands").
CMD_PRINT_START = 0x01
CMD_PAGE_START = 0x03
CMD_PRINTER_INFO = 0x40
CMD_RFID_INFO = 0x1A
CMD_SET_DENSITY = 0x21
CMD_SET_SPEED = 0x22
CMD_SET_LABEL_TYPE = 0x23
CMD_PRINT_QUANTITY = 0x15
CMD_SET_PAGE_SIZE = 0x13
CMD_PRINT_ROW = 0x85
CMD_PRINT_EMPTY_ROW = 0x84
CMD_PAGE_END = 0xE3
CMD_PRINT_END = 0xF3
CMD_PRINT_STATUS = 0xA3
CMD_STATUS_DATA = 0xA5
CMD_HEARTBEAT = 0xDC
CMD_CONNECT = 0xC1

# request opcode -> accepted response opcode(s)
RESPONSES = {
    CMD_CONNECT: {0xC2},
    CMD_PRINT_START: {0x02},
    CMD_PAGE_START: {0x04},
    CMD_PRINTER_INFO: set(range(0x41, 0x50)),
    CMD_RFID_INFO: {0x1B},
    CMD_SET_DENSITY: {0x31},
    CMD_SET_SPEED: {0x32},
    CMD_SET_LABEL_TYPE: {0x33},
    CMD_PRINT_QUANTITY: {0x16},
    CMD_SET_PAGE_SIZE: {0x14},
    CMD_PAGE_END: {0xE4},
    CMD_PRINT_END: {0xF4},
    CMD_PRINT_STATUS: {0xB3},
    CMD_STATUS_DATA: {0xB5},
    CMD_HEARTBEAT: {0xDD, 0xDE, 0xDF, 0xD9},
}


def hexs(b: bytes) -> str:
    return " ".join(f"{x:02x}" for x in b)


# ---------------------------------------------------------------------------
# image -> 1-bit rows
# ---------------------------------------------------------------------------

def make_test_image(width: int = 384, height: int = 160) -> Image.Image:
    img = Image.new("L", (width, height), 255)
    d = ImageDraw.Draw(img)
    d.rectangle([4, 4, width - 5, height - 5], outline=0, width=2)
    d.text((16, 20), "NIIMBOT TEST", fill=0)
    d.text((16, 50), time.strftime("%Y-%m-%d %H:%M:%S"), fill=0)
    d.text((16, 80), "bleak packet lab", fill=0)
    for x in range(16, width - 16, 8):
        d.line([x, 120, x, 130], fill=0)
    return img


def load_rows(path: str | None, width: int, dither: bool) -> list[bytes]:
    """Return rows of packed 1-bit pixels (MSB first, 1 = black)."""
    if path:
        img = Image.open(path)
    else:
        img = make_test_image(width)
    img = img.convert("L")
    # keep the requested width; PIL pads each packed row to a whole byte
    w = max(8, width)
    if img.width != w:
        h = max(1, round(img.height * w / img.width))
        img = img.resize((w, h), Image.LANCZOS)
    mode = "1"
    if dither:
        img = img.convert(mode, dither=Image.Dither.FLOYDSTEINBERG)
    else:
        img = img.point(lambda p: 255 if p >= 128 else 0).convert(mode)
    rows = []
    data = img.tobytes()  # packed, 1 bit per pixel, MSB first
    stride = (w + 7) // 8
    for y in range(img.height):
        row = data[y * stride:(y + 1) * stride]
        # PIL mode "1": bit 1 = white. The printer wants 1 = black dot.
        rows.append(bytes(b ^ 0xFF for b in row))
    return rows


# ---------------------------------------------------------------------------
# BLE printer session
# ---------------------------------------------------------------------------

class Printer:
    def __init__(self, client: BleakClient, mtu: int = 244, verbose: bool = True):
        self.client = client
        self.mtu = mtu
        self.verbose = verbose
        self.char = None
        self._buf = b""
        self._waiters: dict[int, asyncio.Future] = {}
        self._unsolicited: asyncio.Queue = asyncio.Queue()

    async def open(self) -> None:
        await self.client.connect()
        # find a characteristic with NOTIFY + WRITE_NO_RESPONSE
        for service in self.client.services:
            for char in service.characteristics:
                props = set(char.properties)
                if "notify" in props and "write-without-response" in props:
                    self.char = char
                    break
            if self.char:
                break
        if self.char is None:
            self.char = self.client.services.get_characteristic(KNOWN_CHAR)
        if self.char is None:
            raise SystemExit("no NOTIFY + WRITE_NO_RESPONSE characteristic found")
        if self.verbose:
            print(f"using characteristic {self.char.uuid} ({self.char.properties})")
        await self.client.start_notify(self.char, self._on_notify)

    async def close(self) -> None:
        try:
            await self.client.stop_notify(self.char)
        except Exception:
            pass
        await self.client.disconnect()

    def _on_notify(self, _char, data: bytearray) -> None:
        self._buf += bytes(data)
        while True:
            try:
                f, self._buf = parse_one(self._buf)
            except ValueError as e:
                if str(e) == "short frame":
                    return
                if self.verbose:
                    print(f"! bad frame data {hexs(self._buf[:16])} ({e})")
                self._buf = b""
                return
            waiter = self._waiters.pop(f.cmd, None)
            if waiter is not None and not waiter.done():
                waiter.set_result(f)
            else:
                self._unsolicited.put_nowait(f)
                if self.verbose:
                    print(f"<- unsolicited cmd=0x{f.cmd:02x} data={hexs(f.data)}")

    async def _write(self, frame: Frame) -> None:
        raw = frame.to_bytes()
        for i in range(0, len(raw), self.mtu):
            await self.client.write_gatt_char(self.char, raw[i:i + self.mtu], response=False)
            await asyncio.sleep(0.01)

    async def request(self, cmd: int, data: bytes = b"", timeout: float = 6.0,
                      prefix: bytes = b"") -> Frame:
        fut = asyncio.get_running_loop().create_future()
        self._waiters[cmd] = fut
        f = Frame(cmd, data, 0, prefix=prefix)
        if self.verbose:
            print(f"-> {hexs(f.to_bytes())}")
        await self._write(f)
        try:
            resp = await asyncio.wait_for(fut, timeout)
        except asyncio.TimeoutError:
            self._waiters.pop(cmd, None)
            raise SystemExit(f"timeout waiting for response to 0x{cmd:02x}")
        if self.verbose:
            print(f"<- cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")
        return resp

    async def one_way(self, cmd: int, data: bytes = b"") -> None:
        await self._write(Frame(cmd, data, 0))

    async def connect_printer(self) -> Frame:
        return await self.request(CMD_CONNECT, b"\x01", prefix=b"\x03")

    async def status(self) -> Frame:
        return await self.request(CMD_STATUS_DATA, b"\x01")

    def parse_status(self, f: Frame) -> dict:
        d = f.data
        out = {"raw": hexs(d)}
        if len(d) >= 10:
            out["single_color_max_cache"] = (d[0] << 8) | d[1]
            out["single_packet_size"] = (d[2] << 8) | d[3]
            out["packet_interval"] = d[4]
            out["max_send_size"] = (d[6] << 8) | d[7]
        if len(d) >= 13:
            n = d[11] * 100 + d[12]
            pv = 3 if 204 <= n < 300 else 4 if 300 <= n < 302 else 5 if n >= 302 else 0
            out["protocol_version_raw"] = n
            out["protocol_version"] = pv
        return out


# ---------------------------------------------------------------------------
# payload builders (wiki-compatible)
# ---------------------------------------------------------------------------

def print_start_payload(variant: int, pages: int = 1, color: int = 0,
                        speed: int = 0) -> bytes:
    if variant == 1:
        return b"\x01"
    if variant == 2:
        return pages.to_bytes(2, "big")
    if variant == 7:
        return pages.to_bytes(2, "big") + b"\x00\x00\x00\x00" + bytes([color])
    if variant == 9:
        return (pages.to_bytes(2, "big") + b"\x00\x00\x00\x00"
                + bytes([color, speed, 0]))
    raise SystemExit(f"unsupported PrintStart variant {variant}")


def page_size_payload(variant: int, rows: int, cols: int, copies: int = 1) -> bytes:
    r, c, q = rows.to_bytes(2, "big"), cols.to_bytes(2, "big"), copies.to_bytes(2, "big")
    if variant == 2:
        return r
    if variant == 4:
        return r + c
    if variant == 6:
        return r + c + q
    raise SystemExit(f"unsupported SetPageSize variant {variant}")


def count_segment(pixels: bytes, mode: str) -> bytes:
    total = sum(bin(b).count("1") for b in pixels)
    if mode == "zero":
        return b"\x00\x00\x00"
    if mode == "total":
        return bytes([0, total & 0xFF, (total >> 8) & 0xFF])
    # split: three equal chunks, each count capped at 255
    n = max(1, len(pixels) // 3)
    chunks = [pixels[:n], pixels[n:2 * n], pixels[2 * n:]]
    return bytes(min(255, sum(bin(b).count("1") for b in c)) for c in chunks)


def row_payload(row_idx: int, pixels: bytes, repeat: int, count_mode: str) -> bytes:
    return (row_idx.to_bytes(2, "big") + count_segment(pixels, count_mode)
            + bytes([repeat]) + pixels)


# ---------------------------------------------------------------------------
# commands
# ---------------------------------------------------------------------------

async def cmd_scan(args) -> None:
    print(f"scanning {args.timeout:.0f}s ...")
    devices = await BleakScanner.discover(timeout=args.timeout)
    for d in sorted(devices, key=lambda x: x.rssi or -999, reverse=True):
        name = d.name or ""
        hint = ""
        if any(k in name.upper() for k in ("NIIMBOT", "NIIM", "D11", "B1", "B21", "D110")):
            hint = "  <-- printer?"
        print(f"{d.address}  rssi={d.rssi:>4}  name={name!r}{hint}")


async def with_printer(args, fn) -> None:
    async with BleakClient(args.address, timeout=20) as client:
        p = Printer(client, mtu=args.mtu, verbose=not args.quiet)
        await p.open()
        await fn(p)


async def cmd_status(args) -> None:
    async def run(p: Printer) -> None:
        print("connect:", hexs((await p.connect_printer()).data))
        st = p.parse_status(await p.status())
        for k, v in st.items():
            print(f"{k}: {v}")

    await with_printer(args, run)


async def cmd_info(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.request(CMD_PRINTER_INFO, bytes([args.type]))
        print(f"type 0x{args.type:02x} -> cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")

    await with_printer(args, run)


async def cmd_raw(args) -> None:
    data = bytes.fromhex(args.data.replace(" ", "")) if args.data else b""

    async def run(p: Printer) -> None:
        await p.connect_printer()
        fut = asyncio.get_running_loop().create_future()
        p._waiters[args.cmd] = fut
        await p.one_way(args.cmd, data)
        deadline = time.monotonic() + args.wait
        while time.monotonic() < deadline:
            try:
                f = await asyncio.wait_for(asyncio.shield(fut), deadline - time.monotonic())
                print(f"resp cmd=0x{f.cmd:02x} data={hexs(f.data)}")
                fut = asyncio.get_running_loop().create_future()
                p._waiters[args.cmd] = fut
            except (asyncio.TimeoutError, asyncio.CancelledError):
                break
            except Exception:
                try:
                    f = await asyncio.wait_for(p._unsolicited.get(), 0.1)
                    print(f"event cmd=0x{f.cmd:02x} data={hexs(f.data)}")
                except asyncio.TimeoutError:
                    pass

    await with_printer(args, run)


async def open_session(p: Printer, mtu: int) -> dict:
    """Connect + read printer status. Returns the parsed status."""
    print("connect:", hexs((await p.connect_printer()).data))
    st = p.parse_status(await p.status())
    if "max_send_size" in st:
        p.mtu = max(20, min(mtu, st["max_send_size"]))
        print("mtu:", p.mtu, "protocol_version:", st.get("protocol_version"))
    return st


async def print_job(p: Printer, rows: list[bytes], width: int, *,
                    start_variant: int = 7, page_size_variant: int = 4,
                    count_mode: str = "zero", density: int = 0,
                    speed: int = 0, poll: int = 30) -> None:
    """Send one complete label over an already-open session."""
    if density:
        await p.request(CMD_SET_DENSITY, bytes([density]))
    await p.request(CMD_PRINT_START,
                    print_start_payload(start_variant, pages=1, color=0, speed=speed))
    await p.request(CMD_PAGE_START)
    await p.request(CMD_SET_PAGE_SIZE,
                    page_size_payload(page_size_variant, len(rows), width, 1))
    i = 0
    while i < len(rows):
        row = rows[i]
        if not any(row):
            # merge consecutive blank rows into 0x84
            n = 1
            while i + n < len(rows) and not any(rows[i + n]) and n < 255:
                n += 1
            await p.one_way(CMD_PRINT_EMPTY_ROW, i.to_bytes(2, "big") + bytes([n]))
            i += n
        else:
            await p.one_way(CMD_PRINT_ROW, row_payload(i, row, 1, count_mode))
            i += 1
        if i % 32 == 0:
            await asyncio.sleep(0.02)
    await p.request(CMD_PAGE_END)
    for _ in range(poll):
        f = await p.request(CMD_PRINT_END)
        if f.data and f.data[0] == 0x01:
            print("print finished")
            return
        s = await p.request(CMD_PRINT_STATUS)
        d = s.data
        if len(d) >= 4:
            print(f"  page={int.from_bytes(d[0:2], 'big')} print={d[2]}% feed={d[3]}%")
        await asyncio.sleep(0.5)
    print("still printing after polling limit; check the printer")


async def cmd_print(args) -> None:
    if not args.dry_run and not args.address:
        raise SystemExit("--address is required unless --dry-run is used")
    rows = load_rows(args.image, args.width, args.dither)
    print(f"{len(rows)} rows x {args.width} px "
          f"({sum(bin(b).count('1') for r in rows for b in r)} black dots)")

    start = print_start_payload(args.start_variant, pages=1, color=0, speed=args.speed)
    sizes = page_size_payload(args.page_size_variant, len(rows), args.width, 1)

    if args.dry_run:
        print("PrintStart:", hexs(Frame(CMD_PRINT_START, start, 0).to_bytes()))
        print("PageStart :", hexs(Frame(CMD_PAGE_START, b"", 0).to_bytes()))
        print("SetPageSize:", hexs(Frame(CMD_SET_PAGE_SIZE, sizes, 0).to_bytes()))
        for i, r in enumerate(rows[:5]):
            print(f"row {i}:", hexs(Frame(CMD_PRINT_ROW,
                                         row_payload(i, r, 1, args.count_mode), 0).to_bytes()))
        print(f"... {len(rows)} rows total")
        return

    async def run(p: Printer) -> None:
        await open_session(p, args.mtu)
        await print_job(p, rows, args.width, start_variant=args.start_variant,
                        page_size_variant=args.page_size_variant,
                        count_mode=args.count_mode, density=args.density,
                        speed=args.speed, poll=args.poll)

    await with_printer(args, run)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main() -> None:
    ap = argparse.ArgumentParser(description="NIIMBOT BLE packet lab")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def common(p, address=True):
        if address:
            p.add_argument("--address", required=True, help="BLE address/UUID")
        p.add_argument("--mtu", type=int, default=244)
        p.add_argument("--quiet", action="store_true")

    p = sub.add_parser("scan", help="scan BLE devices")
    p.add_argument("--timeout", type=float, default=8)
    p.set_defaults(fn=cmd_scan)

    p = sub.add_parser("status", help="connect + printer status/protocol version")
    common(p)
    p.set_defaults(fn=cmd_status)

    p = sub.add_parser("info", help="PrinterInfo query")
    common(p)
    p.add_argument("--type", type=lambda s: int(s, 0), default=0x08,
                   help="info type, e.g. 0x08 model id, 0x0b serial")
    p.set_defaults(fn=cmd_info)

    p = sub.add_parser("raw", help="send a raw command and print replies")
    common(p)
    p.add_argument("--cmd", type=lambda s: int(s, 0), required=True)
    p.add_argument("--data", default="")
    p.add_argument("--wait", type=float, default=3)
    p.set_defaults(fn=cmd_raw)

    p = sub.add_parser("print", help="print an image or the built-in test label")
    common(p, address=False)
    p.add_argument("--address", help="BLE address/UUID (required unless --dry-run)")
    p.add_argument("--image", help="PNG/JPG label image (default: test label)")
    p.add_argument("--width", type=int, default=384, help="printhead dots (D11: 384)")
    p.add_argument("--dither", action="store_true", help="Floyd-Steinberg instead of threshold")
    p.add_argument("--density", type=int, default=0, help="0 = leave printer default")
    p.add_argument("--speed", type=int, default=0)
    p.add_argument("--start-variant", type=int, default=7, choices=[1, 2, 7, 9])
    p.add_argument("--page-size-variant", type=int, default=4, choices=[2, 4, 6])
    p.add_argument("--count-mode", default="zero", choices=["zero", "total", "split"])
    p.add_argument("--poll", type=int, default=30, help="print-end polls")
    p.add_argument("--dry-run", action="store_true", help="just print frames, no device")
    p.set_defaults(fn=cmd_print)

    args = ap.parse_args()
    asyncio.run(args.fn(args))


if __name__ == "__main__":
    main()
