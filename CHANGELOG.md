# Changelog

All notable changes to this project are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/), versioning: SemVer.

## [Unreleased]

### Added
- Desktop release builds for Windows and macOS (2026-12-27):
  * Windows: `npm run tauri build` with `bundle.targets = "all"` produced the
    NSIS installer (`NIIMBOT Label Studio_0.5.0_x64-setup.exe`, 4.60 MiB) and
    the MSI (`NIIMBOT Label Studio_0.5.0_x64_en-US.msi`, 6.46 MiB) locally —
    verified end to end (release binary built, both bundles generated).
  * macOS: universal (`--target universal-apple-darwin`, arm64 + x86_64)
    `.app` + `.dmg`; macOS bundles cannot be cross-compiled from Windows
    (Tauri macOS deps pull `objc2-exception-helper`, a C shim needing the
    macOS toolchain), so the build runs on a Mac or the CI workflow below.
    `cargo check --target aarch64-apple-darwin` passes for `niimbot-render`,
    `niimbot-transport` (ble + serial), `niimbot-protocol` and `niimbot-cli`.
    Added `src-tauri/Info.plist` (`NSBluetoothAlwaysUsageDescription` /
    `NSBluetoothPeripheralUsageDescription` for CoreBluetooth); the non-Windows
    PDF rasterizer lookup also checks `/opt/homebrew/bin`, `/usr/local/bin`
    and `/opt/local/bin` (Finder-launched apps get a minimal PATH).
  * `.github/workflows/release.yml`: builds windows-latest (NSIS + MSI) and
    macos-latest (universal `.app` + `.dmg`), uploads artifacts, attaches
    them to a GitHub release on `app-v*` tags; optional Apple signing /
    notarization via `APPLE_*` repository secrets.
  * `app/README.md`: new "Release builds" section (outputs, requirements,
    unsigned-Gatekeeper note, PDF tool requirements on macOS).
- Label Studio app: D11 Pro findings wired into the desktop app (2026-12-27):
  * `print_label(json, gray?, consolePort?)` and `print_batch(labels,
    copies?, consolePort?)` send the USB-CDC console `#20001` R5 unlock line
    before every print job (batch: before every copy) when a console port is
    configured — on the 1-bit and the 16-level grayscale path alike. The line
    is built from the printer's own `PrinterInfo` identity (`0x08` model,
    `0x0b` serial, `0x0c` hardware version) and checked against the
    `#20001:1*NN#` reply/checksum.
  * New commands `console_unlock_line` (dry run) and `unlock_rfid(consolePort)`;
    Print tab → "RFID unlock (USB-CDC console)": console port (USB-CDC ports
    suggested from the serial-port list, VID:PID 3513:0001), "Unlock before
    every print (1-bit and grayscale)" toggle, "Send unlock now" showing the
    line and reply.
  * Consumable panel: `rollLimitState` (ok / at-limit / over-limit) and
    warnings when `used == / > limit` (firmware `0xDB 14 WriteRfidFail`) that
    point at the console unlock or a new roll.
  * Device dialog: RFID success counter (`0x54` → `0x64`), sound settings
    (`0x58` → `0x68`, Bluetooth / power-on get + set) and printer reset
    (`0x28` → `0x38`, no reboot on 4.28); `device_settings` learns the
    `times` / `sound` / `reset` actions.
  * Tests: Rust — `#20001` plan built from the mock printer identity, live
    reply checksums (`#20001:1*38#` / `#20001:0*39#`), `0x54`/`0x58`/`0x28`
    command payloads + reply parsing, mock round-trip; TS — `rollLimitState`.
