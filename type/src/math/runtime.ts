// SPDX-License-Identifier: MIT
// Lossless UTF16 transport only. Parsing, symbols, geometry and HTML live in
// this app's WASM; a refusal falls back as one complete original operation.
import { invokeRuntime } from '../runtime.ts'
import type { MathNode } from './parse-compat.ts'

export const MATH_UNAVAILABLE = Symbol('math unavailable')
export type MathInvoke = (request: { op: string; [key: string]: unknown }) => { ok: boolean; [key: string]: unknown } | null
const CONTENT = new Set(['ch', 's', 'msg', 'left', 'right', 'name'])
function fail(): never { throw new Error('unsupported math wire value') }
function pureObject(value: object, array = false): void {
  if (Object.getPrototypeOf(value) !== (array ? Array.prototype : Object.prototype)) fail()
  if (array && (value as unknown[]).length > 20_000) fail()
  for (const key of Reflect.ownKeys(value)) {
    if (typeof key !== 'string' || 'get' in Object.getOwnPropertyDescriptor(value, key)!) fail()
    if (array && ['map', 'forEach', 'constructor'].includes(key)) fail()
  }
}
export function displayOption(opts: unknown): boolean | null {
  if (!opts || typeof opts !== 'object') return null
  try { pureObject(opts); return !!Object.getOwnPropertyDescriptor(opts, 'display')?.value } catch { return null }
}
export function toUnits(s: string): number[] {
  if (s.length > 1_000_000) fail()
  return Array.from({ length: s.length }, (_, i) => s.charCodeAt(i))
}
export function fromUnits(value: unknown): string {
  if (!Array.isArray(value) || value.length > 1_000_000 || !value.every(n => Number.isInteger(n) && n >= 0 && n <= 65535)) fail()
  const parts: string[] = []
  for (let at = 0; at < value.length; at += 4096) parts.push(String.fromCharCode(...value.slice(at, at + 4096)))
  return parts.join('')
}
let engineError: string | undefined
function errorText(): string {
  if (engineError === undefined) {
    try { (undefined as unknown as { t: unknown }).t } catch (e) { engineError = (e as Error).message || 'could not read this formula' }
  }
  return engineError!
}
function encode(node: unknown, budget: { nodes: number; units: number }, depth = 0): unknown {
  if (depth > 80 || ++budget.nodes > 20_000) fail()
  if (node === undefined) return { $undefined: true }
  if (node === null || typeof node === 'boolean') return node
  if (typeof node === 'number') { if (!Number.isFinite(node)) fail(); return node }
  if (Array.isArray(node)) {
    pureObject(node, true)
    return node.map(v => encode(v, budget, depth + 1))
  }
  if (!node || typeof node !== 'object' || Object.getPrototypeOf(node) !== Object.prototype) fail()
  const record = node as Record<string, unknown>, out: Record<string, unknown> = {}
  for (const key of ['k', 'ch', 'cls', 'variant', 'body', 'limits', 'big', 'name', 'num', 'den', 'bar', 'style', 'left', 'right', 'index', 'base', 'sup', 'sub', 'under', 's', 'em', 'alphabet', 'rows', 'align', 'msg']) {
    const descriptor = Object.getOwnPropertyDescriptor(record, key)
    if (!descriptor) continue
    if ('get' in descriptor) fail()
    const value = descriptor.value
    if (CONTENT.has(key)) {
      if (typeof value !== 'string') fail()
      budget.units += value.length
      if (budget.units > 500_000) fail()
      out[key] = toUnits(value)
    } else if (typeof value === 'string') out[key] = value
    else out[key] = encode(value, budget, depth + 1)
  }
  return out
}
function decode(node: unknown, budget: { nodes: number }, depth = 0): unknown {
  if (depth > 256 || ++budget.nodes > 25_000) fail()
  if (Array.isArray(node)) return node.map(v => decode(v, budget, depth + 1))
  if (!node || typeof node !== 'object') return node
  const v = node as Record<string, unknown>
  if (v.$undefined === true && Object.keys(v).length === 1) return undefined
  return Object.fromEntries(Object.entries(v).map(([key, value]) => [key, CONTENT.has(key) ? fromUnits(value) : decode(value, budget, depth + 1)]))
}
export function mathCall(op: string, args: Record<string, unknown>, invoke: MathInvoke = invokeRuntime): unknown {
  try { const reply = invoke({ ...args, op: `type.math.${op}` }); return reply?.ok === true && 'value' in reply ? reply.value : MATH_UNAVAILABLE } catch { return MATH_UNAVAILABLE }
}
/** The Rust lexer owns the 8000-unit truncation. Project one extra unit so it
 * also handles a cut through a surrogate pair, without copying an entire doc. */
