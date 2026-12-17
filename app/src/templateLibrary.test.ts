import { describe, expect, it } from 'vitest';
import { DEVICE_BY_ID } from './deviceCatalog';
import { validateDocument } from './printerProfile';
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
    expect(BUILTIN_TEMPLATES.length).toBe(47);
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
      BUILTIN_TEMPLATES.filter((template) => templateWidthMm(template) <= 12).length,
    );
    expect(narrow.length).toBeGreaterThan(0);
    expect(narrow.length).toBeLessThan(all.length);
    expect(narrow.every((template) => templateWidthMm(template) <= 12)).toBe(true);
  });

  it('checks the short side of a template against a printer', () => {
    // The 40 × 12 mm labels are spread across the normal use-case categories
    // (retail, asset, office, ...), not a dedicated D11 Pro group.
    const set = BUILTIN_TEMPLATES.filter((template) => template.id.startsWith('d11-40x12-'));
    expect(set).toHaveLength(19);
    expect(set.every((template) => template.category !== 'd11-40x12')).toBe(true);
    expect(new Set(set.map((template) => template.category)).size).toBeGreaterThanOrEqual(6);
    expect(set.every((template) => template.width_mm === 40 && template.height_mm === 12)).toBe(
      true,
    );
    expect(set.every((template) => template.doc?.print_rotation === 90)).toBe(true);
    expect(set.every((template) => templateFitsPrinter(template, 12))).toBe(true);

    const wide = BUILTIN_TEMPLATES.find((template) => templateWidthMm(template) > 12);
    expect(wide).toBeDefined();
    expect(templateWidthMm(wide!)).toBe(Math.min(wide!.width_mm, wide!.height_mm));
    expect(templateFitsPrinter(wide!, 12)).toBe(false);
    expect(templateFitsPrinter(wide!, templateWidthMm(wide!))).toBe(true);
    expect(templateFitsPrinter(set[0], 10)).toBe(false);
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

  it('keeps every 40 × 12 design inside the paper and valid for the D11 Pro', () => {
    const spec = DEVICE_BY_ID['10039'];
    const set = BUILTIN_TEMPLATES.filter((template) => template.id.startsWith('d11-40x12-'));
    for (const template of set) {
      const doc = template.doc!;
      expect(doc.values).toBeDefined();
      expect(Object.keys(doc.values).length).toBeGreaterThan(0);
      for (const el of doc.elements) {
        expect(el.x_mm, `${template.id} x`).toBeGreaterThanOrEqual(0);
        expect(el.y_mm, `${template.id} y`).toBeGreaterThanOrEqual(0);
        expect(el.x_mm + el.w_mm, `${template.id} right`).toBeLessThanOrEqual(40.01);
        expect(el.y_mm + el.h_mm, `${template.id} bottom`).toBeLessThanOrEqual(12.01);
        if ('font_size_mm' in el) {
          expect(el.font_size_mm, `${template.id} font`).toBeGreaterThanOrEqual(1.4);
        }
      }
      const errors = validateDocument(doc, spec).filter((w) => w.level === 'error');
      expect(errors, template.id).toEqual([]);
    }
  });

  it('does not mutate the input when sorting', () => {
    const ids = BUILTIN_TEMPLATES.map((template) => template.id);
    sortTemplates(BUILTIN_TEMPLATES, 'elements');
    expect(BUILTIN_TEMPLATES.map((template) => template.id)).toEqual(ids);
  });
});
