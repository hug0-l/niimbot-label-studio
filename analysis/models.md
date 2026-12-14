# NIIMBOT model & capability map (D11 Pro focus)

**Target:** `com.gengcon.android.jccloudprinter` v6.7.2 (XAPK, arm64-v8a)
**Workspace:** `C:\Users\hug0-l\AppData\Local\Temp\opencode\nb`
**Date:** 2026-12-14
**Context:** authorized interoperability research on the researcher's own printer (D11 Pro).
**Output:** this file only (`analysis\models.md`). All evidence sources were read-only.

Confidence markers: **[V]** verified in the supplied app data, **[P]** public cross-reference
(NIIMBOT Community Wiki), **[H]** hypothesis, **[?]** open question.

---

## 0. Summary

- The product catalog (`printerList.json`) has **80 printer entries in 28 series**: 57 models
  at 203 dpi and 23 at 300 dpi. 77 carry no network transport flag, 2 are Wi-Fi-only
  (K3_W, MP3K_W) and 1 is Wi-Fi + 5 GHz + MQTT capable (B4 Pro).
- **D11 Pro = `D11_Pro`, hardware code `531` (`0x213`), D11 series (seriesId 4).**
  It is a **300 dpi** thermal printer with a **12 mm / 142-dot printhead**, a **15 mm max label
  width**, **200 mm max label length**, a printable-width setting of **12 mm**, density
  **1-3-5**, **RFID type 1**, paper types **transparent (5) + gap (1)**, and **no Wi-Fi,
  5 GHz or MQTT** in the catalog. Its protocol-version exclusion lists are empty.
- D11 Pro belongs to the D11 series together with D11 (203 dpi / 96 dots), D11S, D11_H
  (300 dpi / 144 dots), Fust, Hi-NB-D11, Dxx, D41 and D61. The app special-cases the family
  (`_isD11Series` in Dart) and the SDK has `D11Factory`, `D11PrintTask`, `D11NewPrintTask`
  and `D11V3PrintTask`.
- The app does not store PrintStart/SetPageSize variants in the catalog. It picks a
  **model-specific print task** in the Java SDK and a **protocol generation class**
  (`ProtocolV2PrinterTask` … `ProtocolV6PrinterTask`) after the **Connect** handshake
  negotiates `protocolVersion` (1, or 3/4/5 parsed from `PrinterStatusData`).

---

## 1. Evidence and catalog instances

| Source | Size / count | Role |
|---|---|---|
| `xapk\base\apktool\assets\flutter_assets\assets\config\printerList.json` | 345,516 B, 80 entries, sha256 `db44ca373879767a…` | **product catalog, primary** |
| `...\assets\DevicesModule_en.json`, `DevicesModule_zh.json` | same sha256 as above | byte-identical copies of the product catalog |
| `...\packages\niimbot_cache_manager\assets\printerList.json` | 248,932 B, 65 entries | older cached copy; **has no D11_Pro** |
| `...\assets\config\printerList_test.json` | 394,365 B, 92 entries | test-environment catalog; different ids and placeholder widths (666/555) |
| `...\assets\config\device_series_product_env.json` | 27 series | series → hardware name/id mapping (product) |
| `...\assets\config\device_series_test_env.json`, `SeriesModule_en_online.json`, `SeriesModule_zh_online.json` | 27–28 series | test and online series metadata |
| `app_strings.txt` | 4.5 MB | Dart AOT strings from `libapp.so` |
| `libs\lib\arm64-v8a\libdatajar.so` | 38.5 MB | Java SDK string pool (DexVMP-protected) |
| printers.niim.blue wiki: `hardware/models`, `interfacing/proto`, `interfacing/print-tasks` | web | public cross-reference for printhead size and protocol behaviour |

In the product environment, the D11 series entry
(`device_series_product_env.json`, id 4) lists:

```
hardwareNameStr: D11,D61,D41,Dxx,Fust,Hi-NB-D11,D11S,D11_H,D11_Pro
hardwareIdStr:   20,24,26,28,42,46,49,10023,10039
```

