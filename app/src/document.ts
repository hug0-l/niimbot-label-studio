import type {
  BarcodeElement,
  BindElement,
  DataMatrixElement,
  DateElement,
  ElementType,
  GraphElement,
  ImageElement,
  LabelDocument,
  LabelDocumentJson,
  LabelElement,
  MaterialElement,
  PrintRotation,
  QrEc,
  QrElement,
  SerialElement,
  TableElement,
  TextAlign,
  TextElement,
} from './types';
import { resolveValues } from './lib/expression';
import { parseGraphPoints, serialText, tableDimensions } from './lib/elementText';

export const MM_PER_INCH = 25.4;

// Must match the `Symbology` enum in niimbot-render (`document.rs`).
export const BARCODE_SYMBOLOGIES: Array<{ id: string; label: string }> = [
  { id: 'code128', label: 'Code 128' },
  { id: 'gs1128', label: 'GS1-128' },
  { id: 'code39', label: 'Code 39' },
  { id: 'code93', label: 'Code 93' },
  { id: 'ean13', label: 'EAN-13' },
  { id: 'ean8', label: 'EAN-8' },
  { id: 'upca', label: 'UPC-A' },
  { id: 'upce', label: 'UPC-E' },
  { id: 'itf', label: 'ITF' },
  { id: 'itf14', label: 'ITF-14' },
  { id: 'codabar', label: 'Codabar' },
  { id: 'pdf417', label: 'PDF417' },
];

export const QR_EC_LEVELS: QrEc[] = ['L', 'M', 'Q', 'H'];

const TEXT_ALIGNS: TextAlign[] = ['left', 'center', 'right'];
const QR_ECS: QrEc[] = ['L', 'M', 'Q', 'H'];

let idCounter = 0;

function newId(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  idCounter += 1;
  return `el-${Date.now().toString(36)}-${idCounter}`;
}

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

function num(v: unknown, fallback: number): number {
  const n = typeof v === 'number' ? v : typeof v === 'string' ? Number(v) : NaN;
  return Number.isFinite(n) ? n : fallback;
}

export function round2(n: number): number {
  return Math.round(n * 100) / 100;
}

/**
 * Snap any angle to a quarter turn (0/90/180/270, clockwise); malformed
 * values become 0. Mirrors `normalizeRotation` in rotation.ts, kept local so
 * the document module has no runtime dependency on the rotation helpers.
 */
export function quarterTurn(value: unknown): PrintRotation {
  const n = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(n)) return 0;
  const quarter = ((Math.round(n / 90) % 4) + 4) % 4;
  return (quarter * 90) as PrintRotation;
}

/**
 * Resolve `{key}` placeholders against the document values.
 *
 * Values may themselves be expressions (`{price} * 1.05`, `upper({name})`),
 * so they are resolved first (see `resolveValues`); a value that fails to
 * evaluate falls back to its literal text. Unknown keys stay visible.
 */
export function resolveTemplate(template: string, values: Record<string, string>): string {
  const { resolved } = resolveValues(values);
  return template.replace(/\{([A-Za-z0-9_.-]+)\}/g, (match, key: string) =>
    Object.prototype.hasOwnProperty.call(resolved, key) ? resolved[key] : match,
  );
}

/**
 * One value after expression resolution, or undefined for a missing key.
 * Used by elements that read a value directly (bind, date).
 */
export function resolvedValue(
  values: Record<string, string>,
  key: string,
): string | undefined {
  if (!Object.prototype.hasOwnProperty.call(values, key)) return undefined;
  return resolveValues(values).resolved[key];
}

export function createStarterDocument(): LabelDocument {
  // A D11 Pro / 40 x 12 mm label, already in the physical roll orientation
  // (length on x, 12 mm printable width on y) with a 90-degree print turn so
  // the short side faces the print head. Everything fits inside the paper.
  return {
    version: 1,
    width_mm: 40,
    height_mm: 12,
    dpi: 300,
    print_rotation: 90,
    values: { title: 'NIIMBOT', value: 'NIIM-001' },
    elements: [
      {
        id: newId(),
        type: 'text',
        x_mm: 1.2,
        y_mm: 0.9,
        w_mm: 24,
        h_mm: 4,
        text: '{title}',
        font_size_mm: 2.8,
        align: 'left',
      },
      {
        id: newId(),
        type: 'barcode',
        x_mm: 1.2,
        y_mm: 5.6,
        w_mm: 24,
        h_mm: 4.8,
        sym: 'code128',
        data: '{value}',
      },
      {
        id: newId(),
        type: 'qr',
        x_mm: 29,
        y_mm: 1.5,
        w_mm: 9,
        h_mm: 9,
        data: '{value}',
        ec: 'M',
      },
    ],
  };
}

