/**
 * Design guides for the printable area: persisted toggles, the safe-margin
 * rectangle, the bleed hatch ring, the content-overflow decomposition and the
 * cut-preview corner radius.
 *
 * All guides are preview-only canvas decorations; the exported PNG never
 * includes them (they live in the overlay layer, which export hides).
 */

/** localStorage slot for the safe-area toggle ('1' on, '0' off). */
export const SAFE_AREA_STORAGE_KEY = 'niimbot.safeArea';
/** localStorage slot for the safe margin in mm (any positive number). */
export const SAFE_MARGIN_STORAGE_KEY = 'niimbot.safeMargin';
/** localStorage slot for the cut-preview toggle ('1' on, '0' off). */
export const CUT_PREVIEW_STORAGE_KEY = 'niimbot.cutPreview';
/** localStorage slot for the cut corner radius in mm. */
export const CUT_RADIUS_STORAGE_KEY = 'niimbot.cutRadius';

/**
 * Default margin between the label edge and the safe area, in mm.
 *
 * The D11 Pro head is 12.192 mm wide inside 14 mm paper, so 0.904 mm is
 * unreachable at each long edge; rounded corners also clip the ends.
 */
export const SAFE_MARGIN_MM = 0.9;

/** Default corner radius of the simulated cut, in mm. */
export const DEFAULT_CUT_RADIUS_MM = 1.5;

/** Spacing of the bleed-band hatch lines, in mm. */
export const BLEED_HATCH_SPACING_MM = 1.5;

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Segment {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/** Parse the persisted toggle: only an explicit off value turns it off. */
export function parseSafeAreaEnabled(raw: string | null): boolean {
  return raw !== '0' && raw !== 'false';
}

export function serializeSafeAreaEnabled(enabled: boolean): string {
  return enabled ? '1' : '0';
}

/** Parse the persisted margin; malformed or non-positive values fall back. */
export function parseSafeMarginMm(raw: string | null): number {
  const value = Number(raw);
  return Number.isFinite(value) && value > 0 ? value : SAFE_MARGIN_MM;
}

/** Parse the persisted cut-preview toggle (default off). */
export function parseCutPreviewEnabled(raw: string | null): boolean {
  return raw === '1' || raw === 'true';
}

export function serializeCutPreviewEnabled(enabled: boolean): string {
  return enabled ? '1' : '0';
}

/** Parse the persisted cut radius; zero is allowed, bad values fall back. */
export function parseCutRadiusMm(raw: string | null): number {
  if (raw === null || raw.trim() === '') return DEFAULT_CUT_RADIUS_MM;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 && value <= 20 ? value : DEFAULT_CUT_RADIUS_MM;
}

/**
 * Inset rectangle for the safe-margin guide, or null when the label is too
 * small to have an inside (both margins would cross).
 */
export function safeMarginRect(
  widthMm: number,
  heightMm: number,
  marginMm: number = SAFE_MARGIN_MM,
): Rect | null {
  const w = widthMm - marginMm * 2;
  const h = heightMm - marginMm * 2;
  if (!(w > 0) || !(h > 0)) return null;
  return { x: marginMm, y: marginMm, w, h };
}

/**
 * 45-degree hatch segments for the bleed band: the paper rectangle minus the
 * safe rectangle. Each segment lies inside the paper and outside the safe
 * area, so the hatch never covers printable content space.
 */
export function bleedHatchSegments(
  widthMm: number,
  heightMm: number,
  safe: Rect | null,
  spacingMm: number = BLEED_HATCH_SPACING_MM,
): Segment[] {
  if (!(widthMm > 0) || !(heightMm > 0) || !(spacingMm > 0)) return [];
  const segments: Segment[] = [];
  // Lines y = x + c, spaced so their perpendicular distance is spacingMm.
  const step = spacingMm * Math.SQRT2;
  for (let c = -widthMm + step / 2; c < heightMm; c += step) {
    // Clip to the paper rectangle: x in [0, width] and y = x + c in [0, height].
    const x0 = Math.max(0, -c);
    const x1 = Math.min(widthMm, heightMm - c);
    if (x1 - x0 <= 1e-9) continue;
    const intervals: Array<[number, number]> = [[x0, x1]];
    if (safe) {
      // Portion inside the safe rect: the line crosses it for x in
      // [safe.x, safe.x + safe.w] and y = x + c in [safe.y, safe.y + safe.h].
      const a = Math.max(safe.x, safe.y - c);
      const b = Math.min(safe.x + safe.w, safe.y + safe.h - c);
      if (b > a) {
        const remaining: Array<[number, number]> = [];
        for (const [s, e] of intervals) {
          if (a > s) remaining.push([s, Math.min(e, a)]);
          if (b < e) remaining.push([Math.max(s, b), e]);
        }
        intervals.splice(0, intervals.length, ...remaining);
      }
    }
    for (const [s, e] of intervals) {
      if (e - s <= 1e-6) continue;
      segments.push({ x1: s, y1: s + c, x2: e, y2: e + c });
    }
  }
  return segments;
}

/**
 * Part of an element box that lies outside the paper, split into up to four
 * non-overlapping rectangles. Empty when the element fits inside the paper.
 */
export function overflowRects(widthMm: number, heightMm: number, box: Rect): Rect[] {
  const { x, y, w, h } = box;
  if (!(w > 0) || !(h > 0)) return [];
  const xr = x + w;
  const yb = y + h;
  if (x >= 0 && y >= 0 && xr <= widthMm && yb <= heightMm) return [];
  const rects: Rect[] = [];
  // Left and right of the paper (full element height).
  if (x < 0) rects.push({ x, y, w: Math.min(xr, 0) - x, h });
  if (xr > widthMm) rects.push({ x: Math.max(x, widthMm), y, w: xr - Math.max(x, widthMm), h });
  // Above and below, limited to the element's horizontal span inside the paper.
  const xm0 = Math.max(x, 0);
  const xm1 = Math.min(xr, widthMm);
  if (xm1 > xm0) {
    if (y < 0) rects.push({ x: xm0, y, w: xm1 - xm0, h: Math.min(yb, 0) - y });
    if (yb > heightMm) {
      rects.push({ x: xm0, y: Math.max(y, heightMm), w: xm1 - xm0, h: yb - Math.max(y, heightMm) });
    }
  }
  return rects.filter((rect) => rect.w > 1e-9 && rect.h > 1e-9);
}

/** Minimal element shape needed for overflow guides. */
export interface BoxElement {
  id: string;
  x_mm: number;
  y_mm: number;
  w_mm: number;
  h_mm: number;
}

/** Outside-paper rectangles for every overflowing element. */
export function overflowGuides(
  widthMm: number,
  heightMm: number,
  elements: readonly BoxElement[],
): Array<Rect & { id: string }> {
  const guides: Array<Rect & { id: string }> = [];
  for (const element of elements) {
    const rects = overflowRects(widthMm, heightMm, {
      x: element.x_mm,
      y: element.y_mm,
      w: element.w_mm,
      h: element.h_mm,
    });
    for (const rect of rects) guides.push({ ...rect, id: element.id });
  }
  return guides;
}
