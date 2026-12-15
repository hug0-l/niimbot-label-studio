# niimbot-render

Label rendering for NIIMBOT thermal printers: a millimetre-based JSON
document goes in, the printer's 1-bit bitmap comes out.

The geometry follows the verified native renderer described in
`analysis/label_design.md`:

```
dots = round(mm * dpi / 25.4)
```

Output rows are packed MSB first, `ceil(width_px / 8)` bytes per row, with
`1` = a black dot. This is the row format the NIIMBOT protocol expects.

## Document schema

Coordinates are millimetres with a top-left origin. `{key}` placeholders in
`text`/`data` are resolved from `values`; unknown keys stay literal.

```json
{
  "version": 1,
  "width_mm": 12.0,
  "height_mm": 10.0,
  "dpi": 300,
  "values": { "value": "NIIM-001" },
  "elements": [
    { "type": "text", "x_mm": 0.4, "y_mm": 0.2, "w_mm": 11.2, "h_mm": 2.6,
      "text": "{value}", "font_size_mm": 2.0, "align": "center" },
    { "type": "qr", "x_mm": 1.2, "y_mm": 3.2, "w_mm": 9.6, "h_mm": 6.4,
      "data": "{value}", "ec": "M" },
    { "type": "barcode", "x_mm": 0, "y_mm": 4, "w_mm": 28, "h_mm": 8,
      "sym": "code128", "data": "{value}" },
    { "type": "datamatrix", "x_mm": 1, "y_mm": 12.5, "w_mm": 7, "h_mm": 7,
      "data": "{value}" },
    { "type": "image", "x_mm": 0, "y_mm": 0, "w_mm": 5, "h_mm": 5,
      "path": "logo.png" }
  ]
}
```

| element | fields |
|---|---|
| `text` | `x_mm`, `y_mm`, `w_mm`, `h_mm` (alignment box, default 0), `text`, `font_size_mm`, `align` (`left`/`center`/`right`, default `left`), `font_path` (optional) |
| `qr` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `data`, `ec` (`L`/`M`/`Q`/`H`, default `M`) |
| `barcode` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `sym`, `data` |
| `datamatrix` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `data` |
| `image` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `path` (PNG) |
| `date` | `x_mm`, `y_mm`, `w_mm`/`h_mm` (default 0), `format` (default `yyyy-MM-dd`; tokens `yyyy` `yy` `MM` `dd` `HH` `mm` `ss`), `value_key` (optional date source), `font_size_mm`, `align` |
| `serial` | `x_mm`, `y_mm`, `w_mm`/`h_mm`, `start` (default 1), `step` (default 1), `pad` (default 3), `prefix`, `suffix`, `font_size_mm`, `align` |
| `table` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `cells` (row-major text), `border` (default true), `font_size_mm` |
| `graph` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `kind` (`bar` default / `line`), `points` (comma-separated numbers) |
| `material` | `x_mm`, `y_mm`, `w_mm`, `h_mm`, `material`, `fill` (default false), `radius_mm` (default 1), `font_size_mm` |
| `bind` | `x_mm`, `y_mm`, `w_mm`/`h_mm`, `key` (values entry), `font_size_mm`, `align` |

The generated element fields are all optional with defaults, so documents
written for the older schema keep parsing unchanged. A `date` element uses
today (UTC) unless `value_key` points at a values entry such as
`"2026-12-14"`; set it for deterministic printed output. `serial` renders
the first number of the series (`start`), `table` scales the grid to the
box, and `graph` scales the values to the box height.

Barcode symbologies: `code128`, `gs1_128` (alias `gs1-128`), `ean13`,
`ean8`, `upce` (alias `upc-e`), `code39`, `code93` (alias `code-93`), `itf`,
`itf14` (alias `itf-14`), `codabar`. `pdf417` is accepted by the schema but
not encoded yet (it returns an element error). GS1-128 accepts the
human-readable AI form `(01)12345678901231(10)ABC` (parentheses dropped,
FNC1 inserted between fields) or raw AI data with ASCII GS separators.

Elements are drawn in array order (first = bottom). Unknown fields, unknown
element types and unknown enum values are rejected with the serde error
(including line/column for JSON input).

### Resolution

`dpi` defaults to **300** (D11 Pro class). Use **203** for D11/D110-class
printers, either as `"dpi": 203` in the document or with `--dpi 203` on the
command line.

