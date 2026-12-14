# NIIMBOT Label Design, Rendering and Print-Data Pipeline
### Android app v6.7.2 (`com.gengcon.android.jccloudprinter`) - reverse-engineering notes

Research context: authorized interoperability work on a printer owned by the
researcher. All evidence below is static, taken from the shipped XAPK
(Flutter AOT `libapp.so`, native libraries, assets). No protection was
bypassed and no code was decrypted.

Confidence tags used throughout:

| tag | meaning |
|---|---|
| **[V]** | verified - read directly from a shipped artifact (JSON file, asset, string table, disassembly) |
| **[I]** | inferred - consistent with several artifacts but not proven end-to-end |
| **[U]** | unresolved / needs runtime confirmation |

---

## 0. TL;DR

* The label editor is a **Flutter application** (`niimbot_flutter_canvas`)
  sitting on a template model package (`niimbot_template`), a layout engine
  (`layout_forge` -> Go `liblego.so` via FFI), a scene/form engine
  (`niimbot_scene_engine`) and a print stack (`niimbot_print_setting_plugin`,
  `niimbot_print_strategy`).
* A design is a **JSON document** in millimetres (`width`, `height`, `elements[]`,
  `values[]`, `profile`, `usedFonts`, ...). The same JSON dialect is consumed by
  the Dart editor and by the **native C++ renderer**
  `libniimbot_canvas_image.so` (`com.niimbot.canvas.image.NBCanvasImage`).
* Rendering is done with **Skia** (`libskia.so`) plus the bundled
  **Skia Paragraph** text engine, **Zint** for barcodes/QR, **Leptonica** and
  **Doxa** (PDF) for image processing, **ICU** for text breaks, and
  **Yoga** (`libyogacore.so`, inside `liblego.so`) for flex layout.
* Geometry is millimetre-based. The native conversion is
  `pixels = round(scale * min(mm, 5000), 6)` and `mm = round(px / scale, 6)`,
  where `scale` is dots per mm passed by Dart **[V]**.
* Output is a bitmap for the print head: a binary path (1 bit per dot) and a
  **16-level gray path** ("V16") used by printers that report
  `supportSixteenGrayPrint`; 16 levels are verified, the 4-bit wire encoding
  is inferred from the `0x8d` row command **[V/I]**.
* Print rows are sent with the NIIMBOT BLE/Wi-Fi protocol (`0x85` bitmap row,
  `0x84` empty row, `0x83` indexed row, `0x8d` gray row) as reconstructed in the
  companion protocol analysis **[V/I]**.

---

## 1. Evidence inventory

Workspace `nb\`:

| artifact | role |
|---|---|
| `app_strings.txt` (4.5 MB) | ASCII strings of `libapp.so` (Dart AOT snapshot) |
| `libs\lib\arm64-v8a\libapp.so` (35.6 MB) | Dart AOT code of the Flutter app |
| `libs\lib\arm64-v8a\libniimbot_canvas_image.so` (15.9 MB) | C++ label render engine (Skia/Zint/Leptonica/Doxa/ICU) |
| `libs\lib\arm64-v8a\libskia.so` (9.9 MB) | Skia + textlayout, depends on EGL/GLESv2 |
| `libs\lib\arm64-v8a\liblego.so` (1.9 MB) | Go layout engine ("lego"), depends on Skia, canvas_image, OpenCV, Yoga |
| `libs\lib\arm64-v8a\libyogacore.so` (167 KB) | Yoga flexbox layout |
| `libs\lib\arm64-v8a\libkit.so` (5.6 MB) | Go "excel-kit" (xlsx/xls formulas, OLE/CFB, encodings) |
| `libs\lib\arm64-v8a\libniimbot_calamine_excel.so` (1.2 MB) | Rust Excel reader (quick-xml, zip, encoding_rs, chrono) |
| `libs\lib\arm64-v8a\libniimbot_lego.so` / `libniimbot_excel.so` | thin JNI shims that load `liblego.so` / `libniimbot_calamine_excel.so` |
| `libs\lib\arm64-v8a\libisar.so`, `libmmkv.so` | storage engines |
| `libs\lib\arm64-v8a\libopencv_*.so` | OpenCV core/imgproc/imgcodecs (used by lego image helpers) |
| `libs\lib\arm64-v8a\libbarhopper_v3.so` | ML Kit barcode scanning |
| `xapk\base\apktool\assets\...` | Flutter assets: templates, configs, fonts |
| `xapk\base\jadx` | JADX output (only `R.java`: DEX is protected, so Java code is not part of the evidence) |

The Dart packages were enumerated from `package:` paths in `libapp.so`
string metadata **[V]**. Native symbols and code were read with LIEF +
Capstone (the libraries are stripped but keep a dynamic symbol table).

---

## 2. System map

```
                    ┌─────────────────────────── Flutter (libapp.so) ───────────────────────────┐
 design JSON  ──►   │ niimbot_template  ─► layout_forge ─► niimbot_lego (FFI)                     │
 (mm, template)     │        │                    │                    │                          │
                    │        ▼                    ▼                    ▼                          │
                    │ niimbot_flutter_canvas  scene_engine   print_setting_plugin ─► print_strategy
                    └────────┬───────────────────────────────────────────┬───────────────────────┘
                             │ MethodChannel / FFI                        │
                             ▼                                            ▼
                   libniimbot_canvas_image.so                       printer (BLE / Wi-Fi)
                   (Skia + Zint + Leptonica + Doxa)
                             ▲
                     liblego.so (Go, Yoga, OpenCV, Skia)
