#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Download the real PNG from the offline packaged editor, then decode its
// pixels. No screenshots, mocked exporters, network or PNG library required.
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { apiLogger, guardBrowser } from './lib/browser-guard.mjs'

const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true, logger: apiLogger })
const guard = guardBrowser(browser, { rig: 'draw PNG export' })
const shell = process.env.DRAW_SHELL || new URL('../draw/dist-single/Bento_Draw.bento.html', import.meta.url).href
const originalHtml = readFileSync(fileURLToPath(shell), 'utf8')
const scratch = mkdtempSync(join(tmpdir(), 'bentoo-draw-png-'))
const sessions = []
let downloads = 0

async function fresh(url = shell) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, locale: 'zh-CN', acceptDownloads: true })
  const requests = [], errors = []
  await context.route(/^https?:/, route => route.abort())
  await context.routeWebSocket(/.*/, socket => { requests.push(socket.url()); socket.close() })
  context.on('request', request => { if (!/^(file|data|blob):/.test(request.url())) requests.push(request.url()) })
  const page = await context.newPage()
  page.on('pageerror', error => errors.push(error.message))
  page.on('download', () => downloads++)
  await page.goto(url)
  await page.waitForFunction(() => window.bento?.doc || window.bento?.locked || window.bento?.refused)
  const session = { page, context, requests, errors }
  sessions.push(session)
  return page
}

async function more(page) { await page.getByRole('button', { name: 'More', exact: true }).click() }
async function openPage(page, id) {
  await page.evaluate(id => { window.bento.store.openPage(id); window.bento.canvas.setCamera({ x: 100000, y: 100000, z: 0.4 }) }, id)
}
const snapshot = page => page.evaluate(() => ({ json: window.bento.serialize(), revision: window.bento.store.revision, dirty: window.bento.store.dirty, page: window.bento.store.pageId, selection: [...window.bento.store.selection] }))

async function pixels(page, bytes) {
  assert.deepEqual([...bytes.subarray(0, 8)], [137, 80, 78, 71, 13, 10, 26, 10], 'download has the PNG signature')
  assert.equal(bytes.toString('ascii', 12, 16), 'IHDR')
  const dimensions = { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) }
  const stats = await page.evaluate(async base64 => {
    const image = new Image()
    await new Promise((resolve, reject) => { image.onload = resolve; image.onerror = reject; image.src = `data:image/png;base64,${base64}` })
    const canvas = document.createElement('canvas')
    canvas.width = image.naturalWidth; canvas.height = image.naturalHeight
    const ctx = canvas.getContext('2d')
    ctx.drawImage(image, 0, 0)
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data
    const colors = { orange: 0, blue: 0, green: 0, red: 0, dark: 0, opaque: 0, background: 0 }
    for (let i = 0; i < data.length; i += 4) {
      const [r, g, b, a] = data.subarray(i, i + 4)
      if (!a) continue
      colors.opaque++
      if (r === 240 && g === 96 && b === 64) colors.orange++
      if (b > 180 && b > r + 80 && b > g + 45 && g > 100) colors.blue++
      if (r === 0 && g === 128 && b === 0) colors.green++
      if (r === 224 && g === 0 && b === 0) colors.red++
      if (r < 80 && g < 80 && b < 80) colors.dark++
      if (r === 240 && g === 244 && b === 255) colors.background++
    }
    return { ...colors, corner: [...data.subarray(0, 4)] }
  }, bytes.toString('base64'))
  return { ...dimensions, ...stats }
}

async function exportPng(page, selection = false) {
  const before = await snapshot(page)
  const expected = await page.evaluate(selection => {
    const svg = new DOMParser().parseFromString(window.bento.exportSvg(selection), 'image/svg+xml').documentElement
    return { width: Math.ceil(Number(svg.getAttribute('width'))), height: Math.ceil(Number(svg.getAttribute('height'))), viewBox: svg.getAttribute('viewBox').split(' ').map(Number) }
  }, selection)
  const pending = page.waitForEvent('download', { timeout: 15000 })
  await more(page)
  await page.getByRole('menuitem', { name: selection ? 'Export selection as PNG' : 'Export page as PNG', exact: true }).click()
  const download = await pending
  assert.equal(download.suggestedFilename(), 'PNG cases.png')
  const bytes = readFileSync(await download.path())
  const result = await pixels(page, bytes)
  assert.deepEqual({ width: result.width, height: result.height }, { width: expected.width, height: expected.height }, 'PNG uses the complete SVG bounds and padding')
  assert.deepEqual(await snapshot(page), before, 'export changes neither document, revision, dirty state, page nor selection')
  return { ...result, viewBox: expected.viewBox }
}

