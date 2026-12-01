#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Host isolation and real WASM differential fixtures. Retaining a TS fallback
// must never let a missing app command make a migration test pass unnoticed.
import assert from 'node:assert/strict'
import { register } from 'node:module'
import { createRuntime } from '../kernel/src/runtime.ts'
import { RUNTIME_APPS } from './lib/runtime-artifacts.mjs'
register('./lib/ts-resolve-hooks.mjs', import.meta.url)

const hosts = await Promise.all(RUNTIME_APPS.map(async (app: string) => createRuntime(await import(`../${app}/src/runtime-bytes.generated.ts`))))
const documents = hosts.map((host, i) => new host.DocumentRuntime({ app: RUNTIME_APPS[i], value: i }))
for (let i = 0; i < hosts.length; i++) {
  const info = hosts[i].runtimeInfo()
  assert.equal(info.app, RUNTIME_APPS[i])
  assert.equal(info.name, `bentoo/${RUNTIME_APPS[i]}/runtime`)
  assert.equal(info.backend, 'rust-wasm')
  assert(Object.isFrozen(info.features))
  assert.equal(hosts[i].invokeRuntime({ op: `${RUNTIME_APPS[(i + 1) % hosts.length]}.unsupported` }), null, 'the host refuses other app commands')
  assert.deepEqual(documents[i].read(), { app: RUNTIME_APPS[i], value: i }, 'handles belong to independent instances')
}
documents.forEach(doc => doc.dispose())
const slidesPayload = await import('../slides/src/runtime-bytes.generated.ts')
const wrongApp = createRuntime({ ...slidesPayload, APP_ID: 'form' })
assert.equal(wrongApp.runtimeInfo().backend, 'javascript', 'a renamed suite payload cannot impersonate a separate app')
assert.equal(wrongApp.runtimeInfo().fallback, 'policy-or-engine')

const legacy = await import('../type/src/move-fallback.ts')
const moved = await import('../type/src/move.ts')
const type = hosts[RUNTIME_APPS.indexOf('type')]
assert(type.runtimeInfo().features.includes('block-movement'))
let seed = 0x19c0de
function random(n: number) { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % n }
const ids = ['a', 'b', 'c', 'f', '图😀', '__proto__']
let checks = 0
for (let run = 0; run < 300; run++) {
  const count = random(20)
  const body = Array.from({ length: count }, (_, i) => {
    const kind = ['para', 'ul', 'ol', 'cell', 'caption', 'image'][random(6)]
    return { id: `${ids[random(ids.length)]}${i}`, kind, text: 'future', future: { keep: i },
      ...(kind === 'cell' ? { cell: { table: `t${random(3)}` } } : {}),
      ...(kind === 'caption' ? { caption: { of: `${ids[random(ids.length)]}${random(count)}` } } : {}),
    }
  })
  // Include orphan and backwards caption chains, which old files can contain.
  if (run % 3 === 0 && body.length > 3) {
    body[2] = { ...body[2], kind: 'caption', caption: { of: body[0].id } }
    body[3] = { ...body[3], kind: 'caption', caption: { of: body[2].id } }
  }
  for (const index of [-1, 0, count - 1, count, 2 ** 32, Number.MAX_SAFE_INTEGER]) {
    const reply = type.invokeRuntime({ op: 'type.unitAt', body, index })
    assert(reply, 'the real Rust command succeeds, not the compatibility wrapper')
    assert.deepEqual(reply.unit, legacy.unitAt(body as never, index))
    assert.deepEqual(moved.unitAt(body as never, index), reply.unit)
    checks++
  }
  for (const op of ['units', 'boundaries'] as const) {
    const reply = type.invokeRuntime({ op: `type.${op}`, body })
    assert(reply)
    assert.deepEqual(reply[op], legacy[op](body as never))
    checks++
  }
  for (const id of [body[0]?.id ?? '', body.at(-1)?.id ?? '', 'missing']) {
    for (const dir of [-1, 1] as const) {
      const expected = legacy.moveUnit(body as never, id, dir)
      const reply = type.invokeRuntime({ op: 'type.moveUnit', body, id, dir })
      assert(reply)
      const actual = reply.order === null ? null : (reply.order as number[]).map(i => body[i])
      assert.deepEqual(actual, expected)
      const result = moved.moveUnit(body as never, id, dir)
      assert.deepEqual(result, expected)
      if (result) for (const block of result) assert(body.includes(block as never), 'the host keeps original block references')
      checks++
    }
    for (const target of [-2, 0.5, count / 2, count + 1]) {
      const reply = type.invokeRuntime({ op: 'type.moveUnitTo', body, id, target })
      assert(reply)
      const actual = reply.order === null ? null : (reply.order as number[]).map(i => body[i])
      assert.deepEqual(actual, legacy.moveUnitTo(body as never, id, target))
      checks++
    }
  }
}
const odd = [{ id: String.fromCharCode(0xd800), kind: 'para', text: '' }]
assert.equal(type.invokeRuntime({ op: 'type.units', body: odd }), null)
assert.deepEqual(moved.units(odd as never), legacy.units(odd as never), 'legacy Unicode stays editable through compatibility')

const { summarize, summarizeFallback } = await import('../dash/src/filter.ts')
const dash = hosts[RUNTIME_APPS.indexOf('dash')]
assert(dash.runtimeInfo().features.includes('visible-cell-summary'))
const examples: unknown[] = [null, undefined, '', ' \u00a0', false, true, 0, -0, 9, '10.0', '1,000.25', '.2', '-0', '50%', '2026-01-15', {}, [], NaN, Infinity, -Infinity, Number.MAX_VALUE, -Number.MAX_VALUE, Number.MIN_VALUE]
let summaryChecks = 0
for (let run = 0; run < 500; run++) {
  const values = Array.from({ length: random(150) }, () => examples[random(examples.length)])
  const order = Array.from({ length: values.length }, (_, i) => i)
  const get = (_col: string, row: number) => values[row]
  assert.deepEqual(summarize(get, 'value', order), summarizeFallback(get, 'value', order), 'visible statistics preserve exact accumulation, signed zero and IEEE overflow')
  summaryChecks++
}
assert(dash.invokeRuntime({ op: 'dash.summarize', cells: [[true, null], [false, 10]] }))
let calls = 0
assert.deepEqual(summarize(() => { calls++; return 1 }, 'x', [0, 0, 1]), { count: 3, numeric: 3, blanks: 0, sum: 3, avg: 1, min: 1, max: 1 })
assert.equal(calls, 3, 'a row accessor is read once for each selected row')
const longOrder = Array.from({ length: 20_001 }, (_, i) => i)
assert.equal(summarize((_c, row) => row, 'x', longOrder).count, longOrder.length, 'large selections retain the streaming path')
console.log(`bentoo app hosts: eight isolated instances, wrong-app refusal and ${checks} real Rust structural move comparisons passed`)
console.log(`bentoo/dash: ${summaryChecks} numeric/text/blank/overflow visible summary comparisons passed`)
