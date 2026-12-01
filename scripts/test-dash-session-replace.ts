#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The actual Store's patch hooks do not observe wholesale workbook replacement.
// Keep the session's identities/order in step with imported and restored files.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Store } from '../dash/src/store.ts'
import { SyncSession, type Frame, type Transport } from '../dash/src/sync/session.ts'
import { shNode, colNode } from '../dash/src/sync/crdt.ts'
import { parseDoc, type DashDoc, type TableSheet } from '../dash/src/model.ts'
import { importXlsx, exportXlsx, installXlsxAssets } from '../dash/src/xlsx.ts'

let checks = 0
function ok(condition: unknown, message: string): asserts condition {
  checks++; assert(condition, message); console.log(`  ok   ${message}`)
}
const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value))
const collab = { v: 2, room: 'local-replace-fixture', key: 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA', owner: 'local-owner', on: true }
const oldBook = (docId: string): DashDoc => ({
  format: 'bento/dash', version: 1, docId, title: 'Original', collab: clone(collab),
  sheets: [{ id: 'old-canvas', kind: 'canvas', name: 'Removed canvas', cells: { A1: { v: 'old' } } }],
})
const bytes = new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
const imported = await importXlsx(bytes, { idPrefix: 'session-source', names: true })
const replacement = (docId: string): DashDoc => {
  const doc: DashDoc = { format: 'bento/dash', version: 1, docId, title: 'Imported', collab: clone(collab),
    sheets: clone(imported.sheets), names: clone(imported.names) }
  installXlsxAssets(doc, imported)
  return doc
}
type Internals = { docId: string; heartbeat: ReturnType<typeof setInterval> | null; transports: Transport[]; applying: boolean }
const sessions: SyncSession[] = [], observers: BroadcastChannel[] = []
const internals = (session: SyncSession) => session as unknown as Internals
const identity = (doc: DashDoc) => doc.sheets.map((sheet) => ({ id: sheet.id, kind: sheet.kind,
  columns: sheet.kind === 'table' ? sheet.columns.map((column) => column.id) : undefined,
  rids: sheet.kind === 'table' ? sheet.rids : undefined }))
const fetched = globalThis.fetch
let requests = 0
globalThis.fetch = async () => { requests++; throw new Error('session replacement must stay offline') }
try {
  for (const legacy of [false, true]) {
    const id = `session-replace-${crypto.randomUUID()}`
    const store = new Store(oldBook(id))
    if (legacy) {
      // Exercise the existing legacy wrapper against the real Store verbs;
      // only its newer registration methods are hidden from SyncSession.
      Object.defineProperty(store, 'beforePatch', { value: undefined })
      Object.defineProperty(store, 'afterPatch', { value: undefined })
    }
    const session = new SyncSession(store); sessions.push(session)
    const frames: Frame[] = []
    const observer = new BroadcastChannel(`bento-sync-${id}`); observers.push(observer)
    observer.onmessage = (event: MessageEvent<Frame>) => frames.push(event.data)
    let expected = replacement(id)
    // Actual chooser import mutates the current document, then calls
    // replaceDoc(store.doc); replacing the same object needs re-adoption too.
    Object.assign(store.doc, clone(expected))
    store.replaceDoc(store.doc)
    ok(!store.canUndo && !store.canRedo, `${legacy ? 'legacy' : 'hook'} Store replacement retains the existing history-reset contract`)
    ok(session.state.toJSON().pos[shNode('old-canvas')] === undefined, 'replaced canvas identities are absent from the active sync state')
    for (let cycle = 0; cycle < 4; cycle++) {
      const before = identity(expected)
      const sheet = store.doc.sheets[0] as TableSheet
      const first = colNode(sheet.id, sheet.columns[0].id), second = colNode(sheet.id, sheet.columns[1].id)
      const positions = session.state.toJSON().pos
      ok(!!positions[first] && !!positions[second] && positions[first].o < positions[second].o, 'source column positions are adopted in original order, even when ids sort differently')
      store.commit({ op: 'setCells', sheet: sheet.id, col: sheet.columns[1].id, rids: [1], v: [777 + cycle] })
      session.state.settle(store.doc)
      ok(JSON.stringify(identity(store.doc)) === JSON.stringify(before), 'local edits and settling neither resurrect old sheets nor reorder imported columns or rows')
      ok(store.undo() && store.redo() && store.canUndo, 'new edits retain normal undo and redo after replacement')
      const result = await exportXlsx(store.doc)
      ok(result.extension === 'xlsx' && result.bytes.length > 0, 'the actual preserved-source exporter accepts the edited workbook')
      session.stampInto(store.doc)
      const saved = parseDoc(JSON.stringify(store.doc))
      ok(saved.ok, 'actual document JSON parsing accepts saved source assets and sync state')
      expected = saved.doc
      store.replaceDoc(saved.doc)
      ok(!store.canUndo && !store.canRedo && JSON.stringify(identity(store.doc)) === JSON.stringify(before), 'repeated save/re-adopt keeps source identities and clears only prior history')
    }
    await new Promise<void>((resolve) => setTimeout(resolve, 40))
    ok(frames.some((frame) => frame.t === 'snap' && JSON.stringify(identity(frame.doc)) === JSON.stringify(identity(store.doc))), 'real BroadcastChannel receives a replacement snapshot with the live sheet and column order')
    const previous = session.state
    const snapshots = frames.filter((frame) => frame.t === 'snap').length
    internals(session).applying = true
    store.replaceDoc(clone(store.doc))
    internals(session).applying = false
    await new Promise<void>((resolve) => setTimeout(resolve, 20))
    ok(session.state === previous && frames.filter((frame) => frame.t === 'snap').length === snapshots, 'a replacement while applying remote state does not re-adopt or echo a snapshot')
    const nextId = `${id}-new-identity`
    store.replaceDoc(replacement(nextId))
    ok(internals(session).docId === nextId && store.doc.docId === nextId, 'an explicitly supplied incoming document identity changes the local channel without regeneration')
  }
  ok(requests === 0, 'all real Store, SyncSession, import, save and export flows stay offline')
} finally {
  globalThis.fetch = fetched
  for (const observer of observers) observer.close()
  for (const session of sessions) {
    const state = internals(session)
    if (state.heartbeat !== null) clearInterval(state.heartbeat)
    for (const transport of state.transports) transport.close()
  }
}
console.log(`\ndash session workbook replacement: ${checks}/${checks} checks passed`)