export function createBlankDocument(): LabelDocument {
  return {
    version: 1,
    width_mm: 40,
    height_mm: 12,
    dpi: 300,
    print_rotation: 90,
    values: { value: '' },
    elements: [],
  };
}

/** Sensible size / position for a newly added element. */
export function createElement(type: ElementType, doc: LabelDocument): LabelElement {
  const n = doc.elements.length;
  const offset = round2((n % 5) * 1);
  const base = { id: newId(), x_mm: offset, y_mm: offset };
  const w = Math.max(4, doc.width_mm - offset * 2);
  switch (type) {
    case 'text':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 20),
        h_mm: 4,
        text: 'Text',
        font_size_mm: 2.5,
        align: 'left',
      };
    case 'qr':
      return { ...base, type, w_mm: 8, h_mm: 8, data: '{value}', ec: 'M' };
    case 'barcode':
      return { ...base, type, w_mm: Math.min(w, 24), h_mm: 8, sym: 'code128', data: '{value}' };
    case 'datamatrix':
      return { ...base, type, w_mm: 7, h_mm: 7, data: '{value}' };
    case 'image':
      return { ...base, type, w_mm: 8, h_mm: 8, path: '' };
    case 'date':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 22),
        h_mm: 4,
        format: 'yyyy-MM-dd',
        font_size_mm: 2.5,
        align: 'left',
      };
    case 'serial':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 18),
        h_mm: 4,
        start: 1,
        step: 1,
        pad: 3,
        prefix: 'SN-',
        suffix: '',
        font_size_mm: 2.5,
        align: 'left',
      };
    case 'table':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 24),
        h_mm: 10,
        cells: [
          ['Header', 'Value'],
          ['', ''],
        ],
        border: true,
        font_size_mm: 2,
      };
    case 'graph':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 20),
        h_mm: 10,
        kind: 'bar',
        points: '2, 5, 3, 6',
      };
    case 'material':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 16),
        h_mm: 6,
        material: 'PET',
        fill: false,
        radius_mm: 1,
        font_size_mm: 2.5,
      };
    case 'bind':
      return {
        ...base,
        type,
        w_mm: Math.min(w, 20),
        h_mm: 4,
        key: 'value',
        font_size_mm: 2.5,
        align: 'left',
      };
  }
}

function stringCells(raw: unknown): string[][] {
  if (!Array.isArray(raw)) return [];
  return raw
    .slice(0, 100)
    .filter((row): row is unknown[] => Array.isArray(row))
    .map((row) => row.slice(0, 50).map((cell) => String(cell ?? '')));
}

function parseElement(raw: unknown): LabelElement | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const typeRaw = String(o.type ?? '');
  const type: ElementType | null =
    typeRaw === 'qrcode' ? 'qr' : (typeRaw as ElementType) in TYPE_SET ? (typeRaw as ElementType) : null;
  if (!type) return null;
  const x = Math.max(0, num(o.x_mm, 0));
  const y = Math.max(0, num(o.y_mm, 0));
  const w = Math.max(1, num(o.w_mm, 10));
  const h = Math.max(1, num(o.h_mm, 5));
  const rotation = quarterTurn(o.rotation);
  const common = {
    id: newId(),
    x_mm: x,
    y_mm: y,
    w_mm: w,
    h_mm: h,
    ...(rotation ? { rotation } : {}),
  };
  const fontSize = Math.max(0.5, num(o.font_size_mm, 2.5));
  const align: TextAlign = TEXT_ALIGNS.includes(o.align as TextAlign)
    ? (o.align as TextAlign)
    : 'left';
  switch (type) {
    case 'text': {
      const fontFamily = typeof o.font_family === 'string' ? o.font_family.trim() : '';
      const fontPath = typeof o.font_path === 'string' ? o.font_path.trim() : '';
      return {
        ...common,
        type,
        text: String(o.text ?? ''),
        font_size_mm: fontSize,
        align,
        ...(o.auto_font_size === true ? { auto_font_size: true } : {}),
        ...(fontFamily ? { font_family: fontFamily } : {}),
        ...(fontPath ? { font_path: fontPath } : {}),
      };
    }
    case 'qr':
      return {
        ...common,
        type,
        data: String(o.data ?? ''),
        ec: QR_ECS.includes(o.ec as QrEc) ? (o.ec as QrEc) : 'M',
      };
    case 'barcode':
      return {
        ...common,
        type,
        sym: String(o.sym ?? 'code128'),
        data: String(o.data ?? ''),
      };
    case 'datamatrix':
      return { ...common, type, data: String(o.data ?? '') };
    case 'image':
      return { ...common, type, path: String(o.path ?? '') };
    case 'date': {
      const format = typeof o.format === 'string' && o.format.trim() ? o.format : 'yyyy-MM-dd';
      const valueKey = typeof o.value_key === 'string' ? o.value_key.trim() : '';
      return {
        ...common,
        type,
        format,
        font_size_mm: fontSize,
        align,
        ...(valueKey ? { value_key: valueKey } : {}),
      };
    }
    case 'serial':
      return {
        ...common,
        type,
        start: num(o.start, 1),
        step: num(o.step, 1),
        pad: clamp(Math.round(num(o.pad, 3)), 0, 20),
        prefix: String(o.prefix ?? ''),
        suffix: String(o.suffix ?? ''),
        font_size_mm: fontSize,
        align,
      };
    case 'table':
      return {
        ...common,
        type,
        cells: stringCells(o.cells),
        border: o.border !== false,
        font_size_mm: fontSize,
      };
    case 'graph':
      return {
        ...common,
        type,
        kind: o.kind === 'line' ? 'line' : 'bar',
        points: String(o.points ?? ''),
      };
    case 'material':
      return {
        ...common,
        type,
        material: String(o.material ?? ''),
        fill: o.fill === true,
        radius_mm: Math.max(0, num(o.radius_mm, 1)),
        font_size_mm: fontSize,
      };
    case 'bind':
      return {
        ...common,
        type,
        key: String(o.key ?? ''),
        font_size_mm: fontSize,
        align,
      };
  }
}

