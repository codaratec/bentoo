// SPDX-License-Identifier: MIT
// Original open/is/where integration kept unchanged for whole-query recovery.
import type { SpacesDoc, Page } from "./model.ts";
import { phaseField, isOpenPhase, type ViewFilter } from "./fields.ts";
import { passesClauses, clauseCount } from "./query-compat.ts";

export function passesFilter(
  doc: SpacesDoc, values: Map<string, unknown>, filter: unknown, page?: Page, today?: string,
): boolean {
  if (!filter || typeof filter !== 'object') return true
  const f = filter as ViewFilter
  if (f.open) {
    const pf = phaseField(doc)
    if (!isOpenPhase(pf, values.get(pf?.key ?? ''))) return false
  }
  const is = f.is
  if (is && typeof is === 'object') {
    for (const key of Object.keys(is)) {
      const want = is[key]
      // an empty list is NO CONSTRAINT, not "nothing passes" — a stored empty
      // would empty the board for a reason nobody could see
      if (!Array.isArray(want) || !want.length) continue
      const v = values.get(key)
      const mine = Array.isArray(v) ? v.map(String) : [String(v ?? '')]
      if (!want.some((w) => mine.includes(String(w)))) return false
    }
  }
  // The typed conditions are ANDed with everything above, whatever `any` says:
  // `any` was added with `where` and reaches only `where`. Making it reach `is`
  // or `open` would change what a file already on somebody's disk means.
  return passesClauses(doc, values, filter, page, today)
}

/** How many things a filter narrows by — what the Filter button counts. */
export const filterCount = (filter: unknown): number => {
  const f = (filter ?? {}) as ViewFilter
  const is = f.is && typeof f.is === 'object' ? f.is : {}
  return (f.open ? 1 : 0)
    + Object.keys(is).filter((k) => (is[k] ?? []).length).length
    // a half-built condition counts for nothing, exactly as an empty `is` list
    // does — the chip says how much the view is narrowed, not how many rows the
    // popover happens to be showing
    + clauseCount(filter)
}

