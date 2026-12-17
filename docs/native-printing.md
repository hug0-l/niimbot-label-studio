# Native printing on Windows (v3 Unidrv minidriver + port monitor)

Goal: make the NIIMBOT D11 Pro appear as a normal Windows printer so any
application can print to it **without** a background IPP bridge or helper
daemon, while the desktop app/CLI can still use its direct SPP path.

## Architecture

All printing runs inside the Windows Print Spooler:

1. **NIIMBOT D11 Pro Label Printer** is a package-aware version 3 Unidrv
   minidriver (`windows-driver/niimbot-unidrv/NiimbotLabel.inf` and
   `NiimbotLabel.gpd`).
   - 300 dpi, monochrome 1 bpp, page 144 x 472 dots (`NIIMBOT 12 x 40 mm`).
   - Instead of PCL/ESC commands the GPD emits a small raw raster protocol:
     `NIIRASTER`, then `NIIROW<len>:<row bytes>` per scanline, then `NIIEND`.
2. The custom **NIIMBOT_NATIVE** port monitor
   (`windows-driver/NiimbotPortMonitor.cpp`) is loaded by the spooler.
   - `WritePort` collects the job data; `EndDocPort` parses the raster pages.
   - It opens the paired Bluetooth SPP COM port and speaks the verified D11
     Pro print sequence directly (Connect, Status, SetLabelType, SetDensity,
     PrintStart, SetPageSize, `0x85` bitmap rows, PageEnd, PrintStatus poll,
     PrintEnd). No separate `niimbot-ippd` process is involved.
   - The COM port is auto-detected from the paired Bluetooth SPP device
     (`BTHENUM\{00001101-...}`) matching the D11 Pro classic address
     `00AF5C690401`; it can be overridden with the registry value
     `HKLM\SOFTWARE\NIIMBOT\NativeDriver\Port` (e.g. `COM4`).
3. The Windows queue **NIIMBOT D11 Pro** uses driver
   `NIIMBOT D11 Pro Label Printer` on port `NIIMBOT_NATIVE`.

Only one process can hold the Bluetooth SPP COM port at a time. Do not print
from the desktop app/CLI at the same instant as a Windows spooler job.

## Files

- `windows-driver/niimbot-unidrv/NiimbotLabel.inf` — driver package INF
  (package-aware, depends on inbox Unidrv core
  `{D20EA372-DD35-4950-9ED8-A6335AFE79F0}`).
- `windows-driver/niimbot-unidrv/NiimbotLabel.gpd` — Unidrv GPD (paper,
  resolution, color mode, raster markers).
- `windows-driver/niimbot-unidrv/niimbotlabel.cat` — generated/signed catalog.
- `windows-driver/NiimbotPortMonitor.cpp` / `.def` — spooler port monitor.
- `windows-driver/install.ps1` — builds the monitor, signs the catalog with a
  local test certificate, installs the driver/monitor and creates the queue.
- `windows-driver/uninstall.ps1` — removes them.

## Install / rebuild

From an **elevated** PowerShell:

```powershell
cd C:\Users\hug0-l\Projects\niimbot-re\windows-driver
.\install.ps1
```

The script uses `C:\BuildTools\VC\Auxiliary\Build\vcvars64.bat` by default
(override with `-BuildTools <path>`).

Notes:

- The driver package is self-signed with a local test certificate
  (`CN=NIIMBOT Community Test Driver`). The install script trusts it in
  LocalMachine `Root` and `TrustedPublisher`; `niimbotlabel.cat` must be
  re-signed every time the GPD/INF changes.
- The spooler needs the port name temporarily in the legacy
  `Windows NT\CurrentVersion\Ports` list while `Add-Printer` validates it,
  otherwise the Local Monitor claims the port. The script removes that value
  again and restarts the spooler so only `Niimbot Port` owns `NIIMBOT_NATIVE`.
- `install.ps1` must run as Administrator. No UAC windows are needed when the
  caller is already elevated.

Uninstall:

```powershell
.\uninstall.ps1
```

## Diagnostics / configuration

Registry key: `HKLM\SOFTWARE\NIIMBOT\NativeDriver`

- `Port` (REG_SZ, optional): override COM port, e.g. `COM4`. If absent the
  monitor auto-detects the D11 Pro Bluetooth SPP port.
- `DryRun` (DWORD, optional): `1` parses the spool stream and logs the page
  count / row count without opening the printer. Useful to verify the
  Windows GDI -> raster path without consuming a label.
- `DumpSpool` (DWORD, optional): `1` writes the raw spool stream to
  `C:\ProgramData\NIIMBOT\last-job.bin`.

Log: `C:\ProgramData\NIIMBOT\spooler.log`

Typical dry-run line:

```text
2026-12-17 17:50:20 job 2 parsed 1 page(s), 472 rows (dry run)
```

Each page is 472 rows of 18 bytes (144 dots, MSB first, 1 = black), matching
the D11 Pro head and 40 mm feed at 300 dpi.

## Verified status

- **2026-12-17 — GDI -> Unidrv -> port monitor pipeline:** verified with
  `DryRun=1`. A 12 x 40 mm GDI `PrintDocument` job on the
  `NIIMBOT D11 Pro` queue produced 472 rows x 18 bytes; the parsed spool dump
  was 13,231 bytes and rendered `NII` in the expected top-left area. No label
  consumed.
- **2026-12-17 — hardware print from the native queue:** verified on the real
  D11 Pro over Bluetooth SPP (auto-detected `COM4`). A single-page GDI
  `PrintDocument` job (job 3, pattern/text) completed (`page 1 sent (472 rows x
  144 dots)` / `job 3 completed`), followed by a two-page job (job 4, two
  distinct pages with page numbers and bar patterns) which printed both pages
  in sequence (`job 4 completed`). Three labels were consumed in total.
- The previous IPP bridge (`niimbot-ippd`) architecture is superseded and is
  not used by this queue.

## Known limitations

- Driver/paper model is fixed to the D11 Pro 12 x 40 mm label, 1 bpp, one
  label per page; multi-page jobs print one label per page.
- Only one Bluetooth SPP job at a time; the spooler thread waits while a
  label prints.
- Non-elevated installs and per-user installs are not supported.
- Test-signed catalog requires the local test certificate trust added by
  `install.ps1`; for distribution a real trusted code-signing certificate
  should replace it.
