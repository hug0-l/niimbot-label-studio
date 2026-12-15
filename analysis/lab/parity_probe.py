#!/usr/bin/env python3
"""Probe the D11 Pro alternating-print behaviour on one SPP connection.

Prints several small pages back to back and reports, per job, whether the
printer actually started the page (progressive status, status.page >= 1) or
skipped it (status immediately print=100/feed=100 with page=0).

Usage:
  python analysis/lab/parity_probe.py --port COM11 --jobs 4
  python analysis/lab/parity_probe.py --port COM11 --jobs 4 --before a5
  python analysis/lab/parity_probe.py --port COM11 --jobs 4 --before connect,dc4

--before applies comma-separated probes before every job after the first:
  a5      GetPrinterStatusData (0xa5)
  connect Connect again (0xc1)
  dc4     Heartbeat Advanced2 (0xdc [04]) as a request
  c3      GetPrinterFree (0xc3)
  endfirst  PrintEnd before starting (flush a leftover session)
"""
from __future__ import annotations

import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from spp_lab import (  # noqa: E402
    CONNECT, DENSITY, LABEL_TYPE, PAGE_END, PAGE_SIZE, PRINT_END, PRINT_START,
    PRINT_STATUS, SerialLink,
)
from niimbot_lab import Frame, hexs  # noqa: E402


def solid_rows(count: int, width: int = 144) -> list[bytes]:
    stride = (width + 7) // 8
    rows = []
    for i in range(count):
        rows.append(b"\xff" * stride if i % 8 == 0 else b"\x00" * stride)
    return rows


def count_segment_split(pixels: bytes) -> bytes:
    n = max(1, len(pixels) // 3)
    chunks = (pixels[:n], pixels[n:2 * n], pixels[2 * n:])
    return bytes(min(255, sum(bin(b).count("1") for b in c)) for c in chunks)


def row_payload(i: int, pixels: bytes) -> bytes:
    return i.to_bytes(2, "big") + count_segment_split(pixels) + b"\x01" + pixels


def _triple(d: bytes) -> tuple[int, int, int]:
    return ((d[0] << 8) | d[1], d[2], d[3])


def drain_status(link: SerialLink) -> int:
    """Drop already-buffered 0xb3 frames (acks to the one-way status probe,
    or frames the reader queued while we were still streaming rows)."""
    with link.lock:
        queue = link.responses.get(0xB3, [])
        dropped = len(queue)
        queue.clear()
    return dropped


def read_status(link: SerialLink, timeout: float = 1.0):
    """Read one *fresh* status, discarding anything already queued."""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        drain_status(link)
        try:
            st = link.request(PRINT_STATUS, b"\x01", timeout=1.5)
        except TimeoutError:
            continue
        return _triple(st.data)
    return None


def poll_status(link: SerialLink, timeout: float, interval: float, want_page: int):
    """Poll fresh status until page >= want_page; log distinct transitions."""
    deadline = time.monotonic() + timeout
    first = None
    last = None
    seen = []
    while time.monotonic() < deadline:
        t = read_status(link)
        if t is None:
            break
        if not seen or seen[-1] != t:
            seen.append(t)
        if first is None:
            first = t
        last = t
        if t[0] >= want_page:
            return first, last, True, seen
        time.sleep(interval)
    return first, last, False, seen


def run_probe(link: SerialLink, action: str, rows: list[bytes], width: int,
              row_delay: float, settle: float) -> None:
    if action == "a5":
        link.request(0xA5, b"\x01")
    elif action == "connect":
        link.request(CONNECT, b"\x01")
    elif action == "dc4":
        link.one_way(0xDC, b"\x04")
    elif action == "c3":
        link.request(0xC3, b"\x01", expect=0xC4)
    elif action == "endfirst":
        try:
            link.request(PRINT_END, b"\x01")
        except TimeoutError:
            print("  (endfirst: no 0xf4)")
    time.sleep(settle)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", default="COM11")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--rows", type=int, default=160)
    ap.add_argument("--row-delay", type=float, default=0.05)
    ap.add_argument("--poll-timeout", type=float, default=6.0)
    ap.add_argument("--poll-interval", type=float, default=0.4)
    ap.add_argument("--before", default="", help="actions before each job after the first")
    ap.add_argument("--settle", type=float, default=0.2)
    ap.add_argument("--density", type=int, default=3)
    ap.add_argument("--label-type", type=int, default=1)
    args = ap.parse_args()

    width = 144
    rows = solid_rows(args.rows, width)
    actions = [a.strip() for a in args.before.split(",") if a.strip()]
    size_data = (len(rows).to_bytes(2, "big") + width.to_bytes(2, "big")
                 + (1).to_bytes(2, "big") + (0).to_bytes(2, "big")
                 + b"\x00\x00" + b"\x00" + (0).to_bytes(2, "big"))

    link = SerialLink(args.port)
    verdicts: list[str] = []
    try:
        resp = link.request(CONNECT, b"\x01")
        print("connect:", hexs(resp.data))
        for job in range(1, args.jobs + 1):
            print(f"=== JOB {job} ===")
            if job > 1:
                for a in actions:
                    print(f"  before:", a)
                    run_probe(link, a, rows, width, args.row_delay, args.settle)
            link.request(DENSITY, bytes([args.density]))
            link.request(LABEL_TYPE, bytes([args.label_type]))
            link.request(PRINT_START, b"\x00\x01\x00\x00\x00\x00\x00\x00\x00")
            link.one_way(PRINT_STATUS, b"\x01")
            time.sleep(0.15)  # let the ack (if any) land, then drop it
            drain_status(link)
            link.request(PAGE_SIZE, size_data)
            for i, row in enumerate(rows):
                link.one_way(0x85, row_payload(i, row))
                time.sleep(args.row_delay)
            link.request(PAGE_END, b"\x01")
            first, last, done, seen = poll_status(link, args.poll_timeout, args.poll_interval, 1)
            print(f"  statuses: {seen} done={done}")
            verdict = "PRINTED" if done and last and last[0] >= 1 else (
                "SKIPPED" if last and last[0] == 0 and last[1] == 100 and last[2] == 100
                else f"OTHER {seen}")
            verdicts.append(verdict)
            print(f"  verdict: {verdict}")
            link.request(PRINT_END, b"\\x01")
            link.one_way(0xDC, b"\\x01")
            time.sleep(0.1)
            link.request(0xC3, b"\\x01", expect=0xC4)
            time.sleep(0.3)
            idle = read_status(link)
            print(f"  idle after PrintEnd: {idle}")
    finally:
        link.close()
    print("SUMMARY:", " ".join(f"{i + 1}={v}" for i, v in enumerate(verdicts)))


if __name__ == "__main__":
    main()
