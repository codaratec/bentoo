#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Read the actual ZIP/OOXML, not writer helpers: a sparse spreadsheet has no
// synthetic header and the last Excel cell must cost one cell, not its rectangle.
import { exportXlsx, importXlsx, _internals } from '../dash/src/xlsx.ts'
import { readZip } from '../dash/src/zip.ts'
import { readCell } from '../dash/src/store.ts'
import type { CanvasSheet, DashDoc, TableSheet } from '../dash/src/model.ts'

let checks = 0, failures = 0
function ok(test: unknown, message: string) {
  checks++
  if (!test) failures++
  console.log(`  ${test ? 'ok  ' : 'FAIL'} ${message}`)
}
const canvas: CanvasSheet = {
  id: 'canvas', name: '预算/中文', kind: 'canvas', frozen: { rows: 2, cols: 1 },
  cols: { A: 145, C: 103 }, rows: { '3': 40 },
  cells: {
    A1: { v: '中文 😀', bold: true, color: '#123456', bg: '#ffddaa', wrap: true, align: 'right', border: 'b', borderStyle: 'dashed' },
    C3: { v: 12.5, format: '0.00' }, D3: { v: false }, E3: { v: 0 },
    A4: { v: '=SUM(C3,100)' }, B4: { v: '+CMD' }, C4: { v: '#DIV/0!' },
    A5: { v: '2026-12-01', format: 'yyyy-mm-dd' }, B5: { v: '2026-12-01' },
    C5: { v: '14:30:00', format: 'hh:mm:ss' }, D5: { v: '1900-01-01', format: 'yyyy-mm-dd' },
    E5: { v: '2026-12-01T14:30:00', format: 'yyyy-mm-dd hh:mm:ss' },
    A6: { f: '=C3*2' }, B6: { f: '=IF(D3,"yes","no")' }, C6: { f: '=C3>10' },
    D6: { f: '="2026-12-01"' }, E6: { f: '=DATE(2026,12,1)' },
    A7: { f: "='Sales?'!C1+Tax" }, B7: { f: '=SUM(SalesRange)' },
    C7: { f: "='Sales?'!B1", v: 999 }, D7: { f: '=WEBSERVICE("https://invalid.test")', v: 'stale' },
    A8: { f: '=TRANSPOSE(C3:E3)' },
    H10: { v: 'first' }, '7,9': { v: 'last alias' },
  },
}
const table: TableSheet = {
  id: 'table', name: 'Sales?', kind: 'table', rids: [[1, 2]], steps: [], totals: { c: 'sum' },
  columns: [
    { id: 'a', name: 'A', type: 'number' },
    { id: 'b', name: 'Hidden', type: 'number', hidden: true },
    { id: 'c', name: 'C', type: 'number' },
    { id: 'calc', name: 'Computed', type: 'number', formula: 'C*2' },
  ],
  data: { a: { enc: 'raw', v: [1, 2] }, b: { enc: 'raw', v: [100, 200] }, c: { enc: 'raw', v: [3, 4] } },
}
const doc: DashDoc = {
  format: 'bento/dash', version: 1, policy: 'bento-dash-1', docId: 'identity-stays', title: 'Mixed',
  modified: '2026-12-01T00:00:00Z',
  names: { Tax: { v: 0.2, note: 'quoted "note"' }, SalesRange: { ref: "'Sales?'!C1:C2" }, Missing: { ref: 'Absent!A1' } },
  sheets: [canvas, table, { id: 'empty', name: '预算-中文', kind: 'canvas', cells: {} }],
}
const before = JSON.stringify(doc)
const result = await exportXlsx(doc, { computed: { table: new Map([['calc', [6, 8]]]) } })
ok(JSON.stringify(doc) === before && doc.docId === 'identity-stays', 'export never mutates document, aliases, or identity')
const pkg = await readZip(result.bytes)
const decode = new TextDecoder()
const part = (name: string) => decode.decode(pkg.get(name)!)
const shared = _internals.readSharedStrings(part('xl/sharedStrings.xml'))
const sheet1 = part('xl/worksheets/sheet1.xml')
const parsed = _internals.readSheetCells(sheet1, shared)
const at = (row: number, col: number) => parsed.cells.find((cell) => cell.row === row - 1 && cell.col === col - 1)
const workbook = part('xl/workbook.xml')
ok([...workbook.matchAll(/<sheet name="([^"]+)"/g)].map((m) => m[1]).join('|') === '预算-中文|Sales-|预算-中文 2', 'mixed sheet order and sanitized unique names are retained')
ok(at(1, 1)?.text === '中文 😀' && at(3, 3)?.v === '12.5' && !at(2, 1), 'canvas coordinates have no injected dataset header or filled rectangle')
ok(at(3, 4)?.t === 'b' && at(3, 4)?.v === '0' && at(3, 5)?.v === '0', 'false and zero retain their numeric/boolean types')
ok(at(4, 1)?.t === 's' && at(4, 1)?.text === '=SUM(C3,100)' && !at(4, 1)?.f && at(4, 2)?.t === 's', 'ordinary formula-looking text cannot become a live formula')
ok(at(4, 3)?.t === 's', 'ordinary error-looking text also remains text')
ok(Number(at(5, 1)?.v) === 46357 && at(5, 2)?.t === 's' && at(5, 2)?.text === '2026-12-01', 'formatted ISO dates become serials; forced date-looking text stays text')
ok(Number(at(5, 3)?.v) === 14.5 / 24 && at(5, 4)?.v === '1' && Math.abs(Number(at(5, 5)?.v) - (46357 + 14.5 / 24)) < 1e-10, 'time, datetime and Excel 1900 seam preserve their serials')
ok(at(6, 1)?.f === 'C3*2' && at(6, 1)?.v === '25', 'compatible scalar formula stays live with a fresh cached value')
ok(at(6, 2)?.t === 'str' && at(6, 2)?.text === 'no' && at(6, 3)?.t === 'b' && at(6, 3)?.v === '1', 'formula text and boolean caches have valid OOXML types')
ok(at(6, 4)?.t === 'str' && at(6, 4)?.text === '2026-12-01' && Number(at(6, 5)?.v) === 46357, 'formula string literal stays text while DATE() exports a date serial')
ok(at(7, 1)?.f === "'Sales-'!C2+Tax" && Number(at(7, 1)?.v) === 3.2, 'cross-dataset references shift header and worksheet name while preserving hidden columns')
ok(at(7, 2)?.f === 'SUM(SalesRange)' && Number(at(7, 2)?.v) === 7 && workbook.includes("'Sales-'!C2:C3"), 'defined ranges retain their exported coordinates and cached value')
ok(workbook.includes('name="Tax"') && workbook.includes('comment="quoted &quot;note&quot;"') && !workbook.includes('name="Missing"'), 'supported defined name values and notes survive; broken name produces a finding')
ok(at(7, 3)?.f === "'Sales-'!B2" && at(7, 3)?.v === '100' && part('xl/worksheets/sheet2.xml').includes('hidden="1"'), 'hidden column and its reference both survive as native Excel content')
ok(at(7, 4)?.f === 'WEBSERVICE("https://invalid.test")' && at(7, 4)?.t === 'e' && at(7, 4)?.text !== 'stale', 'authored unhandled formula source is retained with a computed error; it is never executed here')
ok(at(8, 1)?.f === 'TRANSPOSE(C3:E3)' && sheet1.includes('t="array" ref="A8:A10"') && at(8, 1)?.v === '12.5' && at(9, 1)?.t === 'b' && at(10, 1)?.v === '0', 'array formula source, array extent and generated cached outputs all survive')
ok(at(10, 8)?.text === 'last alias', 'legacy col,row alias normalizes with last-entry-wins parity')
ok(parsed.pane.rows === 2 && parsed.pane.cols === 1 && parsed.widths.get(0) === 145 && /<row r="3" ht="30" customHeight="1">/.test(sheet1), 'canvas pane, column widths and pixel-to-point row heights survive')
const styles = part('xl/styles.xml')
ok(styles.includes('wrapText="1" horizontal="right"') && styles.includes('rgb="FF123456"') && styles.includes('style="dashed"'), 'canvas wrap/alignment/font/fill/border appearance reaches styles.xml')
const tableCells = _internals.readSheetCells(part('xl/worksheets/sheet2.xml'), shared).cells
ok(tableCells.find((c) => c.row === 0 && c.col === 0)?.text === 'A' && tableCells.find((c) => c.row === 1 && c.col === 3)?.v === '6', 'dataset header and supplied computed columns still export')
ok(pkg.has('xl/tables/table2.xml') && !pkg.has('xl/tables/table1.xml') && part('xl/worksheets/sheet3.xml').includes('<sheetData></sheetData>'), 'mixed package relationships align with actual table sheet, and empty canvas is valid')
ok(result.findings.some((f) => f.code === 'formula-values') && result.findings.some((f) => f.code === 'defined-name'), 'lossy formulas and omitted names are reported')

// Re-import typed cells through the real reader. Imported worksheets remain
// datasets today; this assertion does not pretend canvas model round-trip exists.
const values: CanvasSheet = { id: 'values', name: 'Values', kind: 'canvas', cells: { A1: { v: 'hello' }, B1: { v: 7.5 }, C1: { v: true }, D1: { v: '2026-12-01', format: 'yyyy-mm-dd' } } }
const again = await importXlsx((await exportXlsx({ ...doc, names: undefined, sheets: [values] })).bytes, { header: false })
ok(again.sheets.length === 1 && readCell(again.sheets[0].data[again.sheets[0].columns[0].id], 0) === 'hello' && readCell(again.sheets[0].data[again.sheets[0].columns[1].id], 0) === 7.5, 'actual XLSX import recovers exported text and numbers')
ok(readCell(again.sheets[0].data[again.sheets[0].columns[2].id], 0) === true && readCell(again.sheets[0].data[again.sheets[0].columns[3].id], 0) === '2026-12-01', 'actual XLSX import recovers exported booleans and dates')

const sparse: CanvasSheet = { id: 'sparse', name: 'Sparse', kind: 'canvas', cells: { A1: { v: 'start' }, XFD1048576: { v: 'end' }, XFE1: { v: 'bad' }, A1048577: { v: 'bad' }, '-1,0': { v: 'bad' } } }
const edge = await exportXlsx({ ...doc, names: undefined, sheets: [sparse] }, { store: true })
const edgePkg = await readZip(edge.bytes)
const edgeXml = decode.decode(edgePkg.get('xl/worksheets/sheet1.xml')!)
ok(edge.bytes.length < 10_000 && (edgeXml.match(/<c /g) ?? []).length === 2 && edgeXml.includes('r="XFD1048576"'), 'last legal Excel cell is sparse and out-of-bounds cells do not allocate a rectangle')
ok(edge.findings.some((f) => f.code === 'canvas-bounds' && f.message.includes('3')), 'out-of-bounds positions produce a quantified finding')
sparse.cells.B1 = { f: '=SUM(A1:XFD1048576)' }
sparse.cells.C1 = { f: '=TRANSPOSE(A1:XFD1048576)', v: 'stale' }
const bounded = await exportXlsx({ ...doc, names: undefined, sheets: [sparse] }, { store: true })
const boundedXml = decode.decode((await readZip(bounded.bytes)).get('xl/worksheets/sheet1.xml')!)
ok(bounded.findings.some((f) => f.message.includes('calculation budget')) && boundedXml.includes('<f>SUM(A1:XFD1048576)</f>') && boundedXml.includes('<f>TRANSPOSE(A1:XFD1048576)</f>') && !boundedXml.includes('stale'), 'huge sparse formula rectangles stop before traversal; all authored formula sources remain available for Excel')

const many: CanvasSheet = { id: 'many', name: 'Many', kind: 'canvas', cells: {} }
for (let row = 1; row <= 200_001; row++) many.cells[`A${row}`] = row === 200_001 ? { v: 'over budget' } : {}
const capped = await exportXlsx({ ...doc, names: undefined, sheets: [many] }, { store: true })
ok(capped.bytes.length < 10_000 && capped.findings.some((f) => f.code === 'canvas-bounds' && f.message.includes('1 cell')), 'sparse stored-cell count is fenced before recalculation or XML output')

const placed = { ...table, placed: { on: canvas.id, r: 0, c: 10 } }
const placement = await exportXlsx({ ...doc, names: undefined, sheets: [canvas, placed] })
ok(placement.findings.some((f) => f.code === 'placed-table'), 'placed datasets exported separately are explicitly reported')

console.log(`\ndash canvas xlsx: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
