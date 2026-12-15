import { useEffect, useState } from 'react';
import { CUSTOM_FONT_ID, FONT_OPTIONS } from '../fonts';
import { useT } from '../i18n';
import type { TVars } from '../i18n';
import { deleteFont, importFont, isTauri, listFonts } from '../lib/tauri';
import type { LocalFont } from '../lib/tauri';

interface Notice {
  key: string;
  params?: TVars;
  kind: 'info' | 'error';
}

interface Props {
  family: string;
  path: string;
  onChange: (patch: { font_family?: string; font_path?: string }) => void;
}

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Font family picker for text elements.
 *
 * In the desktop app the list comes from the backend (`list_fonts`), grouped
 * into system and user fonts, with import/delete for the user directory. In the
 * browser it falls back to the static presets and only offers the custom path.
 */
export function FontPicker({ family, path, onChange }: Props) {
  const t = useT();
  const desktop = isTauri();
  const [localFonts, setLocalFonts] = useState<LocalFont[]>([]);
  const [customMode, setCustomMode] = useState(false);
  const [busy, setBusy] = useState<'list' | 'import' | 'delete' | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);

  const reload = async () => {
    setBusy('list');
    try {
      setLocalFonts(await listFonts());
      setNotice(null);
    } catch (err) {
      setNotice({ key: 'font.listFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  useEffect(() => {
    if (!desktop) return;
    void reload();
    // Only the desktop switch matters; reload is stable enough for one run.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [desktop]);

  const systemFonts = localFonts.filter((font) => font.source === 'system');
  const userFonts = localFonts.filter((font) => font.source === 'user');
  const selectedUserFont = userFonts.find((font) => font.family === family) ?? null;
  const knownFamilies = [
    ...FONT_OPTIONS.map((option) => option.id),
    ...localFonts.map((font) => font.family),
  ];
  const extraFamily = family && !knownFamilies.includes(family) ? family : null;
  const value = customMode ? CUSTOM_FONT_ID : family;
  const showPath = customMode || Boolean(path);

  const pick = (next: string) => {
    if (next === CUSTOM_FONT_ID) {
      setCustomMode(true);
      return;
    }
    setCustomMode(false);
    const local = localFonts.find((font) => font.family === next);
    // Keep the file path for every local font (system or imported): the
    // printer renderer reads the font file directly, so it prints the same
    // face the canvas shows.
    onChange({ font_family: next, font_path: local?.path ?? '' });
  };

  const importFromDialog = async () => {
    setNotice(null);
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: 'Fonts', extensions: ['ttf', 'otf', 'ttc'] }],
      });
      if (!picked || Array.isArray(picked)) return;
      setBusy('import');
      const font = await importFont(picked);
      setLocalFonts(await listFonts());
      setCustomMode(false);
      onChange({ font_family: font.family, font_path: font.path });
      setNotice({ key: 'font.imported', params: { family: font.family }, kind: 'info' });
    } catch (err) {
      setNotice({ key: 'font.importFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  const removeSelected = async () => {
    if (!selectedUserFont) return;
    setNotice(null);
    setBusy('delete');
    try {
      await deleteFont(selectedUserFont.path);
      setLocalFonts(await listFonts());
      if (family === selectedUserFont.family) onChange({ font_family: '', font_path: '' });
      setNotice({ key: 'font.deleted', params: { family: selectedUserFont.family }, kind: 'info' });
    } catch (err) {
      setNotice({ key: 'font.deleteFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  return (
    <>
      <label className="field">
        <span className="label">{t('props.fontFamily')}</span>
        <select value={value} onChange={(event) => pick(event.target.value)}>
          {desktop ? (
            <>
              <option value="">{t('font.default')}</option>
              {systemFonts.length > 0 && (
                <optgroup label={t('font.group.system')}>
                  {systemFonts.map((font) => (
                    <option key={font.path} value={font.family}>
                      {font.family}
                    </option>
                  ))}
                </optgroup>
              )}
              {userFonts.length > 0 && (
                <optgroup label={t('font.group.user')}>
                  {userFonts.map((font) => (
                    <option key={font.path} value={font.family}>
                      {font.family}
                    </option>
                  ))}
                </optgroup>
              )}
            </>
          ) : (
            FONT_OPTIONS.map((option) => (
              <option key={option.id} value={option.id}>
                {t(option.labelKey)}
              </option>
            ))
          )}
          {extraFamily && <option value={extraFamily}>{extraFamily}</option>}
          <option value={CUSTOM_FONT_ID}>{t('font.custom')}</option>
        </select>
      </label>

      <div className="btn-row">
        <button
          type="button"
          className="small-btn"
          disabled={!desktop || busy !== null}
          onClick={() => void importFromDialog()}
        >
          {busy === 'import' ? t('font.importing') : t('font.import')}
        </button>
        <button
          type="button"
          className="small-btn"
          disabled={!desktop || busy !== null || !selectedUserFont}
          onClick={() => void removeSelected()}
        >
          {busy === 'delete' ? t('font.deleting') : t('font.delete')}
        </button>
      </div>

      {!desktop && <p className="hint">{t('font.desktopOnly')}</p>}

      {notice && (
        <p className={notice.kind === 'error' ? 'error-text' : 'hint'}>
          {t(notice.key, notice.params)}
        </p>
      )}

      {showPath && (
        <>
          <label className="field">
            <span className="label">{t('props.fontPath')}</span>
            <input
              type="text"
              value={path}
              placeholder="C:\Windows\Fonts\msjh.ttc"
              onChange={(event) => onChange({ font_path: event.target.value })}
            />
          </label>
          <p className="hint" style={{ marginTop: 0 }}>
            {t('props.fontPathHint')}
          </p>
        </>
      )}
    </>
  );
}
