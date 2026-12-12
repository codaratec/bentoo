#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Run the actual embedded Rust module, and replay the same observable history
// through the compatibility host. No mocked wasm/provider and no network.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { DocumentRuntime, runtimeInfo, navigateRuntime, reconcileRuntimeView } from '../slides/src/runtime.ts'
import { FROM_LIVE } from '../kernel/src/docfields.ts'

assert.equal(runtimeInfo().backend, 'rust-wasm', 'the normal editor path actually instantiates Rust')
assert.equal(runtimeInfo().protocol, 1)
assert(Object.isFrozen(runtimeInfo()))
const rustSource = readFileSync(new URL('../runtime/core/src/lib.rs', import.meta.url), 'utf8')
const rustIdentity = /pub const IDENTITY_FIELDS[^=]*=\s*\[([^\]]+)\]/.exec(rustSource)?.[1].match(/"[^"]+"/g)?.map((field) => JSON.parse(field))
assert.deepEqual(rustIdentity, [...FROM_LIVE], 'Rust and the frozen host identity rules stay identical')

type TestDoc = { docId: string; title: string; collab?: unknown; readonly?: boolean; template?: boolean; future: unknown }
const initial = (): TestDoc => ({ docId: 'original', title: '中文 / 😀', collab: { key: 'test-only' }, future: { nested: [false, null, '𝄞'] } })

function story(Runtime: typeof DocumentRuntime): unknown[] {
  const source = initial()
  const runtime = new Runtime(source)
  const observed: unknown[] = [runtime.read()]
  source.title = 'not committed'
  assert.equal(runtime.read().title, '中文 / 😀', 'Rust owns a detached snapshot')
  runtime.checkpoint(source)
  source.title = 'edited'
  runtime.commit(source)
  const live = { ...source, docId: 'duplicated', readonly: true, template: true }
  delete live.collab
  const undo = runtime.undo(live)!
  assert.equal(undo.title, 'not committed')
  assert.equal(undo.docId, 'duplicated')
  assert.equal(undo.readonly, true)
  assert.equal(undo.template, true)
  assert(!Object.hasOwn(undo, 'collab'), 'undo cannot resurrect sharing credentials')
  observed.push(undo)
  observed.push(runtime.redo(undo))
  const replaced = runtime.replace({ ...initial(), docId: 'foreign', title: 'replacement' })
  assert.equal(replaced.docId, 'duplicated')
  assert.equal(replaced.template, true)
  assert(!Object.hasOwn(replaced, 'collab'))
  observed.push(replaced)
  observed.push(runtime.undo(replaced))
  runtime.checkpoint(runtime.read())
  runtime.commit({ ...runtime.read(), title: 'a new branch' })
  assert.equal(runtime.redo(runtime.read()), null, 'a new edit invalidates redo')
  const other = new Runtime(initial())
  assert.equal(other.read().docId, 'original', 'documents have isolated handles')
  other.dispose()
  assert.throws(() => other.read(), /disposed/)
  const order = new Runtime({ a: 1, b: 2 })
  order.checkpoint({ a: 1, b: 2 })
  order.commit({ a: 1, b: 3 })
  order.undo({ a: 1, b: 3 })
  order.commit({ b: 2, a: 1 })
  assert.deepEqual(order.redo({ a: 1, b: 2 }), { a: 1, b: 3 }, 'key order alone does not invalidate redo')
  order.dispose()
  runtime.dispose()
  return observed
}

const rust = story(DocumentRuntime)
// Exact numbers matter for chart data and geometry. serde_json's fast parser
// without float_roundtrip changed hundreds of these values by one ULP.
let seed = 17
const values = Array.from({ length: 2000 }, () => {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
  return (seed / 0x100000000 - 0.5) * 2_000_000
})
values.push(112461.66913770139, 965809.3675971031, Number.MIN_VALUE, Number.MAX_VALUE)
const numbers = new DocumentRuntime({ values })
assert.deepEqual(numbers.read().values, values, 'Rust JSON preserves every floating-point value exactly')
numbers.dispose()