const drawing = {
  format: 'bento/draw', version: 1, router: 2, docId: 'png-fixture', title: 'PNG cases',
  pages: [
    { id: 'first', name: 'First', shapes: [{ id: 'wrong-page', kind: 'rect', x: 0, y: 0, w: 1600, h: 1000, fill: '#E00000' }] },
    { id: 'current', name: 'Current', bg: '#F0F4FF', shapes: [
      { id: 'left', kind: 'rect', x: -140, y: -60, w: 100, h: 60, fill: '#F06040', text: 'LEFT\n中文', size: 18, bold: true },
      { id: 'right', kind: 'rect', x: 80, y: 40, w: 100, h: 60, rot: 30, opacity: 0.75, dash: 'dashed', fill: '#40A0F0', text: 'RIGHT', size: 18 },
      { id: 'route', kind: 'edge', from: { el: 'left', side: 'right' }, to: { el: 'right', side: 'left' }, route: 'straight', stroke: '#008000', sw: 4, text: 'bridge' },
    ] },
    { id: 'blank', name: 'Blank', shapes: [] },
    { id: 'blank-color', name: 'Blank color', bg: '#123456', shapes: [] },
    { id: 'large', name: 'Too wide', shapes: [{ id: 'large-shape', kind: 'rect', x: 0, y: 0, w: 9000, h: 1 }] },
    { id: 'area', name: 'Too many pixels', shapes: [{ id: 'area-shape', kind: 'rect', x: 0, y: 0, w: 5000, h: 5000 }] },
    { id: 'hostile', name: 'Hostile text', bg: 'url(https://example.invalid/background)', shapes: [
      { id: 'hostile-shape', kind: 'rect', x: 0, y: 0, w: 200, h: 70, fill: 'url(https://example.invalid/image)', text: '"><image href="https://example.invalid/picture">' },
    ] },
  ],
}

