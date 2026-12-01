// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Overlay only metadata changes proven against the GENERATED import baseline.
// Source is already cell-patched and renamed; never replace its sheetData or
// normalize unrelated attributes, extensions, relationships or XML whitespace.
import { readXlsxPackageParts, xlsxXmlTools as x } from './xlsx-package.ts'
import type { ZipEntry } from './zip.ts'

export interface XlsxMetadataMapping {
  id: string; sourcePart: string; baselinePart: string; currentPart: string
  rowOffset: number; sourceName: string; currentName: string
}
export interface XlsxMetadataInput { source: Uint8Array; baseline: Uint8Array; generated: Uint8Array; mappings: XlsxMetadataMapping[] }
export class XlsxMetadataError extends Error {
  readonly code: string
  constructor(code: string, message: string) { super(message); this.name = 'XlsxMetadataError'; this.code = code }
}
type Node = ReturnType<typeof x.xml>
type Edit = { start: number; end: number; value: string }
const enc = new TextEncoder(), dec = new TextDecoder('utf-8', { fatal: true })
const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main', STRICT = 'http://purl.oclc.org/ooxml/spreadsheetml/main'
const ORDER = ['sheetPr', 'dimension', 'sheetViews', 'sheetFormatPr', 'cols', 'sheetData', 'sheetCalcPr', 'sheetProtection', 'protectedRanges', 'scenarios', 'autoFilter', 'sortState', 'dataConsolidate', 'customSheetViews', 'mergeCells', 'phoneticPr', 'conditionalFormatting', 'dataValidations', 'hyperlinks', 'printOptions', 'pageMargins', 'pageSetup', 'headerFooter', 'rowBreaks', 'colBreaks', 'customProperties', 'cellWatches', 'ignoredErrors', 'smartTags', 'drawing', 'legacyDrawing', 'legacyDrawingHF', 'drawingHF', 'picture', 'oleObjects', 'controls', 'webPublishItems', 'tableParts', 'extLst']
const fail = (code: string, message: string): never => { throw new XlsxMetadataError(code, message) }
const main = (node: Node, ...parents: Node[]): boolean => [MAIN, STRICT].includes(x.namespaceOf(node, ...parents) ?? '')
const children = (root: Node, local: string): Node[] => root.children.filter(n => n.local === local && main(n, root))
const child = (root: Node, local: string): Node | undefined => children(root, local)[0]
function worksheet(value: string): Node {
  const root = x.xml(value)
  if (root.local !== 'worksheet' || !main(root)) fail('mapping', 'Worksheet metadata requires a supported spreadsheet namespace.')
  for (const name of ['cols', 'sheetViews']) if (children(root, name).length > 1) fail('mapping', 'Duplicate worksheet metadata containers cannot be mapped safely.')
  return root
}
function text(parts: Map<string, Uint8Array>, path: string): string {
  const bytes = parts.get(path)
  if (!bytes) return fail('mapping', 'A worksheet metadata baseline or source part is missing.')
  try { return dec.decode(bytes) } catch { return fail('encoding', 'This worksheet metadata cannot be edited safely because its XML is not UTF-8.') }
}
function setElement(text: string, node: Node, values: Record<string, string | null>): string { return x.opening(text, node, values) + text.slice(node.open, node.end) }
function setChild(text: string, name: string, value: string): string {
  const root = worksheet(text), old = child(root, name)
  if (old) return x.replace(text, [{ start: old.start, end: old.end, value }])
  if (!value) return text
  if (root.self) return x.append(text, root, value)
  const next = root.children.find(n => main(n, root) && ORDER.indexOf(n.local) > ORDER.indexOf(name))
  return x.replace(text, [{ start: next?.start ?? root.close, end: next?.start ?? root.close, value }])
}
function number(value: string | undefined, min: number, max: number, code: string): number {
  if (value === undefined || value.trim() === '' || !Number.isFinite(Number(value)) || Number(value) < min || Number(value) > max) return fail(code, 'Worksheet metadata has an invalid numeric value.')
  return Number(value)
}
function widths(root: Node): Map<number, string> {
  const out = new Map<number, string>(), cols = child(root, 'cols')
  if (!cols) return out
  for (const col of cols.children.filter(n => n.local === 'col' && main(n, cols, root))) {
    const from = number(x.attr(col, 'min'), 1, 16384, 'columns'), to = number(x.attr(col, 'max'), from, 16384, 'columns'), width = x.attr(col, 'width')
    if (!Number.isInteger(from) || !Number.isInteger(to)) fail('columns', 'Column ranges must use whole column indices.')
    if (width === undefined) continue
    const canonical = String(number(width, 0, 255, 'columns'))
    for (let c = from; c <= to; c++) { if (out.has(c)) fail('columns', 'Overlapping generated column-width ranges cannot be mapped safely.'); out.set(c, canonical) }
  }
  return out
}
function widthChanges(before: Node, after: Node): Map<number, string> {
  const a = widths(before), b = widths(after), out = new Map<number, string>()
  for (const c of new Set([...a.keys(), ...b.keys()])) if (a.get(c) !== b.get(c)) {
    if (b.get(c) === undefined) fail('columns', 'Removing a generated column-width mapping requires an explicit source default-width mapping.')
    out.set(c, b.get(c)!)
  }
  return out
}
function patchWidths(source: string, changes: Map<number, string>): string {
  if (!changes.size) return source
  const root = worksheet(source), cols = child(root, 'cols'), pending = new Map(changes), edits: Edit[] = []
  const ranges: Array<{ from: number; to: number; node: Node }> = []
  for (const node of cols?.children.filter(n => n.local === 'col' && main(n, cols!, root)) ?? []) {
    const from = number(x.attr(node, 'min'), 1, 16384, 'columns'), to = number(x.attr(node, 'max'), from, 16384, 'columns')
    if (!Number.isInteger(from) || !Number.isInteger(to)) fail('columns', 'Column ranges must use whole column indices.')
    if (ranges.length && ranges[ranges.length - 1].from > from) fail('columns', 'Unordered original column ranges cannot be split safely.')
    if (ranges.some(r => from <= r.to && to >= r.from)) fail('columns', 'Overlapping original column ranges cannot be split safely.')
    ranges.push({ from, to, node })
    const selected = [...changes.keys()].filter(c => c >= from && c <= to).sort((a, b) => a - b)
    if (!selected.length) continue
    if (node.children.length && (from !== to || selected.length !== 1)) fail('columns', 'A column range with opaque child metadata cannot be split safely.')
    let at = from, value = ''
    const emit = (lo: number, hi: number, width?: string) => setElement(source, node, { min: String(lo), max: String(hi), ...(width === undefined ? {} : { width, customWidth: '1' }) })
    for (const c of selected) { if (at < c) value += emit(at, c - 1); value += emit(c, c, changes.get(c)); at = c + 1; pending.delete(c) }
    if (at <= to) value += emit(at, to)
    edits.push({ start: node.start, end: node.end, value })
  }
  if (!cols) return setChild(source, 'cols', `<${root.prefix}cols>${[...pending].sort(([a], [b]) => a - b).map(([c, width]) => `<${root.prefix}col min="${c}" max="${c}" width="${width}" customWidth="1"/>`).join('')}</${root.prefix}cols>`)
  for (const [c, width] of [...pending].sort(([a], [b]) => a - b)) {
    const next = ranges.find(r => r.from > c)?.node
    const at = next?.start ?? cols.close
    edits.push({ start: at, end: at, value: `<${cols.prefix}col min="${c}" max="${c}" width="${width}" customWidth="1"/>` })
  }
  if (cols.self && pending.size) return setChild(source, 'cols', x.opening(source, cols, {}, true) + edits.map(e => e.value).join('') + `</${cols.name}>`)
  return x.replace(source, edits)
}
const PANE = ['xSplit', 'ySplit', 'topLeftCell', 'activePane', 'state'] as const
function pane(root: Node): Node | undefined {
  const views = child(root, 'sheetViews')
  if (!views) return
  const candidates = views.children.filter(n => n.local === 'sheetView' && main(n, views, root) && (x.attr(n, 'workbookViewId') ?? '0') === '0')
  if (candidates.length > 1) fail('views', 'Ambiguous workbook view identities cannot be mapped safely.')
  return candidates[0]?.children.find(n => n.local === 'pane' && main(n, candidates[0], views, root))
}
const paneKey = (root: Node): string => { const p = pane(root); return JSON.stringify(PANE.map(a => p ? x.attr(p, a) ?? null : null)) }
function patchPane(source: string, before: Node | undefined, desired: Node | undefined, delta: number): string {
  const root = worksheet(source), views = child(root, 'sheetViews')
  const candidates = views?.children.filter(n => n.local === 'sheetView' && main(n, views!, root) && (x.attr(n, 'workbookViewId') ?? '0') === '0') ?? []
  if (candidates.length > 1 || (views && !candidates.length)) fail('views', 'The original worksheet view cannot be mapped safely.')
  const view = candidates[0], old = view?.children.find(n => n.local === 'pane' && main(n, view, views!, root))
  let values: Record<string, string | null> | null = null
  if (desired) {
    const state = x.attr(desired, 'state') ?? 'split', oldState = old && x.attr(old, 'state')
    if (!['frozen', 'frozenSplit'].includes(state) || (oldState && !['frozen', 'frozenSplit'].includes(oldState))) fail('views', 'Only frozen-pane changes have a safe original worksheet mapping.')
    const axis = (key: 'xSplit' | 'ySplit', max: number): number => {
      const prior = Number(before ? x.attr(before, key) ?? 0 : 0), next = Number(x.attr(desired, key) ?? 0)
      const source = Number(old ? x.attr(old, key) ?? 0 : 0)
      const value = prior === next ? source : next + (key === 'ySplit' ? delta : 0)
      if (!Number.isInteger(value) || value < 0 || value > max) fail('views', 'A frozen-pane split is outside the original worksheet.')
      return value
    }
    const xSplit = axis('xSplit', 16384), ySplit = axis('ySplit', 1048576)
    if (xSplit || ySplit) {
      let col = xSplit + 1, label = ''
      while (col) { const digit = (col - 1) % 26; label = String.fromCharCode(65 + digit) + label; col = Math.floor((col - 1) / 26) }
      if (xSplit === 16384 || ySplit === 1048576) fail('views', 'A frozen pane leaves no scrollable cell inside Excel bounds.')
      values = { xSplit: xSplit ? String(xSplit) : null, ySplit: ySplit ? String(ySplit) : null,
        topLeftCell: label + (ySplit + 1), activePane: xSplit && ySplit ? 'bottomRight' : xSplit ? 'topRight' : 'bottomLeft',
        state: oldState ?? state }
    }
  }
  if (!view) {
    if (!values) return source
    const tag = `<${root.prefix}pane/>`, node = x.opening(tag, x.xml(tag), values)
    return setChild(source, 'sheetViews', `<${root.prefix}sheetViews><${root.prefix}sheetView workbookViewId="0">${node}</${root.prefix}sheetView></${root.prefix}sheetViews>`)
  }
  const selections = view.children.filter(n => n.local === 'selection' && main(n, view, views!, root)), edits: Edit[] = []
  if (selections.length > 1) fail('views', 'A multi-selection pane layout cannot be rewritten safely.')
  if (!values && old && (old.children.length || old.attrs.some(a => !PANE.includes(a.name as typeof PANE[number]) && !a.name.startsWith('xmlns')))) fail('views', 'Removing a pane would discard opaque metadata.')
  const value = values ? old ? setElement(source, old, values) : x.opening(`<${view.prefix}pane/>`, x.xml(`<${view.prefix}pane/>`), values) : ''
  if (old) edits.push({ start: old.start, end: old.end, value })
  else if (value) {
    if (view.self) return x.replace(source, [{ start: view.start, end: view.end, value: x.opening(source, view, {}, true) + value + `</${view.name}>` }])
    edits.push({ start: view.open, end: view.open, value })
  }
  for (const selection of selections) edits.push({ start: selection.start, end: selection.open, value: x.opening(source, selection, { pane: values?.activePane ?? null }) })
  return x.replace(source, edits)
}

