import { useEffect, useState } from 'react';
import { fontPreviewUrl, isTauri } from './tauri';

/**
 * Editor-side font loading for text elements with a `font_path`.
 *
 * The printer renderer reads `font_path` directly, so the canvas must use the
 * same file. System fonts resolve by `font-family` in the webview, but fonts
 * imported into the app's font directory (or a custom path) are not installed
 * in the OS — the canvas would silently fall back to another family. Those are
 * fetched from the backend as a `data:` URL and registered with the CSS Font
 * Loading API under the element's family name.
 */

const previewUrls = new Map<string, Promise<string | null>>();
const faces = new Map<string, Promise<void>>();

/** CSS family name for a font file that carries no family name (custom path). */
export function customFontFamily(path: string): string {
  const base = path.split(/[\\/]/).pop() ?? path;
  return `niimbot-font-${base.replace(/[^A-Za-z0-9_-]/g, '_')}`;
}

function loadFace(family: string, path: string): Promise<void> {
  const key = `${family}\u0000${path}`;
  let pending = faces.get(key);
  if (!pending) {
    pending = (async () => {
      if (typeof document === 'undefined' || typeof FontFace === 'undefined') return;
      let url = previewUrls.get(path);
      if (!url) {
        url = fontPreviewUrl(path);
        previewUrls.set(path, url);
        url.catch(() => previewUrls.delete(path));
      }
      const href = await url;
      if (!href) return;
      const face = new FontFace(family, `url(${href})`);
      await face.load();
      document.fonts.add(face);
    })();
    faces.set(key, pending);
    pending.catch(() => faces.delete(key));
  }
  return pending;
}

export interface EditorFont {
  /** CSS family to pass to Konva / `measureTextWidth`; undefined = default stack. */
  family: string | undefined;
  /**
   * True when no file load is pending. Flips false → true once the face is
   * registered, so callers re-measure and remount text with the loaded face.
   */
  ready: boolean;
}

/**
 * CSS font family for a text element, registering its font file with the
 * browser when the webview cannot resolve it by family name (imported fonts,
 * custom `font_path`).
 */
export function useEditorFontFamily(
  family: string | undefined,
  path: string | undefined,
): EditorFont {
  const wanted = (family ?? '').trim();
  const file = (path ?? '').trim();
  const faceName = wanted || (file ? customFontFamily(file) : '');
  const needsLoad = isTauri() && file.length > 0 && faceName.length > 0;
  const [loaded, setLoaded] = useState<string | null>(null);

  useEffect(() => {
    if (!needsLoad) {
      setLoaded(null);
      return;
    }
    let cancelled = false;
    loadFace(faceName, file)
      .then(() => {
        if (!cancelled) setLoaded(faceName);
      })
      .catch(() => {
        if (!cancelled) setLoaded(null);
      });
    return () => {
      cancelled = true;
    };
  }, [needsLoad, faceName, file]);

  const ready = !needsLoad || loaded === faceName;
  // Before the face is ready a named family still renders through the CSS
  // fallback stack (same as before); an unnamed custom path waits for the face.
  return { family: faceName || undefined, ready };
}
