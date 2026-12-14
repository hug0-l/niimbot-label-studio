import type { ReactNode } from 'react';
import type { ElementType } from '../types';
import {
  IconBarcode,
  IconDataMatrix,
  IconImage,
  IconQr,
  IconText,
} from './icons';

interface Props {
  onAdd: (type: ElementType) => void;
  onAddImage: () => void;
}

const ITEMS: Array<{
  type: ElementType;
  label: string;
  icon: ReactNode;
  tip: string;
}> = [
  { type: 'text', label: 'Text', icon: <IconText size={18} />, tip: 'Add a text element' },
  { type: 'qr', label: 'QR', icon: <IconQr size={18} />, tip: 'Add a QR code' },
  { type: 'barcode', label: 'Barcode', icon: <IconBarcode size={18} />, tip: 'Add a 1D barcode' },
  {
    type: 'datamatrix',
    label: 'Data MX',
    icon: <IconDataMatrix size={18} />,
    tip: 'Add a Data Matrix code',
  },
  { type: 'image', label: 'Image', icon: <IconImage size={18} />, tip: 'Add an image' },
];

export function Palette({ onAdd, onAddImage }: Props) {
  return (
    <nav className="palette" aria-label="Element palette">
      <div className="palette-title">Insert</div>
      {ITEMS.map((item) => (
        <button
          key={item.type}
          type="button"
          className="pal-btn"
          data-tip={item.tip}
          data-tip-side="right"
          onClick={() => (item.type === 'image' ? onAddImage() : onAdd(item.type))}
        >
          {item.icon}
          <span>{item.label}</span>
        </button>
      ))}
    </nav>
  );
}
