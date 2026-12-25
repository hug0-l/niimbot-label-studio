#!/usr/bin/env python3
"""NIIMBOT BLE packet lab (bleak) - bring-up tool for the D11 Pro and friends.

Interoperability research on hardware owned by the researcher. Opcodes and
payload layouts follow the NIIMBOT Community Wiki
(https://printers.niim.blue/interfacing/proto/) and the frame codec in
../analysis/niimbot_frame.py, which was reconstructed from the v6.7.2 app.

Examples (Windows / macOS):

    python niimbot_lab.py scan
    python niimbot_lab.py status --address <BLE-ADDR>
    python niimbot_lab.py info --address <BLE-ADDR> --type all
    python niimbot_lab.py rfid --address <BLE-ADDR>
    python niimbot_lab.py heartbeat --address <BLE-ADDR>
    python niimbot_lab.py print --address <BLE-ADDR> --copies 2
    python niimbot_lab.py print --address <BLE-ADDR> --image label.png --gray --dry-run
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

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from niimbot_frame import Frame, parse_one  # noqa: E402

from bleak import BleakClient, BleakScanner  # noqa: E402
from PIL import Image, ImageDraw  # noqa: E402

# Public GATT pair for NIIMBOT BLE models (model-dependent; used as fallback).
KNOWN_CHAR = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f"

# ---------------------------------------------------------------------------
# opcodes (wiki "List of packet commands")
# ---------------------------------------------------------------------------

CMD_PRINT_START = 0x01
CMD_PAGE_START = 0x03
CMD_SET_PAGE_SIZE = 0x13
CMD_PRINT_QUANTITY = 0x15
CMD_PRINTER_USAGE = 0x19
CMD_RFID_INFO = 0x1A
CMD_RFID_INFO2 = 0x1C
CMD_SET_DENSITY = 0x21
CMD_SET_SPEED = 0x22
CMD_SET_LABEL_TYPE = 0x23
CMD_SET_AUTO_SHUTDOWN = 0x27
CMD_SET_PRINT_MODE = 0x2C
CMD_PRINTER_INFO = 0x40
CMD_GET_PAPER_INFO = 0x59
CMD_PRINT_TEST_PAGE = 0x5A
CMD_HALF_CUT = 0x5C
CMD_PRINT_EMPTY_ROW = 0x84
CMD_PRINT_ROW = 0x85
CMD_COMPRESS = 0x87
CMD_PRINT_ROW_GRAY = 0x8D
CMD_LABEL_CALIBRATION = 0x8E
CMD_PRINT_STATUS = 0xA3
CMD_STATUS_DATA = 0xA5
CMD_PAUSE = 0xA6
CMD_CONNECT = 0xC1
CMD_PRINTER_FREE = 0xC3
CMD_HEARTBEAT = 0xDC
CMD_PAGE_END = 0xE3
CMD_PRINT_END = 0xF3
CMD_PRINT_ERROR = 0xDB  # printer -> client only (In_PrintError)

# request opcode -> accepted response opcode(s)
RESPONSES = {
    CMD_CONNECT: {0xC2},
    CMD_PRINT_START: {0x02},
    CMD_PAGE_START: {0x04},
    # 0x00 is the generic "unsupported / unknown" reply (data 01) - e.g. for
    # PrinterInfo types the D11 Pro does not implement.
    CMD_PRINTER_INFO: set(range(0x41, 0x50)) | {0x00},
    CMD_RFID_INFO: {0x1B, 0x00},
    CMD_RFID_INFO2: {0x1D, 0x00},
    CMD_PRINTER_USAGE: {0x19},
    CMD_SET_DENSITY: {0x31},
    CMD_SET_SPEED: {0x32},
    CMD_SET_LABEL_TYPE: {0x33},
    CMD_SET_AUTO_SHUTDOWN: {0x37},
    CMD_SET_PRINT_MODE: {0x3C},
    CMD_PRINT_QUANTITY: {0x16},
    CMD_SET_PAGE_SIZE: {0x14},
    CMD_GET_PAPER_INFO: {0x69},
    CMD_PRINT_TEST_PAGE: {0x6A},
    CMD_HALF_CUT: {0x6C},
    CMD_LABEL_CALIBRATION: {0x8F},
    CMD_PAUSE: {0xB6},
    CMD_PRINTER_FREE: {0xC4},
    CMD_PAGE_END: {0xE4},
    CMD_PRINT_END: {0xF4},
    CMD_PRINT_STATUS: {0xB3},
    CMD_STATUS_DATA: {0xB5},
    CMD_HEARTBEAT: {0xDD, 0xDE, 0xDF, 0xD9},
}

# print mode values (SetPrintMode 0x2c)
PRINT_MODES = {"thermal": 0x01, "heat-transfer": 0x02}

# printer error codes (In_PrintError 0xdb), from the wiki
PRINT_ERRORS = {
    0x01: "CoverOpen",
    0x02: "LackPaper",
    0x03: "LowBattery",
    0x04: "BatteryException",
    0x05: "UserCancel",
    0x06: "DataError",
    0x07: "Overheat",
    0x08: "PaperOutException",
    0x09: "PrinterBusy",
    0x0A: "NoPrinterHead",
    0x0B: "TemperatureLow",
    0x0C: "PrinterHeadLoose",
    0x0D: "NoRibbon",
    0x0E: "WrongRibbon",
    0x0F: "UsedRibbon",
    0x10: "WrongPaper",
    0x11: "SetPaperFail",
    0x12: "SetPrintModeFail",
    0x13: "SetPrintDensityFail",
    0x14: "WriteRfidFail",
    0x15: "SetMarginFail",
    0x16: "CommunicationException",
    0x17: "Disconnect",
    0x18: "CanvasParameterError",
    0x19: "RotationParameterException",
    0x1A: "JsonParameterException",
    0x1B: "B3sAbnormalPaperOutput",
    0x1C: "ECheckPaper",
    0x1D: "RfidTagNotWritten",
    0x1E: "SetPrintDensityNoSupport",
    0x1F: "SetPrintModeNoSupport",
    0x20: "SetPrintLabelMaterialError",
    0x21: "SetPrintLabelMaterialNoSupport",
    0x22: "NotSupportWrittenRfid",
    0x32: "IllegalPage",
    0x33: "IllegalRibbonPage",
    0x34: "ReceiveDataTimeout",
    0x35: "NonDedicatedRibbon",
}

BATTERY_LEVELS = {0: 0, 1: 25, 2: 50, 3: 75, 4: 100}

INFO_NAMES = {
    0x01: "density",
    0x02: "speed",
    0x03: "label_type",
    0x04: "printer_head_width",
    0x05: "printing_accuracy",
    0x06: "language",
    0x07: "auto_shutdown",
    0x08: "model_id",
    0x09: "software_version",
    0x0A: "battery",
    0x0B: "serial_number",
    0x0C: "hardware_version",
    0x0D: "bluetooth_address",
    0x0E: "print_mode",
    0x0F: "area",
}


def hexs(b: bytes) -> str:
    return " ".join(f"{x:02x}" for x in b)


def frame_incomplete(buf: bytes) -> bool:
    """True when buf may still become a valid frame once more bytes arrive.

    parse_one() reports a truncated 16-bit frame as "checksum/tail mismatch"
    rather than "short frame", so the notification handler needs this to
    avoid dropping a grayscale row that was split across BLE packets.
    """
    i = buf.find(b"\x55\x55")
    if i < 0:
        return buf.endswith(b"\x55")  # header may be split across packets
    buf = buf[i:]
    if len(buf) < 5:
        return True
    n8 = buf[3]
    if len(buf) < n8 + 7:
        return True
    n16 = (buf[3] << 8) | buf[4]
    return len(buf) < n16 + 8


def _u16(d: bytes, i: int) -> int:
    return int.from_bytes(d[i:i + 2], "big")


def _u32(d: bytes, i: int) -> int:
    return int.from_bytes(d[i:i + 4], "big")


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


def load_gray_rows(path: str | None, width: int) -> list[list[int]]:
    """Return rows of 4-bit gray levels (0 = white, 15 = black).

    Inverted ITU-R BT.601 luminance, per the wiki:
        level = clamp(round((1 - Y / 255) * 15), 0, 15)
    Rows are padded to a multiple of 8 columns with white.
    """
    if path:
        img = Image.open(path)
    else:
        img = make_test_image(width)
    img = img.convert("L")
    w = ((max(8, width) + 7) // 8) * 8
    if img.width != w:
        h = max(1, round(img.height * w / img.width))
        img = img.resize((w, h), Image.LANCZOS)
    px = img.load()
    rows: list[list[int]] = []
    for y in range(img.height):
        row = []
        for x in range(w):
            v = px[x, y] if x < img.width else 255
            level = int(round((1 - v / 255) * 15))
            row.append(max(0, min(15, level)))
        rows.append(row)
    return rows


# ---------------------------------------------------------------------------
# grayscale row codec (0x8d, sub-commands 0x86 data / 0x84 blank)
# ---------------------------------------------------------------------------

def encode_gray_row(dots: list[int], max_runs: int = 126) -> tuple[bytes, bytes]:
    """Run-length encode one row of 4-bit levels.

    Returns (run descriptors, packed dot data), i.e. the RUNS and DATA
    sections of a 0x86 sub-command. The printer repeats the last dot of the
    referenced data byte until the run length is reached.
    """
    data = bytearray()
    runs = bytearray()
    i = 0
    n = len(dots)
    while i + 1 < n:
        a, b = dots[i], dots[i + 1]
        pos = len(data)
        data.append((a << 4) | b)
        if a == b:
            j = i + 2
            while j < n and dots[j] == a:
                j += 1
            count = min(j - i - 2, 252) & ~1
            if count >= 6 and len(runs) // 2 < max_runs:
                run_len = count + 2
                runs.append(run_len | ((pos >> 8) & 1))
                runs.append(pos & 0xFF)
                i += 2 + count
                continue
        i += 2
    if i < n:  # odd width safety: pad with white
        data.append((dots[i] & 0xF) << 4)
    return bytes(runs), bytes(data)


def decode_gray_row(runs: bytes, data: bytes) -> list[int]:
    """Decode a 0x86 row back into 4-bit dot levels (reference decoder)."""
    descriptors = []
    for k in range(0, len(runs) - 1, 2):
        run_len = runs[k] & 0xFE
        pos = ((runs[k] & 0x01) << 8) | runs[k + 1]
        descriptors.append((pos, run_len))
    descriptors.sort()
    out: list[int] = []
    di = 0
    for pos, run_len in descriptors:
        if pos < di or pos >= len(data) or run_len < 2:
            continue
        while di < pos:
            b = data[di]
            out += [b >> 4, b & 0x0F]
            di += 1
        b = data[di]
        out += [b >> 4, b & 0x0F]
        di += 1
        out += [b & 0x0F] * (run_len - 2)
    while di < len(data):
        b = data[di]
        out += [b >> 4, b & 0x0F]
        di += 1
    return out


def gray_row_packet(row_idx: int, dots: list[int], repeat: int = 1) -> bytes:
    """Build the 0x8d payload for one row (blank rows use sub-command 0x84)."""
    if not any(dots):
        return b"\x84" + row_idx.to_bytes(2, "big") + bytes([repeat & 0xFF, 0])
    runs, data = encode_gray_row(dots)
    return (b"\x86" + row_idx.to_bytes(2, "big") + bytes([repeat & 0xFF, len(runs)])
            + runs + data)


def gray_row_packets(rows: list[list[int]]) -> list[bytes]:
    """Group consecutive identical rows (repeat count) into 0x8d payloads."""
    out = []
    i = 0
    while i < len(rows):
        row = rows[i]
        n = 1
        while i + n < len(rows) and rows[i + n] == row and n < 255:
            n += 1
        out.append(gray_row_packet(i, row, n))
        i += n
    return out


# ---------------------------------------------------------------------------
# compression (0x87 CompressCommand)
# ---------------------------------------------------------------------------

def lzo1x_compress(data: bytes) -> bytes:
    """Compress with python-lzo when it is installed; otherwise fail clearly.

    TODO: no pure-Python LZO1X compressor is vendored. The 0x87 frame layer
    below is complete, so only this function needs a real compressor (either
    ``pip install python-lzo`` with a C toolchain, or a pure-Python LZO1X
    implementation dropped in here).
    """
    try:
        import lzo  # type: ignore
    except ImportError as e:
        raise NotImplementedError(
            "LZO1X compression is not available: install python-lzo or provide "
            "a pure-Python LZO1X compressor (see lzo1x_compress)"
        ) from e
    return lzo.compress(data, level=1, algorithm=1)


def compress_command(original_len: int, payload: bytes) -> Frame:
    """Build a 0x87 CompressCommand frame (16-bit length, original size u16)."""
    if not 0 <= original_len <= 0xFFFF:
        raise ValueError("original length must fit in u16")
    return Frame(CMD_COMPRESS, original_len.to_bytes(2, "big") + payload, 0, len16=True)


def parse_compress_command(data: bytes) -> tuple[int, bytes]:
    """Split a 0x87 payload into (original uncompressed length, compressed bytes)."""
    if len(data) < 2:
        raise ValueError("CompressCommand payload needs a 2-byte original length")
    return _u16(data, 0), data[2:]


# ---------------------------------------------------------------------------
# response parsers
# ---------------------------------------------------------------------------

def parse_printer_info(t: int, d: bytes) -> dict:
    out: dict = {"type": t, "name": INFO_NAMES.get(t, "unknown"), "raw": hexs(d)}
    if t == 0x05 and d:
        out["accuracy"] = d[0]
        out["dpi"] = {2: 203, 3: 300}.get(d[0])
    elif t == 0x08:
        # 1 byte is [VV 00], i.e. right-pad to u16
        out["model_id"] = int.from_bytes(d.ljust(2, b"\x00")[:2], "big")
    elif t == 0x0A:
        level = d[0] if d else 0
        out["battery_level"] = level
        out["battery_percent"] = BATTERY_LEVELS.get(level)
    elif t == 0x0B:
        if len(d) >= 8:
            out["serial"] = d.decode("ascii", "replace")
        else:
            out["serial"] = d[:4].hex().upper()
    elif t == 0x0D:
        out["bluetooth_address"] = ":".join(f"{b:02X}" for b in reversed(d))
    elif t in (0x09, 0x0C):
        out["version"] = ".".join(str(b) for b in d) or None
    elif d:
        out["value"] = int.from_bytes(d, "big")
    return out


def _read_lpstr(d: bytes, i: int) -> tuple[str, int]:
    """Read a 1-byte length-prefixed ASCII string."""
    if i >= len(d):
        return "", i
    n = d[i]
    s = d[i + 1:i + 1 + n]
    return s.decode("ascii", "replace"), min(i + 1 + n, len(d))


def parse_rfid(d: bytes) -> dict:
    """Parse an RfidInfo/RfidInfo2 response (0x1b/0x1d).

    Layout: uuid[8] barcode(lp) serial(lp) capacity:u16 used:u16 type:u8
            [capacity:u16] [uuid2:8]
    A 1-byte payload means "tag not present".
    """
    out: dict = {"raw": hexs(d)}
    if len(d) <= 1:
        out["tag_present"] = False
        out["status_byte"] = d[0] if d else None
        return out
    out["tag_present"] = True
    if len(d) < 8:
        return out
    out["uuid"] = d[:8].hex().upper()
    i = 8
    barcode, i = _read_lpstr(d, i)
    serial, i = _read_lpstr(d, i)
    out["barcode"] = barcode
    out["serial"] = serial
    if len(d) - i >= 2:
        out["capacity"] = _u16(d, i)
        i += 2
    if len(d) - i >= 2:
        out["used"] = _u16(d, i)
        i += 2
    if len(d) - i >= 1:
        out["consumable_type"] = d[i]
        i += 1
    remaining = len(d) - i
    if remaining >= 10:
        out["extra_capacity"] = _u16(d, i)
        i += 2
        out["uuid2"] = d[i:i + 8].hex().upper()
        i += 8
    elif remaining == 2:
        out["extra_capacity"] = _u16(d, i)
        i += 2
    elif remaining == 8:
        out["uuid2"] = d[i:i + 8].hex().upper()
        i += 8
    if len(d) > i:
        out["trailing"] = hexs(d[i:])
    return out


def heartbeat_payload(protocol_version: int = 0, kind: int | None = None) -> bytes:
    """Heartbeat request data byte: 1 = Advanced1, 3 = PrinterInfo, 4 = Advanced2."""
    if kind is None:
        kind = 4 if protocol_version >= 3 else 1
    return bytes([kind])


def parse_heartbeat(cmd: int, d: bytes) -> dict:
    """Parse 0xdd (Advanced1), 0xd9 (Advanced2) or 0xde (PrinterInfo) replies."""
    out: dict = {"cmd": f"0x{cmd:02x}", "raw": hexs(d)}
    if cmd == 0xD9 and len(d) >= 9:
        out.update({
            "charge_level": d[0],
            "temperature": d[1],
            "lid_closed": d[2] == 0,
            "paper_inserted": d[3] == 0,
            "paper_rfid_ok": d[4] == 0,
            "ribbon_rfid_ok": d[5] == 1,
            "ribbon_inserted": d[6] == 1,
            "wifi_rssi": d[7],
            "lighting_error": d[8],
        })
        if len(d) > 9:
            out["voltage_state"] = d[9]
    elif cmd == 0xDD:
        n = len(d)
        if n == 10:
            out.update({"lid_closed": d[8] == 0, "charge_level": d[9]})
        elif n in (13, 19):
            b = n - 4
            out.update({
                "lid_closed": d[b] == 0,
                "charge_level": d[b + 1],
                "paper_inserted": d[b + 2] == 0,
                "paper_rfid_ok": d[b + 3] == 1,
            })
        elif n == 20:
            out.update({"paper_inserted": d[18] == 0, "paper_rfid_ok": d[19] == 1})
    elif cmd == 0xDE and len(d) >= 10:
        out.update({
            "hardware_version": _u16(d, 0),
            "software_version": _u16(d, 2),
            "printhead_width": _u16(d, 4),
            "accuracy": d[6],
            "dpi": {2: 203, 3: 300}.get(d[6]),
            "head_alignment": d[7],
            "supports_rfid": bool(d[8]),
            "supports_write_rfid": bool(d[9]),
        })
    return out


def parse_print_status(d: bytes) -> dict:
    """Parse a 0xb3 PrintStatus reply (page, print %, feed %, error code).

    The error field location is model-dependent: the wiki's 10-byte layout
    puts a u32 at offset 6, an 8-byte layout leaves it at offset 4, and some
    firmware stores a single byte somewhere in the tail. The parser tries the
    u32 first and falls back to the last tail byte that is a known error code.
    """
    out: dict = {"raw": hexs(d)}
    if len(d) >= 4:
        out["page"] = _u16(d, 0)
        out["print_percent"] = d[2]
        out["feed_percent"] = d[3]
    if len(d) >= 10:
        code, tail = _u32(d, 6), d[6:10]
    elif len(d) >= 8:
        code, tail = _u32(d, 4), d[4:8]
    else:
        return out
    if code not in PRINT_ERRORS:
        for b in reversed(tail):
            if b in PRINT_ERRORS:
                code = b
                break
    out["error_code"] = code
    out["error"] = PRINT_ERRORS.get(code) if code else None
    return out


def parse_print_error(d: bytes) -> dict:
    """Parse an In_PrintError (0xdb) payload."""
    code = d[0] if d else 0
    return {"code": code, "name": PRINT_ERRORS.get(code, "unknown"), "raw": hexs(d)}


def parse_paper_info(d: bytes) -> dict:
    """Parse a GetPaperInfo (0x69) reply; values are u16 big-endian."""
    out: dict = {"raw": hexs(d)}
    if len(d) >= 4:
        out["gap_px"] = _u16(d, 0)
        out["total_px"] = _u16(d, 2)
    if len(d) >= 9:
        out["paper_type"] = d[4]
        out["gap_mm"] = _u16(d, 5) / 10
        out["total_mm"] = _u16(d, 7) / 10
    if len(d) >= 13:
        out["width_px"] = _u16(d, 9)
        out["width_mm"] = _u16(d, 11) / 10
    if len(d) >= 14:
        out["direction"] = d[13]
    if len(d) >= 18:
        out["tail_px"] = _u16(d, 14)
        out["tail_mm"] = _u16(d, 16) / 10
    return out


def parse_usage(d: bytes) -> dict:
    """Parse a PrinterUsage (0x19) reply: two u32 counters."""
    if len(d) < 8:
        return {"raw": hexs(d)}
    return {"inner": _u32(d, 0), "outer": _u32(d, 4)}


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
        if not data:
            # Windows WinRT emits an empty notification after the CCCD write.
            return
        self._buf += bytes(data)
        while self._buf:
            try:
                f, self._buf = parse_one(self._buf)
            except ValueError as e:
                if str(e) == "short frame" or frame_incomplete(self._buf):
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
        expected = RESPONSES.get(cmd, {cmd})
        for rc in expected:
            self._waiters[rc] = fut
        f = Frame(cmd, data, 0, prefix=prefix)
        if self.verbose:
            print(f"-> {hexs(f.to_bytes())}")
        await self._write(f)
        try:
            resp = await asyncio.wait_for(fut, timeout)
        except asyncio.TimeoutError:
            for rc in expected:
                if self._waiters.get(rc) is fut:
                    del self._waiters[rc]
            raise SystemExit(f"timeout waiting for response to 0x{cmd:02x}")
        for rc in expected:
            if self._waiters.get(rc) is fut:
                del self._waiters[rc]
        if self.verbose:
            print(f"<- cmd=0x{resp.cmd:02x} data={hexs(resp.data)}")
        return resp

    async def one_way(self, cmd: int, data: bytes = b"", len16: bool = False) -> None:
        await self._write(Frame(cmd, data, 0, len16=len16))

    async def connect_printer(self) -> Frame:
        return await self.request(CMD_CONNECT, b"\x01", prefix=b"\x03")

    async def status(self) -> Frame:
        return await self.request(CMD_STATUS_DATA, b"\x01")

    def parse_status(self, f: Frame) -> dict:
        d = f.data
        out = {"raw": hexs(d)}
        if len(d) >= 10:
            out["unverified_cache"] = (d[0] << 8) | d[1]
            out["unverified_packet_size"] = (d[2] << 8) | d[3]
            out["unverified_packet_interval"] = d[4]
            out["unverified_max_send_size"] = (d[6] << 8) | d[7]
        if len(d) >= 13:
            n = d[11] * 100 + d[12]
            pv = 3 if 204 <= n < 300 else 4 if 300 <= n < 302 else 5 if n >= 302 else 0
            out["protocol_version_raw"] = n
            out["protocol_version"] = pv
        return out

    async def heartbeat(self, protocol_version: int = 0, kind: int | None = None) -> Frame:
        return await self.request(CMD_HEARTBEAT, heartbeat_payload(protocol_version, kind))

    async def rfid(self, ribbon: bool = False) -> Frame:
        return await self.request(CMD_RFID_INFO2 if ribbon else CMD_RFID_INFO, b"\x01")

    async def printer_free(self) -> Frame:
        return await self.request(CMD_PRINTER_FREE, b"\x01")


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
        # The wiki's row example (19 dots -> 13 00 00) shows little-endian.
        return bytes([total & 0xFF, (total >> 8) & 0xFF, (total >> 16) & 0xFF])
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

def _rssi(device) -> int | None:
    """RSSI lives on advertisement_data in newer bleak releases."""
    for source in (getattr(device, "advertisement_data", None), device):
        value = getattr(source, "rssi", None) if source is not None else None
        if value is not None:
            return value
    return None


async def cmd_scan(args) -> None:
    print(f"scanning {args.timeout:.0f}s ...")
    devices = await BleakScanner.discover(timeout=args.timeout)
    for d in sorted(devices, key=lambda x: _rssi(x) or -999, reverse=True):
        name = d.name or ""
        hint = ""
        if any(k in name.upper() for k in ("NIIMBOT", "NIIM", "D11", "B1", "B21", "D110")):
            hint = "  <-- printer?"
        rssi = _rssi(d)
        print(f"{d.address}  rssi={rssi if rssi is not None else '?':>4}  name={name!r}{hint}")


async def with_printer(args, fn) -> None:
    # Do NOT pair on Windows. Verified on the D11 Pro (fw 4.28, 2026-12-25): a
    # Windows-side BLE bond makes every later GATT connection fail on its first
    # operation ("Unreachable", MTU stays 23). The printer accepts unencrypted
    # GATT while unpaired; remove an existing bond (Settings -> Bluetooth ->
    # Remove device, or WinRT DeviceInformationPairing.UnpairAsync) and connect
    # without pairing.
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


def _print_info_line(t: int, data: bytes) -> None:
    info = parse_printer_info(t, data)
    detail = ", ".join(f"{k}={v}" for k, v in info.items()
                       if k not in ("type", "name", "raw"))
    print(f"0x{t:02x} {info['name']:<18} {detail}  (raw {info['raw']})")


async def cmd_info(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        types = range(0x01, 0x10) if args.type == "all" else [args.type]
        for t in types:
            resp = await p.request(CMD_PRINTER_INFO, bytes([t]))
            if resp.cmd == 0x00:
                print(f"0x{t:02x} unsupported        (cmd=0x00 data={hexs(resp.data)})")
                continue
            _print_info_line(t, resp.data)

    await with_printer(args, run)


async def cmd_rfid(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        if args.tag in ("paper", "both"):
            resp = await p.rfid()
            print("paper tag (0x1b):")
            for k, v in parse_rfid(resp.data).items():
                print(f"  {k}: {v}")
        if args.tag in ("ribbon", "both"):
            resp = await p.rfid(ribbon=True)
            if resp.cmd == 0x00:
                print("ribbon tag (0x1d): unsupported (cmd=0x00 data=%s)" % hexs(resp.data))
            else:
                print("ribbon tag (0x1d):")
                for k, v in parse_rfid(resp.data).items():
                    print(f"  {k}: {v}")

    await with_printer(args, run)


async def cmd_usage(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.request(CMD_PRINTER_USAGE, b"\x01")
        print("usage:", parse_usage(resp.data))

    await with_printer(args, run)


async def cmd_paper_info(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.request(CMD_GET_PAPER_INFO, b"\x01")
        print("paper info:", parse_paper_info(resp.data))

    await with_printer(args, run)


async def cmd_test_page(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.request(CMD_PRINT_TEST_PAGE, b"\x01")
        print("test page:", hexs(resp.data))

    await with_printer(args, run)


async def cmd_calibrate(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.request(CMD_LABEL_CALIBRATION, bytes([args.value]))
        print("calibration:", hexs(resp.data))

    await with_printer(args, run)


async def cmd_heartbeat(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        st = p.parse_status(await p.status())
        pv = st.get("protocol_version", 0)
        kind = args.type if args.type is not None else (4 if pv >= 3 else 1)
        resp = await p.heartbeat(pv, kind)
        for k, v in parse_heartbeat(resp.cmd, resp.data).items():
            print(f"{k}: {v}")

    await with_printer(args, run)


async def cmd_free(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        resp = await p.printer_free()
        state = "free" if resp.data[:1] == b"\x01" else "busy"
        print(f"printer {state} ({hexs(resp.data)})")

    await with_printer(args, run)


async def cmd_settings(args) -> None:
    async def run(p: Printer) -> None:
        await p.connect_printer()
        if args.density is not None:
            print("density:", hexs((await p.request(CMD_SET_DENSITY,
                                                    bytes([args.density]))).data))
        if args.speed is not None:
            print("speed:", hexs((await p.request(CMD_SET_SPEED,
                                                  bytes([args.speed]))).data))
        if args.label_type is not None:
            print("label type:", hexs((await p.request(CMD_SET_LABEL_TYPE,
                                                       bytes([args.label_type]))).data))
        if args.print_mode is not None:
            print("print mode:", hexs((await p.request(CMD_SET_PRINT_MODE,
                                                       bytes([PRINT_MODES[args.print_mode]]))).data))
        if args.copies is not None:
            print("quantity:", hexs((await p.request(CMD_PRINT_QUANTITY,
                                                     args.copies.to_bytes(2, "big"))).data))
        if args.auto_shutdown is not None:
            print("auto shutdown:", hexs((await p.request(CMD_SET_AUTO_SHUTDOWN,
                                                         bytes([args.auto_shutdown]))).data))
        if args.half_cut is not None:
            if args.half_cut == "get":
                data = b"\x02\x01"
            else:
                data = b"\x01" + (b"\x01" if args.half_cut == "on" else b"\x00")
            print("half cut:", hexs((await p.request(CMD_HALF_CUT, data)).data))
        if args.pause is not None:
            data = b"\x01" if args.pause == "pause" else b"\x02"
            print("pause:", hexs((await p.request(CMD_PAUSE, data)).data))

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
    if "unverified_max_send_size" in st:
        p.mtu = max(20, min(mtu, st["unverified_max_send_size"]))
        print("mtu:", p.mtu, "protocol_version:", st.get("protocol_version"))
    return st


def _drain_errors(p: Printer) -> bool:
    """Print and consume queued In_PrintError events. Returns True on error."""
    hit = False
    while not p._unsolicited.empty():
        ev = p._unsolicited.get_nowait()
        if ev.cmd == CMD_PRINT_ERROR:
            err = parse_print_error(ev.data)
            print(f"printer error: 0x{err['code']:02x} {err['name']}")
            hit = True
    return hit


async def print_job(p: Printer, rows, width: int, *,
                    gray: bool = False,
                    start_variant: int = 7, page_size_variant: int = 4,
                    count_mode: str = "zero", density: int = 0,
                    speed: int = 0, label_type: int | None = None,
                    print_mode: int | None = None, copies: int = 1,
                    poll: int = 30) -> None:
    """Send one complete label over an already-open session.

    ``rows`` is a list of packed 1-bit rows, or a list of 4-bit level lists
    when ``gray`` is true.
    """
    if density:
        await p.request(CMD_SET_DENSITY, bytes([density]))
    if speed:
        await p.request(CMD_SET_SPEED, bytes([speed]))
    if label_type is not None:
        await p.request(CMD_SET_LABEL_TYPE, bytes([label_type]))
    if print_mode is not None:
        await p.request(CMD_SET_PRINT_MODE, bytes([print_mode]))
    if copies != 1:
        await p.request(CMD_PRINT_QUANTITY, copies.to_bytes(2, "big"))
    await p.request(CMD_PRINT_START,
                    print_start_payload(start_variant, pages=1,
                                        color=3 if gray else 0, speed=speed))
    await p.request(CMD_PAGE_START)
    await p.request(CMD_SET_PAGE_SIZE,
                    page_size_payload(page_size_variant, len(rows), width, copies))
    if gray:
        for n, payload in enumerate(gray_row_packets(rows)):
            await p.one_way(CMD_PRINT_ROW_GRAY, payload, len16=True)
            if n % 16 == 0:
                await asyncio.sleep(0.02)
    else:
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
        if _drain_errors(p):
            return
        s = parse_print_status((await p.request(CMD_PRINT_STATUS)).data)
        if s.get("error"):
            print(f"printer error: 0x{s['error_code']:02x} {s['error']}")
            return
        print(f"  page={s.get('page')} print={s.get('print_percent')}% "
              f"feed={s.get('feed_percent')}%")
        await asyncio.sleep(0.5)
    print("still printing after polling limit; check the printer")


async def cmd_print(args) -> None:
    if not args.dry_run and not args.address:
        raise SystemExit("--address is required unless --dry-run is used")
    print_mode = PRINT_MODES[args.print_mode] if args.print_mode else None

    def dry_settings() -> None:
        if args.density:
            print("SetDensity:", hexs(Frame(CMD_SET_DENSITY, bytes([args.density]), 0).to_bytes()))
        if args.speed:
            print("SetSpeed  :", hexs(Frame(CMD_SET_SPEED, bytes([args.speed]), 0).to_bytes()))
        if args.label_type is not None:
            print("SetLabelType:", hexs(Frame(CMD_SET_LABEL_TYPE,
                                              bytes([args.label_type]), 0).to_bytes()))
        if print_mode is not None:
            print("SetPrintMode:", hexs(Frame(CMD_SET_PRINT_MODE, bytes([print_mode]), 0).to_bytes()))
        if args.copies != 1:
            print("PrintQuantity:", hexs(Frame(CMD_PRINT_QUANTITY,
                                               args.copies.to_bytes(2, "big"), 0).to_bytes()))

    if args.gray:
        if args.start_variant in (1, 2):
            raise SystemExit("--gray needs a PrintStart variant with a page color "
                             "byte (7 or 9)")
        gray = load_gray_rows(args.image, args.width)
        print(f"{len(gray)} gray rows x {len(gray[0])} px (4-bit levels)")
        packets = gray_row_packets(gray)
        if args.dry_run:
            dry_settings()
            print("PrintStart:", hexs(Frame(CMD_PRINT_START, print_start_payload(
                args.start_variant, pages=1, color=3, speed=args.speed), 0).to_bytes()))
            print("PageStart :", hexs(Frame(CMD_PAGE_START, b"", 0).to_bytes()))
            print("SetPageSize:", hexs(Frame(CMD_SET_PAGE_SIZE, page_size_payload(
                args.page_size_variant, len(gray), args.width, args.copies), 0).to_bytes()))
            for i, payload in enumerate(packets[:5]):
                print(f"gray packet {i}:", hexs(Frame(CMD_PRINT_ROW_GRAY, payload,
                                                      0, len16=True).to_bytes()))
            print(f"... {len(packets)} gray packets total")
            return

        async def run_gray(p: Printer) -> None:
            await open_session(p, args.mtu)
            await print_job(p, gray, args.width, gray=True,
                            start_variant=args.start_variant,
                            page_size_variant=args.page_size_variant,
                            density=args.density, speed=args.speed,
                            label_type=args.label_type, print_mode=print_mode,
                            copies=args.copies, poll=args.poll)

        await with_printer(args, run_gray)
        return

    rows = load_rows(args.image, args.width, args.dither)
    print(f"{len(rows)} rows x {args.width} px "
          f"({sum(bin(b).count('1') for r in rows for b in r)} black dots)")

    if args.dry_run:
        dry_settings()
        print("PrintStart:", hexs(Frame(CMD_PRINT_START, print_start_payload(
            args.start_variant, pages=1, color=0, speed=args.speed), 0).to_bytes()))
        print("PageStart :", hexs(Frame(CMD_PAGE_START, b"", 0).to_bytes()))
        print("SetPageSize:", hexs(Frame(CMD_SET_PAGE_SIZE, page_size_payload(
            args.page_size_variant, len(rows), args.width, args.copies), 0).to_bytes()))
        for i, r in enumerate(rows[:5]):
            print(f"row {i}:", hexs(Frame(CMD_PRINT_ROW,
                                         row_payload(i, r, 1, args.count_mode), 0).to_bytes()))
        print(f"... {len(rows)} rows total")
        return

    async def run(p: Printer) -> None:
        await open_session(p, args.mtu)
        await print_job(p, rows, args.width,
                        start_variant=args.start_variant,
                        page_size_variant=args.page_size_variant,
                        count_mode=args.count_mode, density=args.density,
                        speed=args.speed, label_type=args.label_type,
                        print_mode=print_mode, copies=args.copies, poll=args.poll)

    await with_printer(args, run)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def info_type(s: str):
    if s.lower() == "all":
        return "all"
    return int(s, 0)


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

    p = sub.add_parser("info", help="PrinterInfo query (--type all for every type)")
    common(p)
    p.add_argument("--type", type=info_type, default=0x08,
                   help="info type, e.g. 0x08 model id, 0x0b serial, all")
    p.set_defaults(fn=cmd_info)

    p = sub.add_parser("rfid", help="read the paper / ribbon RFID tag")
    common(p)
    p.add_argument("--tag", choices=["paper", "ribbon", "both"], default="both")
    p.set_defaults(fn=cmd_rfid)

    p = sub.add_parser("usage", help="PrinterUsage counters")
    common(p)
    p.set_defaults(fn=cmd_usage)

    p = sub.add_parser("paper-info", help="GetPaperInfo (protocol v4+)")
    common(p)
    p.set_defaults(fn=cmd_paper_info)

    p = sub.add_parser("heartbeat", help="send a heartbeat and parse the reply")
    common(p)
    p.add_argument("--type", type=int, choices=[1, 3, 4], default=None,
                   help="heartbeat wire type: 1 Advanced1, 3 PrinterInfo, 4 Advanced2 "
                        "(default: from protocol version)")
    p.set_defaults(fn=cmd_heartbeat)

    p = sub.add_parser("test-page", help="print the printer's test page")
    common(p)
    p.set_defaults(fn=cmd_test_page)

    p = sub.add_parser("calibrate", help="label positioning calibration")
    common(p)
    p.add_argument("--value", type=lambda s: int(s, 0), default=1)
    p.set_defaults(fn=cmd_calibrate)

    p = sub.add_parser("free", help="PrinterFree: is the printer idle?")
    common(p)
    p.set_defaults(fn=cmd_free)

    p = sub.add_parser("settings", help="set density/speed/label type/print mode/...")
    common(p)
    p.add_argument("--density", type=int)
    p.add_argument("--speed", type=int)
    p.add_argument("--label-type", type=int)
    p.add_argument("--print-mode", choices=list(PRINT_MODES))
    p.add_argument("--copies", type=int)
    p.add_argument("--auto-shutdown", type=int, choices=[1, 2, 3, 4])
    p.add_argument("--half-cut", choices=["on", "off", "get"])
    p.add_argument("--pause", choices=["pause", "resume"])
    p.set_defaults(fn=cmd_settings)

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
    p.add_argument("--gray", action="store_true",
                   help="16-level grayscale rows (0x8d, PrintStart page color 3)")
    p.add_argument("--copies", type=int, default=1, help="PrintQuantity before PrintStart")
    p.add_argument("--density", type=int, default=0, help="0 = leave printer default")
    p.add_argument("--speed", type=int, default=0)
    p.add_argument("--label-type", type=int, default=None)
    p.add_argument("--print-mode", choices=list(PRINT_MODES), default=None)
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
