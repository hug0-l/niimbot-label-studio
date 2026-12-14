#!/usr/bin/env python3
"""Virtual NIIMBOT printer: consumes protocol frames, replies like hardware.

Lets the whole print sequence be validated without a device. The state machine
covers the local command set used by the lab (print settings, PrinterInfo,
RFID, heartbeat, paper info, usage, grayscale rows, compression frames);
unknown commands are ignored.

Usage as a library:

    mp = MockPrinter()
    responses = mp.feed(frame_bytes)   # returns raw response frames
    mp.rows                            # {row_index: packed pixels}
    mp.gray_rows                       # {row_index: [4-bit levels]}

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
        self.gray_rows: dict[int, list[int]] = {}
        self.print_started = False
        self.log: list[str] = []
        # settings / device state
        self.density = 3
        self.speed = 2
        self.label_type = 1
        self.print_mode = 1
        self.quantity = 1
        self.auto_shutdown = 2
        self.half_cut = 0
        # gap px, total px, type, gap/10, total/10, width px, width/10,
        # direction, tail px, tail/10
        self.paper_info = bytes.fromhex("000300f001000300c8008e00780000080007")
        self.usage = (0x1234, 0x5678)
        self.error_code = 0
        self.compressed: list[tuple[int, bytes]] = []
        self.rfid_paper = self._rfid_tag(bytes.fromhex("a1b2c3d4e5f60718"),
                                        b"NIIM-0001", b"SN12345678", 300, 42, 1)
        self.rfid_ribbon = b"\x00"  # no ribbon tag on a direct-thermal D11 Pro

    @staticmethod
    def _rfid_tag(uuid: bytes, barcode: bytes, serial: bytes,
                  capacity: int, used: int, ctype: int) -> bytes:
        return (uuid + bytes([len(barcode)]) + barcode
                + bytes([len(serial)]) + serial
                + capacity.to_bytes(2, "big") + used.to_bytes(2, "big")
                + bytes([ctype]))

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

    def _printer_info(self, t: int) -> bytes | None:
        return {
            0x01: bytes([self.density]),
            0x02: bytes([self.speed]),
            0x03: bytes([self.label_type]),
            0x04: self.width.to_bytes(2, "big"),
            0x05: b"\x03",                      # 300 dpi
            0x06: b"\x01",                      # language
            0x07: bytes([self.auto_shutdown]),
            0x08: (0x0213).to_bytes(2, "big"),   # D11 Pro hardware code 531
            0x09: b"\x00\x07",                  # software version
            0x0A: b"\x04",                      # battery 100 %
            0x0B: b"D11P0001",                  # serial
            0x0C: b"\x00\x01",                  # hardware version
            0x0D: bytes.fromhex("060504030201"),  # BT address, reversed
            0x0E: bytes([self.print_mode]),
            0x0F: b"\x00",                      # area
        }.get(t)

    def _heartbeat(self, kind: int) -> list[Frame]:
        if kind == 4:  # Advanced2
            d = bytes([80, 25, 0, 0, 0, 1, 1, 0x4D, 0, 0])
            return [Frame(0xD9, d, 0)]
        if kind == 3:  # PrinterInfo (wiki "Type 2", wire byte 0x03)
            return [Frame(0xDE, bytes.fromhex("050a0516018002020100"), 0)]
        # Advanced1: 10-byte layout, [8 skipped] lid, charge
        return [Frame(0xDD, bytes(8) + bytes([0, 80]), 0)]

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
            payload = self._printer_info(t)
            if payload is None:
                return []
            return [Frame(0x40 + t, payload, 0)]
        if cmd == 0x01:  # PrintStart
            self.print_started = True
            self.printing = True
            self.rows.clear()
            self.gray_rows.clear()
            return [Frame(0x02, b"\x01", 0)]
        if cmd == 0x03:  # PageStart
            return [Frame(0x04, b"\x01", 0)]
        if cmd == 0x13:  # SetPageSize
            if len(data) >= 2:
                self.page_rows = int.from_bytes(data[0:2], "big")
            if len(data) >= 4:
                self.page_cols = int.from_bytes(data[2:4], "big")
            if len(data) >= 6:
                self.quantity = int.from_bytes(data[4:6], "big")
            return [Frame(0x14, b"\x01", 0)]
        if cmd == 0x15:  # PrintQuantity
            self.quantity = int.from_bytes(data[:2], "big")
            return [Frame(0x16, b"\x01", 0)]
        if cmd == 0x21:  # SetDensity
            self.density = data[0] if data else self.density
            return [Frame(0x31, b"\x01", 0)]
        if cmd == 0x22:  # SetPrintSpeed
            self.speed = data[0] if data else self.speed
            return [Frame(0x32, b"\x01", 0)]
        if cmd == 0x23:  # SetLabelType
            self.label_type = data[0] if data else self.label_type
            return [Frame(0x33, b"\x01", 0)]
        if cmd == 0x27:  # SetAutoShutdownTime
            self.auto_shutdown = data[0] if data else self.auto_shutdown
            return [Frame(0x37, b"\x01", 0)]
        if cmd == 0x2C:  # SetPrintMode
            if data and data[0] in (1, 2):
                self.print_mode = data[0]
                return [Frame(0x3C, b"\x01", 0)]
            return [Frame(0x3C, b"\x00", 0)]
        if cmd == 0x5C:  # HalfCut: [operation, value]
            op = data[0] if data else 1
            val = data[1] if len(data) > 1 else 0
            if op == 1:
                self.half_cut = val
                return [Frame(0x6C, b"\x01", 0)]
            return [Frame(0x6C, bytes([self.half_cut]), 0)]
        if cmd == 0x19:  # PrinterUsage
            inner, outer = self.usage
            return [Frame(0x19, inner.to_bytes(4, "big") + outer.to_bytes(4, "big"), 0)]
        if cmd == 0x1A:  # RfidInfo (paper)
            return [Frame(0x1B, self.rfid_paper, 0)]
        if cmd == 0x1C:  # RfidInfo2 (ribbon)
            return [Frame(0x1D, self.rfid_ribbon, 0)]
        if cmd == 0x59:  # GetPaperInfo
            return [Frame(0x69, self.paper_info, 0)]
        if cmd == 0x5A:  # PrintTestPage
            return [Frame(0x6A, b"\x01", 0)]
        if cmd == 0x8E:  # LabelPositioningCalibration
            return [Frame(0x8F, b"\x01", 0)]
        if cmd == 0xA6:  # Pause / resume
            return [Frame(0xB6, b"\x01", 0)]
        if cmd == 0xC3:  # PrinterFree
            return [Frame(0xC4, b"\x00" if self.printing else b"\x01", 0)]
        if cmd == 0xDC:  # Heartbeat
            return self._heartbeat(data[0] if data else 1)
        if cmd == 0x85:  # PrintBitmapRow
            row = int.from_bytes(data[0:2], "big")
            pixels = data[6:]
            self.rows[row] = pixels
            return []
        if cmd == 0x84:  # PrintEmptyRow
            row = int.from_bytes(data[0:2], "big")
            repeat = data[2] if len(data) > 2 else 1
            for i in range(repeat):
                self.rows[row + i] = bytes((self.page_cols + 7) // 8)
            return []
        if cmd == 0x8D:  # PrintBitmapRowGray (16-bit length)
            from niimbot_lab import decode_gray_row
            sub = data[0] if data else 0
            row = int.from_bytes(data[1:3], "big")
            repeat = data[3] if len(data) > 3 else 1
            if sub == 0x84:
                for i in range(repeat):
                    self.gray_rows[row + i] = [0] * self.page_cols
            elif sub == 0x86:
                rc = data[4]
                runs = data[5:5 + rc]
                pixels = data[5 + rc:]
                dots = decode_gray_row(runs, pixels)
                for i in range(repeat):
                    self.gray_rows[row + i] = dots
            return []
        if cmd == 0x87:  # CompressCommand (16-bit length)
            self.compressed.append((int.from_bytes(data[0:2], "big"), data[2:]))
            return []
        if cmd == 0xE3:  # PageEnd
            return [Frame(0xE4, b"\x01", 0)]
        if cmd == 0xF3:  # PrintEnd
            self.printing = False
            return [Frame(0xF4, b"\x01", 0)]
        if cmd == 0xA3:  # PrintStatus
            page = (0).to_bytes(2, "big")
            if self.error_code:
                err = self.error_code.to_bytes(4, "big")
                return [Frame(0xDB, bytes([self.error_code & 0xFF]), 0),
                        Frame(0xB3, page + bytes([100, 100]) + b"\x00\x00" + err, 0)]
            return [Frame(0xB3, page + bytes([100, 100]), 0)]
        return []


def selftest() -> None:
    """Round-trip the lab's encoders through the mock, byte by byte."""
    from niimbot_lab import (
        CMD_CONNECT, CMD_HEARTBEAT, CMD_PAGE_END, CMD_PAGE_START,
        CMD_GET_PAPER_INFO, CMD_PRINT_END, CMD_PRINT_QUANTITY, CMD_PRINT_ROW_GRAY,
        CMD_PRINT_START, CMD_PRINTER_FREE, CMD_PRINTER_USAGE, CMD_RFID_INFO,
        CMD_RFID_INFO2, CMD_SET_DENSITY, CMD_SET_PAGE_SIZE, CMD_STATUS_DATA,
        encode_gray_row, compress_command, frame_incomplete, gray_row_packet,
        gray_row_packets, load_gray_rows, load_rows, page_size_payload, parse_compress_command,
        parse_heartbeat, parse_paper_info, parse_print_error, parse_print_status,
        parse_rfid, parse_usage, print_start_payload, row_payload,
    )

    rows = load_rows(None, 384, False)
    mp = MockPrinter(width=384)

    def feed(frames: list[bytes]) -> bytes:
        out = b""
        for raw in frames:
            for b in raw:          # byte-by-byte: exercises frame reassembly
                out += mp.feed(bytes([b]))
        return out

    def drain(raw: bytes) -> list[Frame]:
        frames = []
        while raw:
            f, raw = parse_one(raw)
            frames.append(f)
        return frames

    # --- print sequence with copies + density --------------------------------
    raw = feed([
        Frame(CMD_CONNECT, b"\x01", 0, prefix=b"\x03").to_bytes(),
        Frame(CMD_STATUS_DATA, b"\x01", 0).to_bytes(),
        Frame(CMD_PRINT_QUANTITY, (5).to_bytes(2, "big"), 0).to_bytes(),
        Frame(CMD_SET_DENSITY, b"\x02", 0).to_bytes(),
        Frame(CMD_PRINT_START, print_start_payload(7), 0).to_bytes(),
        Frame(CMD_PAGE_START, b"", 0).to_bytes(),
        Frame(CMD_SET_PAGE_SIZE, page_size_payload(4, len(rows), 384), 0).to_bytes(),
    ] + [Frame(0x85, row_payload(i, r, 1, "zero"), 0).to_bytes()
         for i, r in enumerate(rows)] + [
        Frame(CMD_PAGE_END, b"", 0).to_bytes(),
        Frame(CMD_PRINT_END, b"", 0).to_bytes(),
    ])
    assert mp.connected and mp.page_rows == len(rows) and mp.page_cols == 384
    assert mp.quantity == 5, mp.quantity
    assert mp.density == 2, mp.density
    assert len(mp.rows) == len(rows), (len(mp.rows), len(rows))
    for i, r in enumerate(rows):
        assert mp.rows[i] == r, f"row {i} mismatch"
    drain(raw)

    # --- RFID --------------------------------------------------------------
    f = drain(feed([Frame(CMD_RFID_INFO, b"\x01", 0).to_bytes()]))[0]
    tag = parse_rfid(f.data)
    assert f.cmd == 0x1B and tag["tag_present"], tag
    assert tag["barcode"] == "NIIM-0001" and tag["serial"] == "SN12345678", tag
    assert tag["capacity"] == 300 and tag["used"] == 42 and tag["consumable_type"] == 1
    f = drain(feed([Frame(CMD_RFID_INFO2, b"\x01", 0).to_bytes()]))[0]
    assert f.cmd == 0x1D and not parse_rfid(f.data)["tag_present"]

    # --- heartbeat ---------------------------------------------------------
    f = drain(feed([Frame(CMD_HEARTBEAT, b"\x04", 0).to_bytes()]))[0]
    hb = parse_heartbeat(f.cmd, f.data)
    assert f.cmd == 0xD9 and hb["lid_closed"] and hb["paper_inserted"], hb
    assert hb["charge_level"] == 80 and hb["ribbon_rfid_ok"], hb
    f = drain(feed([Frame(CMD_HEARTBEAT, b"\x01", 0).to_bytes()]))[0]
    hb = parse_heartbeat(f.cmd, f.data)
    assert f.cmd == 0xDD and hb["lid_closed"] and hb["charge_level"] == 80, hb
    f = drain(feed([Frame(CMD_HEARTBEAT, b"\x03", 0).to_bytes()]))[0]
    hb = parse_heartbeat(f.cmd, f.data)
    assert f.cmd == 0xDE and hb["printhead_width"] == 384, hb

    # --- grayscale rows ----------------------------------------------------
    gray = load_gray_rows(None, 64)
    feed([Frame(CMD_SET_PAGE_SIZE, page_size_payload(4, len(gray), 64), 0).to_bytes()])
    for payload in gray_row_packets(gray):
        feed([Frame(CMD_PRINT_ROW_GRAY, payload, 0, len16=True).to_bytes()])
    assert len(mp.gray_rows) == len(gray), (len(mp.gray_rows), len(gray))
    for i, row in enumerate(gray):
        assert mp.gray_rows[i] == row, f"gray row {i} mismatch"
    # wiki vectors: no runs, and a 32-dot constant run
    runs, data = encode_gray_row([1, 2, 3, 4, 5, 6, 7, 8])
    assert runs == b"" and data == bytes.fromhex("12345678"), (runs, data)
    runs, data = encode_gray_row([5] * 32)
    assert runs == bytes.fromhex("2000") and data == b"\x55", (runs, data)
    # a 16-bit gray frame split mid-packet must not be discarded
    raw = Frame(CMD_PRINT_ROW_GRAY, gray_row_packet(0, [5] * 32), 0, len16=True).to_bytes()
    assert frame_incomplete(raw[:-1]) and not frame_incomplete(raw)

    # --- compression frame -------------------------------------------------
    frame = compress_command(9, bytes.fromhex("deadbeef"))
    feed([frame.to_bytes()])
    assert mp.compressed[-1] == (9, bytes.fromhex("deadbeef")), mp.compressed
    orig, payload = parse_compress_command(frame.data)
    assert orig == 9 and payload == bytes.fromhex("deadbeef")

    # --- paper info / usage / free -----------------------------------------
    f = drain(feed([Frame(CMD_GET_PAPER_INFO, b"\x01", 0).to_bytes()]))[0]
    paper = parse_paper_info(f.data)
    assert paper["width_px"] == 142 and paper["width_mm"] == 12.0, paper
    f = drain(feed([Frame(CMD_PRINTER_USAGE, b"\x01", 0).to_bytes()]))[0]
    assert parse_usage(f.data) == {"inner": 0x1234, "outer": 0x5678}
    f = drain(feed([Frame(CMD_PRINTER_FREE, b"\x01", 0).to_bytes()]))[0]
    assert f.cmd == 0xC4 and f.data == b"\x01"

    # --- print status + In_PrintError --------------------------------------
    mp.error_code = 0x02
    frames = drain(feed([Frame(0xA3, b"\x01", 0).to_bytes()]))
    mp.error_code = 0
    err = [x for x in frames if x.cmd == 0xDB][0]
    st = [x for x in frames if x.cmd == 0xB3][0]
    assert parse_print_error(err.data)["name"] == "LackPaper"
    status = parse_print_status(st.data)
    assert status["error_code"] == 2 and status["error"] == "LackPaper", status
    assert parse_print_status(b"\x00\x00\x64\x64")["print_percent"] == 100
    # single-byte code in the tail of a 10-byte payload
    tail = parse_print_status(bytes.fromhex("0003643202000000"))
    assert tail["error"] == "LackPaper", tail

    print(f"mock selftest OK: {len(rows)} bitmap rows, {len(gray)} gray rows, "
          f"copies={mp.quantity}, RFID, heartbeat, compression frame, "
          f"protocol {mp.protocol_version_raw}, byte-by-byte reassembly")


if __name__ == "__main__":
    selftest()
