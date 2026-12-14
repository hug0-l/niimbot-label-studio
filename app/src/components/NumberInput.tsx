import { useEffect, useState } from 'react';

interface Props {
  label: string;
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  suffix?: string;
}

function fmt(n: number): string {
  return String(Math.round(n * 1000) / 1000);
}

/** mm number field with a draft value so typing is not fought by re-renders. */
export function NumberInput({ label, value, onChange, min, max, step = 0.1, suffix }: Props) {
  const [draft, setDraft] = useState(fmt(value));
  const [focused, setFocused] = useState(false);

  useEffect(() => {
    if (!focused) setDraft(fmt(value));
  }, [value, focused]);

  const commit = () => {
    const n = Number.parseFloat(draft);
    if (!Number.isFinite(n)) {
      setDraft(fmt(value));
      return;
    }
    let v = n;
    if (min !== undefined) v = Math.max(min, v);
    if (max !== undefined) v = Math.min(max, v);
    onChange(v);
    setDraft(fmt(v));
  };

  return (
    <label className="field">
      <span className="label">{label}</span>
      <span className="num-wrap">
        <input
          type="number"
          value={draft}
          step={step}
          min={min}
          max={max}
          onFocus={() => setFocused(true)}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={() => {
            setFocused(false);
            commit();
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
          }}
        />
        {suffix && <span className="suffix">{suffix}</span>}
      </span>
    </label>
  );
}