```

Dart packages seen in `libapp.so` **[V]**:

| package | purpose (from its file names) |
|---|---|
| `niimbot_template` | document model, element classes, template parse/generate, regions, RFID binding, value types |
| `niimbot_flutter_canvas` | canvas editor: element models, attribute panels, excel import, PDF/OCR import, font manager, print area |
| `layout_forge` | layout JSON parser/orchestrator: multi-grid, area engine, style providers, template enhancer, mirror generator |
| `niimbot_lego` | FFI bindings to `liblego.so` (`niimbot_lego_bindings_generated.dart`) |
| `niimbot_scene_engine` | schema-driven scene forms: expression language, catalog, binding resolver |
| `niimbot_print_setting_plugin` | print settings UI, `print_data.dart`, `c1_print_data.dart`, print preview, print manager |
| `niimbot_print_strategy` | per-printer print strategy, RFID/consumable info, `printer_info.dart` |
| `niimbot_connector` | BLE/Wi-Fi/USB device connection and printer models |
| `niimbot_tiny_canvaskit` | lightweight canvas rendering kit |
| `niimbot_intl`, `niimbot_mobile_ui`, `niimbot_cache_manager` | i18n, UI kit, cache |
| `text` | the host app package (`package:text/...`) that wires everything together |

---

## 3. The label document model (`niimbot_template`)

### 3.1 Template root object

Model file: `niimbot_template\models\template_data.dart` **[V]**. Field names
below are taken from three real template JSONs shipped in the APK
(`c1_default_template_file.json`, `商品模板.json`, `医药价签模板.json`) and
`print_json_40_30.txt` **[V]**.

| field | type | meaning |
|---|---|---|
| `id`, `cloudTemplateId`, `originTemplateId`, `sourceOfIndustryTemplateId`, `temporaryId`, `labelId`, `recentUserId` | string | identity / provenance |
| `name`, `names[] {name, languageCode, languageName}`, `labelNames[]` | | display names |
| `width`, `height` | double | label size in **mm** |
| `unit` | string | `"mm"` |
| `rotate` | int | template orientation (0/90/180/270) |
| `canvasRotate` | int | editor canvas rotation |
| `paccuracyName` | int | printer resolution string: 203 / 300 |
| `margin` | [double x4] | left/top/right/bottom margin in mm |
| `paperType` | int | paper/consumable style |
| `consumableType` | int | consumable kind |
| `cableDirection`, `cableLength`, `isCable` | | cable-label mode |
| `elements` | list | the design elements (see 3.2) |
| `values` | list | value tree bound to elements (text/composite) |
| `profile {machineId, machineName, hardwareSeriesId, barcode, keyword, extrain{...}}` | object | printer/industry metadata |
| `backgroundImage`, `thumbnail`, `previewImage`, `contentThumbnail`, `localBackground[]`, `paperColor[]` | string/list | visual resources |
| `usedFonts {fontCode: file.ttf, fontDefault, Fallback, fontConfig}` | map | fonts referenced by the design |
| `externalData`, `bindInfo`, `task`, `modify`, `commodityInfo`, `dataSourceModifies`, `goodsList` | object/list | data bindings |
| `totalPage`, `currentPage`, `printPage`, `multipleBackIndex` | int | pagination |
| `version`, `templateVersion`, `fromOldVersion`, `isEdited`, `localType`, `platformCode`, `printMethodCode` | | versioning |
| `isMutableBackground`, `vip`, `hasVipRes`, `commodityTemplate`, `isPrintHistory`, `isSelected` | bool/int | flags |

Example (trimmed, `assets/config/c1_default_template_file.json`) **[V]**:

```json
{
  "paperColor": ["0.0.0", "230.0.18"],
  "profile": {"machineName": "C1", "extrain": {"templateClass": "0", "templateType": "5", "...": "..."}},
  "canvasRotate": 0, "rotate": 90, "paperType": 3, "paccuracyName": 203,
  "width": 30, "height": 6, "unit": "", "consumableType": 1,
  "usedFonts": {"fontConfig": "fontConfig.json", "ZT063": "ZT063.ttf", "ZT001": "ZT001.ttf",
                "fontDefault": "ZT001.ttf", "Thai": "Thai.ttf", "Fallback": "Fallback"},
  "elements": [{
      "id": "1", "type": "text", "x": 0, "y": 0, "width": 17.47, "height": 2.68, "zIndex": 0,
      "textAlignHorizonral": 1, "textAlignVertical": 0, "rotate": 0,
      "wordSpacing": 0, "letterSpacing": 0, "lineSpacing": 0,
      "fontFamily": "", "fontStyle": [], "fontSize": 2.3, "fontColor": [],
      "typesettingMode": 3, "typesettingParam": [], "colorReverse": [], "colorChannel": 0,
      "value": "", "boxStyle": "fixed-width-height", "textStyle": ["minimized"]
  }],
  "values": [{"id": "10000", "elementId": "1", "type": "composite", "order": 1, "delimiter": "",
              "valueObjects": [{"id": "10000_1", "type": "composite", "valueObjects": [
                  {"id": "10000_1_1", "type": "text", "value": "", "elementId": "1"}]}]}],
  "version": "2.1.4"
}
```

Note: `rotate` is a template-level print orientation and is distinct from
`canvasRotate` (editor view) and from per-element `rotate` **[I]**.

### 3.2 Element types

Two parallel type systems exist:

1. **Dart model classes** in `niimbot_template\models\elements\` and
   `...\models\base\` **[V]**:

| file | class |
|---|---|
| `elements\base_element.dart` | `BaseElement` |
| `elements\text_element.dart` | `TextElement` |
| `elements\bar_code_element.dart` | `BarCodeElement` |
| `elements\qr_code_element.dart` | `QrCodeElement` |
| `elements\image_element.dart` | `ImageElement` |
| `elements\table_element.dart`, `table_cell_element.dart`, `table_combine_cell_element.dart` | `TableElement`, `TableCellElement`, `TableCombineCellElement` |
| `elements\line_element.dart` | `LineElement` |
| `elements\graph_element.dart` | `GraphElement` |
| `elements\date_element.dart` | `DateElement` |
| `elements\serial_element.dart` | `SerialElement` |
| `elements\material_element.dart` | `MaterialElement` |
| `elements\bind_element.dart` | `BindElement` |
| `elements\value_element.dart` | `ValueElement` |
| `elements\color_element.dart` | `ColorElement` |
| `models\base\netal_*` | `NetalElementBase`, `NetalTextElement`, `NetalBarcodeElement`, `NetalQrcodeElement`, `NetalImageElement`, `NetalTableElement`, `NetalTableCellElement`, `NetalTableCombineCellElement`, `NetalLineElement`, `NetalGraphElement`, `NetalColorElement`, `NetalValueElement`, `NetalTextProps` |
| `elements\element_enum.dart`, `models\base\netal_enum.dart` | enums (`NetalElementType`, `NetalTextBoxStyle`, `NetalTypesettingMode`, ...) |

2. **Native render JSON `type` strings** in
   `libniimbot_canvas_image.so` **[V]**: `text`, `barcode`, `qrcode`,
   `image`, `table`, `line`, `graph`, `data` (date), `serial`.
   The corresponding C++ classes are `TextJson`, `BarCodeJson`, `QrCodeJson`,
   `ImageJson`, `TableJson` + `TableCellJson`, `LineJson`, `GraphJson`,
   `DateJson`, `SerialJson`, all deriving from `BaseJson`; `RichText` handles
   rich-text runs inside text elements.

Box styles (`TextElementBoxStyle`) observed as values **[V]**: `fixed-width-height`,
`auto-width`, `auto-height` (strings at `libapp.so`); typesetting modes and
`textStyle` values `norm`, `minimized`, `adaptive` are handled by
`CRender_Skia::ProcessResizeMode / ProcessMinimizedMode / ProcessAdaptiveMode`
**[V]**.

### 3.3 Element fields

Common fields on every element (from real templates **[V]**):

`id`, `type`, `x`, `y`, `width`, `height` (mm), `zIndex`, `rotate`, `isLock`,
`mirrorId`, `isOpenMirror`, `mirrorType`, `isTitle`, `fieldName`, `value`,
`elementVersion`.

Per type **[V]** (template JSON + native parser key checks):

| type | fields |
|---|---|
| `text` | `fontFamily`, `fontCode`, `fontSize` (mm), `fontStyle[]` (`bold`, `italic`, `underline`, ...), `fontColor[]`, `elementColor[]`, `letterSpacing`, `wordSpacing`, `lineSpacing`, `lineMode`, `lineBreakMode`, `textDirection`, `textAlignHorizonral`, `textAlignVertical`, `typesettingMode`, `typesettingParam[]`, `boxStyle`, `textStyle[]`, `colorReverse[]`, `colorChannel`, `contentTitle`, `isEditing`, `fontSizeChanged`, `shouldShowSizeWarning`, `lastUnlessFixWidthHeightBoxStyle` |
| `barcode` | `codeType`, `textHeight`, `textPosition`, `fontSize` |
| `qrcode` | `codeType`, `correctLevel` |
| `image` | `imageData` (base64 string), `imageProcessingType`, `imageProcessingValue[]` |
| `table` | `cells[]` (each: `id`, `value`, `rowIndex`, `columnIndex`, `combineId`, `fontFamily`, `fontSize`, `fontStyle[]`, `letterSpacing`, `lineSpacing`, `wordSpacing`, `textAlignHorizonral`, `textAlignVertical`), `combineCells[]`, `columnWidth[]`, `rowHeight[]`, `column`, `row`, `lineType`, `lineWidth`, `dashwidth[]` |
| `graph` | `graphType`, `lineType`, `lineWidth`, `cornerRadius`, `dashwidth[]` |
| `line` | `lineType`, `lineWidth`, `dashwidth[]` |
| `date` | `dateFormat`, `timeFormat` |
| `serial` | serial value type (`models\values\serial_value_type.dart`) |
| `material` | `materialId` |

Additional native-only keys seen in the string table **[V]**: `opacity`,
`targetHeight`, `contentColor`, `contentColorChannel`.

### 3.4 Values and bindings

`niimbot_template\models\values\` **[V]**: `template_value_type.dart`,
`text_value_type.dart`, `serial_value_type.dart`, `composite_value_type.dart`.
A template's `values[]` is a tree: a composite value owns child `valueObjects`
(each with `id`, `elementId`, `value`, `type`, `order`, `delimiter`). Elements
reference values by `elementId`. `bind_element.dart` / `bindInfo` bind an
element to excel columns or data sources, and `dataSourceModifies` stores
per-template data-source edits.

### 3.5 Layout scheme ("area templates")

`niimbot_template\models\schema\layout_scheme_form_item.dart`,
`layout_scheme_value_rules.dart`, `package:text/template/model/layout_scheme_model.dart`
**[V]**. A layout scheme is a Yoga flex tree plus the fields it produces.
Bundled example `assets/config/default_layout_scheme.json` **[V]**:

```json
{
  "layout": {"config": {"useWebDefaults": false},
    "children": [{"style": {"width": "280", "height": "175", "paddingTop": "12",
      "paddingBottom": "12", "paddingLeft": "15", "paddingRight": "15",
      "gap": "0", "flexWrap": "wrap", "flexDirection": "Column"},
      "children": [{"style": {"width": "100%", "height": "100%", "gap": "0"},
        "children": [
          {"style": {"flex": "1.5", "maxHeight": "18%", "name": "name", "fontSize": 5.7,
                     "fontWeight": "bold", "textAlignHorizonral": 0, "textAlignVertical": 3, "group": "blue"}},
          {"style": {"flex": "1", "maxHeight": "18%", "name": "originPlace", "fontSize": 2.6,
                     "textAlignHorizonral": 0, "textAlignVertical": 3, "group": "red"}}
        ]}]}]},
  "content": {"text": ["name", "originPlace", "norm", "retailPrice", "rushPrice", "unit", "priceOfficer"]}
}
```

The `group` values (`red`, `yellow`, `blue`) are style groups resolved by
`layout_forge\src\orchestrator\services\style\providers\local_style_provider.dart`
**[V]**; `libyogacore.so` performs the flex layout inside `liblego.so`.

### 3.6 Scene schema model (`niimbot_scene_engine`)

Scenes are the schema-driven forms that turn a template into a data-entry
workflow (for example the price-tag scene). File names from `libapp.so` **[V]**:

| area | files |
|---|---|
| schema | `schema.dart`, `schema_reader.dart`, `schema_json.dart`, `schema_rules.dart`, `schema_sections.dart`, `schema_validator.dart`, `schema_widget_params.dart`, `scene_schema_index.dart`, `scene_schema_envelope.dart`, `scene_field_kind.dart`, `scene_field_path.dart`, `scene_capability_index.dart`, `scene_compute_graph.dart`, `scene_auto_bindings.dart` |
| expression language | `expression_lexer.dart`, `expression_parser.dart`, `expression_evaluator.dart`, `expression_ast.dart`, `expression_functions.dart`, `expression_catalog_resolver.dart`, `expression_reference.dart`, `expression_date_add_units.dart` |
| form | `form_model.dart`, `form_fields.dart`, `form_values.dart`, `form_validation.dart`, `form_field_controls.dart`, `form_field_inputs.dart`, `form_field_presets.dart`, `form_field_list.dart`, `form_widgets.dart`, `form_tabs...` |
| binding / catalog | `scene_binding_resolver.dart`, `scene_template_binding_check.dart`, `scene_catalog_store.dart`, `scene_catalog_spec.dart`, `catalog_rows.dart` |
| contracts | `scene_host.dart`, `scene_app_services.dart`, `scene_contract_values.dart`, `scene_tab_events.dart` |

So a scene is JSON: a schema (fields with kinds, params, validators,
sections), catalogs of selectable values, and bindings that map template
fields to expressions/values. The engine evaluates expressions and renders the
form; the canvas then consumes the bound values.

### 3.7 Canvas element model (`niimbot_flutter_canvas`)

`src\model\element\` **[V]**: `text_element.dart`, `text_element_style.dart`,
`text_element_bo.dart`, `bar_code_element.dart`, `qr_code_element.dart`,
`image_element.dart`, `table_element.dart`, `table_cell_element.dart`,
`date_element.dart`, `serial_element.dart`, `line_element.dart`,
`graph_element.dart`, `constraint_element.dart`, `json_element.dart`,
plus `canvas_element.dart`, `element_canvas_rules.dart`,
`element_rotation_persistence.dart` and `layout_schema_model.dart`.
Fonts: `model\font\font_manager.dart`, `font_item.dart`, `font_category.dart`.
Serialization helpers: `utils\template_parse_utils.dart`,
`utils\template_utils.dart`, `utils\parse_json_util.dart`.

---

## 4. Design -> canvas -> render JSON

The Dart side manipulates three JSON representations **[V]** (function names
from `libapp.so`):

| representation | produced/consumed by |
|---|---|
| `layoutJson` | template/area layout source; `LayoutJsonList.fromJson`, `template_data.dart` (`TemplateData.fromLayoutJson`), `parseFixedLayoutWithDataSourceToCanvasJson`, `parseLayoutsToListCanvasJson` |
| `canvasJson` | editable canvas document; `parseCanvasJson`, `parseLayoutToCanvasJson`, `staticParseLayoutStyle2CanvasJson`, `scaleCanvasJson`, `canvasJsonToNiimbotTemplate`, `buildDefaultCanvasJson` |
| `renderJson` | bitmap renderer input; `parseLayoutToRenderJson`, `_parseLayoutToRenderJsonPtr`, `photoConvertRenderJson`, `_prepareRenderJson`, `_sanitizePreviewRenderJson` |

Key packages/functions:

* `layout_forge` parses layout JSON (`layout_parser` engines
  `layout_template_engine.dart`, `area_template_engine.dart`, `parse_engine.dart`),
  handles multi-grid pages (`multi_grid_initial_service`, `coordinate_calculator`,
  `mirror_generator`, `fused_template_builder`), and dispatches through
  `workflow_orchestrator_plugin.dart`.
* `layout_forge` calls `niimbot_lego` FFI -> `liblego.so`; the Go library
  contains `Label::Layout::*Processor` / `*LayoutStrategy` types such as
  `LabelTemplateProcessor`, `ExtendedLabelTemplateProcessor`, `AreaTemplateProcessor`,
  `DynamicLayoutProcessor`, `TextElementProcessor`, `BarcodeElementProcessor`,
  `ImageElementProcessor`, `LineElementProcessor`, `TextMetricsStrategy`,
  `SkiaTextMetricsStrategy`, `EstimatedTextMetricsStrategy`,
  `EqualLayoutStrategy`, `WeightedLayoutStrategy`, `TwoStageLayoutStrategy`,
  `ContainerLayoutStrategy` **[V]**.
  JNI entry points in `liblego.so` include `parseCanvasJson`,
  `parseLayoutToCanvasJson`, `parseLayoutToRenderJson`, `parseToTemplateWithStyles`,
  `photoConvertRenderJson`, `scaleTemplate`, `styleToCanvas`,
  `staticParseLayoutStyle2CanvasJson`, `previewImage` **[V]**.
* `niimbot_flutter_canvas` is the editor; `canvas_element.dart` defines the
  canvas element wrapper, `src\model\element\*` the per-type editable elements,
  `src\widgets\canvas\printarea\print_area_builder.dart` builds the printable
  area, and `src\widgets\print_data\text_element_layout.dart` /
  `text_field_wrapper.dart` do text layout for print.
* `niimbot_template\template_parse.dart` and `template_generate.dart` convert
  between the persisted template and the in-memory model; with
  `template_parse_utils.dart`, `element_utils.dart`, `num_utils.dart`.

---

## 5. Native render engine - `libniimbot_canvas_image.so`

### 5.1 JNI surface

Java class `com.niimbot.canvas.image.NBCanvasImage` (JNI path
`com/niimbot/canvas/image/NBCanvasImage`) loads `libniimbot_canvas_image.so` and
calls `NBCanvasImageApi` **[V]**:

```
nDraw, nDrawWithDart, nPrintDraw, nPrintDrawMargin, PrintDrawWithDart
mmToPixel, pixelToMm, mmToInch, inchToMm, getDisplayRatio
initFontPath, barcodeContentFormat, checkBarcodeContent, checkQrcodeContent, version
```

`nDraw`/`nPrintDraw` take a JSON string plus floats/ints. `nPrintDraw` was read
in detail **[V]**: it receives `json`, ints, `ratio` (float), `printRatio`
(float), `preview` int, `orientation` int, margins; logs
`JNI nPrintDraw start ratio = %f , printRatio = %f , preview = %d , marginLength = %d , orientation=%d`.

Dependencies (`DT_NEEDED` via LIEF) **[V]**: `libskia.so`, `liblog.so`,
`libjnigraphics.so`, `libm.so`, `libc++_shared.so`, `libdl.so`, `libc.so`.

### 5.2 JSON parse pipeline

Classes and entry points **[V]**:

```
CParsingJson::ParsingPrintJsonA(int, string json, float, float, bool,
                                vector<float>, vector<float>, vector<int>)
  -> ParsingAllJson(...)
       -> per element: CheckJsonType -> InsertJsonToMap -> ProcessJson
            -> BaseJson/TextJson/BarCodeJson/QrCodeJson/ImageJson/TableJson/
               TableCellJson/LineJson/GraphJson/DateJson/SerialJson::ParsingJson
       -> ProcessBitmap -> CRender_Skia drawing