- D11 Pro live session 2026-12-27 (R5 flash attempt + USB-CDC path):
  * Flash of the patched image was attempted with owner approval — 5 runs
    (SPP COM4 `--force` unlock 4.28; SPP unlock v429; owner power cycles with
    USB cable on / off; SPP pure official 4.28 body with version bumped to
    4.29; BLE GATT flash via `local/hw_20261225/ble_flasher.py`, MTU 244,
    741 chunks ~280 s). Every run got `0x9D=1`, `0x9E=1` (event `0x608`) and
    a watchdog reset, but `0x40 09` kept answering `04 1c` and the tag `used`
    still advanced after a print → the staged image never becomes the running
    one (`analysis/d11pro_rfid_patch_image.md` §8). Patch route blocked; the
    device stays on stock 4.28.
  * `niimbot unlock --port COM4 --console-port COM5` verified live
    (`COM5: -> #20001 V04.01,D11_Pro-IB27010469*`, `<- #20001:1*38#`), and
    `niimbot image --port COM4 --input local/test-144x472.png --console-port
    COM5` sent the line before the job then printed (`used` 63 → 64).
  * Full-length test prints 144 × 472 dots (40 mm): `local/test-144x472.png`,
    `local/column-ruler-144x472.png`, `local/gray-test-144x472.png` (earlier
    prints were 160/240 rows → only half the label length); `-safe.png`
    variants inset 1 mm for the rounded-end bleed band.
  * Yichip YC3122 SDK/register map found in the RT-Thread BSP
    `bsp/yichip/yc3122-pos` (v5.0.1+): `yc3122.h` / `YC3122.svd`,
    `yc_gpio/uart/wdt/exti`, `rom_api.h` (confirms rev AB via
    `0x5059` = `FUNC_DELAY_MS_ADDR`; maps `0xF87C0`=MGPIO+0xC0,
    `0xF8540`=MSYSCTRL+0x20, `0xFAA80`=MLPM+0x280, `MWDT`=0xF0000) — but no
    BLE stack (see `ROADMAP.md`).
- R5 RFID findings as Rust CLI tools (offline; `analysis/d11pro_rfid_r5.md`
  §4.1): (1) USB-CDC debug console driver — `niimbot-protocol::console`
  (live reply checksums `*NN#` = XOR after `#`, `#20001` line builder with the
  `V04.` + 20-char + last-10 `[A-Z0-9]` rules, reply/identity parsers,
  `LineBuffer`), `niimbot-transport::console::{ConsoleLink, UsbConsole}`
  (115200 8N1, DTR/RTS, CRLF), `niimbot unlock [--port COM4] --console-port
  COM5 [--name …] [--hw-version 04.01] [--dry-run]` (`#20001
  V04.01,D11_Pro-<serial>*` → `#20001:1*38#`; warns when the name lacks the
  model prefix) and `--console-port COM5` on `print`/`image`/`batch` to send
  the line before every job (cleared at PrintEnd); (2) `niimbot firmware
  patch [--preset unlock] [--patch …] [--only] [--bump-version] [--list]
  [--flash --port COM4|--mock [--force] [--yes]]` — Rust port of
  `analysis/tools/fw_patch.py` (`niimbot-protocol::firmware_patch`, same 5
  patches/presets, payload+header CRC32 recomputed and verified, dry-run by
  default, `--flash` asks to type `flash`; output byte-identical to the
  Python-built `D11_Pro_4.28_rfid_unlock*.bin` images); (3) `niimbot rfid-tag
  {show,decrypt,encrypt,reset,make}` (`niimbot-protocol::rfid_tag`, port of
  `rfid_tag_tool.py`: TEA-ECB with the `0x207a8` key, CRC32 pair, `reset
  --new-uuid`, `make`/`clone`, `--out` for 120 raw bytes; matches the Python
  ciphertext vectors); `niimbot rfid` now shows `used N / limit M (remaining)`
  plus at/over-limit warnings (`remaining`/`warnings` in JSON). Mock printer
  answers `PrinterInfo 0x0b` serial and `0x0c` hardware version
  (`with_console_identity`); tests cover console line/reply parsing, a fake
  `ConsoleLink` over the mock session, firmware patch build/verify, the
  `--flash` confirmation (binary test) and the rfid-tag vectors.
- D11 Pro USB-CDC debug console verified live (COM5, USB VID:PID 3513:0001,
  2026-12-26, printer ON: COM4 SPP alive at the same time): `#10001*` →
  `#10001:V04.01,D11_Pro-IB27010469,1*39#`, `#10003*` → `#10003:4.28*18#`,
  `test get rtc`, `test get sensor` (battery 8.33 V, temp 22.13 ℃, paper/cover
  status, `error code id:00`), `test rfid1` → `rfid read success` (numOfPrint
  58 / limit 186), `test rfid2` → `unsupported!`, `test rfidMode n` (silent
  setter), `test get current log len`/`test get all log` (5 ext-flash log
  files at `0x10dd000`–`0x10e1000`). `#20001` needs a `*` terminator and the
  full model-name prefix: `#20001 V04.01,D11_Pro-IB27010469*` → `#20001:1`
  sets `[0x207ec+0xb]` (the argument is sprinted into the persisted name field
  `[0x20818+4]`; bare serial renames the unit, `D11_Pro-` also hits the model
  prefix table → `0x0213`). Log `local/hw_20261225/com5_console.txt`;
  `analysis/d11pro_rfid_r5.md` §2.7, `analysis/d11pro_verified.md` §3.6.
