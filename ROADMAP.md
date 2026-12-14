# Roadmap / work queue

Updated: 2026-12-14

## Done

- Protocol, label pipeline, app architecture, Wi-Fi and model analysis (`analysis/`)
- Python packet lab, mock printer, batch label generator (`lab/`)
- Rust workspace: protocol, mock, render, transport (`rust/`)
- Desktop label editor MVP: mm canvas, element palette, properties, values, JSON I/O, PNG export (`app/`)

## In progress (subagents)

- App: Layers panel with drag reordering + Templates gallery
- Lab: local command expansion (copies, RFID, heartbeat, grayscale, error codes, calibration, usage)
- Rust: `niimbot-cli` (render/print/batch/scan/status/image, mock + BLE)
- Analysis: deep local-feature inventory with cloud features excluded (`analysis/local_features.md`)

## Queued

### 1. GUI local features
- Rename layers: inline edit in the Layers panel (double-click the name, Enter
  commits, Escape cancels), persisted in the project file's `editorState`.
- Actual-size (1:1) canvas: a "real size" zoom mode using 96/25.4 px per mm,
  with a calibration dialog (credit card = 85.6 mm) persisted in localStorage;
  switches the zoom model between fit-relative and absolute px/mm.
- Mail merge: import CSV/Excel, map columns to the document `values` keys,
  preview one label per row, then export all or print the batch over BLE.
  CSV parsing can stay dependency-free in the frontend; XLSX goes through a
  Rust `calamine` command (the CLI already reads CSV/XLSX).
- Date, serial, table, graph, material and bind-value elements.
- Batch printing inside the app (Excel/CSV -> labels).
- Local font manager (bundled + user fonts).
- Print settings: copies, density, speed, print mode, half cut, test page.
- Device settings: calibration, paper info, auto-shutdown, key functions, usage.

### 2. Project file (save / open full editor state)
- Format `.niimbotproj` (JSON): `{ version, document, editorState, ui, meta }`
  - `document`: the label JSON exactly as printed/exported
  - `editorState`: per-element `name` / `hidden` / `locked` (editor-only, keyed by element id)
  - `ui`: selected element, active tab, zoom
  - `meta`: name, created/modified timestamps
- Toolbar: **Save project** / **Open project**, kept separate from **Save JSON**
  (document export) and **Open JSON** (template import).
- Tauri: use the dialog + fs plugins for native file dialogs; in browser dev mode
  fall back to download / file input.
- Autosave the project to localStorage and offer restore on startup.
- Round-trip test: save -> reload -> identical document, layer names and
  visibility/lock state.

### 3. UI/UX audit
- Visual hierarchy, spacing, alignment, component states (hover/focus/disabled/
  loading/empty), feedback (toasts, errors, connection status), accessibility
  (contrast, keyboard, focus ring, target size), i18n overflow with zh-TW, dark
  theme contrast, icon consistency, editor flow (insert -> edit -> save -> print).

## Explicitly out of scope: NIIMBOT cloud

Account/login, cloud templates/goods/shop, VIP, cloud OCR, OSS assets, MQTT
sessions, cloud fonts, cloud firmware download, push/ads.

### 3. Grayscale (16-level) across the Rust stack
- `niimbot-render`: 16-level gray output (Rec.601 luminance, `level = clamp(round(v/16), 0, 15)`,
  error diffusion 5/16, 2/16, 6/16, 3/16, LUT `level*17`), matching the verified Python path.
- `niimbot-protocol`: `0x8d` gray-row payload encoder (sub-commands `0x84` blank / `0x86` data,
  16-bit length, run descriptors).
- CLI/GUI: gray print option when the printer reports 16-gray support.

### 4. Virtual standard printer bridge (IPP / RAW)
- Goal: the NIIMBOT appears as a normal OS printer so any application can print
  to it, not only our editor.
- Design A (recommended): a local IPP Everywhere server inside the desktop app,
  advertised with mDNS/Bonjour. macOS and Windows 10+ both add it as a network
  printer with the built-in IPP class driver. Accept PDF, PNG/JPEG and PWG Raster.
- Design B (fallback): a RAW TCP 9100 endpoint that accepts NIIMBOT frames /
  packed rows for tooling that already speaks the protocol.
- Pipeline: spool job -> rasterize (images natively; PDF via an external engine
  such as pdfium or pdftoppm) -> 1-bit at printer dpi -> scale/crop to printhead
  width -> one label per page -> BLE transport -> printer.
- Risks: PDF rasterization dependency, driverless IPP compatibility matrices,
  label length from page size, and no hardware for end-to-end validation yet
  (mock transport tests only).

## Later (needs hardware)

- Validate BLE discovery/GATT on the D11 Pro (142 dots, 300 dpi).
- Confirm PrintStart / SetPageSize variants and row timing with a real print.
