# Roadmap / work queue

Updated: 2026-12-17

## Done

- Protocol, label pipeline, app architecture, Wi-Fi and model analysis (`analysis/`)
- Deep local-feature inventory with cloud features excluded (`analysis/local_features.md`)
- Python packet lab: full local command set, mock printer, batch label generator (`analysis/lab/`)
- Rust workspace: `niimbot-protocol`, `niimbot-mock`, `niimbot-render`,
  `niimbot-transport`, `niimbot-cli`
- Desktop editor: mm canvas, elements, properties, values, layers (drag, hide,
  lock, rename), template gallery (28 built-in + local NIIMBOT templates),
  project file save/open, i18n en/zh-TW, font settings, 1:1 canvas with
  calibration, mail merge (CSV/TSV/XLSX), BLE printer panel, real print path
- UI/UX audit and fixes; product/competitor research (`docs/product_plan.md`)
- Repo housekeeping, CHANGELOG, tags `v0.1.0` and `v0.2.0`
- Printer-aware editor: model profile, paper presets/forms, design validation,
  consumable panel, print settings, template fit filter
- Device catalog for all 81 models, Playwright E2E suite
- Landscape canvas + print rotation, grayscale render path, local font manager
- Print geometry guides: head-axis non-printable strip, bleed hatch between
  safe area and paper edge, content-overflow outline, cut preview with
  configurable radius, 0.9 mm default safe margin (`docs/print_geometry.md`)
- Connection lifecycle and comms: startup serial-port discovery (OS description
  + NIIMBOT handshake probe) and remembered BLE devices, friendly device names
  in every list (`NIIMBOT D11 Pro (COM11)`, `name (address)`), last link
  remembered, heartbeat keep-alive, disconnect detection, auto-reconnect with
  backoff, visible link state, sequential print queue with retry/cancel and
  persistence (`app/src/lib/deviceName.ts`, `app/src/lib/printQueue.ts`)
- Toolbar Print button (prints the current label through the queue), element
  rotation (0/90/180/270 around the centre on canvas, export and print),
  landscape physical-orientation paper presets, automatic print-rotation fit
  on size changes, direct print-rotation buttons in the Print tab
- Automatic roll setup: on connect / RFID read, resolve paper size from the
  local catalog or one cached official lookup, normalize outer paper size to
  the printable canvas (e.g. `40 × 14` → `40 × 12`), scale the design with
  `adaptDocumentToSize`, send printer settings automatically; paper presets
  and templates adapt to the current paper size
- D11 Pro `40 × 12 mm` template set: 19 landscape templates spread across the
  regular use-case categories (retail, asset, cable, food, pharmacy, office,
  logistics, codes); template fit checks the short side across the head
- UI/UX polish: default starter and blank documents are valid `40 × 12 mm`
  labels; toolbar groups project actions and moves raw label JSON into a
  `Label JSON` menu; Label tab starts with paper roll/RFID and paper size with
  resolution/model details collapsed; Print tab renders a real raster preview
  (`render_label_preview`) and replaces disabled browser controls with one
  desktop card; gallery hides redundant category badges; higher-contrast hints,
  larger chips and softer active-toggle accent
- Firmware mode: official firmware metadata pull (`analysis/lab/pull_firmware.py`,
  D11 Pro 4.28 = `优化蓝牙连接`, header/payload CRC valid) and full printer-driven
  flashing path (`0xF5` -> `0x90` -> `0x91` -> `0x9A`/`0x9B` -> `0x9C` -> `0x9D` -> `0x92` -> `0x9E`)
  in protocol/session/mock with CRC32 frame reassembly; `niimbot firmware`
  CLI (dry-run by default, `--flash`, `--port COM4`, `--mock`, `--force`),
  desktop `validate_firmware`/`flash_firmware` commands + Device settings UI
  section + MCP tools (`flash_firmware` requires `confirm=true`). Real D11 Pro
  flash succeeded on 2026-12-17 (4.27 -> 4.28, `PrinterInfo 0x09` verified
  `[4, 28]`); BLE on Windows still drops on first GATT op even after power
  cycle and fresh BLE pairing, so native Windows printing uses classic SPP
  through `niimbot-ippd`.
- CLI `--port COM11` serial target for print/batch/image/status as well as
  firmware (`serial` is now a default CLI feature)