### Print rotation

`print_rotation` (0/90/180/270, default 0) is the clockwise turn applied to
the rendered raster before printing. The document keeps the physical label
orientation: a landscape label (long side horizontal) uses 90 or 270 so its
short side spans the print head. `render` returns the unturned design;
`Rendered::rotate(degrees)` applies the turn and the CLI turns its output by
the document's value (override with `--rotate`).

## Library

```rust
use niimbot_render::{render, Document};

let doc = Document::from_json_str(json)?;
let rendered = render(&doc)?;          // uses the document dpi
println!("{}x{} dots, {} ink", rendered.width_px, rendered.height_px, rendered.ink_count());

rendered.write_png("label.png")?;      // 8-bit grayscale preview
rendered.write_bin("label.bin")?;      // packed 1-bit rows
# Ok::<(), niimbot_render::RenderError>(())
```

Main API:

* `Document::from_json_str` / `from_json_file` - parse and validate structure.
* `render(&Document) -> Result<Rendered, RenderError>` - render at the
  document's dpi.
* `render_with_dpi(&Document, dpi)` - render at an explicit dpi.
* `render_to_png(&Document, path)` - render and write the PNG preview.
* `Rendered { width_px, height_px, rows }` - `packed()`, `pixel(x, y)`,
  `ink_count()`, `from_packed()`, `to_png_bytes()`, `write_png()`,
  `write_bin()`.
* `mm_to_px(mm, dpi)`, `px_to_mm(px, dpi)`, `row_stride(width_px)`.

## CLI

```powershell
cargo run -p niimbot-render --bin render -- --template examples\example.json --out out\label
cargo run -p niimbot-render --bin render -- -t label.json -o out\label --dpi 203 --rotate 90
```

Writes `<prefix>.png` (preview) and `<prefix>.bin` (packed rows), creating the
parent directory if needed. The raster is turned by the document's
`print_rotation` unless `--rotate` overrides it.

## Fonts

Text uses a real TrueType font through `fontdue`. The font is, in order:

1. `font_path` on the text element,
2. `NIIMBOT_RENDER_FONT` (environment variable),
3. a discovered system font: `C:\Windows\Fonts\arial.ttf` and friends on
   Windows, `/System/Library/Fonts/...` on macOS, DejaVu/Liberation/Noto on
   Linux.

If none is found, rendering fails with `NoFont` listing the searched paths.

## Implementation notes and limits

* Text is laid out with fontdue metrics, one baseline per line; `align`
  positions each line inside the `w_mm` box. Vertical alignment is always top.
  Glyphs are not clipped to the box, only to the label.
* QR codes are scaled to `min(w_mm, h_mm)` and centred; no quiet zone is added
  (the box is expected to include it).
* 1D barcodes fill the full box height; module widths are rounded so the
  pattern always ends exactly at the box edge.
* Data Matrix symbols keep their aspect ratio inside the box.
* Images are composited over white, converted to luminance, scaled with a
  triangle filter preserving aspect, and thresholded at 128. **A missing
  image file is skipped**; an existing but undecodable file is an error.
* The 1D encoder is the [`barcoders`](https://crates.io/crates/barcoders)
  crate (the `barcode` crate named in the original spec is not published on
  crates.io). `code128` input is prefixed with the character-set-B selector
  that barcoders requires internally.
* GS1-128 is Code 128 with FNC1 (barcoders encodes FNC1 as `Ź`); the
  encoder auto-selects character set C for digit runs and B otherwise.
* UPC-E (parity + check digit from the UPC-A expansion) and ITF-14 (GS1
  check digit) are encoded locally on top of barcoders' EAN tables and
  interleaved 2 of 5. Codabar data is framed with `A` start/stop when no
  `A`-`D` framing is given. PDF417 is not implemented and reports an error.
* The PNG preview is 8-bit grayscale; the 1-bit data lives in the packed
  `.bin` rows.
* No rotation, margins, dithering or gray (V16) output yet - see
  `analysis/label_render.py` for the reference gray path.

## Tests

```powershell
cargo test -p niimbot-render
```

Covers geometry rounding, MSB-first packing, QR finder patterns, Code 128 bar
structure, Data Matrix L-border/clock track, image fit and thresholding,
strict JSON parsing, placeholder rules, and the full example document
(12x10 mm at 300 dpi -> 142x118 dots, 18 bytes/row).
