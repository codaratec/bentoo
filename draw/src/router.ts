// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Format-frozen routing in this app's own WASM, with the original JS fallback.
import type { Edge, End, Pt, Routed, Shape } from './model.ts'
import type { Near } from './router2-compat.ts'
import * as compat from './router-compat.ts'
import { tryAlong, tryAnchor, tryDistance, tryRoute } from './routing-core.ts'
export * from './router-compat.ts'
export function routeEdge(edge: Edge, shape: (id: string) => Shape | undefined, router: number, near: Near): Routed {
  return tryRoute(edge, shape, router, near) ?? compat.routeEdge(edge, shape, router, near)
}
export function endAnchor(end: End, shape: Shape | undefined, toward: Pt): ReturnType<typeof compat.endAnchor> {
  return tryAnchor(end, shape, toward, 1) ?? compat.endAnchor(end, shape, toward)
}
export function pointAlong(flat: Pt[], t: number): Pt { return tryAlong(flat, t) ?? compat.pointAlong(flat, t) }
export function distToRoute(route: Routed, point: Pt): number { return tryDistance(route.flat, point) ?? compat.distToRoute(route, point) }
