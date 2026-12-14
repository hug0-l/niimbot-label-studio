# NIIMBOT BLE packet lab

Bring-up tool for validating the NIIMBOT printer protocol on real hardware
(primary test device: **D11 Pro**; other models best-effort).

Opcodes and payload layouts follow the
[NIIMBOT Community Wiki](https://printers.niim.blue/interfacing/proto/).
Frames are built/parsed with `../analysis/niimbot_frame.py`, reconstructed from
the v6.7.2 app.

## Install

```powershell
python -m pip install -r requirements.txt
```

## Use

```powershell
# 1. find the printer
python niimbot_lab.py scan

# 2. connect, read protocol version / max send size
python niimbot_lab.py status --address <BLE-ADDR>

# 3. device info (all PrinterInfo types: density/speed/model/serial/battery/...)
python niimbot_lab.py info --address <BLE-ADDR> --type all
python niimbot_lab.py info --address <BLE-ADDR> --type 0x08

# 4. RFID tags, usage counters, paper info
python niimbot_lab.py rfid --address <BLE-ADDR>            # 0x1a/0x1c -> 0x1b/0x1d
python niimbot_lab.py usage --address <BLE-ADDR>
python niimbot_lab.py paper-info --address <BLE-ADDR>      # protocol v4+

# 5. heartbeat (wire type 4 = Advanced2 on protocol >= 3, 1 = Advanced1, 3 = PrinterInfo)
python niimbot_lab.py heartbeat --address <BLE-ADDR>
python niimbot_lab.py heartbeat --address <BLE-ADDR> --type 1

# 6. printer actions
python niimbot_lab.py test-page --address <BLE-ADDR>
python niimbot_lab.py calibrate --address <BLE-ADDR>
python niimbot_lab.py free --address <BLE-ADDR>

# 7. settings (density, speed, label type, print mode, copies, half cut, ...)
python niimbot_lab.py settings --address <BLE-ADDR> --density 3 --speed 2
python niimbot_lab.py settings --address <BLE-ADDR> --print-mode heat-transfer
python niimbot_lab.py settings --address <BLE-ADDR> --copies 2 --half-cut get

# 8. print the built-in test label
python niimbot_lab.py print --address <BLE-ADDR>

# 9. print your own image (dry run first: no device needed)
python niimbot_lab.py print --image label.png --width 384 --dry-run
python niimbot_lab.py print --address <BLE-ADDR> --image label.png

# 10. print options: copies / density / speed / label type / print mode / gray
python niimbot_lab.py print --address <BLE-ADDR> --copies 2 --density 3 --speed 2
python niimbot_lab.py print --address <BLE-ADDR> --image label.png --gray --dry-run
python niimbot_lab.py print --address <BLE-ADDR> --image photo.png --gray

# 11. send a raw command and dump replies
python niimbot_lab.py raw --address <BLE-ADDR> --cmd 0xa5 --data 01
```

## Local command coverage

| Area | Commands |
|---|---|
| Print settings | SetDensity `0x21`, SetPrintSpeed `0x22`, SetLabelType `0x23`, PrintQuantity `0x15`, SetPrintMode `0x2c`, HalfCut `0x5c`, SetAutoShutdownTime `0x27` |
| Device info/actions | PrinterInfo `0x40` (types `0x01`-`0x0f`), PrinterUsage `0x19`, PrintTestPage `0x5a`, LabelPositioningCalibration `0x8e`, GetPaperInfo `0x59`, Pause `0xa6`, PrinterFree `0xc3` |
| RFID | RfidInfo `0x1a`, RfidInfo2 `0x1c` (uuid, barcode, serial, capacity, used, type) |
| Heartbeat | `0xdc` types 1/3/4; parses `0xdd` (10/13/19/20 bytes), `0xd9` (Advanced2), `0xde` (PrinterInfo); `0xdf` is returned raw (undocumented) |
| Print status | PrintStatus `0xa3` -> `0xb3` (page, print %, feed %, u32 error code when len 10), In_PrintError `0xdb` |
| Grayscale | `0x8d` sub-command `0x86` (run-length data rows) and `0x84` (blank rows) |
| Compression | `0x87` CompressCommand frame (16-bit length, u16 original size) |

## Grayscale printing

`--gray` converts the image to 16 levels (inverted ITU-R BT.601 luminance),
pads rows to a multiple of 8 with white, and sends `0x8d` rows with PrintStart
page color `3`. Rows are run-length encoded per the wiki: runs are only emitted
for stretches of 8+ identical dots, max 126 descriptors per row, and repeated
rows are merged with the repeat count. Blank rows use sub-command `0x84`.
`--gray` requires `--start-variant 7` or `9` (the variants with a page-color
byte).

## Compression (`0x87`)

The frame layer is implemented (`compress_command()` /
`parse_compress_command()`): `55 55 87 <len16> <original_len:u16> <payload>`.
LZO1X compression itself is **not implemented**: no pure-Python LZO1X
compressor is vendored, and no LZO module is installed in this environment.
`lzo1x_compress()` uses `python-lzo` if it is ever installed (that needs a C
toolchain, which this lab deliberately avoids); otherwise it raises
`NotImplementedError` with a TODO. The mock printer accepts `0x87` frames so
the framing can still be tested offline.

## Offline testing

`mock_printer.py` is a virtual printer that answers every command the lab
uses with realistic payloads. Its selftest feeds frames through it
byte-by-byte (exercising reassembly) and checks:

- bitmap print sequence, copies (`PrintQuantity`) and density;
- RFID parsing (paper tag present, ribbon tag absent);
- heartbeat `0xd9` / `0xdd` parsing;
- grayscale row round-trip (encode -> mock decode) plus the wiki RLE vectors;
- compression frame round-trip;
- paper info, usage, PrinterFree, print status and In_PrintError parsing.

```powershell
python mock_printer.py
```

## Batch generation / printing

`batch_print.py` turns an Excel column, a text list or inline values into
labels (QR / 1D barcode / Data Matrix) from a mm-based layout JSON, or prints a
folder of images. Dry run is the default; `--print` sends over BLE.

```powershell
python -m pip install -r requirements.txt openpyxl ppf-datamatrix
python batch_print.py --excel demo.xlsx --column A --layout layout.example.json --dry-run
python batch_print.py --values "DM-001" --layout layout.codes.json --dpi 203 --dry-run
python batch_print.py --images imgs --dry-run
python batch_print.py --excel demo.xlsx --column A --print --address <BLE-ADDR>
```

Image export spec for direct printing (mode `--images`):

| Item | Spec |
|---|---|
| Format | PNG (preferred), JPG/BMP accepted |
| Color | grayscale, white background, black content, no alpha |
| Resolution | same as printer: D11 Pro 300 dpi, D11/D110 203 dpi |
| Width | <= printhead dots: D11 Pro 142 px (12 mm), D11 384 px (48 mm) |
| Pixel scale | 1 px = 1 dot, no resampling |
| Barcode modules | >= 2 dots per module for reliable scanning |

## Model-specific variants

The protocol has per-model payload variants. Flags:

| Flag | Values | Notes |
|---|---|---|
| `--start-variant` | 1, 2, 7, 9 | PrintStart payload; 1 byte on old D11, 7/9 on newer models (default 7) |
| `--page-size-variant` | 2, 4, 6 | SetPageSize payload; 4 = rows + cols (default), 6 adds copies |
| `--width` | dots | Printhead width; D11-class 384, **D11 Pro 142** (12 mm @ 300 dpi) |
| `--count-mode` | zero, total, split | 3-byte black-pixel segment; `zero` is known to work (default) |
| `--dither` | flag | Floyd–Steinberg instead of a 128 threshold (1-bit mode) |
| `--gray` | flag | 16-level grayscale `0x8d` rows; needs PrintStart variant 7/9 |

If the printer ignores a print job, try `--start-variant 1` or `9`, and
`--page-size-variant 2`.

## What to validate on hardware

Everything else is verified offline against the mock printer; these items
need the real D11 Pro:

1. `scan` shows the printer and its BLE address.
2. `status` returns `connect: 01/02/03` and a `protocol_version`.
3. Which PrinterInfo types the firmware actually answers, and their values.
4. RFID presence/fields (tag generation is model- and firmware-dependent).
5. Heartbeat response type/length (the SDK has 17/20/26/27-byte constants for
   some models; only the documented 10/13/19/20-byte `0xdd` layouts are parsed).
6. `--gray` output quality, and whether the printer advertises 16-level
   grayscale (`GetPrinterCapabilities` field `0x20`).
7. Print settings actually sticking (density/speed/label type/print mode) and
   `--copies` producing the requested number of labels.
8. If rows are inverted or shifted, capture the official app's traffic
   (Android HCI snoop / btsnoop) and diff against these frames.

## Files

- `niimbot_lab.py` - CLI (scan/status/info/rfid/usage/paper-info/heartbeat/
  test-page/calibrate/free/settings/raw/print) plus the codecs and parsers
- `mock_printer.py` - virtual printer + offline selftest
- `batch_print.py` - batch label generation
- `requirements.txt` - bleak + pillow
