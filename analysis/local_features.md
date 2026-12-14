# Local (device-side) feature inventory - NIIMBOT app v6.7.2

**Target:** `com.gengcon.android.jccloudprinter` v6.7.2 (XAPK, arm64-v8a)
**Device focus:** D11 Pro (300 dpi, 142 dots, Bluetooth only), other models best-effort
**Context:** authorized interoperability research on the researcher's own printer; evidence read-only
**Date:** 2026-12-14
**Scope:** everything the app can do **without** NIIMBOT's cloud - printing, consumables/RFID, device management, fonts, the editor/document model and LAN transports - with our implementation status.

---

## 0. How to read this report

### 0.1 Evidence notation

| Tag | Source |
|---|---|
| **D** | `libs/lib/arm64-v8a/libdatajar.so` - DEX string pool of the DexVMP-protected Java printer SDK. Offset is the byte offset of the string in the file. |
| **A** | `libs/lib/arm64-v8a/libapp.so` - Flutter Dart AOT snapshot. Offset is the byte offset of the string in the file. |
| **S** | `app_strings.txt` - ASCII string dump of `libapp.so`. `S:<line>` is the line number. |
| **C** | Native library (named in the cell), e.g. `libniimbot_canvas_image.so`. |
| **P** | `xapk/base/apktool/assets/flutter_assets/assets/config/printerList.json` (also `analysis/printerList.json`). |
| **F** | `xapk/base/apktool/assets/fontConfig.json`. |

Offsets were located with `analysis/search.py`, `scan.py` and `ctx.py`; the exact commands are in Appendix A. Names are the SDK's own class/field/constant names as they survive in the string pool - they are *names*, not decompiled logic (the code is virtualized).

### 0.2 Status legend

| Status | Meaning |
|---|---|
| **done** | implemented in this repo, covered by tests or the mock printer |
| **partial** | some layer exists (opcode constant, Python lab, renderer, editor UI) but the feature is not end-to-end |
| **missing** | nothing implemented |
| **n/a** | not a feature of the official app according to the available evidence (not a gap on our side) |

Path notation: `analysis/lab/` = Python packet lab, `rust/` = Rust workspace, `app/` = Tauri + React editor, `analysis/` = reports/reference code.

### 0.3 What "local" means here

`analysis/app_architecture.md` (line 16) states it explicitly:

> direct BLE/Wi-Fi printing, canvas editing, local templates and print history work without a cloud account (there are explicit "unlogged-in template" and offline-fallback paths). Cloud templates, cloud files, VIP, messages, AI/OCR, cloud (MQTT) printing and shop/payment require an account.

So a feature is counted as **local** when it runs on the phone/desktop plus the printer over BLE, classic SPP, Wi-Fi (LAN) or USB, or entirely on-device (editor, local DB, font files).

---

## 1. Print settings and print jobs

