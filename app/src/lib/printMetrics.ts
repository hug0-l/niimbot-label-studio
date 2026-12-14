import type { DeviceSpec } from '../deviceCatalog';
import { MM_PER_INCH } from '../document';
import { effectiveMaxWidthMm } from '../printerProfile';

/**
 * Raster metrics of a label at the printer's resolution: the dots across and
 * down, the dot rows sent for one label, and the usable print-head width.
 */
export interface PrintMetrics {
  /** Label width in printer dots. */
  widthDots: number;
  /** Label height in printer dots. */
  heightDots: number;
  /** Dot rows the printer receives for one label (one row per vertical dot). */
  rows: number;
  /** Usable print-head width in dots (the model's widest settable label). */
  headDots: number;
  /** Whether the label is no wider than the print head. */
  fitsHead: boolean;
}

export interface PrintSize {
  width_mm: number;
  height_mm: number;
}

/** Compute the print raster size of a label for a printer model. */
export function printMetrics(size: PrintSize, spec: DeviceSpec): PrintMetrics {
  const dotsPerMm = spec.dpi / MM_PER_INCH;
  const widthDots = Math.max(1, Math.round(size.width_mm * dotsPerMm));
  const heightDots = Math.max(1, Math.round(size.height_mm * dotsPerMm));
  const headDots = Math.max(1, Math.round(effectiveMaxWidthMm(spec) * dotsPerMm));
  return {
    widthDots,
    heightDots,
    rows: heightDots,
    headDots,
    fitsHead: widthDots <= headDots,
  };
}
