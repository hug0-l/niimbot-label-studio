/**
 * Editor-only state for elements, keyed by element id.
 *
 * `name`, `hidden` and `locked` are never part of the label document: the Rust
 * renderer deserializes with `deny_unknown_fields`, and `serializeDocument`
 * only writes the schema fields. Keeping them in a separate map also means a
 * hidden/locked element is unaffected by document edits.
 */
export interface ElementEditorState {
  /** Custom display name; the layers panel falls back to an automatic name. */
  name?: string;
  /** Hidden elements are not drawn on the canvas. */
  hidden?: boolean;
  /** Locked elements cannot be dragged or resized on the canvas. */
  locked?: boolean;
}

export type EditorStateMap = Record<string, ElementEditorState>;

const EMPTY: ElementEditorState = {};

export function elementEditorState(map: EditorStateMap, id: string): ElementEditorState {
  return map[id] ?? EMPTY;
}

export function isElementHidden(map: EditorStateMap, id: string): boolean {
  return map[id]?.hidden === true;
}

export function isElementLocked(map: EditorStateMap, id: string): boolean {
  return map[id]?.locked === true;
}

/** Merge a patch into one element's editor state, returning a new map. */
export function patchElementEditorState(
  map: EditorStateMap,
  id: string,
  patch: ElementEditorState,
): EditorStateMap {
  const next: ElementEditorState = { ...map[id], ...patch };
  // Drop empty entries so the map does not grow with every clicked element.
  if (!next.name && next.hidden !== true && next.locked !== true) {
    if (!(id in map)) return map;
    const copy = { ...map };
    delete copy[id];
    return copy;
  }
  return { ...map, [id]: next };
}

/** Forget one element (called when it is deleted). */
export function removeElementEditorState(map: EditorStateMap, id: string): EditorStateMap {
  if (!(id in map)) return map;
  const copy = { ...map };
  delete copy[id];
  return copy;
}
