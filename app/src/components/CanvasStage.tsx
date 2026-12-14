import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import Konva from 'konva';
import { Group, Layer, Line, Rect, Stage, Text, Transformer } from 'react-konva';
import type { LabelDocument } from '../types';
import { BASE_PX_PER_MM, CSS_PX_PER_MM } from '../constants';
import { MM_PER_INCH } from '../document';
import { isElementHidden, isElementLocked } from '../editorState';
import type { EditorStateMap } from '../editorState';
import { useT } from '../i18n';
import { ElementNode } from './ElementNode';
import type { ElementPatch } from './ElementNode';
import { CalibrationDialog } from './CalibrationDialog';

export interface CanvasStageHandle {
  exportPng: (dpi: number) => string | null;
  /** Viewport coordinates of an element's box, for keyboard-opened menus. */
  contextAnchor: (id: string) => { x: number; y: number } | null;
}

interface Props {
  doc: LabelDocument;
  /** Every selected element, primary last. */
  selectedIds: string[];
  editorState: EditorStateMap;
  zoom: number;
  /** Absolute 1:1 zoom model instead of fit-relative. */
  actualSize: boolean;
  /** Calibration multiplier for the actual-size model (1 = 96/25.4 px/mm). */
  calibration: number;
  onZoomChange: (zoom: number) => void;
  onActualSizeChange: (actualSize: boolean) => void;
  onCalibrationChange: (factor: number) => void;
  onSelect: (id: string | null, additive?: boolean) => void;
  onChangeElement: (id: string, patch: ElementPatch) => void;
  /** Right click: viewport position and the element under it (null = canvas). */
  onContextMenu: (x: number, y: number, id: string | null) => void;
}

const PAD = 64;
const MAX_FIT = 40;

