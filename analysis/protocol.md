# NIIMBOT Android app v6.7.2 — printer protocol reconstruction

**Target:** `com.gengcon.android.jccloudprinter` v6.7.2 (XAPK, arm64-v8a)
**Workspace:** `C:\Users\hug0-l\AppData\Local\Temp\opencode\nb`
**Date:** 2026-12-14
**Context:** authorized interoperability research on a printer owned by the researcher. Evidence was read-only; all artifacts were written under `nb\analysis\`.

---

## 0. Executive summary

1. **Architecture.** The UI is Flutter (`libapp.so`, Dart AOT). All printer I/O is delegated over the platform channels `com.niimbot.niimbot_connector/Method/Channel` and `com.niimbot.niimbot_connector/Event/Channel` to the Java printer SDK `com.gengcon.www.jcprintersdk`. The APK is DexVMP/SecNeo-protected: the only real `classes.dex` is a 22 KB stub, and the SDK's **DEX metadata/string pool survives in `libdatajar.so`** while the code is virtualized. That is why class, method and constant *names* are recoverable but numeric opcode values are not.
2. **Framing.** Local SDK evidence (`NiimbotFrame` fields `mHead/mCmd/mLength/mData/mEnd`, `parseHead`, `getChecksum`, `DataCheck`, `RemoveHeadAndEndUtil`, a `HEAD` constant) matches the public NIIMBOT framing: `55 55 | cmd | len | data | bcc | AA AA`, XOR checksum over cmd/len/data. A 16-bit length variant and a CRC32 firmware variant are also evidenced (`CRC_VERIFY_FAIL`, `CONFIRM_RECEIVE_DATA_SUCCESS_CRC`).
3. **Transports.** BLE and classic SPP both exist (`NiimbotSppPacket`, standard SPP UUID `00001101-...` and CCCD `00002902-...` in the DEX string pool, `MyBluetoothGattCallback`). Wi-Fi uses UDP discovery (`UdpUtil`, `DatagramSocket`/`MulticastSocket`, the `255.255.255.255` literal, `CHANGE_WIFI_MULTICAST_STATE`) followed by a TCP socket to the printer IP and a `wifiPort`. MQTT is a *cloud/printer* channel: no MQTT client library exists in the app; it manages sessions through `print.niimbot.com` GraphQL (HTTPS + WSS) and REST paths such as `/printer/configureMqttConnection`.
4. **Print flow.** Label bitmap → native image engine (`libniimbot_canvas_image.so`) → `PageData` (`BlockData`/`LineData`) → protocol task V2–V6 → row commands with MiniLZO/image compression (`libminilzo.so`, `MiniLZO.java`, `sendCompressMode`, `sendCompressData`) → page end → print end.
5. **Deliverable artifact.** `analysis/niimbot_frame.py` implements the frame codec (XOR, 16-bit length, `0x03` connect prefix, CRC32 firmware variant) and passes a 6-vector self-test: `python analysis\niimbot_frame.py --selftest`.

---

## 1. Method and evidence

The evidence set is deliberately limited to the extracted XAPK:

| Evidence | What it is | Why it matters |
|---|---|---|
| `app_strings.txt` (~580k lines) | ASCII strings from `libs\lib\arm64-v8a\libapp.so` | Dart AOT symbol names, package paths and string literals |
| `libs\lib\arm64-v8a\libdatajar.so` (38,538,576 B) | SecNeo data jar, malformed ELF wrapper with a 38 MB `PT_LOAD` payload | Holds the DEX string pool of the protected Java code (class descriptors, method/field names, constant names) |
| `libs\lib\arm64-v8a\libapp.so` (35,605,440 B) | Flutter Dart AOT snapshot | UI/business logic, platform-channel glue, Wi-Fi/MQTT models |
| `libDexHelper.so`, `libdexvmp.so`, `libdexjni.so` | DexVMP runtime | Code virtualization/decryption; not statically decodable here |
| `libminilzo.so`, `libniimbot_*.so`, `liblego.so`, `libkit.so`, `libgtc4core.so` | Native libraries | Compression and template/rendering; no protocol symbols exported (all stripped) |
| `xapk\base\apktool` | Decoded manifest/resources/smali | Permissions, channels, assets |
| `xapk\base\jadx` | jadx output (8 Java files) | Only the SecNeo wrapper + `R.java`; confirms protection |

The APK's only `classes.dex` is a 22,084-byte stub at ZIP data offset `0x31e93a6` (found by scanning the APK for `dex\n037` at `0x31e93a8`). All application logic is therefore in Flutter AOT code plus the DexVMP-protected Java SDK.

`libdatajar.so` is not a normal ELF: its section table is fake (section names are the ELF header bytes) and the payload sits in a `PT_LOAD` segment at file offset `0x3db0`, file size `0x24b825c`. It nevertheless contains readable DEX strings such as `Lcom/gengcon/www/jcprintersdk/data/NiimbotSppPacket;` (0x19681f6) and `Lcom/gengcon/www/jcprintersdk/canstant/Command;` (0x1967db8). The payload has mixed entropy (≈3.2–8.0 bits/byte across 4 MB windows), consistent with a partly encrypted DEX container rather than a plain DEX. No `dex\nNNN` header exists in it, so it could not be reassembled into a loadable DEX with the available evidence.

**Confidence markers** used below: **[L]** local evidence, **[P]** public cross-reference, **[H]** hypothesis, **[?]** open question.

---

## 2. Application architecture

```
Flutter UI (libapp.so, Dart AOT)
   │  MethodChannel / EventChannel
   │  "com.niimbot.niimbot_connector/Method/Channel"   [L] libapp.so 0x1424f5
   │  "com.niimbot.niimbot_connector/Event/Channel"    [L] libapp.so 0x289374
   ▼