The print settings live in `niimbot_print_setting_plugin` (`print_setting_manager.dart` **A 0x15ad09**, `print_page_manager.dart` **A 0x116abe**, `model/print_data.dart` **A 0xd0026**, `model/print_paramter.dart` **A 0xf6656**) and are executed by the Java SDK.

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 1.1 | Bitmap print job | **D** `PRINT_START` 0x19bd36d, `END_PAGE_PRINT` 0x1926069, `END_PRINT` 0x192607f; **D** `pageStart` 0x1a38b0a, `pageEnd` 0x1a38a74, `endPrint` 0x1a081ad | PrintStart → PageStart → SetPageSize → rows → PageEnd → PrintEnd | **done** - `rust/crates/niimbot-transport/src/session.rs` (`print_job`), `rust/crates/niimbot-mock`, `analysis/lab/niimbot_lab.py`, `analysis/lab/mock_printer.py`. Note: the Tauri `print_label` command is still a stub (`app/src-tauri/src/lib.rs`) and the Print button is disabled |
| 1.2 | PrintStart payload variants (1/2/7/9 B) | **D** `PRINT_START` 0x19bd36d; public layout cross-ref in `analysis/protocol.md` §4.2 | Page count, page color, speed byte | **done** - `rust/crates/niimbot-protocol/src/payload.rs` (`print_start_payload`), `lab` |
| 1.3 | SetPageSize variants | **D** `setPageSize` 0xe36073, `SendPageSizeBean` 0x1967913 | Rows / columns / copies; public docs list 2/4/6/9/13/45-byte variants | **partial** - `payload.rs` supports 2/4/6 only |
| 1.4 | Density | **D** `PRINT_DENSITY` 0xd60f84, `SetDensity` 0x2432d2, `setDensity` 0x2df340, `GET_PRINTER_DENSITY_SUCCESS_HEAD` 0x194d004; **A** `printDensity` 0x153d29, `_printDensity` 0xba526 | Head energy; per-model range | **partial** - opcode `SET_DENSITY` in `rust/.../opcodes.rs`, Python lab `--density`; no session method, no UI, no mock |
| 1.5 | Speed | **D** `PRINT_SPEED` 0xd60fb2, `setSpeed` 0x2e5cfc, `GET_PRINTER_SPEED_SUCCESS_HEAD` 0x194d265; **A** `printSpeed` 0x1250d5 | Feed speed; also a PrintStart byte | **partial** - speed byte in PrintStart (rust), lab `--speed`; `SET_SPEED` (0x22) never sent |
| 1.6 | Copies / quantity | **D** `PRINT_COPIES` 0xd60f66; **A** `printCopies` 0x2d161e | Number of copies | **done** - `PrintOptions.copies` in session and page-size variant 6; separate `PRINT_QUANTITY` (0x15) not sent |
| 1.7 | Print mode: thermal vs heat-transfer | **D** `SET_PRINT_MODE_THERMAL` 0x19ca022, `SET_PRINT_MODE_HEAT_TRANSFER` 0x19c9fd2, `SET_PRINT_MODE_ACCEPT` 0x19c9fa6, `SET_PRINT_MODE_REJECT` 0x19ca00b, `SET_PRINT_MODE_NO_SUPPORT` 0x19c9ff0, `HEAT_TRANSFER_MODE` 0x194ee31, `GET_PRINTER_PRINT_MODE_SUCCESS_HEAD` 0x194d1a5; `PrintModeResult` 0x1967210; **P** `printModeValue` 1/2 | Selects direct thermal or ribbon transfer; catalog declares per consumable | **missing** |
| 1.8 | Label / paper type | **D** `GET_PRINTER_LABEL_TYPE_SUCCESS_HEAD` 0x194d101, `SET_LABEL_TYPE_SUCCESS` 0x19c9cf9, `SET_LABEL_TYPE_REFUSE` 0x19c9ce2, `LabelTypeResult` 0x1966943, `Constant$LabelType` 0x1967de8, `MAX/MIN_LABEL_TYPE`; **D** `GAP_GAP` 0xccac3d, `GAP_BLACK` 0xccac32, `GAP_HOLE` 0xccac93, `GAP_NONE` 0xccacc9, `GAP_TRANSPARENT` 0x194ca45, `GAP_RIBBON` 0x194ca2f, `GAP_HOLD` 0x194ca1b, `GAP_SIGN` 0x194ca3b, `GAP_LENGTH` 0xccac9d; **A** `setLabelType` 0xce95a | Gap / black-mark / continuous / transparent / ribbon label sensing | **partial** - opcode and lab constant only (`CMD_SET_LABEL_TYPE`) |
| 1.9 | Page color: single / double / multi-order / gray | **D** `generateSingleColorPageData` 0x1a0c3e0, `generateDoubleColorPageData` 0x1a0c1db, `generateMultiorderColorPageData` 0x1a0c26d, `generateDiffLineData` 0x1a0c1c5, `generateBlankLineData` 0x1a0c038; **A** `isDoubleColorLabel` 0x20ccfa, `paperColor` 0x193b42, `paperColorIndex` 0x11c662, `supportSixteenGrayPrint` 0x2db9b0, `keepSixteenGray` 0x122dae, `applySixteenGrayImageDefault` 0x260fef | Chooses 1-bit, two-color (red/black) or 16-level gray page encoding; paper color list per template (`paperColor: ["0.0.0","230.0.18"]`) | **partial** - color byte in PrintStart; 16-level quantizer in `analysis/label_render.py` (section 5.7 of `label_design.md`); Rust renderer is 1-bit only; `0x8a`/`0x8d` rows not implemented in session |
| 1.10 | Row encodings | **D** `PageData$LineData` 0x19692b1, `PageData$BlockData` 0x1969276; row opcodes 0x83/0x84/0x85/0x8a/0x8d | Full, empty-run, indexed, two-color, gray rows | **partial** - `0x85`/`0x84` done; `0x83`, `0x8a`, `0x8d` constants only |
| 1.11 | Compression (LZO command / image) | **D** `MiniLZO.java` 0xd591e3, `Lcom/niimbot/printsdk/minilzo/Minilzo;` 0x19a0ca0, `ImageCompressUtil.java` 0x1951a59, `.../util/ImageCompressUtil;` 0x196b9d7, `sendCompressMode` 0x1a4127b, `sendCompressData` 0x1a41269, `isSupportCommandCompress` 0x1a1d760, `isSupportImageCompress` 0x1a1d7cf, `getCompressCommand` 0x1a0e817, `getCompressImage` 0x1a0e82b | LZO1X command/image compression (0x87 / 0xa7) | **missing** - opcodes defined only; `libminilzo.so` shipped by the app |
| 1.12 | Half cut | **D** `GET_HALF_CUT_HEAD` 0x194ccef, `SET_HALF_CUT_SUCCESS` 0x19c9c99, `SET_HALF_CUT_FAIL` 0x19c9c86, `HalfCutResult` 0x1966729, `HalfCutSupportResult` 0x196675c; **A** `setHalfCut` 0xf9baf, `isHalfCut` 0xaf594, `SDKHalfCutSupportResult` 0x193354 | Partial-depth cut between labels | **missing** |
| 1.13 | Cutter (full cut), offset, count | **D** `CutterInfoResult` 0x19665ee, `OnCutterStatus` 0x1966bdf, `OnCutterPressStatus` 0x1966ba6, `CUTTER_STUCK` 0x1935d43, `cutDepth` (field), `getCutterInfo`; **A** `cutterOffsetMm` 0x118e72, `setCutterOffset` 0x17cf3f, `getCutterOffset` 0x184e03, `cutterCount` 0xb0df0, `updateCurrentPrinterCutterCount` 0x139da5, `K4 Cutter` 0x1b341d, `get:isSupportAutomaticCutter` 0xf5b86 | Cuts labels; K4 has an offset and usage count | **missing** - note: `printerList.json` has `isSupportCutter=false` and `cutterType=NONE` for all 80 bundled models, yet the code supports K4-class cutters, so cutter capability is a runtime/firmware property, not catalog-only |
| 1.14 | Print preview | **A** `print_preview_widget.dart` 0xf388a, `PrintPreviewPage` 0x1c6283, `PrintPreviewColorUtil` 0x1dbf1d, `PrintPreviewImageUtil` 0x160c8b, `PrintPreviewDoseValueUtil` 0x15d023, `PrintPreviewSnapshot.capture` 0x1d0bbb, `print_preview_request_cache.dart` 0x269f01 | Pre-renders each label as the printer would (colors, doses) before sending | **partial** - canvas preview plus PNG export (Toolbar export); no printer-accurate preview |
| 1.15 | Print status / progress / errors | **D** `PRINTER_STATUS` 0x19bd2ba, `PRINTER_STATUS_HEAD` 0x19bd2e5, `PRINTING_PROGRESS` 0xd60ed8, `PRINTER_PAGE_INDEX` 0x19bd2a6; errors `LACK_PAPER` 0x1956939, `NO_RIBBON` 0x19b653b, `NO_PRINTER_HEAD` 0x19b64f3, `COVER_OPEN` 0x1934984, `OVERHEAT` 0x19bb92e, `LOW_BATTERY` 0x195796c, `PAPER_OUT_EXCEPTION` 0x19bc8b8, `BATTERY_EXCEPTION` 0x192e065, `TEMPERATURE_LOW` 0x19d0c32, `PRINTER_HEAD_LOOSE` 0x19bd20c | Page index, print %, feed %, error code | **partial** - `PrintStatus` parse + `error_code` in `session.rs`; lab prints percentages; no error-code → message table, no UI feedback |
| 1.16 | Pause / resume / cancel | **D** `PRINT_PAUSE` 0x19bd33a, `PRINT_CANCELING` 0x19bd30c, `PRINT_STATE_CANCEL` 0x19bd37a, `PRINT_STATE_PAUSE` 0x19bd3c7, `PRINT_STATE_PAUSE_ING` 0x19bd3f1, `PRINT_STATE_PAUSE_END` 0x19bd3da, `ALLOW_CANCEL_PRINT_JOB` 0x192604b, `CANCEL_PRINT_JOB` 0x193395f, `GET_CANCEL_PRINT_HEAD` 0x194cc2c, `COMMAND_PAUSE_PUSH` 0x193455c, `COMMAND_RESUME_PUSH` 0x1934582 | Stops/pauses a running job | **missing** - `PRINT_CANCEL` opcode defined only |
| 1.17 | Test page | **D** `testPageMaxTime`; no dedicated test-print command string found | Prints a self-test label | **missing** |
| 1.18 | Heartbeat | **D** `HeartBeatConstant` 0x1968d0e, `HeartbeatThread` 0x1968d4e, `HEART_BEAT_DATA_LENGTH_17/20/26/27`; **A** (protocol.md) | Keeps the link alive, carries status/battery | **done** - `PrinterSession::heartbeat`, mock |
| 1.19 | Batch print (many templates/rows) | **A** `startBatchPrint` 0x12ac9e, `batchPrintTemplates` 0xbcea4, `getBatchPrintTemplate` 0x28d9c3, `checkBatchPrintSources` 0x1b3fca, `hotBatchPrint` 0x1251b4, `getUnVipBatchPrintCount` 0x216252 | Prints a list of templates/rows in one flow (some paths VIP-gated) | **partial** - `analysis/lab/batch_print.py` generates one label per value; no app batch UI |

