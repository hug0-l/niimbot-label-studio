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
```

- `cols` must be a multiple of 8 and equal the printhead width (144), not the label width.
- Row pacing matters: 10 ms per row produced blank labels; **50 ms per row printed correctly**.
- Paper: T14x40-155 white, 14 mm x 40 mm, oneCode `08152233` (official size query returns 40 x 14 mm).

## Alignment result (144 x 472 chart)

- Top edge: exactly at the label edge.
- TL/TR/BL/BR, centre cross and border: correct positions.
- Bottom border spills slightly past the label end -> reduce the page height by a few dots or use MarginTopHeight `0x1f`.

## Open items

- Bottom offset calibration (page rows vs physical label length).
- Faster pacing than 50 ms/row without data loss.
- Rust `PrinterSession::print_job` port of this sequence (in progress).
