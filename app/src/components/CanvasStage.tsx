import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import Konva from 'konva';
import { Group, Layer, Line, Rect, Shape, Stage, Text, Transformer } from 'react-konva';
import type { LabelDocument } from '../types';
import { BASE_PX_PER_MM, CSS_PX_PER_MM } from '../constants';
import { MM_PER_INCH } from '../document';
import { isElementHidden, isElementLocked } from '../editorState';
import type { EditorStateMap } from '../editorState';
import { useT } from '../i18n';
import { paperPreview } from '../paper';
import type { PaperForm } from '../paper';
import {
  BLEED_HATCH_SPACING_MM,
  bleedHatchSegments,
  overflowGuides,
  safeMarginRect,
} from '../safeArea';
import { SNAP_GRID_OPTIONS_MM, snapRectToBounds } from '../snap';
import type { SnapSettings } from '../snap';
import { nextRotation, normalizeRotation, quarterTurn } from '../rotation';
import type { Rotation } from '../rotation';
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
  /** Paper form of the loaded roll; drives the editor-only preview decoration. */
  paperType: PaperForm;
  /** Widest printable width of the selected model, in mm. */
  printableWidthMm: number;
  /** Clockwise print rotation of the document (0/90/180/270). */
  printRotation: number;
  /** Show the printable-area and safe-margin guides (preview only). */
  safeArea: boolean;
  /** Margin between the label edge and the safe area, in mm. */
  safeMarginMm: number;
  onSafeAreaChange: (enabled: boolean) => void;
  /** Simulate the rounded label cut over the design (preview only). */
  cutPreview: boolean;
  /** Corner radius of the simulated cut, in mm. */
  cutRadiusMm: number;
  onCutPreviewChange: (enabled: boolean) => void;
  onCutRadiusChange: (radiusMm: number) => void;
  snap: SnapSettings;
  onSnapChange: (snap: SnapSettings) => void;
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
/** Transformer padding in stage px; the bounding box is inset by this. */
const TR_PADDING = 2;

/** Checkerboard pattern for the transparent-paper preview (8 px squares). */
function makeCheckerPattern(): HTMLCanvasElement {
  const tile = 16;
  const canvas = document.createElement('canvas');
  canvas.width = tile;
  canvas.height = tile;
  const ctx = canvas.getContext('2d');
  if (ctx) {
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, tile, tile);
    ctx.fillStyle = '#d6dbe3';
    ctx.fillRect(0, 0, tile / 2, tile / 2);
    ctx.fillRect(tile / 2, tile / 2, tile / 2, tile / 2);
  }
  return canvas;
}

