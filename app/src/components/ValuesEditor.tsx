import { useEffect, useState } from 'react';
import { useT } from '../i18n';
import { resolveValues } from '../lib/expression';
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
  const t = useT();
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
      aria-label={t('values.keyAria')}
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
  const t = useT();
  const entries = Object.entries(values);
  const { errors } = resolveValues(values);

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
        {t('values.hint')}
      </p>
      <p className="hint">{t('values.expressionHint')}</p>

      <div className="values-head">
        <span>{t('values.key')}</span>
        <span>{t('values.value')}</span>
        <span />
      </div>

      {entries.length === 0 && <p className="hint">{t('values.empty')}</p>}

      {entries.map(([key, val]) => (
        <div className="value-row" key={key}>
          <KeyInput
            value={key}
            existing={entries.map(([k]) => k)}
            onCommit={(newKey) => renameKey(key, newKey)}
          />
          <input
            value={val}
            aria-label={t('values.valueAria', { key })}
            onChange={(e) => onChange({ ...values, [key]: e.target.value })}
          />
          <button
            type="button"
            className="small-btn"
            title={t('values.remove', { key })}
            onClick={() => {
              const next = { ...values };
              delete next[key];
              onChange(next);
            }}
          >
            <IconTrash size={13} />
          </button>
          {errors[key] && (
            <p className="value-error" role="alert">
              {t('values.expressionError', { error: errors[key] })}
            </p>
          )}
        </div>
      ))}

      <button type="button" className="btn" style={{ marginTop: 6 }} onClick={addValue}>
        {t('values.add')}
      </button>
    </div>
  );
}
