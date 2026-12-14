# UI/UX Audit - Label Studio (`app/`)

Date: 2026-12-14
Method: live app in Firefox (dev server), DOM inspection, computed styles,
contrast measurements, interaction checks, CSS/code review. Scope: the editor
UI (toolbar, palette, canvas, properties, values, layers, templates, printer
panel, footer). Dark theme, en + zh-TW.

## Scorecard

| Area | Rating | Notes |
|---|---|---|
| Visual hierarchy | Good | Clear toolbar / palette / canvas / inspector split |
| Colour & contrast | Good, one gap | `--faint` is 2.99:1 (see U1) |
| Component states | Fair | hover/disabled exist; focus styling is inconsistent (U6) |
| Accessibility | Fair | named buttons and modal roles are good; focus management, tabs, toasts, target sizes need work |
| i18n (zh-TW) | Good | full coverage, `lang="zh-Hant-TW"`, CJK font stack |
| Feedback | Good | toasts, status pills, empty states; toast is not announced (U2) |
| Flow | Good | insert -> edit -> save -> print stub; no dirty-state guard (U9) |

## What already works

- Contrast of the main palette: text/background 15.68:1, muted/panel 5.59:1,
  accent/background 11.97:1, accent-ink/accent 11.54:1, danger/panel 6.24:1,
  success/panel 8.98:1.
- All 22 buttons on the main screen have an accessible name.
- The templates modal has `role="dialog"`, `aria-modal="true"`, an `aria-label`
  and an Escape handler.
- Layer rows use `role="listbox"/option` with `aria-selected`, and icon buttons
  have `aria-pressed`.
- No animations or transitions are defined, so `prefers-reduced-motion` is moot.
- Empty states ("未選取元素"), disabled states, tooltips and keyboard shortcuts
  (Delete, arrows, Ctrl+S/O, Alt+arrows) exist.

## Findings

### P1 - fix before calling the editor accessible

**U1. `--faint` text fails contrast (2.99:1).**
`--faint: #5d6678` on `--panel: #171b22` is used in 11 places (hints,
subtitles, secondary labels). WCAG AA needs 4.5:1 for normal text.
Fix: raise to e.g. `#7c8798` (approx. 4.7:1) and keep the current colour only
for non-text decoration.

**U2. Toasts are invisible to screen readers.**
`App.tsx:433` renders `<div className={"toast ..."}>{toast.text}</div>` with no
live region. Fix: `role="status" aria-live="polite"` (or `role="alert"` for
errors) on the toast container.

**U3. Modal focus management is missing.**
Opening the Templates modal leaves focus on the toolbar button; there is no
focus trap and focus is not restored on close. Fix: focus the close button (or
the dialog) on open, trap Tab inside, restore focus to the trigger on close.

**U4. Tabs are incomplete.**
`role="tab"` is set but there is no `aria-selected`, no `aria-controls`, and the
panels have no `role="tabpanel"`/`aria-labelledby`. Fix: add all three, plus
`tabIndex={selected ? 0 : -1}` and arrow-key navigation.

**U5. Target size below 24x24 px (WCAG 2.2 AA).**
Measured: 8 of 23 interactive elements are under 24 px in one dimension -
zoom buttons 22x22, language buttons 32x21, printer chips 95x15. Fix: pad to at
least 24x24 (44x44 for touch), e.g. give `.icon-btn` 28x28 and the chips 6px
vertical padding.

### P2 - polish

**U6. Inconsistent focus styling.**
Only `.layer-row` has a custom `:focus-visible`. Other buttons fall back to the
browser outline (visible but inconsistent). Inputs do have a good focus ring
(accent border + glow). Fix: one global
`:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }`.

**U7. 11 px text density.**
Toolbar, footer and hints use 11 px; Traditional Chinese glyphs get cramped.
Fix: 12 px minimum for CJK, keep 11 px only for non-essential metadata.

**U8. Language switch has no pressed state.**
`.lang-switch button.active` is visual only. Fix: `aria-pressed` (or use
`role="radiogroup"` + `aria-checked`).

**U9. No unsaved-changes guard.**
New/Open replace the current document silently. Fix: track a dirty flag and
confirm before discarding (or autosave to localStorage).

**U10. Verify listbox semantics.**
`layers-list` is a `listbox`; make sure each row is `role="option"` (not just
`aria-selected`) and that Home/End/arrow keys move selection.

## Quick wins (ordered)

| # | Fix | Effort |
|---|---|---|
| U1 | Raise `--faint` contrast | 5 min |
| U2 | Toast live region | 5 min |
| U6 | Global focus-visible rule | 10 min |
| U8 | `aria-pressed` on language buttons | 10 min |
| U5 | Bump hit targets to >=24 px | 20 min |
| U4 | Complete tab semantics | 30 min |
| U3 | Modal focus trap + restore | 45 min |
| U9 | Dirty-state guard | 1 h |
| U10 | Listbox keyboard behaviour | 30 min |
