# NIIMBOT Wi-Fi transport and constants recovery

**Target:** `com.gengcon.android.jccloudprinter` v6.7.2 (XAPK, arm64-v8a)
**Workspace:** `C:\Users\hug0-l\AppData\Local\Temp\opencode\nb`
**Date:** 2026-12-14
**Context:** authorized interoperability research on the researcher's own hardware. Evidence was read-only; this report is the only artifact written.

---

## 0. Summary

| Question | Answer | Confidence |
|---|---|---|
| How are Wi-Fi printers discovered? | Custom UDP in the Java SDK (`UdpUtil`), `DatagramSocket`/`MulticastSocket` + `MulticastLock` | **[I]** |
| UDP discovery port | **Not recoverable from strings.** No port literal exists in either string table | **[?]** |
| Discovery payload magic | **None recovered as a string.** Payload is built at runtime (`udp_data_report`, `udp_report_device_info`, `wifi data. size:`) | **[?]** |
| TCP data port | **Not recoverable from strings.** It is the runtime field `wifiPort` (`getWifiPort`/`setWifiPort`), most likely reported by the printer | **[?]** |
| Data transport | TCP `Socket` to `wifiIPAddress:wifiPort`, carrying the normal NIIMBOT frame protocol with a Wi-Fi-specific header/tail | **[I]** |
| mDNS / NSD service type | **None for the printer.** All `NsdManager`/`discoverServices` strings trace to Facebook's `DeviceRequestsHelper` | **[V]** absence |
| WebSocket path | **None for the printer link.** Only the GraphQL cloud endpoints (`/graphql`) | **[V]** |
| SSID/password/encryption fields | Recovered (`wifiName*`, `wifiSSID`, `wifiPassWord`, `wifi_iv`, `wifiNameKey`, `wifiNameV`, `tempSk`) | **[V]** |
| Wi-Fi configuration commands | `0xA1` set → `0xB1`; `0xA2` get → `0xB2` (names locally, IDs from public docs) | **[I]** |
| Wi-Fi printer models | B21 C2W / C3W / L2W family (`b21wifi` package) plus B4 Pro / MP3K_W / K3_W in the bundled catalog | **[V]** |

**Bottom line:** the numeric UDP/TCP ports are **not statically present in the supplied evidence**. They are integer constants in the DexVMP-virtualized Java code or runtime data received from the printer, and the only reliable way to recover them is a LAN capture (or a runtime hook) on the researcher's own hardware. The evidence does pin down the *transport model*, the *socket APIs*, the *Wi-Fi framing constants*, and the *credential fields*.

**Confidence tags used throughout**

- **[V]** verified - the exact string/value appears at the cited offset in the cited file (or a public source states it verbatim).
- **[I]** inferred - a conclusion drawn from names, structure or permissions, not directly observable.
- **[?]** unknown - not recoverable from the supplied evidence.

---

## 1. Evidence and method

| Evidence | What it is | Role |
|---|---|---|
| `libs\lib\arm64-v8a\libdatajar.so` (38,538,576 B) | SecNeo data jar. Malformed ELF wrapper whose `PT_LOAD` payload holds the **plaintext DEX string pool** of the DexVMP-protected Java code | Java SDK class/field/method/constant **names** |
| `libs\lib\arm64-v8a\libapp.so` (35,605,440 B) | Flutter Dart AOT snapshot | Dart symbols, class paths, log literals |
| `app_strings.txt` | ASCII string dump of `libapp.so` (offset-ordered) | Dart string triage |
| `xapk\base\apktool\AndroidManifest.xml`, `assets\` | Decoded manifest and bundled assets | Permissions, activities, config JSON |
| `analysis\printerList.json` | Bundled 80-model printer catalog | Wi-Fi/MQTT model capabilities |
| `analysis\protocol.md` | Prior protocol report | Frame format, command names |
| Public wiki (`printers.niim.blue`) | NIIMBOT community documentation | Cross-check of command IDs |

**Method:** extract every printable run from each binary with its byte offset, then match exact strings and bounded numeric tokens. Numeric candidates were checked with digit/dot boundaries and every hit was traced back to its surrounding identifier to reject substrings such as `ARGB_8888` or `access$9100`. Class descriptors carry a leading DEX ULEB128 length byte, so their offsets are reported at the first character of the descriptor (`L...`).

**Why values are missing:** the Java SDK's code is virtualized by DexVMP. The DEX *string pool* survives in `libdatajar.so`, so names are recoverable, but DEX *code items* (integer literals, opcode operands) do not survive as plaintext. Dart integer constants live in the AOT object pool, not in the string table. This is the same limitation documented in `protocol.md` §1.

---

## 2. Transport model

### 2.1 Reconstructed flow

```
                   ① Provisioning (BLE/SPP link)
   App  ── SET_PRINTER_WIFI_NAME_AND_PASSWORD (0xA1) ──▶  Printer
        ◀─ 0xB1 success/fail ──
   (printer joins the LAN; credentials stored/encrypted by the printer)

                   ② Discovery (LAN)
   App  ── UDP via UdpUtil ──▶ broadcast / multicast (target address ?)
        ◀─ announcement / reply: device info (IP, port, name, model, SN) ──
   (DatagramSocket / MulticastSocket, MulticastLock, "udp Receiving...")

                   ③ Connect (LAN)
   App  ── TCP Socket ──▶ wifiIPAddress : wifiPort
   (java.net.Socket, InetSocketAddress, setSoTimeout,
    SocketConnectionState, "socket:ip      port   ")

                   ④ Data
   App  ── NIIMBOT frames (55 55 | cmd | len | data | bcc | AA AA) ──▶ Printer
   (Wi-Fi-specific wrapper: FRAME_HEADER_WIFI / FRAME_HEADER_TAIL_WIFI,
    tuned by wifiMaxSendPacketSize / wifiSendInterval)
