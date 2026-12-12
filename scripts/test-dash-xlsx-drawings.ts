#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Actual OOXML packages: native editable charts refer to a hidden data sheet,
// drawing/media relationships resolve, and raster bytes are never fetched.
import { exportXlsx, _internals } from '../dash/src/xlsx.ts'
import { readZip } from '../dash/src/zip.ts'
import { parseXml, descendants, textOf, attr } from '../convert/src/xml.ts'
import type { DashDoc, TableSheet } from '../dash/src/model.ts'
import { addXlsxDrawings } from '../dash/src/xlsx-drawing.ts'

let checks = 0, failures = 0
function ok(value: unknown, label: string) { checks++; if (!value) failures++; console.log(`  ${value ? 'ok  ' : 'FAIL'} ${label}`) }
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2ioAAAAASUVORK5CYII='
const sheet: TableSheet = {
  id: 'data', name: 'Data 中文', kind: 'table', rids: [[1, 4]], steps: [],
  columns: [{ id: 'region', name: 'Region', type: 'text' }, { id: 'sales', name: 'Sales', type: 'number' }, { id: 'rate', name: 'Rate', type: 'percent' }],
  data: { region: { enc: 'raw', v: ['North', 'North', 'South', 'East'] }, sales: { enc: 'raw', v: [10, 5, 20, null] }, rate: { enc: 'raw', v: [0.1, 0.2, 0.3, 0.4] } },
}
const doc: DashDoc = {
  format: 'bento/dash', version: 1, docId: 'authored-native-xlsx', title: 'Native charts',
  chart: { sheet: 'data', binding: { x: 'region', series: ['sales'], kind: 'bar', aggregate: 'sum', title: '销售 😀', colors: { sales: '#123abc' } } },
  views: [{ id: 'v', name: 'Views', w: 12, h: 10, tiles: [
    { id: 'line', kind: 'chart', x: 0, y: 0, w: 6, h: 4, chart: 'line', bind: { sheet: 'data', x: 'region', series: ['rate'], agg: 'none' }, title: 'Percent line' },
    { id: 'pie', kind: 'chart', x: 6, y: 0, w: 6, h: 4, chart: 'pie', bind: { sheet: 'data', x: 'region', series: ['sales'], agg: 'sum' }, title: 'Pie' },
  ] }],
  sheets: [sheet, { id: 'canvas', name: 'Picture', kind: 'canvas', cells: { A1: { v: '=SUM(1,2)' } }, images: [{ id: 'picture', src: `data:image/png;base64,${png}`, alt: '图 < & " 😀', x: 20, y: 30, w: 200, h: 100 }] }],
}
const before = JSON.stringify(doc)
let network = 0
const fetch = globalThis.fetch
globalThis.fetch = async () => { network++; throw new Error('offline export') }
try {
  const { bytes } = await exportXlsx(doc)
  const parts = await readZip(bytes)
  const decode = new TextDecoder()
  const part = (name: string) => decode.decode(parts.get(name)!)
  for (const [name, data] of parts) if (name.endsWith('.xml') || name.endsWith('.rels')) parseXml(decode.decode(data))
  ok(true, 'every actual XML part is namespace-valid and well-formed')
  ok(JSON.stringify(doc) === before && network === 0, 'chart and image export is offline and never mutates document data')
  const chartPaths = [...parts.keys()].filter((name) => name.startsWith('xl/charts/') && name.endsWith('.xml'))
  ok(chartPaths.length === 3, 'open chart and both dashboard chart tiles become native chart parts')
  const C = 'http://schemas.openxmlformats.org/drawingml/2006/chart'
  const charts = chartPaths.map((name) => parseXml(part(name)))
  ok(descendants(charts[0], C, 'barChart').length === 1 && descendants(charts[2], C, 'pieChart').length === 1, 'bar and pie chart structures remain native DrawingML')
  ok(descendants(charts[0], C, 'numRef').length > 0 && descendants(charts[0], C, 'f').some((ref) => textOf(ref).includes('__bentoo_chart_data')), 'chart series reference an editable worksheet range instead of an image')
  const cache = descendants(charts[0], C, 'numCache')[0]
  const points = descendants(cache, C, 'pt')
  ok(points.some((point) => attr(point, 'idx') === '0' && textOf(point) === '15') && points.some((point) => attr(point, 'idx') === '1' && textOf(point) === '20') && !points.some((point) => attr(point, 'idx') === '2'), 'aggregated chart cache matches app values and preserves missing data as a gap')
  ok(part(chartPaths[0]).includes('123abc') && part(chartPaths[0]).includes('销售 😀'), 'chart title, Unicode and authored series color reach native XML')
  ok(part('xl/workbook.xml').includes('state="hidden"') && parts.has('xl/worksheets/bentooChartData.xml'), 'derived chart values live in one hidden data worksheet')
  const data = _internals.readSheetCells(part('xl/worksheets/bentooChartData.xml'), []).cells
  ok(data.some((cell) => cell.t === 'inlineStr' && cell.text === 'North') && data.some((cell) => cell.v === '15'), 'helper worksheet stores categories and exact aggregate numbers')
  const media = [...parts.keys()].find((name) => name.startsWith('xl/media/'))!
  ok(Buffer.from(parts.get(media)!).toString('base64') === png, 'embedded picture bytes survive export exactly')
  const imageDrawing = [...parts.keys()].filter((name) => /^xl\/drawings\/[^/]+\.xml$/.test(name)).map(part).find((xml) => xml.includes('<xdr:pic>'))!
  ok(imageDrawing.includes('descr="图 &lt; &amp; &quot; 😀"') && imageDrawing.includes('cx="1905000"') && imageDrawing.includes('x="190500"'), 'picture alt text escapes safely and geometry uses 9525 EMU per CSS pixel')
  const relNames = [...parts.keys()].filter((name) => name.endsWith('.rels'))
  let resolved = true
  for (const name of relNames) {
    const base = name === '_rels/.rels' ? '' : name.replace(/_rels\/[^/]+\.rels$/, '')
    for (const rel of _internals.elements(part(name), 'Relationship')) {
      const target = _internals.attr(rel.a, 'Target')!
      if (_internals.attr(rel.a, 'TargetMode') === 'External') continue
      const segments: string[] = []
      for (const segment of (target.startsWith('/') ? target : base + target).split('/')) {
        if (segment === '..') segments.pop(); else if (segment && segment !== '.') segments.push(segment)
      }
      if (!parts.has(segments.join('/'))) resolved = false
    }
  }
  ok(resolved, 'every package, worksheet, drawing and chart relationship resolves to an existing part')
  const shared = _internals.readSharedStrings(part('xl/sharedStrings.xml'))
  const literal = _internals.readSheetCells(part('xl/worksheets/sheet2.xml'), shared).cells[0]
  ok(literal.t === 's' && literal.text === '=SUM(1,2)' && !literal.f, 'including drawings never turns ordinary cell text into a formula')
  const scatterDoc = structuredClone(doc)
  scatterDoc.views = undefined
  scatterDoc.chart!.binding = { x: 'sales', series: ['rate'], kind: 'scatter', aggregate: 'none' }
  const scatterParts = await readZip((await exportXlsx(scatterDoc)).bytes)
  const scatterData = _internals.readSheetCells(decode.decode(scatterParts.get('xl/worksheets/bentooChartData.xml')), []).cells
  const firstX = scatterData.find((cell) => cell.row === 1 && cell.col === 0)
  ok(firstX?.t === '' && firstX.v === '10', 'scatter x-values are numeric worksheet cells as well as numeric chart caches')
  const formulaDoc = structuredClone(doc)
  formulaDoc.views = undefined
  const formulaSheet = formulaDoc.sheets[0] as TableSheet
  formulaSheet.cells = { 'sales:3': { f: '=B1*4', v: 999 } }
  formulaDoc.chart!.binding = { x: 'region', series: ['sales'], kind: 'bar', aggregate: 'none' }
  const formulaParts = await readZip((await exportXlsx(formulaDoc)).bytes)
  const formulaRows = _internals.readSheetCells(decode.decode(formulaParts.get('xl/worksheets/sheet1.xml')), []).cells
  const helperRows = _internals.readSheetCells(decode.decode(formulaParts.get('xl/worksheets/bentooChartData.xml')), []).cells
  const formulaChart = parseXml(decode.decode(formulaParts.get('xl/charts/chart1.xml')))
  ok(formulaRows.find((cell) => cell.row === 3 && cell.col === 1)?.v === '40'
    && helperRows.find((cell) => cell.row === 3 && cell.col === 1)?.v === '40'
    && descendants(descendants(formulaChart, C, 'numCache')[0], C, 'pt').some((point) => attr(point, 'idx') === '2' && textOf(point) === '40'),
  'native chart cache and editable helper cells use fresh per-cell formula results over raw values and stale overrides')
  const columnDoc = structuredClone(doc)
  columnDoc.views = undefined
  const columnSheet = columnDoc.sheets[0] as TableSheet
  columnSheet.columns[2].formula = 'Sales * 2'
  columnSheet.data.rate = { enc: 'raw', v: [999, 999, 999, 999] }
  columnDoc.chart!.binding = { x: 'region', series: ['rate'], kind: 'bar', aggregate: 'none' }
  const columnParts = await readZip((await exportXlsx(columnDoc)).bytes)
  const columnRows = _internals.readSheetCells(decode.decode(columnParts.get('xl/worksheets/sheet1.xml')), []).cells
  const columnHelper = _internals.readSheetCells(decode.decode(columnParts.get('xl/worksheets/bentooChartData.xml')), []).cells
  ok(columnRows.find((cell) => cell.row === 1 && cell.col === 2)?.v === '20'
    && columnHelper.find((cell) => cell.row === 1 && cell.col === 1)?.v === '20',
  'column formulas calculate once for worksheet and native chart export without an active UI computed cache')
  const wide = { ...sheet, rids: [[1, 100_000]], columns: Array.from({ length: 100 }, (_, i) => ({ id: `c${i}`, name: `C${i}`, type: 'number' })),
    data: new Proxy({}, { get() { throw new Error('data must not be read before the chart budget check') } }) } as TableSheet
  let budgetError = ''
  try {
    addXlsxDrawings([], { ...doc, sheets: [wide], views: undefined, chart: { sheet: wide.id, binding: { x: 'c0', series: wide.columns.slice(1).map((col) => col.id), kind: 'bar' } } }, [])
  } catch (error) { budgetError = (error as Error).message }
  ok(budgetError.includes('point budget'), 'row × series chart budget is checked before materializing any source columns')
} finally { globalThis.fetch = fetch }
console.log(`\ndash native XLSX drawings: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
