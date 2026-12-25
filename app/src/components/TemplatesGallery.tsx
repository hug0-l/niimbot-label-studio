import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import type { LabelDocument } from '../types';
import { isTauri, listTemplates, readTemplate } from '../lib/tauri';
import type { TemplateEntry } from '../lib/tauri';
import { niimbotTemplateMeta, parseNiimbotTemplate } from '../templates';
import type { NiimbotTemplateMeta } from '../templates';
import { useI18n } from '../i18n';
import { usePresence } from '../hooks/usePresence';
import { profileForModel } from '../printerProfile';
import { IconTemplate } from './icons';
import { TemplatePreview } from './TemplatePreview';
import {
  ALL_CATEGORIES,
  BUILTIN_TEMPLATES,
  TEMPLATE_CATEGORIES,
  TEMPLATE_SORTS,
  categoryName,
  filterTemplates,
  readStoredFilter,
  sortTemplates,
  templateFitsPrinter,
  writeStoredFilter,
} from '../templateLibrary';
import type { BuiltinTemplate, TemplateSort } from '../templateLibrary';

interface Props {
  open: boolean;
  onClose: () => void;
  onLoad: (doc: LabelDocument, name: string) => void;
  /** Selected printer model id; used to flag templates that do not fit. */
  modelId: string;
}

interface GalleryItem {
  entry: TemplateEntry;
  meta: NiimbotTemplateMeta | null;
}

type Source = 'builtin' | 'local';

const SORT_LABEL_KEY: Record<TemplateSort, string> = {
  name: 'templates.sortName',
  category: 'templates.sortCategory',
  usecase: 'templates.sortUsecase',
  size: 'templates.sortSize',
  elements: 'templates.sortElements',
};

function formatSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

/**
 * Modal gallery with two sources: the built-in template documents bundled from
 * `app/examples/templates/`, and the NIIMBOT templates found under
 * `app/templates/` through the Tauri backend.
 */
