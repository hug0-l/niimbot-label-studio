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
      <button type="button" className="tbtn" onClick={onOpen} data-tip={t('toolbar.openTip')}>
        <IconOpen /> {t('toolbar.open')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onOpenTemplates}
        data-tip={t('toolbar.templatesTip')}
      >
        <IconTemplate /> {t('toolbar.templates')}
      </button>
      <button type="button" className="tbtn" onClick={onSave} data-tip={t('toolbar.saveTip')}>
        <IconSave /> {t('toolbar.save')}
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onExport}
        data-tip={t('toolbar.exportTip')}
      >
        <IconExport /> {t('toolbar.export')}
      </button>

      <span className="toolbar-sep" aria-hidden="true" />

      <button
        type="button"
        className="tbtn project"
        onClick={onOpenProject}
        data-tip={t('toolbar.openProjectTip')}
      >
        <IconProjectOpen /> {t('toolbar.openProject')}
      </button>
      <button
        type="button"
        className="tbtn project"
        onClick={onSaveProject}
        data-tip={t('toolbar.saveProjectTip')}
      >
        <IconProjectSave /> {t('toolbar.saveProject')}
      </button>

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
