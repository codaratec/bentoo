// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Small text projections only: no file pool, credentials, or persisted index.
import { invokeRuntime } from './runtime.ts'
import * as ref from './text-reference.ts'
import type { TalkDoc, Author, SearchHit, FileRef, Message, Channel } from './model.ts'
type WireText = string | { $talkText: 'utf16'; units: number[] }
type Reply = { ok?: boolean; value?: unknown; requests?: { id: string; kind: string; text: WireText }[]; error?: { reason?: string } }
const MAX_UNITS = 131072, MAX_PROJECTED_UNITS = 512 * 1024, MAX_ROWS = 5000
const stats = { rustCalls: 0, compatibilityCalls: 0, hostProjections: 0, lastBackend: 'rust-wasm' as 'rust-wasm' | 'javascript', reason: '' }
export const textRuntimeStats = () => Object.freeze({ ...stats })
class Compatibility extends Error {}
function encode(source: string): WireText {
  if (typeof source !== 'string' || source.length > MAX_UNITS) throw new Compatibility('text input budget/type')
  for (let i = 0; i < source.length; i++) {
    const u = source.charCodeAt(i)
    if (u >= 0xd800 && u <= 0xdbff) {
      const next = source.charCodeAt(i + 1)
      if (next >= 0xdc00 && next <= 0xdfff) { i++; continue }
      return { $talkText: 'utf16', units: Array.from({ length: source.length }, (_, i) => source.charCodeAt(i)) }
    }
    if (u >= 0xdc00 && u <= 0xdfff) return { $talkText: 'utf16', units: Array.from({ length: source.length }, (_, i) => source.charCodeAt(i)) }
  }
  return source
}
function decode(value: unknown): string {
  if (typeof value === 'string') return value
  const v = value as { $talkText?: string; units?: unknown }
  if (!v || v.$talkText !== 'utf16' || !Array.isArray(v.units) || v.units.length > MAX_UNITS || !v.units.every(n => Number.isInteger(n) && n >= 0 && n <= 65535)) throw new Compatibility('invalid text reply')
  let out = ''; for (let i = 0; i < v.units.length; i += 4096) out += String.fromCharCode(...v.units.slice(i, i + 4096))
  return out
}
export function decodeTextTree(value: unknown, depth = 0, count = { n: 0 }): unknown {
  if (depth > 24 || ++count.n > 100000) throw new Compatibility('text reply budget')
  if (typeof value === 'string' || value === null || typeof value === 'number') return value
  if (Array.isArray(value)) return value.map(v => decodeTextTree(v, depth + 1, count))
  if (value && typeof value === 'object') {
    if ('$talkText' in value) return decode(value)
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, decodeTextTree(v, depth + 1, count)]))
  }
  throw new Compatibility('invalid text tree')
}
const wordCache = new Map<number, boolean>()
const WORD = /[\p{L}\p{N}_]/u
function words(source: string): number[] {
  if (typeof source !== 'string') throw new Compatibility('text input type')
  const out = new Set<number>()
  for (let i = 0; i < source.length; i++) {
    const unit = source.charCodeAt(i); if (unit < 128) continue
    let isWord = wordCache.get(unit)
    if (isWord === undefined) { isWord = WORD.test(String.fromCharCode(unit)); wordCache.set(unit, isWord) }
    if (isWord) out.add(unit)
  }
  return [...out]
}
function number(value: number): unknown {
  if (typeof value !== 'number') throw new Compatibility('numeric option type')
  return !Number.isFinite(value) || Object.is(value, -0) ? { $talkNumber: Object.is(value, -0) ? '-0' : String(value) } : value
}
export function textCall<T>(op: string, input: () => Record<string, unknown>, read: (value: unknown) => T, fallback: () => T): T {
  try {
    const data = input(), host: Record<string, unknown> = Object.create(null)
    for (let round = 0; round < 8; round++) {
      const reply = invokeRuntime({ op: `talk.text.${op}`, ...data, host }) as Reply | null
      if (!reply?.ok) throw new Compatibility(reply?.error?.reason ?? 'text runtime unavailable/budget')
      if (!reply.requests?.length) {
        const result = read(reply.value); stats.rustCalls++; stats.lastBackend = 'rust-wasm'; stats.reason = ''; return result
      }
      let added = false
      for (const request of reply.requests) {
        if (request.kind !== 'lower' || typeof request.id !== 'string') throw new Compatibility('invalid text projection')
        if (Object.hasOwn(host, request.id)) continue
        host[request.id] = encode(decode(request.text).toLowerCase()); stats.hostProjections++; added = true
      }
      if (!added) throw new Compatibility('unresolved text projection')
    }
    throw new Compatibility('text projection round budget')
  } catch (error) {
    stats.compatibilityCalls++; stats.lastBackend = 'javascript'; stats.reason = error instanceof Error ? error.message : 'text projection failure'
    return fallback()
  }
}
export const messageTextInput = (source: string) => ({ source: encode(source), words: source.includes('_') ? words(source) : [] })
export const textNumber = number
export const textString = decode
function inputText(source: string) { return { source: encode(source), words: words(source) } }
export function splitMentions(source: string, names: string[]): ReturnType<typeof ref.splitMentions> {
  return textCall('splitMentions', () => {
    if (!Array.isArray(names) || names.length > MAX_ROWS) throw new Compatibility('mention name budget')
    let units = 0; for (const name of names) { if (typeof name !== 'string') throw new Compatibility('mention name type'); units += name.length; if (units > MAX_PROJECTED_UNITS) throw new Compatibility('mention name text budget') }
    return { ...inputText(source), names: names.map(encode) }
  }, value => decodeTextTree(value) as ReturnType<typeof ref.splitMentions>, () => ref.splitMentions(source, names))
}
export function mentionIds(source: string, picks: Author[]): string[] {
  return textCall('mentionIds', () => {
    if (!Array.isArray(picks) || picks.length > MAX_ROWS) throw new Compatibility('mention pick budget')
    let units = 0; for (const pick of picks) { if (typeof pick.by !== 'string' || typeof pick.name !== 'string') throw new Compatibility('mention pick type'); units += pick.by.length + pick.name.length; if (units > MAX_PROJECTED_UNITS) throw new Compatibility('mention pick text budget') }
    return { ...inputText(source), picks: picks.map(p => ({ by: encode(p.by), name: encode(p.name) })) }
  }, value => (value as unknown[]).map(decode), () => ref.mentionIds(source, picks))
}
export function people(doc: TalkDoc): Map<string, string[]> {
  return textCall('people', () => {
    let length = 0, units = 0
    for (const c of doc.channels) { length += c.messages.length; if (length > MAX_ROWS) throw new Compatibility('people row budget') }
    const messages = doc.channels.flatMap(c => c.messages.map(m => {
      units += m.by.length + m.name.length; if (units > MAX_PROJECTED_UNITS) throw new Compatibility('people text budget')
      return { by: encode(m.by), name: encode(m.name) }
    }))
    return { messages }
  }, value => new Map((value as unknown[][]).map(([id, names]) => [decode(id), (names as unknown[]).map(decode)])), () => ref.people(doc))
}
export function search(doc: TalkDoc, query: string, limit: number, filesOf: (m: Message) => FileRef[]): SearchHit[] {
  const sourceRows: { channel: Channel; message: Message }[] = []
  return textCall('search', () => {
    const source = encode(query), end = number(limit)
    if (!query.trim()) return { query: source, messages: [], limit: end }
    let length = 0, units = query.length
    for (const c of doc.channels) { length += c.messages.length; if (length > MAX_ROWS) throw new Compatibility('search row budget') }
    const messages = []
    for (const channel of doc.channels) for (const message of channel.messages) {
      if (!Number.isFinite(message.at)) throw new Compatibility('nonfinite search ordering')
      const files = filesOf(message).map(f => f.name)
      units += message.text.length + message.name.length + files.reduce((n, f) => n + f.length, 0)
      if (units > MAX_PROJECTED_UNITS) throw new Compatibility('search text budget')
      messages.push({ text: encode(message.text), name: encode(message.name), at: message.at, files: files.map(encode) })
      sourceRows.push({ channel, message })
    }
    return { query: source, messages, limit: end }
  }, value => {
    if (!Array.isArray(value) || !value.every(n => Number.isInteger(n) && n >= 0 && n < sourceRows.length)) throw new Compatibility('invalid search indices')
    return value.map(i => sourceRows[i])
  }, () => ref.search(doc, query, limit))
}
