// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Actual independent WASM vs the original TypeScript algorithms, then the
// integrated model/viewer wrappers in both Rust and unavailable-engine modes.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { embeddedRuntime } from '../../scripts/lib/runtime-artifacts.mjs'

const binary = process.env.BENTOO_TALK_WASM ? readFileSync(process.env.BENTOO_TALK_WASM) : embeddedRuntime(readFileSync(new URL('../src/runtime-bytes.generated.ts', import.meta.url), 'utf8')).binary
const wasm = new WebAssembly.Instance(new WebAssembly.Module(binary), {}).exports
const encoder = new TextEncoder(), decoder = new TextDecoder()
let calls = 0
function send(request) {
  const data = encoder.encode(JSON.stringify(request)), pointer = wasm.bentoo_alloc(data.length)
  let output = 0, length = 0
  try {
    new Uint8Array(wasm.memory.buffer, pointer, data.length).set(data)
    output = wasm.bentoo_dispatch(pointer, data.length)
    length = wasm.bentoo_result_len()
    assert(output && length)
    const reply = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, output, length)))
    assert.equal(reply.ok, true, JSON.stringify(reply))
    calls++
    return reply
  } finally {
    wasm.bentoo_free(pointer, data.length)
    if (length) wasm.bentoo_free(output, length)
  }
}
assert.equal(send({ op: 'capabilities' }).app, 'talk')
const model = await import('../src/model.ts')
const core = await import('../src/runtime-core.ts')
const { runtimeInfo } = await import('../src/runtime.ts')
// Let Node load its own WASM-backed TypeScript parser before simulating a
// browser without WASM. The app runtime is lazy and has not initialized yet.
if (process.argv.includes('--fallback')) globalThis.WebAssembly = undefined
assert.equal(runtimeInfo().backend, process.argv.includes('--fallback') ? 'javascript' : 'rust-wasm')

function originalRoots(messages) {
  const at = new Map(), roots = new Map()
  messages.forEach((m, i) => at.set(m.id, i))
  for (const message of messages) {
    if (roots.has(message.id)) continue
    const path = [], seen = new Set()
    let cur = message, root
    for (;;) {
      path.push(cur.id); seen.add(cur.id)
      const up = typeof cur.re === 'string' ? at.get(cur.re) : undefined
      if (up === undefined) { root = cur.id; break }
      const parent = messages[up], known = roots.get(parent.id)
      if (known !== undefined) { root = known; break }
      if (seen.has(parent.id)) {
        root = path.slice(path.indexOf(parent.id)).reduce((a, b) => at.get(a) <= at.get(b) ? a : b)
        break
      }
      cur = parent
    }
    for (const id of path) roots.set(id, root)
  }
  return roots
}
function originalThread(messages, id) {
  if (!messages.some((m) => m.id === id)) return []
  const roots = originalRoots(messages), root = roots.get(id)
  const rest = messages.flatMap((m, i) => m.id !== root && roots.get(m.id) === root ? [i] : [])
  const top = messages.findIndex((m) => m.id === root)
  return top < 0 ? rest : [top, ...rest]
}
function originalSummary(messages) {
  const roots = originalRoots(messages), output = new Map()
  messages.forEach((m, index) => {
    const root = roots.get(m.id)
    if (root === m.id) return
    const summary = output.get(root) ?? { n: 0, last: 0 }
    summary.n++; summary.last = m.at; summary.lastIndex = index
    output.set(root, summary)
  })
  return [...output]
}
function originalReactions(keys, id) {
  const output = new Map(), prefix = id + ' '
  for (const key of keys) {
    if (!key.startsWith(prefix)) continue
    const rest = key.slice(prefix.length), at = rest.indexOf(' ')
    if (at <= 0) continue
    const emoji = rest.slice(0, at), by = output.get(emoji) ?? []
    by.push(rest.slice(at + 1)); output.set(emoji, by)
  }
  return model.REACTIONS.filter((emoji) => output.has(emoji)).map((emoji) => ({ emoji, by: output.get(emoji) }))
}
function originalPins(messages, pins) {
  const output = []
  messages.forEach((m, index) => {
    if (!Object.hasOwn(pins, m.id)) return
    const pin = pins[m.id]
    if (!pin || typeof pin !== 'object' || Array.isArray(pin)) return
    output.push({ index, by: typeof pin.by === 'string' ? pin.by : '', at: typeof pin.at === 'number' && Number.isFinite(pin.at) ? pin.at : 0 })
  })
  return output.sort((a, b) => b.at - a.at || (messages[a.index].id < messages[b.index].id ? -1 : messages[a.index].id > messages[b.index].id ? 1 : 0))
}
function originalUnread(messages, mark, self) {
  const at = mark === undefined ? -1 : messages.findIndex((m) => m.id === mark)
  const unread = mark !== undefined && at < 0 ? [] : messages.slice(at + 1).filter((m) => m.by !== self)
  return { unread: unread.length, mentions: unread.filter((m) => Array.isArray(m.mentions) && m.mentions.some((id) => typeof id === 'string' && !!id && id === self)).length }
}

