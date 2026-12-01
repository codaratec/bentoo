#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Imported Excel formulas are content, including sources dash cannot execute.
// Exercise the real Grid/Store edit paths, then inspect the original worksheet
// in the exported ZIP. The DOM shim checks event wiring; it does not do layout.
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import type { DashDoc, CellOverride, TableSheet } from '../dash/src/model.ts'
import type { Clip, PasteWhat } from '../dash/src/pastespecial.ts'

registerHooks({ load(url, context, next) {
  return url.endsWith('.css')
    ? { format: 'module', source: 'export {}', shortCircuit: true }
    : next(url, context)
} })
const { installDom } = await import('./lib/dash-dom.ts')
const dom = installDom()
// List-menu cleanup uses this native DOM operation, outside the shim's older
// grid surface. Keep the compatibility adapter local to this focused rig.
Object.assign(dom.doc.body, { removeChild(child: ReturnType<typeof dom.doc.createElement>) { child.remove(); return child } })
const { Grid, coerceForColumn } = await import('../dash/src/grid.ts')
const { Store, readCell } = await import('../dash/src/store.ts')
const { importXlsx, exportXlsx, installXlsxAssets, _internals: xml } = await import('../dash/src/xlsx.ts')
const { readZip, writeZip } = await import('../dash/src/zip.ts')
const { planPasteSpecial, tablePastePatches } = await import('../dash/src/pastespecial.ts')
const { buildTarget, searchTarget, planReplace } = await import('../dash/src/find.ts')
const { closeListMenu } = await import('../dash/src/datavalid.ts')

let checks = 0, failures = 0, cases = 0
function ok(value: unknown, message: string): void {
  checks++
  if (!value) failures++
  console.log(`  ${value ? 'ok  ' : 'FAIL'} ${message}`)
}
const json = (value: unknown): string => JSON.stringify(value)
const shape = (doc: DashDoc): string => json({ ...doc, modified: undefined })
const encode = new TextEncoder(), decode = new TextDecoder()
const PART = 'xl/worksheets/sheet1.xml'
const SOURCE = '=UNKNOWN()'
const original = await readZip(new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url))))

// Start with openpyxl's independent workbook: retain its picture/chart/comment,
// styles and worksheet relationships. Only the named test cell is replaced.
async function fixture(address = 'B2'): Promise<DashDoc> {
  const parts = new Map(original)
  const sourceXml = decode.decode(parts.get(PART)!)
  const expression = new RegExp(`<c\\b([^>]*\\br="${address}"[^>]*)>[\\s\\S]*?<\\/c>`)
  const cached = address === 'B2' ? 10 : 20
  parts.set(PART, encode.encode(sourceXml.replace(expression, (_, attrs: string) =>
    `<c${attrs.replace(/\bt="[^"]*"/g, '')} xmlns:probe="urn:bentoo:edit-test" probe:keep="opaque"><f>UNKNOWN()</f><v>${cached}</v><extLst><ext uri="urn:bentoo:edit-test"><probe:keep value="original"/></ext></extLst></c>`)))
  const input = await writeZip([...parts].map(([name, data]) => ({ name, data })))
  const imported = await importXlsx(input, { idPrefix: 'edit', names: true })
  const doc: DashDoc = { format: 'bento/dash', version: 1, docId: 'excel-edit-identity', title: 'Excel edits', sheets: imported.sheets, names: imported.names }
  installXlsxAssets(doc, imported)
  return doc
}
const defaultFixture = await fixture()
const fillFixture = await fixture('B3')