The test environment uses different ids (`D11_Pro` = 10070 there, 10039 in product).

---

## 2. Catalog field semantics

`printerList.json` is a JSON array of objects. Fields used in this report:

| Field | Meaning |
|---|---|
| `id` | catalog row id (a database id, **not** the hardware model id) |
| `name` | model/name string (`D11`, `D11_Pro`, `B21_Pro`, …) |
| `seriesId`, `seriesName` | product series grouping (e.g. `4` / `D11 系列`) |
| `codes` | **hardware model code(s)**. These match the public wiki's "ID" column exactly (D11 = 512, D11S = 514, D11_H = 528, D11_Pro = 531, D110 = 2304/2305, B1 = 4096 …). One code can be shared by several catalog rows (D11 and Hi-NB-D11 are both 512; D110 and Hi-D110 share 2305), so the code identifies a hardware family, not a unique SKU |
| `paccuracyName` | resolution string, `"203"` or `"300"` (authoritative dpi) |
| `paccuracy` | legacy resolution class `8` (203 dpi) or `9` (300 dpi); **not** dots/mm (see `label_design.md` §6.2) |
| `maxPrintWidth`, `maxPrintHeight` | app-side limits in mm (label width across the head / length along the feed) |
| `widthSetStart`, `widthSetMiddle`, `widthSetEnd` | selectable printable-width range in mm |
| `defaultWidth`, `defaultHeigth` | default template dimensions in mm |
| `printDirection` | rotation value (0, 90, 270) |
| `paperType` | comma-joined allowed consumable codes (see below) |
| `consumables` | parent material + child paper-type codes, with blind-zone offsets |
| `rfidType` | RFID capability class (0 = none, 1–3 = tag generations) |
| `rfidNotSupportVersions` | firmware/protocol versions where RFID is **not** supported |
| `isSupportWifi`, `isSupport5GWifi`, `isSupportMqtt` | network/cloud transport flags |
| `wifiNotSupportVersions` | firmware/protocol versions where Wi-Fi is not supported |
| `isSupportCalibration` | label-positioning calibration support |
| `cutterType`, `isSupportCutter` | cutter capability (all entries are `NONE` in this release) |
| `solubilitySetStart/Default/End` | density range (min / default / max) |
| `modelName` | printer kind: thermal, thermal transfer, both, wire marker, electronic price tag |
| `interfaceType`, `interfaceName` | SDK interface family (1 精臣, 2 芝柯, 3 道臻, 4 新北洋) |

Paper/consumable codes recovered from the `consumables` arrays:

- child (paper type): `1` gap, `2` black mark, `3` continuous, `4` punched hole,
  `5` transparent, `6` plate, `10` black-mark gap, `11` heat-shrink tube.
- parent (material), examples: `1` thermal synthetic, `3` PP synthetic, `4` thermal card,
  `5` transparent PET, `6` coated paper, `8` matte silver PET, `11` three-proof thermal,
  `19` transparent thermal, `37` ribbon, `53` heat-shrink tube.

The catalog has **no field enumerating supported protocol versions**. The only version
data are the `rfidNotSupportVersions` and `wifiNotSupportVersions` exclusion lists; the
active protocol version is negotiated with the printer at connect time (§6).

---

## 3. Full model catalog (80 models)

Sorted D series first, then B series, then everything else. "Head" is the printhead width
from the public wiki (mm / pixels); "Max label" is the app catalog's
`maxPrintWidth`×`maxPrintHeight` in mm; "Net" is Wi-Fi / 5 GHz / MQTT support (BLE/SPP is
not recorded in the catalog); "Cal" is calibration support.

