import { Group, Image as KonvaImage, Line, Rect, Text as KonvaText } from 'react-konva';
import type Konva from 'konva';
import type { GraphKind, LabelElement, QrEc, TextAlign } from '../types';
import { resolveTemplate, resolvedValue } from '../document';
import { BASE_PX_PER_MM } from '../constants';
import { defaultFontStack, fontFamilyCss } from '../fonts';
import { useI18n } from '../i18n';
import type { Lang, Translate } from '../i18n';
import { useCodePreview } from '../hooks/useCodePreview';
import { blankImageSrc, useHtmlImage } from '../hooks/useHtmlImage';
import { snapClamp, snapRectToBounds } from '../snap';
import {
  formatDateText,
  parseGraphPoints,
  serialText,
  tableDimensions,
} from '../lib/elementText';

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
  format?: string;
  value_key?: string;
  start?: number;
  step?: number;
  pad?: number;
  prefix?: string;
  suffix?: string;
  cells?: string[][];
  border?: boolean;
  kind?: GraphKind;
  points?: string;
  material?: string;
  fill?: boolean;
  radius_mm?: number;
  key?: string;
}

interface Props {
  element: LabelElement;
  values: Record<string, string>;
  locked?: boolean;
  /** Grid in mm for move/resize snapping; 0 disables snapping. */
  snapGridMm: number;
  /** Label bounds in mm, so snapped elements stay on the label. */
  labelWidthMm: number;
  labelHeightMm: number;
  onSelect: (id: string, additive?: boolean) => void;
  onChange: (id: string, patch: ElementPatch) => void;
  onContextMenu: (x: number, y: number, id: string | null) => void;
}

function round1(n: number): number {
  return Math.round(n * 10) / 10;
}

/** Ink colour used by every element preview. */
const INK = '#111827';

