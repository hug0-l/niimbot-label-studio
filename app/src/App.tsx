import { useCallback, useEffect, useRef, useState } from 'react';
import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import type { ElementType, ImageElement, LabelDocument, LabelElement } from './types';
import {
  adaptDocumentToSize,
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
import { openProjectFile, pickPdfFile, saveProjectFile } from './lib/projectFiles';
import { printLabel, rasterizePdfPage } from './lib/tauri';
import { elementTypeKey, useI18n } from './i18n';
import { usePrinter } from './hooks/usePrinter';
import { usePrintQueue } from './hooks/usePrintQueue';
import { DEFAULT_PAPER_FORM } from './paper';
import type { PaperForm } from './paper';
import {
  isElementHidden,
  isElementLocked,
  patchElementEditorState,
  removeElementEditorState,
} from './editorState';
import type { EditorStateMap } from './editorState';
import {
  buildProjectFile,
  parseProjectFile,
  projectFileName,
  projectNameFromFile,
  serializeProjectFile,
} from './project';
import type { ProjectFile, ProjectMeta, ProjectUiState } from './project';
import { readRoll, writeRoll } from './lib/roll';
import type { RollSnapshot } from './lib/roll';
import {
  DEFAULT_SNAP_SETTINGS,
  SNAP_STORAGE_KEY,
  parseSnapSettings,
  serializeSnapSettings,
} from './snap';
import type { SnapSettings } from './snap';
import {
  CUT_PREVIEW_STORAGE_KEY,
  CUT_RADIUS_STORAGE_KEY,
  DEFAULT_CUT_RADIUS_MM,
  SAFE_AREA_STORAGE_KEY,
  SAFE_MARGIN_MM,
  SAFE_MARGIN_STORAGE_KEY,
  parseCutPreviewEnabled,
  parseCutRadiusMm,
  parseSafeAreaEnabled,
  parseSafeMarginMm,
  serializeCutPreviewEnabled,
  serializeSafeAreaEnabled,
} from './safeArea';
import { resolveValues } from './lib/expression';
import {
  applyModelDefaults,
  effectiveMaxWidthMm,
  printableWidthMm,
  profileForModel,
  readModelId,
  sanitizeModelId,
  writeModelId,
} from './printerProfile';
import { fitPrintRotation, normalizeRotation } from './rotation';
import type { Rotation } from './rotation';
import { isRollCanvas } from './lib/rollAuto';
import { CanvasStage } from './components/CanvasStage';
import type { CanvasStageHandle } from './components/CanvasStage';
import type { ElementPatch } from './components/ElementNode';
import { ContextMenu } from './components/ContextMenu';
import type { ContextMenuItem } from './components/ContextMenu';
import { Toolbar } from './components/Toolbar';
import { Palette } from './components/Palette';
import { PropertiesPanel } from './components/PropertiesPanel';
import { ValuesEditor } from './components/ValuesEditor';
import { LabelSettings } from './components/LabelSettings';
import { PrintPanel } from './components/PrintPanel';
import { LayersPanel } from './components/LayersPanel';
import { DataPanel } from './components/DataPanel';
import { TemplatesGallery } from './components/TemplatesGallery';

type Tab = 'element' | 'layers' | 'values' | 'label' | 'print' | 'data';
type ToastKind = 'info' | 'success' | 'error';

interface Toast {
  text: string;
  kind: ToastKind;
}

const TABS: Array<{ id: Tab; labelKey: string }> = [
  { id: 'element', labelKey: 'app.tabElement' },
  { id: 'layers', labelKey: 'app.tabLayers' },
  { id: 'values', labelKey: 'app.tabValues' },
  { id: 'label', labelKey: 'app.tabLabel' },
  { id: 'print', labelKey: 'app.tabPrint' },
  { id: 'data', labelKey: 'app.tabData' },
];

/** localStorage slot for the autosaved draft of the current project. */
const DRAFT_KEY = 'niimbot.draft';
/** localStorage slot for the actual-size display calibration factor. */
const CALIBRATION_KEY = 'niimbot.calibration';

function readCalibration(): number {
  try {
    const value = Number(localStorage.getItem(CALIBRATION_KEY));
    return Number.isFinite(value) && value >= 0.5 && value <= 2 ? value : 1;
  } catch {
    return 1;
  }
}

function writeCalibration(factor: number): void {
  try {
    localStorage.setItem(CALIBRATION_KEY, String(factor));
  } catch {
    // Calibration is best-effort; storage may be unavailable in private mode.
  }
}

/** Read the persisted snap toggle and grid size. */
function readSnap(): SnapSettings {
  try {
    return parseSnapSettings(localStorage.getItem(SNAP_STORAGE_KEY));
  } catch {
    return DEFAULT_SNAP_SETTINGS;
  }
}

function writeSnap(settings: SnapSettings): void {
  try {
    localStorage.setItem(SNAP_STORAGE_KEY, serializeSnapSettings(settings));
  } catch {
    // Snapping is best-effort; storage may be unavailable in private mode.
  }
}

/** Read the persisted safe-area toggle (default on). */
function readSafeArea(): boolean {
  try {
    return parseSafeAreaEnabled(localStorage.getItem(SAFE_AREA_STORAGE_KEY));
  } catch {
    return true;
  }
}

function writeSafeArea(enabled: boolean): void {
  try {
    localStorage.setItem(SAFE_AREA_STORAGE_KEY, serializeSafeAreaEnabled(enabled));
  } catch {
    // The design guide is best-effort; storage may be unavailable.
  }
}

/** Read the persisted safe margin in mm (default 0.9). */
function readSafeMargin(): number {
  try {
    return parseSafeMarginMm(localStorage.getItem(SAFE_MARGIN_STORAGE_KEY));
  } catch {
    return SAFE_MARGIN_MM;
  }
}

/** Read the persisted cut-preview toggle (default off). */
function readCutPreview(): boolean {
  try {
    return parseCutPreviewEnabled(localStorage.getItem(CUT_PREVIEW_STORAGE_KEY));
  } catch {
    return false;
  }
}

function writeCutPreview(enabled: boolean): void {
  try {
    localStorage.setItem(CUT_PREVIEW_STORAGE_KEY, serializeCutPreviewEnabled(enabled));
  } catch {
    // The guide is best-effort; storage may be unavailable.
  }
}

/** Read the persisted cut corner radius in mm (default 1.5). */
function readCutRadius(): number {
  try {
    return parseCutRadiusMm(localStorage.getItem(CUT_RADIUS_STORAGE_KEY));
  } catch {
    return DEFAULT_CUT_RADIUS_MM;
  }
}

function writeCutRadius(radiusMm: number): void {
  try {
    localStorage.setItem(CUT_RADIUS_STORAGE_KEY, String(radiusMm));
  } catch {
    // The guide is best-effort; storage may be unavailable.
  }
}

/** True when a stored draft would restore nothing new over the current state. */
function draftRepeatsCurrent(
  draft: unknown,
  doc: LabelDocument,
  editorState: EditorStateMap,
): boolean {
  try {
    const project = parseProjectFile(draft);
    return (
      deepEqual(serializeDocument(project.document), serializeDocument(doc)) &&
      deepEqual(project.editorState, editorState)
    );
  } catch {
    // Older drafts stored only the label document; compare just that.
  }
  try {
    return deepEqual(serializeDocument(parseDocument(draft)), serializeDocument(doc));
  } catch {
    return false;
  }
}

/** Structural equality (key-order independent) for the draft/current check. */
function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== typeof b) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((item, index) => deepEqual(item, b[index]));
  }
  if (a && b && typeof a === 'object') {
    const left = a as Record<string, unknown>;
    const right = b as Record<string, unknown>;
    const keys = Object.keys(left);
    if (keys.length !== Object.keys(right).length) return false;
    return keys.every((key) => deepEqual(left[key], right[key]));
  }
  return false;
}