function mount(withValue: boolean, fill = false) {
  const doc = structuredClone(fill ? fillFixture : defaultFixture)
  const sheet = doc.sheets[0] as TableSheet
  const row = fill ? 1 : 0, col = 1, rid = row + 1, key = `${sheet.columns[col].id}:${rid}`
  sheet.cells ??= {}
  sheet.cells[key] = { ...sheet.cells[key], ...(withValue ? { v: 123 } : {}), reviewOpaque: { source: 'retained', n: 7 } } as CellOverride
  const host = dom.doc.createElement('div')
  dom.doc.body.appendChild(host)
  const store = new Store(doc)
  const grid = new Grid({ el: host as never, store, sheetId: sheet.id })
  const scroll = host.querySelector('.dg-scroll')!
  scroll.clientHeight = 600; scroll.clientWidth = 900
  grid.sel.moveTo(row, col); grid.paint()
  return { store, grid, host, row, col, key, address: fill ? 'B3' : 'B2', sheet: () => store.doc.sheets[0] as TableSheet }
}
type Mounted = ReturnType<typeof mount>
const cellOverride = (m: Mounted) => m.sheet().cells?.[m.key]
function visibleValue(m: Mounted): unknown {
  const over = cellOverride(m)
  return over && Object.hasOwn(over, 'v') ? over.v : readCell(m.sheet().data[m.sheet().columns[m.col].id], m.row)
}
function annotations(over: CellOverride | undefined): string {
  const { f: _f, xlsxF: _source, v: _v, ...rest } = over ?? {}
  return json(rest)
}
const event = (type: string, extra: Record<string, unknown> = {}) => ({
  type, preventDefault() {}, stopPropagation() {}, ...extra,
})
function inCell(m: Mounted, text: string): void {
  m.grid.sel.moveTo(m.row, m.col); m.grid.paint()
  ok(m.grid.typeInto(text[0]), 'typing opens the real in-cell editor')
  const cell = m.host.querySelector('.dg-cell.dg-editing')!
  cell.textContent = text
  cell.dispatchEvent(event('keydown', { key: 'Enter', shiftKey: false }))
}
async function exportedCell(m: Mounted) {
  const parts = await readZip((await exportXlsx(m.store.doc)).bytes)
  const cell = [...xml.elements(decode.decode(parts.get(PART)!), 'c')].find(c => xml.attr(c.a, 'r') === m.address)
  if (!cell) throw new Error(`original cell container ${m.address} disappeared`)
  return { cell, parts }
}
async function checkExport(m: Mounted, formula: string | undefined, value?: unknown): Promise<void> {
  const { cell, parts } = await exportedCell(m)
  const actual = xml.element(cell.body, 'f')?.body
  ok(actual === formula, `${m.address} export ${formula === undefined ? 'removes the old formula' : `contains ${formula}`}`)
  ok(xml.attr(cell.a, 'keep') === 'opaque' && cell.body.includes('<probe:keep value="original"/>'), 'export retains unknown original cell attributes and extension payload')
  const old = [...xml.elements(decode.decode(original.get(PART)!), 'c')].find(c => xml.attr(c.a, 'r') === m.address)!
  ok(xml.attr(cell.a, 's') === xml.attr(old.a, 's'), 'export retains the original cell style index')
  ok(Buffer.from(parts.get('xl/styles.xml')!).equals(Buffer.from(original.get('xl/styles.xml')!)), 'export keeps untouched original style-part bytes')
  if (value !== undefined) {
    const payload = xml.element(cell.body, 'v')?.body
    const actualValue = xml.attr(cell.a, 't') === 's'
      ? xml.readSharedStrings(decode.decode(parts.get('xl/sharedStrings.xml')!))[Number(payload)]
      : xml.attr(cell.a, 't') === 'inlineStr'
        ? [...xml.elements(xml.element(cell.body, 'is')?.body ?? '', 't')].map(c => c.body).join('')
        : payload === undefined ? null : Number(payload)
    ok(actualValue === value, `exported cached/value payload matches the replacement (${json(actualValue)}, expected ${json(value)})`)
  }
}

async function exercise(label: string, withValue: boolean, action: (m: Mounted) => void, expected: unknown,
  formula?: string, fill = false): Promise<void> {
  cases++
  console.log(`\n${label}, ${withValue ? 'with' : 'without'} a cached value override`)
  const m = mount(withValue, fill)
  const before = shape(m.store.doc), notes = annotations(cellOverride(m))
  ok(cellOverride(m)?.xlsxF === SOURCE, 'fixture actually carries an unsupported imported formula')
  action(m)
  const after = shape(m.store.doc), over = cellOverride(m)
  ok(over?.xlsxF === undefined && over?.f === formula, 'the committed model replaces preserved formula content')
  if (formula !== undefined) ok(!Object.hasOwn(over ?? {}, 'v'), 'assigning a new formula removes the displaced cached-value override')
  if (formula === undefined) ok(!Object.hasOwn(over ?? {}, 'v') && visibleValue(m) === expected, 'plain replacement removes the stale override and exposes the new column value')
  ok(annotations(over) === notes, 'formatting and unknown model metadata survive the edit')
  await checkExport(m, formula?.slice(1), expected)
  ok(m.store.undo() && shape(m.store.doc) === before && !m.store.canUndo, 'one undo restores the exact formula, cached override, annotations and source assets')
  await checkExport(m, 'UNKNOWN()')
  ok(m.store.redo() && shape(m.store.doc) === after && !m.store.canRedo, 'one redo restores the entire replacement')
  m.host.remove()
}

