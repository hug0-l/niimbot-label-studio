import { describe, expect, it } from 'vitest';
import { createStarterDocument } from './document';
import { DEVICE_BY_ID } from './deviceCatalog';
import type { DeviceSpec } from './deviceCatalog';
import type { LabelDocument } from './types';
import {
  DEFAULT_MODEL_ID,
  applyModelDefaults,
  axisProfile,
  effectiveMaxWidthMm,
  modelDisplayName,
  printableWidthMm,
  profileForModel,
  sanitizeModelId,
  sortedDevices,
  validateDocument,
} from './printerProfile';

const d11Pro = DEVICE_BY_ID['10039'];

function doc(patch: Partial<LabelDocument> = {}): LabelDocument {
  return {
    ...createStarterDocument(),
    width_mm: 12,
    height_mm: 20,
    dpi: 300,
    print_rotation: undefined,
    ...patch,
  };
}

describe('printer profile', () => {
  it('describes the D11 Pro as the default profile', () => {
    const profile = profileForModel(DEFAULT_MODEL_ID);
    expect(profile.spec).toBe(d11Pro);
    expect(profile.displayName).toBe('D11 Pro');
    expect(profile.widthRange).toEqual([12, 12]);
    expect(profile.maxWidthMm).toBe(12);
    expect(profile.consumables).toEqual([
      { code: 5, name: 'Transparent PET' },
      { code: 1, name: 'Thermal synthetic paper' },
    ]);
    expect(profile.features).toEqual([
      { id: 'calibration', enabled: true },
      { id: 'cutter', enabled: false },
      { id: 'wifi', enabled: false },
      { id: 'mqtt', enabled: false },
    ]);
  });

  it('falls back to the default model for unknown ids', () => {
    expect(profileForModel('missing').spec.id).toBe(DEFAULT_MODEL_ID);
    expect(sanitizeModelId('missing')).toBe(DEFAULT_MODEL_ID);
    expect(sanitizeModelId(undefined)).toBe(DEFAULT_MODEL_ID);
    expect(sanitizeModelId('20')).toBe('20');
  });

  it('sorts devices by display name', () => {
    const names = sortedDevices().map(modelDisplayName);
    expect(names).toEqual([...names].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' })));
    expect(names).toContain('D11 Pro');
    expect(sortedDevices().length).toBeGreaterThan(50);
  });

  it('accepts a document inside the model limits', () => {
    expect(validateDocument(doc(), d11Pro)).toEqual([]);
    // Boundaries are inclusive.
    expect(validateDocument(doc({ height_mm: 200 }), d11Pro)).toEqual([]);
  });

  it('reports an over-wide label as an error', () => {
    const warnings = validateDocument(doc({ width_mm: 20 }), d11Pro);
    expect(warnings).toEqual([
      {
        level: 'error',
        messageKey: 'model.warn.tooWide',
        params: { width: 20, max: 12 },
      },
    ]);
  });

  it('reports an over-long label as an error', () => {
    const warnings = validateDocument(doc({ height_mm: 250 }), d11Pro);
    expect(warnings).toEqual([
      {
        level: 'error',
        messageKey: 'model.warn.tooLong',
        params: { height: 250, max: 200 },
      },
    ]);
  });

  it('reports a resolution mismatch as info', () => {
    const warnings = validateDocument(doc({ dpi: 203 }), d11Pro);
    expect(warnings).toEqual([
      {
        level: 'info',
        messageKey: 'model.warn.dpiMismatch',
        params: { dpi: 203, printerDpi: 300 },
      },
    ]);
  });

  it('warns when the width is below the model range', () => {
    const warnings = validateDocument(doc({ width_mm: 8 }), d11Pro);
    expect(warnings).toEqual([
      {
        level: 'warn',
        messageKey: 'model.warn.widthOutOfRange',
        params: { width: 8, min: 12, max: 12 },
      },
    ]);
  });

  it('reports the printable width of the model', () => {
    // D11 Pro: 12 mm printable width on a wider printhead.
    expect(printableWidthMm(d11Pro)).toBe(12);
    expect(printableWidthMm({ ...d11Pro, widthSet: [10, 14] })).toBe(14);
    expect(printableWidthMm({ ...d11Pro, widthSet: [0, 0] })).toBe(15);
    // The settable width is the printable width.
    expect(effectiveMaxWidthMm(d11Pro)).toBe(printableWidthMm(d11Pro));
  });

  it('falls back to the printhead width when widthSet is unset', () => {
    const spec: DeviceSpec = { ...d11Pro, widthSet: [0, 0] };
    expect(effectiveMaxWidthMm(spec)).toBe(15);
    expect(validateDocument(doc({ width_mm: 20 }), spec)).toEqual([
      {
        level: 'error',
        messageKey: 'model.warn.tooWide',
        params: { width: 20, max: 15 },
      },
    ]);
  });

  it('applies the model dpi and turns the label landscape', () => {
    const applied = applyModelDefaults(
      doc({ width_mm: 30, height_mm: 150, dpi: 203 }),
      d11Pro,
    );
    expect(applied.width_mm).toBe(150);
    expect(applied.height_mm).toBe(12);
    expect(applied.dpi).toBe(300);
    expect(applied.print_rotation).toBe(90);
    // The length (longer side) is kept whichever orientation the document had.
    const portrait = applyModelDefaults(doc({ width_mm: 12, height_mm: 40 }), d11Pro);
    expect(portrait.width_mm).toBe(40);
    expect(portrait.height_mm).toBe(12);
    expect(portrait.print_rotation).toBe(90);
    // A document without a usable size falls back to the 40 mm default.
    expect(applyModelDefaults(doc({ width_mm: 0, height_mm: 0 }), d11Pro).width_mm).toBe(40);
  });

  it('uses a wide-head axis convention for printDirection 0 models', () => {
    const b21 = DEVICE_BY_ID['27']; // B21, printDirection 0, widthSet end 48
    expect(axisProfile(b21)).toEqual({ printDirection: 0, wideHead: true, defaultRotation: 0 });
    expect(axisProfile(d11Pro)).toEqual({ printDirection: 90, wideHead: false, defaultRotation: 90 });

    // Wide-head: printable width on x (48 mm), length kept on y, rotation 0.
    const wide = applyModelDefaults(doc({ width_mm: 30, height_mm: 150, dpi: 203 }), b21);
    expect(wide.width_mm).toBe(48);
    expect(wide.height_mm).toBe(150);
    expect(wide.dpi).toBe(203);
    expect(wide.print_rotation).toBe(0);

    // The 48 x 150 canvas fits the 384-dot (48 mm) head at rotation 0.
    expect(
      validateDocument(doc({ width_mm: 48, height_mm: 150, print_rotation: 0, dpi: 203 }), b21),
    ).toEqual([]);
  });

  it('checks the print head across the rotated width', () => {
    // Landscape 40 x 12: the short side faces the head, so it fits.
    expect(
      validateDocument(doc({ width_mm: 40, height_mm: 12, print_rotation: 90 }), d11Pro),
    ).toEqual([]);
    // The same document without the turn is 40 mm across the head.
    expect(validateDocument(doc({ width_mm: 40, height_mm: 12 }), d11Pro)).toEqual([
      {
        level: 'error',
        messageKey: 'model.warn.tooWide',
        params: { width: 40, max: 12 },
      },
    ]);
    // A quarter turn applies the length limit to the long side too.
    expect(
      validateDocument(doc({ width_mm: 250, height_mm: 12, print_rotation: 90 }), d11Pro),
    ).toContainEqual({
      level: 'error',
      messageKey: 'model.warn.tooLong',
      params: { height: 250, max: 200 },
    });
  });
});
