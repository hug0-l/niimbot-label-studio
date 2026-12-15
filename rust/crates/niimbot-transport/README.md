# niimbot-transport

Transports and the printer session for NIIMBOT printers. Only the BLE link
needs real hardware: the protocol logic runs against the virtual printer from
`niimbot-mock`.

```
Transport (trait) ── MockTransport ── niimbot-mock state machine
                  └─ BtleTransport ── btleplug ── Windows WinRT / macOS CoreBluetooth
PrinterSession<T>  ── reassembly, request/response correlation, retry,
                       status parsing, print job
```

## Features

| Feature | Default | What it adds |
|---|---|---|
| `ble` | off | `BtleTransport`, `scan()`, btleplug + futures |
| `serial` | off | `SerialTransport`, `list_serial_ports()`, serialport |

The mock transport and the session are always available.

## Quick start (no hardware)

```rust
use niimbot_transport::{MockTransport, PrintOptions, PrinterSession};

let mut session = PrinterSession::new(MockTransport::default_printer());
session.connect().await?;
let status = session.status().await?;
println!("protocol {} max write {}", status.protocol_version, status.max_send_size);

let rows = vec![vec![0xFFu8; 8]; 16]; // 64 dots wide, 16 rows
session.print_job(&rows, 64, &PrintOptions::default()).await?;
```

(`?` assumes an enclosing `async fn` returning a `Result`.)

In tests, `MockTransport::with_chunk_size(n)` fragments responses like BLE
notifications and `MockTransport::drop_next_reads(n)` simulates lost
responses, exercising the timeout/retry path.

## BLE on Windows and macOS

```rust
use std::time::Duration;
use niimbot_transport::ble::{scan, BtleConfig};
use niimbot_transport::PrinterSession;

let printers = scan(Duration::from_secs(5)).await?;
let printer = printers.first().expect("no NIIMBOT printer found");
println!("{} ({}) rssi {:?}", printer.name, printer.address, printer.rssi);

let transport = printer.clone().connect(BtleConfig::default()).await?;
let mut session = PrinterSession::new(transport);
session.connect().await?;
let status = session.status().await?;
// The printer's own limit is authoritative; apply it to the GATT writes.
session.transport_mut().set_chunk_size(status.max_send_size as usize);
session.transport_mut().set_packet_interval(Duration::from_millis(status.packet_interval as u64));
```

Discovery accepts a device when it advertises the known NIIMBOT service UUID
(`e7810a71-73ae-499d-8c15-faa9aef0c3f2`) **or** its name looks like a printer
(contains `NIIMBOT`, or starts with a known model prefix such as `D11`, `B21`,
`C1`, `M2` followed by a separator). The characteristic is chosen by the known
UUID `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` first, then by
`NOTIFY + WRITE_WITHOUT_RESPONSE`, then `NOTIFY + WRITE`.

### Windows (WinRT)

* Unpackaged Win32 apps need no manifest capability; MSIX packages declare the
  `bluetooth` capability.
* No pairing is required - NIIMBOT printers expose an open GATT service.
* The default ATT payload is 20 bytes until the MTU is negotiated; writes are
  chunked at `BtleConfig::chunk_size` (20 by default).
* Windows caches the GATT table per device. After a firmware update, stale
  handles can fail: remove the device in Settings and let it rediscover.
* `discover_services` is wrapped in `connect_timeout` because WinRT GATT
  discovery can hang.

### macOS (CoreBluetooth)

* Add `NSBluetoothAlwaysUsageDescription` to `Info.plist`; sandboxed builds
  also need `com.apple.security.device.bluetooth`.
* `DiscoveredPrinter::id` is a per-Mac UUID, not a MAC address - persist it if
  you want to reconnect to the same printer.
* CoreBluetooth has no MTU API; keep the default 20-byte chunks or lower them
  if writes overflow, and pace with the printer's packet interval.

## Serial (Bluetooth SPP / USB)

Some models (the D11 Pro included) are far more reliable over Bluetooth
Classic SPP than over BLE. Once the printer is paired, the OS exposes it as a
serial port: `COM11` on Windows, `/dev/tty.*` on macOS, `/dev/rfcomm*` on
Linux.

```rust
use niimbot_transport::serial::{list_serial_ports, SerialTransport};
use niimbot_transport::PrinterSession;

for port in list_serial_ports()? {
    println!("port {port}");
}
let transport = SerialTransport::open("COM11")?; // 115200 8N1
let mut session = PrinterSession::new(transport);
session.connect().await?;
let status = session.status().await?;
session.transport_mut().disconnect();
```

`SerialTransport` opens the port at 115200 8N1 and starts a background reader
thread; reads are cancel-safe because the thread owns the OS read. `close()`
(the `Transport` trait) or `disconnect()` stops the thread and releases the
port. The probe example lists ports and optionally connects:

```powershell
cargo run -p niimbot-transport --features serial --example serial_status
cargo run -p niimbot-transport --features serial --example serial_status -- COM11
```

## Session API

| Method | Purpose |
|---|---|
| `connect()` | Connect handshake (`0x03`-prefixed `0xC1`), returns `ConnectResult` |
| `status()` | `0xA5` -> protocol version, max send size, packet interval |
| `request(cmd, data)` | Request with response correlation, timeout and retry |
| `send(cmd, data)` | One-way command (e.g. a bitmap row) |
| `print_status()` | Parsed `0xB3` progress |
| `heartbeat()` | `0xDC` keep-alive, accepts `0xDD/0xDE/0xDF/0xD9` |
| `print_job(rows, width, options)` | Full print sequence |
| `drain_events()` | Unsolicited frames (page index, errors, late replies) |

`print_job` (mono bitmap) sends SetLabelType -> SetDensity -> PrintStart ->
one-way PrintStatus -> SetPageSize -> `0x85` rows (no pacing by default; the
D11 Pro printed at 0 ms over SPP) -> PageEnd -> PrintStatus polled until
`status.page >= copies` with print and feed at 100 % -> PrintEnd -> Heartbeat ->
optional GetPrinterFree (`0xc3`) query. The page counter is required: right
after PageEnd the printer reports its idle state (`page 0, 100 %, 100 %`), and
ending the job on that answer aborts the page.

`print_gray_job` sends PrintStart -> PageStart -> SetPageSize -> `0x8d` rows
(blank runs collapsed to `0x84`) -> PageEnd -> PrintEnd polled until the printer
reports completion (`0xF4` payload `0x01`), checking `0xB3` error codes (10-byte
status form) between polls up to `SessionConfig::max_polls`.

Retries apply to idempotent requests (connect, status, heartbeat, PrintEnd
polls). PrintStart/PageStart/SetPageSize/PageEnd are sent once - a blind retry
could duplicate a page.

Tuning lives in `SessionConfig` (timeout, retries, poll interval, max polls).

## Tests

```powershell
cargo test -p niimbot-transport                # mock + scripted transports
cargo test -p niimbot-transport --features ble # plus BLE name heuristics
cargo check -p niimbot-transport --features ble
```

Covered: connect -> status -> full print job with rows reconstructed from the
mock, fragmented reads and printer-sized writes, retry after a dropped
response, retry exhaustion, unsolicited frame routing, connect rejection, row
width validation, print status parsing and `Box<dyn Transport>` usage.

## Still needs hardware

The BLE link itself: real GATT discovery, notification delivery and MTU
behavior on a specific printer. Everything above the byte pipe is exercised by
the mock. Bring-up checklist on a real device: verify the advertised name /
service UUID, confirm the characteristic properties, then run
connect -> status -> a small test print.
