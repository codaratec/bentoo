// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Browser host for the Rust document runtime. The module's bytes travel inside
// the existing signed JS payload, never in document JSON or a fetched .wasm.
// Instantiation is synchronous: the single-file loader must observe the app
// before the classic script returns. No Worker or shared memory is required.

import { FROM_LIVE } from './docfields.ts'
import { WASM_BASE64, WASM_SHA256, SOURCE_SHA256 } from './runtime-bytes.generated.ts'

export interface RuntimeInfo {
  name: 'bentoo/runtime'
  protocol: 1
  backend: 'rust-wasm' | 'javascript'
  language: 'rust' | 'typescript'
  wasmSha256: string
  sourceSha256: string
  fallback?: 'unavailable' | 'policy-or-engine'
}

type Doc = Record<string, unknown>
type Reply = { ok: boolean; handle?: number; doc?: Doc | null; error?: { code: string; message: string }; undoDepth?: number; redoDepth?: number; historyBytes?: number; protocol?: number; view?: RuntimeView; index?: number }
type Request = { op: string; handle?: number; doc?: Doc; checkpoint?: boolean; [key: string]: unknown }
type Dispatch = (request: Request) => Reply
type WasmExports = {
  memory: WebAssembly.Memory
  bentoo_alloc(len: number): number
  bentoo_dispatch(ptr: number, len: number): number
  bentoo_result_len(): number
  bentoo_free(ptr: number, len: number): void
}

let dispatch: Dispatch | undefined
let info: RuntimeInfo | undefined
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T

function sameJson(left: unknown, right: unknown): boolean {
  const pending: [unknown, unknown][] = [[left, right]]
  while (pending.length) {
    const [a, b] = pending.pop()!
    if (a === b) continue
    if (!a || !b || typeof a !== 'object' || typeof b !== 'object' || Array.isArray(a) !== Array.isArray(b)) return false
    const keys = Object.keys(a)
    if (keys.length !== Object.keys(b).length) return false
    for (const key of keys) {
      if (!Object.hasOwn(b, key)) return false
      pending.push([(a as Doc)[key], (b as Doc)[key]])
    }
  }
  return true
}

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

function keepIdentity(next: Doc, live: Doc): Doc {
  for (const key of FROM_LIVE) {
    if (Object.hasOwn(live, key)) next[key] = clone(live[key])
    else delete next[key]
  }
  return next
}

/** Compatibility backend for old hosts which disallow WASM compilation. Its
 * contract is tested against the Rust binary, not maintained as a new format. */
function javascriptRuntime(): Dispatch {
  let sequence = 0
  type Snapshot = { json: string; bytes: number }
  const snapshot = (doc: Doc): Snapshot => {
    const json = JSON.stringify(doc)
    return { json, bytes: encoder.encode(json).length }
  }
  const documents = new Map<number, { doc: Doc; undo: Snapshot[]; redo: Snapshot[] }>()
  return (request) => {
    if (request.op === 'capabilities') return { ok: true, protocol: 1 }
    if (request.op === 'view' || request.op === 'navigate') return compatibilityView(request)
    const validDoc = () => {
      if (!request.doc || typeof request.doc !== 'object' || Array.isArray(request.doc)) throw new Error('invalid document')
      return clone(request.doc)
    }
    if (request.op === 'create') {
      const handle = ++sequence
      const doc = validDoc()
      documents.set(handle, { doc, undo: [], redo: [] })
      return { ok: true, handle, doc: clone(doc), undoDepth: 0, redoDepth: 0 }
    }
    const state = documents.get(request.handle!)
    if (!state) throw new Error('unknown runtime document')
    const checkpoint = () => {
      state.undo.push(snapshot(state.doc))
      if (state.undo.length > 100) state.undo.shift()
      state.redo.length = 0
    }
    switch (request.op) {
      case 'checkpoint':
        if (request.doc) state.doc = validDoc()
        checkpoint()
        break
      case 'reconcile': state.doc = validDoc(); break
      case 'commit': {
        const next = validDoc()
        if (request.checkpoint) checkpoint()
        if (!sameJson(state.doc, next)) state.redo.length = 0
        state.doc = next
        break
      }
      case 'replace': {
        const next = keepIdentity(validDoc(), state.doc)
        if (request.checkpoint !== false) checkpoint()
        else if (!sameJson(state.doc, next)) state.redo.length = 0
        state.doc = next
        break
      }
      case 'importSnapshot': {
        const stack = request.stack === 'undo' ? state.undo : state.redo
        stack.push(snapshot(validDoc()))
        break
      }
      case 'undo':
      case 'redo': {
        const from = request.op === 'undo' ? state.undo : state.redo
        const to = request.op === 'undo' ? state.redo : state.undo
        const next = from.pop()
        if (!next) return { ok: true, doc: null, undoDepth: state.undo.length, redoDepth: state.redo.length }
        to.push(snapshot(state.doc))
        if (to.length > 100) to.shift()
        state.doc = keepIdentity(JSON.parse(next.json) as Doc, state.doc)
        break
      }
      case 'dispose': documents.delete(request.handle!); return { ok: true }
      case 'get': break
      default: throw new Error('unknown runtime operation')
    }
    return { ok: true, doc: clone(state.doc), undoDepth: state.undo.length, redoDepth: state.redo.length,
      historyBytes: [...state.undo, ...state.redo].reduce((sum, entry) => sum + entry.bytes, 0) }
  }
}

