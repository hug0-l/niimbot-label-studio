# D11 Pro — live verification and firmware map (2026-12-25)

Device: **NIIMBOT D11 Pro**, serial `IB27010469`, firmware **4.28**, model code
`0x0213` (531), hardware `4.01`.
Link used for the D11 Pro protocol checks: **classic SPP** (`COM4`, 115200 8N1,
classic address `00:AF:5C:69:04:01`). BLE checks used `C0:AF:5C:01:04:69`.
Firmware image: `local/firmware/D11_Pro_4.28.bin` (same 4.28 image the printer
reports). Every value below marked **[live]** comes from the printer on the
bench, not from the community wiki.

Scripts used (in `local/`, not committed): `probe_all_spp.py`,
`probe_spp_more.py`, `ble_flow.py`, `ble_one.py`, `ble_matrix.py`,
`ble_fresh_boot.py`, `fw_trace.py`, `fwdis2.py`, `fw_xref2.py`.

---

## 1. Live protocol verification (SPP, real D11 Pro)

All frames in the form `55 55 cmd len data bcc aa aa`; responses as noted.

### 1.1 Connect / status

| Request | Response (data) | Notes |
|---|---|---|
| `0xC1 01` (prefix `03`) | `0xC2 01 03` | `ConnectedV3`; protocol negotiation continues |
| `0xA5 01` | `0xB5` 16 B: `30 30 15 18 00 c8 00 00 00 0a 01 03 02 0b 1a 00` | see below |

`0xB5` parse (per wiki layout, confirmed on the live bytes):

* bytes 0–1 `0x3030` = 12336 (single-colour max cache, "unverified")
* bytes 2–3 `0x1518` = 5400 (single packet size)
* bytes 4–5 `0x00C8` = 200 (packet interval field)
* bytes 6–7 `0x0000` = 0 (max send size; D11 Pro does not advertise one)
* bytes 11–12 = `03 02` → `3*100 + 2 = 302` → **protocol version 5**
* bytes 13–14 `0x0B1A` = 2842 (double-colour max cache)
* byte 15 = `00`

### 1.2 PrinterInfo `0x40 <type>` → `0x40+type`

**[live]** On this firmware, unsupported types answer with the generic
"unknown/unsupported" frame **`55 55 00 01 01 00 AA AA`** (cmd `0x00`, data
`01`). Same reply for unknown opcodes (tested `0x99`).

| Type | Response cmd | Data | Meaning (verified) |
|---|---|---|---|
| `0x01` Density | `0x41` | `03` | density 3 (default) |
| `0x02` Speed | `0x00` | `01` | **unsupported** (getter absent; `SetPrintSpeed 0x22` is also unsupported) |
| `0x03` LabelType | `0x43` | `01` | label type 1 (gap paper) |
| `0x04` HeadWidth | `0x00` | `01` | unsupported (use capabilities field `0x0a` = 144) |
| `0x05` Accuracy | `0x00` | `01` | unsupported (use `0xB5` / capabilities) |
| `0x06` Language | `0x00` | `01` | unsupported |
| `0x07` AutoShutdown | `0x47` | `03` | auto-shutdown time 3 |
| `0x08` Model | `0x48` | `02 13` | **531** |
| `0x09` Firmware | `0x49` | `04 1c` | **4.28** |
| `0x0A` Battery | `0x4A` | `04` | 4 = 100 % |
| `0x0B` Serial | `0x4B` | `49 42 32 37 30 31 30 34 36 39` | ASCII `IB27010469` |
| `0x0C` Hardware | `0x4C` | `04 01` | **4.01** (same as 0xde heartbeat) |
| `0x0D` BluetoothAddress | `0x4D` | `00 af 5c 69 04 01` | classic address, normal byte order `00:AF:5C:69:04:01` (wiki says "reversed"; on this model it is not) |
| `0x0E` PrintMode | `0x00` | `01` | unsupported |
| `0x0F` Area | `0x4F` | `00 01` | value 1 |

### 1.3 Capabilities `0xAF 01` → `0xBF` (110 bytes TLV) **[live]**

Raw: `01 01 00 02 01 01 03 01 00 04 02 01 2c 05 01 01 06 02 04 00 07 02 05 01
08 02 05 01 09 04 00 00 00 17 0a 02 00 90 0b 02 09 60 0c 01 01 0d 01 02 0e 01
01 0f 01 03 10 01 01 11 02 04 01 12 01 00 13 02 00 00 14 01 03 15 01 00 16 01
00 17 01 01 18 05 01 07 00 00 00 19 01 01 1a 01 0f 1b 01 02 1c 01 00 1d 01 00
1e 02 00 00 20 02 05 b3`

| ID | Name | Value | Reading |
|---|---|---|---|
| `01` | Language | `00` | bitmask 0 |
| `02` | PrintMode | `01` | bitmask 1 |
| `03` | UhfRfid | `00` | none |
| `04` | PrintheadDpi | `01 2c` | **300 dpi** |
| `05` | RfidSupport | `01` | supported |
| `06` | BatteryRange | `04 00` | levels 0..4 (25 % steps) |
| `07` | DensityRange | `05 01` | 1..5 |
| `08` | SpeedRange | `05 01` | 1..5 (despite `0x02`/`0x22` being unsupported) |
| `09` | SupportedLabelTypes | `00 00 00 17` | bitmask 0x17 |
| `0a` | PrintheadWidth | `00 90` | **144 dots** (capability; the printable area is clipped to 142 dots for 12 mm) |
| `0b` | MaxPrintHeight | `09 60` | 2400 dots |
| `0c` | LabelHeightAndGap | `01` | |
| `0d` | PrintheadPosition | `02` | |
| `0e` | VolumeSupport | `01` | supported |
| `0f` | HostStyle | `03` | |
| `10` | PrintProtocol | `01` | |
| `11` | AutoShutdownRange | `04 01` | 1..4 |
| `12` | CutterSupport | `00` | no cutter |
| `13` | CutterDepthRange | `00 00` | |
| `14` | PrintControl | `03` | |
| `15` | PauseTimeSupport | `00` | |
| `16` | PaperDetection | `00` | |
| `17` | RealTimeClock | `01` | RTC present (confirmed, §1.5) |
| `18` | KeyFunctions | `01 07 00 00 00` | key 1, function mask `0x00000007` |
| `19` | Unknown19 | `01` | |
| `1a` | PrintColor | `0f` | modes 0,1,2,3 → includes **grayscale (page colour 3)** |
| `1b` | SpeedQualityMode | `02` | |
| `1c` | TubeCalibration | `00` | |
| `1d` | PartialRetransmitSupport | `00` | |
| `1e` | MaxCompressLines | `00 00` | |
| `20` | SixteenGrayMaxBuffer | `05 b3` | **1459** — the printer advertises the 16-level grayscale buffer |

