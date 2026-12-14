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
