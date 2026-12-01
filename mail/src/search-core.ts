// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import { invokeRuntime } from './runtime.ts';
import * as reference from './search-reference.ts';
import type { Folder, Label, StoredMessage } from './model.ts';
import type { MatchContext, Query, Term } from './search-reference.ts';
export type TextWire = string | { utf16: number[] };
export function encode(s: string): TextWire {
  // JSON cannot represent lone UTF-16 surrogates; explicit units preserve them.
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) { const n = s.charCodeAt(++i); if (n >= 0xdc00 && n <= 0xdfff) continue; }
    else if (!(c >= 0xdc00 && c <= 0xdfff)) continue;
    return { utf16: Array.from({ length: s.length }, (_, i) => s.charCodeAt(i)) };
  }
  return s;
}
export function decode(v: TextWire): string {
  if (typeof v === 'string') return v;
  let out = ''; for (let i = 0; i < v.utf16.length; i += 4096) out += String.fromCharCode(...v.utf16.slice(i, i + 4096));
  return out;
}
type Primitive = (kind: string, args: Record<string, unknown>) => unknown;
interface Effects { hays?: Array<[number, TextWire]>; days?: Record<string, number> }
const stats = { rustCalls: 0, compatibilityCalls: 0, lastBackend: 'rust-wasm' as 'rust-wasm' | 'javascript' };
export const searchRuntimeStats = () => Object.freeze({ ...stats });
const encoder = new TextEncoder();
export function run(op: string, fields: Record<string, unknown>, primitive?: Primitive, effects?: (reply: Effects) => void): { value: unknown } | null {
  const host: unknown[] = [];
  try {
    for (let round = 0; round < 256; round++) {
      const request = { op: `mail.search.${op}`, ...fields, host };
      if (encoder.encode(JSON.stringify(request)).length > 1024 * 1024) return null;
      const reply = invokeRuntime(request);
      if (!reply?.ok) return null;
      effects?.(reply as Effects);
      if (Object.hasOwn(reply, 'result')) { stats.rustCalls++; stats.lastBackend = 'rust-wasm'; return { value: reply.result }; }
      const need = reply.need as { index: number; kind: string; args: Record<string, unknown> } | undefined;
      if (!need || need.index !== host.length) return null;
      if (need.kind === 'lower') host.push(encode(decode(need.args.text as TextWire).toLowerCase()));
      else if (need.kind === 'wall') host.push(reference.wallTime(need.args.at as number, need.args.tz as string));
      else if (primitive) host.push(primitive(need.kind, need.args));
      else return null;
    }
  } catch { /* Compatibility owns failure and exceptions; document state is untouched. */ }
  return null;
}
export function fallback<T>(f: () => T): T { stats.compatibilityCalls++; stats.lastBackend = 'javascript'; return f(); }
function query(q: Query): unknown {
  return { terms: q.terms.map(t => ({ op: t.op, neg: t.neg, value: encode(t.value), ...(t.day ? { day: t.day } : {}) })) };
}
export function parse(text: string): Query | null {
  const result = run('parse', { source: encode(text) });
  if (!result) return null;
  const q = result.value as { terms: Array<Term & { value: TextWire }> };
  return { terms: q.terms.map(t => ({ ...t, value: decode(t.value) })) };
}
export function scope(q: Query): boolean | null {
  try {
    const result = run('scope', { query: { terms: q.terms.map(t => ({ op: t.op, neg: t.neg })) } });
    return result && typeof result.value === 'boolean' ? result.value : null;
  } catch { return null; }
}
export interface SearchItem { msg: StoredMessage; folder: Folder }
interface Context { labels: Label[]; tz: string; body?: (id: string) => string | undefined }
function message(it: SearchItem): unknown {
  const m = it.msg, s = m.sum;
  if (![s.att, s.date].every(Number.isFinite) || typeof s.cal !== 'boolean' ||
      [m.flags.seen, m.flags.star, m.flags.draft].some(v => v !== undefined && typeof v !== 'boolean')) throw new Error('nonstandard summary');
  return {
    id: encode(m.id), sum: { subject: encode(s.subject), fromName: encode(s.fromName), from: encode(s.from), to: s.to.map(encode), snippet: encode(s.snippet), att: s.att, cal: s.cal, date: s.date },
    flags: { seen: m.flags.seen ?? false, star: m.flags.star ?? false, draft: m.flags.draft ?? false }, labels: m.labels.map(encode),
    folder: { role: it.folder.role ?? '', name: encode(it.folder.name) },
    hay: reference.searchHays.has(s) ? encode(reference.searchHays.get(s)!) : null,
  };
}
/** Each chunk retains original objects and original group/term traversal order.
 * No MIME source, attachment, credential or file pool enters this projection. */
export function matchingGroups(q: Query, groups: readonly (readonly SearchItem[])[], ctx: Context): boolean[] {
  const out: boolean[] = [];
  for (let start = 0; start < groups.length;) {
    let end = start, count = 0;
    while (end < groups.length && end - start < 32 && count + groups[end]!.length <= 256) { count += groups[end]!.length; end++; }
    if (end === start) end++;
    const chunk = groups.slice(start, end), entries = chunk.flat();
    const journal: Array<{ id: string; value?: string; threw?: boolean; error?: unknown }> = [];
    let result: { value: unknown } | null = null;
    try {
      const days: Record<string, number> = {};
      q.terms.forEach((t, i) => { const c = reference.searchDays.get(t); if (c && c.tz === ctx.tz) days[i] = c.at; });
      if (entries.length <= 256) result = run('match', { query: query(q), groups: chunk.map(g => g.map(message)),
        labels: ctx.labels.map(l => ({ id: encode(l.id), name: encode(l.name) })), tz: ctx.tz, body: !!ctx.body, days },
      (kind, args) => {
        if (kind !== 'body') throw new Error('unknown search primitive');
        const id = decode(args.id as TextWire);
        try { const value = ctx.body?.(id); journal.push({ id, value }); return value === undefined ? null : encode(value); }
        catch (error) { journal.push({ id, threw: true, error }); throw error; }
      }, reply => {
        for (const [i, hay] of reply.hays ?? []) if (entries[i]) reference.searchHays.set(entries[i]!.msg.sum, decode(hay));
        for (const [i, at] of Object.entries(reply.days ?? {})) if (q.terms[Number(i)]) reference.searchDays.set(q.terms[Number(i)]!, { tz: ctx.tz, at });
      });
    } catch { /* Recover before returning any result for this chunk. */ }
    if (result && Array.isArray(result.value) && result.value.length === chunk.length && result.value.every(v => typeof v === 'boolean')) out.push(...result.value as boolean[]);
    else {
      let consumed = 0;
      const body = ctx.body ? (id: string) => {
        if (consumed < journal.length && journal[consumed]!.id === id) { const saved = journal[consumed++]!; if (saved.threw) throw saved.error; return saved.value; }
        return ctx.body!(id);
      } : undefined;
      out.push(...fallback(() => chunk.map(g => g.some(it => reference.matches(q, it.msg, { ...ctx, folder: it.folder, body })))));
    }
    start = end;
  }
  return out;
}
export function match(q: Query, m: StoredMessage, ctx: MatchContext): boolean { return matchingGroups(q, [[{ msg: m, folder: ctx.folder }]], ctx)[0]!; }
