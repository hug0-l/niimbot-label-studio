import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import type { ElementType } from './types';

/**
 * Dependency-free i18n: flat key dictionaries, `{name}` interpolation,
 * `_one` / `_other` plural keys when `count` is passed, English fallback.
 */

export type Lang = 'en' | 'zh-TW';

export const LANGS: Array<{ id: Lang; label: string }> = [
  { id: 'en', label: 'EN' },
  { id: 'zh-TW', label: '繁中' },
];

type Dict = Record<string, string>;

const en: Dict = {
  'app.tabElement': 'Element',
  'app.tabLayers': 'Layers',
  'app.tabValues': 'Values',
  'app.tabLabel': 'Label',
  'app.tabData': 'Data',
  'app.confirmNew': 'Discard the current label and start a new one?',
  'app.confirmOpen': 'Discard unsaved changes and open another label?',
  'app.restoreDraft': 'An autosaved draft was found. Restore it?',
  'app.opened': 'Opened {name}',
  'app.openFailed': 'Could not open {name}: {error}',
  'app.saved': 'Saved label.json',
  'app.exportFailed': 'PNG export failed',
  'app.exported': 'Exported PNG at {dpi} dpi',
  'app.backend': 'Backend: {message}',
  'app.backendError': 'Backend error: {error}',
  'app.templateLoaded': 'Loaded template {name}',
  'app.projectOpened': 'Opened project {name}',
  'app.projectOpenFailed': 'Could not open project {name}: {error}',
  'app.projectSaved': 'Saved project {name}',
  'app.projectSaveFailed': 'Could not save project: {error}',

  'footer.elements_one': '{count} element',
  'footer.elements_other': '{count} elements',
  'footer.values_one': '{count} value',
  'footer.values_other': '{count} values',
  'footer.selected': '{type} selected',
  'footer.nothingSelected': 'Nothing selected',
  'footer.printerNone': 'No printer connected',
  'footer.printerConnected': 'Connected: {name}',

  'toolbar.brandSub': 'NIIMBOT · mm editor',
  'toolbar.new': 'New',
  'toolbar.newTip': 'New label',
  'toolbar.open': 'Open',
  'toolbar.openTip': 'Open label JSON',
  'toolbar.templates': 'Templates',
  'toolbar.templatesTip': 'Load a bundled NIIMBOT template',
  'toolbar.save': 'Save',
  'toolbar.saveTip': 'Save label JSON (Ctrl+S)',
  'toolbar.openProject': 'Open project',
  'toolbar.openProjectTip': 'Open a .niimbotproj project (Ctrl+Shift+O)',
  'toolbar.saveProject': 'Save project',
  'toolbar.saveProjectTip': 'Save the full editor state as a .niimbotproj project (Ctrl+Shift+S)',
  'toolbar.export': 'Export PNG',
  'toolbar.exportTip': "Export a PNG at the label's print resolution",
  'toolbar.print': 'Print',
  'toolbar.printTip': 'Connect a printer to enable printing',
  'toolbar.language': 'Language',

  'palette.aria': 'Element palette',
  'palette.insert': 'Insert',
  'palette.text': 'Text',
  'palette.qr': 'QR',
  'palette.barcode': 'Barcode',
  'palette.dataMatrix': 'Data MX',
  'palette.image': 'Image',
  'palette.textTip': 'Add a text element',
  'palette.qrTip': 'Add a QR code',
  'palette.barcodeTip': 'Add a 1D barcode',
  'palette.dataMatrixTip': 'Add a Data Matrix code',
  'palette.imageTip': 'Add an image',

  'props.empty': 'No element selected',
  'props.emptyHint': 'Click an element on the canvas, or add one from the palette on the left.',
  'props.arrowNudge': 'arrow keys nudge',
  'props.layer': 'layer {index}/{total}',
  'props.geometry': 'Geometry',
  'props.content': 'Content',
  'props.textLabel': 'Text (use {key} placeholders)',
  'props.fontFamily': 'Font family',
  'props.fontSize': 'Font size',
  'props.align': 'Align',
  'props.fontPath': 'Font file path',
  'props.fontPathHint':
    'The custom font path is saved with the document for the printer renderer. The canvas preview uses the selected family.',
  'props.errorCorrection': 'Error correction',
  'props.symbology': 'Symbology',
  'props.noImage': 'No image selected.',
  'props.chooseImage': 'Choose image…',
  'props.imageAlt': 'Embedded element',
  'props.imageHint': 'Images are embedded in the document as data URLs.',
  'props.arrange': 'Arrange',
  'props.sendBack': 'Send to back',
  'props.sendBackward': 'Send backward',
  'props.bringForward': 'Bring forward',
  'props.bringToFront': 'Bring to front',

  'common.width': 'Width',
  'common.height': 'Height',
  'common.data': 'Data',
  'common.clear': 'Clear',
  'common.duplicate': 'Duplicate',
  'common.delete': 'Delete',
  'common.save': 'save',

  'align.left': 'left',
  'align.center': 'center',
  'align.right': 'right',

  'font.default': 'Sans (default)',
  'font.arial': 'Arial',
  'font.segoe': 'Segoe UI',
  'font.noto': 'Noto Sans TC',
  'font.jhenghei': 'Microsoft JhengHei',
  'font.pingfang': 'PingFang TC',
  'font.custom': 'Custom…',

  'values.hint':
    'Reference values from text, QR, barcode or Data Matrix content with {key}. Placeholders are resolved on the canvas; the saved document keeps both the template and the values.',
  'values.key': 'Key',
  'values.value': 'Value',
  'values.empty': 'No values yet.',
  'values.add': 'Add value',
  'values.keyAria': 'Value key',
  'values.valueAria': 'Value for {key}',
  'values.remove': 'Remove {key}',

  'label.title': 'Label',
  'label.printResolution': 'Print resolution',
  'label.geometryHint': 'Geometry is millimetres; the renderer converts with',
  'label.geometryHint2': '203 dpi ≈ 8 dots/mm, 300 dpi ≈ 11.8 dots/mm.',
  'label.document': 'Document',
  'label.docSummary': '{elements} · {values} · schema v{version}',

  'printer.title': 'Printer',
  'printer.notConnected': 'not connected',
  'printer.connected': 'connected',
  'printer.disabledHint': 'Printing is disabled until a NIIMBOT transport is connected.',
  'printer.scan': 'Scan',
  'printer.scanning': 'Scanning…',
  'printer.connect': 'Connect',
  'printer.connecting': 'Connecting…',
  'printer.disconnect': 'Disconnect',
  'printer.disconnecting': 'Disconnecting…',
  'printer.devices': 'Devices',
  'printer.noDevices': 'No devices found yet. Press Scan to search.',
  'printer.desktopOnly': 'Desktop app only. Run the Tauri app to use the printer.',
  'printer.protocol': 'Protocol',
  'printer.maxSend': 'Max send size',
  'printer.address': 'Address',
  'printer.scanFailed': 'Scan failed: {error}',
  'printer.connectFailed': 'Connection failed: {error}',
  'printer.disconnectFailed': 'Disconnect failed: {error}',
  'printer.chipNone': 'No printer',
  'printer.checkBackend': 'Check backend',
  'printer.checking': 'Checking…',

  'layers.title': 'Layers',
  'layers.hint': 'Drag to reorder · Alt+↑/↓ moves the selected layer',
  'layers.empty': 'No elements yet',
  'layers.emptyHint': 'Add elements from the palette to manage them here.',
  'layers.hide': 'Hide',
  'layers.show': 'Show',
  'layers.lock': 'Lock',
  'layers.unlock': 'Unlock',
  'layers.delete': 'Delete',
  'layers.hidden': 'Hidden',
  'layers.locked': 'Locked',
  'layers.short.text': 'Text',
  'layers.short.qr': 'QR',
  'layers.short.barcode': 'Barcode',
  'layers.short.datamatrix': 'Data Matrix',
  'layers.short.image': 'Image',
  'layers.renamePlaceholder': 'Layer name',
  'layers.renameHint': 'Double-click a layer name to rename it',

  'templates.title': 'Templates',
  'templates.subtitle': 'Built-in and local NIIMBOT templates',
  'templates.loading': 'Reading templates…',
  'templates.empty': 'No templates found',
  'templates.emptyHint':
    'Copy NIIMBOT template JSON files into app/templates/ and reopen this gallery.',
  'templates.desktopOnly': 'Local templates are available in the desktop app.',
  'templates.meta_one': '{width} × {height} mm · {count} element',
  'templates.meta_other': '{width} × {height} mm · {count} elements',
  'templates.unreadable': 'Not a NIIMBOT template',
  'templates.close': 'Close',
  'templates.loadFailed': 'Could not load {name}: {error}',
  'templates.sourcesAria': 'Template sources',
  'templates.sourceBuiltin': 'Built-in',
  'templates.sourceLocal': 'Local NIIMBOT',
  'templates.search': 'Search templates',
  'templates.searchPlaceholder': 'Search id, use case or tag…',
  'templates.sort': 'Sort',
  'templates.sortName': 'Name',
  'templates.sortCategory': 'Category',
  'templates.sortUsecase': 'Use case',
  'templates.sortSize': 'Label size',
  'templates.sortElements': 'Elements',
  'templates.categoryFilter': 'Category filter',
  'templates.categoryAll': 'All',
  'templates.results_one': '{count} template',
  'templates.results_other': '{count} templates',
  'templates.sizeMeta': '{width} × {height} mm',
  'templates.dpi': '{dpi} dpi',
  'templates.elements_one': '{count} element',
  'templates.elements_other': '{count} elements',
  'templates.noResults': 'No templates match the filters',
  'templates.noResultsHint': 'Clear the search or choose another category.',

  'canvas.empty': 'Add an element from the palette to start',
  'canvas.zoomOut': 'Zoom out',
  'canvas.zoomIn': 'Zoom in',
  'canvas.zoom': 'Zoom',
  'canvas.fit': 'Fit',
  'canvas.actualSize': '1:1',
  'canvas.actualSizeHint': 'Actual size: 96 px per inch (1 mm = 96/25.4 px)',
  'canvas.oneToOne': '1:1',
  'canvas.calibrate': 'Calibrate…',
  'canvas.calibrateHint': 'Match the on-screen ruler to a real object',
  'canvas.calibrationTitle': 'Display calibration',
  'canvas.calibrationHint':
    'Adjust the scale until the line below measures the width of a credit card (85.6 mm) on your screen.',
  'canvas.calibrationReference': '{mm} mm reference (credit card width)',
  'canvas.calibrationFactor': 'Scale',
  'canvas.calibrationReset': 'Reset',
  'canvas.calibrationClose': 'Done',

  'data.title': 'Mail merge',
  'data.hint':
    'Import a CSV, TSV or XLSX table, map columns to value keys, preview a row on the canvas, then export or print every row.',
  'data.source_one': '{name} · {count} row',
  'data.source_other': '{name} · {count} rows',
  'data.import': 'Import table…',
  'data.close': 'Close and restore',
  'data.noData': 'No table imported yet.',
  'data.rowsCapped': 'Only the first {max} rows are used.',
  'data.mapping': 'Column mapping',
  'data.noValues': 'The document has no value keys yet. Add them in the Values tab.',
  'data.ignore': 'Don’t map',
  'data.mapAria': 'Column for {key}',
  'data.preview': 'Preview',
  'data.first': 'First row',
  'data.prev': 'Previous row',
  'data.next': 'Next row',
  'data.last': 'Last row',
  'data.row': 'Row {index} of {count}',
  'data.noRows': 'No rows',
  'data.exportAll': 'Export all PNGs',
  'data.exporting': 'Exporting…',
  'data.printAll': 'Print all',
  'data.printing': 'Printing…',
  'data.copies': 'Copies',
  'data.desktopPrintOnly': 'Printing the batch is available in the desktop app.',
  'data.xlsxDesktopOnly':
    'XLSX import is available in the desktop app. Use CSV or TSV in the browser.',
  'data.emptyTable': 'No columns found in {name}.',
  'data.parseFailed': 'Could not read the table: {error}',
  'data.exported': 'Exported {count} PNGs',
  'data.printed': 'Printed {count} labels',
  'data.printFailed': 'Print failed: {error}',

  'element.text': 'Text',
  'element.qr': 'QR code',
  'element.barcode': 'Barcode',
  'element.datamatrix': 'Data Matrix',
  'element.image': 'Image',
  'element.chooseImage': 'Choose image…',
  'element.noData': 'No data',
  'element.rendering': 'Rendering…',
};

