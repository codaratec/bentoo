#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Actual formula editor/preview/print/save path with real CSS and offline fonts.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { renderMath as original } from '../type/src/math/layout-compat.ts'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const shell = process.env.TYPE_SHELL || new URL('../type/dist-single/Bento_Type.bento.html', import.meta.url).href
let checks = 0
const eq = (a, b, m) => { assert.deepStrictEqual(a, b, m); checks++ }
const ok = (v, m) => { assert.ok(v, m); checks++ }
const examples = ['\\frac{a_i}{\\sqrt{x^2+1}}', '\\sum_{i=1}^{n}\\frac{i}{2}', '\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}', '\\left[\\frac ab\\right]', '\\hat{x}+\\overline y+\\mathbb{R}', '\\unknown{x}']
const changed = '\\frac{x_1}{\\sqrt{a+b}}'
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const errors = [], network = []
function initialize(unavailable) {
  localStorage.setItem('bento-auto-check', 'off'); localStorage.removeItem('bento-lang')
  window.__mathWrites = []
  window.showSaveFilePicker = async () => ({ name: 'math.bento.html', async createWritable() { return { async write(blob) { window.__mathWrites.push(await blob.text()) }, async close() {} } } })
  const probe = window.__mathProbe = { instances: 0, renderCalls: 0, refused: [], lose: false, lost: false }
  if (unavailable) { window.WebAssembly = undefined; return }
  const Original = WebAssembly.Instance
  WebAssembly.Instance = function (...args) {
    const instance = Reflect.construct(Original, args), ex = instance.exports, decoder = new TextDecoder()
    probe.instances++
    return { exports: { ...ex, bentoo_dispatch(ptr, len) {
      const req = JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, ptr, len)))
      if (req.op === 'type.math.render') probe.renderCalls++
      const result = ex.bentoo_dispatch(ptr, len), size = ex.bentoo_result_len()
      const reply = JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, result, size)))
      if (!reply.ok) probe.refused.push({ op: req.op, error: reply.error })
      if (probe.lose && req.op === 'type.math.render') {
        probe.lose = false; probe.lost = true; ex.bentoo_free(result, size)
        throw new Error('test: lost real formula reply')
      }
      return result
    } } }
  }
  Object.setPrototypeOf(WebAssembly.Instance, Original); WebAssembly.Instance.prototype = Original.prototype
}
async function open(context, url = shell) {
  const p = await context.newPage(); p.on('pageerror', e => errors.push(e.message)); p.on('dialog', d => d.accept())
  await p.goto(url); await p.waitForFunction(() => window.bento?.doc)
  return p
}
async function compare(page, selector, src, display) {
  const expected = original(src, { display })
  const result = await page.locator(selector).evaluate((actual, expected) => {
    const probe = document.createElement('span'); probe.className = actual.className
    probe.setAttribute('data-bento-transient','')
    probe.innerHTML = '\u200b' + expected.html
    const canonical = probe.innerHTML
    probe.style.cssText = `position:absolute;visibility:hidden;left:-10000px;width:${actual.getBoundingClientRect().width}px`
    actual.parentElement.appendChild(probe)
    const a = actual.getBoundingClientRect(), b = probe.getBoundingClientRect()
    let at=0;while(at<canonical.length&&actual.innerHTML[at]===canonical[at])at++;
    const result = { sameHtml: actual.innerHTML === canonical, actualHeight: a.height, referenceHeight: b.height, text: actual.textContent, detail: { class: actual.className, at, actual: actual.innerHTML.slice(at,at+180), expected: canonical.slice(at,at+180) } }
    probe.remove(); return result
  }, expected)
  ok(result.sameHtml, `real formula HTML equals frozen typesetter: ${src.slice(0, 40)} ${JSON.stringify(result.detail)}`)
  eq(result.actualHeight, result.referenceHeight, 'real font/CSS formula height equals original markup')
  ok(result.actualHeight > 0 && result.text.length > 0, 'actual formula occupies a visible measured box')
}
try {
  for (const unavailable of [false, true]) {
    const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } })
    await context.route(/^https?:/, route => { network.push(route.request().url()); return route.abort() })
    await context.addInitScript(initialize, unavailable)
    const page = await open(context)
    const identity = await page.evaluate(() => window.bento.doc.docId)
    await page.evaluate(examples => {
      const doc = JSON.parse(JSON.stringify(window.bento.doc))
      doc.title = 'Rust formula browser proof'; doc.footnotes = {}
      const inline = '\\frac{a}{b} + x^2'
      doc.body = [{ id: 'inline', kind: 'para', text: `Inline ${inline} end`, marks: [{ t: 'math', from: 7, to: 7 + inline.length }] }, ...examples.map((text, i) => ({ id: `math-${i}`, kind: 'math', text })), { id: 'after', kind: 'para', text: 'Editable text after formula.' }]
      window.bento.loadDoc(JSON.stringify(doc))
    }, examples)
    await page.evaluate(async () => { await document.fonts.ready })
    for (let i = 0; i < examples.length; i++) await compare(page, `#paper [data-id="math-${i}"] .t-math`, examples[i], true)
    await compare(page, '#paper [data-id="inline"] .t-math', '\\frac{a}{b} + x^2', false)
    eq(await page.evaluate(() => window.__mathProbe.instances), unavailable ? 0 : 1, 'only type WASM is instantiated, or full old-browser compatibility')
    if (!unavailable) ok(await page.evaluate(() => window.__mathProbe.renderCalls >= 7), 'real editor formulas execute Rust combined parse/render')

    await page.evaluate(() => window.bento.editor.setCaret({ id: 'math-0', at: 0 }))
    await page.waitForFunction(src => document.querySelector('.t-mathsrc')?.value === src, examples[0])
    const area = page.locator('.t-mathsrc')
    if (!await area.isVisible()) await page.locator('#props').click()
    await area.fill(changed)
    await compare(page, '.t-mathprev .t-math', changed, true)
    await area.press('Tab')
    await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, changed)
    await compare(page, '#paper [data-id="math-0"] .t-math', changed, true)
    await page.locator('#undo').click()
    await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, examples[0])
    await page.locator('#redo').click()
    await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, changed)
    eq(await page.evaluate(() => window.bento.doc.docId), identity, 'formula edit/undo/redo preserves document identity')

    // Inline editing retains its resolved UTF16 range after focus leaves paper.
    await page.evaluate(() => window.bento.editor.setCaret({ id: 'inline', at: 7 }))
    await page.waitForFunction(() => document.querySelector('.t-mathsrc')?.value === '\\frac{a}{b} + x^2')
    await area.fill('\\sqrt{z}+1')
    await compare(page, '.t-mathprev .t-math', '\\sqrt{z}+1', false)
    await area.press('Tab')
    await page.waitForFunction(() => window.bento.doc.body[0].text === 'Inline \\sqrt{z}+1 end')
    eq(await page.evaluate(() => window.bento.doc.body[0].marks.find(m => m.t === 'math').to), 7 + '\\sqrt{z}+1'.length, 'inline commit updates only its original formula range')
    await page.locator('#undo').click()
    await page.waitForFunction(() => window.bento.doc.body[0].text === 'Inline \\frac{a}{b} + x^2 end')

    // Blurring commits to the resolved old target, never the newly selected text.
    await page.evaluate(() => window.bento.editor.setCaret({ id: 'math-1', at: 0 }))
    await page.waitForFunction(src => document.querySelector('.t-mathsrc')?.value === src, examples[1])
    await area.fill('q^3')
    await page.locator('#paper [data-id="after"]').click()
    await page.waitForFunction(() => document.querySelector('.t-mathsrc').parentElement.hidden)
    eq(await page.evaluate(() => window.bento.doc.body.find(b => b.id === 'math-1').text), 'q^3', 'blur commits to the source target')
    eq(await page.evaluate(() => window.bento.doc.body.find(b => b.id === 'after').text), 'Editable text after formula.', 'selection change cannot redirect the source write')
    await page.locator('#undo').click()
    await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-1').text === src, examples[1])

    for(const mode of ['readonly','reader']) {
      await page.evaluate(mode => { window.bento.editor.setCaret({ id: 'math-0', at: 0 }); window.bento.store.commit(d => { if(mode==='readonly')d.readonly=true;else d.collab = { v: 2, on: false, room: 'offline-reader', key: 'offline-key', role: 'reader' } }, { system: true }); document.dispatchEvent(new Event('selectionchange')) },mode)
      await page.waitForFunction(() => document.querySelector('.t-mathsrc').disabled)
      const readOnly = await page.evaluate(() => {
        const before = JSON.stringify(window.bento.doc), input = document.querySelector('.t-mathsrc')
        input.value = 'blocked'; input.dispatchEvent(new Event('change', { bubbles: true }))
        return JSON.stringify(window.bento.doc) === before
      })
      ok(readOnly, `source textarea cannot write a newly ${mode} document`)
      await page.evaluate(() => { window.bento.store.commit(d => { delete d.collab; delete d.readonly }, { system: true }); window.bento.editor.setCaret({ id: 'math-0', at: 0 }); document.dispatchEvent(new Event('selectionchange')) })
      await page.waitForFunction(src => document.querySelector('.t-mathsrc').value === src && !document.querySelector('.t-mathsrc').disabled, changed)
    }

    // Removing a target during editing invalidates the pending source binding.
    await page.evaluate(() => { window.bento.store.commit(d => d.body.push({ id: 'temporary-math', kind: 'math', text: 'n^2' })); window.bento.editor.render(); window.bento.editor.setCaret({ id: 'temporary-math', at: 0 }) })
    await page.waitForFunction(() => document.querySelector('.t-mathsrc').value === 'n^2')
    await area.fill('pending^4')
    const removed = await page.evaluate(() => {
      window.bento.store.commit(d => { d.body = d.body.filter(b => b.id !== 'temporary-math') }); window.bento.editor.render()
      document.dispatchEvent(new Event('selectionchange'))
      const before = JSON.stringify(window.bento.doc), input = document.querySelector('.t-mathsrc')
      input.dispatchEvent(new Event('change', { bubbles: true }))
      return { hidden: input.parentElement.hidden, unchanged: JSON.stringify(window.bento.doc) === before }
    })
    ok(removed.hidden && removed.unchanged, 'deleted target clears the panel and a late change writes nothing')

    const printed = await page.evaluate(() => window.bento.printHtml())
    ok(printed.includes(original('\\frac{a}{b} + x^2', { display: false }).html), 'existing inline print export uses the exact same Rust typesetter')
    ok(printed.includes(original(changed, { display: true }).html), 'display print exports the exact Rust typeset HTML')
    const printPage = await context.newPage(); await printPage.setContent(printed); await printPage.evaluate(async () => { await document.fonts.ready })
    const printRules = await printPage.evaluate(() => {
      const formula = document.querySelector('[data-id="math-0"] .t-math'), numerator = formula.querySelector('.t-mnum'), matrix = document.querySelector('[data-id="math-2"] .t-mcell')
      const rect=formula.getBoundingClientRect(), block=formula.parentElement, error=document.querySelector('.t-merr')
      return { display:getComputedStyle(formula).display, height:rect.height, numerator:getComputedStyle(numerator).display, rule:parseFloat(getComputedStyle(numerator).borderBottomWidth), cell:getComputedStyle(matrix).display, align:getComputedStyle(block).textAlign, font:getComputedStyle(block).fontSize, error:getComputedStyle(error).color, scripts:document.scripts.length }
    })
    eq(printRules.display,'block','printed display equation has a real centered block box')
    eq(printRules.numerator,'block','print CSS stacks the numerator instead of showing raw inline text')
    ok(printRules.rule>0 && printRules.height>25,'printed fraction rule and radical retain nonzero typeset geometry')
    eq(printRules.cell,'table-cell','print CSS preserves matrix geometry')
    eq(printRules.align,'center','printed display formula keeps editor alignment')
    eq(printRules.font,'18.02px','print formula keeps the editor display font scale')
    eq(printRules.error,'rgb(192, 57, 43)','unsupported print commands remain visible in the error color')
    eq(printRules.scripts,0,'printing renders escaped formula markup without executable scripts')
    await printPage.close()
    if (!unavailable) {
      await page.evaluate(() => { window.__mathProbe.lose = true; window.bento.editor.setCaret({ id: 'math-0', at: 0 }) })
      await page.waitForFunction(src => document.querySelector('.t-mathsrc')?.value === src, changed)
      await area.fill('\\sqrt{x_i}')
      await compare(page, '.t-mathprev .t-math', '\\sqrt{x_i}', true)
      ok(await page.evaluate(() => window.__mathProbe.lost), 'lost result injected after actual Rust execution')
      await area.press('Tab')
      await page.waitForFunction(() => window.bento.doc.body.find(b => b.id === 'math-0').text === '\\sqrt{x_i}')
      await page.locator('#undo').click()
      await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, changed)
      // An excessive unbraced chain is refused by Rust before stack exhaustion.
      await page.evaluate(() => window.bento.editor.setCaret({ id: 'math-0', at: 0 }))
      const deep = '\\sqrt '.repeat(180) + 'x'
      await area.fill(deep)
      await compare(page, '.t-mathprev .t-math', deep, true)
      ok(await page.evaluate(() => window.__mathProbe.refused.some(r => r.op === 'type.math.render')), 'real native resource refusal exercises complete compatibility path')
      await area.press('Tab')
      await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, deep)
      await page.locator('#undo').click()
      await page.waitForFunction(src => window.bento.doc.body.find(b => b.id === 'math-0').text === src, changed)
      ok(await page.evaluate(() => window.bentoo.runtime.backend === 'rust-wasm'), 'same independent module still handles document history after refusal')
    }
    await page.locator('#save').click()
    await page.waitForFunction(() => window.__mathWrites.length > 0)
    const html = await page.evaluate(() => window.__mathWrites.at(-1))
    const cache = new URL('./.cache/', import.meta.url); mkdirSync(cache, { recursive: true })
    const file = fileURLToPath(new URL(`type-math-${unavailable ? 'compat' : 'rust'}.bento.html`, cache)); writeFileSync(file, html)
    const reopened = await open(context, pathToFileURL(file).href)
    await compare(reopened, '#paper [data-id="math-0"] .t-math', changed, true)
    eq(await reopened.evaluate(() => window.bento.doc.docId), identity, 'formula source and identity survive offline single-file reopen')
    await context.close()
  }
  eq(errors, [], 'normal and compatibility editing produce no uncaught error')
  eq(network, [], 'formula rendering/printing/save/reopen use no network')
  console.log(`type Rust math browser: ${checks}/${checks} checks passed; real formulas, live panel, print, undo, refusal, save/reopen`)
} finally { await browser.close() }