const TYPE_SET: Record<string, true> = {
  text: true,
  qr: true,
  barcode: true,
  datamatrix: true,
  image: true,
  date: true,
  serial: true,
  table: true,
  graph: true,
  material: true,
  bind: true,
};

/** Parse and validate a document coming from a JSON file. Throws on unusable input. */
export function parseDocument(raw: unknown): LabelDocument {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('Label document must be a JSON object.');
  }
  const o = raw as Record<string, unknown>;
  if (o.version !== undefined && Number(o.version) !== 1) {
    throw new Error(`Unsupported document version: ${String(o.version)} (expected 1).`);
  }
  const values: Record<string, string> = {};
  if (o.values && typeof o.values === 'object' && !Array.isArray(o.values)) {
    for (const [k, v] of Object.entries(o.values as Record<string, unknown>)) {
      if (k) values[k] = typeof v === 'string' ? v : String(v ?? '');
    }
  }
  const elements = Array.isArray(o.elements)
    ? o.elements.map(parseElement).filter((e): e is LabelElement => e !== null)
    : [];
  const printRotation = quarterTurn(o.print_rotation);
  return {
    version: 1,
    width_mm: clamp(num(o.width_mm, 30), 1, 500),
    height_mm: clamp(num(o.height_mm, 20), 1, 500),
    dpi: clamp(Math.round(num(o.dpi, 300)), 72, 1200),
    values,
    elements,
    ...(printRotation ? { print_rotation: printRotation } : {}),
  };
}

/** Serialize to the exact renderer schema (element ids are editor-only and dropped). */
export function serializeDocument(doc: LabelDocument): LabelDocumentJson {
  return {
    version: 1,
    width_mm: round2(doc.width_mm),
    height_mm: round2(doc.height_mm),
    dpi: Math.round(doc.dpi),
    ...(doc.print_rotation ? { print_rotation: doc.print_rotation } : {}),
    values: { ...doc.values },
    elements: doc.elements.map((el) => {
      const rotation = quarterTurn(el.rotation);
      const base = {
        type: el.type,
        x_mm: round2(el.x_mm),
        y_mm: round2(el.y_mm),
        w_mm: round2(el.w_mm),
        h_mm: round2(el.h_mm),
        ...(rotation ? { rotation } : {}),
      };
      switch (el.type) {
        case 'text': {
          const t = el as TextElement;
          return {
            ...base,
            text: t.text,
            font_size_mm: round2(t.font_size_mm),
            align: t.align,
            ...(t.auto_font_size ? { auto_font_size: true } : {}),
            ...(t.font_family ? { font_family: t.font_family } : {}),
            ...(t.font_path ? { font_path: t.font_path } : {}),
          };
        }
        case 'qr': {
          const q = el as QrElement;
          return { ...base, data: q.data, ec: q.ec };
        }
        case 'barcode': {
          const b = el as BarcodeElement;
          return { ...base, sym: b.sym, data: b.data };
        }
        case 'datamatrix': {
          const d = el as DataMatrixElement;
          return { ...base, data: d.data };
        }
        case 'image': {
          const i = el as ImageElement;
          return { ...base, path: i.path };
        }
        case 'date': {
          const d = el as DateElement;
          return {
            ...base,
            format: d.format,
            font_size_mm: round2(d.font_size_mm),
            align: d.align,
            ...(d.value_key ? { value_key: d.value_key } : {}),
          };
        }
        case 'serial': {
          const s = el as SerialElement;
          return {
            ...base,
            start: s.start,
            step: s.step,
            pad: s.pad,
            prefix: s.prefix,
            suffix: s.suffix,
            font_size_mm: round2(s.font_size_mm),
            align: s.align,
          };
        }
        case 'table': {
          const tb = el as TableElement;
          return {
            ...base,
            cells: tb.cells.map((row) => [...row]),
            border: tb.border,
            font_size_mm: round2(tb.font_size_mm),
          };
        }
        case 'graph': {
          const g = el as GraphElement;
          return { ...base, kind: g.kind, points: g.points };
        }
        case 'material': {
          const m = el as MaterialElement;
          return {
            ...base,
            material: m.material,
            fill: m.fill,
            radius_mm: round2(m.radius_mm),
            font_size_mm: round2(m.font_size_mm),
          };
        }
        case 'bind': {
          const b = el as BindElement;
          return {
            ...base,
            key: b.key,
            font_size_mm: round2(b.font_size_mm),
            align: b.align,
          };
        }
      }
    }),
  };
}

