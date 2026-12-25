# D11 Pro firmware pull and initial analysis

Date: 2026-12-17. Target: NIIMBOT D11 Pro (hardware code 531 / `0x0213`,
serial `IB27010469`, current firmware 4.27).

## How to pull from the official API

Community wiki reference:
<https://printers.niim.blue/other/niimbot-cloud/#machinecascadedetail>

```http
POST https://print.niimbot.com/api/firmware/machineCascadeDetail HTTP/1.1
Content-Type: application/json
niimbot-user-agent: AppVersionName/999.0.0

{"machineName":"D11_Pro","firmVersion":"4.27"}
```

The response's `data` contains the firmware metadata:

- `hardwareName`: `D11_Pro`
- `version`: `4.28`
- `description`: `优化蓝牙连接` (Bluetooth connection optimisation)
- `url`: `https://oss-print.niimbot.com/public_resources/font/2e707be0614d6f4e873745efe6d6dd33.bin`
- `isUpdate`: `false` for both `D11_Pro` and `D11_H` (the same URL is returned
  for both models, so the image is shared by the D11_H/D11_Pro family).
- `md5` field: `49C96124` (API metadata, not the full MD5 of the file).

Download the `url` with the same `niimbot-user-agent` header. This is a
one-off pull; no account/token is needed.

### Reproducible script

```powershell
python analysis\lab\pull_firmware.py --machine D11_Pro --version 4.27
```

The script prints the metadata, saves `local/firmware/D11_Pro_4.28.bin` plus a
`.txt` sidecar, and validates the image. `local/` is git-ignored.

### Validation of `D11_Pro_4.28.bin`

| Field | Value |
|---|---|
| Size | 148,008 bytes (0x1C header + 147,980 payload) |
| Signature | `0x18` ✓ |
| Header CRC32 (0x00..0x17, bytes 1..3 zeroed) | `0x1AE4E2A2` ✓ |
| Payload CRC32 | `0x547746BB` ✓ |
| Version field | `0x01AC` = 428 → **4.28** |
| Model field | `0x0210` = 528 (shared D11_H / D11_Pro family image) |

The payload starts at file offset `0x1C` with `00 00 07 00 cd 00 01 01 ...`.
Entropy alternates between ~6.9 in code/string regions and ~2.7 in a large
zero/low-entropy region near file offset `0x1C01C` (likely .bss or a
constant table). There are ~1,228 printable ASCII strings.

## Initial static observations

Strings (payload-relative offsets) of interest:

| Offset | String |
|---|---|
| `0x4038` | `..\..\..\Libraries\sdk\yc_bt_mult.c` |
| `0x44d0`, `0x1a1b4` | `D11_Pro-` (also `D11S_H-`, `FD11_H-` nearby) |
| `0x7447` | `BT:%4.1f` |
| `0x9098` etc. | `..\..\..\Libraries\sdk\yc_uart.c`, `yc_spi.c`, `yc_adc.c`, `yc_timer.c` |
| `0x16aac` | `bt status:%s` |
| `0x19fb7` | `SPP slave` |
| `0x1a26e` | `bt_concected_song` / `bt_no_concected_song` |
| `0x16ffc` | `addr: %x, length: %d` |
| `0x1a49a` | `motor_step_callback` |

Preliminary conclusions:

- The main MCU firmware uses the vendor "YC" SDK, including a dual-mode
  Bluetooth stack (`yc_bt_mult.c`, `SPP slave`). Both Classic SPP and BLE live
  on the same Bluetooth controller/MCU; the printer name exposed to Windows
  (`D11_Pro-IB27010469`) matches the `D11_Pro-` string plus serial.
- The BLE GATT service/characteristic UUIDs are not stored as ASCII strings;
  they will be binary 16-byte constants in the attribute table.
- The 4.28 update was explicitly described as Bluetooth connection
  optimisation, which is relevant to the current Windows BLE disconnect on
  first GATT operation.
- Since 4.28 is the only image served for D11_H/D11_Pro and the header model
  is `0x0210` (528), the Windows hardware `PrinterInfo 0x08` value `0x0213`
  (531) is a higher-level hardware code; the firmware header uses the shared
  family id.

## Flashing protocol (how an update is pushed)

From the community wiki (`proto.md`, `flashing-firmware.md`) and verified
against NiimBlueLib's `protocol.ts` / `packet_generator.ts`:

1. `StartFirmwareUpgrade` (`0xF5`, **ordinary** frame) with payload
   `[major, minor]` (e.g. `[4, 28]`) -> `In_StartFirmwareUpgrade` (`0xF6`).
2. `In_RequestFirmwareCrc` (`0x90`, CRC32 frame) -> client sends
   `FirmwareCrc` (`0x91`, index 0, 4-byte big-endian CRC32 of the **whole file**).
