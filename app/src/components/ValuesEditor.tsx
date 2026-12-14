import { useEffect, useState } from 'react';
import { IconTrash } from './icons';

interface Props {
  values: Record<string, string>;
  onChange: (values: Record<string, string>) => void;
}

function KeyInput({
  value,
  existing,
  onCommit,
}: {
  value: string;
  existing: string[];
  onCommit: (key: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  const [focused, setFocused] = useState(false);

  useEffect(() => {
    if (!focused) setDraft(value);
  }, [value, focused]);

  const commit = () => {
    const key = draft.trim();
    if (!key || key === value || existing.includes(key)) {
      setDraft(value);
      return;
    }
    onCommit(key);
  };

  return (
    <input
      value={draft}
      aria-label="Value key"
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
  );
}

export function ValuesEditor({ values, onChange }: Props) {
  const entries = Object.entries(values);

  const renameKey = (oldKey: string, newKey: string) => {
    const next: Record<string, string> = {};
    for (const [k, v] of entries) next[k === oldKey ? newKey : k] = v;
    onChange(next);
  };

  const addValue = () => {
    let n = entries.length + 1;
    let key = `key${n}`;
    while (key in values) {
      n += 1;
      key = `key${n}`;
    }
    onChange({ ...values, [key]: '' });
  };

  return (
    <div>
      <p className="hint" style={{ marginTop: 0 }}>
        Reference values from text, QR, barcode or Data Matrix content with{' '}
        <code>{'{key}'}</code>. Placeholders are resolved on the canvas; the saved document keeps
        both the template and the values.
      </p>

      <div className="values-head">
        <span>Key</span>
        <span>Value</span>
        <span />
      </div>

      {entries.length === 0 && <p className="hint">No values yet.</p>}

      {entries.map(([key, val]) => (
        <div className="value-row" key={key}>
          <KeyInput
            value={key}
            existing={entries.map(([k]) => k)}
            onCommit={(newKey) => renameKey(key, newKey)}
          />
          <input
            value={val}
            aria-label={`Value for ${key}`}
            onChange={(e) => onChange({ ...values, [key]: e.target.value })}
          />
          <button
            type="button"
            className="small-btn"
            title={`Remove ${key}`}
            onClick={() => {
              const next = { ...values };
              delete next[key];
              onChange(next);
            }}
          >
            <IconTrash size={13} />
          </button>
        </div>
      ))}

      <button type="button" className="btn" style={{ marginTop: 6 }} onClick={addValue}>
        Add value
      </button>
    </div>
  );
}
