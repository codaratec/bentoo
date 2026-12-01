// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Native spreadsheet DrawingML for authored chart bindings and embedded images.
// Imported drawings are retained by xlsx-package.ts; no external URI is fetched.
import { optionFor, axisFormat, type ChartBinding } from './chart.ts'
import { readCell } from './store.ts'
import { colToLetters, quoteSheet } from './a1.ts'
import type { CanvasSheet, DashDoc, TableSheet } from './model.ts'
import type { ZipEntry } from './zip.ts'
import type { CellRecalc } from './cellformula.ts'

const M = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
const R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const P = 'http://schemas.openxmlformats.org/package/2006/relationships'
const A = 'http://schemas.openxmlformats.org/drawingml/2006/main'
const C = 'http://schemas.openxmlformats.org/drawingml/2006/chart'
const D = 'http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing'
const enc = new TextEncoder(), dec = new TextDecoder()
const x = (value: unknown) => String(value ?? '').replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '')
  .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
const DECL = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
export class XlsxDrawingError extends Error {
  readonly code: 'budget' | 'image'
  constructor(code: 'budget' | 'image', message: string) { super(message); this.name = 'XlsxDrawingError'; this.code = code }
}
interface Worksheet { id: string; name: string; part: string }
interface Series { name: string; data: Array<number | null> }
interface Chart { sheet: string; title: string; kind: string; cats: string[]; series: Series[]; colors: string[]; legend: boolean; format: string }

function chartsFor(doc: DashDoc, computed: Record<string, Map<string, unknown[]>>, calculated?: Map<string, CellRecalc>): Chart[] {
  const plans: Array<{ sheet: string; bind: ChartBinding; title?: string }> = []
  if (doc.chart) plans.push({ sheet: doc.chart.sheet, bind: doc.chart.binding })
  for (const view of doc.views ?? []) for (const tile of view.tiles ?? []) {
    if (tile.kind !== 'chart' || !tile.bind?.sheet || !tile.bind.x || !tile.bind.series?.length) continue
    plans.push({ sheet: tile.bind.sheet, title: tile.title, bind: {
      x: tile.bind.x, series: tile.bind.series,
      kind: tile.chart === 'line' || tile.chart === 'pie' ? tile.chart : 'bar',
      aggregate: tile.bind.agg === 'avg' || tile.bind.agg === 'count' || tile.bind.agg === 'none' ? tile.bind.agg : 'sum',
    } })
  }
  let remaining = 200_000
  return plans.flatMap(({ sheet: id, bind, title }) => {
    const sheet = doc.sheets.find((s): s is TableSheet => s.id === id && s.kind === 'table')
    if (!sheet || !bind || !Array.isArray(bind.series)) return []
    const count = sheet.rids.reduce((n, [, rows]) => n + rows, 0)
    const bound = new Set([bind.x, ...bind.series])
    const points = Math.max(1, count) * (bound.size + 1)
    if (!Number.isSafeInteger(count) || count < 0 || !Number.isSafeInteger(points) || points > remaining) throw new XlsxDrawingError('budget', 'A chart exceeds the Excel export point budget.')
    remaining -= points
    const rids = sheet.rids.flatMap(([start, rows]) => Array.from({ length: rows }, (_, index) => start + index))
    const values = new Map<string, unknown[]>()
    for (let index = 0; index < sheet.columns.length; index++) {
      const col = sheet.columns[index]
      if (!bound.has(col.id)) continue
      values.set(col.id, Array.from({ length: count }, (_, row) => {
      const override = sheet.cells?.[`${col.id}:${rids[row]}`]
      const fresh = calculated?.get(id)?.values, key = `${index},${row}`
      return fresh?.has(key) ? fresh.get(key) : override && Object.hasOwn(override, 'v') ? override.v : computed[id]?.get(col.id)?.[row] ?? readCell(sheet.data[col.id], row)
      }))
    }
    const option = optionFor(sheet, bind, values)
    const data = option.series as Array<{ type?: string; name?: string; data?: unknown[] }>
    if (!data?.length) return []
    const kind = data[0].type ?? bind.kind
    const axis = axisFormat(sheet, bind.series)
    let cats: string[], series: Series[]
    if (kind === 'pie') {
      const points = (data[0].data ?? []) as Array<{ name?: unknown; value?: unknown }>
      cats = points.map((point) => String(point.name ?? ''))
      series = [{ name: sheet.columns.find((c) => c.id === bind.series[0])?.name ?? '', data: points.map((point) => typeof point.value === 'number' && Number.isFinite(point.value) ? point.value : null) }]
    } else {
      cats = ((option.xAxis as { data?: unknown[] })?.data ?? []).map(String)
      series = data.map((s) => ({ name: s.name ?? '', data: (s.data ?? []).map((v) => typeof v === 'number' && Number.isFinite(v) ? v / axis.scale : null) }))
    }
    if (cats.length > 200_000) throw new XlsxDrawingError('budget', 'A chart exceeds the Excel export point budget.')
    return [{ sheet: id, title: title ?? bind.title ?? sheet.name, kind, cats, series,
      colors: Array.isArray(option.color) ? option.color.map(String) : [], legend: option.legend !== undefined, format: axis.pattern || 'General' }]
  })
}

