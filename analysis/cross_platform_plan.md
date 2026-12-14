# NIIMBOT Cross-Platform Client (macOS + Windows) — Implementation Plan

Status: research complete, plan ready for review
Date: 2026-12-14
Context: authorized interoperability research on the researcher's own hardware.
Evidence base: local APK/Dart strings in `nb\`, NIIMBOT Community Wiki, and the
open-source client ecosystem listed in §1.

---

## 0. Executive summary

Build a Rust workspace with a pure, testable protocol crate, pluggable
transports, and a Tauri v2 desktop shell:

```
Editor UI (React + Konva canvas)
        │
Print job model (layers → rows)
        │
Protocol crate (framing, commands, state machine, retries)
        │
Transport trait ── BLE (btleplug: CoreBluetooth / WinRT)
                ├─ USB serial (fallback)
                └─ Wi-Fi WebSocket (M5, protocol still unknown)
```

Why Rust + Tauri: one BLE API covers both target OSes, the protocol core is
unit-testable without hardware, the UI is a normal web canvas, and the result
ships as a small signed `.dmg`/`.msi`. A Python "packet lab" (bleak + Pillow)
stays in the repo for bring-up and capture analysis; it is not the product.

The single largest unknown is the Wi-Fi transport (§11, risk R1). BLE is fully
documented by the community and is the M1–M4 path.

---

## 1. Existing open-source ecosystem (researched)

| Project | URL | Language | Coverage | What we take from it |
|---|---|---|---|---|
| NiimBlueLib | https://github.com/MultiMote/niimbluelib | TypeScript | Most accurate OSS implementation of the NIIMBOT protocol; BLE + serial; many models; used by NiimBlue | Behavioral reference for packet sequences and model quirks. Docs: https://libdocs.niim.blue/ |
| NiimBlue | https://github.com/MultiMote/niimblue | TypeScript (web) | Full web client: BLE + USB, rich label editor, print preview, dithering/post-processing, templating, batch, save/load. Windows build is Tauri + WebView2; Android is Capacitor | UX reference for the editor, preview, and print dialog |
| niimprint | https://github.com/AndBondStyle/niimprint | Python | Printer client over **Bluetooth Classic RFCOMM** + USB serial; PIL image → 0x85 rows; info/RFID/heartbeat/print-status commands | Minimal command sequence for a first print; transport fallback ideas |
| NiimPrintX | https://github.com/labbots/NiimPrintX | Python | BLE (bleak) + packet protocol module; CLI and GUI | Packet codec design, model handling |
| hass-niimbot | https://github.com/eigger/hass-niimbot | Python | Home Assistant integration; `docs/protocol.md` documents framing and checksum | Cross-check of framing details |
| Niimbot.Net | https://www.reddit.com/r/dotnet/comments/1u7ehr6/ | C# (.NET) | GPL library: protocol + USB/BLE transport | Confirms the protocol is portable across stacks; do not copy GPL code |
| NIIMBOT Community Wiki | https://printers.niim.blue / https://github.com/MultiMote/niimbot-wiki | Docs | Protocol, connection setup, models, MCU, firmware, RFID, region lock | Primary protocol specification (§3) |

Licensing note: protocol facts are not copyrightable, but code is. Check each
project's license before copying anything; prefer the wiki's protocol
documentation as the clean source. Niimbot.Net is GPL-licensed, so treat it as
read-only reference.

### Key ecosystem facts that shape the plan

1. **Two BLE/classic personalities.** NIIMBOT printers advertise two Bluetooth
   addresses (e.g. D110: `26:03:03:C3:F9:11` LE and `03:26:03:C3:F9:11` classic).
   The official app uses BLE; niimprint uses classic SPP. We target BLE.
2. **USB serial is a third transport.** Packet format is identical; it is the
   best fallback if a BLE stack misbehaves.
3. **Model-specific command variants are the norm**, not the exception
   (PrintStart 1/2/7/9 bytes, SetPageSize 2/4/6/9/13/45 bytes). The protocol
   must be data-driven per model/protocol version.

---

## 2. What the APK tells us (local evidence)

### 2.1 Connection architecture (grounded from `app_strings.txt`)

The app ships a Flutter plugin, `package:niimbot_connector`, with a clean
strategy pattern:

| Layer | Dart symbol / file |
|---|---|
| Factory | `PrinterConnectionFactory` — `package:niimbot_connector/services/connection/printer_connection_factory.dart` |
| Abstract strategy | `PrinterConnectionStrategy` — `.../services/connection/printer_connection_strategy.dart` |
| BLE implementation | `BluetoothConnectionStrategy` — `.../services/connection/bluetooth_connection_strategy.dart` |
| Wi-Fi implementation | `WifiConnectionStrategy` — `.../services/connection/wifi_connection_strategy.dart` |
| BLE coordinator | `BluetoothConnectionCoordinator` — `.../utils/bluetooth_connection_coordinator.dart` |
| Auto-reconnect | `.../utils/auto_reconnect/auto_reconnect_context.dart`, `wifi_auto_reconnect_strategy.dart` |
| Native bridge | `package:niimbot_connector/niimbot_connector_method_channel.dart` (`com.niimbot.niimbot_connector/Method/Channel`) |

This validates our own layering: a `Transport` trait with one implementation per
link, plus a connection coordinator that owns reconnect/backoff.

### 2.2 Wi-Fi transport

Evidence:

- `package:nety/nety_mobile_channel.dart`, `nety_mobile_binding.dart`,
  `nety_wrapper.dart`, `nety_connect_helper.dart` — a separate NIIMBOT SDK
  ("nety") wraps Wi-Fi and BLE printers (`models/niimbot_wifi_printer.dart`,
  `models/niimbot_bluetooth_printer.dart`).
- `IOWebSocketChannel`, `Sec-WebSocket-Key`, `Sec-WebSocket-Accept`,
  `_WebSocketPing/Pong` — the Wi-Fi link is **WebSocket**, not raw TCP.
- Manifest declares `CHANGE_WIFI_MULTICAST_STATE`, strongly suggesting mDNS/NSD
  discovery of printers on the LAN.
- `wifi_info_util.dart`, `wifi_out_net_manager.dart` — Wi-Fi credential/network
  handling for configuring printers.

Unknown: mDNS service type, port, WebSocket path, handshake/auth, message
schema. Resolve in M5 (see §11).

### 2.3 Print pipeline

- `package:niimbot_print_strategy` (`PrintStrategyManager`, `PrintStrategyLocal`,
  `PrintStrategyResult`, `chip_rfid_info.dart`, `service_rfid_info.dart`) decides
  local vs service-side printing and performs RFID/consumable checks.
- `package:text/cap/print_task` (`PrintTaskService`, `print_task_protocol.dart`,
  `PrintTaskProtocolValidator`, `PrintTaskGenerateRequest`) is the job layer
  above the protocol: templates → print tasks → packets.
- `firmware_upgrade_service.dart` + `wifi_upgrade_state.dart` implement firmware
  upgrade (CRC32 framing). Out of scope for v1.

Architecture we mirror: Editor → Job → Print strategy → Connector → Transport.

### 2.4 Model coverage

`SeriesModule_en_online.json` lists supported series, e.g. B1/B1 Pro/B1 SE,
B3S family, D101, B21 family, B18/N1/A1 Pro, and more. We cannot test all of
them; the plan is capability-driven behavior plus a small tested-model table.

---

## 3. Protocol reference summary

### 3.1 BLE GATT

| Item | Value |
|---|---|
| Service | `e7810a71-73ae-499d-8c15-faa9aef0c3f2` |
| Characteristic | `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` |
| Properties | `NOTIFY` + `WRITE_NO_RESPONSE` |

Discovery heuristic if the UUIDs change: pick services with UUID length > 4 and
a characteristic supporting NOTIFY + WRITE_NO_RESPONSE. Subscribe to
notifications before writing.

### 3.2 Framing

Main packet (single-byte length):

```
55 55 | cmd | len | data[len] | xor | AA AA
xor = cmd ^ len ^ data[0] ^ ... ^ data[len-1]
```

- `Connect` (0xc1) is the only packet prefixed with `0x03`.
- 16-bit length variant (used by grayscale row 0x8d):
  `55 55 | cmd | len_hi len_lo | data | xor | AA AA`.
- CRC32 variant (firmware only): `55 55 | cmd | index | len | data | crc32 | AA AA`.

The decoder must be a streaming reassembler: BLE notifications can split or
coalesce frames, and the tail `AA AA` plus length field are the only structure.

### 3.3 Core commands

| Cmd | Name | Response | Notes |
|---|---|---|---|
| 0xc1 | Connect | 0xc2 | result: 0x00 disconnect, 0x01 connected, 0x02 connected New (pv1), 0x03 connected V3 (pv≥3 via status), 0x5a firmware error |
| 0xa5 | PrinterStatusData | 0xb5 | carries max send size, packet interval, protocol version bytes [11][12] |
| 0x40 | PrinterInfo | 0x41–0x4f | density, speed, label type, model id, firmware, battery, serial, BT address |
| 0xdc | Heartbeat | 0xdd/0xd9/0xde/0xdf | lid/paper/power states; keep-alive |
| 0x1a | RfidInfo | 0x1b | paper tag: uuid, barcode, serial, capacity, used |
| 0x21 | SetDensity | 0x31 | |
| 0x22 | SetPrintSpeed | 0x32 | |
| 0x23 | SetLabelType | 0x33 | |
| 0x01 | PrintStart | 0x02 | payload variants 1/2/7/9 bytes |
| 0x03 | PageStart | 0x04 | |
| 0x13 | SetPageSize | 0x14 | payload variants 2/4/6/9/13/45 bytes |
| 0x15 | PrintQuantity | 0x16 | |
| 0x85 | PrintBitmapRow | none | row number, black counts, repeat, pixels |
| 0x84 | PrintEmptyRow | none | blank rows |
| 0x83 | PrintBitmapRowIndexed | none | ≤6 black pixels |
| 0x8d | PrintBitmapRowGray | none | 16-level grayscale, 16-bit length |
| 0xe3 | PageEnd | 0xe4 | |
| 0xf3 | PrintEnd | 0xf4 | 0x01 done, 0x00 still printing |
| 0xa3 | PrintStatus | 0xb3 | page, print %, feed %, error code |
| 0xaf | GetPrinterCapabilities | 0xbf | TLV; printhead, grayscale buffer, languages |
| 0xa2/0xa1 | Wi-Fi config get/set | 0xb2/0xb1 | printer-side Wi-Fi provisioning |

Full details: https://printers.niim.blue/interfacing/proto/

### 3.4 First print sequence (validated against niimprint and the wiki)

```
connect (0xc1)                     → 0xc2
PrinterStatusData (0xa5)           → 0xb5   (learn protocol version / max send size)
[density 0x21, label type 0x23]     → 0x31, 0x33
PrintStart (0x01)                  → 0x02
PageStart (0x03)                   → 0x04
SetPageSize (0x13)                 → 0x14
rows (0x85/0x84/0x83/0x8d)          (one-way)
PageEnd (0xe3)                     → 0xe4
PrintEnd (0xf3)                    → 0xf4  (poll until 0x01)
PrintStatus (0xa3)                 → 0xb3  (progress)
```

---

## 4. Language / framework decision

| Option | macOS BLE | Windows BLE | UI | Distribution | Verdict |
|---|---|---|---|---|---|
| **Python + bleak + Pillow** | CoreBluetooth via bleak | WinRT via bleak | PySide6 / Tk | PyInstaller, ~100 MB | Best for the protocol lab; weakest product story |
| **Rust + btleplug + Tauri** | CoreBluetooth | WinRT | Web canvas (React/Konva) | small `.dmg`/`.msi` | **Recommended** |
| Go + tinygo-org/bluetooth | CoreBluetooth | WinRT | Fyne / Wails | single binary | Viable; thinner rendering/protocol ecosystem |
| Electron + Web Bluetooth | Chromium BLE | Chromium BLE | Web | 150 MB+ | Fast to build, heavy; Chromium's BLE stack is opaque |
| Tauri + Web Bluetooth | **Unsupported** (WKWebView has no Web Bluetooth) | WebView2 works | Web | small | Rejected: breaks macOS |
| Flutter desktop + flutter_blue_plus | Partial | Partial | Flutter | medium | Rejected: desktop BLE plugins are immature |

**Primary recommendation: Rust workspace + Tauri v2.**

Reasons:

1. `btleplug` gives one API over CoreBluetooth and WinRT, and the transport
   trait lets us swap in platform crates if it falls short (see R6).
2. The protocol crate is pure logic: fuzzed, golden-tested, no hardware needed.
3. Tauri ships a small native app on both OSes and the editor is ordinary web
   canvas code (text shaping, barcode/QR drawing, zoom, drag/drop all come free).
4. One language for CLI and GUI backend.
5. The Python lab scripts already in `nb\` remain the analysis tool; no need to
   force the product into Python.

---

## 5. BLE stack specifics

### 5.1 macOS (CoreBluetooth)

- Add `NSBluetoothAlwaysUsageDescription` to `Info.plist`; sandboxed builds need
  `com.apple.security.device.bluetooth`.
- Scan with `scanForPeripherals(withServices: [e7810a71…])`; scanning without a
  service filter is flaky and power-hungry.
- `CBPeripheral.identifier` is a per-Mac UUID, not a MAC address. Persist it and
  reconnect with `retrievePeripherals(withIdentifiers:)`.
- Write-without-response flow control: honor
  `canSendWriteWithoutResponse` / `peripheralIsReady(toSendWriteWithoutResponse:)`.
- Payload size: `maximumWriteValueLength(for: .withoutResponse)` (often 512 on
  macOS), but the printer's `maxSendSize` from PrinterStatusData is the real cap.
- No manual MTU API; CoreBluetooth negotiates. Notifications arrive via
  `didUpdateValueFor`.
- Pain points: duplicate advertisement names across printers, RSSI-based
  selection, reconnect after sleep, and peripheral objects going stale after
  disconnect (always re-retrieve).

### 5.2 Windows (WinRT)

- Unpackaged Win32: no manifest capability needed. MSIX: declare the
  `bluetooth` capability.
- Scan with `BluetoothLEAdvertisementWatcher` (service UUID filter), connect via
  `BluetoothLEDevice.FromBluetoothAddressAsync`.
- Set `GattSession.MaintainConnection = true`, then request
  `GattSession.MaxPduSize` (default 23; Windows supports 185/247/517 depending on
  radio). No MTU negotiation exists on older Windows 10 builds.
- Write with `WriteValueWithOptionAsync(..., GattWriteOption.WriteWithoutResponse)`.
- **GATT cache:** Windows caches the service/characteristic table per device.
  After a printer firmware update, stale handles cause `Unreachable` errors;
  the fix is to remove the device (or re-pair) and rediscover.
- **Known hang:** `GetCharacteristicsAsync` can hang indefinitely
  (Microsoft Q&A). Every GATT discovery call must have a timeout + retry.
- Pairing is not required and should be avoided; it adds a Settings prompt and
  can change the device handle. Some peripherals must be paired for encryption,
  but NIIMBOT printers are open GATT.
- Power management can silently drop the link; treat disconnects as normal and
  reconnect with backoff.

### 5.3 Shared pain points and mitigations

| Pain | Mitigation |
|---|---|
| Default ATT payload 20 bytes | Negotiate/read PDU; conservative 20-byte chunks until printer's `maxSendSize` is known |
| Frame fragmentation both directions | Streaming codec with `55 55` resync and length-based framing |
| Write-without-response has no ACK | Pace writes (packet interval from PrinterStatusData); verify with PrintStatus/heartbeat |
| Notification CCCD caching | Re-subscribe on every connect; verify with a heartbeat response |
| Multiple printers nearby | Match by BLE address/serial from PrinterInfo, not name |
| Reconnect storms | Coordinator with exponential backoff + idle disconnect |

---

## 6. Rendering pipeline

### 6.1 Geometry

- Label model in millimetres: width, height, gap, margins.
- `dots = round(mm * dpi / 25.4)`; 203 dpi ≈ 7.992 dots/mm, 300 dpi ≈ 11.811.
- Printhead width from `GetPrinterCapabilities` (0xbf) or `PrinterInfo`
  PrinterHeadWidth (0x44), with a per-model fallback table.
- Clamp label width to printhead width; rows are always `ceil(width/8)` bytes.

### 6.2 Canvas

- Layer types: text (font, size, align, rotation), barcode (Code128/EAN/Code39),
  QR, image (PNG/JPEG/SVG), rectangle/line, date/number fields.
- Coordinates in mm in the document; rendered in device pixels at print DPI.
- Editor canvas renders at screen zoom; export renders at 1:1 print resolution.
- Text shaping: browser canvas in the GUI; `fontdue`/`ab_glyph` for the CLI.
  Barcode: `barcoders`; QR: `qrcode`.

### 6.3 1-bit conversion

1. Render RGBA at print size on a white background.
2. Convert to luminance.
3. Threshold or dither (Floyd–Steinberg / Atkinson, user-selectable; NiimBlue
   offers several post-processing algorithms).
4. Pack MSB-first: pixel 0 is bit 7 of byte 0.
5. Optional grayscale path (0x8d) for printers advertising 16-level support:
   inverted BT.601 → 4-bit level, pad row to even width, RLE-encode.

### 6.4 Row encoding

Per row choose the cheapest valid encoding:

| Condition | Command |
|---|---|
| All white | 0x84 empty row (with repeat count) |
| ≤6 black pixels | 0x83 indexed |
| Otherwise | 0x85 bitmap row |
| Grayscale mode | 0x8d data row |

Merge consecutive identical rows via the repeat byte. Black-pixel count bytes
may be zero (the printer accepts it) but compute them correctly for models that
validate them.

### 6.5 Preview parity

Preview must run the exact same pipeline at 1:1 pixel zoom so what is shown is
the bitmap that will be sent. Add a "show encoded rows" debug view.

---

## 7. Protocol layer module design

```
niimbot-protocol
  frame.rs     encode/decode main, 16-bit length, CRC32; checksum
  codec.rs     streaming reassembly from arbitrary chunks
  commands.rs  typed request/response structs
  types.rs     PrinterStatus, PrinterInfo, RfidInfo, Capabilities
  profile.rs   per-model variants (PrintStart/SetPageSize payload shapes)