export function TemplatesGallery({ open, onClose, onLoad, modelId }: Props) {
  const { t, lang } = useI18n();
  const { mounted, closing } = usePresence(open);
  const desktop = isTauri();
  const profile = profileForModel(modelId);
  const maxWidthMm = profile.maxWidthMm;
  const [source, setSource] = useState<Source>('builtin');
  const [storedFilter] = useState(readStoredFilter);
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState(storedFilter.category);
  const [fitsOnly, setFitsOnly] = useState(false);
  const [sort, setSort] = useState<TemplateSort>(storedFilter.sort);
  const [loading, setLoading] = useState(false);
  const [items, setItems] = useState<GalleryItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const restoreFocusRef = useRef<HTMLElement | null>(null);
  const tabRefs = useRef<Record<Source, HTMLButtonElement | null>>({
    builtin: null,
    local: null,
  });

  // Remember the last sort/category so the gallery opens the way it was left.
  useEffect(() => {
    writeStoredFilter({ sort, category });
  }, [sort, category]);

  // Local NIIMBOT templates are read through Tauri, only when that source is shown.
  useEffect(() => {
    if (!open || source !== 'local' || !desktop) return;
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
  }, [open, source, desktop]);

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

  if (!mounted) return null;

  const selectSource = (next: Source) => {
    setSource(next);
    setError(null);
  };

  // Left/Right arrows move between the source tabs (roving tabindex).
  const onTabKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const next: Source = source === 'builtin' ? 'local' : 'builtin';
    selectSource(next);
    tabRefs.current[next]?.focus();
  };

  const failLoad = (name: string, err: unknown) => {
    setError(
      t('templates.loadFailed', {
        name,
        error: err instanceof Error ? err.message : String(err),
      }),
    );
  };

  const loadBuiltin = (template: BuiltinTemplate) => {
    if (!template.doc) {
      failLoad(template.usecase, t('templates.unreadable'));
      return;
    }
    onLoad(template.doc, template.usecase);
    onClose();
  };

  const loadLocal = async (item: GalleryItem) => {
    setError(null);
    try {
      const doc = parseNiimbotTemplate(JSON.parse(await readTemplate(item.entry.path)));
      onLoad(doc, item.entry.name);
      onClose();
    } catch (err) {
      failLoad(item.entry.name, err);
    }
  };

  const builtin = sortTemplates(
    filterTemplates(BUILTIN_TEMPLATES, {
      query,
      category,
      ...(fitsOnly ? { fitsWidthMm: maxWidthMm } : {}),
    }),
    sort,
  );

  return (
    <div
      className={`modal-backdrop${closing ? ' closing' : ''}`}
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
          <div
            className="template-tabs"
            role="tablist"
            aria-label={t('templates.sourcesAria')}
            onKeyDown={onTabKeyDown}
          >
            <button
              ref={(el) => {
                tabRefs.current.builtin = el;
              }}
              type="button"
              role="tab"
              id="templates-tab-builtin"
              aria-selected={source === 'builtin'}
              aria-controls="templates-panel-builtin"
              tabIndex={source === 'builtin' ? 0 : -1}
              className="template-tab"
              onClick={() => selectSource('builtin')}
            >
              {t('templates.sourceBuiltin')}
              <span className="template-tab-count">{BUILTIN_TEMPLATES.length}</span>
            </button>
            <button
              ref={(el) => {
                tabRefs.current.local = el;
              }}
              type="button"
              role="tab"
              id="templates-tab-local"
              aria-selected={source === 'local'}
              aria-controls="templates-panel-local"
              tabIndex={source === 'local' ? 0 : -1}
              className="template-tab"
              onClick={() => selectSource('local')}
            >
              {t('templates.sourceLocal')}
            </button>
          </div>

          {source === 'builtin' && (
            <div
              role="tabpanel"
              id="templates-panel-builtin"
              aria-labelledby="templates-tab-builtin"
              className="template-panel"
            >
              <div className="template-toolbar">
                <input
                  type="search"
                  className="template-search"
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder={t('templates.searchPlaceholder')}
                  aria-label={t('templates.search')}
                />
                <label className="template-sort">
                  <span>{t('templates.sort')}</span>
                  <select
                    value={sort}
                    onChange={(event) => setSort(event.target.value as TemplateSort)}
                  >
                    {TEMPLATE_SORTS.map((key) => (
                      <option key={key} value={key}>
                        {t(SORT_LABEL_KEY[key])}
                      </option>
                    ))}
                  </select>
                </label>
              </div>

              <div
                className="template-chips"
                role="group"
                aria-label={t('templates.categoryFilter')}
              >
                <button
                  type="button"
                  className="template-chip"
                  aria-pressed={category === ALL_CATEGORIES}
                  onClick={() => setCategory(ALL_CATEGORIES)}
                >
                  {t('templates.categoryAll')}
                </button>
                {TEMPLATE_CATEGORIES.map((entry) => (
                  <button
                    key={entry.id}
                    type="button"
                    className="template-chip"
                    aria-pressed={category === entry.id}
                    onClick={() => setCategory(entry.id)}
                  >
                    {categoryName(entry.id, lang)}
                  </button>
                ))}
              </div>

              <div className="template-chips">
                <button
                  type="button"
                  className="template-chip"
                  aria-pressed={fitsOnly}
                  onClick={() => setFitsOnly((value) => !value)}
                >
                  {t('templates.fitsPrinter')}
                </button>
              </div>

              <p className="template-results" aria-live="polite">
                {t('templates.results', { count: builtin.length })}
              </p>

              {error && <p className="error-text">{error}</p>}

              {builtin.length === 0 ? (
                <div className="empty-state">
                  <div className="big">
                    <IconTemplate size={20} />
                  </div>
                  <p>{t('templates.noResults')}</p>
                  <p className="hint">{t('templates.noResultsHint')}</p>
                </div>
              ) : (
                <div className="template-grid">
                  {builtin.map((item) => {
                    const fits = templateFitsPrinter(item, maxWidthMm);
                    // Very wide rolls (e.g. 40 x 12 mm) get a two-column card
                    // with a taller preview so the thumbnail stays readable.
                    const wide = item.doc
                      ? item.doc.width_mm / item.doc.height_mm >= 2.4
                      : false;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        className={`template-card template-card-builtin${wide ? ' template-card-wide' : ''}`}
                        onClick={() => loadBuiltin(item)}
                      >
                        {item.doc ? (
                          <TemplatePreview doc={item.doc} />
                        ) : (
                          <span className="template-preview template-preview-empty">
                            <IconTemplate size={16} />
                          </span>
                        )}
                        <span className="template-card-head">
                          <span className="template-name" title={item.usecase}>
                            {item.usecase}
                          </span>
                          {!fits && (
                            <span className="template-badge warn">
                              {t('templates.tooWideFor', { model: profile.displayName })}
                            </span>
                          )}
                          {category !== item.category && (
                            <span className="template-badge">
                              {categoryName(item.category, lang)}
                            </span>
                          )}
                        </span>
                        <span className="template-id">{item.id}</span>
                        <span className="template-meta">
                          {t('templates.sizeMeta', {
                            width: item.width_mm,
                            height: item.height_mm,
                          })}{' '}
                          · {t('templates.dpi', { dpi: item.dpi })}
                        </span>
                        <span className="template-meta">
                          {t('templates.elements', { count: item.elementCount })}
                        </span>
                        <span className="template-tags">
                          {item.tags.map((tag) => (
                            <span key={tag} className="template-tag">
                              {tag}
                            </span>
                          ))}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {source === 'local' && (
            <div
              role="tabpanel"
              id="templates-panel-local"
              aria-labelledby="templates-tab-local"
              className="template-panel"
            >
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
                    onClick={() => void loadLocal(item)}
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
          )}
        </div>
      </div>
    </div>
  );
}