| Model | Code(s) | Series | DPI | Head mm/dots | Max label mm | Dir | Net | Paper | RFID | Kind | Cal |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Betty | 2561 | D101 系列 | 203 | 24/192 | 25×200 | 90 | — | 1,5 | 1 | thermal | ✓ |
| D101 | 2560 | D101 系列 | 203 | 24/192 | 25×100 | 90 | — | 1,5 | 1 | thermal | ✗ |
| D11 | 512 | D11 系列 | 203 | 12/96 | 15×100 | 90 | — | 1,5 | 1 | thermal | ✓ |
| D11S | 514 | D11 系列 | 203 | 12/96 | 15×75 | 90 | — | 1,5 | 1 | thermal | ✗ |
| D11_H | 528 | D11 系列 | 300 | 12/144 | 15×200 | 90 | — | 1,5 | 1 | thermal | ✓ |
| D11_Pro | 531 | D11 系列 | 300 | 12/142 | 15×200 | 90 | — | 5,1 | 1 | thermal | ✓ |
| D41 | — | D11 系列 | 203 | 12/96 | 15×75 | 90 | — | 1,5 | 1 | thermal | ✗ |
| D61 | — | D11 系列 | 203 | 12/96 | 15×75 | 90 | — | 1,5 | 1 | thermal | ✗ |
| Dxx | — | D11 系列 | 203 | 12/96 | 15×200 | 90 | — | 1,5 | 1 | thermal | ✗ |
| Fust | 513 | D11 系列 | 203 | 12/96 | 15×200 | 90 | — | 1,5 | 1 | thermal | ✗ |
| Hi-NB-D11 | 512 | D11 系列 | 203 | 15/120 | 15×100 | 90 | — | 1,5 | 1 | thermal | ✓ |
| D110 | 2304, 2305 | D110 系列 | 203 | 12/96 | 15×100 | 90 | — | 1,5 | 1 | thermal | ✗ |
| D110_M | 2320 | D110 系列 | 203 | 12/96 | 15×100 | 90 | — | 1,5 | 1 | thermal | ✓ |
| Hi-D110 | 2305 | D110 系列 | 203 | 15/120 | 15×100 | 90 | — | 1,5 | 1 | thermal | ✗ |
| B1 | 4096 | B1 | 203 | 48/384 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B1 Pro | 4097 | B1 | 300 | 48/576 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B1 SE | 4098 | B1 | 203 | 48/384 | 54×350 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B11 | 51457 | B11 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4,5 | 0 | thermal | ✗ |
| JC-M90 | 51461 | B11 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | thermal | ✗ |
| S1 | 51458 | B11 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | thermal | ✗ |
| S3 | 51460 | B11 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | thermal | ✗ |
| A1 Pro | 7424 | B18 & N1 | 300 | 25/296 | 15×120 | 270 | — | 4,3 | 0 | transfer | ✓ |
| B18 | 3584 | B18 & N1 | 203 | 12/96 | 15×120 | 90 | — | 1,5,10,11,3 | 3 | transfer | ✗ |
| B18S | 3585 | B18 & N1 | 203 | 12/96 | 15×120 | 90 | — | 1,5,10,11,3 | 3 | transfer | ✗ |
| N1 | 3586 | B18 & N1 | 203 | 12/96 | 15×120 | 90 | — | 1,11,5,10,3 | 3 | transfer | ✓ |
| A20 | 2817 | B203 | 203 | 50/400 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| A203 | 2818 | B203 | 203 | 50/400 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B203 | 2816 | B203 | 203 | 50/400 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B21 | 768 | B21系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,5 | 1 | thermal | ✓ |
| B21-C2B | 771, 775 | B21系列 | 203 | 48/384 | 50×200 | 0 | — | 1,3,5,2 | 1 | thermal | ✓ |
| B21-L2B | 769 | B21系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B21S | 777 | B21系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,5 | 1 | thermal | ✓ |
| B21S-C2B | 776 | B21系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B21_Pro | 785 | B21系列 | 300 | 50/576 | 50×200 | 0 | — | 1,2,3,5 | 1 | thermal | ✓ |
| B2 | 6913 | B2系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B2 Pro | 6912 | B2系列 | 300 | 48/576 | 200×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B3 | 52993 | B3 系列 | 203 | 75/600 | 75×200 | 0 | — | 1,2,3,5 | 0 | thermal | ✓ |
| B31 | 5632 | B31 | 203 | 75/600 | 77×350 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| A63 | 2054 | B32 系列 | 300 | 72/851 | 75×240 | 0 | — | 1,5,2 | 2 | transfer | ✓ |
| B32 | 2049 | B32 系列 | 300 | 72/851 | 75×240 | 0 | — | 1,5 | 2 | transfer | ✓ |
| B32R | 2050 | B32 系列 | 300 | 72/851 | 75×240 | 0 | — | 1 | 2 | transfer | ✗ |
| T8S | 2053 | B32 系列 | 300 | 72/851 | 75×120 | 0 | — | 1 | 0 | transfer | ✓ |
| Z401 | 2051 | B32 系列 | 300 | 72/851 | 75×240 | 0 | — | 1,5 | 2 | transfer | ✓ |
| A8 | 256 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 2,1,3 | 0 | thermal | ✓ |
| A8_P | 273 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B3S | 256, 260, 262 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 1,2,3,5 | 0 | thermal | ✓ |
| B3S_A | 275 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 1,2,3,5 | 1 | thermal | ✓ |
| B3S_P | 272 | B3S 系列 | 203 | 72/576 | 75×350 | 0 | — | 1,2,3,5 | 1 | thermal | ✓ |
| JCB3S | 256 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 1,2,3,5 | 0 | thermal | ✓ |
| S6 | 261, 259, 258, 257 | B3S 系列 | 203 | 72/576 | 75×200 | 0 | — | 1,2,5 | 0 | thermal | ✓ |
| S6_P | 274 | B3S 系列 | 203 | 75/600 | 75×200 | 0 | — | 1,5 | 1 | thermal | ✓ |
| B4 | 6656 | B4 | 203 | 104/832 | 108×350 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| B4 Pro | 6657 | B4 | 300 | 104/1229 | 108×350 | 0 | WiFi+5G+MQTT | 1,2,5 | 1 | thermal | ✓ |
| B50 | 51713 | B50 系列 | 203 | 50/400 | 50×200 | 0 | — | 1,2,3,4 | 0 | transfer | ✗ |
| B50W | 51714 | B50 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | transfer | ✗ |
| T6 | 51715 | B50 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | transfer | ✗ |
| T7 | 51717 | B50 系列 | 203 | 48/384 | 50×200 | 0 | — | 1,2,3,4 | 0 | transfer | ✗ |
| C1 | 5120 | C1 | 300 | 15/178 | 50×50 | 90 | — | 3 | 2 | wire marker | ✓ |
| EP1C | 5121 | C1 | 300 | 15/178 | 50×50 | 90 | — | 3 | 2 | wire marker | ✓ |
| ET10 | 5376 | ET10 | 203 | 200/1600 | 200×200 | 0 | — | 3 | 0 | ESL | ✗ |
| K2 | 6144 | K2 | 203 | 56/448 | 60×300 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| K3 | 4864 | K3 系列 | 203 | 80/640 | 82×300 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| K3_ITD | 4868 | K3 系列 | 203 | 80/640 | 82×300 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| K3_W | 4865 | K3 系列 | 203 | 80/640 | 82×300 | 0 | WiFi | 1,2,5 | 1 | thermal | ✓ |
| MP3K | 4866 | K3 系列 | 203 | 80/640 | 82×300 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| MP3K_W | 4867 | K3 系列 | 203 | 80/640 | 82×300 | 0 | WiFi | 1,2,5 | 1 | thermal | ✓ |
| K4 | 7168 | K4 系列 | 203 | 104/832 | 82×300 | 0 | — | 1,2,5 | 1 | thermal | ✓ |
| EP2M_H | 4610 | M2 | 300 | 48/567 | 200×200 | 0 | — | 1,5,2,10 | 3 | transfer | ✓ |
| M2_H | 4608 | M2 | 300 | 48/576 | 50×240 | 0 | — | 1,5,2,10 | 3 | transfer | ✓ |
| TP2M_H | 4609 | M2 | 300 | 50/591 | 50×240 | 0 | — | 1,2,5 | 3 | transfer | ✓ |
| EP3M | 6402 | M3 | 300 | 72/851 | 78×350 | 0 | — | 1,5,2,10 | 3 | transfer | ✓ |
| M3 | 6400 | M3 | 300 | 72/851 | 78×350 | 0 | — | 1,5,2,10 | 3 | transfer | ✓ |
| P1 | 1024 | P1S | 300 | 59/697 | 80×150 | 90 | — | 6 | 2 | transfer | ✗ |
| P18 | 1026 | P1S | 300 | 56/662 | 87×150 | 90 | — | 6 | 2 | transfer | ✗ |
| P1S | 1025 | P1S | 300 | 56/662 | 87×150 | 90 | — | 6 | 2 | transfer | ✗ |
| T2S | 53250 | T2 | 203 | 104/832 | 107×280 | 0 | — | 1,2 | 0 | thermal+transfer | ✗ |
| T8 | 51718 | T8 系列 | 300 | 48/567 | 50×200 | 0 | — | 1,2,3,4 | 0 | transfer | ✗ |
| H1 | 3840 | 一小台H1 | 203 | 12/96 | 15×200 | 90 | — | 1,5 | 1 | thermal | ✓ |
| H1S | 4352 | 一小台H1S | 203 | 12/96 | 15×200 | 90 | — | 1,3,5 | 1 | thermal | ✓ |
| B16 | 1792 | 萌印 | 203 | 12/96 | 15×100 | 270 | — | 1,5 | 1 | thermal | ✗ |

