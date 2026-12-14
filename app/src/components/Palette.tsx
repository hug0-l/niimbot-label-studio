import type { ReactNode } from 'react';
import type { ElementType } from '../types';
import { useT } from '../i18n';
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
  {
    type: 'date',
    labelKey: 'palette.date',
    icon: <IconDate size={18} />,
    tipKey: 'palette.dateTip',
  },
  {
    type: 'serial',
    labelKey: 'palette.serial',
    icon: <IconSerial size={18} />,
    tipKey: 'palette.serialTip',
  },
  {
    type: 'table',
    labelKey: 'palette.table',
    icon: <IconTable size={18} />,
    tipKey: 'palette.tableTip',
  },
  {
    type: 'graph',
    labelKey: 'palette.graph',
    icon: <IconGraph size={18} />,
    tipKey: 'palette.graphTip',
  },
  {
    type: 'material',
    labelKey: 'palette.material',
    icon: <IconMaterial size={18} />,
    tipKey: 'palette.materialTip',
  },
  {
    type: 'bind',
    labelKey: 'palette.bind',
    icon: <IconBind size={18} />,
    tipKey: 'palette.bindTip',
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
