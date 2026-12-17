// Helpers for applying a paper roll's RFID-derived size and the matching
// printer settings automatically.

import type { DeviceSpec } from '../deviceCatalog';
import { round2 } from '../document';
import { PAPER_FORM_CODES } from '../paper';
import type { PaperForm } from '../paper';
import { printableWidthMm } from '../printerProfile';
import type { PrinterSettings } from './tauri';

export interface RollCanvasSize {
  /** Label length along the canvas x axis (mm). */
  width_mm: number;
  /** Printable width across the print head (canvas y axis, mm). */
  height_mm: number;
  /** Outer paper/roll width before head clipping (mm). */
  paper_width_mm: number;
}

/**
 * Turn a catalog / official size into the editor's physical canvas size.
 *
 * Catalog dimensions may be given in either order and describe the outer
 * paper (e.g. a 14 × 40 mm roll reports 40 × 14). The editor wants the long
 * side as width and the printable strip across the head as height: the outer
 * width is clipped to the model's printable width (14 mm paper on a 12 mm
 * head becomes 12 mm).
 */
export function rollCanvasSize(
  widthMm: number,
  heightMm: number,
  spec: DeviceSpec,
): RollCanvasSize {
  const a = Math.abs(Number.isFinite(widthMm) ? widthMm : 0);
  const b = Math.abs(Number.isFinite(heightMm) ? heightMm : 0);
  const length = Math.max(a, b);
  const across = Math.min(a, b);
  const printable = across > 0 ? Math.min(across, printableWidthMm(spec)) : printableWidthMm(spec);
  return {
    width_mm: round2(Math.max(1, length)),
    height_mm: round2(Math.max(1, printable)),
    paper_width_mm: round2(across),
  };
}

/** Printer settings applied automatically for a roll: model defaults plus its paper form. */
export function defaultPrinterSettings(
  spec: DeviceSpec,
  paperType: PaperForm,
): PrinterSettings {
  // Speed is carried in the PrintStart payload; SetPrintSpeed (0x22) is not
  // answered by every model (the D11 Pro times out), so it is not sent here.
  return {
    density: spec.density.default,
    label_type: PAPER_FORM_CODES[paperType],
    print_mode: 1,
    copies: 1,
  };
}

/**
 * Whether a document already uses the physical roll canvas (landscape with
 * the model's printable width as height). Templates adapt to this canvas when
 * a roll is active, but keep their own size on a default/unsized document.
 */
export function isRollCanvas(
  doc: { width_mm: number; height_mm: number },
  spec: DeviceSpec,
): boolean {
  const printable = printableWidthMm(spec);
  // Landscape and no wider across the head than the model can print. The
  // starter 30 × 20 mm canvas on a 12 mm head is excluded (20 > 12).
  return doc.width_mm >= doc.height_mm && doc.height_mm <= printable + 0.25;
}
