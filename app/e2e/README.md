# E2E tests (Playwright)

Browser-mode regression suite for the label editor. It runs against the Vite
dev server (no Tauri, no printer), so browser fallbacks are exercised:
downloads instead of save dialogs, `<input type="file">` instead of native
open dialogs, and "desktop only" printer actions.

## Run

```bash
cd app
npm install                  # once
npx playwright install chromium   # once
npm run e2e                  # headless Chromium
npm run e2e:ui               # interactive UI mode
```

The config starts `npm run dev -- --port 5174 --strictPort` itself and refuses
to reuse an existing server. On failure, screenshots and traces end up in
`test-results/`; open a trace with `npx playwright show-trace <trace.zip>`.

## Coverage

| Spec | Scenario |
| --- | --- |
| `smoke.spec.ts` | App boots, title, footer (size / dpi / element count), no console errors |
| `templates.spec.ts` | Gallery: category filter, search, sort, load a built-in template, footer updates |
| `elements.spec.ts` | Add a text element, edit its text in the properties panel, delete it |
| `values.spec.ts` | Edit a value, add a value key |
| `layers.spec.ts` | Rename a layer, hide/lock badges, Alt+ArrowUp reorder |
| `project-file.spec.ts` | Save project download, reopen it via the file input, document restored |
| `autosave.spec.ts` | Draft restore prompt after reload, no prompt after dismissing it |
| `i18n.spec.ts` | EN ↔ 繁中 switch and persistence across reload |
| `actual-size.spec.ts` | 1:1 toggle, calibration slider, calibration persisted after reload |
| `mail-merge.spec.ts` | CSV import, column mapping, row stepping, export all (2 downloads), close restores values |

## Notes / known quirks

- The layers row captures the pointer on press, so Chromium retargets a real
  double-click to the row. The rename test dispatches `dblclick` on the name
  span, and the Alt+ArrowUp test dispatches the shortcut on `window`, because
  the row's own arrow-key handler moves focus (and selection) first.
- Console errors are collected in `smoke.spec.ts`; the favicon 404 is ignored
  because `index.html` ships no favicon.
