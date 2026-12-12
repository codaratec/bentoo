// SPDX-License-Identifier: MIT
// Lexical/calendar primitives for the independent spaces query runtime.
import type { SpacesDoc, Page } from './model.ts'
import { fieldsOf, type FieldSpec } from './fields.ts'
import { todayISO, stepDay } from './journal.ts'
import { invokeRuntime } from './runtime.ts'
import { weekStartDay, type Clause } from './query-compat.ts'

export const QUERY_UNAVAILABLE = Symbol('query unavailable')
type Tag = { k: string; s: string; n?: number | null; items?: (Tag | null)[] }
type Budget = { nodes: number; chars: number }
export type QueryRow = { values: Map<string, unknown>; page?: Page }
export type QueryInvoke = (r: { op: string; [key: string]: unknown }) => { ok: boolean; [key: string]: unknown } | null
const unsupported = (): never => { throw new Error('unsupported query projection') }
function charge(b: Budget, text = '') {
  b.nodes++; b.chars += text.length
  if (b.nodes > 50_000 || b.chars > 2 * 1024 * 1024) unsupported()
}
function plain(value: object): void {
  if (Array.isArray(value) && value.length > 50_000) unsupported()
  const proto = Object.getPrototypeOf(value), keys = Reflect.ownKeys(value)
  if (proto !== Object.prototype && proto !== Array.prototype && proto !== null) unsupported()
  if (keys.length > 100_000 || keys.some(k => typeof k !== 'string' || 'get' in Object.getOwnPropertyDescriptor(value, k)!)) unsupported()
  if (['toString', 'valueOf', ...(Array.isArray(value) ? ['join'] : [])].some(k => Object.hasOwn(value, k))) unsupported()
}
function coercionSafe(value: unknown, b: Budget, depth = 0): void {
  charge(b)
  if (depth > 16) unsupported()
  if (typeof value === 'function' || typeof value === 'symbol' || typeof value === 'bigint') unsupported()
  if (value !== null && typeof value === 'object') {
    plain(value)
    if (Array.isArray(value)) for (const v of value) coercionSafe(v, b, depth + 1)
  }
}
function scalar(value: unknown, b: Budget): Tag {
  coercionSafe(value, b)
  if (typeof value === 'function' || typeof value === 'symbol' || typeof value === 'bigint') unsupported()
  const k = value === undefined ? 'u' : value === null ? 'null' : Array.isArray(value) ? 'a' : ({ string: 's', number: 'n', boolean: 'b', object: 'o' } as Record<string, string>)[typeof value]
  const s = String(value), n = Array.isArray(value) ? NaN : Number(value)
  charge(b, s)
  return { k, s, n: Number.isFinite(n) ? n : null }
}
function tagged(value: unknown, b: Budget): Tag {
  const out = scalar(value, b)
  if (Array.isArray(value)) {
    if (value.length > 50_000) unsupported()
    out.items = Array.from({ length: value.length }, (_, i) => i in value ? scalar(value[i], b) : null)
  }
  return out
}
function clauseValue(value: unknown, b: Budget): Tag {
  return typeof value === 'string' || typeof value === 'number' ? scalar(value, b) : { k: value === undefined ? 'u' : value === null ? 'null' : typeof value === 'boolean' ? 'b' : 'o', s: typeof value === 'boolean' ? String(value) : '' }
}
export function projectFilter(filter: unknown, b: Budget): Record<string, unknown> {
  if (!filter || typeof filter !== 'object') return {}
  plain(filter)
  const f = filter as Record<string, unknown>
  const out: Record<string, unknown> = { any: clauseValue(f.any, b), open: tagged(f.open, b) }
  if (Array.isArray(f.where)) {
    if (f.where.length > 256) unsupported()
    out.where = f.where.map(c => {
      charge(b)
      if (!c || typeof c !== 'object') return null
      plain(c)
      const item = c as Record<string, unknown>
      if (typeof item.key === 'string') charge(b, item.key)
      if (typeof item.op === 'string') charge(b, item.op)
      return { key: typeof item.key === 'string' ? item.key : null, op: typeof item.op === 'string' ? item.op : null, v: clauseValue(item.v, b) }
    })
  }
  if (f.is && typeof f.is === 'object') {
    plain(f.is)
    out.is = Object.keys(f.is).map(key => {
      charge(b, key)
      const value = (f.is as Record<string, unknown>)[key]
      if (value !== null && typeof value === 'object') plain(value)
      return { key, value: tagged(value, b), length: tagged(((value ?? []) as { length?: unknown }).length, b) }
    })
  }
  return out
}
function projectField(f: FieldSpec | undefined, b: Budget): Record<string, unknown> {
  if (!f) return {}
  plain(f); charge(b, typeof f.key === 'string' ? f.key : '')
  if (typeof f.vt === 'string') charge(b, f.vt)
  const out: Record<string, unknown> = { key: typeof f.key === 'string' ? f.key : null, vt: typeof f.vt === 'string' ? f.vt : null }
  if (f.options !== undefined && f.options !== null) {
    if (!Array.isArray(f.options) || f.options.length > 10_000) unsupported()
    out.options = f.options.map(o => {
      if (!o || typeof o !== 'object') unsupported()
      plain(o)
      if (o.label !== undefined && o.label !== null && typeof o.label !== 'string') unsupported()
      if (typeof o.label === 'string') charge(b, o.label)
      if (typeof o.id === 'string') charge(b, o.id)
      return { id: typeof o.id === 'string' ? o.id : null, label: o.label, group: tagged(o.group, b) }
    })
  }
  return out
}
const budget = (): Budget => ({ nodes: 0, chars: 0 })
function direct(op: string, args: Record<string, unknown>, invoke: QueryInvoke): unknown {
  try { const r = invoke({ op: `spaces.query.${op}`, ...args }); return r?.ok === true && 'value' in r ? r.value : QUERY_UNAVAILABLE } catch { return QUERY_UNAVAILABLE }
}
export function queryMetadata(filter: unknown, invoke: QueryInvoke = invokeRuntime): unknown {
  try { return direct('meta', { filter: projectFilter(filter, budget()) }, invoke) } catch { return QUERY_UNAVAILABLE }
}
export const queryOps = (vt: unknown, invoke: QueryInvoke = invokeRuntime): unknown => direct('ops', { vt: typeof vt === 'string' ? vt : null }, invoke)
export function queryReadable(f: FieldSpec | undefined, value: unknown, invoke: QueryInvoke = invokeRuntime): unknown {
  try { const b = budget(); return direct('readable', { field: projectField(f, b), value: tagged(value, b) }, invoke) } catch { return QUERY_UNAVAILABLE }
}
function calendar(r: Record<string, unknown>): unknown {
  if (typeof r.iso !== 'string') unsupported()
  if (r.kind === 'step') {
    if (!Number.isInteger(r.days) || Math.abs(r.days as number) > 7) unsupported()
    return stepDay(r.iso as string, r.days as number)
  }
  if (r.kind !== 'parts') unsupported()
  const [y, m, d] = (r.iso as string).split('-').map(Number), day = new Date(y, m - 1, d), last = new Date(y, m, 0)
  return { year: String(y), month: String(m), weekday: day.getDay(), last: `${last.getFullYear()}-${String(last.getMonth() + 1).padStart(2, '0')}-${String(last.getDate()).padStart(2, '0')}` }
}
let sequence = 0
const active = new Set<number>()
function session(input: Record<string, unknown>, invoke: QueryInvoke): unknown {
  do { sequence = sequence >= 0xffff_ffff ? 1 : sequence + 1 } while (active.has(sequence))
  const handle = sequence; active.add(handle)
  try {
    let reply = invoke({ op: 'spaces.query.start', handle, ...input })
    for (let round = 0; round < 16; round++) {
      if (reply?.ok !== true || reply.handle !== handle) return QUERY_UNAVAILABLE
      if (reply.status === 'done') return 'value' in reply ? reply.value : QUERY_UNAVAILABLE
      if (reply.status !== 'host' || !Array.isArray(reply.requests) || !reply.requests.length || reply.requests.length > 50_000) return QUERY_UNAVAILABLE
      const results = reply.requests.map(r => {
        if (!r || typeof r !== 'object') unsupported()
        if (r.kind === 'lower') { if (typeof r.value !== 'string' || r.value.length > 2 * 1024 * 1024) unsupported(); return r.value.toLowerCase() }
        return calendar(r)
      })
      reply = invoke({ op: 'spaces.query.advance', handle, results })
    }
    return QUERY_UNAVAILABLE
  } catch { return QUERY_UNAVAILABLE } finally {
    try { invoke({ op: 'spaces.query.dispose', handle }) } catch { /* unavailable engine */ }
    active.delete(handle)
  }
}
export function queryRows(doc: SpacesDoc, rows: readonly QueryRow[], filter: unknown, mode: 'filter' | 'clauses' | 'clause', today?: string, invoke: QueryInvoke = invokeRuntime): unknown {
  try {
    if (rows.length > 10_000) return QUERY_UNAVAILABLE
    const b = budget(), schema = fieldsOf(doc)
    if (schema.length > 10_000) return QUERY_UNAVAILABLE
    const fields = schema.map(f => { if (!f || typeof f !== 'object' || typeof f.key !== 'string') unsupported(); return projectField(f, b) })
    const projection = rows.map(row => ({ title: tagged(row.page?.title, b), values: Array.from(row.values, ([key, v]) => {
      if (typeof key !== 'string') unsupported()
      charge(b, key); return [key, tagged(v, b)]
    }) }))
    const projectedFilter = projectFilter(filter, b)
    return session({ mode, filter: projectedFilter, fields, rows: projection, today: today ?? todayISO(), weekStart: weekStartDay() }, invoke)
  } catch { return QUERY_UNAVAILABLE }
}
export function queryWindow(word: string, today: string, locale?: string, invoke: QueryInvoke = invokeRuntime): unknown {
  return session({ mode: 'window', window: word, today, weekStart: weekStartDay(locale), fields: [], rows: [] }, invoke)
}
export function directClause(c: Clause): Record<string, unknown> | null {
  if (typeof c.key !== 'string' || !c.key || typeof c.op !== 'string' || !c.op || (c.v !== undefined && typeof c.v !== 'string' && typeof c.v !== 'number')) return null
  return { where: [c] }
}
