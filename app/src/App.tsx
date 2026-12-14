import { useCallback, useEffect, useRef, useState } from 'react';
import type { ElementType, ImageElement, LabelDocument, LabelElement } from './types';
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
import { elementTypeKey, useI18n } from './i18n';
import { usePrinter } from './hooks/usePrinter';
import {
  isElementHidden,
  isElementLocked,
  patchElementEditorState,
  removeElementEditorState,
} from './editorState';
import type { EditorStateMap } from './editorState';
import { CanvasStage } from './components/CanvasStage';
import type { CanvasStageHandle } from './components/CanvasStage';
import type { ElementPatch } from './components/ElementNode';
import { Toolbar } from './components/Toolbar';
import { Palette } from './components/Palette';
import { PropertiesPanel } from './components/PropertiesPanel';
import { ValuesEditor } from './components/ValuesEditor';
import { LabelSettings } from './components/LabelSettings';
import { LayersPanel } from './components/LayersPanel';
import { TemplatesGallery } from './components/TemplatesGallery';

type Tab = 'element' | 'layers' | 'values' | 'label';
type ToastKind = 'info' | 'success' | 'error';

interface Toast {
  text: string;
  kind: ToastKind;
}

export default function App() {
  const { t } = useI18n();
  const printer = usePrinter();
  const [doc, setDoc] = useState<LabelDocument>(() => createStarterDocument());
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>('element');
  const [toast, setToast] = useState<Toast | null>(null);
  const [backendBusy, setBackendBusy] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);
  // Editor-only element metadata (name / hidden / locked), keyed by element id.
  const [editorState, setEditorState] = useState<EditorStateMap>({});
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

  /** Layers-list selection: keep the layers tab open. */
  const selectLayer = (id: string | null) => setSelectedId(id);

  const updateElement = useCallback((id: string, patch: ElementPatch) => {
    setDoc((d) => ({
      ...d,
      elements: d.elements.map((e) => (e.id === id ? ({ ...e, ...patch } as LabelElement) : e)),
    }));
  }, []);

  const deleteElement = useCallback((id: string) => {
    setDoc((d) => ({ ...d, elements: d.elements.filter((e) => e.id !== id) }));
    setSelectedId((current) => (current === id ? null : current));
    setEditorState((state) => removeElementEditorState(state, id));
  }, []);

  const toggleHidden = useCallback((id: string) => {
    setEditorState((state) =>
      patchElementEditorState(state, id, { hidden: !(state[id]?.hidden === true) }),
    );
  }, []);

  const toggleLocked = useCallback((id: string) => {
    setEditorState((state) =>
      patchElementEditorState(state, id, { locked: !(state[id]?.locked === true) }),
    );
  }, []);

  /** Move one element up/down in the stack (up = towards the front). */
  const moveLayer = useCallback((id: string, dir: 'up' | 'down') => {
    setDoc((d) => {
      const index = d.elements.findIndex((e) => e.id === id);
      const target = dir === 'up' ? index + 1 : index - 1;
      if (index < 0 || target < 0 || target >= d.elements.length) return d;
      const elements = [...d.elements];
      const [el] = elements.splice(index, 1);
      elements.splice(target, 0, el);
      return { ...d, elements };
    });
  }, []);

  /** Apply a new document order coming from the layers panel (bottom-most first). */
  const reorderLayers = useCallback((idsBottomFirst: string[]) => {
    setDoc((d) => {
      const byId = new Map(d.elements.map((e) => [e.id, e]));
      const elements = idsBottomFirst
        .map((id) => byId.get(id))
        .filter((e): e is LabelElement => e !== undefined);
      if (elements.length !== d.elements.length) return d;
      return { ...d, elements };
    });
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
    if (doc.elements.length > 0 && !window.confirm(t('app.confirmNew'))) {
      return;
    }
    setDoc(createBlankDocument());
    setSelectedId(null);
    setEditorState({});
    setTab('element');
  };

  const openDocument = async () => {
    const file = await readTextFile('.json,application/json');
    if (!file) return;
    try {
      const parsed = parseDocument(JSON.parse(file.text));
      setDoc(parsed);
      setSelectedId(null);
      setEditorState({});
      notify(t('app.opened', { name: file.name }), 'success');
    } catch (err) {
      notify(
        t('app.openFailed', {
          name: file.name,
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const loadTemplate = (template: LabelDocument, name: string) => {
    setDoc(template);
    setSelectedId(null);
    setEditorState({});
    setTab('element');
    notify(t('app.templateLoaded', { name }), 'success');
  };

  const saveDocument = () => {
    const json = `${JSON.stringify(serializeDocument(doc), null, 2)}\n`;
    downloadText(json, 'label.json');
    notify(t('app.saved'), 'success');
  };

  const exportPng = () => {
    const url = stageRef.current?.exportPng(doc.dpi);
    if (!url) {
      notify(t('app.exportFailed'), 'error');
      return;
    }
    downloadDataUrl(url, `label_${doc.dpi}dpi.png`);
    notify(t('app.exported', { dpi: doc.dpi }), 'success');
  };

  const testBackend = async () => {
    setBackendBusy(true);
    try {
      const message = await printLabel(JSON.stringify(serializeDocument(doc)));
      notify(t('app.backend', { message }), message.includes('not connected') ? 'info' : 'success');
    } catch (err) {
      notify(
        t('app.backendError', { error: err instanceof Error ? err.message : String(err) }),
        'error',
      );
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
      if (event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
        event.preventDefault();
        moveLayer(selectedId, event.key === 'ArrowUp' ? 'up' : 'down');
        return;
      }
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
        onOpenTemplates={() => setTemplatesOpen(true)}
        onSave={saveDocument}
        onExport={exportPng}
        onOpenPrinter={() => setTab('label')}
        printerName={printer.connected?.name ?? (printer.connected ? printer.connected.address : null)}
      />

      <div className="workspace">
        <Palette onAdd={addElement} onAddImage={() => void addImage()} />

        <CanvasStage
          ref={stageRef}
          doc={doc}
          selectedId={selectedId}
          editorState={editorState}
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
              {t('app.tabElement')}
            </button>
            <button
              type="button"
              role="tab"
              className={tab === 'layers' ? 'tab active' : 'tab'}
              onClick={() => setTab('layers')}
            >
              {t('app.tabLayers')}
            </button>
            <button
              type="button"
              role="tab"
              className={tab === 'values' ? 'tab active' : 'tab'}
              onClick={() => setTab('values')}
            >
              {t('app.tabValues')}
            </button>
            <button
              type="button"
              role="tab"
              className={tab === 'label' ? 'tab active' : 'tab'}
              onClick={() => setTab('label')}
            >
              {t('app.tabLabel')}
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
            {tab === 'layers' && (
              <LayersPanel
                elements={doc.elements}
                selectedId={selectedId}
                editorState={editorState}
                onSelect={selectLayer}
                onReorder={reorderLayers}
                onToggleHidden={toggleHidden}
                onToggleLocked={toggleLocked}
                onDelete={deleteElement}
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
                printer={printer}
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
        <span>{t('footer.elements', { count: doc.elements.length })}</span>
        <span className="sep">·</span>
        <span>
          {selected
            ? `${t('footer.selected', { type: t(elementTypeKey(selected.type)) })}${
                isElementHidden(editorState, selected.id) ? ` · ${t('layers.hidden')}` : ''
              }${isElementLocked(editorState, selected.id) ? ` · ${t('layers.locked')}` : ''}`
            : t('footer.nothingSelected')}
        </span>
        <div className="spacer" />
        <button type="button" className="printer-chip" onClick={() => setTab('label')}>
          <span className={printer.connected ? 'printer-dot connected' : 'printer-dot'} />
          {printer.connected
            ? t('footer.printerConnected', { name: printer.connected.name ?? printer.connected.address })
            : t('footer.printerNone')}
        </button>
        <span className="version">v0.1</span>
      </footer>

      {toast && <div className={`toast ${toast.kind}`}>{toast.text}</div>}

      <TemplatesGallery
        open={templatesOpen}
        onClose={() => setTemplatesOpen(false)}
        onLoad={loadTemplate}
      />
    </div>
  );
}
