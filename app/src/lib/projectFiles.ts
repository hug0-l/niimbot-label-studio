import { downloadText, readTextFile as readBrowserTextFile } from './files';
import { isTauri } from './tauri';
import { PROJECT_EXTENSION } from '../project';

/**
 * Project file I/O.
 *
 * Desktop (Tauri): native dialog + fs plugins. Browser dev mode: download the
 * project as a file / read it through an `<input type="file">`.
 */

const PROJECT_FILTER = { name: 'NIIMBOT project', extensions: [PROJECT_EXTENSION] };
const BROWSER_ACCEPT = `.${PROJECT_EXTENSION},application/json`;

function withProjectExtension(path: string): string {
  return path.toLowerCase().endsWith(`.${PROJECT_EXTENSION}`)
    ? path
    : `${path}.${PROJECT_EXTENSION}`;
}

function fileNameOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export interface ProjectSource {
  name: string;
  text: string;
}

/** Ask where to save and write the project. Resolves with the target name, or null when cancelled. */
export async function saveProjectFile(text: string, suggestedName: string): Promise<string | null> {
  if (!isTauri()) {
    downloadText(text, suggestedName);
    return suggestedName;
  }
  const { save } = await import('@tauri-apps/plugin-dialog');
  const picked = await save({
    defaultPath: suggestedName,
    filters: [PROJECT_FILTER],
  });
  if (!picked) return null;
  const path = withProjectExtension(picked);
  const { writeTextFile } = await import('@tauri-apps/plugin-fs');
  await writeTextFile(path, text);
  return fileNameOf(path);
}

/** Ask for a PDF file (desktop only). Resolves the absolute path, or null. */
export async function pickPdfFile(): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: 'PDF', extensions: ['pdf'] }],
  });
  if (!picked || Array.isArray(picked)) return null;
  return picked;
}

/** Ask for a project file and read it. Resolves null when cancelled. */
export async function openProjectFile(): Promise<ProjectSource | null> {
  if (!isTauri()) {
    return readBrowserTextFile(BROWSER_ACCEPT);
  }
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [PROJECT_FILTER],
  });
  if (!picked || Array.isArray(picked)) return null;
  const { readTextFile } = await import('@tauri-apps/plugin-fs');
  return { name: fileNameOf(picked), text: await readTextFile(picked) };
}
