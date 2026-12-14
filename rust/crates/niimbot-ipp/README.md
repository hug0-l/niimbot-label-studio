# niimbot-ipp

Local **IPP Everywhere** server that exposes a NIIMBOT label printer as a
normal OS printer. macOS, Windows 10+ and CUPS add it as a network printer and
print through their own IPP client, so any application can print to the
NIIMBOT instead of only the vendor app.

```
OS IPP client ──HTTP/IPP──▶ niimbot-ipp ──▶ decode ──▶ 1-bit rows ──▶ PrinterSession
                            (std TcpListener)             │              (MockTransport
                                                          │               or BLE)
                             document-format:             ├─ application/pdf   → pdftoppm / mutool
                               application/pdf            ├─ image/png         → image crate
                               image/png / image/jpeg     ├─ image/jpeg        → image crate
                               application/pwg-raster     ├─ application/pwg-raster (1-bit RaS2)
                               application/octet-stream   ├─ label JSON        → niimbot-render
                                                          └─ packed rows
```

## Library layout

| module | role |
|---|---|
| `ipp` | IPP 1.1/2.0 binary codec: value tags, attribute groups, messages, response builder |
| `http` | minimal HTTP/1.1 POST reader (`Content-Length`, chunked, `100-continue`) and response writer |
| `pipeline` | document decoding → packed 1-bit rows at the printhead width |
| `backend` | `Backend` trait, `MockBackend` (virtual printer + recorded jobs), BLE backend (feature `ble`) |
| `server` | listener, operation dispatch, job table, printer attributes, job attributes |
| `mdns` | `_ipp._tcp` advertisement through `mdns-sd` (feature `mdns`, default) |
| `config` | printhead width, DPI, max height, bind address, backend |

## IPP operations

`Get-Printer-Attributes`, `Validate-Job`, `Print-Job`, `Create-Job`,
`Send-Document`, `Cancel-Job`, `Get-Jobs` and `Get-Job-Attributes`, over IPP
1.1 and 2.0. Jobs are processed synchronously: the IPP response carries the
final job state.

Required printer attributes are advertised, including
`printer-uri-supported`, `uri-authentication-supported`/`uri-security-supported`
(`none`), `printer-name`, `printer-info`, `printer-make-and-model`,
`printer-state`, `document-format-supported`, `printer-resolution-supported`,
`sides-supported` (`one-sided`), `media-supported` (custom min/max derived
from the printhead width and `--max-height`), `color-supported` (`false`) and
`ipp-versions-supported` (`1.1`, `2.0`).

## Running

```powershell
cargo build -p niimbot-ipp
# mock backend on the default IPP port
cargo run -p niimbot-ipp --bin niimbot-ippd -- --port 631
# real BLE printer (needs the ble feature)
cargo run -p niimbot-ipp --bin niimbot-ippd --features ble -- --address "D11 Pro"
```

Options: `--port`, `--width` (printhead dots), `--dpi`, `--max-height`,
`--bind`, `--mock`, `--address` (BLE address / peripheral id / name
substring), `--name`, `--once`, `--no-mdns`.

With the defaults the server listens on `ipp://127.0.0.1:631/ipp/print`,
advertises `_ipp._tcp` via Bonjour/mDNS and prints to the virtual printer.

## Adding the printer

### macOS

1. Start `niimbot-ippd` (keep it running).
2. *System Settings → Printers & Scanners → Add Printer*.
3. The `NIIMBOT D11 Pro` entry appears under **Default** via Bonjour; select
   it (driver: *IPP Everywhere* / *AirPrint*). Alternatively choose
   **IP**, protocol *IPP*, address `127.0.0.1`, queue `ipp/print`.
4. Print a PDF or image; each page becomes one label.

### Windows 10/11

1. Start `niimbot-ippd`.
2. *Settings → Bluetooth & devices → Printers & scanners → Add device*.
   The mDNS entry may appear automatically; otherwise use
   *Add manually → Add a printer using an IP address*:
   - Device type: **IPP printer** (or "Autodetect")
   - Hostname or IP address: `127.0.0.1`, Port `631`
   - Queue name: `ipp/print`
3. Windows installs the built-in **IPP class driver**; no NIIMBOT driver is
   needed. Print from any application.

If mDNS is blocked, the URL `ipp://127.0.0.1:631/ipp/print` is all the OS
needs, and `http://127.0.0.1:631/` shows a status page.

### CUPS

```sh
lpadmin -p niimbot -E -v ipp://127.0.0.1:631/ipp/print -m everywhere
```

## Limits

- Labels are a single page: the document is scaled to the printhead width
  (default 142 dots) and rejected above `--max-height` (default 2000 dots).
- PDF rasterization needs `pdftoppm` (poppler) or `mutool` on `PATH`;
  without them PDF jobs are rejected with
  `client-error-document-format-not-supported`.
- PWG raster support is best effort and limited to 1-bit `RaS2` streams.
- Only one-sided, black-and-white printing; copies are handled by the printer
  protocol.
- `_ipps._tcp` (TLS) is not advertised: the bridge speaks plain HTTP on the
  loopback interface. Use `ipp://`, not `ipps://`.
- BLE printing uses the `ble` cargo feature and a real printer; everything
  else is testable without hardware.
- The printer must be powered on and paired/reachable for real jobs; the mock
  backend is the default so the server always starts.

## Tests

```powershell
cargo test -p niimbot-ipp
cargo clippy -p niimbot-ipp --all-targets -- -D warnings
```

The integration tests run a real `TcpListener` on an ephemeral port with a raw
IPP client helper: request parsing, Get-Printer-Attributes response bytes,
Print-Job with a PNG verified against the rows recorded by the mock backend,
unsupported formats, and Create-Job + Send-Document. No hardware is needed.
