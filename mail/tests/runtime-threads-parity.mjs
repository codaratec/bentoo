// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Reference grouping from the original TypeScript algorithm vs actual mail WASM
// and the production buildThreads entry point. Never passes raw mail to Rust.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { embeddedRuntime } from '../../scripts/lib/runtime-artifacts.mjs'

const binary = process.env.BENTOO_MAIL_WASM ? readFileSync(process.env.BENTOO_MAIL_WASM) : embeddedRuntime(readFileSync(new URL('../src/runtime-bytes.generated.ts', import.meta.url), 'utf8')).binary
const wasm = new WebAssembly.Instance(new WebAssembly.Module(binary), {}).exports
const encoder = new TextEncoder(), decoder = new TextDecoder()
let calls = 0
function send(request) {
  const bytes = encoder.encode(JSON.stringify(request)), pointer = wasm.bentoo_alloc(bytes.length)
  let result = 0, len = 0
  try {
    new Uint8Array(wasm.memory.buffer, pointer, bytes.length).set(bytes)
    result = wasm.bentoo_dispatch(pointer, bytes.length); len = wasm.bentoo_result_len()
    assert(result && len)
    const reply = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, result, len)))
    assert.equal(reply.ok, true, JSON.stringify(reply)); calls++
    return reply
  } finally {
    wasm.bentoo_free(pointer, bytes.length)
    if (len) wasm.bentoo_free(result, len)
  }
}
assert.equal(send({ op: 'capabilities' }).app, 'mail')
const { buildThreads, when } = await import('../src/thread.ts')
const { runtimeInfo } = await import('../src/runtime.ts')
if (process.argv.includes('--fallback')) globalThis.WebAssembly = undefined
assert.equal(runtimeInfo().backend, process.argv.includes('--fallback') ? 'javascript' : 'rust-wasm')

function original(folders) {
  const index = new Map(), parent = []
  const node = (key) => {
    let i = index.get(key)
    if (i === undefined) { i = parent.length; parent.push(i); index.set(key, i) }
    return i
  }
  const find = (i) => { while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i] } return i }
  const union = (a, b) => { a = find(a); b = find(b); if (a !== b) parent[b] = a }
  const all = []
  for (const folder of folders) {
    const space = folder.role === 'trash' || folder.role === 'spam' ? `${folder.id}\0` : ''
    for (const msg of folder.messages) {
      const n = node(msg.sum.msgid ? `${space}i:${msg.sum.msgid}` : `${space}s:${msg.id}`)
      for (const ref of msg.sum.refs) if (ref) union(n, node(`${space}i:${ref}`))
      all.push({ item: { msg, folder }, n })
    }
  }
  const byRoot = new Map()
  for (const { item, n } of all) {
    const root = find(n), list = byRoot.get(root)
    if (list) list.push(item); else byRoot.set(root, [item])
  }
  const threads = [], of = new Map(), groups = []
  for (const items of byRoot.values()) {
    if (items.length > 1) items.sort((a, b) => when(a.msg) - when(b.msg))
    const thread = { id: items[0].msg.id, items, latest: when(items.at(-1).msg) }
    groups.push(items.map((item) => all.findIndex((entry) => entry.item === item)))
    threads.push(thread)
    for (const item of items) of.set(item.msg.id, thread)
  }
  const order = threads.map((_, index) => index).sort((a, b) => threads[b].latest - threads[a].latest)
  return { index: { threads: order.map((i) => threads[i]), of }, groups, order }
}
const projection = (folders) => folders.map((folder) => ({ id: folder.id, role: folder.role,
  messages: folder.messages.map((msg) => ({ id: msg.id, msgid: msg.sum.msgid, refs: msg.sum.refs, when: when(msg) })) }))

function verify(folders) {
  const expected = original(folders)
  const actual = send({ op: 'mail.threads', folders: projection(folders) })
  assert.deepEqual(actual.groups, expected.groups)
  assert.deepEqual(actual.order, expected.order)
  const integrated = buildThreads(folders)
  assert.deepEqual(integrated, expected.index)
  for (let t = 0; t < integrated.threads.length; t++) {
    const thread = integrated.threads[t], old = expected.index.threads[t]
    thread.items.forEach((item, index) => {
      assert.equal(item.msg, old.items[index].msg, 'same original StoredMessage')
      assert.equal(item.folder, old.items[index].folder, 'same original Folder')
    })
  }
  for (const [id, thread] of integrated.of) {
    assert.equal(integrated.threads.indexOf(thread), expected.index.threads.indexOf(expected.index.of.get(id)), 'duplicate stored id map target')
  }
}

let seed = 517
const random = (n) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % n }
const ids = ['a', 'b', 'same', '中文', '😀', 'missing', '__proto__', 'constructor', 'i:prefixed', '']
for (let fixture = 0; fixture < 500; fixture++) {
  const folders = Array.from({ length: random(7) }, (_, f) => ({ id: `folder${f}`, role: [undefined, 'inbox', 'sent', 'archive', 'trash', 'spam'][random(6)],
    messages: Array.from({ length: random(22) }, (_, m) => ({
      id: ids[random(ids.length)], raw: 'MIME bytes must remain in the browser',
      sum: { msgid: ids[random(ids.length)], refs: Array.from({ length: random(5) }, () => ids[random(ids.length)]), date: random(3) ? random(5) : -1, subject: `same subject ${m}` },
      added: random(4), flags: {}, labels: [],
    })),
  }))
  verify(folders)
}
// A source/attachment is not merely omitted from a fixture: accessing `raw`
// throws, proving the integrated projection and grouping never inspect it.
const hidden = { id: 'hidden', sum: { msgid: 'h', refs: [], date: 1 }, added: 0, flags: {}, labels: [] }
Object.defineProperty(hidden, 'raw', { enumerable: true, get() { throw new Error('raw mail crossed the thread boundary') } })
const guarded = [{ id: 'in', messages: [hidden] }]
assert.equal(buildThreads(guarded).threads[0].items[0].msg, hidden)
// Unsafe Unicode stays byte-for-byte on the original implementation.
const unsafe = [{ id: '\ud800', role: 'trash', messages: [{ raw: '', id: '\ud800', sum: { msgid: '\ud800', refs: [], date: 0 }, added: -0, flags: {}, labels: [] }] }]
assert.equal(buildThreads(unsafe).threads[0].id, '\ud800')
assert.equal(buildThreads(unsafe).threads[0].items[0].msg, unsafe[0].messages[0])
console.log(`bentoo/mail: ${calls} actual-WASM reference-grouping parity calls; ${runtimeInfo().backend} preserves original objects, isolation and stable ties`)
if (!process.argv.includes('--fallback')) {
  const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--fallback'], { encoding: 'utf8' })
  assert.equal(child.status, 0, child.stderr + child.stdout)
  process.stdout.write(child.stdout)
}
