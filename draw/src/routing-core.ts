// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// App-private JSON projection. Routing executes in the existing draw WASM;
// callback/index ownership and the kind registry remain at the host.
import type { Box, Edge, End, Pt, Routed, Shape, Side } from './model.ts'
import type { Near, Work } from './router2-compat.ts'
import { boxOf } from './router-compat.ts'
import { boundsOf } from './router2-compat.ts'
import { kindOf } from './kinds.ts'
import { invokeRuntime } from './runtime.ts'

const MAX_QUERIES = 256
const MAX_CANDIDATES = 4096
const MAX_PROJECTION = 512 * 1024
const encoder = new TextEncoder()
const finite = (p: Pt): boolean => Number.isFinite(p.x) && Number.isFinite(p.y)
const point = (v: unknown): v is Pt => !!v && typeof v === 'object' && finite(v as Pt)
const box = (v: unknown): v is Box => point(v) && Number.isFinite((v as Box).w) && Number.isFinite((v as Box).h)
const safeNumber = (n: unknown): number => typeof n === 'number' && Number.isFinite(n) ? Math.max(-1e9, Math.min(1e9, n)) : 0

function projectBox(s: Shape): Box & { rot: number } {
  const b = boxOf(s)
  if (Object.values(b).some(n => Object.is(n, -0))) throw new Error('signed zero uses compatibility geometry')
  return { ...b, rot: typeof s.rot === 'number' && Number.isFinite(s.rot) ? s.rot : 0 }
}
function projectShape(s: Shape | undefined): Record<string, unknown> | null {
  if (!s) return null
  const b = projectBox(s)
  const kind = kindOf(s.kind)
  const hull = b.w > 0 && b.h > 0 ? kind.hull?.(b.w, b.h).map(p => ({ x: b.x + p.x, y: b.y + p.y })) : undefined
  return { ...b, outline: kind.outline, ...(hull ? { hull } : {}) }
}
function projectEnd(e: End | undefined): End {
  if (!e || typeof e !== 'object') return {}
  if (e.el && typeof e.el !== 'string') throw new Error('unsupported endpoint id')
  return {
    ...(e.el ? { el: e.el } : {}), x: safeNumber(e.x), y: safeNumber(e.y),
    ...(e.side ? { side: e.side } : {}),
    ...(Array.isArray(e.at) && e.at.length >= 2 ? { at: [safeNumber(e.at[0]), safeNumber(e.at[1])] } : {}),
  }
}
function call(op: string, fields: Record<string, unknown>): ReturnType<typeof invokeRuntime> {
  try { return invokeRuntime({ op: `draw.routing.${op}`, ...fields }) } catch { return null }
}
function routed(v: unknown): v is Routed {
  if (!v || typeof v !== 'object') return false
  const r = v as Routed
  return typeof r.d === 'string' && r.flat?.length >= 2 && r.flat.every(point)
    && [r.a, r.b, r.da, r.db, r.label].every(point) && box(r.box) && (!r.reach || box(r.reach))
}

/** Null means unsupported/unavailable. Work changes only after a complete
 * finite reply. Near answers are geometry-only, bounded per call and total. */
export function tryRoute(edge: Edge, shape: (id: string) => Shape | undefined, router: number, near: Near, work?: Work): Routed | null {
  try {
    if (Array.isArray(edge.pts) && edge.pts.length > 512) return null
    const from = projectEnd(edge.from), to = projectEnd(edge.to)
    const request = {
      edge: { from, to, route: edge.route, labelAt: typeof edge.labelAt === 'number' && Number.isFinite(edge.labelAt) ? edge.labelAt : null,
        pts: Array.isArray(edge.pts) ? edge.pts.map(n => typeof n === 'number' && Number.isFinite(n) ? safeNumber(n) : null) : [] },
      a: projectShape(from.el ? shape(from.el) : undefined), b: projectShape(to.el ? shape(to.el) : undefined),
      router: router >= 2 ? 2 : 1, ...(work ? { work: { left: work.left, reach: { ...work.reach } } } : {}), near: [] as unknown[][],
    }
    let projected = encoder.encode(JSON.stringify(request)).length
    if (projected > MAX_PROJECTION) return null
    for (let i = 0; i <= MAX_QUERIES; i++) {
      const reply = call('route', request)
      if (!reply?.ok) return null
      if (routed(reply.route)) {
        if (work) {
          const next = reply.work as Work | undefined
          if (!next || !Number.isFinite(next.left) || !next.reach || !Object.values(next.reach).every(Number.isFinite)) return null
          work.left = next.left; work.reach = { ...next.reach }
        }
        return reply.route
      }
      if (i === MAX_QUERIES || !box(reply.need) || reply.query !== request.near.length || typeof near !== 'function') return null
      const answer: unknown[] = []
      for (const s of near(reply.need)) {
        if (answer.length >= MAX_CANDIDATES) return null
        const entry = { id: s.id, kind: s.kind, bounds: boundsOf(s) }
        projected += encoder.encode(JSON.stringify(entry)).length + 1
        if (projected > MAX_PROJECTION) return null
        answer.push(entry)
      }
      request.near.push(answer)
    }
  } catch { /* A failed projection leaves the compatibility path in charge. */ }
  return null
}
export function tryBounds(shape: Shape): Box | null {
  try {
    const s = call('bounds', { shape: projectBox(shape) })
    return s?.ok && box(s.box) ? s.box : null
  } catch { return null }
}
export function tryAnchor(end: End, shape: Shape | undefined, toward: Pt, router: number): { pt: Pt; side: Side | null } | null {
  if (!finite(toward)) return null
  try {
    const s = call('anchor', { end: projectEnd(end), shape: projectShape(shape), toward, router })
    return s?.ok && point(s.pt) && (s.side === null || ['top', 'right', 'bottom', 'left'].includes(s.side as string))
      ? { pt: s.pt, side: s.side as Side | null } : null
  } catch { return null }
}
export function tryAlong(flat: Pt[], t: number): Pt | null {
  if (flat.length > 4096 || !flat.every(finite)) return null
  const s = call('along', { flat, t: Number.isFinite(t) ? t : 0 })
  return s?.ok && point(s.pt) ? s.pt : null
}
export function tryDistance(flat: Pt[], point: Pt): number | null {
  if (flat.length > 4096 || !finite(point) || !flat.every(finite)) return null
  const s = call('distance', { flat, point })
  return s?.ok && (s.distance === null || typeof s.distance === 'number' && Number.isFinite(s.distance)) ? s.distance === null ? Infinity : s.distance as number : null
}