- D11 Pro CLI/session job-control + settings commands: `niimbot pause` /
  `resume` (`0xA6 [01]/[02]` → `0xB6 [01]`; busy → `0xDB [05]`), `niimbot
  cancel` (`0xDA` → `0xD0 [01]` idle / `[00]` busy), `niimbot auto-shutdown
  <1..4>` (`0x27` → `0x37 [01]/[00]`, readback PrinterInfo `0x07`),
  `niimbot printer-reset` (`0x28` → `0x38 [01]`, no reboot);
  `PrinterSession::{pause, resume, cancel_print, set_auto_shutdown_time,
  printer_reset}`, `opcodes::{SET_AUTO_SHUTDOWN_TIME, PRINTER_RESET, PAUSE,
  PRINT_ERROR}` (+ `_RESP`), mock handlers (`0x27`/`0x28`/`0xA6`/`0xDA` +
  PrinterInfo `0x07`), session + CLI tests; the `0xA6` reply code corrected to
  `0xB6` in `analysis/d11pro_opcodes_heartbeat.md` (was guessed `0xA7`).
- D11 Pro CLI/session info commands (firmware-verified opcodes):
  `niimbot rfid` (`0x1A`→`0x1B` RfidInfo: uuid/barcode/serial/capacity/used/
  type, lock warning when `used > limit`), `niimbot times` (`0x54`→`0x64`
  RfidSuccessTimes), `niimbot sound` (`0x58`→`0x68` get/set `bt`/`power`,
  `[mode, target, value]`; set reply `[01, target, 01]`, get reply
  `[02, target, value]`). `niimbot-protocol::payload::{RfidInfo,
  parse_rfid_info, parse_rfid_success_times, parse_sound_settings}`,
  `PrinterSession::{rfid_info, rfid_success_times, sound_setting,
  set_sound_setting}`, mock handlers for `0x58`/`0x54`/`0x1A`, and tests
  (39-byte live RfidInfo sample + session roundtrip).
- ADR reference pass (`analysis/tools/fw_strrefs.py`, `analysis/firmware_cloud_survey.md`
  §9): Thumb `adr` immediates are PC-relative (target = align4(addr+4) + imm),
  which was why earlier string-ref scans returned nothing. P18/P1S command
  strings now mapped to code sites: `INQUIRY` 0x080033DA, `VERSION`
  0x0800345E (+ reply format 0x0800347E), `VALUE` 0x08003530, `ERROR,VALUE?`
  0x08003594, `OK,RFID`/`ERROR,RFID` 0x08005988/0x080059CC, second block
  0x0801Axxx (PRINT/RFID/INQUIRY/DATE). B203: `..\yc_1021w\yc_1021w.c` →
  yc_1021w SDK; send-frame guard at 0x080087xx (`cmd locked!!`,
  `temp buff is full`). Hardware re-enabled by owner: read-only COM4
  `spp_lab.py status` answered (0xC2 03 / 0xB5).

- Non-YC switch inventory + P18/P1S reference scan (`analysis/tools/fw_switch_map.py`,
  `analysis/firmware_cloud_survey.md` §8): all `tbb/tbh` switches decoded per
  image (A63/B32/Z401, B203, B3S, B21-C2B/B21S-C2B, B21-L2B, B21; 16–28 each,
  up to 48 cases) — the largest switches are RAM-state selectors (42-case tbh
  on a RAM byte) or text/console dispatchers (48-case tbb after an ASCII-digit
  parse), not the binary opcode map; B203 `55 55` frame parser is a 11-state
  byte state machine (`[r4+0x109]`, tbb `0x08016186`, `cmp #0x55`/`#0xAA`).
  No opcode→handler table/switch found for the non-YC images (unresolved);
  P18/P1S command strings have no literal/ADR/movw references (unresolved);
  B16 / Hi-NB-D11 have no switches (Hi-NB-D11 RTOS task strings); the B1 Pro
  `{len, 0x8000}` chunk chain exists only in B1 Pro (14 steps).

