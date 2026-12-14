/**
 * Pure text fitting for the "fit text to box" option.
 *
 * The editor preview (Konva) and the printer renderer (fontdue) share the same
 * algorithm: greedy word wrapping at a candidate size, then a binary search for
 * the largest size whose wrapped text still fits inside the box. Measurement is
 * injected, so this module stays dependency-free and testable without a canvas.
 */

/** Smallest font size auto fitting will ever pick, in millimetres. */
export const MIN_FIT_FONT_MM = 0.8;

/** Line height as a multiple of the font size (matches Konva's lineHeight). */
export const FIT_LINE_HEIGHT = 1.15;

/** Binary search iterations: 24 halvings of the size range is sub-0.01 mm. */
export const FIT_ITERATIONS = 24;

export interface FitResult {
  /** Largest size that fits (same unit as `maxSize`), or `minSize`. */
  size: number;
  /** The text wrapped into lines at `size`. */
  lines: string[];
}

export interface FitOptions {
  /** Configured font size: the largest size the fitter may choose. */
  maxSize: number;
  /** Smallest allowed size; defaults to {@link MIN_FIT_FONT_MM}. */
  minSize?: number;
  /** Line height multiplier; defaults to {@link FIT_LINE_HEIGHT}. */
  lineHeight?: number;
  /** Width of one rendered line at a given size, in the box's units. */
  measure: (line: string, size: number) => number;
  /** Binary search iterations; defaults to {@link FIT_ITERATIONS}. */
  iterations?: number;
}

/**
 * Greedy word wrap: break at spaces, and break a single overlong word by
 * character. Explicit `\n` paragraphs are always kept.
 */
export function wrapText(
  text: string,
  maxWidth: number,
  measure: (line: string) => number,
): string[] {
  const out: string[] = [];
  for (const paragraph of text.split('\n')) {
    if (paragraph === '') {
      out.push('');
      continue;
    }
    let line = '';
    for (const word of paragraph.split(' ')) {
      const candidate = line === '' ? word : `${line} ${word}`;
      if (measure(candidate) <= maxWidth) {
        line = candidate;
        continue;
      }
      if (line !== '') {
        out.push(line);
        line = '';
      }
      if (word === '') continue;
      if (measure(word) <= maxWidth) {
        line = word;
        continue;
      }
      // The word alone is too wide: fill lines character by character.
      let chunk = '';
      for (const ch of word) {
        const next = chunk + ch;
        if (chunk !== '' && measure(next) > maxWidth) {
          out.push(chunk);
          chunk = ch;
        } else {
          chunk = next;
        }
      }
      line = chunk;
    }
    out.push(line);
  }
  return out;
}

/**
 * Largest font size at which `text` fits inside `boxWidth × boxHeight`.
 *
 * The text is wrapped at every candidate size, so shrinking can also add lines.
 * When even `minSize` does not fit, `minSize` is returned (never smaller).
 * A non-positive box means "no constraint": `maxSize` is kept.
 */
export function fitText(
  text: string,
  boxWidth: number,
  boxHeight: number,
  options: FitOptions,
): FitResult {
  const { measure, maxSize } = options;
  const minSize = Math.min(options.minSize ?? MIN_FIT_FONT_MM, maxSize);
  const lineHeight = options.lineHeight ?? FIT_LINE_HEIGHT;
  const iterations = options.iterations ?? FIT_ITERATIONS;
  const boxed =
    Number.isFinite(boxWidth) && Number.isFinite(boxHeight) && boxWidth > 0 && boxHeight > 0;

  if (!boxed || text === '') {
    return { size: maxSize, lines: text.split('\n') };
  }

  const linesAt = (size: number): string[] =>
    wrapText(text, boxWidth, (line) => measure(line, size));

  const fits = (size: number): boolean => {
    const lines = linesAt(size);
    if (lines.length * size * lineHeight > boxHeight) return false;
    return lines.every((line) => measure(line, size) <= boxWidth);
  };

  if (fits(maxSize)) return { size: maxSize, lines: linesAt(maxSize) };

  let low = minSize;
  let high = maxSize;
  for (let i = 0; i < iterations; i += 1) {
    const mid = (low + high) / 2;
    if (fits(mid)) low = mid;
    else high = mid;
  }
  const size = Math.max(minSize, low);
  return { size, lines: linesAt(size) };
}