function wasmRuntime(): Dispatch {
  const decoded = atob(WASM_BASE64)
  const bytes = Uint8Array.from(decoded, (char) => char.charCodeAt(0))
  const module = new WebAssembly.Module(bytes)
  const exports = new WebAssembly.Instance(module, {}).exports as unknown as WasmExports
  if (!(exports.memory instanceof WebAssembly.Memory)
    || !['bentoo_alloc', 'bentoo_dispatch', 'bentoo_result_len', 'bentoo_free'].every((key) => typeof (exports as unknown as Record<string, unknown>)[key] === 'function')) {
    throw new Error('invalid bentoo runtime ABI')
  }
  return (request) => {
    const input = encoder.encode(JSON.stringify(request))
    const ptr = exports.bentoo_alloc(input.length) >>> 0
    if (!ptr) throw new Error('bentoo runtime: request exceeds the available memory budget')
    let result = 0
    let length = 0
    try {
      // Allocation or dispatch may grow memory, so never cache a view.
      new Uint8Array(exports.memory.buffer, ptr, input.length).set(input)
      result = exports.bentoo_dispatch(ptr, input.length) >>> 0
      length = exports.bentoo_result_len() >>> 0
      if (!length || result + length > exports.memory.buffer.byteLength) throw new Error('invalid bentoo runtime reply')
      const reply = JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer, result, length))) as Reply
      if (reply.ok !== true) throw new Error(`bentoo runtime: ${reply.error?.message ?? 'request refused'}`)
      return reply
    } finally {
      exports.bentoo_free(ptr, input.length)
      if (length) exports.bentoo_free(result, length)
    }
  }
}

function initialize(): Dispatch {
  if (dispatch) return dispatch
  const base = { name: 'bentoo/runtime' as const, protocol: 1 as const, wasmSha256: WASM_SHA256, sourceSha256: SOURCE_SHA256 }
  if (typeof WebAssembly !== 'undefined') {
    try {
      const candidate = wasmRuntime()
      if (candidate({ op: 'capabilities' }).protocol !== 1) throw new Error('unsupported runtime protocol')
      dispatch = candidate
      info = { ...base, backend: 'rust-wasm', language: 'rust' }
      return dispatch
    } catch {
      // Previously installed hosts can refuse compilation via CSP. Loading an
      // existing document still works there; the API reports the active engine.
      info = { ...base, backend: 'javascript', language: 'typescript', fallback: 'policy-or-engine' }
    }
  } else info = { ...base, backend: 'javascript', language: 'typescript', fallback: 'unavailable' }
  dispatch = javascriptRuntime()
  return dispatch
}

export function runtimeInfo(): Readonly<RuntimeInfo> {
  initialize()
  return Object.freeze({ ...info! })
}

export function reconcileRuntimeView(doc: ViewDoc, before: RuntimeViewSnapshot, preferred: RuntimeViewSnapshot, selection: string[]): RuntimeView {
  return dispatchView({ op: 'view', doc: viewProjection(doc), before, preferred, selection }).view!
}

export function navigateRuntime(doc: ViewDoc, index: number, dir?: 1 | -1): number {
  return dispatchView({ op: 'navigate', doc: viewProjection(doc), index, ...(dir ? { dir } : {}) }).index!
}

type DocumentFallback = 'engine' | 'document-size' | 'document-depth' | 'document-unicode' | 'document-structure' | 'history-budget'
const DOCUMENT_BYTES = 16 * 1024 * 1024
const HISTORY_BYTES = 32 * 1024 * 1024

/** serde's bounded recursive parser cannot represent every value accepted by
 * JavaScript JSON (notably lone UTF-16 surrogates). Preflight trusted app data
 * before passing it to wasm, and keep oversized histories in the host rather
 * than discovering a memory limit after a module has trapped. */
