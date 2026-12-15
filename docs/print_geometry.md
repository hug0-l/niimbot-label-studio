# Print geometry: safe area, bleed, and what is physically lost

Numbers are for the D11 Pro (300 dpi, 144-dot head) on T14x40-155 paper,
which is the roll in use. All figures are derived from the verified print
sequence (`docs/d11pro_print_playbook.md`), not from the official app.

## Axes

| Axis | Printer raster | Editor canvas (landscape) |
|---|---|---|
| across the head | 144 dots = 12.192 mm | the label's **short** side (height) |
| along the label | rows, 472 dots = 39.97 mm | the label's **long** side (width) |

The catalog already says this: `D11_Pro.defaultSizeMm = [30, 12]`,
`printDirection = 90`. The editor must therefore treat **height** as the
printhead-limited axis, not width.

## Regions, from the outside in

1. **Paper edge** — 14 mm x 40 mm, rounded rectangle, gap paper.
2. **Bleed / cut band** — everything between the paper edge and the safe
   area. Two causes, both real:
   - the head is narrower than the paper: `(14 - 12.192) / 2 = 0.904 mm`
     unreachable at each long edge (measured with the column ruler);
   - the rounded ends clip the first and last rows (the 472-row ruler showed
     `0` cut in half, `470` sitting in the end margin).
3. **Safe area** — what is guaranteed to print and survive trimming.
   Default `0.5 mm` is too optimistic for this stock; use
   `0.9 mm` on the long edges plus the corner radius on the ends.
4. **Content overflow** — elements whose bounding box leaves the paper.
   These are silently clipped by the printer, so the editor must show them.

## Required editor guides (preview only, never exported)

| Guide | Appearance | Trigger |
|---|---|---|
| Safe area | dashed amber rectangle | always when the toggle is on |
| Bleed band | diagonal hatch between safe area and paper edge | always |
| Non-printable strip | translucent red fill + dashed edge, **on the head axis** | when the head-limited dimension exceeds the printable width |
| Content overflow | red outline on the outside part of the element | element bbox outside the paper |
| Cut preview | rounded-corner mask, radius configurable (default 1.5 mm) | separate toggle |

The PNG export must stay byte-identical: every guide lives in the overlay
layer, which the export path already hides.

## Fonts and Chinese text

- A text element's `font_family` is accepted by the document schema (it no
  longer triggers an `unknown field` error).
- Desktop font selection stores the actual `font_path` for any local font
  (system or imported), and the Rust renderer reads that font file directly, so
  the printed face matches the canvas selection.
- Without `font_path`, common family names are mapped to installed font files
  (Arial, Segoe UI, Microsoft JhengHei/YaHei, Noto Sans TC, PingFang, ...).
- Characters missing from the primary font fall back per character to a
  CJK-capable system font (`msjh.ttc` / `msyh.ttc` / `mingliu.ttc` / `simsun.ttc`
  on Windows, PingFang/Songti on macOS, Noto CJK/WQY on Linux; override with
  `NIIMBOT_RENDER_CJK_FONT`), so Chinese text prints even with the default font.

## Status

Fixed:

- `CanvasStage.tsx`: the non-printable strip follows the printhead axis
  (`printRotation` quarter turn → y axis); a 50 x 12 mm landscape label no
  longer shades 38 mm red. `applyModelDefaults` puts the length on x and the
  printable width on y with `print_rotation = 90`; the clamp applies to the
  head axis.
- `SAFE_MARGIN_MM = 0.9`.
- Bleed hatch (`bleedHatchSegments`), content-overflow outlines
  (`overflowGuides` / `overflowRects`) and the cut-preview toggle + radius
  (`parseCutPreviewEnabled`, `parseCutRadiusMm`, persisted in
  `niimbot.cutPreview` / `niimbot.cutRadius`).
- Unit coverage in `app/src/safeArea.test.ts`; E2E coverage in
  `app/e2e/safe-area.spec.ts`.
- Orientation consistency: paper presets now create landscape documents in the
  physical label orientation (length on x, printable width on y, e.g.
  `40 × 12 mm`). Any size change that leaves the print rotation unable to fit
  the head auto-turns it a quarter clockwise (`fitPrintRotation` in
  `rotation.ts`), and `applyModelDefaults` uses the model's `printDirection`
  instead of a hardcoded 90. The Print tab shows the effective automatic
  orientation; the manual 0/90/180/270 override is under the collapsed
  "Advanced: print orientation" section.
- Element rotation: elements carry an optional clockwise `rotation`
  (0/90/180/270) around their box centre. The canvas Transformer has a rotate
  handle snapped to quarter turns; the properties panel has 0/90/180/270
  buttons. Konva rotates the node around its centre and the Rust renderer
  (`draw_rotated` in `niimbot-render/src/render.rs`) renders the element into a
  box-sized sub-canvas, turns it a quarter clockwise and blends it centred on
  the same point, so canvas, PNG export and printed output agree.

Open:

- The 0.9 mm margin is symmetric. The column-ruler print (144 x 240 dots)
  showed the head reaches both long edges of the 12.2 mm area; a horizontal
  offset correction can be added once the gap from each bar to the paper edge
  is read off the physical label.