const zhTW: Dict = {
  'app.tabElement': '元素',
  'app.tabLayers': '圖層',
  'app.tabValues': '數值',
  'app.tabLabel': '標籤',
  'app.tabData': '資料',
  'app.confirmNew': '要捨棄目前的標籤並重新開始嗎？',
  'app.confirmOpen': '要捨棄未儲存的變更並開啟其他標籤嗎？',
  'app.restoreDraft': '找到自動儲存的草稿，要還原嗎？',
  'app.opened': '已開啟 {name}',
  'app.openFailed': '無法開啟 {name}：{error}',
  'app.saved': '已儲存 label.json',
  'app.exportFailed': 'PNG 匯出失敗',
  'app.exported': '已匯出 {dpi} dpi PNG',
  'app.backend': '後端：{message}',
  'app.backendError': '後端錯誤：{error}',
  'app.templateLoaded': '已載入範本 {name}',
  'app.projectOpened': '已開啟專案 {name}',
  'app.projectOpenFailed': '無法開啟專案 {name}：{error}',
  'app.projectSaved': '已儲存專案 {name}',
  'app.projectSaveFailed': '無法儲存專案：{error}',

  'footer.elements_one': '{count} 個元素',
  'footer.elements_other': '{count} 個元素',
  'footer.values_one': '{count} 個數值',
  'footer.values_other': '{count} 個數值',
  'footer.selected': '已選取{type}',
  'footer.nothingSelected': '未選取任何元素',
  'footer.printerNone': '尚未連接印表機',
  'footer.printerConnected': '已連接：{name}',

  'toolbar.brandSub': 'NIIMBOT · 毫米標籤編輯器',
  'toolbar.new': '新增',
  'toolbar.newTip': '新增標籤',
  'toolbar.open': '開啟',
  'toolbar.openTip': '開啟標籤 JSON',
  'toolbar.templates': '範本',
  'toolbar.templatesTip': '載入內建的 NIIMBOT 範本',
  'toolbar.save': '儲存',
  'toolbar.saveTip': '儲存標籤 JSON（Ctrl+S）',
  'toolbar.openProject': '開啟專案',
  'toolbar.openProjectTip': '開啟 .niimbotproj 專案（Ctrl+Shift+O）',
  'toolbar.saveProject': '儲存專案',
  'toolbar.saveProjectTip': '將完整編輯狀態儲存為 .niimbotproj 專案（Ctrl+Shift+S）',
  'toolbar.export': '匯出 PNG',
  'toolbar.exportTip': '以標籤列印解析度匯出 PNG',
  'toolbar.print': '列印',
  'toolbar.printTip': '連接印表機後即可列印',
  'toolbar.language': '語言',

  'palette.aria': '元素面板',
  'palette.insert': '插入',
  'palette.text': '文字',
  'palette.qr': 'QR',
  'palette.barcode': '條碼',
  'palette.dataMatrix': '資料矩陣',
  'palette.image': '圖片',
  'palette.textTip': '新增文字元素',
  'palette.qrTip': '新增 QR 碼',
  'palette.barcodeTip': '新增一維條碼',
  'palette.dataMatrixTip': '新增資料矩陣碼',
  'palette.imageTip': '新增圖片',

  'props.empty': '未選取元素',
  'props.emptyHint': '在畫布上點選元素，或從左側面板新增。',
  'props.arrowNudge': '方向鍵微調',
  'props.layer': '圖層 {index}/{total}',
  'props.geometry': '位置與尺寸',
  'props.content': '內容',
  'props.textLabel': '文字（可用 {key} 佔位符）',
  'props.fontFamily': '字型',
  'props.fontSize': '字級',
  'props.align': '對齊',
  'props.fontPath': '字型檔路徑',
  'props.fontPathHint': '自訂字型路徑會隨文件儲存，供印表機渲染使用；畫布預覽會使用所選字型。',
  'props.errorCorrection': '容錯等級',
  'props.symbology': '條碼類型',
  'props.noImage': '尚未選擇圖片。',
  'props.chooseImage': '選擇圖片…',
  'props.imageAlt': '內嵌元素',
  'props.imageHint': '圖片會以 data URL 內嵌在文件中。',
  'props.arrange': '排列',
  'props.sendBack': '移到最下層',
  'props.sendBackward': '下移一層',
  'props.bringForward': '上移一層',
  'props.bringToFront': '移到最上層',

  'common.width': '寬度',
  'common.height': '高度',
  'common.data': '資料',
  'common.clear': '清除',
  'common.duplicate': '複製',
  'common.delete': '刪除',
  'common.save': '儲存',

  'align.left': '靠左',
  'align.center': '置中',
  'align.right': '靠右',

  'font.default': '預設（Sans）',
  'font.arial': 'Arial',
  'font.segoe': 'Segoe UI',
  'font.noto': 'Noto Sans TC',
  'font.jhenghei': 'Microsoft JhengHei',
  'font.pingfang': 'PingFang TC',
  'font.custom': '自訂字型…',

  'values.hint':
    '用 {key} 從文字、QR、條碼或資料矩陣的內容參照數值。佔位符會在畫布上即時解析，儲存的文件會同時保留範本與數值。',
  'values.key': '鍵名',
  'values.value': '數值',
  'values.empty': '尚無數值。',
  'values.add': '新增數值',
  'values.keyAria': '數值鍵名',
  'values.valueAria': '{key} 的數值',
  'values.remove': '移除 {key}',

  'label.title': '標籤',
  'label.printResolution': '列印解析度',
  'label.geometryHint': '尺寸單位為毫米，渲染器會換算為',
  'label.geometryHint2': '203 dpi ≈ 8 點/毫米，300 dpi ≈ 11.8 點/毫米。',
  'label.document': '文件',
  'label.docSummary': '{elements} · {values} · 結構版本 v{version}',

  'printer.title': '印表機',
  'printer.notConnected': '尚未連接',
  'printer.connected': '已連接',
  'printer.disabledHint': '連接 NIIMBOT 印表機後才能列印。',
  'printer.scan': '掃描',
  'printer.scanning': '掃描中…',
  'printer.connect': '連接',
  'printer.connecting': '連接中…',
  'printer.disconnect': '中斷連線',
  'printer.disconnecting': '中斷中…',
  'printer.devices': '裝置',
  'printer.noDevices': '尚未找到裝置，按下「掃描」開始搜尋。',
  'printer.desktopOnly': '僅限桌面版。請在 Tauri 應用程式中執行才能使用印表機功能。',
  'printer.protocol': '通訊協定',
  'printer.maxSend': '單次傳送上限',
  'printer.address': '位址',
  'printer.scanFailed': '掃描失敗：{error}',
  'printer.connectFailed': '連接失敗：{error}',
  'printer.disconnectFailed': '中斷連線失敗：{error}',
  'printer.chipNone': '未連接印表機',
  'printer.checkBackend': '檢查後端',
  'printer.checking': '檢查中…',

  'layers.title': '圖層',
  'layers.hint': '拖曳調整順序 · Alt+↑/↓ 移動選取的圖層',
  'layers.empty': '尚無元素',
  'layers.emptyHint': '從左側面板新增元素後即可在此管理。',
  'layers.hide': '隱藏',
  'layers.show': '顯示',
  'layers.lock': '鎖定',
  'layers.unlock': '解除鎖定',
  'layers.delete': '刪除',
  'layers.hidden': '已隱藏',
  'layers.locked': '已鎖定',
  'layers.short.text': '文字',
  'layers.short.qr': 'QR',
  'layers.short.barcode': '條碼',
  'layers.short.datamatrix': '資料矩陣',
  'layers.short.image': '圖片',
  'layers.renamePlaceholder': '圖層名稱',
  'layers.renameHint': '雙擊圖層名稱即可重新命名',

  'templates.title': '範本',
  'templates.subtitle': '內建與本機 NIIMBOT 範本',
  'templates.loading': '正在讀取範本…',
  'templates.empty': '找不到範本',
  'templates.emptyHint': '將 NIIMBOT 範本 JSON 複製到 app/templates/ 後重新開啟此視窗。',
  'templates.desktopOnly': '本機範本僅限桌面版應用程式。',
  'templates.meta_one': '{width} × {height} mm · {count} 個元素',
  'templates.meta_other': '{width} × {height} mm · {count} 個元素',
  'templates.unreadable': '不是 NIIMBOT 範本',
  'templates.close': '關閉',
  'templates.loadFailed': '無法載入 {name}：{error}',
  'templates.sourcesAria': '範本來源',
  'templates.sourceBuiltin': '內建',
  'templates.sourceLocal': '本機 NIIMBOT',
  'templates.search': '搜尋範本',
  'templates.searchPlaceholder': '搜尋 ID、用途或標籤…',
  'templates.sort': '排序',
  'templates.sortName': '名稱',
  'templates.sortCategory': '分類',
  'templates.sortUsecase': '用途',
  'templates.sortSize': '標籤尺寸',
  'templates.sortElements': '元素數',
  'templates.categoryFilter': '分類篩選',
  'templates.categoryAll': '全部',
  'templates.results_one': '{count} 個範本',
  'templates.results_other': '{count} 個範本',
  'templates.sizeMeta': '{width} × {height} mm',
  'templates.dpi': '{dpi} dpi',
  'templates.elements_one': '{count} 個元素',
  'templates.elements_other': '{count} 個元素',
  'templates.noResults': '沒有符合篩選條件的範本',
  'templates.noResultsHint': '清除搜尋或選擇其他分類。',

  'canvas.empty': '從左側面板新增元素開始編輯',
  'canvas.zoomOut': '縮小',
  'canvas.zoomIn': '放大',
  'canvas.zoom': '縮放',
  'canvas.fit': '符合畫面',
  'canvas.actualSize': '1:1',
  'canvas.actualSizeHint': '實際大小：每英吋 96 像素（1 mm = 96/25.4 px）',
  'canvas.oneToOne': '1:1',
  'canvas.calibrate': '校正…',
  'canvas.calibrateHint': '用實物對齊螢幕上的尺規',
  'canvas.calibrationTitle': '螢幕校正',
  'canvas.calibrationHint': '調整比例，直到下方線條在螢幕上量起來等於信用卡寬度（85.6 mm）。',
  'canvas.calibrationReference': '{mm} mm 參考線（信用卡寬度）',
  'canvas.calibrationFactor': '比例',
  'canvas.calibrationReset': '重設',
  'canvas.calibrationClose': '完成',

  'data.title': '合併列印',
  'data.hint':
    '匯入 CSV、TSV 或 XLSX 表格，將欄位對應到數值鍵名，在畫布上預覽某一列，再匯出或列印每一列。',
  'data.source_one': '{name} · {count} 列',
  'data.source_other': '{name} · {count} 列',
  'data.import': '匯入表格…',
  'data.close': '關閉並還原',
  'data.noData': '尚未匯入表格。',
  'data.rowsCapped': '僅使用前 {max} 列。',
  'data.mapping': '欄位對應',
  'data.noValues': '文件尚無數值鍵名，請先在「數值」分頁新增。',
  'data.ignore': '不對應',
  'data.mapAria': '{key} 對應的欄位',
  'data.preview': '預覽',
  'data.first': '第一列',
  'data.prev': '上一列',
  'data.next': '下一列',
  'data.last': '最後一列',
  'data.row': '第 {index} 列，共 {count} 列',
  'data.noRows': '沒有資料列',
  'data.exportAll': '匯出全部 PNG',
  'data.exporting': '匯出中…',
  'data.printAll': '全部列印',
  'data.printing': '列印中…',
  'data.copies': '份數',
  'data.desktopPrintOnly': '批次列印僅限桌面版應用程式。',
  'data.xlsxDesktopOnly': 'XLSX 匯入僅限桌面版應用程式；瀏覽器請使用 CSV 或 TSV。',
  'data.emptyTable': '{name} 中找不到欄位。',
  'data.parseFailed': '無法讀取表格：{error}',
  'data.exported': '已匯出 {count} 張 PNG',
  'data.printed': '已列印 {count} 張標籤',
  'data.printFailed': '列印失敗：{error}',

  'element.text': '文字',
  'element.qr': 'QR 碼',
  'element.barcode': '條碼',
  'element.datamatrix': '資料矩陣',
  'element.image': '圖片',
  'element.chooseImage': '選擇圖片…',
  'element.noData': '沒有資料',
  'element.rendering': '繪製中…',
};

