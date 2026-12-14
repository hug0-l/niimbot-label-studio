# Roadmap / work queue

Updated: 2026-12-14

## Done

- Protocol, label pipeline, app architecture, Wi-Fi and model analysis (`analysis/`)
- Python packet lab, mock printer, batch label generator (`lab/`)
- Rust workspace: protocol, mock, render, transport (`rust/`)
- Desktop label editor MVP: mm canvas, element palette, properties, values, JSON I/O, PNG export (`app/`)

## In progress (subagents)

- Tauri backend: BLE `scan_printers` / `connect_printer` / `disconnect_printer` / `printer_status`
- Frontend: i18n (en + zh-TW) and font settings UI

## Queued

### 1. Layers panel with drag reordering
- List shows topmost element first (reverse of `elements[]`).
- Drag-and-drop reorder (HTML5 DnD, no new deps), selection kept in sync.
- Per-row: type icon, name, visibility, lock, delete.
- `hidden` / `locked` / `name` are editor-only state, never serialized (the Rust
  renderer uses `deny_unknown_fields`).

### 2. Templates gallery
- Load the NIIMBOT app's bundled templates locally: copy the extracted JSON
  (商品模板, 医药价签模板, c1_default_template_file, state_grid_electric_power,
  data.json, ...) into a gitignored local folder, e.g. `app/templates/`.
- Tauri command `list_templates(dir)` returning name/path/size; gallery modal with
  preview thumbnails; click to load into the editor.
- Import arbitrary template JSON via the existing Open JSON action.
- Proprietary templates stay local and are never committed; only our own
  `app/examples/sample.label.json` ships in the repo.

### 3. UI/UX audit
- Visual hierarchy, spacing, alignment, component states (hover/focus/disabled/
  loading/empty), feedback (toasts, errors, connection status), accessibility
  (contrast, keyboard, focus ring, target size), i18n overflow with zh-TW, dark
  theme contrast, icon consistency, editor flow (insert -> edit -> save -> print).

## Later (needs hardware)

- Validate BLE discovery/GATT on the D11 Pro (142 dots, 300 dpi).
- Confirm PrintStart / SetPageSize variants and row timing with a real print.
