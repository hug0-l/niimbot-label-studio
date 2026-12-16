# Printer connection, device names and print queue

This document describes the connection UX added for the desktop app: discovery,
friendly names, link health and the print queue.

## Discovery

- **Serial**: on startup the app calls `list_serial_devices` (Rust
  `app/src-tauri/src/lib.rs`). It returns every port from `serialport` with its
  OS description (Windows PnP / USB product, macOS IOKit, Linux sysfs) and the
  result of a short NIIMBOT handshake probe:
  `Connect` → `PrinterInfo 0x08` (hardware model code) → `PrinterInfo 0x0b`
  (serial number). Probes run concurrently with a 1.8 s budget per port
  (500 ms per request, no retries). The port that is already connected is not
  reopened; its cached model/serial is reused.
- **BLE**: scan results are merged with remembered devices
  (`niimbot.bleDevices` in `localStorage`, newest first, up to 12). Remembered
  devices are listed before the first scan and their names are reused when a
  fresh advertisement has none.
- **Last link**: a successful connect stores `{link:'serial',port}` or
  `{link:'ble',address}` in `niimbot.lastLink`. The panel opens on that link
  kind and preselects that port.
- **Hardware code → model name**: `app/src/deviceCatalog.ts` now carries
  `hardwareCodes` from the public catalog (`codes` field; e.g. 531 = D11 Pro).
  `analysis/lab/build_device_catalog.py` regenerates it.

## Friendly names

Implemented in `app/src/lib/deviceName.ts` (pure functions, unit tested):

| Device | Name |
|---|---|
| Serial, handshake answered with a known model | `NIIMBOT D11 Pro (COM11)` |
| Serial, handshake answered with an unknown model | `NIIMBOT printer (COM11)` |
| Serial, OS description present | `<description> (COM11)` (trailing port suffix stripped) |
| Serial, neither | `unknown device (COM10)` (localized) |
| BLE with name | `name (address)` |
| BLE without a name | `Unnamed device (address)` (localized) |

The printer panel, the toolbar chip, the footer and the Device dialog all show
the resolved connected name with the technical id in brackets.

Note: Windows Bluetooth SPP ports are enumerated by `serialport` from the
registry without an OS friendly name, so when the printer is off they show
`unknown device (COM11)`; when it is on, the handshake names them. USB serial
ports carry their PnP friendly name.

## Link state and recovery

State machine in `app/src/hooks/usePrinter.ts`:
`disconnected → connecting → connected → reconnecting → connected …`

- While connected, a `printer_heartbeat` (`0xDC [01]`) request runs every 5 s.
  The printer answers with `0xDD`/`0xDE`/`0xDF`/`0xD9`.
- When the heartbeat fails, the link is marked `reconnecting`, the connection
  snapshot is cleared (so printing and device actions are gated) and
  auto-reconnect starts with exponential backoff: 1 s, 2 s, 4 s, 8 s, 16 s,
  30 s, 30 s…
- Reconnect reuses the remembered link (`connect_serial` or `connect_printer`).
  A manual connect or Disconnect cancels the loop.
- The panel, toolbar chip and footer show the state (`Reconnecting (attempt
  N)…`).

## Automatic roll setup and adaptive designs

- On connect (and when pressing **Read RFID & apply**) the paper RFID tag is
  read. The key (barcode, UUID fallback) is looked up in the local catalog
  first; when missing, one official lookup is made and the result is cached in
  `consumables.json` for offline reuse.
- Catalog / official sizes describe the outer paper (e.g. a 14 × 40 mm roll
  reports `40 × 14`). `rollCanvasSize` turns that into the physical canvas:
  length on x, printable width on y clipped to the model's printable width
  (`40 × 14` on the D11 Pro becomes `40 × 12`).
- The size is applied automatically, and the current design is adapted with
  `adaptDocumentToSize`: boxes scale by the width/height ratios, text and
  corner radii scale by the smaller ratio (so changing only the label length
  stretches the layout without changing glyph size), QR/Data Matrix boxes stay
  square and centred, and every box is clamped inside the new paper.
- Printer settings are sent automatically after applying the size: the model's
  default density, speed 2, the label-type code of the detected paper form,
  thermal mode and one copy (`defaultPrinterSettings`). The official lookup's
  `paperType` (1 gap, 2 black mark, 3 continuous, 5 transparent) selects and
  saves the paper form when present.
- Paper preset chips use the same size-apply path, so switching preset scales
  the current design instead of leaving elements overflowing.
- Loading a template while the document is on a roll canvas adapts the
  template to the current paper size; on a default/unsized document the
  template keeps its native size.

## Print queue

- The Print tab shows a real raster preview rendered by the Rust backend
  (`render_label_preview` returns a PNG data URL at document resolution);
  technical counters collapse into one `Raster … dots · … dot rows · … dpi`
  caption and the rotation override sits under an advanced disclosure.

## Print queue

Implemented in `app/src/hooks/usePrintQueue.ts` with pure helpers in
`app/src/lib/printQueue.ts` (unit tested) and UI in
`app/src/components/PrintQueuePanel.tsx` (Print tab).

- Jobs: `queued → printing → done | failed`; queued jobs can be `cancelled`.
- The toolbar **Print** button and the **Print label** button on the Print tab
  enqueue the current label (values resolved); both are disabled until a
  printer is connected. Mail-merge batch print enqueues a batch job instead of
  calling `print_batch` directly; a single label job carries one serialized
  document. Before sending, the rotation is fitted to the model's print head if
  an older draft has a non-fitting print rotation.
- The runner prints one job at a time and only while the link state is
  `connected`. If the printer sleeps or reboots, the queue waits; the heartbeat
  + auto-reconnect restores the link and the next queued job starts.
- Failure marks the job `failed` with the backend error; Retry re-queues it.
  Cancel is offered only before printing starts (the backend print command is
  not interruptible mid-job).
- The queue is persisted in `niimbot.printQueue` (up to 30 jobs; payloads of
  done/cancelled jobs are stripped). A job that was printing when the app
  closed is restored as `failed` + interrupted, never auto-retried, so a label
  cannot print twice without the user asking.
