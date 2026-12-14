import { parseDocument, serializeDocument } from './document';
import type { ElementEditorState, EditorStateMap } from './editorState';
import { isPaperForm } from './paper';
import type { PaperForm } from './paper';
import { sanitizeModelId } from './printerProfile';
import type { LabelDocument, LabelDocumentJson } from './types';

/**
 * `.niimbotproj` project file: the label document exactly as exported, plus
 * editor-only state (per-element name / hidden / locked), UI state and meta.
 *
 * The document intentionally carries no element ids (Save JSON strips them),
 * while `editorState` and `ui.selectedId` are keyed by id. To keep the two in
 * sync across a round-trip, `editorState` holds one entry per element in
 * document order: the keys are the id table. On load, ids are assigned back to
 * the parsed elements positionally before the state is applied.
 */

export const PROJECT_EXTENSION = 'niimbotproj';
export const PROJECT_VERSION = 1;

/** Tabs the editor can restore; mirrors the tab ids in App. */
export const PROJECT_TABS = ['element', 'layers', 'values', 'label', 'print', 'data'] as const;
export type ProjectTab = (typeof PROJECT_TABS)[number];

export interface ProjectUiState {
  selectedId: string | null;
  activeTab: ProjectTab;
  zoom: number;
  /** Selected printer model id; absent in projects saved before it existed. */
  modelId?: string;
  /** Paper form of the loaded roll; absent means gap (the default). */
  paperType?: PaperForm;
}

export interface ProjectMeta {
  name: string;
  created: string;
  modified: string;
}

export interface ProjectFile {
  version: 1;
  document: LabelDocumentJson;
  editorState: EditorStateMap;
  ui: ProjectUiState;
  meta: ProjectMeta;
}

/** A validated project, with element ids restored on the document. */
export interface LoadedProject {
  document: LabelDocument;
  editorState: EditorStateMap;
  ui: ProjectUiState;
  meta: ProjectMeta;
}

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 4;

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

/** Keep only the known editor fields with their valid types. */
export function sanitizeEditorEntry(raw: unknown): ElementEditorState {
  const entry: ElementEditorState = {};
  if (!isPlainObject(raw)) return entry;
  if (typeof raw.name === 'string' && raw.name.trim()) entry.name = raw.name;
  if (raw.hidden === true) entry.hidden = true;
  if (raw.locked === true) entry.locked = true;
  return entry;
}

function parseUi(raw: unknown, document: LabelDocument): ProjectUiState {
  const o = isPlainObject(raw) ? raw : {};
  const selectedId =
    typeof o.selectedId === 'string' && document.elements.some((el) => el.id === o.selectedId)
      ? o.selectedId
      : null;
  const activeTab = PROJECT_TABS.includes(o.activeTab as ProjectTab)
    ? (o.activeTab as ProjectTab)
    : 'element';
  const zoomRaw = Number(o.zoom);
  const zoom = Number.isFinite(zoomRaw) ? Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoomRaw)) : 1;
  // Older projects have no modelId; unknown ids fall back to the default model.
  const modelId = sanitizeModelId(o.modelId);
  // The paper form is optional: absent (or unknown) means gap, the default.
  const paperType = isPaperForm(o.paperType) ? o.paperType : undefined;
  return { selectedId, activeTab, zoom, modelId, ...(paperType ? { paperType } : {}) };
}

function parseMeta(raw: unknown): ProjectMeta {
  const o = isPlainObject(raw) ? raw : {};
  const now = new Date().toISOString();
  const name = typeof o.name === 'string' ? o.name : '';
  const created = typeof o.created === 'string' && o.created ? o.created : now;
  const modified = typeof o.modified === 'string' && o.modified ? o.modified : created;
  return { name, created, modified };
}

/** Parse and validate a `.niimbotproj` payload. Throws on invalid files. */
export function parseProjectFile(raw: unknown): LoadedProject {
  if (!isPlainObject(raw)) {
    throw new Error('Project file must be a JSON object.');
  }
  if (Number(raw.version) !== PROJECT_VERSION) {
    throw new Error(
      `Unsupported project version: ${String(raw.version ?? 'missing')} (expected ${PROJECT_VERSION}).`,
    );
  }
  if (!isPlainObject(raw.document)) {
    throw new Error('Project file is missing the label document.');
  }
  const document = parseDocument(raw.document);

  if (raw.editorState !== undefined && !isPlainObject(raw.editorState)) {
    throw new Error('Project editor state must be an object keyed by element id.');
  }
  // Object key order is document order (see buildProjectFile), so the nth key
  // belongs to the nth element. This restores the ids dropped from the document.
  const state = isPlainObject(raw.editorState) ? raw.editorState : {};
  const orderedIds = Object.keys(state);
  document.elements = document.elements.map((element, index) =>
    orderedIds[index] ? { ...element, id: orderedIds[index] } : element,
  );

  const editorState: EditorStateMap = {};
  orderedIds.forEach((id, index) => {
    if (index >= document.elements.length) return;
    const entry = sanitizeEditorEntry(state[id]);
    if (Object.keys(entry).length > 0) editorState[id] = entry;
  });

  return {
    document,
    editorState,
    ui: parseUi(raw.ui, document),
    meta: parseMeta(raw.meta),
  };
}

/**
 * Build the project payload for saving.
 *
 * `document` is exactly the Save JSON export. `editorState` gets an entry for
 * every element (empty when it has no editor state) so ids round-trip through
 * the positional mapping described above; empty entries are dropped on load.
 */
export function buildProjectFile(
  doc: LabelDocument,
  editorState: EditorStateMap,
  ui: ProjectUiState,
  meta: ProjectMeta,
): ProjectFile {
  const idTable: EditorStateMap = {};
  for (const element of doc.elements) {
    idTable[element.id] = sanitizeEditorEntry(editorState[element.id]);
  }

  const selectedId =
    ui.selectedId && doc.elements.some((el) => el.id === ui.selectedId) ? ui.selectedId : null;

  return {
    version: PROJECT_VERSION,
    document: serializeDocument(doc),
    editorState: idTable,
    ui: {
      selectedId,
      activeTab: PROJECT_TABS.includes(ui.activeTab) ? ui.activeTab : 'element',
      zoom: Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, ui.zoom)),
      modelId: sanitizeModelId(ui.modelId),
      ...(isPaperForm(ui.paperType) ? { paperType: ui.paperType } : {}),
    },
    meta: { name: meta.name, created: meta.created, modified: meta.modified },
  };
}

/** Pretty JSON with a trailing newline, ready to write to disk. */
export function serializeProjectFile(project: ProjectFile): string {
  return `${JSON.stringify(project, null, 2)}\n`;
}

/** Default file name for the save dialog. */
export function projectFileName(meta: ProjectMeta): string {
  const base = (meta.name || 'label').replace(/[\\/:*?"<>|]+/g, '-').trim() || 'label';
  return `${base}.${PROJECT_EXTENSION}`;
}

/** Project display name from a file path or name (`my-label.niimbotproj`). */
export function projectNameFromFile(fileName: string): string {
  const base = fileName.split(/[\\/]/).pop() ?? fileName;
  return base.replace(new RegExp(`\\.${PROJECT_EXTENSION}$`, 'i'), '');
}
