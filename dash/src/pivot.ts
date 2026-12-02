// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Browser rendering stays here; the pure pivot engine is dispatched to this app's WASM.
import './pivot.css'
import type { Column, TableSheet } from './model.ts'
import { readCell } from './store.ts'
import { formatValue } from './format.ts'
import { t } from './i18n.ts'
import { label, valueName } from './pivot-reference.ts'
import type { AggFn, Drill, PivotRow, PivotColumn, PivotResult } from './pivot-reference.ts'
import { drillDown } from './pivot-runtime.ts'
export * from './pivot-reference.ts'
export { runPivot, drillDown, defaultPivot, newPivotSheet, pivotRuntimeStats } from './pivot-runtime.ts'
const totalCaption = (path: unknown[]): string => t('{name} total').replace('{name}', label(path[path.length - 1]))
// --- rendering -------------------------------------------------------------
//
// One table, drawn whole. There is no virtualisation here and that is a
// deliberate limit rather than an oversight: a pivot with more rows than fit on
// screen has failed as a pivot — it is a summary, and a summary you have to
// scroll for a minute is the source table wearing a hat. The renderer caps and
// SAYS SO instead of quietly drawing the first thousand.

/** Past this a pivot has stopped summarising. Rendered, then capped with a note. */
export const PIVOT_ROW_CAP = 2000

export interface PivotViewOpts {
  /** the source sheet, for column names, number formats and the drill-down table */
  sheet: TableSheet
  /** formula columns, as `runPivot` takes them */
  computed?: Map<string, unknown[]>
  /** clicked a cell — the host may take over instead of the built-in drawer */
  onDrill?: (drill: Drill, row: PivotRow, col: PivotColumn) => void
}

const el = <K extends keyof HTMLElementTagNameMap>(
  tag: K, cls?: string, text?: string,
): HTMLElementTagNameMap[K] => {
  const e = document.createElement(tag)
  if (cls) e.className = cls
  if (text !== undefined) e.textContent = text
  return e
}

/**
 * Format an aggregated number.
 *
 * A COUNT IS NOT MONEY. Counting a currency column and printing "$14.00" for
 * fourteen rows is the kind of wrong that a reader believes, so counts take a
 * plain integer format and everything else inherits the source column's — an
 * average of a money column is money, a sum of a percent column is a percent.
 */
function formatAgg(v: number | null, fn: AggFn, source: Column | undefined): string {
  if (v === null) return ''
  if (fn === 'count' || fn === 'countDistinct') {
    return new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 }).format(v)
  }
  return formatValue(v, source ?? { type: 'number' })
}

/**
 * Draw a pivot into a host element. Returns a teardown, as `renderChart` does.
 *
 * Re-renders whole. The tables here are small by construction (see the cap
 * above), and a diffing renderer would be a lot of machinery guarding a repaint
 * that costs under a millisecond.
 */
