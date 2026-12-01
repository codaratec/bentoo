#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Real packaged view selection, locale/timezone calendar boundaries, Filter UI,
// lost responses, undo and offline save/reopen. No network or Node app runtime.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const shell = process.env.SPACES_SHELL || new URL('../spaces/dist-single/Bento_Spaces.bento.html', import.meta.url).href
let checks = 0
const eq = (a, b, m) => { assert.deepStrictEqual(a, b, m); checks++ }
const ok = (v, m) => { assert.ok(v, m); checks++ }
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const errors = [], network = []
function initialize({ unavailable }) {
  localStorage.setItem('bento-auto-check', 'off')
  localStorage.removeItem('bento-lang')
  const OriginalDate = Date, fixed = OriginalDate.parse('2026-03-08T06:30:00Z')
  window.Date = new Proxy(OriginalDate, {
    construct(target, args, NewTarget) { return Reflect.construct(target, args.length ? args : [fixed], NewTarget) },
    apply() { return new OriginalDate(fixed).toString() },
    get(target, key) { return key === 'now' ? () => fixed : Reflect.get(target, key) },
  })
  window.__savedQueryFiles = []
  window.showSaveFilePicker = async () => ({ name: 'query.bento.html', async createWritable() { return { async write(blob) { window.__savedQueryFiles.push(await blob.text()) }, async close() {} } } })
  const probe = window.__queryProbe = { instances: 0, starts: [], failed: [], loseAdvance: false, lost: false }
  if (unavailable) { window.WebAssembly = undefined; return }
  const Original = WebAssembly.Instance
  WebAssembly.Instance = function (...args) {
    const instance = Reflect.construct(Original, args), ex = instance.exports, decoder = new TextDecoder()
    probe.instances++
    probe.raw = request => {
      const bytes = new TextEncoder().encode(JSON.stringify(request)), ptr = ex.bentoo_alloc(bytes.length)
      new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes)
      let result, len
      try { result = ex.bentoo_dispatch(ptr, bytes.length); len = ex.bentoo_result_len(); return JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, result, len))) }
      finally { ex.bentoo_free(ptr, bytes.length); if (len) ex.bentoo_free(result, len) }
    }
    return { exports: { ...ex, bentoo_dispatch(ptr, len) {
      const request = JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, ptr, len)))
      if (request.op === 'spaces.query.start') probe.starts.push({ mode: request.mode, rows: request.rows.length, keys: Object.keys(request), valueKeys: request.rows.map(r => Object.keys(r)) })
      const result = ex.bentoo_dispatch(ptr, len), size = ex.bentoo_result_len()
      const reply = JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, result, size)))
      if (!reply.ok) probe.failed.push({ op: request.op, error: reply.error })
      if (probe.loseAdvance && request.op === 'spaces.query.advance') {
        probe.loseAdvance = false; probe.lost = true; ex.bentoo_free(result, size)
        throw new Error('test: lost real query response')
      }
      return result
    } } }
  }
  Object.setPrototypeOf(WebAssembly.Instance, Original); WebAssembly.Instance.prototype = Original.prototype
}
function fixture() {
  const d = JSON.parse(JSON.stringify(window.bento.doc))
  const prop = (page, key, value) => ({ id: `${page}-${key}`, type: 'prop', key, value, html: `${key}: ${value}` })
  const issue = (n, state, estimate, text) => ({ id: `p${n}`, title: `${state === 'open' ? 'Open' : 'Done'} ${n === 7 ? 'seven' : n === 8 ? 'eight' : 'nine'}`, blocks: [prop(`p${n}`, 'status', state), prop(`p${n}`, 'due', `2026-03-0${n}`), prop(`p${n}`, 'estimate', estimate), prop(`p${n}`, 'tags', ['a']), prop(`p${n}`, 'text', text)] })
  const view = (id, filter) => ({ id, type: 'view', html: id, layout: 'table', filter })
  d.fields = [
    { key: 'status', label: 'Status', vt: 'select', options: [{ id: 'open', label: 'Open', group: 'started' }, { id: 'done', label: 'Done', group: 'done' }] },
    { key: 'due', label: 'Due', vt: 'date' }, { key: 'estimate', label: 'Estimate', vt: 'number' },
    { key: 'tags', label: 'Tags', vt: 'labels', options: [{ id: 'a', label: 'ΟΣ' }] }, { key: 'text', label: 'Text', vt: 'text' },
  ]
  d.pages = [{ id: 'board', title: 'Queries', blocks: [
    view('v-today', { where: [{ key: 'due', op: 'in', v: 'today' }] }),
    view('v-week', { where: [{ key: 'due', op: 'in', v: 'week' }] }),
    view('v-greek', { open: true, where: [{ key: 'tags', op: 'contains', v: 'ος' }] }),
    view('v-any', { any: true, is: { status: ['open'] }, where: [{ key: 'estimate', op: 'gt', v: 1000 }, { key: 'estimate', op: 'newer-rule' }] }),
    view('v-all', { where: [{ key: 'estimate', op: 'gt', v: 2 }, { key: 'text', op: 'notContains', v: 'draft' }] }),
    view('v-edit', {}),
  ] }, issue(7, 'open', 1, 'Published'), issue(8, 'done', 5, 'draft'), issue(9, 'open', 10, 'Published')]
  d.home = 'board'
  window.bento.loadDoc(JSON.stringify(d))
  location.hash = '#p/board'
}
const selector = id => `[data-block-id="${id}"]`
async function ids(page, id) { return page.locator(`${selector(id)} .sp-view-cellink`).evaluateAll(nodes => nodes.map(n => n.dataset.page)) }
async function open(context, url = shell) {
  const p = await context.newPage(); p.on('pageerror', e => errors.push(e.message))
  p.on('dialog', d => d.accept())
  await p.goto(url); await p.waitForFunction(() => window.bento?.doc)
  return p
}
try {
  for (const scenario of [
    { locale: 'en-US', timezoneId: 'America/Los_Angeles', today: ['p7'], week: ['p7'] },
    { locale: 'de-DE', timezoneId: 'Europe/Berlin', today: ['p8'], week: ['p7', 'p8'] },
    { locale: 'en-US', timezoneId: 'Pacific/Kiritimati', today: ['p8'], week: ['p8', 'p9'] },
    { locale: 'de-DE', timezoneId: 'Europe/Berlin', today: ['p8'], week: ['p7', 'p8'], unavailable: true },
  ]) {
    const context = await browser.newContext({ locale: scenario.locale, timezoneId: scenario.timezoneId, viewport: { width: 1440, height: 1000 } })
    await context.route(/^https?:/, route => { network.push(route.request().url()); return route.abort() })
    await context.addInitScript(initialize, { unavailable: !!scenario.unavailable })
    const page = await open(context)
    const identity = await page.evaluate(() => window.bento.doc.docId)
    await page.evaluate(fixture)
    await page.waitForSelector(`${selector('v-edit')} .sp-view-cellink`)
    eq(await ids(page, 'v-today'), scenario.today, `${scenario.timezoneId}: local today at one global instant`)
    eq(await ids(page, 'v-week'), scenario.week, `${scenario.locale}/${scenario.timezoneId}: local weekday and regional week start`)
    eq(await ids(page, 'v-greek'), ['p7', 'p9'], 'readable option label + host final-sigma folding + independent open constraint')
    eq(await ids(page, 'v-any'), ['p7', 'p9'], 'unknown OR is a superset while is remains independent')
    eq(await ids(page, 'v-all'), ['p9'], 'numeric AND case-insensitive negative contains')
    ok(await page.locator(selector('v-any')).getByText('A filter here is newer than this build and was not applied.', { exact: true }).count(), 'unknown rule banner remains visible')
    eq(await page.evaluate(() => window.bento.doc.docId), identity, 'view selection preserves document identity')
    if (!scenario.unavailable) {
      const probe = await page.evaluate(() => ({ instances: window.__queryProbe.instances, starts: window.__queryProbe.starts, sessions: window.__queryProbe.raw({ op: 'spaces.query.stats' }).sessions }))
      eq(probe.instances, 1, 'spaces query shares only its own independent WASM')
      ok(probe.starts.some(s => s.mode === 'filter' && s.rows === 3), 'real view batches all rows in one Rust request')
      ok(probe.starts.every(s => !s.keys.some(k => ['doc', 'pages', 'blocks'].includes(k)) && s.valueKeys.every(keys => keys.join() === 'title,values')), 'no whole document or page body crosses query ABI')
      eq(probe.sessions, 0, 'all UI query handles disposed')
    } else eq(await page.evaluate(() => window.__queryProbe.instances), 0, 'old browser compatibility uses no WASM')

    // The actual Filter menu writes a condition, not an API-injected result.
    await page.locator(`${selector('v-edit')} [data-view-filter]`).click()
    await page.getByRole('menuitem', { name: 'Add condition', exact: true }).click()
    await page.locator('.sp-pop select').nth(0).selectOption(':title')
    await page.locator('.sp-pop select').nth(1).selectOption('contains')
    await page.locator('.sp-pop input').fill('nine')
    await page.locator('.sp-pop').getByRole('button', { name: 'Add condition', exact: true }).click()
    eq(await ids(page, 'v-edit'), ['p9'], 'Filter popover clause applies in real rendered view')
    await page.evaluate(() => window.bento.undo())
    eq(await ids(page, 'v-edit'), ['p7', 'p8', 'p9'], 'one Undo removes the filter condition')
    await page.evaluate(() => window.bento.redo())
    eq(await ids(page, 'v-edit'), ['p9'], 'Redo restores the same query selection')
    if (!scenario.unavailable) {
      await page.evaluate(() => { window.__queryProbe.loseAdvance = true })
      await page.locator(`${selector('v-edit')} [data-view-filter]`).click()
      await page.getByRole('menuitem', { name: 'Clear filter', exact: true }).click()
      eq(await ids(page, 'v-greek'), ['p7', 'p9'], 'lost real advance result replays the complete legacy selection')
      ok(await page.evaluate(() => window.__queryProbe.lost), 'lost response injected after real Rust state mutation')
      eq(await page.evaluate(() => window.__queryProbe.raw({ op: 'spaces.query.stats' }).sessions), 0, 'lost live response leaves no retained session')
      await page.evaluate(() => window.bento.undo())
      eq(await ids(page, 'v-edit'), ['p9'], 'subsequent query operation recovers Rust execution')
      eq(await page.evaluate(() => window.__queryProbe.failed), [], 'ordinary query requests have no ABI error')
    }
    if (scenario.timezoneId === 'America/Los_Angeles') {
      await page.keyboard.press('Control+s')
      await page.waitForFunction(() => window.__savedQueryFiles.length > 0)
      const html = await page.evaluate(() => window.__savedQueryFiles.at(-1))
      const cache = new URL('./.cache/', import.meta.url); mkdirSync(cache, { recursive: true })
      const file = fileURLToPath(new URL('spaces-query-reopen.bento.html', cache)); writeFileSync(file, html)
      const reopened = await open(context, pathToFileURL(file).href)
      await reopened.waitForSelector(`${selector('v-edit')} .sp-view-cellink`)
      eq(await ids(reopened, 'v-edit'), ['p9'], 'saved query survives single-file offline reopen')
      eq(await reopened.evaluate(() => window.bento.doc.docId), identity, 'save/reopen preserves original document identity')
    }
    await context.close()
  }
  eq(errors, [], 'all browser flows have no uncaught errors')
  eq(network, [], 'queries and reload remain offline')
  console.log(`spaces Rust query browser: ${checks}/${checks} checks passed; regional calendars, actual filter UI, undo, failure, save/reopen`)
} finally { await browser.close() }
