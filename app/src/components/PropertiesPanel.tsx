import type { LabelDocument, LabelElement, TextAlign } from '../types';
import { BARCODE_SYMBOLOGIES, QR_EC_LEVELS, resolveTemplate } from '../document';
import type { QrEc } from '../types';
import { elementTypeKey, useI18n, useT } from '../i18n';
import { fontFamilyCss } from '../fonts';
import { BASE_PX_PER_MM } from '../constants';
import { fitText, MIN_FIT_FONT_MM } from '../lib/fitText';
import { useEditorFontFamily } from '../lib/editorFonts';
import { measureTextWidth } from '../lib/measureText';
import { NumberInput } from './NumberInput';
import { FontPicker } from './FontPicker';
import type { ElementPatch } from './ElementNode';
import {
  IconCopy,
  IconDown,
  IconLayersDown,
  IconLayersUp,
  IconText,
  IconTrash,
  IconUp,
} from './icons';
import { tableDimensions } from '../lib/elementText';
import { normalizeRotation } from '../rotation';
import type { Rotation } from '../rotation';

interface Props {
  doc: LabelDocument;
  element: LabelElement | null;
  /** Number of selected elements when more than the primary is selected. */
  selectedCount?: number;
  onChange: (id: string, patch: ElementPatch) => void;
  onDelete: (id: string) => void;
  onDuplicate: (id: string) => void;
  onZOrder: (id: string, dir: 'up' | 'down' | 'front' | 'back') => void;
  onPickImage: (id: string) => void;
  /** Rasterize a page of a PDF file and use it as the image element's source. */
  onPickPdfPage: (id: string) => void;
}

const ALIGNS: TextAlign[] = ['left', 'center', 'right'];

function AlignField({
  value,
  onChange,
}: {
  value: TextAlign;
  onChange: (align: TextAlign) => void;
}) {
  const t = useT();
  return (
    <div className="field">
      <span className="label">{t('props.align')}</span>
      <div className="seg">
        {ALIGNS.map((a) => (
          <button
            key={a}
            type="button"
            className={value === a ? 'active' : ''}
            onClick={() => onChange(a)}
          >
            {t(`align.${a}`)}
          </button>
        ))}
      </div>
    </div>
  );
}

function ValueKeyField({
  label,
  value,
  keys,
  onChange,
}: {
  label: string;
  value: string;
  keys: string[];
  onChange: (key: string) => void;
}) {
  return (
    <label className="field">
      <span className="label">{label}</span>
      <input
        type="text"
        list="value-keys"
        value={value}
        placeholder="value"
        onChange={(e) => onChange(e.target.value)}
      />
      <datalist id="value-keys">
        {keys.map((key) => (
          <option key={key} value={key} />
        ))}
      </datalist>
    </label>
  );
}

/** Rows / columns controls and one input per cell. */
function TableFields({
  cells,
  onChange,
}: {
  cells: string[][];
  onChange: (cells: string[][]) => void;
}) {
  const t = useT();
  const { rows, cols } = tableDimensions(cells);

  const resize = (nextRows: number, nextCols: number) => {
    const next: string[][] = [];
    for (let r = 0; r < nextRows; r += 1) {
      const row: string[] = [];
      for (let c = 0; c < nextCols; c += 1) row.push(cells[r]?.[c] ?? '');
      next.push(row);
    }
    onChange(next);
  };

  const setCell = (row: number, col: number, text: string) => {
    onChange(cells.map((r, ri) => (ri === row ? r.map((c, ci) => (ci === col ? text : c)) : r)));
  };

  return (
    <>
      <div className="grid-2">
        <NumberInput
          label={t('props.tableRows')}
          value={rows}
          min={0}
          max={100}
          step={1}
          onChange={(v) => resize(Math.round(v), cols)}
        />
        <NumberInput
          label={t('props.tableCols')}
          value={cols}
          min={0}
          max={50}
          step={1}
          onChange={(v) => resize(rows, Math.round(v))}
        />
      </div>
      <div
        className="table-cells"
        style={{ gridTemplateColumns: `repeat(${Math.max(1, cols)}, minmax(0, 1fr))` }}
      >
        {Array.from({ length: rows }, (_, r) =>
          Array.from({ length: cols }, (_, c) => (
            <input
              key={`${r}-${c}`}
              value={cells[r]?.[c] ?? ''}
              aria-label={t('props.tableCellAria', { row: r + 1, col: c + 1 })}
              onChange={(e) => setCell(r, c, e.target.value)}
            />
          )),
        )}
      </div>
    </>
  );
}