```

* `ParsingPrintJsonA` is a thin wrapper that copies the JSON string and the
  float/int parameter vectors and calls `ParsingAllJson` **[V]**.
* `CheckJsonType` validates the `type` field; `InsertJsonToMap` indexes
  elements in a `multimap<int, sort_Json*>` keyed by the element index **[V]**.
* `ProcessJson` dispatches to the element parsers **[V]**.
* `ProcessBitmap` handles image/background elements **[V]**.
* `drawBackgroundImage` draws the template background **[V]**.
* Element parsers read the keys listed in section 3.3; errors are of the form
  `text_json keyname 'fontSize' is not key or fontSize is not float` **[V]**.

### 5.3 Drawing

`CRender_Skia` is the drawing context. Method inventory (142 symbols saved to
`analysis/out/render_engine_symbols.txt`). Highlights **[V]**:

| method | role |
|---|---|
| `CRender_Skia(float, float, bool, vector<float>, vector<float>, int, int, float)` | constructor: canvas size, margins, ratios |
| `CreateBitmap`, `CreateImage`, `GetSurfaceIRect`, `GetSkBitmap(int,bool,int)` | surfaces |
| `DrawTextElement`, `DrawText2`, `DrawTextList`, `DrawHorizontalText`, `DrawVerticalText`, `DrawVerticalTextBox`, `DrawCuredText` | text |
| `DrawBarcode`, `DrawBarcodeText`, `DrawQrCode`, `GetQrBitmap` | barcode/QR |
| `DrawImage`, `DrawImageToRender`, `DrawBitmap`, `DrawBitmapToRender` | images |
| `DrawTable`, `DrawTableGridLines`, `DrawTableGridPath`, `DrawTableBottomLine` | tables |
| `DrawLines`, `DrawRects`, `DrawOvals`, `DrawRoundRect` | shapes |
| `measuringTextSize(TextJson&)`, `UpdateTextJsonSize` | layout |
| `ProcessResizeMode`, `ProcessMinimizedMode`, `ProcessAdaptiveMode`, `HandleHorizontalToVerticalSwitch` | text fitting |
| `threshold_Algorithm`, `ImageElementThreshold`, `SkBitmapThresholdARGB`, `V16GrayData`, `ProcessV16GrayImage`, `ProcessPreviewV16Gray`, `PrintBitmapData`, `PrintV16GrayData` | raster post-processing |
| `setPrintResult`, `setPreviewResult`, `FreeResult` | result hand-off |

### 5.4 Text and fonts

* Text is shaped with **Skia Paragraph** (`skia::textlayout::TextStyle`,
  `FontCollection`, `Paragraph`, `ParagraphImpl`) **[V]**.
* `CParsingJson::InitFontList`, `FindFont`, `InitFont`, static `_fontpath`
  manage font files **[V]**; `initFontPath` is a JNI call **[V]**.
* Bundled label fonts (Android assets) **[V]**: `ZT063.ttf` (218 KB),
  `ZT825.ttf` (5.7 MB), `ZT842.ttf` (56 KB), `Thai.ttf` (182 KB),
  `Arabic.ttf` (120 KB), `Harmony.ttf` (8.3 MB), `Korean.ttf` (6.2 MB),
  `Korean.otf` (2.2 MB), `kmf.ttf` (56 KB), plus Flutter-asset fonts
  `emoji.ttf`, `icon.ttf`, `NotoSansKhmer-Regular.ttf`, and the PDF.js
  standard fonts (`LiberationSans-*`). The default family `ZT001.ttf` and the
  rest of the ZT catalog are referenced by name and downloaded from the font
  service (`fontlib_zh-cn.json` lists ZT-code, name, URL, VIP flag, thumbnail)
  **[V]**.
* `fontConfig.json` (assets) defines default font names and the
  UI font-size presets in mm: `1.8, 1.9, 2.3, 2.6, ..., 71.8` **[V]**.
* Font fallback handles CJK, Thai, Arabic, Korean, Khmer, emoji; the
  `FontCollection` logs `defaultFallback: unicode=0x%04X, locale='%s'` **[V]**.
* Text fitting modes (`textStyle`): `norm` -> resize mode, `minimized` ->
  minimized mode, `adaptive` -> adaptive mode; horizontal/vertical writing and
  rich text runs (`RichText::ParsingJson`) are supported **[V]**.

### 5.5 Barcode and QR

* The engine embeds **Zint** (strings `Zint Generated Symbol`, Zint error codes
  such as `203: Invalid character in data`, `224: Selected symbology cannot be
  rendered as dots`, `505: Data too long for specified Aztec Code symbol size`)
  **[V]**.
* `BarcodeHelper::checkBarcodeType(int)` accepts codeType 16..28 and 31..34 **[V]**
  (disassembly of the range check; 29/30 and 35+ are rejected).
* `BarcodeHelper::CovBarCodeType(int)` maps app `codeType` to Zint symbology via
  a 19-entry table at file offset `0xd6bec` **[V]**:

| app codeType | Zint id | Zint name |
|---|---|---|
| 16 | 16 | EAN128 / GS1-128 |
| 17 | 20 | Code 128 |
| 18 | 20 | Code 128 |
| 19 | 20 | Code 128 |
| 20 | 20 | Code 128 |
| 21 | 34 | UPC-A |
| 22 | 37 | UPC-E |
| 23 | 13 | EANX (EAN-13/EAN-8) |
| 24 | 13 | EANX (EAN-13/EAN-8) |
| 25 | 25 | Code 93 |
| 26 | 8 | Code 39 |
| 27 | 18 | Codabar |
| 28 | 3 | Interleaved 2 of 5 |
| 29 | 0 | (none) |
| 30 | 0 | (none) |
| 31 | 58 | QR Code |
| 32 | 55 | PDF417 |
| 33 | 71 | Data Matrix |
| 34 | 92 | DotCode |

  The table values were read from the binary; the Zint names come from Zint's
  own symbology enum. Note codeType 24 in both bundled templates is an
  EAN-13-sized 13-digit value, consistent with EANX **[V/I]**.
* `BarcodeHelper::formatBarcodeForZint`, `formatBarcodeForDisplay`,
  `validate`, `isInputComplete`, `RenderBinaryBarcodeFromZint` handle
  normalisation, check digits, Human-Readable Text and bitmap generation **[V]**.
* QR: `QrCodeJson` + `CRender_Skia::GetQrBitmap(width, height, pixels, vector<int>)`;
  `BarcodeHelper::CovcorrectLevel` maps app level 0..3 to Zint levels 1..4 **[V]**.

### 5.6 Images

`ImageJson` carries `imageData` (encoded bytes) plus
`imageProcessingType` (int) and `imageProcessingValue` (int array) **[V]**.
The engine contains:

* **Leptonica** (image I/O, scaling, rotation, adaptive binarization,
  morphology, deskew) and **Doxa** PDF rasterizer (`FromDoxaImage`) **[V]**.
* `ProcessBinaryImage`, `ProcessV16GrayImage`, `ProcessPdfImagePipeline`,
  `TryEnhanceMaterialLineArtBitmap`, `ProcessDocumentImageBarcodeEnhancement`,
  `OverlayBarcodeEnhanceItems` - the image-processing modes **[V]**.
* `MeanThresholdAlgorithm::processImage(Pix*, float, int, MeanThresholdParams*)`
  with `calculateImageMean`, `countPixels`, `calculateStatistics`,
  `validateInputImage`, `clampThreshold`, `applyThreshold` - an adaptive
  mean-threshold binarizer for photos/documents **[V]**.
* Stucki error diffusion is present (`IM_ErrorDiffusionStucki_F/I`), used when
  rotated/grayscale bitmaps are prepared **[V]**.

### 5.7 Binary vs 16-level gray output

Two post-processing paths exist **[V]**:

**(a) Binary (1 bit/dot)** - per-element thresholds and final image
thresholding (`ImageElementThreshold`, `SkBitmapThresholdARGB`,
`threshold_Algorithm`). Ink is dark.

**(b) V16 gray (16 levels)** - `CRender_Skia::V16GrayData` /
`ProcessV16GrayImage` / `PrintV16GrayData`. Recovered exactly by disassembly:

```
luminance   = (29*B + 150*G + 77*R) / 256           # Rec.601 weights [V]
level       = clamp(round(v / 16), 0, 15)            # step 16 [V]
output      = 17 * level                            # LUT at offset 0xd58a0 [V]
error       = v - output
diffuse     : right 5/16, bottom-left 2/16, bottom 6/16, bottom-right 3/16   [V]
```

The LUT bytes at `0xd58a0` are `00 11 22 33 44 55 66 77 88 99 aa bb cc dd ee ff`
(i.e. `level*17`) **[V]**. The Dart side gates this path with
`supportSixteenGrayPrint`, `keepSixteenGray`,
`applySixteenGrayImageDefault` **[V]**.

### 5.8 Result object

`nPrintDraw` returns a `com.niimbot.canvas.image.NBCanvasImage` instance whose
fields were read from the JNI field lookups **[V]**:

```
data      : byte[]     the rendered buffer
channels  : int        set to 4 by nPrintDraw
width     : int
height    : int
x, y      : int        print-area offset
errorCode : int
errorInfo : String
```

`CRender_Skia::setPrintResult` allocates the buffer, calls
`PrintBitmapData(bitmap, buffer, arg)`, and stores `data`, size and a success
flag into its `Result_Skia` **[V]**.

### 5.9 Excel import pipeline

Excel files are decoded by two native libraries behind JNI shims **[V]**:

| library | implementation | evidence |
|---|---|---|
| `libniimbot_excel.so` (19 KB) -> `libniimbot_calamine_excel.so` (1.2 MB) | Rust | `OpenExcelV2`, `CloseExcelV2`, `IsRecognizedExcelFormatV2`; crates quick-xml, zip 2.5, encoding_rs, chrono, miniz_oxide |
| `libkit.so` (5.6 MB) | Go "excel-kit" | `github.com/richardlehane/mscfb`, `msoleps`, `xuri/efp`, `xuri/nfp`, `golang.org/x/text`, `shopspring/decimal` (OLE/CFB containers, number formats, formula parsing, encodings) |

Dart orchestration (`niimbot_flutter_canvas`) **[V]**: `model\excel\excel_manager.dart`,
`excel_covert_manager.dart`, `excel_bind_info.dart`, `excel_detail.dart`,
`excel_transform_manager.dart`, `excel_row_transform.dart`, `data_source_wrapper.dart`,
`widgets\excel\import_excel_helper.dart`, `field_manager\*`,
`file_import\excel_sheet_encoder.dart`, and `model\goods_row_codec.dart`.
Excel rows become a data source; element `fieldName`s bind to columns and the
canvas expands one label per row.

### 5.10 PDF import

PDF files are rendered with **Doxa** (`CRender_Skia::FromDoxaImage`) **[V]**;
PDF.js assets are bundled under `assets/pdfjs` **[V]**.
Dart-side PDF handling lives in `niimbot_flutter_canvas\src\model\pdf\*`
(`pdf_import_session.dart`, `pdf_page_processor.dart`, `pdf_grid_layout.dart`,
`taiwan_pdf_layout_service.dart`) **[V]**.

---

## 6. Geometry, DPI and orientation

### 6.1 Verified conversion code

`mm2pixel` (symbol `_Z8mm2pixelff`, 0xabf23c) **[V]**:

```
pixels = roundf( scale * min(mm, 5000.0), 6 )        # w0 = 6 is passed to the rounding helper
```

`pixel2mm` (0xabf25c) **[V]**:

```
mm = roundf( px / scale, 6 )
```

The JNI wrappers `mmToPixel`/`pixelToMm` return 0 when either argument is <= 0
**[V]**. `inchToMm`/`mmToInch` are the 25.4 factor **[V]**.

`scale` is dots per millimetre supplied by Dart. For 203 dpi:
`203/25.4 = 7.9921`; for 300 dpi: `11.8110`.

### 6.2 203 vs 300 dpi

`printerList.json` carries two resolution fields per printer **[V]**:

| paccuracyName | paccuracy | count in printerList.json |
|---|---|---|
| 203 | 8 | 57 |
| 300 | 9 | 23 |

`paccuracyName` is the authoritative dpi string used by the template
(`paccuracyName: 203`) **[V]**. `paccuracy` is a small legacy resolution class
(8 vs 9) - it is *not* dots/mm (300 dpi would be 11.81) and should not be used
for geometry **[V/I]**. `paccuracyName` values seen: 200 (test list only),
203, 300.

The Dart snapshot contains `_fontSizeMap200DPI`, `_fontSizeMap300DPI`,
`_calculatePrinterDpiRatio` and `printerDpi`, i.e. font sizes and preview zoom
are DPI-normalised **[V]**.

### 6.3 Orientation

* Printer models declare `printDirection` 0/90/180/270 in `printerList.json`
  and `printMethodCode` 1/2/3 (print alignment; code 2 is labelled
  "居中"/centered in the table) **[V]**.
* Templates carry `rotate` (and `canvasRotate`); `nPrintDraw` receives an
  `orientation` parameter and margins **[V]**.
* Element geometry stays in the template's own coordinate system; the native
  renderer composes, rotates and offsets the final bitmap into the print area.
  The exact interaction between template `rotate`, printer `printDirection`
  and the `orientation` argument is only partly observable statically
  **[U]** - it should be confirmed by printing a known asymmetric pattern.

### 6.4 Margins and print area

`margin` in a template is `[left, top, right, bottom]` mm **[V]**.
`printerImageProcessingInfo` (asset `printer_json_40_30.txt`) shows the wrapper
sent to the native margin API **[V]**:

```json
{"printerImageProcessingInfo": {"name": "中文测试", "width": 40, "height": 30,
  "margin": [0.5, 0, 0.5, 0], "horizontalOffset": 0, "verticalOffset": 0,
  "printQuantity": 5, "orientation": 0}}