- Non-YC image follow-up (`analysis/firmware_cloud_survey.md` §7,
  `analysis/tools/fw_table_scan.py`): scanned the non-YC images for
  `{op, handler}` tables (none; the B203 `0x0801F79C` 12-byte look-alike is
  retracted — its targets point into strings/data) and counted `tbb/tbh`
  switches (16–28 per `0x08000000` image, up to 48 cases; none in B16 /
  Hi-NB-D11). B1 Pro 2.18 payload structure decoded: `{u32 total=0x759A0,
  u32 chunk=0x8000}` + 15 chunks `{comp_len, uncomp_len}` (walk ends at the
  payload end, sum = 0x759A0); chunk bytes still high-entropy (unknown
  codec/encryption). P18/P1S 2.15 (identical): 20-byte header, `0x0801xxxx`
  pointer table at `0x14`, ASCII command protocol (`INQUIRY`, `VERSION`,
  `OK,RFID<...>`, `test ...` console).

- New YC-family opcodes named (`analysis/firmware_cloud_survey.md` §5):
  `0D` PrintQuality (B31 2.27, K2 1.16), `1C` RfidInfo2 (B18 3.54, N1 5.11),
  `2E` SetVolume (H1/H1S 3.13, reply 0x3E), `70` 0x70→0x71 query (H1/H1S),
  `87` CompressCommand / `A7` CompressImage (K2 1.16, seq + `0x1020A98`),
  `89` (K2: reply `0x88` 13-byte counter snapshot; B31: ack stub), `30`
  (B31/B1: "BR8051" board string / `%c%02d`). Also found three frame-struct
  variants across the YC family: request data at `+5` (D11 23.11, D101,
  D110, D110_M, B18, H1/H1S, N1), `+6` with u16 reply len (D11 Pro 4.28),
  `+6` with u8 reply len (B31), pointer at `+8` (K2), u32 len / data at `+8`
  (B1 6.28).

- Cloud firmware pull for all models + multi-model static survey (2026-12-26):
  `analysis/lab/pull_all_firmware.py` (fw.niim.blue version listing,
  machineCascadeDetail `a.(bb-1)` candidates, download + classification;
  download/validate only) pulled 37 models + 4 missing (A20, B21S, Fust, S6),
  docs `analysis/firmware_cloud_pull.md`; `analysis/tools/fw_survey.py` +
  `analysis/firmware_cloud_survey.md`: 16 `0x18` containers (extra-section
  fields `0x0C`/`0x10` = length + CRC32 for B2 Pro/B3S_P/B4), raw
  vector-table/thunk-start layouts, YC-family RAM-init dispatch tables for
  11 models (new opcodes `0D 1C 2E 30 70 87 89 A7`), and the TEA key +
  PWD_AUTH 0x12345678 found across the YC family (and PWD in 13 more images).

- R5 RFID-lock patched D11 Pro 4.28 image (offline build, **not flashed**):
  `analysis/tools/fw_patch.py` (`list` / `build` / `verify`) applies byte
  patches, recomputes the container payload + header CRC32 and verifies the
  diff + disassembly; default `unlock` preset = three bit-19 suppressions
  (`0x0101F22C` `11 43 → 00 00`, `0x01027558` `09 48 → 09 E0`, `0x0102763C`
  `08 48 → 09 E0`) + `no_tag_writeback` (`0x01024F76` `01 AD → 19 E0`); other
  presets `unlock_all` (adds `ignore_errorword` `0x0101E03C`), `limit_only`,
  `nowrite`, `errorword`; `--bump-version` (4.29 fallback). Patched image
  validated by `niimbot-cli firmware` dry-run and `--flash --mock` (741
  chunks, commit `0x9E = 1`). Docs: `analysis/d11pro_rfid_patch_image.md`,
  `analysis/d11pro_rfid_r5.md` §4/§6, `ROADMAP.md` "Prepared, awaiting owner
  approval to flash".

