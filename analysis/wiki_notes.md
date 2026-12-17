# NIIMBOT community wiki - what is useful for this project

Source: https://printers.niim.blue (repo https://github.com/MultiMote/niimbot-wiki),
**CC-BY-SA-4.0**. This file only summarises facts and links; no wiki text is copied.

## Fully usable

| Wiki page | Content | How we use it |
|---|---|---|
| [Printers protocol](https://printers.niim.blue/interfacing/proto/) | Packet structure, command list, payload layouts, error codes | `analysis/protocol.md`, `niimbot_frame.py`, Rust codec, lab |
| [Print tasks](https://printers.niim.blue/interfacing/print-tasks/) | Per-model print sequences (D11_V1, D110, B1, D110M_V4, ...) | Hardware validation list; our `print_job` is closest to B1/D110M_V4 |
| [Label types](https://printers.niim.blue/other/label-types/) | Types 1-11 (gap, black, continuous, transparent, PVC, tube) | Paper presets / model data |
| [NIIMBOT cloud api](https://printers.niim.blue/other/niimbot-cloud/) | Public endpoints incl. `getCloudTemplateByOneCode` | Official label-size lookup (implemented, no token) |
| [USB serial debug commands](https://printers.niim.blue/interfacing/serial-commands/) | `#10001` (model+serial), `#10003` (firmware), `test motor/beep/sensor/rfid` | Planned lab serial console for hardware bring-up |
| [Connecting](https://printers.niim.blue/interfacing/connecting/) | BLE setup | Matches our BLE transport |
| [Models / MCU / hardware pages](https://printers.niim.blue/hardware/models/) | Characteristics per model | `analysis/models.md` |
| [Region lock](https://printers.niim.blue/other/region-lock/) | Lock is a cloud check of the serial; third-party apps are unaffected | No action needed for our client |

## Useful with caveats

| Wiki page | Content | Caveat |
|---|---|---|
| [Firmware file](https://printers.niim.blue/firmware/) and [Flashing firmware](https://printers.niim.blue/firmware/flashing-firmware/) | Firmware format, local flashing, CRC32; jcPrinterSdk websocket on `ws://localhost:37989`; downgrade protection | **Can brick the printer.** Only same-major firmware, verify CRC and version. Flash sequence now implemented in protocol/session/mock + CLI/desktop/MCP (`analysis/firmware_d11pro.md`); real flash not yet attempted. |
| [Label RFID tags](https://printers.niim.blue/other/rfig-tags/) | NTAG213, TEA-ECB encrypted region, schema with width/height at `0x5A/0x5B`, paper name, gap, print limit | The encrypted block needs the 4-byte key and a direct NFC reader; the printer does not expose it over `0x1a`. This is why our label-size catalog stays local. The wiki also documents bypassing the print counter; we do **not** implement that (consumable lock circumvention). |

## Not usable / out of scope

- Cloud template *library browsing* is now covered by `analysis/lab/cloud_templates.py`
  (read-only, personal use; downloaded templates stay in the git-ignored
  `app/templates/`). The public endpoints need no account.
- `getRfid` (remaining prints) - the response is encrypted and tied to the cloud;
  without the key it cannot be decrypted.
- Region-lock whitelisting - requires the seller, not software.
- Firmware *download* - no public firmware file endpoint is evidenced; local
  files can still be flashed (see the warning above).

## Safety notes

- Firmware flashing is the only operation that can permanently brick a device.
- RFID counter bypass is a DRM/consumable-lock circumvention; this project does
  not implement it.