- Native Windows printing without a bridge: package-aware v3 Unidrv minidriver
  `NIIMBOT D11 Pro Label Printer` + custom spooler port monitor
  `NIIMBOT_NATIVE`; installs queue `NIIMBOT D11 Pro` with fixed
  `NIIMBOT 12 x 40 mm` paper and prints through the paired Bluetooth SPP
  COM port inside the spooler. GDI -> Unidrv -> 472 x 18 raster rows verified with DryRun and real hardware (single-page and two-page jobs, 3 labels); install/uninstall scripts in `windows-driver/`; see
  `docs/native-printing.md`. Native queue hardware validation complete.
- Desktop 16-level grayscale print path: connect caches the printer
  capabilities (`0xAF` field `0x20` → `gray_supported`), the Print tab offers
  a "16-level grayscale" toggle only when advertised, queue label jobs carry a
  `gray` flag, and `print_label(..., gray)` renders via `render_gray`, applies
  `print_rotation` + head-width padding, sets PrintStart page color 3 and
  sends `0x8d` rows. Hardware gray printout still to be validated.
- Barcode symbology coverage: the renderer and the editor dropdown now cover
  Code 128, GS1-128, Code 39, Code 93, EAN-13, EAN-8, UPC-A (new; encoded as
  EAN-13 with a leading zero), UPC-E, ITF, ITF-14 and Codabar; the editor
  preview maps GS1-128/ITF to their bwip-js names. PDF417 is encoded too (see below).
- Gallery: template cards for very wide rolls (>= 2.4:1, e.g. 40 x 12 mm) span
  two grid columns with a taller (96 px) preview box.
- Printing history UI: the Print tab reads the printer's `0x52` history on
  demand (`read_printing_history` → `0x62` records parsed as RFID UUID +
  capacity/used) and lists the per-roll records.
- PDF import: image elements can be filled from a PDF page (`rasterize_pdf_page`):
  `Windows.Data.Pdf` on Windows (the `windows` crate is a Windows-only
  dependency), `pdftoppm`/`mutool` fallback elsewhere; multi-page PDFs prompt
  for the page number.
- Key-function readout: the Print tab queries `0x09` -> `0x0A` (`read_key_function`);
  read-only because the D11 Pro 4.28 dispatch table has no setter.
- PDF417 barcode encoding: `niimbot-render/src/pdf417.rs` (byte compaction,
  GF(929) Reed-Solomon, 3 x 929 codeword patterns from bwip-js/bwipp, columns
  chosen from the element box aspect, 3-module row height). Unit tests match
  the bwip-js reference matrix for a byte-mode payload.
- Print-task profiles: `niimbot-protocol::print_task` with the D11_V1, D110,
  B21_V1, B21_L2B, H1S, B1 and D110M_V4 tasks (PrintStart/SetPageSize variants,
  page flow flags, progress mode, gray eligibility, SDK task class hints,
  hardware-code and model-name selection, `PrintOptions::for_profile`). Only
  D110M_V4 is hardware-verified (D11 Pro); the rest come from the wiki + SDK
  inventory and need per-family hardware tests.
- Per-profile print flow: `PrinterSession::print_job_with_profile` and
  `print_gray_job_with_profile` follow the profile (label/density order,
  PrintClear, PageStart, one-way PrintStatus, PrintQuantity, progress modes
  PrintStatus / PageIndexE0 / PageEndResponse / PrintEndPoll, heartbeat tail);
  mock + session tests cover every profile (D11_V1, D110, B21_V1, B21_L2B,
  H1S, B1, D110M_V4).
- Profile-driven axis mapping: `axisProfile(spec)` derives wide-head
  (`printDirection` 0/180: x across the head, y = label length, no rotation)
  vs narrow-roll (90/270: landscape canvas, 90 degree rotation);
  `applyModelDefaults`, `paperPresets`/`presetFitsModel`, `rollCanvasSize` and
  `isRollCanvas` follow it with tests for B21/B3.
- Hardware verification session on the D11 Pro (2026-12-25, COM4 SPP):
  16-level gray `0x8D` job executed (page color 3, label consumed, PrintStatus
  complete; CLI gray page-color fix), 9-byte PrintStart / 13-byte SetPageSize /
  PrintStatus completion rule re-verified with full status trace, printing
  history `0x52` (3 records, used counter tracked) and key-function `0x09`
  readouts verified, column ruler printed for head-offset measurement; see
  `analysis/d11pro_hw_20261225.md`.
- R5 RFID lock analysis (D11 Pro 4.28): firmware (not the app) enforces the
  roll tag — tag read failure or `used > limit` sets error bit 19 → code `0x14`
  (`WriteRfidFail`), and `PrintStart`/`SetPageSize`/`PrintQuantity` reply
  `0xDB` instead of ACK; tag payload is TEA-ECB encrypted (key in RAM `0x207a8`)
  + CRC32-checked; baseline print with the original T14x40 tag logged; the
  only firmware bypass is the USB-serial debug `#20001` flag
  (`[0x207ec+0xb]`). Live no-tag / reused-tag tests pending owner
  (`analysis/d11pro_rfid_r5.md`).
