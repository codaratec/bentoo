// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Prove the built editor's Canvas, save preview and Scene SVG use actual Rust
// routing commands, with one own embedded module and zero network traffic.
import assert from 'node:assert/strict'
import { routeEdge as legacyRoute } from '../draw/src/router-compat.ts'
import { GOLDEN } from './lib/draw-golden.mjs'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_PATH })
let checks = 0
const equal = (a, b, message) => { checks++; assert.deepEqual(a, b, message) }
try {
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } })
  const requests = [], errors = []
  await context.route(/^https?:\/\//, route => { requests.push(route.request().url()); return route.abort() })
  const page = await context.newPage()
  page.on('pageerror', error => errors.push(String(error)))
  await page.addInitScript(() => {
    window.__routingProof = { modules: 0, completed: 0, queries: 0, anchors: 0, maxBytes: 0, failed: [] }
    const module = WebAssembly.Module, instance = WebAssembly.Instance
    WebAssembly.Module = new Proxy(module, { construct(target, args) { window.__routingProof.modules++; return Reflect.construct(target, args) } })
    WebAssembly.Instance = new Proxy(instance, { construct(target, args) {
      const real = Reflect.construct(target, args), exports = { ...real.exports }
      if (typeof exports.bentoo_dispatch === 'function') {
        const dispatch = exports.bentoo_dispatch
        exports.bentoo_dispatch = (ptr, length) => {
          const decoder = new TextDecoder()
          const request = JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer, ptr, length)))
          const result = dispatch(ptr, length)
          if (request.op.startsWith('draw.routing.')) {
            const reply = JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer, result, exports.bentoo_result_len())))
            const proof = window.__routingProof
            proof.maxBytes = Math.max(proof.maxBytes, length)
            if (!reply.ok) proof.failed.push(reply)
            if (reply.route) proof.completed++
            if (reply.need) proof.queries++
            if (request.op === 'draw.routing.anchor') proof.anchors++
          }
          return result
        }
      }
      return new Proxy(real, { get(target, property) { return property === 'exports' ? exports : Reflect.get(target, property, target) } })
    } })
  })
  await page.goto(process.env.DRAW_SHELL || new URL('../draw/dist-single/bentoo_draw.bento.html', import.meta.url).href)
  await page.waitForFunction(() => window.bento?.doc && window.bentoo?.runtime)
  const initial = await page.evaluate(() => ({ id: bento.doc.docId, info: bentoo.runtime, proof: window.__routingProof }))
  equal(initial.info.backend, 'rust-wasm', 'real packaged app owns a Rust runtime')
  assert(initial.info.features.includes('connector-routing-1') && initial.info.features.includes('connector-routing-2'))
  assert(initial.proof.completed > 0, 'startup Canvas actually completed Rust routing')
  for (const router of [1, 2]) for (const fixture of GOLDEN) {
    const shapes = fixture.shapes.filter(s => s.kind !== 'edge')
    const edges = fixture.shapes.filter(s => s.kind === 'edge')
    const expected = edges.map(e => legacyRoute(e, id => shapes.find(s => s.id === id), router, () => shapes))
    const actual = await page.evaluate(async ({ items, router }) => {
      bento.loadDoc(JSON.stringify({ format: 'bento/draw', version: 1, docId: 'must-not-replace-live-id', title: 'Routing proof', router,
        pages: [{ id: 'proof', name: 'Page 1', shapes: items }] }))
      await new Promise(resolve => requestAnimationFrame(resolve))
      const before = window.__routingProof.completed
      const edges = bento.store.page.shapes.filter(s => s.kind === 'edge')
      const routes = edges.map(e => bento.canvas.routeOf(e))
      const svg = bento.exportSvg()
      const saved = await bento.file()
      return { routes, svg, id: bento.doc.docId, completed: window.__routingProof.completed - before, saved: saved.length }
    }, { items: fixture.shapes, router })
    equal(actual.routes, expected, `built Canvas rule ${router}: ${fixture.name}`)
    equal(actual.id, initial.id, 'routing leaves document identity intact')
    for (const route of expected) assert(actual.svg.includes(route.d), 'SVG export follows the same route')
    assert(actual.completed >= edges.length, `saved first-page Scene actually routes through Rust: ${JSON.stringify({ router, fixture: fixture.name, actual })}`)
    assert(actual.saved > 10000)
  }
  const final = await page.evaluate(() => window.__routingProof)
  equal(final.modules, 1, 'routing reuses the single own draw WASM')
  equal(final.failed, [], 'all actual routing dispatches completed without fallback errors')
  assert(final.queries > 0 && final.maxBytes < 512 * 1024, 'bounded exact Near callback projection was exercised')
  equal(requests, [], 'no HTTP request at boot, routing, export or save')
  equal(errors, [], 'no browser error')
  console.log(`draw real WASM routing browser: ${checks} checks passed; Canvas+saved Scene golden routes both versions, one own WASM, no network`)
  await context.close()
} finally { await browser.close() }
