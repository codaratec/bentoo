// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Exercise the packaged offline UI and inspect its downloaded XLSX package.
// A pure writer test cannot catch saveXlsx refusing a canvas-only workbook.
import { readFile, writeFile, mkdtemp, unlink, rmdir } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { readZip } from '../dash/src/zip.ts'
import { _internals } from '../dash/src/xlsx.ts'
import { macroPackage, VBA_BYTES } from './fixtures/dash-excel-package.mjs'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')

let checks = 0, failures = 0
function ok(test, message) {
  checks++
  if (!test) failures++
  console.log(`  ${test ? 'ok  ' : 'FAIL'} ${message}`)
}
const shell = new URL('../dash/dist-single/bentoo_dash.bento.html', import.meta.url).href
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
const context = await browser.newContext({ viewport: { width: 1360, height: 900 }, acceptDownloads: true, locale: 'zh-CN' })
await context.route(/^https?:/, (route) => route.abort())
await context.addInitScript(() => {
  if (!sessionStorage.getItem('xlsx-fixture-started')) {
    localStorage.removeItem('bento-lang')
    sessionStorage.setItem('xlsx-fixture-started', '1')
  }
})
const page = await context.newPage()
page.setDefaultTimeout(10_000)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
page.on('dialog', (dialog) => dialog.type() === 'beforeunload' ? dialog.accept() : dialog.dismiss())
const temp = await mkdtemp(join(tmpdir(), 'bentoo-dash-canvas-xlsx-'))
const fixture = join(temp, 'fixture.bento.html')
const source = await readFile(new URL(shell), 'utf8')
let base, fixtureNumber = 0
const canvas = {
  id: 'canvas-export', name: '中文 canvas', kind: 'canvas', cols: { C: 145 }, rows: { '3': 40 },
  frozen: { rows: 2, cols: 1 }, cells: {
    C3: { v: '中文 😀', bold: true }, D3: { v: 12.5 }, E3: { v: false },
    C4: { f: '=D3*2' }, D4: { v: '=WEBSERVICE("https://invalid.test")' },
    E4: { v: '2026-12-01', format: 'yyyy-mm-dd' },
    C5: { f: '=TRANSPOSE(D3:E3)' },
  },
}
async function load(sheets) {
  const doc = { ...base, title: 'Canvas export 中文', names: undefined, sheets }
  const json = JSON.stringify(doc).replace(/</g, '\\u003c')
  const html = source.replace(/(<script\b[^>]*id="bento-doc"[^>]*>)[\s\S]*?(?=<\/script>)/, (_, open) => open + json)
  if (html === source) throw new Error('fixture document block was not spliced')
  await writeFile(fixture, html)
  await page.goto(pathToFileURL(fixture).href + '?fixture=' + ++fixtureNumber)
  await page.waitForFunction(() => window.bento?.doc && document.querySelector('[data-act="export-xlsx"]'))
  return page.evaluate((expected) => ({ loaded: window.bento.doc.sheets.length > 0, docId: window.bento.doc.docId, expected }), base.docId)
}
async function download() {
  const [result] = await Promise.all([
    page.waitForEvent('download'),
    page.evaluate(() => document.querySelector('[data-act="export-xlsx"]').click()),
  ]).catch(async error => {
    const state = await page.evaluate(() => ({
      findings: document.querySelector('.dx-findings')?.textContent,
      modal: document.querySelector('.dx-ask-back')?.textContent,
      active: document.activeElement?.outerHTML.slice(0, 300),
    }))
    throw new Error(`${error.message}; export UI: ${JSON.stringify(state)}`)
  })
  const bytes = new Uint8Array(await readFile(await result.path()))
  const pkg = await readZip(bytes)
  const part = (name) => new TextDecoder().decode(pkg.get(name))
  const strings = _internals.readSharedStrings(part('xl/sharedStrings.xml'))
  const sheet = (index) => _internals.readSheetCells(part(`xl/worksheets/sheet${index}.xml`), strings)
  return { pkg, part, sheet, name: result.suggestedFilename() }
}
try {
  await page.goto(shell)
  await page.waitForFunction(() => window.bento?.doc && document.querySelector('[data-act="export-xlsx"]'))
  base = await page.evaluate(() => window.bento.doc)
  ok((await page.locator('[data-act="export-xlsx"]').textContent()).includes('Export Excel'), 'English remains the default on a Chinese browser with no saved language')
  const loaded = await load([canvas])
  ok(loaded.loaded && loaded.docId === loaded.expected, 'canvas-only file boots through the real document block and retains identity')
  const xlsx = await download()
  const cells = xlsx.sheet(1).cells
  const at = (row, col) => cells.find((cell) => cell.row === row - 1 && cell.col === col - 1)
  ok(xlsx.name.endsWith('.xlsx') && xlsx.pkg.has('xl/workbook.xml') && [...xlsx.pkg.keys()].filter((key) => /^xl\/worksheets\/sheet\d+\.xml$/.test(key)).length === 1, 'the actual export button downloads a valid canvas-only XLSX package offline')
  ok(at(3, 3)?.text === '中文 😀' && at(3, 4)?.v === '12.5' && at(3, 5)?.t === 'b' && !at(1, 1), 'UI download preserves sparse positions and typed values without adding a header')
  ok(at(4, 3)?.f === 'D3*2' && at(4, 3)?.v === '25' && at(4, 4)?.t === 's' && !at(4, 4)?.f, 'UI preserves a compatible formula while formula-looking ordinary text remains inert')
  ok(Number(at(4, 5)?.v) === 46357 && at(5, 3)?.f === 'TRANSPOSE(D3:E3)' && at(6, 3)?.t === 'b', 'UI export carries date serial, array formula source and calculated spill outputs')
  ok(xlsx.sheet(1).pane.rows === 2 && xlsx.sheet(1).widths.get(2) === 145 && xlsx.part('xl/styles.xml').includes('<b/>'), 'UI export carries frozen panes, widths and appearance')
  ok((await page.locator('.dx-findings').innerText()).includes('retained for Excel'), 'formula compatibility limits are explained while their source is retained')

  const table = {
    id: 'dataset-export', name: 'Dataset', kind: 'table', rids: [[1, 2]], steps: [],
    columns: [{ id: 'value', name: 'Value', type: 'number' }, { id: 'double', name: 'Double', type: 'number', formula: 'Value*2' }],
    data: { value: { enc: 'raw', v: [7, 9] } }, totals: { value: 'sum' },
  }
  const mixedCanvas = structuredClone(canvas)
  mixedCanvas.cells.F3 = { f: '=Dataset!B1' }
  await load([mixedCanvas, table, { id: 'tail', name: 'Empty', kind: 'canvas', cells: {} }])
  const mixed = await download()
  const names = [...mixed.part('xl/workbook.xml').matchAll(/<sheet name="([^"]+)"/g)].map((m) => m[1])
  ok(names.join('|') === '中文 canvas|Dataset|Empty', 'mixed UI export preserves document sheet order from an active canvas')
  const dataset = mixed.sheet(2).cells
  ok(dataset.find((cell) => cell.row === 0 && cell.col === 1)?.text === 'Double' && dataset.find((cell) => cell.row === 1 && cell.col === 1)?.v === '14', 'inactive dataset formula columns are calculated and exported, not left empty')
  const reference = mixed.sheet(1).cells.find((cell) => cell.row === 2 && cell.col === 5)
  ok(reference?.f === 'Dataset!B2' && reference?.v === '14', 'canvas-to-dataset formula uses exported header offset and a current cache')
  ok(mixed.pkg.has('xl/tables/table2.xml'), 'dataset totals relationship still points to the correct mixed worksheet index')

  // English is the default, but an explicit persisted Chinese choice must still
  // translate these new notices (and every catalog is checked by the i18n rig).
  await page.evaluate(() => localStorage.setItem('bento-lang', 'zh-Hans'))
  await page.reload()
  await page.waitForFunction(() => window.bento?.doc)
  await load([canvas])
  await download()
  ok((await page.locator('.dx-findings').innerText()).includes('已保留'), 'new export findings honor an explicit Chinese locale')

  // Whole-document API replacement has a different listener path from opening
  // a file: no beforePatch hook can move off a sheet that just disappeared.
  // Keep replaceDoc's existing history-reset contract; only subsequent edits
  // are undoable. The explicit incoming identity must not be regenerated.
  async function replace(sheets, id = 'api-input-identity') {
    return page.evaluate(({ sheets, id }) => {
      const doc = { ...window.bento.doc, docId: id, names: undefined, sheets, extension: { future: ['中文', 7] } }
      const loaded = window.bento.loadDoc(JSON.stringify(doc))
      return { loaded, id: window.bento.doc.docId, extension: window.bento.doc.extension, undo: window.bento.undo() }
    }, { sheets, id })
  }
  const firstTable = structuredClone(table)
  firstTable.id = 'transition'
  let replaced = await replace([firstTable])
  ok(replaced.loaded && replaced.id === 'api-input-identity' && replaced.extension.future[0] === '中文' && !replaced.undo, 'API canvas-to-new-dataset replacement preserves incoming identity and unknown fields, and clears prior history')
  const firstCell = page.locator('.dg-row[data-rid="1"] .dg-cell[data-ci="0"]')
  await firstCell.click()
  await page.keyboard.type('99')
  const unfinished = await page.locator('.dg-editing').count() === 1
  const editorDiagnostics = unfinished ? '' : await page.evaluate(() => JSON.stringify({
    active: document.activeElement?.outerHTML.slice(0, 300),
    cursor: [...document.querySelectorAll('.dg-cursor')].map(el => ({ col: el.getAttribute('data-ci'), rid: el.closest('[data-rid]')?.getAttribute('data-rid'), text: el.textContent })),
    modal: document.querySelector('.dx-ask-back')?.textContent,
  }))
  ok(unfinished, `control: the old dataset has an unfinished cell editor${editorDiagnostics ? ` (${editorDiagnostics})` : ''}`)
  replaced = await replace([{ id: 'transition', name: 'Empty canvas', kind: 'canvas', cells: {} }])
  ok(replaced.loaded && !replaced.undo && await page.locator('.dx-grid.dg-canvas').count() === 1 && await page.locator('.dg-editing').count() === 0, 'same-id dataset-to-empty-canvas replacement cancels the old editor and paints the new kind')
  ok(await page.locator('.dx-fx-input').inputValue() === '' && await page.locator('.dx-tab.active').getAttribute('data-sheet') === 'transition', 'formula bar and active tab reconcile to the empty replacement')
  const emptyDownload = await download()
  ok(emptyDownload.sheet(1).cells.length === 0, 'an empty canvas loaded through the API exports through the real button')
  await page.locator('.dg-canvas .dg-cell[data-ci="0"]').first().click()
  await page.keyboard.type('17')
  await page.keyboard.press('Enter')
  const afterEntry = await page.evaluate(() => {
    const sheet = window.bento.doc.sheets[0]
    const entered = sheet.cells.A1?.v
    const undone = window.bento.undo()
    const absent = window.bento.doc.sheets[0].cells.A1 === undefined
    const redone = window.bento.redo()
    return { entered, undone, absent, redone, restored: window.bento.doc.sheets[0].cells.A1?.v }
  })
  ok(afterEntry.entered === 17 && afterEntry.undone && afterEntry.absent && afterEntry.redone && afterEntry.restored === 17, 'first real canvas edit after replacement commits and undo/redo retain normal sparse-cell behavior')
  const filled = { id: 'new-canvas-id', name: 'Populated canvas', kind: 'canvas', cells: { A1: { v: 'fresh 😀' }, B1: { f: '=1+2' } } }
  replaced = await replace([filled], 'replacement-doc-id')
  ok(replaced.loaded && replaced.id === 'replacement-doc-id' && !replaced.undo && await page.locator('.dx-fx-input').inputValue() === 'fresh 😀', 'new-id populated canvas replacement picks a live sheet and refreshes the formula bar')
  const filledDownload = await download()
  ok(filledDownload.sheet(1).cells.some((cell) => cell.col === 0 && cell.text === 'fresh 😀'), 'populated API replacement exports its fresh content')
  const backTable = structuredClone(firstTable)
  backTable.id = filled.id // replacing a kind under the same id is legal
  backTable.data.value.v = [31, 41]
  replaced = await replace([backTable], 'replacement-doc-id')
  ok(replaced.loaded && !replaced.undo && await page.locator('.dx-grid.dg-canvas').count() === 0 && await page.locator('.dx-fx-input').inputValue() === '31', 'same-id canvas-to-dataset replacement restores table layout and current formula-bar value')
  const tableDownload = await download()
  ok(tableDownload.sheet(1).cells.some((cell) => cell.row === 1 && cell.col === 1 && cell.v === '62'), 'replacement dataset computed columns export fresh values, not the old workbook cache')
  const datasetHistory = await page.evaluate(() => {
    const id = window.bento.doc.sheets[0].id
    window.bento.commit({ op: 'setCells', sheet: id, col: 'value', rids: [1], v: [51] })
    const undone = window.bento.undo()
    const restored = window.bento.doc.sheets[0].data.value.v[0]
    return { undone, restored }
  })
  ok(datasetHistory.undone && datasetHistory.restored === 31, 'new dataset edits remain undoable after both kinds of API replacement')

  await page.evaluate(() => localStorage.setItem('bento-lang', 'en'))
  await load([{ id: 'before-excel', name: 'Before Excel', kind: 'canvas', cells: {} }])
  const independent = new Uint8Array(await readFile(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
  const originalParts = await readZip(independent)
  const originalIdentity = await page.evaluate(() => window.bento.doc.docId)
  const [picker] = await Promise.all([page.waitForEvent('filechooser'), page.evaluate(() => document.querySelector('[data-act="import-xlsx"]').click())])
  await picker.setFiles({ name: 'Independent.xlsx', mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', buffer: Buffer.from(independent) })
  await page.waitForFunction(() => Object.keys(window.bento.doc.excelSources ?? {}).length === 1)
  const installed = await page.evaluate(() => ({ identity: window.bento.doc.docId, assets: Object.keys(window.bento.doc.assets ?? {}).length, sources: Object.keys(window.bento.doc.excelSources ?? {}).length }))
  ok(installed.identity === originalIdentity && installed.assets === 2 && installed.sources === 1, 'actual Excel file chooser installs source assets and baseline once while retaining workbook identity')
  const importedValue = page.locator('.dg-row[data-row="0"] .dg-cell[data-ci="1"]')
  await importedValue.click()
  await page.keyboard.type('777')
  await page.keyboard.press('Enter')
  const retained = await download()
  const keep = [...originalParts.keys()].filter((name) => /\/(charts|drawings|media|tables)\/|comments|\.vml$/i.test(name))
  ok(keep.length >= 6 && keep.every((name) => Buffer.from(retained.pkg.get(name) ?? []).equals(Buffer.from(originalParts.get(name)))), 'actual chooser → cell edit → export keeps original chart, picture, comments, VML and table parts byte exact')
  const edited = _internals.readSheetCells(retained.part('xl/worksheets/sheet1.xml'), _internals.readSharedStrings(retained.part('xl/sharedStrings.xml'))).cells.find((cell) => cell.row === 1 && cell.col === 1)
  ok(edited?.v === '777', 'actual UI edit maps dataset B1 back to original Excel B2')
  const reopened = await page.evaluate(async () => {
    const serialized = await window.bento.serialize()
    const saved = new DOMParser().parseFromString(serialized, 'text/html')
    const loaded = window.bento.loadDoc(saved.querySelector('#bento-doc').textContent)
    return { loaded, assets: Object.keys(window.bento.doc.assets ?? {}).length, sources: Object.keys(window.bento.doc.excelSources ?? {}).length }
  })
  ok(reopened.loaded && reopened.assets === 2 && reopened.sources === 1, 'actual document serializer and reopen API retain Excel assets and the source index')
  const afterReopen = await download()
  ok(keep.every((name) => Buffer.from(afterReopen.pkg.get(name) ?? []).equals(Buffer.from(originalParts.get(name)))), 'source objects still survive export after document save/reopen')

  await load([{ id: 'before-macro', name: 'Before macro', kind: 'canvas', cells: {} }])
  const macro = await macroPackage(independent)
  await page.evaluate((bytes) => {
    const transfer = new DataTransfer()
    transfer.items.add(new File([Uint8Array.from(bytes)], 'Book.xlsm', { type: 'application/vnd.ms-excel.sheet.macroEnabled.12' }))
    document.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: transfer }))
    document.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }))
  }, [...macro])
  await page.waitForFunction(() => Object.keys(window.bento.doc.excelSources ?? {}).length === 1)
  await page.evaluate(() => {
    const create = URL.createObjectURL
    URL.createObjectURL = function (blob) { window.__xlsxExportMime = blob.type; return create.call(URL, blob) }
  })
  const macroOut = await download()
  ok(macroOut.name.endsWith('.xlsm') && (await page.evaluate(() => window.__xlsxExportMime)).toLowerCase() === 'application/vnd.ms-excel.sheet.macroenabled.12', 'actual macro drop/export uses .xlsm filename and macro-enabled Blob MIME')
  ok(Buffer.from(macroOut.pkg.get('xl/vbaProject.bin') ?? []).equals(Buffer.from(VBA_BYTES)) && Object.keys(await page.evaluate(() => window.bento.doc.assets ?? {})).length === 2, 'drop import wires the source registry and retains opaque VBA bytes without executing them')
  let refusedDownloads = 0
  const countDownload = () => refusedDownloads++
  page.on('download', countDownload)
  await page.evaluate(() => {
    window.bento.commit({ op: 'setDocProps', props: { assets: {} } })
    document.querySelector('[data-act="export-xlsx"]').click()
  })
  await page.waitForFunction(() => document.querySelector('.dx-findings')?.textContent.includes('could not be exported'))
  page.off('download', countDownload)
  ok(refusedDownloads === 0 && (await page.locator('.dx-findings').innerText()).includes('missing'), 'missing retained source produces a visible export refusal and no lossy download')
  ok(errors.length === 0, `the complete UI export path has no page errors (${errors.join(' | ') || 'none'})`)
} catch (error) {
  ok(false, `browser export scenario completed: ${error.stack || error}; page errors: ${errors.join(' | ')}`)
} finally {
  await browser.close()
  await unlink(fixture).catch(() => {})
  await rmdir(temp)
}
console.log(`\ndash canvas XLSX browser: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
