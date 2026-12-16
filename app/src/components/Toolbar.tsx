import { useEffect, useRef } from 'react';
import { LANGS, useI18n } from '../i18n';
import {
  IconExport,
  IconNew,
  IconOpen,
  IconPrint,
  IconProjectOpen,
  IconProjectSave,
  IconSave,
  IconTemplate,
} from './icons';

interface Props {
  onNew: () => void;
  onOpen: () => void;
  onOpenProject: () => void;
  onOpenTemplates: () => void;
  onSave: () => void;
  onSaveProject: () => void;
  onExport: () => void;
  onOpenPrinter: () => void;
  printerName: string | null;
  printerState?: 'disconnected' | 'connecting' | 'connected' | 'reconnecting';
  onPrint: () => void;
  canPrint: boolean;
}

export function Toolbar({
  onNew,
  onOpen,
  onOpenProject,
  onOpenTemplates,
  onSave,
  onSaveProject,
  onExport,
  onOpenPrinter,
  printerName,
  printerState,
  onPrint,
  canPrint,
}: Props) {
  const { t, lang, setLang } = useI18n();
  const jsonMenuRef = useRef<HTMLDetailsElement>(null);

  useEffect(() => {
    const closeOutside = (event: PointerEvent) => {
      const menu = jsonMenuRef.current;
      if (menu?.open && event.target instanceof Node && !menu.contains(event.target)) {
        menu.open = false;
      }
    };
    const closeEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && jsonMenuRef.current?.open) {
        jsonMenuRef.current.open = false;
      }
    };
    document.addEventListener('pointerdown', closeOutside);
    document.addEventListener('keydown', closeEscape);
    return () => {
      document.removeEventListener('pointerdown', closeOutside);
      document.removeEventListener('keydown', closeEscape);
    };
  }, []);

  return (
    <header className="toolbar">
      <div className="brand">
        <div className="brand-mark">N</div>
        <div className="brand-text">
          <div className="brand-name">Label Studio</div>
          <div className="brand-sub">{t('toolbar.brandSub')}</div>
        </div>
      </div>

      <button type="button" className="tbtn" onClick={onNew} data-tip={t('toolbar.newTip')}>
        <IconNew /> {t('toolbar.new')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onOpenTemplates}
        data-tip={t('toolbar.templatesTip')}
      >
        <IconTemplate /> {t('toolbar.templates')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onOpenProject}
        data-tip={t('toolbar.openProjectTip')}
      >
        <IconProjectOpen /> {t('toolbar.openProject')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onSaveProject}
        data-tip={t('toolbar.saveProjectTip')}
      >
        <IconProjectSave /> {t('toolbar.saveProject')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onExport}
        data-tip={t('toolbar.exportTip')}
      >
        <IconExport /> {t('toolbar.export')}
      </button>
      <details className="toolbar-more" ref={jsonMenuRef}>
        <summary className="tbtn">
          {t('toolbar.jsonMenu')}
        </summary>
        <div className="toolbar-more-menu">
          <button
            type="button"
            onClick={(event) => {
              event.currentTarget.closest('details')?.removeAttribute('open');
              onOpen();
            }}
          >
            <IconOpen /> {t('toolbar.importLabelJson')}
          </button>
          <button
            type="button"
            onClick={(event) => {
              event.currentTarget.closest('details')?.removeAttribute('open');
              onSave();
            }}
          >
            <IconSave /> {t('toolbar.exportLabelJson')}
          </button>
        </div>
      </details>

      <div className="spacer" />

      <div className="lang-switch" role="group" aria-label={t('toolbar.language')}>
        <span
          className="lang-indicator"
          aria-hidden="true"
          style={{ transform: `translateX(${Math.max(0, LANGS.findIndex((o) => o.id === lang)) * 100}%)` }}
        />
        {LANGS.map((option) => (
          <button
            key={option.id}
            type="button"
            className={lang === option.id ? 'active' : ''}
            aria-pressed={lang === option.id}
            onClick={() => setLang(option.id)}
          >
            {option.label}
          </button>
        ))}
      </div>

      <button
        type="button"
        className="printer-chip"
        onClick={onOpenPrinter}
        data-tip={t('printer.title')}
      >
        <span className={printerName ? 'printer-dot connected' : 'printer-dot'} />
        {printerName ??
          (printerState === 'reconnecting'
            ? t('printer.reconnectingShort')
            : t('printer.chipNone'))}
      </button>
      <span
        className="tip-wrap"
        data-tip={canPrint ? t('toolbar.printTipReady') : t('toolbar.printTip')}
      >
        <button type="button" className="tbtn primary" disabled={!canPrint} onClick={onPrint}>
          <IconPrint /> {t('toolbar.print')}
        </button>
      </span>
    </header>
  );
}
