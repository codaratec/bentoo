// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Whole-stage recovery. The loops below are the frozen reference's loops;
// acknowledged Rust state and already-delivered callbacks are never replayed.
import { compare, isBlank, matchKey, textKeyReference as key } from './filter-reference.ts'
import type { Get, Distinct, DistinctOpts } from './filter-reference.ts'
export interface SeenState { seen: Map<string, unknown>; memo: Set<unknown>; blanks: boolean; truncated: boolean }
export interface Pending { at: number; row: number; value: unknown; displayDone?: boolean; display?: unknown }
export interface SortKey { vals: unknown[]; sign: number }
export function sortReference(keep: number[], keys: SortKey[]): number[] {
  return keep.sort((a, b) => {
    for (const k of keys) {
      const x = k.vals[a], y = k.vals[b], bx = isBlank(x), by = isBlank(y)
      if (bx !== by) return bx ? 1 : -1
      if (bx) continue
      const c = compare(x, y)
      if (c !== 0) return c * k.sign
    }
    return a - b
  })
}
export function continueDistinct(get: Get, col: string, rows: number, cap: number, opts: DistinctOpts,
  scan: number[] | null, n: number, needle: string, start: number, state: SeenState, pending: Pending[]): Distinct {
  const { seen, memo } = state
  const ready = new Map(pending.map(p => [p.at, p]))
  const memoCap = cap * 4
  let { blanks, truncated } = state
  for (let j = start; j < n; j++) {
    const p = ready.get(j)
    const i = p ? p.row : scan ? scan[j] : j
    if (!(i >= 0 && i < rows)) continue
    const v = p ? p.value : get(col, i)
    if (isBlank(v)) {
      if (needle) continue
      blanks = true
      if (truncated) break
      continue
    }
    if (memo.has(v)) continue
    if (memo.size < memoCap) memo.add(v)
    if (needle && !key(v).includes(needle)) {
      // A lost response may follow a display callback. Its exact returned
      // object/value is cached, while future callbacks remain live.
      if (p?.displayDone) { if (!key(p.display).includes(needle)) continue }
      else if (!(opts.display && key(opts.display(v)).includes(needle))) continue
    }
    const k = matchKey(v)
    if (seen.has(k)) continue
    if (seen.size >= cap) {
      truncated = true
      if (blanks || needle) break
      continue
    }
    seen.set(k, v)
  }
  const values = [...seen.values()].sort(compare)
  if (blanks) values.push(null)
  return { values, truncated }
}