const oversized = new DocumentRuntime({ docId: 'large', title: 'A', asset: 'x'.repeat(17 * 1024 * 1024) })
assert.equal(oversized.profile.fallback, 'document-size')
assert.equal(oversized.read().asset.length, 17 * 1024 * 1024)
oversized.dispose()
let nested: unknown = 'leaf'
for (let n = 0; n < 140; n++) nested = { future: nested }
const deep = new DocumentRuntime({ nested })
assert.equal(deep.profile.fallback, 'document-depth')
assert.deepEqual(deep.read().nested, nested)
deep.dispose()
const surrogate = new DocumentRuntime({ title: String.fromCharCode(0xd800) })
assert.equal(surrogate.profile.fallback, 'document-unicode')
assert.equal(surrogate.read().title.charCodeAt(0), 0xd800)
surrogate.dispose()
const oddId = String.fromCharCode(0xd800)
const oddView = { slides: [{ id: oddId, elements: [{ id: 'a' }] }] }
assert.equal(navigateRuntime(oddView, 0), 0, 'compatibility also covers view projection ids')
assert.deepEqual(reconcileRuntimeView(oddView, { slideIds: [oddId], currentId: oddId, currentIndex: 0 }, { slideIds: [oddId], currentId: oddId, currentIndex: 0 }, ['a']).selection, ['a'])

const migrating = new DocumentRuntime<{ title: string; nested?: unknown }>({ title: 'before' })
migrating.checkpoint({ title: 'before' })
migrating.commit({ title: 'after' })
assert.equal(migrating.undo({ title: 'after' })!.title, 'before')
migrating.reconcile({ title: 'before', nested })
assert.equal(migrating.profile.fallback, 'document-depth')
assert.equal(migrating.redo({ title: 'before', nested })!.title, 'after', 'backend migration keeps redo')
assert.equal(migrating.undo({ title: 'after' })!.title, 'before', 'backend migration keeps undo')
migrating.dispose()

const budget = new DocumentRuntime({ title: '0', asset: 'x'.repeat(1024 * 1024) })
let budgetDoc = budget.read()
for (let n = 0; n < 34; n++) {
  budget.checkpoint(budgetDoc)
  budgetDoc = { ...budgetDoc, title: String(n + 1) }
}
assert.equal(budget.profile.fallback, 'history-budget', 'migrate before cumulative Rust history exhausts memory')
assert.equal(budget.undo(budgetDoc)!.title, '33', 'budget migration retains history order')
budget.dispose()

const history = new DocumentRuntime(initial())
let live = initial()
for (let n = 0; n < 110; n++) {
  history.checkpoint(live)
  live = { ...live, title: String(n) }
}
let depth = 0
for (;;) {
  const previous = history.undo(live)
  if (!previous) break
  depth++
  live = previous
}
assert.equal(depth, 100, 'history remains bounded')
history.dispose()

// Force a genuinely unavailable engine, in a separate module instance; no
// application preference can switch a running document's backend mid-history.
const originalWasm = globalThis.WebAssembly
try {
  Object.defineProperty(globalThis, 'WebAssembly', { value: undefined, configurable: true, writable: true })
  const { createRuntime } = await import('../kernel/src/runtime.ts')
  const payload = await import('../slides/src/runtime-bytes.generated.ts')
  const fallback = createRuntime(payload)
  assert.equal(fallback.runtimeInfo().backend, 'javascript')
  assert.equal(fallback.runtimeInfo().fallback, 'unavailable')
  assert.deepEqual(story(fallback.DocumentRuntime), rust, 'fallback preserves Rust document/history semantics')
} finally {
  Object.defineProperty(globalThis, 'WebAssembly', { value: originalWasm, configurable: true, writable: true })
}
console.log('bentoo/runtime: embedded Rust, UTF-8, identity, independent documents, bounded history and fallback parity passed')
