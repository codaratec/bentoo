// SPDX-License-Identifier: MIT
// Public notes calculator. Source text stays in the document; Rust derives answers.
import * as old from './calc-compat.ts'
import type { CalcCtx, Val } from './calc-compat.ts'
import { calcRequest, CALC_UNAVAILABLE, calcFallback, decodeVal } from './calc-runtime.ts'
export type { CalcCtx, Val } from './calc-compat.ts'
export { localToday } from './calc-compat.ts'
export { calcRuntime } from './calc-runtime.ts'
const fallback = <T>(run: () => T): T => { calcFallback(); return run() }
export function asksForAnswer(text: string): boolean {
  const v = calcRequest('asks', { source: text }); return typeof v === 'boolean' ? v : fallback(() => old.asksForAnswer(text))
}
export function evaluate(src: string, ctx: CalcCtx = {}): Val | null {
  const v = calcRequest('evaluate', { source: src, ctx }); return v === CALC_UNAVAILABLE ? fallback(() => old.evaluate(src, ctx)) : v === null ? null : decodeVal(v)
}
export function definition(text: string, ctx: CalcCtx = {}): { name: string; val: Val } | null {
  const v = calcRequest('definition', { source: text, ctx })
  if (v === CALC_UNAVAILABLE) return fallback(() => old.definition(text, ctx))
  if (v === null) return null
  const def = v as { name: string; val: unknown }; return { name: def.name, val: decodeVal(def.val) }
}
export function format(val: Val, locale?: string): string {
  const v = calcRequest('format', { val, locale }); return typeof v === 'string' ? v : fallback(() => old.format(val, locale))
}
export function answer(text: string, ctx: CalcCtx = {}, locale?: string): string | null {
  const v = calcRequest('answer', { source: text, ctx, locale }); return v === null || typeof v === 'string' ? v : fallback(() => old.answer(text, ctx, locale))
}
export const freshContext = (): CalcCtx => ({ vars: new Map(), above: [], today: old.localToday() })
export function feed(ctx: CalcCtx, text: string): void {
  const v = calcRequest('feed', { source: text, ctx })
  if (v === CALC_UNAVAILABLE) return fallback(() => old.feed(ctx, text))
  const action = v as { action: string; name?: string; val?: unknown; n?: number | string }
  switch (action.action) {
    case 'definition': ctx.vars!.set(action.name!, decodeVal(action.val)); ctx.above!.length = 0; break
    case 'append': ctx.above!.push(decodeVal({ n: action.n }).n); break
    case 'clear': ctx.above!.length = 0; break
  }
}
export function pageContext(lines: Array<{ id: string; text: string }>, upTo: string): CalcCtx {
  const ctx = freshContext(), v = calcRequest('page', { lines, upTo, ctx })
  if (v === CALC_UNAVAILABLE) return fallback(() => { for (const l of lines) { if (l.id === upTo) break; old.feed(ctx, l.text) } return ctx })
  const out = v as { vars: Array<[string, unknown]>; above: Array<number | string>; today: string }
  for (const [name, val] of out.vars) ctx.vars!.set(name, decodeVal(val))
  ctx.above = out.above.map(n => decodeVal({ n }).n)
  return ctx
}