function readDraft(): unknown {
  try {
    const raw = localStorage.getItem(DRAFT_KEY);
    return raw ? (JSON.parse(raw) as unknown) : null;
  } catch {
    return null;
  }
}

function writeDraft(project: ProjectFile): void {
  try {
    localStorage.setItem(DRAFT_KEY, serializeProjectFile(project));
  } catch {
    // Autosave is best-effort: storage may be full (embedded images) or unavailable.
  }
}

function clearDraft(): void {
  try {
    localStorage.removeItem(DRAFT_KEY);
  } catch {
    // Storage can be unavailable (private mode); nothing to clear then.
  }
}

function newProjectMeta(): ProjectMeta {
  const now = new Date().toISOString();
  return { name: '', created: now, modified: now };
}

export default function App() {
  const { t } = useI18n();
  const printer = usePrinter();
  const [doc, setDoc] = useState<LabelDocument>(() => createStarterDocument());
  // 16-level grayscale print preference (only offered when the printer
  // advertises gray support in its capabilities).
  const [grayPrint, setGrayPrint] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem('niimbot.grayPrint') === '1';
    } catch {
      return false;
    }
  });
  const changeGrayPrint = useCallback((value: boolean) => {
    setGrayPrint(value);
    try {
      window.localStorage.setItem('niimbot.grayPrint', value ? '1' : '0');
    } catch {
      // Preference persistence is best effort.
    }
  }, []);
  const grayAvailable = printer.connected?.gray_supported === true;
  // D11 Pro R5 RFID unlock through the USB-CDC debug console (`#20001`).
  // The console is a separate USB CDC port (VID:PID 3513:0001, e.g. COM5);
  // the flag it sets is cleared at PrintEnd, so the line is re-sent before
  // every print job (1-bit and 16-level grayscale alike) while enabled.
  const [consolePort, setConsolePort] = useState<string>(() => {
    try {
      return window.localStorage.getItem('niimbot.consolePort') ?? '';
    } catch {
      return '';
    }
  });
  const changeConsolePort = useCallback((value: string) => {
    setConsolePort(value);
    try {
      window.localStorage.setItem('niimbot.consolePort', value);
    } catch {
      // Preference persistence is best effort.
    }
  }, []);
  const [unlockBeforePrint, setUnlockBeforePrint] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem('niimbot.unlockBeforePrint') === '1';
    } catch {
      return false;
    }
  });
  const changeUnlockBeforePrint = useCallback((value: boolean) => {
    setUnlockBeforePrint(value);
    try {
      window.localStorage.setItem('niimbot.unlockBeforePrint', value ? '1' : '0');
    } catch {
      // Preference persistence is best effort.
    }
  }, []);
  const unlockConsolePort =
    unlockBeforePrint && consolePort.trim() ? consolePort.trim() : null;
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Additional selection for multi-select actions (context menu, Ctrl+click).
  const [extraSelected, setExtraSelected] = useState<string[]>([]);
  // Open canvas context menu, positioned at the cursor.
  const [menu, setMenu] = useState<{ x: number; y: number; targetId: string | null } | null>(null);
  // Internal clipboard for element copy/paste (never touches the OS clipboard).
  const clipboardRef = useRef<LabelElement[]>([]);
  const [clipboardCount, setClipboardCount] = useState(0);
  // Last RFID roll snapshot, so the Data tab can estimate the batch.
  const [roll, setRoll] = useState<RollSnapshot | null>(readRoll);
  const [tab, setTab] = useState<Tab>('element');
  const [zoom, setZoom] = useState(1);
  // Actual-size (1:1) zoom model and its display calibration factor.
  const [actualSize, setActualSize] = useState(false);
  const [calibration, setCalibration] = useState(readCalibration);
  const [snap, setSnap] = useState<SnapSettings>(readSnap);
  // Safe-area design guides: printable-width strip and safe-margin rectangle.
  const [safeArea, setSafeArea] = useState(readSafeArea);
  const [safeMarginMm] = useState(readSafeMargin);
  // Cut preview: simulated rounded die-cut, with its own toggle and radius.
  const [cutPreview, setCutPreview] = useState(readCutPreview);
  const [cutRadiusMm, setCutRadiusMm] = useState(readCutRadius);
  const [projectMeta, setProjectMeta] = useState<ProjectMeta>(newProjectMeta);
  const [toast, setToast] = useState<Toast | null>(null);
  // True while the toast plays its exit animation, just before removal.
  const [toastClosing, setToastClosing] = useState(false);
  const [backendBusy, setBackendBusy] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);
  // True when the document has edits that were not saved/opened yet.
  const [dirty, setDirty] = useState(false);
  // Editor-only element metadata (name / hidden / locked), keyed by element id.
  const [editorState, setEditorState] = useState<EditorStateMap>({});
  // Selected printer model profile; persisted in localStorage and the project file.
  const [modelId, setModelId] = useState(readModelId);
  // Paper form of the loaded roll; persisted in the project file (default gap).
  const [paperType, setPaperType] = useState<PaperForm>(DEFAULT_PAPER_FORM);
  const stageRef = useRef<CanvasStageHandle>(null);
  const draftAskedRef = useRef(false);

  const selected = doc.elements.find((e) => e.id === selectedId) ?? null;
  const selectedIds = selectedId
    ? [
        selectedId,
        ...extraSelected.filter(
          (id) => id !== selectedId && doc.elements.some((e) => e.id === id),
        ),
      ]
    : [];
  const model = profileForModel(modelId);

  useEffect(() => {
    if (!toast) return;
    // Hold the toast, then mark it closing for the 160 ms exit animation.
    const close = window.setTimeout(() => setToastClosing(true), 3400);
    const remove = window.setTimeout(() => setToast(null), 3560);
    return () => {
      window.clearTimeout(close);
      window.clearTimeout(remove);
    };
  }, [toast]);

  const notify = (text: string, kind: ToastKind = 'info') => {
    setToastClosing(false);
    setToast({ text, kind });
  };

  // Jobs run one at a time while the printer is connected; the queue waits
  // across link drops and app restarts and is shown on the Print tab.
  const printQueue = usePrintQueue(
    printer.linkState === 'connected' && printer.connected !== null,
    notify,
    unlockConsolePort,
  );
  const canPrint = printer.desktop && printer.linkState === 'connected' && printer.connected !== null;

  /**
   * Documents loaded from older drafts may carry a print rotation that cannot
   * fit the current model's head (e.g. a landscape label with rotation 0).
   * Turn it a quarter clockwise before printing so the short side faces the head.
   */
  const printableDoc = useCallback(
    (source: LabelDocument): LabelDocument => {
      const fitted = fitPrintRotation(
        source.width_mm,
        source.height_mm,
        source.print_rotation,
        effectiveMaxWidthMm(profileForModel(modelId).spec),
      );
      return fitted === normalizeRotation(source.print_rotation)
        ? source
        : { ...source, print_rotation: fitted };
    },
    [modelId],
  );

  /** Print the label currently on the canvas (queued like every other job). */
  const printCurrent = useCallback(() => {
    const printable = printableDoc(doc);
    if (printable !== doc) setDoc(printable);
    const json = JSON.stringify(
      serializeDocument({ ...printable, values: resolveValues(doc.values).resolved }),
    );
    const title = t('queue.currentLabel', { width: doc.width_mm, height: doc.height_mm });
    printQueue.enqueueLabel(json, title, grayPrint && grayAvailable);
    notify(t('queue.queuedToast', { title }), 'info');
  }, [doc, printableDoc, t, printQueue, notify, grayPrint, grayAvailable]);

  /** Apply an edit and mark the document as unsaved. */
  const editDoc = useCallback((updater: (d: LabelDocument) => LabelDocument) => {
    setDoc(updater);
    setDirty(true);
  }, []);

  /** Restore the editor UI state carried by a project (or autosaved draft). */
  const restoreUi = useCallback((ui: ProjectUiState) => {
    setSelectedId(ui.selectedId);
    setTab(ui.activeTab);
    setZoom(ui.zoom);
    const id = sanitizeModelId(ui.modelId);
    setModelId(id);
    writeModelId(id);
    setPaperType(ui.paperType ?? DEFAULT_PAPER_FORM);
  }, []);

  // Autosave the full project (document + editor state + ui) so a reload can
  // offer to restore it. Debounced; ui-only changes refresh the draft too.
  useEffect(() => {
    if (!dirty) return;
    const timer = window.setTimeout(() => {
      const modified = new Date().toISOString();
      writeDraft(
        buildProjectFile(
          doc,
          editorState,
          { selectedId, activeTab: tab, zoom, modelId, paperType },
          { ...projectMeta, modified },
        ),
      );
    }, 400);
    return () => window.clearTimeout(timer);
  }, [doc, editorState, selectedId, tab, zoom, modelId, paperType, projectMeta, dirty]);

  // Offer to restore a draft from a previous session, once.
  useEffect(() => {
    if (draftAskedRef.current) return;
    draftAskedRef.current = true;
    const draft = readDraft();
    if (draft === null) return;

    // A draft that only repeats what is already on screen has nothing to
    // restore, so skip the prompt (and keep the draft untouched).
    if (draftRepeatsCurrent(draft, doc, editorState)) return;

    if (!window.confirm(t('app.restoreDraft'))) {
      clearDraft();
      return;
    }
    // Restoring is not an edit: leave the document clean so autosave does not
    // immediately rewrite the draft; the next real edit will save it again.
    try {
      const project = parseProjectFile(draft);
      setDoc(project.document);
      setEditorState(project.editorState);
      restoreUi(project.ui);
      setProjectMeta(project.meta);
      setDirty(false);
      // The draft is now the live document; clear it so the next launch does
      // not ask again. The next real edit re-creates it through autosave.
      clearDraft();
    } catch {
      // Older drafts stored only the label document; keep restoring those.
      const legacy =
        draft !== null &&
        typeof draft === 'object' &&
        Array.isArray((draft as Record<string, unknown>).elements);
      if (!legacy) {
        clearDraft();
        return;
      }
      try {
        setDoc(parseDocument(draft));
        setSelectedId(null);
        setEditorState({});
        setDirty(false);
        clearDraft();
      } catch {
        clearDraft();
      }
    }
    // `doc` is the initial document on mount; the ref guard keeps this once-only.
  }, [t, restoreUi]);

  /** Select an element; `additive` toggles it in the multi-selection. */
  const selectElement = useCallback(
    (id: string | null, additive = false) => {
      if (!id) {
        setSelectedId(null);
        setExtraSelected([]);
        return;
      }
      if (!additive) {
        setSelectedId(id);
        setExtraSelected([]);
        setTab('element');
        return;
      }
      const current = selectedId ? [selectedId, ...extraSelected] : [];
      if (current.includes(id)) {
        const rest = current.filter((item) => item !== id);
        setSelectedId(rest[rest.length - 1] ?? null);
        setExtraSelected(rest.slice(0, -1));
      } else {
        if (!selectedId) setSelectedId(id);
        else setExtraSelected((extra) => [...extra, id]);
        setTab('element');
      }
    },
    [selectedId, extraSelected],
  );

  /** Layers-list selection: keep the layers tab open. */
  const selectLayer = (id: string | null) => {
    setSelectedId(id);
    setExtraSelected([]);
  };

  const updateElement = useCallback((id: string, patch: ElementPatch) => {
    editDoc((d) => ({
      ...d,
      elements: d.elements.map((e) => (e.id === id ? ({ ...e, ...patch } as LabelElement) : e)),
    }));
  }, [editDoc]);

  /** Delete every element in `ids` (the selection is cleared accordingly). */
  const deleteIds = useCallback(
    (ids: string[]) => {
      if (ids.length === 0) return;
      editDoc((d) => ({ ...d, elements: d.elements.filter((e) => !ids.includes(e.id)) }));
      setSelectedId((current) => (current && ids.includes(current) ? null : current));
      setExtraSelected((extra) => extra.filter((id) => !ids.includes(id)));
      setEditorState((state) =>
        ids.reduce((acc, id) => removeElementEditorState(acc, id), state),
      );
    },
    [editDoc],
  );

  const deleteElement = useCallback((id: string) => deleteIds([id]), [deleteIds]);

  const setHiddenFor = useCallback((ids: string[], hidden: boolean) => {
    if (ids.length === 0) return;
    setEditorState((state) =>
      ids.reduce((acc, id) => patchElementEditorState(acc, id, { hidden }), state),
    );
    setDirty(true);
  }, []);

  const setLockedFor = useCallback((ids: string[], locked: boolean) => {
    if (ids.length === 0) return;
    setEditorState((state) =>
      ids.reduce((acc, id) => patchElementEditorState(acc, id, { locked }), state),
    );
    setDirty(true);
  }, []);

  const toggleHidden = useCallback((id: string) => {
    setEditorState((state) =>
      patchElementEditorState(state, id, { hidden: !(state[id]?.hidden === true) }),
    );
    setDirty(true);
  }, []);

  const toggleLocked = useCallback((id: string) => {
    setEditorState((state) =>
      patchElementEditorState(state, id, { locked: !(state[id]?.locked === true) }),
    );
    setDirty(true);
  }, []);

  /** Rename a layer; persisted in editor state (project file), never in the label JSON. */
  const renameLayer = useCallback((id: string, name: string) => {
    setEditorState((state) => patchElementEditorState(state, id, { name }));
    setDirty(true);
  }, []);

  const updateCalibration = useCallback((factor: number) => {
    setCalibration(factor);
    writeCalibration(factor);
  }, []);

  const updateSnap = useCallback((next: SnapSettings) => {
    setSnap(next);
    writeSnap(next);
  }, []);

  const updateSafeArea = useCallback((enabled: boolean) => {
    setSafeArea(enabled);
    writeSafeArea(enabled);
  }, []);

  const updateCutPreview = useCallback((enabled: boolean) => {
    setCutPreview(enabled);
    writeCutPreview(enabled);
  }, []);

  const updateCutRadius = useCallback((radiusMm: number) => {
    setCutRadiusMm(radiusMm);
    writeCutRadius(radiusMm);
  }, []);

  /** Select a printer model; remembered across sessions in localStorage.
   * Document DPI and the default print turn follow the model so templates and
   * existing designs print at the right physical scale on 203/300 dpi models. */
  const changeModel = useCallback(
    (id: string) => {
      const next = sanitizeModelId(id);
      setModelId(next);
      writeModelId(next);
      const spec = profileForModel(next).spec;
      editDoc((d) => ({
        ...d,
        dpi: spec.dpi,
        print_rotation: normalizeRotation(spec.printDirection),
      }));
    },
    [editDoc],
  );

  /** Apply the selected model's resolution and width limit to the document. */
  const applyDefaults = useCallback(() => {
    editDoc((d) => applyModelDefaults(d, profileForModel(modelId).spec));
  }, [editDoc, modelId]);

  /**
   * Label geometry/settings changes. When the size changes orientation (or a
   * preset switches from portrait to landscape), keep the print rotation on a
   * quarter turn that still fits the print head.
   */
  const changeLabel = useCallback(
    (
      patch: Partial<
        Pick<LabelDocument, 'width_mm' | 'height_mm' | 'dpi' | 'print_rotation'>
      >,
    ) => {
      editDoc((d) => {
        const next = { ...d, ...patch };
        if (
          (patch.width_mm !== undefined || patch.height_mm !== undefined) &&
          patch.print_rotation === undefined
        ) {
          next.print_rotation = fitPrintRotation(
            next.width_mm,
            next.height_mm,
            next.print_rotation,
            effectiveMaxWidthMm(profileForModel(modelId).spec),
          );
        }
        return next;
      });
    },
    [editDoc, modelId],
  );

  /** Directly set the clockwise print turn (0/90/180/270). */
  const changePrintRotation = useCallback(
    (rotation: Rotation) => {
      editDoc((d) => ({ ...d, print_rotation: rotation }));
    },
    [editDoc],
  );

  /**
   * Apply a paper/roll size and adapt the design to it: elements scale and
   * clamp inside the new label, and the print rotation is refitted to the
   * model's head. Used by paper presets and the RFID auto-apply flow.
   */
  const applyLabelSize = useCallback(
    (widthMm: number, heightMm: number) => {
      editDoc((d) => {
        const spec = profileForModel(modelId).spec;
        const adapted = adaptDocumentToSize(d, widthMm, heightMm);
        return {
          ...adapted,
          print_rotation: fitPrintRotation(
            adapted.width_mm,
            adapted.height_mm,
            adapted.print_rotation,
            effectiveMaxWidthMm(spec),
          ),
        };
      });
    },
    [editDoc, modelId],
  );

  /** Move one element up/down in the stack (up = towards the front). */
  const moveLayer = useCallback((id: string, dir: 'up' | 'down') => {
    editDoc((d) => {
      const index = d.elements.findIndex((e) => e.id === id);
      const target = dir === 'up' ? index + 1 : index - 1;
      if (index < 0 || target < 0 || target >= d.elements.length) return d;
      const elements = [...d.elements];
      const [el] = elements.splice(index, 1);
      elements.splice(target, 0, el);
      return { ...d, elements };
    });
  }, [editDoc]);

  /** Apply a new document order coming from the layers panel (bottom-most first). */
  const reorderLayers = useCallback((idsBottomFirst: string[]) => {
    editDoc((d) => {
      const byId = new Map(d.elements.map((e) => [e.id, e]));
      const elements = idsBottomFirst
        .map((id) => byId.get(id))
        .filter((e): e is LabelElement => e !== undefined);
      if (elements.length !== d.elements.length) return d;
      return { ...d, elements };
    });
  }, [editDoc]);

  /** Duplicate every element in `ids`, keeping each copy right above its original. */
  const duplicateIds = useCallback(
    (ids: string[]) => {
      const originals = doc.elements.filter((e) => ids.includes(e.id));
      if (originals.length === 0) return;
      const copies = originals.map((el) => duplicateElement(el));
      const byId = new Map(originals.map((el, i) => [el.id, copies[i]]));
      editDoc((d) => {
        const elements: LabelElement[] = [];
        for (const el of d.elements) {
          elements.push(el);
          const copy = byId.get(el.id);
          if (copy) elements.push(copy);
        }
        return { ...d, elements };
      });
      setSelectedId(copies[copies.length - 1].id);
      setExtraSelected(copies.slice(0, -1).map((copy) => copy.id));
      setTab('element');
    },
    [doc.elements, editDoc],
  );

  const duplicate = (id: string) => duplicateIds([id]);

  const zOrder = (id: string, dir: 'up' | 'down' | 'front' | 'back') => {
    editDoc((d) => {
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

  /** Bring the whole selection to the front or send it to the back. */
  const zOrderIds = useCallback(
    (ids: string[], dir: 'front' | 'back') => {
      editDoc((d) => {
        const chosen = d.elements.filter((e) => ids.includes(e.id));
        if (chosen.length === 0) return d;
        const rest = d.elements.filter((e) => !ids.includes(e.id));
        return { ...d, elements: dir === 'front' ? [...rest, ...chosen] : [...chosen, ...rest] };
      });
    },
    [editDoc],
  );

  /** Copy elements to the internal clipboard. */
  const copyIds = useCallback(
    (ids: string[]) => {
      clipboardRef.current = doc.elements
        .filter((e) => ids.includes(e.id))
        .map((element) => ({ ...element }));
      setClipboardCount(clipboardRef.current.length);
    },
    [doc.elements],
  );

  /** Paste the clipboard, offset by 1 mm like Duplicate. */
  const pasteClipboard = useCallback(() => {
    if (clipboardRef.current.length === 0) return;
    const copies = clipboardRef.current.map((element) => duplicateElement(element));
    editDoc((d) => ({ ...d, elements: [...d.elements, ...copies] }));
    setSelectedId(copies[copies.length - 1].id);
    setExtraSelected(copies.slice(0, -1).map((copy) => copy.id));
    setTab('element');
  }, [editDoc]);

  const selectAll = useCallback(() => {
    if (doc.elements.length === 0) return;
    const last = doc.elements[doc.elements.length - 1];
    setSelectedId(last.id);
    setExtraSelected(doc.elements.slice(0, -1).map((element) => element.id));
  }, [doc.elements]);

  const openMenu = useCallback((x: number, y: number, targetId: string | null) => {
    setMenu({ x, y, targetId });
  }, []);

  /** Elements a context menu action applies to. */
  const menuIds = menu?.targetId
    ? selectedIds.includes(menu.targetId)
      ? selectedIds
      : [menu.targetId]
    : [];
  const menuAllLocked =
    menuIds.length > 0 && menuIds.every((id) => isElementLocked(editorState, id));
  const menuAllHidden =
    menuIds.length > 0 && menuIds.every((id) => isElementHidden(editorState, id));

  const menuItems: ContextMenuItem[] = !menu
    ? []
    : menu.targetId
      ? [
          { id: 'duplicate', label: t('menu.duplicate'), shortcut: 'Ctrl+D' },
          { id: 'delete', label: t('menu.delete'), shortcut: 'Del', danger: true },
          { id: 'copy', label: t('menu.copy'), shortcut: 'Ctrl+C', separatorBefore: true },
          {
            id: 'paste',
            label: t('menu.paste'),
            shortcut: 'Ctrl+V',
            disabled: clipboardCount === 0,
          },
          { id: 'front', label: t('menu.bringToFront'), separatorBefore: true },
          { id: 'back', label: t('menu.sendToBack') },
          {
            id: menuAllLocked ? 'unlock' : 'lock',
            label: menuAllLocked ? t('menu.unlock') : t('menu.lock'),
            separatorBefore: true,
          },
          {
            id: menuAllHidden ? 'show' : 'hide',
            label: menuAllHidden ? t('menu.show') : t('menu.hide'),
          },
        ]
      : [
          {
            id: 'paste',
            label: t('menu.paste'),
            shortcut: 'Ctrl+V',
            disabled: clipboardCount === 0,
          },
          {
            id: 'selectAll',
            label: t('menu.selectAll'),
            shortcut: 'Ctrl+A',
            disabled: doc.elements.length === 0,
          },
          { id: 'fit', label: t('menu.fit'), separatorBefore: true },
          { id: 'actualSize', label: t('menu.actualSize') },
        ];

  const onMenuAction = (action: string) => {
    const ids = menuIds;
    setMenu(null);
    switch (action) {
      case 'duplicate':
        duplicateIds(ids);
        break;
      case 'delete':
        deleteIds(ids);
        break;
      case 'copy':
        copyIds(ids);
        break;
      case 'paste':
        pasteClipboard();
        break;
      case 'front':
        zOrderIds(ids, 'front');
        break;
      case 'back':
        zOrderIds(ids, 'back');
        break;
      case 'lock':
        setLockedFor(ids, true);
        break;
      case 'unlock':
        setLockedFor(ids, false);
        break;
      case 'hide':
        setHiddenFor(ids, true);
        break;
      case 'show':
        setHiddenFor(ids, false);
        break;
      case 'selectAll':
        selectAll();
        break;
      case 'fit':
        setActualSize(false);
        setZoom(1);
        break;
      case 'actualSize':
        setActualSize(true);
        setZoom(1);
        break;
      default:
    }
  };

  /** Persist the roll snapshot shared with the Data tab. */
  const applyRoll = useCallback((next: RollSnapshot | null) => {
    setRoll(next);
    writeRoll(next);
  }, []);

  const addElement = (type: ElementType) => {
    const el = createElement(type, doc);
    editDoc((d) => ({ ...d, elements: [...d.elements, el] }));
    setSelectedId(el.id);
    setTab('element');
  };

  const addImage = async () => {
    const data = await pickImageDataUrl();
    if (!data) return;
    const el = { ...createElement('image', doc), path: data } as ImageElement;
    editDoc((d) => ({ ...d, elements: [...d.elements, el] }));
    setSelectedId(el.id);
    setTab('element');
  };

  const pickImageFor = async (id: string) => {
    const data = await pickImageDataUrl();
    if (data) updateElement(id, { path: data });
  };

  /** Rasterize a PDF page (default the first) and use it as the image source. */
  const pickPdfFor = async (id: string) => {
    const path = await pickPdfFile();
    if (!path) return;
    try {
      let info = await rasterizePdfPage(path);
      if (info.page_count > 1) {
        try {
          const answer = window.prompt(
            t('props.pdfPagePrompt', { pages: info.page_count }),
            '1',
          );
          const pageNumber = Number(answer);
          if (
            Number.isFinite(pageNumber) &&
            pageNumber >= 1 &&
            pageNumber <= info.page_count &&
            pageNumber !== 1
          ) {
            info = await rasterizePdfPage(path, pageNumber - 1);
          }
        } catch {
          // Prompt unavailable: keep page 1.
        }
      }
      updateElement(id, { path: info.data_url });
      notify(
        t('props.pdfImported', { page: info.page_index + 1, pages: info.page_count || 1 }),
        'success',
      );
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err);
      notify(`${t('props.pdfImportFailed')}: ${detail}`, 'error');
    }
  };

  const newDocument = () => {
    if (dirty && !window.confirm(t('app.confirmNew'))) {
      return;
    }
    setDoc(createBlankDocument());
    setSelectedId(null);
    setEditorState({});
    setTab('element');
    setZoom(1);
    setPaperType(DEFAULT_PAPER_FORM);
    setProjectMeta(newProjectMeta());
    setDirty(false);
    clearDraft();
  };

  const openDocument = async () => {
    if (dirty && !window.confirm(t('app.confirmOpen'))) {
      return;
    }
    const file = await readTextFile('.json,application/json');
    if (!file) return;
    try {
      const parsed = parseDocument(JSON.parse(file.text));
      setDoc(parsed);
      setSelectedId(null);
      setEditorState({});
      setDirty(false);
      clearDraft();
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

  const openProject = async () => {
    if (dirty && !window.confirm(t('app.confirmOpen'))) {
      return;
    }
    const file = await openProjectFile();
    if (!file) return;
    try {
      const project = parseProjectFile(JSON.parse(file.text));
      setDoc(project.document);
      setEditorState(project.editorState);
      restoreUi(project.ui);
      setProjectMeta({
        ...project.meta,
        name: project.meta.name || projectNameFromFile(file.name),
      });
      setDirty(false);
      clearDraft();
      notify(t('app.projectOpened', { name: file.name }), 'success');
    } catch (err) {
      notify(
        t('app.projectOpenFailed', {
          name: file.name,
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const saveProject = async () => {
    const modified = new Date().toISOString();
    const meta = { ...projectMeta, name: projectMeta.name || 'label', modified };
    const project = buildProjectFile(
      doc,
      editorState,
      { selectedId, activeTab: tab, zoom, modelId, paperType },
      meta,
    );
    try {
      const saved = await saveProjectFile(serializeProjectFile(project), projectFileName(meta));
      if (!saved) return;
      setProjectMeta({ ...meta, name: projectNameFromFile(saved) });
      setDirty(false);
      clearDraft();
      notify(t('app.projectSaved', { name: saved }), 'success');
    } catch (err) {
      notify(
        t('app.projectSaveFailed', { error: err instanceof Error ? err.message : String(err) }),
        'error',
      );
    }
  };

  const loadTemplate = (template: LabelDocument, name: string) => {
    const spec = profileForModel(modelId).spec;
    // When the document is already on a physical roll canvas, adapt the
    // template to that paper size instead of replacing it with the template's
    // native size. A default/unsized canvas keeps the template's own size.
    const target = isRollCanvas(doc, spec)
      ? {
          ...adaptDocumentToSize(template, doc.width_mm, doc.height_mm),
        }
      : template;
    setDoc({
      ...target,
      // Templates are authored in millimetres; rasterise at the selected
      // model's resolution so 203 dpi models do not print at 300 dpi scale.
      dpi: spec.dpi,
      print_rotation: fitPrintRotation(
        target.width_mm,
        target.height_mm,
        target.print_rotation,
        effectiveMaxWidthMm(spec),
      ),
    });
    setSelectedId(null);
    setEditorState({});
    setTab('element');
    // Template content is not saved to a file yet, so it counts as unsaved.
    setDirty(true);
    notify(t('app.templateLoaded', { name }), 'success');
  };

  const saveDocument = () => {
    const json = `${JSON.stringify(serializeDocument(doc), null, 2)}\n`;
    downloadText(json, 'label.json');
    setDirty(false);
    clearDraft();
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

  /** Mail merge preview: apply a row's values to the document. */
  const applyValues = useCallback((values: Record<string, string>) => {
    editDoc((d) => ({ ...d, values }));
  }, [editDoc]);

  /** Mail merge export: draw each row on the canvas and download one PNG. */
  const exportRows = useCallback(
    async (rows: Array<Record<string, string>>, names: string[]) => {
      const dpi = doc.dpi;
      const before = doc.values;
      let exported = 0;
      try {
        for (let i = 0; i < rows.length; i += 1) {
          setDoc((d) => ({ ...d, values: rows[i] }));
          // Let React commit the new values to the Konva stage before exporting.
          await new Promise<void>((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
          );
          const url = stageRef.current?.exportPng(dpi);
          if (!url) break;
          downloadDataUrl(url, names[i] ?? `label_${i + 1}.png`);
          exported += 1;
          // Give the browser time to start each download.
          await new Promise((resolve) => window.setTimeout(resolve, 120));
        }
      } finally {
        setDoc((d) => ({ ...d, values: before }));
      }
      if (exported === rows.length && rows.length > 0) {
        notify(t('data.exported', { count: exported }), 'success');
      } else {
        notify(t('app.exportFailed'), 'error');
      }
    },
    [doc.dpi, doc.values, t],
  );

  /** Mail merge print: queue one document per row and send the batch. */
  const printRows = useCallback(
    async (rows: Array<Record<string, string>>, copies: number) => {
      // The Rust renderer substitutes values literally, so evaluate value
      // expressions here: the printed label matches the canvas preview.
      const printable = printableDoc(doc);
      const labels = rows.map((values) =>
        JSON.stringify(
          serializeDocument({ ...printable, values: resolveValues(values).resolved }),
        ),
      );
      const title = t('queue.batchTitle', { count: rows.length });
      printQueue.enqueueBatch(labels, copies, title);
      notify(t('queue.queuedToast', { title }), 'info');
    },
    [doc, printableDoc, t, printQueue, notify],
  );

  const testBackend = async () => {
    setBackendBusy(true);
    try {
      const message = await printLabel(
        JSON.stringify(serializeDocument(printableDoc(doc))),
        false,
        unlockConsolePort,
      );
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
      if (mod && event.shiftKey && event.key.toLowerCase() === 's') {
        event.preventDefault();
        void saveProject();
        return;
      }
      if (mod && event.shiftKey && event.key.toLowerCase() === 'o') {
        event.preventDefault();
        void openProject();
        return;
      }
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
      // Shift+F10 / the context-menu key opens the menu for the selection.
      if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
        event.preventDefault();
        const anchor = selectedId ? stageRef.current?.contextAnchor(selectedId) : null;
        setMenu({
          x: anchor?.x ?? window.innerWidth / 2,
          y: anchor?.y ?? window.innerHeight / 2,
          targetId: selectedId,
        });
        return;
      }
      if (mod && event.key.toLowerCase() === 'c' && selectedIds.length > 0) {
        event.preventDefault();
        copyIds(selectedIds);
        return;
      }
      if (mod && event.key.toLowerCase() === 'v' && clipboardRef.current.length > 0) {
        event.preventDefault();
        pasteClipboard();
        return;
      }
      if (mod && event.key.toLowerCase() === 'd' && selectedIds.length > 0) {
        event.preventDefault();
        duplicateIds(selectedIds);
        return;
      }
      if (mod && event.key.toLowerCase() === 'a') {
        event.preventDefault();
        selectAll();
        return;
      }
      if (selectedIds.length === 0) return;
      if (event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
        event.preventDefault();
        moveLayer(selectedIds[selectedIds.length - 1], event.key === 'ArrowUp' ? 'up' : 'down');
        return;
      }
      if (event.key === 'Delete' || event.key === 'Backspace') {
        event.preventDefault();
        deleteIds(selectedIds);
        return;
      }
      const el = selected;
      if (!el) return;
      const step = event.shiftKey ? 1 : 0.1;
      const round = (n: number) => Math.max(0, Math.round(n * 10) / 10);
      if (event.key === 'ArrowLeft') {
        event.preventDefault();
        updateElement(el.id, { x_mm: round(el.x_mm - step) });
      } else if (event.key === 'ArrowRight') {
        event.preventDefault();
        updateElement(el.id, { x_mm: round(el.x_mm + step) });
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        updateElement(el.id, { y_mm: round(el.y_mm - step) });
      } else if (event.key === 'ArrowDown') {
        event.preventDefault();
        updateElement(el.id, { y_mm: round(el.y_mm + step) });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  /** Arrow / Home / End move between tabs and follow the selected one. */
  const onTabKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>, id: Tab) => {
    const index = TABS.findIndex((tabDef) => tabDef.id === id);
    let next: Tab | null = null;
    if (event.key === 'ArrowRight') next = TABS[(index + 1) % TABS.length].id;
    else if (event.key === 'ArrowLeft') next = TABS[(index - 1 + TABS.length) % TABS.length].id;
    else if (event.key === 'Home') next = TABS[0].id;
    else if (event.key === 'End') next = TABS[TABS.length - 1].id;
    if (!next) return;
    event.preventDefault();
    setTab(next);
    document.getElementById(`tab-${next}`)?.focus();
  };

  return (
    <div className="app">
      <Toolbar
        onNew={newDocument}
        onOpen={() => void openDocument()}
        onOpenProject={() => void openProject()}
        onOpenTemplates={() => setTemplatesOpen(true)}
        onSave={saveDocument}
        onSaveProject={() => void saveProject()}
        onExport={exportPng}
        onOpenPrinter={() => setTab('print')}
        printerName={printer.displayName}
        printerState={printer.linkState}
        onPrint={printCurrent}
        canPrint={canPrint}
      />

      <div className="workspace">
        <Palette onAdd={addElement} onAddImage={() => void addImage()} />

        <CanvasStage
          ref={stageRef}
          doc={doc}
          selectedIds={selectedIds}
          editorState={editorState}
          zoom={zoom}
          actualSize={actualSize}
          calibration={calibration}
          paperType={paperType}
          printableWidthMm={printableWidthMm(model.spec)}
          printRotation={doc.print_rotation ?? 0}
          safeArea={safeArea}
          safeMarginMm={safeMarginMm}
          onSafeAreaChange={updateSafeArea}
          cutPreview={cutPreview}
          cutRadiusMm={cutRadiusMm}
          onCutPreviewChange={updateCutPreview}
          onCutRadiusChange={updateCutRadius}
          snap={snap}
          onSnapChange={updateSnap}
          onZoomChange={setZoom}
          onActualSizeChange={setActualSize}
          onCalibrationChange={updateCalibration}
          onSelect={selectElement}
          onChangeElement={updateElement}
          onContextMenu={openMenu}
        />

        <aside className="sidebar">
          <div className="tabs" role="tablist">
            {TABS.map((tabDef) => {
              const selectedTab = tab === tabDef.id;
              return (
                <button
                  key={tabDef.id}
                  id={`tab-${tabDef.id}`}
                  type="button"
                  role="tab"
                  className={selectedTab ? 'tab active' : 'tab'}
                  aria-selected={selectedTab}
                  aria-controls={`panel-${tabDef.id}`}
                  tabIndex={selectedTab ? 0 : -1}
                  onClick={() => setTab(tabDef.id)}
                  onKeyDown={(event) => onTabKeyDown(event, tabDef.id)}
                >
                  {t(tabDef.labelKey)}
                </button>
              );
            })}
          </div>
          <div className="tab-body">
            <div
              id="panel-element"
              role="tabpanel"
              aria-labelledby="tab-element"
              hidden={tab !== 'element'}
            >
              <PropertiesPanel
                doc={doc}
                element={selected}
                selectedCount={selectedIds.length}
                onChange={updateElement}
                onDelete={deleteElement}
                onDuplicate={duplicate}
                onZOrder={zOrder}
                onPickImage={(id) => void pickImageFor(id)}
                onPickPdfPage={(id) => void pickPdfFor(id)}
              />
            </div>
            <div
              id="panel-layers"
              role="tabpanel"
              aria-labelledby="tab-layers"
              hidden={tab !== 'layers'}
            >
              <LayersPanel
                elements={doc.elements}
                selectedId={selectedId}
                editorState={editorState}
                onSelect={selectLayer}
                onReorder={reorderLayers}
                onToggleHidden={toggleHidden}
                onToggleLocked={toggleLocked}
                onRename={renameLayer}
                onDelete={deleteElement}
              />
            </div>
            <div
              id="panel-values"
              role="tabpanel"
              aria-labelledby="tab-values"
              hidden={tab !== 'values'}
            >
              <ValuesEditor
                values={doc.values}
                onChange={(values) => editDoc((d) => ({ ...d, values }))}
              />
            </div>
            <div
              id="panel-label"
              role="tabpanel"
              aria-labelledby="tab-label"
              hidden={tab !== 'label'}
            >
              <LabelSettings
                doc={doc}
                onChange={changeLabel}
                modelId={modelId}
                onModelChange={changeModel}
                paperType={paperType}
                onPaperTypeChange={setPaperType}
                onApplyModelDefaults={applyDefaults}
                onApplySize={applyLabelSize}
                printer={printer}
                onRollChange={applyRoll}
                onNotify={notify}
              />
            </div>
            <div
              id="panel-print"
              role="tabpanel"
              aria-labelledby="tab-print"
              hidden={tab !== 'print'}
            >
              <PrintPanel
                doc={doc}
                modelId={modelId}
                paperType={paperType}
                printer={printer}
                queue={printQueue}
                onPrint={printCurrent}
                canPrint={canPrint}
                onPrintRotationChange={changePrintRotation}
                onTestBackend={() => void testBackend()}
                backendBusy={backendBusy}
                onOpenBatch={() => setTab('data')}
                roll={roll}
                grayPrint={grayPrint && grayAvailable}
                grayAvailable={grayAvailable}
                onGrayPrintChange={changeGrayPrint}
                consolePort={consolePort}
                unlockBeforePrint={unlockBeforePrint}
                onConsolePortChange={changeConsolePort}
                onUnlockBeforePrintChange={changeUnlockBeforePrint}
              />
            </div>
            <div
              id="panel-data"
              role="tabpanel"
              aria-labelledby="tab-data"
              hidden={tab !== 'data'}
            >
              <DataPanel
                values={doc.values}
                roll={roll}
                onApplyValues={applyValues}
                onExportRows={exportRows}
                onPrintRows={printRows}
              />
            </div>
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
        <span>{model.displayName}</span>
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
        <button type="button" className="printer-chip" onClick={() => setTab('print')}>
          <span className={printer.connected ? 'printer-dot connected' : 'printer-dot'} />
          {printer.connected
            ? t('footer.printerConnected', { name: printer.displayName ?? printer.connected.address })
            : printer.linkState === 'reconnecting'
              ? t('footer.printerReconnecting')
              : t('footer.printerNone')}
        </button>
        <span className="version">v0.1</span>
      </footer>

      {toast && (
        <div
          className={`toast ${toast.kind}${toastClosing ? ' closing' : ''}`}
          role={toast.kind === 'error' ? 'alert' : 'status'}
          aria-live={toast.kind === 'error' ? undefined : 'polite'}
        >
          {toast.text}
        </div>
      )}

      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={menu.targetId ? t('menu.elementAria') : t('menu.canvasAria')}
          items={menuItems}
          onSelect={onMenuAction}
          onClose={() => setMenu(null)}
        />
      )}

      <TemplatesGallery
        open={templatesOpen}
        onClose={() => setTemplatesOpen(false)}
        onLoad={loadTemplate}
        modelId={modelId}
      />
    </div>
  );
}
