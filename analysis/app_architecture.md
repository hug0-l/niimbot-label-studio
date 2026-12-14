# NIIMBOT Android app v6.7.2 - Architecture and Network/Cloud Map

**Target:** `com.gengcon.android.jccloudprinter` (NIIMBOT), versionName **6.7.2**, versionCode **612082025**
**Artifact:** XAPK = base APK + `config.arm64_v8a` + `config.mdpi` (minSdk 24, targetSdk 36, compileSdk 36)
**Research context:** authorised interoperability research on a printer the researcher owns. This is a read-only map: no protection was bypassed, no code was decrypted, no traffic was intercepted. Everything below comes from static manifests, resources, asset files and printable strings in shipped binaries.

---

## 0. Executive summary

- The APK is a **Flutter-first hybrid**: a thin, heavily protected Android shell (`classes.dex` is only 22 KB) plus a 35 MB Dart AOT snapshot (`libapp.so`) and a 38 MB native container (`libdatajar.so`) that carries the DexVMP-protected payload (inferred: class metadata for the real app is present there, but no DEX header).
- **Protection: DexVMP** (SecNeo-style wrapper: `com.secneo.apkwrapper.AW/AP`, `libDexHelper.so`, `libdexvmp.so`, `libdexjni.so`, `libdatajar.so`). It hides real DEX code; it does **not** hide the manifest, resources, Flutter strings, asset files, or class *names* referenced from `libdatajar.so`.
- **Cloud backend:** `print.niimbot.com` (prod) / `print.jc-test.cn` (test) serve REST (`/api`), GraphQL (`/graphql/`) and GraphQL subscriptions over WebSocket (`wss://.../graphql`, subprotocol `graphql-ws`). Assets come from `oss-print.niimbot.com` (prod) / `oss-print-fat.jc-test.cn` (test).
- **MQTT:** no broker host is hardcoded anywhere. The app fetches MQTT session parameters from the backend (`requestMQTTServerInfo`, `MqttSessionProperties.fromJson`, `/printer/querySessions`) and configures a printer's cloud connection with `/printer/configureMqttConnection`. Only `B4 Pro` is flagged `isSupportMqtt` in the bundled printer table.
- **Local storage:** Isar is the primary database (templates, print history, print logs, folders, ads, messages, data sources); Hive caches HTTP responses; sqflite backs `flutter_cache_manager`; shared_preferences stores settings.
- **Account vs local:** direct BLE/Wi-Fi printing, canvas editing, local templates and print history work without a cloud account (there are explicit "unlogged-in template" and offline-fallback paths). Cloud templates, cloud files, VIP, messages, AI/OCR, cloud (MQTT) printing and shop/payment require an account.

---

## 1. Manifest

### 1.1 Identity

| Item | Value |
|---|---|
| package | `com.gengcon.android.jccloudprinter` |
| version | 6.7.2 (612082025) |
| launcher activity | `com.gengcon.android.jccloudprinter.LaunchActivity` (`MAIN`/`LAUNCHER`, `singleTask`, splash theme) |
| deep link | `LaunchFromWebActivity` accepts scheme `niimbot://` |
| application class | `com.secneo.apkwrapper.AW` (wrapper; the real app class is `com.gengcon.android.jccloudprinter.App`, loaded at runtime) |
| appComponentFactory | `com.secneo.apkwrapper.AP` |
| Flutter entry activities | `CustomFlutterActivity`, `EnterFlutterLoginActivity`, `io.flutter.embedding.android.FlutterActivity`, `FlutterBoostActivity`, `TransparencyPageActivity`, `TransparentActionBarActivity` |
| native UI | `melon.south.com.mainlibrary.v.MainActivity`, `com.gengcon.connectui.DeviceConnectNewActivity`, `...DeviceConfigureWifiActivity`, `com.gengcon.print.draw.activity.*`, `com.nimmbot.business.livecode.*`, webview activities |
| channel metadata | `APP_CHANNEL=google`, `UMENG_CHANNEL=google`, `BUGLY_APP_CHANNEL=google` |

Source: `xapk\base\apktool\AndroidManifest.xml`, `xapk\manifest.json`, `apktool.yml`.

### 1.2 Services / receivers / providers (summary)

**Foreground services (printing / capture):**
- `floatprint.FloatForegroundService` - `specialUse` FGS, subtype "persistent floating shortcut for quick screen-capture printing entry" (the floating print ball).
- `floatprint.MediaProjectionCaptureService` - `mediaProjection` FGS for screen capture.

**Flutter / Capacitor / webview:**
- `CapAppHostActivity` + `CapAppEventService` + `CapacitorCameraProvider` - Capacitor mini-app host.
- `com.capacitorjs.plugins.pushnotifications.MessagingService`, Firebase messaging services.

**Push:**
- JPush: `PushService` (`:pushcore`), `PushReceiver`, `PushMessageReceiver` (app), Xiaomi/OPPO/vivo/Meizu/Huawei platform services & receivers, `InitProvider`, `DataProvider`.
- Firebase: `FirebaseInstanceIdReceiver`, `FirebaseMessagingService`.

**Providers:** FileProviders (`fileProvider`, `flutter.image_provider`, `fluwxprovider`, `tencent_kit.TencentKitFileProvider`, `capacitorProvider`, `utilcode.fileprovider`, `luckProvider`), JPush `DataProvider`/`InitProvider`, Huawei `PushProvider`/`MLInitializerProvider`/`AGConnectInitializeProvider`, Facebook/MLKit/Firebase/Sentry/AndroidX-startup initializers, SensorsData content provider, Aliyun SLS content provider.

**Other:** `com.huawei.hms.support.api.push.service.HmsMsgService`, `androidx.work.*`, `com.niimbot.auth2.library.*` login activities, Alipay pay activities, WeChat `WXEntryActivity`/`WXPayEntryActivity`, QQ `AuthActivity`, LINE auth callback, Google billing activities.

Full file: `xapk\base\apktool\AndroidManifest.xml` (715 lines).

### 1.3 Permissions that matter for BLE / Wi-Fi / cloud

