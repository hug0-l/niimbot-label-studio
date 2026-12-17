# Native NIIMBOT D11 Pro Windows driver

Component sources for the native Windows print queue:

- `niimbot-unidrv/` — Unidrv v3 minidriver package (GPD, INF, signed CAT)
- `NiimbotPortMonitor.cpp` / `.def` — spooler port monitor (`NIIMBOT_NATIVE`)
- `install.ps1` — build, self-sign, install driver/monitor/queue
- `uninstall.ps1` — remove driver/monitor/queue

See `../docs/native-printing.md` for architecture, diagnostics and status.

Quick install (from an elevated PowerShell):

```powershell
.\install.ps1
```

The queue is created as **NIIMBOT D11 Pro** (driver `NIIMBOT D11 Pro Label
Printer`, port `NIIMBOT_NATIVE`) with the fixed `NIIMBOT 12 x 40 mm` label
paper.