export function sourceCall(op: 'lex' | 'parse' | 'render', src: string, display = false, invoke?: MathInvoke): unknown {
  try { return mathCall(op, { src: toUnits(src.slice(0, 8001)), errorT: toUnits(errorText()), display }, invoke) } catch { return MATH_UNAVAILABLE }
}
export function layoutCall(node: MathNode, st: { style: string; variant?: string; alphabet?: string }, invoke?: MathInvoke): unknown {
  try {
    pureObject(st)
    if (!['D', 'T', 'S', 'SS'].includes(st.style)) fail()
    if (st.variant != null && !['italic', 'up', 'bold', 'bolditalic', 'sans', 'mono'].includes(st.variant)) fail()
    if (st.alphabet != null && (typeof st.alphabet !== 'string' || ['constructor', 'toString', 'valueOf', 'hasOwnProperty', 'isPrototypeOf', 'propertyIsEnumerable', 'toLocaleString'].includes(st.alphabet))) fail()
    const wire = encode(node, { nodes: 0, units: 0 })
    decodeAst(wire)
    return mathCall('layout', { node: wire, style: st.style, variant: st.variant, alphabet: st.alphabet }, invoke)
  } catch { return MATH_UNAVAILABLE }
}
function validAst(node: unknown, budget: { nodes: number }, depth = 0): void {
  if (!node || typeof node !== 'object' || Array.isArray(node) || ++budget.nodes > 20_000 || depth > 256) fail()
  const v = node as Record<string, unknown>
  const child = (n: unknown) => validAst(n, budget, depth + 1)
  const str = (key: string) => { if (typeof v[key] !== 'string') fail() }
  const bool = (key: string) => { if (typeof v[key] !== 'boolean') fail() }
  const style = (s: unknown) => { if (!['D', 'T', 'S', 'SS'].includes(s as string)) fail() }
  const cls = () => { if (!['ord', 'op', 'bin', 'rel', 'open', 'close', 'punct', 'inner'].includes(v.cls as string)) fail() }
  switch (v.k) {
    case 'row': if (!Array.isArray(v.body)) fail(); v.body.forEach(child); break
    case 'atom': str('ch'); cls(); break
    case 'op': str('ch'); cls(); bool('limits'); bool('big'); if (v.name !== undefined) str('name'); break
    case 'frac': child(v.num); child(v.den); bool('bar'); if (v.style !== undefined) style(v.style); if (v.left !== undefined) str('left'); if (v.right !== undefined) str('right'); break
    case 'sqrt': child(v.body); if (v.index !== undefined) child(v.index); break
    case 'script': child(v.base); if (v.sup !== undefined) child(v.sup); if (v.sub !== undefined) child(v.sub); break
    case 'fence': str('left'); str('right'); child(v.body); break
    case 'accent': str('ch'); child(v.body); break
    case 'bar': bool('under'); child(v.body); break
    case 'text': str('s'); break
    case 'space': if (typeof v.em !== 'number' || !Number.isFinite(v.em)) fail(); break
    case 'style': style(v.style); child(v.body); break
    case 'font': child(v.body); if (v.alphabet !== undefined && !['mathbb', 'mathcal', 'mathfrak'].includes(v.alphabet as string)) fail(); break
    case 'matrix': str('left'); str('right'); if (!Array.isArray(v.rows)) fail(); v.rows.forEach(r => { if (!Array.isArray(r)) fail(); r.forEach(child) }); break
    case 'err': str('s'); str('msg'); break
    default: fail()
  }
  if (v.variant !== undefined && !['italic', 'up', 'bold', 'bolditalic', 'sans', 'mono'].includes(v.variant as string)) fail()
}
export function decodeAst(value: unknown): MathNode {
  const node = decode(value, { nodes: 0 }); validAst(node, { nodes: 0 }); return node as MathNode
}
export function decodeErrors(value: unknown): string[] {
  if (!Array.isArray(value) || value.length > 10_000) fail()
  return value.map(fromUnits)
}
export function decodeBox(value: unknown, requireClass = false): { html: string; h: number; d: number; cls: string } | null {
  if (!value || typeof value !== 'object') return null
  const v = value as Record<string, unknown>
  if (typeof v.h !== 'number' || !Number.isFinite(v.h) || typeof v.d !== 'number' || !Number.isFinite(v.d)) return null
  if (requireClass && !['ord', 'op', 'bin', 'rel', 'open', 'close', 'punct', 'inner'].includes(v.cls as string)) return null
  try { return { html: fromUnits(v.html), h: v.h, d: v.d, cls: typeof v.cls === 'string' ? v.cls : 'ord' } } catch { return null }
}
