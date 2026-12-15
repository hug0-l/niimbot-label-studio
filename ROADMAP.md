# Roadmap / work queue

Updated: 2026-12-14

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

## In progress (subagents)

- Rust: 16-level grayscale render path + CLI `--gray`
- App: local font manager + device settings page

## Queued

### 1. Printer-aware editor (drive the UI from `printerList.json`)
1. **Model profile**: pick a printer model -> max width, dpi, printhead dots,
   max label length, density range, supported transports, calibration/cutter/
   RFID support, and model-id lookup from `PrinterInfo 0x08` (e.g. 10039 = D11 Pro).
2. **Paper/label presets**: common roll sizes (12x22, 12x30, 12x40, 12x50,
   12x75 mm for D-series) plus paper form (gap / black mark / continuous /
   transparent) mapped to `SetLabelType 0x23`, blind zone and calibration prompts.
3. **Design-time validation**: over-width/over-height warnings, barcode module
   < 2 dots, tiny text, unsupported element for the model, export guard.
4. **Consumable status**: read RFID (`0x1a`) for capacity/used -> remaining
   labels estimate, low-paper warning, paper-vs-setting mismatch warning.
5. **Print settings panel**: density, speed, copies, print mode (thermal /
   transfer), half cut, test page - shown only when the model supports them.
6. **Templates and batch**: filter the built-in templates by the selected model
   width, estimate labels per roll, warn when a batch exceeds the remaining paper.

### 2. Label size resolution (RFID -> size)
- **Local catalog (recommended)**: read the RFID barcode/uuid, remember the
  size the user enters once, store it locally (`consumable.json`), and apply it
  automatically the next time the same roll is inserted. Fully offline.
- **Optional official query**: the app fetches dimensions from
  `print.niimbot.com` by label barcode. Candidate endpoints found in the app:
  `/materialLib/`, `/product/customStorage/scanCode/v2`,
  `/template/getCloudTemplateByScanCode`. Needs the user's token
  (`NIIMBOT_TOKEN` env or `~\.niimbot_token`); implement read-only, only for the
  user's own account, once the endpoint is confirmed.

### 3. Remaining local features
- Date, serial, table, graph, material and bind-value elements.
- Local font manager (bundled + user fonts) and glyph fallback.
- Device settings pages: calibration, paper info, auto shutdown, key functions,
  volume, usage counters, printing history.
- PDF import, GS1-128 and more barcode types, expressions for data transforms.

### 4. Grayscale (16-level) across the Rust stack
- `niimbot-render`: 16-level gray output (Rec.601 luminance, `level = clamp(round(v/16), 0, 15)`,
  error diffusion 5/16, 2/16, 6/16, 3/16, LUT `level*17`), matching the verified Python path.
- `niimbot-protocol`: `0x8d` gray-row payload encoder (sub-commands `0x84` blank / `0x86` data,
  16-bit length, run descriptors).
- CLI/GUI: gray print option when the printer reports 16-gray support.

### 5. Virtual standard printer bridge (IPP / RAW)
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

### 6. UI polish: context menu + motion- Canvas right-click context menu: duplicate, delete, copy/paste, bring to
  front / send to back, lock, hide; on empty canvas: paste, select all.
  Keyboard-accessible (Shift+F10 or the context-menu key), closes on Escape or
  outside click.
- Subtle motion system: 120-200 ms ease-out for panel/tab switches, modal and
  toast enter/exit, drop indicator, hover/active feedback. Every animation must
  respect `prefers-reduced-motion: reduce` with an instant fallback.
- i18n (en + zh-TW), Playwright coverage for the menu and a reduced-motion check.

### 7. Canvas rotation and settings IA
- Apply a template's `canvasRotate` when loading it (currently ignored - likely
  why some NIIMBOT templates look wrong), and add a view-only rotation control
  (0/90/180/270) that does not change the exported output.
- Reorganise the right panel: Label (design geometry/paper/model), Print
  (density/speed/copies/mode/half cut/test page/preview), Device (connection,
  RFID, calibration, usage, firmware - the existing modal).

### 8. Connection lifecycle and comms (app)
- Discovery: on startup list serial ports and remembered BLE devices; remember
  the last used link (BLE or COM port).
- Friendly device names in every device list:
  - serial ports: NIIMBOT handshake first (`NIIMBOT D11 Pro (COM11)`), then
    the OS description (Windows PnP / macOS / Linux sysfs), else
    `unknown device (COM10)`;
  - BLE scan results: `name (address)`, with a clear fallback for unnamed
    devices;
  - the printer panel always shows the resolved name with the technical id in
    brackets.
- Connect wizard: BLE scan vs classic serial, with clear status and errors.
- Comms health: heartbeat keep-alive, disconnect detection, auto-reconnect with
  backoff, and visible link state in the UI.
- Print queue: per-job status (queued / printing / done / failed), retry and
  cancel; survives a printer sleep or reboot.

### 9. Print geometry guides (app) — see `docs/print_geometry.md`
- Fix the head-axis bug: the non-printable strip must follow the printhead
  axis (height on a landscape label), not the width.
- Fix `applyModelDefaults`: clamp the head axis, not `width_mm`, so a 50 mm
  landscape label is not squashed to 12 mm.
- Bleed band: diagonal hatch between the safe area and the paper edge
  (unreachable strip 0.904 mm per long edge + rounded ends).
- Content overflow: outline the part of any element that leaves the paper.
- Cut preview toggle: rounded-corner mask (radius configurable, default
  1.5 mm) so the user sees the finished label.
- Default safe margin 0.9 mm (not 0.5 mm) for 14 mm stock on a 144-dot head.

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

- Validate BLE discovery/GATT on the D11 Pro (142 dots, 300 dpi).
- Test the per-model print task sequences documented by the community wiki
  (D11_V1, D110, B1, D110M_V4) on the D11 Pro and pick the matching one.
- Confirm PrintStart / SetPageSize variants and row timing with a real print.
- RFID tag read on real consumed labels.
