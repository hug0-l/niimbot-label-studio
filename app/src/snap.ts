/**
 * Grid snapping for canvas moves and resizes.
 *
 * All values are in millimetres. A grid of 0 (or any non-positive number)
 * disables snapping, so callers can keep one code path for both modes.
 */

export const SNAP_STORAGE_KEY = 'niimbot.snap';

/** Grid sizes offered in the zoom bar. */
export const SNAP_GRID_OPTIONS_MM = [0.5, 1, 5] as const;

export const DEFAULT_SNAP_GRID_MM = 1;

export interface SnapSettings {
  enabled: boolean;
  gridMm: number;
}

export const DEFAULT_SNAP_SETTINGS: SnapSettings = {
  enabled: true,
  gridMm: DEFAULT_SNAP_GRID_MM,
};

/**
 * Round `value` to the nearest multiple of `grid`.
 * A non-positive (or non-finite) grid returns the value unchanged.
 */
export function snapMm(value: number, grid: number): number {
  if (!Number.isFinite(value) || !Number.isFinite(grid) || grid <= 0) return value;
  const steps = Math.round(value / grid);
  // Trim binary floating point noise (e.g. 3 × 0.1 → 0.30000000000000004).
  return Math.round(steps * grid * 1e6) / 1e6;
}

/** Snap a value to the grid, then clamp it into [min, max]. */
export function snapClamp(
  value: number,
  grid: number,
  min: number,
  max = Number.POSITIVE_INFINITY,
): number {
  const snapped = snapMm(value, grid);
  return Math.min(Math.max(min, snapped), Math.max(min, max));
}

export interface RectMm {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface BoundsMm {
  width: number;
  height: number;
}

/**
 * Snap a rectangle's origin and size to the grid, then keep it inside the
 * label bounds. The size is snapped first so the position can be clamped
 * against the final size.
 */
export function snapRectToBounds(
  rect: RectMm,
  grid: number,
  bounds: BoundsMm,
  minSize = 1,
): RectMm {
  const w = Math.min(bounds.width, Math.max(minSize, snapMm(rect.w, grid)));
  const h = Math.min(bounds.height, Math.max(minSize, snapMm(rect.h, grid)));
  return {
    x: snapClamp(rect.x, grid, 0, bounds.width - w),
    y: snapClamp(rect.y, grid, 0, bounds.height - h),
    w,
    h,
  };
}

/** Keep only known grid sizes, falling back to the default. */
export function sanitizeSnapSettings(raw: unknown): SnapSettings {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return DEFAULT_SNAP_SETTINGS;
  const o = raw as Record<string, unknown>;
  const grid = Number(o.gridMm);
  const gridMm = (SNAP_GRID_OPTIONS_MM as readonly number[]).includes(grid)
    ? grid
    : DEFAULT_SNAP_GRID_MM;
  return { enabled: o.enabled !== false, gridMm };
}

/** Read the persisted snap settings; malformed storage falls back to defaults. */
export function parseSnapSettings(raw: string | null): SnapSettings {
  if (!raw) return DEFAULT_SNAP_SETTINGS;
  try {
    return sanitizeSnapSettings(JSON.parse(raw));
  } catch {
    return DEFAULT_SNAP_SETTINGS;
  }
}

export function serializeSnapSettings(settings: SnapSettings): string {
  return JSON.stringify({ enabled: settings.enabled, gridMm: settings.gridMm });
}