Absent: `1f` (TubeSupport). This answers the roadmap question about gray
support: the D11 Pro advertises it (field `0x20` = 1459) and `PrintColor` bit 2.

### 1.4 Heartbeat `0xDC <type>` **[live]**

| Request byte | Response | Data (examples from two runs) |
|---|---|---|
| `01` | `0xDD` 10 B | `1f e4 00 64 00 64 32 4a 01 04` (earlier `1f e3 ...`) |
| `02` | `0xDF` 12 B | `00 00 00 00 00 00 00 00 00 00 00 00` |
| `03` | `0xDE` 10 B | `04 01 04 1c 00 90 03 02 01 00` |
| `04` | `0xD9` 11 B | `1f e9 04 4a 00 00 01 00 00 00 00` (earlier `1f e0 ...`) |

* `0xDE` (type 3) decodes perfectly with the wiki `0xde` layout:
  hardware `04 01` (4.01), software `04 1c` (4.28), printhead width `00 90`
  (144), accuracy `03` (300 dpi), alignment `02`, RFID support `01`, write-RFID
  `00`.
* `0xDD` (type 1, 10-byte) — full field decode in
  `analysis/d11pro_opcodes_heartbeat.md` §2: bytes 0–1 = battery voltage in mV
  (u16 BE `[0x207ec+8]`, e.g. `1f e4` = 8164 mV), bytes 2–3 = battery % (ADC
  ch2 × 330 >> 12), bytes 4–5 = same %, byte 6 = 50, byte 7 = 50 +
  `[0x20090+0x1e]/100` (live 2400 → 74), byte 8 = inverted
  `[0x20090+0x1c]` bit2, byte 9 = battery level 0..4 (`[0x207ec+0xa]`).
  (Earlier note "last two bytes 01 04 = lid byte and charge level" was wrong:
  byte 8 is the flag above and byte 9 is the level.)
* `0xD9` (type 4) — decode: bytes 0–1 = battery mV, byte 2 = battery level,
  byte 3 = 50 + `[0x20090+0x1e]/100`, byte 4 = cover open (error bit 0),
  byte 5 = lack paper (error bit 1), byte 6 = roll tag present, bytes 7–10 = 0.
  Live `1f e9 04 4a 00 00 01 00 00 00 00` = 8169 mV, level 4, 74, closed,
  paper ok, tag present.
* `0xDF` (type 2) is a zero-filled 12-byte payload on this firmware, although
  the wiki calls type 2 the PrinterInfo heartbeat. On this device the
  PrinterInfo heartbeat is **type 3 → `0xDE`**.
* Repeated sampling (4×, 1 s apart): the first two bytes of both `0xDD` and
  `0xD9` move together (`1f 88`, `1f 90`, `1f 92`, `1f 8f` / `1f 8a`, `1f 91`,
  `1f 91`, `1f 8e`) — a slowly varying 16-bit sensor value, likely an ADC
  reading. In `0xDD` bytes 3 and 5 were `65` then (vs `64` earlier). Everything
  else stayed constant (CPU-off values: `0xDE` unchanged `04 01 04 1c ...`).

### 1.5 RTC read (`PrinterConfig2 0x07`) — request format correction **[live]**

The wiki says the getter payload is `[item, op, 01]`. On the D11 Pro the
3-byte form returns `08 02 00` (item 2, result 0). The form that works is the
**2-byte payload `[02 02]`**:

```
-> 55 55 07 02 02 02 05 aa aa
<- 55 55 08 08 02 07 ea 0c 19 11 16 36 cb aa aa
   data: 02 | 07 ea | 0c | 19 | 11 | 16 | 36
         item  year=2026  month=12  day=25  hour=17  min=22  sec=54
```

That matches the host clock at the time of the test (2026-12-25 17:22:54).

### 1.6 RFID / usage / paper / history **[live]**

| Command | Response | Data |
|---|---|---|
| `0x1A 01` | `0x1B` 39 B | `88 1d 25 9b a3 1e 10 80` · `08 "08152233"` · `10 "PC0IB17312001558"` · `00 ba` · `00 33` · `01` |
| `0x1C 01` | `0x00` `01` | no ribbon tag / unsupported |
| `0x54 01` | `0x64` 4 B | `00 26 00 26` (38) → later `00 29 00 29` (41) → after one print `00 2a 00 2a` (42): two equal counters that increment on RFID reads/prints |
| `0x59 01` | `0x69` 4 B | `00 24 00 24` (36 / 36; only the 4-byte short form is returned) |
| `0x19 01` | `0x00` `01` | PrinterUsage unsupported here |
| `0x17 01` | `0x00` `01` | TemplateHistory unsupported here |
| `0x52 01` | `0x62` 36 B / `0x63 03` | first call returned `0x62` 36 B: `88 1d 20 e8 b7 1e 10 80 00 9c 00 00 88 1d 43 22 4b 20 10 80 2e de 0f 86 88 1d 25 9b a3 1e 10 80 00 ba 00 33`; next call `[01]` → `0x63 03` (end marker); `[02]`/`[03]` → `0x62` 60 zero bytes |
| `0x09 01` | `0x0A` 2 B | `01 00` (key 1, function mask 0) |