```

Steps ① is first-time setup; ②-④ form the normal path (② is also used right after provisioning). The app also has an "out-net" mode (`WiFiOutNetManager`, `OutNetParameter`, `use_tcp_ssl`) where a printer reaches the app through the NIIMBOT cloud instead of the LAN; that path is MQTT/GraphQL on the printer↔cloud side and is out of scope here.

### 2.2 Evidence per step

**Provisioning**

- `DeviceConfigureWifiActivity` (`libdatajar.so` 0xcbc28a file name; descriptor block 0xd3a6c7...), `DeviceWifiInfoActivity` (0xcbc720), `JCWifiService$configWifi$2$1` (synthetic lambda), `WifiConfigureParameter` bean (0x1967a89). **[V]**
- Command names: `SET_PRINTER_WIFI_NAME_AND_PASSWORD_HEADER` (0x19c9e5d), `..._SUCCESS` (0x19c9e88), `..._FAIL` (0x19c9e34). **[V]**
- `GET_PRINTER_CONFIGURATION_WIFI` (0x194cfbe) and `GET_PRINTER_CONFIGURATION_WIFI_HEADER` (0x194cfde). **[V]**
- Credential/encryption fields: `wifiName`, `wifiSSID`, `wifiPassWord`, `wifi_iv`, `wifiNameKey`, `wifiNameV`, `wifiNameValue`, `tempSk`/`getTempSK`/`setTempSk`, `wifiNameError`, `wifiValueError`. See §3.5. **[V]**
- Dart: `WifiConfigStep`, `WifiConfigState`, `WifiConfigReturnMode`, `WifiConfigFailureType`, `WifiUpgradeErrorCode`, `configWifi`, `configWiFi`, `_connectWifi@2469298678`, `_checkWifiAvailable@2395513773`, `_initWifiName@2395513773`, `_maxWifiCharLength@2395513773`. **[V]**

**Discovery**

- `Lcom/gengcon/www/jcprintersdk/util/UdpUtil;` (0x196bc69) and `UdpUtil$1;` (0x196bc3a), `UdpUtil.java` (0x19db21d). **[V]**
- `Ljava/net/DatagramSocket;` (0x22a426), `Ljava/net/MulticastSocket;` (0x19a5aa8), `java.net.DatagramSocket` (0xdf83a1). **[V]**
- `udp Receiving...` (0xe4576e), `udp_data_report` (0xe45780), `udp_report_device_info` (0xe45791), `wifi data. size:` (0xe4c2f4). **[V]**
- `Landroid/net/wifi/WifiManager$MulticastLock;` (0x195a885), `createMulticastLock` (0x1a034ab), `val$finalMulticastLock` (0x1a51970). **[V]**
- Manifest: `CHANGE_WIFI_MULTICAST_STATE`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_STATE`, `ACCESS_FINE_LOCATION`. **[V]**
- Dart: `discoverWIFIPrinter` (libapp 0x214774), `stopDiscoverWIFIPrinter` (0x21b1e3), `discoverWifiPrinterFinished` (0x21af11), `handleFoundWifiPrinter` (0x20b271), `foundWifiPrinter` (0x17d831), `nearbyWifiDevices` (0x1710a3), `_searchWifiDevice@2395513773` (0x11e7c5). **[V]**
- Dart literal `255.255.255.255` (libapp 0x11f5ac). It is **not** present in `libdatajar.so`. **[V]**

**Connect**

