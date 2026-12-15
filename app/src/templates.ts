/**
 * Convert NIIMBOT app template JSON (the files bundled under
 * `flutter_assets/assets/`) into the editor's label document model.
 *
 * The app format is loosely typed: element geometry is in millimetres under
 * `x` / `y` / `width` / `height`, text uses `fontSize`, codes use `value` and
 * `codeType`, and `zIndex` orders the stack. We map the subset the editor and
 * renderer understand and let `parseDocument` validate/clamp the result.
 */
import type { LabelDocument, QrEc, TextAlign } from './types';
import { parseDocument } from './document';
import { normalizeRotation, rotateDocument, rotatedSize } from './rotation';

export interface NiimbotTemplateMeta {
  width_mm: number;
  height_mm: number;
  elementCount: number;
}

type RawObject = Record<string, unknown>;

function asObject(value: unknown): RawObject | null {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as RawObject)
    : null;
}

function asNumber(value: unknown): number | null {
  const n = typeof value === 'number' ? value : typeof value === 'string' ? Number(value) : NaN;
  return Number.isFinite(n) ? n : null;
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : value === null || value === undefined ? '' : String(value);
}

/** App `codeType` → editor symbology (analysis/report 5.5 mapping). */
const CODE_TYPE_SYMBOLOGY: Record<number, string> = {
  16: 'code128',
  17: 'code128',
  18: 'code128',
  19: 'code128',
  20: 'code128',
  21: 'upca',
  22: 'upca',
  23: 'ean13',
  24: 'ean13',
  25: 'code128',
  26: 'code39',
  27: 'codabar',
  28: 'itf14',
};

function barcodeSymbology(codeType: number | null, data: string): string {
  const type = codeType ?? 20;
  const digits = data.replace(/\D/g, '');
  if (type === 23 || type === 24) return digits.length === 8 ? 'ean8' : 'ean13';
  return CODE_TYPE_SYMBOLOGY[type] ?? 'code128';
}

const TEXT_ALIGN: Record<number, TextAlign> = { 0: 'left', 1: 'center', 2: 'right' };
const QR_EC: Record<number, QrEc> = { 0: 'L', 1: 'M', 2: 'Q', 3: 'H' };

function convertElement(raw: RawObject): RawObject | null {
  const type = asString(raw.type).toLowerCase();
  const x = asNumber(raw.x);
  const y = asNumber(raw.y);
  const w = asNumber(raw.width);
  const h = asNumber(raw.height);
  if (x === null || y === null || w === null || h === null || w <= 0 || h <= 0) return null;
  const base = { x_mm: x, y_mm: y, w_mm: w, h_mm: h };
  const value = asString(raw.value);

  switch (type) {
    case 'text':
      return {
        ...base,
        type: 'text',
        text: value,
        font_size_mm: asNumber(raw.fontSize) ?? 2.5,
        align: TEXT_ALIGN[Math.round(asNumber(raw.textAlignHorizonral) ?? 0)] ?? 'left',
      };
    case 'qrcode':
    case 'qr':
      return {
        ...base,
        type: 'qr',
        data: value,
        ec: QR_EC[Math.round(asNumber(raw.correctLevel) ?? 0)] ?? 'M',
      };
    case 'barcode':
      return {
        ...base,
        type: 'barcode',
        sym: barcodeSymbology(asNumber(raw.codeType), value),
        data: value,
      };
    case 'datamatrix':
    case 'data_matrix':
    case 'datamatrixcode':
      return { ...base, type: 'datamatrix', data: value };
    case 'image': {
      // Prefer the embedded data URL, then the remote preview, then a local path.
      const path =
        [raw.imageData, raw.imageUrl, raw.localUrl].map(asString).find((p) => p.length > 0) ?? '';
      return { ...base, type: 'image', path };
    }
    default:
      return null;
  }
}

function rawElements(o: RawObject): RawObject[] {
  if (!Array.isArray(o.elements)) return [];
  return o.elements.map(asObject).filter((el): el is RawObject => el !== null);
}

function templateSize(o: RawObject): { width: number; height: number } | null {
  const width = asNumber(o.width);
  const height = asNumber(o.height);
  if (width === null || height === null || width <= 0 || height <= 0) return null;
  return { width, height };
}

/** Dimensions and convertible element count, or null when this is not a template. */
export function niimbotTemplateMeta(raw: unknown): NiimbotTemplateMeta | null {
  const o = asObject(raw);
  if (!o) return null;
  const size = templateSize(o);
  if (!size) return null;
  const elementCount = rawElements(o).filter((el) => convertElement(el) !== null).length;
  // Report the size the converted document will have: canvasRotate turns the
  // whole canvas, so a quarter turn swaps width and height.
  const rotated = rotatedSize(size.width, size.height, normalizeRotation(o.canvasRotate));
  return { width_mm: rotated.width, height_mm: rotated.height, elementCount };
}

/** Convert a NIIMBOT template into an editor document. Throws on unusable input. */
export function parseNiimbotTemplate(raw: unknown): LabelDocument {
  const o = asObject(raw);
  if (!o) throw new Error('Template must be a JSON object.');
  const size = templateSize(o);
  if (!size) throw new Error('Template has no label dimensions.');

  const dpi = asNumber(o.paccuracyName) ?? asNumber(o.paccuracy) ?? 203;
  const elements = rawElements(o)
    .map((el, index) => ({ el, index, z: asNumber(el.zIndex) }))
    // Stable bottom-to-top order: zIndex when present, original order otherwise.
    .sort((a, b) => (a.z ?? a.index) - (b.z ?? b.index))
    .map(({ el }) => convertElement(el))
    .filter((el): el is RawObject => el !== null);

  const doc = parseDocument({
    version: 1,
    width_mm: size.width,
    height_mm: size.height,
    dpi: dpi >= 72 ? dpi : 203,
    values: {},
    elements,
  });
  // The app stores element geometry in the unrotated canvas; canvasRotate is
  // the editor view turn. Bake it in so the document matches what the user saw.
  const canvasRotate = normalizeRotation(o.canvasRotate);
  // `rotate` is the template's print orientation (the raster turn that fits the
  // print head); fall back to the view turn when the template has none.
  const printRotation = normalizeRotation(o.rotate ?? canvasRotate);
  const rotated = rotateDocument(doc, canvasRotate);
  return printRotation ? { ...rotated, print_rotation: printRotation } : rotated;
}