- USB-CDC debug console live on COM5 (D11 Pro, 2026-12-26): the console
  answers while the printer is ON (`#10001`→`V04.01,D11_Pro-IB27010469`,
  `#10003`→`4.28`, `test get sensor/rtc/all log`, `test rfid1` → tag 58/186,
  `test rfid2` → `unsupported!`, `test rfidMode n` silent); `#20001
  V04.01,D11_Pro-IB27010469*` → `#20001:1` sets the `[0x207ec+0xb]` bypass
  flag (needs the `*` terminator + `D11_Pro-` name prefix; the argument is
  written to the persisted name field). Flag cleared at PrintEnd/power-off;
  T1 no-tag print still pending owner (tag still readable). Log
  `local/hw_20261225/com5_console.txt`; `analysis/d11pro_rfid_r5.md` §2.7.
- R5 findings as Rust CLI tools (2026-12-26, offline; `analysis/d11pro_rfid_r5.md`
  §4.1): (1) USB-CDC console driver (`niimbot-protocol::console`,
  `niimbot-transport::console::UsbConsole`) + `niimbot unlock [--port COM4]
  --console-port COM5` (builds `#20001 V04.01,D11_Pro-<serial>*`, parses
  `#20001:1*NN#`, verifies the XOR reply checksum; `--name`, `--hw-version`,
  `--dry-run`) and `--console-port COM5` on `print`/`image`/`batch` to
  re-send the line before every job; (2) `niimbot firmware patch [--preset
  unlock] [--patch …] [--bump-version] [--flash]` = Rust port of
  `fw_patch.py` (same 5 patches/presets, payload+header CRC32 recomputed and
  verified, byte-identical to the Python images, dry-run default, `--flash`
  asks to type `flash` or takes `--yes`); (3) `niimbot rfid-tag
  {show,decrypt,encrypt,reset,make}` = Rust port of `rfid_tag_tool.py`
  (`reset --new-uuid`, `make`/`clone`, 120-byte payload, `--out`), matches
  the Python vectors; `niimbot rfid` prints `used / limit (remaining)` and
  at/over-limit warnings (`remaining`/`warnings` in JSON). Mock printer
  answers `PrinterInfo 0x0b` serial + `0x0c` hardware version; tests cover
  the console line/reply rules, a fake `ConsoleLink` with the mock session,
  firmware patch build/verify, the flash confirmation and the rfid-tag
  vectors.
- Desktop release builds (2026-12-27): `tauri.conf.json` `bundle.targets =
  "all"`; Windows NSIS + MSI built locally (4.60 / 6.46 MiB); macOS universal
  (`--target universal-apple-darwin`) path + `.github/workflows/release.yml`
  (windows-latest nsis+msi, macos-latest app+dmg, optional Apple signing
  secrets, artifacts + tag release); `Info.plist` Bluetooth usage strings;
  macOS PDF tool lookup includes Homebrew prefixes; `niimbot-render` /
  `niimbot-transport` / `niimbot-protocol` / `niimbot-cli` check for
  `aarch64-apple-darwin`. macOS bundles must be built on macOS/CI.
  See `app/README.md` § Release builds.
- Label Studio app: R5 / D11 Pro findings wired into the desktop app
  (2026-12-27): `print_label(json, gray?, consolePort?)` and
  `print_batch(labels, copies?, consolePort?)` send the USB-CDC console
  `#20001` unlock line before every job (batch: before every copy) when a
  console port is given — on the 1-bit **and** the 16-level grayscale path;
  the line is built from the printer's own `PrinterInfo` identity
  (`0x08`/`0x0b`/`0x0c`). New commands `console_unlock_line` (dry run) and
  `unlock_rfid(consolePort)`; Print tab section "RFID unlock (USB-CDC
  console)" (port with USB-CDC suggestions, "Unlock before every print
  (1-bit and grayscale)" toggle, "Send unlock now" showing line + reply).
  Consumable panel `rollLimitState` (ok / at-limit / over-limit) with
  `0xDB 14 WriteRfidFail` warnings; Device dialog gains RFID counter `0x54`,
  sounds `0x58` (Bluetooth / power-on get+set) and printer reset `0x28`.
  Fix: the serial-port listing no longer handshake-probes the USB-CDC console
  port (VID:PID 3513:0001), which held COM5 and made a concurrent `#20001`
  unlock fail with Access Denied; the unlock opens COM5 with a short retry and
  an explanatory error. See `CHANGELOG.md` § Fixed.