D11 Pro specifics from the catalog (**P**): 300 dpi, `maxPrintWidth` 15 mm, `maxPrintHeight` 200 mm, `printDirection` 90, `printMethodCode` 2 (centered), `isSupportCalibration` true, `rfidType` 1, `paperType` "5,1", consumables are thermal only (`printModeValue` 1), width fixed 12 mm (`widthSetStart=widthSetEnd=12`), density range 1-5 default 3, default label 30 x 12 mm.

---

## 2. Consumables and RFID

The SDK has a full RFID subsystem (`RFIDConnectionProxy`, `RfidDataUtil`, `PrinterSupportrWriteRfid`), and the app shows paper/ribbon cards, remaining capacity and template replacement.

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 2.1 | Paper tag read | **D** `Lcom/gengcon/www/jcprintersdk/util/RfidDataUtil;` 0x196baf6, `getRfidData` 0x1a147f6, `OnPaperRfidStatus` 0x1966d50, `RFID_UUID` 0x19c63aa, `RFID_BARCODE` 0x19c6232, `RFID_CAPACITY` 0x19c625a, `RFID_READ_TOTAL_NUMBER` 0x19c6352, `RFID_READ_SUCCESS_NUMBER` 0x19c630d, `RFID_RETRY_TIMES` 0x19c636a | Reads the paper chip (UUID, barcode, capacity, read counters) | **partial** - `RFID_INFO` 0x1a opcode + response mapping in `opcodes.rs`/`lab`; no read command implemented |
| 2.2 | Ribbon tag read | **D** `RFID_UUID2` 0x19c63b5, `RFID_CONSUMABLES_TYPE` 0x19c627a, `OnRibbonRfidStatus` 0x1966f21; **A** `handleRibbonRfidStatusCallback` 0x100524, `ribbonSerial` (S:16720) | Reads the ribbon chip (thermal-transfer models) | **missing** |
| 2.3 | Tag write / programming | **D** `PrinterSupportrWriteRfid` 0x196b61e, `writeTag` 0x2f4233, `RfidSuccessResult` 0x19678a6, `RFID_TAG_NOT_WRITTEN` 0x19c637c, `isPrinterSupportWriteRfid` 0x1a1d3db; **A** `syncRfidReplaceTag` 0xc00fe | Writes template/counters back to the chip | **missing** |
| 2.4 | Chip info and counters | **D** `RFID_ALL_PAPER_METRES` 0x19c621b, `RFID_USED_PAPER_METRES` 0x19c6392, `RFID_HISTORY_PAPER_METRES`, `RFID_HISTORY_PAPER_METRES_STATUS_CODE`, `RFID_DEFAULT_STATE` 0x19c6291, `RFID_CLASS_CODE` 0x19c6269, `RFID_BATCH_SERIAL_NUMBER` 0x19c6240, `RFID_PRINTER_MIN_PRINT_DENSITY_LEVEL` | Remaining/used paper, batch serial, density floor | **missing** |
| 2.5 | RFID template / replace flow | **A** `generateRfidReplaceTemplate` 0xb09d3, `getRfidReplaceTemplate` (S:36500), `RfidReplacePromptSession` (S:37881), `_replaceByRFIDTemplate@2569364705` 0x10855e, `_nativeQueryRfidTemplateByScanCode oneCode=` 0xd1b02, `rfid_bind_page.dart` (S:18688), `package:niimbot_template/rfid_bind/rfid_info.dart` (S:33338) | When a tag is scanned, loads the matching template and offers replacement | **missing** |
| 2.6 | RFID status UI (paper/ribbon cards) | **A** `RfidInfoManager.` 0xe54e9, `updateCurrentPrinterRFIDData` 0xe7b61, `updateCurrentPrinterRibbonRfidStatus` 0xeb4b6, `_RfidCard@4382372452` 0xed74b, `home_rfid` (S:21969), `ribbon_remaining` (S:20932) | Home-screen consumable card with colors, remaining level | **missing** |
| 2.7 | Region lock | No printer-side region-lock string found. `regionCodeSetByUser` (S:15332), `requestIpRegionIfNecessary` (S:26253), `phoneSupportSwitchRegion` (S:26305), `deviceRegionCode` **D** 0x1a061be are account/IP/device-info fields, not consumable locks | - | **n/a** - no local evidence; region is an account/cloud concept |

---

## 3. Device settings and management

