// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Exercise the built module, not a JavaScript simulation of its protocol.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { embeddedRuntime } from '../../scripts/lib/runtime-artifacts.mjs'

const binary = process.argv[2] ? await readFile(process.argv[2]) : embeddedRuntime(await readFile(new URL('../../slides/src/runtime-bytes.generated.ts', import.meta.url), 'utf8')).binary
const { instance } = await WebAssembly.instantiate(binary, {})
const wasm = instance.exports
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
for (const name of ['memory', 'bentoo_alloc', 'bentoo_dispatch', 'bentoo_result_len', 'bentoo_free']) {
  assert.ok(wasm[name], `export ${name}`)
}

function reply(pointer) {
  assert.notEqual(pointer, 0, 'allocated reply')
  const len = wasm.bentoo_result_len()
  // Dispatch can grow memory: always take a fresh view after calling it.
  const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, pointer, len)))
  wasm.bentoo_free(pointer, len)
  return result
}

function bytes(input) {
  const pointer = wasm.bentoo_alloc(input.length)
  assert.notEqual(pointer, 0)
  new Uint8Array(wasm.memory.buffer, pointer, input.length).set(input)
  const result = reply(wasm.bentoo_dispatch(pointer, input.length))
  // Dispatch did not consume the input allocation.
  assert.deepEqual(new Uint8Array(wasm.memory.buffer, pointer, input.length), input)
  wasm.bentoo_free(pointer, input.length)
  return result
}

const send = (request) => bytes(encoder.encode(JSON.stringify(request)))
assert.equal(send({ op: 'capabilities' }).name, 'bentoo/slides/runtime')
const original = { docId: 'live', title: '中文 🦀👩‍💻', future: [null, { arbitrary: '保留' }] }
const created = send({ op: 'create', doc: original })
assert.equal(created.ok, true)
assert.deepEqual(created.doc, original)
const handle = created.handle
send({ op: 'checkpoint', handle })
send({ op: 'commit', handle, doc: { ...original, title: '修改' } })
assert.deepEqual(send({ op: 'undo', handle }).doc, original)
assert.equal(send({ op: 'redo', handle }).doc.title, '修改')
assert.equal(bytes(Uint8Array.of(0xff)).error.code, 'invalid_json')
assert.equal(send({ op: 'replace', handle, doc: null }).ok, false)
assert.equal(send({ op: 'get', handle }).doc.title, '修改')
assert.equal(reply(wasm.bentoo_dispatch(0, 8)).error.code, 'invalid_buffer')
const data = encoder.encode('{"op":"capabilities"}')
const ptr = wasm.bentoo_alloc(data.length)
new Uint8Array(wasm.memory.buffer, ptr, data.length).set(data)
assert.equal(reply(wasm.bentoo_dispatch(ptr, data.length - 1)).error.code, 'invalid_buffer')
wasm.bentoo_free(ptr, data.length - 1) // A mismatched free must not release it.
assert.equal(reply(wasm.bentoo_dispatch(ptr, data.length)).protocol, 1)
wasm.bentoo_free(ptr, data.length)
wasm.bentoo_free(ptr, data.length) // Repeated frees must not trap.
assert.equal(wasm.bentoo_alloc(0), 0)
assert.equal(wasm.bentoo_alloc(64 * 1024 * 1024 + 1), 0)
send({ op: 'dispose', handle })
assert.equal(send({ op: 'get', handle }).error.code, 'unknown_handle')

// Export each history snapshot without moving the undo/redo cursor, so a host
// can switch a growing document to its compatibility backend without data loss.
const exported = send({ op: 'create', doc: { docId: '历史', n: 0, unknown: null } }).handle
for (let n = 1; n <= 3; n++) send({ op: 'replace', handle: exported, doc: { n } })
send({ op: 'undo', handle: exported })
const beforeExport = send({ op: 'get', handle: exported })
assert.deepEqual([0, 1].map((index) => send({ op: 'history', handle: exported, stack: 'undo', index }).doc.n), [0, 1])
assert.equal(send({ op: 'history', handle: exported, stack: 'redo', index: 0 }).doc.n, 3)
assert.deepEqual(send({ op: 'history', handle: exported, stack: 'undo', index: 0 }).doc, { docId: '历史', n: 0, unknown: null })
for (const [stack, index] of [['bad', 0], ['undo', -1], ['undo', 0.5], ['undo', 2], ['redo', 1], ['redo', null]]) {
  assert.equal(send({ op: 'history', handle: exported, stack, index }).ok, false)
}
assert.deepEqual(send({ op: 'get', handle: exported }), beforeExport)
assert.equal(send({ op: 'redo', handle: exported }).doc.n, 3)
send({ op: 'dispose', handle: exported })

