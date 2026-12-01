// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The real converter page, CSP included, must make a useful Word output with
// every network request refused. No unpublished type shell is requested.
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve, dirname, basename } from 'node:path'
import { makeDocxFixture, EXPECTED } from '../fixtures/type-docx.mjs'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const dir = mkdtempSync(join(tmpdir(), 'bentoo-docx-converter-')), source = join(dir, 'word.docx')
writeFileSync(source, await makeDocxFixture())
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
try {
  const page = await browser.newPage({ acceptDownloads: true }), requests = [], errors = []
  await page.route(/^https?:/, route => { requests.push(route.request().url()); return route.abort() })
  page.on('pageerror', error => errors.push(error.message))
  await page.goto(new URL('../.cache/convert-docx/index.html', import.meta.url).href)
  await page.locator('#file').setInputFiles(source)
  const option = page.locator('input[name=to][value="docx-to-type-json"]')
  await option.waitFor(); assert(await option.isChecked())
  await page.locator('#convert').click(); await page.locator('#download').waitFor()
  assert((await page.locator('#result').textContent()).includes('No document or image was uploaded or fetched.'))
  assert((await page.locator('#result').textContent()).includes('Replace from JSON'))
  assert((await page.locator('#result .report').textContent()).includes('separate in-flow image blocks'))
  const output = page.waitForEvent('download'); await page.locator('#download').click(); const download = await output
  assert.equal(download.suggestedFilename(), 'word.type.json')
  const doc = JSON.parse(readFileSync(await download.path(), 'utf8'))
  assert.equal(doc.format, 'bento/type'); assert.equal(doc.title, EXPECTED.title)
  assert(doc.body.some(b => b.kind === 'cell') && doc.body.some(b => b.kind === 'image'))
  assert.deepEqual(requests, []); assert.deepEqual(errors, [])
  console.log('DOCX converter page: real file chooser, offline type JSON download, fidelity report and useful instructions pass; zero requests/errors')
} finally {
  await browser.close()
  const target = resolve(dir)
  assert(dirname(target) === resolve(tmpdir()) && basename(target).startsWith('bentoo-docx-converter-'))
  rmSync(target, { recursive: true, force: true })
}
