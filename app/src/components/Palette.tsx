import type { ReactNode } from 'react';
import type { ElementType } from '../types';
import { useT } from '../i18n';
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
  labelKey: string;
  icon: ReactNode;
  tipKey: string;
}> = [
  { type: 'text', labelKey: 'palette.text', icon: <IconText size={18} />, tipKey: 'palette.textTip' },
  { type: 'qr', labelKey: 'palette.qr', icon: <IconQr size={18} />, tipKey: 'palette.qrTip' },
  {
    type: 'barcode',
    labelKey: 'palette.barcode',
    icon: <IconBarcode size={18} />,
    tipKey: 'palette.barcodeTip',
  },
  {
    type: 'datamatrix',
    labelKey: 'palette.dataMatrix',
    icon: <IconDataMatrix size={18} />,
    tipKey: 'palette.dataMatrixTip',
  },
  {
    type: 'image',
    labelKey: 'palette.image',
    icon: <IconImage size={18} />,
    tipKey: 'palette.imageTip',
  },
];

export function Palette({ onAdd, onAddImage }: Props) {
  const t = useT();
  return (
    <nav className="palette" aria-label={t('palette.aria')}>
      <div className="palette-title">{t('palette.insert')}</div>
      {ITEMS.map((item) => (
        <button
          key={item.type}
          type="button"
          className="pal-btn"
          data-tip={t(item.tipKey)}
          data-tip-side="right"
          onClick={() => (item.type === 'image' ? onAddImage() : onAdd(item.type))}
        >
          {item.icon}
          <span>{t(item.labelKey)}</span>
        </button>
      ))}
    </nav>
  );
}