export const CanvasStage = forwardRef<CanvasStageHandle, Props>(function CanvasStage(
  {
    doc,
    selectedIds,
    editorState,
    zoom,
    actualSize,
    calibration,
    onZoomChange,
    onActualSizeChange,
    onCalibrationChange,
    onSelect,
    onChangeElement,
    onContextMenu,
  },
  ref,
) {
  const containerRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<Konva.Stage>(null);
  const groupRef = useRef<Konva.Group>(null);
  const gridLayerRef = useRef<Konva.Layer>(null);
  const overlayLayerRef = useRef<Konva.Layer>(null);
  const trRef = useRef<Konva.Transformer>(null);
  const t = useT();
  const [calibrationOpen, setCalibrationOpen] = useState(false);

  const [size, setSize] = useState({ w: 900, h: 600 });

  useLayoutEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0].contentRect;
      setSize({ w: Math.max(120, r.width), h: Math.max(120, r.height) });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const fit = Math.max(
    0.5,
    Math.min(
      MAX_FIT,
      (size.w - PAD * 2) / doc.width_mm,
      (size.h - PAD * 2) / doc.height_mm,
    ),
  );
  // Fit-relative or absolute (96/25.4 CSS px per mm, calibrated); the zoom
  // slider stays a multiplier in both modes, so 100% is exactly 1:1 when
  // actual size is on.
  const pxPerMm = (actualSize ? CSS_PX_PER_MM * calibration : fit) * zoom;
  const scale = pxPerMm / BASE_PX_PER_MM;
  const labelW = doc.width_mm * pxPerMm;
  const labelH = doc.height_mm * pxPerMm;
  const ox = (size.w - labelW) / 2;
  const oy = (size.h - labelH) / 2;

  const selected = doc.elements.find((e) => e.id === selectedIds[selectedIds.length - 1]) ?? null;

  useEffect(() => {
    const tr = trRef.current;
    const stage = stageRef.current;
    if (!tr || !stage) return;
    const nodes = selectedIds.flatMap((id) => {
      if (isElementHidden(editorState, id) || isElementLocked(editorState, id)) return [];
      const node = stage.find('.label-element').find((n) => n.id() === id);
      return node ? [node] : [];
    });
    tr.nodes(nodes);
    tr.getLayer()?.batchDraw();
  }, [selectedIds, doc.elements, pxPerMm, editorState]);

  useImperativeHandle(
    ref,
    () => ({
      contextAnchor: (id: string): { x: number; y: number } | null => {
        const stage = stageRef.current;
        const container = containerRef.current;
        const node = stage?.find('.label-element').find((n) => n.id() === id);
        if (!stage || !container || !node) return null;
        const rect = container.getBoundingClientRect();
        const box = node.getClientRect();
        return { x: rect.left + box.x + box.width / 2, y: rect.top + box.y };
      },
      exportPng: (dpi: number): string | null => {
        const stage = stageRef.current;
        const group = groupRef.current;
        const grid = gridLayerRef.current;
        const overlay = overlayLayerRef.current;
        if (!stage || !group || !grid || !overlay) return null;

        const saved = {
          x: group.x(),
          y: group.y(),
          sx: group.scaleX(),
          sy: group.scaleY(),
          w: stage.width(),
          h: stage.height(),
        };
        const targetPxPerMm = dpi / MM_PER_INCH;
        const s = targetPxPerMm / BASE_PX_PER_MM;
        const W = Math.max(1, Math.round(doc.width_mm * targetPxPerMm));
        const H = Math.max(1, Math.round(doc.height_mm * targetPxPerMm));

        grid.visible(false);
        overlay.visible(false);
        group.position({ x: 0, y: 0 });
        group.scale({ x: s, y: s });
        stage.size({ width: W, height: H });

        const bg = new Konva.Rect({
          x: 0,
          y: 0,
          width: doc.width_mm * BASE_PX_PER_MM,
          height: doc.height_mm * BASE_PX_PER_MM,
          fill: '#ffffff',
          listening: false,
        });
        group.add(bg);
        bg.moveToBottom();

        let url: string | null = null;
        try {
          stage.draw();
          url = stage.toDataURL({ pixelRatio: 1, mimeType: 'image/png' });
        } catch {
          url = null;
        } finally {
          bg.destroy();
          grid.visible(true);
          overlay.visible(true);
          group.position({ x: saved.x, y: saved.y });
          group.scale({ x: saved.sx, y: saved.sy });
          stage.size({ width: saved.w, height: saved.h });
          stage.draw();
        }
        return url;
      },
    }),
    [doc.width_mm, doc.height_mm],
  );

  const minorStep = pxPerMm >= 6 ? 1 : 5;
  const vLines: number[] = [];
  for (let mm = 0; mm <= doc.width_mm + 0.001; mm += minorStep) vLines.push(mm);
  const hLines: number[] = [];
  for (let mm = 0; mm <= doc.height_mm + 0.001; mm += minorStep) hLines.push(mm);

  return (
    <div className="canvas-area" ref={containerRef}>
      <Stage
        ref={stageRef}
        width={size.w}
        height={size.h}
        onMouseDown={(e) => {
          if (e.target === e.target.getStage()) onSelect(null);
        }}
        onTouchStart={(e) => {
          if (e.target === e.target.getStage()) onSelect(null);
        }}
        onContextMenu={(e) => {
          e.evt.preventDefault();
          // Elements cancel bubbling and open their own menu.
          if (e.target === e.target.getStage()) {
            onContextMenu(e.evt.clientX, e.evt.clientY, null);
          }
        }}
      >
        <Layer ref={gridLayerRef} listening={false}>
          <Rect
            x={ox}
            y={oy}
            width={labelW}
            height={labelH}
            fill="#ffffff"
            cornerRadius={1}
            shadowColor="#000000"
            shadowBlur={28}
            shadowOpacity={0.45}
            shadowOffsetY={8}
          />
          <Group clipX={ox} clipY={oy} clipWidth={labelW} clipHeight={labelH}>
            {vLines.map((mm) => {
              const major = Math.abs(mm % 5) < 0.001;
              return (
                <Line
                  key={`v${mm}`}
                  points={[ox + mm * pxPerMm, oy, ox + mm * pxPerMm, oy + labelH]}
                  stroke={major ? 'rgba(17,24,39,0.20)' : 'rgba(17,24,39,0.08)'}
                  strokeWidth={1}
                />
              );
            })}
            {hLines.map((mm) => {
              const major = Math.abs(mm % 5) < 0.001;
              return (
                <Line
                  key={`h${mm}`}
                  points={[ox, oy + mm * pxPerMm, ox + labelW, oy + mm * pxPerMm]}
                  stroke={major ? 'rgba(17,24,39,0.20)' : 'rgba(17,24,39,0.08)'}
                  strokeWidth={1}
                />
              );
            })}
          </Group>
          <Rect
            x={ox}
            y={oy}
            width={labelW}
            height={labelH}
            stroke="rgba(255,255,255,0.35)"
            strokeWidth={1}
            cornerRadius={1}
          />
          <Text
            x={ox}
            y={oy - 22}
            text={`${doc.width_mm} × ${doc.height_mm} mm · ${doc.dpi} dpi`}
            fontSize={11}
            fontFamily="system-ui, sans-serif"
            fill="#8a93a6"
          />
        </Layer>

        <Layer>
          <Group ref={groupRef} x={ox} y={oy} scaleX={scale} scaleY={scale}>
            {doc.elements.map((el) =>
              isElementHidden(editorState, el.id) ? null : (
                <ElementNode
                  key={el.id}
                  element={el}
                  values={doc.values}
                  locked={isElementLocked(editorState, el.id)}
                  onSelect={onSelect}
                  onChange={onChangeElement}
                  onContextMenu={onContextMenu}
                />
              ),
            )}
          </Group>
        </Layer>

        <Layer ref={overlayLayerRef}>
          <Transformer
            ref={trRef}
            rotateEnabled={false}
            flipEnabled={false}
            keepRatio={selected?.type === 'qr' || selected?.type === 'datamatrix'}
            borderStroke="#ffc53d"
            borderStrokeWidth={1.5}
            anchorStroke="#ffc53d"
            anchorFill="#14171d"
            anchorSize={8}
            anchorCornerRadius={2}
            padding={2}
            boundBoxFunc={(oldBox, newBox) =>
              newBox.width < BASE_PX_PER_MM || newBox.height < BASE_PX_PER_MM ? oldBox : newBox
            }
          />
        </Layer>
      </Stage>

      {doc.elements.length === 0 && (
        <div className="canvas-hint">{t('canvas.empty')}</div>
      )}

      <div className="zoom-bar">
        <button
          type="button"
          className="icon-btn"
          title={t('canvas.zoomOut')}
          onClick={() =>
            onZoomChange(Math.max(0.25, Math.round((zoom / 1.25) * 100) / 100))
          }
        >
          −
        </button>
        <input
          type="range"
          min={0.25}
          max={4}
          step={0.05}
          value={zoom}
          aria-label={t('canvas.zoom')}
          onChange={(e) => onZoomChange(Number(e.target.value))}
        />
        <button
          type="button"
          className="icon-btn"
          title={t('canvas.zoomIn')}
          onClick={() => onZoomChange(Math.min(4, Math.round(zoom * 1.25 * 100) / 100))}
        >
          +
        </button>
        <button
          type="button"
          className="zoom-fit"
          onClick={() => {
            if (actualSize) onActualSizeChange(false);
            onZoomChange(1);
          }}
          title={t('canvas.fit')}
        >
          {t('canvas.fit')}
        </button>
        <button
          type="button"
          className={actualSize ? 'zoom-fit active' : 'zoom-fit'}
          aria-pressed={actualSize}
          onClick={() => {
            onActualSizeChange(!actualSize);
            onZoomChange(1);
          }}
          title={t('canvas.actualSizeHint')}
        >
          {t('canvas.actualSize')}
        </button>
        {actualSize && (
          <button
            type="button"
            className="zoom-fit"
            onClick={() => setCalibrationOpen(true)}
            title={t('canvas.calibrateHint')}
          >
            {t('canvas.calibrate')}
          </button>
        )}
        <span className="zoom-readout">
          {actualSize && zoom === 1 ? `${t('canvas.oneToOne')} · ` : ''}
          {Math.round(zoom * 100)}% · {pxPerMm.toFixed(1)} px/mm
        </span>
      </div>

      <CalibrationDialog
        open={calibrationOpen}
        factor={calibration}
        onChange={onCalibrationChange}
        onClose={() => setCalibrationOpen(false)}
      />
    </div>
  );
});
