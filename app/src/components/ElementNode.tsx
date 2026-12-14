import { Image as KonvaImage, Text as KonvaText } from 'react-konva';
import type Konva from 'konva';
import type { LabelElement, TextAlign, QrEc } from '../types';
import { resolveTemplate } from '../document';
import { BASE_PX_PER_MM } from '../constants';
import { defaultFontStack, fontFamilyCss } from '../fonts';
import { useI18n } from '../i18n';
import type { Lang, Translate } from '../i18n';
import { useCodePreview } from '../hooks/useCodePreview';
import { blankImageSrc, useHtmlImage } from '../hooks/useHtmlImage';

export interface ElementPatch {
  x_mm?: number;
  y_mm?: number;
  w_mm?: number;
  h_mm?: number;
  text?: string;
  font_size_mm?: number;
  font_family?: string;
  font_path?: string;
  align?: TextAlign;
  data?: string;
  ec?: QrEc;
  sym?: string;
  path?: string;
}

interface Props {
  element: LabelElement;
  values: Record<string, string>;
  locked?: boolean;
  onSelect: (id: string) => void;
  onChange: (id: string, patch: ElementPatch) => void;
}

function round1(n: number): number {
  return Math.round(n * 10) / 10;
}

export function ElementNode({ element, values, locked = false, onSelect, onChange }: Props) {
  const { t, lang } = useI18n();
  const w = element.w_mm * BASE_PX_PER_MM;
  const h = element.h_mm * BASE_PX_PER_MM;

  const common = {
    id: element.id,
    name: 'label-element',
    x: element.x_mm * BASE_PX_PER_MM,
    y: element.y_mm * BASE_PX_PER_MM,
    draggable: !locked,
    onMouseDown: () => onSelect(element.id),
    onTap: () => onSelect(element.id),
    onDragStart: () => onSelect(element.id),
    onDragEnd: (e: Konva.KonvaEventObject<DragEvent>) => {
      onChange(element.id, {
        x_mm: Math.max(0, round1(e.target.x() / BASE_PX_PER_MM)),
        y_mm: Math.max(0, round1(e.target.y() / BASE_PX_PER_MM)),
      });
    },
    onTransformEnd: (e: Konva.KonvaEventObject<Event>) => {
      const node = e.target;
      const sx = node.scaleX();
      const sy = node.scaleY();
      node.scaleX(1);
      node.scaleY(1);
      onChange(element.id, {
        x_mm: Math.max(0, round1(node.x() / BASE_PX_PER_MM)),
        y_mm: Math.max(0, round1(node.y() / BASE_PX_PER_MM)),
        w_mm: Math.max(1, round1((node.width() * sx) / BASE_PX_PER_MM)),
        h_mm: Math.max(1, round1((node.height() * sy) / BASE_PX_PER_MM)),
      });
    },
  };

  if (element.type === 'text') {
    return (
      <KonvaText
        {...common}
        width={w}
        height={h}
        text={resolveTemplate(element.text, values)}
        fontSize={element.font_size_mm * BASE_PX_PER_MM}
        fontFamily={fontFamilyCss(element.font_family, lang)}
        fill="#111827"
        align={element.align}
        verticalAlign="top"
        wrap="word"
        lineHeight={1.15}
      />
    );
  }

  return (
    <CodeOrImageNode
      element={element}
      values={values}
      common={common}
      w={w}
      h={h}
      t={t}
      lang={lang}
    />
  );
}

interface InnerProps {
  element: LabelElement;
  values: Record<string, string>;
  common: Record<string, unknown>;
  w: number;
  h: number;
  t: Translate;
  lang: Lang;
}

function CodeOrImageNode({ element, values, common, w, h, t, lang }: InnerProps) {
  const isImage = element.type === 'image';
  const preview = useCodePreview(element, values);
  const src = isImage
    ? (element as { path: string }).path || blankImageSrc()
    : preview.src ?? blankImageSrc();
  const image = useHtmlImage(src);

  let overlay: string | null = null;
  let overlayColor = '#94a3b8';
  if (isImage && !(element as { path: string }).path) {
    overlay = t('element.chooseImage');
  } else if (!isImage) {
    if (preview.empty) overlay = t('element.noData');
    else if (preview.error) {
      overlay = preview.error;
      overlayColor = '#b45309';
    } else if (!preview.src) overlay = t('element.rendering');
  }

  return (
    <>
      <KonvaImage
        {...common}
        image={image ?? undefined}
        width={w}
        height={h}
        perfectDrawEnabled={false}
      />
      {overlay && (
        <KonvaText
          x={Number(common.x)}
          y={Number(common.y)}
          width={w}
          height={h}
          text={overlay}
          fontSize={10}
          fontFamily={defaultFontStack(lang)}
          fill={overlayColor}
          align="center"
          verticalAlign="middle"
          wrap="word"
          listening={false}
        />
      )}
    </>
  );
}
