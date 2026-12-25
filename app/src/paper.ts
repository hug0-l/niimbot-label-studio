import type { DeviceSpec } from './deviceCatalog';
import { axisProfile, effectiveMaxWidthMm } from './printerProfile';

/**
 * Paper (label stock) helpers: the paper form setting, the protocol
 * label-type codes and the roll-size presets offered in the Label tab.
 */

/** Paper forms the editor distinguishes; matches the printer label types. */
export type PaperForm = 'gap' | 'black' | 'continuous' | 'transparent';

/** Display order of the paper forms. */
export const PAPER_FORMS: PaperForm[] = ['gap', 'black', 'continuous', 'transparent'];

/** Map a code or label-form name (e.g. official `paperType` "5") to a paper form. */
export function paperFormFromLabelType(labelType: string): PaperForm | null {
  const text = labelType.trim().toLowerCase();
  if (!text) return null;
  if (isPaperForm(text)) return text;
  const numeric = Number(text);
  if (!Number.isFinite(numeric)) return null;
  for (const [form, code] of Object.entries(PAPER_FORM_CODES) as Array<[PaperForm, number]>) {
    if (code === numeric) return form;
  }
  return null;
}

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
  /** Label length along x (physical editor orientation). */
  width_mm: number;
  /** Printable width across the head (physical editor orientation). */
  height_mm: number;
}

/**
 * Presets for a model in its physical label orientation (see `axisProfile`).
 * Narrow-roll models use a landscape canvas (length on x, printable width on
 * y); wide-head models put the printable width across the head on x and the
 * length on y. Each preset is the widest settable roll (widthSet end) at each
 * common label length.
 */
export function paperPresets(spec: DeviceSpec): PaperPreset[] {
  const acrossMm = effectiveMaxWidthMm(spec);
  const wideHead = axisProfile(spec).wideHead;
  return PAPER_PRESET_HEIGHTS_MM.map((lengthMm) =>
    wideHead
      ? { width_mm: acrossMm, height_mm: lengthMm }
      : { width_mm: lengthMm, height_mm: acrossMm },
  );
}

export function matchesPreset(
  size: { width_mm: number; height_mm: number },
  preset: PaperPreset,
): boolean {
  return (
    Math.abs(size.width_mm - preset.width_mm) < 0.01 &&
    Math.abs(size.height_mm - preset.height_mm) < 0.01
  );
}

/** Whether the model can print a preset's length (x on narrow-roll, y on wide-head). */
export function presetFitsModel(spec: DeviceSpec, preset: PaperPreset): boolean {
  const length = axisProfile(spec).wideHead ? preset.height_mm : preset.width_mm;
  return length <= spec.maxPrintHeightMm;
}