| Group | Permissions declared |
|---|---|
| Bluetooth | `BLUETOOTH`, `BLUETOOTH_ADMIN`, `BLUETOOTH_CONNECT`, `BLUETOOTH_SCAN` (`neverForLocation`), `BLUETOOTH_ADVERTISE` |
| Location (used for BLE scan on older Android) | `ACCESS_FINE_LOCATION`, `ACCESS_COARSE_LOCATION` |
| Wi-Fi | `ACCESS_WIFI_STATE`, `CHANGE_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`, `ACCESS_NETWORK_STATE`, `CHANGE_NETWORK_STATE` |
| Network | `INTERNET` |
| Foreground work | `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE`, `FOREGROUND_SERVICE_MEDIA_PROJECTION`, `SYSTEM_ALERT_WINDOW`, `SYSTEM_OVERLAY_WINDOW`, `DETECT_SCREEN_RECORDING`, `WAKE_LOCK` |
| Media / input | `CAMERA`, `RECORD_AUDIO`, `FLASHLIGHT`, `VIBRATE`, `READ_MEDIA_IMAGES`, `READ/WRITE_EXTERNAL_STORAGE` (<= Android 12L) |
| Misc | `POST_NOTIFICATIONS`, `READ_PHONE_STATE`, `CALL_PHONE`, `RECEIVE_BOOT_COMPLETED`, `READ_LOGS`, `READ_CLIPBOARD_IN_BACKGROUND`, `com.android.vending.BILLING` |
| Push (vendor-specific) | JPush/Xiaomi/OPPO/vivo/Meizu/Honor/Huawei/FCM permissions |

Notes:
- There is no MQTT-specific permission - MQTT would just be `INTERNET`.
- `NEARBY_WIFI_DEVICES` is not declared; Wi-Fi work relies on location + `CHANGE_WIFI_STATE`.
- Two features explain the unusual BLE/Wi-Fi/camera set: direct printer connections and the **screen-capture floating print** feature.

### 1.4 Manifest-level security configuration

- `android:usesCleartextTraffic="true"`, `android:networkSecurityConfig="@xml/network_security_config"`, `android:allowBackup="false"`, `android:extractNativeLibs="true"`, `android:largeHeap="true"`.
- `res\xml\network_security_config.xml`:
  - `base-config cleartextTrafficPermitted="true"` (cleartext allowed globally)
  - cleartext explicitly allowed for `jc-saas.com`, `onekey.cmpassport.com`, `enrichgw.10010.com`
  - **certificate pinning** (SHA-256 pin-set) for `*.niimbot.com` and `*.jc-test.cn`
- Inline SDK identifiers in the manifest include a Sentry DSN, JPush appkey, vendor push app keys and a `local_iv` metadata blob used by the native protection.

---

## 2. Protection: DexVMP

### 2.1 Evidence

| Evidence | Result |
|---|---|
| `apktool\smali` | a single package: `com\secneo\apkwrapper` - 7 `.smali` files: `a`, `AP`, `AW`, `b`, `CP`, `H`, `H$a` |
| `jadx\sources` | 8 Java files: `com.gengcon.android.jccloudprinter.R`, `com.secneo.apkwrapper.{a,AP,AW,b,CP,H}`, `kotlin.coroutines.jvm.internal.DebugProbesKt` |
| `classes.dex` inside base APK | **22,084 bytes, the only DEX in the APK** |
| native libraries | `libDexHelper.so` (1.14 MB), `libdexvmp.so` (528 KB), `libdexjni.so` (2.03 MB), `libDexHelper-x86.so`; plus `libdatajar.so` (38.5 MB) |
| `libdatajar.so` content | no `dex\n` magic, but **1,347 `com/gengcon` class references** and 1,471 unique `com/gengcon`, `com/niimbot`, `melon/south`, `com/jc` class names |
| wrapper fields (`H.java`) | `APPNAME = "com.gengcon.android.jccloudprinter.App"`, `ARM_LIBRARY = "DexHelper"`, `X86_LIBRARY = "DexHelper-x86"`, placeholders `###ACFNAME###`, `###SOPHIX###` |
| `AW.java` | `Application` subclass that loads the real application class and calls native `hn(...)`; `AP.java` is an `AppComponentFactory` that instantiates activities/services through the wrapper |
| `CP.java` | stub `ContentProvider` that triggers `AW.patchProvider()` |

### 2.2 What it hides and what stays visible

**Hidden:** all real Java/Kotlin bytecode of the app and its bundled modules (app shell, printer SDK, connect UI, print drawing, login, VIP, store, template library, webview repository). Inferred from the loader design: the payload is loaded and executed at runtime by the DexVMP runtime; the DEX in the APK contains only the loader (`AW`/`AP`/`H`/`CP`).

**Still visible:**
- `AndroidManifest.xml` (components, permissions, metadata).
- All resources (`res/`), assets, fonts, JSON configs.
- The Flutter AOT snapshot `libapp.so` with all its string constants and `package:` paths.
- Class *names* of the protected code, leaked from `libdatajar.so` (enough to reconstruct the module map in §3.3, but not the code).
- Native libraries are not packed: their strings and dependencies are readable.

This is why most of this report is possible despite the protection: the *architecture* is largely recoverable from metadata, while the *implementation* is not.

### 2.3 What was not done

No unpacking, no memory dumping, no Frida hooks, no DEX reconstruction, no key extraction. The report only reads metadata and strings that ship in plaintext.

---

## 3. Architecture

### 3.1 Layers

1. **Android shell (protected DEX, Kotlin/Java)** - launch, permissions, Bluetooth/Wi-Fi connection services, native printer SDK, push, floating capture, Capacitor/uni-app webviews, Flutter engine hosting (FlutterBoost).
2. **Flutter app (`libapp.so`, Dart AOT, Dart 3.5.4)** - main product UI and business logic in the Dart package named `text`, with `niimbot_*` feature packages.
3. **Native engines** - `libniimbot_canvas_image.so` (Skia-based label rendering, built from a "netal" project), Isar, Skia, OpenCV, Excel parsers (Go/Rust), etc.
4. **Cloud** - REST + GraphQL + WebSocket + OSS on `print.niimbot.com`.

### 3.2 Component diagram (text)

