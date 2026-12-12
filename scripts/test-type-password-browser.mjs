// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Drive the actual offline file. The FSA stub captures the bytes the real Save
// writes; encrypted fixtures are those bytes, reopened in a fresh context.
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, dirname, basename, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { scanIndexedDB } from './lib/sealed-boot.mjs'
import { encodeDocBody, setEncryptionPassword } from '../kernel/src/save.ts'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const shellUrl = new URL('../type/dist-single/Bento_Type.bento.html', import.meta.url).href
const shell = readFileSync(new URL(shellUrl), 'utf8')
const dir = mkdtempSync(join(tmpdir(), 'bentoo-type-password-'))
const marker = 'private-type-body-7924', title = 'private-type-title-4482', other = 'other-document-8301'
const password = 'first-🔒-秘密', replacement = 'second-🔑-Été'
let checks = 0
function ok(value, message) { assert(value, message); checks++; console.log('  ok    ' + message) }
const bodyOf = html => JSON.parse(/<script\b[^>]*id="bento-doc"[^>]*>([\s\S]*?)<\/script>/i.exec(html)[1])
function fixture(name, html) { const path = join(dir, name + '.bento.html'); writeFileSync(path, html); return pathToFileURL(path).href }
function withDoc(doc) { return shell.replace(/(<script\b[^>]*id="bento-doc"[^>]*>)[\s\S]*?(<\/script>)/i, (_m, a, b) => a + JSON.stringify(doc).replace(/</g, '\\u003c') + b) }
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const contexts = []
async function open(url = shellUrl, fsa = true) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, acceptDownloads: true })
  contexts.push(context)
  await context.route(/^https?:/, r => r.abort())
  await context.addInitScript(fsa => {
    window.testWrites = []; window.testPickers = []; window.testCancel = false
    window.testBlockFile = false; window.testFileReleases = []; window.testActiveFiles = 0; window.testMaxActiveFiles = 0
    if (!fsa) { window.showSaveFilePicker = undefined; return }
    let held = ''
    let pick = 0
    window.showSaveFilePicker = async opts => {
      window.testPickers.push(opts)
      if (window.testCancel) throw new DOMException('cancelled', 'AbortError')
      const id = ++pick
      return { name: `test-${id}.bento.html`, async createWritable() { return {
        async write(blob) {
          window.testActiveFiles++; window.testMaxActiveFiles = Math.max(window.testMaxActiveFiles, window.testActiveFiles)
          held = await blob.text(); window.testWrites.push({ id, html: held })
          if (window.testBlockFile) await new Promise(resolve => window.testFileReleases.push(resolve))
        }, async close() { window.testActiveFiles-- },
      } }, async getFile() { return { text: async () => held, lastModified: 1, size: held.length } } }
    }
  }, fsa)
  const page = await context.newPage(), errors = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('dialog', d => d.accept())
  await page.goto(url)
  await page.waitForFunction(() => window.bento?.doc || window.bento?.locked || window.bento?.refused)
  return { context, page, errors }
}
async function about(page) { await page.locator('#mark').click(); await page.getByRole('dialog', { name: 'About this document', exact: true }).waitFor() }
async function passwordUI(page, change = false) {
  await about(page)
  await page.getByRole('button', { name: change ? 'Change or remove password…' : 'Protect with a password…', exact: true }).click()
  await page.locator('.bkd-card').waitFor()
}
async function setPassword(page, pass, changing = false) {
  await passwordUI(page, changing)
  await page.getByLabel('New password', { exact: true }).fill(pass)
  await page.getByLabel('Repeat the password', { exact: true }).fill(pass)
  await page.getByRole('button', { name: changing ? 'Change password' : 'Set password', exact: true }).click()
  await page.locator('.bkd-card').waitFor({ state: 'detached' })
}
async function unlock(page, pass) {
  await page.getByLabel('Password', { exact: true }).fill(pass)
  await page.getByRole('button', { name: 'Unlock', exact: true }).click()
}
async function save(page, copy = false) {
  const count = await page.evaluate(() => window.testWrites.length)
  await page.evaluate(copy => window.bento.save(copy), copy)
  await page.waitForFunction(n => window.testWrites.length > n, count)
  return page.evaluate(() => window.testWrites.at(-1))
}
try {
  const main = await open(), p = main.page
  ok(await p.evaluate(() => window.bentoo.runtime.app === 'type' && window.bentoo.runtime.backend === 'rust-wasm'), 'plain file still uses its own type WASM')
  const docId = await p.evaluate(() => window.bento.doc.docId)
  await p.locator('#doctitle').fill(title)
  await p.locator('#doctitle').press('Tab')
  const paragraph = p.locator('#paper [data-kind=para]').first()
  await paragraph.click(); await p.keyboard.press('End'); await p.keyboard.type(' ' + marker)
  await p.waitForTimeout(3500)
  ok((await scanIndexedDB(p, marker)).length > 0, 'unprotected control really writes recovery/version text')
  await p.evaluate(async other => {
    const db = await new Promise((res, rej) => { const r = indexedDB.open('bento-type-autosave'); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error) })
    await new Promise((res, rej) => { const tx = db.transaction('recovery', 'readwrite'); tx.objectStore('recovery').put({ docId: 'other-doc', at: Date.now(), title: other, json: other }); tx.oncomplete = res; tx.onerror = () => rej(tx.error) }); db.close()
  }, other)
  const depth = await p.evaluate(() => window.bento.store.undoDepth)
  await passwordUI(p)
  await p.getByRole('button', { name: 'Set password', exact: true }).click()
  ok(await p.getByRole('alert').filter({ hasText: 'Enter a password.' }).count(), 'empty password is rejected')
  await p.getByLabel('New password', { exact: true }).fill(password)
  await p.getByLabel('Repeat the password', { exact: true }).fill('mismatch')
  await p.getByRole('button', { name: 'Set password', exact: true }).click()
  ok(await p.getByRole('alert').filter({ hasText: 'The two passwords do not match.' }).count(), 'different repeated password is rejected')
  await p.getByLabel('Repeat the password', { exact: true }).fill(password)
  await p.getByRole('button', { name: 'Set password', exact: true }).click()
  await p.waitForTimeout(300)
  ok(await p.title() === 'bentoo/type', 'setting a password immediately makes the tab title neutral')
  ok(await p.evaluate(d => window.bento.store.undoDepth === d, depth), 'password change does not alter document undo history')
  ok((await scanIndexedDB(p, marker)).length === 0, 'setting password purges prior recovery and versions')
  ok((await scanIndexedDB(p, other)).length > 0, 'purge leaves another document intact')
  ok(await p.evaluate(() => { try { window.bento.serialize(); return false } catch { return true } }), 'plaintext scripting serialization refuses a protected document')
  await about(p)
  ok(await p.getByRole('button', { name: 'Copy document JSON', exact: true }).isDisabled(), 'plaintext JSON clipboard export is off while protected')
  ok(await p.getByRole('button', { name: 'Version history…', exact: true }).isDisabled(), 'protected document offers no plaintext version-history command')
  await p.locator('.t-overlay').last().getByRole('button', { name: 'Close', exact: true }).click()
  await p.evaluate(() => { window.testCancel = true })
  await p.evaluate(() => window.bento.save())
  ok(await p.locator('#save .t-lbl').textContent() === 'Save', 'cancelled save keeps password change unsaved')
  await p.evaluate(() => { window.testCancel = false })
  const first = await save(p)
  const env = bodyOf(first.html)
  ok(env.format === 'bento/enc' && env.it >= 600000, 'real Save writes the standard encrypted envelope')
  ok(!first.html.includes(marker) && !first.html.includes(title) && !first.html.includes('data-bento-preview') && !first.html.includes(password), 'encrypted saved file contains no title/body/password/preview plaintext')
  ok((await p.evaluate(() => window.testPickers.at(-1).suggestedName)) === 'Bento_Type.bento.html', 'in-place save keeps the existing neutral filename')
  const sealedUrl = fixture('encrypted', first.html)
  const locked = await open(sealedUrl), q = locked.page
  ok(await q.evaluate(() => window.bento.locked === true && !window.bento.doc) && await q.title() === 'bentoo/type', 'reopened file publishes one locked gate with neutral title and no document')
  ok(await q.locator('.t-password-gate').count() === 1 && await q.locator('#paper').count() === 0, 'compressed loader mounts one gate and no editor behind it')
  await unlock(q, 'wrong password')
  await q.getByRole('alert').filter({ hasText: 'That password did not open this document.' }).waitFor()
  ok(await q.evaluate(() => !window.bento.doc), 'wrong password reveals no document')
  await unlock(q, password); await q.waitForFunction(() => window.bento?.doc)
  ok(await q.evaluate(({ docId, marker }) => window.bento.doc.docId === docId && JSON.stringify(window.bento.doc).includes(marker), { docId, marker }), 'correct Unicode password restores content and original docId')
  ok(await q.title() === 'bentoo/type', 'unlocked protected tab remains neutral')
  const secondWrite = await save(q)
  ok(bodyOf(secondWrite.html).format === 'bento/enc', 'unlocked file keeps encrypting later saves')
  await q.locator('#doctitle').fill(title + ' edited')
  await q.locator('#doctitle').press('Tab'); await q.waitForTimeout(3300)
  ok((await scanIndexedDB(q, title)).length === 0, 'edits after unlock do not write plaintext recovery/version records')
  await setPassword(p, replacement, true)
  const changed = await save(p, true)
  ok(changed.id !== first.id && await p.locator('#save .t-lbl').textContent() === 'Save', 'Save a copy uses a new handle and leaves the original dirty')
  ok(await p.evaluate(id => window.bento.doc.docId === id, docId), 'Save a copy preserves open document identity')
  const held = await save(p)
  ok(held.id === first.id, 'save after a copy still targets the original handle')
  const changedOpen = await open(fixture('changed', changed.html))
  await unlock(changedOpen.page, password)
  await changedOpen.page.getByRole('alert').filter({ hasText: 'That password did not open this document.' }).waitFor()
  ok(await changedOpen.page.evaluate(() => !window.bento.doc), 'old password does not open the newly saved copy')
  await unlock(changedOpen.page, replacement); await changedOpen.page.waitForFunction(() => window.bento?.doc)
  ok(await changedOpen.page.evaluate(id => window.bento.doc.docId === id, docId), 'new password opens the saved copy without changing docId')
  await passwordUI(p, true)
  await p.getByRole('button', { name: 'Remove password…', exact: true }).click()
  await p.getByRole('button', { name: 'Cancel', exact: true }).click()
  ok(await p.evaluate(() => { try { window.bento.serialize(); return false } catch { return true } }), 'cancelling removal keeps encryption active')
  await passwordUI(p, true)
  await p.getByRole('button', { name: 'Remove password…', exact: true }).click()
  await p.getByRole('button', { name: 'Remove password', exact: true }).click()
  ok((await p.title()).includes(title), 'removing password restores the document tab title')
  const plain = await save(p)
  ok(bodyOf(plain.html).format === 'bento/type' && bodyOf(plain.html).docId === docId, 'removal writes a plain document with unchanged identity')
  const plainOpen = await open(fixture('removed', plain.html))
  ok(await plainOpen.page.evaluate(() => !!window.bento.doc && !window.bento.locked), 'plain file reopens directly after password removal')
  const download = await open(sealedUrl, false)
  await unlock(download.page, password); await download.page.waitForFunction(() => window.bento?.doc)
  const gotDownload = download.page.waitForEvent('download')
  await download.page.locator('#save').click()
  const file = await gotDownload
  ok(file.suggestedFilename() === 'bentoo_type.bento.html', 'download fallback uses neutral filename')
  const downloaded = readFileSync(await file.path(), 'utf8')
  ok(bodyOf(downloaded).format === 'bento/enc' && !downloaded.includes(marker), 'download fallback stays encrypted')
  const original = await q.evaluate(() => JSON.parse(JSON.stringify(window.bento.doc)))
  for (const [mode, doc] of [
    ['readonly', { ...original, readonly: true }],
    ['receive-only', { ...original, readonly: true, collab: { v: 2, on: false, room: 'offline-reader', key: 'offline-key', role: 'reader' } }],
  ]) {
    setEncryptionPassword(password)
    const sealedMode = JSON.parse(await encodeDocBody(doc))
    setEncryptionPassword(null)
    const source = await open(fixture(mode, withDoc(sealedMode)))
    await unlock(source.page, password); await source.page.waitForFunction(() => window.bento?.doc)
    await about(source.page)
    ok(await source.page.getByRole('button', { name: 'Change or remove password…', exact: true }).isDisabled(), mode + ' copy cannot change password protection')
    ok(await source.page.evaluate(({ docId, mode }) => window.bento.doc.docId === docId && window.bento.doc.readonly && (mode !== 'receive-only' || window.bento.store.locked), { docId, mode }), mode + ' mode and identity are retained')
    await source.page.locator('.t-overlay').getByRole('button', { name: 'Close', exact: true }).click()
    await source.page.evaluate(() => { window.bento.store.doc.readonly = false })
    // A receiving capability remains read-only even without the presentation flag.
    if (mode === 'receive-only') { await about(source.page); ok(await source.page.getByRole('button', { name: 'Change or remove password…', exact: true }).isDisabled(), 'receive-only capability alone blocks password changes') }
  }
  // Hold an autosave before it reaches IndexedDB. It began while unprotected,
  // then lands after protection is set: deletion must wait for that write.
  const race = await open(), r = race.page
  await r.evaluate(() => {
    window.testRecoveryReleases = []
    const originalPut = IDBObjectStore.prototype.put
    IDBObjectStore.prototype.put = function(value, ...args) {
      if (this.name !== 'recovery' || !String(value.title).includes('delayed-private-0921')) return originalPut.call(this, value, ...args)
      const db = this.transaction.db, name = this.name, fake = { result: undefined, onsuccess: null, onerror: null }
      window.testRecoveryReleases.push(() => {
        const tx = db.transaction(name, 'readwrite'), req = originalPut.call(tx.objectStore(name), value, ...args)
        req.onsuccess = () => { fake.result = req.result; fake.onsuccess?.() }
        req.onerror = () => fake.onerror?.()
      })
      return fake
    }
  })
  await r.locator('#doctitle').fill('delayed-private-0921')
  await r.locator('#doctitle').press('Tab')
  await r.waitForFunction(() => window.testRecoveryReleases.length === 1)
  await setPassword(r, password)
  ok(await r.title() === 'bentoo/type', 'password becomes active while an older recovery write is pending')
  await r.evaluate(() => window.testRecoveryReleases.shift()())
  await r.waitForTimeout(400)
  ok((await scanIndexedDB(r, 'delayed-private-0921')).length === 0, 'late pre-protection autosave cannot restore plaintext after the purge')
  const inFlight = await open(), f = inFlight.page
  await f.locator('#doctitle').fill('in-flight-protection-5723'); await f.locator('#doctitle').press('Tab')
  await f.evaluate(() => { window.testBlockFile = true; window.testFirstSave = window.bento.save() })
  await f.waitForFunction(() => window.testFileReleases.length === 1)
  await setPassword(f, password)
  await f.evaluate(() => { window.testSecondSave = window.bento.save() })
  ok(await f.evaluate(() => window.testWrites.length === 1), 'new protected save waits behind an earlier plaintext save')
  await f.evaluate(async () => { window.testFileReleases.shift()(); await window.testFirstSave })
  await f.waitForFunction(() => window.testFileReleases.length === 1 && window.testWrites.length === 2)
  ok(await f.locator('#save .t-lbl').textContent() === 'Save', 'an older save cannot acknowledge a password change made during its write')
  ok(await f.evaluate(() => window.testMaxActiveFiles === 1), 'writes to the file do not overlap')
  const revisions = await f.evaluate(() => window.testWrites.map(w => w.html))
  ok(bodyOf(revisions[0]).format === 'bento/type' && bodyOf(revisions[1]).format === 'bento/enc', 'queued saves finish with the current protected format')
  await f.evaluate(async () => { window.testBlockFile = false; window.testFileReleases.shift()(); await window.testSecondSave })
  ok(await f.locator('#save .t-lbl').textContent() === 'Saved', 'only the current protected revision is acknowledged as saved')
  for (const state of [main, locked, changedOpen, plainOpen, download, race, inFlight]) ok(state.errors.length === 0, 'no page errors in offline edit/unlock/save mode')
  console.log(`\n${checks}/${checks} type password browser checks passed`)
} finally {
  try { for (const context of contexts) await context.close(); await browser.close() }
  finally {
    const target = resolve(dir)
    if (dirname(target) !== resolve(tmpdir()) || !basename(target).startsWith('bentoo-type-password-')) throw new Error('unexpected test directory')
    rmSync(target, { recursive: true, force: true })
  }
}
