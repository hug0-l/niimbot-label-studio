import type { ComponentType } from 'react';
import type { ElementType, LabelDocument } from '../types';
import type { IconProps } from './icons';
import {
  IconBarcode,
  IconBind,
  IconDataMatrix,
  IconDate,
  IconGraph,
  IconImage,
  IconMaterial,
  IconQr,
  IconSerial,
  IconTable,
  IconText,
} from './icons';

const TYPE_ICON: Record<ElementType, ComponentType<IconProps>> = {
  text: IconText,
  qr: IconQr,
  barcode: IconBarcode,
  datamatrix: IconDataMatrix,
  image: IconImage,
  date: IconDate,
  serial: IconSerial,
  table: IconTable,
  graph: IconGraph,
  material: IconMaterial,
  bind: IconBind,
};

function pct(value: number, total: number): string {
  const ratio = total > 0 ? (value / total) * 100 : 0;
  return `${Math.min(100, Math.max(0, ratio))}%`;
}

/**
 * Cheap thumbnail of a label document: the real element geometry, absolutely
 * positioned over a label-shaped card, with an element-type glyph per box.
 * Purely decorative (`aria-hidden`); the card text carries the metadata.
 */
export function TemplatePreview({ doc }: { doc: LabelDocument }) {
  return (
    <span className="template-preview" aria-hidden="true">
      <span
        className="template-preview-label"
        style={{ aspectRatio: `${doc.width_mm} / ${doc.height_mm}` }}
      >
        {doc.elements.map((element) => {
          const Icon = TYPE_ICON[element.type];
          return (
            <span
              key={element.id}
              className={`template-preview-el tp-${element.type}`}
              style={{
                left: pct(element.x_mm, doc.width_mm),
                top: pct(element.y_mm, doc.height_mm),
                width: pct(element.w_mm, doc.width_mm),
                height: pct(element.h_mm, doc.height_mm),
              }}
            >
              <Icon size={8} />
            </span>
          );
        })}
      </span>
    </span>
  );
}