RFID paper tag decode (matches the wiki layout):
UUID `88 1d 25 9b a3 1e 10 80`; barcode `08152233`; serial
`PC0IB17312001558`; capacity `0x00ba` = **186**; used `0x0033` = **51**
(135 left); consumable type `01`.

### 1.6.1 PrintingHistory `0x52` → `0x62`/`0x63` record layout **[static + live]**

Handler `0x01013A44`. Request data byte `n` selects a page (0..4 accepted;
`5*n > 0x14` → end reply). Each `0x62` record is **12 bytes**:

```
+0..7   paper RFID UUID (8 bytes, same as RfidInfo's UUID)
+8..9   u16 BE capacity  (same units as RfidInfo capacity; 186 = 0x00BA)
+10..11 u16 BE used      (same units as RfidInfo used;     51 = 0x0033)
```

End reply: `0x63`, len 1, data = `min(record_count, 0x14)` (live: `03`).

The live 36-byte `0x62` response is exactly three of these records:

| UUID | capacity | used |
|---|---|---|
| `88 1d 20 e8 b7 1e 10 80` | `0x009c` = 156 | `0x0000` = 0 |
| `88 1d 43 22 4b 20 10 80` | `0x2ede` = 11998 | `0x0f86` = 3974 |
| `88 1d 25 9b a3 1e 10 80` | `0x00ba` = 186 | `0x0033` = 51 ← current roll |

Firmware details: count at RAM `0x20948`, record array at RAM `0x2094C`
(12 bytes each), inside the same 0x13C settings block at `0x20920` that is
persisted to flash `0x010FF000` (see §3.8 `PrinterReset`). Page byte `n` reads
slots `5n + j` (j = 0..4) and stops when `5n + j - 5 == count`; that is why
page 1 returned 36 bytes (3 records) and a later page 2 returned 5 zeroed
slots (60 bytes). The end marker value equals the record count (3 here).

### 1.6.2 RFID lock enforcement **[static + baseline live]**

The printer firmware (not the app) enforces the roll RFID tag. A tag read
failure or `used > limit` sets error bit 19 of the error word at
`0x207ec + 0x14` → error code `0x14` (`WriteRfidFail`); `PrintStart`
(`0x10183b4`), `SetPageSize` (`0x1018144`) and `PrintQuantity` (`0x10180e0`)
then reply `0xDB In_PrintError <code>` instead of ACK. The auth chain is
ISO14443A select → `PWD_AUTH(0x12345678)` requiring PACK `0x5555` →
TEA-ECB payload (16-byte key in RAM `0x207a8`) → two CRC32s (`0x1024c3c`);
the payload-UUID vs chip-UID `memcmp` (`0x1024f3a`, `0x101f2c2`) is only a
fast-path (mismatch falls back to `0x1024c3c`), so UID cloning is not a gate.
The only firmware bypass is `[0x207ec+0xb] = 1` set by the USB-CDC debug
console `#20001 V04.01,IB27010469` (not reachable over Bluetooth, cleared at
PrintEnd, bypasses only the error-word check). Full analysis, baseline log
and the pending no-tag / reused-tag hardware tests:
`analysis/d11pro_rfid_r5.md`.

### 1.7 Settings / misc **[live]**

* `0x21 03` → `0x31 01` (density accepted; readback `03`)
* `0x23 01` → `0x33 01` (label type accepted; readback `01`)
* `0x27 03` → `0x37 01` (auto-shutdown accepted; readback `03`)
* `0x58 01 01 01` → `0x68 01 01 01` (set BT sound on; payload `[mode, target, value]`)
* `0x58 01 02 01` → `0x68 01 02 01` (set power sound on)
* `0x58 02 01 00` → `0x68 02 01 <value>` (get BT sound; `02 02` for power sound)
* `0x58 03 01 01 01` → `0x00 01`: `03` is not a valid mode (handler
  `0x0101CB04` only accepts mode 1 set / mode 2 get, target 1/2, value 0/1;
  see `d11pro_opcodes_heartbeat.md` §7.1) — the earlier "echo" record for
  `03 …` was a mis-transcription
* `0x20 01` → `0x30 01` (PrintClear accepted)
* `0xC3 01` → `0xC4 01` (printer free)
* `0x28 01` → `0x38 01` — **PrinterReset answers OK but does not reboot** and
  does **not** restore the wedged BLE stack (§2.3)
* `0x22 02`, `0x2C 01` → `0x00 01` (SetPrintSpeed / SetPrintMode
  **unsupported** on the D11 Pro)
* `0x5C` HalfCut, `0x0F` TubeTypeWidth (re-tested with the corrected 3-byte
  payload `02 01 01`), `0x0D` PrintQuality, `0xA2` Wi-Fi config → `0x00 01`
  (unsupported)
* `0x5A 01` PrintTestPage → `0x6A` len 1, data byte garbage (`03` first, `02`
  later). Handler `0x0101DF22` only builds the reply and never touches the
  data byte (uninitialised stack) and never starts a job — **it is a stub on
  this firmware** (no page printed, PrintStatus stayed idle 16 s).
* `0x59 01` GetPaperInfo → `0x69 04 00 24 00 24`. Handler `0x0101DF44` **hard-codes**
  those four bytes (`00 24 00 24`) — it does not read paper sensors (§3.8).
* `0x58 02 01 00` / `0x58 02 02 00` read back both sound flags (0/1).

### 1.7.1 Undocumented opcodes found in the firmware dispatch table **[live + static]**

Firmware 4.28 has a 47-entry handler table; five request opcodes in it are not
in the community wiki. Sent over SPP (read-only ones), with handler reads:

| Request | Live response | Static handler |
|---|---|---|
| `0x50 01` | `0x60` 8 B `00 00 00 00 05 02 04 ea` | `0x01015924`: builds 8-byte status from RAM struct `0x3CB12`; calls timer helper |
| `0x80 01` | `0x81` 1 B `00` | `0x0101B590`: state query (codes 0/1/2/3/8 from RAM flags + helper `0x10218A0`) |
| `0x82` | **(not sent — power-off)** | `0x0101B584` → `0x1020B4C`: clears I/O, plays `power_off_song`, loops until power off — **undocumented PowerOff** |
| `0x8B 01` | `0x8C` 1 B `03` | `0x01023254`: same state-query shape as 0x80/0x81 |
| `0xA4 01` / `0xA4 02` / `0xA4 00` | `0xB4` `00 dc` / `00 78` / `00 dc` | `0x0101C850`: 2-byte value 220 (`0xDC`) for byte 1/other, 120 (`0x78`) for byte 2 |