3. The printer requests 200-byte chunks with `In_RequestFirmwareChunk`
   (`0x9A`, index = chunk number). Client answers with `FirmwareChunk`
   (`0x9B`, same index, up to 200 bytes). The printer may return
   `In_FirmwareResult` (`0x9E` data `[0]`) at any point to reject the image
   (e.g. downgrade protection).
4. Stop when the requested chunk offset is past the image; send
   `FirmwareNoMoreChunks` (`0x9C`, index 0, payload `[1]`).
5. Wait for `In_FirmwareCheckResult` (`0x9D`, payload `[1]` = CRC ok).
6. Send `FirmwareCommit` (`0x92`, index 0, payload `[1]`); wait for
   `In_FirmwareResult` (`0x9E`, payload `[1]` = success). The printer restarts
   or powers off afterwards and should be power-cycled.

CRC32 frames use `55 55 cmd index:u16 len data crc32:u32 AA AA`; the CRC
covers `cmd`, both index bytes, `len` and `data`. Incoming CRC32 frames are
recognized by command id (`0x90`, `0x9A`, `0x9D`, `0x9E`), so they coexist
with ordinary protocol frames in the reassembler.

For `D11_Pro_4.28.bin`: whole-file CRC32 is `49C96124` (matches the API's
`md5` metadata field, which is actually this CRC32), 148,008 bytes = 741
chunks of 200 bytes.

## Implemented firmware mode

- `niimbot-protocol::firmware::plan_image`: validates signature, header CRC,
  payload CRC, returns version/model/chunk plan/whole-image CRC32. Compressed
  DEFLATE containers are rejected for now.
- `niimbot-protocol::firmware::check_compatibility`: requires matching model
  (D11_H 528 and D11_Pro 531 share the 528 image family), same major firmware
  version and a strictly newer minor version; `force` downgrades these to
  warnings. Downgrade protection on the printer still applies.
- `PrinterSession::firmware_upgrade`: runs the printer-driven sequence above
  over BLE or serial, with CRC32 frame parsing in the reassembler.
- Mock printer simulates the printer side (starts with `0xF6` + `0x90`, serves
  chunk requests, validates reconstructed bytes against the announced CRC,
  answers `0x9D` and `0x9E`).
- CLI:
  ```powershell
  cd rust
  cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28.bin
  # dry-run: validates and prints version/model/CRC/chunks, sends nothing
  cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28.bin --flash --mock
  # end-to-end against the virtual printer (model 531, fw 4.27 -> 4.28)
  cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28.bin --flash --port COM11
  # real D11 Pro over classic SPP (requires Windows pairing -> COM port)
  ```
  `--force` bypasses model/version guards (dangerous). CLI printing/status
  commands also accept `--port COM11` now `serial` is a default feature.
- Desktop app backend commands `validate_firmware` / `flash_firmware` (and MCP
  tools of the same name; MCP flashing additionally requires `confirm=true`)
  plus a Firmware update section in Device settings with explicit confirm.

- **Flashed to 4.28 on 2026-12-17** through `niimbot firmware --flash
  --port COM4`: 741 chunks, whole-image CRC32 `49C96124`, printer answered
  `FirmwareResult 0x9E = 1` (commit accepted). Re-querying `PrinterInfo 0x09`
  on COM4 returned bytes `[4, 28]`, model `0x0213` (531). Firmware update used
  no labels. Native IPP bridge was restarted on COM4 after flashing.
- **Post-flash BLE tests (2026-12-17, 4.28 after manual power cycle):**
  `PrinterInfo 0x09` returned `[4, 28]` before the power cycle; after power
  cycle the printer was re-paired over BLE (unpaired old bond, custom pairing
  succeeded) and tested again: still disconnected on `start_notify`
  ("Could not start notify ... Unreachable") and on `write-without-response`.
  Unpairing BLE restored classic SPP earlier, but after the printer later
  went idle/asleep it disappeared from BLE scan and COM4 returned Windows
  error 1231 ("network location unreachable"), so the printer needs another
  power cycle before printing again. BLE remains unusable on this Windows
  host/adapter (MediaTek RZ616) with 4.28; classic SPP + native IPP is the
  working path.
- **BLE root cause found (2026-12-25, live on the D11 Pro / fw 4.28):** the
  "drops on first GATT operation" symptom is caused by the **Windows BLE
  bond**, not the printer. Unpaired: MTU 244, read/notify/Connect/Heartbeat
  work across 6 consecutive sessions. After `BleakClient(pair=True)` created
  a bond (`BTHUSB` event 8 at 17:06:14), every new connection kept MTU 23
  and its first GATT op failed with `Unreachable` (0x800704CD), even after a
  printer power cycle. `WinRT DeviceInformationPairing.unpair_async()`
  restored it immediately. Do not pair the D11 Pro on Windows; see
  `analysis/d11pro_verified.md` §2 and `analysis/lab/niimbot_lab.py`.

