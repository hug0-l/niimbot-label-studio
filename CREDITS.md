# Credits

This project builds on public documentation and open-source work by others.

## Documentation and protocol references

- **NIIMBOT Community Wiki** - https://printers.niim.blue -
  https://github.com/MultiMote/niimbot-wiki (CC-BY-SA-4.0).
  Primary public protocol reference: packet structure, command list, per-model
  print task sequences, label types, RFID tags, firmware and hardware notes.
  We cross-reference it; any quoted text remains under CC-BY-SA-4.0.
- **NiimBlueLib / NiimBlue** by MultiMote - https://github.com/MultiMote/niimbluelib -
  behavioural reference for packet sequences and model quirks.
- **niimprint** (AndBondStyle), **NiimPrintX** (labbots), **hass-niimbot**
  (eigger) - independent clients used to cross-check framing and the print flow.
- **NIIMBOT** app (v6.7.2) - the subject of the interoperability analysis. The
  APK and its assets are not redistributed in this repository.

## Open-source libraries

Rust: btleplug, tokio, tauri, serde, fontdue, qrcode, barcoders, datamatrix,
image, calamine, clap, csv, anyhow. The PDF417 codeword pattern table
(`niimbot-render/src/pdf417_tables.rs`) is generated from bwip-js / Barcode
Writer in Pure PostScript (MIT, © Terry Burton).

Python: bleak, Pillow, openpyxl, segno, python-barcode, ppf-datamatrix.

Web: React, Vite, Konva, bwip-js, qrcode, Playwright.

Trademarks and copyrights remain with their respective owners. This project is
not affiliated with or endorsed by NIIMBOT.