- Firmware deep-dive of the last unnamed D11 Pro 4.28 internals
  (`analysis/d11pro_opcodes_heartbeat.md` §7): `0x58` SoundSettings request
  layout `[mode, target, value]` (mode 1 set / 2 get, target 1 BT / 2 power,
  value 0/1; old `03 …` echo record corrected to `0x00 01`), `0x47700`
  capability blob (0x30-byte values-only TLV-order struct filled at boot by
  `0x10234F8`), byte-level row packing for `0x85`/`0x83`/`0x8D` (bit shift
  `(144-cols)/2` into `0x22134` stride 0x14; gray nibble rows stride 0x4A at
  `[0x3C834+0x28]`), sound player (`0x101B7A4` asset filter, `0x20020` state,
  `0x101B768` busy, `0x101210C` = WDT kick `0x5937` → `0xF0008`), OTA chunk
  buffering (`0x9B` header/CRC/model table `0x102A190`, staging `0x20527`,
  `0x204F4` context, flash `0x1020A34`; `0x9C` flush + flash CRC `0x10209A8`
  → `0x9D`). ROADMAP now lists the remaining items as blocked on the owner.

- Desktop 16-level grayscale print path: connect caches the printer
  capabilities (`0xAF` field `0x20` → `gray_supported`), the Print tab shows a
  "16-level grayscale" toggle only when advertised, queue label jobs carry a
  `gray` flag, and `print_label(..., gray)` renders via `render_gray` (print
  rotation + head-width padding, PrintStart page color 3, `0x8d` rows).
  Hardware gray output is not validated yet.
- Barcode symbologies: renderer + editor dropdown now cover GS1-128, Code 93,
  UPC-A (new; EAN-13 with a leading zero), UPC-E and ITF in addition to Code
  128, Code 39, EAN-13/8, ITF-14 and Codabar; the preview maps GS1-128/ITF to
  their bwip-js names.
- PDF417 encoding: the Rust renderer emits PDF417 stacked symbols (byte
  compaction, Reed-Solomon over GF(929), 3 x 929 codeword table from
  bwip-js/bwipp, columns chosen from the element box aspect, 3-module row
  height); verified against the bwip-js reference matrix for a byte-mode
  payload.
- Print-task profiles (`niimbot-protocol::print_task`): per-family PrintStart /
  SetPageSize variants, page-flow flags, progress mode, gray eligibility and
  SDK task-class hints for D11_V1, D110, B21_V1, B21_L2B, H1S, B1 and
  D110M_V4; selection by hardware code or model name; `PrintOptions::for_profile`.
  Only D110M_V4 (D11 Pro) is hardware-verified; per-profile print flow wiring
  and hardware tests for the other families remain queued.
- Per-profile print flow: `PrinterSession::print_job_with_profile` /
  `print_gray_job_with_profile` execute each profile's sequence (SetLabelType /
  SetDensity order, PrintClear `0x20`, PageStart `0x03`, one-way PrintStatus,
  PrintQuantity `0x15`, 9-byte SetPageSize, completion via PrintStatus /
  `In_PrinterPageIndex 0xE0` / PageEnd response / PrintEnd poll, heartbeat
  tail); the mock printer gained PrintClear, PrintQuantity, busy PageEnd /
  PrintEnd responses and page-index notifications; session tests cover all
  seven profiles.
- Profile-driven axis mapping (`axisProfile(spec)`): wide-head models
  (`printDirection` 0/180, e.g. B21, B3S, B1) put the printable width across
  the head on x and the label length on y with no print rotation, narrow-roll
  models keep the landscape canvas + 90 degree turn; applied to
  `applyModelDefaults`, `paperPresets`/`presetFitsModel`, `rollCanvasSize`
  (wide-head pair = width across head, height length, clamped to the printable
  width) and `isRollCanvas`, with tests for B21/B3.
- Hardware verification session on the D11 Pro (2026-12-25): gray `0x8D` job
  executed, 9/13-byte print variants and the PrintStatus completion rule
  re-verified, `0x52` history and `0x09` key-function readouts, column ruler
  printed for head-offset calibration (`analysis/d11pro_hw_20261225.md`).
- Printing history UI: the Print tab reads the printer's `0x52` history on
  demand (`0x62` 12-byte records: RFID UUID + capacity/used; `0x63` end).
