// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// JavaScript supplies exact ECMAScript lexical semantics; Rust makes the
// business decisions. Incompatible data uses the original implementation.
import { invokeRuntime } from './runtime.ts'
import type { Answers, FormDoc, Item } from './model.ts'

type Wire = Record<string, unknown>
type Lexeme = { trim: string; lower: string; number: number | null }
let rustCalls = 0
let compatibilityCalls = 0
export function formRuntimeStats(): Readonly<{ rustCalls: number; compatibilityCalls: number }> {
  return Object.freeze({ rustCalls, compatibilityCalls })
}

function compatibleItem(item: Item): boolean {
  for (const entries of [item.options, item.rows]) {
    if (Array.isArray(entries) && entries.some((entry) => !entry || typeof entry !== 'object' || typeof entry.id !== 'string')) return false
  }
  return true
}

function compatible(value: unknown): boolean {
  const stack = [value]
  let nodes = 0
  while (stack.length) {
    if (++nodes > 100_000) return false
    const next = stack.pop()
    if (typeof next === 'number' && (!Number.isFinite(next) || Object.is(next, -0))) return false
    if (next === undefined || next === null || typeof next === 'string' || typeof next === 'boolean' || typeof next === 'number') {
      if (next === '__proto__') return false
      continue
    }
    if (typeof next !== 'object') return false
    if (Array.isArray(next)) {
      if (Object.keys(next).length !== next.length) return false
      for (let index = 0; index < next.length; index++) if (!Object.hasOwn(next, index)) return false
      if (next.length + stack.length > 100_000) return false
      for (const child of next) stack.push(child)
    } else {
      const proto = Object.getPrototypeOf(next)
      if (proto !== Object.prototype && proto !== null) return false
      for (const [key, child] of Object.entries(next)) {
        if (key === '__proto__') return false
        stack.push(child)
      }
    }
  }
  return true
}

function condition(showIf: unknown): unknown {
  if (!showIf || typeof showIf !== 'object' || Array.isArray(showIf)) return showIf
  const projected = { ...showIf } as Wire
  for (const key of ['all', 'any']) {
    const list = projected[key]
    if (Array.isArray(list)) projected[key] = list.map((entry) => {
      if (!entry || typeof entry !== 'object' || Array.isArray(entry)) return entry
      const c = { ...entry } as Wire
      if (typeof c.v === 'number') c.v = String(c.v)
      return c
    })
  }
  return projected
}

export function formLogicDoc(doc: FormDoc): Wire {
  return {
    pages: doc.pages.map((page) => ({ id: page.id, showIf: condition(page.showIf), items: page.items.map((item) => ({ ...item, showIf: condition(item.showIf) })) })),
    quiz: doc.quiz,
  }
}

/** Wrapping distinguishes an explicit null result from no Rust route. */
export function formCore<T>(op: string, payload: Wire): { value: T } | null {
  if (!compatible(payload)) { compatibilityCalls++; return null }
  const lexicon: Record<string, Lexeme> = Object.create(null) as Record<string, Lexeme>
  const stack: unknown[] = [payload]
  while (stack.length) {
    const value = stack.pop()
    if (typeof value === 'string' && !Object.hasOwn(lexicon, value)) {
      const trim = value.trim()
      const number = trim ? Number(trim) : NaN
      lexicon[value] = { trim, lower: trim.toLowerCase(), number: Number.isFinite(number) ? number : null }
      if (trim !== value) stack.push(trim)
    } else if (value && typeof value === 'object') for (const child of Object.values(value)) stack.push(child)
  }
  const reply = invokeRuntime({ op: `form.${op}`, ...payload, lexicon }) as { ok?: boolean; result?: T } | null
  if (reply?.ok === true && Object.hasOwn(reply, 'result')) { rustCalls++; return { value: reply.result as T } }
  compatibilityCalls++
  return null
}

export function formDocumentCore<T>(op: string, doc: FormDoc, answers?: Answers): { value: T } | null {
  if (Array.isArray(answers)) { compatibilityCalls++; return null }
  if (!compatible({ pages: doc.pages, quiz: doc.quiz, answers })) { compatibilityCalls++; return null }
  const itemIds = new Set<string>()
  for (const page of doc.pages) for (const item of page.items) {
    if (!compatibleItem(item) || itemIds.has(item.id)) { compatibilityCalls++; return null }
    itemIds.add(item.id)
  }
  return formCore<T>(op, { doc: formLogicDoc(doc), ...(answers !== undefined ? { answers } : {}) })
}

export function formItemCore<T>(op: string, item: Item, value?: unknown): { value: T } | null {
  if (!compatibleItem(item)) { compatibilityCalls++; return null }
  return formCore<T>(op, { item, ...(value !== undefined ? { value } : {}) })
}
