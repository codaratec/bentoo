// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// One lexical reader for the compatibility and Rust index paths. It extracts
// only reference targets; no HTML or asset body crosses the WASM boundary.
import type { Block } from './model.ts'
import { isPageRef } from './embed.ts'

const LINK_RE = /href="#p\/([^"]+)"/g
const htmlCache = new WeakMap<Block, { html: string; links: string[] }>()

function cellsText(rows: unknown[]): string {
  let out = ''
  for (const row of rows) {
    if (!Array.isArray(row)) continue
    for (const cell of row) if (typeof cell === 'string') out += cell + '\n'
  }
  return out
}

export function scanBlockLinks(block: Block): { links: readonly string[]; pageRef?: string } {
  const source = block.html || (Array.isArray(block.rows) ? cellsText(block.rows) : '')
  let links: string[]
  const cached = typeof source === 'string' ? htmlCache.get(block) : undefined
  if (cached?.html === source) links = cached.links
  else {
    links = source ? [...source.matchAll(LINK_RE)].map((match) => match[1]) : []
    if (typeof source === 'string') htmlCache.set(block, { html: source, links })
  }
  return { links, ...(isPageRef(block) ? { pageRef: String(block.page) } : {}) }
}
