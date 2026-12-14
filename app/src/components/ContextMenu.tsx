import { Fragment, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent as ReactKeyboardEvent } from 'react';

export interface ContextMenuItem {
  id: string;
  label: string;
  /** Shortcut hint shown on the right (display only). */
  shortcut?: string;
  disabled?: boolean;
  danger?: boolean;
  /** Draw a separator above this item. */
  separatorBefore?: boolean;
}

interface Props {
  /** Viewport coordinates of the cursor (or the keyboard anchor). */
  x: number;
  y: number;
  label: string;
  items: ContextMenuItem[];
  onSelect: (id: string) => void;
  onClose: () => void;
}

const MARGIN = 8;

/**
 * Canvas context menu: positioned at the cursor, flipped near the viewport
 * edges, keyboard navigable (arrows / Home / End / Enter / Escape) and closed
 * by an outside click, window blur or resize.
 */
export function ContextMenu({ x, y, label, items, onSelect, onClose }: Props) {
  const menuRef = useRef<HTMLDivElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const [position, setPosition] = useState({ left: x, top: y });

  const enabledIndexes = items.flatMap((item, index) => (item.disabled ? [] : [index]));

  // Measure once mounted and flip when the menu would leave the viewport.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!menu) return;
    const rect = menu.getBoundingClientRect();
    const left = Math.max(MARGIN, Math.min(x, window.innerWidth - rect.width - MARGIN));
    const top =
      y + rect.height > window.innerHeight - MARGIN
        ? Math.max(MARGIN, y - rect.height)
        : y;
    setPosition({ left, top });
  }, [x, y, items.length]);

  // Focus the first enabled item so the menu is usable from the keyboard.
  useEffect(() => {
    const first = enabledIndexes[0];
    if (first !== undefined) itemRefs.current[first]?.focus();
    // Only on open: the item list changes while the menu stays open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const onMouseDown = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) onClose();
    };
    const onResize = () => onClose();
    document.addEventListener('mousedown', onMouseDown, true);
    window.addEventListener('blur', onClose);
    window.addEventListener('resize', onResize);
    return () => {
      document.removeEventListener('mousedown', onMouseDown, true);
      window.removeEventListener('blur', onClose);
      window.removeEventListener('resize', onResize);
    };
  }, [onClose]);

  const moveFocus = (direction: 1 | -1 | 'first' | 'last') => {
    if (enabledIndexes.length === 0) return;
    if (direction === 'first') {
      itemRefs.current[enabledIndexes[0]]?.focus();
      return;
    }
    if (direction === 'last') {
      itemRefs.current[enabledIndexes[enabledIndexes.length - 1]]?.focus();
      return;
    }
    const current = itemRefs.current.findIndex((el) => el === document.activeElement);
    const at = enabledIndexes.indexOf(current);
    const next = at < 0 ? 0 : (at + direction + enabledIndexes.length) % enabledIndexes.length;
    itemRefs.current[enabledIndexes[next]]?.focus();
  };

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        moveFocus(1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        moveFocus(-1);
        break;
      case 'Home':
        event.preventDefault();
        moveFocus('first');
        break;
      case 'End':
        event.preventDefault();
        moveFocus('last');
        break;
      case 'Escape':
        event.preventDefault();
        onClose();
        break;
      case 'Tab':
        // Menus close on Tab instead of moving focus out of them.
        onClose();
        break;
      default:
    }
  };

  return (
    <div
      ref={menuRef}
      className="context-menu"
      role="menu"
      aria-label={label}
      style={{ left: position.left, top: position.top }}
      onKeyDown={onKeyDown}
      onContextMenu={(event) => event.preventDefault()}
    >
      {items.map((item, index) => (
        <Fragment key={item.id}>
          {item.separatorBefore && <div className="context-menu-sep" role="separator" />}
          <button
            ref={(node) => {
              itemRefs.current[index] = node;
            }}
            type="button"
            role="menuitem"
            tabIndex={-1}
            className={item.danger ? 'context-menu-item danger' : 'context-menu-item'}
            disabled={item.disabled}
            onClick={() => onSelect(item.id)}
          >
            <span className="context-menu-label">{item.label}</span>
            {item.shortcut && <span className="context-menu-shortcut">{item.shortcut}</span>}
          </button>
        </Fragment>
      ))}
    </div>
  );
}