niimbot-client
  session.rs   command queue: one in-flight request, match by response id,
               timeout + retry + heartbeat
  print_job.rs state machine: idle → started → page → rows → end page →
               finishing → done/error
  device.rs    connect handshake, protocol-version negotiation, info cache
niimbot-transport
  lib.rs       async trait Transport { read, write, connect, disconnect }
  ble.rs       btleplug
  serial.rs    USB CDC
  wifi.rs      WebSocket (M5)
  mock.rs      replay captures for tests
```

Design rules:

- **Single in-flight request.** The printer is half-duplex; pipeline only
  one-way row packets, and drain them before the next request.
- **Response matching by expected ID**, not order. Unsolicited packets
  (0xdb In_PrintError) are routed to an event channel.
- **Retries:** idempotent reads (status/info/heartbeat) 3× with 100 ms backoff;
  print commands are not blindly retried (duplicate pages) — the job state
  machine decides.
- **MTU chunking:** `chunk(payload, max_payload)` splits a frame, never
  reorders, and applies the packet interval.
- **Golden tests:** every example in the wiki becomes a test vector; captures
  from the official app become regression fixtures.

---

## 8. Repository layout

```
niimbot-client/
├─ Cargo.toml                      # workspace
├─ crates/
│  ├─ niimbot-protocol/            # pure, no I/O
│  │  ├─ src/{lib,frame,codec,commands,types,profile}.rs
│  │  └─ tests/golden.rs
│  ├─ niimbot-transport/
│  │  └─ src/{lib,ble,serial,wifi,mock}.rs
│  ├─ niimbot-render/
│  │  └─ src/{lib,canvas,dither,text,barcode,rows}.rs
│  ├─ niimbot-client/
│  │  └─ src/{lib,session,print_job,device}.rs
│  └─ niimbot-cli/
│     └─ src/main.rs                # clap
├─ apps/desktop/
│  ├─ src-tauri/                   # commands: scan, connect, print, save
│  └─ ui/                          # React + Konva, Vite
├─ tools/packetlab/                # Python: capture, decode, replay
├─ testdata/{captures,golden,labels}/
└─ docs/{protocol,models,architecture}.md
```

---

## 9. CLI + GUI scope

### CLI (`niimbot`)

| Command | Purpose |
|---|---|
| `niimbot scan` | list BLE (and serial) devices |
| `niimbot status --device <addr>` | connect, handshake, print model/serial/battery/paper |
| `niimbot decode <hex>` | decode a captured frame |
| `niimbot print --image label.png --density 3 --copies 1` | print an image |
| `niimbot print --text "Hello" --barcode CODE128:ABC` | render + print |
| `niimbot capture --out capture.jsonl` | log all packets |
| `niimbot raw --hex ...` | developer escape hatch (confirmation gate) |

### GUI (Tauri)

- Device manager: BLE list, connect, saved devices, status card.
- Label editor: mm rulers, layer list, snapping, label presets per model.
- Print preview: 1-bit dithered view, density/speed, copies, post-processing.
- Template manager: JSON import/export, batch data.
- Diagnostics: packet log viewer (essential for an open-source clone).

Out of scope for v1: firmware upgrade, cloud sync, RFID writing, region-lock
workarounds.

---

## 10. Milestones M0–M5

### M0 — Workspace + protocol codec (week 1)

Deliver: crates compile; frame encode/decode for all three variants; golden
vectors from the wiki; fuzz target.

Acceptance:
- `cargo test` green with ≥30 golden vectors and round-trip property tests.
- `niimbot decode` reproduces every wiki example byte-for-byte.
- Fuzzer runs 10 minutes without a panic on arbitrary input.

### M1 — BLE connect + status (weeks 1–2)

Deliver: btleplug transport; connect handshake; protocol-version negotiation;
PrinterInfo; heartbeat; CLI `scan`/`status`.

Acceptance:
- On macOS and Windows, discovers the printer by service UUID, connects,
  receives 0xc2, reads model/serial/battery, and survives a heartbeat.
- Disconnect/reconnect works 10× without restarting the process.
- Packet log shows correct checksum on every frame.

### M2 — Print a fixed test label (weeks 2–3)

Deliver: print-job state machine; row encoders 0x85/0x84; CLI `print --image`.

Acceptance:
- A 100×30 mm black/white test bitmap prints correctly on at least one 203 dpi
  printer from both OSes.
- Print completes with 0xf4 = done and no error code in 0xb3.
- A mid-print BLE disconnect is reported as an error, not a hang.
- 20 consecutive prints without memory growth or stuck state.

### M3 — Renderer + editor MVP + preview (weeks 4–6)

Deliver: label document model; text/barcode/QR layers; dithering; preview;
Tauri app shell.

Acceptance:
- WYSIWYG: preview bitmap is byte-identical to the rows sent (unit test).
- mm→dots conversion tests at 203 and 300 dpi.
- Editor runs on both OSes and prints the edited label.

### M4 — Full editor + device management (weeks 7–9)

Deliver: templates, save/load JSON, batch data, settings, reconnect UX, error
dialogs, print queue.

Acceptance:
- A saved template round-trips and prints identically after restart.
- Batch of 10 records prints 10 distinct labels.
- Pulling the printer's power mid-job shows a recoverable error and the app
  returns to a usable state.

### M5 — Wi-Fi transport (week 10+)

Deliver: discovery + WebSocket transport, if the protocol is recovered.

Acceptance:
- Printer discovered on the LAN and connects over WebSocket.
- Same test label prints over Wi-Fi.
- If the protocol is not recovered by the milestone, ship USB serial as the
  alternative transport and document the gap.

---

## 11. Risks and unknowns

| ID | Risk | Impact | Evidence needed / mitigation |
|---|---|---|---|
| R1 | **Wi-Fi (nety) protocol unknown**: mDNS type, port, path, auth, message schema | M5 slips | Capture official app ↔ printer traffic on the LAN (Wireshark/PCAP), static-analyze `package:nety` strings in `libapp.so`; fallback USB serial |
| R2 | Model-specific command variants | Wrong output on some printers | Capability query + per-model profile table; test matrix; golden captures per model |
| R3 | MTU/flow-control differences (Windows default 23) | Truncated writes, disconnects | Conservative 20-byte chunks, pace with packet interval, verify with status |
| R4 | Windows GATT cache / `GetCharacteristicsAsync` hang | Connection failures | Timeouts, retries, "remove device" guidance, `GattSession.MaintainConnection` |
| R5 | RFID / anti-counterfeit enforcement in `PrintStrategy` | Printer refuses third-party labels | Test with plain labels; document supported models; do not bypass |
| R6 | `btleplug` lacks MTU control and has platform quirks | Blocked M1/M2 | Spike in M0: if blocked, use `corebluetooth` + `windows` crates behind the same trait |
| R7 | Firmware upgrade CRC32 path | Out of scope | Explicitly excluded from v1 |
| R8 | Region lock / firmware differences | Some printers behave differently | Document, do not bypass |
| R9 | Legal/ToS | Project shutdown | Interoperability only; no firmware or proprietary assets; clean-room from docs |

### Open questions to resolve from the APK

1. mDNS service type and WebSocket URL for the Wi-Fi transport (strings around
   `package:nety` in `libapp.so`, plus PCAP).
2. Whether the official app requires the RFID tag to print (does
   `PrintStrategyLocal` hard-block or only warn?).
3. Which protocol version each model family negotiates and which PrintStart /
   SetPageSize variant it expects.
4. Whether BLE bonding/encryption is ever required (community clients suggest
   no).
5. Printhead width and DPI per model (capability query vs. model table).

---

## 12. Test and verification strategy

- **Unit:** frame codec (golden + property + fuzz), row encoders, dithering,
  mm↔dots.
- **Replay:** mock transport replays captured sessions; asserts the exact
  request sequence for a print job.
- **Hardware-in-the-loop:** scripted CLI runs against the researcher's printer;
  transcripts committed as fixtures (no PII).
- **CI:** GitHub Actions `windows-latest` + `macos-latest` for build/test;
  hardware tests on a self-hosted runner.
- **Capture method:** Android HCI snoop log or BLE sniffer for the official app,
  plus the app's own packet log viewer for regression comparisons.

---

## 13. Deliverables checklist

- [x] OSS ecosystem research with URLs
- [x] APK-derived architecture evidence
- [x] Protocol reference summary
- [x] Framework comparison and primary recommendation
- [x] BLE specifics for macOS and Windows
- [x] Rendering pipeline
- [x] Protocol module design
- [x] Milestones M0–M5 with acceptance criteria
- [x] Risks and unknowns
- [x] Repo layout and CLI/GUI scope