export function PropertiesPanel({
  doc,
  element,
  selectedCount = 1,
  onChange,
  onDelete,
  onDuplicate,
  onZOrder,
  onPickImage,
  onPickPdfPage,
}: Props) {
  const { t, lang } = useI18n();
  // Same editor font as the canvas (registers imported font files with the
  // browser), so the auto-fit read-out measures the face that gets printed.
  const editorFont = useEditorFontFamily(
    element?.type === 'text' ? element.font_family : undefined,
    element?.type === 'text' ? element.font_path : undefined,
  );

  if (!element) {
    return (
      <div className="empty-state">
        <div className="big">
          <IconText size={20} />
        </div>
        <p>{t('props.empty')}</p>
        <p className="hint">{t('props.emptyHint')}</p>
        <p className="hint">
          <kbd>Del</kbd> {t('common.delete')} · <kbd>Ctrl</kbd>+<kbd>S</kbd>{' '}
          {t('common.save')} · {t('props.arrowNudge')}
        </p>
      </div>
    );
  }

  const index = doc.elements.findIndex((e) => e.id === element.id);
  const fontFamily = element.type === 'text' ? (element.font_family ?? '') : '';
  const fontPath = element.type === 'text' ? (element.font_path ?? '') : '';
  const valueKeys = Object.keys(doc.values);
  // Same fitter as the canvas preview and the Rust renderer, shown read-only.
  const fittedText =
    element.type === 'text' && element.auto_font_size
      ? fitText(resolveTemplate(element.text, doc.values), element.w_mm, element.h_mm, {
          maxSize: element.font_size_mm,
          minSize: MIN_FIT_FONT_MM,
          measure: (line, size) =>
            measureTextWidth(
              line,
              size * BASE_PX_PER_MM,
              fontFamilyCss(editorFont.family ?? element.font_family, lang),
            ) / BASE_PX_PER_MM,
        })
      : null;

  return (
    <div>
      <div className="element-heading">
        <span className="type-chip">{t(elementTypeKey(element.type))}</span>
        <span className="muted">
          {selectedCount > 1 ? `${t('props.selectedCount', { count: selectedCount })} · ` : ''}
          {t('props.layer', { index: index + 1, total: doc.elements.length })}
        </span>
      </div>

      <section className="section">
        <h3>{t('props.geometry')}</h3>
        <div className="grid-2">
          <NumberInput
            label="X"
            value={element.x_mm}
            min={0}
            suffix="mm"
            onChange={(v) => onChange(element.id, { x_mm: v })}
          />
          <NumberInput
            label="Y"
            value={element.y_mm}
            min={0}
            suffix="mm"
            onChange={(v) => onChange(element.id, { y_mm: v })}
          />
          <NumberInput
            label={t('common.width')}
            value={element.w_mm}
            min={1}
            suffix="mm"
            onChange={(v) => onChange(element.id, { w_mm: v })}
          />
          <NumberInput
            label={t('common.height')}
            value={element.h_mm}
            min={1}
            suffix="mm"
            onChange={(v) => onChange(element.id, { h_mm: v })}
          />
        </div>
        <div className="rotation-field">
          <span className="label">{t('props.rotation')}</span>
          <div
            className="paper-chips"
            role="group"
            aria-label={t('props.rotation')}
          >
            {([0, 90, 180, 270] as Rotation[]).map((deg) => (
              <button
                key={deg}
                type="button"
                className="paper-chip"
                aria-pressed={normalizeRotation(element.rotation) === deg}
                onClick={() => onChange(element.id, { rotation: deg })}
              >
                {`${deg}°`}
              </button>
            ))}
          </div>
        </div>
        <p className="hint">{t('props.rotationHint')}</p>
      </section>

      <section className="section">
        <h3>{t('props.content')}</h3>
        {element.type === 'text' && (
          <>
            <label className="field">
              <span className="label">{t('props.textLabel')}</span>
              <textarea
                value={element.text}
                onChange={(e) => onChange(element.id, { text: e.target.value })}
              />
            </label>
            <NumberInput
              label={t('props.fontSize')}
              value={element.font_size_mm}
              min={0.5}
              max={100}
              step={0.1}
              suffix="mm"
              onChange={(v) => onChange(element.id, { font_size_mm: v })}
            />
            <label className="check-row">
              <input
                type="checkbox"
                checked={element.auto_font_size === true}
                onChange={(e) =>
                  onChange(element.id, { auto_font_size: e.target.checked })
                }
              />
              {t('props.autoFontSize')}
            </label>
            {fittedText && (
              <p className="hint" data-testid="effective-font-size">
                {t('props.effectiveFontSize', {
                  size: Math.round(fittedText.size * 100) / 100,
                })}
              </p>
            )}
            <FontPicker
              key={element.id}
              family={fontFamily}
              path={fontPath}
              onChange={(patch) => onChange(element.id, patch)}
            />
            <AlignField
              value={element.align}
              onChange={(align) => onChange(element.id, { align })}
            />
          </>
        )}

        {element.type === 'qr' && (
          <>
            <label className="field">
              <span className="label">{t('common.data')}</span>
              <textarea
                value={element.data}
                onChange={(e) => onChange(element.id, { data: e.target.value })}
              />
            </label>
            <label className="field">
              <span className="label">{t('props.errorCorrection')}</span>
              <select
                value={element.ec}
                onChange={(e) => onChange(element.id, { ec: e.target.value as QrEc })}
              >
                {QR_EC_LEVELS.map((ec) => (
                  <option key={ec} value={ec}>
                    {ec}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}

        {element.type === 'barcode' && (
          <>
            <label className="field">
              <span className="label">{t('common.data')}</span>
              <textarea
                value={element.data}
                onChange={(e) => onChange(element.id, { data: e.target.value })}
              />
            </label>
            <label className="field">
              <span className="label">{t('props.symbology')}</span>
              <select
                value={element.sym}
                onChange={(e) => onChange(element.id, { sym: e.target.value })}
              >
                {BARCODE_SYMBOLOGIES.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}

        {element.type === 'datamatrix' && (
          <label className="field">
            <span className="label">{t('common.data')}</span>
            <textarea
              value={element.data}
              onChange={(e) => onChange(element.id, { data: e.target.value })}
            />
          </label>
        )}

        {element.type === 'image' && (
          <>
            {element.path ? (
              <img className="thumb" src={element.path} alt={t('props.imageAlt')} />
            ) : (
              <p className="hint">{t('props.noImage')}</p>
            )}
            <div className="btn-row">
              <button type="button" className="btn" onClick={() => onPickImage(element.id)}>
                {t('props.chooseImage')}
              </button>
              <button type="button" className="btn" onClick={() => onPickPdfPage(element.id)}>
                {t('props.choosePdfPage')}
              </button>
              {element.path && (
                <button
                  type="button"
                  className="btn ghost"
                  onClick={() => onChange(element.id, { path: '' })}
                >
                  {t('common.clear')}
                </button>
              )}
            </div>
            <p className="hint">{t('props.imageHint')}</p>
          </>
        )}

        {element.type === 'date' && (
          <>
            <label className="field">
              <span className="label">{t('props.dateFormat')}</span>
              <input
                type="text"
                value={element.format}
                placeholder="yyyy-MM-dd"
                onChange={(e) => onChange(element.id, { format: e.target.value })}
              />
            </label>
            <p className="hint">{t('props.dateFormatHint')}</p>
            <ValueKeyField
              label={t('props.dateValueKey')}
              value={element.value_key ?? ''}
              keys={valueKeys}
              onChange={(key) => onChange(element.id, { value_key: key })}
            />
            <NumberInput
              label={t('props.fontSize')}
              value={element.font_size_mm}
              min={0.5}
              max={100}
              step={0.1}
              suffix="mm"
              onChange={(v) => onChange(element.id, { font_size_mm: v })}
            />
            <AlignField
              value={element.align}
              onChange={(align) => onChange(element.id, { align })}
            />
          </>
        )}

        {element.type === 'serial' && (
          <>
            <div className="grid-2">
              <NumberInput
                label={t('props.serialStart')}
                value={element.start}
                step={1}
                onChange={(v) => onChange(element.id, { start: v })}
              />
              <NumberInput
                label={t('props.serialStep')}
                value={element.step}
                step={1}
                onChange={(v) => onChange(element.id, { step: v })}
              />
              <NumberInput
                label={t('props.serialPad')}
                value={element.pad}
                min={0}
                max={20}
                step={1}
                onChange={(v) => onChange(element.id, { pad: Math.round(v) })}
              />
              <NumberInput
                label={t('props.fontSize')}
                value={element.font_size_mm}
                min={0.5}
                max={100}
                step={0.1}
                suffix="mm"
                onChange={(v) => onChange(element.id, { font_size_mm: v })}
              />
            </div>
            <div className="grid-2">
              <label className="field">
                <span className="label">{t('props.serialPrefix')}</span>
                <input
                  type="text"
                  value={element.prefix}
                  onChange={(e) => onChange(element.id, { prefix: e.target.value })}
                />
              </label>
              <label className="field">
                <span className="label">{t('props.serialSuffix')}</span>
                <input
                  type="text"
                  value={element.suffix}
                  onChange={(e) => onChange(element.id, { suffix: e.target.value })}
                />
              </label>
            </div>
            <AlignField
              value={element.align}
              onChange={(align) => onChange(element.id, { align })}
            />
          </>
        )}

        {element.type === 'table' && (
          <>
            <TableFields
              cells={element.cells}
              onChange={(cells) => onChange(element.id, { cells })}
            />
            <NumberInput
              label={t('props.fontSize')}
              value={element.font_size_mm}
              min={0.5}
              max={100}
              step={0.1}
              suffix="mm"
              onChange={(v) => onChange(element.id, { font_size_mm: v })}
            />
            <label className="check-row">
              <input
                type="checkbox"
                checked={element.border}
                onChange={(e) => onChange(element.id, { border: e.target.checked })}
              />
              {t('props.tableBorder')}
            </label>
          </>
        )}

        {element.type === 'graph' && (
          <>
            <div className="field">
              <span className="label">{t('props.graphKind')}</span>
              <div className="seg">
                {(['bar', 'line'] as const).map((kind) => (
                  <button
                    key={kind}
                    type="button"
                    className={element.kind === kind ? 'active' : ''}
                    onClick={() => onChange(element.id, { kind })}
                  >
                    {t(`props.graph.${kind}`)}
                  </button>
                ))}
              </div>
            </div>
            <label className="field">
              <span className="label">{t('props.graphPoints')}</span>
              <textarea
                value={element.points}
                placeholder="3, 5, 8, 2"
                onChange={(e) => onChange(element.id, { points: e.target.value })}
              />
            </label>
            <p className="hint">{t('props.graphHint')}</p>
          </>
        )}

        {element.type === 'material' && (
          <>
            <label className="field">
              <span className="label">{t('props.materialName')}</span>
              <input
                type="text"
                value={element.material}
                onChange={(e) => onChange(element.id, { material: e.target.value })}
              />
            </label>
            <div className="grid-2">
              <NumberInput
                label={t('props.materialRadius')}
                value={element.radius_mm}
                min={0}
                max={100}
                step={0.1}
                suffix="mm"
                onChange={(v) => onChange(element.id, { radius_mm: v })}
              />
              <NumberInput
                label={t('props.fontSize')}
                value={element.font_size_mm}
                min={0.5}
                max={100}
                step={0.1}
                suffix="mm"
                onChange={(v) => onChange(element.id, { font_size_mm: v })}
              />
            </div>
            <label className="check-row">
              <input
                type="checkbox"
                checked={element.fill}
                onChange={(e) => onChange(element.id, { fill: e.target.checked })}
              />
              {t('props.materialFill')}
            </label>
          </>
        )}

        {element.type === 'bind' && (
          <>
            <ValueKeyField
              label={t('props.bindKey')}
              value={element.key}
              keys={valueKeys}
              onChange={(key) => onChange(element.id, { key })}
            />
            <NumberInput
              label={t('props.fontSize')}
              value={element.font_size_mm}
              min={0.5}
              max={100}
              step={0.1}
              suffix="mm"
              onChange={(v) => onChange(element.id, { font_size_mm: v })}
            />
            <AlignField
              value={element.align}
              onChange={(align) => onChange(element.id, { align })}
            />
          </>
        )}
      </section>

      <section className="section">
        <h3>{t('props.arrange')}</h3>
        <div className="icon-actions">
          <button
            type="button"
            className="small-btn"
            title={t('props.sendBack')}
            disabled={index === 0}
            onClick={() => onZOrder(element.id, 'back')}
          >
            <IconLayersDown size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title={t('props.sendBackward')}
            disabled={index === 0}
            onClick={() => onZOrder(element.id, 'down')}
          >
            <IconDown size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title={t('props.bringForward')}
            disabled={index === doc.elements.length - 1}
            onClick={() => onZOrder(element.id, 'up')}
          >
            <IconUp size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title={t('props.bringToFront')}
            disabled={index === doc.elements.length - 1}
            onClick={() => onZOrder(element.id, 'front')}
          >
            <IconLayersUp size={14} />
          </button>
        </div>
        <div className="btn-row" style={{ marginTop: 8 }}>
          <button type="button" className="btn" onClick={() => onDuplicate(element.id)}>
            <IconCopy size={14} /> {t('common.duplicate')}
          </button>
          <button type="button" className="btn danger" onClick={() => onDelete(element.id)}>
            <IconTrash size={14} /> {t('common.delete')}
          </button>
        </div>
      </section>
    </div>
  );
}
