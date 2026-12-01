// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Parsing, function dispatch, vector evaluation and column recalc execute in
// dash's own Rust module. Browser lexical/Intl/Unicode primitives are explicit
// projections, never a second evaluator. Legacy inputs have a named fallback.
import * as compatibility from './formula-reference.ts'
import { invokeRuntime } from './runtime.ts'
import { readCell } from './store.ts'
import { readEntryNumber, inferColumn, coerce } from './import.ts'
import { readPattern, formatNumber, formatTemporalValue } from './format.ts'
import { readTemporal, localWallClock, isTemporalPattern, isTimeOnlyPattern } from './datetime.ts'
import type { TableSheet } from './model.ts'
import type { Cell, Vec, EvalCtx, RecalcResult, SyntaxProblem, FormulaSyntaxProblem, Shaped } from './formula-reference.ts'
export * from './formula-reference.ts'

type Wire = null | boolean | number | string | { $formula: string; [key: string]: unknown }
interface Vector { values: Wire[]; cols: number | null; hidden: boolean[] | null }
interface Reply { ok: boolean; result?: unknown; requests?: Array<{ id: string; kind: string; args: Record<string, unknown> }>; error?: { code?: string } }
const calls = { rustCalls: 0, compatibilityCalls: 0, hostProjections: 0, lastBackend: 'rust-wasm' as 'rust-wasm' | 'javascript', reason: '' }
export const formulaRuntimeStats = () => Object.freeze({ ...calls })
class CompatibilityInput extends Error {}
function encode(value: unknown): Wire {
  if (value === undefined) return { $formula: 'undefined' }
  if (value === null || typeof value === 'boolean') return value
  if (typeof value === 'number') return !Number.isFinite(value) || Object.is(value, -0)
    ? { $formula: 'number', value: Object.is(value, -0) ? '-0' : String(value) } : value
  if (typeof value === 'string') {
    // UTF-16 slices may contain a lone surrogate; JSON strings may not.
    if (!/[\uD800-\uDFFF]/.test(value) || !hasLone(value)) return value
    return { $formula: 'utf16', units: Array.from({ length: value.length }, (_, i) => value.charCodeAt(i)) }
  }
  if (value instanceof compatibility.FormulaError) return { $formula: 'error', code: value.code, why: value.why ?? null }
  throw new CompatibilityInput('non-cell input')
}
function hasLone(s: string): boolean {
  for (let i = 0; i < s.length; i++) { const u = s.charCodeAt(i); if (u >= 0xD800 && u <= 0xDBFF) { const v = s.charCodeAt(++i); if (!(v >= 0xDC00 && v <= 0xDFFF)) return true } else if (u >= 0xDC00 && u <= 0xDFFF) return true }
  return false
}
function decode(value: unknown): Cell {
  if (!value || typeof value !== 'object') return value as Cell
  const v = value as Record<string, unknown>
  switch (v.$formula) {
    case 'undefined': return undefined as unknown as Cell
    case 'number': return v.value === '-0' ? -0 : Number(v.value)
    case 'utf16': {
      const units = v.units as number[]
      let s = ''; for (let i = 0; i < units.length; i += 4096) s += String.fromCharCode(...units.slice(i, i + 4096))
      return s
    }
    case 'array': return (v.values as unknown[]).map(decode) as unknown as Cell
    case 'error': return new compatibility.FormulaError(v.code as string, v.why === null ? undefined : v.why as string)
    default: throw new CompatibilityInput('unknown formula value')
  }
}
function vector(value: Vec): Vector {
  if (!Array.isArray(value) || Object.getPrototypeOf(value) !== Array.prototype) throw new CompatibilityInput('nonstandard vector')
  const shaped = value as Vec & Shaped; const cols = shaped.__cols
  if (Object.keys(value).filter(key => /^\d+$/.test(key)).length !== value.length) throw new CompatibilityInput('sparse vector')
  if (cols !== undefined && (!Number.isSafeInteger(cols) || cols <= 0)) throw new CompatibilityInput('nonstandard vector shape')
  if (Object.keys(value).some(key => key !== '__cols' && key !== '__hidden' && (!/^(0|[1-9]\d*)$/.test(key) || Number(key) >= value.length))) throw new CompatibilityInput('nonstandard vector metadata')
  const hidden = shaped.__hidden
  if (hidden && (!Array.isArray(hidden) || hidden.some(value => typeof value !== 'boolean'))) throw new CompatibilityInput('nonstandard hidden mask')
  let units = 0
  const values: Wire[] = []
  for (const cell of value) {
    units += typeof cell === 'string' ? cell.length : cell instanceof compatibility.FormulaError ? cell.code.length + (cell.why?.length ?? 0) : 0
    if (units > 4_000_000) throw new CompatibilityInput('formula input text projection budget')
    values.push(encode(cell))
  }
  return { values, cols: cols ?? null, hidden: hidden ?? null }
}
function unvector(value: unknown): Vec {
  const v = value as Vector; const values = v.values.map(decode) as Vec & Shaped
  if (v.cols !== null) values.__cols = v.cols
  if (v.hidden !== null) values.__hidden = v.hidden
  return values
}
function projection(kind: string, args: Record<string, unknown>): unknown {
  calls.hostProjections++
  switch (kind) {
    case 'input': { const value = decode(args.value); const number = readEntryNumber(String(value), { prefer: '.' }); return { number: number ? encode(number.n) : null, temporal: readTemporal(value) } }
    case 'infer': { const text = args.text as string; const inferred = inferColumn([text]); return { type: inferred.type, coerced: encode(coerce(text, inferred)), ...(inferred.ambiguous ? { ambiguousDetail: inferred.ambiguous.detail } : {}) } }
    case 'pattern': { const pattern = args.pattern as string; return { digits: !!readPattern(pattern).digits, temporal: isTemporalPattern(pattern), timeOnly: isTimeOnlyPattern(pattern) } }
    case 'criterionNumber': { const value = Number(args.text); return Number.isFinite(value) ? encode(value) : null }
    case 'formatNumber': return formatNumber(decode(args.value) as number, args.pattern as string)
    case 'formatTemporal': return formatTemporalValue(decode(args.value), args.pattern as string)
    case 'case': { const value = String(decode(args.value) ?? ''); return encode(args.upper ? value.toUpperCase() : value.toLowerCase()) }
    case 'regexpCanonical': return (args.units as number[]).map(unit => {
      const upper = String.fromCharCode(unit).toUpperCase()
      return upper.length !== 1 || (unit >= 128 && upper.charCodeAt(0) < 128) ? unit : upper.charCodeAt(0)
    })
    case 'compatibility': throw new CompatibilityInput(String(args.reason ?? 'native intermediate budget'))
    default: throw new CompatibilityInput('unknown host projection')
  }
}
function request(op: string, data: Record<string, unknown>): Reply | null {
  const host: Record<string, unknown> = Object.create(null)
  for (let round = 0; round < 256; round++) {
    const reply = invokeRuntime({ op: `dash.formula.${op}`, ...data, host }) as Reply | null
    if (!reply?.ok) { calls.reason = reply?.error?.code ?? 'runtime-unavailable-or-input-budget'; return null }
    if (!reply.requests?.length) { calls.rustCalls++; calls.lastBackend = 'rust-wasm'; calls.reason = ''; return reply }
    let added = false
    for (const { id, kind, args } of reply.requests) {
      if (Object.hasOwn(host, id)) continue
      try { host[id] = projection(kind, args) } catch (error) {
        if (error instanceof CompatibilityInput) { calls.reason = error.message; return null }
        host[id] = { $hostError: error instanceof Error ? error.message : String(error) }
      }
      added = true
    }
    if (!added) { calls.reason = 'unresolved-host-projection'; return null }
  }
  calls.reason = 'host-projection-budget'; return null
}
function fallback<T>(run: () => T): T { calls.compatibilityCalls++; calls.lastBackend = 'javascript'; return run() }
function useRust<T>(op: string, data: () => Record<string, unknown>, read: (result: unknown) => T, reference: () => T): T {
  try { const reply = request(op, data()); if (reply) return read(reply.result) } catch (error) {
    if (!(error instanceof CompatibilityInput)) throw error
    calls.reason = error.message
  }
  return fallback(reference)
}
export function canonicalFunctionName(name: string): string { return useRust('canonical', () => ({ source: name }), result => result as string, () => compatibility.canonicalFunctionName(name)) }
export function dependencies(source: string): string[] { return useRust('dependencies', () => ({ source }), result => result as string[], () => compatibility.dependencies(source)) }
export function syntaxProblem(source: string): SyntaxProblem | null {
  return useRust('syntaxProblem', () => ({ source }), result => {
    if (result && typeof (result as SyntaxProblem).near === 'object') (result as SyntaxProblem).near = decode((result as SyntaxProblem).near) as string
    return result as SyntaxProblem | null
  }, () => compatibility.syntaxProblem(source))
}
export function formulaSyntax(source: string): FormulaSyntaxProblem | null {
  return useRust('formulaSyntax', () => ({ source }), result => {
    const r = result as { kind?: string; ch?: unknown } | null; if (r?.kind === 'char') r.ch = decode(r.ch)
    return result as FormulaSyntaxProblem | null
  }, () => compatibility.formulaSyntax(source))
}
export function evaluate(source: string, ctx: EvalCtx): Vec {
  return useRust('evaluate', () => {
    if (!(ctx.cols instanceof Map) || !Number.isSafeInteger(ctx.n) || ctx.n < 0) throw new CompatibilityInput('nonstandard context')
    let projected = 0, units = 0
    for (const value of ctx.cols.values()) {
      projected += value.length
      if (projected > 40_000 || ctx.n > 40_000) throw new CompatibilityInput('formula input projection budget')
      for (const cell of value) { units += typeof cell === 'string' ? cell.length : cell instanceof compatibility.FormulaError ? cell.code.length + (cell.why?.length ?? 0) : 0; if (units > 4_000_000) throw new CompatibilityInput('formula input text projection budget') }
    }
    if (ctx.n > 40_000) throw new CompatibilityInput('formula input projection budget')
    return { source, n: ctx.n, wall: localWallClock(ctx.now ?? new Date()), cols: [...ctx.cols].map(([key, value]) => {
      if (typeof key !== 'string') throw new CompatibilityInput('non-string column key')
      return [key, vector(value)]
    }) }
  }, unvector, () => compatibility.evaluate(source, ctx))
}
export function recalc(sheet: TableSheet, now?: string): RecalcResult {
  return useRust('recalc', () => {
    const n = sheet.rids.reduce((sum, [, count]) => sum + count, 0)
    if (!Number.isSafeInteger(n) || n < 0) throw new CompatibilityInput('nonstandard row count')
    if (n > 40_000 || n * sheet.columns.filter(column => !column.formula).length > 40_000) throw new CompatibilityInput('formula input projection budget')
    return { n, wall: localWallClock(now ?? new Date()), columns: sheet.columns.map(column => ({ id: column.id, name: column.name, ...(column.formula ? { formula: column.formula } : { values: vector(Array.from({ length: n }, (_, i) => readCell(sheet.data[column.id], i) as Cell)) }) })) }
  }, result => {
    const r = result as { values: Array<[string, Vector]>; cycles: string[]; order: string[] }
    return { values: new Map(r.values.map(([id, values]) => [id, unvector(values)])), cycles: r.cycles, order: r.order }
  }, () => compatibility.recalc(sheet, now))
}
export const FUNCTIONS: string[] = useRust('functions', () => ({}), result => result as string[], () => compatibility.FUNCTIONS)
