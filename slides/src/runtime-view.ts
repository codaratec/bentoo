// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Slide-specific view semantics stay in the slides app, including compatibility.
import type { RuntimeRequest as Request, RuntimeReply as Reply } from '../../kernel/src/runtime.ts'
type Doc = Record<string, unknown>
export interface RuntimeViewSnapshot {
  slideIds: string[]
  currentIndex: number
  currentId?: string
}
export interface RuntimeView {
  currentIndex: number
  selection: string[]
  currentChanged: boolean
  selectionChanged: boolean
  clearHover: boolean
}
type ViewDoc = { slides: { id: string; hidden?: boolean; stateOf?: string; elements: { id: string }[] }[] }

// Send only identities and flags to the view engine, never image data, text or
// an extra copy of the entire deck for pointer/keyboard navigation.
function viewProjection(doc: ViewDoc): Doc {
  return { slides: doc.slides.map((slide) => ({ id: slide.id, hidden: slide.hidden, stateOf: slide.stateOf, elements: slide.elements.map(({ id }) => ({ id })) })) }
}

function compatibilityView(request: Request): Reply {
  const slides = (request.doc as unknown as ViewDoc).slides
  if (request.op === 'navigate') {
    const index = request.index as number
    if (!request.dir) return { ok: true, index: Math.max(0, Math.min(index, slides.length - 1)) }
    const dir = request.dir as number
    for (let n = index + dir; n >= 0 && n < slides.length; n += dir) {
      if (!slides[n]?.stateOf && !slides[n]?.hidden) return { ok: true, index: n }
    }
    return { ok: true, index }
  }
  const before = request.before as RuntimeViewSnapshot
  const preferred = (request.preferred ?? before) as RuntimeViewSnapshot
  const oldSelection = request.selection as string[]
  const byId = new Map(slides.map((slide, index) => [slide.id, index]))
  let nextIndex = preferred.currentId == null ? undefined : byId.get(preferred.currentId)
  if (nextIndex == null) {
    const neighbourId = preferred.slideIds.slice(preferred.currentIndex + 1).find((id) => byId.has(id))
      ?? preferred.slideIds.slice(0, preferred.currentIndex).reverse().find((id) => byId.has(id))
    nextIndex = neighbourId == null ? Math.max(0, Math.min(preferred.currentIndex, slides.length - 1)) : byId.get(neighbourId)!
  }
  const currentChanged = slides[nextIndex]?.id !== before.currentId
  const selection = currentChanged ? [] : oldSelection.filter((id) => slides[nextIndex]?.elements.some((element) => element.id === id))
  const selectionChanged = currentChanged || selection.length !== oldSelection.length || selection.some((id, index) => id !== oldSelection[index])
  return { ok: true, view: { currentIndex: nextIndex, selection, currentChanged, selectionChanged, clearHover: currentChanged } }
}


export function createSlideView(invokeRuntime: (request: Request) => Reply | null) {
  const dispatchView = (request: Request): Reply =>
    invokeRuntime({ ...request, op: `slides.${request.op}` }) ?? compatibilityView(request)
  function reconcileRuntimeView(doc: ViewDoc, before: RuntimeViewSnapshot, preferred: RuntimeViewSnapshot, selection: string[]): RuntimeView {
    return dispatchView({ op: 'view', doc: viewProjection(doc), before, preferred, selection }).view as RuntimeView
  }
  function navigateRuntime(doc: ViewDoc, index: number, dir?: 1 | -1): number {
    return dispatchView({ op: 'navigate', doc: viewProjection(doc), index, ...(dir ? { dir } : {}) }).index!
  }
  return { reconcileRuntimeView, navigateRuntime }
}