Printer settings UI lives in `package:text/pages/printer_setting/*` (**A** `printer_setting` paths, e.g. `short_press_key_function_page.dart` 0xe0ed0, `short_press_key_function_contain_page.dart` 0x1c9b1e, `short_press_key_function_time_format_page.dart` 0xc16d4) with helpers in `package:text/connect/key_function_config_helper.dart` 0xd13be.

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 3.1 | Paper / label calibration | **D** `CALIBRATION_SUCCESS` 0x19337ca, `CALIBRATION_FAIL` 0x19337b8; **A** `_startCalibration@2442452821` 0x1051b2, `_showCalibrationResult@2442452821` 0x1c1c38, `PaperCalibrationPage` 0x1ad2cd, `paper_calibration_page.dart` 0x149a4b, `getPaperCalibration` 0xf9d0b, `isSupportCalibration` 0xbe67a | Learns label length / gap so labels align | **missing** |
| 3.2 | Positioning calibration (head offset) | **D** `POSITIONING_CALIBRATION` 0x19bce51, `GET_POSITIONING_CALIBRATION_RESULT_HEAD` 0x194ce0c, `ALLOW_SET_POSITIONING_CALIBRATION` 0x19260c9, `PositioningCalibrationResult` 0x1967167; **A** `setPositioningCalibration` 0x18334d, `getPositioningCalibrationResult` 0x1c8503, `SDKPositioningCalibrationResult` 0x191154 | Fine x/y alignment of the print on the label | **missing** |
| 3.3 | Tube / cable calibration | **A** `setTubeCalibration` 0xc7fa3, `_handleTubeCalibration@2430454347` 0x115874, `showTubeCalibrationLengthDialog` 0x15b24c, `_setTubeCalibrationLength@2430454347` 0x15b594, `TubeCalibrationLengthFilter.kt` | Cable/tube label length | **missing** |
| 3.4 | Paper info (tag/gap/blind zone) | **D** `PaperInfo` 0x19670cc, `PaperInfoResult` 0x19670fb, `getPaperInfo` 0x1a130fd, `paper_info_tv` 0xe1c60e; **A** `showTagPaperInfoPopup` 0x2bcdaa, `generateTemplateWithTagPaperInfoData` 0x14e336 | Shows the detected paper type and blind zone; can generate a template | **missing** |
| 3.5 | Auto shutdown time | **D** `GET_PRINTER_AUTO_SHUTDOWN_SUCCESS_HEAD` 0x194cf57; **A** `setAutoShutdownTime` 0xdfe6f, `getAutoShutdownTime` 0x25490b, `isAutoShutdown` 0x123f25, `setPrinterAutoShutdownTime` 0x1abcf8, `autoShutdown` 0x1f0501 | Idle power-off timer | **missing** |
| 3.6 | Key functions (short-press) | **D** `GET_KEY_FUNCTION_HEAD` 0x194cd71, `SET_KEY_FUNCTION_SUCCESS` 0x19c9cc8, `SET_KEY_FUNCTION_REFUSE` 0x19c9caf, `KeyFunctionBean` 0x1966894, `KeyFunctionResult` 0x196690c; **A** `getKeyFunction` 0x138a20, `setKeyFunction` 0x19f644, `KeyFunctionConfigHelper` 0x1307f7, `PrinterKeyFunction` 0x2e70c4 | Assigns actions to the printer button (feed, print, etc.) | **missing** |
| 3.7 | Volume | **D** `GET_VOLUME_LEVEL` 0x194d408, `GET_VOLUME_LEVEL_HEADER` 0x194d41a, `SET_VOLUME_LEVEL_SUCCESS` 0x19ca190, `SET_VOLUME_LEVEL_REFUSE` 0x19ca177, `MSG_SET_VOLUME` 0x22f392; **A** `_applyVolume@812128454` 0x1def18 | Buzzer volume | **missing** |
| 3.8 | Reverse feed | No static evidence in v6.7.2 strings (`feed back`, `reverse feed`, `paper feed` searched; only unrelated `FEEDBACK_*` hits) | - | **n/a** (no evidence) |
| 3.9 | Bluetooth address / MAC | **D** `BluetoothAddressResult` 0x196638e, `getBluetoothAddress` 0x1a0d75d, `getPrinterBluetoothAddress` 0x1a13b64, `D11_SUPPORT_GET_MAC_ADDRESS` 0x193fefd, `B3S_SUPPORT_GET_MAC_ADDRESS_SOFTWARE_VERSION` 0x192deb3, `checkPrinterMacAddress` 0x19f8e10 | Reads the printer's BT MAC | **partial** - `lab info --type` can query an arbitrary PrinterInfo key; no dedicated field/UI |
| 3.10 | Firmware / software version | **D** `GET_PRINTER_SOFTWARE_VERSION_SUCCESS_HEAD` 0x194d239, `getPrinterSoftwareVersion` 0x1a13e7f, `firmwareVersion` 0xdd05c7 | Shows firmware version | **partial** - generic PrinterInfo query in lab only |
| 3.11 | Firmware update (local flashing) | **D** `FIRMWARE_UPDATE`, `UpdateFirmware` 0x196bc95, `FirmwareFileParsingUtil` 0xd3e672, `OnFirmwareUpgrade` 0x1966ce0, `CRC_VERIFY_FAIL`, `CONFIRM_RECEIVE_DATA_SUCCESS_CRC`; 0xF5/0x91/0x9B/0x9C/0x92 in `opcodes.rs` | Sends a firmware image over BLE (download of the image itself is cloud) | **missing** - CRC32 frame codec exists in `analysis/niimbot_frame.py` |
| 3.12 | Printer usage counters | **D** `usedPaperMetres` 0xe487da, `userPrintCount` 0xe48a17, `finishedPrintCount` 0x1a09e7b, `allPaperMetres` 0x19f2637, `printCount` 0xe20d2f; **A** `getPrinterUsage` 0xd3d90, `SDKPrinterUsageResult` (S:79608), `usedPaperMeters` (S:80380) | Meters of paper and labels printed | **missing** |
| 3.13 | On-device printer history | **D** `PrinterHistoryResult` 0x196736e, `PrinterHistory` 0x1967325, `PrintingHistoryData` 0x19677ed, `PrintHistoryInfo` 0x1964323, `getPrinterHistory` 0x1a13cb8, `isSupportGetPrinterHistory` 0x1a1d77a | Per-label print log stored by the printer | **missing** |
| 3.14 | App print history (local DB) | **A** `print_history_model.dart` 0x18ed9f, `PrintHistoryWidget` 0x14a2c8, `fetchTemplatePrintHistory` 0xc63ef, `getLocalTemplatePrintHistory` 0x111c01, `deletePrintHistoryByUniqueIds` 0x15ed7c | Local Isar history of printed labels (thumbnails, reprint) | **missing** |
| 3.15 | Printer reset | **D** `SET_PRINTER_RESET` 0x19c9dee, `setPrinterReset` 0x1a478bc, `printerResetSetterInstructionSend` 0x1a3b59a; **A** `_setPrinterReset@2430454347` 0x264460, `setPrinterResetWrap` 0x26e19e, `setPrinterReset` 0x2b968e | Resets printer state/settings | **missing** |
| 3.15b | Clear local caches / data | **A** `clearFontCache` (S:25585), `clearPrintDataLog` 0xf185c, `clearPrintDataLogs` 0x1fa5f5 | Local data cleanup | **missing** |
| 3.16 | Battery / electricity | **D** `BATTERY_EXCEPTION` 0x192e065, `LOW_BATTERY` 0x195796c, `DEVICE_CHARGING` 0x19407be, `BATTERY_LOW_THRESHOLD` 0xca8c76; **A** `SDKElectricityResult` 0x1939f3, `electricityLevel` 0x1eb8cb, `charging` 0x23530d, `handleElectricityCallback` 0x2121a4 | Battery %, charging state | **partial** - raw `0xB5`/heartbeat bytes are exposed but not parsed into battery; no UI |
| 3.17 | Printer info key/value queries | **D** `PrinterInfo{printerSoftwareVersion='` 0x19c49d4, many `*PrinterInfoGetter/Setter` classes (e.g. `AutoPrinterInfoGetter.java` 0x192c76b) | Model, serial, version, head, etc. | **partial** - `lab info --type 0xNN` implements the generic 0x40 request |
| 3.18 | Cover / head / temperature status | **D** `COVER_OPEN` 0x1934984, `NO_PRINTER_HEAD` 0x19b64f3, `OVERHEAT` 0x19bb92e, `TEMPERATURE_LOW` 0x19d0c32, `PRINTER_HEAD_LOOSE` 0x19bd20c | Status/error reporting | **partial** - error byte parsed only in print status |

