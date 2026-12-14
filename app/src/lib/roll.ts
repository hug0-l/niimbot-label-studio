/**
 * Snapshot of the last RFID roll read by the consumable panel.
 *
 * Persisted in localStorage so the Data tab can estimate a batch even after a
 * reload; it is only a cache of the physical tag, refreshed on the next read.
 */

export const ROLL_STORAGE_KEY = 'niimbot.roll';

export interface RollSnapshot {
  /** Catalog key: RFID barcode, UUID fallback. */
  key: string;
  barcode: string | null;
  /** Labels the roll can hold, when the tag reports it. */
  capacity: number | null;
  /** Labels already consumed, when the tag reports it. */
  used: number | null;
  /** Whether the local catalog has a size entry for this roll. */
  catalog: boolean;
  /** ISO timestamp of the last update. */
  updated: string;
}

/** Labels left on the roll, or null when the tag does not report both counters. */
export function remainingOnRoll(roll: Pick<RollSnapshot, 'capacity' | 'used'>): number | null {
  if (roll.capacity === null || roll.used === null) return null;
  return Math.max(0, roll.capacity - roll.used);
}

function optionalNumber(value: unknown): number | null {
  if (value === null || value === undefined) return null;
  const n = Number(value);
  return Number.isFinite(n) ? n : null;
}

/** Validate a stored snapshot; anything malformed is dropped. */
export function sanitizeRoll(raw: unknown): RollSnapshot | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const o = raw as Record<string, unknown>;
  const key = typeof o.key === 'string' ? o.key.trim() : '';
  if (!key) return null;
  const capacity = optionalNumber(o.capacity);
  const used = optionalNumber(o.used);
  return {
    key,
    barcode: typeof o.barcode === 'string' && o.barcode ? o.barcode : null,
    capacity: capacity === null ? null : Math.max(0, capacity),
    used: used === null ? null : Math.max(0, used),
    catalog: o.catalog === true,
    updated: typeof o.updated === 'string' ? o.updated : '',
  };
}

export function readRoll(): RollSnapshot | null {
  try {
    const raw = localStorage.getItem(ROLL_STORAGE_KEY);
    return raw ? sanitizeRoll(JSON.parse(raw)) : null;
  } catch {
    return null;
  }
}

export function writeRoll(roll: RollSnapshot | null): void {
  try {
    if (roll) localStorage.setItem(ROLL_STORAGE_KEY, JSON.stringify(roll));
    else localStorage.removeItem(ROLL_STORAGE_KEY);
  } catch {
    // Best effort: storage may be unavailable (private mode) or full.
  }
}
