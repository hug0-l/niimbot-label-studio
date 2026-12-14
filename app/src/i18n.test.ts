import { describe, expect, it } from 'vitest';
import { DICTIONARIES, translate } from './i18n';

describe('i18n dictionaries', () => {
  it('keeps en and zh-TW in sync', () => {
    const en = Object.keys(DICTIONARIES.en).sort();
    const zh = Object.keys(DICTIONARIES['zh-TW']).sort();
    expect(zh.filter((key) => !en.includes(key))).toEqual([]);
    expect(en.filter((key) => !zh.includes(key))).toEqual([]);
  });

  it('has no empty strings', () => {
    for (const [lang, dict] of Object.entries(DICTIONARIES)) {
      for (const [key, value] of Object.entries(dict)) {
        if (!value.trim()) throw new Error(`${lang}:${key} is empty`);
      }
    }
  });

  it('falls back to English and interpolates variables', () => {
    expect(translate('en', 'data.row', { index: 2, count: 5 })).toBe('Row 2 of 5');
    expect(translate('zh-TW', 'data.row', { index: 2, count: 5 })).toBe('第 2 列，共 5 列');
    expect(translate('zh-TW', 'missing.key')).toBe('missing.key');
    expect(translate('en', 'footer.elements', { count: 1 })).toBe('1 element');
    expect(translate('en', 'footer.elements', { count: 2 })).toBe('2 elements');
  });
});
