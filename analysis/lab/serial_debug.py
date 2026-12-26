#!/usr/bin/env python3
"""USB serial debug console for NIIMBOT printers.

From the NIIMBOT community wiki (printers.niim.blue, CC-BY-SA-4.0):
USB must be connected and the printer turned OFF (charge mode). Commands are
plain text lines (on the D11 Pro, firmware 4.28, the console also answers
while the printer is ON over USB-C, and lines need CRLF):

  #10001          hardware version and printer name (model + serial)
  #10003          firmware version
  #20001 V04.01,D11_Pro-IB27010469*
                  set the [0x207ec+0xb] bypass flag (needs the trailing `*`
                  and the full model-name prefix; the argument overwrites the
                  persisted device name)
  test beep       play a sound
  test motor [-] <speed> <length>   turn the motor
  test motor      stop the motor
  test get sensor some system sensor data
  test rfid1 / test rfid2 / test get chip lock / test unlock chip
  test get rtc / test set rtc / test flash / test print / test exit

Examples:
  python serial_debug.py --list
  python serial_debug.py --port COM5 --cmd "#10001"
  python serial_debug.py --port COM5            # interactive

Requires pyserial (`pip install pyserial`).
"""
from __future__ import annotations

import argparse
import sys
import time


def list_ports() -> None:
    try:
        from serial.tools import list_ports as lp
    except ImportError:
        sys.exit("pyserial is not installed: pip install pyserial")
    ports = list(lp.comports())
    if not ports:
        print("no serial ports found")
    for port in ports:
        print(f"{port.device}  {port.description}  ({port.hwid})")


def open_port(port: str, baud: int):
    try:
        import serial
    except ImportError:
        sys.exit("pyserial is not installed: pip install pyserial")
    return serial.Serial(port, baud, timeout=1)


def send(ser, command: str, wait: float = 1.5) -> None:
    line = command if command.endswith("\n") else command + "\n"
    ser.write(line.encode("utf-8"))
    ser.flush()
    deadline = time.monotonic() + wait
    out = b""
    while time.monotonic() < deadline:
        chunk = ser.read(4096)
        if chunk:
            out += chunk
            deadline = time.monotonic() + 0.3
    print(out.decode("utf-8", "replace"), end="" if out.endswith(b"\n") else "\n")


def main() -> None:
    ap = argparse.ArgumentParser(description="NIIMBOT USB serial debug console")
    ap.add_argument("--list", action="store_true", help="list serial ports")
    ap.add_argument("--port", help="serial port, e.g. COM5")
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--cmd", help="send one command and exit")
    args = ap.parse_args()

    if args.list or not args.port:
        list_ports()
        return

    ser = open_port(args.port, args.baud)
    try:
        if args.cmd:
            send(ser, args.cmd)
            return
        print(f"connected to {args.port} @ {args.baud}. Empty line or Ctrl+D exits.")
        while True:
            try:
                command = input("> ")
            except EOFError:
                break
            if not command.strip():
                break
            send(ser, command)
    finally:
        ser.close()


if __name__ == "__main__":
    main()
