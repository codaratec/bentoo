#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Actual independent WASM against the frozen original query and filter engines.
import assert from 'node:assert/strict'
import { register } from 'node:module'
register('./lib/ts-resolve-hooks.mjs', import.meta.url)
const old = await import('../spaces/src/query-compat.ts')
const oldFilter = await import('../spaces/src/fields-query-compat.ts')
const query = await import('../spaces/src/query.ts')
const bridge = await import('../spaces/src/query-runtime.ts')
const { invokeRuntime, runtimeInfo } = await import('../spaces/src/runtime.ts')
import type { SpacesDoc, Page } from '../spaces/src/model.ts'
import type { IssueRow } from '../spaces/src/fields.ts'
import type { Clause } from '../spaces/src/query.ts'
import type { QueryInvoke } from '../spaces/src/query-runtime.ts'

let checks = 0
const eq = (a: unknown, b: unknown, label: string) => { assert.deepStrictEqual(a, b, label); checks++ }
const ok = (v: unknown, label: string) => { assert.ok(v, label); checks++ }
const fields = [
  { key: 'state', label: 'State', vt: 'select', options: [{ id: 'open', label: 'In Progress', group: 'started' }, { id: 'done', label: 'Finished', group: 'done' }, { id: 'cancel', label: 'Cancelled', group: 'cancelled' }, { id: 'undefined', label: 'Unset phase', group: 'done' }] },
  { key: 'n', label: 'Number', vt: 'number' }, { key: 'due', label: 'Due', vt: 'date' },
  { key: 'tags', label: 'Tags', vt: 'labels', options: [{ id: 'a', label: 'ΟΣ' }, { id: 'b', label: 'İstanbul' }, { id: 'a', label: 'Wrong duplicate' }] },
  { key: 'text', label: 'Text', vt: 'text' }, { key: '__proto__', label: 'Literal key', vt: 'text' },
]
const doc = { format: 'bento/spaces', version: 1, docId: 'preserved-doc', title: 'Query proof', home: 'home', pages: [], fields } as unknown as SpacesDoc
const row = (id: string, values: Record<string, unknown> = {}, title = id): IssueRow => ({ page: { id, title, blocks: [] } as Page, values: new Map(Object.entries(values)) })
const stats = () => invokeRuntime({ op: 'spaces.query.stats' })!
const clean = () => eq(stats().sessions, 0, 'no query session retained')
ok(runtimeInfo().backend === 'rust-wasm' && runtimeInfo().features.includes('spaces-query'), 'actual spaces query WASM loaded')
eq(invokeRuntime({ op: 'type.paginate.stats' }), null, 'spaces does not accept another app core')
clean()

const filters: unknown[] = [null, undefined, 0, '', [], {}, { where: 'invalid' }, { any: true },
  { where: [null, {}, false, { key: '', op: 'eq', v: 1 }, { key: 'n', op: '', v: 1 }] },
  { where: [{ key: 'n', op: 'gt', v: undefined }, { key: 'text', op: 'contains', v: '' }, { key: 'n', op: 'empty' }] },
  { any: 'true', where: [{ key: 'future', op: 'approximately', v: 1 }, { key: 'due', op: 'in', v: 'fortnight' }, { key: 'future', op: 'approximately' }] },
  { open: true, is: { state: [], tags: ['a'], ignored: 'non-array' }, where: [{ key: ':title', op: 'contains', v: 'title' }] },
  { open: 1, is: { odd: { length: 3 }, other: 'abc', none: null }, where: [{ key: 'n', op: 'eq', v: NaN }, { key: 'n', op: 'ne', v: -0 }] },
]
for (const f of filters) {
  eq(query.clausesOf(f), old.clausesOf(f), 'clause shape, absent/numeric v and file order')
  eq(query.isAny(f), old.isAny(f), 'strict all/any flag')
  eq(query.unknownFilterOps(f), old.unknownFilterOps(f), 'unknown operators/windows in first-seen order')
  eq(query.clauseCount(f), old.clauseCount(f), 'half-built and unknown clause counts')
  eq(query.queryFilterCount(f), oldFilter.filterCount(f), 'open/is/where filter chip count')
}
for (const vt of ['number', 'date', 'select', 'labels', 'text', 'new-type', undefined]) eq(query.opsFor(vt), old.opsFor(vt), 'picker operator order')
const values: unknown[] = [undefined, null, '', 0, -0, 1, -3, NaN, Infinity, -Infinity, true, false, '0', '  ', '0x10', 'NaN', '1e2', 'A', 'a', 'ΟΣ', 'İstanbul', '😀', '\ue000', [], ['a', 'b'], [null, undefined, 'x'], [''], [1], [1, 2], [true, false], [['a', 'b'], null], {}, { x: 1 }, Array(2)]
const ops = ['eq', 'ne', 'contains', 'notContains', 'gt', 'gte', 'lt', 'lte', 'empty', 'notEmpty', 'in', 'unknown']
const wants = ['a', 'ΟΣ', 0, 3, '', NaN, Infinity, -Infinity, -0, '  ', '0x10', '😀', '\ue000', undefined]
for (const f of [undefined, fields[0], fields[3]]) for (const v of values) eq(query.readableOf(f as never, v), old.readableOf(f as never, v), 'readable labels/duplicates/arrays/holes and JS spelling')

