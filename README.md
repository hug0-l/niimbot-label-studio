<p align="center">
  <img src="docs/banner.png" alt="Label Studio - NIIMBOT label editor, protocol toolkit and printer bridge" width="100%">
</p>

# Label Studio

A cross-platform (macOS / Windows) label editor and printer toolkit for
NIIMBOT thermal label printers, built from independent interoperability
research. Primary test device: **D11 Pro** (300 dpi, 12 mm / 142 dots
printhead); other models are supported best-effort.

The XAPK itself and all extracted proprietary artifacts are **not** in this
repository (see `.gitignore`). Only our own analysis, code and reports are.

## What was reverse engineered

| Area | Report |
|---|---|
| Printer protocol (BLE / SPP / Wi-Fi / cloud MQTT) | [analysis/protocol.md](analysis/protocol.md) |
| Label design, rendering, print-data pipeline | [analysis/label_design.md](analysis/label_design.md) |
| App architecture, cloud endpoints, DexVMP protection | [analysis/app_architecture.md](analysis/app_architecture.md) |
| Wi-Fi transport details | [analysis/wifi_protocol.md](analysis/wifi_protocol.md) |
| Printer model catalog (D11 Pro specifics) | [analysis/models.md](analysis/models.md) |
| macOS/Windows implementation plan | [analysis/cross_platform_plan.md](analysis/cross_platform_plan.md) |
| Project summary | [analysis/SUMMARY.md](analysis/SUMMARY.md) |

Protocol in one line: `55 55 | cmd | len | data | bcc | AA AA` (bcc = XOR),
plus a 16-bit-length variant, a CRC32 firmware variant and a `0x03` prefix for
Connect. Print flow: PrintStart → PageStart → SetPageSize → bitmap rows
(0x85/0x84/0x83/0x8d) → PageEnd → PrintEnd.

## Repository layout

The focus is the design app; all reverse-engineering material lives under
`analysis/`.

```
app/            Tauri v2 + React label editor (primary product)
rust/           Rust workspace: protocol, mock, render, transport, CLI
analysis/       all reverse-engineering material: reports, codec, renderer,
                SDK/asset inventories, extracted evidence
  tools/        standalone helper scripts (strings, offsets, disassembly)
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

## Hardware notes

- D11 Pro: 300 dpi, 142 dots (12 mm) printhead, Bluetooth only (BLE or SPP).
- D11/D110-class 203 dpi printers: 384 dots (48 mm) printhead.
- `analysis/lab/niimbot_lab.py --width` and `batch_print.py --dpi` select the geometry.

## Status

- Protocol codec, label renderer (Python), mock printer, batch generator: working.
- Rust protocol/mock/render/transport crates: working, tests green.
- Desktop label editor (`app/`, Tauri v2 + React/Konva): MVP working.
- Real-hardware validation: pending (no printer connected yet).

## Legal

Independent interoperability research on hardware owned by the researcher.
No protection was bypassed. Protocol facts come from observation and public
documentation (https://printers.niim.blue/). NIIMBOT trademarks belong to
their owner; this project is not affiliated with or endorsed by NIIMBOT.

See [CREDITS.md](CREDITS.md) for documentation and library attribution
(the community wiki is CC-BY-SA-4.0).
