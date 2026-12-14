export interface BackendStatus {
  inTauri: boolean;
  printLabel: (json: string) => Promise<string>;
}

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Ask the Tauri shell to print a label JSON document.
 * The Rust side currently returns "not connected" (no printer transport yet).
 * In a plain browser there is no shell, so the same answer is returned locally.
 */
export async function printLabel(json: string): Promise<string> {
  if (!isTauri()) return 'not connected (browser preview)';
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<string>('print_label', { json });
}
