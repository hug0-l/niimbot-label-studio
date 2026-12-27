# NIIMBOT Label Studio (`app/`)

A desktop label editor for NIIMBOT thermal printers, built as a Tauri v2 shell
around a React + TypeScript + Vite frontend. The canvas is Konva, geometry is in
millimetres, and the document format is the JSON consumed by the Rust label
renderer (`rust/crates/niimbot-render`).

This is the editor only: it renders previews and exports print-resolution PNGs.
No printer transport is connected yet, so printing is disabled.

## Stack

| Layer | Choice |
|---|---|
| Desktop shell | Tauri v2 (Rust) |
| UI | React 18 + TypeScript |
| Build | Vite 6 |
| Canvas | Konva + react-konva |
| QR preview | `qrcode` |
| 1D barcode / Data Matrix preview | `bwip-js` |

## Layout

```
app/
├── index.html
├── package.json
├── vite.config.ts
├── tsconfig.json
├── src/
│   ├── App.tsx                    editor state, toolbar actions, shortcuts
│   ├── document.ts                schema parse/serialize, defaults, {key} resolution
│   ├── types.ts                   LabelDocument / element types
│   ├── components/
│   │   ├── CanvasStage.tsx        mm stage, grid, zoom, export-to-PNG
│   │   ├── ElementNode.tsx        Konva element rendering + drag/resize
│   │   ├── Toolbar.tsx            New / Open / Save / Export PNG / Print
│   │   ├── Palette.tsx            insert text, QR, barcode, Data Matrix, image
│   │   ├── PropertiesPanel.tsx    geometry, content, align, z-order, delete
│   │   └── ValuesEditor.tsx       key/value pairs for {placeholders}
│   └── hooks/                    code previews, image loading
├── examples/
│   └── sample.label.json         opens with the toolbar's Open button
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── Info.plist                 macOS: Bluetooth usage descriptions
    ├── capabilities/default.json
    └── src/lib.rs                 Tauri commands (transport session, print, USB-CDC unlock, devices)
```

## Development

Requirements: Node 18+ (tested with Node 24 / npm 11) and, for the desktop
shell, a stable Rust toolchain.

```powershell
cd app
npm install
npm run dev          # browser dev server at http://localhost:5173
npm run build        # tsc --noEmit + vite build into dist/
npm run tauri dev    # desktop window (starts Vite first)
npm run tauri build  # release binary + platform bundles (Windows: MSI + NSIS; macOS: .app + .dmg)
```

The frontend runs in a normal browser for development. Tauri-only features
are detected at runtime via `__TAURI_INTERNALS__`; in the browser the print
action reports "not connected (browser preview)".

> The dev server uses port 5173 because Windows may reserve Vite/Tauri's usual
> 1420 (for example the 1337–1436 excluded range). Change the port in
> `vite.config.ts` and `src-tauri/tauri.conf.json` together if needed.

## Release builds

`tauri.conf.json` sets `bundle.targets = "all"`, so `npm run tauri build`
produces every bundle the host OS supports. Preferences are per-user
(localStorage + the app data directory); no config is shared between Windows
and macOS.

### Windows (built and verified on Windows)

```powershell
cd app
npm ci
npm run tauri build
```

Outputs (`app/src-tauri/target/release/bundle/`):

| Bundle | File |
|---|---|
| NSIS installer | `nsis\NIIMBOT Label Studio_0.5.0_x64-setup.exe` (~4.6 MiB) |
| MSI | `msi\NIIMBOT Label Studio_0.5.0_x64_en-US.msi` (~6.5 MiB) |

Requirements: Rust stable (MSVC toolchain), WebView2 (Windows 10/11 ships
it), Node 22+. Tauri downloads NSIS and WiX on first build. PDF import uses
the built-in `Windows.Data.Pdf` — no extra tools.

### macOS (must be built on macOS; universal binary)

macOS bundles cannot be cross-compiled from Windows: `tauri build` needs
the macOS toolchain (`codesign`, `hdiutil`). On a Mac (or the CI workflow
below):

