# Roadmap / work queue

Updated: 2026-12-15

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