Transport summary: 77 models have no Wi-Fi/5G/MQTT flag, `K3_W` and `MP3K_W` are Wi-Fi,
`B4 Pro` is Wi-Fi + 5 GHz + MQTT. Local Bluetooth (BLE GATT or classic SPP) is handled by the
SDK transport layer for all models and is not represented in this catalog.

---

## 4. D series

### 4.1 D-series detail

| Model | Code(s) | Series | DPI | Head mm/dots | Max label mm | Width set mm | Density min-def-max | Paper | RFID | Cal | RFID version exclusions |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Betty | 2561 | D101 系列 | 203 | 24/192 | 25×200 | 12/—/24 | 1-2-3 | 1,5 | 1 | ✓ | — |
| D101 | 2560 | D101 系列 | 203 | 24/192 | 25×100 | 12/—/24 | 1-2-3 | 1,5 | 1 | ✗ | — |
| D11 | 512 | D11 系列 | 203 | 12/96 | 15×100 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✓ | 11 |
| D110 | 2304, 2305 | D110 系列 | 203 | 12/96 | 15×100 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✗ | — |
| D110_M | 2320 | D110 系列 | 203 | 12/96 | 15×100 | 12/—/12 | 1-3-5 | 1,5 | 1 | ✓ | — |
| D11S | 514 | D11 系列 | 203 | 12/96 | 15×75 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✗ | — |
| D11_H | 528 | D11 系列 | 300 | 12/144 | 15×200 | 12/—/12 | 1-3-5 | 1,5 | 1 | ✓ | — |
| D11_Pro | 531 | D11 系列 | 300 | 12/142 | 15×200 | 12/—/12 | 1-3-5 | 5,1 | 1 | ✓ | — |
| D41 | — | D11 系列 | 203 | 12/96 | 15×75 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✗ | 10 |
| D61 | — | D11 系列 | 203 | 12/96 | 15×75 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✗ | 10 |
| Dxx | — | D11 系列 | 203 | 12/96 | 15×200 | 12/—/12 | 1-2-3 | 1,5 | 1 | ✗ | 19 |
| Fust | 513 | D11 系列 | 203 | 12/96 | 15×200 | 12/—/12 | 1-3-5 | 1,5 | 1 | ✗ | — |
| Hi-D110 | 2305 | D110 系列 | 203 | 15/120 | 15×100 | 12/—/15 | 1-3-3 | 1,5 | 1 | ✗ | — |
| Hi-NB-D11 | 512 | D11 系列 | 203 | 15/120 | 15×100 | 12/—/15 | 1-2-3 | 1,5 | 1 | ✓ | 10 |

