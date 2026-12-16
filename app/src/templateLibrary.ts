/**
 * Built-in template library: the label documents under `app/examples/templates/`
 * imported at build time, so the gallery works in the browser dev server and in
 * the Tauri bundle without any filesystem access.
 */
import templateIndex from '../examples/templates/index.json';
import { parseDocument } from './document';
import type { LabelDocument } from './types';

export interface TemplateCategory {
  id: string;
  name: { en: string; 'zh-TW'?: string };
}

export interface TemplateIndexEntry {
  id: string;
  category: string;
  usecase: string;
  tags: string[];
  file: string;
  width_mm: number;
  height_mm: number;
  dpi: number;
  elementCount: number;
}

export interface BuiltinTemplate extends TemplateIndexEntry {
  /** Parsed editor document, or null when the file is missing or invalid. */
  doc: LabelDocument | null;
}

export type TemplateSort = 'name' | 'category' | 'usecase' | 'size' | 'elements';

export const TEMPLATE_SORTS: TemplateSort[] = [
  'name',
  'category',
  'usecase',
  'size',
  'elements',
];

export const TEMPLATE_CATEGORIES: TemplateCategory[] =
  templateIndex.categories as TemplateCategory[];

/** `{ id: 'all' }` is the implicit "no category filter" option. */
export const ALL_CATEGORIES = 'all';

export const TEMPLATE_FILTER_STORAGE_KEY = 'niimbot.templates.filter';

const modules = import.meta.glob('../examples/templates/*.json', { eager: true }) as Record<
  string,
  unknown
>;

/** Eager JSON modules come wrapped as `{ default: data }`. */
function unwrapModule(value: unknown): unknown {
  if (value && typeof value === 'object' && 'default' in value) {
    return (value as { default: unknown }).default;
  }
  return value;
}

export const BUILTIN_TEMPLATES: BuiltinTemplate[] = (
  templateIndex.templates as TemplateIndexEntry[]
).map((entry) => {
  const raw = unwrapModule(modules[`../examples/templates/${entry.file}`]);
  let doc: LabelDocument | null = null;
  if (raw !== undefined) {
    try {
      doc = parseDocument(raw);
    } catch {
      doc = null;
    }
  }
  return { ...entry, tags: entry.tags ?? [], doc };
});

/** Localized category name from index.json, falling back to English then the id. */
export function categoryName(categoryId: string, lang: string): string {
  const category = TEMPLATE_CATEGORIES.find((entry) => entry.id === categoryId);
  if (!category) return categoryId;
  return category.name[lang === 'zh-TW' ? 'zh-TW' : 'en'] ?? category.name.en;
}

export interface TemplateFilter {
  /** Free text matched against id, use case and tags. */
  query: string;
  /** Category id, or `all`. */
  category: string;
  /** When set, keep only templates that fit a printer of this max width (mm). */
  fitsWidthMm?: number;
}

/** Smallest canvas side in mm: the width that has to fit across the head. */
export function templateWidthMm(template: BuiltinTemplate): number {
  const width = template.doc?.width_mm ?? template.width_mm;
  const height = template.doc?.height_mm ?? template.height_mm;
  return Math.min(width, height);
}

/**
 * Whether a template fits a printer whose widest settable label is
 * `maxWidthMm`. Physical-orientation templates are landscape (e.g. 40 × 12),
 * so the short side, not the canvas width, is what must fit across the head.
 */
export function templateFitsPrinter(template: BuiltinTemplate, maxWidthMm: number): boolean {
  return templateWidthMm(template) <= maxWidthMm + 0.01;
}

export function filterTemplates(
  templates: BuiltinTemplate[],
  filter: TemplateFilter,
): BuiltinTemplate[] {
  const query = filter.query.trim().toLowerCase();
  return templates.filter((template) => {
    if (filter.category !== ALL_CATEGORIES && template.category !== filter.category) return false;
    if (
      filter.fitsWidthMm !== undefined &&
      !templateFitsPrinter(template, filter.fitsWidthMm)
    ) {
      return false;
    }
    if (!query) return true;
    return [template.id, template.usecase, ...template.tags].some((value) =>
      value.toLowerCase().includes(query),
    );
  });
}

const byUsecase = (a: BuiltinTemplate, b: BuiltinTemplate): number =>
  a.usecase.localeCompare(b.usecase) || a.id.localeCompare(b.id);

const area = (template: BuiltinTemplate): number => template.width_mm * template.height_mm;

export function sortTemplates(templates: BuiltinTemplate[], sort: TemplateSort): BuiltinTemplate[] {
  const list = [...templates];
  switch (sort) {
    case 'name':
      // The template id is the stable technical name; the card title is the use case.
      list.sort((a, b) => a.id.localeCompare(b.id));
      break;
    case 'category': {
      const order = new Map(TEMPLATE_CATEGORIES.map((category, index) => [category.id, index]));
      list.sort(
        (a, b) =>
          (order.get(a.category) ?? TEMPLATE_CATEGORIES.length) -
            (order.get(b.category) ?? TEMPLATE_CATEGORIES.length) || byUsecase(a, b),
      );
      break;
    }
    case 'usecase':
      list.sort(byUsecase);
      break;
    case 'size':
      list.sort((a, b) => area(a) - area(b) || b.width_mm - a.width_mm || byUsecase(a, b));
      break;
    case 'elements':
      list.sort((a, b) => a.elementCount - b.elementCount || byUsecase(a, b));
      break;
  }
  return list;
}

export interface StoredTemplateFilter {
  sort: TemplateSort;
  category: string;
}

const DEFAULT_FILTER: StoredTemplateFilter = { sort: 'category', category: ALL_CATEGORIES };

/** Last sort/filter used, from localStorage when available. */
export function readStoredFilter(): StoredTemplateFilter {
  if (typeof localStorage === 'undefined') return DEFAULT_FILTER;
  try {
    const raw = localStorage.getItem(TEMPLATE_FILTER_STORAGE_KEY);
    if (!raw) return DEFAULT_FILTER;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const sort = TEMPLATE_SORTS.includes(parsed.sort as TemplateSort)
      ? (parsed.sort as TemplateSort)
      : DEFAULT_FILTER.sort;
    const category =
      typeof parsed.category === 'string' &&
      (parsed.category === ALL_CATEGORIES ||
        TEMPLATE_CATEGORIES.some((entry) => entry.id === parsed.category))
        ? parsed.category
        : ALL_CATEGORIES;
    return { sort, category };
  } catch {
    return DEFAULT_FILTER;
  }
}

export function writeStoredFilter(filter: StoredTemplateFilter): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(TEMPLATE_FILTER_STORAGE_KEY, JSON.stringify(filter));
  } catch {
    // Best-effort: storage may be full or unavailable (private mode).
  }
}
