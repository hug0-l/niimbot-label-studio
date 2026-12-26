# NIIMBOT protocol (Rust)

Rust port of the NIIMBOT printer protocol code used for interoperability
research: frame codec, streaming reassembler, payload builders and a virtual
printer. It mirrors the Python reference implementations in
`analysis/niimbot_frame.py`, `analysis/lab/niimbot_lab.py` and `analysis/lab/mock_printer.py`.

No BLE transport is included - this workspace is pure protocol logic.

## Workspace

```
rust/
├── Cargo.toml                     # workspace
└── crates/
    ├── niimbot-protocol/          # codec, reassembler, opcodes, payloads
    │   ├── src/frame.rs           # 55 55 | cmd | len | data | bcc | AA AA,
    │   │                          #   16-bit length, CRC32 firmware frame
    │   ├── src/reassembler.rs     # streaming parse from a growing buffer
    │   ├── src/opcodes.rs         # command constants
    │   ├── src/payload.rs         # PrintStart / SetPageSize / row builders
    │   └── tests/codec_vectors.rs # the 6 Python self-test vectors + streaming
    └── niimbot-mock/              # virtual printer state machine
        ├── src/lib.rs
        └── tests/roundtrip.rs     # 64x16 bitmap round-trip through the mock
```

## Build and test

Requires a stable Rust toolchain (`cargo --version`).

```powershell
cd rust
cargo build
cargo test
```

Individual crates/tests:

```powershell
cargo test -p niimbot-protocol          # codec + payload tests
cargo test -p niimbot-mock             # state machine + round-trip tests
cargo test -p niimbot-protocol --test codec_vectors
```

The workspace has no external dependencies, so it builds offline once the
toolchain is installed.

## Protocol summary

Main frame:

```
+------+------+------+------+-----------+------+------+------+
| 0x55 | 0x55 | cmd  | len  | data[len] | bcc  | 0xAA | 0xAA |
+------+------+------+------+-----------+------+------+------+
bcc = cmd ^ len ^ data[0] ^ ... ^ data[len-1]
```

Variants:

* **16-bit length** - `cmd | len:u16 BE | data | bcc` (e.g. `0x8D` gray rows).
* **CRC32 firmware frame** - `cmd | chunk:u16 | len | data | crc32:u32 | AA AA`
  (CRC-32/IEEE, same value as Python `binascii.crc32`).
* **Connect prefix** - the `0xC1` request is sent as
  `03 55 55 C1 01 01 C1 AA AA`.

## Compatibility notes

* `parse_one` follows the Python parser exactly, including preferring the
  8-bit length interpretation when both interpretations validate.
* `Reassembler` improves on the Python transport: it distinguishes "need more
  bytes" (frame split across BLE notifications) from a real checksum error.
  Because the wire format does not mark the length encoding, a corrupted
  8-bit frame whose bytes suggest a large 16-bit frame is buffered rather than
  rejected immediately; use `parse_one` for a strict one-shot verdict.
* `MockPrinter` answers Connect (`0xC1` -> `0xC2`), Status (`0xA5` -> `0xB5`),
  PrintStart, PageStart, SetPageSize, rows (`0x85`/`0x84`), PageEnd, PrintEnd,
  PrintStatus, PrinterInfo, Heartbeat and firmware upload frames, as the
  Python mock does. The virtual printer can carry an identity
  (`with_identity(model, major, minor)`) so the firmware guard can be tested.
* `niimbot firmware --file <image.bin>` validates and prints a transfer plan
  (dry-run); add `--flash --port COM11` (or `--address` / `--mock`) to write it.
  `--force` bypasses the model/version guard.
* `niimbot firmware patch [--preset unlock]` is the Rust port of
  `analysis/tools/fw_patch.py`: builds + verifies the patched D11 Pro 4.28
  image (payload/header CRC32 recomputed, diff limited to the patch sites);
  dry-run by default, `--flash` asks for confirmation (`--yes` skips).
* `niimbot unlock --port COM4 --console-port COM5` sends the USB-CDC console
  `#20001 V04.01,D11_Pro-<serial>*` line (sets the `[0x207ec+0xb]` RFID
  bypass flag, cleared at PrintEnd); `print`/`image`/`batch` take
  `--console-port` to send it before every job.
* `niimbot rfid-tag{show,decrypt,encrypt,reset,make}` is the Rust port of
  `analysis/tools/rfid_tag_tool.py` (NTAG213 payload, TEA-ECB + CRC32).

## Test coverage

* Six codec vectors from `niimbot_frame.py::selftest()`: XOR BCC request and
  response, `0x03` connect prefix, 16-bit gray row, build/parse round-trip,
  CRC32 firmware frame.
* Streaming reassembly: byte-by-byte, multiple frames per chunk, split 16-bit
  frame, checksum error recovery, garbage handling.
* Payload builders: all PrintStart (1/2/7/9) and SetPageSize (2/4/6) variants,
  count segments, row/empty-row layouts.
* Mock printer: 64x16 bitmap encoded as `0x85` rows, fed byte by byte, then
  reconstructed from the printer's row store; `0x84` empty-row expansion;
  status/print-status/heartbeat/printer-info responses.