## Deeper static findings (2026-12-17)

Using `analysis/lab/firmware_inspect.py` (Capstone + string/UUID scans):

- **Architecture:** ARM Cortex-M0-class Thumb-1 code; the payload starts with
  a vector table (initial SP `0x00070000`, reset vector `0x010100cd`), loaded
  at `0x01010000` (matches the YC/Yichip low-mapped SRAM and peripheral
  layout seen in the B1 notes). The reset handler and startup/memcpy code
  disassemble cleanly at that base.
- **Bluetooth stack:** strings at payload offsets `0x4038` (`yc_bt_mult.c`),
  `0x7447` (`BT:%4.1f`), `0x16aac` (`bt status:%s`), `0x19fb7` (`SPP slave`)
  and `0x1a26e` (`bt_concected_song` / `bt_no_concected_song`) confirm the
  YC dual-mode Bluetooth stack handles both classic SPP and BLE in the same
  firmware image.
- **Device names:** `D11_Pro-` at payload offsets `0x44d8` and `0x1a1b4`
  (plus `D11_H-`, `FD11_H-`, `D11S_H-`) are the prefixes used to build the
  advertised Bluetooth name; the suffix is the printer serial (`IB27010469`).
  -4.28 韌體已透過 COM4 實際刷入成功（741 chunks, CRC32 `49C96124`, FirmwareResult=1），重新查詢 PrinterInfo 0x09 確認版本 `[4, 28]`、型號 531；尚未花費標籤。刷寫後第一次 BLE 測試（未斷電重開）仍會在 start_notify 斷線，等待重新上電後再測。
- **Live GATT confirmation (2026-12-17, firmware 4.27, printer on):**
  Windows/Bleak scanning shows the printer at BLE `C0:AF:5C:01:04:69`
  (`D11_Pro-IB27010469`). GATT service discovery exposes:
  - service `e7810a71-73ae-499d-8c15-faa9aef0c3f2` (handle 8)
  - characteristic `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` (handle 9,
    properties read + write + write-without-response + notify)
  - CCCD `00002902-...` (handle 11)
  So the public characteristic UUID is correct; the static table bytes at
  `0x23fd1` are a compact/overlapping representation, not a different UUID.
  However, every first GATT operation after discovery — `read_gatt_char`,
  `start_notify` (CCCD write), or `write-without-response` — immediately
  disconnects; even a fresh connect + write-only drops. Windows classic SPP
  on the same printer remains reliable (paired as `00:AF:5C:69:04:01`, COM4).
- **Firmware GATT table detail:** the NIIMBOT service UUID
  `e7810a71-73ae-499d-8c15-faa9aef0c3f2` is present at payload offset
  `0x23fbf` in little-endian on-air byte order
  (`f2 c3 f0 ae a9 fa 15 8c 9d 49 ae 73 71 0a 81 e7`). The bytes immediately
  after it (`9f 9f 10 0f c1 58 bd 32 b6 9e 4c 21 9c c9 d6 f8 be`) resemble the
  reversed characteristic UUID but are not the plain 16-byte value; live GATT
  discovery confirms the characteristic UUID is standard, so this is a
  compact table layout rather than a model-specific UUID.
- No literal pointer table referencing the BT status strings was found with
  naive 32-bit LE scans at either `0x01000000` or `0x01010000`, so the next
  disassembly step is targeted code-path tracing (vector/xrefs to the BLE
  init and GATT table around `0x23fbf`) rather than string-xref shortcuts.
- The 4.28 update is still the only image served for D11_H/D11_Pro; it has
  not been flashed, and the printer was not connected/paired at the time of
  this analysis (only an unrelated SPP `COM10` device was present; no D11
  PnP device).

## Next analysis steps

1. Identify the CPU/architecture and load base (vector table candidate at
   payload offset 0: `00000700 cd000101 ...`) with a disassembler (Ghidra /
   Binary Ninja / radare2).
2. Locate cross-references to `bt status:%s`, `SPP slave`, `BT:%4.1f` and
   `yc_bt_mult.c` strings; map the BT init/advertising/connect callbacks.
3. Locate the 16-byte little-endian encodings of the NIIMBOT service UUID
   `e7810a71-73ae-499d-8c15-faa9aef0c3f2` and characteristic
   `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` in the GATT table; inspect
   permissions (encryption/authentication required) and CCCD defaults.
4. Compare behaviour with the Windows probe (`connected: True` then immediate
   disconnect on the first GATT read/notify) and test with a non-Windows
   central (e.g. Android/Linux BlueZ) to separate printer vs Windows stack
   behaviour.
5. Flash 4.28 only through the official app / niim.blue after re-pairing;
   verify BLE again before considering any reverse-engineered workaround.

Do not flash modified images; a bad image bricks the printer.