let requests = 0
let firstStart: Record<string, unknown> | undefined
const tracked: QueryInvoke = request => {
  if (request.op === 'spaces.query.start') { requests++; firstStart ??= structuredClone(request) }
  const reply = invokeRuntime(request)
  ok(reply?.ok, `real WASM accepted ${request.op}`)
  return reply
}
for (let i = 0; i < values.length; i++) for (const op of ops) for (const key of ['n', 'text', 'tags', ':title']) {
  const r = row('r', { n: values[i], text: values[i], tags: values[i] }, 'Title ΟΣ 😀')
  const c = { key, op, v: op === 'in' ? 'week' : wants[(i + 7) % wants.length] } as Clause
  const expected = old.clausePasses(doc, r.values, c, r.page, '2026-03-08')
  const result = bridge.queryRows(doc, [r], { where: [c] }, 'clause', '2026-03-08', tracked)
  eq(result, expected === undefined ? null : expected, `all operators: actual WASM three-valued result (${i}/${key}/${op}/${String(c.v)})`)
  eq(query.clausePasses(doc, r.values, c, r.page, '2026-03-08'), expected, 'public direct clause facade')
}
for (const v of [true, false, null, [], {}]) {
  const r = row('legacy', { text: v })
  const c = { key: 'text', op: 'eq', v } as unknown as Clause
  eq(query.clausePasses(doc, r.values, c, r.page), old.clausePasses(doc, r.values, c, r.page), 'legacy direct-call value outside Clause type retains reference path')
}
clean()

let seed = 0x513ea
const rand = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 2 ** 32 }
for (let sample = 0; sample < 100; sample++) {
  const rows = Array.from({ length: 35 }, (_, i) => row(`p-${i}`, { state: ['open', 'done', 'cancel', 'new-state'][Math.floor(rand() * 4)], n: values[Math.floor(rand() * values.length)], text: values[Math.floor(rand() * values.length)], tags: values[Math.floor(rand() * values.length)], due: ['2026-03-07', '2026-03-08', '2026-03-09', '2026-03-14', ''][Math.floor(rand() * 5)] }, i % 2 ? 'Title ΟΣ' : 'Other 😀'))
  const where = Array.from({ length: 1 + Math.floor(rand() * 6) }, () => ({ key: ['state', 'n', 'tags', 'text', 'due', ':title'][Math.floor(rand() * 6)], op: ops[Math.floor(rand() * ops.length)], v: ['a', 'ΟΣ', 0, 3, '', 'week', 'today', 'fortnight'][Math.floor(rand() * 8)] }))
  const filter = { any: rand() < .5, open: rand() < .3, is: rand() < .3 ? { state: ['open', 'new-state'] } : {}, where }
  const expected = rows.filter(r => oldFilter.passesFilter(doc, r.values, filter, r.page, '2026-03-08'))
  const actual = query.filterRows(doc, rows, filter, '2026-03-08', tracked)
  eq(actual, expected, 'seeded full open/is/where selection')
  ok(actual.every(r => rows.includes(r) && rows[rows.indexOf(r)].page === r.page), 'original row/page/value identities restored')
  clean()
}
{
  const rows = [row('x', { state: 'done' }), row('y', { state: 'open' })]
  eq(query.filterRows(doc, rows, { any: true, open: true, where: [{ key: 'n', op: 'unknown' }] }).map(r => r.page.id), ['y'], 'unknown OR never bypasses independent open constraint')
  eq(query.filterRows(doc, rows, { any: true, where: [{ key: 'n', op: 'gt', v: 100 }, { key: 'n', op: 'unknown' }] }).length, 2, 'unknown OR shows a superset')
  eq(query.filterRows(doc, [row('missing')], { open: true }).length, 0, 'missing phase value matches literal undefined option id')
}
const previousTZ = process.env.TZ
try {
  for (const tz of ['UTC', 'America/Los_Angeles', 'Europe/Berlin', 'Pacific/Kiritimati', 'Australia/Lord_Howe']) {
    process.env.TZ = tz
    for (const today of ['2024-02-29', '2026-03-08', '2026-03-29', '2026-10-25', '2026-11-01', '2026-12-31', '0000-01-01', 'bad-date']) for (const locale of ['en-US', 'de-DE', 'ar-EG', 'invalid_locale']) for (const w of ['today', 'week', 'month', 'past', 'future', 'fortnight']) {
      eq(query.windowRange(w, today, locale), old.windowRange(w, today, locale), `local calendar ${tz}/${locale}/${today}/${w}`)
    }
  }
} finally { if (previousTZ === undefined) delete process.env.TZ; else process.env.TZ = previousTZ }
clean()

