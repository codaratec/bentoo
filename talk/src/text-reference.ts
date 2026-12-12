// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Original model text operations retained for differential checks/recovery.
import { filesOf, type TalkDoc, type Author, type SearchHit } from './model.ts'

export function people(doc: TalkDoc): Map<string, string[]> {
  const out = new Map<string, string[]>()
  for (const c of doc.channels) {
    for (const m of c.messages) {
      if (!m.by || !m.name) continue
      const names = out.get(m.by)
      if (!names) out.set(m.by, [m.name])
      else if (names.at(-1) !== m.name) { const i = names.indexOf(m.name); if (i >= 0) names.splice(i, 1); names.push(m.name) }
    }
  }
  return out
}
const WORD = /[\p{L}\p{N}_]/u
export function splitMentions(text: string, names: string[]): Array<{ v: string; name?: string }> {
  const sorted = [...new Set(names.filter(Boolean))].sort((a, b) => b.length - a.length)
  const out: Array<{ v: string; name?: string }> = []
  let from = 0
  let i = sorted.length ? text.indexOf('@') : -1
  while (i >= 0) {
    const name = (i === 0 || !WORD.test(text[i - 1]))
      ? sorted.find((n) => text.startsWith(n, i + 1) && !WORD.test(text[i + 1 + n.length] ?? ' '))
      : undefined
    if (name !== undefined) {
      if (i > from) out.push({ v: text.slice(from, i) })
      out.push({ v: '@' + name, name })
      from = i + 1 + name.length
    }
    i = text.indexOf('@', name !== undefined ? from : i + 1)
  }
  if (from < text.length) out.push({ v: text.slice(from) })
  return out
}
export function mentionIds(text: string, picks: Author[]): string[] {
  const out: string[] = []
  for (const p of picks) {
    if (!p.by || !p.name || out.includes(p.by)) continue
    if (splitMentions(text, [p.name]).some((r) => r.name !== undefined)) out.push(p.by)
  }
  return out.slice(0, 50)
}
export function search(doc: TalkDoc, query: string, limit = 200): SearchHit[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const out: SearchHit[] = []
  for (const channel of doc.channels) {
    for (const message of channel.messages) {
      const hay = [message.text, message.name, ...filesOf(message).map((f) => f.name)].join('\n').toLowerCase()
      if (words.every((w) => hay.includes(w))) out.push({ channel, message })
    }
  }
  out.sort((a, b) => b.message.at - a.message.at)
  return out.slice(0, limit)
}
