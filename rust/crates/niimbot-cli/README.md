# niimbot-cli

Practical command line for NIIMBOT label printers (D11 Pro class): render
label documents, print them to the virtual printer or over BLE, batch-print
from CSV/TSV/XLSX, scan for devices and query status.

The `niimbot` binary is a thin wrapper around this crate's library, so every
command is also available to tests and other Rust code.

## Build

```powershell
cargo build -p niimbot-cli                  # mock transport only (no hardware)
cargo build -p niimbot-cli --features ble   # + BLE transport (btleplug)
```

## Commands

```powershell
# Render a document to out\label.png (preview) and out\label.bin (packed rows).
niimbot render --template examples\label.json --out out\label
niimbot render -t examples\label.json -o out\label --dpi 203

# Render and print. Mock transport by default; --address uses BLE.
niimbot print --template examples\label.json
niimbot print -t examples\label.json --copies 2 --density 3 --speed 2
niimbot print -t examples\label.json --address AA:BB:CC:DD:EE:FF

# One label per data row (CSV, TSV or XLSX). --column picks the column used
# as {value}; without it every column becomes a placeholder.
niimbot batch --template examples\label.json --csv examples\values.csv
niimbot batch -t examples\label.json --csv examples\values.csv --column value

# Nearby printers (BLE) and printer status.
niimbot scan --timeout 5
niimbot status
niimbot status --json
niimbot status --address AA:BB:CC:DD:EE:FF

# Print a PNG directly: 1 pixel = 1 dot, thresholded at 128.
niimbot image --input label.png
```

`--mock` is accepted everywhere as the explicit form of the default target.
`--address` requires a build with the `ble` feature.

## Placeholders and batch values

The label document is the `niimbot-render` JSON schema: millimetre
coordinates, `values` and `{key}` placeholders in `text`/`data` fields.
For batch mode each data row is merged over the document's `values`:

```csv
value,name
NIIM-001,Widget
NIIM-002,Gadget
```

* without `--column`: `{value}` and `{name}` are both available;
* with `--column value` (header name, letter `A` or 1-based index `1`):
  the cell is assigned to `{value}`.

The first row of the file is the header. Empty rows and rows with an empty
selected cell are skipped.

## Print options

| Option | Effect |
|---|---|
| `--copies N` | PrintStart page count / SetPageSize copies |
| `--density N` | One-way SetDensity (`0x21`) before the job |
| `--speed N` | Switches PrintStart to the 9-byte payload carrying the speed |
| `--dpi N` | Overrides the document resolution (203 for D11-class, 300 for D11 Pro) |

The print job itself is the `niimbot-transport` sequence: PrintStart ->
PageStart -> SetPageSize -> rows (`0x85`, blank runs collapsed to `0x84`) ->
PageEnd -> PrintEnd polled until the printer reports completion.

## BLE notes

On Windows no pairing is needed; on macOS add
`NSBluetoothAlwaysUsageDescription`. `--address` matches the BLE address, the
platform peripheral id or the advertised printer name, so the value printed by
`niimbot scan` can be pasted directly. After the status query the transport is
tuned with the printer's own max send size and packet interval.

## Library

```rust
use niimbot_cli::{connect_and_status, print_rendered, render_template, JobOptions};
use niimbot_render::Document;
use niimbot_transport::{MockTransport, PrinterSession};

let doc = Document::from_json_str(json)?;
let rendered = render_template(&doc, Some(300))?;

let mut session = PrinterSession::new(MockTransport::default_printer());
connect_and_status(&mut session).await?;
print_rendered(&mut session, &rendered, &JobOptions { copies: 2, ..JobOptions::default() }).await?;
# Ok::<(), anyhow::Error>(())
```

## Tests

```powershell
cargo test -p niimbot-cli
cargo clippy -p niimbot-cli --all-targets -- -D warnings
cargo clippy -p niimbot-cli --features ble --all-targets -- -D warnings
```

The integration tests (`tests/cli.rs`) run a full mock print job through the
library functions (connect, status, density, rows, PrintEnd), a batch over a
small CSV, column selection, render-to-files, PNG-to-rows conversion and the
clap dispatch path.