```
                         +==============================+
                         |  NIIMBOT cloud (prod/test)   |
                         |  print.niimbot.com           |
                         |   /api   /graphql   /graphql(ws)
                         |  oss-print.niimbot.com       |
                         |  n.niimbot.com (web/help)    |
                         +==============+===============+
                                        ^  HTTPS / WSS
                                        |
+---------------------------------------+---------------------------------------+
|                            ANDROID SHELL (DEX, DexVMP-protected)              |
|                                                                               |
|  LaunchActivity -> MainActivity (native) -> FlutterBoostActivity /            |
|                    CustomFlutterActivity (Flutter container)                  |
|                                                                               |
|  FlutterChannelRegister <---- MethodChannel ----> Flutter side                |
|      channels: com.niimbot.printer/Method/Channel                              |
|                com.niimbot.niimbot_print_sdk/{Method,Event}/Channel          |
|                com.niimbot.niimbot_connector/{Method,Event}/Channel          |
|                                                                               |
|  AppConnectManager -> JCConnectionManager                                      |
|      +-- JCBTService  (Bluetooth classic/SPP + BLE)  -> NiimbotBtDevice       |
|      +-- JCWifiService (Wi-Fi LAN / printer AP)       -> NiimbotWifiDevice     |
|                                                                               |
|  JC Printer SDK  com.gengcon.www.jcprintersdk                                  |
|      JCAPI / JCPrintApi, protocol V2..V6 print tasks, model factories         |
|      (B1,B16,B18,B21,B32,B3S,D11,D101,D110,Fust,H1,H10,P1,SNBC,Zicox,Detong),  |
|      packet layer NiimbotSppPacket, heartbeat, RFID, firmware update          |
|                                                                               |
|  FloatForegroundService + MediaProjectionCaptureService (screen-capture print) |
|  PushService / PushMessageReceiver (JPush core :pushcore)                     |
|  Capacitor / uni-app / WebView containers (mini-apps, H5)                      |
+---------------------------------------+---------------------------------------+
                                        |  MethodChannel + FFI (dart:ffi)
                                        v
+---------------------------------------+---------------------------------------+
|                    FLUTTER APP  (libapp.so, Dart AOT)                          |
|                                                                               |
|  main package "text"        (GetX + provider + fluro router)                  |
|   pages: home_page, canvas, my_template, industry_template, C1, etag,         |
|          vip, message, meProfile, user, setting, typesetting, scan_label_code, |
|          login, print_history, printer_setting, device, cable, create,        |
|          data_source_manage, network_detection, scan, user_guide, web         |
|   database: Isar (see §5)      network: Dio + GraphQL + interceptors          |
|   connect/: device login, offline print, C1/etag/rfid helpers                 |
|   business/: app upgrade, print, vip purchase, industry activity, renewal     |
|                                                                               |
|  niimbot_connector   - device manager, BLE/Wi-Fi strategies, MQTT session     |
|                        models, firmware upgrade, auto reconnect              |
|  niimbot_http        - Dio client, REST + GraphQL services, OSS client,       |
|                        encryption interceptor, cache, environment config     |
|  nety                - Dart printer SDK (models + FFI bindings/channels)     |
|  netal_plugin        - FFI to the native "netal" render/print engine          |
|  niimbot_flutter_canvas + niimbot_scene_engine + layout_forge                 |
|                      - canvas editor, scene/print layout                     |
|  niimbot_template, niimbot_print_setting_plugin, niimbot_mobile_ui,           |
|  niimbot_intl, niimbot_print_strategy, niimbot_platform_adapter,              |
|  niimbot_log_plugin (Aliyun SLS + OSS), niimbot_cache_manager ...             |
+---------------------------------------+---------------------------------------+
                                        |  BLE / Wi-Fi direct link
                                        v
                              +-------------------------+
                              |  NIIMBOT label printer  |
                              |  (owned by researcher)  |
                              +-------------------------+
```

### 3.3 Native module map (from class metadata in `libdatajar.so`)

| Package | Role |
|---|---|
| `com.gengcon.android.jccloudprinter` | app shell: `App`, `AppConnectManager`, `AppEventProcessor`, `AppInitManager`, `FlutterChannelRegister`, `FlutterEngineManager`, `FlutterEventRegister`, `LaunchActivity`, `LaunchFromWebActivity`, `CustomFlutterActivity`, `EnterFlutterLoginActivity` |
| `.floatprint` | screen-capture printing: `CaptureActivity`, `FloatForegroundService`, `MediaProjectionCaptureService` |
| `.push` | `PushBindUtil`, `PushMessageReceiver`, `PushService` |
| `.wxapi` | `WXEntryActivity`, `WXPayEntryActivity` |
| `com.gengcon.connect` | `JCConnectionManager`, `DeviceC1Helper`, `NiimbotDevice(Type)`, `NiimbotPrinter`, `bluetooth.JCBTService`, `BluetoothReceiver`, `NiimbotBtDevice`, `wifi.JCWifiService`, `NiimbotWifiDevice` |
| `com.gengcon.connectui` | `ConnectDialog`, `DeviceConnectNewActivity`, `DeviceConfigureWifiActivity`, `DeviceWifiInfoActivity`, `helper/*` (118 classes) |
| `com.gengcon.print.draw` | print/draw UI library (262 classes): print settings, OCR, logo, RFID proxy, print service |
| `com.gengcon.www.jcprintersdk` | printer SDK (386 classes): `JCAPI`, protocol V2-V6, model factories, packet/data layer, heartbeat, RFID, firmware |
| `com.niimbot.appframework_library` | common app framework |
| `com.niimbot.baselibrary` | global state, user, network, risk-shield, Google Pay, VIP purchase callbacks |
| `com.niimbot.graphql` + `graphqllibrary/Apollo` | native Apollo GraphQL operations (live code, user forms, OCR usage, fonts) |
| `com.niimbot.storelibrary`, `templatecoordinator`, `viplibrary` | goods store, template coordination, VIP/pay |
| `melon.south.com.*` | `baselibrary`, `loginlibrary`, `mainlibrary`, `templatelibrary` |

### 3.4 Flutter package map (string evidence in `libapp.so`)

Top package references: `text` 776, `niimbot_flutter_canvas` 477, `flutter` 450, `image` 176, `pointycastle` 157, `lottie` 151, `sentry` 126, `niimbot_connector` 116, `niimbot_scene_engine` 102, `niimbot_print_setting_plugin` 96, `flutter_inappwebview_platform_interface` 86, `flutter_quill` 86, `niimbot_template` 85, `niim_login` 75, `hive_ce` 54, `niimbot_http` 42, `isar` 31, `graphql` 26, `nety` 21, `netal_plugin` 4.

