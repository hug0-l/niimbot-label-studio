/** Label document model. All geometry is in millimetres, top-left origin. */

export type ElementType = 'text' | 'qr' | 'barcode' | 'datamatrix' | 'image';
export type TextAlign = 'left' | 'center' | 'right';
export type QrEc = 'L' | 'M' | 'Q' | 'H';

export interface BaseElement {
  /** Editor-only identity; stripped when the document is serialized. */
  id: string;
  type: ElementType;
  x_mm: number;
  y_mm: number;
  w_mm: number;
  h_mm: number;
}

export interface TextElement extends BaseElement {
  type: 'text';
  text: string;
  font_size_mm: number;
  align: TextAlign;
}

export interface QrElement extends BaseElement {
  type: 'qr';
  data: string;
  ec: QrEc;
}

export interface BarcodeElement extends BaseElement {
  type: 'barcode';
  sym: string;
  data: string;
}

export interface DataMatrixElement extends BaseElement {
  type: 'datamatrix';
  data: string;
}

export interface ImageElement extends BaseElement {
  type: 'image';
  /** Image source: a data URL (embedded) or any URL the webview can load. */
  path: string;
}

export type LabelElement =
  | TextElement
  | QrElement
  | BarcodeElement
  | DataMatrixElement
  | ImageElement;

export interface LabelDocument {
  version: 1;
  width_mm: number;
  height_mm: number;
  dpi: number;
  values: Record<string, string>;
  elements: LabelElement[];
}

/** Serialized form: exactly the document schema, without editor-only ids. */
export type LabelDocumentJson = Omit<LabelDocument, 'elements'> & {
  elements: Array<Record<string, unknown>>;
};

export const ELEMENT_TYPE_LABEL: Record<ElementType, string> = {
  text: 'Text',
  qr: 'QR code',
  barcode: 'Barcode',
  datamatrix: 'Data Matrix',
  image: 'Image',
};