- `java.net.Socket` descriptor (0x22a459), `InetSocketAddress` (0xd499be), `SocketTimeoutException` (0xd49ac8 / 0x19a5b6b), `getPort` (0x29bfcb), `setSoTimeout` (0xe38226), `getSocketTimeout` (0xde48a9), `setSocketTimeout` (0xe38249), `getLocalPort` (0x296ff9), `setTcpNoDelay` (0x1a48da7). **[V]**
- Log format `socket:ip      port   ` (0x1a553b8) and `port is not int` (0xe1f729). **[V]**
- Beans/methods: `WifiPrinter` (0x1967b34), `getWifiPrinter` (0x1a172bf), `getWifiIP` (0xde791b), `setWifiIP` (0xe39d88), `getWifiPort` (0xde7a7a), `setWifiPort` (0xe39dbb), `scanWifiPrinter` (0x1a3fdfa), `openWifiPrinters` (0x1a380a2), `isOpenWifi` (0x1a1d208). **[V]**
- Dart: `wifiIPAddress` (0x296868), `wifiIpAddress` (0x29fdd9), `wifiPort` (0x2a3ea8), `SocketConnectionState` (0x1239b1), `connectWIFIPrinter` (0x287659), `connectWifiPrinter` (0x27ed99), `connectWifiPrinterWithRetry` (0x1d1d72), `_connectWifiPrinterWithRetry@2372066356` (0x1c345d), `_buildWifiPrinterFromFoundEvent@2469298678` (0x1bf65b), `_isWifiPrinterAvailable@2469298678` (0x13d161). **[V]**
- Log literal `========Flutter connectWifiPrinter=============ip: ` (libapp 0x23f4ba) - the port is not logged. **[V]**

**Data**

- `FRAME_HEADER_WIFI` (0x19488ab), `FRAME_HEADER_TAIL_WIFI` (0x1948893). **[V]**
- `wifiMaxSendPacketSize` (0x1a52a0d), `wifiSendInterval` (0x1a52a3c), `resloveWifiPacketSizeAndInterval` (0x1a3e8ee). **[V]**
- `SOCKET_CONNECT_TIMEOUT` (0x19ca857), `SOCKET_READ_TIMEOUT` (0x19ca86f), `SOCKET_TIMEOUT` (0x19ca884), `SOCKET_WRITE_TIMEOUT` (0x19ca894), `SOCKET_CLOSE` (0x19ca849), `NET_TCP_CONN` (0xd5aab3), `NET_TCP_DISCONNECT` (0xd5aac1). **[V]**
- Manifest `android:usesCleartextTraffic="true"` and a network-security-config with cleartext permitted by default. **[V]**

---

## 3. Recovered inventory

### 3.1 Port numbers and numeric constants

**Result: no UDP or TCP port literal was recovered.** Every candidate number in both string tables was a substring of an unrelated identifier.

Exhaustive bounded-token scan (digit/dot boundaries on both sides) over a candidate set of 30 common printer/network ports
(`80, 443, 1883, 1884, 3000, 3001, 4000, 5000, 5555, 6000, 6666, 7000, 7777, 8000, 8080, 8443, 8883, 8888, 8899, 9000, 9001, 9090, 9100, 9999, 10000, 12345, 18000, 50000, 55555, 60000`)
returned only the following non-random hits, all false positives:

| Hit | Offset | Actual surrounding string | Verdict |
|---|---|---|---|
| `8888` | `libdatajar.so` 0x1812c7, 0x185538, 0x18aef1, 0x235c02, 0x236f95, 0x26215e, 0x28ab9e, 0xca1398, 0xd60c0a, 0x1926f0d | `...RGBA_8888`, `ARGB_8888`, `PREFER_ARGB_8888`, `getArgb8888-...` | bitmap format |
| `8888` | `libapp.so` 0x26ccb1 | `bgra8888` | pixel format |
| `9100` | `libdatajar.so` 0x261794 | `access$9100` | synthetic accessor |
| `9100` | `libapp.so` 0xbcbb2 | `FFFF9100` (color/hash fragment) | not a number |
| `3000`, `4000`, `5000`, `6000`, `7000`, `8000`, `9000`, `18000`, `50000` | `libdatajar.so` 0x25fd0a-0x261794 | `access$NNNN` synthetic accessor names | compiler-generated |
| `3000` | `libdatajar.so` 0x23fa68 | `SM-A3000` (Samsung model list) | model name |
| `9999`, `6666`, `7777`, `5555` | `libdatajar.so` 0x1ed9xxx | high-entropy encrypted DEX region, dot-padded | not strings |
| `10000` | `libdatajar.so` 0xd622b0 | `PartNumberMarkerOutOfRange: 10000` | message text |

**Where the port actually lives instead:**

| Item | Evidence | Confidence |
|---|---|---|
| `wifiPort` field | `libdatajar.so` 0xe4c373; `getWifiPort` 0xde7a7a; `setWifiPort` 0xe39dbb; `libapp.so` 0x2a3ea8 | **[V]** name |
| `wifiIP` field | `libdatajar.so` 0xe4c313; `getWifiIP` 0xde791b; `setWifiIP` 0xe39d88; `libapp.so` `wifiIPAddress` 0x296868 / `wifiIpAddress` 0x29fdd9 | **[V]** name |
| Port is a value of the discovered/configured printer, not an APK constant | `WifiPrinter` / `WifiModuleResult` beans carry IP+port; `_buildWifiPrinterFromFoundEvent` builds the model from a native event; `socket:ip      port   ` log | **[I]** |
| Port could be parsed from a UDP announcement or a `0xB2` response | `udp_report_device_info`, `GET_WIFI_MODEL_INFO_HEAD`, `WifiModuleResult` | **[?]** |