Base `D11` RFID exclusions: 1.01, 1.04, 1.05, 1.06, 1.07, 1.08, 1.09, 2.02, 2.03, 2.08, 2.16

### 4.2 D11 Pro

| Property | Value | Source |
|---|---|---|
| Catalog name | `D11_Pro` | [V] |
| Product catalog id | `10039` (test env: `10070`) | [V] |
| Series | `D11 系列`, seriesId `4` | [V] |
| Hardware code | `531` (`0x213`) | [V] matches wiki ID 531 |
| Resolution | **300 dpi** (`paccuracyName: "300"`, `paccuracy: 9`) | [V] |
| Printhead | **12 mm / 142 dots** | [P] wiki; 12 mm also matches `widthSetEnd` |
| Print direction | catalog `90`; wiki: left | [V]/[P] |
| Max label | 15 mm wide × 200 mm long | [V] |
| Printable width setting | 12 mm (`widthSetStart = widthSetEnd = 12`) | [V] |
| Default template | 30 × 12 mm | [V] |
| Density | 1 … **3 (default)** … 5 | [V] |
| Paper types | `5,1` = transparent + gap; consumables: 透明PET/透明纸, 热敏合成纸-通用/间隙纸; blind zone 1.0 mm | [V] |
| RFID | type 1; `rfidNotSupportVersions: []` | [V] |
| Wi-Fi / 5G / MQTT | false / false / false; `wifiNotSupportVersions: []` | [V] |
| Calibration | supported | [V] |
| Cutter | none | [V] |
| Printer kind | thermal (热敏打印机) | [V] |
| Interface family | `1` 精臣-全系列 | [V] |

