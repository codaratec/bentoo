// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Verify all independently compiled app modules, including their operation boundary.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { RUNTIME_APPS, embeddedRuntime } from '../../scripts/lib/runtime-artifacts.mjs'

const apps = RUNTIME_APPS
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
const fingerprints = new Set()
const modules = []

for (const app of apps) {
  const { binary: bytes } = embeddedRuntime(await readFile(new URL(`../../${app}/src/runtime-bytes.generated.ts`, import.meta.url), 'utf8'))
  const module = await WebAssembly.compile(bytes)
  assert.deepEqual(WebAssembly.Module.imports(module), [], `${app} has no runtime imports`)
  const { exports: wasm } = await WebAssembly.instantiate(module, {})
  for (const name of ['memory', 'bentoo_alloc', 'bentoo_dispatch', 'bentoo_result_len', 'bentoo_free']) {
    assert.ok(wasm[name], `${app} exports ${name}`)
  }

  function send(request) {
    const input = encoder.encode(JSON.stringify(request))
    const pointer = wasm.bentoo_alloc(input.length)
    assert.notEqual(pointer, 0, `${app}: allocate input`)
    new Uint8Array(wasm.memory.buffer, pointer, input.length).set(input)
    const resultPointer = wasm.bentoo_dispatch(pointer, input.length)
    assert.notEqual(resultPointer, 0, `${app}: allocate reply`)
    const length = wasm.bentoo_result_len()
    const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, resultPointer, length)))
    wasm.bentoo_free(pointer, input.length)
    wasm.bentoo_free(resultPointer, length)
    return result
  }

  const capabilities = send({ op: 'capabilities' })
  assert.equal(capabilities.app, app)
  assert.equal(capabilities.name, `bentoo/${app}/runtime`)
  assert.equal(capabilities.protocol, 1)
  assert.ok(capabilities.features.includes('document-state'))
  assert.ok(capabilities.features.includes('history'))
  const engines = [
    { owner: 'dash', features: ['formula-engine'], request: { op: 'dash.formula.functions' } },
    { owner: 'dash', features: ['filter-engine'], request: { op: 'dash.filter.scalar', kind: 'blank', a: null } },
    { owner: 'dash', features: ['pivot-engine'], request: { op: 'dash.pivot.default', n: 0, columns: [], id: 'source' } },
    { owner: 'spaces', features: ['spaces-query', 'spaces-filter'], request: { op: 'spaces.query.meta', filter: {} } },
    { owner: 'spaces', features: ['notes-calculator'], request: { op: 'spaces.calc', mode: 'evaluate', source: '2+2' } },
    { owner: 'mail', features: ['mail-search'], request: { op: 'mail.search.parse', source: 'from:ana', host: [] } },
    { owner: 'mail', features: ['mime-engine'], request: { op: 'mail.mime.decodeWords', text: 'ASCII' } },
    { owner: 'talk', features: ['message-text', 'message-mentions', 'message-search'], request: { op: 'talk.text.safeHref', source: 'https://example.test' } },
    { owner: 'type', features: ['page-geometry', 'paragraph-layout', 'pagination', 'footnote-pagination'], request: { op: 'type.paginate.stats' } },
    { owner: 'type', features: ['math-parser', 'math-layout'], request: { op: 'type.math.num', value: 2 } },
    { owner: 'draw', features: ['connector-routing-1', 'connector-routing-2'], request: { op: 'draw.routing.distance', flat: [{ x: 0, y: 0 }, { x: 1, y: 1 }], point: { x: 0, y: 0 } } },
  ]
  for (const engine of engines) {
    for (const feature of engine.features) assert.equal(capabilities.features.includes(feature), app === engine.owner, `${app}: ${feature} stays in its own application`)
    const result = send(engine.request)
    if (app === engine.owner) assert.equal(result.ok, true, `${app}: migrated engine is actually callable`)
    else assert.equal(result.error.code, 'unknown_op', `${app}: refuses the ${engine.owner} engine`)
  }
  const request = { doc: { slides: [{ id: 'a', elements: [] }] }, before: { slideIds: ['a'], currentIndex: 0, currentId: 'a' }, selection: [], index: 0 }
  for (const op of ['view', 'navigate']) {
    const response = send({ ...request, op })
    if (app === 'slides') assert.equal(response.ok, true, `${app}: ${op}`)
    else assert.equal(response.error.code, 'unknown_op', `${app} rejects ${op}`)
  }
  if (app !== 'slides') {
    assert.equal(capabilities.features.includes('slide-view'), false)
    assert.equal(capabilities.features.includes('slide-navigation'), false)
    // These live error strings prove that the slides validator is linked into
    // slides, and absent from every other artifact, even in a workspace build.
    for (const marker of ['doc.slides must be an array', 'slideIds and selection must be string arrays']) {
      assert.equal(bytes.includes(Buffer.from(marker)), false, `${app} does not link the slides module`)
    }
  } else {
    assert.ok(bytes.includes(Buffer.from('doc.slides must be an array')))
  }

  const original = { docId: `${app}-identity`, title: `${app} 中文 🦀`, unknown: [null, 112461.66913770139] }
  if (app !== 'draw') {
    assert.equal(send({ op: 'draw.grid.create' }).error.code, 'unknown_op', `${app} rejects draw resources`)
    assert.equal(bytes.includes(Buffer.from('spatial index does not exist')), false, `${app} does not link the draw grid`)
  }
  const handle = send({ op: 'create', doc: original }).handle
  assert.equal(handle, 1, `${app} starts its independent handle space`)
  const replaced = send({ op: 'replace', handle, doc: { ...original, docId: 'foreign', title: 'changed' } })
  assert.equal(replaced.doc.docId, original.docId)
  assert.deepEqual(send({ op: 'undo', handle }).doc, original)
  assert.equal(send({ op: 'redo', handle }).doc.title, 'changed')
  modules.push({ app, send, handle })
  fingerprints.add(createHash('sha256').update(bytes).digest('hex'))
  console.log(`${app}: ${bytes.length} bytes; independent ABI, capabilities, history and operation guard passed`)
}

assert.equal(fingerprints.size, apps.length, 'eight different modules, not one renamed payload')
// Keep every instance alive and interleave requests, catching shared handles/state.
for (const { app, send, handle } of modules) {
  assert.equal(send({ op: 'get', handle }).doc.docId, `${app}-identity`)
  send({ op: 'dispose', handle })
  assert.equal(send({ op: 'get', handle }).error.code, 'unknown_handle')
}
console.log('All eight independently built app runtimes passed.')