---

## 4. Fonts

The app has a two-tier font system: a **local manager** (`LocalFontManager`, `FontCategory`, `UserFont`) for bundled/user fonts and a **network manager** for the downloadable catalog.

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 4.1 | Local font manager | **A** `LocalFontManager|loadLocalAllFontList` 0x1c897a, `LocalFontManager|loadLocalFontClassify` 0x148a40, `LocalFontManager|loadLocalUserFontList` 0x268569, `loadLocalFontCategory` 0x147ce7, `FontManager._internal` 0x60246, `package:niimbot_flutter_canvas/src/model/font/font_manager.dart` 0x56714 | Scans font files on disk, builds the font list and categories | **missing** |
| 4.2 | Font classification | **A** `FontCategory` 0x2d2e15, `FontCategory.fromJson` 0x139b81, `assembleFontCategory` 0x1ebb69, `CanvasFontCategoryData` 0x167130, `autoSelectFontCategory` 0x1612df, `key_font_category` (S:71133) | Groups fonts by language/style, auto-picks a category for text | **missing** |
| 4.3 | User / custom fonts | **A** `UserFont` 0x27881b, `assembleUserFontList` 0x182069, `updateUserFont` 0x12d3b7, `_uploadCustomFont@2942283369` 0x2d2a6b, `custom_and_vip` dir 0x2ca416 / 0x13bb96, `key_user_font_list` 0x2d2933 | Imports user font files and persists them | **partial** - editor `font_family` and `font_path` fields (`app/src/types.ts`, `document.rs`), but no import/management UI |
| 4.4 | Bundled label fonts | **F** `fontConfig.json` = `ZT001.ttf, Arabic.ttf, Thai.ttf, emoji.ttf` + 50 mm size presets; APK assets include ZT063, ZT825, ZT842, Thai, Arabic, Harmony, Korean, kmf (see `label_design.md` §5.4) | Fonts shipped for offline rendering | **missing** - our renderer uses OS fonts (fontdue); no ZT fonts bundled, no size preset list |
| 4.5 | Font fallback (CJK / Thai / Arabic / Korean / Khmer / emoji) | **C** `libniimbot_canvas_image.so`: `FontCollection`, `defaultFallback: unicode=0x%04X, locale='%s'`; **A** `fontFamilyFallback` 0xc35b2, `FallbackStrategy` 0x1373ab, `_resolveLocalFallback@4458335682` 0x150232 | Picks a fallback font per glyph | **partial** - CSS fallback stack in the app (`app/src/fonts.ts`); Rust renderer uses a single font, no fallback |
| 4.6 | Font size presets | **F** `fontSize` array in mm; **A** `_fontSizeMap200DPI`, `_fontSizeMap300DPI` (label_design §6.2) | DPI-normalized size presets | **partial** - free numeric mm input, no presets |
| 4.7 | Cloud font catalog | **F** `fontlib_zh-cn.json` (130 fonts, `classify`, `isVip`, `path` on `oss-print*.jc-test.cn`); **A** `NetWorkFontManager|requestFontListFromNet` (S:100844), `downloadFont` (S:39206) | Downloadable VIP fonts | **n/a** - cloud, excluded (section 7) |

---

## 5. Editor elements and document model