- Text layout parity between the editor canvas and the print raster
  (2026-12-27): fixed-size text now wraps like Konva in the renderer (was one
  unwrapped line past the box), 1.15 line height for all text (was the font's
  own metrics for fixed-size), Konva's paragraph cut at the box height,
  Arial-first default font stack matching the renderer (`Arial` +
  Microsoft JhengHei / PingFang), imported `font_path` files registered in the
  webview via `new FontFace` (`font_preview_url`). See `CHANGELOG.md` § Fixed.
- Cloud firmware pull for all models + multi-model static survey (2026-12-26):
  `analysis/lab/pull_all_firmware.py` (fw.niim.blue version listing →
  machineCascadeDetail with `a.(bb-1)` candidates → download + classify;
  download/validate only, never flashes); 37 models pulled + 4 missing (A20,
  B21S, Fust, S6), manifest `local/firmware/cloud_manifest.json`
  (`analysis/firmware_cloud_pull.md`). Survey (`analysis/tools/fw_survey.py`,
  `analysis/firmware_cloud_survey.md`): 16 `0x18` containers (new: `0x0C`/
  `0x10` = extra-section length + CRC32, used by B2 Pro/B3S_P/B4 for an
  identical 56 KB BLE-stack image; B1 Pro payload opaque; model field is a
  per-family id), 9 raw vector-table @ `0x08000000`, 2 @ `0x00000000`, 8 raw
  thunk-start @ `0x01010000`, 2 other (P18/P1S ASCII protocol). All 13 YC
  images unpack (same LZ) to RAM-init with a dispatch table (37–47 entries;
  B31/K2/B1/D11/D110/D101/B18/H1/N1/D110_M) — new opcodes `0D 1C 2E 30 70 87
  89 A7`; **TEA key is identical in every YC image's RAM-init and PWD_AUTH
  0x12345678 appears in all 13 YC + 13 other-family images** → the R5 tag
  recipe is family-wide.
- D11 Pro CLI/session info commands from the firmware-verified opcodes
  (2026-12-26): `niimbot rfid` (`0x1A`→`0x1B` RfidInfo: uuid/barcode/serial/
  capacity/used/type, warns when `used > limit` → firmware error `0x14`),
  `niimbot times` (`0x54`→`0x64` RfidSuccessTimes), `niimbot sound`
  (`0x58`→`0x68` get/set `bt`/`power`; `[mode, target, value]`, set reply
  `[01, target, 01]`, get reply `[02, target, value]`); added
  `niimbot-protocol::payload::{RfidInfo, parse_rfid_info,
  parse_rfid_success_times, parse_sound_settings}`,
  `PrinterSession::{rfid_info, rfid_success_times, sound_setting,
  set_sound_setting}`, mock support (`0x58`/`0x54`/`0x1A`), session + payload
  tests (39-byte live RfidInfo sample).
- D11 Pro CLI/session job-control + settings commands (2026-12-26):
  `niimbot pause` / `resume` (`0xA6 [01]/[02]` → `0xB6 [01]`; busy →
  `0xDB [05]`), `niimbot cancel` (`0xDA` → `0xD0 [01]` idle / `[00]` busy),
  `niimbot auto-shutdown <1..4>` (`0x27` → `0x37 [01]/[00]`, readback
  PrinterInfo `0x07` → `0x47`), `niimbot printer-reset` (`0x28` → `0x38 [01]`,
  no reboot); `PrinterSession::{pause, resume, cancel_print,
  set_auto_shutdown_time, printer_reset}`, `opcodes::{SET_AUTO_SHUTDOWN_TIME,
  PRINTER_RESET, PAUSE, PRINT_ERROR}` (+ `_RESP`), mock handlers, session +
  CLI tests; the `0xA6` reply code corrected to `0xB6` in the opcode table
  (was guessed `0xA7`).
## Queued

### 1. Other-printer interoperability
- The editor/template/paper/RFID layers follow the model catalog, and model
  switching now updates DPI and print rotation; template loading uses the
  model DPI and adapts to the current roll size.
