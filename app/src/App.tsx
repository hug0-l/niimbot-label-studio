import { useCallback, useEffect, useRef, useState } from 'react';
import type { ElementType, ImageElement, LabelDocument, LabelElement } from './types';
import { ELEMENT_TYPE_LABEL } from './types';
import {
  createBlankDocument,
  createElement,
  createStarterDocument,
  duplicateElement,
  parseDocument,
  serializeDocument,
} from './document';
import {
  downloadDataUrl,
  downloadText,
  pickImageDataUrl,
  readTextFile,
} from './lib/files';
import { printLabel } from './lib/tauri';
import { CanvasStage } from './components/CanvasStage';
import type { CanvasStageHandle } from './components/CanvasStage';
import type { ElementPatch } from './components/ElementNode';
import { Toolbar } from './components/Toolbar';
import { Palette } from './components/Palette';
import { PropertiesPanel } from './components/PropertiesPanel';
import { ValuesEditor } from './components/ValuesEditor';
import { LabelSettings } from './components/LabelSettings';

type Tab = 'element' | 'values' | 'label';
type ToastKind = 'info' | 'success' | 'error';

interface Toast {
  text: string;
  kind: ToastKind;
}

export default function App() {
  const [doc, setDoc] = useState<LabelDocument>(() => createStarterDocument());
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>('element');
  const [toast, setToast] = useState<Toast | null>(null);
  const [backendBusy, setBackendBusy] = useState(false);
  const stageRef = useRef<CanvasStageHandle>(null);

  const selected = doc.elements.find((e) => e.id === selectedId) ?? null;

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3600);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const notify = (text: string, kind: ToastKind = 'info') => setToast({ text, kind });

  const selectElement = (id: string | null) => {
    setSelectedId(id);
    if (id) setTab('element');
  };

  const updateElement = useCallback((id: string, patch: ElementPatch) => {
    setDoc((d) => ({
      ...d,
      elements: d.elements.map((e) => (e.id === id ? ({ ...e, ...patch } as LabelElement) : e)),
    }));
  }, []);

  const deleteElement = useCallback((id: string) => {
    setDoc((d) => ({ ...d, elements: d.elements.filter((e) => e.id !== id) }));
    setSelectedId((current) => (current === id ? null : current));
  }, []);

  const duplicate = (id: string) => {
    const index = doc.elements.findIndex((e) => e.id === id);
    if (index < 0) return;
    const copy = duplicateElement(doc.elements[index]);
    setDoc((d) => {
      const elements = [...d.elements];
      const at = d.elements.findIndex((e) => e.id === id);
      elements.splice(at + 1, 0, copy);
      return { ...d, elements };
    });
    setSelectedId(copy.id);
  };

  const zOrder = (id: string, dir: 'up' | 'down' | 'front' | 'back') => {
    setDoc((d) => {
      const index = d.elements.findIndex((e) => e.id === id);
      if (index < 0) return d;
      const elements = [...d.elements];
      const [el] = elements.splice(index, 1);
      const target =
        dir === 'up'
          ? Math.min(elements.length, index + 1)
          : dir === 'down'
            ? Math.max(0, index - 1)
            : dir === 'front'
              ? elements.length
              : 0;
      elements.splice(target, 0, el);
      return { ...d, elements };
    });
  };

  const addElement = (type: ElementType) => {
    const el = createElement(type, doc);
    setDoc((d) => ({ ...d, elements: [...d.elements, el] }));
    setSelectedId(el.id);
    setTab('element');
  };

  const addImage = async () => {
    const data = await pickImageDataUrl();
    if (!data) return;
    const el = { ...createElement('image', doc), path: data } as ImageElement;
    setDoc((d) => ({ ...d, elements: [...d.elements, el] }));
    setSelectedId(el.id);
    setTab('element');
  };

  const pickImageFor = async (id: string) => {
    const data = await pickImageDataUrl();
    if (data) updateElement(id, { path: data });
  };

  const newDocument = () => {
    if (doc.elements.length > 0 && !window.confirm('Discard the current label and start a new one?')) {
      return;
    }
    setDoc(createBlankDocument());
    setSelectedId(null);
    setTab('element');
  };

  const openDocument = async () => {
    const file = await readTextFile('.json,application/json');
    if (!file) return;
    try {
      const parsed = parseDocument(JSON.parse(file.text));
      setDoc(parsed);
      setSelectedId(null);
      notify(`Opened ${file.name}`, 'success');
    } catch (err) {
      notify(
        `Could not open ${file.name}: ${err instanceof Error ? err.message : String(err)}`,
        'error',
      );
    }
  };

  const saveDocument = () => {
    const json = `${JSON.stringify(serializeDocument(doc), null, 2)}\n`;
    downloadText(json, 'label.json');
    notify('Saved label.json', 'success');
  };

  const exportPng = () => {
    const url = stageRef.current?.exportPng(doc.dpi);
    if (!url) {
      notify('PNG export failed', 'error');
      return;
    }
    downloadDataUrl(url, `label_${doc.dpi}dpi.png`);
    notify(`Exported PNG at ${doc.dpi} dpi`, 'success');
  };

  const testBackend = async () => {
    setBackendBusy(true);
    try {
      const message = await printLabel(JSON.stringify(serializeDocument(doc)));
      notify(`Backend: ${message}`, message.includes('not connected') ? 'info' : 'success');
    } catch (err) {
      notify(`Backend error: ${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setBackendBusy(false);
    }
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      const mod = event.ctrlKey || event.metaKey;
      if (mod && event.key.toLowerCase() === 's') {
        event.preventDefault();
        saveDocument();
        return;
      }
      if (mod && event.key.toLowerCase() === 'o') {
        event.preventDefault();
        void openDocument();
        return;
      }
      if (!selectedId) return;
      if (event.key === 'Delete' || event.key === 'Backspace') {
        event.preventDefault();
        deleteElement(selectedId);
        return;
      }
      const el = doc.elements.find((e) => e.id === selectedId);
      if (!el) return;
      const step = event.shiftKey ? 1 : 0.1;
      const round = (n: number) => Math.max(0, Math.round(n * 10) / 10);
      if (event.key === 'ArrowLeft') {
        event.preventDefault();
        updateElement(selectedId, { x_mm: round(el.x_mm - step) });
      } else if (event.key === 'ArrowRight') {
        event.preventDefault();
        updateElement(selectedId, { x_mm: round(el.x_mm + step) });
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        updateElement(selectedId, { y_mm: round(el.y_mm - step) });
      } else if (event.key === 'ArrowDown') {
        event.preventDefault();
        updateElement(selectedId, { y_mm: round(el.y_mm + step) });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  return (
    <div className="app">
      <Toolbar
        onNew={newDocument}
        onOpen={() => void openDocument()}
        onSave={saveDocument}
        onExport={exportPng}
      />

      <div className="workspace">
        <Palette onAdd={addElement} onAddImage={() => void addImage()} />

        <CanvasStage
          ref={stageRef}
          doc={doc}
          selectedId={selectedId}
          onSelect={selectElement}
          onChangeElement={updateElement}
        />

        <aside className="sidebar">
          <div className="tabs" role="tablist">
            <button
              type="button"
              role="tab"
              className={tab === 'element' ? 'tab active' : 'tab'}
              onClick={() => setTab('element')}
            >
              Element
            </button>
            <button
              type="button"
              role="tab"
              className={tab === 'values' ? 'tab active' : 'tab'}
              onClick={() => setTab('values')}
            >
              Values
            </button>
            <button
              type="button"
              role="tab"
              className={tab === 'label' ? 'tab active' : 'tab'}
              onClick={() => setTab('label')}
            >
              Label
            </button>
          </div>
          <div className="tab-body">
            {tab === 'element' && (
              <PropertiesPanel
                doc={doc}
                element={selected}
                onChange={updateElement}
                onDelete={deleteElement}
                onDuplicate={duplicate}
                onZOrder={zOrder}
                onPickImage={(id) => void pickImageFor(id)}
              />
            )}
            {tab === 'values' && (
              <ValuesEditor
                values={doc.values}
                onChange={(values) => setDoc((d) => ({ ...d, values }))}
              />
            )}
            {tab === 'label' && (
              <LabelSettings
                doc={doc}
                onChange={(patch) => setDoc((d) => ({ ...d, ...patch }))}
                onTestBackend={() => void testBackend()}
                backendBusy={backendBusy}
              />
            )}
          </div>
        </aside>
      </div>

      <footer className="status-bar">
        <span>
          {doc.width_mm} × {doc.height_mm} mm
        </span>
        <span className="sep">·</span>
        <span>{doc.dpi} dpi</span>
        <span className="sep">·</span>
        <span>
          {doc.elements.length} element{doc.elements.length === 1 ? '' : 's'}
        </span>
        <span className="sep">·</span>
        <span>{selected ? `${ELEMENT_TYPE_LABEL[selected.type]} selected` : 'Nothing selected'}</span>
        <div className="spacer" />
        <span className="printer-chip">
          <span className="printer-dot" /> No printer connected
        </span>
        <span className="version">v0.1</span>
      </footer>

      {toast && <div className={`toast ${toast.kind}`}>{toast.text}</div>}
    </div>
  );
}
