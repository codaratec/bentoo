#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Packaged editor + real fonts/Range/note layout, with the pre-migration pure
// algorithm as a browser oracle. Runs offline; no app module is imported here.
import assert from 'node:assert/strict'
import { readFileSync, mkdirSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { fileURLToPath } from 'node:url'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const shell = process.env.TYPE_SHELL || new URL('../type/dist-single/Bento_Type.bento.html', import.meta.url).href
const oldSource = ['layout-compat.ts', 'paginate-compat.ts'].map(name => stripTypeScriptTypes(readFileSync(new URL(`../type/src/${name}`, import.meta.url), 'utf8'), { mode: 'strip' }).replace(/^import[^\n]+\n/gm, '').replace(/^export\s+/gm, '')).join('\n')
let checks = 0
const eq = (a, b, label) => { assert.deepStrictEqual(a, b, label); checks++ }
const ok = (value, label) => { assert.ok(value, label); checks++ }
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const errors = []
const requests = []
const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } })
page.on('pageerror', e => errors.push(e.message))
await page.route(/^https?:/, r => { requests.push(r.request().url()); return r.abort() })
try {
  // Instrument the real ABI without changing application code. Losing an
  // advance reply happens after Rust has mutated its resumable session.
  await page.addInitScript(() => {
    const Original = WebAssembly.Instance
    const probe = window.__typeProbe = { instances: 0, counts: {}, failures: [], lost: false, loseAdvance: false }
    WebAssembly.Instance = function (...args) {
      const instance = Reflect.construct(Original, args)
      probe.instances++
      const ex = instance.exports
      const text = new TextDecoder()
      const exports = { ...ex, bentoo_dispatch(ptr, len) {
        const request = JSON.parse(text.decode(new Uint8Array(ex.memory.buffer, ptr, len)))
        probe.counts[request.op] = (probe.counts[request.op] || 0) + 1
        const result = ex.bentoo_dispatch(ptr, len)
        const size = ex.bentoo_result_len()
        const reply = JSON.parse(text.decode(new Uint8Array(ex.memory.buffer, result, size)))
        if (!reply.ok) probe.failures.push({ op: request.op, error: reply.error })
        if (probe.loseAdvance && request.op === 'type.paginate.advance') {
          probe.loseAdvance = false; probe.lost = true
          ex.bentoo_free(result, size)
          throw new Error('test: lost pagination advance response')
        }
        return result
      } }
      probe.raw = request => {
        const bytes = new TextEncoder().encode(JSON.stringify(request))
        const ptr = ex.bentoo_alloc(bytes.length)
        new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes)
        let result, size
        try {
          result = ex.bentoo_dispatch(ptr, bytes.length); size = ex.bentoo_result_len()
          return JSON.parse(text.decode(new Uint8Array(ex.memory.buffer, result, size)))
        } finally { ex.bentoo_free(ptr, bytes.length); if (size) ex.bentoo_free(result, size) }
      }
      return { exports }
    }
    WebAssembly.Instance.prototype = Original.prototype
    Object.setPrototypeOf(WebAssembly.Instance, Original)
  })
  await page.goto(shell)
  await page.waitForFunction(() => window.bento?.doc)
  await page.evaluate(`${oldSource}\nwindow.__oldPlan = paginateCompat;`)
  await page.evaluate(() => {
    // This DOM measurement is the original paginate.ts adapter. The oracle
    // deliberately measures each exact list, with real note-number wrapping.
    window.__comparePagination = () => {
      // Loading a document schedules applyDocType for the next idle beat. Run
      // that public pass before taking the independent immutable projection.
      window.bento.paginate()
      const doc = window.bento.doc, host = document.getElementById('paper'), page = doc.page
      const top0 = host.getBoundingClientRect().top + page.marginTop
      const boxes = [], marks = []
      const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT, { acceptNode: n => n.nodeValue?.trim().length ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT })
      const range = document.createRange()
      let node
      while ((node = walker.nextNode())) {
        let owner = node.parentElement
        while (owner && owner !== host && !owner.dataset.id) owner = owner.parentElement
        range.selectNodeContents(node)
        for (const rect of range.getClientRects()) if (rect.height) boxes.push({ top: rect.top - top0, bottom: rect.bottom - top0, id: owner?.dataset.id })
      }
      for (const el of host.querySelectorAll('[data-atomic]')) {
        const rect = el.getBoundingClientRect()
        if (rect.height) boxes.push({ top: rect.top - top0, bottom: rect.bottom - top0, id: el.dataset.id })
      }
      for (const sup of host.querySelectorAll('sup.t-note')) marks.push({ y: sup.getBoundingClientRect().top - top0, id: sup.dataset.note })
      const probe = document.createElement('div')
      probe.setAttribute('data-bento-transient', '')
      probe.style.cssText = 'position:absolute;left:-10000px;top:0;visibility:hidden;contain:strict'
      probe.style.width = `${page.width - page.marginX * 2}px`
      document.body.appendChild(probe)
      const esc = text => text.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
      let expected
      try {
        expected = window.__oldPlan({ body: doc.body, boxes, marks, height: page.height - page.marginTop - page.marginBottom }, ids => {
          probe.innerHTML = '<div class="t-fnarea">' + ids.map((id, i) => `<p><b>${i + 1}</b>${esc(doc.footnotes[id] ?? '')}</p>`).join('') + '</div>'
          return probe.firstElementChild.getBoundingClientRect().height + 10
        })
      } finally { probe.remove() }
      const before = window.__typeProbe.counts['type.paginate.start'] || 0
      const actual = window.bento.paginate()
      const after = window.__typeProbe.counts['type.paginate.start'] || 0
      return { expected, actual, boxes: boxes.length, marks: marks.length, starts: after - before, sessions: window.__typeProbe.raw({ op: 'type.paginate.stats' }).sessions }
    }
  })
  eq(await page.evaluate(() => window.__typeProbe.instances), 1, 'packaged type editor instantiates only its own WASM')
  await page.evaluate(() => {
    const doc = JSON.parse(window.bento.serialize())
    doc.title = 'Rust pagination browser fidelity'
    doc.type = { family: 'Georgia, serif', size: 17 }
    doc.layout = { align: 'left', lh: 1.4, sa: 8, ind: 0 }
    doc.body = []; doc.footnotes = {}
    for (let i = 0; i < 650; i++) {
      const b = { id: `real-${i}`, kind: i % 37 === 0 ? 'h2' : 'para', text: `Paragraph ${i}. ` + 'Real font geometry keeps measured words and wrapped lines together. '.repeat(7) }
      if (i % 37 === 0) b.keepNext = true
      if (i % 29 === 0) b.keepTogether = true
      if (i % 71 === 0) b.breakBefore = true
      if (i % 4 === 0) {
        const id = `fn-${i}`
        b.notes = [{ id, at: 20 }]
        doc.footnotes[id] = `Exact note ${i}: ` + 'A real multi-line footnote changes the page reserve. '.repeat(5)
      }
      doc.body.push(b)
    }
    window.bento.loadDoc(JSON.stringify(doc))
  })
  await page.evaluate(async () => { await document.fonts.ready })
  const long = await page.evaluate(() => window.__comparePagination())
  eq(long.actual.pages, long.expected, '120+ real-font pages and dense footnotes match original algorithm exactly')
  ok(long.actual.pages.length >= 120 && long.marks >= 160 && long.boxes > 3000, `long real DOM exercised (${long.actual.pages.length} pages, ${long.boxes} line boxes)`)
  eq(long.starts, 1, 'long real document actually uses Rust pagination')
  eq(long.sessions, 0, 'long real document disposes its Rust session')
  ok(Number.isFinite(long.actual.ms) && long.actual.ms >= 0, 'host retains measured pagination timing')

  await page.evaluate(() => {
    const doc = JSON.parse(window.bento.serialize())
    doc.page = { width: 816, height: 1056, marginX: 104, marginTop: 104, marginBottom: 104 }
    doc.body = [
      { id: 'selection', kind: 'para', text: 'Editable paragraph remains in the same DOM during pagination.', notes: [{ id: 'dense', at: 8 }], keepNext: true },
      { id: 'keep', kind: 'para', text: 'Kept paragraph. '.repeat(90), keepTogether: true },
      { id: 'atomic-image', kind: 'image', text: '', image: { src: 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="1700"><rect width="640" height="1700" fill="royalblue"/></svg>'), w: 1 } },
      { id: 'forced', kind: 'para', text: 'A forced boundary follows the oversized image.', breakBefore: true },
    ]
    doc.footnotes = { dense: 'The full exact height. '.repeat(50) }
    window.bento.loadDoc(JSON.stringify(doc))
  })
  await page.waitForFunction(() => [...document.querySelectorAll('#paper img')].every(img => img.complete && img.naturalHeight > 0))
  const image = await page.evaluate(() => window.__comparePagination())
  eq(image.actual.pages, image.expected, 'oversized actual image, keeps, breaks and wrapped notes match old DOM algorithm')
  eq(image.starts, 1, 'image document uses Rust')
  eq(image.sessions, 0, 'image planning session is released')

  await page.evaluate(() => window.bento.editor.setCaret({ id: 'selection', at: 5 }))
  const selection = await page.evaluate(() => {
    const sel = getSelection(), anchor = sel.anchorNode, focus = sel.focusNode, start = sel.anchorOffset, end = sel.focusOffset
    const host = document.getElementById('paper'), html = host.innerHTML, model = window.bento.serialize()
    const element = host.querySelector('[data-id="selection"]')
    element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '中' }))
    window.bento.paginate()
    const stable = sel.anchorNode === anchor && sel.focusNode === focus && sel.anchorOffset === start && sel.focusOffset === end
    element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '' }))
    return { stable, dom: host.innerHTML === html, model: window.bento.serialize() === model }
  })
  ok(selection.stable && selection.dom && selection.model, 'pagination leaves the selection, composition DOM and document unchanged')
  await page.keyboard.insertText('X')
  await page.waitForFunction(() => window.bento.doc.body[0].text.includes('X'))
  const edited = await page.evaluate(() => ({ text: window.bento.doc.body[0].text, source: window.bento.doc.docId }))
  await page.keyboard.press('Control+z')
  await page.waitForFunction(() => !window.bento.doc.body[0].text.includes('X'))
  ok(edited.text.includes('X'), 'trusted editor input still commits after pagination/composition')
  eq(await page.evaluate(() => window.bento.doc.docId), edited.source, 'undo preserves document identity')

  await page.evaluate(() => { window.__typeProbe.loseAdvance = true })
  const recovered = await page.evaluate(() => window.__comparePagination())
  eq(recovered.actual.pages, recovered.expected, 'lost live advance response atomically replays the old planner')
  ok(await page.evaluate(() => window.__typeProbe.lost), 'failure injected after real WASM advanced its state')
  eq(recovered.sessions, 0, 'lost live response still disposes client-owned handle')
  const next = await page.evaluate(() => window.__comparePagination())
  eq(next.actual.pages, next.expected, 'next real pagination recovers the Rust path')
  eq(next.starts, 1, 'recovery uses Rust rather than permanently abandoning the module')
  eq(await page.evaluate(() => window.__typeProbe.failures), [], 'real application ABI reported no invalid request')
  eq(errors, [], 'packaged editor has no uncaught browser error')
  eq(requests, [], 'pagination remains fully offline')
  mkdirSync(new URL('./.cache/', import.meta.url), { recursive: true })
  await page.screenshot({ path: fileURLToPath(new URL('./.cache/type-rust-pagination.png', import.meta.url)), fullPage: false })
  console.log(`type Rust pagination browser: ${checks}/${checks} checks passed; real long-document ${long.actual.pages.length} pages in ${long.actual.ms.toFixed(1)}ms`)
} finally { await browser.close() }