- PDF import: an image element can be filled from a PDF page via
  `Windows.Data.Pdf` (Windows) with a `pdftoppm`/`mutool` fallback elsewhere;
  multi-page PDFs prompt for the page number.
- Key-function readout: the Print tab queries `0x09` -> `0x0A` (read-only; the
  4.28 dispatch table has no setter).
- Template gallery: very wide rolls (>= 2.4:1, e.g. 40 x 12 mm) span two
  columns with a taller (96 px) preview box.
- Firmware deep-dive (`analysis/d11pro_opcodes_heartbeat.md`): undocumented
  opcodes named from the 4.28 image — `0x50`/`0x60`/`0x61` telemetry stream
  (battery ADC ch1/ch2, timer-bounded push), `0x80`/`0x81` and `0x8B`/`0x8C`
  print-ready check/arm (status 0/1/2/3/8, sets `[0x2080c]`/`[0x20104]`),
  `0xA4`/`0xB4` static 220/120 table; heartbeat `0xDD`/`0xD9` fields decoded
  (battery mV `[0x207ec+8]`, %, level, cover/paper/tag bits), PrintStatus
  bytes 4–5 = remaining-label-length from `0x101fbbc` (not an ADC), stack at
  `0x70000` (vector SP; BSS ends `0x492d0`), GATT blob at `0x1033f70`.. with
  the service UUID at `0x1033fd2`; first function-name pass (router, main
  loop, timers, error word, battery, console, RFID driver).
- R5 counter-reset analysis + tool (`analysis/d11pro_rfid_r5.md` §6,
  `analysis/tools/rfid_tag_tool.py`): no protocol command resets the RFID
  `used` counter; it lives in the tag's TEA-encrypted payload (`0x02..0x03`)
  and in the printer's per-UUID history record (`0x2094C`, flash-persisted,
  keeps `max`), so a tag reset needs `used=0` + a new payload UUID (or the
  firmware patch at `0x1027558` `b 0x102756E` to skip the over-limit bit 19).
  The tool decrypts/encrypts the 120-byte payload (TEA key, both CRC32s) and
  `reset <hex> 0 --new-uuid` prints the new pages 5–34.
- Protocol handler second-pass naming (D11 Pro 4.28,
  `analysis/d11pro_opcodes_heartbeat.md` §6, tool
  `analysis/tools/fw_callgraph.py`): all 47 dispatch-table handlers mapped to
  reply code, semantics and key RAM fields (PrinterLog, PrinterConfig2/RTC,
  GetKeyFunction, AntiFake page, PrintClear/Density/LabelType/AutoShutdown,
  PrinterReset, PrinterInfo, telemetry 0x50, history, RfidSuccessTimes,
  SoundSettings, stubs, 0x80/0x8B ready checks, PowerOff, row handlers,
  PrinterCheckLine, double-color/gray rows, calibration, OTA 91/92/9B/9C,
  PrintStatus, 0xA4/A5/A6/AF, Connect/PrinterFree, CancelPrint 0xD0,
  Heartbeat, PageEnd/PrintEnd, StartFirmwareUpgrade) and shared helpers named
  (`event_log_push`, `print_cache_alloc/free`, `set_print_cache_profile`,
  `row_commit`, `nibble_checksum`, `value_to_state_code`, `rtc_set_datetime`,
  `rtc_read_datetime`, `is_leap_year`, `battery_percent_compute`,
  `calibration_start/reset`, `send_print_error`, `switch_jump`, `get_dev_info`,
  `paper_list_index_delta`, `udivmod`). Live-verified over COM4 the same day
  (0x40 type map, 0x05 PrinterLog, 0x07 RTC get, 0x09, 0x0B AntiFake pages,
  0x54, 0xA4, 0xA5, 0xAF, 0x86, 0xC3, 0x50 → 0x60) and found that `0x80`/`0x8B`
  are print-session arm commands (not queries): sending `0x80 01` started a
  session and fed a label; CancelPrint/PrintEnd did not clear job state
  `[0x21d0c]`; a power cycle restored idle (used 57 → 58, one label). §6.3
  lists the still-unnamed deeper internals (sound player, OTA buffering, row
  pixel packing, `0x47700` caps source).
