"""Controlled BLE state-machine probe for a freshly power-cycled D11 Pro.

Run right after the printer is switched off and on again. It walks through
increasingly involved GATT sessions to find which step breaks the printer's
BLE stack (symptom: link connects, first GATT op returns 'Unreachable').

Usage: python local/ble_fresh_boot.py
"""
import asyncio
import time

from bleak import BleakClient, BleakScanner

ADDR = "C0:AF:5C:01:04:69"
CHAR = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f"
CONNECT = bytes.fromhex("035555c10101c1aaaa")
HEARTBEAT = bytes.fromhex("5555dc0101dcaaaa")

notifs: list[bytes] = []


def on_notify(_c, data: bytearray) -> None:
    notifs.append(bytes(data))
    print("      notify:", data.hex())


async def attempt(label: str, steps: list[tuple[str, object]]) -> bool:
    """One connection; runs the given (name, coroutine-factory) steps."""
    print(f"\n=== {label} ===")
    t0 = time.time()
    c = BleakClient(
        ADDR,
        timeout=20,
        disconnected_callback=lambda _: print(f"    !! disconnect cb at +{time.time()-t0:.2f}s"),
    )
    ok = True
    try:
        await c.connect()
        print(f"    connected +{time.time()-t0:.2f}s mtu={c.mtu_size}")
    except Exception as e:
        print(f"    CONNECT FAIL +{time.time()-t0:.2f}s {type(e).__name__}: {e}")
        return False

    for name, make in steps:
        t1 = time.time()
        try:
            res = await asyncio.wait_for(make(c), 8)
            print(f"    {name}: OK +{time.time()-t1:.2f}s {res if res is not None else ''}")
        except Exception as e:
            print(f"    {name}: FAIL +{time.time()-t1:.2f}s {type(e).__name__}: {e}")
            ok = False
            break

    try:
        await c.disconnect()
    except Exception as e:
        print(f"    disconnect err: {e}")
    print(f"    session total {time.time()-t0:.2f}s, connected={c.is_connected}, notifs={len(notifs)}")
    return ok


async def scan() -> bool:
    found = await BleakScanner.discover(timeout=5, return_adv=True)
    for addr, (d, adv) in found.items():
        if addr.upper() == ADDR:
            print(f"scan: {addr} rssi={adv.rssi} name={d.name!r}")
            return True
    print("scan: printer NOT advertising")
    return False


async def main() -> None:
    print("fresh-boot BLE probe", time.strftime("%H:%M:%S"))
    if not await scan():
        return

    steps_connect = []
    steps_read = [("read char", lambda c: c.read_gatt_char(CHAR))]
    steps_notify = [("start_notify", lambda c: c.start_notify(CHAR, on_notify))]
    steps_session = [
        ("read char", lambda c: c.read_gatt_char(CHAR)),
        ("start_notify", lambda c: c.start_notify(CHAR, on_notify)),
        ("write CONNECT", lambda c: c.write_gatt_char(CHAR, CONNECT, response=False)),
        ("wait c2", lambda c: asyncio.sleep(0.8)),
        ("heartbeat", lambda c: c.write_gatt_char(CHAR, HEARTBEAT, response=False)),
        ("wait dd", lambda c: asyncio.sleep(1.0)),
        ("stop_notify", lambda c: c.stop_notify(CHAR)),
    ]

    plan = [
        ("P1 connect only", steps_connect),
        ("P2 read char", steps_read),
        ("P3 start_notify", steps_notify),
        ("P4 full session", steps_session),
        ("P5 full session again", steps_session),
        ("P6 full session again", steps_session),
    ]
    for label, steps in plan:
        ok = await attempt(label, steps)
        print(f"    result: {'OK' if ok else 'BROKEN'}")
        if not ok:
            # try one bare connect to see whether the stack is wedged
            await asyncio.sleep(2)
            await attempt("post-failure connect only", [])
            print("\nfirst broken phase:", label)
            break
        await asyncio.sleep(2)


if __name__ == "__main__":
    asyncio.run(main())