let seed = 91
const random = (n) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % n }
const ids = ['root', 'child', '中文', '😀', '\ue000', 'same', '__proto__', 'constructor', '', 'id with spaces']
for (let fixture = 0; fixture < 220; fixture++) {
  const messages = Array.from({ length: random(24) }, (_, index) => ({
    id: ids[random(ids.length)], re: random(3) ? ids[random(ids.length)] : random(2) ? undefined : 7,
    at: random(50) - 25, by: ['self', 'other', '中文'][random(3)], name: 'n', text: `text ${index}`,
    mentions: random(3) ? ['self', null, '', 1, '中文'] : 'invalid', future: { kept: true },
  }))
  const channel = { id: 'c', name: 'channel', messages }, doc = { channels: [channel], pins: {} }
  assert.deepEqual(send({ op: 'talk.threadRoots', messages }).roots, [...originalRoots(messages)])
  assert.deepEqual([...model.threadRoots(channel)], [...originalRoots(messages)])
  for (const id of [ids[random(ids.length)], 'gone']) {
    const indices = originalThread(messages, id)
    assert.deepEqual(send({ op: 'talk.thread', messages, id }).indices, indices)
    assert.deepEqual(model.threadOf(doc, id), indices.map((i) => messages[i]))
    model.threadOf(doc, id).forEach((m, i) => assert.equal(m, messages[indices[i]], 'original message reference'))
  }
  assert.deepEqual(send({ op: 'talk.threadSummary', messages }).summaries, originalSummary(messages))
  const summary = core.runtimeThreadSummary(messages)
  if (runtimeInfo().backend === 'rust-wasm') assert.deepEqual([...summary], originalSummary(messages).map(([id, { n, last }]) => [id, { n, last }]))
  const keys = Array.from({ length: random(25) }, () => `${ids[random(ids.length)]} ${[...model.REACTIONS, '?', ''][random(8)]} ${['self', '', '中文'][random(3)]}`)
  const messageId = ids[random(ids.length)]
  assert.deepEqual(send({ op: 'talk.reactions', keys, messageId }).reactions, originalReactions(keys, messageId))
  const reacts = Object.fromEntries(keys.map((key) => [key, 1]))
  assert.deepEqual(model.reactionsOf({ reacts }, messageId), originalReactions(Object.keys(reacts), messageId))
  doc.pins = Object.fromEntries(ids.map((id) => [id, random(4) ? { by: random(2) ? '人' : 9, at: random(4) ? random(5) : 'bad' } : []]))
  const pins = originalPins(messages, doc.pins)
  assert.deepEqual(send({ op: 'talk.pins', messages, pins: doc.pins }).pins, pins)
  const mapped = model.pinsOf(doc, 'c')
  assert.deepEqual(mapped, pins.map(({ index, by, at }) => ({ message: messages[index], by, at })))
  mapped.forEach((pin, i) => assert.equal(pin.message, messages[pins[i].index]))
  const mark = fixture % 3 ? ids[random(ids.length)] : undefined
  const expected = originalUnread(messages, mark, 'self')
  const raw = send({ op: 'talk.unread', messages, mark, self: 'self' })
  assert.deepEqual({ unread: raw.unread, mentions: raw.mentions }, expected)
  if (runtimeInfo().backend === 'rust-wasm') assert.deepEqual(core.runtimeUnread(messages, mark, 'self'), expected)
}
// Unsafe JS-only identifiers select the original implementation, preserving the
// document instead of corrupting an unpaired UTF-16 unit at the ABI boundary.
const unsafe = { id: '\ud800', messages: [{ id: '\ud800', by: 'u', name: 'n', at: -0, text: '中文' }] }
assert.deepEqual([...model.threadRoots(unsafe)], [['\ud800', '\ud800']])
assert.equal(model.threadOf({ channels: [unsafe] }, '\ud800')[0], unsafe.messages[0])
const signed = { channels: [{ id: 'c', messages: [{ id: 'r', at: 1 }, { id: 'x', re: 'r', at: -0 }] }], pins: { r: { by: 'a', at: -0 } } }
assert(Object.is(model.pinsOf(signed, 'c')[0].at, -0))
if (runtimeInfo().backend === 'rust-wasm') assert(Object.is(core.runtimeThreadSummary(signed.channels[0].messages).get('r').last, -0))
console.log(`bentoo/talk: ${calls} actual-WASM parity calls; integrated ${runtimeInfo().backend} wrappers preserve message references`)
if (!process.argv.includes('--fallback')) {
  const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--fallback'], { encoding: 'utf8' })
  assert.equal(child.status, 0, child.stderr + child.stdout)
  process.stdout.write(child.stdout)
}