No `UDP_PORT`, `TCP_PORT`, `WIFI_PORT`, `getUdpPort`, `getTcpPort` or similar constant name exists in the DEX string pool.

### 3.2 Discovery payload magic

No magic string was found. Searches for `_niimbot`, `_printer`, `NIIMBOT_`, `JC_WIFI` and similar payload-like literals returned only icon/package names.

What does exist are the names of the code that builds and consumes the payload:

| String | Offset |
|---|---|
| `udp Receiving...` | 0xe4576e |
| `udp_data_report` | 0xe45780 |
| `udp_report_device_info` | 0xe45791 |
| `wifi data. size:` | 0xe4c2f4 |
| `UdpUtil` / `UdpUtil.java` | 0x19db214 / 0x19db21d |

**Interpretation [I]:** the discovery datagram is assembled at runtime, probably from a binary struct or JSON containing device info (the bean exposes `wifiIP`, `wifiPort`, `wifiName`, `wifiAddress`, plus an RSSI callback `wifiRssiCallback` / `OnWifiRssi`). The receiver logs the payload size (`wifi data. size:`). Its exact bytes cannot be recovered statically.

### 3.3 mDNS / NSD service types

**None for the printer [V].** A direct scan of both binaries found:

- `._tcp` only at `libdatajar.so` 0xd96369, inside `_fb._tcp` (Facebook SDK).
- `NsdManager` / `NsdServiceInfo` / `discoverServices` / `registerService` / `resolveService` at `libdatajar.so` 0x1b8238, 0xcdbd40-0xcdbd9f, 0xd2b9c0, 0xdc7130, 0xe2577a, 0xe46b43, 0x2d943c, 0xe28ce0, 0x1a3e973.

The NSD strings are shared-library/framework names; the concrete NSD client is Facebook's `com.facebook.devicerequests.internal.DeviceRequestsHelper$startAdvertisementServiceImpl$nsdRegistrationListener$1` (0xd2b9c0 block). No `_ipp`, `_pdl-datastream`, `_printer._tcp`, `_niimbot._tcp`, `_scanner._tcp` or `_http._tcp` service string exists anywhere.

### 3.4 WebSocket paths

**None for the printer link [V].** The only WebSocket endpoints are the NIIMBOT cloud GraphQL links from `protocol.md`:

| String | `libapp.so` offset |
|---|---|
| `wss://print.niimbot.com/graphql` | 0x19768d |
| `wss://print.jc-test.cn/graphql` | 0x2a3111 |
| `IOWebSocketChannel` | 0x1e3ebe |
| `Sec-WebSocket-Key` / `Sec-WebSocket-Accept` | 0xb76f7 / 0x169c0f |

There is no `ws://` literal, no printer-side path, and no WebSocket API in the Java SDK's Wi-Fi surface. The earlier note in `cross_platform_plan.md` that the Wi-Fi link is a "nety WebSocket" is **not supported** by the strings: those symbols belong to the GraphQL client. The local TCP evidence (`java.net.Socket`, `InetSocketAddress`, `wifiPort`, `setSoTimeout`) points to a plain TCP stream. **[I]**

### 3.5 SSID / password / encryption fields

All from the DEX string pool of `libdatajar.so` unless noted.

| Field | Offset | Remarks |
|---|---|---|
| `wifiName` | 0xe4c31b | SSID field; `getWifiName` 0xde7a2d, `setWifiName` 0xe39d93 |
| `wifiSSID` | 0xe4c38f | alternate SSID field; also log ` wifiSSID=` at 0xc90f46 |
| `wifiPassWord` | 0x1a52a2e | password field (capital W); log `, wifiPassword: ` at 0xc99d14 |
| `wifiNameKey` | 0xe4c334 | credential map key |
| `wifiNameV` | 0xe4c341 | credential value |
| `wifiNameValue` | 0xe4c34c | credential value |
| `wifi_iv` | 0xe4c3d4 | AES-style IV for credential encryption |
| `wifiNameError` / `wifiValueError` | 0xe4c325 / 0xe4c399 | validation errors |
| `wifi_name_error` / `wifi_name_key` / `wifi_name_v` / `wifi_name_value` / `wifi_value_error` | 0xe4c3dc... | snake_case duplicates |
| `tempSk` / `getTempSK` / `setTempSk` | 0xc998ab / 0xde5abb / 0xe38c6b | temporary session key |
| `wifi_info` | 0xe4c3c9 | info bean/key |
| `wifi_config_ll` / `wifi_config_tv` | 0xe4c3a9 / 0xe4c3b9 | provisioning layout views (LinearLayout / TextView) |
| `$wifiPassword` | 0xc93500 | Kotlin synthetic accessor next to `$wifiConfig`, `$wifiConfigLL`, `$wifiConfigTv`, `$wifiName` |
| `wifi未连接` ("wifi not connected") | 0xe4c42d | connection state |

