# D11 Pro print playbook (verified on hardware)

Device: NIIMBOT D11 Pro, firmware 4.27, protocol v5.
Link: Bluetooth Classic SPP (`COM11`, 115200 8N1) - BLE bonding on Windows was unreliable.

## Capabilities (GetPrinterCapabilities 0xaf)

| TLV field | Value | Meaning |
|---|---|---|
| 0x04 | 300 | dpi |
| 0x0a | 144 | printhead width in dots (18 bytes per row) |
| 0x0b | 2400 | max print height in dots (~203 mm) |
| 0x20 | 1459 | 16-level gray buffer |

Model id 0x08 -> `02 13` = 531 = D11 Pro. Serial `IB27010469`.

## Verified print sequence

```
SetLabelType 0x23 [1]               -> 0x33 01
SetDensity   0x21 [3]               -> 0x31 01
PrintStart   0x01  9-byte            -> 0x02 01
   pages:u16 00 00 00 00 pageColor speed flag
PrintStatus  0xa3 [1]   (one-way, no wait)
SetPageSize  0x13  13-byte            -> 0x14 01 00
   rows:u16 cols:u16 copies:u16 cutHeight:u16 cutType 00 sendAll(0) partHeight:u16
Bitmap rows  0x85 (counts "split"; no pacing required on SPP)
PageEnd      0xe3 [1]                -> 0xe4 01
Poll PrintStatus 0xa3 until  page >= copies  AND  data[2] == 100  AND  data[3] == 100
PrintEnd     0xf3 [1]                -> 0xf4 01
Heartbeat    0xdc [1]   (one-way)
GetPrinterFree 0xc3 [1]               -> 0xc4 01   (optional query)
```

- `cols` must be a multiple of 8 and equal the printhead width (144), not the label width.
- **No row pacing is required over classic SPP.** The same 144 x 160 label printed
  with 50 ms, 10 ms and 0 ms per row (the last one only sleeping 20 ms every 32 rows).
  `PrintOptions::default()` therefore uses no row delay.
- **`PrintStatus` completion needs the page counter.** The printer answers `0xb3`
  with 8 bytes on this model: `page:u16 | print% | feed% | telemetry | telemetry | 00 00`.
  - Idle (and the state right after `PageEnd`, before the page starts):
    `00 00 64 64 ...` - page 0, print 100 %, feed 100 %.
  - While printing: `00 00 3x 00`, `00 00 64 00`, `00 00 64 41`, ...
  - Completed: `00 01 64 64 ...` - page 1 == copies, print 100 %, feed 100 %.
  - Polling only `data[2] == 100 && data[3] == 100` matches the idle state too:
    `PrintEnd` sent on that answer aborts the page before it starts. The printer
    then advances the paper a little, prints nothing, and still answers
    `0xf4 01` and increments the RFID `usedPaper` counter.
  - `page` resets to 0 when the next page starts, so a second job in the same
    connection also goes `0 -> 1`. NiimBlueLib finishes on `status.page === pagesToPrint`.
  - The 8-byte status has **no error byte**; bytes 4-5 are telemetry (observed
    `15 16`, `15 17`, `14 77`, ...). Only the 10-byte form carries an error code
    at offset 6 (NiimBlueLib skips two bytes after the percentages, then reads it).
- The one-way `PrintStatus` probe before `SetPageSize` can leave an extra `0xb3`
  frame queued on the link. Status polling must not treat it as the page result
  (the Rust session routes frames to registered requests only, and the Python lab
  now keeps polling until the page counter reaches 1).
- `0xc3` is **GetPrinterFree**, a harmless status query, not a release command.
  It is *not* required: consecutive jobs printed with `--no-free` (no `0xc3` sent)
  and a 4-job run in one connection printed all four.
- `PageEnd` and `PrintEnd` carry `[0x01]`, matching hardware.
- Paper: T14x40-155 white, 14 mm x 40 mm, oneCode `08152233` (official size query returns 40 x 14 mm).
- Both raster paths (`print_job` and the 16-level grayscale `print_gray_job` /
  `end_page`) end with Heartbeat then the optional `0xc3` query.

## Why earlier runs looked content-dependent (resolved)

Earlier tests alternated: odd jobs printed, even jobs came out blank. That
coincided with alternating the ruler image and the TEST image, so it looked
like a content bug. The actual mechanism was the idle `0xb3` answer described
above plus the lab's stale one-way ACK:

- After a *completed* job, the printer's queued answer to the pre-page one-way
  `0xa3` read `page 0, 100/100`. The lab's first poll consumed that stale ACK,
  saw `64 64`, and sent `PrintEnd` immediately -> next job was aborted (blank).
- After an *aborted* job, the queued answer read `0/0/0`, so the lab kept
  polling and that job printed to completion -> alternating success/blank.

"50 ms pacing required" and "PrinterFree required" were conclusions drawn from
the same broken completion check and are retracted. `docs/print_geometry.md`
and the safe-area work are unaffected: the ruler images never reached paper for
content reasons.

## Alignment result (144 x 472 chart)

- The page height of 472 dots (40 mm at 300 dpi) is correct; the ruler printed `0`..`470`.
- The label is a **rounded rectangle**, so the extreme corners are clipped: `0` is cut in half.
- Keep content inside the safe area; the editor guide now defaults to 0.9 mm (see `docs/print_geometry.md`).
- Column ruler (144 x 240 dots): by design it covers only 12.2 mm across x 20.3 mm along (half of the 40 mm label). The tick marks and digits sit at the leading short edge (dot columns), and the two solid bars run along the long edges at dot columns 0-3 and 140-143.
- Both long-edge bars printed, so the full 144-dot head is usable across the 12.2 mm printable width; the remaining 0.9 mm per side is the unreachable paper margin.

## Diagnostics that distinguish protocol from hardware

- The RFID `usedPaper` counter increments for **every job the printer accepts**,
  including jobs aborted by an early `PrintEnd`. So a rising counter plus a
  blank label does not prove the head fired.
- `PrintStatus` reaching `64 64` with `page == 0` is the idle state and does
  **not** prove printing. The completed job reports `page >= copies` together
  with `64 64`; watch the page field first.
- The printer's own self-test (double-click the power button) bypasses the
  protocol entirely. If the self-test prints, the hardware is fine.

## Open items

- Horizontal head offset: both long-edge bars of the 144 x 240 column ruler
  printed, so no offset correction is needed; read the gap from each bar to
  the paper edge once if a non-symmetric margin is ever wanted.
- Bottom offset calibration (page rows vs physical label length).
