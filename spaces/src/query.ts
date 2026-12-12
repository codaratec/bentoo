// SPDX-License-Identifier: MIT
// Public query facade; all selection decisions use this app's Rust runtime.
import type { SpacesDoc, Page } from './model.ts'
import type { FieldSpec, IssueRow } from './fields.ts'
import type { Clause, QueryOp, DateRange } from './query-compat.ts'
import * as old from './query-compat.ts'
import * as oldFilter from './fields-query-compat.ts'
import { todayISO } from './journal.ts'
import { queryMetadata, queryOps, queryReadable, queryRows, queryWindow, directClause, QUERY_UNAVAILABLE } from './query-runtime.ts'
import type { QueryInvoke } from './query-runtime.ts'
export type { Clause, QueryOp, DateRange, DateWindow } from './query-compat.ts'
export { PAGE_KEYS, DATE_WINDOWS, pageKeyLabel, opLabel, numberOpLabel, windowLabel, weekStartDay, clauseSummary } from './query-compat.ts'

function meta(filter: unknown): Record<string, unknown> | null {
  const v = queryMetadata(filter)
  return v && typeof v === 'object' ? v as Record<string, unknown> : null
}
export function clausesOf(filter: unknown): Clause[] {
  const m = meta(filter)
  if (!m) return old.clausesOf(filter)
  const raw = filter && typeof filter === 'object' ? (filter as { where?: unknown }).where : undefined
  if (!m || !Array.isArray(m.indices) || !Array.isArray(raw) || !m.indices.every(i => Number.isInteger(i) && i >= 0 && i < raw.length)) return old.clausesOf(filter)
  return m.indices.map(i => { const c = raw[i] as Clause; return { key: c.key, op: c.op, v: typeof c.v === 'string' || typeof c.v === 'number' ? c.v : undefined } })
}
export function isAny(filter: unknown): boolean { const m = meta(filter); return typeof m?.any === 'boolean' ? m.any : old.isAny(filter) }
export function unknownFilterOps(filter: unknown): string[] {
  const m = meta(filter)
  return Array.isArray(m?.unknown) && m.unknown.every(v => typeof v === 'string') ? m.unknown : old.unknownFilterOps(filter)
}
export function clauseCount(filter: unknown): number { const m = meta(filter); return Number.isInteger(m?.count) && (m!.count as number) >= 0 ? m!.count as number : old.clauseCount(filter) }
export function queryFilterCount(filter: unknown): number { const m = meta(filter); return Number.isInteger(m?.filterCount) && (m!.filterCount as number) >= 0 ? m!.filterCount as number : oldFilter.filterCount(filter) }
export function opsFor(vt: string | undefined): QueryOp[] {
  const v = queryOps(vt)
  return Array.isArray(v) && v.every(x => typeof x === 'string') ? v as QueryOp[] : old.opsFor(vt)
}
export function readableOf(f: FieldSpec | undefined, value: unknown): string {
  const v = queryReadable(f, value)
  return typeof v === 'string' ? v : old.readableOf(f, value)
}
export function windowRange(word: string, today = todayISO(), locale?: string): DateRange | undefined {
  const v = queryWindow(word, today, locale)
  if (v === null) return undefined
  return v !== QUERY_UNAVAILABLE && v && typeof v === 'object' && (!('from' in v) || typeof v.from === 'string') && (!('to' in v) || typeof v.to === 'string') ? v as DateRange : old.windowRange(word, today, locale)
}
export function clausePasses(doc: SpacesDoc, values: Map<string, unknown>, c: Clause, page?: Page, today?: string): boolean | undefined {
  const filter = directClause(c)
  if (filter) {
    const v = queryRows(doc, [{ values, page }], filter, 'clause', today)
    if (v === null) return undefined
    if (typeof v === 'boolean') return v
  }
  return old.clausePasses(doc, values, c, page, today)
}
function selected(v: unknown, length: number): v is number[] {
  return Array.isArray(v) && v.every((n, i) => Number.isInteger(n) && n >= 0 && n < length && (i === 0 || n > v[i - 1]))
}
export function passesClauses(doc: SpacesDoc, values: Map<string, unknown>, filter: unknown, page?: Page, today?: string): boolean {
  const v = queryRows(doc, [{ values, page }], filter, 'clauses', today)
  return selected(v, 1) ? v.length === 1 : old.passesClauses(doc, values, filter, page, today)
}
export function queryFilterPasses(doc: SpacesDoc, values: Map<string, unknown>, filter: unknown, page?: Page, today?: string): boolean {
  const v = queryRows(doc, [{ values, page }], filter, 'filter', today)
  return selected(v, 1) ? v.length === 1 : oldFilter.passesFilter(doc, values, filter, page, today)
}
/** One bounded view plan; map indices back to the original row/page objects. */
export function filterRows(doc: SpacesDoc, rows: IssueRow[], filter: unknown, today?: string, invoke?: QueryInvoke): IssueRow[] {
  const v = queryRows(doc, rows, filter, 'filter', today, invoke)
  return selected(v, rows.length) ? v.map(i => rows[i]) : rows.filter(r => oldFilter.passesFilter(doc, r.values, filter, r.page, today))
}
