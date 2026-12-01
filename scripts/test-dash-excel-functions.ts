#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Imported Excel function spellings must compute, without changing formula
// source or accepting an unsupported function as if it were implemented.
import { canonicalFunctionName, dependencies, evaluate, formulaSyntax, FUNCTIONS, isErr, type Cell, type Vec } from '../dash/src/formula.ts'
import { evalCell, evalCellArray } from '../dash/src/cellformula.ts'

let checks = 0, failures = 0
function ok(value: boolean, label: string) {
  checks++
  if (!value) { failures++; console.error(`FAIL ${label}`) }
}
const cols = new Map<string, Vec>([
  ['values', [2, 4, 4, 8]], ['keys', [30, 10, 20, 20]], ['labels', ['thirty', 'ten', 'first', 'last']],
  ['text', ['alpha', 'alpha tail', 'a*b', 'ALPha']],
])
const ev = (src: string): Cell => evaluate(src, { cols, n: 1 })[0]
const err = (value: Cell, code: string) => isErr(value) && String(value) === code
const near = (value: Cell, want: number) => typeof value === 'number' && Math.abs(value - want) < 1e-10

for (const [alias, formula, want] of [
  ['STDEV.S', 'values', Math.sqrt(19 / 3)], ['STDEV.P', 'values', Math.sqrt(19 / 4)],
  ['VAR.S', 'values', 19 / 3], ['VAR.P', 'values', 19 / 4],
  ['PERCENTILE.INC', 'values,0.5', 4], ['QUARTILE.INC', 'values,2', 4],
  ['RANK.EQ', '4,values', 2], ['MODE.SNGL', 'values', 4],
] as const) {
  ok(near(ev(`${alias}(${formula})`), want), `${alias} uses its Excel definition`)
  ok(near(ev(`_xlfn.${alias}(${formula})`), want), `${alias} with OOXML compatibility prefix recalculates`)
  ok(FUNCTIONS.includes(alias) && formulaSyntax(`_xlfn.${alias}(${formula})`) === null, `${alias} is offered and accepted by the formula editor`)
}
ok(ev('_xlfn.CONCAT("_xlfn.","SUM")') === '_xlfn.SUM', 'quoted text is unchanged')
ok(ev('_xlfn._xlws.SUM(values)') === 18, 'stacked compatibility namespaces are recognised at a call')
ok(canonicalFunctionName('_xlws.XLOOKUP') === 'XLOOKUP', 'shared importer canonicalisation accepts the worksheet prefix')
ok(dependencies('_xlfn.SUM([_xlfn.Column])')[0] === '_xlfn.Column', 'a prefixed column name keeps its identity')
ok(err(ev('_xlfn.PERCENTILE.EXC(values,0.5)'), '#NAME?'), 'exclusive percentile is not accidentally aliased to inclusive')
ok(formulaSyntax('_xlfn.Unknown(values)')?.kind === 'function', 'unknown functions remain rejected')

ok(ev('_xlfn.XMATCH(20,keys)') === 3, 'XMATCH exact match is one based and starts at the first duplicate')
ok(ev('XMATCH(20,keys,0,-1)') === 4, 'reverse XMATCH selects the last duplicate')
ok(ev('XMATCH(21,keys,-1)') === 3, 'next smaller mode finds the closest smaller value on unsorted data')
ok(ev('XMATCH(21,keys,1)') === 1, 'next larger mode finds the closest larger value')
ok(ev('XMATCH("alp*",text,2,-1)') === 4, 'wildcard lookup is case insensitive and supports reverse search')
ok(ev('XMATCH("a~*b",text,2)') === 3, 'tilde escapes a wildcard')
ok(ev('XMATCH("alpha",text,2)') === 1, 'a literal wildcard pattern matches a whole cell')
ok(err(ev('XMATCH("tail",text,2)'), '#N/A'), 'wildcards match the whole cell rather than a substring')
cols.set('longtext', ['a'.repeat(20_000)])
ok(err(ev(`XMATCH("${'a*'.repeat(40)}b",longtext,2)`), '#N/A'), 'many wildcard groups on a long nonmatch finish without regexp backtracking')
ok(err(ev('XMATCH(99,keys)'), '#N/A'), 'a miss is explicit')
ok(err(ev('XMATCH(20,keys,0,2)'), '#VALUE!'), 'binary mode refuses an unsorted range')
ok(err(ev('XMATCH(20,keys,3)'), '#VALUE!'), 'unknown match modes are not ignored')
ok(err(ev('XMATCH(20,keys,0,7)'), '#VALUE!'), 'unknown search modes are not ignored')
ok(ev('XLOOKUP(20,keys,labels,"missing",0,-1)') === 'last', 'XLOOKUP honours reverse search')
ok(ev('XLOOKUP(21,keys,labels,"missing",-1)') === 'first', 'XLOOKUP honours next smaller match')
ok(ev('XLOOKUP(21,keys,labels,"missing",1)') === 'thirty', 'XLOOKUP honours next larger match')
ok(ev('XLOOKUP(99,keys,labels,"missing")') === 'missing', 'not-found fallback is retained')
ok(err(ev('XLOOKUP(20,keys,values,"missing",9)'), '#VALUE!'), 'invalid modes cannot turn into an exact-looking answer')