- D11 (203 dpi) 23.11 vs D11 Pro 4.28 firmware diff
  (`analysis/d11_23.11_vs_d11pro_4.28.md`, `analysis/tools/d11_dispatch.py`):
  D11 raw image at `0x01010000` (SP `0x30000`), 39-opcode table at RAM
  `0x2016C` (u32 opcode layout) vs 47 at `0x20188`; only-D11 `0x26` stub and
  `0xC7` connect variant, only-Pro `05 07 09 59 5A 8A 8D A6 AF C3`; model code
  512 (prefix table `0x1024ADE`); PrinterInfo type map (type 8 = model, type 9
  = `09 07`, type 0x0C = `23.01`); 4-byte `0xB3` PrintStatus; `0xA4` 150/120;
  heartbeat `0xDF` built from RAM and no `0xDE`/`0xD9`; no `0xAF` capabilities.
  BLE stack check: `0x102A000`+ is data (names, fonts, SDK strings, init
  stream), BT code only the `yc_bt_mult.c` glue + USB VCP stack; the "GATT
  blob" is the compressed RAM-init stream (decompressed at RAM
  `0x20150`-`0x20187`, service UUID at `0x20167`), BLE stack not in the image.
- R5 RFID lock analysis (`analysis/d11pro_rfid_r5.md`): firmware 4.28 enforces
  the roll RFID tag in the printer — tag read failure or `used > limit` sets
  error bit 19 (`0x14 WriteRfidFail`), `PrintStart`/`SetPageSize`/`PrintQuantity`
  reply `0xDB In_PrintError` instead of ACK. Auth chain: ISO14443A select →
  `PWD_AUTH(0x12345678)` requiring PACK `0x5555` → TEA-ECB payload (16-byte
  key in RAM `0x207a8`) → two CRC32s (`0x1024c3c`). The payload-UUID vs
  chip-UID `memcmp` (`0x1024f3a`/`0x101f2c2`) is only a fast-path (mismatch
  falls back to the TEA/CRC check), so UID cloning is not a gate. The
  `[0x207ec+0xb]` bypass flag is set only by the USB-CDC debug console command
  `#20001 V04.01,D11_Pro-IB27010469*` (verified live 2026-12-26, see above; not reachable over Bluetooth; cleared at
  PrintEnd; bypasses only the error-word check). Baseline print with the
  original roll logged (`local/r5_test.py`); no-tag / reused-tag live tests
  pending owner. TEA key extracted from the RAM init image
  (`a1 cc 00 00 b7 72 00 00 58 67 00 00 c9 65 00 00`); the second init record
  is a BSS zero-fill, so `rfidMode` defaults to 0.

### Fixed
- Text boxes: the printed raster now lays out text the way the editor canvas
  does (`niimbot-render/src/text.rs`, app fonts/canvas):
  * fixed-size text (no `auto_font_size`) wrapped only in the editor (Konva
    `wrap="word"`) while the printer renderer drew one unwrapped line that ran
    off the box and the label (repro: the quick-brown-fox text in an 18 mm box
    printed at x 13–471 on a 40 mm label). The renderer now wraps every text
    box with the shared greedy word wrap and honours Konva's fixed-height rule
    (later `\n` paragraphs are dropped once the box height is used up).
  * line spacing is the editor's `lineHeight` (1.15 × font size) for
    fixed-size text too (was the font's own line metrics); auto-fit already
    used 1.15.
  * default font: the canvas default stack is now Arial-first with the CJK
    fallbacks in the renderer's order (`Arial`, `Microsoft JhengHei`,
    `PingFang TC`, `Noto Sans TC`) for both UI languages — the renderer uses
    Arial + Microsoft JhengHei (Windows) / PingFang (macOS), while the editor
    showed Microsoft JhengHei (zh-TW) or Segoe UI (en).
  * imported / custom font files (`font_path`): the editor now registers the
    file with `new FontFace` (`font_preview_url` → `data:` URL, skipped for
    system fonts) so the canvas shows the face the printer renderer reads; it
    used to fall back to another family for fonts not installed in the OS.
    Auto-fit text re-measures with the loaded face.
  * tests: non-auto wrap stays inside the box, 1.15 line spacing, paragraph
    cut at box height, `font_preview_url` encoding + system-path skip.