The design document is `niimbot_template`'s `TemplateData` (mm JSON: `width`, `height`, `elements[]`, `values[]`, `profile`, `usedFonts`, ...). Element model files are in `niimbot_template/models/elements/` and the editable wrappers in `niimbot_flutter_canvas/src/model/element/` (see `label_design.md` §3).

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 5.1 | Text element | **A** `text_element.dart` 0x281e54, `TextElement`; **C** `TextJson`, `DrawTextElement`, `DrawText2` | Text box with font, size, style, alignment, spacing, fitting mode | **done** - `app/src/types.ts` TextElement, `rust/.../document.rs` + `text.rs` |
| 5.2 | Paragraph / rich text | **C** `RichText`, `RichText::ParsingJson`; **A** `flutter_quill` package referenced | Multi-run paragraphs, line modes | **partial** - plain multi-line text only |
| 5.3 | Table element | **A** `table_element.dart` 0x10acf0, `table_cell_element.dart` 0xe310a, `table_combine_cell_element.dart` 0x2da2bc, `TableElement.fromJson` 0x21496, `cloneTableElementCells` 0x23534; **C** `TableJson`, `DrawTable`, `DrawTableGridLines` | Grid with per-cell text, merged cells, column widths | **missing** |
| 5.4 | Graph element | **A** `graph_element.dart` 0x1b8c94, `GraphElement.fromJson` 0x102489, `GraphElement.fromLineElement` 0x61028; **C** `GraphJson`, `DrawRects`, `DrawOvals`, `DrawRoundRect` | Rectangles/ellipses with line type, radius, dash | **missing** |
| 5.5 | Line element | **A** `line_element.dart` 0x21a147, `LineElement.fromJson` 0x45537; **C** `LineJson`, `DrawLines` | Straight lines with dash/width | **missing** |
| 5.6 | Date element | **A** `date_element.dart` 0xf29e3, `DateElement.fromJson` 0x77179, `processDateElementV2` 0x63563, `DateElementHelper` 0x19767; **C** `DateJson` | Date/time with format strings | **missing** |
| 5.7 | Serial number element | **A** `serial_element.dart` 0x291ab4, `SerialElement.fromJson` 0x94350, `SerialElementFormat` 0x27251, `serial_value_type.dart` 0x15c409; **C** `SerialJson` | Auto-incrementing serial fields | **missing** |
| 5.8 | Material element | **A** `material_element.dart` 0x2cb2d1, `MaterialElement.fromJson` 0x20116, `MaterialElementType` 0x95774 | Binds a consumable/material preset | **missing** |
| 5.9 | Value / bind element | **A** `value_element.dart` 0x1aa74f, `ValueElement`, `bind_element.dart` 0x19a1c1, `BindElement.fromJson` 0x62176 | Binds an element to a value or data source | **partial** - flat `{key}` placeholders against `values` map (`document.rs::resolve_placeholders`, `app/src/document.ts::resolveTemplate`) |
| 5.10 | Value tree (text / serial / composite) | **A** `template_value_type.dart` 0x1fc109, `text_value_type.dart` 0x2d844e, `serial_value_type.dart` 0x15c409, `composite_value_type.dart` 0x27a4e7 | Hierarchical values with delimiters, per-element binding | **partial** - flat string map only |
| 5.11 | Color element / paper color | **A** `color_element.dart` 0x1370e7, `ColorElement.fromJson` 0x97925, `paperColorIndex` 0x11c662, `hasPaperColorElement` 0x45022, `_isNearBlackPaperColor` 0x83321 | Paper color patches for multi-color stock | **missing** |
| 5.12 | Image element | **A** `image_element.dart` 0x13bea4, `imageProcessingType` 0x1167c8, `_imageProcessingTypeWidget@2904442693` 0x16ee6d; **C** `ImageJson`, `ProcessBinaryImage`, `ProcessV16GrayImage`, `ProcessPdfImagePipeline`, `MeanThresholdAlgorithm` | Embeds an image with processing (threshold, grayscale, document enhance) | **done** - app image insert (data URL/URL), Rust `ImageElement` PNG threshold (`image_element.rs`) |
| 5.13 | Barcode element | **A** `bar_code_element.dart` 0x2a4670; **C** `BarCodeJson`, `BarcodeHelper::CovBarCodeType` (19-entry Zint table, `label_design.md` §5.5) | 1D symbologies, HRI text | **done** - app: 8 symbologies (`document.ts`); Rust: code128/code39/ean13/ean8/itf (`codes.rs`); official supports codeType 16-28 via Zint |
| 5.14 | QR code element | **A** `qr_code_element.dart` 0x23b5f7; **C** `QrCodeJson`, `GetQrBitmap`, `CovcorrectLevel` | QR with EC level | **done** - app + Rust (`qrcode`) |
| 5.15 | Data Matrix | **C** Zint sym 71; **A** template `datamatrix` type | 2D Data Matrix ECC200 | **done** - app + Rust (`datamatrix`) |
| 5.16 | Other 2D codes (PDF417, DotCode, Aztec) | **C** Zint table: codeType 32 PDF417, 34 DotCode; Zint errors mention Aztec | Additional 2D symbologies | **partial** - app lists pdf417 in the barcode menu; Rust has none of these |
| 5.17 | Template JSON model | **A** `template_data.dart`, `template_parse.dart`, `template_generate.dart`; bundled `商品模板.json`, `医药价签模板.json`, `c1_default_template_file.json` | Full design document with metadata, paging, profile, usedFonts | **partial** - our `LabelDocument` is a subset (`version,width,height,dpi,values,elements`); `app/src/templates.ts` imports a subset of NIIMBOT templates |
| 5.18 | Templates gallery | **A** bundled `商品模板.json`, `医药价签模板.json`, `c1_default_template_file.json`, `data.json` | Pick a bundled/cloud template | **partial** - template open action exists; gallery is queued in `ROADMAP.md` |
| 5.19 | Excel import / data source | **A** `excel_manager.dart` 0xecff6, `import_excel_helper.dart` 0xbbc04, `excel_bind_info.dart` 0x18a48b, `import_excel` 0x116d0e, `niimbot_calamine_excel_bindings_generated.dart` 0x11b859; **C** `libniimbot_calamine_excel.so`, `libkit.so` | Rows become values; elements bind to columns, one label per row | **partial** - `analysis/lab/batch_print.py --excel` (openpyxl, one column); no editor/rust import |
| 5.20 | PDF import | **A** `pdf_import_tracking.dart` 0x199f39, `pdf_import_session.dart`/`pdf_page_processor.dart`/`pdf_grid_layout.dart` (`label_design.md` §5.10); **C** Doxa in `libniimbot_canvas_image.so`, PDF.js assets | Renders PDF pages to label elements/images | **missing** |
| 5.21 | Scene engine (form schemas, expressions, bindings) | **A** `package:niimbot_scene_engine/src/schema/schema.dart` 0x122555, `expression_lexer.dart` 0xe065f, `expression_catalog_resolver.dart` 0xf9f74, `schema_validator.dart` 0x139735, `scene_binding_resolver.dart`, `scene_compute_graph.dart` 0x14ba6f, `form_field_controls.dart` 0x10c188 | JSON-defined forms that fill templates from expressions/catalogs | **missing** |
| 5.22 | Layout engine (Yoga flex, multi-grid, mirror) | **C** `liblego.so`, `libyogacore.so`; **A** `layout_forge` package, `parseLayoutToCanvasJson`, `mirror_generator`, `multi_grid_initial_service` (label_design §4) | Auto-layout of template areas, mirrors, multi-grid pages | **missing** |
| 5.23 | Rotation / mirror / z-order | **A** template `rotate`, `canvasRotate`, element `zIndex`, `mirrorId`, `isOpenMirror`; **C** `nPrintDraw(..., orientation, ...)` | Page rotation, element stacking | **partial** - z-order by array order; no rotate/mirror in our schema |
| 5.24 | Cable labels / editable regions | **A** `package:niimbot_template/regions/region_manager.dart` (S:23772), `region_info.dart` (S:30058), `cable_region.dart` (S:24823), `layoutCableTextRegion` (S:19405), `EditableRegion` (S:29713) | Cable/tube label regions | **missing** |
| 5.25 | Dithering / image processing modes | **C** `threshold_Algorithm`, `SkBitmapThresholdARGB`, `IM_ErrorDiffusionStucki_F/I`, `MeanThresholdAlgorithm` | Several binarization modes | **partial** - Rust image element hard threshold; Python lab Floyd-Steinberg (`--dither`) |