export const DICTIONARIES: Record<Lang, Dict> = { en, 'zh-TW': zhTW };

export const LANG_STORAGE_KEY = 'niimbot.lang';

export function detectLang(): Lang {
  if (typeof localStorage !== 'undefined') {
    const stored = localStorage.getItem(LANG_STORAGE_KEY);
    if (stored === 'en' || stored === 'zh-TW') return stored;
  }
  if (typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('zh')) {
    return 'zh-TW';
  }
  return 'en';
}

export type TVars = Record<string, string | number>;
export type Translate = (key: string, vars?: TVars) => string;

export function translate(lang: Lang, key: string, vars?: TVars): string {
  const dict = DICTIONARIES[lang] ?? en;
  let resolvedKey = key;
  if (vars && typeof vars.count === 'number') {
    const pluralKey = `${key}_${vars.count === 1 ? 'one' : 'other'}`;
    if (pluralKey in dict || pluralKey in en) resolvedKey = pluralKey;
  }
  const template = dict[resolvedKey] ?? en[resolvedKey] ?? key;
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in vars ? String(vars[name]) : match,
  );
}

interface I18nValue {
  lang: Lang;
  setLang: (lang: Lang) => void;
  t: Translate;
}

const I18nContext = createContext<I18nValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(detectLang);

  useEffect(() => {
    document.documentElement.lang = lang === 'zh-TW' ? 'zh-Hant-TW' : 'en';
  }, [lang]);

  const setLang = useCallback((next: Lang) => {
    setLangState(next);
    try {
      localStorage.setItem(LANG_STORAGE_KEY, next);
    } catch {
      // Storage can be unavailable (private mode); the in-memory language still works.
    }
  }, []);

  const t = useCallback<Translate>((key, vars) => translate(lang, key, vars), [lang]);

  const value = useMemo(() => ({ lang, setLang, t }), [lang, setLang, t]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error('useI18n must be used inside I18nProvider');
  return ctx;
}

/** Translate function bound to the current language. */
export function useT(): Translate {
  return useI18n().t;
}

/** Dictionary key for an element type label (`element.text`, …). */
export function elementTypeKey(type: ElementType): string {
  return `element.${type}`;
}
