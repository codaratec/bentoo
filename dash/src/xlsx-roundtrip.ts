// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Compare fresh export cells against the compressed MODEL import baseline.
// Raw source XML is deliberately not the baseline: import may coerce a value or
// display only part of an original style, which must not become a false edit.
import { type WriteOpts, type ZipEntry } from './zip.ts'
import { captureXlsxPackage, applyXlsxPackage, insertWorksheetDrawing, readXlsxPackageParts, xlsxXmlTools, XlsxPackageError, type XlsxPackageCellEdit } from './xlsx-package.ts'
import { _internals as xml, classifyFormat, escapeXml, unescapeXml } from './xlsx.ts'
import { parseRef, colToLetters, mapRefs, formatRef, quoteSheet } from './a1.ts'
import { t } from './i18n.ts'
import type { DashDoc, ExcelSourceRef, ExcelSourceGroup, TableSheet } from './model.ts'
import { overlayXlsxMetadata } from './xlsx-metadata.ts'

const enc = new TextEncoder(), dec = new TextDecoder()
const REL = 'http://schemas.openxmlformats.org/package/2006/relationships'
const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'

export function bytesDataUrl(bytes: Uint8Array, mime: string): string {
  let binary = ''
  for (let at = 0; at < bytes.length; at += 32768) binary += String.fromCharCode(...bytes.subarray(at, at + 32768))
  return `data:${mime};base64,${btoa(binary)}`
}
function assetBytes(value: string | undefined): Uint8Array {
  if (!value || !/^data:[^;,]+;base64,/.test(value)) throw new Error(t('The original Excel package or its import baseline is missing. Export was stopped to avoid losing workbook content.'))
  const data = value.slice(value.indexOf(',') + 1)
  if (data.length > Math.ceil(16 * 1024 * 1024 / 3) * 4 + 4) throw new Error(t('The retained Excel package exceeds the export preservation budget.'))
  const binary = atob(data)
  return Uint8Array.from(binary, (c) => c.charCodeAt(0))
}
function refOf(sheet: { [key: string]: unknown }): ExcelSourceRef | undefined {
  const ref = sheet.excel as Partial<ExcelSourceRef> | undefined
  return ref && typeof ref.source === 'string' && typeof ref.baseline === 'string' && typeof ref.part === 'string'
    && typeof ref.generatedPart === 'string' && Number.isInteger(ref.rowOffset) && ref.rowOffset! >= 0
    && Array.isArray(ref.columns) && Array.isArray(ref.rids) ? ref as ExcelSourceRef : undefined
}
interface Cell { xml: string; value: string; style: string; styleIndex: number; format: string; formula?: string }
function cellsOf(part: string, sharedXml: string, stylesXml: string): Map<string, Cell> {
  const shared = xml.readSharedStrings(sharedXml), styles = xml.readStyles(stylesXml)
  const xfs = [...xml.elements(xml.element(stylesXml, 'cellXfs')?.body ?? '', 'xf')]
  const cells = new Map<string, Cell>()
  for (const cell of xml.elements(xml.element(part, 'sheetData')?.body ?? '', 'c')) {
    const ref = xml.attr(cell.a, 'r')
    if (!ref || !parseRef(ref)) throw new Error(t('The Excel import baseline has an invalid cell mapping.'))
    const style = Number(xml.attr(cell.a, 's') ?? 0), type = xml.attr(cell.a, 't') ?? ''
    const v = xml.element(cell.body, 'v')?.body ?? ''
    const formula = xml.element(cell.body, 'f')?.body
    const text = type === 's' ? shared[Number(v)] ?? ''
      : type === 'inlineStr' ? [...xml.elements(xml.element(cell.body, 'is')?.body ?? '', 't')].map((e) => unescapeXml(e.body)).join('') : unescapeXml(v)
    const attrs = [...cell.a].map(([key, value]) => ` ${key}="${escapeXml(value)}"`).join('')
    const alignment = xml.element(xfs[style]?.body ?? '', 'alignment')
    cells.set(ref, {
      xml: `<c${attrs}>${cell.body}</c>`,
      value: JSON.stringify([type === 's' || type === 'inlineStr' ? 'text' : type, text, formula ?? null]),
      style: JSON.stringify([styles.xf[style] ?? '', styles.look[style] ?? null, alignment ? [...alignment.a].sort() : null]),
      styleIndex: style,
      format: styles.xf[style] ?? '', formula,
    })
  }
  return cells
}
const partText = (parts: Map<string, Uint8Array>, path: string) => parts.has(path) ? dec.decode(parts.get(path)!) : ''
function packageGlobals(parts: Map<string, Uint8Array>): { shared: string; styles: string } {
  return { shared: partText(parts, 'xl/sharedStrings.xml'), styles: partText(parts, 'xl/styles.xml') }
}
function generatedStyleKey(format: string, look: unknown, alignment: unknown = null): string {
  return JSON.stringify([format, look ?? null, alignment])
}
/** The base workbook owns the date system, including newly added sheets. */
function into1904Epoch(worksheet: string, stylesXml: string): string {
  const styles = xml.readStyles(stylesXml)
  return worksheet.replace(/<c(\s[^>]*?)?>([\s\S]*?)<\/c>/g, (whole, attrs: string, body: string) => {
    const attributes = xml.attrs(attrs ?? '')
    if (xml.attr(attributes, 't') || classifyFormat(styles.xf[Number(xml.attr(attributes, 's') ?? 0)] ?? '') !== 'date') return whole
    return `<c${attrs ?? ''}>${body.replace(/<v>([^<]+)<\/v>/, (value, n: string) => Number.isFinite(Number(n)) ? `<v>${Number(n) - 1462}</v>` : value)}</c>`
  })
}
function prefixOf(doc: DashDoc): string {
  let hash = 2166136261
  for (let i = 0; i < doc.docId.length; i++) hash = Math.imul(hash ^ doc.docId.charCodeAt(i), 16777619)
  return `bentoo-${(hash >>> 0).toString(16)}`
}