function documentCost(doc: object): { bytes: number; fallback?: DocumentFallback } {
  const json = JSON.stringify(doc)
  if (json.length > DOCUMENT_BYTES) return { bytes: json.length, fallback: 'document-size' }
  const bytes = encoder.encode(json).length
  if (bytes > DOCUMENT_BYTES) return { bytes, fallback: 'document-size' }
  // Conservative: a literal backslash-u sequence may choose compatibility too;
  // it must never make an otherwise valid existing document fail to open.
  if (/\\u[dD][89a-fA-F][0-9a-fA-F]{2}/.test(json)) return { bytes, fallback: 'document-unicode' }
  let depth = 0, nodes = 0, quoted = false
  for (let index = 0; index < json.length; index++) {
    const char = json[index]
    if (quoted) {
      if (char === '\\') index++
      else if (char === '"') quoted = false
    } else if (char === '"') quoted = true
    else if (char === '{' || char === '[') {
      if (++depth > 96) return { bytes, fallback: 'document-depth' }
      nodes++
    } else if (char === '}' || char === ']') depth--
    else if (char === ',' || char === ':') nodes++
    if (nodes > 100_000) return { bytes, fallback: 'document-structure' }
  }
  return { bytes }
}

function dispatchView(request: Request): Reply {
  const engine = initialize()
  // A valid legacy file may contain lone UTF-16 units even in an id or an old
  // selection. Its view must remain usable when its document uses compatibility.
  return info!.backend === 'rust-wasm' && !documentCost(request).fallback
    ? engine(request) : compatibilityView(request)
}

/** One file's in-memory document and history. Editor-specific selection and
 * browser handles stay host-side. Live identity changes enter through reconcile;
 * history/foreign replacements never restore an old identity or capability. */
export class DocumentRuntime<T extends object> {
  private handle: number
  private send: Dispatch
  private closed = false
  private wasm: boolean
  private historyBytes = 0
  private currentBytes: number
  private fallback?: DocumentFallback

  constructor(doc: T) {
    this.send = initialize()
    this.wasm = info!.backend === 'rust-wasm'
    const cost = documentCost(doc)
    this.currentBytes = cost.bytes
    const fallback = this.wasm ? cost.fallback : 'engine'
    if (fallback) {
      this.send = javascriptRuntime()
      this.wasm = false
      this.fallback = fallback
    }
    this.handle = this.send({ op: 'create', doc: doc as Doc }).handle!
  }

  get profile(): Readonly<{ backend: RuntimeInfo['backend']; fallback?: DocumentFallback }> {
    return Object.freeze({ backend: this.wasm ? 'rust-wasm' : 'javascript', ...(this.fallback ? { fallback: this.fallback } : {}) })
  }

  private migrate(reason: DocumentFallback): void {
    const source = this.send
    const handle = this.handle
    const current = source({ op: 'get', handle })
    const target = javascriptRuntime()
    const nextHandle = target({ op: 'create', doc: current.doc! }).handle!
    // Read one bounded snapshot at a time. Materialising the entire history in
    // a single ABI response would itself exceed the limit we are avoiding.
    for (const stack of ['undo', 'redo'] as const) {
      const count = (stack === 'undo' ? current.undoDepth : current.redoDepth) ?? 0
      for (let index = 0; index < count; index++) {
        const snapshot = source({ op: 'history', handle, stack, index })
        target({ op: 'importSnapshot', handle: nextHandle, stack, doc: snapshot.doc! })
      }
    }
    source({ op: 'dispose', handle })
    this.send = target
    this.handle = nextHandle
    this.wasm = false
    this.fallback = reason
  }

  private request(op: string, doc?: T, checkpoint?: boolean): Reply {
    if (this.closed) throw new Error('bentoo runtime document is disposed')
    const cost = this.wasm && doc ? documentCost(doc) : undefined
    if (this.wasm) {
      const addsSnapshot = op === 'undo' || op === 'redo' || op === 'checkpoint' || (op === 'commit' && checkpoint) || (op === 'replace' && checkpoint !== false)
      const snapshotBytes = op === 'checkpoint' ? cost?.bytes ?? this.currentBytes : this.currentBytes
      const reason = cost?.fallback ?? (addsSnapshot && this.historyBytes + snapshotBytes >= HISTORY_BYTES ? 'history-budget' : undefined)
      if (reason) this.migrate(reason)
    }
    const reply = this.send({ op, handle: this.handle, ...(doc ? { doc: doc as Doc } : {}), ...(checkpoint !== undefined ? { checkpoint } : {}) })
    this.historyBytes = reply.historyBytes ?? this.historyBytes
    if (this.wasm && (op === 'replace' || op === 'undo' || op === 'redo') && reply.doc) this.currentBytes = documentCost(reply.doc).bytes
    else if (cost) this.currentBytes = cost.bytes
    return reply
  }

  checkpoint(doc: T): void { this.request('checkpoint', doc) }
  reconcile(doc: T): void { this.request('reconcile', doc) }
  commit(doc: T, checkpoint = false): void { this.request('commit', doc, checkpoint) }
  replace(doc: T): T { return this.request('replace', doc).doc as T }
  read(): T { return this.request('get').doc as T }
  undo(live: T): T | null { this.reconcile(live); return this.request('undo').doc as T | null }
  redo(live: T): T | null { this.reconcile(live); return this.request('redo').doc as T | null }
  dispose(): void { this.request('dispose'); this.closed = true }
}