const failureRows = [row('a', { state: 'open', text: 'ΟΣ hello' }), row('b', { state: 'done', text: 'other' })]
const failureFilter = { where: [{ key: 'text', op: 'contains', v: 'ος' }] }
const expectedFailure = failureRows.filter(r => oldFilter.passesFilter(doc, r.values, failureFilter, r.page))
for (const fault of ['unavailable', 'lost-start', 'lost-advance', 'throw', 'bad-host', 'bad-handle', 'bad-result'] as const) {
  let injected = false
  const invoke: QueryInvoke = request => {
    if (fault === 'unavailable') return null
    const reply = invokeRuntime(request)
    if (request.op.endsWith('.dispose')) return reply
    if (!injected && (fault !== 'lost-advance' || request.op.endsWith('.advance'))) {
      injected = true
      if (fault === 'throw') throw new Error('test failure')
      if (fault === 'bad-host') return { ...reply!, status: 'host', requests: [{ kind: 'step', iso: '2026-01-01', days: 100 }] }
      if (fault === 'bad-handle') return { ...reply!, handle: 4_000_000_000 }
      if (fault === 'bad-result') return { ...reply!, status: 'done', value: [999_999] }
      return null
    }
    return reply
  }
  eq(query.filterRows(doc, failureRows, failureFilter, undefined, invoke), expectedFailure, `${fault}: whole-batch compatible result`)
  if (fault !== 'unavailable') ok(injected, `${fault}: real request failed`)
  clean()
  eq(query.filterRows(doc, failureRows, failureFilter, undefined, tracked), expectedFailure, 'subsequent real Rust query recovers')
}
{
  const rows = [row('lone', { text: '\ud800' })], filter = { where: [{ key: 'text', op: 'contains', v: '\ud800' }] }
  eq(query.filterRows(doc, rows, filter), rows, 'lone UTF-16 surrogate keeps original complete result')
  clean()
  let touched = 0
  const evil = { toString() { touched++; return 'bad' } }
  eq(query.filterRows(doc, [row('exotic', { text: [evil] })], { where: [{ key: 'text', op: 'unknown' }] }).length, 1, 'unsupported coercion retains unknown-clause short circuit')
  eq(touched, 0, 'projection does not invoke nested custom coercion')
  let calls = 0
  const over = { where: Array.from({ length: 257 }, () => ({ key: 'text', op: 'contains', v: 'no' })), any: true }
  eq(query.filterRows(doc, failureRows, over, undefined, () => { calls++; return null }), failureRows.filter(r => oldFilter.passesFilter(doc, r.values, over, r.page)), 'over-budget clauses recover whole batch')
  eq(calls, 0, 'host budget rejects before allocating query handle')
  const sparse = [row('sparse', { text: Array(50_001) })]
  eq(query.filterRows(doc, sparse, { where: [{ key: 'text', op: 'unknown' }] }, undefined, () => { calls++; return null }), sparse, 'oversized sparse values keep unknown-clause superset without coercion')
  eq(calls, 0, 'sparse-array size is rejected before traversal or serialization')
  const expandedField = { key: 'tags', label: 'Tags', vt: 'labels', options: [{ id: 'a', label: 'x'.repeat(16_384) }] }
  eq(bridge.queryReadable(expandedField as never, Array(10_000).fill('a')), bridge.QUERY_UNAVAILABLE, 'option expansion is rejected inside real WASM before an enormous readable string is allocated')
  clean()
}

ok(requests > 1000, 'differential exercised thousands of actual WASM query starts')
ok(firstStart, 'real query projection captured')
{
  const template = structuredClone(firstStart!)
  // A contains clause guarantees a pending lexical request and retained state.
  template.filter = bridge.projectFilter(failureFilter, { nodes: 0, chars: 0 })
  for (let handle = 20_000; handle < 20_032; handle++) eq(invokeRuntime({ ...template, op: 'spaces.query.start', handle })?.status, 'host', 'session cap allocation')
  eq(stats().sessions, 32, 'query sessions bounded independently of document history')
  eq(invokeRuntime({ ...template, op: 'spaces.query.start', handle: 20_032 }), null, '33rd query session refused')
  eq(invokeRuntime({ ...template, op: 'spaces.query.start', handle: 20_000 }), null, 'duplicate client handle refused')
  for (let handle = 20_000; handle < 20_032; handle++) invokeRuntime({ op: 'spaces.query.dispose', handle })
  clean()
  const t = template as any
  t.rows[0].values = [['text', { k: 's', s: 'x'.repeat(150_000), n: null }]]
  let accepted = 0
  for (let handle = 30_000; handle < 30_032; handle++) { if (!invokeRuntime({ ...t, op: 'spaces.query.start', handle })) break; accepted++ }
  ok(accepted > 1 && accepted < 32, 'retained byte cap reached before session count')
  ok((stats().bytes as number) <= 32 * 1024 * 1024, 'retained query budget bounded')
  for (let handle = 30_000; handle < 30_000 + accepted; handle++) invokeRuntime({ op: 'spaces.query.dispose', handle })
  clean()
}
eq(doc.docId, 'preserved-doc', 'queries never replace document identity')
console.log(`spaces Rust query: ${checks}/${checks} checks passed; ${requests} actual WASM starts, 5 timezones`)
