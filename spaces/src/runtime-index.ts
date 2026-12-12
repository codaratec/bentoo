// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Pure, identity-only projections. Reuse the Rust plan while typing changes
// words but not the page tree or reference targets. Objects in returned Maps
// are always this call's live Page/Block objects, never JSON copies.
import type { Page, SpaceIndex, SpacesDoc } from './model.ts'
import { invokeRuntime } from './runtime.ts'
import { scanBlockLinks } from './index-links.ts'

type BlockProjection = { id: string; parent?: string; links: readonly string[]; pageRef?: string }
type PageProjection = { id: string; parent?: string; blocks: BlockProjection[] }
type ParentPair = [string, string | null]
type IndexPlan = {
  pages: [string, number][]
  children: [string, number[]][]
  blocks: [string, number, number][]
  backlinks: [string, [number, number][]][]
}
type Cache<T> = { key: string; result: T }
const indexCache = new WeakMap<SpacesDoc, Cache<IndexPlan>>()
const parentsCache = new WeakMap<Page, Cache<ParentPair[]>>()
const descendantsCache = new WeakMap<Page, Cache<string[]>>()
let calls = 0, cacheHits = 0, compatibility = 0
export function spacesIndexRuntimeStats(): Readonly<{ calls: number; cacheHits: number; compatibility: number }> {
  return Object.freeze({ calls, cacheHits, compatibility })
}

function request<T>(op: string, body: Record<string, unknown>): T | null {
  const reply = invokeRuntime({ op: `spaces.${op}`, ...body }) as { ok?: boolean; result?: T } | null
  if (reply?.ok === true && Object.hasOwn(reply, 'result')) { calls++; return reply.result as T }
  compatibility++
  return null
}

function blockProjection(page: Page, references: boolean): BlockProjection[] | null {
  if (!Array.isArray(page.blocks) || page.blocks.length > 25_000) return null
  const blocks: BlockProjection[] = []
  for (const block of page.blocks) {
    if (!block || typeof block.id !== 'string') return null
    blocks.push({ id: block.id, ...(typeof block.parent === 'string' ? { parent: block.parent } : {}),
      ...(references ? scanBlockLinks(block) : { links: [] }) })
  }
  return blocks
}

export function runtimeEffectiveParents(page: Page): Map<string, string | undefined> | null {
  const blocks = blockProjection(page, false)
  if (!blocks) { compatibility++; return null }
  const key = JSON.stringify(blocks)
  let result = parentsCache.get(page)?.key === key ? parentsCache.get(page)!.result : null
  if (result) cacheHits++
  else {
    result = request<ParentPair[]>('parents', { blocks })
    if (!result) return null
    parentsCache.set(page, { key, result })
  }
  return new Map(result.map(([id, parent]) => [id, parent ?? undefined]))
}

export function runtimeDescendants(page: Page, id: string): Set<string> | null {
  const blocks = blockProjection(page, false)
  if (!blocks || typeof id !== 'string') { compatibility++; return null }
  const key = JSON.stringify([id, blocks])
  let result = descendantsCache.get(page)?.key === key ? descendantsCache.get(page)!.result : null
  if (result) cacheHits++
  else {
    result = request<string[]>('descendants', { id, blocks })
    if (!result) return null
    descendantsCache.set(page, { key, result })
  }
  return new Set(result)
}

export function runtimeSpaceIndex(doc: SpacesDoc): SpaceIndex | null {
  if (!Array.isArray(doc.pages) || doc.pages.length > 25_000) { compatibility++; return null }
  const pages: PageProjection[] = []
  let count = 0
  for (const page of doc.pages) {
    if (!page || typeof page.id !== 'string') { compatibility++; return null }
    const blocks = blockProjection(page, true)
    if (!blocks || (count += blocks.length) > 25_000) { compatibility++; return null }
    pages.push({ id: page.id, ...(typeof page.parent === 'string' ? { parent: page.parent } : {}), blocks })
  }
  const key = JSON.stringify(pages)
  let plan = indexCache.get(doc)?.key === key ? indexCache.get(doc)!.result : null
  if (plan) cacheHits++
  else {
    plan = request<IndexPlan>('index', { pages })
    if (!plan) return null
    indexCache.set(doc, { key, result: plan })
  }
  return {
    page: new Map(plan.pages.map(([id, p]) => [id, doc.pages[p]])),
    children: new Map(plan.children.map(([id, positions]) => [id, positions.map((p) => doc.pages[p])])),
    block: new Map(plan.blocks.map(([id, p, b]) => [id, { block: doc.pages[p].blocks[b], pageId: doc.pages[p].id }])),
    backlinks: new Map(plan.backlinks.map(([id, refs]) => [id, refs.map(([p, b]) => ({ pageId: doc.pages[p].id, blockId: doc.pages[p].blocks[b].id }))])),
  }
}
