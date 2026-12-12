// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
import type { BentoDoc, Slide, SlideElement } from './model'
import { DocumentRuntime, reconcileRuntimeView, navigateRuntime, runtimeInfo } from '../../kernel/src/runtime.ts'

export type StoreEvent =
  | 'doc'        // any document mutation
  | 'slides'     // slide list changed (add/remove/reorder) — sidebar rebuild
  | 'current'    // current slide switched
  | 'selection'  // selected element ids changed
  | 'dirty'      // dirty flag changed
  | 'replace'    // another document took this one's place (replaceDoc) — not undo/redo

type Listener = () => void

export type ViewSnapshot = {
  slideIds: string[]
  currentIndex: number
  currentId?: string
}

type HistoryEntry = {
  view: ViewSnapshot
}

const MAX_UNDO = 100

/** Central state: document, current slide, selection, undo/redo, dirty flag. */
export class Store {
  doc: BentoDoc
  currentIndex = 0
  selection: string[] = []
  dirty = false
  /** Advances on EVERY mutation — a local edit, a panel keystroke inside one
   *  undo group, a remote op — even while already dirty. The save queue
   *  (saving.ts) clears the dirty flag only if this has not moved since the
   *  bytes it wrote were taken. Never decreases; never saved. */
  revision = 0
  /** editor-only: which showOnHover set the canvas previews (never saved) */
  hoverPreview: string | null = null

  private undoStack: HistoryEntry[] = []
  private redoStack: HistoryEntry[] = []
  private listeners = new Map<StoreEvent, Set<Listener>>()
  private runtime: DocumentRuntime<BentoDoc>

  /** read-only viewer: block user edits (commit) while remote ops — which
   *  apply via the session's direct state.apply + emit, NOT commit — still
   *  flow, so a live viewer sees updates but can never author them. */
  readOnly = false

  constructor(doc: BentoDoc) {
    this.doc = doc
    this.runtime = new DocumentRuntime(doc)
  }

  get runtimeInfo() { return { ...runtimeInfo(), document: this.runtime.profile } }

  on(event: StoreEvent, fn: Listener): () => void {
    if (!this.listeners.has(event)) this.listeners.set(event, new Set())
    this.listeners.get(event)!.add(fn)
    return () => this.listeners.get(event)!.delete(fn)
  }

  emit(event: StoreEvent) {
    if (event === 'doc') this.revision++
    this.listeners.get(event)?.forEach((fn) => fn())
  }

  get slide(): Slide {
    return this.doc.slides[this.currentIndex]
  }

  slideById(slideId: string): Slide | undefined {
    return this.doc.slides.find(slide => slide.id === slideId)
  }

  element(id: string): SlideElement | undefined {
    return this.slide.elements.find((e) => e.id === id)
  }

  get selectedElements(): SlideElement[] {
    return this.selection
      .map((id) => this.element(id))
      .filter((e): e is SlideElement => !!e)
  }

  /**
   * Replace the whole document (AI/JSON round-trip import). Undoable —
   * ⌘Z restores the previous document wholesale.
   */
  replaceDoc(next: BentoDoc) {
    this.checkpoint()
    this.doc = next
    this.currentIndex = 0
    this.selection = []
    this.setDirty(true)
    this.emit('replace')
    this.emit('slides')
    this.emit('current')
    this.emit('selection')
    this.emit('doc')
  }

  // --- history ------------------------------------------------------------

  /** Snapshot current doc state onto the undo stack. Call BEFORE a mutation. */
  checkpoint() {
    this.runtime.checkpoint(this.doc)
    this.undoStack.push({ view: this.captureView() })
    if (this.undoStack.length > MAX_UNDO) this.undoStack.shift()
    this.redoStack.length = 0
  }

  /** checkpoint() + mutate + notify, in one call. */
  commit(mutate: () => void, event: StoreEvent = 'doc') {
    if (this.readOnly) return // live viewer — user edits are inert
    const view = this.captureView()
    this.checkpoint()
    mutate()
    const { currentChanged, selectionChanged } = this.reconcileView(view)
    this.touch(event)
    if (currentChanged) this.emit('current')
    if (selectionChanged) this.emit('selection')
  }

  /**
   * A slide-list mutation and the view that points into it are one state
   * transition. Keep the same slide by id when it survives; otherwise choose
   * the next surviving neighbour (or the previous one at the end). This runs
   * before touch(), so no redraw listener can observe an invalid slide index.
   */
  captureView(): ViewSnapshot {
    return {
      slideIds: this.doc.slides.map((slide) => slide.id),
      currentIndex: this.currentIndex,
      currentId: this.doc.slides[this.currentIndex]?.id,
    }
  }

  reconcileView(
    before: ViewSnapshot,
    preferred: ViewSnapshot = before,
  ): { currentChanged: boolean; selectionChanged: boolean } {
    const view = reconcileRuntimeView(this.doc, before, preferred, this.selection)
    this.currentIndex = view.currentIndex
    this.selection = view.selection
    if (view.clearHover) this.hoverPreview = null
    return { currentChanged: view.currentChanged, selectionChanged: view.selectionChanged }
  }

  /** Mark dirty and notify after an in-place mutation (no checkpoint). */
  touch(event: StoreEvent = 'doc') {
    this.doc.modified = new Date().toISOString()
    this.setDirty(true)
    this.emit('doc')
    if (event !== 'doc') this.emit(event)
  }

  undo() { this.restore(this.undoStack, this.redoStack, 'undo') }
  redo() { this.restore(this.redoStack, this.undoStack, 'redo') }

  private restore(from: HistoryEntry[], to: HistoryEntry[], operation: 'undo' | 'redo') {
    const entry = from.at(-1)
    if (!entry) return
    const before = this.captureView()
    const next = this.runtime[operation](this.doc)
    if (!next) throw new Error('bentoo runtime history is out of sync')
    from.pop()
    to.push({ view: before })
    this.doc = next
    this.reconcileView(before, entry.view)
    this.setDirty(true)
    this.emit('doc')
    this.emit('slides')
    this.emit('current')
    this.emit('selection')
  }

  setDirty(dirty: boolean) {
    // Remote apply marks dirty even when already dirty — that is a mutation too.
    if (dirty) this.revision++
    if (this.dirty === dirty) return
    this.dirty = dirty
    this.emit('dirty')
  }

  // --- navigation & selection ----------------------------------------------

  goTo(index: number) {
    const clamped = navigateRuntime(this.doc, index)
    if (clamped === this.currentIndex) return
    this.currentIndex = clamped
    this.selection = []
    this.hoverPreview = null
    this.emit('current')
    this.emit('selection')
  }

  /** Step forward/back one slide, skipping interactive states (stateOf) the way
   *  linear presentation does. dir = +1 next, -1 prev. */
  goToLinear(dir: 1 | -1) {
    this.goTo(navigateRuntime(this.doc, this.currentIndex, dir))
  }

  select(ids: string[]) {
    this.selection = ids
    this.emit('selection')
  }
}