export const CanvasStage = forwardRef<CanvasStageHandle, Props>(function CanvasStage(
  {
    doc,
    selectedIds,
    editorState,
    zoom,
    actualSize,
    calibration,
    paperType,
    printableWidthMm,
    printRotation,
    safeArea,
    safeMarginMm,
    onSafeAreaChange,
    cutPreview,
    cutRadiusMm,
    onCutPreviewChange,
    onCutRadiusChange,
    snap,
    onSnapChange,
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
  // Wrapper group that turns the whole label view (never the document).
  const viewGroupRef = useRef<Konva.Group>(null);
  const paperLayerRef = useRef<Konva.Layer>(null);
  const gridLayerRef = useRef<Konva.Layer>(null);
  const overlayLayerRef = useRef<Konva.Layer>(null);
  const trRef = useRef<Konva.Transformer>(null);
  const t = useT();
  const [calibrationOpen, setCalibrationOpen] = useState(false);
  // View-only rotation of the canvas, cycled from the zoom bar (0/90/180/270).
  const [viewRotation, setViewRotation] = useState<Rotation>(0);
  const paper = paperPreview(paperType);
  const checkerPattern = useMemo(
    () => (paper.background === 'checkerboard' ? makeCheckerPattern() : null),
    [paper.background],
  );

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
      // A quarter turn shows the label sideways, so fit the swapped size.
      (size.w - PAD * 2) /
        (viewRotation === 90 || viewRotation === 270 ? doc.height_mm : doc.width_mm),
      (size.h - PAD * 2) /
        (viewRotation === 90 || viewRotation === 270 ? doc.width_mm : doc.height_mm),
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
  // Safe-area guides (preview only): the margin rectangle inside the label
  // and the strip beyond the print head when the paper is wider than it.
  const safeMargin = safeArea
    ? safeMarginRect(doc.width_mm, doc.height_mm, safeMarginMm)
    : null;
  // The head spans the short side: a quarter-turn print rotation swaps which
  // document axis is checked (and which edge the not-printable strip marks).
  const printTurned = normalizeRotation(printRotation) % 180 !== 0;
  const acrossMm = printTurned ? doc.height_mm : doc.width_mm;
  const overflowMm = Math.max(0, acrossMm - printableWidthMm);
  // Bleed band (paper minus safe area) hatch lines and the parts of visible
  // elements that fall outside the paper. Both are cheap enough to recompute
  // per render and stay in label millimetres.
  const bleedHatch = safeArea
    ? bleedHatchSegments(doc.width_mm, doc.height_mm, safeMargin, BLEED_HATCH_SPACING_MM)
    : [];
  const overflow = safeArea
    ? overflowGuides(
        doc.width_mm,
        doc.height_mm,
        doc.elements.filter((el) => !isElementHidden(editorState, el.id)),
      )
    : [];
  // Rotated elements have an axis-aligned transformer box that no longer
  // matches their unrotated box: skip grid snapping for those selections so
  // the snap mapping cannot distort the rotation/resize.
  const rotatedSelected = doc.elements.some(
    (el) => selectedIds.includes(el.id) && normalizeRotation(el.rotation) !== 0,
  );
  // Simulated die-cut corner radius, clamped to half the label's short side.
  const cutRadiusPx =
    Math.min(cutRadiusMm, doc.width_mm / 2, doc.height_mm / 2) * pxPerMm;

  // View rotation turns the whole label view around its centre. The paper,
  // grid and element layers share the same transform, so what you see stays
  // aligned; the document itself is never touched.
  const viewCx = ox + labelW / 2;
  const viewCy = oy + labelH / 2;
  const { cos: viewCos, sin: viewSin } = quarterTurn(viewRotation);
  const viewTransform = {
    x: viewCx,
    y: viewCy,
    offsetX: viewCx,
    offsetY: viewCy,
    rotation: viewRotation,
  };
  /** Stage point → label millimetres (undoes the view rotation). */
  const stageToLabelMm = (point: { x: number; y: number }) => {
    const dx = point.x - viewCx;
    const dy = point.y - viewCy;
    const rx = viewCx + dx * viewCos + dy * viewSin;
    const ry = viewCy - dx * viewSin + dy * viewCos;
    return { x: (rx - ox) / pxPerMm, y: (ry - oy) / pxPerMm };
  };
  /** Label millimetres → stage point (applies the view rotation). */
  const labelMmToStage = (point: { x: number; y: number }) => {
    const dx = ox + point.x * pxPerMm - viewCx;
    const dy = oy + point.y * pxPerMm - viewCy;
    return {
      x: viewCx + dx * viewCos - dy * viewSin,
      y: viewCy + dx * viewSin + dy * viewCos,
    };
  };
  /** Axis-aligned bounds of mapped corners. */
  const boundsOf = (points: Array<{ x: number; y: number }>) => {
    const xs = points.map((point) => point.x);
    const ys = points.map((point) => point.y);
    const x = Math.min(...xs);
    const y = Math.min(...ys);
    return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
  };

  const selected = doc.elements.find((e) => e.id === selectedIds[selectedIds.length - 1]) ?? null;
  // Element currently dragged/resized, for the floating mm readout.
  const [manipulatedId, setManipulatedId] = useState<string | null>(null);
  const manipulated = manipulatedId
    ? (doc.elements.find((e) => e.id === manipulatedId) ?? null)
    : null;
  const hud =
    manipulated === null
      ? null
      : (() => {
          const box = boundsOf(
            [
              { x: manipulated.x_mm, y: manipulated.y_mm },
              { x: manipulated.x_mm + manipulated.w_mm, y: manipulated.y_mm },
              { x: manipulated.x_mm + manipulated.w_mm, y: manipulated.y_mm + manipulated.h_mm },
              { x: manipulated.x_mm, y: manipulated.y_mm + manipulated.h_mm },
            ].map(labelMmToStage),
          );
          const above = box.y > 48;
          return {
            left: box.x + box.w / 2,
            top: above ? box.y - 8 : box.y + box.h + 8,
            transform: above ? 'translate(-50%, -100%)' : 'translate(-50%, 0)',
          };
        })();

  useEffect(() => {
    const tr = trRef.current;
    const stage = stageRef.current;
    if (!tr || !stage) return;
    const nodes = selectedIds.flatMap((id) => {
      if (isElementHidden(editorState, id) || isElementLocked(editorState, id)) return [];
      const node = stage.find('.label-element').find((n) => n.id() === id);
      return node ? [node] : [];
    });
    // Live geometry updates re-run this effect every frame; re-attaching the
    // same nodes would reset the transformer mid-gesture.
    const current = tr.nodes();
    const same =
      current.length === nodes.length && nodes.every((node, i) => current[i] === node);
    if (!same) tr.nodes(nodes);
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
        const viewGroup = viewGroupRef.current;
        const paperLayer = paperLayerRef.current;
        const grid = gridLayerRef.current;
        const overlay = overlayLayerRef.current;
        if (!stage || !group || !viewGroup || !paperLayer || !grid || !overlay) return null;

        const saved = {
          x: group.x(),
          y: group.y(),
          sx: group.scaleX(),
          sy: group.scaleY(),
          viewX: viewGroup.x(),
          viewY: viewGroup.y(),
          viewOx: viewGroup.offsetX(),
          viewOy: viewGroup.offsetY(),
          viewRotation: viewGroup.rotation(),
          w: stage.width(),
          h: stage.height(),
        };
        const targetPxPerMm = dpi / MM_PER_INCH;
        const s = targetPxPerMm / BASE_PX_PER_MM;
        const W = Math.max(1, Math.round(doc.width_mm * targetPxPerMm));
        const H = Math.max(1, Math.round(doc.height_mm * targetPxPerMm));

        // Editor-only chrome: paper preview, grid and transformer are never
        // part of the exported label. The view rotation is a display setting
        // too, so it is reset (and restored below) for the export.
        paperLayer.visible(false);
        grid.visible(false);
        overlay.visible(false);
        viewGroup.setAttrs({ x: 0, y: 0, offsetX: 0, offsetY: 0, rotation: 0 });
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
          paperLayer.visible(true);
          grid.visible(true);
          overlay.visible(true);
          group.position({ x: saved.x, y: saved.y });
          group.scale({ x: saved.sx, y: saved.sy });
          viewGroup.setAttrs({
            x: saved.viewX,
            y: saved.viewY,
            offsetX: saved.viewOx,
            offsetY: saved.viewOy,
            rotation: saved.viewRotation,
          });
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
        <Layer ref={paperLayerRef} listening={false}>
          <Group {...viewTransform}>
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
            {checkerPattern && (
              <Rect
                x={ox}
                y={oy}
                width={labelW}
                height={labelH}
                // Konva accepts a canvas; react-konva types only declare images.
                fillPatternImage={checkerPattern as unknown as HTMLImageElement}
                fillPatternRepeat="repeat"
                cornerRadius={1}
              />
            )}
            {paper.blackMark && (
              <Rect
                x={ox}
                y={oy + labelH}
                width={labelW}
                height={Math.max(3, pxPerMm * 2)}
                fill="#111827"
                cornerRadius={1}
              />
            )}
          </Group>
        </Layer>

        <Layer ref={gridLayerRef} listening={false}>
          <Group {...viewTransform}>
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
          </Group>
        </Layer>

        <Layer>
          <Group ref={viewGroupRef} {...viewTransform}>
            <Group ref={groupRef} x={ox} y={oy} scaleX={scale} scaleY={scale}>
              {doc.elements.map((el) =>
                isElementHidden(editorState, el.id) ? null : (
                  <ElementNode
                    key={el.id}
                    element={el}
                    values={doc.values}
                    locked={isElementLocked(editorState, el.id)}
                    snapGridMm={snap.enabled ? snap.gridMm : 0}
                    labelWidthMm={doc.width_mm}
                    labelHeightMm={doc.height_mm}
                    onSelect={onSelect}
                    onChange={onChangeElement}
                    onManipulate={setManipulatedId}
                    onContextMenu={onContextMenu}
                  />
                ),
              )}
            </Group>
          </Group>
        </Layer>

        <Layer ref={overlayLayerRef}>
          {/* Design guides: editor-only, the overlay layer is hidden on export. */}
          <Group {...viewTransform} listening={false}>
            {safeArea && (
              <>
                {/* Bleed band: hatch everything between the paper edge and the safe area. */}
                {bleedHatch.map((seg, index) => (
                  <Line
                    key={`bleed${index}`}
                    points={[
                      ox + seg.x1 * pxPerMm,
                      oy + seg.y1 * pxPerMm,
                      ox + seg.x2 * pxPerMm,
                      oy + seg.y2 * pxPerMm,
                    ]}
                    stroke="rgba(245, 158, 11, 0.32)"
                    strokeWidth={1}
                    listening={false}
                  />
                ))}
                {safeMargin && (
                <Rect
                  x={ox + safeMargin.x * pxPerMm}
                  y={oy + safeMargin.y * pxPerMm}
                  width={safeMargin.w * pxPerMm}
                  height={safeMargin.h * pxPerMm}
                  stroke="rgba(255, 197, 61, 0.55)"
                  strokeWidth={1}
                  dash={[4, 4]}
                  listening={false}
                />
              )}
              {overflowMm > 0.001 && (
                <>
                  {printTurned ? (
                    <>
                      <Rect
                        x={ox}
                        y={oy + printableWidthMm * pxPerMm}
                        width={labelW}
                        height={overflowMm * pxPerMm}
                        fill="rgba(239, 68, 68, 0.16)"
                        listening={false}
                      />
                      <Line
                        points={[
                          ox,
                          oy + printableWidthMm * pxPerMm,
                          ox + labelW,
                          oy + printableWidthMm * pxPerMm,
                        ]}
                        stroke="rgba(248, 113, 113, 0.85)"
                        strokeWidth={1}
                        dash={[4, 3]}
                        listening={false}
                      />
                    </>
                  ) : (
                    <>
                      <Rect
                        x={ox + printableWidthMm * pxPerMm}
                        y={oy}
                        width={overflowMm * pxPerMm}
                        height={labelH}
                        fill="rgba(239, 68, 68, 0.16)"
                        listening={false}
                      />
                      <Line
                        points={[
                          ox + printableWidthMm * pxPerMm,
                          oy,
                          ox + printableWidthMm * pxPerMm,
                          oy + labelH,
                        ]}
                        stroke="rgba(248, 113, 113, 0.85)"
                        strokeWidth={1}
                        dash={[4, 3]}
                        listening={false}
                      />
                    </>
                  )}
                  <Text
                    x={ox}
                    y={oy - 36}
                    width={labelW}
                    align="right"
                    text={t('canvas.notPrintable')}
                    fontSize={10}
                    fontFamily="system-ui, sans-serif"
                    fill="#f87171"
                    listening={false}
                  />
                </>
              )}
              {/* Content overflow: bright red outline on the part of any element outside the paper. */}
              {overflow.map((rect, index) => (
                <Rect
                  key={`overflow${rect.id}${index}`}
                  x={ox + rect.x * pxPerMm}
                  y={oy + rect.y * pxPerMm}
                  width={Math.max(0, rect.w * pxPerMm)}
                  height={Math.max(0, rect.h * pxPerMm)}
                  fill="rgba(239, 68, 68, 0.22)"
                  stroke="rgba(248, 113, 113, 0.95)"
                  strokeWidth={1.5}
                  dash={[3, 2]}
                  listening={false}
                />
              ))}
              </>
            )}
            {/* Simulated cut preview: everything outside the rounded die-cut is trimmed away. */}
            {cutPreview && cutRadiusPx > 0.5 && (
              <>
                <Shape
                  listening={false}
                  fill="rgba(15, 23, 42, 0.5)"
                  sceneFunc={(context, shape) => {
                    const x = ox;
                    const y = oy;
                    const w = labelW;
                    const h = labelH;
                    const r = cutRadiusPx;
                    context.beginPath();
                    // Top-left corner square minus its quarter disc.
                    context.moveTo(x, y);
                    context.lineTo(x + r, y);
                    context.arc(x + r, y + r, r, -Math.PI / 2, Math.PI, true);
                    context.closePath();
                    // Top-right.
                    context.moveTo(x + w, y);
                    context.lineTo(x + w - r, y);
                    context.arc(x + w - r, y + r, r, -Math.PI / 2, 0, false);
                    context.closePath();
                    // Bottom-right.
                    context.moveTo(x + w, y + h);
                    context.lineTo(x + w, y + h - r);
                    context.arc(x + w - r, y + h - r, r, 0, Math.PI / 2, false);
                    context.closePath();
                    // Bottom-left.
                    context.moveTo(x, y + h);
                    context.lineTo(x, y + h - r);
                    context.arc(x + r, y + h - r, r, Math.PI, Math.PI / 2, true);
                    context.closePath();
                    context.fillStrokeShape(shape);
                  }}
                />
                <Rect
                  x={ox}
                  y={oy}
                  width={labelW}
                  height={labelH}
                  cornerRadius={cutRadiusPx}
                  stroke="rgba(226, 232, 240, 0.85)"
                  strokeWidth={1}
                  dash={[6, 4]}
                  listening={false}
                />
              </>
            )}
          </Group>
          <Transformer
            ref={trRef}
            rotateEnabled
            rotationSnaps={[0, 90, 180, 270]}
            rotationSnapTolerance={44}
            flipEnabled={false}
            keepRatio={selected?.type === 'qr' || selected?.type === 'datamatrix'}
            borderStroke="#ffc53d"
            borderStrokeWidth={1.5}
            anchorStroke="#ffc53d"
            anchorFill="#14171d"
            anchorSize={8}
            anchorCornerRadius={2}
            padding={TR_PADDING}
            boundBoxFunc={(oldBox, newBox) => {
              if (trRef.current?.getActiveAnchor() === 'rotater') return newBox;
              const minSide = rotatedSelected ? 1 : BASE_PX_PER_MM;
              if (newBox.width < minSide || newBox.height < minSide) {
                return oldBox;
              }
              if (!snap.enabled || rotatedSelected) return newBox;
              // The transformer box is padded and in stage coordinates. Map its
              // inner rectangle to label millimetres (undoing the view
              // rotation), snap there, then map the snapped rect back.
              const corners = [
                { x: newBox.x + TR_PADDING, y: newBox.y + TR_PADDING },
                { x: newBox.x + newBox.width - TR_PADDING, y: newBox.y + TR_PADDING },
                {
                  x: newBox.x + newBox.width - TR_PADDING,
                  y: newBox.y + newBox.height - TR_PADDING,
                },
                { x: newBox.x + TR_PADDING, y: newBox.y + newBox.height - TR_PADDING },
              ];
              const inner = boundsOf(corners.map(stageToLabelMm));
              const snapped = snapRectToBounds(inner, snap.gridMm, {
                width: doc.width_mm,
                height: doc.height_mm,
              });
              const outer = boundsOf(
                [
                  { x: snapped.x, y: snapped.y },
                  { x: snapped.x + snapped.w, y: snapped.y },
                  { x: snapped.x + snapped.w, y: snapped.y + snapped.h },
                  { x: snapped.x, y: snapped.y + snapped.h },
                ].map(labelMmToStage),
              );
              return {
                ...newBox,
                x: outer.x - TR_PADDING,
                y: outer.y - TR_PADDING,
                width: outer.w + TR_PADDING * 2,
                height: outer.h + TR_PADDING * 2,
              };
            }}
          />
        </Layer>
      </Stage>

      {doc.elements.length === 0 && (
        <div className="canvas-hint">{t('canvas.empty')}</div>
      )}

      {hud && manipulated && (
        <div className="canvas-hud" style={hud} data-testid="canvas-hud">
          <span className="hud-size">
            {manipulated.w_mm.toFixed(1)} × {manipulated.h_mm.toFixed(1)} mm
          </span>
          <span className="hud-pos">
            x {manipulated.x_mm.toFixed(1)} · y {manipulated.y_mm.toFixed(1)}
          </span>
        </div>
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
        <button
          type="button"
          className={viewRotation ? 'zoom-fit active' : 'zoom-fit'}
          onClick={() => setViewRotation((current) => nextRotation(current))}
          title={t('canvas.rotateViewHint')}
          aria-label={t('canvas.rotateViewAria', { degrees: viewRotation })}
        >
          ⟳ {viewRotation}°
        </button>
        <button
          type="button"
          className={snap.enabled ? 'zoom-fit active' : 'zoom-fit'}
          aria-pressed={snap.enabled}
          onClick={() => onSnapChange({ ...snap, enabled: !snap.enabled })}
          title={t('canvas.snapHint')}
        >
          {t('canvas.snap')}
        </button>
        <select
          className="zoom-grid"
          aria-label={t('canvas.snapGridAria')}
          value={snap.gridMm}
          onChange={(e) => onSnapChange({ ...snap, gridMm: Number(e.target.value) })}
        >
          {SNAP_GRID_OPTIONS_MM.map((grid) => (
            <option key={grid} value={grid}>
              {grid} mm
            </option>
          ))}
        </select>
        <button
          type="button"
          className={safeArea ? 'zoom-fit active' : 'zoom-fit'}
          aria-pressed={safeArea}
          onClick={() => onSafeAreaChange(!safeArea)}
          title={t('canvas.safeAreaHint')}
        >
          {t('canvas.safeArea')}
        </button>
        <button
          type="button"
          className={cutPreview ? 'zoom-fit active' : 'zoom-fit'}
          aria-pressed={cutPreview}
          onClick={() => onCutPreviewChange(!cutPreview)}
          title={t('canvas.cutPreviewHint')}
        >
          {t('canvas.cutPreview')}
        </button>
        {cutPreview && (
          <input
            type="number"
            className="zoom-grid"
            aria-label={t('canvas.cutRadius')}
            title={t('canvas.cutRadius')}
            min={0}
            max={20}
            step={0.5}
            value={cutRadiusMm}
            onChange={(e) => {
              const value = e.target.valueAsNumber;
              if (Number.isFinite(value) && value >= 0 && value <= 20) onCutRadiusChange(value);
            }}
          />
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