/**
 * Adapt a document (design or template) to a new canvas size.
 *
 * Boxes scale with the target aspect (x by width ratio, y by height ratio),
 * text and corner radii scale by the smaller ratio so only the changed axis
 * stretches when the paper width stays the same (e.g. 40 × 12 → 30 × 12).
 * QR/Data Matrix boxes stay square and are centred in their scaled cell;
 * every box is clamped inside the new paper so nothing spills off the label.
 * Element rotation and the document's values are preserved.
 */
export function adaptDocumentToSize(
  doc: LabelDocument,
  widthMm: number,
  heightMm: number,
): LabelDocument {
  const width = round2(Math.max(1, widthMm));
  const height = round2(Math.max(1, heightMm));
  if (
    Math.abs(doc.width_mm - width) < 0.005 &&
    Math.abs(doc.height_mm - height) < 0.005
  ) {
    return doc;
  }
  const sx = width / Math.max(0.01, doc.width_mm);
  const sy = height / Math.max(0.01, doc.height_mm);
  const fontScale = Math.min(sx, sy);
  const minSide = 0.5;
  const elements = doc.elements.map((el) => {
    const scaledW = el.w_mm * sx;
    const scaledH = el.h_mm * sy;
    let x = el.x_mm * sx;
    let y = el.y_mm * sy;
    let w = scaledW;
    let h = scaledH;
    if (el.type === 'qr' || el.type === 'datamatrix') {
      const side = Math.max(minSide, Math.min(scaledW, scaledH));
      x += (scaledW - side) / 2;
      y += (scaledH - side) / 2;
      w = side;
      h = side;
    }
    w = Math.min(width, Math.max(minSide, w));
    h = Math.min(height, Math.max(minSide, h));
    x = Math.min(Math.max(0, x), Math.max(0, width - w));
    y = Math.min(Math.max(0, y), Math.max(0, height - h));
    const next = {
      ...el,
      x_mm: round2(x),
      y_mm: round2(y),
      w_mm: round2(w),
      h_mm: round2(h),
    } as LabelElement;
    const sized = next as unknown as { font_size_mm?: number; radius_mm?: number };
    if (typeof sized.font_size_mm === 'number') {
      sized.font_size_mm = round2(Math.max(0.5, sized.font_size_mm * fontScale));
    }
    if (typeof sized.radius_mm === 'number') {
      sized.radius_mm = round2(Math.max(0, sized.radius_mm * fontScale));
    }
    return next;
  });
  return { ...doc, width_mm: width, height_mm: height, elements };
}

export function duplicateElement(el: LabelElement): LabelElement {
  return {
    ...el,
    id: newId(),
    x_mm: round2(el.x_mm + 1),
    y_mm: round2(el.y_mm + 1),
  } as LabelElement;
}

/** Human-readable content summary for lists and the properties header. */
export function elementSummary(el: LabelElement): string {
  switch (el.type) {
    case 'text':
      return el.text || 'Empty text';
    case 'qr':
    case 'barcode':
    case 'datamatrix':
      return el.data || 'No data';
    case 'image':
      return el.path ? 'Embedded image' : 'No image';
    case 'date':
      return el.format || 'Today';
    case 'serial':
      return serialText(el);
    case 'table': {
      const { rows, cols } = tableDimensions(el.cells);
      return `${rows} × ${cols} table`;
    }
    case 'graph': {
      const { values, error } = parseGraphPoints(el.points);
      return error ? 'Invalid data' : `${values.length} points`;
    }
    case 'material':
      return el.material || 'Material';
    case 'bind':
      return el.key ? `{${el.key}}` : 'No key';
  }
}