```bash
cd app
npm ci
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npx tauri build --target universal-apple-darwin     # arm64 + Intel
```

Outputs: `app/src-tauri/target/universal-apple-darwin/release/bundle/dmg/*.dmg`
and `.../bundle/macos/*.app` (universal).

Notes:

* `src-tauri/Info.plist` adds `NSBluetoothAlwaysUsageDescription` /
  `NSBluetoothPeripheralUsageDescription` (CoreBluetooth requires them).
* Without an Apple Developer ID the app is unsigned: the first launch is
  blocked by Gatekeeper — right-click → Open (or `xattr -dr
  com.apple.quarantine` the app). Configure the `APPLE_*` repository secrets
  for a signed + notarized build (the release workflow picks them up).
* Serial / SPP works through `/dev/cu.*`; BLE uses CoreBluetooth via
  `btleplug`.
* PDF import shells out to `pdftoppm` (poppler) or `mutool`; the lookup
  also checks `/opt/homebrew/bin`, `/usr/local/bin` and `/opt/local/bin`
  besides `PATH` (`brew install poppler` or `brew install mupdf-tools`).

### CI release workflow

`.github/workflows/release.yml` builds both platforms on GitHub runners
(`windows-latest`: NSIS + MSI; `macos-latest`: universal `.app` + `.dmg`),
uploads them as workflow artifacts and, on an `app-v*` tag, attaches them to
a GitHub release. Run it from the Actions tab (`workflow_dispatch`) or push
a tag. Signing secrets are optional (see the header comment in the file).

## Label document schema

All geometry is millimetres with a top-left origin. The saved JSON is exactly
the schema below; editor-only element ids are stripped on save and regenerated
on open. Values are referenced from content with `{key}` placeholders.

```json
{
  "version": 1,
  "width_mm": 30.0,
  "height_mm": 20.0,
  "dpi": 300,
  "values": { "value": "NIIM-001" },
  "elements": [
    { "type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 28, "h_mm": 4,
      "text": "{value}", "font_size_mm": 3, "align": "center" },
    { "type": "qr", "x_mm": 1, "y_mm": 6, "w_mm": 8, "h_mm": 8,
      "data": "{value}", "ec": "M" },
    { "type": "barcode", "x_mm": 10, "y_mm": 6, "w_mm": 18, "h_mm": 8,
      "sym": "code128", "data": "{value}" },
    { "type": "datamatrix", "x_mm": 1, "y_mm": 15, "w_mm": 4, "h_mm": 4,
      "data": "{value}" },
    { "type": "image", "x_mm": 24, "y_mm": 14, "w_mm": 5, "h_mm": 5,
      "path": "data:image/png;base64,..." }
  ]
}
```

| Element | Fields |
|---|---|
| `text` | `text`, `font_size_mm`, `align` (`left` / `center` / `right`) |
| `qr` | `data`, `ec` (`L` / `M` / `Q` / `H`) |
| `barcode` | `data`, `sym` (`code128`, `code39`, `ean13`, `ean8`, `upca`, `itf14`, `codabar`, `pdf417`) |
| `datamatrix` | `data` |
| `image` | `path` (data URL or URL) |

Geometry `x_mm`, `y_mm`, `w_mm`, `h_mm` is required on every element.
`dpi` is used for PNG export and is the print resolution hint (203 or 300 for
NIIMBOT hardware). The renderer converts with `px = round(dpi / 25.4 × mm)`.

## Features

- Millimetre canvas with 1 mm grid, 5 mm major lines, label boundary, fit/zoom
  slider (25 %–400 % of fit) and px/mm readout.
- Palette: text, QR code, barcode, Data Matrix, image (file picker; encoded as a
  data URL in `path`).
- Select, drag and resize elements with a Konva transformer; 0.1 mm snapping.
- Properties panel: x/y/w/h in mm, text/data, font size, align, QR error
  correction, barcode symbology, image replace/clear, duplicate, delete and
  z-order (back / backward / forward / front).
- Values editor: add, rename and remove `key → value` pairs, resolved live in
  all previews.
