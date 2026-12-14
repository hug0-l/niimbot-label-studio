import { LANGS, useI18n } from '../i18n';
import {
  IconExport,
  IconNew,
  IconOpen,
  IconPrint,
  IconSave,
  IconTemplate,
} from './icons';

interface Props {
  onNew: () => void;
  onOpen: () => void;
  onOpenTemplates: () => void;
  onSave: () => void;
  onExport: () => void;
  onOpenPrinter: () => void;
  printerName: string | null;
}

export function Toolbar({
  onNew,
  onOpen,
  onOpenTemplates,
  onSave,
  onExport,
  onOpenPrinter,
  printerName,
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

      <div className="spacer" />

      <div className="lang-switch" role="group" aria-label={t('toolbar.language')}>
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
        {printerName ?? t('printer.chipNone')}
      </button>
      <span className="tip-wrap" data-tip={t('toolbar.printTip')}>
        <button type="button" className="tbtn primary" disabled>
          <IconPrint /> {t('toolbar.print')}
        </button>
      </span>
    </header>
  );
}
