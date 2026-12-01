// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Compare the actual app WASM and its actual TS wrapper to the original JS grid.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { stripTypeScriptTypes } from 'node:module'
import { embeddedRuntime } from '../../scripts/lib/runtime-artifacts.mjs'

const { binary } = embeddedRuntime(await readFile(new URL('../../draw/src/runtime-bytes.generated.ts', import.meta.url), 'utf8'))
const { instance } = await WebAssembly.instantiate(binary, {})
const wasm = instance.exports
const encoder = new TextEncoder(), decoder = new TextDecoder('utf-8', { fatal: true })
const counts = new Map()
let fail = null
function invokeRuntime(request) {
  counts.set(request.op, (counts.get(request.op) ?? 0) + 1)
  const input = encoder.encode(JSON.stringify(request))
  const pointer = wasm.bentoo_alloc(input.length)
  assert.notEqual(pointer, 0)
  new Uint8Array(wasm.memory.buffer, pointer, input.length).set(input)
  const resultPointer = wasm.bentoo_dispatch(pointer, input.length)
  assert.notEqual(resultPointer, 0)
  const length = wasm.bentoo_result_len()
  const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, resultPointer, length)))
  wasm.bentoo_free(pointer, input.length)
  wasm.bentoo_free(resultPointer, length)
  // Simulate losing a response AFTER Rust has applied a mutation. Recovery
  // must use the new JS projection, never an empty or one-command-old index.
  if (fail === request.op) { fail = null; return null }
  return result
}
const capabilities = invokeRuntime({ op: 'capabilities' })
assert.equal(capabilities.name, 'bentoo/draw/runtime')
assert.ok(capabilities.features.includes('spatial-grid'))
const source = (await readFile(new URL('../../draw/src/spatial.ts', import.meta.url), 'utf8'))
  .replace("import { invokeRuntime } from './runtime.ts'", '')
  .replace('export class Grid', 'class Grid')
// Only the facade is injected: both classes below are the real app source.
const { Grid, JsGrid } = new Function('invokeRuntime', stripTypeScriptTypes(source) + '\nreturn { Grid, JsGrid }')(invokeRuntime)
const point = { x: 0, y: 0, w: 0, h: 0 }
const area = { x: -1e6, y: -1e6, w: 2e6, h: 2e6 }

for (const operation of ['set', 'delete', 'clear', 'get', 'query']) {
  const grid = new Grid(10), original = new JsGrid(10)
  for (const id of ['a', 'b', '😀', '\ue000']) { grid.set(id, point); original.set(id, point) }
  fail = `draw.grid.${operation}`
  if (operation === 'set') { grid.set('a', { ...point, x: 100 }); original.set('a', { ...point, x: 100 }) }
  if (operation === 'delete') { grid.delete('a'); original.delete('a') }
  if (operation === 'clear') { grid.clear(); original.clear() }
  if (operation === 'get') assert.deepEqual(grid.get('a'), original.get('a'))
  if (operation === 'query') assert.deepEqual(grid.query(point), original.query(point))
  const afterRecovery = counts.get('draw.grid.query') ?? 0
  assert.deepEqual(grid.query(area), original.query(area), `${operation} failed: replay complete state`)
  assert.equal(grid.size, original.size)
  for (const id of ['a', 'b', '😀', '\ue000']) { assert.equal(grid.has(id), original.has(id)); assert.deepEqual(grid.get(id), original.get(id)) }
  grid.set('later', point); original.set('later', point)
  assert.deepEqual(grid.query(point), original.query(point))
  assert.equal(counts.get('draw.grid.query') ?? 0, afterRecovery, `${operation} failed: permanently switched to JS`)
}

// Invalid JSON coordinates and lone UTF-16 units must preserve existing boxes
// and switch atomically; the JS backend continues to support its full domain.
for (const [id, box] of [
  ['infinite', { x: 0, y: 0, w: Infinity, h: 1 }],
  ['nan', { x: NaN, y: 0, w: 1, h: 1 }],
  ['negative-zero', { x: -0, y: -0, w: 0, h: 0 }],
  ['\ud800', point],
]) {
  const grid = new Grid(), original = new JsGrid()
  grid.set('before', point); original.set('before', point)
  grid.set(id, box); original.set(id, box)
  assert.deepEqual(grid.query(point), original.query(point))
  assert.deepEqual(grid.get(id), original.get(id))
  assert.equal(grid.size, original.size)
}
const copied = new Grid(), box = { x: 4, y: 5, w: -2, h: -3 }
copied.set('a', box); box.x = 900
assert.deepEqual(copied.get('a'), { x: 2, y: 2, w: 2, h: 3 }, 'set copied coordinates, not a mutable box reference')
assert.equal(copied.get('missing'), undefined)
assert.deepEqual(copied.query({ x: Infinity, y: 0, w: 0, h: 0 }), [])
assert.deepEqual(copied.get('a'), { x: 2, y: 2, w: 2, h: 3 }, 'non-JSON query preserved prior entries')

let seed = 20261201
const random = () => { seed = (Math.imul(seed, 1664525) + 1013904223) | 0; return (seed >>> 0) / 4294967296 }
let queries = 0
for (const cell of [10, 256, 1000]) {
  const grid = new Grid(cell), original = new JsGrid(cell)
  for (let n = 0; n < 4000; n++) {
    const id = ['😀', '\ue000', `s${Math.floor(random() * 300)}`][Math.floor(random() * 3)]
    const makeBox = () => {
      const scale = random() < 0.1 ? 60000 : 300
      return { x: Math.round((random() - 0.5) * 10000), y: Math.round((random() - 0.5) * 10000), w: (random() - 0.5) * scale, h: (random() - 0.5) * scale }
    }
    if (random() < 0.7) { const b = makeBox(); grid.set(id, b); original.set(id, b) }
    else { grid.delete(id); original.delete(id) }
    const query = random() < 0.05 ? area : makeBox()
    assert.deepEqual(grid.query(query), original.query(query), `cell ${cell}, operation ${n}`)
    assert.deepEqual(grid.get(id), original.get(id))
    assert.equal(grid.has(id), original.has(id))
    assert.equal(grid.size, original.size)
    queries++
  }
}
assert.ok(counts.get('draw.grid.query') > 10000, 'differential checks executed Rust, not only fallback')

// The cumulative index budget includes cell memberships and copied id bytes.
// Rust rejects this command before insertion and JS keeps the complete model.
const budget = new Grid(10), originalBudget = new JsGrid(10)
budget.set('before', point); originalBudget.set('before', point)
const longId = 'x'.repeat(8192), wide = { x: 0, y: 0, w: 639, h: 639 }
budget.set(longId, wide); originalBudget.set(longId, wide)
const afterBudget = counts.get('draw.grid.query')
assert.deepEqual(budget.query(point), originalBudget.query(point))
assert.equal(budget.size, 2)
assert.equal(counts.get('draw.grid.query'), afterBudget, 'budget failure permanently rebuilt JS grid')
console.log(`draw WASM spatial: ${queries} differential queries, UTF-16 order, mutable boxes, non-JSON values, five response-loss recoveries and cumulative budget recovery passed`)
