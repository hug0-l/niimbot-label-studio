import { describe, expect, it } from 'vitest';
import { createElement, elementSummary, parseDocument, serializeDocument } from './document';
import type { ElementType, LabelDocument } from './types';

function blank(elements: LabelDocument['elements'] = []): LabelDocument {
  return { version: 1, width_mm: 30, height_mm: 20, dpi: 300, values: {}, elements };
}

const NEW_TYPES: ElementType[] = ['date', 'serial', 'table', 'graph', 'material', 'bind'];

describe('document model', () => {
  it('keeps old documents working (backward compatible)', () => {
    const doc = parseDocument({
      width_mm: 12,
      height_mm: 22,
      values: { value: 'NIIM-001' },
      elements: [
        { type: 'text', x_mm: 1, y_mm: 1, w_mm: 10, h_mm: 3, text: '{value}', font_size_mm: 2 },
        { type: 'qrcode', x_mm: 1, y_mm: 5, w_mm: 6, h_mm: 6, data: '{value}' },
        { type: 'image', x_mm: 1, y_mm: 12, w_mm: 4, h_mm: 4, path: 'data:image/png;base64,AA==' },
      ],
    });
    expect(doc.elements.map((el) => el.type)).toEqual(['text', 'qr', 'image']);
    // Unknown fields on a known type are ignored, ids are editor-only.
    const json = serializeDocument(doc);
    expect(json.elements[0]).not.toHaveProperty('id');
  });

  it('parses new elements with defaults and serializes the same schema', () => {
    const doc = parseDocument({
      width_mm: 30,
      height_mm: 20,
      elements: [
        { type: 'date', x_mm: 1, y_mm: 1, w_mm: 10, h_mm: 4 },
        { type: 'serial', x_mm: 1, y_mm: 5 },
        { type: 'table', x_mm: 1, y_mm: 8, w_mm: 20, h_mm: 6, cells: [['a', 'b'], ['1']] },
        { type: 'graph', x_mm: 1, y_mm: 14, w_mm: 20, h_mm: 5 },
        { type: 'material', x_mm: 22, y_mm: 1, w_mm: 6, h_mm: 4 },
        { type: 'bind', x_mm: 1, y_mm: 16, key: 'value' },
      ],
    });
    expect(doc.elements).toHaveLength(6);
    const [date, serial, table, graph, material, bind] = doc.elements;
    expect(date).toMatchObject({ type: 'date', format: 'yyyy-MM-dd', align: 'left' });
    expect(serial).toMatchObject({ type: 'serial', start: 1, step: 1, pad: 3, prefix: '' });
    expect(table).toMatchObject({ type: 'table', border: true });
    expect(graph).toMatchObject({ type: 'graph', kind: 'bar', points: '' });
    expect(material).toMatchObject({ type: 'material', radius_mm: 1, fill: false });
    expect(bind).toMatchObject({ type: 'bind', key: 'value' });

    // Serialize -> parse -> serialize is stable.
    const again = parseDocument(JSON.parse(JSON.stringify(serializeDocument(doc))));
    expect(serializeDocument(again)).toEqual(serializeDocument(doc));
  });

  it('creates every element type with usable defaults', () => {
    const doc = blank();
    for (const type of NEW_TYPES) {
      const element = createElement(type, doc);
      expect(element.type).toBe(type);
      expect(element.w_mm).toBeGreaterThan(0);
      expect(element.h_mm).toBeGreaterThan(0);
      expect(elementSummary(element).length).toBeGreaterThan(0);
      // Each default survives a serialize/parse round-trip.
      const roundTrip = parseDocument(serializeDocument(blank([element])));
      expect(roundTrip.elements[0].type).toBe(type);
    }
  });

  it('keeps auto_font_size optional and only serializes it when true', () => {
    const doc = parseDocument({
      width_mm: 30,
      height_mm: 20,
      elements: [
        { type: 'text', x_mm: 1, y_mm: 1, w_mm: 10, h_mm: 4, text: 'a', auto_font_size: true },
        { type: 'text', x_mm: 1, y_mm: 5, w_mm: 10, h_mm: 4, text: 'b' },
      ],
    });
    expect(doc.elements[0]).toMatchObject({ type: 'text', auto_font_size: true });
    expect(doc.elements[1]).not.toHaveProperty('auto_font_size');
    const json = serializeDocument(doc);
    expect(json.elements[0]).toMatchObject({ auto_font_size: true });
    expect(json.elements[1]).not.toHaveProperty('auto_font_size');
  });

  it('clamps bad table and serial values', () => {    const doc = parseDocument({
      width_mm: 30,
      height_mm: 20,
      elements: [
        { type: 'serial', x_mm: 1, y_mm: 1, pad: 99 },
        {
          type: 'table',
          x_mm: 1,
          y_mm: 1,
          w_mm: 10,
          h_mm: 5,
          cells: [['a'], 'nope', [1, 2]],
        },
      ],
    });
    expect(doc.elements[0]).toMatchObject({ type: 'serial', pad: 20 });
    expect(doc.elements[1]).toMatchObject({
      type: 'table',
      cells: [
        ['a'],
        ['1', '2'],
      ],
    });
  });

  it('keeps print_rotation optional and round-trips it', () => {
    // Documents without the field stay without it.
    const plain = parseDocument({ width_mm: 30, height_mm: 20 });
    expect(plain.print_rotation).toBeUndefined();
    expect(serializeDocument(plain)).not.toHaveProperty('print_rotation');

    const rotated = parseDocument({ width_mm: 40, height_mm: 12, print_rotation: 90 });
    expect(rotated.print_rotation).toBe(90);
    const json = serializeDocument(rotated);
    expect(json.print_rotation).toBe(90);
    expect(parseDocument(JSON.parse(JSON.stringify(json))).print_rotation).toBe(90);

    // Arbitrary angles snap to a quarter turn; junk becomes 0 (dropped).
    expect(
      parseDocument({ width_mm: 10, height_mm: 10, print_rotation: 450 }).print_rotation,
    ).toBe(90);
    expect(
      parseDocument({ width_mm: 10, height_mm: 10, print_rotation: 'nope' }).print_rotation,
    ).toBeUndefined();
  });

  it('round-trips element rotation and snaps arbitrary angles', () => {
    const doc = parseDocument({
      width_mm: 40,
      height_mm: 12,
      elements: [
        { type: 'text', x_mm: 1, y_mm: 1, w_mm: 10, h_mm: 4, text: 'A', rotation: 90 },
        { type: 'material', x_mm: 1, y_mm: 1, w_mm: 4, h_mm: 4, rotation: 450 },
        { type: 'material', x_mm: 1, y_mm: 1, w_mm: 4, h_mm: 4, rotation: 0 },
      ],
    });
    expect(doc.elements.map((el) => el.rotation)).toEqual([90, 90, undefined]);
    const json = serializeDocument(doc);
    expect(json.elements[0].rotation).toBe(90);
    expect(json.elements[1].rotation).toBe(90);
    expect(json.elements[2]).not.toHaveProperty('rotation');
    const restored = parseDocument(JSON.parse(JSON.stringify(json)));
    expect(restored.elements.map((el) => el.rotation ?? 0)).toEqual([90, 90, 0]);
  });
});