---

## 6. Transports available locally

| # | Feature | Evidence | What it does | Our status |
|---|---|---|---|---|
| 6.1 | BLE GATT | **D** `MyBluetoothGattCallback.onCharacteristicChanged(` 0xd5a51b, `mBluetoothGatt.writeCharacteristic() start ` 0xe01130, `setCharacteristicNotification` 0xe30b34, `BluetoothConnHelper` 0x196831d; **A** `connectBluetoothPrinter` 0x143d42, `discoverBluetoothPrinter` 0x25ccd8, `NiimbotBluetoothPrinter` 0xc72c3 | Primary wireless link (write-no-response + notify) | **done*** - `rust/.../ble.rs` (btleplug), `app/src-tauri` scan/connect/status, `analysis/lab/niimbot_lab.py` (bleak). *Real-device GATT validation pending (`ROADMAP.md` "Later"). |
| 6.2 | Classic Bluetooth SPP | **D** `NiimbotSppPacket` 0x19681f5, SPP UUID `00001101-0000-1000-8000-00805F9B34FB` 0xc9c278, `LSPP` 0xcd8516, `spp_hint_tv` 0xe3cc33; `B3SPPrintTask.java` 0x192ddd7 | Serial-port-profile link for older models | **missing** |
| 6.3 | Wi-Fi discovery (LAN) | **A** `discoverWIFIPrinter` 0x214774, `stopDiscoverWIFIPrinter` 0x2b348b, `foundWifiPrinter` 0x17d831, `handleFoundWifiPrinter` 0x20b271, `255.255.255.255` 0x11f5ac; **D** `UdpUtil` 0x196bc69, `udp Receiving...` 0xe4576e, `udp_data_report` 0xe45780, `udp_report_device_info` 0xe0e874, `DatagramSocket`, `MulticastSocket` | UDP broadcast discovery of Wi-Fi printers | **missing** - documented in `analysis/wifi_protocol.md` |
| 6.4 | Wi-Fi print (TCP) | **A** `connectWifiPrinter` 0x27ed99, `wifiIPAddress`, `wifiPort` 0x2a3ea8, `SocketConnectionState` 0x1239b1; **D** `WifiSupport` 0x196bcc9 | TCP socket to printer IP:port | **missing** |
| 6.5 | Wi-Fi provisioning | **D** `DeviceConfigureWifiActivity` 0xcbc28a, `DeviceWifiInfoActivity` 0xcbc720, `WifiConfigureParameter` 0x1967a88, `WifiModuleResult` 0x1967afd, `WifiPrinter` 0x1967b34; **A** `wifiIPAddress` 0x296868, `normalizePlatformSsid` (S) | Sends SSID/password to the printer over BLE | **missing** |
| 6.6 | USB / serial | Only unrelated Android `UsbManager` string in **D** 0x1b72bb; no Dart USB/serial package or printer transport found | - | **n/a** - not a transport of this app version |
| 6.7 | Mock transport | - | Offline testing | **done** - `rust/crates/niimbot-mock`, `analysis/lab/mock_printer.py` |

---

## 7. Cloud-only features (excluded from the local inventory)

These are listed to make the boundary explicit. Evidence is in `analysis/app_architecture.md` (sections 4.2-4.7) unless noted.

| Feature | Evidence | Why excluded |
|---|---|---|
| Account / login / social sign-in | `/oauth/*` REST paths, `niim_login` package, `EnterFlutterLoginActivity`, `com.niimbot.auth2.library.*` activities | requires NIIMBOT account |
| Cloud templates / goods / shop / orders | `/template/*`, `/personalTemplates/*`, `/product/*`, `/shop/*`, `/order/pay/*`, `templatecoordinator`, `storelibrary` | server data |
| VIP / probation / payment | `/vip/guide/view`, `/vip/probation/`, `/cdkey/exchange`, `viplibrary`, `batch_print_open_vip` | server entitlement |
| OCR / AI | `/ocr/recognition`, `/ocr/update-frequency`, `/mobile/ocr/{ocrType}/{lang}/read`, `REQUEST_OCR_TAG`, Apollo OCR usage | server-side recognition |
| OSS assets (images, language packs, cloud templates, fonts) | `oss-print.niimbot.com`, `/sts/ossToken`, `/sts/ststoken`, `/sts/oss/policy` | remote assets |
| MQTT / cloud print sessions | `requestMQTTServerInfo`, `MqttSessionInfo` **A** 0x284e7e, `/printer/configureMqttConnection` 0x22ff7c, `/printer/querySessions` 0x16b929 | printer↔cloud channel |
| Cloud fonts | `NetWorkFontManager`, `fontlib_zh-cn.json` OSS URLs, `downloadFont` | downloaded from server |
| Firmware **download** | `FirmwareUpgradeService`; image comes from the cloud | only the *flashing* half is local (3.11) |
| Push / ads / messages / telemetry | JPush receivers (`cn.jpush.android...`), Bugly/Sentry/Aliyun SLS libs, ads/messages Isar stores | needs network/account |
| Cloud print history sync | `shouldQueryUserPrintHistory` 0x1003f1, `fromPrintHistory` | local history (3.14) works offline; sync is cloud |

---

## 8. Missing local features, prioritised

P0 = needs the physical printer to finish/verify. P1 = fully implementable without hardware (mock printer + tests). P2 = nice to have.