for (const withValue of [false, true]) {
  await exercise('Clear selection', withValue, m => m.grid.clearSelection(), null)
  await exercise('Plain formula-bar entry', withValue, m => m.grid.setActiveCell('47'), 47)
  await exercise('External TSV paste', withValue, m => m.grid.pasteTsv('51'), '51')
  await exercise('Remembered plain paste', withValue, m => {
    m.grid.sel.moveTo(1, 1); m.grid.paint()
    const copied = m.grid.copyTsv()
    m.grid.sel.moveTo(m.row, m.col); m.grid.paint(); m.grid.pasteTsv(copied)
  }, 20)
  await exercise('Plain fill down', withValue, m => {
    m.grid.sel.moveTo(0, 1).extendTo(1, 1); m.grid.paint(); m.grid.fillDownSelection()
  }, 10, undefined, true)
  await exercise('In-cell numeric entry', withValue, m => inCell(m, '61'), 61)
  await exercise('In-cell new formula', withValue, m => inCell(m, '=2+3'), 5, '=2+3')
}

function tableTarget(m: Mounted) {
  const sheet = m.sheet()
  return {
    sheetId: sheet.id,
    colAt: (dc: number) => {
      const c = sheet.columns[m.col + dc]
      return c ? { ...c, index: m.col + dc } : null
    },
    ridAt: (dr: number) => m.row + dr < sheet.rids.reduce((n, [, count]) => n + count, 0) ? m.row + dr + 1 : -1,
    rowOf: (rid: number) => rid - 1,
    overrideAt: (key: string) => sheet.cells?.[key],
  }
}
function special(m: Mounted, what: PasteWhat): void {
  const clip: Clip = { kind: 'table', rows: [[{ v: 73, f: '=7+3', look: { italic: true }, r: m.row, c: m.col }]] }
  const write = tablePastePatches(tableTarget(m), planPasteSpecial(clip, { what }))
  m.store.commit(write.patches)
}
for (const withValue of [false, true]) {
  // No source look is supplied for content-only tests: annotations must remain.
  for (const what of ['values', 'formulas'] as const) await exercise(`Paste special ${what}`, withValue, m => {
    const clip: Clip = { kind: 'table', rows: [[{ v: 73, f: '=7+3', r: m.row, c: m.col }]] }
    m.store.commit(tablePastePatches(tableTarget(m), planPasteSpecial(clip, { what })).patches)
  }, what === 'values' ? 73 : 10, what === 'formulas' ? '=7+3' : undefined)
  cases++
  const m = mount(withValue), before = shape(m.store.doc), held = visibleValue(m)
  special(m, 'formats')
  ok(cellOverride(m)?.xlsxF === SOURCE && visibleValue(m) === held && cellOverride(m)?.italic === true, 'formats-only paste keeps imported formula and cached value while applying appearance')
  ok((cellOverride(m) as unknown as { reviewOpaque: unknown }).reviewOpaque !== undefined, 'formats-only paste keeps unknown metadata')
  const { cell } = await exportedCell(m)
  ok(xml.element(cell.body, 'f')?.body === 'UNKNOWN()' && Number(xml.element(cell.body, 'v')?.body) === held,
    'formats-only export retains original formula and its current cached value')
  ok(m.store.undo() && shape(m.store.doc) === before && !m.store.canUndo, 'formats-only paste is one reversible action')
  ok(m.store.redo() && cellOverride(m)?.xlsxF === SOURCE && cellOverride(m)?.italic === true, 'formats-only redo still keeps the source formula')
  m.host.remove()
}