- Multi-model firmware survey done (`analysis/firmware_cloud_survey.md`):
  YC-family dispatch tables (B31, D110_M, K2, D11_H, D11, D110, D101, B18, H1,
  N1, B1) + TEA key / PWD_AUTH family-wide. New YC opcodes named
  (`firmware_cloud_survey.md` §5): `0D` PrintQuality (B31, K2), `1C` RfidInfo2
  (B18, N1), `2E` SetVolume (H1/H1S), `70` 0x70→0x71 volume/tag query (H1/H1S),
  `87`/`A7` compression (K2), `89` K2 0x88 status snapshot / B31 ack stub,
  `30` board/version string "BR8051" (B31, B1); plus three frame-struct
  variants (data +5 / +6 / pointer +8 / u32-len +8). Non-YC follow-up done
  (`firmware_cloud_survey.md` §7, `analysis/tools/fw_table_scan.py`): no
  D11-style handler table in the non-YC flash (the B203 12-byte look-alike at
  `0x0801F79C` points into strings, not code → retracted); the `0x08000000`
  images dispatch through `tbb/tbh` switches (16–28 each, up to 48 cases);
  B16 / Hi-NB-D11 have none. B1 Pro payload = chunk container (u32 total
  `0x759A0`, u32 chunk `0x8000`, 15 chunks `{comp_len, uncomp_len}` summing to
  `0x759A0`, walk ends exactly at payload end) — chunk bytes still
  high-entropy (not zlib/zstd/lzma/YC-LZ/LZ4), content opaque. P18/P1S 2.15
  (identical) = different family with ASCII command protocol (`INQUIRY`,
  `VERSION`, `OK,RFID<...><%d><%d>`, `test ...` console) + `0x0801xxxx`
  pointer table at `0x14`. Switch inventory done (`firmware_cloud_survey.md`
  §8, `analysis/tools/fw_switch_map.py`): all `tbb/tbh` decoded — the big
  ones are NOT the opcode map (42-case `tbh` switches on a RAM state byte,
  48-case `tbb` follows an ASCII-digit parse = console dispatcher, all-distinct
  switches switch on RAM state); B203 `55 55` frame parser is a byte state
  machine (`[r4+0x109]` states 0..0x0A, tbb `0x08016186`) with `cmp #0x55` /
  `cmp #0xAA` checks. Non-YC opcode→handler map still unresolved (no
  opcode-indexed table/switch). P18/P1S: no literal/ADR/movw reference to the
  command strings found (§8.3). B16 / Hi-NB-D11: no switches, RTOS task
  strings only. B1 Pro chunk chain occurs only in B1 Pro (§8.5). Follow-up
  ADR pass (§9, `analysis/tools/fw_strrefs.py`): Thumb `adr` operands are
  PC-relative (earlier "no reference" was a scan bug) — P18 command/response
  strings now mapped to code sites (INQUIRY `0x080033DA`, VERSION `0x0800345E`,
  VALUE `0x08003530`, RFID `0x08005988`/`0x080059CC`, second block
  `0x0801Axxx`); B203 carries `yc_1021w` SDK, send-frame guard at
  `0x080087xx` (`cmd locked!!`, `temp buff is full`). Hardware is available
  again (owner): read-only `spp_lab.py --port COM4 status` answered (0xC2 03,
  0xB5 16 bytes). Next: finish P18 RFID/VALUE bodies, isolate B203 opcode
  dispatch.
- Still D11 Pro-specific at the protocol layer: the print-task profile table
  exists (`niimbot-protocol::print_task`) and `PrinterSession::print_job_with_profile`
  / `print_gray_job_with_profile` now follow it (PrintClear, PageStart,
  PrintQuantity, progress mode, heartbeat tail) with mock tests for every
  profile; hardware tests on each printer family are still pending. The
  default `print_job` remains the D110M_V4 (D11 Pro) sequence.
- Wide-head / `printDirection = 0` models (B21, B3S, B1, ...) now use the
  wide-head axis convention in presets, orientation and RFID roll sizing
  (`axisProfile`, `paperPresets`, `applyModelDefaults`, `rollCanvasSize`,
  `isRollCanvas`); hardware verification of the axis mapping and
  printable-width clamping on a real wide-head printer is still pending.
- `niimbot-ippd` now has a serial backend (`--serial-port COM4` on this
  machine, default `serial` feature), built-in `Windows.Data.Pdf` PDF
  rasterization (no Poppler/MuPDF needed), `--label-height` media default
  (12 x 40 mm), and was validated end-to-end against the D11 Pro through the
  Windows native `NIIMBOT D11 Pro` queue (`Microsoft IPP Class Driver`):
  GDI 12x40 mm page -> PDF -> bridge 142x471 dots -> serial print completed
  (`docs/native-printing.md`). One label was used for the hardware test.

### 2. Remaining local features
- Horizontal head-offset calibration for the D11 Pro: column ruler printed
  2026-12-25 (`analysis/d11pro_hw_20261225.md` §4); waiting for the owner's
  measured left/right margins before deciding on a non-symmetric offset.