function chartXml(chart: Chart, helper: string, first: number, index: number): string {
  const ref = (col: number) => `${quoteSheet(helper)}!$${colToLetters(col)}$2:$${colToLetters(col)}$${Math.max(2, chart.cats.length + 1)}`
  const labels = `<c:strRef><c:f>${x(ref(first))}</c:f><c:strCache><c:ptCount val="${chart.cats.length}"/>` +
    chart.cats.map((value, i) => `<c:pt idx="${i}"><c:v>${x(value)}</c:v></c:pt>`).join('') + '</c:strCache></c:strRef>'
  const numberRef = (col: number, data: Array<number | null>) => `<c:numRef><c:f>${x(ref(col))}</c:f><c:numCache><c:formatCode>${x(chart.format)}</c:formatCode><c:ptCount val="${data.length}"/>` +
    data.map((value, i) => value === null ? '' : `<c:pt idx="${i}"><c:v>${value}</c:v></c:pt>`).join('') + '</c:numCache></c:numRef>'
  const series = chart.series.map((series, i) => {
    const color = /^#[0-9a-f]{6}$/i.test(chart.colors[i] ?? '') ? chart.colors[i].slice(1) : ['45679C', 'D48D45', '549179'][i % 3]
    return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/><c:tx><c:v>${x(series.name)}</c:v></c:tx><c:spPr><a:solidFill><a:srgbClr val="${color}"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="${color}"/></a:solidFill></a:ln></c:spPr>` +
      (chart.kind === 'scatter' ? `<c:xVal>${numberRef(first, chart.cats.map((v) => Number.isFinite(Number(v)) ? Number(v) : null))}</c:xVal><c:yVal>${numberRef(first + i + 1, series.data)}</c:yVal>`
        : `<c:cat>${labels}</c:cat><c:val>${numberRef(first + i + 1, series.data)}</c:val>`) + '</c:ser>'
  }).join('')
  const pie = chart.kind === 'pie', scatter = chart.kind === 'scatter', line = chart.kind === 'line'
  const kind = pie ? 'pieChart' : scatter ? 'scatterChart' : line ? 'lineChart' : 'barChart'
  const axisA = index * 2 + 1, axisB = index * 2 + 2
  const axis = (id: number, cross: number, value: boolean, pos: string) => `<c:${value ? 'valAx' : 'catAx'}><c:axId val="${id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="${pos}"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="${cross}"/><c:crosses val="autoZero"/>${value ? '<c:crossBetween val="between"/>' : '<c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/>'}</c:${value ? 'valAx' : 'catAx'}>`
  return `${DECL}<c:chartSpace xmlns:c="${C}" xmlns:a="${A}" xmlns:r="${R}"><c:lang val="en-US"/><c:chart>` +
    `<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>${x(chart.title)}</a:t></a:r></a:p></c:rich></c:tx></c:title><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/>` +
    `<c:${kind}>${pie ? '<c:varyColors val="1"/>' : scatter ? '<c:scatterStyle val="lineMarker"/>' : line ? '<c:grouping val="standard"/>' : '<c:barDir val="col"/><c:grouping val="clustered"/>'}${series}` +
    (!pie ? `<c:axId val="${axisA}"/><c:axId val="${axisB}"/>` : '') + `</c:${kind}>` +
    (!pie ? axis(axisA, axisB, scatter, 'b') + axis(axisB, axisA, true, 'l') : '') +
    `</c:plotArea>${chart.legend ? '<c:legend><c:legendPos val="b"/><c:layout/></c:legend>' : ''}<c:plotVisOnly val="0"/><c:dispBlanksAs val="gap"/><c:showDLblsOverMax val="0"/></c:chart></c:chartSpace>`
}

/** Augment a freshly generated workbook. Only embedded raster image bytes are
 * decoded. Source-package retention handles every imported DrawingML variant. */
export function addXlsxDrawings(
  entries: ZipEntry[], doc: DashDoc, worksheets: Worksheet[], computed: Record<string, Map<string, unknown[]>> = {},
  calculated?: Map<string, CellRecalc>,
): { charts: number; images: number } {
  const parts = new Map(entries.map((entry) => [entry.name, entry.data]))
  const get = (name: string) => parts.has(name) ? dec.decode(parts.get(name)!) : ''
  const put = (name: string, xml: string) => parts.set(name, enc.encode(xml))
  const type = (part: string, mime: string) => put('[Content_Types].xml', get('[Content_Types].xml').replace('</Types>', `<Override PartName="/${x(part)}" ContentType="${mime}"/></Types>`))
  const charts = chartsFor(doc, computed, calculated)
  let helper = '__bentoo_chart_data', suffix = 1
  while (worksheets.some((sheet) => sheet.name.toLowerCase() === helper.toLowerCase())) helper = `__bentoo_chart_data_${suffix++}`
  const dataRows = new Map<number, string[]>(), bySheet = new Map<string, Array<{ chart: Chart; part: string; index: number }>>()
  let column = 0
  for (let i = 0; i < charts.length; i++) {
    const chart = charts[i]
    if (column + chart.series.length >= 16_384) throw new XlsxDrawingError('budget', 'Chart export data exceeds Excel column limits.')
    const part = `xl/charts/chart${i + 1}.xml`
    put(part, chartXml(chart, helper, column, i + 1))
    type(part, 'application/vnd.openxmlformats-officedocument.drawingml.chart+xml')
    for (let row = 0; row <= chart.cats.length; row++) {
      const cells = dataRows.get(row) ?? []
      const textCell = (col: number, value: string) => `<c r="${colToLetters(col)}${row + 1}" t="inlineStr"><is><t xml:space="preserve">${x(value)}</t></is></c>`
      const category = chart.cats[row - 1]
      cells.push(row && chart.kind === 'scatter'
        ? category !== '' && Number.isFinite(Number(category)) ? `<c r="${colToLetters(column)}${row + 1}"><v>${Number(category)}</v></c>` : ''
        : textCell(column, row ? category : chart.title))
      chart.series.forEach((series, n) => {
        const value = series.data[row - 1]
        cells.push(row ? value === null || value === undefined ? '' : `<c r="${colToLetters(column + n + 1)}${row + 1}"><v>${value}</v></c>` : textCell(column + n + 1, series.name))
      })
      dataRows.set(row, cells)
    }
    const list = bySheet.get(chart.sheet) ?? []
    list.push({ chart, part, index: i + 1 }); bySheet.set(chart.sheet, list)
    column += chart.series.length + 2
  }
  if (charts.length) {
    const path = 'xl/worksheets/bentooChartData.xml'
    put(path, `${DECL}<worksheet xmlns="${M}"><sheetData>${[...dataRows].sort(([a], [b]) => a - b).map(([row, cells]) => `<row r="${row + 1}">${cells.join('')}</row>`).join('')}</sheetData></worksheet>`)
    const workbook = get('xl/workbook.xml')
    let maxId = 0
    for (const match of workbook.matchAll(/sheetId="(\d+)"/g)) maxId = Math.max(maxId, Number(match[1]))
    put('xl/workbook.xml', workbook.replace('</sheets>', `<sheet name="${x(helper)}" sheetId="${maxId + 1}" state="hidden" r:id="rIdBentooChartData"/></sheets>`))
    put('xl/_rels/workbook.xml.rels', get('xl/_rels/workbook.xml.rels').replace('</Relationships>', `<Relationship Id="rIdBentooChartData" Type="${R}/worksheet" Target="worksheets/bentooChartData.xml"/></Relationships>`))
    type(path, 'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml')
  }
  let images = 0, drawingIndex = 0
  for (const sheet of worksheets) {
    const chartList = bySheet.get(sheet.id) ?? []
    const model = doc.sheets.find((s) => s.id === sheet.id)
    const imageList = model?.kind === 'canvas' && Array.isArray((model as CanvasSheet).images) ? (model as CanvasSheet).images! : []
    if (!chartList.length && !imageList.length) continue
    const drawing = `xl/drawings/bentooDrawing${++drawingIndex}.xml`
    const relationships: string[] = [], anchors: string[] = []
    chartList.forEach(({ chart, part, index }, n) => {
      const id = `rChart${index}`
      relationships.push(`<Relationship Id="${id}" Type="${R}/chart" Target="../charts/${part.split('/').pop()}"/>`)
      anchors.push(`<xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${n * 18 + 1}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${n * 18 + 18}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="${index}" name="${x(chart.title)}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="${C}"><c:chart xmlns:c="${C}" r:id="${id}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>`)
    })
    for (const image of imageList) {
      if (!image || typeof image !== 'object' || typeof image.src !== 'string') throw new XlsxDrawingError('image', 'Excel picture data is invalid.')
      const match = /^data:image\/(png|jpe?g|gif);base64,([A-Za-z0-9+/=\s]+)$/i.exec(image.src ?? '')
      if (!match) throw new XlsxDrawingError('image', 'Excel images must be embedded PNG, JPEG or GIF data; no external image is fetched.')
      if (match[2].length > Math.ceil(4 * 1024 * 1024 / 3) * 4 + 1024) throw new XlsxDrawingError('budget', 'An Excel image exceeds the 4 MiB export budget.')
      let raw: string
      try { raw = atob(match[2].replace(/\s/g, '')) } catch { throw new XlsxDrawingError('image', 'Embedded image base64 data is invalid.') }
      if (raw.length > 4 * 1024 * 1024) throw new XlsxDrawingError('budget', 'An Excel image exceeds the 4 MiB export budget.')
      const ext = /jpe?g/i.test(match[1]) ? 'jpeg' : match[1].toLowerCase()
      const part = `xl/media/bentooImage${++images}.${ext}`, id = `rImage${images}`
      parts.set(part, Uint8Array.from(raw, (c) => c.charCodeAt(0)))
      type(part, `image/${ext}`)
      relationships.push(`<Relationship Id="${id}" Type="${R}/image" Target="../media/${part.split('/').pop()}"/>`)
      const px = (value: unknown, fallback: number) => typeof value === 'number' && Number.isFinite(value) ? Math.max(0, value) : fallback
      anchors.push(`<xdr:absoluteAnchor><xdr:pos x="${Math.round(px(image.x, 0) * 9525)}" y="${Math.round(px(image.y, 0) * 9525)}"/><xdr:ext cx="${Math.max(1, Math.round(px(image.w, 320) * 9525))}" cy="${Math.max(1, Math.round(px(image.h, 200) * 9525))}"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="${100_000 + images}" name="${x(image.id ?? `Image ${images}`)}" descr="${x(image.alt ?? '')}"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="${id}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:absoluteAnchor>`)
    }
    put(drawing, `${DECL}<xdr:wsDr xmlns:xdr="${D}" xmlns:a="${A}" xmlns:r="${R}">${anchors.join('')}</xdr:wsDr>`)
    put(`xl/drawings/_rels/${drawing.split('/').pop()}.rels`, `${DECL}<Relationships xmlns="${P}">${relationships.join('')}</Relationships>`)
    type(drawing, 'application/vnd.openxmlformats-officedocument.drawingml.drawing+xml')
    const relPath = sheet.part.replace(/([^/]+)$/, '_rels/$1.rels')
    const relXml = get(relPath) || `${DECL}<Relationships xmlns="${P}"></Relationships>`
    put(relPath, relXml.replace('</Relationships>', `<Relationship Id="rIdBentooDrawing" Type="${R}/drawing" Target="../drawings/${drawing.split('/').pop()}"/></Relationships>`))
    let sheetXml = get(sheet.part)
    if (!/xmlns:r=/.test(sheetXml)) sheetXml = sheetXml.replace('<worksheet ', `<worksheet xmlns:r="${R}" `)
    const drawingNode = '<drawing r:id="rIdBentooDrawing"/>'
    put(sheet.part, sheetXml.includes('<tableParts') ? sheetXml.replace('<tableParts', drawingNode + '<tableParts') : sheetXml.replace('</worksheet>', drawingNode + '</worksheet>'))
  }
  entries.splice(0, entries.length, ...[...parts].map(([name, data]) => ({ name, data })))
  return { charts: charts.length, images }
}
