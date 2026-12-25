import { describe, expect, it } from 'vitest';
import { DEVICE_BY_ID } from './deviceCatalog';
import {
  DEFAULT_PAPER_FORM,
  PAPER_FORMS,
  PAPER_FORM_CODES,
  PAPER_PRESET_HEIGHTS_MM,
  isPaperForm,
  matchesPreset,
  paperFormFromLabelType,
  paperPresets,
  paperPreview,
  presetFitsModel,
  sanitizePaperForm,
} from './paper';

const d11Pro = DEVICE_BY_ID['10039'];
const b3 = DEVICE_BY_ID['1'];

describe('paper helpers', () => {
  it('offers presets at the widest settable roll and the common lengths', () => {
    // Physical label orientation: length on x (canvas width), printable width on y.
    expect(paperPresets(d11Pro)).toEqual(
      PAPER_PRESET_HEIGHTS_MM.map((length_mm) => ({ width_mm: length_mm, height_mm: 12 })),
    );
    // Wide-head B3 (printDirection 0): printable width on x, length on y.
    expect(paperPresets(b3)).toEqual(
      PAPER_PRESET_HEIGHTS_MM.map((length_mm) => ({ width_mm: 75, height_mm: length_mm })),
    );
    expect(presetFitsModel(b3, { width_mm: 75, height_mm: 200 })).toBe(true);
    expect(presetFitsModel(b3, { width_mm: 75, height_mm: 250 })).toBe(false);
  });

  it('matches preset sizes with a small tolerance', () => {
    const preset = { width_mm: 30, height_mm: 12 };
    expect(matchesPreset({ width_mm: 30, height_mm: 12 }, preset)).toBe(true);
    expect(matchesPreset({ width_mm: 30.005, height_mm: 11.995 }, preset)).toBe(true);
    expect(matchesPreset({ width_mm: 22, height_mm: 12 }, preset)).toBe(false);
  });

  it('knows which presets the model can print', () => {
    const c1 = DEVICE_BY_ID['10035']; // 50 mm maximum print length
    const presets = paperPresets(c1);
    expect(presets.filter((preset) => presetFitsModel(c1, preset))).toHaveLength(4);
    expect(presetFitsModel(d11Pro, { width_mm: 75, height_mm: 12 })).toBe(true);
  });

  it('sanitizes the paper form to gap by default', () => {
    expect(DEFAULT_PAPER_FORM).toBe('gap');
    for (const form of PAPER_FORMS) {
      expect(isPaperForm(form)).toBe(true);
      expect(sanitizePaperForm(form)).toBe(form);
    }
    expect(isPaperForm(undefined)).toBe(false);
    expect(isPaperForm('ribbon')).toBe(false);
    expect(sanitizePaperForm(undefined)).toBe('gap');
    expect(sanitizePaperForm('ribbon')).toBe('gap');
  });

  it('maps paper-type codes and names to paper forms', () => {
    expect(paperFormFromLabelType('1')).toBe('gap');
    expect(paperFormFromLabelType('2')).toBe('black');
    expect(paperFormFromLabelType(' 5 ')).toBe('transparent');
    expect(paperFormFromLabelType('continuous')).toBe('continuous');
    expect(paperFormFromLabelType('GAP')).toBe('gap');
    expect(paperFormFromLabelType('99')).toBeNull();
    expect(paperFormFromLabelType('')).toBeNull();
    expect(paperFormFromLabelType('ribbon')).toBeNull();
  });

  it('maps every paper form to its protocol label type', () => {
    expect(PAPER_FORM_CODES).toEqual({
      gap: 1,
      black: 2,
      continuous: 3,
      transparent: 5,
    });
  });

  it('maps paper forms to the editor preview decoration', () => {
    expect(paperPreview('gap')).toEqual({ background: 'white', blackMark: false });
    expect(paperPreview('continuous')).toEqual({ background: 'white', blackMark: false });
    expect(paperPreview('transparent')).toEqual({ background: 'checkerboard', blackMark: false });
    expect(paperPreview('black')).toEqual({ background: 'white', blackMark: true });
  });
});
