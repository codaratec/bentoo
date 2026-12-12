#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import { readFileSync } from 'node:fs'
import { importXlsx, exportXlsx, installXlsxAssets, liveFormula, xlsxFileName, _internals } from '../dash/src/xlsx.ts'
import { readZip, writeZip } from '../dash/src/zip.ts'
import { parseDoc, type DashDoc, type TableSheet } from '../dash/src/model.ts'
import { macroPackage, VBA_BYTES } from './fixtures/dash-excel-package.mjs'
import { parseXml, NS } from '../convert/src/xml.ts'

let checks = 0, failures = 0
function ok(value: unknown, message: string) { checks++; if (!value) failures++; console.log(`  ${value ? 'ok  ' : 'FAIL'} ${message}`) }
const source = new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
const decode = new TextDecoder(), encode = new TextEncoder()
async function loaded(bytes: Uint8Array, prefix = 'source'): Promise<DashDoc> {
  const imported = await importXlsx(bytes, { idPrefix: prefix, names: true })
  const doc: DashDoc = { format: 'bento/dash', version: 1, docId: 'retained-identity', title: imported.title ?? 'Source', sheets: imported.sheets, names: imported.names }
  installXlsxAssets(doc, imported)
  return doc
}
async function refuse(doc: DashDoc, label: string) {
  try { await exportXlsx(doc); ok(false, label) }
  catch (error) { ok(error instanceof Error && error.message.length > 10, `${label} (${(error as Error).message})`) }
}
let fetched = 0
const originalFetch = globalThis.fetch
globalThis.fetch = async () => { fetched++; throw new Error('offline only') }
try {
  const doc = await loaded(source)
  ok(Object.keys(doc.assets ?? {}).length === 2 && Object.keys(doc.excelSources ?? {}).length === 1, 'original package and compressed baseline are stored once per import, not per worksheet')
  const before = JSON.stringify(doc)
  const unchanged = await exportXlsx(doc)
  ok(Buffer.from(unchanged.bytes).equals(Buffer.from(source)), 'no edits produce the exact original archive, with no unused generated parts added')
  ok(JSON.stringify(doc) === before, 'preserved export never mutates document or source assets')
  const saved = parseDoc(before)
  ok(saved.ok && saved.doc.docId === doc.docId && Object.keys(saved.doc.excelSources ?? {}).length === 1, 'document save/reopen keeps identity, assets and the source index')
  if (!saved.ok) throw new Error('saved fixture did not load')
  const missing = structuredClone(doc)
  missing.assets = {}
  await refuse(missing, 'missing retained source refuses instead of exporting a lossy projection')
  const structural = structuredClone(doc)
  ;(structural.sheets[0] as TableSheet).rids[0][1]++
  await refuse(structural, 'unsafe row-structure changes refuse instead of corrupting original anchors')
  const another = await importXlsx(source, { idPrefix: 'second', names: true })
  const multiple = structuredClone(doc)
  multiple.sheets.push(...another.sheets); installXlsxAssets(multiple, another)
  await refuse(multiple, 'multiple original workbooks refuse instead of dropping a source package')

  const sheet = doc.sheets[0] as TableSheet
  const column = sheet.columns[1], key = `${column.id}:1`
  sheet.cells = { ...sheet.cells, [key]: { ...sheet.cells?.[key], v: null } }
  const cleared = await readZip((await exportXlsx(doc)).bytes)
  const original = await readZip(source)
  const sourceSheet = (sheet.excel as { part: string }).part
  const originalCell = [..._internals.elements(decode.decode(original.get(sourceSheet)), 'c')].find((cell) => _internals.attr(cell.a, 'r') === 'B2')!
  const clearCell = [..._internals.elements(decode.decode(cleared.get(sourceSheet)), 'c')].find((cell) => _internals.attr(cell.a, 'r') === 'B2')!
  ok(!!clearCell && _internals.attr(clearCell.a, 's') === _internals.attr(originalCell.a, 's') && !_internals.element(clearCell.body, 'v'), 'clearing a value keeps its original cell style and metadata container')
  ok(Buffer.from(cleared.get('xl/styles.xml')!).equals(Buffer.from(original.get('xl/styles.xml')!)), 'clear does not rebuild or flatten the original style book')

  const prefixed = new Map(original)
  for (const [path, bytes] of prefixed) if (/\/(worksheets|drawings)\/_rels\//.test(path)) {
    const rels = decode.decode(bytes).replace(/<(\/?)Relationships\b/g, '<$1pkg:Relationships').replace(/<(\/?)Relationship\b/g, '<$1pkg:Relationship').replace('xmlns="http://schemas.openxmlformats.org/package/2006/relationships"', 'xmlns:pkg="http://schemas.openxmlformats.org/package/2006/relationships"')
    prefixed.set(path, encode.encode(rels))
  }
  const chartDoc = await loaded(await writeZip([...prefixed].map(([name, data]) => ({ name, data }))), 'chart')
  const chartSource = chartDoc.sheets[0] as TableSheet
  chartDoc.chart = { sheet: chartSource.id, binding: { x: chartSource.columns[0].id, series: [chartSource.columns[1].id], kind: 'bar', aggregate: 'sum', title: 'Added native chart' } }
  const chartOut = await readZip((await exportXlsx(chartDoc)).bytes)
  const originalChart = [...original.keys()].find((path) => /xl\/charts\/chart\d+\.xml/.test(path))!
  ok(Buffer.from(chartOut.get(originalChart)!).equals(Buffer.from(original.get(originalChart)!)) && [...chartOut.keys()].filter((path) => /\/charts\/chart\d+\.xml$/.test(path)).length === 2, 'new authored chart joins original drawings without replacing original chart parts')
  let namespaced = true
  for (const [path, data] of chartOut) if (path.endsWith('.rels')) {
    const root = parseXml(decode.decode(data))
    for (const child of root.children) if (typeof child !== 'string' && child.local === 'Relationship' && child.ns !== NS.rel) namespaced = false
  }
  ok(namespaced, 'new source-sheet and drawing relationships keep the package namespace even under prefixed original roots')

  const moved = await loaded(source, 'moved')
  const removed = moved.sheets.pop()!
  moved.sheets[0].name = 'Renamed original'
  moved.sheets.unshift({ id: 'new', name: 'New first', kind: 'canvas', cells: { C3: { v: 17 } } })
  const movedZip = await readZip((await exportXlsx(moved)).bytes)
  const workbook = decode.decode(movedZip.get('xl/workbook.xml'))
  const names = [..._internals.elements(_internals.element(workbook, 'sheets')!.body, 'sheet')].map((entry) => _internals.attr(entry.a, 'name'))
  ok(names.join('|') === 'New first|Renamed original' && !names.includes(removed.name), 'new sheet order, source rename and intentional worksheet deletion are reflected in the visible workbook')
  ok([...movedZip.keys()].some((name) => /bentoo-.*\/xl\/worksheets\/sheet1\.xml$/.test(name)), 'new worksheets and dependent objects use isolated package paths')

  const dateDoc: DashDoc = { format: 'bento/dash', version: 1, docId: 'dates', title: 'Dates', sheets: [{ id: 'd', name: 'Dates', kind: 'table', columns: [{ id: 'date', name: 'Date', type: 'date' }], rids: [[1, 1]], data: { date: { enc: 'raw', v: ['2026-12-01'] } }, steps: [] }] }
  const dateParts = await readZip((await exportXlsx(dateDoc)).bytes)
  dateParts.set('xl/workbook.xml', encode.encode(decode.decode(dateParts.get('xl/workbook.xml')).replace('<sheets>', '<workbookPr date1904="1"/><sheets>')))
  dateParts.set('xl/worksheets/sheet1.xml', encode.encode(decode.decode(dateParts.get('xl/worksheets/sheet1.xml')).replace('<v>46357</v>', '<v>44895</v>')))
  const dates = await loaded(await writeZip([...dateParts].map(([name, data]) => ({ name, data }))), 'date')
  dates.sheets.push({ id: 'new-date', name: 'New dates', kind: 'canvas', cells: { A1: { v: '2026-12-01', format: 'yyyy-mm-dd' }, B1: { v: '14:30', format: 'hh:mm' }, C1: { v: '2026-12-01' } } })
  const dateOut = await readZip((await exportXlsx(dates)).bytes)
  const dateNewPath = [...dateOut.keys()].find((name) => /bentoo-.*\/xl\/worksheets\/sheet2\.xml$/.test(name))!
  const dateNew = decode.decode(dateOut.get(dateNewPath))
  ok(dateNew.includes('<v>44895</v>') && dateNew.includes('<v>0.6041666666666666</v>') && dateNew.includes('t="inlineStr"'), 'new sheets inherit original 1904 date system; time fractions and literal date text are not shifted')

  const macro = await macroPackage(source)
  const macroDoc = await loaded(macro, 'macro')
  const macroOutput = await exportXlsx(macroDoc)
  const macroParts = await readZip(macroOutput.bytes)
  ok(macroOutput.extension === 'xlsm' && macroOutput.mime === 'application/vnd.ms-excel.sheet.macroEnabled.12', 'macro-enabled source routes to XLSM extension and MIME')
  ok(xlsxFileName('Book.xlsm', 'xlsm') === 'Book.xlsm' && xlsxFileName('Book.xlsx', 'xlsm') === 'Book.xlsm', 'download filenames replace an existing Excel suffix rather than doubling it')
  ok(Buffer.from(macroParts.get('xl/vbaProject.bin')!).equals(Buffer.from(VBA_BYTES)) && decode.decode(macroParts.get('customXml/opaque.xml')).includes('keep &amp; 😀'), 'opaque macro bytes and arbitrary custom parts survive exactly without execution')
  ok(!liveFormula('XLOOKUP(1,A1:A2,B1:B2,,0)').ok && !liveFormula('IF(A1,,0)').ok, 'unsupported omitted-argument syntax keeps imported formulas cached instead of promoting a parse error to live')
  ok(fetched === 0, 'all original package, macro and newly authored sheet flows remain offline')
} finally { globalThis.fetch = originalFetch }
console.log(`\ndash retained Excel integration: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