/** Source groups are registered independently of the live sheet list so a
 * deliberately deleted imported worksheet does not reappear in the export. */
export async function preserveExcelPackage(
  doc: DashDoc, fresh: Uint8Array, generated: Array<{ id: string; part: string; name: string }>, opts: WriteOpts = {},
): Promise<{ bytes: Uint8Array; extension: 'xlsx' | 'xlsm'; mime: string; signaturesInvalidated: boolean } | null> {
  const groups: Record<string, ExcelSourceGroup> = { ...doc.excelSources }
  for (const sheet of doc.sheets) {
    const ref = refOf(sheet)
    if (!ref || groups[ref.source]) continue
    const peers = doc.sheets.flatMap((s) => { const r = refOf(s); return r?.source === ref.source ? [{ id: s.id, part: r.part, generatedPart: r.generatedPart }] : [] })
    groups[ref.source] = { baseline: ref.baseline, sheets: peers }
  }
  const keys = Object.keys(groups)
  if (!keys.length) return null
  if (keys.length !== 1) throw new Error(t('This workbook contains multiple original Excel packages. Export each source workbook separately so none of its charts, images or macro projects are lost.'))
  const key = keys[0], group = groups[key]
  const original = assetBytes(doc.assets?.[key]), baselineBytes = assetBytes(doc.assets?.[group.baseline])
  const source = await captureXlsxPackage(original)
  const [base, current] = await Promise.all([readXlsxPackageParts(baselineBytes), readXlsxPackageParts(fresh)])
  const globals = packageGlobals(current), baseGlobals = packageGlobals(base)
  const baseStyles = xml.readStyles(baseGlobals.styles)
  const baseXfs = [...xml.elements(xml.element(baseGlobals.styles, 'cellXfs')?.body ?? '', 'xf')]
  const blankStyleIndices = new Map(baseStyles.xf.flatMap((format, index) => xml.element(baseXfs[index]?.body ?? '', 'alignment') ? []
    : [[generatedStyleKey(format, baseStyles.look[index]), index] as const]))
  let originalParts: Map<string, Uint8Array> | undefined, originalStyles: ReturnType<typeof xml.readStyles> | undefined
  const edits: Array<{ part: string; name?: string; cells: XlsxPackageCellEdit[] }> = []
  const sourceParts = new Set(source.sheets.map((sheet) => sheet.part))
  const paths = new Map(generated.map((sheet) => [sheet.id, sheet.part]))
  const nativeNames = new Map(generated.map((sheet) => [sheet.id, sheet.name]))
  const formulaIntoOriginal = (formula: string, ownerId?: string) => mapRefs(formula, (unit) => {
    const targetId = unit.sheet === undefined ? ownerId : generated.find((sheet) => sheet.name.toLowerCase() === unit.sheet!.toLowerCase())?.id
    const target = doc.sheets.find((sheet) => sheet.id === targetId)
    const ref = target ? refOf(target) : undefined
    const delta = ref?.source === key ? ref.rowOffset - 1 : 0
    const move = (point: typeof unit.from) => formatRef({ ...point, row: point.row + delta })
    return (unit.sheet === undefined ? '' : `${quoteSheet(unit.sheet)}!`) + move(unit.from) + (unit.to ? `:${move(unit.to)}` : '')
  })
  const originalById = new Map(group.sheets.map((sheet) => [sheet.id, sheet]))
  const retainedParts = new Set<string>()
  for (const sheet of doc.sheets) {
    const ref = refOf(sheet)
    if (!ref || ref.source !== key) continue
    if (!sourceParts.has(ref.part) || originalById.get(sheet.id)?.part !== ref.part) throw new Error(t('The Excel import baseline has an invalid cell mapping.'))
    if (sheet.kind !== 'table' || JSON.stringify((sheet as TableSheet).columns.map((col) => col.id)) !== JSON.stringify(ref.columns)
      || JSON.stringify((sheet as TableSheet).rids) !== JSON.stringify(ref.rids)) {
      throw new Error(t('Rows, columns or sheet kind changed in an imported Excel worksheet. Export was stopped because its unsupported references and drawing anchors cannot be rewritten safely.'))
    }
    if ((sheet as TableSheet).columns.some((column) => column.formula)) {
      throw new Error(t('A new dataset column formula cannot be safely overlaid on the original Excel worksheet.'))
    }
    retainedParts.add(ref.part)
    const nowPath = paths.get(sheet.id)
    if (!nowPath || !base.has(ref.generatedPart)) throw new Error(t('The Excel import baseline has an invalid cell mapping.'))
    const before = cellsOf(partText(base, ref.generatedPart), baseGlobals.shared, baseGlobals.styles)
    const after = cellsOf(partText(current, nowPath), globals.shared, globals.styles)
    const formatsByColumn = new Map<number, Set<string>>()
    for (const [address, cell] of before) {
      const point = parseRef(address)!
      if (point.row === 0) continue
      const formats = formatsByColumn.get(point.col) ?? new Set<string>()
      formats.add(cell.format); formatsByColumn.set(point.col, formats)
    }
    let sourceStylesByCell: Map<string, number> | undefined
    const cells: XlsxPackageCellEdit[] = []
    for (const address of new Set([...before.keys(), ...after.keys()])) {
      let was = before.get(address)
      const next = after.get(address)
      if (was?.value === next?.value && was?.style === next?.style) continue
      const position = parseRef(address)!
      // Row zero is the synthetic dataset header. A headerless original has
      // nowhere to receive a renamed heading without shifting unknown objects.
      if (position.row === 0 && ref.rowOffset === 0) throw new Error(t('A headerless imported worksheet has no original header cells for the changed column names.'))
      const originalRow = position.row === 0 ? ref.rowOffset - 1 : ref.rowOffset + position.row - 1
      if (originalRow < 0 || originalRow >= 1_048_576 || position.col >= 16_384) throw new Error(t('The Excel import baseline has an invalid cell mapping.'))
      const target = `${colToLetters(position.col)}${originalRow + 1}`
      // Earlier generated baselines allocated blank-cell styles but omitted the
      // cells themselves. Recover only that proven projection, so merely using
      // the newer writer cannot turn an untouched source blank into a style edit.
      if (!was && position.row > 0 && next) {
        originalParts ??= await readXlsxPackageParts(original)
        if (!originalStyles) {
          const relations = partText(originalParts, source.workbookPart.replace(/([^/]+)$/, '_rels/$1.rels'))
          const rel = [...xml.elements(relations, 'Relationship')].find((item) => xml.attr(item.a, 'Type')?.endsWith('/styles'))
          originalStyles = xml.readStyles(rel ? partText(originalParts, xml.resolvePart(source.workbookPart, xml.attr(rel.a, 'Target')!)) : '')
        }
        sourceStylesByCell ??= new Map(xml.readSheetCells(partText(originalParts, ref.part), []).cells
          .map((cell) => [`${colToLetters(cell.col)}${cell.row + 1}`, cell.s]))
        const formats = formatsByColumn.get(position.col) ?? new Set([''])
        if (formats.size !== 1) throw new XlsxPackageError('style', 'A blank cell has no unambiguous generated style baseline')
        const format = formats.values().next().value!, sourceStyle = sourceStylesByCell.get(target)
        // Styling-only source cells were never projected by readSheetCells.
        const index = blankStyleIndices.get(generatedStyleKey(format, sourceStyle === undefined ? undefined : originalStyles.look[sourceStyle]))
        if (index === undefined) throw new XlsxPackageError('style', 'A blank cell style is missing from its generated import baseline')
        was = { xml: '', value: JSON.stringify(['', '', null]), style: generatedStyleKey(format, baseStyles.look[index]), styleIndex: index, format }
        if (was.value === next.value && was.style === next.style) continue
      }
      let value = next?.xml.replace(/\br="[^"]*"/, `r="${target}"`) ?? null
      const preserveFormula = was?.formula !== undefined && was.formula === next?.formula
      if (value && next?.formula !== undefined && !preserveFormula) {
        const formula = formulaIntoOriginal(unescapeXml(next.formula), sheet.id)
        value = value.replace(/(<f\b[^>]*>)[\s\S]*?(<\/f>)/, (_, open, close) => open + escapeXml(formula) + close)
      }
      if (value && source.epoch1904 && classifyFormat(next!.format) === 'date') {
        value = value.replace(/<v>([^<]+)<\/v>/, (whole, number: string) => Number.isFinite(Number(number)) ? `<v>${Number(number) - 1462}</v>` : whole)
      }
      cells.push({ ref: target, xml: value, style: !next || was?.style === next.style ? 'preserve' : 'generated',
        ...(was ? { beforeStyle: was.styleIndex } : {}),
        preserveFormula, styleOnly: !!was && !!next && was.value === next.value && was.style !== next.style })
    }
    const name = nativeNames.get(sheet.id) ?? sheet.name
    if (cells.length || name !== ref.name) edits.push({ part: ref.part, name, cells })
  }

  const namespace = prefixOf(doc)
  const freshWorkbook = partText(current, 'xl/workbook.xml')
  const freshNames = [...xml.elements(xml.element(freshWorkbook, 'sheets')?.body ?? '', 'sheet')]
  const freshRels = new Map([...xml.elements(partText(current, 'xl/_rels/workbook.xml.rels'), 'Relationship')].map((rel) => [xml.attr(rel.a, 'Id')!, xml.attr(rel.a, 'Target')!]))
  const liveSourcePaths = new Set(doc.sheets.flatMap((sheet) => refOf(sheet)?.source === key ? [paths.get(sheet.id)!] : []))
  const newSheets: Array<{ part: string; name: string; xml: string; state?: 'hidden' | 'veryHidden' }> = []
  for (const sheet of freshNames) {
    const target = freshRels.get(xml.attr(sheet.a, 'id') ?? '')
    if (!target) continue
    const path = xml.resolvePart('xl/workbook.xml', target)
    if (liveSourcePaths.has(path)) continue
    const state = xml.attr(sheet.a, 'state')
    const ownerId = generated.find((sheet) => sheet.part === path)?.id
    const worksheet = partText(current, path).replace(/(<f\b[^>]*>)([\s\S]*?)(<\/f>)/g,
      (_, open, formula: string, close) => open + escapeXml(formulaIntoOriginal(unescapeXml(formula), ownerId)) + close)
    newSheets.push({ part: `${namespace}/${path}`, name: xml.attr(sheet.a, 'name') ?? 'Sheet', xml: source.epoch1904 ? into1904Epoch(worksheet, globals.styles) : worksheet,
      ...(state === 'hidden' || state === 'veryHidden' ? { state } : {}) })
  }
  // All authored dependent parts are isolated under a document namespace;
  // source charts/images/tables keep their original paths and bytes.
  const extra: ZipEntry[] = []
  const globalsToSkip = new Set(['[Content_Types].xml', '_rels/.rels', 'xl/workbook.xml', 'xl/_rels/workbook.xml.rels', 'xl/styles.xml', 'xl/sharedStrings.xml'])
  const freshWorksheets = new Set([...freshNames].flatMap((sheet) => {
    const target = freshRels.get(xml.attr(sheet.a, 'id') ?? '')
    return target ? [xml.resolvePart('xl/workbook.xml', target)] : []
  }))
  const needed = new Set<string>()
  const visit = (name: string) => {
    if (needed.has(name) || !current.has(name) || globalsToSkip.has(name)) return
    needed.add(name)
    const relationPath = name.replace(/([^/]+)$/, '_rels/$1.rels')
    if (!current.has(relationPath)) return
    needed.add(relationPath)
    for (const rel of xml.elements(partText(current, relationPath), 'Relationship')) {
      if (xml.attr(rel.a, 'TargetMode') === 'External') continue
      const target = xml.attr(rel.a, 'Target')
      if (target) visit(xml.resolvePart(name, target))
    }
  }
  for (const sheet of newSheets) visit(sheet.part.slice(namespace.length + 1))
  for (const sheet of doc.sheets) {
    if (refOf(sheet)?.source !== key) continue
    const path = paths.get(sheet.id)
    if (!path) continue
    for (const rel of xml.elements(partText(current, path.replace(/([^/]+)$/, '_rels/$1.rels')), 'Relationship')) {
      if (xml.attr(rel.a, 'Type')?.endsWith('/drawing')) visit(xml.resolvePart(path, xml.attr(rel.a, 'Target')!))
    }
  }
  for (const [name, data] of current) {
    if (!needed.has(name) || globalsToSkip.has(name) || freshWorksheets.has(name) || name.startsWith('docProps/')) continue
    extra.push({ name: `${namespace}/${name}`, data })
  }
  const added = new Set([...newSheets.map((sheet) => sheet.part), ...extra.map((part) => part.name)])
  const types = [...xml.elements(partText(current, '[Content_Types].xml'), 'Override')].flatMap((entry) => {
    const part = `${namespace}/${(xml.attr(entry.a, 'PartName') ?? '').replace(/^\//, '')}`
    return added.has(part) ? [{ part, contentType: xml.attr(entry.a, 'ContentType') ?? 'application/xml' }] : []
  })
  const deleted = group.sheets.filter((sheet) => !retainedParts.has(sheet.part)).map((sheet) => sheet.part)
  const order = doc.sheets.flatMap((sheet) => {
    const ref = refOf(sheet), part = paths.get(sheet.id)
    return ref?.source === key ? [ref.part] : part ? [`${namespace}/${part}`] : []
  })
  let result = await applyXlsxPackage(original, { sheets: edits, sharedStringsXml: globals.shared, stylesXml: globals.styles, baselineStylesXml: baseGlobals.styles,
    newSheets, parts: extra, contentTypes: types, removeSheets: deleted, sheetOrder: order }, opts)
  let signaturesInvalidated = result.signaturesInvalidated
  const metadata = await overlayXlsxMetadata({ source: result.bytes, baseline: baselineBytes, generated: fresh,
    mappings: doc.sheets.flatMap((sheet) => {
      const ref = refOf(sheet), currentPart = paths.get(sheet.id)
      return ref?.source === key && currentPart ? [{ id: sheet.id, sourcePart: ref.part, baselinePart: ref.generatedPart, currentPart,
        rowOffset: ref.rowOffset, sourceName: ref.name, currentName: nativeNames.get(sheet.id) ?? sheet.name }] : []
    }) })
  if (metadata.parts.length) {
    result = await applyXlsxPackage(result.bytes, { parts: metadata.parts }, opts)
    signaturesInvalidated ||= result.signaturesInvalidated
  }
  const drawingParts: ZipEntry[] = []
  let updated: Map<string, Uint8Array> | undefined
  for (const sheet of doc.sheets) {
    const ref = refOf(sheet), generatedPart = paths.get(sheet.id)
    if (ref?.source !== key || !generatedPart) continue
    const generatedRel = generatedPart.replace(/([^/]+)$/, '_rels/$1.rels')
    const freshRelations = [...xml.elements(partText(current, generatedRel), 'Relationship')]
    const freshDrawing = freshRelations.find((rel) => xml.attr(rel.a, 'Type')?.endsWith('/drawing'))
    if (!freshDrawing) continue
    updated ??= await readXlsxPackageParts(result.bytes)
    const freshDrawingPath = xml.resolvePart(generatedPart, xml.attr(freshDrawing.a, 'Target')!)
    const sourceRelPath = ref.part.replace(/([^/]+)$/, '_rels/$1.rels')
    const sourceRelXml = partText(updated, sourceRelPath) || `<Relationships xmlns="${REL}"></Relationships>`
    const sourceRelations = [...xml.elements(sourceRelXml, 'Relationship')]
    const sourceDrawing = sourceRelations.find((rel) => xml.attr(rel.a, 'Type')?.endsWith('/drawing'))
    if (!sourceDrawing) {
      const ids = new Set(sourceRelations.map((rel) => xml.attr(rel.a, 'Id')))
      let id = 'rIdBentooAddedDrawing', suffix = 1
      while (ids.has(id)) id = `rIdBentooAddedDrawing${suffix++}`
      const relation = `<Relationship xmlns="${REL}" Id="${id}" Type="${OFFICE}/drawing" Target="/${namespace}/${freshDrawingPath}"/>`
      drawingParts.push({ name: sourceRelPath, data: enc.encode(xlsxXmlTools.append(sourceRelXml, xlsxXmlTools.xml(sourceRelXml), relation)) })
      drawingParts.push({ name: ref.part, data: enc.encode(insertWorksheetDrawing(partText(updated, ref.part), id)) })
      continue
    }
    const sourceDrawingPath = xml.resolvePart(ref.part, xml.attr(sourceDrawing.a, 'Target')!)
    const sourceDrawingXml = partText(updated, sourceDrawingPath)
    const sourceDrawingRelsPath = sourceDrawingPath.replace(/([^/]+)$/, '_rels/$1.rels')
    const oldRelationsXml = partText(updated, sourceDrawingRelsPath) || `<Relationships xmlns="${REL}"></Relationships>`
    const existingIds = new Set([...xml.elements(oldRelationsXml, 'Relationship')].map((rel) => xml.attr(rel.a, 'Id')))
    const newRelationsXml = partText(current, freshDrawingPath.replace(/([^/]+)$/, '_rels/$1.rels'))
    let anchors = xml.element(partText(current, freshDrawingPath), 'wsDr')?.body ?? ''
    const relations: string[] = []
    for (const rel of xml.elements(newRelationsXml, 'Relationship')) {
      const oldId = xml.attr(rel.a, 'Id')!, target = xml.attr(rel.a, 'Target')!
      let id = `bentoo_${oldId}`, suffix = 1
      while (existingIds.has(id)) id = `bentoo_${oldId}_${suffix++}`
      existingIds.add(id)
      // Fresh authored relationships are internal and all added parts are
      // namespaced. Package-absolute targets also work for relocated drawings.
      const part = xml.resolvePart(freshDrawingPath, target)
      relations.push(`<Relationship xmlns="${REL}" Id="${id}" Type="${escapeXml(xml.attr(rel.a, 'Type')!)}" Target="/${namespace}/${escapeXml(part)}"/>`)
      anchors = anchors.replace(/\br:(id|embed|link)="([^"]*)"/g, (whole, attr, value) => value === oldId ? `r:${attr}="${id}"` : whole)
    }
    let objectId = 0
    for (const match of sourceDrawingXml.matchAll(/\bid="(\d+)"/g)) objectId = Math.max(objectId, Number(match[1]))
    anchors = anchors.replace(/(<xdr:cNvPr\b[^>]*\bid=")[^"]*(")/g, (_, open, close) => open + ++objectId + close)
      .replace(/<xdr:(twoCellAnchor|oneCellAnchor|absoluteAnchor)\b/g, '<xdr:$1 xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"')
    drawingParts.push({ name: sourceDrawingPath, data: enc.encode(xlsxXmlTools.append(sourceDrawingXml, xlsxXmlTools.xml(sourceDrawingXml), anchors)) })
    drawingParts.push({ name: sourceDrawingRelsPath, data: enc.encode(xlsxXmlTools.append(oldRelationsXml, xlsxXmlTools.xml(oldRelationsXml), relations.join(''))) })
  }
  if (drawingParts.length) {
    const combined = await applyXlsxPackage(result.bytes, { parts: drawingParts }, opts)
    return { bytes: combined.bytes, extension: combined.extension, mime: combined.mime, signaturesInvalidated: signaturesInvalidated || combined.signaturesInvalidated }
  }
  return { bytes: result.bytes, extension: result.extension, mime: result.mime, signaturesInvalidated }
}