export async function overlayXlsxMetadata(input: XlsxMetadataInput): Promise<{ parts: ZipEntry[] }> {
  const [source, baseline, generated] = await Promise.all([readXlsxPackageParts(input.source), readXlsxPackageParts(input.baseline), readXlsxPackageParts(input.generated)])
  const parts: ZipEntry[] = []
  const seen = new Set<string>()
  for (const mapping of input.mappings) {
    if (seen.has(mapping.sourcePart) || !Number.isInteger(mapping.rowOffset) || mapping.rowOffset < 0 || mapping.rowOffset > 1048576) fail('mapping', 'Worksheet metadata mapping is ambiguous or out of bounds.')
    seen.add(mapping.sourcePart)
    const before = worksheet(text(baseline, mapping.baselinePart)), after = worksheet(text(generated, mapping.currentPart))
    const widths = widthChanges(before, after), freezeChanged = paneKey(before) !== paneKey(after)
    if (!widths.size && !freezeChanged) continue
    const original = text(source, mapping.sourcePart)
    let current = patchWidths(original, widths)
    if (freezeChanged) current = patchPane(current, pane(before), pane(after), mapping.rowOffset - 1)
    if (current !== original) parts.push({ name: mapping.sourcePart, data: enc.encode(current) })
  }
  return { parts }
}