Notable third-party Dart packages: `dio`, `graphql`/`gql`/`gql_link`/`gql_dio_link`, `web_socket_channel`, `get`, `provider`, `fluro`, `flutter_boost`, `flutter_inappwebview`, `webview_flutter`, `flutter_quill`, `mobile_scanner`, `pdfx`, `excel`, `image`, `pointycastle` (crypto), `encrypt`, `hive_ce`, `shared_preferences`, `flutter_facebook_auth`, `flutter_line_sdk`, `google_sign_in`, `sign_in_with_apple`, `twitter_login`, `fluwx`, `tencent_kit`, `sentry_flutter`, `ntp`.

### 3.5 Method channels (native <-> Flutter)

- `com.niimbot.printer/Method/Channel`, `com.niimbot.printer/basicMessage/channel`
- `com.niimbot.niimbot_print_sdk/Method/Channel`, `.../Event/Channel`
- `com.niimbot.niimbot_connector/Method/Channel`, `.../Event/Channel`
- Standard plugins: `plugins.flutter.io/{camera,image_picker,path_provider,shared_preferences,url_launcher,webview,google_sign_in}`

Native-side log strings such as `========Flutter connectBluetoothPrinter=============`, `========Flutter connectWifiPrinter=============ip:`, `========Flutter startJob=============`, `========Flutter getRfidInfo=============` show that the native printer SDK is driven from Flutter.

### 3.6 Printer connectivity stack

- **Bluetooth:** `JCBTService` + `BluetoothConnHelper` + `NiimbotBtDevice`; BLE permissions handled by `BluetoothPermissionUtil`/`ConnectDialog`.
- **Wi-Fi:** `JCWifiService` + `WiFiDeviceAttributes` + `WifiSupport` + `UdpUtil`; printer can be on the same LAN, in AP mode, or on the internet ("out net").
- **Out-net / cloud:** `wifi_out_net_manager`, `OutNetConnectApi|checkMQTTConnectStatus`, `CloudParam`, `OutNetParameter`.
- **Protocol:** native `jcprintersdk` with per-model factories and protocol versions V2-V6; rendering handled by the Skia-based `netal` engine (`libniimbot_canvas_image.so`); Dart `nety` is the typed facade.

---

## 4. Network and cloud side

### 4.1 Environments

The app carries both a production and a test environment, switchable through `NiimbotHttpApiEnv` / `switchApiEnv` (env name literals found: `fat`, `uat`, `prod`, `pre`, `sit`, `stage`, `dev`, `test`, `production`). Base URLs are exposed through `NiimbotHttpConfig` (`apiBaseUrl`, `httpBaseUrl`, `ossBaseUrl`, `currentBaseUrl`) and `categoryIdForBaseUrl`.

| Function | Production | Test / staging |
|---|---|---|
| API + GraphQL + WS | `print.niimbot.com` | `print.jc-test.cn` |
| Asset OSS/CDN | `oss-print.niimbot.com` | `oss-print-fat.jc-test.cn` |
| OSS backstage | `oss-backstage.niimbot.com` | `oss-backstage.jc-test.cn` |
| Web/help/NPS | `n.niimbot.com` | `n.jc-test.cn` |
| Ops/SAP | `op.niimbot.com/sap/` | `op.jc-test.cn/sap/` (dev `op.jc-dev.cn/sap/`) |
| App shop | `ashop.niimbot.com` | `ashop.jc-test.cn` |
| BPA service | `bpa.niimbot.com` | `bpa.jc-test.cn` |
| Offline templates OSS | `niimbot-bison.oss-cn-hangzhou.aliyuncs.com` | `jc-print-print-fat.oss-cn-hangzhou.aliyuncs.com` |

### 4.2 Core endpoints (with evidence)

Line numbers refer to `app_strings.txt` (ASCII strings from `libapp.so`); reproduce with `analysis\endpoint_evidence.py`.

| URL | Context / role | Line |
|---|---|---|
| `https://print.niimbot.com/api` | REST base URL (`niimbot_http` REST service) | 33010 |
| `https://print.niimbot.com/graphql/` | GraphQL HTTP endpoint | 100133 |
| `wss://print.niimbot.com/graphql` | GraphQL over WebSocket (`graphql-ws`) | 50228 |
| `https://print.niimbot.com` | host used for general links | 49053 |
| `https://print.niimbot.com/h5#/autopay` | H5 auto-pay page | 65987 |
| `https://print.niimbot.com/h5#/font/fontUploadNotice(?lang=)` | H5 font upload notice | 97458 / 14189 |
| `https://print.niimbot.com/h5#/vipAgreement` | H5 VIP agreement | 27589 |
| `https://print.jc-test.cn`, `/api`, `/graphql`, `/graphql/`, `wss://.../graphql` | test mirror of the above | 26147, 45608, 91940, 50664, 92073 |
| `https://print.jc-test.cn/h5#/font/fontUploadNotice?lang=` | test H5 | 20230 |

### 4.3 REST API surface (paths recovered from `libapp.so`)

Grouped by domain (all are appended to the `/api` base):

