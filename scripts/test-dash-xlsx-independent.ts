#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Import a committed openpyxl package, edit a real projected data cell, save
// through the document intake and verify source features the grid cannot model.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { importXlsx, exportXlsx } from '../dash/src/xlsx.ts'
import { parseDoc, type DashDoc } from '../dash/src/model.ts'
import { readZip } from '../dash/src/zip.ts'
import { parseXml, descendants, attr } from '../convert/src/xml.ts'

const source = new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
const original = await readZip(source)
const imported = await importXlsx(source, { names: true, source: 'Independent fixture', idPrefix: 'independent' })
assert(imported.assets && Object.keys(imported.assets).length >= 1, 'source retention is the default')
const doc: DashDoc = {
  format: 'bento/dash', version: 1, docId: 'keep-this-identity', title: 'Independent import',
  sheets: imported.sheets, assets: imported.assets, names: imported.names, excelSources: imported.sources,
}
const sales = doc.sheets.find(s => s.name === 'Sales 中文')!
assert.equal(sales.kind, 'table')
if (sales.kind !== 'table') throw new Error('fixture must project a dataset')
const column = sales.columns.find(c => c.name === 'Amount')!
assert(column, 'independent headers import correctly')
const rid = sales.rids[0][0]
const editedKey = `${column.id}:${rid}`
sales.cells = { ...sales.cells, [editedKey]: { ...sales.cells?.[editedKey], v: 99 } }
const read = parseDoc(JSON.stringify(doc))
assert(read.ok, 'full source and baseline survive the real single-file intake')
if (!read.ok) throw new Error('intake rejected independent workbook')
assert.equal(read.doc.docId, doc.docId)
let requests = 0
const prior = globalThis.fetch
globalThis.fetch = async () => { requests++; throw new Error('no network allowed') }
try {
  const result = await exportXlsx(read.doc)
  assert.equal(result.extension, 'xlsx')
  const output = await readZip(result.bytes)
  const protectedParts = [...original.keys()].filter(name =>
    /^(?:xl\/(?:charts|drawings|media|comments|tables)\/|xl\/styles\.xml$|xl\/worksheets\/_rels\/|xl\/worksheets\/sheet2\.xml$)/.test(name))
  for (const name of protectedParts) assert.deepEqual(output.get(name), original.get(name), `${name} survives byte-for-byte`)
  assert(protectedParts.some(name => name.startsWith('xl/charts/')), 'fixture actually contains native charts')
  assert(protectedParts.some(name => name.startsWith('xl/media/')), 'fixture actually contains picture bytes')
  assert(protectedParts.some(name => name.includes('comment')), 'fixture actually contains comments')
  const text = (name: string) => new TextDecoder().decode(output.get(name)!)
  const sheet = text('xl/worksheets/sheet1.xml')
  const edited = /<c\b[^>]*\br="B2"[^>]*>([\s\S]*?)<\/c>/.exec(sheet)?.[1]
  assert(edited?.includes('<v>99</v>'), 'edited model cell maps back to original B2')
  assert(sheet.includes('STDEV.S(B2:B4)'), 'original prefixed formula source survives')
  assert(sheet.includes('conditionalFormatting') && sheet.includes('tablePart'), 'conditional formatting and table binding remain present')
  assert(text('xl/workbook.xml').includes('SalesAmounts'), 'defined names survive')
  read.doc.chart = { sheet: sales.id, binding: { x: sales.columns[0].id, series: [column.id], kind: 'bar', aggregate: 'sum', title: 'Added native chart' } }
  const added = await readZip((await exportXlsx(read.doc)).bytes)
  assert.deepEqual(added.get('xl/charts/chart1.xml'), original.get('xl/charts/chart1.xml'), 'adding an authored chart retains original chart bytes')
  assert.deepEqual(added.get('xl/media/image1.png'), original.get('xl/media/image1.png'), 'adding a chart retains original picture bytes')
  assert.equal([...added.keys()].filter(name => /\/charts\/[^/]+\.xml$/.test(name)).length, 2, 'source and authored charts coexist as two native chart parts')
  const styledSheet = read.doc.sheets.find(s => s.id === sales.id)!
  if (styledSheet.kind !== 'table') throw new Error('fixture must remain a dataset')
  styledSheet.cells = { ...styledSheet.cells, [editedKey]: { ...styledSheet.cells?.[editedKey], bold: false } }
  const styled = await readZip((await exportXlsx(read.doc)).bytes)
  const ns = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
  const styledXml = parseXml(new TextDecoder().decode(styled.get('xl/worksheets/sheet1.xml')!))
  const styledCell = descendants(styledXml, ns, 'c').find(c => attr(c, 'r') === 'B2')!
  const styleRoot = parseXml(new TextDecoder().decode(styled.get('xl/styles.xml')!))
  const children = (node: typeof styleRoot, local: string) => node.children.filter((child): child is typeof styleRoot => typeof child !== 'string' && child.ns === ns && child.local === local)
  const styleIndex = Number(attr(styledCell, 's') ?? 0)
  const xf = children(descendants(styleRoot, ns, 'cellXfs')[0], 'xf')[styleIndex]
  const font = children(descendants(styleRoot, ns, 'fonts')[0], 'font')[Number(attr(xf, 'fontId') ?? 0)]
  assert.equal(attr(descendants(font, ns, 'sz')[0], 'val'), '13', 'changing bold preserves original unmodeled font size')
  assert.equal(attr(descendants(font, ns, 'name')[0], 'val'), 'Calibri', 'changing bold preserves original font face')
  const bold = descendants(font, ns, 'b')[0]
  assert(!bold || ['0', 'false'].includes(attr(bold, 'val') ?? ''), 'the requested bold removal still takes effect')
  assert.equal(requests, 0, 'external image and hyperlink relationships are never fetched')
  console.log(`Independent Excel round-trip: ${protectedParts.length} original object/style parts retained; edited B2, source formula, names, original font details and added native chart verified`)
} finally { globalThis.fetch = prior }
