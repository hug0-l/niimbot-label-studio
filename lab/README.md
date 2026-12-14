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

# 3. query model id (0x08) or serial (0x0b)
python niimbot_lab.py info --address <BLE-ADDR> --type 0x08

# 4. print the built-in test label
python niimbot_lab.py print --address <BLE-ADDR>

# 5. print your own image (dry run first: no device needed)
python niimbot_lab.py print --image label.png --width 384 --dry-run
python niimbot_lab.py print --address <BLE-ADDR> --image label.png

# 6. send a raw command and dump replies
python niimbot_lab.py raw --address <BLE-ADDR> --cmd 0xa5 --data 01
```

## Model-specific variants

The protocol has per-model payload variants. Flags:

| Flag | Values | Notes |
|---|---|---|
| `--start-variant` | 1, 2, 7, 9 | PrintStart payload; 1 byte on old D11, 7/9 on newer models (default 7) |
| `--page-size-variant` | 2, 4, 6 | SetPageSize payload; 4 = rows + cols (default) |
| `--width` | dots | Printhead width; D11-class 384, **D11 Pro 142** (12 mm @ 300 dpi) |
| `--count-mode` | zero, total, split | 3-byte black-pixel segment; `zero` is known to work (default) |
| `--dither` | flag | Floyd–Steinberg instead of a 128 threshold |

If the printer ignores a print job, try `--start-variant 1` or `9`, and
`--page-size-variant 2`.

## What to validate on hardware

1. `scan` shows the printer and its BLE address.
2. `status` returns `connect: 01/02/03` and a `protocol_version`.
3. `print --dry-run` frames look sane, then a real print of the test label.
4. If rows are inverted or shifted, capture the official app's traffic
   (Android HCI snoop / btsnoop) and diff against these frames.

## Files

- `niimbot_lab.py` - CLI (scan/status/info/raw/print)
- `requirements.txt` - bleak + pillow
