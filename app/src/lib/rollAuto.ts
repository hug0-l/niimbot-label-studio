// Helpers for applying a paper roll's RFID-derived size and the matching
// printer settings automatically.

import type { DeviceSpec } from '../deviceCatalog';
import { round2 } from '../document';
import { PAPER_FORM_CODES } from '../paper';
import type { PaperForm } from '../paper';
import { axisProfile, printableWidthMm } from '../printerProfile';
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
 * The axis convention follows the model's print direction (`axisProfile`):
 *
 * * narrow-roll models (printDirection 90/270): catalog dimensions may be
 *   given in either order and describe the outer paper (e.g. a 14 × 40 mm
 *   roll reports 40 × 14). The long side becomes the canvas width (length)
 *   and the short side the printable strip across the head (height), clipped
 *   to the model's printable width (14 mm paper on a 12 mm head becomes 12 mm).
 * * wide-head models (printDirection 0/180, e.g. B21, B3S, B1): the pair is
 *   (width across the head, height = label length). The canvas keeps x across
 *   the head (clipped to the printable width) and y as the length.
 */
export function rollCanvasSize(
  widthMm: number,
  heightMm: number,
  spec: DeviceSpec,
): RollCanvasSize {
  const a = Math.abs(Number.isFinite(widthMm) ? widthMm : 0);
  const b = Math.abs(Number.isFinite(heightMm) ? heightMm : 0);
  const printableLimit = printableWidthMm(spec);
  if (axisProfile(spec).wideHead) {
    const across = a;
    const widthOut = across > 0 ? Math.min(across, printableLimit) : printableLimit;
    const length = b > 0 ? b : 1;
    return {
      width_mm: round2(Math.max(1, widthOut)),
      height_mm: round2(Math.max(1, length)),
      paper_width_mm: round2(across),
    };
  }
  const length = Math.max(a, b);
  const across = Math.min(a, b);
  const printable = across > 0 ? Math.min(across, printableLimit) : printableLimit;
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
 * Whether a document already uses the model's physical roll canvas. Templates
 * adapt to this canvas when a roll is active, but keep their own size on a
 * default/unsized document.
 *
 * * narrow-roll models: landscape with the printable strip across the head
 *   (`height_mm` <= printable);
 * * wide-head models: the canvas width is the strip across the head
 *   (`width_mm` <= printable) and the height is the label length.
 */
export function isRollCanvas(
  doc: { width_mm: number; height_mm: number },
  spec: DeviceSpec,
): boolean {
  const printable = printableWidthMm(spec);
  if (axisProfile(spec).wideHead) {
    return doc.width_mm > 0 && doc.width_mm <= printable + 0.25 && doc.height_mm >= 1;
  }
  // Landscape and no wider across the head than the model can print. The
  // starter 30 × 20 mm canvas on a 12 mm head is excluded (20 > 12).
  return doc.width_mm >= doc.height_mm && doc.height_mm <= printable + 0.25;
}