- Live code previews: QR via `qrcode`, 1D and Data Matrix via `bwip-js`.
- Toolbar: New, Open JSON, Save JSON, Export PNG at the document DPI, Print
  (disabled with a "connect printer" tooltip).
- Keyboard: `Delete` removes the selection, arrow keys nudge (Shift = 1 mm),
  `Ctrl+S` saves, `Ctrl+O` opens.
- Dark theme, tooltips, sensible starter document.

## Printing

`src-tauri/src/lib.rs` exposes the printer commands; all print/device
commands run over the active BLE or classic-serial (SPP) session:

| Command | Purpose |
|---|---|
| `connect_printer` / `connect_serial` / `disconnect_printer` / `printer_status` | connection + status snapshot |
| `print_label(json, gray?, consolePort?)` | print one label: 1-bit, or 16-level grayscale when `gray` is set and the printer advertises it (`0xAF` field `0x20`) |
| `print_batch(labels, copies?, consolePort?)` | print several labels |
| `configure_printer(settings)` | SetDensity / SetPrintSpeed / SetLabelType / SetPrintMode / HalfCut / PrintQuantity / PrintTestPage |
| `device_settings(action)` | calibrate `0x8E`, paper info `0x59`, usage `0x19`, RFID counter `0x54`, auto-shutdown `0x27`, volume `0x2E`, sounds `0x58`, test page `0x5A`, printer reset `0x28`, firmware `0x40 09`, serial `0x40 0b` |
| `read_rfid(tag)` / `read_printing_history` / `read_key_function` | consumable tag / per-roll history / key function |
| `console_unlock_line` / `unlock_rfid(consolePort)` | D11 Pro R5 RFID unlock over the USB-CDC debug console |
| `validate_firmware` / `flash_firmware` | firmware validation and transfer |

### 16-level grayscale

With grayscale selected, `print_label` renders through `render_gray`, rotates
by the document `print_rotation`, pads to the printhead width, sets the
PrintStart page color to `3` and streams `0x8D` rows. The print queue keeps
the `gray` flag per label job.

### D11 Pro R5 RFID unlock (USB-CDC console)

The D11 Pro 4.28 firmware refuses to print when the RFID tag is missing,
unreadable, or `used >= limit` (the `RfidInfo` `capacity` field is the limit)
— the commands reply `0xDB 14` (`WriteRfidFail`). The only field bypass is
the debug-console command `#20001 V04.01,D11_Pro-<serial>*`, sent to the
separate USB-CDC console port (USB VID:PID `3513:0001`, e.g. `COM5`, 115200
8N1, DTR/RTS). It sets the bypass flag `[0x207EC+0xB] = 1`; the firmware
clears it at PrintEnd and on power-off, so the line is sent before **every**
job (batch: before every copy) — the 16-level grayscale path included.

* Print tab → **RFID unlock (USB-CDC console)**: console port (USB-CDC ports
  are suggested from the serial-port list), *Unlock before every print (1-bit
  and grayscale)* toggle, and *Send unlock now* (shows the `#20001` line and
  the `#20001:1*38#` reply).
* Consumable panel: shows the used / limit state and warns when the roll is
  at or over its limit.
* The device dialog also exposes the firmware-verified extras: RFID success
  counter (`0x54`), sound settings (`0x58`, Bluetooth / power-on), and
  printer reset (`0x28`).

## Verification

- `npm install` – 112 packages, 0 vulnerabilities.
- `npm run build` – TypeScript strict check + Vite production build pass.
- `cargo check` in `src-tauri` – passes with the Tauri v2 dependency tree.
- Browser workflow tested in Firefox: starter label renders; add/delete/
  duplicate/z-order; property edits; values edits; Open JSON round-trip and
  error handling; Save JSON and Export PNG downloads (PNG is exactly
  `round(width_mm × dpi / 25.4)` × `round(height_mm × dpi / 25.4)` pixels).

## Icons

`src-tauri/icons/` was generated with `npx tauri icon src-tauri/icon-source.png`.
Regenerate after changing `icon-source.png`.