```

---

## 7. From bitmap to printer rows

The transport protocol is documented in the companion analysis
(`analysis/cross_platform_plan.md`, `analysis/niimbot_frame.py`). For this
report the relevant facts are:

* The printer is a 1-bit thermal head. Rows are sent with command `0x85`
  (bitmap row: row number, black-pixel count, repeat count, pixel bytes),
  `0x84` (empty rows), `0x83` (indexed row for <= 6 black pixels) and `0x8d`
  (16-level gray row, 16-bit length) **[V/I from the protocol research]**.
* Packing is MSB-first: pixel 0 is bit 7 of byte 0, rows padded to whole bytes
  **[I]** - this is the documented NIIMBOT row format and matches
  `ceil(width/8)` row sizing.
* The app's native engine hands Dart an `NBCanvasImage` (data/channels/width/
  height/x/y) **[V]**; the print strategy layer (`niimbot_print_strategy`,
  `C1PrintManager`, `C1PrintData`) wraps it into print tasks with density,
  speed, label type and quantity.
* The gray path maps to `0x8d` rows; the Dart feature flags
  (`supportSixteenGrayPrint`) decide whether a model uses it **[V/I]**.

The exact byte layout of `NBCanvasImage.data` (channels = 4) is **[U]**: the
native buffer is 4 bytes per pixel, and the final 1-bit/gray row encoding for
the protocol happens downstream in the Dart print stack.

---

## 8. Storage and serialization

From `libapp.so` package/class names and the architecture map **[V]**:

| store | use |
|---|---|
| **Isar** (`libisar.so`) | primary database: templates, print history, print content logs, folders, ads, messages, data sources (`package:text/database/isar_db_manager.dart`, `database/C1/niimbot_template_db_utils.dart`, `template_detail_model.dart`, `print_content_log_model.dart`) |
| **Hive CE** | HTTP response cache (`http_cache_hive_store`), boxes |
| **MMKV** (`libmmkv.so`) | native key-value preferences |
| **shared_preferences** | settings |
| **sqflite** | `flutter_cache_manager` |

Serialization forms:

* Template document: JSON (`TemplateData`) with `toJson`/`fromJson` per model
  class; persisted as JSON in Isar (`templateModelToIsarModel`,
  `prepareSceneTemplateJsonForPersistence`) **[V]**.
* `usedFonts` is a map of font code to file name; font files live in the app's
  font directory and are referenced by `fontConfig.json` **[V]**.
* Images are embedded as base64 in `imageData` (native parser requires a
  string) or referenced by URL/path in `backgroundImage`/`thumbnail` **[V]**.
* Scene templates (the schema-driven forms) are JSON with expression bindings
  (`{{ ... }}`) evaluated by `niimbot_scene_engine` **[V]**.

---

## 9. Bundled assets relevant to label design

Under `xapk\base\apktool\assets\` **[V]**:

| file | size | contents |
|---|---|---|
| `flutter_assets\assets\config\c1_default_template_file.json` | 3.7 KB | default C1 template (30x6 mm, 1 text element, rotate 90, paccuracy 203) |
| `flutter_assets\assets\config\default_layout_scheme.json` | 3.2 KB | Yoga flex layout scheme for goods labels |
| `flutter_assets\assets\config\default_goods_field_info.json` | 2.2 KB | default goods fields |
| `flutter_assets\assets\config\printerList.json` | 345 KB | 80 printer models: resolution, direction, widths, consumables |
| `flutter_assets\assets\config\printerList_test.json` | 394 KB | same for the test environment |
| `flutter_assets\assets\config\device_series_product_env.json` / `_test_env.json` | 10/12 KB | device series |
| `flutter_assets\assets\config\nfcHelper.json` | 60 KB | NFC tag data |
| `flutter_assets\assets\config\system_app_config.json` | 12 KB | app config |
| `flutter_assets\assets\config\app_config.json` | 2.5 KB | app config |
| `flutter_assets\assets\config\home_quick_action_default.json` | 1.7 KB | home shortcuts |
| `flutter_assets\assets\医药价签模板.json` | 5.8 KB | bundled template "medical price tag" |
| `flutter_assets\assets\商品模板.json` | 8.6 KB | bundled template "goods label" (94x40 mm, 5 text + 1 barcode) |
| `flutter_assets\assets\print_json_40_30.txt` | 3.7 KB | full template example (40x30) |
| `flutter_assets\assets\printer_json_40_30.txt` | 271 B | print-job wrapper example |
| `flutter_assets\assets\print_json_45_80.txt` | 343 B | minimal template example |
| `fontConfig.json` | 1 KB | default font names + mm font-size presets |
| `flutter_assets\assets\fontlib_zh-cn.json` | 86 KB | downloadable font catalog (ZT code, name, URL, VIP, thumbnail) |
| `ZT063.ttf` / `ZT825.ttf` / `ZT842.ttf` / `Thai.ttf` / `Arabic.ttf` / `Harmony.ttf` / `Korean.ttf` / `Korean.otf` / `kmf.ttf` | 218 KB / 5.7 MB / 56 KB / 182 KB / 120 KB / 8.3 MB / 6.2 MB / 2.2 MB / 56 KB | bundled label fonts |

No pre-rendered label bitmaps or design archives are bundled; designs are user
data in Isar/cloud.

`res\raw\` contains no label material - only Lottie animations
(`animate_cap_app_loading.json` 139 KB, `anim_bt_searching.json`,
`anim_search_device.json`, `anim_wifi_connect.json`, ...), sounds
(`beep.ogg`, `zxing_beep.ogg`, `ps_click_music.wav`) and Firebase/billing keep
files **[V]**. Other asset trees (`assets\models` ML models, `assets\language`,
`assets\pdfjs`, `assets\mlkit_barcode_models`) are unrelated to label design
except PDF.js and the ML Kit barcode models used for scanning.

---

## 10. Reimplementing label rendering from scratch

The reference implementation is `analysis/label_render.py` (this directory).
It reproduces the verified parts of the pipeline and is intentionally small.

### 10.1 Algorithm

1. **Parse** the template JSON. Read `width`, `height` (mm), `rotate`,
   `elements[]` sorted by `zIndex`.
2. **Choose the target resolution** `dpi` (203 or 300) and compute
   `scale = dpi / 25.4` dots/mm.
3. **Size the raster**: `W = round(scale*width)`, `H = round(scale*height)`.
4. **Draw on a white 8-bit canvas**, element by element:
   * convert every geometry value from mm to dots with the verified formula;
   * text: load `fontCode`/`fontFamily` font at `fontSize` mm, shape, align with
     `textAlignHorizonral`/`textAlignVertical`, honour `colorReverse`;
   * image: decode `imageData`, resize to the element box, convert to
     luminance, then dither/threshold;
   * graph/line: rectangle/ellipse/line with `lineWidth` mm;
   * table: compute row/column edges from `rowHeight[]`/`columnWidth[]`, draw
     grid lines, then each cell's text;
   * barcode/QR: use a real encoder (the app uses Zint; e.g. the `zint` CLI or
     `python-barcode` + `qrcode`).
5. **Binarize**:
   * text/shapes/barcodes: hard black/white (anti-aliasing thresholded);
   * photos: adaptive mean threshold or error diffusion
     (Floyd-Steinberg/Stucki). The app's V16 path uses the exact
     16-level algorithm in section 5.7.
6. **Pack rows**: MSB-first, `ceil(W/8)` bytes per row, ink = 1. For the gray
   path, pack 4-bit levels, high nibble first.
7. **Emit the printer job**: PrintStart (`0x01`), PageStart (`0x03`),
   SetPageSize (`0x13`), rows (`0x85`/`0x84`/`0x83`/`0x8d`), PageEnd (`0xe3`),
   PrintEnd (`0xf3`) - see `analysis/niimbot_frame.py` for framing.

### 10.2 Reference code

`analysis/label_render.py` implements steps 1-6 (barcode/QR as placeholders,
fonts via PIL, dithering, V16 quantizer, packing).

### 10.3 Verification results

Commands run:

```
python analysis\label_render.py "xapk\base\apktool\assets\flutter_assets\assets\config\c1_default_template_file.json" ^
    --dpi 203 --out analysis\out\c1_default_203 --font "xapk\base\apktool\assets\ZT063.ttf" --gray
