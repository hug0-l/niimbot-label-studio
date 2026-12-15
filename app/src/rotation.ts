/**
 * Quarter-turn rotation helpers for label documents.
 *
 * A NIIMBOT template carries a `canvasRotate` field (0/90/180/270) that the
 * app uses to turn the whole canvas. When we convert such a template we bake
 * that turn into the document geometry instead of keeping a view state, so
 * the editor, the renderer and the exported PNG all agree.
 *
 * Convention: the content is rotated **clockwise** (the CSS `rotate()`
 * direction) inside the label. For 90/270 the label width and height swap;
 * for 180 both axes are mirrored. A point (x, y) of a W × H label maps to
 *  90: (H - y, x)   180: (W - x, H - y)   270: (y, W - x)
 * and a box keeps its top-left corner after the same mapping.
 */
import type { LabelDocument, PrintRotation } from './types';
import { round2 } from './document';

export type Rotation = PrintRotation;

export const ROTATIONS: Rotation[] = [0, 90, 180, 270];

/** Snap any angle to the nearest quarter turn; unknown values become 0. */
export function normalizeRotation(value: unknown): Rotation {
  const n = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(n)) return 0;
  const quarter = ((Math.round(n / 90) % 4) + 4) % 4;
  return (quarter * 90) as Rotation;
}

/** Next quarter turn in the cycle 0 → 90 → 180 → 270 → 0. */
export function nextRotation(rotation: Rotation): Rotation {
  return ((rotation + 90) % 360) as Rotation;
}

/** Label width that ends up across the print head after `rotation` (mm). */
export function acrossHeadMm(width: number, height: number, rotation: unknown): number {
  return normalizeRotation(rotation) % 180 !== 0 ? height : width;
}

/**
 * Keep a print rotation that still fits the model's printable width across the
 * head. When a size change makes the current quarter turn too wide, try the
 * next quarter turn clockwise (e.g. a landscape label whose rotation was 0
 * becomes 90 so its short side faces the head); otherwise keep it as is.
 */
export function fitPrintRotation(
  width: number,
  height: number,
  rotation: unknown,
  maxWidthMm: number,
): Rotation {
  const current = normalizeRotation(rotation);
  if (acrossHeadMm(width, height, current) <= maxWidthMm + 1e-9) return current;
  const turned = nextRotation(current);
  return acrossHeadMm(width, height, turned) <= maxWidthMm + 1e-9 ? turned : current;
}

/** Exact cosine/sine of a quarter turn (no floating point noise). */
export function quarterTurn(rotation: Rotation): { cos: number; sin: number } {
  switch (rotation) {
    case 90:
      return { cos: 0, sin: 1 };
    case 180:
      return { cos: -1, sin: 0 };
    case 270:
      return { cos: 0, sin: -1 };
    default:
      return { cos: 1, sin: 0 };
  }
}

export interface BoxMm {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Label size after a rotation (width/height swap for quarter turns). */
export function rotatedSize(
  width: number,
  height: number,
  rotation: Rotation,
): { width: number; height: number } {
  return rotation === 90 || rotation === 270
    ? { width: height, height: width }
    : { width, height };
}

/**
 * Rotate one box clockwise inside a `width` × `height` label.
 * The returned box lives in the rotated label (dimensions swapped for 90/270).
 */
export function rotateBox(
  box: BoxMm,
  rotation: Rotation,
  width: number,
  height: number,
): BoxMm {
  switch (rotation) {
    case 90:
      return {
        x: Math.max(0, round2(height - box.y - box.h)),
        y: Math.max(0, round2(box.x)),
        w: round2(box.h),
        h: round2(box.w),
      };
    case 180:
      return {
        x: Math.max(0, round2(width - box.x - box.w)),
        y: Math.max(0, round2(height - box.y - box.h)),
        w: round2(box.w),
        h: round2(box.h),
      };
    case 270:
      return {
        x: Math.max(0, round2(box.y)),
        y: Math.max(0, round2(width - box.x - box.w)),
        w: round2(box.h),
        h: round2(box.w),
      };
    default:
      return { ...box };
  }
}

/** Rotate a whole document clockwise: label size and every element box. */
export function rotateDocument(doc: LabelDocument, rotation: Rotation): LabelDocument {
  if (rotation === 0) return doc;
  const size = rotatedSize(doc.width_mm, doc.height_mm, rotation);
  return {
    ...doc,
    width_mm: size.width,
    height_mm: size.height,
    elements: doc.elements.map((element) => {
      const box = rotateBox(
        { x: element.x_mm, y: element.y_mm, w: element.w_mm, h: element.h_mm },
        rotation,
        doc.width_mm,
        doc.height_mm,
      );
      return { ...element, x_mm: box.x, y_mm: box.y, w_mm: box.w, h_mm: box.h };
    }),
  };
}
