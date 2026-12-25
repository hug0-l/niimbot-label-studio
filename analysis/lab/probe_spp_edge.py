"""More live D11 Pro protocol checks over SPP COM4 (real-machine verification).

Edge cases + read-only/get-first commands: unknown opcode, bad BCC, fragmented
and coalesced frames, print status, print clear, wifi config read, Put/get
settings using the values the printer already reports, PrinterConfig2 time get.
"""
from __future__ import annotations

import serial
import time

PORT = "COM4"


def frame(cmd: int, data: bytes = b"") -> bytes:
    bcc = cmd ^ len(data)
    for b in data:
        bcc ^= b
    return bytes([0x55, 0x55, cmd, len(data)]) + data + bytes([bcc, 0xAA, 0xAA])


def connect(ser: serial.Serial) -> None:
    ser.write(bytes.fromhex("035555c10101c1aaaa"))
    time.sleep(0.3)
    print("connect rx:", ser.read(256).hex(" "))


def txrx(ser: serial.Serial, label: str, payload: bytes, wait: float = 0.35) -> bytes:
    ser.reset_input_buffer()
    ser.write(payload)
    time.sleep(wait)
    rx = ser.read(512)
    print(f"{label}: tx={payload.hex(' ')}")
    print(f"    rx={rx.hex(' ')}")
    return rx


def main() -> None:
    ser = serial.Serial(PORT, 115200, timeout=0.05)
    try:
        connect(ser)

        # --- unknown opcode ---
        txrx(ser, "unknown opcode 0x99", frame(0x99, b"\x01"))
        # alive check
        txrx(ser, "alive info 0x01", frame(0x40, b"\x01"))

        # --- bad BCC: should be ignored, printer stays alive ---
        bad = bytearray(frame(0x40, b"\x01"))
        bad[-3] ^= 0xFF
        txrx(ser, "bad BCC info 0x01", bytes(bad))
        txrx(ser, "alive after bad BCC", frame(0x40, b"\x03"))

        # --- fragmented frame over SPP ---
        fr = frame(0x40, b"\x08")
        ser.reset_input_buffer()
        ser.write(fr[:4])
        time.sleep(0.25)
        ser.write(fr[4:])
        time.sleep(0.35)
        print("fragmented info 0x08 rx:", ser.read(256).hex(" "))

        # --- two frames coalesced in one write ---
        ser.reset_input_buffer()
        ser.write(frame(0x40, b"\x01") + frame(0x40, b"\x03"))
        time.sleep(0.4)
        print("coalesced info 0x01+0x03 rx:", ser.read(512).hex(" "))

        # --- status / clear / wifi read / config ---
        txrx(ser, "PrintStatus 0xA3", frame(0xA3, b"\x01"))
        txrx(ser, "PrintClear 0x20", frame(0x20, b"\x01"))
        txrx(ser, "GetWifiConfig 0xA2", frame(0xA2, b"\x01"))
        txrx(ser, "PrinterConfig2 get time [02 02 01]", frame(0x07, bytes([0x02, 0x02, 0x01])))
        txrx(ser, "PrinterConfig2 get time [02 02]", frame(0x07, bytes([0x02, 0x02])))
        txrx(ser, "PrinterConfig2 get time [02 02 00]", frame(0x07, bytes([0x02, 0x02, 0x00])))

        # --- settings: write back the values the printer reports (density 3,
        # label type 1, auto shutdown 3, sound on) ---
        txrx(ser, "SetDensity 3 (0x21)", frame(0x21, bytes([3])))
        txrx(ser, "SetLabelType 1 (0x23)", frame(0x23, bytes([1])))
        txrx(ser, "SetAutoShutdown 3 (0x27)", frame(0x27, bytes([3])))
        txrx(ser, "SetPrintSpeed 2 (0x22)", frame(0x22, bytes([2])))
        txrx(ser, "SetPrintMode thermal 1 (0x2C)", frame(0x2C, bytes([1])))
        txrx(ser, "SoundSettings set bt sound on", frame(0x58, bytes([0x01, 0x01, 0x01])))

        # --- verify values again ---
        txrx(ser, "info density 0x01", frame(0x40, b"\x01"))
        txrx(ser, "info label type 0x03", frame(0x40, b"\x03"))
        txrx(ser, "info auto shutdown 0x07", frame(0x40, b"\x07"))
        txrx(ser, "SoundSettings get bt", frame(0x58, bytes([0x02, 0x01, 0x01])))

        # --- PrinterFree ---
        txrx(ser, "PrinterFree 0xC3", frame(0xC3, b"\x01"))
    finally:
        ser.close()


if __name__ == "__main__":
    main()