- 16-level gray printout: the `0x8d` job was executed on the D11 Pro 2026-12-25
  (page color 3, label consumed, PrintStatus complete; log in
  `analysis/d11pro_hw_20261225.md` §2); owner visual confirmation of the 16
  bands is pending.
- R5 RFID lock live tests (owner, physical): static analysis shows firmware
  (not the app) blocks printing without a valid tag (ISO14443A select →
  `PWD_AUTH(0x12345678)`/PACK `0x5555` → TEA + CRC32, error `0x14
  WriteRfidFail`; TEA key `a1 cc 00 00 b7 72 00 00 58 67 00 00 c9 65 00 00`
  from the RAM init image; UID-vs-payload `memcmp` is only a fast-path);
  baseline with the original roll done (`analysis/d11pro_rfid_r5.md` §1).
  Pending: T1 no-RFID / third-party paper, T2 original tag beside third-party
  paper, T2b wiki "tag then remove" trick, T3 restore — run
  `python local/r5_test.py <tag>` per step. The USB-CDC console bypass
  `#20001 V04.01,D11_Pro-IB27010469*` is verified live (2026-12-26, COM5,
  `analysis/d11pro_rfid_r5.md` §2.7) — re-send per job (cleared at PrintEnd);
  T1 still needs the roll tag physically removed/unreadable.
- R5 counter reset / unlock: no protocol opcode resets the tag `used` counter
  (it is in the TEA-encrypted payload + the flash-persisted per-UUID history
  record that keeps `max`). Offline-ready options (each also available as a
  Rust CLI subcommand, §4.1 of `analysis/d11pro_rfid_r5.md`): (a) NFC rewrite
  with `niimbot rfid-tag reset <pages5..34 hex> --used 0 --new-uuid` (=
  `analysis/tools/rfid_tag_tool.py reset … 0 --new-uuid`; needs an NFC
  writer/phone); (b) the patched firmware image built by `niimbot firmware
  patch --preset unlock` (= `analysis/tools/fw_patch.py`; 3 bit-19
  suppressions + `no_tag_writeback`, CRCs recomputed and verified, CLI dry-run
  + `--flash --mock` accepted — see "Prepared, awaiting owner approval to
  flash"); (b) is blocked in practice: flashed live 2026-12-27 (owner-approved,
  SPP + BLE, patched and pure-official-bumped images) — the printer ACKs
  `0x9D=1` / `0x9E=1` but keeps booting the old 4.28 image
  (`analysis/d11pro_rfid_patch_image.md` §8); (c) per-job USB-CDC console flag
  `niimbot unlock --port COM4 --console-port COM5` (or `--console-port COM5`
  on a print command; cleared at PrintEnd) — **verified live 2026-12-27**
  (`#20001:1*38#`, per-job `--console-port` print OK) → **this is the working
  path** (owner chose it 2026-12-27).

### 3. Minor polish
- (none open)

- Firmware unknowns (offline, `analysis/d11pro_opcodes_heartbeat.md`):
  undocumented opcodes `0x50`/`0x60`/`0x61` (telemetry stream), `0x80`/`0x81`
  and `0x8B`/`0x8C` (print-ready check/arm, status 0/1/2/3/8), `0xA4`/`0xB4`
  (static 220/120) named from the 4.28 image; heartbeat `0xDD`/`0xD9` fields
  decoded (battery mV, %, level, cover/paper/tag bits); PrintStatus bytes 4–5
  = `0x101fbbc` remaining-label-length (not an ADC); stack at `0x70000` and
  init records mapped; GATT blob header/UUID located (record encoding still
  needs the Yichip format); first function-name pass. Remaining: BLE stack
  internals, GATT record decode, other printer families, owner hardware items.
- D11 (203 dpi) 23.11 vs D11 Pro 4.28 diff (`analysis/d11_23.11_vs_d11pro_4.28.md`,
  `analysis/tools/d11_dispatch.py`): D11 raw image at `0x01010000`, SP `0x30000`,
  RAM init record at `0x17FF4`, 39-opcode table at RAM `0x2016C` (u32 opcode
  layout) vs 47 at `0x20188`; only-D11 `0x26` stub + `0xC7` connect variant,
  only-Pro `05 07 09 59 5A 8A 8D A6 AF C3`; model code 512 from prefix table
  `0x1024ADE`; PrinterInfo type map (type 8 model, type 9 `09 07`, type 0x0C
  `23.01`); 4-byte `0xB3` PrintStatus; `0xA4` 150/120; heartbeat `0xDF` from
  RAM, no `0xDE`/`0xD9`; no `0xAF`. BLE stack finding: `0x102A000`+ is data,
  BT code only `yc_bt_mult.c` glue + USB VCP stack; "GATT blob" is the
  compressed RAM-init stream (decompressed at RAM `0x20150`-`0x20187`, UUID at
  `0x20167`), BLE stack not in image.

