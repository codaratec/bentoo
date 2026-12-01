#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Run the actual embedded Rust module, and replay the same observable history
// through the compatibility host. No mocked wasm/provider and no network.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { DocumentRuntime, runtimeInfo } from '../kernel/src/runtime.ts'
import { FROM_LIVE } from '../kernel/src/docfields.ts'

assert.equal(runtimeInfo().backend, 'rust-wasm', 'the normal editor path actually instantiates Rust')
assert.equal(runtimeInfo().protocol, 1)
assert(Object.isFrozen(runtimeInfo()))
const rustSource = readFileSync(new URL('../runtime/src/lib.rs', import.meta.url), 'utf8')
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
  runtime.dispose()
  return observed
}

const rust = story(DocumentRuntime)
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
  const fallback = await import('../kernel/src/runtime.ts?compatibility')
  assert.equal(fallback.runtimeInfo().backend, 'javascript')
  assert.equal(fallback.runtimeInfo().fallback, 'unavailable')
  assert.deepEqual(story(fallback.DocumentRuntime), rust, 'fallback preserves Rust document/history semantics')
} finally {
  Object.defineProperty(globalThis, 'WebAssembly', { value: originalWasm, configurable: true, writable: true })
}
console.log('bentoo/runtime: embedded Rust, UTF-8, identity, independent documents, bounded history and fallback parity passed')
