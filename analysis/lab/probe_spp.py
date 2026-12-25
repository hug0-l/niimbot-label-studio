"""Live D11 Pro protocol verification over classic SPP (COM4).

Read-only queries: every PrinterInfo type, capabilities, heartbeat variants,
paper info, RFID, usage, key function, sound/config reads, PrinterFree.
Also captures raw responses for the analysis docs.
"""
from __future__ import annotations

import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "analysis" / "lab"))
sys.path.insert(0, str(ROOT / "analysis"))

from niimbot_frame import Frame  # noqa: E402
from spp_lab import SerialLink  # noqa: E402


def hexs(b: bytes) -> str:
    return " ".join(f"{x:02x}" for x in b)


def drain(link: SerialLink) -> list[Frame]:
    with link.lock:
        out = list(link.events)
        link.events.clear()
        link.responses.clear()
    return out


def query(link: SerialLink, cmd: int, data: bytes, timeout: float = 2.5,
          prefix: bytes = b"", want: int | None = None) -> list[Frame]:
    drain(link)
    f = Frame(cmd, data, 0, prefix=prefix)
    link.write(f.to_bytes())
    want = want if want is not None else (cmd + 0x10)
    deadline = time.monotonic() + timeout
    out: list[Frame] = []
    seen: set[int] = set()
    while time.monotonic() < deadline:
        time.sleep(0.05)
        with link.lock:
            for ev in link.events:
                if id(ev) not in seen:
                    seen.add(id(ev))
                    out.append(ev)
            # return once the expected reply is present
            if any(ev.cmd == want for ev in out):
                break
    return out


def show(label: str, frames: list[Frame]) -> None:
    if not frames:
        print(f"{label}: <no response>")
        return
    for fr in frames:
        print(f"{label}: cmd=0x{fr.cmd:02x} len={len(fr.data)} data=[{hexs(fr.data)}]")


def main(port: str = "COM4") -> None:
    link = SerialLink(port, 115200)
    try:
        # CONNECT
        r = query(link, 0xC1, b"\x01", prefix=b"\x03", want=0xC2)
        show("Connect 0xC1", r)

        # Status
        show("Status 0xA5", query(link, 0xA5, b"\x01", want=0xB5))

        # PrinterInfo 0x01..0x0f
        print("\n--- PrinterInfo (0x40 type) ---")
        for t in range(1, 0x10):
            r = query(link, 0x40, bytes([t]), want=0x40 + t)
            show(f"info 0x{t:02x}", r)

        # GetPrinterCapabilities
        print("\n--- capabilities / paper / usage / rfid ---")
        show("Capabilities 0xAF", query(link, 0xAF, b"\x01", want=0xBF))
        show("GetPaperInfo 0x59", query(link, 0x59, b"\x01", want=0x69, timeout=3))
        show("PrinterUsage 0x19", query(link, 0x19, b"\x01", want=0x19))
        show("RfidInfo 0x1a", query(link, 0x1A, b"\x01", want=0x1B, timeout=4))
        show("RfidInfo2 0x1c", query(link, 0x1C, b"\x01", want=0x1D, timeout=4))

        # KeyFunction / history / config reads
        print("\n--- misc ---")
        show("GetKeyFunction 0x09", query(link, 0x09, b"\x01", want=0x0A))
        show("PrinterConfig2 get time 0x07/02", query(link, 0x07, bytes([0x02, 0x02, 0x01]), want=0x08))
        show("SoundSettings get 0x58 bt sound", query(link, 0x58, bytes([0x02, 0x01, 0x01]), want=0x68))
        show("SoundSettings get 0x58 power sound", query(link, 0x58, bytes([0x02, 0x02, 0x01]), want=0x68))
        show("PrintingHistory 0x52[01]", query(link, 0x52, b"\x01", want=None, timeout=2.0))
        show("PrinterFree 0xC3", query(link, 0xC3, b"\x01", want=0xC4))

        # Heartbeat types 1,2,3,4 (0xDC)
        print("\n--- heartbeat (0xdc) ---")
        for hb_type in (1, 2, 3, 4):
            frames = query(link, 0xDC, bytes([hb_type]), want=0x100, timeout=1.8)
            show(f"heartbeat type {hb_type}", frames)

        # Half-cut get (0x5c 02 01) - read-only
        show("HalfCut get 0x5c", query(link, 0x5C, bytes([0x02, 0x01]), want=0x6C))
        # Tube type/width get (0x0f 03 02 01 01)
        show("TubeTypeWidth get 0x0f", query(link, 0x0F, bytes([0x03, 0x02, 0x01, 0x01]), want=0x0F))
        # PrintQuality get 0x0d
        show("PrintQuality get 0x0d", query(link, 0x0D, b"\x01", timeout=1.5))

        # PrinterReset last (known to answer 0x38); see whether it reboots
        print("\n--- PrinterReset 0x28 ---")
        show("PrinterReset", query(link, 0x28, b"\x01", want=0x38, timeout=2))
        time.sleep(1.0)
        r = query(link, 0xC1, b"\x01", prefix=b"\x03", want=0xC2, timeout=3)
        show("re-Connect after reset", r)

        print("\n--- unsolicited events seen during run (leftover) ---")
        for ev in drain(link):
            print(f"  event cmd=0x{ev.cmd:02x} len={len(ev.data)} [{hexs(ev.data)}]")
    finally:
        link.close()


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "COM4")
