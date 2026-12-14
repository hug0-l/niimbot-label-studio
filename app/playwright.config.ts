import { defineConfig } from '@playwright/test';

/**
 * E2E regression suite for the web (browser) mode of the label editor.
 *
 * Runs against the Vite dev server on a dedicated port so it never collides
 * with a manual `npm run dev` session on 5173. The app detects the missing
 * Tauri runtime and falls back to browser file I/O (downloads / <input>).
 */
export default defineConfig({
  testDir: './e2e',
  // The editor keeps a single autosaved draft per browser profile; one worker
  // keeps failures readable and avoids racing on shared local storage.
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: 'http://localhost:5174',
    viewport: { width: 1440, height: 900 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    video: 'off',
  },
  projects: [{ name: 'chromium', use: { browserName: 'chromium' } }],
  webServer: {
    command: 'npm run dev -- --port 5174 --strictPort',
    url: 'http://localhost:5174',
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