// Real A1 binding gives the ranges their orientation; the result must spill
// along that orientation, and preserve its dependency on the original inputs.
const cells: Cell[][] = [[1, 10, 100], [2, 20, 200], [3, 30, 300]]
const read = (ref: { row: number; col: number }) => cells[ref.row]?.[ref.col] ?? null
const row = evalCellArray('=_xlfn.XLOOKUP(2,A1:A3,B1:C3)', read)
ok(JSON.stringify(row.cells) === '[20,200]' && row.cols === 2 && row.rows === 1, 'vertical lookup returns a two-column row with spill shape')
const column = evalCellArray('=XLOOKUP(10,A1:C1,A2:C3)', read)
ok(JSON.stringify(column.cells) === '[20,30]' && column.cols === 1 && column.rows === 2, 'horizontal lookup returns a column with spill shape')
ok(err(evalCell('=XLOOKUP(2,A1:A3,B1:B2)', read), '#VALUE!'), 'mismatched ranges are refused rather than padded with a blank')
ok(err(evalCell('=XMATCH(2,A1:B2)', read), '#VALUE!'), 'a rectangular lookup range is refused')
ok(evalCell('=_xlfn.XMATCH(2,A1:A3,0,2)', read) === 2, 'sorted ascending binary mode computes in a real cell')
cells[1][0] = 5
ok(evalCell('=_xlfn.XLOOKUP(5,A1:A3,B1:B3)', read) === 20, 'a changed input recalculates instead of returning an imported cache')
ok(err(evalCell('=_xlfn.XMATCH(2,A1:A3,0,2)', read), '#VALUE!'), 'a sort-breaking input change cannot return a stale plausible match')

const arrayCells: Cell[][] = [[2, 'b', true], [1, 'a', false], [2, 'b', true], [3, 'c', true]]
const arrayRead = (ref: { row: number; col: number }) => arrayCells[ref.row]?.[ref.col] ?? null
const arr = (src: string) => evalCellArray(`=${src}`, arrayRead)
const equalArray = (src: string, want: Cell[], rows: number, columns: number) => {
  const out = arr(src)
  return JSON.stringify(out.cells ?? [out.value]) === JSON.stringify(want) && out.rows === rows && out.cols === columns
}
ok(equalArray('_xlfn._xlws.FILTER(A1:B4,C1:C4)', [2, 'b', 2, 'b', 3, 'c'], 3, 2), 'FILTER selects complete rows and preserves two-column geometry')
ok(equalArray('FILTER(A1:C4,TRANSPOSE(C1:C3))', [2, true, 1, false, 2, true, 3, true], 4, 2), 'FILTER can select columns with a horizontal mask')
ok(equalArray('FILTER(A1:B4,A1:A4>9,"empty")', ['empty'], 1, 1), 'FILTER returns its explicit empty fallback')
ok(err(arr('FILTER(A1:B4,A1:A4>9)').value, '#CALC!'), 'an empty FILTER without a fallback is explicit')
ok(err(arr('FILTER(A1:B4,A1:A2)').value, '#VALUE!'), 'FILTER refuses a mask with the wrong shape')
ok(err(arr('FILTER(A1:B4,1/0)').value, '#DIV/0!'), 'FILTER preserves an error in the include mask')
ok(equalArray('UNIQUE(A1:B4)', [2, 'b', 1, 'a', 3, 'c'], 3, 2), 'UNIQUE compares whole rows and retains first occurrence order')
ok(equalArray('UNIQUE(A1:B4,FALSE,TRUE)', [1, 'a', 3, 'c'], 2, 2), 'exactly_once removes every occurrence of repeated rows')
ok(equalArray('SORT(UNIQUE(A1:B4))', [1, 'a', 2, 'b', 3, 'c'], 3, 2), 'SORT composes with UNIQUE without losing geometry')
ok(equalArray('SORT(A1:B4,2,-1)', [3, 'c', 2, 'b', 2, 'b', 1, 'a'], 4, 2), 'SORT uses the requested key and descending order')
ok(equalArray('UNIQUE(TRANSPOSE(A1:B4),TRUE)', [2, 1, 3, 'b', 'a', 'c'], 2, 3), 'UNIQUE supports column units')
ok(equalArray('SORT(TRANSPOSE(A1:B4),1,1,TRUE)', [1, 2, 2, 3, 'a', 'b', 'b', 'c'], 2, 4), 'SORT supports column units')
ok(err(arr('SORT(A1:B4,3)').value, '#VALUE!'), 'SORT refuses a nonexistent key column')
ok(err(arr('SORT(A1:B4,1,0)').value, '#VALUE!'), 'SORT refuses an invalid order')
arrayCells[0][1] = 'B'
ok(equalArray('UNIQUE(A1:B4)', [2, 'B', 1, 'a', 3, 'c'], 3, 2), 'UNIQUE matches text without case and retains original text')
arrayCells[0][2] = '=not a boolean'
ok(err(arr('FILTER(A1:B4,C1:C4)').value, '#VALUE!'), 'invalid include text cannot silently select a row')
console.log(`${checks - failures}/${checks} Excel function checks passed`)
if (failures) process.exitCode = 1