Java printer SDK  com.gengcon.www.jcprintersdk   (DexVMP-protected; metadata in libdatajar.so)
   ├── data/      AbstractPacket, NiimbotSppPacket, PrintData, DataCheck, DataGenerator, DataProcess, DataSend
   ├── printer/   NiimbotFrame, PageData$BlockData, PageData$LineData, printtask/ProtocolV2..V6PrinterTask
   ├── canstant/ Command, Constant$LabelType
   ├── heartbeatutil/ HeartBeatConstant, HeartbeatThread
   ├── factory/connecttype/ BluetoothConnHelper, BluetoothDeviceAttributes, WiFiDeviceAttributes
   └── util/      UdpUtil, WifiSupport, BluetoothUtil, ImageCompressUtil, RemoveHeadAndEndUtil, ByteResolveUtil
   ▼
Transport: BLE GATT │ classic SPP │ Wi-Fi (UDP discovery + TCP socket) │ cloud/MQTT
```

Dart-side wrapper packages visible in the AOT strings: `nety` (`nety_mobile_channel.dart`, `models/niimbot_bluetooth_printer.dart`, `models/niimbot_wifi_printer.dart`), `niimbot_connector`, `niimbot_cache_manager`, `niimbot_print_setting_plugin`.

---

## 3. Transport discovery

### 3.1 BLE (GATT)

**Local evidence [L]:**

- `MyBluetoothGattCallback.onCharacteristicChanged(` — `libdatajar.so` 0xd5a51b; also `.onCharacteristicWrite`, `.onConnectionStateChange`, `.onDescriptorWrite`, `.onReadRemoteRssi`, `.onServicesDiscovered` in the same string block.
- `mBluetoothGatt.writeCharacteristic() start ` — 0xe01130 (and `... count = `, `... finished.` nearby).
- `setCharacteristicNotification` — 0xe30b34.
- Classes `factory/connecttype/BluetoothConnHelper` (0x196831e), `factory/connecttype/BluetoothDeviceAttributes` (0x1968366), `util/BluetoothUtil` (0x196b83e).
- Android permissions: `BLUETOOTH`, `BLUETOOTH_ADMIN`, `BLUETOOTH_CONNECT`, `BLUETOOTH_SCAN` (`neverForLocation`), `BLUETOOTH_ADVERTISE`.

**UUIDs.** A full-APK scan (every ZIP entry decompressed, 128-bit UUID regex plus short-UUID probes) found only two Bluetooth UUIDs in the app:

| UUID | Offset | Meaning |
|---|---|---|
| `00001101-0000-1000-8000-00805F9B34FB` | `libdatajar.so` 0xc9c278 | Classic SPP service |
| `00002902-0000-1000-8000-00805F9B34FB` | `libdatajar.so` 0xc9c29e | GATT Client Characteristic Configuration descriptor |

The `$` before each is the DEX ULEB128 string-length byte (0x24 = 36), not part of the UUID.

No custom service/characteristic UUID string exists anywhere in the APK. Custom UUIDs are likely numeric constants inside the virtualized code (or derived at runtime from discovered GATT services), so they could not be recovered statically **[?]**.

For cross-reference, the public hass-niimbot protocol documentation lists this BLE pair for NIIMBOT BLE models **[P]**: service `e7810a71-73ae-499d-8c15-faa9aef0c3f2`, characteristic `bef8d6c9-9c21-4c9e-b632-bd58c1009f9f` (single characteristic, write + notify). Those UUIDs are **not present in this APK** and must be treated as model-dependent external knowledge, not a local finding.

**Device names.** The Dart side has `_searchBluetoothDeviceByName@2395513773`, `bluetoothModelName`, `chooseBluetoothSn`, `foundBluetoothPrinter`, `discoverBluetoothPrinterFinished`. No explicit name-prefix constant was recovered; the model catalog (`printerList.json`, 80 series: B1, B21, D11, D110, C1, M2, M3, K2/K3/K4, B4, T8, …) is the likely source of matchable model names **[H]**.

### 3.2 Classic Bluetooth SPP

- `data/NiimbotSppPacket` class (0x19681f6) and `NiimbotSppPacket.java` (0x19b8188 block).
- SPP UUID above; `BluetoothProfile`/SPP strings were not needed to establish the UUID.
- The public docs note older models expose SPP instead of BLE and use identical framing **[P]**.

### 3.3 Wi-Fi

**Local evidence [L]:**

| Evidence | Offset |
|---|---|
| Dart: `discoverWIFIPrinter`, `stopDiscoverWIFIPrinter`, `discoverWifiPrinterFinished`, `handleFoundWifiPrinter`, `foundWifiPrinter` | `libapp.so` 0x214774, 0x21b1e3, 0x233ffc, 0x20b271, 0x17d831 |
| Dart: `connectWIFIPrinter`, `connectWifiPrinter`, `_connectWifiPrinterWithRetry` | 0x287659, 0x1c345e, 0x1c345d |
| Dart log literal `========Flutter connectWifiPrinter=============ip: ` | 0x23f4ba |
| Dart: `wifiIPAddress`, `wifiPort`, `SocketConnectionState` | 0x296868, 0x2a3ea8, 0x1239b1 |
| Dart literal `255.255.255.255` | 0x11f5ac |
| Java SDK: `util/UdpUtil` | `libdatajar.so` 0x196bc69 |
| Java SDK: `UdpUtil.java`, `udp Receiving...`, `udp_data_report`, `udp_report_device_info` | 0xe4576e, 0xe45780, 0xe0e874 |
| Java SDK: `Ljava/net/DatagramSocket;`, `Ljava/net/DatagramPacket;`, `Ljava/net/MulticastSocket;`, `Ljava/net/InetAddress;` | 0x22a426, 0xd49909, 0x19a5aa8, 0x22a441 |
| Java SDK: `getWifiIP`, `setWifiIP`, `wifiIP`, `WifiConfigureParameter`, `WifiPrinter`, `WifiModuleResult`, `WifiSupport` | 0xde791b, 0xe39d88, 0xe4c313, 0x1967a89, 0x1967b34, 0x1967afe, 0x196bcca |
| Activities: `DeviceConfigureWifiActivity`, `DeviceWifiInfoActivity` | 0xcbc28a, 0xcbc720 |
| Manifest: `ACCESS_WIFI_STATE`, `CHANGE_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`, `ACCESS_FINE_LOCATION` | `AndroidManifest.xml` |

**Transport model [H]:** Wi-Fi printers are discovered by UDP broadcast/multicast (`UdpUtil`, `DatagramSocket`/`MulticastSocket`, the `255.255.255.255` literal, multicast permission), the printer is identified by IP, then print data is sent over a TCP socket to `wifiIPAddress:wifiPort` (`java.net.Socket`, `InetSocketAddress`, `getPort`, `setSoTimeout` all exist in the DEX pool; `SocketConnectionState` on the Dart side). Wi-Fi provisioning is a separate flow (`DeviceConfigureWifiActivity`, `WifiConfigureParameter`, SSID/password strings `ssid`, `wifiPassWord`, `normalizePlatformSsid`).

The **UDP discovery port, discovery payload and TCP `wifiPort` value are not recoverable from strings** **[?]**.

### 3.4 MQTT and cloud

**Local evidence [L]:**

- Dart MQTT models: `MqttSessionInfo` (0x284e7e), `MqttSessionProperties` (0xd5238), `MqttSessionLabel`, `MqttPrinterHardware` (0xf41fa), `_parseMqttResponse`, `requestMQTTServerInfo` (0x13e6f7), `checkMQTTConnectStatus` (0x2c063f), `isSupportMqtt` (0x100975).
- Dart class paths: `package:niimbot_connector/ui/pages/device_manager/mqtt_session_info.dart` (0x27d61b), `.../mqtt_session_info.dart`.
- REST path strings in `libapp.so`: `/printer/configureMqttConnection` (0x22ff7c), `/printer/querySessions` (0x16b929), `/printer/partialUpdateSession?id=` (0x28a210), `/printer/` (generic).
- Cloud endpoints in `libapp.so`: `https://print.niimbot.com/graphql/` (0x2d5bf3), `wss://print.niimbot.com/graphql` (0x19768d); test environment `https://print.jc-test.cn/graphql/` (0x19a4ea), `wss://print.jc-test.cn/graphql` (0x2a3111).
- Java SDK: `isSupportMqtt` / `setSupportMqtt` only (`libdatajar.so` 0xdf68b5, 0xe3892e). Device catalog `printerList.json` has `isSupportMqtt`, `isSupportWifi`, `isSupport5GWifi`; only **B4 Pro** is `true` for Wi-Fi+MQTT+5G, while MP3K_W and K3_W are Wi-Fi-only.
- Dart strings `subscribingTopic` (0xffa13) and `producingTopic` (0x28b97a) exist, but no `MqttClient`, `mqtt_client` package, QoS/client-id/keepalive MQTT API was found.

**Conclusion [H, strong]:** the app is not an MQTT peer. It configures a printer's MQTT connection (via BLE/Wi-Fi or the `/printer/configureMqttConnection` cloud API), receives session metadata (`MqttSessionInfo`), and communicates with the cloud print service over GraphQL HTTP/WebSocket. MQTT itself runs between the printer and the NIIMBOT cloud broker. The exact broker host, topics and credentials are server-side and are not in this APK **[?]**.

---

## 4. Frame format

### 4.1 Local structural evidence [L]

| Symbol | Offset in `libdatajar.so` | Interpretation |
|---|---|---|
| `printer/NiimbotFrame;` | 0x1969241 | frame class |
| field `mHead` (getHead 0x293e68 / setHead 0xe333a8) | 0x2b882e | header field |
| field `mCmd` (getCmd 0xdd72da / setCmd 0xe30db9) | 0xe01914 | command field |
| field `mLength` (getLength 0x29664d / setLength 0x2e2191) | 0x2ba918 | length field |
| field `mData` (getData 0x28faa7 / setData 0x2defbb) | 0x2b622d | payload field |
| field `mEnd` (getEnd 0x291b7e / setEnd 0x2dfdfe) | 0x2b754f | tail field |
| `getChecksum` | 0xdd6e15 | checksum accessor |
| `parseHead` | 0xd8ddd1 | header parser |
| `verifyData` | 0x2f1934 | checksum/verification |
| `createPacket` / `getPacket` | 0x27fd42 / 0x29b2af | frame builder/accessor |
| `data/DataCheck` | 0x1968135 | checksum class |
| `util/RemoveHeadAndEndUtil` | 0x196babd | strips header/tail on receive |
| `HEAD` constant | 0x185607 | header constant name |
| `PRINTER_CONFIG_HEAD` | 0x19bd1cc | printer-config header constant |
| `CRC_VERIFY_FAIL`, `CONFIRM_RECEIVE_DATA_SUCCESS_CRC` | 0x1934a20, 0x1934737 | CRC path exists |
| `HEART_BEAT_DATA_LENGTH_17/20/26/27` | 0x194edc5, 0x194ede0, 0x194edfb, 0x194ee16 | heartbeat payload lengths per generation |

### 4.2 Reconstructed layout

Main packet (high confidence, **[L]** field names + **[P]** public NIIMBOT protocol docs):

```
+--------+--------+--------+--------+-------------+--------+--------+--------+
| 0x55   | 0x55   | cmd    | len    | data[len]   | bcc    | 0xAA   | 0xAA   |
+--------+--------+--------+--------+-------------+--------+--------+--------+
  mHead (2)            u8       u8       mData         1        mEnd (2)
                                mLength
```

- `bcc = cmd XOR len XOR data[0] XOR ... XOR data[len-1]` (public docs **[P]**, consistent with `DataCheck`/`getChecksum` **[L]**).
- Total frame length is `len + 7`.
- Multi-byte integers in payloads are big-endian **[P]**.

Variants:

1. **16-bit length** (`cmd | len:u16 BE | data | bcc`), used e.g. by grayscale rows (`0x8D`) and other large payloads **[P]**.
2. **CRC32 firmware frame** (`cmd | chunk:u16 | len | data | crc32:u32 | AA AA`) **[P]**, locally supported by `CRC_VERIFY_FAIL` / `CONFIRM_RECEIVE_DATA_SUCCESS_CRC` and the firmware classes **[L]**.
3. **Connect prefix**: the `Connect` request (`0xC1`) is sent as `03 55 55 C1 01 01 C1 AA AA`; the `0x03` precedes the whole frame **[P]**. Locally `CONNECTED_NEW` (0x193477d) and `CONNECTED_V3` (0x193478c) match the public connect-result names **[L]**.

### 4.3 Verification artifact

`analysis/niimbot_frame.py` implements all four shapes and self-tests them:

```
python analysis\niimbot_frame.py --selftest
selftest OK: 6 vectors (XOR BCC, 16-bit length, 0x03 connect prefix, CRC32 firmware)
```

Vectors include the public simple request `55 55 1a 01 01 1a aa aa`, the response `55 55 31 01 01 31 aa aa`, the connect frame with prefix, and the 16-bit grayscale row `55 55 8d 00 09 86 01 02 01 00 12 34 56 78 08 aa aa`.

---

## 5. Command / opcode table

**Important:** numeric IDs in this table are from the public NIIMBOT protocol documentation **[P]** and matched to locally recovered *names* **[L]**. The app's code is DexVMP-virtualized, so the numeric values could not be independently confirmed in this APK. Treat them as cross-referenced, not locally verified.

### 5.1 Print flow

| Function | Local evidence (name / offset) | Public req → resp **[P]** | Confidence |
|---|---|---|---|
| Print start | `PRINT_START` (0x19bd36d, 0x192e0a6), `startPrint` (0xe3dd6d) | `0x01` → `0x02` | high |
| Page start | `pageStart` (0x1a38b0a) | `0x03` → `0x04` | high |
| Set page geometry | `PageData` (0x19692ea), `SendPageSizeBean` (0x1967913), `setPageSize` (0xe36073) | `0x13` → `0x14` | high |
| Print quantity | `PRINT_COPIES` (0xd60f66) | `0x15` → `0x16` | medium |
| Bitmap row (full) | `sendLineData` (0x1a41412), `PageData$LineData` (0x19692b1), `generateDiffLineData` (0x1a0c1c5) | `0x85` (one-way) | high |
| Empty row | `generateBlankLineData` (0x1a0c038) | `0x84` (one-way) | high |
| Indexed row | `PageData$BlockData` (0x1969276) | `0x83` (one-way) | medium |
| Check line | `PRINTER_CHECK`-family constants, `PRINTER_BUSY_PAPER_PRINTING` | `0x86` → `0xD3` | medium |
| Page end | `END_PAGE_PRINT` (0x1926069), `pageEnd` (0x1a38a74) | `0xE3` → `0xE4` | high |
| Print end | `END_PRINT` (0x192607f), `endPrint` (0x1a081ad), `PRINT_FINISH` (0xd60fa4) | `0xF3` → `0xF4` | high |
| Cancel | `PRINT_CANCELING` (0x19bd33a block), `PRINT_STATE_CANCEL` | `0xDA` → `0xD0` | medium |

### 5.2 Settings

| Function | Local evidence | Public req → resp **[P]** |
|---|---|---|
| Density | `PRINT_DENSITY` (0xd60f84), `SetDensity` (0x2432d2), `setDensity` (0x2df340) | `0x21` → `0x31` |
| Speed | `PRINT_SPEED` (0xcb9572), `setSpeed` (0x2e5cfc) | `0x22` → `0x32` |
| Label type | `Constant$LabelType` (0x1967de8), `LabelTypeResult` (0x1966943), `MAX/MIN_LABEL_TYPE` (0x19b0f79/0x19b14d7) | `0x23` → `0x33` |
| Copies | `PRINT_COPIES` (0xd60f66) | `0x15` → `0x16` |
| Darkness / direction / alignment | `PRINT_DARKNESS` (0xcb955a), `PRINT_DIRECTION` (0xd60f93), `PRINT_ALIGNMENT` (0xd60f10) | model-specific |

### 5.3 Information and status

| Function | Local evidence | Public req → resp **[P]** |
|---|---|---|
| Connect | `CONNECTED_NEW` (0x193477d), `CONNECTED_V3` (0x193478c), `CONNECT_STATE_*` | `0xC1` → `0xC2` (result 1/2/3) |
| Printer info | `PrinterInfo` bean (0x19673a8), dozens of `*PrinterInfoGetter/Setter` classes | `0x40` + key → `0x40+key` |
| Print status | `PRINTER_STATUS` (0x19bd2ba), `PRINTER_PAGE_INDEX` (0x19bd2a6), `PRINTING_PROGRESS` (0xd60ed8) | `0xA3` → `0xB3` |
| Printer status data | `PRINTER_CONFIG` (0x19bd1bc), `PRINTER_ACCURACY_203/300` | `0xA5` → `0xB5` |
| Heartbeat | `HEART_BEAT_DATA_LENGTH_*`, `heartBeat` (0xdeb174), `sendHeartBeat` (0x1a41396) | `0xDC` → `0xDD/0xDE/0xDF/0xD9` |
| Printer free | `PRINTER_FREE` (0x19bd1e1), `PRINTER_FREE_RESULT_SUCCESS` | `0xC3` → `0xC4` |
| Battery | `ElectricityResult`, `BATTERY_EXCEPTION*` | `0x40` key `0x0A` or heartbeat |

### 5.4 RFID

| Function | Local evidence | Public req → resp **[P]** |
|---|---|---|
| Paper tag read | `RFID_UUID` (0x19c63aa), `RFID_BARCODE` (0x19c6232), `RFID_CAPACITY` (0x19c625a), `RFID_READ_TOTAL_NUMBER`, `RfidDataUtil` (0x196baf6) | `0x1A` → `0x1B` |
| Ribbon tag read | `RFID_UUID2`, `RFID_CONSUMABLES_TYPE` | `0x1C` → `0x1D` |
| Success counters | `RFID_READ_SUCCESS_NUMBER`, `RFID_RETRY_TIMES` | `0x54` → `0x64` |
| Write tag | `RFID_TAG_NOT_WRITTEN` | `0x70` → `0x71` |

### 5.5 Wi-Fi and firmware

| Function | Local evidence | Public req → resp **[P]** |
|---|---|---|
| Get printer Wi-Fi config | `WifiModuleResult`, `WifiPrinter` | `0xA2` → `0xB2` |
| Set printer Wi-Fi config | `WifiConfigureParameter`, `DeviceConfigureWifiActivity` | `0xA1` → `0xB1` |
| Label calibration | `CALIBRATION_SUCCESS/FAIL` (0x19337b8/0x19337ca) | `0x8E` → `0x8F` |
| Firmware start | `FIRMWARE_UPDATE` (0x19484c0), `FirmwareUpgradeService` | `0xF5` → `0xF6` |
| Firmware CRC / chunks / commit | `CRC_VERIFY_FAIL`, `CONFIRM_RECEIVE_DATA_SUCCESS_CRC` | `0x91`, `0x9B`, `0x9C`, `0x92` (CRC32 frame) |

### 5.6 Responses and error names

Local print-error constants line up with the public `0xDB` error table **[P]**: `BATTERY_EXCEPTION`, `BATTERY_EXCEPTION_PRINTING`, `LACK_PAPER`, `LACK_PAPER_PRINTING`, `NO_RIBBON`, `NO_PRINTER_HEAD`, `PRINTER_HEAD_LOOSE`, `LOW_BATTERY`, `PRINT_STATE_ERROR`, `COMMUNICATION_EXCEPTION_PRINT_START`, `COMMUNICATION_EXCEPTION_PAGE_START_REJECT`, `NOT_SUPPORT_WRITTEN_RFID`, `PRINTDATANOTREADY`.

---

## 6. Print job flow

### 6.1 Observed pipeline (combined [L] + [P])

1. **Render.** The label/template is rendered to a monochrome (or multi-color) bitmap. Native rendering lives in `libniimbot_canvas_image.so`, `liblego.so`, `libkit.so`; JSON template → image entry points in the AOT strings include `_generateImageFromPrintJson`, `_generateImageFromElementJson`, `_generateRedBlackPreview` (all `@2188380785`).
2. **Page encoding.** `PageData` (`pageData.pageWidth:` log at 0x1a38a4a) is built from `BlockData` and `LineData`; helpers `generatePageData`, `generateSingleColorPageData`, `generateDoubleColorPageData`, `generateMultiorderColorPageData`, `generateDiffLineData`, `generateBlankLineData` (0x1a0c2e0, 0x1a0c3e0, 0x1a0c1db, 0x1a0c26d, 0x1a0c1c5, 0x1a0c038).
3. **Start.** `startPrint` → PrintStart (`0x01`), page start (`0x03`), page size (`0x13`, payload variants 2/4/6/9/13/45 bytes per public docs), then row streaming.
4. **Rows.** `sendLineData` / `sendPageData` / `sendPrintData` (0x1a41412 / 0x1a4146b / 0x1a4150a). Public row encodings: `0x85` full bitmap row, `0x84` repeated empty rows, `0x83` indexed black pixels (≤6), `0x8D` grayscale with 16-bit length, `0x8A` two-color, `0x87`/`0xA7` compressed command/image **[P]**.
5. **Checkpoints.** `PrinterCheckLine` (`0x86`) every ~200 rows; the printer may answer `0xD3`; `0xE0` page-index notifications are unsolicited **[P]**.
6. **End.** PageEnd (`0xE3`) → PrintEnd (`0xF3`); `0xF4` payload `01` means finished, `00` means still printing **[P]**.
7. **Progress/status.** `PrintStatus` (`0xA3` → `0xB3`: page index, print %, feed %, error code) and Heartbeat (`0xDC`) keep the UI updated.

Protocol-generation classes `ProtocolV2PrinterTask` … `ProtocolV6PrinterTask` (`libdatajar.so` 0x196b221, 0x196b2b3, 0x196b2fb, 0x196b343, 0x196b38b) implement per-firmware differences; the public docs describe the same version negotiation (`Connect` result `ConnectedV3` → `PrinterStatusData` → protocol version 3/4/5) **[P]**.

### 6.2 Speed and density

- Density: `PRINT_DENSITY` (0xd60f84), `SetDensity` (0x2432d2), `setDensity` (0x2df340) → command `0x21`.
- Speed: `PRINT_SPEED` (0xcb9572), `setSpeed` (0x2e5cfc) → command `0x22`.
- PrintStart's 9-byte variant carries a speed flag byte; page color selects single/double/grayscale **[P]**. `PrinterAccuracy203/300` constants show the DPI split **[L]**.

### 6.3 Compression

- Native `libminilzo.so` (LZO1X) is shipped; Java wrapper `Lcom/niimbot/printsdk/minilzo/Minilzo;` (0x19a0ca1) and `MiniLZO.java` (0xd591e3).
- SDK capabilities and paths: `isSupportCommandCompress` (0x1a1d760), `isSupportImageCompress` (0x1a1d7cf), `getCompressCommand` (0x1a0e817), `getCompressImage` (0x1a0e82b), `sendCompressMode` (0x1a4127b), `sendCompressData` (0x1a41269), `sendDecompressData` (0x1a412f2), `ImageCompressUtil` (0x196b9d8), `compressBitmap`, `compressedImageSize`.
- Public mapping: `CompressCommand` = `0x87`, `CompressImage` = `0xA7` **[P]**. The exact switch that chooses LZO vs. image compression is in virtualized code **[?]**.

### 6.4 Heartbeat and status

`HeartBeatConstant` (0x1968d0e) and `HeartbeatThread` (0x1968d4e) implement a periodic heartbeat. Local payload-length constants `HEART_BEAT_DATA_LENGTH_17/20/26/27` (0x194edc5–0x194ee16) are per protocol generation; public docs list Advanced1 responses of 10/13/19/20 bytes and a separate PrinterInfo/Advanced2 response **[P]**. The mapping between the local constants and the public response types is an open question **[?]**.

---

## 7. Open questions

1. **BLE GATT UUIDs.** Not present in the APK. Need a live GATT scan (or `adb logcat` while connecting) to confirm service/characteristic per model. Public docs give one pair (`e7810a71…`/`bef8d6c9…`), but model coverage is unverified.
2. **Numeric opcode values.** Names are recovered; values are not. A dynamic trace (`btsnoop_hci.log` / HCI capture) would let us map each `sendCommand` to a byte.
3. **Wi-Fi discovery.** UDP port, broadcast vs. multicast, and discovery request/response payload are unknown; the `255.255.255.255` literal and `UdpUtil` are the only static evidence.
4. **Wi-Fi data port.** `wifiPort` exists as a Dart field, but its value is not in the string table.
5. **TCP vs. raw socket details.** `SocketConnectionState` and `java.net.Socket` imply TCP; TLS and authentication are unconfirmed.
6. **MQTT.** Broker host, port, client ID, credentials and topic namespace are server-side. `subscribingTopic`/`producingTopic` are the only topic-related Dart symbols; whether they belong to an MQTT abstraction or a GraphQL subscription wrapper is unclear.
7. **Compression selection.** Which of LZO / `0x87` / `0xA7` is used for a given model and payload size.
8. **Heartbeat length mapping.** Why the SDK has 17/20/26/27-byte constants while public docs list 10/13/19/20-byte responses.
9. **Device-name filter.** The exact BLE name prefix/pattern used by `_searchBluetoothDeviceByName`.
10. **Encryption.** Whether print payloads are ever encrypted (none was observed in strings; `libDexHelper` protects the app, not the printer link).
11. **`printerList.json` MQTT coverage.** Only B4 Pro carries `isSupportMqtt=true`; whether other models use MQTT through a different config path is unknown.

---

## Appendix A — key offsets

Offsets are byte offsets inside the named file (first occurrence unless noted).

**`libdatajar.so`**

| String | Offset |
|---|---|
| `Lcom/gengcon/www/jcprintersdk/data/NiimbotSppPacket;` | 0x19681f6 |
| `.../printer/NiimbotFrame;` | 0x1969241 |
| `.../canstant/Command;` | 0x1967db8 |
| `.../data/DataCheck;` | 0x1968135 |
| `.../util/UdpUtil;` | 0x196bc69 |
| `.../util/WifiSupport;` | 0x196bcca |
| `.../factory/connecttype/BluetoothConnHelper;` | 0x196831e |
| `.../factory/connecttype/BluetoothDeviceAttributes;` | 0x1968366 |
| `.../factory/connecttype/WiFiDeviceAttributes;` | 0x19683b4 |
| `.../heartbeatutil/HeartBeatConstant;` | 0x1968d0e |
| `.../printer/printtask/ProtocolV6PrinterTask;` | 0x196b38b |
| `00001101-0000-1000-8000-00805F9B34FB` | 0xc9c278 |
| `00002902-0000-1000-8000-00805F9B34FB` | 0xc9c29e |
| `MyBluetoothGattCallback.onCharacteristicChanged(` | 0xd5a51b |
| `mBluetoothGatt.writeCharacteristic() start ` | 0xe01130 |
| `setCharacteristicNotification` | 0xe30b34 |
| `mHead` / `mCmd` / `mLength` / `mData` / `mEnd` | 0x2b882e / 0xe01914 / 0x2ba918 / 0x2b622d / 0x2b754f |
| `getChecksum` / `parseHead` / `verifyData` | 0xdd6e15 / 0xd8ddd1 / 0x2f1934 |
| `createPacket` / `getPacket` | 0x27fd42 / 0x29b2af |
| `HEART_BEAT_DATA_LENGTH_17` | 0x194edc5 |
| `PRINT_START` | 0x19bd36d |
| `CONNECTED_NEW` / `CONNECTED_V3` | 0x193477d / 0x193478c |
| `sendPageData` / `sendLineData` / `sendPrintData` | 0x1a4146b / 0x1a41412 / 0x1a4150a |
| `sendCompressMode` / `sendCompressData` | 0x1a4127b / 0x1a41269 |
| `isSupportCommandCompress` / `isSupportImageCompress` | 0x1a1d760 / 0x1a1d7cf |
| `MiniLZO.java` / `Lcom/niimbot/printsdk/minilzo/Minilzo;` | 0xd591e3 / 0x19a0ca1 |
| `udp Receiving...` / `udp_data_report` / `udp_report_device_info` | 0xe4576e / 0xe45780 / 0xe0e874 |

**`libapp.so`**

| String | Offset |
|---|---|
| `com.niimbot.niimbot_connector/Method/Channel` | 0x1424f5 |
| `com.niimbot.niimbot_connector/Event/Channel` | 0x289374 |
| `wss://print.niimbot.com/graphql` | 0x19768d |
| `https://print.niimbot.com/graphql/` | 0x2d5bf3 |
| `wss://print.jc-test.cn/graphql` | 0x2a3111 |
| `/printer/configureMqttConnection` | 0x22ff7c |
| `/printer/querySessions` | 0x16b929 |
| `/printer/partialUpdateSession?id=` | 0x28a210 |
| `discoverWIFIPrinter` / `stopDiscoverWIFIPrinter` | 0x214774 / 0x21b1e3 |
| `connectWIFIPrinter` / `connectWifiPrinter` | 0x287659 / 0x1c345e |
| `wifiIPAddress` / `wifiPort` | 0x296868 / 0x2a3ea8 |
| `SocketConnectionState` | 0x1239b1 |
| `255.255.255.255` | 0x11f5ac |
| `========Flutter connectWifiPrinter=============ip: ` | 0x23f4ba |
| `========Flutter connectBluetoothPrinter=============name: ` | 0x25984c |
| `subscribingTopic` / `producingTopic` | 0xffa13 / 0x28b97a |
| `MqttSessionInfo` / `MqttSessionProperties` / `MqttPrinterHardware` | 0x284e7e / 0xd5238 / 0xf41fa |

---

## Appendix B — reproduction

All helper scripts live in `nb\analysis\`.

```powershell
cd C:\Users\hug0-l\AppData\Local\Temp\opencode\nb

# 1. Re-locate every string cited above
python analysis\offsets.py

# 2. Search any binary for a regex, with offsets
python analysis\search.py "NiimbotFrame|mHead|mCmd" libs\lib\arm64-v8a\libdatajar.so

# 3. Show raw context around a string
python ctx.py libs\lib\arm64-v8a\libdatajar.so "HEART_BEAT_DATA_LENGTH_17" 420 4

# 4. Verify the frame codec
python analysis\niimbot_frame.py --selftest

# 5. Decode a hex frame
python analysis\niimbot_frame.py 55551a01011aaaaa

# 6. Extract URLs/API paths from the Dart string dump
python analysis\extract_links.py text app_strings.txt
```

`analysis/jcprintersdk_strings.txt` contains the full `jcprintersdk` class-name inventory (394 entries) and `analysis/djar_upper_consts.txt` the filtered ALL_CAPS constant inventory (2,114 entries).

---

## Appendix C — references

- NIIMBOT Community Wiki, *Printers protocol*: https://printers.niim.blue/interfacing/proto/
- hass-niimbot, *protocol.md*: https://github.com/eigger/hass-niimbot/blob/master/docs/protocol.md
- niimbluelib / niimblue: https://github.com/MultiMote/niimbluelib , https://github.com/MultiMote/niimblue

Public references were used only to cross-check names and layouts; every offset and string in this report comes from the supplied APK evidence.
