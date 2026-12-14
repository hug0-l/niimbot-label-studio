import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// Tauri expects a fixed port and does not want Vite to clear the terminal.
export default defineConfig({
  plugins: [react()],
  base: './',
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    target: 'es2021',
  },
  test: {
    // Only unit tests; e2e/*.spec.ts are Playwright specs.
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
