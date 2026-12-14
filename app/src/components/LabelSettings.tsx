import type { LabelDocument } from '../types';
import { NumberInput } from './NumberInput';

interface Props {
  doc: LabelDocument;
  onChange: (patch: Partial<Pick<LabelDocument, 'width_mm' | 'height_mm' | 'dpi'>>) => void;
  onTestBackend: () => void;
  backendBusy: boolean;
}

export function LabelSettings({ doc, onChange, onTestBackend, backendBusy }: Props) {
  return (
    <div>
      <section className="section">
        <h3>Label</h3>
        <div className="grid-2">
          <NumberInput
            label="Width"
            value={doc.width_mm}
            min={1}
            max={500}
            suffix="mm"
            onChange={(v) => onChange({ width_mm: v })}
          />
          <NumberInput
            label="Height"
            value={doc.height_mm}
            min={1}
            max={500}
            suffix="mm"
            onChange={(v) => onChange({ height_mm: v })}
          />
        </div>
        <NumberInput
          label="Print resolution"
          value={doc.dpi}
          min={72}
          max={1200}
          step={1}
          suffix="dpi"
          onChange={(v) => onChange({ dpi: Math.round(v) })}
        />
        <p className="hint">
          Geometry is millimetres; the renderer converts with{' '}
          <code>px = round(dpi / 25.4 × mm)</code>. 203 dpi ≈ 8 dots/mm, 300 dpi ≈ 11.8 dots/mm.
        </p>
      </section>

      <section className="section">
        <h3>Printer</h3>
        <div className="printer-row">
          <span className="status-pill">
            <span className="status-dot" /> not connected
          </span>
        </div>
        <p className="hint">
          Printing is disabled until a NIIMBOT transport is connected. The Tauri command{' '}
          <code>print_label</code> is a stub that answers “not connected”.
        </p>
        <button type="button" className="btn" disabled={backendBusy} onClick={onTestBackend}>
          {backendBusy ? 'Checking…' : 'Check backend'}
        </button>
      </section>

      <section className="section">
        <h3>Document</h3>
        <p className="hint">
          {doc.elements.length} element{doc.elements.length === 1 ? '' : 's'} ·{' '}
          {Object.keys(doc.values).length} value{Object.keys(doc.values).length === 1 ? '' : 's'} ·
          schema v{doc.version}
        </p>
      </section>
    </div>
  );
}