- Protocol handler second-pass naming done
  (`analysis/d11pro_opcodes_heartbeat.md` §6, `analysis/tools/fw_callgraph.py`):
  all 47 D11 Pro 4.28 handlers mapped to reply code + semantics, shared helpers
  named (event_log_push, print_cache_alloc/free, set_print_cache_profile,
  row_commit, nibble_checksum, value_to_state_code, rtc_set/read_datetime,
  is_leap_year, battery_percent_compute, calibration_start/reset,
  send_print_error, switch_jump, get_dev_info, paper_list_index_delta,
  udivmod). Live-verified on COM4: 0x40 type map, 0x05 PrinterLog, 0x07 RTC,
  0x09, 0x0B AntiFake pages, 0x54, 0xA4, 0xA5, 0xAF, 0x86, 0xC3, 0x50→0x60.
  Incident: 0x80 is a session-arm command (not a query) — one label fed,
  CancelPrint/PrintEnd did not clear job state [0x21d0c], power cycle restored
  idle (used 57→58); documented in `d11pro_hw_20261225.md` §7.

- Deep-dive of the last unnamed offline internals done
  (`analysis/d11pro_opcodes_heartbeat.md` §7): `0x58` SoundSettings request
  layout `[mode, target, value]` (mode 1 set / 2 get, target 1 BT / 2 power;
  the old `03 …` echo record was a mis-transcription); `0x47700` capability
  blob = 0x30-byte values-only TLV-order struct filled once at boot by
  `0x10234F8` (no runtime writers); row pixel packing byte-level for `0x85`
  (raw 1-bit bitmap, bit shift `(144-cols)/2` into `0x22134` stride 0x14),
  `0x83` (u16 BE dot-position list → 18-byte temp row) and `0x8D` (4-bit
  nibble rows, stride 0x4A at `[0x3C834+0x28]`); sound player (`0x101B7A4`
  asset filter via `[0x20A40+8/9]`, `0x20020` state, `0x101B768` busy poll,
  `0x101210C` = WDT kick `0x5937` → `0xF0008`); OTA chunk buffering (`0x9B`
  header parse/CRC/model table `0x102A190`, 0x100-byte staging at `0x20527`,
  `0x204F4` context, flash `0x1020A34`; `0x9C` flush + flash CRC verify
  `0x10209A8` → `0x9D`). Offline analysis is now exhausted: the remaining
  items need the owner (BLE stack not in image → Yichip SDK/RAM trace; other
  printer families → images; hardware validations).

## Cloud policy

- **Excluded**: telemetry, ads/push, account/login, cloud-dependent workflows,
  MQTT sessions, cloud fonts, VIP.
- **Allowed as one-off pulls** (explicitly sanctioned): public template
  browsing (`industryTemplate/*`), official label-size lookup
  (`getCloudTemplateByOneCode`), firmware file download (`fw.niim.blue`),
  language packs.
- No background connection and no telemetry: every network access is a single
  user-initiated request.

## Later (needs hardware)

- Validate BLE discovery/GATT on the D11 Pro: root cause of the old "first
  GATT op drops" failure is the Windows BLE bond; unpaired BLE works at MTU
  244 (see `analysis/d11pro_verified.md` §2). Classic SPP/COM4 remains the
  verified printing transport; the app BLE connect path should not pair on
  Windows.
- Confirm additional printer families (D11 203 dpi, D110, B1/B3S/B21, B16,
  B18, ...) with real print jobs and pick their task variants.
- Optional: read the physical gap between the printed 144-dot ruler bars and
  the paper edges to add a non-symmetric safe margin.

## Flash prepared (offline done, 2026-12-26) — flashed 2026-12-27, ACKed but did NOT switch

**Update 2026-12-27 (owner-approved flash):** five live attempts (SPP COM4
`--force` unlock 4.28; SPP unlock v429; owner power cycles with cable on/off;
SPP official 4.28 body with version bumped to 4.29; BLE GATT flash via
`local/hw_20261225/ble_flasher.py`) all returned `0x9D=1`, `0x9E=1` and the
printer reset, but `0x40 09` kept answering `04 1c` (4.28) and the tag
`used` still advanced after a print → the staged image never becomes the
running one (details: `analysis/d11pro_rfid_patch_image.md` §8). **The
firmware-patch route is blocked**; the device stays on stock 4.28 and the
owner chose the USB-CDC console `#20001` path (`niimbot unlock` /
`--console-port`, verified live). The notes below are kept as the offline
build record.

