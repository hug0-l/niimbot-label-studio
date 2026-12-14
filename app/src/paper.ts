import type { DeviceSpec } from './deviceCatalog';
import { effectiveMaxWidthMm } from './printerProfile';

/**
 * Paper (label stock) helpers: the paper form setting, the protocol
 * label-type codes and the roll-size presets offered in the Label tab.
 */

/** Paper forms the editor distinguishes; matches the printer label types. */
export type PaperForm = 'gap' | 'black' | 'continuous' | 'transparent';

/** Display order of the paper forms. */
export const PAPER_FORMS: PaperForm[] = ['gap', 'black', 'continuous', 'transparent'];

export const DEFAULT_PAPER_FORM: PaperForm = 'gap';

/** SetLabelType (`0x23`) code for each paper form (NIIMBOT paper types). */
export const PAPER_FORM_CODES: Record<PaperForm, number> = {
  gap: 1,
  black: 2,
  continuous: 3,
  transparent: 5,
};

/** Whether a value is one of the known paper forms. */
export function isPaperForm(value: unknown): value is PaperForm {
  return typeof value === 'string' && (PAPER_FORMS as string[]).includes(value);
}

/** Keep a known paper form, otherwise fall back to gap. */
export function sanitizePaperForm(value: unknown): PaperForm {
  return isPaperForm(value) ? value : DEFAULT_PAPER_FORM;
}

/**
 * How the editor preview draws a paper form.
 * `background` fills the label area; `blackMark` adds the mark strip under it.
 * The exported PNG never includes these decorations.
 */
export interface PaperPreview {
  background: 'white' | 'checkerboard';
  blackMark: boolean;
}

/** Preview decoration for a paper form (gap and continuous look the same). */
export function paperPreview(form: PaperForm): PaperPreview {
  switch (form) {
    case 'transparent':
      return { background: 'checkerboard', blackMark: false };
    case 'black':
      return { background: 'white', blackMark: true };
    case 'gap':
    case 'continuous':
      return { background: 'white', blackMark: false };
  }
}

/** Common roll heights in mm, offered as presets for every model. */
export const PAPER_PRESET_HEIGHTS_MM = [22, 30, 40, 50, 75] as const;

export interface PaperPreset {
  width_mm: number;
  height_mm: number;
}

/**
 * Presets for a model: the widest settable roll (widthSet end) at each common
 * roll height.
 */
export function paperPresets(spec: DeviceSpec): PaperPreset[] {
  const width_mm = effectiveMaxWidthMm(spec);
  return PAPER_PRESET_HEIGHTS_MM.map((height_mm) => ({ width_mm, height_mm }));
}

/** Whether a document size equals a preset (0.01 mm tolerance for rounding). */
export function matchesPreset(
  size: { width_mm: number; height_mm: number },
  preset: PaperPreset,
): boolean {
  return (
    Math.abs(size.width_mm - preset.width_mm) < 0.01 &&
    Math.abs(size.height_mm - preset.height_mm) < 0.01
  );
}

/** Whether the model can print a preset's length. */
export function presetFitsModel(spec: DeviceSpec, preset: PaperPreset): boolean {
  return preset.height_mm <= spec.maxPrintHeightMm;
}