export function mountPivot(host: HTMLElement, res: PivotResult, opts: PivotViewOpts): () => void {
  const { sheet } = opts
  const colOf = (id: string): Column | undefined => sheet.columns.find((c) => c.id === id)
  const nameOf = (id: string): string => colOf(id)?.name ?? id

  host.textContent = ''
  const wrap = el('div', 'dxp')

  if (res.findings.length) {
    const box = el('div', 'dxp-findings')
    for (const f of res.findings) box.append(el('div', 'dxp-finding', f.detail))
    wrap.append(box)
  }

  if (!res.values.length) {
    wrap.append(el('p', 'dxp-empty', t('Add a value field to summarise.')))
    host.append(wrap)
    return () => { host.textContent = '' }
  }

  const scroll = el('div', 'dxp-scroll')
  const table = el('table', 'dxp-table')
  const thead = el('thead')
  const rowSpan = res.header.length || 1

  // The row-field captions sit in the top-left corner block, spanning every
  // header row — the one place in the table where the ROW axis gets named at
  // all. Without it a two-level pivot is two columns of words with no clue
  // which is which.
  const corner = el('th', 'dxp-corner')
  corner.rowSpan = rowSpan
  corner.colSpan = Math.max(1, res.rowFields.length)
  corner.textContent = res.rowFields.map(nameOf).join(' · ')

  res.header.forEach((hrow, i) => {
    const tr = el('tr')
    if (i === 0) tr.append(corner)
    for (const cell of hrow) {
      const th = el('th', `dxp-h dxp-${cell.kind}${cell.total ? ' dxp-total' : ''}`)
      th.colSpan = cell.span
      th.textContent = cell.total ? String(cell.label) : label(cell.label)
      tr.append(th)
    }
    thead.append(tr)
  })
  if (!res.header.length) {
    const tr = el('tr')
    tr.append(corner)
    thead.append(tr)
  }
  table.append(thead)

  const tbody = el('tbody')
  const shown = Math.min(res.rows.length, PIVOT_ROW_CAP)
  for (let ri = 0; ri < shown; ri++) {
    const row = res.rows[ri]
    const tr = el('tr', `dxp-r dxp-${row.kind}`)

    // Row headers: one cell per row field, with the ancestors that repeat from
    // the previous line left blank. Repeating "North" down forty lines is how a
    // pivot stops looking like an outline and starts looking like a export.
    const prev = ri > 0 ? res.rows[ri - 1] : null
    if (row.kind === 'grand') {
      const th = el('th', 'dxp-rh dxp-total')
      th.colSpan = Math.max(1, res.rowFields.length)
      th.textContent = t('Grand total')
      tr.append(th)
    } else if (row.kind === 'subtotal') {
      const th = el('th', 'dxp-rh dxp-total')
      th.colSpan = Math.max(1, res.rowFields.length)
      th.textContent = totalCaption(row.path)
      tr.append(th)
    } else {
      for (let l = 0; l < Math.max(1, res.rowFields.length); l++) {
        const same = prev && prev.kind === 'leaf' && prev.codes[l] === row.codes[l]
          && prev.codes.slice(0, l).join(',') === row.codes.slice(0, l).join(',')
        tr.append(el('th', 'dxp-rh', same ? '' : label(row.path[l])))
      }
    }

    row.cells.forEach((cell, ci) => {
      const c = res.columns[ci]
      const td = el('td', `dxp-c dxp-${c.kind}${row.kind !== 'leaf' ? ' dxp-total' : ''}`)
      td.textContent = formatAgg(cell.v, c.value.fn, colOf(c.value.col))
      if (cell.rows === 0) {
        td.classList.add('dxp-gap')
        // A gap is titled, because an empty cell and a cell holding an empty
        // string look identical and mean opposite things.
        td.title = t('no rows')
      } else {
        td.title = t('{n} source rows').replace('{n}', String(cell.rows))
        // A COUNT reads every value, number or not — "Count of Owner" counts
        // names, and marking each of its cells "values are not numbers and were
        // not counted" says the opposite of what happened. Only the functions
        // that do arithmetic can be short.
        if (cell.skipped && c.value.fn !== 'count' && c.value.fn !== 'countDistinct') {
          // Never folded into the number and never hidden: this is `Column.failed`
          // (model.ts:87) at the aggregate level.
          td.classList.add('dxp-skipped')
          td.title += ` · ${t('{n} value(s) are not numbers and were not counted').replace('{n}', String(cell.skipped))}`
        }
        td.tabIndex = 0
        td.addEventListener('click', () => openDrill(ri, ci))
        td.addEventListener('keydown', (e) => {
          if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openDrill(ri, ci) }
        })
      }
      tr.append(td)
    })
    tbody.append(tr)
  }
  table.append(tbody)
  scroll.append(table)
  wrap.append(scroll)

  if (res.rows.length > shown) {
    wrap.append(el('p', 'dxp-note',
      t('{n} more rows are not shown — this pivot has stopped summarising.')
        .replace('{n}', String(res.rows.length - shown))))
  }
  wrap.append(el('p', 'dxp-note',
    t('{n} source rows').replace('{n}', String(res.scanned))))

  const drawer = el('div', 'dxp-drawer')
  drawer.hidden = true
  wrap.append(drawer)
  host.append(wrap)

  function openDrill(ri: number, ci: number): void {
    const d = drillDown(res, ri, ci)
    const row = res.rows[ri]
    const c = res.columns[ci]
    if (opts.onDrill) { opts.onDrill(d, row, c); return }
    drawer.textContent = ''
    drawer.hidden = false

    const head = el('div', 'dxp-drawer-head')
    const parts = [
      ...row.path.map(label),
      ...c.path.map(label),
      valueName(c.value, nameOf),
    ]
    head.append(el('span', 'dxp-drawer-title', parts.join(' · ')))
    head.append(el('span', 'dxp-drawer-count',
      t('{n} rows').replace('{n}', String(d.total))))
    const close = el('button', 'dxp-drawer-close', '✕')
    close.title = t('Close')
    close.addEventListener('click', () => { drawer.hidden = true })
    head.append(close)
    drawer.append(head)

    const dt = el('table', 'dxp-drill')
    const htr = el('tr')
    // The source ROW NUMBER is shown, because the whole point is to be able to
    // go and look at it. Positions are 1-based here to match the grid gutter.
    htr.append(el('th', 'dxp-drill-n', '#'))
    for (const sc of sheet.columns) htr.append(el('th', '', sc.name))
    const dhead = el('thead')
    dhead.append(htr)
    dt.append(dhead)
    const body = el('tbody')
    for (const r of d.rows) {
      const tr = el('tr')
      tr.append(el('td', 'dxp-drill-n', String(r + 1)))
      for (const sc of sheet.columns) {
        const v = opts.computed?.get(sc.id)?.[r] ?? readCell(sheet.data[sc.id], r)
        tr.append(el('td', '', formatValue(v, sc)))
      }
      body.append(tr)
    }
    dt.append(body)
    const dscroll = el('div', 'dxp-drill-scroll')
    dscroll.append(dt)
    drawer.append(dscroll)
    if (d.truncated) {
      drawer.append(el('p', 'dxp-note',
        t('Showing the first {n} of {total}.')
          .replace('{n}', String(d.rows.length))
          .replace('{total}', String(d.total))))
    }
    drawer.scrollIntoView({ block: 'nearest' })
  }

  return () => { host.textContent = '' }
}

