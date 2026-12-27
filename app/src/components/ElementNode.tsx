import { useCallback, useEffect, useRef, useState } from 'react';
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
import type { RectMm } from '../snap';
import { normalizeRotation } from '../rotation';
import type { Rotation } from '../rotation';
import { fitText, MIN_FIT_FONT_MM } from '../lib/fitText';
import { useEditorFontFamily } from '../lib/editorFonts';
import { measureTextWidth } from '../lib/measureText';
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
  /** Clockwise rotation around the box centre (0/90/180/270). */
  rotation?: Rotation;
  text?: string;
  font_size_mm?: number;
  auto_font_size?: boolean;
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
  /** Called with the element id while it is dragged/resized, null afterwards. */
  onManipulate?: (id: string | null) => void;
  onContextMenu: (x: number, y: number, id: string | null) => void;
}

function round1(n: number): number {
  return Math.round(n * 10) / 10;
}

/**
 * Coalesce high-frequency patches into one `onChange` per animation frame.
 * `cancel` drops a pending patch (the end handler commits the final value).
 */
function useRafPatch(onChange: (id: string, patch: ElementPatch) => void) {
  const pending = useRef<{ id: string; patch: ElementPatch } | null>(null);
  const frame = useRef<number | null>(null);

  const cancel = useCallback(() => {
    if (frame.current !== null) cancelAnimationFrame(frame.current);
    frame.current = null;
    pending.current = null;
  }, []);

  const schedule = useCallback(
    (id: string, patch: ElementPatch) => {
      pending.current = { id, patch: { ...pending.current?.patch, ...patch } };
      if (frame.current !== null) return;
      frame.current = requestAnimationFrame(() => {
        frame.current = null;
        const next = pending.current;
        pending.current = null;
        if (next) onChange(next.id, next.patch);
      });
    },
    [onChange],
  );

  useEffect(() => cancel, [cancel]);

  return { schedule, cancel };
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
  onManipulate,
  onContextMenu,
}: Props) {
  const { t, lang } = useI18n();
  // During a transformer gesture the Konva node keeps its start width/height:
  // committing live document updates must not fight the node's scale.
  // During a transformer gesture the Konva node owns its live size and
  // rotation: committing those updates every frame would fight the gesture,
  // so the frozen values feed the props until the gesture ends.
  const [gesture, setGesture] = useState<{
    w: number;
    h: number;
    rotation: Rotation;
  } | null>(null);
  const wMm = gesture?.w ?? element.w_mm;
  const hMm = gesture?.h ?? element.h_mm;
  const w = wMm * BASE_PX_PER_MM;
  const h = hMm * BASE_PX_PER_MM;
  const rotation = gesture?.rotation ?? normalizeRotation(element.rotation);
  const snapping = snapGridMm > 0;
  const { schedule, cancel } = useRafPatch(onChange);
  // The printer renderer reads `font_path`; register that file with the
  // webview so the canvas shows the same face (imported fonts are not
  // installed in the OS and would otherwise fall back to another family).
  const editorFont = useEditorFontFamily(
    element.type === 'text' ? element.font_family : undefined,
    element.type === 'text' ? element.font_path : undefined,
  );

  /** Snap when enabled, otherwise keep the historical 0.1 mm rounding. */
  const quantize = (value: number, min: number, max = Number.POSITIVE_INFINITY): number =>
    snapping ? snapClamp(value, snapGridMm, min, max) : Math.max(min, round1(value));

  // The node origin is the box centre (offset = half the box), so rotation
  // turns the element in place and x/y stay the centre in label coordinates.
  // Live drag snapping clamps that centre through the box top-left corner.
  const dragBoundFunc = snapping
    ? function (this: Konva.Node, pos: Konva.Vector2d): Konva.Vector2d {
        const parent = this.getParent();
        if (!parent) return pos;
        const absolute = parent.getAbsoluteTransform();
        const local = absolute.copy().invert().point(pos);
        const x = snapClamp(
          local.x / BASE_PX_PER_MM - element.w_mm / 2,
          snapGridMm,
          0,
          Math.max(0, labelWidthMm - element.w_mm),
        );
        const y = snapClamp(
          local.y / BASE_PX_PER_MM - element.h_mm / 2,
          snapGridMm,
          0,
          Math.max(0, labelHeightMm - element.h_mm),
        );
        return absolute.point({
          x: (x + element.w_mm / 2) * BASE_PX_PER_MM,
          y: (y + element.h_mm / 2) * BASE_PX_PER_MM,
        });
      }
    : undefined;

  /** Current box rect in mm (unrotated box), quantized like the end handlers. */
  const liveRect = (node: Konva.Node): RectMm => {
    const wNow = (node.width() * node.scaleX()) / BASE_PX_PER_MM;
    const hNow = (node.height() * node.scaleY()) / BASE_PX_PER_MM;
    const xMm = node.x() / BASE_PX_PER_MM - wNow / 2;
    const yMm = node.y() / BASE_PX_PER_MM - hNow / 2;
    if (snapping) {
      return snapRectToBounds(
        { x: xMm, y: yMm, w: wNow, h: hNow },
        snapGridMm,
        { width: labelWidthMm, height: labelHeightMm },
      );
    }
    return {
      x: Math.max(0, round1(xMm)),
      y: Math.max(0, round1(yMm)),
      w: Math.max(1, round1(wNow)),
      h: Math.max(1, round1(hNow)),
    };
  };

  const centerFromEvent = (node: Konva.Node) => ({
    x_mm: quantize(
      node.x() / BASE_PX_PER_MM - element.w_mm / 2,
      0,
      snapping ? Math.max(0, labelWidthMm - element.w_mm) : Number.POSITIVE_INFINITY,
    ),
    y_mm: quantize(
      node.y() / BASE_PX_PER_MM - element.h_mm / 2,
      0,
      snapping ? Math.max(0, labelHeightMm - element.h_mm) : Number.POSITIVE_INFINITY,
    ),
  });

  const common = {
    id: element.id,
    name: 'label-element',
    x: (element.x_mm + wMm / 2) * BASE_PX_PER_MM,
    y: (element.y_mm + hMm / 2) * BASE_PX_PER_MM,
    offsetX: w / 2,
    offsetY: h / 2,
    rotation,
    draggable: !locked,
    dragBoundFunc,
    onMouseDown: (e: Konva.KonvaEventObject<MouseEvent>) =>
      onSelect(element.id, e.evt.shiftKey || e.evt.ctrlKey || e.evt.metaKey),
    onTap: () => onSelect(element.id),
    onDragStart: () => {
      onSelect(element.id);
      onManipulate?.(element.id);
    },
    onDragMove: (e: Konva.KonvaEventObject<DragEvent>) => {
      schedule(element.id, centerFromEvent(e.target));
    },
    onDragEnd: (e: Konva.KonvaEventObject<DragEvent>) => {
      cancel();
      onChange(element.id, centerFromEvent(e.target));
      onManipulate?.(null);
    },
    onTransformStart: () => {
      setGesture({
        w: element.w_mm,
        h: element.h_mm,
        rotation: normalizeRotation(element.rotation),
      });
      onSelect(element.id);
      onManipulate?.(element.id);
    },
    onTransform: (e: Konva.KonvaEventObject<Event>) => {
      const rect = liveRect(e.target);
      schedule(element.id, {
        x_mm: rect.x,
        y_mm: rect.y,
        w_mm: rect.w,
        h_mm: rect.h,
      });
    },
    onTransformEnd: (e: Konva.KonvaEventObject<Event>) => {
      const node = e.target;
      const rect = liveRect(node);
      const finalRotation = normalizeRotation(node.rotation());
      node.scaleX(1);
      node.scaleY(1);
      node.rotation(finalRotation);
      setGesture(null);
      cancel();
      onChange(element.id, {
        x_mm: rect.x,
        y_mm: rect.y,
        w_mm: rect.w,
        h_mm: rect.h,
        rotation: finalRotation,
      });
      onManipulate?.(null);
    },
    onContextMenu: (e: Konva.KonvaEventObject<MouseEvent>) => {
      e.evt.preventDefault();
      // Keep the stage's empty-canvas handler out of it.
      e.cancelBubble = true;
      onSelect(element.id);
      onContextMenu(e.evt.clientX, e.evt.clientY, element.id);
    },
  };

  if (element.type === 'text') {
    const family = fontFamilyCss(editorFont.family, lang);
    const resolved = resolveTemplate(element.text, values);
    let display = resolved;
    let sizeMm = element.font_size_mm;
    if (element.auto_font_size) {
      const fit = fitText(resolved, element.w_mm, element.h_mm, {
        maxSize: element.font_size_mm,
        minSize: MIN_FIT_FONT_MM,
        measure: (line, size) =>
          measureTextWidth(line, size * BASE_PX_PER_MM, family) / BASE_PX_PER_MM,
      });
      display = fit.lines.join('\n');
      sizeMm = fit.size;
    }
    return (
      <KonvaText
        key={editorFont.ready ? 'font-ready' : 'font-loading'}
        {...common}
        width={w}
        height={h}
        text={display}
        fontSize={sizeMm * BASE_PX_PER_MM}
        fontFamily={family}
        fill={INK}
        align={element.align}
        verticalAlign="top"
        wrap={element.auto_font_size ? 'none' : 'word'}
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
          offsetX={Number(common.offsetX)}
          offsetY={Number(common.offsetY)}
          rotation={Number(common.rotation)}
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
