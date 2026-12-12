#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import { readFileSync } from 'node:fs'
import { importXlsx, exportXlsx, installXlsxAssets, liveFormula, xlsxFileName, _internals } from '../dash/src/xlsx.ts'
import { readZip, writeZip } from '../dash/src/zip.ts'
import { parseDoc, type DashDoc, type TableSheet } from '../dash/src/model.ts'
import { macroPackage, signedPackage, VBA_BYTES } from './fixtures/dash-excel-package.mjs'
import { parseXml, NS } from '../convert/src/xml.ts'
import { XlsxPackageError } from '../dash/src/xlsx-package.ts'
import { XlsxMetadataError } from '../dash/src/xlsx-metadata.ts'
import { xlsxErrorMessage } from '../dash/src/xlsx-error.ts'
import { setLocale } from '../dash/src/i18n.ts'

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
  const newColumnFormula = structuredClone(doc)
  ;(newColumnFormula.sheets[0] as TableSheet).columns[1].formula = '1'
  await refuse(newColumnFormula, 'new whole-column expressions refuse instead of leaving old formula provenance active')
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

  const blankSource = new Map(original)
  blankSource.set(sourceSheet, encode.encode(decode.decode(blankSource.get(sourceSheet)).replace(/(<c\b[^>]*\br="B2"[^>]*>)[\s\S]*?<\/c>/,
    (_, open: string) => open.replace(/\s+t="[^"]*"/, '').replace(/>$/, ' t="inlineStr">') + '<is><t></t></is></c>')))
  const blankBytes = await writeZip([...blankSource].map(([name, data]) => ({ name, data })))
  const blankDoc = await loaded(blankBytes, 'blank')
  const blankSheet = blankDoc.sheets[0] as TableSheet, blankRef = blankSheet.excel!
  const legacy = await readZip(Uint8Array.from(Buffer.from(blankDoc.assets![blankRef.baseline].split(',')[1], 'base64')))
  legacy.set(blankRef.generatedPart, encode.encode(decode.decode(legacy.get(blankRef.generatedPart)).replace(/<c\b[^>]*\br="B2"[^>]*\/>|<c\b[^>]*\br="B2"[^>]*>[\s\S]*?<\/c>/, '')))
  blankDoc.assets![blankRef.baseline] = `data:application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;base64,${Buffer.from(await writeZip([...legacy].map(([name, data]) => ({ name, data })))).toString('base64')}`
  const blankNoop = (await exportXlsx(blankDoc)).bytes
  ok(Buffer.from(blankNoop).equals(Buffer.from(blankBytes)), 'an older saved baseline omitting painted blanks still exports the original archive exactly')
  const blankKey = `${blankSheet.columns[1].id}:1`
  blankSheet.cells = { ...blankSheet.cells, [blankKey]: { ...blankSheet.cells?.[blankKey], bold: false, italic: true, format: '0.00%' } }
  const blankOut = await readZip((await exportXlsx(blankDoc)).bytes)
  const blankCell = [..._internals.elements(decode.decode(blankOut.get(sourceSheet)), 'c')].find((cell) => _internals.attr(cell.a, 'r') === 'B2')!
  const styleXml = decode.decode(blankOut.get('xl/styles.xml')), blankIndex = Number(_internals.attr(blankCell.a, 's'))
  const blankXf = [..._internals.elements(_internals.element(styleXml, 'cellXfs')!.body, 'xf')][blankIndex]
  const blankFont = [..._internals.elements(_internals.element(styleXml, 'fonts')!.body, 'font')][Number(_internals.attr(blankXf.a, 'fontId'))]
  ok(_internals.readStyles(styleXml).xf[blankIndex] === '0.00%' && !_internals.element(blankCell.body, 'v'), 'format-only blank-cell edits write a real Excel style without inventing a value')
  ok(_internals.attr(_internals.element(blankFont.body, 'sz')!.a, 'val') === '13' && !!_internals.element(blankFont.body, 'i') && !_internals.element(blankFont.body, 'b'), 'legacy blank-cell style edits preserve source font size while changing requested bold and italic')

  setLocale('zh-Hans')
  const localized = [xlsxErrorMessage(new XlsxPackageError('budget', 'raw internal ZIP diagnostic')),
    xlsxErrorMessage(new XlsxMetadataError('unsupported', 'raw internal metadata diagnostic'))]
  ok(localized.every((message) => /[\u3400-\u9fff]/.test(message) && !message.includes('raw internal')), 'typed Excel errors show translated categories instead of raw English library diagnostics')
  setLocale('en')

  const metadata = await loaded(source, 'metadata')
  const metaSheet = metadata.sheets[0] as TableSheet
  metaSheet.columns[0].w! += 14
  metaSheet.columns[0].name = 'Area'
  metaSheet.columns[1].hidden = true
  metaSheet.columns[1].validate = { kind: 'number', min: 0, max: 1000 }
  metaSheet.frozen = { rows: 2, cols: 1 }
  metadata.names = { ...metadata.names, NewConstant: { v: 17 } }
  const metaParts = await readZip((await exportXlsx(metadata)).bytes)
  const metaXml = decode.decode(metaParts.get('xl/worksheets/sheet1.xml'))
  const pane = _internals.element(metaXml, 'pane')!
  const dataRule = [..._internals.elements(metaXml, 'dataValidation')][0]
  ok(_internals.attr(pane.a, 'ySplit') === '3' && [..._internals.elements(metaXml, 'col')].some((col) => _internals.attr(col.a, 'hidden') === '1'), 'actual model freeze and hidden-column edits overlay the original worksheet metadata')
  ok(_internals.attr(dataRule.a, 'sqref') === 'B2:B6' && decode.decode(metaParts.get('xl/workbook.xml')).includes('name="NewConstant"'), 'actual model validation and defined-name edits map to original coordinates')
  ok(decode.decode(metaParts.get('xl/tables/table1.xml')).includes('name="Area"') && Buffer.from(metaParts.get('xl/charts/chart1.xml')!).equals(Buffer.from(original.get('xl/charts/chart1.xml')!)), 'safe source table-header edits update its ListObject while preserving chart parts')

  const totalsDoc: DashDoc = { format: 'bento/dash', version: 1, docId: 'totals', title: 'Totals', sheets: [{ id: 't', name: 'Totals', kind: 'table', columns: [{ id: 'label', name: 'Label', type: 'text' }, { id: 'amount', name: 'Amount', type: 'number' }], rids: [[1, 2]], data: { label: { enc: 'raw', v: ['A', 'B'] }, amount: { enc: 'raw', v: [10, 20] } }, steps: [] }] }
  const totalsInput = await readZip((await exportXlsx(totalsDoc)).bytes)
  totalsInput.set('xl/tables/table1.xml', encode.encode('<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Original" displayName="Original" ref="A1:B3" headerRowCount="1" totalsRowCount="0"><autoFilter ref="A1:B3"/><tableColumns count="2"><tableColumn id="1" name="Label"/><tableColumn id="2" name="Amount"/></tableColumns><tableStyleInfo name="TableStyleMedium9"/><extLst><ext uri="urn:test"><keep xmlns="urn:table:opaque"/></ext></extLst></table>'))
  const totalsWorksheet = decode.decode(totalsInput.get('xl/worksheets/sheet1.xml'))
  totalsInput.set('xl/worksheets/sheet1.xml', encode.encode((totalsWorksheet.includes('xmlns:r=') ? totalsWorksheet : totalsWorksheet.replace('<worksheet ', '<worksheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" ')).replace('</worksheet>', '<tableParts count="1"><tablePart r:id="table"/></tableParts></worksheet>')))
  totalsInput.set('xl/worksheets/_rels/sheet1.xml.rels', encode.encode('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="table" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>'))
  totalsInput.set('[Content_Types].xml', encode.encode(decode.decode(totalsInput.get('[Content_Types].xml')).replace('</Types>', '<Override PartName="/xl/tables/table1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/></Types>')))
  const totals = await loaded(await writeZip([...totalsInput].map(([name, data]) => ({ name, data }))), 'totals')
  ;(totals.sheets[0] as TableSheet).totals = { [(totals.sheets[0] as TableSheet).columns[1].id]: 'sum' }
  const totalsOut = await readZip((await exportXlsx(totals)).bytes)
  const tableXml = decode.decode(totalsOut.get('xl/tables/table1.xml'))
  ok(tableXml.includes('totalsRowCount="1"') && tableXml.includes('ref="A1:B4"') && tableXml.includes('totalsRowFunction="sum"') && tableXml.includes('urn:table:opaque'), 'actual model total additions update an existing full-dataset ListObject and keep opaque table extensions')

  const prefixed = new Map(original)
  for (const [path, bytes] of prefixed) if (/\/(worksheets|drawings)\/_rels\//.test(path)) {
    const rels = decode.decode(bytes).replace(/<(\/?)Relationships\b/g, '<$1pkg:Relationships').replace(/<(\/?)Relationship\b/g, '<$1pkg:Relationship').replace('xmlns="http://schemas.openxmlformats.org/package/2006/relationships"', 'xmlns:pkg="http://schemas.openxmlformats.org/package/2006/relationships"')
    prefixed.set(path, encode.encode(rels))
  }
  const chartDoc = await loaded(await writeZip([...prefixed].map(([name, data]) => ({ name, data }))), 'chart')
  const chartSource = chartDoc.sheets[0] as TableSheet
  chartDoc.chart = { sheet: chartSource.id, binding: { x: chartSource.columns[0].id, series: [chartSource.columns[1].id], kind: 'bar', aggregate: 'sum', title: 'Added native chart' } }
  chartSource.cells = { ...chartSource.cells, [`${chartSource.columns[1].id}:2`]: { f: '=B1*4', v: 999 } }
  const chartOut = await readZip((await exportXlsx(chartDoc)).bytes)
  const originalChart = [...original.keys()].find((path) => /xl\/charts\/chart\d+\.xml/.test(path))!
  ok(Buffer.from(chartOut.get(originalChart)!).equals(Buffer.from(original.get(originalChart)!)) && [...chartOut.keys()].filter((path) => /\/charts\/chart\d+\.xml$/.test(path)).length === 2, 'new authored chart joins original drawings without replacing original chart parts')
  const chartHelper = [...chartOut.keys()].find((path) => path.endsWith('/xl/worksheets/bentooChartData.xml'))!
  const chartData = _internals.readSheetCells(decode.decode(chartOut.get(chartHelper)), []).cells
  const liveData = _internals.readSheetCells(decode.decode(chartOut.get('xl/worksheets/sheet1.xml')), []).cells
  ok(chartData.find((cell) => cell.row === 2 && cell.col === 1)?.v === '40' && liveData.find((cell) => cell.row === 2 && cell.col === 1)?.v === '40', 'imported worksheet and added native chart helper share a fresh formula cache rather than raw20 or stale999')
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

  const basic: DashDoc = { format: 'bento/dash', version: 1, docId: 'offset', title: 'Offset', sheets: [{ id: 'data', name: 'Data', kind: 'table', columns: [{ id: 'value', name: 'Value', type: 'number' }], rids: [[1, 2]], data: { value: { enc: 'raw', v: [10, 20] } }, steps: [] }] }
  const simple = await readZip((await exportXlsx(basic)).bytes)
  const simpleXml = decode.decode(simple.get('xl/worksheets/sheet1.xml'))
  for (const mode of ['letterhead', 'headerless']) {
    const fixture = new Map(simple)
    const shifted = mode === 'letterhead' ? simpleXml.replace(/\br="([A-Z]*)(\d+)"/g, (_, col, row) => `r="${col}${Number(row) + 3}"`).replace('ref="A1:A3"', 'ref="A4:A6"')
      : simpleXml.replace(/<row r="1">[\s\S]*?<\/row>/, '').replace(/\br="([A-Z]*)(\d+)"/g, (_, col, row) => `r="${col}${Number(row) - 1}"`).replace('ref="A1:A3"', 'ref="A1:A2"')
    fixture.set('xl/worksheets/sheet1.xml', encode.encode(shifted))
    const offset = await loaded(await writeZip([...fixture].map(([name, data]) => ({ name, data }))), mode)
    offset.sheets.push({ id: 'own', name: 'Own', kind: 'table', columns: [{ id: 'v', name: 'V', type: 'number' }], data: { v: { enc: 'raw', v: [0] } }, rids: [[1, 1]], steps: [], cells: { 'v:1': { f: '=Data!A1' } } })
    offset.sheets.push({ id: 'summary', name: 'Summary', kind: 'canvas', cells: { A1: { f: '=Data!A1' }, B1: { f: '=Own!A1' } } })
    const output = await readZip((await exportXlsx(offset)).bytes)
    const summaryPath = [...output.keys()].find((name) => /bentoo-.*\/xl\/worksheets\/sheet3\.xml$/.test(name))!
    const ownPath = [...output.keys()].find((name) => /bentoo-.*\/xl\/worksheets\/sheet2\.xml$/.test(name))!
    const summary = decode.decode(output.get(summaryPath)), own = decode.decode(output.get(ownPath))
    const target = mode === 'letterhead' ? 'A5' : 'A1'
    ok(summary.includes(`<f>Data!${target}</f>`) && summary.includes('<f>Own!A2</f>') && own.includes(`<f>Data!${target}</f><v>10</v>`), `new-sheet formulas and caches map original ${mode} row coordinates, while new-sheet targets keep their header offset`)
  }

  const signed = await loaded(await signedPackage(source), 'signed')
  const signedNoop = await exportXlsx(signed)
  ok(!signedNoop.signaturesInvalidated && !signedNoop.findings.some((finding) => finding.code === 'signature-invalidated'), 'unchanged signed package produces no invalidation warning')
  ;(signed.sheets[0] as TableSheet).columns[0].w! += 7
  const signedEdit = await exportXlsx(signed)
  ok(signedEdit.signaturesInvalidated && signedEdit.findings.some((finding) => finding.code === 'signature-invalidated'), 'metadata-only edits propagate original OPC signature invalidation to a visible finding')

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
