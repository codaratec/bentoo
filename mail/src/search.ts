// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Full search decisions execute in mail's own WASM; platform primitives stay
// at the host and the format-frozen implementation remains a bounded fallback.
import * as reference from './search-reference.ts';
import * as core from './search-core.ts';
import type { StoredMessage } from './model.ts';
import type { MatchContext, Query } from './search-reference.ts';
export type { Op, Term, Query, MatchContext } from './search-reference.ts';
export { wallTime } from './search-reference.ts';
export { matchingGroups, searchRuntimeStats } from './search-core.ts';
export function parseQuery(text: string): Query { const source = String(text ?? ''); return core.parse(source) ?? core.fallback(() => reference.parseQuery(source)); }
export function isScoped(q: Query): boolean { return core.scope(q) ?? core.fallback(() => reference.isScoped(q)); }
export function matches(q: Query, m: StoredMessage, ctx: MatchContext): boolean { return core.match(q, m, ctx); }
export function dayStart(y: number, mo: number, d: number, tz: string): number {
  const result = core.run('dayStart', { day: [y, mo, d], tz });
  return result && typeof result.value === 'number' ? result.value : core.fallback(() => reference.dayStart(y, mo, d, tz));
}
export function bodyText(text: string, html: string): string {
  if (typeof text !== 'string' || typeof html !== 'string') return core.fallback(() => reference.bodyText(text, html));
  if (text.length + html.length > 512 * 1024) return core.fallback(() => reference.bodyText(text, html));
  const result = core.run('body', { text: core.encode(text), html: core.encode(html) });
  return result ? core.decode(result.value as core.TextWire) : core.fallback(() => reference.bodyText(text, html));
}
