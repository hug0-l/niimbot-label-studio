import { useRef, useState } from 'react';
import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
} from 'react';
import type { ElementType, LabelElement } from '../types';
import { elementEditorState } from '../editorState';
import type { EditorStateMap } from '../editorState';
import { useT } from '../i18n';
import {
  IconBarcode,
  IconBind,
  IconDataMatrix,
  IconDate,
  IconEye,
  IconEyeOff,
  IconGraph,
  IconGrip,
  IconImage,
  IconLock,
  IconMaterial,
  IconQr,
  IconSerial,
  IconTable,
  IconText,
  IconTrash,
  IconUnlock,
} from './icons';

interface Props {
  /** Document order: bottom-most element first. */
  elements: LabelElement[];
  selectedId: string | null;
  editorState: EditorStateMap;
  onSelect: (id: string | null) => void;
  /** New document order (bottom-most first) after a drag. */
  onReorder: (idsBottomFirst: string[]) => void;
  onToggleHidden: (id: string) => void;
  onToggleLocked: (id: string) => void;
  onRename: (id: string, name: string) => void;
  onDelete: (id: string) => void;
}

const TYPE_ICON: Record<ElementType, ReactNode> = {
  text: <IconText size={13} />,
  qr: <IconQr size={13} />,
  barcode: <IconBarcode size={13} />,
  datamatrix: <IconDataMatrix size={13} />,
  image: <IconImage size={13} />,
  date: <IconDate size={13} />,
  serial: <IconSerial size={13} />,
  table: <IconTable size={13} />,
  graph: <IconGraph size={13} />,
  material: <IconMaterial size={13} />,
  bind: <IconBind size={13} />,
};

const TYPE_NAME: Record<ElementType, string> = {
  text: 'layers.short.text',
  qr: 'layers.short.qr',
  barcode: 'layers.short.barcode',
  datamatrix: 'layers.short.datamatrix',
  image: 'layers.short.image',
  date: 'layers.short.date',
  serial: 'layers.short.serial',
  table: 'layers.short.table',
  graph: 'layers.short.graph',
  material: 'layers.short.material',
  bind: 'layers.short.bind',
};

interface DragState {
  id: string;
  startY: number;
  active: boolean;
  row: HTMLDivElement;
  pointerId: number;
}

/**
 * Layer list, topmost element first. Rows are reordered with pointer events
 * (a line marks the drop position); selection is shared with the canvas.
 */
