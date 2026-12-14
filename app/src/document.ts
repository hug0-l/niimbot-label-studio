import type {
  BarcodeElement,
  DataMatrixElement,
  ElementType,
  ImageElement,
  LabelDocument,
  LabelDocumentJson,
  LabelElement,
  QrEc,
  QrElement,
  TextAlign,
  TextElement,
} from './types';

export const MM_PER_INCH = 25.4;

export const BARCODE_SYMBOLOGIES: Array<{ id: string; label: string }> = [
  { id: 'code128', label: 'Code 128' },
  { id: 'code39', label: 'Code 39' },
  { id: 'ean13', label: 'EAN-13' },
  { id: 'ean8', label: 'EAN-8' },
  { id: 'upca', label: 'UPC-A' },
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

/** Resolve `{key}` placeholders against the document values. Unknown keys stay visible. */
export function resolveTemplate(template: string, values: Record<string, string>): string {
  return template.replace(/\{([A-Za-z0-9_.-]+)\}/g, (match, key: string) =>
    Object.prototype.hasOwnProperty.call(values, key) ? values[key] : match,
  );
}

export function createStarterDocument(): LabelDocument {
  return {
    version: 1,
    width_mm: 30,
    height_mm: 20,
    dpi: 300,
    values: { title: 'NIIMBOT', value: 'NIIM-001' },
    elements: [
      {
        id: newId(),
        type: 'text',
        x_mm: 1,
        y_mm: 1,
        w_mm: 28,
        h_mm: 4,
        text: '{title}',
        font_size_mm: 3,
        align: 'center',
      },
      {
        id: newId(),
        type: 'barcode',
        x_mm: 2,
        y_mm: 6,
        w_mm: 26,
        h_mm: 8,
        sym: 'code128',
        data: '{value}',
      },
      {
        id: newId(),
        type: 'qr',
        x_mm: 12.5,
        y_mm: 14.5,
        w_mm: 5,
        h_mm: 5,
        data: '{value}',
        ec: 'M',
      },
    ],
  };
}

export function createBlankDocument(): LabelDocument {
  return {
    version: 1,
    width_mm: 30,
    height_mm: 20,
    dpi: 300,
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
  }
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
  const common = { id: newId(), x_mm: x, y_mm: y, w_mm: w, h_mm: h };
  switch (type) {
    case 'text': {
      const fontFamily = typeof o.font_family === 'string' ? o.font_family.trim() : '';
      const fontPath = typeof o.font_path === 'string' ? o.font_path.trim() : '';
      return {
        ...common,
        type,
        text: String(o.text ?? ''),
        font_size_mm: Math.max(0.5, num(o.font_size_mm, 2.5)),
        align: TEXT_ALIGNS.includes(o.align as TextAlign) ? (o.align as TextAlign) : 'left',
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
  }
}

const TYPE_SET: Record<string, true> = {
  text: true,
  qr: true,
  barcode: true,
  datamatrix: true,
  image: true,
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
  return {
    version: 1,
    width_mm: clamp(num(o.width_mm, 30), 1, 500),
    height_mm: clamp(num(o.height_mm, 20), 1, 500),
    dpi: clamp(Math.round(num(o.dpi, 300)), 72, 1200),
    values,
    elements,
  };
}

/** Serialize to the exact renderer schema (element ids are editor-only and dropped). */
export function serializeDocument(doc: LabelDocument): LabelDocumentJson {
  return {
    version: 1,
    width_mm: round2(doc.width_mm),
    height_mm: round2(doc.height_mm),
    dpi: Math.round(doc.dpi),
    values: { ...doc.values },
    elements: doc.elements.map((el) => {
      const base = {
        type: el.type,
        x_mm: round2(el.x_mm),
        y_mm: round2(el.y_mm),
        w_mm: round2(el.w_mm),
        h_mm: round2(el.h_mm),
      };
      switch (el.type) {
        case 'text': {
          const t = el as TextElement;
          return {
            ...base,
            text: t.text,
            font_size_mm: round2(t.font_size_mm),
            align: t.align,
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
      }
    }),
  };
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
  }
}