- **Auth/account:** `/oauth/*` (`code`, `fast`, `social`, `logout`, `password`, `sendVerifyCode`, `one-code`, `operate/code`, `operation-code`, `email/verify-code`, `uid/verify-code`, `check/account`, `account/bind`, `account/merge`, `device/bind`, `device/login`, `device/login/history`, `device/login/log`, `scan-code/{scanned,confirm,cancel}`, `third-party/scan/status`, `unbind-social`, `SIM`), `/auth/authorize`, `/user/{update,logout,privilege,change/phone,check/phone,password/setting,reset-region-time}`, `/user/cloudFile*`, `/user/cloudFolder/{create,delete,moveTemplete,rename}`
- **Templates:** `/template/*` (`create`, `delete`, `existsName`, `getCloudTemplateByScanCode`, `getCustomTemplate/`, `getUserRecentTemplate`, `myList`, `searchSharedToMe`, `share/code/decode`, `share/shareEncode`, `templateUpdateStatus`, `update`, `updateName`, `uploadUserRecentTemplate`, `user/`), `/personalTemplates/{create,update}`, `/v2/user-templates/`, `/shared-inbox/*`, `/shared-assets/folders`, `/collaboration/{groups,inviting-codes,members}`
- **Goods / shop:** `/product/customStorage*` (list, applist, batchDelete, batchUpdate/userCategory, goodsCount, scanCode/v2, updateAppGoodsInfo, uploadByCloudFileIdv2, user/goods/list, userUploadGoodsConfirmV2), `/product/custom-fields`, `/shop/{product-info,user/cart/add,user/order/lastInfo}`, `/order/pay/{request,status}`
- **Printer / device / firmware:** `/printer/`, `/printer/querySessions`, `/printer/configureMqttConnection`, `/firmware/machineCascadeDetail`, `/firmware/upgradable/mix`, `/printed/record/report/secure`, `/selectPrinter`, `/activity/device/activity/{probation,qualification}`
- **Content:** `/content/*` (guidePage, banners, carousel, help-doc, post-printing-ads), `/industryTemplate/*` (page, categories, search, sizes, template/, ai/layout, ai/recommendations, etag/*), `/materialLib/*`, `/material-borders/*`, `/symbols/*`, `/labels/tube/*`, `/stdTemplate/*`
- **VIP / pay:** `/vip/guide/view`, `/vip/probation/`, `/vip/probation/use/`, `/cdkey/exchange`
- **System / config:** `/system/*` (app/config, applet/configs, region-code, regions, server/time, shieldReflex, statistics/paperUsedQuantity, user/stgStrategyConfig), `/daily/user-system-config`, `/daily/im-link`
- **Messages:** `/message/{page,clean,read,tab,unreadCount}`
- **OSS credentials:** `/sts/ossToken`, `/sts/ststoken`, `/sts/oss/policy`
- **OCR / AI:** `/ocr/recognition`, `/ocr/update-frequency`, `/ocr/user-usage-info`, `/mobile/ocr/{ocrType}/{lang}/read`
- **RFID:** `/rfid/cloud-delivery-config/match`, `/rfid/machine/alias`, `/rfid/machines`
- **Misc:** `/envelope/`, `/custom-form/summary`, `/hippo/*` (dynamic QR / statistics), `/suggestion/*`, `/resources`, `/web`, `/gw`

### 4.4 GraphQL

- Transport: `gql`/`gql_link`/`gql_dio_link` + `graphql` package on Flutter; Apollo on native (`com.niimbot.graphqllibrary.Apollo`).
- Endpoint: `print.niimbot.com/graphql/`; subscriptions over `wss://print.niimbot.com/graphql` (`graphql-ws`).
- Generated Dart schemas: `package:niimbot_http/business/apis/graphql/schema.graphql.dart`, `OSS.graphql.dart`, `package:text/network/graphql/apis/common.graphql.dart`.
- Visible operations (typed classes): `FIND_OSS_TOKEN`, `FindNpsEvaluation`, `CREATE_USER_NPS`, `createVipNps`.
- Raw GraphQL documents still present as strings:
  - `mutation bindAccount($account:String,$code:String!,$regionCode:String) { bindAccount(...) { ... } }`
  - `mutation sendUIDVerifyCode($uid:String!){ ... }`
  - `query getAccountList($provider:String){ ... }`
  - `mutation logout($deviceIdentify:String!){ ... }`
- Native GraphQL operations seen in class names: `CopyQrcodeMutation`, `CopyUserFormMutation`, `GetLiveCodeCountQuery`, `GetUserFontsQuery`, `GetUserFormDetailQuery`, `LiveCodeByIdQuery`, `QueryUserOcrUsageInfoQuery`.

### 4.5 WebSocket

Only the GraphQL subscription channel is visible:
- `wss://print.niimbot.com/graphql` (prod), `wss://print.jc-test.cn/graphql` (test)
- Subprotocol string `graphql-ws`; Dart `web_socket_channel` / `IOWebSocketChannel`; native `graphql` websocket link classes.
- The MQTT cloud link is separate (see 4.6).

### 4.6 MQTT

What the evidence shows:

- Dart classes: `MqttSessionProperties`, `MqttSessionLabel`, `MqttPrinterHardware`, `MqttSessionInfo` (`package:niimbot_connector/ui/pages/device_manager/mqtt_session_info.dart`).
- Methods: `requestMQTTServerInfo`, `getMqttSessionByDevice`, `fetchMqttSessionsForHistoricalDevices`, `_mergeSearchedDevicesWithMqttSessions`, `_buildMqttMergedDevice`, `_parseMqttResponse`, `isSupportMqtt`.
- REST endpoints: `/printer/querySessions`, `/printer/configureMqttConnection`.
- Device manager log: `[DeviceManagerController] meetingCheckIn isNeedMQTT=`.
- Native SDK beans: `CloudParam`, `OutNetParameter`; native service `OutNetConnectApi|checkMQTTConnectStatus`; `wifi_out_net_manager`.
- Printer table: `isSupportMqtt` is a per-model capability (`printerList.json`), true only for **B4 Pro** in the bundled table (80 models; 62 have a non-zero `rfidType`, 3 support Wi-Fi, 1 supports 5 GHz Wi-Fi).

**No MQTT broker hostname, port, username or topic is embedded in the APK** (searched all libs/assets for `mqtt://`, `:1883`, `:8883`, `emqx`, `mosquitto`, `Broker` - only unrelated hits). The broker/session parameters are delivered by the backend at runtime. Whether the app or the printer holds the MQTT connection cannot be decided statically; the `configureMqttConnection` endpoint and `CloudParam` suggest the printer is configured for cloud connectivity and the app mostly manages sessions.

### 4.7 OSS / CDN

- `https://oss-print.niimbot.com` - primary print-asset OSS (templates, labels, language packs, images; 8,504 URL references across assets).
- `https://oss-print-fat.jc-test.cn` - test OSS (395 references).
- `https://oss-backstage.niimbot.com` / `oss-backstage.jc-test.cn` - backstage host.
- `https://oss.niimbot.com` - media (e.g. `print/video/commodity_tutorial.mp4`).
- `https://jc-common-data-oss.niimbot.com` - agreement HTML (license, privacy).
- `https://jc-print.oss-cn-hangzhou.aliyuncs.com` - legacy print assets.
- `https://niimbot-bison.oss-cn-hangzhou.aliyuncs.com` - offline template package.
- `https://jc-print-print-fat.oss-cn-hangzhou.aliyuncs.com` - test offline templates.
- `https://jc-chenyin(-fat).oss-cn-hangzhou.aliyuncs.com` - legacy content images.
- `https://oss-niimbot-print.niimbot.com` - seen in bundled template JSONs.
- OSS credentials are requested at runtime from `/sts/ossToken`, `/sts/ststoken`, `/sts/oss/policy`; the OSS client is `package:niimbot_http/business/clients/oss/aliyun_oss_client.dart` with `AliyunOssOptions` (accessKeyId/accessKeySecret/securityToken fields appear as strings).

### 4.8 Web / help / commerce hosts

`n.niimbot.com` (NPS, help center, user order search), `potato.niimbot.com` (privacy/user agreement docs), `www.niimbot.com` (+ `/ydy/national_identity_auth`), `op.niimbot.com/sap/`, `ashop.niimbot.com`, `bpa.niimbot.com`, `shop.jc-saas.com/open`, `membership-rights.niimbot.com/h5/#/`, `ydygdzc.niimbot.com/h5/pages/login/index`, `aliyunfc.niimbot.com`, `kalimdor.jc-test.cn/drawboard` (+ `-idm`), `feiyu.jc-test.cn`, `localhost:8080`/`8090` (dev leftovers).

### 4.9 Third-party network endpoints

- `https://graph.qq.com/oauth2.0/token` - QQ OAuth token.
- `https://appleid.apple.com` - Apple sign-in.
- Sentry: manifest DSN `https://0d27cd27fa060ab830176d7c30b21498@o4508448919912448.ingest.de.sentry.io/4508919740366928`; a second DSN for another Sentry project appears in `libapp.so` (`...4508849159471184`).
- NTP: `ntp.aliyun.com`, `pool.ntp.org`.
- Huawei HMS GRS endpoints (`grs.dbankcloud.com` and regional variants, `metrics*.data.hicloud.com:6447`) in assets.
- Push/analytics/CDN endpoints of JPush, Firebase, SensorsData, Bugly, Aliyun SLS, WeChat, Alipay, Facebook, LINE, Twitter are inside their SDKs and are not enumerated here.

### 4.10 HTTP stack, headers and protection

- `niimbot_http` wraps Dio (`NiimbotHttpClient`, `NiimbotHttpRequest(Options)`, converters, interceptors) with REST (`niimbot_rest_service.dart`), GraphQL (`niimbot_graphql_service.dart`), OSS (`niimbot_oss_service.dart`) and shop (`niimbot_shop_service.dart`) services.
- Header names seen: `X-API-KEY`, `Authorization`, `niimbot-user-agent`, `User-Agent`, `X-XSRF-TOKEN`, `X-CSRFTOKEN`, `X-CSRF-TOKEN`, `X-FORWARDED-FOR`, `X-REAL-IP`.
- User-Agent template example: `AppId/com.suofang.jcbqdy OS/ios AppVersionName/6.1.5 Model/iPhone-11 SystemVersion/14.6 DeviceId/EA400739-C714-45B2-9A73-100B8AAEBFC1 referer/CP001Mobile`.
- **Request/response encryption:** `NiimbotHttpEncryptInterceptor` (`niimbot_http/business/interceptors/niimbot_http_encrypt_interceptor.dart`), `GraphQLDioEncryptionInterceptor`, `AESHelper`, `encryption_response_parser.dart`. The app also uses `pointycastle` (AES, RSA, PSS, ECDSA...). No keys were extracted.
- **Certificate pinning:** SHA-256 SPKI pins for `*.niimbot.com` and `*.jc-test.cn` (network security config).
- **Caching / resilience:** Dio cache interceptor + Hive-backed HTTP cache + in-memory cache, a network circuit breaker (`network_circuit_breaker.dart`, `network_circuit_probe_coordinator.dart`), weak-network observers, and Sentry performance tracing.
- **Identity/anti-fraud:** a `riskShield` module (`risk_shield_helper.dart`, `com/niimbot/baselibrary/riskshield`, `/system/shieldReflex`) plus two bundled binary models (`assets/models/integrity_model_secret.bin`, `quality_model_secret.bin`).

---

## 5. Local storage

### 5.1 Isar (`libisar.so`, `package:isar`)
Primary structured store, `package:text/database/isar_db_manager.dart`, managed via `niimbot_db_config` / `niimbot_db_helper` / `getDatabaseDirPath`. Collections inferred from model files:
- templates: `template/template_detail_model.dart`, `template_label_paper_binding_model.dart`, `C1/niimbot_template_model.dart`, `TemplateDataBaseV2`, `MyTemplateDataBaseAbstract`
- print history: `printHistory/print_history_model.dart`
- print logs: `printLog/print_content_log_model.dart`, `printLog/print_data_log_model.dart`
- folders: `folder/folder_model.dart` (`FoldersDatabaseV2`)
- ads/banners: `ad/ad_model.dart`, `banner/banner_model.dart`
- messages: `message/message_db_utils.dart`
- data sources: `dataSource/jc_datasource_model.dart`, `jc_datasource_content_model.dart`
- template sort/usage: `template_sort/template_sort_model.dart`, `template_used_record_utils.dart`
- firmware fault log: `firmware_fault_log/firmware_fault_log_record.dart`

### 5.2 Hive (`package:hive_ce`, `lib` assets)
Used for HTTP response cache: `package:http_cache_hive_store/src/store/http_cache_hive_store.dart`, `HiveCacheStore`, files `.hive` / `.hivec`.

### 5.3 sqflite (`package:sqflite`, `lib` Java `com.tekartik.sqflite`)
Used by `flutter_cache_manager`'s `cacheInfoRepository` (SQL table `cacheObject`), per the SQL strings `create table cacheObject (...)`, `alter table cacheObject`.

### 5.4 Key-value stores
- `shared_preferences` (`plugins.flutter.io/shared_preferences`, `niimbot_local_storage/niimbot_sp.dart`) for settings/flags.
- `libmmkv.so` is shipped (Tencent MMKV), but no Dart-level MMKV strings were found; it is likely used inside a bundled native SDK rather than by the Flutter layer.

### 5.5 Files and caches
Local file paths seen: `/JCPrintCache/Image/{OriginImage,CropImage,ImportImage}`, `/JCPrintCache/Image/Template/ninePatch/screenshots`, `/jc_temp_file`, `/pdfFile`, `/pdf_image`, `/excel`, `/print_images`, `/assets/temp/`, `/Download/`.

### 5.6 Fonts
- Bundled: `flutter_assets/fonts/MaterialIcons-Regular.otf`; `assets/fonts/{emoji.ttf, icon.ttf, NotoSansKhmer-Regular.ttf}`; root assets `Thai.ttf`, `ZT063.ttf`, `ZT825.ttf`, `ZT842.ttf`; `fontConfig.json` lists `ZT001.ttf`, `Arabic.ttf`, `Thai.ttf`, `emoji.ttf` with a size ladder.
- Font management UI: `FontManagerActivity`, `FontDetailActivity`, `fontClassify.json`, `/fontInfo`, `fontUploadNotice` H5, `getFontDir`/`initFontsFilePath` in native code; additional fonts are downloadable/uploadable via the account.

---

## 6. Login/cloud features vs local-only features

### 6.1 Account model (evidence)
- Login host package `niim_login` with pages for phone, e-mail, one-key (carrier SIM), Niimbot account one-key, social bind, country selection, register, reset password, national-identity verification.
- `/oauth/*` REST endpoints (bind/merge/device-login/scan-code login/SIM login).
- Social providers present in code/assets: WeChat, QQ, Weibo, Google, Facebook, LINE, Twitter, LinkedIn (assets), Apple.
- One-key login SDKs: Alibaba gateway auth (`libalicomphonenumberauthsdk_core.so`, `com.mobile.auth.gatewayauth`), CMIC SSO.
- Region handling: `regionCodeSetByUser`, `latest_phone_login_region_key`, `/system/region-code`, `/system/regions`, `phoneSupportSwitchRegion`.
- Device login: `pages/login/device_login/{device_login_page,controller,manager}.dart`, `deviceLoginHasShowWhenOffLine`, `DeviceLoginPageType`.

### 6.2 Requires account / cloud (evidence-based)
- Cloud templates, cloud files/folders, collaboration and shared inbox (`/template/*`, `/user/cloudFile*`, `/user/cloudFolder*`, `/collaboration/*`, `/shared-inbox/*`).
- Goods library sync (`/product/customStorage*`), shop and orders (`/shop/*`, `/order/pay/*`).
- VIP / trial / payments (`/vip/*`, `/cdkey/exchange`).
- Messages (`/message/*`), ads/banners (`/content/*`).
- Industry template market, AI layout, material library, symbol library (`/industryTemplate/*`, `/materialLib/*`, `/symbols/*`).
- Cloud OCR (`/ocr/*`, `/mobile/ocr/*`) and AI recommendations.
- Firmware upgrade catalog and OTA packages (`/firmware/*`; package download needs network).
- Cloud print via MQTT sessions (`/printer/querySessions`, `/printer/configureMqttConnection`).
- Font upload/download beyond bundled fonts; OSS uploads (`/sts/*`).

### 6.3 Works offline / local-first (evidence)
- Direct printer connection and printing over BLE / Wi-Fi: native `JCConnectionManager`, `JCBTService`, `JCWifiService`, `jcprintersdk`; no cloud round-trip is visible in the print path itself.
- Local template editing and rendering: Flutter canvas stack (`niimbot_flutter_canvas`, `niimbot_scene_engine`, `layout_forge`) + native `netal` renderer; Isar-backed local template DB.
- Local print history and logs (Isar).
- Unlogged-in templates: `dbQueryOffUnLoginTemplates`, `getOffUnLoginTemplate`, `datasource_unlogin_panel.dart`.
- Offline-first machinery: `offlineFirst`, `offlinePrint`, `OfflinePrintCalculator`, `offline_manager.dart`, `offline_appConfig`, `offline_systemConfig`, `enableOfflineFallback`, `TemplateOfflineFallbackHelper`, `syncOffline{Create,Update}Template`, `checkOfflineTemplateValid`.
- Bundled data: full printer model table, language packs, template examples, default layouts, fonts.
- Device settings (density, speed, paper calibration, offsets, auto-shutdown, key functions) are performed over the direct connection.

**Caveat:** which exact screens are usable without login cannot be decided from strings alone; the above is the statically supported picture (high confidence for the print path and local DBs, medium for specific screens).

---

## 7. Third-party SDKs

| Category | SDK | Evidence |
|---|---|---|
| Crash/telemetry | **Tencent Bugly** | `libBugly.so`, `libBugly_Native.so`, `BUGLY_APP_CHANNEL` |
| Crash/perf | **Sentry** | `libsentry*.so`, `io.sentry.*` metadata, DSN |
| Push | **JPush (Jiguang)** + Xiaomi / Huawei HMS / OPPO / vivo / Meizu / Honor / FCM channels | manifest services/receivers, `JPUSH_APPKEY` |
| Analytics | **SensorsData** 6.3.1, **Firebase Analytics** | manifest provider, `firebase-analytics.properties` |
| Logging | **Aliyun SLS** | `libsls_producer.so`, `SLSContentProvider` |
| Auth | **Geetest** captcha, **Alibaba one-key**, **CMIC SSO**, Google Sign-In, Facebook, LINE, Twitter, Apple, **WeChat (fluwx)**, **QQ (tencent_kit)**, **Weibo** | `gt4.js`, `libgtc4core.so`, `libalicomphonenumberauthsdk_core.so`, `libwbsafeedit*.so`, manifest activities |
| Payments | **Google Play Billing 9.1.0**, **WeChat Pay**, **Alipay**, Google Pay, Apple Pay flag | manifest activities, `billing.properties`, `WXPayEntryActivity`, `H5PayActivity` |
| Scan/OCR/AI | **Google ML Kit barcode** (`libbarhopper_v3.so`), **Huawei ScanKit / ML Kit**, **Baidu OCR** | manifest, libs, `com.baidu.ocr.ui` |
| Speech/Maps | **iFlytek / Baidu speech**, **AMap** via DCloud uni-app | `assets\data\dcloud_properties.xml` |
| Hybrid webviews | **Capacitor**, **DCloud uni-app**, **Flutter InAppWebView**, **WebView Flutter** | `capacitor.*.json`, `uni-jsframework*.js`, `assets\data\dcloud_control.xml` |
| Imaging | **OpenCV**, Skia, GIF drawable, photo_manager | `libopencv_*.so`, `libskia.so`, `libpl_droidsonroids_gif.so` |
| Documents | **pdf.js** (Foxit fonts), Excel parsers (Go excelize, Rust calamine) | `assets\pdfjs`, `libkit.so`, `libniimbot_calamine_excel.so` |
| Storage | Isar, Hive CE, sqflite, shared_preferences, MMKV | libs and package strings |
| Build/runtime | Flutter (Dart 3.5.4), FlutterBoost, GraphQL (gql + Apollo), Dio, GetX | package strings |

---

## 8. Native library inventory (`libs\lib\arm64-v8a`)

| Library | Likely role |
|---|---|
| `libapp.so` (35.6 MB) | Dart AOT snapshot of the whole Flutter app |
| `libflutter.so` (10.7 MB) | Flutter engine (Dart 3.5.4 stable) |
| `libdatajar.so` (38.5 MB) | DexVMP payload container (class metadata + protected data, no dex magic) |
| `libDexHelper.so`, `libdexvmp.so`, `libdexjni.so`, `libDexHelper-x86.so` | DexVMP runtime |
| `libniimbot_canvas_image.so` (15.9 MB) | Skia-based canvas → image renderer (built from the "netal" project) |
| `libniimbot_netal.so`, `libniimbot_lego.so`, `libniimbot_excel.so` | thin FFI shims |
| `libniimbot_calamine_excel.so` | Excel reader (Rust calamine) |
| `libkit.so` (5.6 MB) | Go Excel kit (excelize) - despite the generic name |
| `libisar.so` | Isar database engine |
| `libmmkv.so` | Tencent MMKV key-value store |
| `libskia.so`, `libyogacore.so` | graphics / layout engines used by native rendering |
| `libopencv_core/imgproc/imgcodecs.so` | OpenCV image processing |
| `libscannative.so`, `libbarhopper_v3.so`, `libimage_processing_util_jni.so`, `libsurface_util_jni.so` | barcode scanning / camera image pipeline |
| `libminilzo.so` | LZO compression for print data |
| `libBugly.so`, `libBugly_Native.so` | Tencent Bugly |
| `libsentry.so`, `libsentry-android.so` | Sentry |
| `libcrashlytics*.so` | Firebase Crashlytics NDK |
| `libsls_producer.so` | Aliyun SLS log producer |
| `libpl_droidsonroids_gif.so` | GIF decoding |
| `libdatastore_shared_counter.so` | AndroidX DataStore |
| `libalicomphonenumberauthsdk_core.so` | Alibaba one-key login |
| `libgtc4core.so` | Geetest captcha |
| `libwbsafeedit*.so` | Weibo SDK |
| `libc++_shared.so` | C++ runtime |

---

## 9. Evidence and reproducibility

### 9.1 Inputs and hashes (SHA-256)

| Artifact | SHA-256 |
|---|---|
| `xapk\com.gengcon.android.jccloudprinter.apk` (base) | `0C286D3AC31C348F889737D44929590DF6DFFBCA14587A45C2C4B0015826DB3B` |
| `xapk\config.arm64_v8a.apk` | `41E49A6A4A608FFE6F412049497DC86E1D4E1F37A4BC9C165686C921675C026F` |
| `libs\lib\arm64-v8a\libapp.so` | `585DDA4ACD444B4C75F197435DB0FC483EF146CB13345C438587825DDC056FB9` |
| `libs\lib\arm64-v8a\libdatajar.so` | `0CC14F8DD5098F602B9017471D4CF3C5A127A2ECA2AE1F15DB7DC4D6325CB284` |
| `xapk\base\apktool\AndroidManifest.xml` (decoded) | `6B250F51E9A1E9D7FD23A96C6FBC898812C8780F5C16DAF4B7888A880A8F0CB2` |

### 9.2 Scripts written for this analysis (in `nb\analysis`)

- `extract_urls.py <app_strings.txt>` - all URLs + bare hosts + keyword lines.
- `endpoint_evidence.py` - every URL with its line number in `app_strings.txt`.
- `extract_hosts_assets.py` - every http(s) host referenced by assets, and which asset files reference it.

Existing helpers used: `scan.py`, `ctx.py`, `dump.py` (from `nb\`).

### 9.3 Key commands

```powershell
python scan.py libs\lib\arm64-v8a\libdatajar.so "com/gengcon,com/niimbot,melon/south"
python ctx.py libs\lib\arm64-v8a\libapp.so "MqttSessionProperties" 400 6
python analysis\endpoint_evidence.py
python analysis\extract_hosts_assets.py
```

### 9.4 Verification results

- `classes.dex` count in base APK: **1** (22,084 bytes) - checked with Python `zipfile`.
- `smali` files: **7**, all under `com\secneo\apkwrapper`.
- `jadx` Java files: **8** (listed in §2.1).
- `libdatajar.so`: **no** `dex\n` magic; **1,347** `com/gengcon` references; **1,471** unique class names.
- URLs in `app_strings.txt`: **90 lines** contain at least one `http(s)://` or `ws(s)://` URL; the grouped list is in §4 (reproduce with `analysis\endpoint_evidence.py`).
- MQTT broker literals across all libs/assets: **none** (`mqtt://`, `:1883`, `:8883`, `emqx`, `mosquitto` searches returned no product hits).

---

## 10. Limitations / open questions

1. The real DEX code is VMP-protected; behaviour was inferred from class names, package paths, string constants and manifest declarations, not from decompiled code.
2. The Dart code is AOT-compiled; no Dart bytecode was recovered. String-level evidence cannot prove control flow.
3. Which side holds the MQTT client (app vs printer) is not decidable statically; runtime capture on the researcher's own device would settle it.
4. Exact base-URL selection logic (`NiimbotHttpApiEnv`, `categoryIdForBaseUrl`, region handling) is not visible in strings; both prod and test hosts are present in the snapshot.
5. Request encryption keys, API keys and OSS credentials were not extracted (out of scope for this map).
6. Some values quoted in the report come from bundled JSON that may lag behind server config (`printerList.json`, `app_config.json`, etc.).

---

*Prepared as part of an authorised reverse-engineering session; all findings are static and derived from the shipped XAPK.*
