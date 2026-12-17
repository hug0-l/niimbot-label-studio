# Native printing on Windows (IPP bridge)

Goal: make the NIIMBOT D11 Pro appear as a normal printer in Windows so any
application can print to it, without the official NIIMBOT application.

## Verified / current status

- Classic Bluetooth SPP (`COM11` on this machine) is the verified working
  transport for printing (app, CLI and the existing print job pipeline).
- BLE GATT on Windows currently drops on the first operation; firmware 4.28
  ("优化蓝牙连接" / Bluetooth connection optimisation) has been downloaded but
  not flashed yet. See `analysis/firmware_d11pro.md`.
- `niimbot-ipp` has a **serial backend** (`BackendKind::Serial`), so the IPP
  Everywhere server drives the real printer over SPP instead of only the
  virtual printer or BLE. PDF jobs are rasterized with Windows' built-in
  `Windows.Data.Pdf` renderer (no Poppler/MuPDF install needed).
- Windows 10 Pro build 26300 has the built-in **Microsoft IPP Class Driver**
  and `Add-Printer -IppURL`.
- **Verified on hardware (2026-12-17):**
  - D11 Pro classic Bluetooth paired (`00:AF:5C:69:04:01`; the BLE side is
    `C0:AF:5C:01:04:69`). Windows assigned classic SPP **COM4** (not COM11).
  - `niimbot-ippd --serial-port COM4 --port 631 --no-mdns` reported backend
    `serial COM4`, printhead 142 dots @ 300 dpi, default media 12 x 40 mm.
  - Admin PowerShell:
    `Add-Printer -Name "NIIMBOT D11 Pro" -IppURL "http://127.0.0.1:631/ipp/print"`
    created `NIIMBOT D11 Pro` with driver `Microsoft IPP Class Driver`.
  - A Windows GDI `PrintDocument` job (12 x 40 mm page) was rendered by the
    driver to `application/pdf` (72,878 bytes), received by `niimbot-ippd`,
    rasterized by `Windows.Data.Pdf` to 142 x 471 dots, printed over COM4,
    and completed (`PrintStatus page 1, print 100 %, feed 100 %`). One label
    was used.
  - Windows' own "Test Page" used a Letter/A4 PDF; before the Windows PDF
    renderer was added it failed with `needs pdftoppm or mutool` (no label
    consumed). With the built-in renderer the PDF path works.

## Run the bridge

The printer must be paired and visible as a COM port (on this machine the
classic SPP port is currently `COM4`).

```powershell
cd C:\Users\hug0-l\Projects\niimbot-re\rust
cargo run -p niimbot-ipp --bin niimbot-ippd -- `
  --serial-port COM4 `
  --port 631 `
  --label-height 40 `
  --name "NIIMBOT D11 Pro"
```

Options:

- `--serial-port COM11`: real printer over classic SPP / USB serial (default
  `serial` feature).
- `--address <BLE-address-or-name>`: BLE backend (build with
  `--features ble`; currently unreliable on Windows until BLE is fixed).
- `--mock`: virtual printer, useful for testing the IPP/HTTP side without
  hardware.
- `--port` is the IPP HTTP port (default 631); `--bind` defaults to
  `127.0.0.1`.
- mDNS advertises `_ipp._tcp` unless `--no-mdns` is passed. Keep the bridge
  process running while printing.

The printer URI is `ipp://127.0.0.1:631/ipp/print` and the HTTP endpoint is
`http://127.0.0.1:631/ipp/print`.

## Add it as a native Windows printer

Windows 10 (build 1903+) / 11 includes the Microsoft IPP Class Driver. In an
admin PowerShell while the bridge is running:

```powershell
Add-Printer -Name "NIIMBOT D11 Pro" -IppURL "http://127.0.0.1:631/ipp/print"
Get-Printer -Name "NIIMBOT D11 Pro"
```

Or manually: **Settings -> Bluetooth & devices -> Printers & scanners -> Add
device -> Add manually -> Add a printer using an IP address or hostname ->
Device type: IPP Device**, URL `ipp://127.0.0.1:631/ipp/print`.

If the printer is later served on the LAN (bind `0.0.0.0`), use the machine's
LAN IP instead of `127.0.0.1`. Windows selects the IPP Class Driver itself
when using `-IppURL`; do not combine `-IppURL` with `-DriverName`.

To remove the test queue:

```powershell
Remove-Printer -Name "NIIMBOT D11 Pro"
```

## What the bridge accepts

`niimbot-ipp` advertises/accepts PDF, PNG, JPEG, PWG raster and packed raw
rows (`application/octet-stream`), plus label-document JSON on its aliases.
The configured head is 142 dots wide at 300 dpi (≈12 mm, D11 Pro) and
documents are scaled to that width and thresholded to 1-bit rows. The Windows
driver page size should be set to the label geometry (for example 40 × 12 mm,
landscape) so the printed content is oriented and sized correctly; this needs
hardware validation with a real Windows print job.

## Known limitations / next steps

- This is a user-space IPP bridge that must be running while printing
  (currently process `niimbot-ippd`; future: Windows service / scheduled task
  wrapper for auto-start).
- Print via the bridge uses the same verified SPP sequence as the app/CLI.
- The app cannot hold COM4 open at the same time as the bridge opens it for a
  native print job; disconnect the app while using the Windows printer.
- Classic SPP + native IPP is the verified working path (D11 Pro flashed to
  4.28; COM4 when awake/paired).
- BLE after 4.28 is still not reliable on Windows: even after a power cycle
  and fresh BLE pairing, the first characteristic read/notify/write drops the
  link (MediaTek RZ616 adapter on this host). Use SPP for now.
