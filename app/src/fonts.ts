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
 * Default canvas stack for text without an explicit family.
 *
 * It leads with Arial and falls back to the CJK faces in the same order the
 * printer renderer uses (`niimbot-render/src/text.rs`: Arial for Latin, then
 * Microsoft JhengHei on Windows / PingFang on macOS for CJK), so a default
 * text box wraps and prints the same regardless of the UI language.
 */
export function defaultFontStack(_lang: Lang): string {
  return '"Arial", "Microsoft JhengHei", "PingFang TC", "Noto Sans TC", system-ui, sans-serif';
}

/** CSS font-family for a text element: the chosen family first, CJK stack as fallback. */
export function fontFamilyCss(family: string | undefined, lang: Lang): string {
  const fallback = defaultFontStack(lang);
  if (!family) return fallback;
  const quoted = family.includes('"') || family.includes(',') ? family : `"${family}"`;
  return `${quoted}, ${fallback}`;
}
