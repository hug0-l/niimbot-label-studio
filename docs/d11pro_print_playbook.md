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
Bitmap rows  0x85 (counts "split", 50 ms apart)
PageEnd      0xe3 [1]                -> 0xe4 01
Poll PrintStatus 0xa3 until data[2] == 100 and data[3] == 100
PrintEnd     0xf3 [1]                -> 0xf4 01
Heartbeat    0xdc [1]   (one-way)
PrinterFree  0xc3 [1]                -> 0xc4 01
```

- `cols` must be a multiple of 8 and equal the printhead width (144), not the label width.
- Row pacing matters: 10 ms per row produced blank labels; **50 ms per row printed correctly**.
- **`PrinterFree` is required after every job**: without it the next print advances the paper but prints nothing. Sending it allows consecutive prints without a power cycle.
- The tail is shared by **both** raster paths: the mono `print_job` and the 16-level
  grayscale `print_gray_job` (`end_page` -> heartbeat -> `PrinterFree`). Forgetting it
  in the grayscale path would break consecutive grayscale prints the same way.
- `PageEnd` and `PrintEnd` carry `[0x01]`, matching hardware.
- Paper: T14x40-155 white, 14 mm x 40 mm, oneCode `08152233` (official size query returns 40 x 14 mm).

## Alignment result (144 x 472 chart)

- The page height of 472 dots (40 mm at 300 dpi) is correct; the ruler printed `0`..`470`.
- The label is a **rounded rectangle**, so the extreme corners are clipped: `0` is cut in half.
- Keep content inside a ~1.5-2 mm margin on rounded labels (the editor safe-area guide defaults to 0.5 mm; raise it for rounded stock).

## Diagnostics that distinguish protocol from hardware

- The RFID `usedPaper` counter increments for **every job the printer accepts**,
  even when nothing visible is printed (observed 3 -> 12 while labels came out
  blank). So a rising counter plus a blank label means the printer thinks the
  job succeeded: look at paper orientation, head contact and head cleanliness,
  not at the packet sequence.
- `PrintStatus` reaching `64 64` (100 % print, 100 % feed) also proves the
  printer accepted the whole job; it does not prove the head fired.
- The printer's own self-test (double-click the power button) bypasses the
  protocol entirely. If the self-test prints, the hardware is fine.

## Open items

- Horizontal head offset: a 144 x 240 column ruler (ticks every 8 dots, solid
  bars at both extremes) has been printed to measure where the head lands
  inside the 14 mm paper.
- Bottom offset calibration (page rows vs physical label length).
- Faster pacing than 50 ms/row without data loss.
- Rust `PrinterSession::print_job` port of this sequence (done, verified).