**Local transport.** The catalog only records network transports. `protocol.md` §3.1–3.2
documents both BLE GATT and classic SPP in the SDK; which one the D11 Pro exposes, and its
GATT service/characteristic UUIDs, are not in the APK **[?]**.

**Paper sizes.** The app allows labels up to 15 mm wide and 200 mm long, but only a 12 mm
printable width for the D11 Pro (142 dots at 300 dpi). The default template is 30 × 12 mm.
Supported media are gap labels and transparent labels (transparent PET).

**PrintStart / SetPageSize.** The catalog does not carry these variants. They are chosen by
the SDK print task for the model and negotiated protocol version. The public wiki documents:

| Variant | Used by (public docs) |
|---|---|
| PrintStart 1 byte | D110, **OldD11**, B21V1 |
| PrintStart 2 bytes | total pages |
| PrintStart 7 bytes | B1 and newer printers |
| PrintStart 9 bytes | D110M v4 / B21_PRO |
| SetPageSize 2 bytes | rows only (old D11 task) |
| SetPageSize 4 bytes | rows + columns (203 dpi D110/D11 task) |
| SetPageSize 6 bytes | rows + columns + copies (B1 task) |
| SetPageSize 9 bytes | rows + columns + copies + cut height/type |
| SetPageSize 13 / 45 bytes | newest task (D110M v4), 45-byte adds a 32-byte serial |

The D11 Pro is not an "OldD11", so the 1-byte PrintStart/2-byte SetPageSize pairing is
unlikely; which of the newer shapes it uses is **[?]** until confirmed on hardware. The SDK
in this app contains `D11PrintTask`, `D11NewPrintTask` and `D11V3PrintTask`, plus
`ProtocolV2PrinterTask` … `ProtocolV6PrinterTask`, so several generations are present.