| P | Feature | Why | Suggested home |
|---|---|---|---|
| **P0** | BLE GATT validation on the D11 Pro (service/characteristic, MTU, packet interval) | everything depends on a working link | `rust/crates/niimbot-transport/src/ble.rs`, `app/src-tauri` |
| **P0** | Density / speed / label type / print mode set + read (0x21/0x22/0x23, print-mode cmd) | core print-quality knobs; D11 Pro density 1-5 default 3 | `niimbot-protocol` + `PrinterSession`, `lab` |
| **P0** | Paper RFID read + counters (capacity, used metres, UUID, barcode) | D11 Pro is `rfidType=1`; without it no paper validation | `session.rs` RFID command, `lab` |
| **P0** | Paper calibration (0x8E) | required for correct label feeding on D11 Pro (`isSupportCalibration=true`) | `session.rs`, `lab` |
| **P0** | Print status/error handling end-to-end (error table, UI) | real prints fail for paper/cover/head/overheat reasons | `session.rs`, `app` PrinterPanel |
| **P0** | Half cut / cutter (models that have it; not D11 Pro) | the app supports K4-class cutters with offset and count | `session.rs`, `lab`, `app` |
| **P0** | 16-level gray (0x8D) and two-color (0x8A) rows on the wire | needed for supported models; quantizer already written | `session.rs`, `niimbot-render` |
| **P0** | Firmware update transport (0xF5/0x91/0x9B/0x9C/0x92, CRC32) | recovery/updates; codec exists | `niimbot-protocol`, `session.rs` |
| **P0** | SPP transport | older models and D11-class variants | `niimbot-transport` |
| **P1** | Full element set: table, graph, line, date, serial, material, bind, color | the official editor's core; renderer + editor | `niimbot-render`, `app` |
| **P1** | Value tree (text/serial/composite) and per-element binding | templates depend on it | `document.rs`, `app` |
| **P1** | Font manager: scan local fonts, categories, user font import, ZT bundled fonts, fallback | text quality and CJK correctness | `app`, `niimbot-render` |
| **P1** | Print settings model + UI + mock support (density/speed/copies/mode/label type/color) | makes P0 work testable offline | `app`, `niimbot-mock` |
| **P1** | RFID command builders + mock responses + template replace flow | testable without hardware | `niimbot-protocol`, `niimbot-mock` |
| **P1** | Device settings commands: auto shutdown, key functions, volume, printer reset, info fields (serial, firmware, MAC) | all are simple request/response frames | `opcodes.rs`, `session.rs`, `lab` |
| **P1** | Compression: LZO1X command/image rows (0x87/0xA7) | large labels need it; `libminilzo.so` is LZO1X | `niimbot-protocol`, `session.rs` |
| **P1** | Excel import in editor/rust (columns → values → one label per row) | only the Python lab has it today | `app`, `niimbot-render` |
| **P1** | PDF import | Doxa/PDF.js in official app; can use a Rust PDF rasterizer | `app`, `niimbot-render` |
| **P1** | Print history (local DB) and reprint | official app keeps Isar history; useful offline | `app` |
| **P1** | Print preview generated from the same bitmap that will be sent | avoids wasted labels | `app`, `niimbot-render` |
| **P1** | Templates gallery for bundled NIIMBOT templates | already queued in `ROADMAP.md` | `app` |
| **P1** | Wi-Fi discovery/provisioning payload builder (hardware-free part) | `wifi_protocol.md` documents the flow | `niimbot-protocol`, `lab` |
| **P2** | Scene engine (schema forms, expressions, catalog bindings) | large effort; mostly for industry templates | `app` |
| **P2** | Layout engine parity (Yoga flex, multi-grid, mirror) | complex; current manual placement works | `niimbot-render` |
| **P2** | Cable/tube region editor and calibration | niche models | `app` |
| **P2** | Rich text / paragraph runs | quality-of-life | `app`, `niimbot-render` |
| **P2** | Batch print UI (non-VIP paths) | lab has the generator | `app` |
| **P2** | Page rotation / mirror / multi-page documents | some templates need it | `document.rs`, `app` |
| **P2** | Test page / self-test | only weak evidence (`testPageMaxTime`) | `lab` |
| **P2** | Reverse feed | no evidence in v6.7.2; only if a model exposes it | - |

### 8.1 The short list

If only a few things get done next:

1. **Set/read print settings** (density, speed, label type, print mode) and **RFID paper read** - these are the two areas where the official app has deep local behavior and we have almost none.
2. **Paper calibration + status/error handling** - needed before any real print on the D11 Pro is trustworthy.
3. **Full element set + value tree** in the document model - this is what makes the editor usable for real labels.
4. **Font manager with bundled ZT fonts and fallback** - CJK labels are the main use case and currently depend on OS fonts.
5. **Compression and gray/two-color rows** - required by models beyond the simplest 1-bit path.

---

## Appendix A - reproduction

All commands were run from the repo root; evidence files are read-only.

```powershell
# 1. Locate strings with offsets in the SDK string pool
python analysis\search.py "PRINT_DENSITY|PRINT_SPEED|PRINT_COPIES" libs\lib\arm64-v8a\libdatajar.so
python analysis\search.py "RFID_UUID|RFID_CAPACITY|RFID_USED_PAPER_METRES" libs\lib\arm64-v8a\libdatajar.so
python analysis\search.py "LocalFontManager|FontCategory" libs\lib\arm64-v8a\libapp.so
python analysis\search.py "HalfCut|Cutter|PrintPreview" libs\lib\arm64-v8a\libapp.so

# 2. Bounded keyword scan (unique strings only)
python scan.py libs\lib\arm64-v8a\libdatajar.so "Calibration,AutoShutdown,KeyFunction,Volume,FactoryReset,BTAddress,FirmwareVersion"
python scan.py libs\lib\arm64-v8a\libdatajar.so "RFID_READ,RFID_WRITE,RFID_CAPACITY,RFID_TOTAL,RFID_TEMPLATE"

# 3. Raw context around a string
python ctx.py libs\lib\arm64-v8a\libdatajar.so "RFID_ALL_PAPER_METRES" 700 1

# 4. Model catalog capabilities
python -c "import json; d=json.load(open('analysis/printerList.json',encoding='utf-8')); print([x for x in d if x['name']=='D11_Pro'][0])"
```

Supporting dumps produced earlier and kept in `analysis/`: `djar_consts.txt`, `djar_proto.txt`, `djar_ble.txt`, `djar_wifi.txt`, `djar_wifi2.txt`, `djar_net.txt`, `djar_compress.txt`, `djar_upper_consts.txt`, `jcprintersdk_strings.txt`.

## Appendix B - our code map used for statuses

| Area | Path |
|---|---|
| Frame codec | `analysis/niimbot_frame.py`, `rust/crates/niimbot-protocol/src/frame.rs` |
| Opcodes / payloads | `rust/crates/niimbot-protocol/src/opcodes.rs`, `payload.rs` |
| Session / print job | `rust/crates/niimbot-transport/src/session.rs` |
| BLE transport | `rust/crates/niimbot-transport/src/ble.rs` |
| Mock printer | `rust/crates/niimbot-mock`, `analysis/lab/mock_printer.py` |
| Renderer | `rust/crates/niimbot-render`, `analysis/label_render.py` |
| Editor | `app/src`, `app/src-tauri/src/lib.rs` |
| Python lab | `analysis/lab/niimbot_lab.py`, `analysis/lab/batch_print.py` |