export function LayersPanel({
  elements,
  selectedId,
  editorState,
  onSelect,
  onReorder,
  onToggleHidden,
  onToggleLocked,
  onRename,
  onDelete,
}: Props) {
  const t = useT();
  const [dragId, setDragId] = useState<string | null>(null);
  const [insertAt, setInsertAt] = useState<number | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const insertAtRef = useRef<number | null>(null);
  const rowRefs = useRef(new Map<string, HTMLDivElement>());
  // Inline rename: which row is being edited and its draft text.
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftName, setDraftName] = useState('');
  const editingIdRef = useRef<string | null>(null);
  const draftNameRef = useRef('');

  // Display order is the reverse of the document order: topmost first.
  const rows = elements.slice().reverse();
  const fromVisual = dragId ? rows.findIndex((el) => el.id === dragId) : -1;

  // Roving tabindex: the list is one tab stop, arrow keys move within it.
  const activeId = rows.some((el) => el.id === selectedId) ? selectedId : rows[0]?.id;

  const focusRow = (index: number) => {
    if (rows.length === 0) return;
    const target = rows[Math.max(0, Math.min(rows.length - 1, index))];
    onSelect(target.id);
    rowRefs.current.get(target.id)?.focus();
  };

  const onRowKeyDown = (
    event: ReactKeyboardEvent<HTMLDivElement>,
    visualIndex: number,
    id: string,
  ) => {
    if (event.target !== event.currentTarget) return;
    // Leave modified shortcuts (Alt+Arrow reorder, Ctrl+...) to the app handler.
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        focusRow(visualIndex + 1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        focusRow(visualIndex - 1);
        break;
      case 'Home':
        event.preventDefault();
        focusRow(0);
        break;
      case 'End':
        event.preventDefault();
        focusRow(rows.length - 1);
        break;
      case 'Enter':
      case ' ':
        event.preventDefault();
        onSelect(id);
        break;
      default:
    }
  };

  const setInsertion = (index: number | null) => {
    insertAtRef.current = index;
    setInsertAt(index);
  };

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>, id: string) => {
    if (event.button !== 0) return;
    if ((event.target as HTMLElement).closest('button')) return;
    // Do not capture the pointer here: capture retargets the second click of a
    // double-click to the row and breaks inline rename. Capture on drag start.
    dragRef.current = {
      id,
      startY: event.clientY,
      active: false,
      row: event.currentTarget,
      pointerId: event.pointerId,
    };
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 4) return;
      drag.active = true;
      try {
        drag.row.setPointerCapture(drag.pointerId);
      } catch {
        // Synthetic events (tests) have no active pointer to capture.
      }
      setDragId(drag.id);
      onSelect(drag.id);
    }
    let at = rows.length;
    for (let i = 0; i < rows.length; i += 1) {
      const node = rowRefs.current.get(rows[i].id);
      if (!node) continue;
      const rect = node.getBoundingClientRect();
      if (event.clientY < rect.top + rect.height / 2) {
        at = i;
        break;
      }
    }
    setInsertion(at);
  };

  const endDrag = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    const at = insertAtRef.current;
    setDragId(null);
    setInsertion(null);
    if (!drag || !drag.active || at === null) return;
    const ids = rows.map((el) => el.id);
    const from = ids.indexOf(drag.id);
    if (from < 0) return;
    ids.splice(from, 1);
    const target = at > from ? at - 1 : at;
    if (target === from) return;
    ids.splice(target, 0, drag.id);
    // Back to document order (bottom-most first).
    onReorder(ids.reverse());
  };

  // Names are automatic: type label + 1-based stack position.
  const nameOf = (el: LabelElement, index: number): string => {
    const custom = elementEditorState(editorState, el.id).name;
    return custom || `${t(TYPE_NAME[el.type])} ${index + 1}`;
  };

  const startRename = (el: LabelElement) => {
    const current = elementEditorState(editorState, el.id).name ?? '';
    editingIdRef.current = el.id;
    draftNameRef.current = current;
    setEditingId(el.id);
    setDraftName(current);
  };

  /** Commit or cancel the inline rename exactly once (Enter/Escape/blur race). */
  const finishRename = (id: string, commit: boolean) => {
    if (editingIdRef.current !== id) return;
    editingIdRef.current = null;
    setEditingId(null);
    if (commit) onRename(id, draftNameRef.current.trim());
  };

  const showDrop = (visualIndex: number): boolean =>
    dragId !== null && insertAt === visualIndex && visualIndex !== fromVisual && visualIndex !== fromVisual + 1;

  return (
    <div className="layers-panel">
      <div className="layers-head">
        <h3>{t('layers.title')}</h3>
        <span className="muted">{t('footer.elements', { count: elements.length })}</span>
      </div>

      {elements.length === 0 ? (
        <div className="empty-state">
          <p>{t('layers.empty')}</p>
          <p className="hint">{t('layers.emptyHint')}</p>
        </div>
      ) : (
        <div className="layers-list" role="listbox" aria-label={t('layers.title')}>
          {rows.map((el, visualIndex) => {
            const state = elementEditorState(editorState, el.id);
            const hidden = state.hidden === true;
            const locked = state.locked === true;
            const selected = el.id === selectedId;
            const className = [
              'layer-row',
              selected ? 'selected' : '',
              hidden ? 'hidden-element' : '',
              dragId === el.id ? 'dragging' : '',
              showDrop(visualIndex) ? 'drop-before' : '',
              visualIndex === rows.length - 1 && showDrop(rows.length) ? 'drop-after' : '',
            ]
              .filter(Boolean)
              .join(' ');
            return (
              <div
                key={el.id}
                ref={(node) => {
                  if (node) rowRefs.current.set(el.id, node);
                  else rowRefs.current.delete(el.id);
                }}
                className={className}
                role="option"
                aria-selected={selected}
                tabIndex={el.id === activeId ? 0 : -1}
                title={t('layers.hint')}
                onClick={() => onSelect(el.id)}
                onKeyDown={(event) => onRowKeyDown(event, visualIndex, el.id)}
                onPointerDown={(event) => onPointerDown(event, el.id)}
                onPointerMove={onPointerMove}
                onPointerUp={endDrag}
                onPointerCancel={endDrag}
              >
                <span className="layer-grip" aria-hidden="true">
                  <IconGrip size={13} />
                </span>
                <span className="layer-icon">{TYPE_ICON[el.type]}</span>
                {editingId === el.id ? (
                  <input
                    className="layer-name-input"
                    value={draftName}
                    placeholder={nameOf(el, elements.indexOf(el))}
                    aria-label={t('layers.renamePlaceholder')}
                    autoFocus
                    onFocus={(event) => event.currentTarget.select()}
                    onChange={(event) => {
                      draftNameRef.current = event.target.value;
                      setDraftName(event.target.value);
                    }}
                    onBlur={() => finishRename(el.id, true)}
                    onClick={(event) => event.stopPropagation()}
                    onDoubleClick={(event) => event.stopPropagation()}
                    onPointerDown={(event) => event.stopPropagation()}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') {
                        event.preventDefault();
                        finishRename(el.id, true);
                      } else if (event.key === 'Escape') {
                        event.preventDefault();
                        finishRename(el.id, false);
                      }
                    }}
                  />
                ) : (
                  <span
                    className="layer-name"
                    title={t('layers.renameHint')}
                    onDoubleClick={() => startRename(el)}
                  >
                    {nameOf(el, elements.indexOf(el))}
                  </span>
                )}
                {hidden && <span className="layer-badge">{t('layers.hidden')}</span>}
                {locked && <span className="layer-badge">{t('layers.locked')}</span>}
                <span className="layer-actions">
                  <button
                    type="button"
                    title={hidden ? t('layers.show') : t('layers.hide')}
                    aria-label={hidden ? t('layers.show') : t('layers.hide')}
                    aria-pressed={hidden}
                    tabIndex={el.id === activeId ? 0 : -1}
                    onClick={(event) => {
                      event.stopPropagation();
                      onToggleHidden(el.id);
                    }}
                  >
                    {hidden ? <IconEyeOff size={13} /> : <IconEye size={13} />}
                  </button>
                  <button
                    type="button"
                    title={locked ? t('layers.unlock') : t('layers.lock')}
                    aria-label={locked ? t('layers.unlock') : t('layers.lock')}
                    aria-pressed={locked}
                    tabIndex={el.id === activeId ? 0 : -1}
                    onClick={(event) => {
                      event.stopPropagation();
                      onToggleLocked(el.id);
                    }}
                  >
                    {locked ? <IconLock size={13} /> : <IconUnlock size={13} />}
                  </button>
                  <button
                    type="button"
                    className="danger"
                    title={t('layers.delete')}
                    aria-label={t('layers.delete')}
                    tabIndex={el.id === activeId ? 0 : -1}
                    onClick={(event) => {
                      event.stopPropagation();
                      onDelete(el.id);
                    }}
                  >
                    <IconTrash size={13} />
                  </button>
                </span>
              </div>
            );
          })}
        </div>
      )}

      <p className="hint layers-hint">
        {t('layers.hint')}
        <br />
        {t('layers.renameHint')}
      </p>
    </div>
  );
}
