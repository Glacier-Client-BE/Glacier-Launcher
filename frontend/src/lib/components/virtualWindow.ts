/**
 * Pure windowing math for fixed-height rows (or grid rows of `columns` items).
 * Kept free of DOM so it can be unit-tested and reused by VirtualList.svelte.
 */
export interface WindowRange {
  /** First rendered row (inclusive). */
  start: number
  /** Last rendered row (exclusive). */
  end: number
  /** Spacer height above the rendered rows, px. */
  padTop: number
  /** Spacer height below the rendered rows, px. */
  padBottom: number
  /** Total number of rows (not items). */
  rowCount: number
}

export function visibleRange(opts: {
  itemCount: number
  columns?: number
  rowHeight: number
  viewportHeight: number
  scrollTop: number
  overscanRows?: number
}): WindowRange {
  const columns = Math.max(1, Math.floor(opts.columns ?? 1))
  const rowCount = Math.ceil(Math.max(0, opts.itemCount) / columns)
  const rowH = Math.max(1, opts.rowHeight)
  const overscan = Math.max(0, opts.overscanRows ?? 3)

  const first = Math.floor(Math.max(0, opts.scrollTop) / rowH)
  const visible = Math.ceil(Math.max(0, opts.viewportHeight) / rowH)
  const start = Math.min(rowCount, Math.max(0, first - overscan))
  const end = Math.min(rowCount, first + visible + overscan)

  return {
    start,
    end: Math.max(start, end),
    padTop: start * rowH,
    padBottom: Math.max(0, rowCount - Math.max(start, end)) * rowH,
    rowCount,
  }
}