**Interpretation [I]:** the printer Wi-Fi credentials are not sent in clear. A key/value pair, an IV and a temporary session key are involved (`WifiConfigureParameter` → `0xA1`). The exact cipher is in virtualized code **[?]**.

Dart-side duplicates: `wifiName` (libapp 0x2d55d6), `wifiPassWord` (0x11725a), plus UI/validation helpers `get:_maxWifiCharLength@2395513773` (0xeb4db), `normalizePlatformSsid` (0xf2a54), `currentWifiSsid` (0xf967d), `requestWifiSsid` (0x1cbf4d), `configuredWiFiName` (0x248611), `updatePrinterWifiName` (0x111a5b), `_redactFixedKeysAndWifiPayloads@3873388276` (0xec61d), `redactWifiPayload` (0x1a8d50).

### 3.6 Socket / timeout API surface

`libdatajar.so`:

| String | Offset |
|---|---|
| `Ljava/net/DatagramSocket;` | 0x22a426 |
| `Ljava/net/InetSocketAddress;` | 0xd499be |
| `Ljava/net/MulticastSocket;` | 0x19a5aa8 |
| `Ljava/net/Socket;` | 0x22a459 |
| `Ljava/net/SocketTimeoutException;` | 0xd49ac8 |
| `getPort` | 0x29bfcb |
| `getLocalPort` | 0x296ff9 |
| `setSoTimeout` | 0xe38226 |
| `getSocketTimeout` / `setSocketTimeout` | 0xde48a9 / 0xe38249 |
| `setTcpNoDelay` | 0x1a48da7 |
| `isMulticastAddress` | 0x1a1d09d |
| `Landroid/net/wifi/WifiManager$MulticastLock;` | 0x195a885 |
| `createMulticastLock` | 0x1a034ab |
| `val$finalMulticastLock` | 0x1a51970 |

Note: `setBroadcast` does **not** exist as a standalone method name (the only match is `setBroadcastTime` at 0xe3071c). There is also no `getBroadcastAddress` and no numeric broadcast/multicast address literal in `libdatajar.so`. How the UDP target address is obtained (DHCP broadcast address, multicast group, or simply listening for printer announcements) is **[?]**.

### 3.7 Wi-Fi frame and command constants

| Constant | Offset | Meaning |
|---|---|---|
| `FRAME_HEADER_WIFI` | 0x19488ab | Wi-Fi transport frame header |
| `FRAME_HEADER_TAIL_WIFI` | 0x1948893 | Wi-Fi transport frame tail |
| `GET_WIFI_MODEL_INFO_HEAD` | 0x194d433 | query Wi-Fi module info |
| `SET_WIFI_OTA_HEAD` | 0x19ca1aa | Wi-Fi module OTA |
| `GET_PRINTER_CONFIGURATION_WIFI` | 0x194cfbe | `0xA2` request name |
| `GET_PRINTER_CONFIGURATION_WIFI_HEADER` | 0x194cfde | `0xB2` response header name |
| `SET_PRINTER_WIFI_NAME_AND_PASSWORD_HEADER` | 0x19c9e5d | `0xA1` request name |
| `SET_PRINTER_WIFI_NAME_AND_PASSWORD_SUCCESS` | 0x19c9e88 | `0xB1` success |
| `SET_PRINTER_WIFI_NAME_AND_PASSWORD_FAIL` | 0x19c9e34 | `0xB1` failure |
| `wifiMaxSendPacketSize` | 0x1a52a0d | TCP chunk size |
| `wifiSendInterval` | 0x1a52a3c | TCP chunk pacing |
| `resloveWifiPacketSizeAndInterval` | 0x1a3e8ee | negotiates the two above |
| `SOCKET_CONNECT_TIMEOUT` / `SOCKET_READ_TIMEOUT` / `SOCKET_WRITE_TIMEOUT` / `SOCKET_TIMEOUT` / `SOCKET_CLOSE` | 0x19ca857 / 0x19ca86f / 0x19ca894 / 0x19ca884 / 0x19ca849 | socket error codes |
| `NET_TCP_CONN` / `NET_TCP_DISCONNECT` | 0xd5aab3 / 0xd5aac1 | TCP state events |

The public wiki documents the same Wi-Fi configuration commands (`0xA1` → `0xB1`, `0xA2` → `0xB2`) but **not** the Wi-Fi discovery or data ports.

### 3.8 Java classes and models

