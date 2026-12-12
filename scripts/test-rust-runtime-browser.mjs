#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The real single-file editor, not an isolated wasm fixture: edit, Rust undo,
// JSON import, save/reopen, English first run and a persisted second language.
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const work = mkdtempSync(join(tmpdir(), 'bentoo-runtime-'))
try {
  const context = await browser.newContext({ locale: 'zh-CN', viewport: { width: 1440, height: 1000 } })
  const errors = [], wasmRequests = []
  await context.route(/^https?:/, (route) => {
    if (/\.wasm(?:[?#]|$)/.test(route.request().url())) wasmRequests.push(route.request().url())
    return route.abort()
  })
  const page = await context.newPage()
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(pathToFileURL(join(root, 'slides/dist-single/bentoo_slides.bento.html')).href)
  await page.waitForFunction(() => window.bentoo?.doc)
  assert(await page.evaluate(() => window.bentoo === window.bento), 'new and legacy APIs address the same editor')
  const opened = await page.evaluate(() => ({ id: window.bentoo.doc.docId, title: window.bentoo.doc.title, locale: window.bentoo.i18n.locale(), runtime: window.bentoo.runtime }))
  assert.equal(opened.locale, 'en', 'fresh Chinese browser defaults to English')
  assert.equal(opened.runtime.backend, 'rust-wasm')
  assert.equal(opened.runtime.document.backend, 'rust-wasm', 'the document history actually uses Rust')
  assert((await page.title()).includes('bentoo/slides'))
  const title = page.locator('.ed-title')
  await title.fill('Rust 🦀 中文')
  await title.press('Tab')
  await page.waitForFunction(() => window.bentoo.doc.title === 'Rust 🦀 中文')
  await page.evaluate(() => window.bentoo.undo())
  assert.equal(await page.evaluate(() => window.bentoo.doc.title), opened.title)
  await page.evaluate(() => window.bentoo.redo())
  assert.equal(await page.evaluate(() => window.bentoo.doc.title), 'Rust 🦀 中文')
  const imported = await page.evaluate(() => {
    const doc = window.bentoo.read()
    doc.title = 'Imported 😀'
    const result = window.bentoo.loadDoc(JSON.stringify(doc))
    return { ok: !!result, id: window.bentoo.doc.docId, title: window.bentoo.doc.title }
  })
  assert.deepEqual(imported, { ok: true, id: opened.id, title: 'Imported 😀' })
  const saved = await page.evaluate(() => window.bentoo.serialize())
  assert.equal((saved.match(/id="bento-doc"/g) || []).length, 1)
  assert(saved.includes('bento/lzma-b91'), 'saving keeps the embedded compressed runtime')
  const savedPath = join(work, 'saved.bento.html')
  writeFileSync(savedPath, saved)
  assert.equal(readFileSync(savedPath, 'utf8'), saved)
  await page.goto(pathToFileURL(savedPath).href)
  await page.waitForFunction(() => window.bentoo?.doc)
  assert.equal(await page.evaluate(() => window.bentoo.doc.title), 'Imported 😀')
  assert.equal(await page.evaluate(() => window.bentoo.doc.docId), opened.id)
  assert.equal(await page.evaluate(() => window.bentoo.runtime.document.backend), 'rust-wasm')
  await page.evaluate(() => window.bentoo.i18n.setLocale('zh-Hans'))
  await page.reload()
  await page.waitForFunction(() => window.bentoo?.doc)
  assert.equal(await page.evaluate(() => window.bentoo.i18n.locale()), 'zh-Hans')
  assert.equal(await page.evaluate(() => window.bentoo.i18n.t('Save')), '保存')
  const localizedControls = await page.locator('[title], [aria-label]').evaluateAll((nodes) => nodes.map((node) => `${node.getAttribute('title') ?? ''} ${node.getAttribute('aria-label') ?? ''}`))
  assert(localizedControls.some((label) => label.includes('保存')), 'the rendered editor also uses the selected language')
  await page.waitForFunction(() => !document.getElementById('bento-splash'))
  await page.screenshot({ path: join(root, 'scripts/.cache/bentoo-runtime.png') })
  await page.evaluate(() => window.bentoo.i18n.setLocale('en'))
  await page.reload()
  await page.waitForFunction(() => window.bentoo?.doc)
  assert.equal(await page.evaluate(() => window.bentoo.i18n.locale()), 'en')
  assert.deepEqual(errors, [])
  assert.deepEqual(wasmRequests, [], 'WASM is embedded; no model or module downloads are needed')
  await context.close()
  console.log('bentoo/slides: real Rust history, JSON import, offline save/reopen, English default and persisted Chinese passed')
} finally {
  await browser.close()
  if (dirname(work) !== resolve(tmpdir()) || !basename(work).startsWith('bentoo-runtime-')) throw new Error('unexpected test directory')
  rmSync(work, { recursive: true, force: true })
}
