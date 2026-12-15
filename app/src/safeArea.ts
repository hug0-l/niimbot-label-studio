/**
 * Design guides for the printable area: the persisted visibility toggle and
 * the safe-margin rectangle drawn inside the label boundary.
 *
 * Both guides are preview-only canvas decorations; the exported PNG never
 * includes them (they live in the overlay layer, which export hides).
 */

/** localStorage slot for the safe-area toggle ('1' on, '0' off). */
export const SAFE_AREA_STORAGE_KEY = 'niimbot.safeArea';
/** localStorage slot for the safe margin in mm (any positive number). */
export const SAFE_MARGIN_STORAGE_KEY = 'niimbot.safeMargin';

/** Default margin between the label edge and the safe area, in mm. */
export const SAFE_MARGIN_MM = 0.5;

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

/**
 * Inset rectangle for the safe-margin guide, or null when the label is too
 * small to have an inside (both margins would cross).
 */
export function safeMarginRect(
  widthMm: number,
  heightMm: number,
  marginMm: number = SAFE_MARGIN_MM,
): { x: number; y: number; w: number; h: number } | null {
  const w = widthMm - marginMm * 2;
  const h = heightMm - marginMm * 2;
  if (!(w > 0) || !(h > 0)) return null;
  return { x: marginMm, y: marginMm, w, h };
}