| Class / file | Offset |
|---|---|
| `util/UdpUtil` | 0x196bc69 |
| `util/WifiSupport` | 0x196bcca |
| `bean/WifiPrinter` | 0x1967b34 |
| `bean/WifiConfigureParameter` | 0x1967a89 |
| `bean/WifiModuleResult` | 0x1967afe |
| `bean/WifiModuleOTAResult` | 0x1967ac5 |
| `bean/WifiResult` | 0x1967b65 |
| `bean/OnWifiModuleUpdateStatus` | 0x1966ff6 |
| `bean/OnWifiRssi` | 0x1967034 |
| `factory/connecttype/WiFiDeviceAttributes` | 0x19683b4 |
| `factory/printerfactory/b21factory/AbstractB21WiFiFactory` | 0x1968aa9 |
| `printer/b21wifi/b21c2w/B21C2WPrintTask` | 0x1969df8 |
| `printer/b21wifi/b21c3w/B21C3WPrintTask` | 0x1969edd |
| `printer/b21wifi/b21l2w/B21L2WPrintTask` | 0x1969fc2 |
| `com.gengcon.connect.wifi.JCWifiService` | 0xd3a212 |
| `com.gengcon.connect.wifi.NiimbotWifiDevice` | 0xd3a23c |
| `JCWifiService.kt` | 0xcd43c4 |
| `NiimbotWifiDevice.kt` | 0xd5c435 |
| `WifiConnectionProxyManager.kt` | 0x19e4bf1 |
| `WifiPrinter.java` | 0x19e4cae |
| `WifiConfigureParameter.java` | 0x19e4bd4 |
| `WifiModuleResult.java` | 0x19e4c97 |
| `WifiResult.java` | 0x19e4cc0 |
| `WifiSupport.java` | 0x19e4cd1 |
| `WiFiDeviceAttributes.java` | 0x19e09cf |

`JCWifiService` method names visible through synthetic lambda classes: `connect` (0xdb8851), `autoSearch` (0xdb87e5, 0xdb881a), `directConnect` (0xdb8883), `configWifi`. **This is the clearest structural evidence for the model: auto-search (UDP) → direct connect (TCP) → config (provisioning).** **[V]** names, **[I]** roles.

### 3.9 Dart-side symbols (`libapp.so`)

| Symbol | Offset |
|---|---|
| `discoverWIFIPrinter` / `stopDiscoverWIFIPrinter` | 0x214774 / 0x21b1e3 |
| `discoverWifiPrinterFinished` | 0x21af11 |
| `handleDiscoverWifiPrinterFinished` | 0x233ffc |
| `handleFoundWifiPrinter` / `foundWifiPrinter` | 0x20b271 / 0x17d831 |
| `nearbyWifiDevices` | 0x1710a3 |
| `_searchWifiDevice@2395513773` | 0x11e7c5 |
| `connectWIFIPrinter` / `connectWifiPrinter` | 0x287659 / 0x27ed99 |
| `connectWifiPrinterWithRetry` / `_connectWifiPrinterWithRetry@2372066356` | 0x1d1d72 / 0x1c345d |
| `_buildWifiPrinterFromFoundEvent@2469298678` | 0x1bf65b |
| `_isWifiPrinterAvailable@2469298678` | 0x13d161 |
| `wifiIPAddress` / `wifiIpAddress` / `wifiPort` | 0x296868 / 0x29fdd9 / 0x2a3ea8 |
| `SocketConnectionState` | 0x1239b1 |
| `NiimbotWIFIPrinter` | 0x29f8d9 |
| `WifiConnectionStrategy` | 0x237b3c |
| `package:nety/models/niimbot_wifi_printer.dart` | 0x24ed32 |
| `package:niimbot_connector/services/connection/wifi_connection_strategy.dart` | 0x2d04fa |
| `package:niimbot_connector/utils/auto_reconnect/wifi_auto_reconnect_strategy.dart` | 0xfc54f |
| `package:niimbot_connector/utils/wifi_info_util.dart` | 0x10dc86 |
| `package:niimbot_connector/utils/wifi_out_net_manager.dart` | 0x14c3d0 |
| `255.255.255.255` | 0x11f5ac |
| `RawDatagramSocket` / `InternetAddress` / `Socket_GetPort` | 0x26ec1d / 0x2b53e3 / 0x1963b7 |
| `========Flutter connectWifiPrinter=============ip: ` | 0x23f4ba |

No Dart symbol contains a port number, and there is no Dart-side `udp`/`UDP` string at all. The UDP logic is in the Java SDK; Dart only consumes found-device events. **[I]**

### 3.10 Triage: strings that look Wi-Fi-related but are not transport

