// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Actual reader input, idle body index and filtered rows. No injected matcher.
import assert from 'node:assert/strict'
import { summarize, parseMessage } from '../mail/src/mime.ts'
import { buildThreads } from '../mail/src/thread.ts'
import * as reference from '../mail/src/search-reference.ts'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_PATH })
const make = (id, subject, body, html = false, flags = {}) => {
  const raw = Buffer.from([`From: Ana <ana@example.test>`, 'To: ben@example.test', `Subject: ${subject}`, `Message-ID: <${id}@search.test>`, 'Date: Sun, 08 Mar 2026 06:30:00 +0000', 'MIME-Version: 1.0', `Content-Type: text/${html ? 'html' : 'plain'}; charset=utf-8`, '', body].join('\r\n'), 'utf8').toString('latin1')
  return { id, raw, sum: { ...summarize(raw), snippet: 'Ordinary preview' }, flags, labels: [], added: 1 }
}
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, timezoneId: 'America/New_York' })
  const requests = [], errors = []
  await context.route(/^https?:/, route => { requests.push(route.request().url()); return route.abort() })
  await context.routeWebSocket(/.*/, socket => { requests.push(socket.url()); socket.close() })
  const page = await context.newPage(); page.on('pageerror', error => errors.push(String(error)))
  await page.addInitScript(() => {
    window.__searchProof = { modules: 0, completed: {}, maxBytes: 0, badProjection: false }
    WebAssembly.Module = new Proxy(WebAssembly.Module, { construct(target, args) { window.__searchProof.modules++; return Reflect.construct(target, args) } })
    WebAssembly.Instance = new Proxy(WebAssembly.Instance, { construct(target, args) {
      const instance = Reflect.construct(target, args), exports = { ...instance.exports }, dispatch = exports.bentoo_dispatch
      if (dispatch) exports.bentoo_dispatch = (ptr, length) => {
        const decoder = new TextDecoder(), request = JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer, ptr, length)))
        const out = dispatch(ptr, length)
        if (request.op.startsWith('mail.search.')) {
          const proof = window.__searchProof, reply = JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer, out, exports.bentoo_result_len())))
          proof.maxBytes = Math.max(proof.maxBytes, length)
          if (Object.hasOwn(reply, 'result')) proof.completed[request.op] = (proof.completed[request.op] || 0) + 1
          for (const group of request.groups ?? []) for (const message of group) if (Object.hasOwn(message, 'raw') || Object.hasOwn(message, 'attachments') || Object.hasOwn(message, 'pools')) proof.badProjection = true
        }
        return out
      }
      return new Proxy(instance, { get(target, key) { return key === 'exports' ? exports : Reflect.get(target, key, target) } })
    } })
  })
  await page.goto(process.env.MAIL_SHELL || new URL('../mail/dist-single/bentoo_mail.bento.html', import.meta.url).href)
  await page.waitForFunction(() => window.bentoo?.doc)
  const fixtures = {
    inbox: [make('orchid', 'Inbox board', 'padding '.repeat(80) + 'HiddenOrchid'), make('newsletter', 'Newsletter', 'other body', false, { seen: true }), make('unicode', 'ΣΟΣ İSTANBUL', '<p>東京😀</p><script>NeverExecute()</script>', true)],
    trash: [make('deleted', 'HiddenOrchid deleted', 'trash')], spam: [make('junk', 'HiddenOrchid junk', 'spam')],
  }
  const initialId = await page.evaluate(fixtures => {
    const doc = JSON.parse(bentoo.serialize()); if (!doc.folders.some(f => f.role === 'spam')) doc.folders.push({ id: 'f-spam', name: 'Spam', role: 'spam', messages: [] });
    for (const folder of doc.folders) folder.messages = fixtures[folder.role] ?? []
    doc.labels = []; doc.calendars[0].tz = 'America/New_York'; window.__searchProof.completed = {}; bentoo.loadDoc(JSON.stringify(doc)); return bentoo.doc.docId
  }, fixtures)
  try { await page.waitForFunction(() => (window.__searchProof.completed['mail.search.body'] || 0) >= 5) }
  catch (error) { console.error('body-index proof', await page.evaluate(() => ({ proof: window.__searchProof, folders: bentoo.doc.folders.map(f => [f.role, f.messages.length]) })), errors); throw error }
  const doc = await page.evaluate(() => JSON.parse(bentoo.serialize()))
  const index = buildThreads(doc.folders), bodies = new Map()
  for (const folder of doc.folders) for (const m of folder.messages) { const parsed = parseMessage(m.raw); bodies.set(m.id, reference.bodyText(parsed.text, parsed.html)) }
  const input = page.locator('.mv-search-input')
  for (const source of ['HiddenOrchid', 'in:anywhere HiddenOrchid', 'is:unread -newsletter', 'subject:"ΣΟΣ"', 'from:ana after:2026-03-08 before:2026-03-09', 'has:attachment', '東京😀']) {
    const q = reference.parseQuery(source)
    const expected = index.threads.filter(t => t.items.some(it => reference.matches(q, it.msg, { folder: it.folder, labels: doc.labels, tz: 'America/New_York', body: id => bodies.get(id) }))).map(t => t.id)
    await input.fill(source); await input.press('Enter')
    try { await page.waitForFunction(expected => JSON.stringify([...document.querySelectorAll('.mv-row')].map(row => row.dataset.key)) === JSON.stringify(expected), expected) }
    catch (error) { console.error('query proof', source, expected, await page.evaluate(() => ({ proof: window.__searchProof, rows: [...document.querySelectorAll('.mv-row')].map(r => r.dataset.key) })), errors); throw error }
    assert.deepEqual(await page.locator('.mv-row').evaluateAll(rows => rows.map(row => row.dataset.key)), expected, source)
  }
  await input.fill('in:anywhere'); await input.press('Enter'); await page.locator('.mv-row[data-key="unicode"]').click()
  assert.equal(await page.locator('iframe').getAttribute('sandbox'), '')
  const proof = await page.evaluate(() => ({ ...window.__searchProof, runtime: bentoo.runtime, id: bentoo.doc.docId, doc: bentoo.serialize() }))
  assert.equal(proof.id, initialId); assert.equal(proof.modules, 1); assert.equal(proof.runtime.backend, 'rust-wasm'); assert(proof.runtime.features.includes('mail-search'))
  assert(proof.completed['mail.search.parse'] >= 7 && proof.completed['mail.search.match'] >= 7 && proof.completed['mail.search.body'] >= 5)
  assert.equal(proof.badProjection, false); assert(proof.maxBytes < 1024 * 1024)
  assert(!/searchHays|searchDays|bodyIndex/.test(proof.doc), 'derived plaintext search caches are not persisted')
  assert.deepEqual(requests, []); assert.deepEqual(errors, [])
  console.log('mail search browser: real query input+idle body indexing+scope/date/Unicode filtered rows+opaque reader; one own WASM, bounded metadata, no network or persisted index')
  await context.close()
} finally { await browser.close() }
