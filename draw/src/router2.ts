// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import type { Box, Edge, End, Pt, Routed, Shape } from './model.ts'
import * as compat from './router2-compat.ts'
import type { Near, Work } from './router2-compat.ts'
import { tryAnchor, tryBounds, tryRoute } from './routing-core.ts'
export * from './router2-compat.ts'
export function boundsOf(shape: Shape): Box { return tryBounds(shape) ?? compat.boundsOf(shape) }
export function anchorOf(end: End, shape: Shape, toward: Pt, router: number): Pt {
  return tryAnchor(end, shape, toward, router)?.pt ?? compat.anchorOf(end, shape, toward, router)
}
export function routeEdge2(edge: Edge, shape: (id: string) => Shape | undefined, near: Near, work?: Work): Routed {
  return tryRoute(edge, shape, 2, near, work) ?? compat.routeEdge2(edge, shape, near, work)
}
