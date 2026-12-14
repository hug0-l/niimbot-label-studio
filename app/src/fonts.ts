import type { Lang } from './i18n';

/** Preset font families for text elements. `id` is what gets stored in `font_family`. */
export interface FontOption {
  id: string;
  labelKey: string;
}

export const FONT_OPTIONS: FontOption[] = [
  { id: '', labelKey: 'font.default' },
  { id: 'Arial', labelKey: 'font.arial' },
  { id: 'Segoe UI', labelKey: 'font.segoe' },
  { id: 'Noto Sans TC', labelKey: 'font.noto' },
  { id: 'Microsoft JhengHei', labelKey: 'font.jhenghei' },
  { id: 'PingFang TC', labelKey: 'font.pingfang' },
];

/** Select value used while the custom font-path input is active. */
export const CUSTOM_FONT_ID = '__custom';

/**
 * Default canvas stack. Both stacks are CJK-capable; the zh-TW one leads with
 * Taiwan's system fonts so Chinese glyphs get the expected shapes.
 */
export function defaultFontStack(lang: Lang): string {
  if (lang === 'zh-TW') {
    return '"Microsoft JhengHei", "Noto Sans TC", "PingFang TC", "Segoe UI", system-ui, sans-serif';
  }
  return '"Segoe UI", "Noto Sans TC", "Microsoft JhengHei", "PingFang TC", system-ui, sans-serif';
}

/** CSS font-family for a text element: the chosen family first, CJK stack as fallback. */
export function fontFamilyCss(family: string | undefined, lang: Lang): string {
  const fallback = defaultFontStack(lang);
  if (!family) return fallback;
  const quoted = family.includes('"') || family.includes(',') ? family : `"${family}"`;
  return `${quoted}, ${fallback}`;
}
