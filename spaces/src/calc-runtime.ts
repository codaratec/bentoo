// SPDX-License-Identifier: MIT
// Exact browser primitives for the independent Rust notes calculator.
import type { Val, CalcCtx } from './calc-compat.ts'
import { invokeRuntime } from './runtime.ts'
export const CALC_UNAVAILABLE = Symbol('notes calculator unavailable')
type Request = { op: string; [key: string]: unknown }
export type CalcInvoke = (r: Request) => { ok: boolean; [key: string]: unknown } | null
const totals = { rust: 0, compatibility: 0, primitives: 0 }
export const calcRuntime = () => ({ ...totals })
export const calcFallback = () => { totals.compatibility++ }
const fail = (): never => { throw new Error('unsupported notes calculation projection') }
function plain(v: object): void {
  if (Object.getPrototypeOf(v) !== Object.prototype && Object.getPrototypeOf(v) !== null) fail()
  for (const k of Reflect.ownKeys(v)) if (typeof k !== 'string' || !('value' in Object.getOwnPropertyDescriptor(v, k)!)) fail()
}
const encodeNumber = (n: number): number | string => Object.is(n, -0) ? '-0' : Number.isFinite(n) ? n : String(n)
const decodeNumber = (n: unknown): number => typeof n === 'number' ? n : n === '-0' ? -0 : n === 'NaN' ? NaN : n === 'Infinity' ? Infinity : n === '-Infinity' ? -Infinity : fail()
function encodeVal(v: Val): Record<string, unknown> {
  plain(v)
  if (!Object.hasOwn(v,'n') || ['u','date','clock'].some(k=>k in v&&!Object.hasOwn(v,k))) fail()
  if (Reflect.ownKeys(v).some(k=>!Object.getOwnPropertyDescriptor(v,k)!.enumerable)) fail()
  if (typeof v.n !== 'number' || Reflect.ownKeys(v).some(k => !['n', 'u', 'date', 'clock'].includes(String(k)))) fail()
  const out: Record<string, unknown> = { n: encodeNumber(v.n) }
  if ('u' in v) { if (v.u !== undefined && (typeof v.u !== 'string' || v.u.length > 65536)) fail(); out.u = v.u ?? null }
  for (const k of ['date', 'clock'] as const) if (k in v) { if (typeof v[k] !== 'boolean') fail(); out[k] = v[k] }
  return out
}
export function decodeVal(v: unknown): Val {
  if (!v || typeof v !== 'object') fail()
  const o = v as Record<string, unknown>, out: Val = { n: decodeNumber(o.n) }
  if ('u' in o) { if (o.u !== null && typeof o.u !== 'string') fail(); out.u = o.u === null ? undefined : o.u as string }
  for (const k of ['date', 'clock'] as const) if (k in o) { if (typeof o[k] !== 'boolean') fail(); out[k] = o[k] as boolean }
  return out
}
function context(ctx: CalcCtx): Record<string, unknown> {
  plain(ctx)
  if (['vars','above','today'].some(k=>k in ctx&&!Object.hasOwn(ctx,k))) fail()
  const out: Record<string, unknown> = {}
  if (ctx.vars !== undefined) {
    if (!(ctx.vars instanceof Map) || Object.getPrototypeOf(ctx.vars) !== Map.prototype || Reflect.ownKeys(ctx.vars).length || ctx.vars.size > 4096) fail()
    let chars=0
    out.vars = Array.from(ctx.vars, ([k, v]) => { if (typeof k !== 'string' || k.length > 200) fail(); const val=encodeVal(v); chars+=k.length+(typeof val.u==='string'?val.u.length:0); if(chars>65536)fail(); return [k, val] })
  }
  if (ctx.above !== undefined) {
    if (!Array.isArray(ctx.above) || ctx.above.length > 4096 || Object.getPrototypeOf(ctx.above) !== Array.prototype || Reflect.ownKeys(ctx.above).length!==ctx.above.length+1 || Reflect.ownKeys(ctx.above).some(k => k !== 'length' && (typeof k !== 'string' || !/^\d+$/.test(k) || !('value' in Object.getOwnPropertyDescriptor(ctx.above!, k)!)))) fail()
    out.above = Array.from(ctx.above, n => typeof n === 'number' ? encodeNumber(n) : fail())
  }
  if (ctx.today !== undefined) { if (typeof ctx.today !== 'string' || ctx.today.length > 200) fail(); out.today = ctx.today }
  return out
}
function primitive(q: Record<string, unknown>, locale?: string): unknown {
  switch (q.kind) {
    case 'date': {
      if (typeof q.s !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(q.s)) fail()
      const [y, m, d] = (q.s as string).split('-').map(Number), at = new Date(y, m - 1, d)
      return at.getFullYear() !== y || at.getMonth() !== m - 1 || at.getDate() !== d ? null : encodeNumber(Math.round(at.getTime() / 86400000 - at.getTimezoneOffset() / 1440))
    }
    case 'pow': return encodeNumber(decodeNumber(q.a) ** decodeNumber(q.b))
    case 'precision': return encodeNumber(Number(decodeNumber(q.n).toPrecision(12)))
    case 'numberString': return String(decodeNumber(q.n))
    case 'prototypeString': return String(({} as Record<string, unknown>)[q.key as string])
    case 'numberFormat': return new Intl.NumberFormat(locale, { maximumFractionDigits: q.digits as number }).format(decodeNumber(q.n))
    case 'dateParts': { const at = new Date(decodeNumber(q.n) * 86400000); return [at.getUTCFullYear(), at.getUTCMonth() + 1, at.getUTCDate()].map(encodeNumber) }
    default: return fail()
  }
}
/** Request-local journal. Retry never repeats a browser primitive. */
export function calcRequest(mode: string, args: { source?: string; ctx?: CalcCtx; val?: Val; lines?: Array<{ id: string; text: string }>; upTo?: string; locale?: string }, invoke: CalcInvoke = invokeRuntime): unknown | typeof CALC_UNAVAILABLE {
  try {
    const request: Request = { op: 'spaces.calc', mode, ctx: context(args.ctx === undefined ? {} : args.ctx), host: [] }
    if (['asks','evaluate','definition','feed','answer'].includes(mode) && typeof args.source !== 'string') fail()
    if (args.source !== undefined) { if (typeof args.source !== 'string' || args.source.length > 65536) fail(); request.source = args.source }
    if (args.val !== undefined) request.val = encodeVal(args.val)
    if (args.lines !== undefined) {
      if (args.lines.length > 512) fail()
      if (!Array.isArray(args.lines) || Object.getPrototypeOf(args.lines)!==Array.prototype || Reflect.ownKeys(args.lines).some(k=>k!=='length'&&(typeof k!=='string'||!/^\d+$/.test(k)||!('value' in Object.getOwnPropertyDescriptor(args.lines!,k)!))))fail()
      let chars=0
      request.lines = args.lines.map(l => { plain(l); if (!Object.hasOwn(l,'id')||!Object.hasOwn(l,'text')||typeof l.id !== 'string' || typeof l.text !== 'string' || l.id.length > 200 || l.text.length > 65536) fail(); chars+=l.id.length+l.text.length;if(chars>65536)fail();return { id: l.id, text: l.text } })
      request.upTo = args.upTo
    }
    if (JSON.stringify(request).length > 256 * 1024) fail()
    const host = request.host as Array<{ q: unknown; v: unknown }>
    for (let i = 0; i <= 1024; i++) {
      const reply = invoke(request)
      if (!reply?.ok) return CALC_UNAVAILABLE
      if ('need' in reply) { const q = reply.need as Record<string, unknown>; host.push({ q, v: primitive(q, args.locale) }); totals.primitives++; continue }
      if (!('result' in reply)) return CALC_UNAVAILABLE
      totals.rust++
      return reply.result
    }
  } catch { /* bounded compatibility for unsupported JS values or engine failure */ }
  return CALC_UNAVAILABLE
}
