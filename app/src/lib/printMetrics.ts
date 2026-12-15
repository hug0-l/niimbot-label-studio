import type { DeviceSpec } from '../deviceCatalog';
import { MM_PER_INCH, quarterTurn } from '../document';
import { effectiveMaxWidthMm } from '../printerProfile';

/**
 * Raster metrics of a label at the printer's resolution: the dots across and
 * down the print head, the dot rows sent for one label, and the usable
 * print-head width. A quarter-turn `print_rotation` swaps the label axes
 * before they are measured.
 */
export interface PrintMetrics {
  /** Raster width in printer dots (across the print head). */
  widthDots: number;
  /** Raster height in printer dots (along the label). */
  heightDots: number;
  /** Dot rows the printer receives for one label (one row per vertical dot). */
  rows: number;
  /** Usable print-head width in dots (the model's widest settable label). */
  headDots: number;
  /** Whether the label raster fits the print head. */
  fitsHead: boolean;
}

export interface PrintSize {
  width_mm: number;
  height_mm: number;
  /** Clockwise rotation applied before printing (0/90/180/270). */
  print_rotation?: number;
}

/** Compute the print raster size of a label for a printer model. */
export function printMetrics(size: PrintSize, spec: DeviceSpec): PrintMetrics {
  const dotsPerMm = spec.dpi / MM_PER_INCH;
  const turned = quarterTurn(size.print_rotation) % 180 !== 0;
  const acrossMm = turned ? size.height_mm : size.width_mm;
  const alongMm = turned ? size.width_mm : size.height_mm;
  const widthDots = Math.max(1, Math.round(acrossMm * dotsPerMm));
  const heightDots = Math.max(1, Math.round(alongMm * dotsPerMm));
  const headDots = Math.max(1, Math.round(effectiveMaxWidthMm(spec) * dotsPerMm));
  return {
    widthDots,
    heightDots,
    rows: heightDots,
    headDots,
    fitsHead: widthDots <= headDots,
  };
}