| Group | Examples (offset) | Why it is unrelated |
|---|---|---|
| Wi-Fi QR label printing | `WIFI:T:<redacted>` (0xd88b9d), `WIFI:T:...` regex (0xd88b47), `wifiLabels` (0x1a529ee), `wifiLables json: ` (0x1a529fa), `saveWifiLabels`, `home_rfid_wifi_code_event`, `wifi-code-print` | Generates/prints Wi-Fi credential QR labels |
| Phone Wi-Fi utilities | `collect wifi`, `scan wifi list`, `strongest wifi: ` (0xe3f4bd), `use connect wifi, ssid: ` (0xe483ec), `connectingWifi:` (0xdbd5fe), `getWifiGatewayIp error!` (0x1a17283) | The *phone's* Wi-Fi state during provisioning |
| Android framework | `WifiP2pManager`, `WifiLockManager`, `ExoPlayer:WifiLockManager`, `android.settings.WIFI_SETTINGS` (0xda331a) | Platform / media libraries |
| Cloud / out-net | `use_tcp_ssl` (0xe487cd), `setUseTcpSsl` (0xe39736), `changeLocalTcpSslState` (0xdae56a), `TcpManager`, `TcpReporter`, `NET_TCP_LOGIN/REGISTER/REPORT` | Cloud reporting channel, not the printer socket |
| SIS (server IP selection) | `sis_ips`, `last_good_sis_address`, `report_sis_urls`, `sisReport ,close udpsocket error:` (0xe3ba27) | Cloud endpoint selection; the UDP socket here is not printer discovery |

---

## 4. Public documentation cross-check

| Source | What it documents | Wi-Fi port? |
|---|---|---|
| NIIMBOT Community Wiki, *Printers protocol* (`printers.niim.blue/interfacing/proto/`) | Frame layout; `0xA1` SetPrinterConfigurationWifi → `0xB1`; `0xA2` GetPrinterConfigurationWifi → `0xB2` | **No** |
| NIIMBOT Community Wiki, *Setting up a connection* (`/interfacing/connecting/`) | BLE, Bluetooth Classic SPP, USB serial only | **No** |
| NIIMBOT Community Wiki, *NIIMBOT cloud api* (`/other/niimbot-cloud/`) | Cloud REST endpoints on `print.niimbot.com` | **No** |
| `niimbluelib` / `niimblue` (MultiMote) | BLE protocol library | **No** |
| `hass-niimbot` | Home Assistant BLE integration | **No** |

The public protocol page confirms the command IDs but says nothing about the Wi-Fi discovery or data ports. The `0xA1/0xA2` names in the local DEX pool match the public names exactly, which raises confidence in that part of the model.

---

## 5. Open questions

1. **UDP discovery port** - not in strings **[?]**.
2. **UDP target address** - broadcast `255.255.255.255`, subnet broadcast computed at runtime, or multicast group? No literal exists in the Java SDK **[?]**. The Dart literal at 0x11f5ac may belong to another package.
3. **Discovery request/response payload** - binary or JSON, magic, field order **[?]**.
4. **TCP `wifiPort`** - a fixed SDK default or a value reported by the printer? **[?]** The bean design favors "reported by the printer", but this is unverified.
5. **Wi-Fi frame wrapper** - what `FRAME_HEADER_WIFI`/`FRAME_HEADER_TAIL_WIFI` add around the standard `55 55 ... AA AA` frame **[?]**.
6. **Credential cipher** - algorithm behind `wifi_iv` / `tempSk` **[?]**.
7. **Authentication** - the TCP link appears plaintext (cleartext traffic allowed); whether the printer requires any handshake beyond `Connect (0xC1)` **[?]**.
8. **AP mode** - `isOpenWifi`/`openWifi` may mean the printer exposes an open hotspot; unconfirmed **[?]**.

---

## 6. Next-step plan

### Phase A - passive capture on the LAN (printer available)

Isolate the phone and printer on a dedicated AP, capture with Wireshark/`tshark` on the AP or a mirror port, then open the Wi-Fi device page in the app.

```powershell
# capture
tshark -i "Wi-Fi" -f "udp or tcp" -w analysis\out\niimbot-lan.pcapng

# UDP conversations (port + payload)
tshark -r analysis\out\niimbot-lan.pcapng -Y "udp" -T fields `
  -e frame.number -e ip.src -e ip.dst -e udp.srcport -e udp.dstport -e data.data

# TCP SYNs (which port does the app connect to?)
tshark -r analysis\out\niimbot-lan.pcapng -Y "tcp.flags.syn==1 && tcp.flags.ack==0" -T fields `
  -e frame.number -e ip.src -e ip.dst -e tcp.dstport
```

Expected result: the UDP discovery port and payload, then the TCP port used for the print session. Verify by replaying the discovery datagram with a small Python script and observing the printer's reply.

### Phase B - capture without the printer

Install the app on an owned Android device/emulator and trigger discovery. Even with no printer present the app may send a discovery probe.

