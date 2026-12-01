// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Overlay only metadata changes proven against the GENERATED import baseline.
// Source is already cell-patched and renamed; never replace its sheetData or
// normalize unrelated attributes, extensions, relationships or XML whitespace.
import { readXlsxPackageParts, xlsxXmlTools as x } from './xlsx-package.ts'
import type { ZipEntry } from './zip.ts'
import { parseRef, formatRef, mapRefs, quoteSheet } from './a1.ts'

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
  for (const name of ['cols', 'sheetViews', 'dataValidations', 'tableParts']) if (children(root, name).length > 1) fail('mapping', 'Duplicate worksheet metadata containers cannot be mapped safely.')
  return root
}

const REL = 'http://schemas.openxmlformats.org/package/2006/relationships'
const escape = (value: string): string => value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
const decode = (value: string): string => x.attr(x.xml(`<text value="${value.replace(/"/g, '&quot;')}"/>`), 'value')!
const body = (value: string, node: Node): string => {
  if (node.children.length) return fail('metadata', 'A known metadata value has unsupported nested XML.')
  return decode(x.inside(value, node))
}
function findPart(parts: Map<string, Uint8Array>, requested: string): string {
  const key = decodeURIComponent(requested).toLowerCase()
  const found = [...parts.keys()].find(name => decodeURIComponent(name).toLowerCase() === key)
  if (!found) return fail('mapping', 'An Excel metadata relationship refers to a missing part.')
  return found
}
function relationships(parts: Map<string, Uint8Array>, owner: string): Array<{ id: string; type: string; part?: string }> {
  const wanted = x.relationshipsPart(owner), path = [...parts.keys()].find(name => name.toLowerCase() === wanted.toLowerCase())
  if (!path) return []
  const root = x.xml(text(parts, path))
  return root.children.filter(n => n.local === 'Relationship' && x.namespaceOf(n, root) === REL).map(node => {
    const id = x.attr(node, 'Id')!, type = x.attr(node, 'Type')!
    if (x.attr(node, 'TargetMode') === 'External') return { id, type }
    const target = x.attr(node, 'Target')!, segments = target.startsWith('/') ? [] : owner.split('/').slice(0, -1)
    for (const segment of target.split('/')) {
      if (segment === '..') segments.pop()
      else if (segment && segment !== '.') segments.push(segment)
    }
    return { id, type, part: findPart(parts, segments.join('/')) }
  })
}
function workbook(parts: Map<string, Uint8Array>): { path: string; value: string; root: Node; epoch1904: boolean } {
  const path = relationships(parts, '').find(r => r.type.endsWith('/officeDocument'))?.part
  if (!path) return fail('mapping', 'The workbook metadata part is missing.')
  const value = text(parts, path), root = x.xml(value), epoch = child(root, 'workbookPr')
  return { path, value, root, epoch1904: !!epoch && ['1', 'true'].includes(x.attr(epoch, 'date1904') ?? '') }
}
function mappedFormula(value: string, mappings: XlsxMetadataMapping[], local?: XlsxMetadataMapping): string {
  return mapRefs(value, unit => {
    const mapping = unit.sheet === undefined ? local : mappings.find(m => m.currentName.toLowerCase() === unit.sheet!.toLowerCase())
    const delta = mapping ? mapping.rowOffset - 1 : 0
    const move = (ref: typeof unit.from) => {
      const row = ref.row + delta
      if (row < 0 || row >= 1048576 || ref.col >= 16384) fail('mapping', 'A metadata formula points outside the original worksheet.')
      return formatRef({ ...ref, row })
    }
    return (unit.sheet === undefined ? '' : quoteSheet(unit.sheet) + '!') + move(unit.from) + (unit.to ? ':' + move(unit.to) : '')
  })
}
type Box = { left: number; right: number; top: number; bottom: number }
function box(value: string, delta = 0): Box {
  const pieces = value.split(':'), a = parseRef(pieces[0]), b = parseRef(pieces[1] ?? pieces[0])
  if (pieces.length > 2 || !a || !b || a.col > b.col || a.row > b.row || b.col >= 16384 || a.row + delta < 0 || b.row + delta >= 1048576) return fail('validation', 'A metadata range has no safe rectangular worksheet mapping.')
  return { left: a.col, right: b.col, top: a.row + delta, bottom: b.row + delta }
}
const overlaps = (a: Box, b: Box): boolean => a.left <= b.right && a.right >= b.left && a.top <= b.bottom && a.bottom >= b.top
const contains = (a: Box, b: Box): boolean => a.left <= b.left && a.right >= b.right && a.top <= b.top && a.bottom >= b.bottom
const boxText = (b: Box): string => formatRef({ col: b.left, row: b.top, absCol: false, absRow: false }) + ':' + formatRef({ col: b.right, row: b.bottom, absCol: false, absRow: false })
const VALIDATION = ['type', 'operator', 'allowBlank', 'showDropDown', 'errorStyle', 'error', 'errorTitle', 'showErrorMessage', 'showInputMessage', 'prompt', 'promptTitle']
function rules(value: string, root: Node): Map<string, { node: Node; range: Box; signature: string }> {
  const out = new Map<string, { node: Node; range: Box; signature: string }>(), container = child(root, 'dataValidations')
  for (const node of container?.children.filter(n => n.local === 'dataValidation' && main(n, container!, root)) ?? []) {
    const range = box(x.attr(node, 'sqref') ?? ''), key = boxText(range)
    if (out.has(key)) fail('validation', 'Duplicate generated validation ranges cannot be mapped safely.')
    const signature = JSON.stringify([VALIDATION.map(a => x.attr(node, a) ?? null), ['formula1', 'formula2'].map(name => {
      const formula = node.children.find(n => n.local === name && main(n, node, container!, root))
      return formula ? body(value, formula) : null
    })])
    out.set(key, { node, range, signature })
  }
  return out
}
function validationChanges(before: string, after: string): boolean {
  const a = rules(before, worksheet(before)), b = rules(after, worksheet(after))
  return [...new Set([...a.keys(), ...b.keys()])].some(key => a.get(key)?.signature !== b.get(key)?.signature)
}
function patchValidations(source: string, before: string, after: string, mapping: XlsxMetadataMapping, mappings: XlsxMetadataMapping[], epoch1904: boolean): string {
  const root = worksheet(source), container = child(root, 'dataValidations'), a = rules(before, worksheet(before)), b = rules(after, worksheet(after))
  const original = container?.children.filter(n => n.local === 'dataValidation' && main(n, container!, root)) ?? []
  const originalBoxes = original.map(node => (x.attr(node, 'sqref') ?? '').trim().split(/\s+/).map(v => box(v)))
  const edits: Edit[] = [], additions: string[] = [], touched = new Set<Node>()
  let count = original.length
  for (const key of new Set([...a.keys(), ...b.keys()])) {
    const prior = a.get(key), next = b.get(key)
    if (prior?.signature === next?.signature) continue
    const range = box(key, mapping.rowOffset - 1)
    const candidates = original.filter((_, i) => originalBoxes[i].some(r => overlaps(r, range)))
    if (candidates.length > 1) fail('validation', 'Overlapping source validation rules cannot be changed safely.')
    const old = candidates[0], oldBoxes = old ? originalBoxes[original.indexOf(old)] : []
    if (old && (oldBoxes.length !== 1 || !contains(oldBoxes[0], range) || oldBoxes[0].left !== range.left || oldBoxes[0].right !== range.right || touched.has(old))) fail('validation', 'A source validation spanning other modeled columns or ranges cannot be changed safely.')
    if (prior && !old) fail('validation', 'The source validation corresponding to an imported rule is missing.')
    if (!prior && old) fail('validation', 'A new validation would overwrite an unsupported source rule.')
    if (old) touched.add(old)
    if (!next) {
      if (old!.children.some(n => !['formula1', 'formula2'].includes(n.local) || !main(n, old!, container!, root)) || old!.attrs.some(attr => attr.name.includes(':') && !attr.name.startsWith('xmlns'))) fail('validation', 'Removing this validation would discard opaque extensions.')
      edits.push({ start: old!.start, end: old!.end, value: '' }); count--; continue
    }
    const nextRoot = worksheet(after), nextContainer = child(nextRoot, 'dataValidations')!
    let fragment = old ? x.raw(source, old) : `<${root.prefix}dataValidation sqref="${boxText(range)}"/>`
    let node = x.xml(fragment)
    const attrs: Record<string, string | null> = {}
    for (const name of VALIDATION) if (!prior || x.attr(prior.node, name) !== x.attr(next.node, name)) attrs[name] = x.attr(next.node, name) ?? null
    fragment = setElement(fragment, node, attrs)
    for (const name of ['formula1', 'formula2']) {
      const oldFormula = prior?.node.children.find(n => n.local === name), newFormula = next.node.children.find(n => n.local === name && main(n, next.node, nextContainer, nextRoot))
      const was = oldFormula ? body(before, oldFormula) : null, now = newFormula ? body(after, newFormula) : null
      if (prior && was === now && x.attr(prior.node, 'type') === x.attr(next.node, 'type')) continue
      node = x.xml(fragment)
      const existing = node.children.find(n => n.local === name && main(n, node, ...(container ? [container] : []), root))
      let formula = now === null ? null : mappedFormula(now, mappings, mapping)
      if (formula !== null && epoch1904 && (x.attr(next.node, 'type') === 'date') && /^-?(?:\d+(?:\.\d*)?|\.\d+)$/.test(formula)) formula = String(Number(formula) - 1462)
      if (existing) {
        if (existing.children.length || (formula === null && existing.attrs.some(a => a.name.includes(':') && !a.name.startsWith('xmlns')))) fail('validation', 'Changing this validation formula would discard opaque extensions.')
        const value = formula === null ? '' : existing.self ? `<${existing.name}${existing.attrs.map(a => ` ${a.name}="${escape(a.value)}"`).join('')}>${escape(formula)}</${existing.name}>` : x.opening(fragment, existing, {}) + escape(formula) + fragment.slice(existing.close, existing.end)
        fragment = x.replace(fragment, [{ start: existing.start, end: existing.end, value }])
      } else if (formula !== null) {
        const value = `<${node.prefix}${name}>${escape(formula)}</${node.prefix}${name}>`
        const order = ['formula1', 'formula2', 'extLst']
        const following = node.children.find(n => main(n, node, ...(container ? [container] : []), root) && order.indexOf(n.local) > order.indexOf(name))
        if (node.self) fragment = x.append(fragment, node, value)
        else fragment = x.replace(fragment, [{ start: following?.start ?? node.close, end: following?.start ?? node.close, value }])
      }
    }
    if (old) edits.push({ start: old.start, end: old.end, value: fragment })
    else { additions.push(fragment); count++ }
  }
  if (!container) return additions.length ? setChild(source, 'dataValidations', `<${root.prefix}dataValidations count="${count}">${additions.join('')}</${root.prefix}dataValidations>`) : source
  if (container.self) return setChild(source, 'dataValidations', x.opening(source, container, { count: String(count) }, true) + additions.join('') + `</${container.name}>`)
  edits.push({ start: container.start, end: container.open, value: x.opening(source, container, { count: String(count) }) })
  if (additions.length) edits.push({ start: container.close, end: container.close, value: additions.join('') })
  return x.replace(source, edits)
}
function names(value: string, root: Node): Map<string, { node: Node; signature: string }> {
  if (children(root, 'definedNames').length > 1) fail('names', 'Duplicate defined-name containers cannot be changed safely.')
  const container = child(root, 'definedNames'), out = new Map<string, { node: Node; signature: string }>()
  for (const node of container?.children.filter(n => n.local === 'definedName' && main(n, container!, root)) ?? []) {
    const key = (x.attr(node, 'name') ?? '').toLowerCase()
    if (!key || out.has(key) || x.attr(node, 'localSheetId') !== undefined) fail('names', 'Generated defined-name identities are ambiguous or scoped.')
    out.set(key, { node, signature: JSON.stringify([x.attr(node, 'name'), body(value, node), x.attr(node, 'comment') ?? null]) })
  }
  return out
}
function patchNames(source: ReturnType<typeof workbook>, before: ReturnType<typeof workbook>, after: ReturnType<typeof workbook>, mappings: XlsxMetadataMapping[]): string {
  const a = names(before.value, before.root), b = names(after.value, after.root)
  const keys = [...new Set([...a.keys(), ...b.keys()])].filter(key => a.get(key)?.signature !== b.get(key)?.signature)
  if (!keys.length) return source.value
  if (children(source.root, 'definedNames').length > 1) fail('names', 'Duplicate source defined-name containers cannot be changed safely.')
  const container = child(source.root, 'definedNames')
  const originals = container?.children.filter(n => n.local === 'definedName' && main(n, container!, source.root)) ?? []
  const edits: Edit[] = [], additions: string[] = []
  for (const key of keys) {
    const prior = a.get(key), next = b.get(key), matches = originals.filter(n => x.attr(n, 'name')?.toLowerCase() === key), old = matches[0]
    if (key.startsWith('_xlnm.') || matches.length > 1 || (old && x.attr(old, 'localSheetId') !== undefined) || (prior && !old) || (!prior && old)) fail('names', 'A scoped or unsupported source name cannot be overwritten by a workbook name.')
    if (!next) {
      if (old!.children.length || old!.attrs.some(attr => attr.name.includes(':') && !attr.name.startsWith('xmlns'))) fail('names', 'Removing this defined name would discard opaque extensions.')
      edits.push({ start: old!.start, end: old!.end, value: '' }); continue
    }
    const formula = mappedFormula(body(after.value, next.node), mappings)
    const values: Record<string, string | null> = {}
    if (prior && x.attr(prior.node, 'name') !== x.attr(next.node, 'name')) values.name = x.attr(next.node, 'name')!
    if (!prior || x.attr(prior.node, 'comment') !== x.attr(next.node, 'comment')) values.comment = x.attr(next.node, 'comment') ?? null
    if (old) {
      if (old.children.length) fail('names', 'A source defined name has unsupported nested XML.')
      const opening = x.opening(source.value, old, values, true)
      edits.push({ start: old.start, end: old.end, value: opening + escape(formula) + `</${old.name}>` })
    } else {
      const prefix = container?.prefix ?? source.root.prefix
      additions.push(`<${prefix}definedName name="${escape(x.attr(next.node, 'name')!)}"${values.comment === null || values.comment === undefined ? '' : ` comment="${escape(values.comment)}"`}>${escape(formula)}</${prefix}definedName>`)
    }
  }
  if (!container) {
    const value = `<${source.root.prefix}definedNames>${additions.join('')}</${source.root.prefix}definedNames>`
    const following = source.root.children.find(n => main(n, source.root) && ['calcPr', 'oleSize', 'customWorkbookViews', 'pivotCaches', 'smartTagPr', 'smartTagTypes', 'webPublishing', 'fileRecoveryPr', 'webPublishObjects', 'extLst'].includes(n.local))
    return x.replace(source.value, [{ start: following?.start ?? source.root.close, end: following?.start ?? source.root.close, value }])
  }
  if (container.self) return x.replace(source.value, [{ start: container.start, end: container.end, value: x.opening(source.value, container, {}, true) + additions.join('') + `</${container.name}>` }])
  if (additions.length) edits.push({ start: container.close, end: container.close, value: additions.join('') })
  return x.replace(source.value, edits)
}
function sharedStrings(parts: Map<string, Uint8Array>, wb: ReturnType<typeof workbook>): string[] {
  const path = relationships(parts, wb.path).find(r => r.type.endsWith('/sharedStrings'))?.part
  if (!path) return []
  const value = text(parts, path), root = x.xml(value)
  const collect = (node: Node, ancestors: Node[]): string => node.local === 't' && main(node, ...ancestors) ? body(value, node) : node.children.map(n => collect(n, [node, ...ancestors])).join('')
  return children(root, 'si').map(n => collect(n, [root]))
}
function headers(value: string, shared: string[]): Map<number, string> {
  const root = worksheet(value), data = child(root, 'sheetData'), row = data?.children.find(n => n.local === 'row' && main(n, data!, root) && x.attr(n, 'r') === '1'), out = new Map<number, string>()
  if (!row) return out
  for (const cell of row.children.filter(n => n.local === 'c' && main(n, row, data!, root))) {
    const ref = parseRef(x.attr(cell, 'r') ?? '')
    if (!ref || ref.row !== 0 || ref.col >= 16384 || out.has(ref.col)) return fail('table', 'Generated header cells cannot be mapped safely.')
    const type = x.attr(cell, 't')
    const v: Node | undefined = cell.children.find(n => n.local === 'v' && main(n, cell, row, data!, root))
    if (type === 's') {
      const index = v ? Number(body(value, v)) : NaN
      if (!Number.isInteger(index) || shared[index] === undefined) fail('table', 'Generated header shared strings are missing.')
      out.set(ref.col, shared[index])
    } else if (type === 'inlineStr') {
      const inline = cell.children.find(n => n.local === 'is' && main(n, cell, row, data!, root))
      const collect = (node: Node, ancestors: Node[]): string => node.local === 't' && main(node, ...ancestors) ? body(value, node) : node.children.map(n => collect(n, [node, ...ancestors])).join('')
      out.set(ref.col, inline ? collect(inline, [cell, row, data!, root]) : '')
    } else out.set(ref.col, v ? body(value, v) : '')
  }
  return out
}
type Table = { path: string; value: string; root: Node }
function tables(parts: Map<string, Uint8Array>, sheetPart: string, sheet: Node): Table[] {
  const container = child(sheet, 'tableParts'), rels = relationships(parts, sheetPart)
  return (container?.children.filter(n => n.local === 'tablePart' && main(n, container!, sheet)) ?? []).map(node => {
    const id = node.attrs.find(a => a.name.endsWith(':id'))?.value, rel = rels.find(r => r.id === id && r.type.endsWith('/table'))
    if (!rel?.part) return fail('table', 'A table metadata relationship has no safe internal target.')
    const value = text(parts, rel.part), root = x.xml(value)
    if (root.local !== 'table' || !main(root)) fail('table', 'A table has an unsupported spreadsheet namespace.')
    return { path: rel.part, value, root }
  })
}
function tableKey(table: Table, includeNames = true): string {
  const cols = child(table.root, 'tableColumns')
  return JSON.stringify([['ref', 'headerRowCount', 'totalsRowCount'].map(a => x.attr(table.root, a) ?? null), (cols?.children ?? []).filter(n => n.local === 'tableColumn' && main(n, cols!, table.root)).map(n => (includeNames ? ['name', 'totalsRowFunction', 'totalsRowLabel'] : ['totalsRowFunction', 'totalsRowLabel']).map(a => x.attr(n, a) ?? null))])
}
function structuredReferences(parts: Map<string, Uint8Array>): boolean {
  for (const [path, bytes] of parts) {
    if (!/\.xml$/i.test(path)) continue
    let value: string
    try { value = dec.decode(bytes) } catch { return fail('table', 'Table headings cannot be renamed safely alongside unsupported XML encodings.') }
    // Only parse candidate formula-bearing parts, not arbitrary binary/opaque
    // objects. Numeric entities are decoded before checking the formula value.
    if (!/<(?:[\w.-]+:)?(?:f|formula|formula1|formula2|definedName|calculatedColumnFormula|totalsRowFormula)\b/.test(value)) continue
    const visit = (node: Node): boolean => ['f', 'formula', 'formula1', 'formula2', 'definedName', 'calculatedColumnFormula', 'totalsRowFormula'].includes(node.local)
      ? body(value, node).includes('[') : node.children.some(visit)
    if (visit(x.xml(value))) return true
  }
  return false
}
function tableColumns(table: Table): Node[] {
  const container = child(table.root, 'tableColumns')
  if (!container || children(table.root, 'tableColumns').length !== 1) return fail('table', 'Table column metadata is missing or ambiguous.')
  const columns = container.children.filter(n => n.local === 'tableColumn' && main(n, container, table.root))
  if (columns.length !== Number(x.attr(container, 'count'))) fail('table', 'Table column counts do not match their definitions.')
  const ids = columns.map(n => x.attr(n, 'id'))
  if (ids.some(id => !id || !/^[1-9]\d*$/.test(id)) || new Set(ids).size !== ids.length) fail('table', 'Table column identities are missing or ambiguous.')
  return columns
}
function patchTables(source: Map<string, Uint8Array>, baseline: Map<string, Uint8Array>, generated: Map<string, Uint8Array>, mapping: XlsxMetadataMapping, beforeText: string, afterText: string, beforeShared: string[], afterShared: string[]): ZipEntry[] {
  const before = tables(baseline, mapping.baselinePart, worksheet(beforeText)), after = tables(generated, mapping.currentPart, worksheet(afterText))
  const a = headers(beforeText, beforeShared), b = headers(afterText, afterShared)
  const changedHeaders = [...new Set([...a.keys(), ...b.keys()])].filter(key => a.get(key) !== b.get(key))
  const tableChanged = JSON.stringify(before.map(t => tableKey(t))) !== JSON.stringify(after.map(t => tableKey(t)))
  const totalsChanged = JSON.stringify(before.map(t => tableKey(t, false))) !== JSON.stringify(after.map(t => tableKey(t, false)))
  if (!tableChanged && !changedHeaders.length) return []
  const sourceText = text(source, mapping.sourcePart), original = tables(source, mapping.sourcePart, worksheet(sourceText))
  if (before.length > 1 || after.length > 1) fail('table', 'Multiple generated tables cannot be mapped safely to original objects.')
  const delta = mapping.rowOffset - 1, prior = before[0], next = after[0]
  let target: Table | undefined
  if (tableChanged && !totalsChanged && !changedHeaders.length) fail('table', 'Generated table headings changed without their corresponding worksheet header cells.')
  if (totalsChanged) {
    const generatedTable = prior ?? next!, generatedBox = box(x.attr(generatedTable.root, 'ref') ?? '', delta)
    if (generatedBox.left !== 0 || generatedBox.top !== delta || (x.attr(generatedTable.root, 'headerRowCount') ?? '1') !== '1') fail('table', 'Only a full modeled dataset table has a safe totals mapping.')
    const candidates = original.filter(table => {
      const range = box(x.attr(table.root, 'ref') ?? '')
      return range.left === generatedBox.left && range.right === generatedBox.right && range.top === generatedBox.top
    })
    if (candidates.length !== 1) fail('table', 'Creating or ambiguously mapping a totals table requires a complete table relationship mapping.')
    target = candidates[0]
    const oldBox = box(x.attr(target.root, 'ref') ?? ''), oldTotals = Number(x.attr(target.root, 'totalsRowCount') ?? 0)
    if (![0, 1].includes(oldTotals) || (x.attr(target.root, 'headerRowCount') ?? '1') !== '1') fail('table', 'The original table has unsupported header or totals rows.')
    const expectedBottom = prior ? generatedBox.bottom : generatedBox.bottom - 1
    if (oldBox.bottom !== expectedBottom) fail('table', 'The original table extent differs from the modeled dataset; its totals cannot be moved safely.')
    if (prior && Number(x.attr(prior.root, 'totalsRowCount') ?? 0) !== oldTotals) fail('table', 'Original totals omitted during import cannot be removed implicitly.')
    if (next && Number(x.attr(next.root, 'totalsRowCount') ?? 0) !== 1) fail('table', 'Generated totals metadata has an unsupported row count.')
    if (prior && next && boxText(box(x.attr(prior.root, 'ref') ?? '')) !== boxText(box(x.attr(next.root, 'ref') ?? ''))) fail('table', 'Changing the modeled table extent requires structural reference rewriting.')
  }
  const replacements: ZipEntry[] = []
  for (const table of original) {
    const range = box(x.attr(table.root, 'ref') ?? ''), columns = tableColumns(table), edits: Edit[] = []
    if (columns.length !== range.right - range.left + 1) fail('table', 'Original table column definitions do not match its range.')
    const relevantHeaders = range.top === mapping.rowOffset - 1 && (x.attr(table.root, 'headerRowCount') ?? '1') === '1'
      ? changedHeaders.filter(col => col >= range.left && col <= range.right) : []
    if (relevantHeaders.length && structuredReferences(source)) fail('table', 'Renaming this table heading would leave original structured-reference formulas pointing at the old column name.')
    const finalNames = columns.map((column, i) => relevantHeaders.includes(range.left + i) ? b.get(range.left + i) ?? '' : x.attr(column, 'name') ?? '')
    if (relevantHeaders.length && (finalNames.some(name => !name.trim() || name.length > 255) || new Set(finalNames.map(name => name.toLowerCase())).size !== finalNames.length)) fail('table', 'Excel table headings must remain non-empty, unique and within 255 characters.')
    let priorCols: Node[] = [], nextCols: Node[] = []
    if (table === target) {
      priorCols = prior ? tableColumns(prior) : []
      nextCols = next ? tableColumns(next) : []
      if ((prior && priorCols.length !== columns.length) || (next && nextCols.length !== columns.length)) fail('table', 'Generated totals columns do not match the original table.')
    }
    columns.forEach((column, i) => {
      const attrs: Record<string, string | null> = {}
      if (relevantHeaders.includes(range.left + i)) attrs.name = finalNames[i]
      if (table === target) for (const name of ['totalsRowFunction', 'totalsRowLabel']) {
        const was = priorCols[i] ? x.attr(priorCols[i], name) : undefined, now = nextCols[i] ? x.attr(nextCols[i], name) : undefined
        if (was !== now) attrs[name] = now ?? null
      }
      if (Object.keys(attrs).length) {
        if (('totalsRowFunction' in attrs || 'totalsRowLabel' in attrs) && column.children.some(n => n.local === 'totalsRowFormula')) fail('table', 'A custom original totals formula cannot be overwritten implicitly by a function property.')
        edits.push({ start: column.start, end: column.open, value: x.opening(table.value, column, attrs) })
      }
    })
    if (table === target) {
      const newBox = next ? box(x.attr(next.root, 'ref') ?? '', delta) : { ...range, bottom: range.bottom - 1 }
      const enabled = !!next
      if (!enabled && columns.some(column => column.children.some(n => n.local === 'totalsRowFormula') || ![undefined, 'sum', 'average', 'count', 'min', 'max', 'none'].includes(x.attr(column, 'totalsRowFunction')))) fail('table', 'Removing these totals would discard unsupported original totals formulas.')
      const resized = boxText(range) !== boxText(newBox), toggled = Number(x.attr(table.root, 'totalsRowCount') ?? 0) !== (enabled ? 1 : 0)
      if (resized || toggled) edits.push({ start: table.root.start, end: table.root.open, value: x.opening(table.value, table.root, { ...(resized ? { ref: boxText(newBox) } : {}), ...(toggled ? { totalsRowCount: enabled ? '1' : '0', totalsRowShown: enabled ? '1' : '0' } : {}) }) })
      const autoFilter = child(table.root, 'autoFilter')
      if (autoFilter) {
        const filterBox = box(x.attr(autoFilter, 'ref') ?? ''), expected = { ...range, bottom: range.bottom - Number(x.attr(table.root, 'totalsRowCount') ?? 0) }
        if (boxText(filterBox) !== boxText(expected)) fail('table', 'The original table filter has a custom extent that cannot follow totals changes safely.')
        const newFilter = { ...newBox, bottom: newBox.bottom - (enabled ? 1 : 0) }
        if (boxText(filterBox) !== boxText(newFilter)) edits.push({ start: autoFilter.start, end: autoFilter.open, value: x.opening(table.value, autoFilter, { ref: boxText(newFilter) }) })
      }
    }
    const current = x.replace(table.value, edits)
    if (current !== table.value) replacements.push({ name: table.path, data: enc.encode(current) })
  }
  return replacements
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
type ColumnDelta = Record<string, string | null>
function widths(root: Node): Map<number, { width?: string; hidden: boolean }> {
  const out = new Map<number, { width?: string; hidden: boolean }>(), cols = child(root, 'cols')
  if (!cols) return out
  for (const col of cols.children.filter(n => n.local === 'col' && main(n, cols, root))) {
    const from = number(x.attr(col, 'min'), 1, 16384, 'columns'), to = number(x.attr(col, 'max'), from, 16384, 'columns'), width = x.attr(col, 'width')
    if (!Number.isInteger(from) || !Number.isInteger(to)) fail('columns', 'Column ranges must use whole column indices.')
    if (col.attrs.some(a => !['min', 'max', 'width', 'customWidth', 'hidden'].includes(a.name) && !a.name.startsWith('xmlns'))) fail('columns', 'Generated column metadata contains an unsupported attribute.')
    const hidden = x.attr(col, 'hidden')
    if (hidden !== undefined && !['0', '1', 'true', 'false'].includes(hidden)) fail('columns', 'Generated hidden-column metadata is invalid.')
    const state = { ...(width === undefined ? {} : { width: String(number(width, 0, 255, 'columns')) }), hidden: hidden === '1' || hidden === 'true' }
    for (let c = from; c <= to; c++) { if (out.has(c)) fail('columns', 'Overlapping generated column ranges cannot be mapped safely.'); out.set(c, state) }
  }
  return out
}
function widthChanges(before: Node, after: Node): Map<number, ColumnDelta> {
  const a = widths(before), b = widths(after), out = new Map<number, ColumnDelta>()
  const formatKey = (root: Node) => { const n = child(root, 'sheetFormatPr'); return JSON.stringify(n?.attrs.map(a => [a.name, a.value]).sort()) }
  if (formatKey(before) !== formatKey(after)) fail('columns', 'Changing worksheet default dimensions needs an explicit source default mapping.')
  for (const c of new Set([...a.keys(), ...b.keys()])) {
    const prior = a.get(c), next = b.get(c), attrs: ColumnDelta = {}
    if (prior?.width !== next?.width) {
      if (next?.width === undefined) fail('columns', 'Removing a generated column-width mapping requires an explicit source default-width mapping.')
      attrs.width = next!.width!; attrs.customWidth = '1'
    }
    if ((prior?.hidden ?? false) !== (next?.hidden ?? false)) attrs.hidden = next?.hidden ? '1' : '0'
    if (Object.keys(attrs).length) out.set(c, attrs)
  }
  return out
}
function patchWidths(source: string, changes: Map<number, ColumnDelta>): string {
  if (!changes.size) return source
  const root = worksheet(source), cols = child(root, 'cols'), pending = new Map(changes), edits: Edit[] = []
  const selectedColumns = [...changes.keys()].sort((a, b) => a - b)
  let selectedAt = 0
  const ranges: Array<{ from: number; to: number; node: Node }> = []
  for (const node of cols?.children.filter(n => n.local === 'col' && main(n, cols!, root)) ?? []) {
    const from = number(x.attr(node, 'min'), 1, 16384, 'columns'), to = number(x.attr(node, 'max'), from, 16384, 'columns')
    if (!Number.isInteger(from) || !Number.isInteger(to)) fail('columns', 'Column ranges must use whole column indices.')
    if (ranges.length && ranges[ranges.length - 1].from > from) fail('columns', 'Unordered original column ranges cannot be split safely.')
    if (ranges.length && from <= ranges[ranges.length - 1].to) fail('columns', 'Overlapping original column ranges cannot be split safely.')
    ranges.push({ from, to, node })
    while (selectedAt < selectedColumns.length && selectedColumns[selectedAt] < from) selectedAt++
    const selected: number[] = []
    while (selectedAt < selectedColumns.length && selectedColumns[selectedAt] <= to) selected.push(selectedColumns[selectedAt++])
    if (!selected.length) continue
    if (node.children.length && (from !== to || selected.length !== 1)) fail('columns', 'A column range with opaque child metadata cannot be split safely.')
    let at = from, value = ''
    const emit = (lo: number, hi: number, attrs: ColumnDelta = {}) => setElement(source, node, { min: String(lo), max: String(hi), ...attrs })
    for (const c of selected) { if (at < c) value += emit(at, c - 1); value += emit(c, c, changes.get(c)); at = c + 1; pending.delete(c) }
    if (at <= to) value += emit(at, to)
    edits.push({ start: node.start, end: node.end, value })
  }
  const attributes = (attrs: ColumnDelta) => Object.entries(attrs).map(([key, value]) => ` ${key}="${value}"`).join('')
  if (!cols) return setChild(source, 'cols', `<${root.prefix}cols>${[...pending].sort(([a], [b]) => a - b).map(([c, attrs]) => `<${root.prefix}col min="${c}" max="${c}"${attributes(attrs)}/>`).join('')}</${root.prefix}cols>`)
  let rangeAt = 0
  for (const [c, attrs] of [...pending].sort(([a], [b]) => a - b)) {
    while (rangeAt < ranges.length && ranges[rangeAt].from <= c) rangeAt++
    const next = ranges[rangeAt]?.node
    const at = next?.start ?? cols.close
    edits.push({ start: at, end: at, value: `<${cols.prefix}col min="${c}" max="${c}"${attributes(attrs)}/>` })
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
  const paneNames = ['topLeft', 'topRight', 'bottomLeft', 'bottomRight']
  const identities = selections.map(n => x.attr(n, 'pane') ?? 'topLeft')
  if (identities.some(name => !paneNames.includes(name)) || new Set(identities).size !== identities.length) fail('views', 'Duplicate or unknown selection pane identities cannot be mapped safely.')
  const collapse = (pane: string): string => {
    const right = !!values?.xSplit && pane.endsWith('Right'), bottom = !!values?.ySplit && pane.startsWith('bottom')
    return bottom ? right ? 'bottomRight' : 'bottomLeft' : right ? 'topRight' : 'topLeft'
  }
  const priorActive = old ? x.attr(old, 'activePane') ?? 'topLeft' : undefined
  if (priorActive !== undefined && !paneNames.includes(priorActive)) fail('views', 'The original active pane identity cannot be mapped safely.')
  if (values && priorActive !== undefined) values.activePane = collapse(priorActive)
  // Excel normally has one selection for EACH visible pane. Keep all of them
  // when both split axes remain. Removing an axis collapses pane identities;
  // the previous active pane wins, preserving its selected cells and metadata.
  // Inactive view-only anchors can disappear with their pane, opaque data cannot.
  const groups = new Map<string, Node[]>()
  selections.forEach((selection, i) => {
    const pane = collapse(identities[i]), group = groups.get(pane) ?? []
    group.push(selection); groups.set(pane, group)
  })
  for (const [pane, group] of groups) {
    const chosen = group.find(n => (x.attr(n, 'pane') ?? 'topLeft') === priorActive)
      ?? group.find(n => (x.attr(n, 'pane') ?? 'topLeft') === pane) ?? group[0]
    for (const selection of group) {
      if (selection !== chosen) {
        if (selection.children.length || selection.attrs.some(a => !['pane', 'activeCell', 'activeCellId', 'sqref'].includes(a.name) && !a.name.startsWith('xmlns'))) fail('views', 'Collapsing these panes would discard opaque selection metadata.')
        edits.push({ start: selection.start, end: selection.end, value: '' })
      } else {
        const oldPane = x.attr(selection, 'pane'), nextPane = values ? pane : null
        if (oldPane !== nextPane && !(oldPane === undefined && (nextPane === 'topLeft' || nextPane === null))) edits.push({ start: selection.start, end: selection.open, value: x.opening(source, selection, { pane: nextPane }) })
      }
    }
  }
  if (!values && old && (old.children.length || old.attrs.some(a => !PANE.includes(a.name as typeof PANE[number]) && !a.name.startsWith('xmlns')))) fail('views', 'Removing a pane would discard opaque metadata.')
  const value = values ? old ? setElement(source, old, values) : x.opening(`<${view.prefix}pane/>`, x.xml(`<${view.prefix}pane/>`), values) : ''
  if (old) edits.push({ start: old.start, end: old.end, value })
  else if (value) {
    if (view.self) return x.replace(source, [{ start: view.start, end: view.end, value: x.opening(source, view, {}, true) + value + `</${view.name}>` }])
    edits.push({ start: view.open, end: view.open, value })
  }
  return x.replace(source, edits)
}

export async function overlayXlsxMetadata(input: XlsxMetadataInput): Promise<{ parts: ZipEntry[] }> {
  const [source, baseline, generated] = await Promise.all([readXlsxPackageParts(input.source), readXlsxPackageParts(input.baseline), readXlsxPackageParts(input.generated)])
  const parts: ZipEntry[] = []
  const sourceWorkbook = workbook(source), beforeWorkbook = workbook(baseline), afterWorkbook = workbook(generated)
  const beforeShared = sharedStrings(baseline, beforeWorkbook), afterShared = sharedStrings(generated, afterWorkbook)
  const seen = new Set<string>()
  for (const mapping of input.mappings) {
    if (seen.has(mapping.sourcePart) || !Number.isInteger(mapping.rowOffset) || mapping.rowOffset < 0 || mapping.rowOffset > 1048576) fail('mapping', 'Worksheet metadata mapping is ambiguous or out of bounds.')
    seen.add(mapping.sourcePart)
    const beforeText = text(baseline, mapping.baselinePart), afterText = text(generated, mapping.currentPart)
    const before = worksheet(beforeText), after = worksheet(afterText)
    parts.push(...patchTables(source, baseline, generated, mapping, beforeText, afterText, beforeShared, afterShared))
    const widths = widthChanges(before, after), freezeChanged = paneKey(before) !== paneKey(after)
    const validationsChanged = validationChanges(beforeText, afterText)
    if (!widths.size && !freezeChanged && !validationsChanged) continue
    const original = text(source, mapping.sourcePart)
    let current = patchWidths(original, widths)
    if (freezeChanged) current = patchPane(current, pane(before), pane(after), mapping.rowOffset - 1)
    if (validationsChanged) current = patchValidations(current, beforeText, afterText, mapping, input.mappings, sourceWorkbook.epoch1904)
    if (current !== original) parts.push({ name: mapping.sourcePart, data: enc.encode(current) })
  }
  const currentWorkbook = patchNames(sourceWorkbook, beforeWorkbook, afterWorkbook, input.mappings)
  if (currentWorkbook !== sourceWorkbook.value) parts.push({ name: sourceWorkbook.path, data: enc.encode(currentWorkbook) })
  if (new Set(parts.map(part => part.name.toLowerCase())).size !== parts.length) fail('mapping', 'Multiple metadata mappings target the same original package part.')
  return { parts }
}
