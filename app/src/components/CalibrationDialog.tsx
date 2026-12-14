import { useEffect, useRef } from 'react';
import { CSS_PX_PER_MM } from '../constants';
import { useT } from '../i18n';
import { usePresence } from '../hooks/usePresence';

interface Props {
  open: boolean;
  /** Calibration multiplier applied to 96/25.4 CSS px per mm. */
  factor: number;
  onChange: (factor: number) => void;
  onClose: () => void;
}

/** ISO/IEC 7810 ID-1 card width: the everyday 85.6 mm reference object. */
const REFERENCE_MM = 85.6;

const MIN_FACTOR = 0.5;
const MAX_FACTOR = 2;

/**
 * Display calibration: an 85.6 mm line (credit card) is drawn at the current
 * scale so the user can tune the factor until it matches a real card.
 */
export function CalibrationDialog({ open, factor, onChange, onClose }: Props) {
  const t = useT();
  const { mounted, closing } = usePresence(open);
  const closeRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    closeRef.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!mounted) return null;

  const lineWidth = REFERENCE_MM * CSS_PX_PER_MM * factor;

  return (
    <div
      className={`modal-backdrop${closing ? ' closing' : ''}`}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="modal calibration-modal"
        role="dialog"
        aria-modal="true"
        aria-label={t('canvas.calibrationTitle')}
      >
        <div className="modal-head">
          <div>
            <div className="modal-title">{t('canvas.calibrationTitle')}</div>
            <div className="modal-sub">{t('canvas.calibrationHint')}</div>
          </div>
          <button
            ref={closeRef}
            type="button"
            className="small-btn modal-close"
            onClick={onClose}
          >
            {t('canvas.calibrationClose')}
          </button>
        </div>

        <div className="modal-body">
          <div className="calibration-ruler">
            <div
              className="calibration-line"
              style={{ width: `${lineWidth}px` }}
              role="img"
              aria-label={t('canvas.calibrationReference', { mm: REFERENCE_MM })}
            />
          </div>
          <p className="calibration-caption">
            {t('canvas.calibrationReference', { mm: REFERENCE_MM })}
          </p>

          <label className="field">
            <span className="label">
              {t('canvas.calibrationFactor')} · {Math.round(factor * 100)}% ·{' '}
              {(CSS_PX_PER_MM * factor).toFixed(2)} px/mm
            </span>
            <input
              type="range"
              min={MIN_FACTOR}
              max={MAX_FACTOR}
              step={0.01}
              value={factor}
              onChange={(event) => onChange(Number(event.target.value))}
            />
          </label>

          <div className="btn-row">
            <button type="button" className="btn ghost" onClick={() => onChange(1)}>
              {t('canvas.calibrationReset')}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
