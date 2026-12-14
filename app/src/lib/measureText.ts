/**
 * Canvas text measurement shared by the editor preview and the properties
 * panel, so both compute the same auto font size.
 */

let cached: CanvasRenderingContext2D | null | undefined;

function context(): CanvasRenderingContext2D | null {
  if (cached !== undefined) return cached;
  cached = null;
  if (typeof document !== 'undefined') {
    cached = document.createElement('canvas').getContext('2d');
  }
  return cached;
}

/** Approximate fallback for environments without a 2D canvas (e.g. jsdom). */
function approximateWidth(text: string, fontSizePx: number): number {
  return text.length * fontSizePx * 0.55;
}

/** Width in px of `text` rendered at `fontSizePx` with a CSS font family. */
export function measureTextWidth(
  text: string,
  fontSizePx: number,
  fontFamily: string,
): number {
  if (!Number.isFinite(fontSizePx) || fontSizePx <= 0) return 0;
  const ctx = context();
  if (!ctx) return approximateWidth(text, fontSizePx);
  ctx.font = `${fontSizePx}px ${fontFamily}`;
  return ctx.measureText(text).width;
}