// Compare IEEE-754 bits across both incoming JSON and string-backed snapshots.
// This includes the decimal that drifted with serde_json's default parser.
const numberView = new DataView(new ArrayBuffer(8))
const bitsOf = (value) => { numberView.setFloat64(0, value); return numberView.getBigUint64(0) }
const floats = [112461.66913770139]
let floatSeed = 0x9197139123814527n
while (floats.length < 2000) {
  floatSeed = BigInt.asUintN(64, floatSeed * 6364136223846793005n + 1442695040888963407n)
  numberView.setBigUint64(0, floatSeed)
  const value = numberView.getFloat64(0)
  if (Number.isFinite(value)) floats.push(value)
}
const assertFloatBits = (doc) => doc.values.forEach((value, index) => assert.equal(bitsOf(value), bitsOf(floats[index]), `f64 bits ${index}`))
const floatDoc = send({ op: 'create', doc: { values: floats } })
assertFloatBits(floatDoc.doc)
assert.equal(floatDoc.historyBytes, 0)
const floatCheckpoint = send({ op: 'checkpoint', handle: floatDoc.handle })
assert.ok(floatCheckpoint.historyBytes > 0)
send({ op: 'commit', handle: floatDoc.handle, doc: { values: [] } })
const floatHistory = send({ op: 'history', handle: floatDoc.handle, stack: 'undo', index: 0 })
assertFloatBits(floatHistory.doc)
assert.equal(floatHistory.historyBytes, floatCheckpoint.historyBytes)
assertFloatBits(send({ op: 'undo', handle: floatDoc.handle }).doc)
send({ op: 'redo', handle: floatDoc.handle })
assertFloatBits(send({ op: 'undo', handle: floatDoc.handle }).doc)
send({ op: 'dispose', handle: floatDoc.handle })

// The pre-migration Store algorithm is the differential oracle, exercised
// against the actual Rust wasm exports with duplicate ids and empty documents.
function referenceView(slides, before, preferred, selection) {
  const byId = new Map(slides.map((slide, index) => [slide.id, index]))
  let nextIndex = preferred.currentId == null ? undefined : byId.get(preferred.currentId)
  if (nextIndex == null) {
    const neighbourId = preferred.slideIds.slice(preferred.currentIndex + 1).find((id) => byId.has(id))
      ?? preferred.slideIds.slice(0, preferred.currentIndex).reverse().find((id) => byId.has(id))
    nextIndex = neighbourId == null
      ? Math.max(0, Math.min(preferred.currentIndex, slides.length - 1))
      : byId.get(neighbourId)
  }
  const currentChanged = slides[nextIndex]?.id !== before.currentId
  const nextSelection = currentChanged
    ? []
    : selection.filter((id) => slides[nextIndex]?.elements.some((element) => element.id === id))
  return {
    currentIndex: nextIndex,
    selection: nextSelection,
    currentChanged,
    selectionChanged: currentChanged || nextSelection.length !== selection.length
      || nextSelection.some((id, index) => id !== selection[index]),
    clearHover: currentChanged,
  }
}

let seed = 9197
const random = (max) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % max }
const slideIds = ['首页', 'second', '第三🦀', 'duplicate', 'tail']
const elementIds = ['标题', 'x', 'x', 'emoji👩‍💻', 'missing']
const snapshot = () => {
  const ids = Array.from({ length: random(7) }, () => slideIds[random(slideIds.length)])
  const index = random(Math.max(1, ids.length))
  return { slideIds: ids, currentIndex: index, ...(ids[index] === undefined ? {} : { currentId: ids[index] }) }
}
for (let fixture = 0; fixture < 250; fixture++) {
  const slides = Array.from({ length: random(8) }, () => ({
    id: slideIds[random(slideIds.length)],
    elements: Array.from({ length: random(5) }, () => ({ id: elementIds[random(elementIds.length)] })),
    ...(random(3) === 0 ? { stateOf: slideIds[random(slideIds.length)] } : {}),
    ...(random(3) === 0 ? { hidden: true } : {}),
    unnumbered: random(2) === 0,
  }))
  const before = snapshot()
  const preferred = fixture % 2 === 0 ? snapshot() : before
  const selection = Array.from({ length: random(7) }, () => elementIds[random(elementIds.length)])
  const actual = send({ op: 'view', doc: { slides }, before, ...(fixture % 2 === 0 ? { preferred } : {}), selection, hoverPreview: 'hover' })
  assert.equal(actual.ok, true)
  assert.deepEqual(actual.view, referenceView(slides, before, preferred, selection), `view fixture ${fixture}`)
  const index = random(Math.max(1, slides.length))
  for (const dir of [-1, 1]) {
    let expected = index
    for (let next = index + dir; next >= 0 && next < slides.length; next += dir) {
      if (!slides[next].stateOf && !slides[next].hidden) { expected = next; break }
    }
    assert.equal(send({ op: 'navigate', doc: { slides }, index, dir }).index, expected, `navigation fixture ${fixture}`)
  }
  assert.equal(send({ op: 'navigate', doc: { slides }, index: 200 }).index, Math.max(0, slides.length - 1))
}
assert.equal(send({ op: 'navigate', doc: { slides: [] }, index: null }).ok, false)
console.log('bentoo/slides/runtime wasm ABI: ownership, UTF-8, JSON history, 2000 f64 bit patterns and 250 differential view/navigation fixtures passed')