for (const withValue of [false, true]) {
  cases++
  console.log(`\nFind/replace cached value, ${withValue ? 'with' : 'without'} an override`)
  const m = mount(withValue), before = shape(m.store.doc), notes = annotations(cellOverride(m))
  const query = { query: withValue ? '123' : '10', wholeCell: true }
  const hits = searchTarget(buildTarget(m.store.doc, m.sheet(), null), query)
    .filter(hit => hit.col === m.col && hit.canonRow === m.row)
  const plan = planReplace(hits, new Map([[m.sheet().id, m.sheet()]]), query, '89', coerceForColumn)
  ok(plan.done === 1 && hits.length === 1 && !hits[0].locked, 'find targets the displayed cached value as an editable match')
  m.store.commit(plan.patches)
  ok(visibleValue(m) === 89 && cellOverride(m)?.xlsxF === undefined && annotations(cellOverride(m)) === notes, 'replace removes preserved formula without dropping annotations')
  await checkExport(m, undefined, 89)
  ok(m.store.undo() && shape(m.store.doc) === before && !m.store.canUndo, 'one undo restores find/replace source and cache exactly')
  ok(m.store.redo() && visibleValue(m) === 89 && cellOverride(m)?.xlsxF === undefined, 'find/replace redo reinstates the replacement')
  m.host.remove()
}

// A dropdown has an independent writer. Open the actual rendered menu and
// click its option, rather than calling the callback or constructing patches.
for (const computed of [false, true]) {
  cases++
  const m = mount(true), sheet = m.sheet(), column = sheet.columns[m.col]
  column.validate = { kind: 'list', list: ['17', '23'], on: 'warn' }
  if (computed) column.formula = '1+1'
  m.grid.paint()
  const before = shape(m.store.doc)
  const arrow = m.host.querySelector('.dg-cell[data-col="' + column.id + '"] .dv-arrow')!
  ok(computed ? !arrow : !!arrow, computed ? 'computed columns suppress the editable dropdown control' : 'list validation emits a real dropdown control')
  arrow?.dispatchEvent(event('mousedown'))
  const menu = dom.doc.body.querySelector('.dv-menu')
  if (computed) {
    ok(!menu, 'computed-column dropdown refuses to open')
    m.grid.sel.moveTo(m.row, m.col); m.grid.clearSelection()
    m.grid.setActiveCell('99'); m.grid.pasteTsv('88')
    ok(shape(m.store.doc) === before && !m.store.canUndo, 'computed-column clear, plain entry and paste leave all content and source untouched')
  } else {
    const option = menu?.querySelector('.dv-opt')
    ok(!!option, 'the dropdown opens its actual list menu')
    option!.dispatchEvent(event('click'))
    ok(visibleValue(m) === 17 && cellOverride(m)?.xlsxF === undefined && !Object.hasOwn(cellOverride(m) ?? {}, 'v'), 'dropdown selection replaces the preserved formula and stale cached override')
    await checkExport(m, undefined, 17)
    ok(m.store.undo() && shape(m.store.doc) === before && !m.store.canUndo, 'dropdown replacement is one undoable edit')
    ok(m.store.redo() && visibleValue(m) === 17, 'dropdown replacement redoes correctly')
  }
  closeListMenu(); m.host.remove()
}

{
  cases++
  const m = mount(true), column = m.sheet().columns[m.col]
  column.validate = { kind: 'list', list: ['17'], on: 'warn' }
  m.grid.paint()
  m.host.querySelector('.dg-cell[data-col="' + column.id + '"] .dv-arrow')!.dispatchEvent(event('mousedown'))
  const option = dom.doc.body.querySelector('.dv-menu .dv-opt')!
  ok(!!option, 'a live dropdown option is available before the column becomes computed')
  // Another writer can change the column while a menu is already open. The
  // callback must check again, even though the original arrow was editable.
  column.formula = '1+1'
  const before = shape(m.store.doc)
  option.dispatchEvent(event('click'))
  ok(shape(m.store.doc) === before && !m.store.canUndo, 'a previously opened dropdown cannot overwrite a now-computed column')
  closeListMenu(); m.host.remove()
}

console.log(`\ndash imported Excel edits: ${checks - failures}/${checks} checks passed (${cases} cases)`)
if (failures) process.exitCode = 1