The owner's goal is a D11 Pro that prints without a chip / with third-party
labels, so the R5 lock is patched at the firmware level instead of worked
around. Everything that can be done offline is done; only the flash itself
(and one verification label) is left and needs the owner's go-ahead.

- **Builder**: `analysis/tools/fw_patch.py` (`list` / `build` / `verify`).
  Applies byte patches at payload VAs, recomputes the container payload CRC32
  (`0x08..0x0B`) and header CRC32 (`0x18..0x1B`), then verifies: valid CRCs,
  diff limited to the patch sites + CRC fields, Capstone disassembly of each
  site. Refuses to build if the source bytes at a site differ from 4.28.
- **Default `unlock` preset** (4 patches, 15 changed bytes incl. the 2 CRC
  fields): `no_bit19_verify` `0x0101F22C` `11 43 → 00 00` (verify failure no
  longer sets error bit 19), `no_bit19_account` `0x01027558` `09 48 → 09 E0`
  (accounting `used > limit` no bit 19), `no_bit19_sync` `0x0102763C`
  `08 48 → 09 E0` (history sync no bit 19), `no_tag_writeback` `0x01024F76`
  `01 AD → 19 E0` (skip TEA re-encrypt + write blocks 5–6 + readback; tag
  `used` frozen). Real errors (cover-open/paper-out/overheat) still block.
- **Other presets**: `unlock_all` (adds `ignore_errorword` `0x0101E03C`
  `movs r0,#0; bx lr` — blanket error-word bypass), `limit_only`, `nowrite`,
  `errorword`; `--bump-version` writes 4.29 (`0x01AD`) as a fallback if the
  printer rejects an equal-version (4.28 → 4.28) flash.
- **Built images** (local, git-ignored): `local/firmware/D11_Pro_4.28_rfid_unlock.bin`
  (payload CRC `F1E5423E`, header CRC `BCA87DF1`, whole `EC5B65A1`, 741
  chunks), `..._rfid_unlock_all.bin`, `..._rfid_unlock_v429.bin`. Validated by
  `niimbot-cli firmware` dry-run and `--flash --mock` (741 chunks, commit
  `0x9E = 1`); no printer contacted.
- **Owner step**: flash and verify per `analysis/d11pro_rfid_patch_image.md` §6
  (`cargo run -p niimbot-cli -- firmware --file ..\local\firmware\D11_Pro_4.28_rfid_unlock.bin
  --flash --port COM4 --force`, power-cycle, print one label without a tag,
  check `RfidInfo used` stays put with the original tag, rollback = original
  4.28 image). Documented in `analysis/d11pro_rfid_patch_image.md` and
  `analysis/d11pro_rfid_r5.md` §4/§6.

## Blocked on owner (offline analysis exhausted, 2026-12-25)

Everything that can be resolved statically from the D11 Pro 4.28 image is
done (`analysis/d11pro_opcodes_heartbeat.md` §6/§7). The rest needs one of:

- **Hardware runs**: R5 tag swaps T1/T2/T2b/T3, gray `0x8D` printout check,
  head-offset measurement, `0x15` PrintQuantity, `0x8E` calibration, BLE bond
  across power cycles. Flash of the prepared R5 patch image was attempted
  2026-12-27 and did not switch (see above). USB-CDC `#20001` console done
  2026-12-26 and used live 2026-12-27 (`d11pro_rfid_r5.md` §2.7/§4.1).
- **Firmware images**: other printer families (D11 203 dpi is the only other
  image on hand) for opcode/profile diffs.
- **Yichip YC3122 BLE SDK or a live RAM trace**: the BLE stack is not in the
  image (only `yc_bt_mult.c` glue + RAM-init GATT record stream). The RT-Thread
  `bsp/yichip/yc3122-pos` BSP (v5.0.1+) has the YC3122 vendor SDK peripherals
  (`yc_gpio/uart/wdt/exti`, `yc_qspi` blob), `yc3122.h` / `YC3122.svd` register
  map and `rom_api.h` (ROM delay/OTP/LPM/QSPI; confirms YC3122 rev AB via
  `0x5059` = `FUNC_DELAY_MS_ADDR`) but **no BT/BLE stack**; public BT leads:
  `oushaojun/yc1021_bluetooth` (YC1021, older), `Yichip-Microelectronics/16xx`
  (YC16xx RISC-V BLE 5.4, different chip); YC3122 datasheet mentions an
  optional RSA-signed secure boot on the YC3X family (worth checking for the
  "flash ACK but no switch" issue).