export function ElementNode({
  element,
  values,
  locked = false,
  snapGridMm,
  labelWidthMm,
  labelHeightMm,
  onSelect,
  onChange,
  onContextMenu,
}: Props) {
  const { t, lang } = useI18n();
  const w = element.w_mm * BASE_PX_PER_MM;
  const h = element.h_mm * BASE_PX_PER_MM;
  const snapping = snapGridMm > 0;

  /** Snap when enabled, otherwise keep the historical 0.1 mm rounding. */
  const quantize = (value: number, min: number, max = Number.POSITIVE_INFINITY): number =>
    snapping ? snapClamp(value, snapGridMm, min, max) : Math.max(min, round1(value));

  // Live drag snapping: the node position is snapped in label space and
  // clamped to the label, so every proxy-dragged node obeys the same grid.
  const dragBoundFunc = snapping
    ? function (this: Konva.Node, pos: Konva.Vector2d): Konva.Vector2d {
        const parent = this.getParent();
        if (!parent) return pos;
        const absolute = parent.getAbsoluteTransform();
        const local = absolute.copy().invert().point(pos);
        const x = snapClamp(
          local.x / BASE_PX_PER_MM,
          snapGridMm,
          0,
          Math.max(0, labelWidthMm - element.w_mm),
        );
        const y = snapClamp(
          local.y / BASE_PX_PER_MM,
          snapGridMm,
          0,
          Math.max(0, labelHeightMm - element.h_mm),
        );
        return absolute.point({ x: x * BASE_PX_PER_MM, y: y * BASE_PX_PER_MM });
      }
    : undefined;

  const common = {
    id: element.id,
    name: 'label-element',
    x: element.x_mm * BASE_PX_PER_MM,
    y: element.y_mm * BASE_PX_PER_MM,
    draggable: !locked,
    dragBoundFunc,
    onMouseDown: (e: Konva.KonvaEventObject<MouseEvent>) =>
      onSelect(element.id, e.evt.shiftKey || e.evt.ctrlKey || e.evt.metaKey),
    onTap: () => onSelect(element.id),
    onDragStart: () => onSelect(element.id),
    onContextMenu: (e: Konva.KonvaEventObject<MouseEvent>) => {
      e.evt.preventDefault();
      // Keep the stage's empty-canvas handler out of it.
      e.cancelBubble = true;
      onSelect(element.id);
      onContextMenu(e.evt.clientX, e.evt.clientY, element.id);
    },
    onDragEnd: (e: Konva.KonvaEventObject<DragEvent>) => {
      onChange(element.id, {
        x_mm: quantize(
          e.target.x() / BASE_PX_PER_MM,
          0,
          snapping ? Math.max(0, labelWidthMm - element.w_mm) : Number.POSITIVE_INFINITY,
        ),
        y_mm: quantize(
          e.target.y() / BASE_PX_PER_MM,
          0,
          snapping ? Math.max(0, labelHeightMm - element.h_mm) : Number.POSITIVE_INFINITY,
        ),
      });
    },
    onTransformEnd: (e: Konva.KonvaEventObject<Event>) => {
      const node = e.target;
      const sx = node.scaleX();
      const sy = node.scaleY();
      node.scaleX(1);
      node.scaleY(1);
      const xMm = node.x() / BASE_PX_PER_MM;
      const yMm = node.y() / BASE_PX_PER_MM;
      const wMm = (node.width() * sx) / BASE_PX_PER_MM;
      const hMm = (node.height() * sy) / BASE_PX_PER_MM;
      if (snapping) {
        const rect = snapRectToBounds(
          { x: xMm, y: yMm, w: wMm, h: hMm },
          snapGridMm,
          { width: labelWidthMm, height: labelHeightMm },
        );
        onChange(element.id, { x_mm: rect.x, y_mm: rect.y, w_mm: rect.w, h_mm: rect.h });
      } else {
        onChange(element.id, {
          x_mm: Math.max(0, round1(xMm)),
          y_mm: Math.max(0, round1(yMm)),
          w_mm: Math.max(1, round1(wMm)),
          h_mm: Math.max(1, round1(hMm)),
        });
      }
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
        fill={INK}
        align={element.align}
        verticalAlign="top"
        wrap="word"
        lineHeight={1.15}
      />
    );
  }

  if (element.type === 'date') {
    const source = element.value_key ? resolvedValue(values, element.value_key) : undefined;
    return (
      <KonvaText
        {...common}
        width={w}
        height={h}
        text={formatDateText(element.format, source)}
        fontSize={element.font_size_mm * BASE_PX_PER_MM}
        fontFamily={fontFamilyCss(undefined, lang)}
        fill={INK}
        align={element.align}
        verticalAlign="top"
        wrap="word"
        lineHeight={1.15}
      />
    );
  }

  if (element.type === 'serial') {
    return (
      <KonvaText
        {...common}
        width={w}
        height={h}
        text={serialText(element)}
        fontSize={element.font_size_mm * BASE_PX_PER_MM}
        fontFamily={fontFamilyCss(undefined, lang)}
        fill={INK}
        align={element.align}
        verticalAlign="top"
        wrap="word"
        lineHeight={1.15}
      />
    );
  }

  if (element.type === 'bind') {
    return (
      <KonvaText
        {...common}
        width={w}
        height={h}
        text={element.key ? (resolvedValue(values, element.key) ?? '') : ''}
        fontSize={element.font_size_mm * BASE_PX_PER_MM}
        fontFamily={fontFamilyCss(undefined, lang)}
        fill={INK}
        align={element.align}
        verticalAlign="top"
        wrap="word"
        lineHeight={1.15}
      />
    );
  }

  if (element.type === 'table') {
    const { rows, cols } = tableDimensions(element.cells);
    const cellW = w / Math.max(1, cols);
    const cellH = h / Math.max(1, rows);
    const pad = Math.min(3, cellW / 4, cellH / 4);
    return (
      <Group {...common} width={w} height={h}>
        {element.border &&
          Array.from({ length: rows + 1 }, (_, r) => (
            <Line key={`r${r}`} points={[0, r * cellH, w, r * cellH]} stroke={INK} strokeWidth={1} />
          ))}
        {element.border &&
          Array.from({ length: cols + 1 }, (_, c) => (
            <Line key={`c${c}`} points={[c * cellW, 0, c * cellW, h]} stroke={INK} strokeWidth={1} />
          ))}
        {element.cells.map((row, r) =>
          row.map((cell, c) =>
            cell ? (
              <KonvaText
                key={`${r}-${c}`}
                x={c * cellW + pad}
                y={r * cellH + pad}
                width={Math.max(1, cellW - pad * 2)}
                height={Math.max(1, cellH - pad * 2)}
                text={resolveTemplate(cell, values)}
                fontSize={Math.min(
                  element.font_size_mm * BASE_PX_PER_MM,
                  Math.max(1, cellH - pad * 2),
                )}
                fontFamily={defaultFontStack(lang)}
                fill={INK}
                verticalAlign="top"
                wrap="word"
                lineHeight={1.1}
              />
            ) : null,
          ),
        )}
      </Group>
    );
  }

  if (element.type === 'graph') {
    const parsed = parseGraphPoints(element.points);
    const max = Math.max(0, ...parsed.values);
    const slot = w / Math.max(1, parsed.values.length);
    const scale = max > 0 ? h / max : 0;
    return (
      <Group {...common} width={w} height={h}>
        <Line points={[0, h - 1, w, h - 1]} stroke={INK} strokeWidth={1} />
        {element.kind === 'bar'
          ? parsed.values.map((value, i) => {
              const barH = Math.max(0, value) * scale;
              return (
                <Rect
                  key={i}
                  x={i * slot + slot * 0.1}
                  y={h - barH}
                  width={Math.max(1, slot * 0.8)}
                  height={barH}
                  fill={INK}
                />
              );
            })
          : parsed.values.length > 0 && (
              <Line
                points={parsed.values.flatMap((value, i) => [
                  slot * (i + 0.5),
                  h - Math.max(0, value) * scale,
                ])}
                stroke={INK}
                strokeWidth={2}
                lineJoin="round"
              />
            )}
        {parsed.error && (
          <KonvaText
            width={w}
            height={h}
            text={parsed.error}
            fontSize={9}
            fontFamily={defaultFontStack(lang)}
            fill="#b45309"
            align="center"
            verticalAlign="middle"
            wrap="word"
            listening={false}
          />
        )}
      </Group>
    );
  }

  if (element.type === 'material') {
    const radius = Math.min(element.radius_mm * BASE_PX_PER_MM, w / 2, h / 2);
    return (
      <Group {...common} width={w} height={h}>
        <Rect
          width={w}
          height={h}
          cornerRadius={radius}
          fill={element.fill ? INK : undefined}
          stroke={element.fill ? undefined : INK}
          strokeWidth={1.5}
        />
        {!element.fill && (
          <KonvaText
            width={w}
            height={h}
            text={resolveTemplate(element.material, values)}
            fontSize={element.font_size_mm * BASE_PX_PER_MM}
            fontFamily={defaultFontStack(lang)}
            fill={INK}
            align="center"
            verticalAlign="middle"
            wrap="word"
          />
        )}
      </Group>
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
