#!/usr/bin/env python3
"""Virtual NIIMBOT printer: consumes protocol frames, replies like hardware.

Lets the whole print sequence be validated without a device. The state machine
implements only the commands the lab uses; unknown commands are ignored.

Usage as a library:

    mp = MockPrinter()
    responses = mp.feed(frame_bytes)   # returns raw response frames
    mp.rows                            # {row_index: packed pixels}

Usage as a script (self-check with the lab's own encoders):

    python mock_printer.py
"""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "analysis"))
from niimbot_frame import Frame, parse_one  # noqa: E402


class MockPrinter:
    def __init__(self, width: int = 384, protocol_version_raw: int = 302,
                 max_send_size: int = 244):
        self.width = width
        self.protocol_version_raw = protocol_version_raw
        self.max_send_size = max_send_size
        self.buf = b""
        self.connected = False
        self.page_rows = 0
        self.page_cols = width
        self.printing = False
        self.rows: dict[int, bytes] = {}
        self.print_started = False
        self.log: list[str] = []

    # -- frame handling -----------------------------------------------------

    def feed(self, data: bytes) -> bytes:
        """Feed raw bytes; return concatenated raw response frames."""
        self.buf += data
        out = b""
        while True:
            try:
                f, self.buf = parse_one(self.buf)
            except ValueError:
                break
            for resp in self._handle(f):
                out += resp.to_bytes()
        return out

    def _handle(self, f: Frame) -> list[Frame]:
        cmd, data = f.cmd, f.data
        self.log.append(f"cmd=0x{cmd:02x} len={len(data)}")
        if cmd == 0xC1:  # Connect
            self.connected = True
            return [Frame(0xC2, b"\x03", 0)]  # ConnectedV3
        if cmd == 0xA5:  # PrinterStatusData
            d = bytearray(15)
            d[0:2] = (0x0100).to_bytes(2, "big")
            d[2:4] = (0x01F4).to_bytes(2, "big")
            d[4] = 5                    # packet interval
            d[6:8] = self.max_send_size.to_bytes(2, "big")
            d[11] = self.protocol_version_raw // 100
            d[12] = self.protocol_version_raw % 100
            return [Frame(0xB5, bytes(d), 0)]
        if cmd == 0x40:  # PrinterInfo
            t = data[0] if data else 0
            return [Frame(0x40 + t, bytes([t, 0x00]), 0)]
        if cmd == 0x01:  # PrintStart
            self.print_started = True
            self.rows.clear()
            return [Frame(0x02, b"\x01", 0)]
        if cmd == 0x03:  # PageStart
            return [Frame(0x04, b"\x01", 0)]
        if cmd == 0x13:  # SetPageSize
            if len(data) >= 2:
                self.page_rows = int.from_bytes(data[0:2], "big")
            if len(data) >= 4:
                self.page_cols = int.from_bytes(data[2:4], "big")
            return [Frame(0x14, b"\x01", 0)]
        if cmd == 0x85:  # PrintBitmapRow
            row = int.from_bytes(data[0:2], "big")
            pixels = data[6:]
            self.rows[row] = pixels
            return []
        if cmd == 0x84:  # PrintEmptyRow
            row = int.from_bytes(data[0:2], "big")
            repeat = data[2] if len(data) > 2 else 1
            for i in range(repeat):
                self.rows[row + i] = bytes(self.page_cols // 8)
            return []
        if cmd == 0xE3:  # PageEnd
            return [Frame(0xE4, b"\x01", 0)]
        if cmd == 0xF3:  # PrintEnd
            self.printing = False
            return [Frame(0xF4, b"\x01", 0)]
        if cmd == 0xA3:  # PrintStatus
            page = (0).to_bytes(2, "big")
            return [Frame(0xB3, page + bytes([100, 100]), 0)]
        if cmd == 0xDC:  # Heartbeat
            return [Frame(0xDD, bytes(10), 0)]
        return []


def selftest() -> None:
    """Round-trip: encode a test label with the lab's encoders, feed a mock
    printer one byte at a time, and verify the reconstructed bitmap."""
    from niimbot_lab import (CMD_PAGE_END, CMD_PAGE_START, CMD_PRINT_END,
                             CMD_PRINT_START, CMD_SET_PAGE_SIZE, CMD_STATUS_DATA,
                             CMD_CONNECT, page_size_payload, print_start_payload,
                             row_payload, load_rows)

    rows = load_rows(None, 384, False)
    mp = MockPrinter(width=384)

    def frames() -> list[bytes]:
        out = [Frame(CMD_CONNECT, b"\x01", 0, prefix=b"\x03").to_bytes(),
               Frame(CMD_STATUS_DATA, b"\x01", 0).to_bytes(),
               Frame(CMD_PRINT_START, print_start_payload(7), 0).to_bytes(),
               Frame(CMD_PAGE_START, b"", 0).to_bytes(),
               Frame(CMD_SET_PAGE_SIZE, page_size_payload(4, len(rows), 384), 0).to_bytes()]
        out += [Frame(0x85, row_payload(i, r, 1, "zero"), 0).to_bytes()
                for i, r in enumerate(rows)]
        out += [Frame(CMD_PAGE_END, b"", 0).to_bytes(),
                Frame(CMD_PRINT_END, b"", 0).to_bytes()]
        return out

    # stream every frame byte-by-byte through the mock (tests reassembly)
    for raw in frames():
        for b in raw:
            mp.feed(bytes([b]))

    assert mp.connected and mp.page_rows == len(rows) and mp.page_cols == 384
    assert len(mp.rows) == len(rows), (len(mp.rows), len(rows))
    for i, r in enumerate(rows):
        assert mp.rows[i] == r, f"row {i} mismatch"
    print(f"mock selftest OK: {len(rows)} rows, {mp.page_cols} px, "
          f"protocol {mp.protocol_version_raw}, byte-by-byte reassembly")


if __name__ == "__main__":
    selftest()
