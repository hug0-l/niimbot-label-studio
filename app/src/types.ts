/** Label document model. All geometry is in millimetres, top-left origin. */

export type ElementType =
  | 'text'
  | 'qr'
  | 'barcode'
  | 'datamatrix'
  | 'image'
  | 'date'
  | 'serial'
  | 'table'
  | 'graph'
  | 'material'
  | 'bind';
export type TextAlign = 'left' | 'center' | 'right';
export type QrEc = 'L' | 'M' | 'Q' | 'H';
export type GraphKind = 'line' | 'bar';
/** Quarter-turn angle in degrees, clockwise. */
export type PrintRotation = 0 | 90 | 180 | 270;

export interface BaseElement {
  /** Editor-only identity; stripped when the document is serialized. */
  id: string;
  type: ElementType;
  x_mm: number;
  y_mm: number;
  w_mm: number;
  h_mm: number;
  /**
   * Clockwise rotation around the box centre in quarter turns
   * (0/90/180/270; absent means 0). Applied to canvas, export and print.
   */
  rotation?: PrintRotation;
}

export interface TextElement extends BaseElement {
  type: 'text';
  text: string;
  font_size_mm: number;
  align: TextAlign;
  /** Shrink the font to fit the element box, wrapping lines (default false). */
  auto_font_size?: boolean;
  /** Optional font family name; absent means the editor default. */
  font_family?: string;
  /** Optional font file path for the printer renderer (not loaded by the webview). */
  font_path?: string;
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

export interface DateElement extends BaseElement {
  type: 'date';
  /** Format with yyyy / yy / MM / dd / HH / mm / ss tokens, e.g. `yyyy-MM-dd`. */
  format: string;
  /** Values key holding the date (ISO 8601); today when absent or missing. */
  value_key?: string;
  font_size_mm: number;
  align: TextAlign;
}

export interface SerialElement extends BaseElement {
  type: 'serial';
  /** First number of the series. */
  start: number;
  /** Increment between labels of a batch. */
  step: number;
  /** Zero-pad the number to this width (0 = no padding). */
  pad: number;
  prefix: string;
  suffix: string;
  font_size_mm: number;
  align: TextAlign;
}

export interface TableElement extends BaseElement {
  type: 'table';
  /** Row-major cell text; rows may be shorter than the widest one. */
  cells: string[][];
  /** Draw cell borders. */
  border: boolean;
  font_size_mm: number;
}

export interface GraphElement extends BaseElement {
  type: 'graph';
  /** Line or filled bars. */
  kind: GraphKind;
  /** Comma-separated numbers, e.g. `3, 5, 8, 2`. */
  points: string;
}

export interface MaterialElement extends BaseElement {
  type: 'material';
  /** Material name, may contain {key} placeholders. */
  material: string;
  /** Fill the swatch instead of drawing only its outline. */
  fill: boolean;
  /** Corner radius in millimetres. */
  radius_mm: number;
  font_size_mm: number;
}

export interface BindElement extends BaseElement {
  type: 'bind';
  /** Values key displayed by this element. */
  key: string;
  font_size_mm: number;
  align: TextAlign;
}

export type LabelElement =
  | TextElement
  | QrElement
  | BarcodeElement
  | DataMatrixElement
  | ImageElement
  | DateElement
  | SerialElement
  | TableElement
  | GraphElement
  | MaterialElement
  | BindElement;

export interface LabelDocument {
  version: 1;
  width_mm: number;
  height_mm: number;
  dpi: number;
  values: Record<string, string>;
  elements: LabelElement[];
  /**
   * Clockwise rotation applied to the rendered label before printing
   * (default 0). The document keeps the physical label orientation, so a
   * landscape label (long side horizontal) is turned 90/270 to fit the
   * print head across its short side.
   */
  print_rotation?: PrintRotation;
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
  date: 'Date',
  serial: 'Serial',
  table: 'Table',
  graph: 'Graph',
  material: 'Material',
  bind: 'Bound value',
};
