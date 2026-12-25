# NIIMBOT 6.7.2 逆向工程總結

Date: 2026-12-14
Target: `com.gengcon.android.jccloudprinter` v6.7.2 (XAPK, arm64-v8a)
Context: authorized interoperability research on the researcher's own printer
(D11 Pro primary, other models best-effort).

## 報告索引

| 主題 | 報告 | 程式碼/產物 |
|---|---|---|
| 印表機通訊協議 | [protocol.md](protocol.md) | [niimbot_frame.py](niimbot_frame.py) (codec, self-test OK) |
| 標籤設計與渲染 | [label_design.md](label_design.md) | [label_render.py](label_render.py), `out/` |
| App 架構與雲端 | [app_architecture.md](app_architecture.md) | `extract_urls.py`, `endpoint_evidence.py` |
| macOS/Windows 實作計畫 | [cross_platform_plan.md](cross_platform_plan.md) | — |
| 專案決策 | [decisions.md](decisions.md) | — |
| BLE 封包實驗 | [lab/README.md](lab/README.md) | [lab/niimbot_lab.py](lab/niimbot_lab.py) |
| 實機驗證 + 韌體靜態分析 (2026-12-25) | [d11pro_verified.md](d11pro_verified.md) | `lab/probe_spp.py`, `lab/probe_spp_edge.py` |

## 1. 通訊協議

- 架構：Flutter UI → platform channel `com.niimbot.niimbot_connector` → Java SDK
  `com.gengcon.www.jcprintersdk`（DexVMP 保護，但字串池保存在 `libdatajar.so`）。
- 封包：`55 55 | cmd | len | data | bcc | AA AA`，bcc = XOR(cmd..data)。
  另有 16-bit 長度變體（0x8d gray row）、CRC32 韌體變體、Connect 專用的 `0x03` 前綴。
- 傳輸：BLE GATT（NOTIFY + WRITE_NO_RESPONSE）、classic SPP、Wi-Fi（UDP 廣播發現 →
  TCP socket）、雲端 MQTT（印表機↔雲端；App 透過 `print.niimbot.com` GraphQL 管理 session）。
- 列印流程：PrintStart → PageStart → SetPageSize → row (0x83/0x84/0x85/0x8d/0xa7)
  → PageEnd → PrintEnd（輪詢 PrintStatus）。
- 已驗證：`niimbot_frame.py --selftest` 6 組向量通過；`lab` dry-run 產生合法封包。

## 2. 標籤設計與渲染

- 文件模型：毫米制 JSON（`width`, `height`, `elements[]`, `values[]`, `profile`,
  `usedFonts`），元素含文字、條碼、QR、圖片、表格、線、圖表、日期、流水號等。
- 管線：`layoutJson` → `canvasJson` → `renderJson`；`layout_forge` → Go `liblego.so`
  （Yoga flex + Skia 文字度量）；`niimbot_flutter_canvas` 為編輯器。
- 原生渲染：`libniimbot_canvas_image.so`（`NBCanvasImageApi`: `nDraw`, `mmToPixel`），
  Skia Paragraph + 內嵌 Zint（條碼/QR）+ Leptonica/Doxa（影像）。
- 幾何：`pixels = round(scale * min(mm, 5000), 6)`，`scale` = dots/mm；203/300 dpi 由
  `paccuracyName` 決定。
- 16 階灰階：Rec.601 亮度、`level = clamp(round(v/16), 0, 15)`、輸出 `level*17`，
  誤差擴散核 5/16、2/16、6/16、3/16。
- 條碼對應：native `codeType` → Zint 表（如 17-20 Code128、31 QR、32 PDF417、33 DataMatrix）。
- 已驗證：`label_render.py` 可將內建 C1 模板渲染為 203 dpi、240×48 dots、1440 bytes。

## 3. App 架構與保護

- Flutter-first hybrid（FlutterBoost、Capacitor、uni-app webview），DexVMP/SecNeo 保護
  （`libDexHelper.so`, `libdexvmp.so`, `libdexjni.so`, `libdatajar.so`）。
- 雲端：`print.niimbot.com`（prod）/ `print.jc-test.cn`（test）：
  REST `/api`、GraphQL `/graphql/`、`wss://.../graphql` 訂閱；資源 `oss-print.niimbot.com`。
- 憑證 pinning：`*.niimbot.com`、`*.jc-test.cn`。
- 儲存：Isar（模板/歷史）、Hive（HTTP cache）、sqflite、shared_preferences。

## 4. macOS / Windows 實作

- 建議：Rust workspace（`niimbot-protocol`, `niimbot-transport`, `niimbot-render`,
  `niimbot-client`, `niimbot-cli`）+ Tauri v2 GUI（React/Konva）。
- BLE：`btleplug` 同時覆蓋 macOS CoreBluetooth 與 Windows WinRT。
- v1 僅支援 BLE；Wi-Fi（nety WebSocket）列為後續研究。
- 里程碑 M0–M5（連線 → 狀態 → 測試列印 → 編輯器 → Wi-Fi）見計畫文件。

## 5. 已驗證 vs 待硬體確認

已在本機驗證：
- frame codec self-test（6 vectors）
- `lab print --dry-run`（PrintStart/PageSize/row 封包）
- `label_render.py` 渲染內建模板並輸出打包列

待 D11 Pro 實機：
- BLE 位址與 GATT characteristic（`scan` / `status`）
- protocol version、max send size
- PrintStart / SetPageSize 變體選擇
- 實際列印測試標籤

## 6. 下一步

1. 接上 D11 Pro：`python lab\niimbot_lab.py scan` → `status` → `print`。
2. 若列印異常，用 Android HCI snoop（btsnoop）抓官方 App 流量，與 lab 封包 diff。
3. 協議穩定後開始 Rust protocol crate，將 `label_render.py` 的渲染邏輯移植到 `niimbot-render`。
