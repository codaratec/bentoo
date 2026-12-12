// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Rust plans structural moves; browser objects (including comments, revisions,
// embedded media and unknown future fields) retain their original identities.
import type { Block } from './model.ts'
import * as legacy from './move-fallback.ts'
import { invokeRuntime } from './runtime.ts'
export type { Unit } from './move-fallback.ts'
import type { Unit } from './move-fallback.ts'

const project = (body: readonly Block[]) => body.map(b => ({
  id: b.id, kind: b.kind,
  ...(b.cell ? { cell: { table: b.cell.table } } : {}),
  ...(b.caption ? { caption: { of: b.caption.of } } : {}),
}))

export function unitAt(body: readonly Block[], index: number): Unit {
  if (!Number.isSafeInteger(index)) return legacy.unitAt(body, index)
  const reply = invokeRuntime({ op: 'type.unitAt', body: project(body), index })
  return reply ? reply.unit as Unit : legacy.unitAt(body, index)
}
export function units(body: readonly Block[]): Unit[] {
  const reply = invokeRuntime({ op: 'type.units', body: project(body) })
  return reply ? reply.units as Unit[] : legacy.units(body)
}
export function boundaries(body: readonly Block[]): number[] {
  const reply = invokeRuntime({ op: 'type.boundaries', body: project(body) })
  return reply ? reply.boundaries as number[] : legacy.boundaries(body)
}
export function moveUnit(body: readonly Block[], id: string, dir: -1 | 1): Block[] | null {
  if (dir !== -1 && dir !== 1) return legacy.moveUnit(body, id, dir)
  const reply = invokeRuntime({ op: 'type.moveUnit', body: project(body), id, dir })
  return reply ? reply.order === null ? null : (reply.order as number[]).map(i => body[i]) : legacy.moveUnit(body, id, dir)
}
export function moveUnitTo(body: readonly Block[], id: string, target: number): Block[] | null {
  if (!Number.isFinite(target)) return legacy.moveUnitTo(body, id, target)
  const reply = invokeRuntime({ op: 'type.moveUnitTo', body: project(body), id, target })
  return reply ? reply.order === null ? null : (reply.order as number[]).map(i => body[i]) : legacy.moveUnitTo(body, id, target)
}
export const canMove = (body: readonly Block[], id: string, dir: -1 | 1): boolean => moveUnit(body, id, dir) !== null
