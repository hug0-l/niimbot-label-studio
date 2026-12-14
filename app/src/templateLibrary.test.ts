import { describe, expect, it } from 'vitest';
import {
  BUILTIN_TEMPLATES,
  TEMPLATE_CATEGORIES,
  categoryName,
  filterTemplates,
  sortTemplates,
  templateFitsPrinter,
  templateWidthMm,
} from './templateLibrary';

const area = (template: (typeof BUILTIN_TEMPLATES)[number]): number =>
  template.width_mm * template.height_mm;

describe('built-in template library', () => {
  it('loads a document for every template in index.json', () => {
    expect(BUILTIN_TEMPLATES.length).toBe(28);
    expect(BUILTIN_TEMPLATES.every((template) => template.doc !== null)).toBe(true);
  });

  it('keeps the parsed documents consistent with the index metadata', () => {
    for (const template of BUILTIN_TEMPLATES) {
      expect(template.doc?.width_mm).toBe(template.width_mm);
      expect(template.doc?.height_mm).toBe(template.height_mm);
      expect(template.doc?.dpi).toBe(template.dpi);
      expect(template.doc?.elements.length).toBe(template.elementCount);
    }
  });

  it('resolves category names in both languages', () => {
    expect(categoryName('retail', 'en')).toBe('Retail');
    expect(categoryName('retail', 'zh-TW')).toBe('零售');
    expect(categoryName('unknown', 'en')).toBe('unknown');
    expect(TEMPLATE_CATEGORIES.length).toBeGreaterThan(0);
  });

  it('filters by category and by id / use case / tag search', () => {
    const retail = filterTemplates(BUILTIN_TEMPLATES, { query: '', category: 'retail' });
    expect(retail.length).toBeGreaterThan(0);
    expect(retail.every((template) => template.category === 'retail')).toBe(true);

    const qr = filterTemplates(BUILTIN_TEMPLATES, { query: 'qr', category: 'all' });
    expect(qr.length).toBeGreaterThan(0);
    expect(
      qr.every((template) =>
        [template.id, template.usecase, ...template.tags].join(' ').toLowerCase().includes('qr'),
      ),
    ).toBe(true);

    expect(
      filterTemplates(BUILTIN_TEMPLATES, { query: 'no-such-template', category: 'all' }),
    ).toEqual([]);
  });

  it('filters by the printer width', () => {
    const all = filterTemplates(BUILTIN_TEMPLATES, { query: '', category: 'all' });
    expect(all).toHaveLength(BUILTIN_TEMPLATES.length);

    const narrow = filterTemplates(BUILTIN_TEMPLATES, {
      query: '',
      category: 'all',
      fitsWidthMm: 12,
    });
    expect(narrow).toHaveLength(
      BUILTIN_TEMPLATES.filter((template) => template.width_mm <= 12).length,
    );
    expect(narrow.length).toBeGreaterThan(0);
    expect(narrow.length).toBeLessThan(all.length);
    expect(narrow.every((template) => template.width_mm <= 12)).toBe(true);
  });

  it('checks template widths against a printer', () => {
    const wide = BUILTIN_TEMPLATES.find((template) => template.width_mm > 12);
    expect(wide).toBeDefined();
    expect(templateWidthMm(wide!)).toBe(wide!.width_mm);
    expect(templateFitsPrinter(wide!, 12)).toBe(false);
    expect(templateFitsPrinter(wide!, wide!.width_mm)).toBe(true);
  });

  it('sorts by size, element count, category and name', () => {
    const bySize = sortTemplates(BUILTIN_TEMPLATES, 'size');
    for (let i = 1; i < bySize.length; i += 1) {
      expect(area(bySize[i - 1])).toBeLessThanOrEqual(area(bySize[i]));
    }

    const byElements = sortTemplates(BUILTIN_TEMPLATES, 'elements');
    for (let i = 1; i < byElements.length; i += 1) {
      expect(byElements[i - 1].elementCount).toBeLessThanOrEqual(byElements[i].elementCount);
    }

    const byName = sortTemplates(BUILTIN_TEMPLATES, 'name');
    for (let i = 1; i < byName.length; i += 1) {
      expect(byName[i - 1].id.localeCompare(byName[i].id)).toBeLessThanOrEqual(0);
    }

    const byCategory = sortTemplates(BUILTIN_TEMPLATES, 'category');
    const order = new Map(TEMPLATE_CATEGORIES.map((category, index) => [category.id, index]));
    for (let i = 1; i < byCategory.length; i += 1) {
      expect(order.get(byCategory[i - 1].category) ?? 99).toBeLessThanOrEqual(
        order.get(byCategory[i].category) ?? 99,
      );
    }
  });

  it('does not mutate the input when sorting', () => {
    const ids = BUILTIN_TEMPLATES.map((template) => template.id);
    sortTemplates(BUILTIN_TEMPLATES, 'elements');
    expect(BUILTIN_TEMPLATES.map((template) => template.id)).toEqual(ids);
  });
});
