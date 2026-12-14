import { useEffect, useRef, useState } from 'react';
import type { LabelDocument } from '../types';
import { isTauri, listTemplates, readTemplate } from '../lib/tauri';
import type { TemplateEntry } from '../lib/tauri';
import { niimbotTemplateMeta, parseNiimbotTemplate } from '../templates';
import type { NiimbotTemplateMeta } from '../templates';
import { useT } from '../i18n';
import { IconTemplate } from './icons';

interface Props {
  open: boolean;
  onClose: () => void;
  onLoad: (doc: LabelDocument, name: string) => void;
}

interface GalleryItem {
  entry: TemplateEntry;
  meta: NiimbotTemplateMeta | null;
}

function formatSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

/** Modal gallery of the local NIIMBOT templates found under `app/templates/`. */
export function TemplatesGallery({ open, onClose, onLoad }: Props) {
  const t = useT();
  const desktop = isTauri();
  const [loading, setLoading] = useState(false);
  const [items, setItems] = useState<GalleryItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const restoreFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setItems([]);
    setError(null);
    void (async () => {
      try {
        const entries = await listTemplates();
        const loaded = await Promise.all(
          entries.map(async (entry): Promise<GalleryItem> => {
            try {
              const meta = niimbotTemplateMeta(JSON.parse(await readTemplate(entry.path)));
              return { entry, meta };
            } catch {
              return { entry, meta: null };
            }
          }),
        );
        if (!cancelled) setItems(loaded);
      } catch (err) {
        if (!cancelled) setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open]);

  // Move focus into the dialog on open and restore it to the trigger on close.
  useEffect(() => {
    if (!open) return;
    restoreFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeRef.current?.focus();
    return () => {
      restoreFocusRef.current?.focus();
      restoreFocusRef.current = null;
    };
  }, [open]);

  // Escape closes the dialog; Tab / Shift+Tab stay inside it.
  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== 'Tab') return;
      const dialog = dialogRef.current;
      if (!dialog) return;
      const focusable = Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((el) => el.getClientRects().length > 0);
      if (focusable.length === 0) {
        event.preventDefault();
        dialog.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (event.shiftKey) {
        if (active === first || !dialog.contains(active)) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last || !dialog.contains(active)) {
        event.preventDefault();
        first.focus();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const load = async (item: GalleryItem) => {
    setError(null);
    try {
      const doc = parseNiimbotTemplate(JSON.parse(await readTemplate(item.entry.path)));
      onLoad(doc, item.entry.name);
      onClose();
    } catch (err) {
      setError(
        t('templates.loadFailed', {
          name: item.entry.name,
          error: err instanceof Error ? err.message : String(err),
        }),
      );
    }
  };

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label={t('templates.title')}
        tabIndex={-1}
      >
        <div className="modal-head">
          <div>
            <div className="modal-title">{t('templates.title')}</div>
            <div className="modal-sub">{t('templates.subtitle')}</div>
          </div>
          <button
            ref={closeRef}
            type="button"
            className="small-btn modal-close"
            onClick={onClose}
          >
            {t('templates.close')}
          </button>
        </div>
        <div className="modal-body">
          {!desktop && <p className="hint">{t('templates.desktopOnly')}</p>}
          {desktop && loading && <p className="hint">{t('templates.loading')}</p>}
          {desktop && !loading && items.length === 0 && !error && (
            <div className="empty-state">
              <div className="big">
                <IconTemplate size={20} />
              </div>
              <p>{t('templates.empty')}</p>
              <p className="hint">{t('templates.emptyHint')}</p>
            </div>
          )}
          {error && <p className="error-text">{error}</p>}
          <div className="template-grid">
            {items.map((item) => (
              <button
                key={item.entry.path}
                type="button"
                className="template-card"
                onClick={() => void load(item)}
              >
                <span className="template-name">{item.entry.name}</span>
                <span className="template-meta">{formatSize(item.entry.size)}</span>
                {item.meta ? (
                  <span className="template-meta">
                    {t('templates.meta', {
                      width: item.meta.width_mm,
                      height: item.meta.height_mm,
                      count: item.meta.elementCount,
                    })}
                  </span>
                ) : (
                  <span className="template-meta template-error">
                    {t('templates.unreadable')}
                  </span>
                )}
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
