# Protocol verification against the D11 Pro (hardware)

Device: D11 Pro, firmware 4.27, protocol v5, SPP COM11.
Reference: NiimBlueLib `packet_parser.ts` (MIT) + live printer responses.

## Confirmed

| Item | Our assumption | Evidence | Status |
|---|---|---|---|
| Framing `55 55 cmd len data bcc AA AA` | XOR bcc | every exchange | confirmed |
| Connect 0xc1 -> 0xc2 | result 0x03 = ConnectedV3 | `c2 03` from the printer | confirmed |
| Protocol version | `data[11]*100 + data[12]` -> 302 = v5 | status response | confirmed |
| PrintStatus 0xb3 | page u16, print %, feed %; error only when length 10 | `00 01 64 64 ...` | confirmed |
| RFID 0x1a -> 0x1b | uuid8, vstring barcode, vstring serial, allPaper u16, usedPaper u16, type u8, optional capacity/uuid2 | `08152233`, `PC0IB17312001558`, 186/3/1 | confirmed |
| PrinterInfo model id | 2 bytes big-endian = 0x0213 = 531 (D11 Pro) | `48 02 13` | confirmed |
| PrinterInfo version | `data[1]/100 + data[0]` = 4.27 | `49 04 1b` | confirmed |
| Battery | `<=4` means level*25 | `4a 04` = 100 % | confirmed |
| Serial | ASCII when >= 8 bytes | `IB27010469` | confirmed |
| Capabilities TLV | 0x04 dpi=300, 0x0a printhead=144, 0x0b max height=2400, 0x20 gray buffer=1459 | `bf` response | confirmed |
| Print flow | 9-byte PrintStart, one-way PrintStatus, 13-byte PageSize, 0x85 rows, PageEnd, status poll, PrintEnd, heartbeat, PrinterFree | printed labels | confirmed |

## Corrected

**PrinterStatusData (0xa5) extra fields.** NiimBlueLib parses only:
`supportColor = data[10] > 0` and the protocol version from `data[11..12]`.
Our earlier `cache / packet_size / max_send_size / packet_interval` mapping was a
guess from the wiki diagram and is **not confirmed**. On the D11 Pro the bytes
are `30 30 15 18 00 c8 00 00 00 0a 01 03 02 0b 1a 00`; the plausible readings
(5400, 200, 10) are unverified. Do not rely on them; the transport falls back to
a safe 20-byte BLE write chunk. For serial links a larger chunk is safe.

## Not yet verified

- Black-dot count segment semantics (`split` worked; `total`/`zero` unproven).
- Grayscale rows `0x8d` on hardware (encoded and tested only against the mock).
- 45-byte SetPageSize serial field (what "local template data id" means).
- Heartbeat lid/paper/battery bit layout for this model.
- RFID `allPaper` unit (count vs length): the tag says 186 while the roll is sold
  as 155 labels, so it may be a print limit rather than a label count.
