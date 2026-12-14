/** Batch label estimate for the Data panel. */

export interface BatchEstimate {
  /** Labels the batch needs: rows x copies (copies at least 1). */
  labels: number;
  /** Labels left on the roll, or null when unknown. */
  remaining: number | null;
  /** True when the batch needs more labels than the roll has left. */
  exceeds: boolean;
}

/**
 * Estimate how many labels a batch uses and whether it fits on the roll.
 *
 * `copies` is clamped to 1..99 (the print dialog's range) and a negative
 * row count counts as an empty batch. An unknown remaining count never warns.
 */
export function estimateBatch(
  rowCount: number,
  copies: number,
  remaining: number | null,
): BatchEstimate {
  const rows = Number.isFinite(rowCount) ? Math.max(0, Math.floor(rowCount)) : 0;
  const perRow = Number.isFinite(copies) ? Math.min(99, Math.max(1, Math.floor(copies))) : 1;
  const labels = rows * perRow;
  const left = remaining === null ? null : Math.max(0, Math.floor(remaining));
  return { labels, remaining: left, exceeds: left !== null && labels > left };
}
