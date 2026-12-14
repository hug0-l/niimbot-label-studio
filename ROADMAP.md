# Roadmap / work queue

Updated: 2026-12-14

## Done

- Protocol, label pipeline, app architecture, Wi-Fi and model analysis (`analysis/`)
- Python packet lab, mock printer, batch label generator (`lab/`)
- Rust workspace: protocol, mock, render, transport (`rust/`)
- Desktop label editor MVP: mm canvas, element palette, properties, values, JSON I/O, PNG export (`app/`)

## In progress (subagents)

- App: Layers panel with drag reordering + Templates gallery
- Lab: local command expansion (copies, RFID, heartbeat, grayscale, error codes, calibration, usage)
- Rust: `niimbot-cli` (render/print/batch/scan/status/image, mock + BLE)
- Analysis: deep local-feature inventory with cloud features excluded (`analysis/local_features.md`)

## Queued

### 1. GUI local features
- Date, serial, table, graph, material and bind-value elements.
- Batch printing inside the app (Excel/CSV -> labels).
- Local font manager (bundled + user fonts).
- Print settings: copies, density, speed, print mode, half cut, test page.
- Device settings: calibration, paper info, auto-shutdown, key functions, usage.

### 2. UI/UX audit
- Visual hierarchy, spacing, alignment, component states (hover/focus/disabled/
  loading/empty), feedback (toasts, errors, connection status), accessibility
  (contrast, keyboard, focus ring, target size), i18n overflow with zh-TW, dark
  theme contrast, icon consistency, editor flow (insert -> edit -> save -> print).

## Explicitly out of scope: NIIMBOT cloud

Account/login, cloud templates/goods/shop, VIP, cloud OCR, OSS assets, MQTT
sessions, cloud fonts, cloud firmware download, push/ads.

## Later (needs hardware)

- Validate BLE discovery/GATT on the D11 Pro (142 dots, 300 dpi).
- Confirm PrintStart / SetPageSize variants and row timing with a real print.