try {
  guard.section('active page, negative coordinates, complete drawing and selection')
  const page = await fresh()
  await page.evaluate(doc => window.bento.loadDoc(JSON.stringify(doc)), drawing)
  await openPage(page, 'current')
  await more(page)
  assert.equal(await page.getByRole('menuitem', { name: 'Export selection as PNG', exact: true }).getAttribute('aria-disabled'), 'true')
  await page.keyboard.press('Escape')
  const full = await exportPng(page)
  assert(full.viewBox[0] < 0 && full.viewBox[1] < 0, 'negative coordinates are included')
  assert(full.orange > 500 && full.blue > 500 && full.green > 20 && full.dark > 50, 'both shapes including rotation/opacity, connector and text are rasterized')
  assert.equal(full.red, 0, 'the first page is not exported instead of the active page')
  assert(full.background > 1000)
  assert.deepEqual(full.corner, [240, 244, 255, 255], 'page background covers the padding too')
  await page.evaluate(() => window.bento.select(['left']))
  const selection = await exportPng(page, true)
  assert(selection.width < full.width && selection.height < full.height)
  assert(selection.orange > 500 && selection.blue === 0 && selection.green === 0, 'selection export excludes the other shape and connector')
  guard.progress('active page and selection have correct PNG dimensions and painted content')

  guard.section('blank pages, oversize refusal and rasterization failure')
  await openPage(page, 'blank')
  const empty = await exportPng(page)
  assert.deepEqual([empty.width, empty.height, empty.opaque], [48, 48, 0], 'an empty transparent page remains a valid PNG')
  await openPage(page, 'blank-color')
  const colored = await exportPng(page)
  assert.deepEqual(colored.corner, [18, 52, 86, 255])
  assert.equal(colored.opaque, 48 * 48)
  console.log('PNG blank pages passed')
  for (const id of ['large', 'area']) {
    await openPage(page, id)
    const before = await snapshot(page), count = downloads
    await more(page)
    await page.getByRole('menuitem', { name: 'Export page as PNG', exact: true }).click()
    await page.getByText('This drawing is too large to export as PNG. Export SVG instead.', { exact: true }).waitFor()
    assert.equal(downloads, count, `${id}: oversize export downloads nothing`)
    assert.deepEqual(await snapshot(page), before)
  }
  console.log('PNG pixel limits passed')
  await openPage(page, 'current')
  // Hold a real encode callback to exercise the menu while work is pending;
  // page/selection PNG must not start a second RGBA allocation concurrently.
  await page.evaluate(() => {
    window.__nativeToBlob = HTMLCanvasElement.prototype.toBlob
    HTMLCanvasElement.prototype.toBlob = function(callback, type) {
      window.__finishPng = () => window.__nativeToBlob.call(this, callback, type)
    }
  })
  const pendingDownload = page.waitForEvent('download', { timeout: 15000 })
  await more(page)
  await page.getByRole('menuitem', { name: 'Export page as PNG', exact: true }).click()
  await page.waitForFunction(() => window.__finishPng)
  console.log('PNG encode paused')
  await more(page)
  for (const name of ['Export page as PNG', 'Export selection as PNG']) {
    assert.equal(await page.getByRole('menuitem', { name, exact: true }).getAttribute('aria-disabled'), 'true')
  }
  assert.notEqual(await page.getByRole('menuitem', { name: 'Export page as SVG', exact: true }).getAttribute('aria-disabled'), 'true')
  await page.keyboard.press('Escape')
  await page.evaluate(() => { HTMLCanvasElement.prototype.toBlob = window.__nativeToBlob; window.__finishPng() })
  assert((await pixels(page, readFileSync(await (await pendingDownload).path()))).orange > 500)
  console.log('PNG busy menu passed')
  const beforeFailure = await snapshot(page), count = downloads
  await page.evaluate(() => { window.__nativeToBlob = HTMLCanvasElement.prototype.toBlob; HTMLCanvasElement.prototype.toBlob = function(callback) { callback(null) } })
  await more(page)
  await page.getByRole('menuitem', { name: 'Export page as PNG', exact: true }).click()
  await page.getByText('Could not export PNG.', { exact: true }).waitFor()
  assert.equal(downloads, count)
  assert.deepEqual(await snapshot(page), beforeFailure)
  await page.evaluate(() => { HTMLCanvasElement.prototype.toBlob = window.__nativeToBlob })
  console.log('PNG failure was handled')
  await exportPng(page)
  guard.progress('blank PNGs, both pixel budgets and encoding failure preserve the document')

  guard.section('no external resources, read-only files and password gating')
  await openPage(page, 'hostile')
  assert((await exportPng(page)).opaque > 0)
  const readonly = { ...drawing, version: 99, pages: [drawing.pages[1]] }
  const readonlyHtml = originalHtml.replace(/(<script type="application\/bento\+json" id="bento-doc">)[\s\S]*?(<\/script>)/, (_all, start, end) => start + JSON.stringify(readonly).replaceAll('<', '\\u003c') + end)
  const readonlyPath = join(scratch, 'readonly.bento.html')
  writeFileSync(readonlyPath, readonlyHtml)
  const reader = await fresh(pathToFileURL(readonlyPath).href)
  assert.equal(await reader.evaluate(() => window.bento.store.readOnly), true)
  assert((await exportPng(reader)).orange > 500, 'read-only content can be exported')

  await openPage(page, 'current')
  const password = 'png export test password'
  await more(page)
  await page.getByRole('menuitem', { name: 'Protect with a password…', exact: true }).click()
  await page.getByLabel('New password', { exact: true }).fill(password)
  await page.getByLabel('Repeat the password', { exact: true }).fill(password)
  await page.getByRole('button', { name: 'Set password', exact: true }).click()
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'))
  const protectedHtml = await page.evaluate(() => window.bento.file())
  const protectedPath = join(scratch, 'protected.bento.html')
  writeFileSync(protectedPath, protectedHtml)
  const locked = await fresh(pathToFileURL(protectedPath).href)
  assert.equal(await locked.evaluate(() => window.bento.locked), true)
  assert.equal(await locked.evaluate(() => typeof window.bento.exportPng), 'undefined', 'locked content has no PNG export API')
  assert.equal(await locked.getByRole('menuitem', { name: 'Export page as PNG', exact: true }).count(), 0)
  await locked.locator('input[type="password"]').fill(password)
  await locked.keyboard.press('Enter')
  await locked.waitForFunction(() => window.bento?.doc)
  await openPage(locked, 'current')
  assert((await exportPng(locked)).blue > 500, 'PNG export becomes available only after successful unlock')
  for (const session of sessions) {
    assert.deepEqual(session.requests, [], 'export made no external image/font/network requests')
    assert.deepEqual(session.errors, [], 'no uncaught browser errors')
  }
  console.log(`draw PNG: ${downloads} real downloads passed signature, dimensions, pixels, page/selection, limits, failure recovery, read-only and password checks offline`)
} finally {
  await guard.close()
  if (dirname(scratch) !== resolve(tmpdir()) || !basename(scratch).startsWith('bentoo-draw-png-')) throw new Error('unexpected PNG test scratch path')
  rmSync(scratch, { recursive: true, force: true })
}