```powershell
adb shell pm clear com.gengcon.android.jccloudprinter   # optional reset
# root device:
adb shell tcpdump -i any -s 0 -w /sdcard/wifi.pcap "udp or tcp"
# no-root alternative: PCAPdroid (VPN capture) filtered to the app
adb pull /sdcard/wifi.pcap analysis\out\wifi.pcap
```

### Phase C - runtime hook (own device, no protection bypass)

Hook the standard `java.net` classes (not the protected SDK code) with Frida and log every constructor/send/receive. This stays within "do not bypass any protection": it observes public runtime APIs.

```javascript
Java.perform(function () {
  ['java.net.DatagramSocket', 'java.net.MulticastSocket',
   'java.net.Socket', 'java.net.InetSocketAddress'].forEach(function (name) {
    var C = Java.use(name);
    C.$init.overloads.forEach(function (o) {
      o.implementation = function () {
        var r = o.apply(this, arguments);
        console.log('[ctor] ' + name + '(' + Array.prototype.join.call(arguments, ', ') + ')');
        return r;
      };
    });
  });
  var DS = Java.use('java.net.DatagramSocket');
  DS.send.overloads.forEach(function (o) {
    o.implementation = function (p) {
      try {
        var b = p.getData(); var off = p.getOffset(); var len = p.getLength();
        var out = [];
        for (var i = 0; i < len; i++) { out.push(('0' + (b[off + i] & 0xff).toString(16)).slice(-2)); }
        console.log('[udp send] -> ' + p.getAddress() + ':' + p.getPort() + ' ' + out.join(''));
      } catch (e) {}
      return o.apply(this, arguments);
    };
  });
});
```

Run with `frida -U -f com.gengcon.android.jccloudprinter -l wifi_hook.js`.

### Phase D - printer AP mode / port scan (own hardware)

If the printer exposes its own hotspot, join it and scan the gateway.

```powershell
ipconfig                     # note Default Gateway
arp -a
nmap -Pn -p- <gateway-ip>     # authorized, own device
```

Any open port is a candidate for `wifiPort`; confirm it speaks the NIIMBOT frame protocol by sending `03 55 55 C1 01 01 C1 AA AA` and checking for a `55 55 C2 ...` response.

### Phase E - provisioning capture

While adding the printer over BLE, capture the `0xA1` payload to confirm the credential encoding (`wifiNameKey`, `wifi_iv`, `tempSk`) and the `0xB1` result. The frame codec already exists in `analysis\niimbot_frame.py`.

### Phase F - static follow-up (optional)

- Acquire the Dart SDK matching the app and run `blutter` on `libapp.so` to map `_connectWifiPrinterWithRetry` and inspect the `Socket.connect` call site for a default port.
- If a firmware image for the printer is obtained, search its network stack for the UDP/TCP port constants.
- Neither step is required if Phase A succeeds.

---

## 7. Reproduction

All commands run from `C:\Users\hug0-l\AppData\Local\Temp\opencode\nb`.

```powershell
# 1. Wi-Fi keyword sweep on the DEX string pool
python scan.py libs\lib\arm64-v8a\libdatajar.so "wifiPort,UdpUtil,DatagramSocket,MulticastSocket,setSoTimeout"

# 2. Exact offset of a string
python ctx.py libs\lib\arm64-v8a\libdatajar.so "FRAME_HEADER_WIFI" 120 1

# 3. Bounded numeric-token scan (ports) - inline, no extra files
@'
import re
cands = [str(x) for x in [80,443,1883,3000,4000,5000,6666,7777,8000,8080,8888,9000,9100,9999,10000,12345,50000]]
for p in [r'libs\lib\arm64-v8a\libdatajar.so', r'libs\lib\arm64-v8a\libapp.so']:
    d = open(p, 'rb').read()
    print('==', p)
    for num in cands:
        nb = num.encode(); start = 0
        while True:
            i = d.find(nb, start)
            if i < 0: break
            before, after = d[i-1:i], d[i+len(nb):i+len(nb)+1]
            if not (before.isdigit() or before == b'.') and not (after.isdigit() or after == b'.'):
                print(num, hex(i))
            start = i + 1
'@ | python -

# 4. mDNS/NSD check
python ctx.py libs\lib\arm64-v8a\libdatajar.so "NsdManager" 160 2

# 5. Dart symbol check
python ctx.py libs\lib\arm64-v8a\libapp.so "wifiPort" 260 2
```

---

## 8. Limitations

- `libdatajar.so` exposes the DEX **string pool** only. Integer constants and opcode operands are inside DexVMP-virtualized code and are not recoverable statically here.
- Dart AOT integer constants are not strings; without a Dart AOT disassembler they cannot be attributed.
- The printer hardware was not available in this workspace, so no live capture could be taken.
- Offsets are valid for the exact files in this workspace (v6.7.2 arm64-v8a XAPK); they will shift in other builds.
- No protection was bypassed. Only plaintext metadata shipped in the APK was read.
