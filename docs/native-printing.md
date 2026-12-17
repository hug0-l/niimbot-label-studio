# Native printing on Windows (IPP bridge)

Goal: make the NIIMBOT D11 Pro appear as a normal printer in Windows so any
application can print to it, without the official NIIMBOT application.

## Verified / current status

- Classic Bluetooth SPP (`COM11` on this machine) is the verified working
  transport for printing (app, CLI and the existing print job pipeline).
- BLE GATT on Windows currently drops on the first operation; firmware 4.28
  ("优化蓝牙连接" / Bluetooth connection optimisation) has been downloaded but
  not flashed yet. See `analysis/firmware_d11pro.md`.
- `niimbot-ipp` now has a **serial backend** (`BackendKind::Serial`), so the
  IPP Everywhere server can drive the real printer over SPP instead of only
  the virtual printer or BLE.
- Windows 10 Pro build 26300 on this machine has the built-in
  **Microsoft IPP Class Driver** and `Add-Printer -IppURL`.
- Hardware validation of the full IPP path is still pending (the printer was
  not connected/paired when the serial backend was added; only the mock IPP
  flow and the serial backend error path have been exercised).

## Run the bridge

The printer must be paired and visible as a COM port (for example `COM11`).

```powershell
cd C:\Users\hug0-l\Projects\niimbot-re\rust
cargo run -p niimbot-ipp --bin niimbot-ippd -- `
  --serial-port COM11 `
  --port 631 `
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

## Limitations / next steps

- This is a user-space IPP bridge that must be running (future: Windows
  service / scheduled task wrapper for auto-start).
- Print via the bridge uses the same verified SPP sequence as the app/CLI.
- BLE is still not a reliable native transport on Windows; the firmware
  4.28 Bluetooth-optimisation update and live GATT characteristic discovery
  are the next steps there.
