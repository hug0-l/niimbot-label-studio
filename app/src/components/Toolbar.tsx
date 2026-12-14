import {
  IconExport,
  IconNew,
  IconOpen,
  IconPrint,
  IconSave,
} from './icons';

interface Props {
  onNew: () => void;
  onOpen: () => void;
  onSave: () => void;
  onExport: () => void;
}

export function Toolbar({ onNew, onOpen, onSave, onExport }: Props) {
  return (
    <header className="toolbar">
      <div className="brand">
        <div className="brand-mark">N</div>
        <div className="brand-text">
          <div className="brand-name">Label Studio</div>
          <div className="brand-sub">NIIMBOT · mm editor</div>
        </div>
      </div>

      <button type="button" className="tbtn" onClick={onNew} data-tip="New label">
        <IconNew /> New
      </button>
      <button type="button" className="tbtn" onClick={onOpen} data-tip="Open label JSON">
        <IconOpen /> Open
      </button>
      <button type="button" className="tbtn" onClick={onSave} data-tip="Save label JSON (Ctrl+S)">
        <IconSave /> Save
      </button>
      <button
        type="button"
        className="tbtn"
        onClick={onExport}
        data-tip="Export a PNG at the label's print resolution"
      >
        <IconExport /> Export PNG
      </button>

      <div className="spacer" />

      <span className="printer-chip">
        <span className="printer-dot" /> No printer
      </span>
      <span className="tip-wrap" data-tip="Connect a printer to enable printing">
        <button type="button" className="tbtn primary" disabled>
          <IconPrint /> Print
        </button>
      </span>
    </header>
  );
}
