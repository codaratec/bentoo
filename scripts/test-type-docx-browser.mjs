// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Actual file chooser, packaged editor, offline save/reopen and one-step undo.
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve, dirname, basename } from 'node:path'
import { pathToFileURL, fileURLToPath } from 'node:url'
import { makeDocxFixture, paragraph, declaredSize, EXPECTED } from './fixtures/type-docx.mjs'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const dir = mkdtempSync(join(tmpdir(), 'bentoo-docx-browser-'))
const bytes = await makeDocxFixture()
const file = join(dir, 'independent.docx'); writeFileSync(file, bytes)
const shell = new URL('../type/dist-single/Bento_Type.bento.html', import.meta.url).href
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
let checks = 0
const ok = (value, message) => { assert(value, message); checks++; console.log('  ok    ' + message) }
const contexts = []
async function open(url = shell) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } }); contexts.push(context)
  const requests = [], errors = []
  await context.route(/^https?:/, route => { requests.push(route.request().url()); return route.abort() })
  await context.addInitScript(() => {
    window.docxWrites = []
    window.showSaveFilePicker = async () => ({ name: 'saved.bento.html', async createWritable() { return { async write(blob) { window.docxWrites.push(await blob.text()) }, async close() {} } } })
  })
  const page = await context.newPage(); page.on('pageerror', e => errors.push(e.message)); page.on('dialog', d => d.accept())
  await page.goto(url); await page.waitForFunction(() => window.bento?.doc || window.bento?.locked)
  return { page, errors, requests }
}
async function about(page) { await page.locator('#mark').click(); await page.getByRole('dialog', { name: 'About this document', exact: true }).waitFor() }
async function choose(page, path = file) {
  await about(page)
  const picker = page.waitForEvent('filechooser')
  await page.getByRole('button', { name: 'Import Word (.docx)…', exact: true }).click()
  await (await picker).setFiles(path)
  await page.getByRole('dialog', { name: 'Import Word document', exact: true }).waitFor()
}
async function ready(page) { await page.getByRole('button', { name: 'Import document', exact: true }).waitFor() }
async function unlock(page) { await page.getByLabel('Password', { exact: true }).fill('docx-🔒-秘密'); await page.getByRole('button', { name: 'Unlock', exact: true }).click(); await page.waitForFunction(() => window.bento?.doc) }
async function protect(page) {
  await about(page); await page.getByRole('button', { name: 'Protect with a password…', exact: true }).click()
  await page.getByLabel('New password', { exact: true }).fill('docx-🔒-秘密'); await page.getByLabel('Repeat the password', { exact: true }).fill('docx-🔒-秘密')
  await page.getByRole('button', { name: 'Set password', exact: true }).click()
}
try {
  for (const encrypted of [false, true]) {
    const state = await open(), p = state.page
    await p.evaluate(() => window.bento.store.commit(d => {
      d.title = 'Source document before import'; d.collab = { v: 2, on: false, room: 'offline-identity', key: 'preserved-key', role: 'writer' }
      d.revisions.push({ id: 'prior-version', at: '2026-12-01T00:00:00Z', label: 'Prior', body: [{ id: 'old', kind: 'para', text: 'Previous private draft' }] })
    }))
    if (encrypted) await protect(p)
    const before = await p.evaluate(() => ({ doc: JSON.stringify(window.bento.doc), id: window.bento.doc.docId, depth: window.bento.store.undoDepth }))
    await choose(p); await ready(p)
    ok(await p.evaluate(before => JSON.stringify(window.bento.doc) === before, before.doc), 'parsing and findings do not mutate the current document')
    ok(await p.getByText('Some Word features were simplified or skipped. Review the imported document before saving.', { exact: true }).count(), 'review reports image-flow approximations before applying')
    await p.getByRole('button', { name: 'Import document', exact: true }).click()
    const imported = await p.evaluate(() => ({ doc: window.bento.doc, depth: window.bento.store.undoDepth, backend: window.bentoo.runtime }))
    ok(imported.doc.docId === before.id && imported.doc.collab.key === 'preserved-key' && imported.doc.revisions[0].id === 'prior-version', 'import retains live document identity, sharing and prior history')
    ok(imported.depth === before.depth + 1, 'the entire import creates exactly one undo step')
    ok(imported.doc.title === EXPECTED.title && imported.doc.body.some(b => b.kind === 'h2' && b.text === EXPECTED.heading), 'imported title and semantic heading reach the real model')
    ok(imported.doc.body.filter(b => b.kind === 'cell').length === 4 && Object.values(imported.doc.footnotes).includes(EXPECTED.note), 'table cells and multiline footnote text reach the editor')
    ok(await p.locator('#paper table').count() > 0 && await p.locator('#paper img[src^="data:image/png"]').count() > 0, 'table and embedded picture render offline')
    const blue = p.locator('#paper .t-font[data-color="#123ABC"]').first()
    ok(await blue.evaluate(n => getComputedStyle(n).color === 'rgb(18, 58, 188)' && n.textContent === 'Bold'), 'imported inline color actually renders on the correct UTF-16 text range')
    ok(imported.backend.app === 'type' && imported.backend.backend === 'rust-wasm', 'DOCX import retains the isolated type WASM backend')
    await p.locator('#undo').click()
    ok(await p.evaluate(before => JSON.stringify(window.bento.doc) === before, before.doc), 'one Undo restores the exact original document')
    await p.locator('#redo').click()
    ok(await p.evaluate(() => window.bento.doc.body.some(b => b.text === 'before image')), 'Redo restores the imported body')
    await blue.click(); await p.keyboard.press('End'); await p.keyboard.type('!')
    ok(await p.evaluate(() => window.bento.doc.body.some(b => b.marks?.some(m => m.color === '#123ABC' && b.text.slice(m.from, m.to) === 'Bold'))), 'normal editing does not strip the imported run color')
    await p.locator('#save').click(); await p.waitForFunction(() => window.docxWrites.length === 1)
    const html = await p.evaluate(() => window.docxWrites[0])
    const body = JSON.parse(/<script\b[^>]*id="bento-doc"[^>]*>([\s\S]*?)<\/script>/i.exec(html)[1])
    ok(body.format === (encrypted ? 'bento/enc' : 'bento/type'), 'the imported file uses the existing plain/encrypted save format')
    if (encrypted) ok(!html.includes(EXPECTED.heading) && !html.includes('Previous private draft') && !html.includes('data-bento-preview'), 'protected import saves no plaintext text/history/preview')
    const saved = join(dir, encrypted ? 'protected.bento.html' : 'plain.bento.html'); writeFileSync(saved, html)
    const reopened = await open(pathToFileURL(saved).href)
    if (encrypted) { ok(await reopened.page.title() === 'bentoo/type', 'protected imported file reopens at a neutral password gate'); await unlock(reopened.page) }
    ok(await reopened.page.evaluate(id => window.bento.doc.docId === id && window.bento.doc.body.some(b => b.kind === 'image') && window.bento.doc.body.some(b => b.marks?.some(m => m.color === '#123ABC')), before.id), 'saved file reopens with original identity, embedded image and text color')
    ok(state.errors.length === 0 && reopened.errors.length === 0, 'import, undo, edit, save and reopen produce no page errors')
    ok(!state.requests.some(url => /network\.invalid|example\.invalid/.test(url)), 'DOCX relationships and pictures never trigger a network request')
  }
  const state = await open(), p = state.page
  for (const [name, data, text] of [
    ['malformed', new Uint8Array([1, 2, 3]), 'This Word file could not be read.'],
    ['encrypted', new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0, 0]), 'This Word file is encrypted'],
    ['oversize', declaredSize(bytes, 9 * 1024 * 1024), 'This Word file exceeds the import limits'],
    ['unsupported', await makeDocxFixture({ body: '<w:altChunk r:id="chunk"/>' }), 'This Word file contains only unsupported content'],
  ]) {
    const path = join(dir, name + '.docx'); writeFileSync(path, data)
    const before = await p.evaluate(() => JSON.stringify({ doc: window.bento.doc, depth: window.bento.store.undoDepth }))
    await choose(p, path); await p.getByRole('alert').filter({ hasText: text }).waitFor()
    ok(await p.evaluate(before => JSON.stringify({ doc: window.bento.doc, depth: window.bento.store.undoDepth }) === before, before), name + ' input leaves document and undo history untouched')
    await p.getByRole('button', { name: 'Close', exact: true }).click()
  }
  await choose(p); await ready(p); await p.getByRole('button', { name: 'Cancel', exact: true }).click()
  ok(await p.evaluate(() => !window.bento.doc.body.some(b => b.text === 'before image')), 'cancelling the review imports nothing')
  await choose(p); await ready(p)
  await p.evaluate(() => window.bento.store.commit(d => { d.title = 'Changed while reviewing' }))
  await p.getByRole('button', { name: 'Import document', exact: true }).click()
  ok(await p.getByRole('alert').filter({ hasText: 'The open document changed during import.' }).count() && await p.evaluate(() => window.bento.doc.title === 'Changed while reviewing'), 'a concurrent document change cannot be overwritten by a stale import')
  await p.getByRole('button', { name: 'Cancel', exact: true }).click()
  await choose(p, fileURLToPath(new URL('./fixtures/type-docx-python.docx', import.meta.url))); await ready(p)
  await p.getByRole('button', { name: 'Import document', exact: true }).click()
  ok(await p.evaluate(() => window.bento.doc.title === 'python-docx independent source' && window.bento.doc.body.some(b => b.kind === 'h1') && window.bento.doc.body.some(b => b.kind === 'image')), 'an independently produced compressed python-docx file imports in the real browser')
  const blank = join(dir, 'blank.docx'); writeFileSync(blank, await makeDocxFixture({ body: paragraph('') }))
  await choose(p, blank); await ready(p); await p.getByRole('button', { name: 'Import document', exact: true }).click()
  ok(await p.evaluate(() => window.bento.doc.body.length === 1 && window.bento.doc.body[0].text === ''), 'a legitimate blank DOCX can be deliberately imported')
  await p.locator('#undo').click()
  ok(await p.evaluate(() => window.bento.doc.title === 'python-docx independent source'), 'blank import remains undoable')
  await p.evaluate(() => { window.bento.store.doc.readonly = true })
  await about(p)
  ok(await p.getByRole('button', { name: 'Import Word (.docx)…', exact: true }).isDisabled(), 'read-only documents cannot open the importer')
  await p.getByRole('button', { name: 'Close', exact: true }).click()
  await p.evaluate(() => { window.bento.store.doc.readonly = false; window.bento.store.commit(d => { d.collab = { role: 'reader', room: 'offline', key: 'read-key', on: false, v: 2 } }, { system: true }) })
  await about(p)
  ok(await p.getByRole('button', { name: 'Import Word (.docx)…', exact: true }).isDisabled(), 'receive-only capabilities cannot open the importer')
  console.log(`\n${checks}/${checks} offline type DOCX browser checks passed`)
} finally {
  for (const context of contexts) await context.close()
  await browser.close()
  const target = resolve(dir)
  assert(dirname(target) === resolve(tmpdir()) && basename(target).startsWith('bentoo-docx-browser-'))
  rmSync(target, { recursive: true, force: true })
}
