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

# R5 RFID lock (D11 Pro 4.28): set the USB-CDC console flag [0x207ec+0xb] = 1.
# The console is the USB-CDC port (COM5, VID:PID 3513:0001); the SPP target
# (--port COM4) is only read for the model prefix + serial + hardware version.
niimbot unlock --port COM4 --console-port COM5
niimbot unlock --name D11_Pro-IB27010469 --console-port COM5
niimbot unlock --name D11_Pro-IB27010469 --dry-run    # print the line only

# Send the unlock line automatically before every print job:
niimbot print -t examples\label.json --port COM4 --console-port COM5

# Offline R5 firmware patch (dry run: writes + verifies the patched image):
niimbot firmware patch --preset unlock
niimbot firmware patch --preset unlock --bump-version
niimbot firmware patch --list
niimbot firmware patch --preset unlock --flash --port COM4 --force   # asks: type 'flash'
niimbot firmware patch --preset unlock --flash --mock --yes          # non-interactive

# NTAG213 roll-tag payload tool (TEA-ECB + CRC32, 120 bytes = 240 hex):
niimbot rfid-tag show <240-hex>
niimbot rfid-tag reset <240-hex> --used 0 --new-uuid
niimbot rfid-tag make --used 0 --limit 186 --type 1 --serial PC0IB17312001558 --barcode 08152233 --uuid "88 1d 25 9b a3 1e 10 80"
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

## R5 RFID unlock (USB-CDC console `#20001`, D11 Pro 4.28)

The firmware sets error bit 19 (`0x14 WriteRfidFail`) when the roll tag is
missing/unreadable or `used > limit`, and `PrintStart`/`SetPageSize`/
`PrintQuantity` then answer `0xDB 14` instead of ACK. The only non-flash
bypass is the debug console flag `[0x207ec+0xb] = 1`, set by
`#20001 V04.01,D11_Pro-<serial>*` on the **USB-CDC debug console** (COM5 on
the owner's unit; 115200 8N1, DTR/RTS, CRLF). Details:
`analysis/d11pro_rfid_r5.md` §2.6–§2.7.

* `niimbot unlock --port COM4 --console-port COM5` reads the model id
  (`PrinterInfo 0x08` -> `D11_Pro-`), serial (`0x0b`) and hardware version
  (`0x0c` = `04 01`) over SPP, builds `#20001 V04.01,D11_Pro-IB27010469*`,
  sends it and expects `#20001:1*38#`.
* `--name` skips the SPP read (`--hw-version 04.01` overrides the `V04.xx`
  prefix). A name without the `D11_Pro-` prefix is accepted by the flag logic
  but renames the printer — the CLI warns about it.
* The flag is cleared at `PrintEnd` and on power-off: `print`/`image`/`batch`
  accept `--console-port COM5` and send the line again before every job.
* The console works while the printer is on; it is not reachable over
  Bluetooth/SPP.

## Firmware patch (`niimbot firmware patch`)

Rust port of `analysis/tools/fw_patch.py` (same patch table, presets, CRC32
recompute and verification):

* `--preset unlock` (default: 3 bit-19 suppressions + `no_tag_writeback`),
  `unlock_all`, `limit_only`, `nowrite`, `errorword`; `--patch <name>`
  (repeatable) and `--only`; `--bump-version` (4.28 -> 4.29).
* Input defaults to `local/firmware/D11_Pro_4.28.bin` (also
  `../local/firmware/...`); output defaults to
  `<input>_rfid_<preset>[_vNNN].bin`.
* Dry run by default: writes the patched image, recomputes payload + header
  CRC32, verifies the diff is limited to the patch sites + CRC fields, and
  validates the result as a `0x18` container. Nothing is sent to a printer.
* `--flash [--port COM4 | --mock] [--force]` writes it through the existing
  `0xF5`/`0x90..0x9E` upload and asks for confirmation (`flash` at the
  prompt); `--yes` skips the prompt.

## RFID tag payload tool (`niimbot rfid-tag`)

Rust port of `analysis/tools/rfid_tag_tool.py` (NTAG213 pages 5..34, 120
bytes, TEA-ECB with the key at RAM `0x207A8`, two CRC32s):

* `show <240-hex>` — decrypt and print `used`/`limit`/type/density, UUID,
  serial, barcode, paper, CRC status, raw plaintext.
* `decrypt <240-hex>` / `encrypt <240-hex>` — plaintext <-> ciphertext.
* `reset <240-hex> [--used N] [--new-uuid]` — decrypt, set `used`, flip the
  UUID marker byte `0x0f` (so the printer's history-record lookup misses and a
  fresh `used = 0` record is created), re-CRC, re-encrypt and print the new
  120 bytes.
* `make` (alias `clone`) — build a fresh payload from `--used`, `--limit`,
  `--type`, `--serial`, `--barcode`, `--uuid` (plus `--paper-name`,
  `--density`, `--width`, `--height`, `--print-limit`, `--gap`).
* `--out <file>` writes the 120 raw bytes for an NFC writer.

`niimbot rfid` now prints `used <n> / limit <m>  (remaining <r>)` and warns
when the tag is at or over the limit (`0xDB 14 WriteRfidFail`).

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
