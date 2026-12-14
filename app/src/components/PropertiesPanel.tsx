import type { LabelDocument, LabelElement } from '../types';
import { BARCODE_SYMBOLOGIES, QR_EC_LEVELS } from '../document';
import type { QrEc, TextAlign } from '../types';
import { elementTypeKey, useT } from '../i18n';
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

interface Props {
  doc: LabelDocument;
  element: LabelElement | null;
  onChange: (id: string, patch: ElementPatch) => void;
  onDelete: (id: string) => void;
  onDuplicate: (id: string) => void;
  onZOrder: (id: string, dir: 'up' | 'down' | 'front' | 'back') => void;
  onPickImage: (id: string) => void;
}

const ALIGNS: TextAlign[] = ['left', 'center', 'right'];

export function PropertiesPanel({
  doc,
  element,
  onChange,
  onDelete,
  onDuplicate,
  onZOrder,
  onPickImage,
}: Props) {
  const t = useT();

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

  return (
    <div>
      <div className="element-heading">
        <span className="type-chip">{t(elementTypeKey(element.type))}</span>
        <span className="muted">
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
            <FontPicker
              key={element.id}
              family={fontFamily}
              path={fontPath}
              onChange={(patch) => onChange(element.id, patch)}
            />
            <div className="field">
              <span className="label">{t('props.align')}</span>
              <div className="seg">
                {ALIGNS.map((a) => (
                  <button
                    key={a}
                    type="button"
                    className={element.align === a ? 'active' : ''}
                    onClick={() => onChange(element.id, { align: a })}
                  >
                    {t(`align.${a}`)}
                  </button>
                ))}
              </div>
            </div>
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
