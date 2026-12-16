import { describe, expect, it } from 'vitest';
import {
  adaptDocumentToSize,
  createElement,
  elementSummary,
  parseDocument,
  serializeDocument,
} from './document';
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

  it('adapts a design to a new label size without spilling off the paper', () => {
    const doc: LabelDocument = {
      ...blank([
        {
          id: 't',
          type: 'text',
          x_mm: 2,
          y_mm: 2,
          w_mm: 26,
          h_mm: 4,
          text: 'Title',
          font_size_mm: 3,
          align: 'left',
        },
        {
          id: 'q',
          type: 'qr',
          x_mm: 22,
          y_mm: 7,
          w_mm: 5,
          h_mm: 5,
          data: 'X',
          ec: 'M',
        },
        {
          id: 'r',
          type: 'material',
          x_mm: 1,
          y_mm: 1,
          w_mm: 4,
          h_mm: 4,
          material: 'PET',
          fill: false,
          radius_mm: 1,
          font_size_mm: 2,
        },
      ]),
      width_mm: 30,
      height_mm: 12,
    };

    // Wider paper (same height): x stretches, y/font size stay unchanged.
    const wide = adaptDocumentToSize(doc, 40, 12);
    expect(wide.width_mm).toBe(40);
    expect(wide.height_mm).toBe(12);
    const wideText = wide.elements[0] as Extract<LabelDocument['elements'][number], { type: 'text' }>;
    expect(wideText.x_mm).toBeCloseTo(2 * (40 / 30), 1);
    expect(wideText.w_mm).toBeCloseTo(26 * (40 / 30), 1);
    expect(wideText.y_mm).toBe(2);
    expect(wideText.h_mm).toBe(4);
    expect(wideText.font_size_mm).toBe(3);

    // Narrower paper: widths, positions and text shrink along x (min ratio).
    const narrow = adaptDocumentToSize(doc, 15, 12);
    const narrowText = narrow.elements[0] as typeof wideText;
    expect(narrowText.w_mm).toBeCloseTo(13, 1);
    expect(narrowText.font_size_mm).toBeCloseTo(1.5, 2);
    expect(narrowText.y_mm).toBe(2);

    // The QR code stays square even when the canvas aspect changes.
    const taller = adaptDocumentToSize(doc, 30, 18);
    const qr = taller.elements[1] as Extract<LabelDocument['elements'][number], { type: 'qr' }>;
    expect(qr.w_mm).toBe(qr.h_mm);
    expect(qr.x_mm + qr.w_mm).toBeLessThanOrEqual(30);
    expect(qr.y_mm + qr.h_mm).toBeLessThanOrEqual(18);

    // Every adapted element box stays inside the target paper.
    for (const target of [wide, narrow, taller]) {
      for (const el of target.elements) {
        expect(el.x_mm).toBeGreaterThanOrEqual(0);
        expect(el.y_mm).toBeGreaterThanOrEqual(0);
        expect(el.x_mm + el.w_mm).toBeLessThanOrEqual(target.width_mm + 0.011);
        expect(el.y_mm + el.h_mm).toBeLessThanOrEqual(target.height_mm + 0.011);
      }
    }

    // Same size returns the document untouched (same reference).
    expect(adaptDocumentToSize(doc, 30, 12)).toBe(doc);
  });
});