### 1.8 Frame-level behaviour on the SPP transport **[live]**

* Bad BCC: silently ignored, no reply, printer stays alive (next request works).
* Fragmented request (write first 4 bytes, 250 ms later the rest): accepted and
  answered normally — SPP needs a stream reassembler, which the lab already has.
* Two frames in one write: both answered, in order.
* Unknown opcode `0x99`: `55 55 00 01 01 00 aa aa`.
* Response latency ≈ 55–65 ms on COM4 at 115200.

### 1.9 Print job status decode **[live]**

Validated print flow (`spp_lab.py print --width 144 --page-rows 472
--density 3 --label-type 1 --start-variant 9 --page-size-variant 13
--no-page-start --status-first --count-mode split --row-delay 0.01`).
PrintStatus `0xB3` (8 bytes) sampled while the job ran:

| State | data |
|---|---|
| idle | `00 00 00 00 15 17 00 00` |
| just started | `00 00 00 00 13 3f 00 01` |
| printing | `00 00 0c 00 13 78 00 01` |
| printing | `00 00 38 00 14 4a 00 01` |
| finishing | `00 00 64 04 15 16 00 01` |
| done | `00 01 64 64 15 16 00 00` |

* bytes 0–1 = page counter (u16 BE): 0 during, 1 when completed
* byte 2 = print % (0 → 12 → 56 → 100), byte 3 = feed % (0 → 4 → 100)
* bytes 4–5 = dynamic 16-bit sensor value: `0x1517` at idle, `0x133f` at job
  start, then `0x1378` → `0x144a` → `0x1516` while the head warms. This is
  what the previously opaque `15 17` was — a raw sensor/ADC value (likely
  printhead temperature).
* bytes 6–7 = `00 01` while a job is active, `00 00` at idle/complete.
* Job acks: `0x02 01`, `0x14 01 00`, `0xE3→0xE4 01`, `0xF3→0xF4 01`,
  `0xC3→0xC4 01`.
* After the job: RFID used `0x33` (51) → `0x34` (52), `0x54` counters
  38 → 41 (earlier reads) → 42 → one label consumed.

---

## 2. BLE on this host (Windows / MediaTek RZ616) **[live]**

### 2.1 GATT (working state)

* Advertisement: `C0:AF:5C:01:04:69`, name `D11_Pro-IB27010469` (BLE address is
  independent of the classic address `00:AF:5C:69:04:01`).
* Services: GAP `0x1800`, GATT `0x1801`, vendor
  `e7810a71-73ae-499d-8c15-faa9aef0c3f2`.
* Characteristic `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` (handle 9): read /
  write / write-without-response / notify; CCCD `0x2902` handle 11.
* When healthy: ATT MTU **244**, `read` returns `00`, `start_notify` works,
  Connect → `0xC2 03`, Status → `0xB5` (302), Heartbeat `0xDC 01` → `0xDD`
  all identical to SPP.
* Windows pairing state: `is_paired = True`, `can_pair = False` (so bleak's
  `pair=True` is a no-op). BTHPORT has cached entries for both addresses.

### 2.2 Failure signature (reproduced)

After a Windows-side bond exists (`is_paired = True`) — or after the printer
has been power-cycled while Windows still holds the bond — every new
connection fails:

* link connects (0.1–0.7 s), **ATT MTU stays 23** (no MTU exchange);
* the **first GATT operation** — `read`, `write`, `write with response`,
  `start_notify`, or CCCD read — fails with `Unreachable` (WinRT `0x800704CD`),
  and the link drops; sometimes `start_notify` hangs until a ~10 s disconnect;
* persistent across retries and fresh scans; not fixed by uncached service
  discovery or `PrinterReset 0x28`;
* the same printer over classic SPP stays fully responsive during the failure;
* the failure does **not** depend on the printer's state: power-cycling the
  printer did not clear it while Windows kept the bond.

### 2.3 Root cause and fix — the Windows BLE bond **[resolved]**

Controlled A/B on the real printer (`local/ble_pair_ab.py`):

| Step | `is_paired` | MTU | `start_notify` |
|---|---|---|---|
| A: unpaired | False | 244 | OK |
| pair via `BleakClient(pair=True)` (session itself works) | True | 244 | OK |
| B: new connection after pairing | True | **23** | **FAIL Unreachable** |
| B2: retry | True | **23** | **FAIL Unreachable** |
| unpair via WinRT `DeviceInformationPairing.unpair_async()` | False | 244 | OK |

So the wedge is caused by the **Windows BLE bond**, not the printer's BT stack:
Windows tries to use its stored key on the next connection, the link never
reaches the ATT exchange (MTU 23) and the first GATT op goes "Unreachable".
The printer accepts plaintext GATT while unpaired. After unpairing, the
fresh-boot probe ran **6 consecutive sessions** (connect-only, read, notify,
3× full session with Connect/Heartbeat) all at MTU 244 with zero failures.

