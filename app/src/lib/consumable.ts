import type { RfidInfo } from './tauri';

/** RFID key used by the local catalog: barcode first, UUID as fallback. */
export function consumableKey(tag: Pick<RfidInfo, 'barcode' | 'uuid'>): string {
  return (tag.barcode ?? '').trim() || (tag.uuid ?? '').trim();
}

/** Labels left on the roll when the tag reports both capacity and used. */
export function remainingLabels(tag: Pick<RfidInfo, 'capacity' | 'used'>): number | null {
  if (tag.capacity === null || tag.used === null) return null;
  return Math.max(0, tag.capacity - tag.used);
}

/** R5 lock state of a roll (`ok`, `at-limit`, `over-limit` or `unknown`). */
export type RollLimitState = 'ok' | 'at-limit' | 'over-limit' | 'unknown';

/**
 * R5 lock state of a roll. The D11 Pro firmware blocks printing with
 * `0xDB 14` (WriteRfidFail) when the tag is missing/unreadable or
 * `used >= limit` — the RfidInfo `capacity` field is the roll limit.
 * The USB-CDC console `#20001` unlock bypasses the check for one job.
 */
export function rollLimitState(
  tag: Pick<RfidInfo, 'tag_present' | 'capacity' | 'used'>,
): RollLimitState {
  if (!tag.tag_present || tag.capacity === null || tag.used === null) return 'unknown';
  if (tag.used > tag.capacity) return 'over-limit';
  if (tag.used === tag.capacity) return 'at-limit';
  return 'ok';
}