python analysis\label_render.py "xapk\base\apktool\assets\flutter_assets\assets\%E5%95%86%E5%93%81%E6%A8%A1%E6%9D%BF.json" ^
    --dpi 203 --out analysis\out\goods_203 --font "xapk\base\apktool\assets\ZT063.ttf"
python analysis\label_render.py "xapk\base\apktool\assets\flutter_assets\assets\config\c1_default_template_file.json" ^
    --dpi 300 --out analysis\out\c1_default_300 --font "xapk\base\apktool\assets\ZT063.ttf"
```

Results **[V]**:

| case | label mm | dpi | raster dots | row bytes | packed bytes | sha256 (packed) |
|---|---|---|---|---|---|---|
| C1 default | 30 x 6 | 203 | 240 x 48 | 30 | 1440 | `52dbd4365b026555e3382c056240376d3aa319c7e46c1aa7c38caa4883570517` |
| C1 default | 30 x 6 | 300 | 354 x 71 | 45 | 3195 | `b3d32f2fb9bc8d66245ea785af431aafbf8f96413f502455352b1ea3e4278254` |
| Goods template | 94 x 40 | 203 | 751 x 320 | 94 | 30080 | `49134fa5aead6dda7c2c36b28067c93a953da1648c41c1e7579c4549810f1d22` |

The packer was verified to round-trip: unpacking each `.bin` reproduces the
binary raster exactly for all three cases (`OK`). V16 output for the C1 default
at 203 dpi: 5760 bytes, max level 15, sha256
`907c2e3cc0dc7d0dc17827521badb7be0f647b6b945f1bac2e68094fd47568a7`.

Artifacts: `analysis/out/*.png`, `*.bin`, `*.v16.bin`, `*.v16.png`.

Expected differences from the app: the app renders with Skia and real fonts
(fontCode ZT001/ZT209/...), uses Zint for barcode/QR, and applies its own
adaptive image thresholds. The prototype is a structural reference, not a
byte-identical clone.

---

## 11. Confidence and open questions

Resolved **[V]**:

* Template JSON schema and units (mm), element types and fields.
* Dart package/module decomposition and the layout/render JSON stages.
* Native renderer identity and API (`NBCanvasImageApi`), Skia/Zint/Leptonica/
  Doxa/ICU usage, element JSON classes.
* mm<->dots formulas, 203/300 dpi selection, V16 quantizer (luminance weights,
  step, LUT, diffusion kernel), codeType→Zint table.
* Result object fields, storage engines, bundled assets.

Open **[U]**:

1. Exact bit layout of `NBCanvasImage.data` (channels = 4) and where Dart
   converts it to the `0x85`/`0x8d` row payloads.
2. Semantics of template `rotate` vs printer `printDirection` vs the
   `orientation` argument.
3. `paccuracy` numeric field meaning (8/9) - use `paccuracyName` instead.
4. Default image-processing parameters (`imageProcessingValue`) per
   `imageProcessingType`; these come from Dart and were not enumerated.
5. Whether the 16-level path packs 4-bit rows directly or is re-quantized in
   the print strategy layer.

---

## Appendix A - native `CRender_Skia` / `CParsingJson` symbols

Full list with addresses and sizes: `analysis/out/render_engine_symbols.txt`
(142 entries), obtained from the ELF dynamic symbol table with LIEF. Addresses
are link-time virtual addresses (segment 0 maps 1:1 to file offsets).

## Appendix B - helper scripts used

| script | purpose |
|---|---|
| `scan.py`, `ctx.py`, `dump.py` | workspace-provided string search/dump |
| `elfsyms.py` | early ELF section-symbol reader (superseded by LIEF) |
| `findsym.py` | search exported symbols across all `.so` |
| `disasm.py` | Capstone disassembly of an address range |
| `calls.py` | call-graph extraction for a function range |
| `strrefs.py` | recover string references in a function |
| `nearest.py` | nearest containing symbol for an address |
| `analysis/label_render.py` | reference renderer (this report) |
