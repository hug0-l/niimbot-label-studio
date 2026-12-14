import { describe, expect, it } from 'vitest';
import {
  CONSUMABLE_NAMES,
  DEVICE_BY_ID,
  DEVICE_BY_NAME,
  DEVICES,
} from './deviceCatalog';

describe('device catalog', () => {
  it('lists every device once', () => {
    expect(DEVICES.length).toBeGreaterThan(50);
    expect(new Set(DEVICES.map((d) => d.id)).size).toBe(DEVICES.length);
  });

  it('describes the D11 Pro', () => {
    const d = DEVICE_BY_ID['10039'];
    expect(d?.name).toBe('D11_Pro');
    expect(d?.dpi).toBe(300);
    expect(d?.maxPrintWidthMm).toBe(15);
    expect(d?.maxPrintHeightMm).toBe(200);
    expect(d?.widthSet).toEqual([12, 12]);
    expect(d?.rfidType).toBe(1);
    expect(d?.features.calibration).toBe(true);
    expect(d?.features.wifi).toBe(false);
    expect(DEVICE_BY_NAME['D11_Pro']).toBe(d);
  });

  it('keeps identifiers ASCII and consumable labels in English', () => {
    for (const device of DEVICES) {
      expect(device.name).toMatch(/^[A-Za-z0-9_.+/-]*$/);
      for (const consumable of device.consumables) {
        expect(Number.isInteger(consumable.code)).toBe(true);
      }
    }
    for (const label of Object.values(CONSUMABLE_NAMES)) {
      expect(label).toMatch(/^[ -~]+$/);
    }
  });
});