**Model-specific SDK constants** (names only; values are in virtualized code):
`D11_PRINTER`, `D11S_PRINTER`, `MAX_LABEL_WIDTH_D11`, `SUPPORT_CRC_D11_B3S_VERSION`,
`SUPPORT_RFID_D11_VERSION`, `SUPPORT_GET_PRINTER_FIVE_SN_D11`, `D11_START_HARDWARE_VERSION`,
`D11_ADD_LABEL_SOFTWARE_VERSION`, `D11_ADD_LABEL_SOFTWARE_VERSION_START`, `D11_VERSION`,
`D11_D61_ADD_LABEL_HARDWARE_VERSION`, `D11_SUPPORT_GET_MAC_ADDRESS`,
`D11_SUPPORT_HISTORY_SOFTWARE_VERSION`, `D11_SUPPORT_POSITIONING_CALIBRATION_VERSION`,
`D11_SUPPORT_GET_PRINTER_RFID_SUCCESS_TIMES_329/362/364/400`.
They show that D11-series behaviour is gated by hardware and software version thresholds.

**Dart-side handling.** `app_strings.txt` contains `_isD11Series@3309345160` (a Dart method
that special-cases the family), plus `PrintTaskProtocolValidator` and
`PrintTaskProtocolException` (protocol-compatibility validation).

---

## 5. B series and other families

| Series | Models | Count |
|---|---|---|
| B1 | B1 SE, B1 Pro, B1 | 3 |
| B11 系列 | S1, JC-M90, S3, B11 | 4 |
| B18 & N1 | N1, A1 Pro, B18, B18S | 4 |
| B203 | A20, A203, B203 | 3 |
| B21系列 | B21_Pro, B21S-C2B, B21S, B21-L2B, B21-C2B, B21 | 6 |
| B2系列 | B2, B2 Pro | 2 |
| B3 系列 | B3 | 1 |
| B31 | B31 | 1 |
| B32 系列 | Z401, T8S, A63, B32R, B32 | 5 |
| B3S 系列 | B3S_A, B3S_P, JCB3S, A8_P, S6_P, A8, S6, B3S | 8 |
| B4 | B4 Pro, B4 | 2 |
| B50 系列 | T6, B50W, T7, B50 | 4 |
| C1 | EP1C, C1 | 2 |
| ET10 | ET10 | 1 |
| K2 | K2 | 1 |
| K3 系列 | K3_ITD, MP3K_W, K3_W, MP3K, K3 | 5 |
| K4 系列 | K4 | 1 |
| M2 | EP2M_H, M2_H, TP2M_H | 3 |
| M3 | EP3M, M3 | 2 |
| P1S | P1S, P1, P18 | 3 |
| T2 | T2S | 1 |
| T8 系列 | T8 | 1 |
| 一小台H1 | H1 | 1 |
| 一小台H1S | H1S | 1 |
| 萌印 | B16 | 1 |

---

## 6. How the app selects protocol variants per model / protocol version

Reconstructed from local evidence **[V]** plus the public protocol documentation **[P]**:

1. **Identify the model.** The printer reports a model id (`PrinterInfo` key `0x08`) and a
   name over Bluetooth. The Dart side matches the device (`_searchBluetoothDeviceByName`,
   `bluetoothModelName`, `chooseBluetoothSn`) and looks the model up in the catalog by
   `name`/`codes`. The catalog then supplies dpi, width limits, paper types, RFID class,
   transport flags and firmware-version exclusions.
2. **Connect and negotiate the protocol version.** `Connect` (`0xc1` → `0xc2`) returns:
   `0x01` Connected (v0), `0x02` ConnectedNew (v1) or `0x03` ConnectedV3.
   On `ConnectedV3` the app sends `PrinterStatusData` (`0xa5` → `0xb5`) and derives:
   `n = data[11]*100 + data[12]`; `protocolVersion = 3` if `204 ≤ n < 300`, `4` if
   `300 ≤ n < 302`, `5` if `n ≥ 302`, else `0`.
   The local SDK has the matching result strings `CONNECTED_NEW` and `CONNECTED_V3`.
