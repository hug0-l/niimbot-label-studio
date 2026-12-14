import type { LabelDocument, LabelElement } from '../types';
import { ELEMENT_TYPE_LABEL } from '../types';
import { BARCODE_SYMBOLOGIES, QR_EC_LEVELS } from '../document';
import type { QrEc, TextAlign } from '../types';
import { NumberInput } from './NumberInput';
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
  if (!element) {
    return (
      <div className="empty-state">
        <div className="big">
          <IconText size={20} />
        </div>
        <p>No element selected</p>
        <p className="hint">
          Click an element on the canvas, or add one from the palette on the left.
        </p>
        <p className="hint">
          <kbd>Del</kbd> delete · <kbd>Ctrl</kbd>+<kbd>S</kbd> save · arrow keys nudge
        </p>
      </div>
    );
  }

  const index = doc.elements.findIndex((e) => e.id === element.id);

  return (
    <div>
      <div className="element-heading">
        <span className="type-chip">{ELEMENT_TYPE_LABEL[element.type]}</span>
        <span className="muted">
          layer {index + 1}/{doc.elements.length}
        </span>
      </div>

      <section className="section">
        <h3>Geometry</h3>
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
            label="Width"
            value={element.w_mm}
            min={1}
            suffix="mm"
            onChange={(v) => onChange(element.id, { w_mm: v })}
          />
          <NumberInput
            label="Height"
            value={element.h_mm}
            min={1}
            suffix="mm"
            onChange={(v) => onChange(element.id, { h_mm: v })}
          />
        </div>
      </section>

      <section className="section">
        <h3>Content</h3>
        {element.type === 'text' && (
          <>
            <label className="field">
              <span className="label">Text (use {'{key}'} placeholders)</span>
              <textarea
                value={element.text}
                onChange={(e) => onChange(element.id, { text: e.target.value })}
              />
            </label>
            <NumberInput
              label="Font size"
              value={element.font_size_mm}
              min={0.5}
              max={100}
              step={0.1}
              suffix="mm"
              onChange={(v) => onChange(element.id, { font_size_mm: v })}
            />
            <div className="field">
              <span className="label">Align</span>
              <div className="seg">
                {ALIGNS.map((a) => (
                  <button
                    key={a}
                    type="button"
                    className={element.align === a ? 'active' : ''}
                    onClick={() => onChange(element.id, { align: a })}
                  >
                    {a}
                  </button>
                ))}
              </div>
            </div>
          </>
        )}

        {element.type === 'qr' && (
          <>
            <label className="field">
              <span className="label">Data</span>
              <textarea
                value={element.data}
                onChange={(e) => onChange(element.id, { data: e.target.value })}
              />
            </label>
            <label className="field">
              <span className="label">Error correction</span>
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
              <span className="label">Data</span>
              <textarea
                value={element.data}
                onChange={(e) => onChange(element.id, { data: e.target.value })}
              />
            </label>
            <label className="field">
              <span className="label">Symbology</span>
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
            <span className="label">Data</span>
            <textarea
              value={element.data}
              onChange={(e) => onChange(element.id, { data: e.target.value })}
            />
          </label>
        )}

        {element.type === 'image' && (
          <>
            {element.path ? (
              <img className="thumb" src={element.path} alt="Embedded element" />
            ) : (
              <p className="hint">No image selected.</p>
            )}
            <div className="btn-row">
              <button type="button" className="btn" onClick={() => onPickImage(element.id)}>
                Choose image…
              </button>
              {element.path && (
                <button
                  type="button"
                  className="btn ghost"
                  onClick={() => onChange(element.id, { path: '' })}
                >
                  Clear
                </button>
              )}
            </div>
            <p className="hint">Images are embedded in the document as data URLs.</p>
          </>
        )}
      </section>

      <section className="section">
        <h3>Arrange</h3>
        <div className="icon-actions">
          <button
            type="button"
            className="small-btn"
            title="Send to back"
            disabled={index === 0}
            onClick={() => onZOrder(element.id, 'back')}
          >
            <IconLayersDown size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title="Send backward"
            disabled={index === 0}
            onClick={() => onZOrder(element.id, 'down')}
          >
            <IconDown size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title="Bring forward"
            disabled={index === doc.elements.length - 1}
            onClick={() => onZOrder(element.id, 'up')}
          >
            <IconUp size={14} />
          </button>
          <button
            type="button"
            className="small-btn"
            title="Bring to front"
            disabled={index === doc.elements.length - 1}
            onClick={() => onZOrder(element.id, 'front')}
          >
            <IconLayersUp size={14} />
          </button>
        </div>
        <div className="btn-row" style={{ marginTop: 8 }}>
          <button type="button" className="btn" onClick={() => onDuplicate(element.id)}>
            <IconCopy size={14} /> Duplicate
          </button>
          <button type="button" className="btn danger" onClick={() => onDelete(element.id)}>
            <IconTrash size={14} /> Delete
          </button>
        </div>
      </section>
    </div>
  );
}