- Label Studio app: USB-CDC console unlock failed with "could not open the
  USB-CDC console port COM5: access denied". The serial-port listing now skips
  the handshake probe for the console port (USB VID:PID `3513:0001`): it
  speaks the `#`/`test` text console, not the NIIMBOT frame protocol, so the
  binary probe was garbage on its prompt and held COM5 for the probe window —
  a concurrent `#20001` unlock then hit Access Denied. Opening the console for
  an unlock now retries for ~0.8 s (`open_console_port`), and when the port is
  still busy the error explains that another program (serial terminal / CLI)
  is holding COM5. Verified: the installed app lists COM5 without blocking it.
- `niimbot-cli`: grayscale print (`--gray`) now sets the PrintStart page color
  to 3, so the printer actually selects the 16-level grayscale path.
- `niimbot_lab`: no BLE pairing on Windows (a Windows bond breaks later GATT
  connections with `Unreachable`); handle the `0x00` unsupported reply; ignore
  the empty notification after the CCCD write.

## [0.5.0] - 2026-12-17

Native Windows printing and complete printer lifecycle support for the D11 Pro.

### Added
- **Native Windows print driver**: package-aware v3 Unidrv minidriver
  (`NIIMBOT D11 Pro Label Printer`) plus a custom Windows spooler port monitor
  (`NIIMBOT_NATIVE`) and build/install/uninstall scripts in `windows-driver/`.
  Creates the `NIIMBOT D11 Pro` queue for 12 x 40 mm labels and prints from any
  Windows application directly over Bluetooth SPP inside the spooler - no IPP
  bridge or background daemon. Hardware-validated with single-page and
  two-page jobs.
- Firmware update mode: official firmware metadata pull, header/CRC32
  validation, printer-driven flashing (`niimbot firmware --flash`), and
  desktop device-settings UI; D11 Pro successfully updated 4.27 -> 4.28.
- In-app loopback MCP server for AI agents (`docs/mcp.md`).
- Automatic RFID roll-size/settings application, adaptive templates, 40 x 12 mm
  template set across regular use-case categories, CJK font fallback, real
  raster print preview, element rotation, toolbar print queue and friendlier
  device names/connection lifecycle.
- CLI `--port` serial target for print/batch/image/status/firmware and serial
  row batching/timeout improvements.

### Changed
- Native Windows printing now uses the spooler driver architecture; the
  earlier `niimbot-ippd` IPP bridge is experimental/historical and is not used
  by the Windows queue.

### Notes
- Classic Bluetooth SPP is the reliable Windows transport for the D11 Pro;
  BLE on Windows still drops on the first GATT operation after firmware 4.28.
- The native driver package is self-signed by `windows-driver/install.ps1`
  with a local test certificate trusted on the target machine.

## [0.1.0] - 2026-12-14

First working milestone: full offline label pipeline for NIIMBOT printers.

### Added
- Reverse-engineering reports: protocol, label design/rendering pipeline, app
  architecture, Wi-Fi transport, printer model catalog, local-feature inventory.
- Python packet lab: frame codec (XOR BCC, 16-bit length, CRC32 firmware,
  Connect prefix), full local command set (print settings, RFID, heartbeat,
  grayscale rows, compression frame, status/error codes, calibration, usage),
  virtual printer with byte-by-byte reassembly tests.
- Batch label generator: Excel/list/images -> QR, 1D barcode, Data Matrix ->
  dry-run PNG/BIN or BLE batch printing.
- Rust workspace: `niimbot-protocol`, `niimbot-mock`, `niimbot-render`
  (mm document -> packed rows), `niimbot-transport` (Transport trait, BLE via
  btleplug, mock session, retries, print job), `niimbot-cli`.
- Desktop label editor (Tauri v2 + React/Konva): mm canvas, text/QR/barcode/
  Data Matrix/image elements, properties, values, layers (drag, hide, lock),
  template gallery (28 built-in templates + local NIIMBOT ones), project
  save/open (`.niimbotproj`), i18n (en / zh-TW), font settings, BLE printer
  panel, PNG export.
- UI/UX audit and fixes (contrast, focus management, ARIA, target sizes).
- CI on Windows: Rust workspace tests, Python codec/mock/batch checks, app build.

### Notes
- NIIMBOT cloud features are intentionally out of scope.
- Hardware validation on the D11 Pro (BLE discovery, real print) is pending.