3. **Pick the model factory.** The SDK has per-model factories
   (`D11Factory`, `D110Factory`, `D101Factory`, `FustFactory`, `B1Factory`, `B3SFactory`,
   `B21C2BFactory`, …). A factory instantiates the model's print task and
   `*PrinterInfoGetter/Setter`, e.g. `D11PrintTask` / `D11NewPrintTask` / `D11V3PrintTask`.
4. **Pick the protocol generation.** Print tasks extend the generation classes
   `ProtocolV2PrinterTask` … `ProtocolV6PrinterTask`. The generation (2–6) and the
   negotiated `protocolVersion` (1/3/4/5) together decide:
   - PrintStart payload size (1 / 2 / 7 / 9 bytes),
   - SetPageSize payload size (2 / 4 / 6 / 9 / 13 / 45 bytes),
   - heartbeat type/length (Advanced1 for `protocolVersion < 3`, Advanced2 for `≥ 3`;
     local constants `HEART_BEAT_DATA_LENGTH_17/20/26/27`),
   - whether compression (`0x87` / `0xa7`), grayscale (`0x8d`), double color (`0x8a`),
     RFID or Wi-Fi commands are used.
5. **Apply version gates.** `rfidNotSupportVersions` and `wifiNotSupportVersions` in the
   catalog disable those features for known firmware versions (e.g. base D11 excludes
   RFID on `1.01`–`2.16`). Dart's `PrintTaskProtocolValidator` rejects unsupported
   task/protocol combinations.

The D11 Pro has **empty exclusion lists**, so the catalog does not restrict any feature for
it. Its actual `protocolVersion` and print-task generation still need to be read from the
device at runtime.

---

## 7. Confirmed vs open (D11 Pro)

**Confirmed from data [V]/[P]:**
- 300 dpi, 12 mm / 142-dot head, 15 mm max label width, 200 mm max length, 12 mm printable
  width, density 1–5 (default 3), RFID type 1, transparent + gap paper, no Wi-Fi/5G/MQTT.

**Open [?]:**
- BLE GATT service/characteristic UUIDs and MTU on the D11 Pro.
- Negotiated `protocolVersion` and the exact print task (`D11*PrintTask` generation) it uses.
- Which PrintStart/SetPageSize payload shape follows from that combination.
- Whether MQTT is reachable through a path not represented by `isSupportMqtt`.

These are resolved on hardware with `lab\niimbot_lab.py` (connect, read
`PrinterStatusData`, inspect the packets the printer accepts) or an HCI snoop of the
official app.

---

## 8. Reproduction

All commands run from the workspace root; nothing outside `analysis\models.md` is written.

```powershell
# catalog overview and D11 Pro entry
python -c "import json; d=json.load(open(r'xapk\base\apktool\assets\flutter_assets\assets\config\printerList.json',encoding='utf-8')); print(len(d)); [print(e['name'], e['codes'], e['paccuracyName'], e['maxPrintWidth'], e['maxPrintHeight'], e['isSupportWifi'], e['isSupportMqtt'], e['rfidNotSupportVersions']) for e in d if 'D11' in e['name']]"

# identical catalog copies
python -c "import hashlib; [print(p, hashlib.sha256(open(p,'rb').read()).hexdigest()[:16]) for p in [r'xapk\base\apktool\assets\flutter_assets\assets\config\printerList.json', r'xapk\base\apktool\assets\DevicesModule_en.json', r'xapk\base\apktool\assets\DevicesModule_zh.json']]"

# D11 SDK constants in the protected SDK string pool
python -c "import re; d=open(r'libs\lib\arm64-v8a\libdatajar.so','rb').read(); print(sorted({m.group(0) for x in re.findall(rb'[ -~]{4,}',d) for m in re.finditer(r'D11[A-Z0-9_]*',x.decode('latin1'))}))"
```

Public references: https://printers.niim.blue/hardware/models ,
https://printers.niim.blue/interfacing/proto/ ,
https://printers.niim.blue/interfacing/print-tasks/ .