**Fix / workaround:** remove the BLE bond on Windows
(Settings → Bluetooth → Remove device, or WinRT
`device_information.pairing.unpair_async()`), then connect **without**
`pair=True`. Do not call `BleakClient(pair=True)` on Windows — that is what
created the bond at 17:06:14 (`BTHUSB` event 8: "remote adapter
(c0:af:5c:01:04:69) successfully paired"). `analysis/lab/niimbot_lab.py`
no longer pairs on Windows.

Note: the unpair operation left classic SPP (COM4) reachable during testing
(BLE sessions at 17:35–17:36 and SPP at 17:34 both worked); ~17:37 the printer
went unreachable, and on its next power-on (18:37) classic SPP failed with
authentication errors — see §2.4.

### 2.4 Classic SPP bond after the BLE experiments

After the BLE pairing A/B and the printer's next power-on (18:37), classic SPP
was broken although the printer was on:

* `System` event log: `BTHUSB` id 37 "An incoming authentication request from
  a remote device (00:af:5c:69:04:01) was rejected" and id 16 "mutual
  authentication ... failed"; COM4 returned 1231; the printer did not
  advertise BLE (it was retrying classic authentication).
* Fix (no admin needed): WinRT unpair of the classic device
  (`BluetoothDevice.from_bluetooth_address_async(0x00AF5C690401)
  .device_information.pairing.unpair_async()`, status 0) then re-pair with
  `custom.pair_async(DevicePairingKinds.CONFIRM_ONLY | PROVIDE_PIN |
  DISPLAY_PIN)` (the `pairing_requested` handler accepted, kind = ConfirmOnly,
  status 0, `is_paired = True`). COM4 and BLE advertising came back at once.
* BLE remained unpaired (`is_paired = False`) and the lab's no-pair path then
  worked end to end over BLE: `status`, `info --type all` (including the
  `0x00` unsupported replies), `rfid` (paper tag), all at MTU 244.

Lesson: keep BLE unpaired on Windows; classic SPP also uses a bond (needed for
COM4) and may need to be re-paired if the printer loses its key.

---

## 3. Firmware 4.28 static map (`D11_Pro_4.28.bin`)

Header (matches the device): signature `0x18`, header CRC OK, payload
147,980 B, payload CRC32 `0x547746BB`, version field 428 (4.28), model field
`0x0210` (528 — shared D11_H/D11_Pro image; the device reports the
higher-level hardware code 531). Whole-file CRC32 `0x49C96124` (148,008 B).
Base address **`0x01010000`**, header `0x1C` bytes, image ends at
`0x0103420C`.

### 3.1 Core, memory map, startup

* Vector table at `0x01010000`: initial **SP = `0x00070000`**, reset vector
  `0x010100CD` → `0x010100CC`.
* Startup stubs (IAR style): `0x010100CC` loads `0x01018669` (reset/system
  init), `0x010100E4` sets SP to `0x00070000`, calls `0x01010F34`, then jumps
  to `0x0101F9F4` (C startup/main init).
* Code is **Thumb-1 only**: in 29,700 explored instructions / 64,106 bytes
  there is no `MOVW/MOVT`, no `TBB/TBH`, no Thumb-2 data processing; only
  `BL`/`B<cond>` 32-bit. This is a Cortex-M0/M0+-class Yichip core.
  PPB literals: `0xE000E100` (NVIC ISER), `0xE000E180`, `0xE000E400` (IPR),
  `0xE000ED00` (SCB CPUID).
* MCU: string `YC3122_V` at `0x0101C008`; the wiki lists the D11_H (528) MCU as
  Yichip YC3122-L.
* RAM variables cluster at `0x00020004`–`0x00021D0C` (RAM base `0x00020000`);
  stack top is `0x00070000` (so SRAM extends well above the 64 KB block of
  YC3121-L; the exact size is unconfirmed).
* Peripheral data registers referenced as literals:
  `0x000F0C00`, `0x000F4240`, `0x000F8400`–`0x000F8E1C`,
  `0x000FA800`–`0x000FAF00`, `0x000FB200`–`0x000FBB40` (the wiki map's
  "restricted 0x30000–0xF0000" gap is clearly wrong for this part).
* Memory picture: code `0x01010000`–~`0x0101A000` (entropy 6.5–7.0);
  config/data region `0x0101A000`–`0x01021000` (entropy 2.0–5.4, 28–74 %
  nonzero); more code/data `0x01021000`–`0x01023F80`; the last 0x420C bytes
  (`0x01024000`–`0x0103420C`) are 100 % nonzero at entropy 6.31 and contain
  the GATT table and the SDK assert strings.

### 3.2 SDK / vendor modules (from embedded assert strings)

`Libraries\sdk\yc_adc.c`, `yc_gpio.c`, `yc_memcp.c`, `yc_rtc.c`, `yc_spi.c`,
`yc_sysctrl.c`, `yc_timer.c`, `yc_uart.c`, `yc_wdt.c`, `yc_bt_mult.c` — the
Yichip SDK, with function names embedded via assert strings, e.g.
`ADC_Init/GetResult`, `GPIO_*`, `MEMCP_*`, `RTC_*`, `SPI_Init`,
`SYSCTRL_*`, `TIM_*`, `UART_*`, `WDT`.

USB: `YICHIP FS USB`, `VCP Config`, `VCP Interface`,
`USBD_USR_DeviceDisconnected` — a full-speed USB device stack with a virtual
COM port (the wiki's "#10001" USB serial debug console; see §3.4).

Bluetooth: `SPP slave`, `YichipFPGA-1308`, `Yichip Xy Test`, `Yichip-le`,
`bt status:%s` — the dual-mode (SPP + LE) Yichip BT stack lives in the same
firmware; BLE is not a separate module.

**YC3122 SDK reference (RT-Thread BSP, 2026-12-27):** RT-Thread v5.0.1+
ships `bsp/yichip/yc3122-pos` — the Yichip YC3122 vendor SDK for the same
rev AB silicon: `yc3122.h` + `YC3122.svd` (register map), `libraries/sdk/`
(`yc_gpio.c/.h`, `yc_uart.c/.h`, `yc_wdt.c/.h`, `yc_exti.c/.h`, `yc_qspi.h`
+ `libyc_qspi.a`/`yc_qspi.lib`), `libraries/core/rom_api.h` (ROM API table:
delay 0x5020/0x5058+1, OTP, LPM sleep, QSPI flash; our image calls
`0x5059` = `FUNC_DELAY_MS_ADDR` of rev AB → confirms AB), `board_config.h`
(GPIO/UART pin map). It contains **no BT/BLE stack**. Register bases from
`yc3122.h`: `MWDT` 0xF0000, `MRCC` 0xF8400, `MSYSCTRL` 0xF8520, `MRSTGEN`
0xF8574, `MGPIO` 0xF8700, `MLPM` 0xFA800, `MRTC` 0xFAF00, `MADC` 0xFBB00.
This maps four addresses used in the 4.28 image: `0xF87C0` = MGPIO+0xC0
(GPIO input read `0x1013680`), `0xF8540` = MSYSCTRL+0x20, `0xFAA80` =
MLPM+0x280 (the `0x55/0xAA/0x17` + watchdog reset sequence `0x1016F88`),
`MWDT->KICK` key 0x5937 (feed).

### 3.3 GATT table on flash

At VA `0x01033FBF` (payload offset `0x23FBF`), little-endian wire order:

```
f2 c3 f0 ae a9 fa 15 8c 9d 49 ae 73 71 0a 81 e7   service e7810a71-...-c3f2
1e 10 9f 9f 10 0f c1 58 bd 32 b6 9e 4c 21 9c c9 d6 f8 be ...
```

The service UUID is the exact on-air byte order. The following bytes resemble
the characteristic UUID (`9f 9f ... c1 58 bd 32 b6 9e 4c 21 9c c9 d6 f8 be`,
= reversed `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f`) in a compact attribute-table
encoding (an extra `10 0f` sits where the standard encoding has `00`), so this
is the firmware's GATT attribute blob, not a conflicting UUID.

### 3.4 App-layer strings and features (recovered from code ADR/LDR xrefs)

Debug/console logs (printf-style, ASCII + GBK Chinese), around
`0x01026800`–`0x010270C8`:

* battery: `bat_vol:%.02fV,api:%d,adc:%d,lev:%d`
* temperature: `temp:%.02f,api:%d,adc:%d`
* hardware: `hardware ver:%c,api:%d,adc:%d`, `F-V:%d.%02d%c`
* sensors: `up2 adc:%d`, `dw2 adc:%d`, `PWM:%d`, `paper:%d`,
  `ref paper out:%d`, `trans paper out:%d`, `seam:%d`, `trans:%d`,
  `twineSeam:%d`, `twineTrans:%d`, `color:%d,change:%d`,
  `lightAdmitting:%d`
* link state: `bt status:%s`, `usb status:%s`, `cover status:%s`
  (GBK strings: `已连接` / `未连接`, `盒盖打开` / `盒盖关闭`, `缺纸`, `停机`)
* `paper status:%s`, `error code id:%02x`, `unsupported!`,
  `top1 send open!` / `top1 send close!`, `test print over`,
  `test_name:%s`, `get id:[%s]`, `rfid read failed`, `rfid read success`
* paper/tag numbers: `paperType : %d`, `paperHeight : %d`,
  `tailHeight : %d`, `numOfPrint : %d`, `limitNum : %d`, `color lev: %d`
* generic: `%08x `, `count: %d`, ` %d `, ` addr: %x, length: %d`, `ERR!!`,
  `time: %d-%d-%d-%d:%d:%d`, `%d-%d-%d-%d:%d:%d*`

At `~0x01026600`–`0x01026740` there is a status-dump routine that prints all
of the above in order (battery, temperature, two ADCs, PWM, paper sensors,
`bt status`, `usb status`, `cover status`, ...).

Device naming (BLE/SPP advertised name): strings `D11_Pro-`, `D11_H-`,
`D11S_H-`, `FD11_H-`, `Fust_H-` around `0x0102A18F`–`0x0102A1B4`; code builds
`D11_Pro-` + serial (`0x01014420` reads `D11_Pro-`; `0x0101DCE2`/`0x010261A2`
read `D11_H-`). The live device name is `D11_Pro-IB27010469`.

Sound/asset names: `power_on_song`, `power_off_song`, `bt_concected_song`
(sic), `bt_no_concected_song`, `key_song`, `tishi_note` — referenced from
`0x0101B7AC`, `0x01025884` (connection sound), `0x0101EF82` (`tishi_note`).

### 3.5 Protocol / firmware-update routing in code

* Packet router at `0x01015848`: inspects the command byte at packet offset 3.
  It special-cases `0x50`, `0x8E` (calibration), `0xF5` (StartFirmwareUpgrade)
  and the range **`0x90..0x9F`** (CRC32 firmware frames:
  `In_RequestFirmwareCrc 0x90`, `FirmwareCrc 0x91`, commit `0x92`,
  chunk `0x9A/0x9B`, no-more `0x9C`, check `0x9D`, result `0x9E`), and skips
  inactivity/timeout handling for `0xDC` (heartbeat). When the packet does not
  match, it calls `0x0101570C` (handler/copy) and zeroes a timer.
* `0x0101573C` is the frame-write/response helper; `0x01015924` constructs an
  `0xB5`-style status response (builds an 8-byte payload from a RAM struct);
  `0x01015988` looks like a clock/print timer using `RTC_GetCounter`.
* OTA entry: `0xF5` handler at `0x01021BCA`/`0x01021C9E` (compare `0xF5`),
  consistent with the printer-driven `0x90`-class firmware protocol already
  implemented in `niimbot-protocol::firmware`.

### 3.6 USB serial debug console (matches wiki page)

The `#10001`–`#20101` string literals are at VA `0x010244DC`–`0x01024920`, with
the command table parsed in code at `0x01024182`–`0x0102480C`:

* `#10001:V%02d.%02d,%s,1` (hardware ver + model + serial)
* `#10002:1`, `#10003:%d.%02d` (firmware ver), `#10004:%1.3f`,
  `#10005:%f.02`, `#10006:0`, `#10007:0`, `#10008:%d`, `#10009:%d`,
  `#10010:1`, `#10011:%d`, `#10012:%.3f,%.3f`, `#10013:%1.3f`, `#10015:30`
* `#20001:1/0` … `#20015:0/1`, `#20022:0/1`, `#20100:0/1`, `#20101:0/1`
* text commands: `test flash`, `test sram`, `test chroma`, `test motor`,
  `test beep`, `test get sensor`, `test set sensor`, `test print`,
  `test set id`, `test get id`, `test rfid1`, `test rfid2`, `test exit`,
  `test rfidMode`, `test get current log len`, `test get current log`,
  `test get all log`, `test set rtc`, `test get rtc`, `test rfid level:`

This is the same set as the wiki's "USB Serial debug commands" page, now
confirmed to be present in the 4.28 image.

**Live 2026-12-26 (COM5, USB VID:PID 3513:0001, printer ON):** the console
answers at 115200 with CRLF lines (silent until a full `#` / `test ` line);
`#10001*` → `#10001:V04.01,D11_Pro-IB27010469,1*39#`, `#10003*` →
`#10003:4.28*18#`, `test get rtc`/`test get sensor` dumps, `test rfid1` →
`rfid read success` (numOfPrint 58 / limit 186), `test rfid2` →
`unsupported!`, `test rfidMode n` silent setter. `#20001` needs a `*`
terminator and the full `D11_Pro-` name: `#20001 V04.01,D11_Pro-IB27010469*`
→ `#20001:1` (sets `[0x207ec+0xb]`, see `d11pro_rfid_r5.md` §2.7). The
event log is in external flash at `0x10dd000+` (`test get all log`).

### 3.7 Other data

* 7-entry function-pointer table at VA `0x010334BC`:
  `0x010164F5, 0x010165A5, 0x010165B5, 0x010165E5, 0x01016555, ...` (SPI/flash
  ops, not resolved further).
* Raw ASCII runs ≥ 4 characters: 1,908 (includes code noise); the SDK
  assert strings and the debug/status strings above are the meaningful ones.

### 3.8 Command dispatch: 47 supported opcodes **[static]**

Boot code `0x0101C8E0` builds a 256-byte `opcode → index` array at RAM
`0x000203D0` from a handler table (pointer at RAM `0x000203C8` = `0x00020188`,
count at `0x000203CC` = `0x2F` = 47). Each 12-byte entry is
`{u16 opcode, u16 pad, u32 handler|1, u32 0}`. `0x0101570C` dispatches a
received frame through that index.

Supported request opcodes on D11 Pro 4.28 (handler VAs):

```
01 PrintStart            010183B4   50 ?->0x60 (undoc)      01015924
03 PageStart             010146F4   52 PrintingHistory      01013A44
05 PrinterLog            0101C914   54 RfidSuccessTimes     01016250
07 PrinterConfig2        010250E8   58 SoundSettings        0101CB04
09 GetKeyFunction        0101F050   59 GetPaperInfo (stub)  0101DF44
0B AntiFake              0101DE08   5A PrintTestPage(stub)  0101DF22
13 SetPageSize           01018144   80 ?->0x81 (undoc)      0101B590
15 PrintQuantity         010180E0   82 PowerOff (undoc)     0101B584
1A RfidInfo              0101525C   83 PrintBitmapRowIndexed 01012D10
20 PrintClear            010150C0   84 PrintEmptyRow        010132D4
21 SetDensity            01018024   85 PrintBitmapRow      01014764
23 SetLabelType          01018310   86 PrinterCheckLine    010142B0
27 SetAutoShutdownTime   01017FA8   8A PrintBitmapRowDoubleColor 010149C0
28 PrinterReset          01017FE8   8B ?->0x8C (undoc)      01023254
40 PrinterInfo           01014380   8D PrintBitmapRowGray  01015340
91 FirmwareCrc           01011ACC   8E LabelPositioningCalibration 01017DC8
92 FirmwareCommit        01011AA8   9B FirmwareChunk        01011B00
9C FirmwareNoMoreChunks  01011EB8   A3 PrintStatus         0101C6A0
A4 ?->0xB4 (undoc)       0101C850   A5 PrinterStatusData   0101C888
A6 Pause                 0101CA00   AF GetPrinterCapabilities 01023338
C1 Connect               0101405C   C3 PrinterFree         0101C67A
DA CancelPrint           01012AD4   DC Heartbeat           010150E4
E3 PageEnd               01014084   F3 PrintEnd            010141FC
F5 StartFirmwareUpgrade  01013DF0
```

Documented commands **absent** from the table (hence the `0x00 01` reply):
`0x0D` PrintQuality, `0x0F` Tube, `0x17` TemplateHistory, `0x19` PrinterUsage,
`0x1C` RfidInfo2, `0x22` SetPrintSpeed, `0x26` SetLanguage, `0x2C` SetPrintMode,
`0x2D` SetLabelMaterial, `0x2E` SetVolume, `0x2F` SetAntiSetter, `0x5C` HalfCut,
`0x70`, `0x87` CompressCommand, `0xA1`/`0xA2` Wi-Fi, `0xA7` CompressImage.
So **compression (0x87/0xA7) is not implemented on the D11 Pro**, consistent
with its capability fields. Where the other models implement these:
`analysis/firmware_cloud_survey.md` §5 (`0x0D` B31/K2, `0x1C` B18/N1, `0x2E`
+ `0x70` H1/H1S, `0x87`/`0xA7` K2, `0x89` K2/B31, `0x30` B31/B1).

`analysis/tools/fw_dispatch.py` reproduces the table from the firmware file.

Notable handlers read so far:

* `0x59` `0x0101DF44`: literal stub response `0x69 04 00 24 00 24`.
* `0x5A` `0x0101DF22`: stub response `0x6A 01 <stale stack byte>` (data byte
  never written → 03 then 02 across runs).
* `0x28` `0x01017FE8`: answers `0x38 01`; calls `0x01024B08` (writes a
  settings/state block at RAM `0x20920` with fixed values 3/3/1/3/1/1/1/2)
  and `0x010253C0` (checksum over `0x20920+4` len 0x138, persists the 0x13C
  block to flash `0x010FF000`). It is a **settings reset + persist**, not a
  reboot and not a BLE reset.
* `0x50` `0x01015924`: responds `0x60` with 4 u16 BE from RAM `0x3CB12`
  (`+4`, `+8`, `+6`=battery ADC ch1, `+0xa`=battery ADC ch2), sets
  `[0x207ec+0x1c]=1` and arms timer `0x10204A4(200, 1400, 0)`; the main loop
  then pushes `0x60` frames until the timer expires and sends `0x61 [01]`.
  → telemetry stream start/stop (`analysis/d11pro_opcodes_heartbeat.md` §1.1).
* `0x80` `0x0101B590` → `0x81` 1 byte: print-ready check (0 ready, 1 cover
  open, 2 lack paper, 3 job busy, 8 other); on ready sets `[0x2080c]=1`,
  `[0x207ec+4]=0`, `[0x20104]=0`.
* `0x8B` `0x01023254` → `0x8C` 1 byte: same check, requires data byte 1, on
  ready sets `[0x2080c]=1`, `[0x207ec+4]=0`, `[0x20104]=1` (data != 1 → `0x00 01`).
  See `analysis/d11pro_opcodes_heartbeat.md` §1.2.
* `0xA4` `0x0101C850`: static 2-byte table only: `00 78` (120) for data byte 2,
  `00 DC` (220) for data byte 1/other.
* `0x82` `0x0101B584` → `0x01020B4C`: undocumented PowerOff (plays
  `power_off_song`, loops).

### 3.9 Compressed RAM init image and unpacker **[static]**

At VA `0x01033F6C` there is an IAR-style init record
`{src=0x01033F8C, dst=0x00020004, len=0x7C4, fn=0x01011356}`; a second record
`{0x0103420C, 0x207C8, 0x28B08, 0x0101AA62}` follows the image end (not
resolved further). `0x01011356` is an LZ-style unpacker:

* flags byte: bits 2..0 = literal count (`0` → next byte), bit 3 = match mode,
  bits 7..4 = run count (`0` → next byte); copies `n_lit-1` literal bytes;
* bit 3 clear: emit `n_run` zero bytes;
* bit 3 set: next byte is a back distance, emit `n_run + 2` bytes from earlier
  output.

Unpacking yields 1988 bytes at RAM `0x00020004`–`0x000207C7` and consumes the
compressed stream exactly to the end of the image (`0x0103420C`). It contains
the handler table pointer/count and the 47×12 table at `0x00020188` (§3.8),
plus other initialized RAM data. `analysis/tools/fw_dispatch.py` implements
the unpacker.

---

## 4. Discrepancies with the community wiki (found on the real device / image)

1. **Heartbeat types:** wiki says type 2 = PrinterInfo (`0xde`). Real D11 Pro:
   type 2 → `0xdf` 12 zero bytes; type 3 → `0xde` (valid PrinterInfo);
   type 1 → `0xdd` 10 B; type 4 → `0xd9` 11 B.
2. **RTC getter:** payload is 2 bytes `[02 02]`, not `[item, op, 01]`; the
   3-byte form returns `02 00`.
3. **PrinterInfo unsupported types** reply with cmd `0x00`, data `01` (not a
   timeout, not `0x00` in the expected `0x4x` slot). Speed read/write and
   PrintMode get/set are unsupported on this model despite `SpeedRange`
   `1..5` in the capabilities.
4. **PrinterReset `0x28`** answers `0x38 01` but does not reboot the printer
   and does not reset its BLE stack.
5. **BluetoothAddress `0x0d`** is returned in normal order, not reversed as
   the wiki says.
6. **GetPaperInfo `0x59`** returns a hard-coded 4-byte stub (`00 24 00 24`,
   handler `0x0101DF44`), not the 18-byte layout.
7. **PrintTestPage `0x5A`** is a stub: `0x6A` len 1 with an uninitialised stack
   byte (03, then 02), starts nothing.
8. **Undocumented opcodes in 4.28:** `0x50→0x60`, `0x80→0x81`, `0x82` PowerOff,
   `0x8B→0x8C`, `0xA4→0xB4`.
9. **Compression `0x87`/`0xA7` etc.** are absent from the firmware handler
   table (47 opcodes, §3.8), not just "untested".

---

## 5. Remaining unknowns

* Whether the printer persists BLE/classic bonds across power cycles.
* True function-level names for the app code: three naming passes are in
  `analysis/d11pro_opcodes_heartbeat.md` §5, §6 and §7 (all 47 handler entry
  functions, reply codes, shared helpers such as `send_frame`, `event_log_push`,
  `print_cache_alloc/free`, `row_commit`, `rtc_set_datetime`,
  `battery_percent_compute`, `send_print_error`, `value_to_state_code`,
  `calibration_start`; plus the `0x58` request layout, the `0x47700` capability
  blob, per-row pixel packing for `0x83`/`0x85`/`0x8D`, the sound player and
  the OTA chunk/flash path); the BLE stack is not in the image.
* Per-model differences for D11 (203 dpi) and other families: the D11 23.11 vs
  D11 Pro 4.28 diff (opcode set 39 vs 47, model code 512, PrinterInfo type
  map, 4-byte PrintStatus, heartbeat types, no `0xAF`) is in
  `analysis/d11_23.11_vs_d11pro_4.28.md`; other families still need their own
  images.
* Gray `0x8D` printing, calibration `0x8E` and `PrintQuantity 0x15` have not
  been exercised on hardware (with a label for 0x8D/0x15; 0x8E feeds paper).
  The desktop app + CLI gray path now exist (`print_label(..., gray)` →
  `print_gray_job`, page color 3) but the actual gray printout is unvalidated.
* The "GATT blob" is the compressed RAM-init stream (`0x1033F8C`, unpacked to
  RAM `0x20150`-`0x20187`, service UUID at `0x20167`); the BLE stack that
  walks it is not in the image (ROM/precompiled), so the Yichip record
  encoding still needs the Yichip SDK format or a live RAM trace.
* `0x50`/`0x60`/`0x61` (telemetry push), `0x80`/`0x81` and `0x8B`/`0x8C`
  (print-ready check/arm), `0xA4`/`0xB4` (static 220/120 parameter), the
  `0xDD`/`0xD9` heartbeat fields and PrintStatus bytes 4–5 are now named from
  the firmware — see `analysis/d11pro_opcodes_heartbeat.md`.
