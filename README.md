<p align="center">
  <img src="docs/banner.png" alt="Label Studio - label editor and printer toolkit" width="100%">
</p>

# Label Studio

A cross-platform (macOS / Windows) label editor and printer toolkit for
compatible NIIMBOT thermal label printers, built from independent
interoperability research. Primary test device: **D11 Pro** (300 dpi, 12 mm /
142 dots printhead); other models are supported best-effort.

This is an independent project. No official NIIMBOT application, assets or
documentation are bundled or redistributed. The XAPK and extracted proprietary
artifacts are **not** in this repository (see `.gitignore`).

## Interoperability notes

| Area | Report |
|---|---|
| Printer protocol notes (BLE / SPP / Wi-Fi / MQTT) | [analysis/protocol.md](analysis/protocol.md) |
| Label design, rendering, print-data pipeline | [analysis/label_design.md](analysis/label_design.md) |
| Architecture notes | [analysis/app_architecture.md](analysis/app_architecture.md) |
| Wi-Fi transport details | [analysis/wifi_protocol.md](analysis/wifi_protocol.md) |
| Printer model catalog (D11 Pro specifics) | [analysis/models.md](analysis/models.md) |
| Cross-platform implementation plan | [analysis/cross_platform_plan.md](analysis/cross_platform_plan.md) |
| Project summary | [analysis/SUMMARY.md](analysis/SUMMARY.md) |

Protocol in one line: `55 55 | cmd | len | data | bcc | AA AA` (bcc = XOR),
plus a 16-bit-length variant, a CRC32 firmware variant and a `0x03` prefix for
Connect. Print flow: PrintStart -> PageStart -> SetPageSize -> bitmap rows
(0x85/0x84/0x83/0x8d) -> PageEnd -> PrintEnd.

## Repository layout

The focus is the design app and native Windows printing; interoperability
notes live under `analysis/`.

```
app/            Tauri v2 + React label editor (primary product)
windows-driver/ native Windows print driver and spooler port monitor
rust/           Rust workspace: protocol, mock, render, transport, CLI
analysis/       interoperability notes and protocol tooling
  tools/        standalone helper scripts
  lab/          Python packet lab, mock printer, batch generator, cloud pulls
docs/           product and development docs
```

## Quick start

Python lab (bleak + pillow):

```powershell
cd analysis/lab
python -m pip install -r requirements.txt
python mock_printer.py                 # offline round-trip
python batch_print.py --values "A001" --dry-run
python niimbot_lab.py scan             # with a printer nearby
```

Rust:

```powershell
cd rust
cargo test --workspace
```

App:

```powershell
cd app
npm install
npm run dev
```

## Release products

Download from the [v0.5.0 release](https://github.com/hug0-l/niimbot-label-studio/releases/tag/v0.5.0):

- **NIIMBOT Label Studio** - desktop label editor installer
  (`NIIMBOT Label Studio_0.5.0_x64-setup.exe`).
- **Native Windows print driver** - v3 Unidrv minidriver + spooler port
  monitor package (`niimbot-native-driver-v0.5.0-win64.zip`), creating the
  `NIIMBOT D11 Pro` queue for 12 x 40 mm labels. Install with
  `install.ps1` from an elevated PowerShell. See
  [docs/native-printing.md](docs/native-printing.md).

## Hardware notes

- D11 Pro: 300 dpi, 144-dot (12 mm) print head, Bluetooth Classic SPP is the
  supported Windows transport; BLE on Windows remains unreliable.
- D11/D110-class 203 dpi printers: 384 dots (48 mm) printhead.
- `analysis/lab/niimbot_lab.py --width` and `batch_print.py --dpi` select the geometry for other models.

## Status

- Protocol codec, label renderer, mock printer, batch generator: working.
- Rust protocol/mock/render/transport crates: working, tests green.
- Desktop label editor (`app/`, Tauri v2 + React/Konva): working; v0.5.0.
- Native Windows printing: working from the `NIIMBOT D11 Pro` queue;
  validated on hardware with single-page and multi-page GDI jobs.
- Firmware update mode: working; validated on the D11 Pro (4.27 -> 4.28).

## Legal

Independent interoperability research on hardware owned by the researcher.
No protection was bypassed. Protocol facts come from observation and public
documentation. NIIMBOT is a trademark of its respective owner; this project is
not affiliated with, sponsored by or endorsed by NIIMBOT. Third-party names
are used only for identification and compatibility.

See [CREDITS.md](CREDITS.md) for documentation and library attribution
(the community wiki is CC-BY-SA-4.0).
