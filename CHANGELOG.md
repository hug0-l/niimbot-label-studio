# Changelog

All notable changes to this project are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/), versioning: SemVer.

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
