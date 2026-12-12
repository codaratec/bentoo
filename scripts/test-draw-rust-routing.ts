// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Actual embedded draw WASM versus the frozen original implementation, including
// callback query sequence and Work (not merely a matching final SVG picture).
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { routeEdge, endAnchor, pointAlong, distToRoute } from '../draw/src/router.ts'
import { routeEdge2, boundsOf, anchorOf } from '../draw/src/router2.ts'
import * as old from '../draw/src/router-compat.ts'
import * as old2 from '../draw/src/router2-compat.ts'
import { tryRoute, tryBounds, tryAnchor, tryAlong, tryDistance } from '../draw/src/routing-core.ts'
import { runtimeInfo } from '../draw/src/runtime.ts'
import { routerFor } from '../draw/src/scene.ts'
import { KINDS } from '../draw/src/kinds.ts'
import type { Shape, Edge, End, Box, Pt } from '../draw/src/model.ts'
import type { Work } from '../draw/src/router2.ts'
import { WASM_BASE64 } from '../draw/src/runtime-bytes.generated.ts'

let checks = 0
function equal(a: unknown, b: unknown, context: string) { checks++; assert.deepEqual(a, b, context) }
const info = runtimeInfo()
assert.equal(info.backend, 'rust-wasm'); assert(info.features.includes('connector-routing-1') && info.features.includes('connector-routing-2'))
const work = (left = 4000): Work => ({ left, reach: { x0: 3, y0: -7, x1: 12, y1: 14 } })
let seed = 0x61c2e390
function random() { seed |= 0; seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296 }
const pick = <T>(a: readonly T[]): T => a[Math.floor(random() * a.length)]!
const sides = ['top', 'right', 'bottom', 'left'] as const
const coords = [0, -0.005, -1.005, 1.005, -1000000000, 1000000000, 1e-10]
const value = () => random() < .1 ? pick(coords) : (random() - .5) * 1400
const kinds = Object.keys(KINDS)
const shape = (id: string): Shape => ({ id, kind: pick(kinds), x: value(), y: value(), w: random() < .1 ? 0 : random() * 180, h: random() * 150, rot: pick([undefined, 0, 45, 90, -90, 180, 270, 359, random() * 720 - 360]) })
function end(pool: Shape[]): End {
  const mode = Math.floor(random() * 5), s = pick(pool)
  return { x: value(), y: value(), ...(mode ? { el: s.id } : {}), ...(mode === 2 ? { side: pick(sides) } : {}), ...(mode === 3 ? { at: [random() * 2 - .5, random() * 2 - .5] as [number, number] } : {}) }
}
function verify(edge: Edge, pool: Shape[], n: number, left = 4000) {
  const get = (id: string) => pool.find(s => s.id === id)
  const q1: Box[] = [], q2: Box[] = []
  // Deliberately return a superset and duplicates: Near owns filtering and
  // order, and the core must preserve its exact first-id handling.
  const near = (q: Box, tape: Box[]) => { tape.push({ ...q }); return [...pool, ...pool.slice(0, 2)] }
  const actualWork = work(left), expectedWork = work(left)
  const expected = n === 1 ? old.routeEdge(edge, get, n, q => near(q, q1)) : old2.routeEdge2(edge, get, q => near(q, q1), expectedWork)
  const actual = tryRoute(edge, get, n, q => near(q, q2), actualWork)
  assert(actual, `safe projection must actually execute Rust: ${JSON.stringify({ edge, pool, n })}`)
  equal(actual, expected, JSON.stringify({ edge, pool, n }))
  equal(q2, q1, 'every Near callback receives precisely the original query sequence')
  equal(actualWork, expectedWork, 'same step exhaustion and reach update semantics')
  equal(routeEdge(edge, get, n, () => pool), old.routeEdge(edge, get, n, () => pool), 'actual Canvas entry point')
  if (n === 2) equal(routeEdge2(edge, get, () => pool, work(left)), expected, 'direct rule-2 entry point')
  const t = random() * 2 - .5, pt = { x: value(), y: value() }
  equal(tryAlong(actual.flat, t), old.pointAlong(expected.flat, t), 'Rust label arc-length core')
  equal(tryDistance(actual.flat, pt), old.distToRoute(expected, pt), 'Rust route hit distance')
  equal(pointAlong(actual.flat, t), old.pointAlong(expected.flat, t), 'public arc-length entry')
  equal(distToRoute(actual, pt), old.distToRoute(expected, pt), 'public hit-distance entry')
}
for (let i = 0; i < 2400; i++) {
  const pool = Array.from({ length: 2 + Math.floor(random() * 8) }, (_, j) => shape(`节点😀${j}`))
  const edge: Edge = { id: 'edge', kind: 'edge', from: end(pool), to: end(pool), route: pick(['straight', 'curve', 'elbow']), labelAt: random() * 2 - .5,
    ...(random() < .25 ? { pts: [value(), value(), value(), value()] } : {}) }
  for (const n of [1, 2]) verify(edge, pool, n, pick([0, 1, 20, 4000]))
  const s = pool[0]!, toward = { x: value(), y: value() }, e = end([s])
  equal(tryBounds(s), old2.boundsOf(s), 'Rust rotated bounds')
  equal(boundsOf(s), old2.boundsOf(s), 'public rotated bounds')
  equal(tryAnchor(e, s, toward, 1), old.endAnchor(e, s, toward), 'Rust frozen outline/hull anchor')
  equal(endAnchor(e, s, toward), old.endAnchor(e, s, toward), 'public old anchor')
  equal(tryAnchor(e, s, toward, 2)?.pt, old2.anchorOf(e, s, toward, 2), 'Rust rotated anchor')
  equal(anchorOf(e, s, toward, 2), old2.anchorOf(e, s, toward, 2), 'public rotated anchor')
}
const a: Shape = { id: 'a', kind: 'rect', x: 0, y: 0, w: 100, h: 100 }
const b: Shape = { id: 'b', kind: 'rect', x: 500, y: 0, w: 100, h: 100 }
const obstacle: Shape = { id: 'o', kind: 'rect', x: 240, y: -50, w: 70, h: 200 }
const edge: Edge = { id: 'e', kind: 'edge', from: { el: 'a', side: 'right' }, to: { el: 'b', side: 'left' } }
for (const left of [0, 1, 3, 20, 4000]) verify(edge, [a, b, obstacle], 2, left)
for (const n of [40, 41]) verify(edge, [a, b, ...Array.from({ length: n }, (_, i) => ({ ...obstacle, id: `o${i}`, x: 200 + i }))], 2)
verify(edge, [a, b, { ...obstacle, w: 0 }, obstacle], 2)
verify(edge, [a, b, { ...obstacle, kind: 'text' }, obstacle], 2)
const noContent = Object.defineProperty({ ...a }, 'text', { get() { throw new Error('routing must not serialize text/assets') } })
assert(tryRoute(edge, id => id === 'a' ? noContent : b, 2, () => [noContent, obstacle, b]))
const signed = { ...a, x: -0 }
equal(boundsOf(signed), old2.boundsOf(signed), 'signed-zero geometry uses exact compatibility fallback')
for (const n of [1, 2]) {
  const scene = routerFor([a, b, obstacle, edge], n)
  equal(scene(edge), old.routeEdge(edge, id => [a, b, obstacle].find(s => s.id === id), n, () => [a, b, obstacle]), 'actual Scene/index path')
}
// Explicitly bounded compatibility recovery: no Work mutation or hidden handle.
const oversized = { ...edge, pts: Array(514).fill(1) }
const untouched = work()
equal(tryRoute(oversized, id => id === 'a' ? a : b, 2, () => [], untouched), null, 'oversize projections refuse')
equal(untouched, work(), 'projection refusal leaves caller Work unchanged')
equal(routeEdge(oversized, id => id === 'a' ? a : b, 2, () => []), old.routeEdge(oversized, id => id === 'a' ? a : b, 2, () => []), 'large input recovers to complete JS route')
equal(tryRoute(edge, id => id === 'a' ? a : b, 2, () => Array(4097).fill(obstacle), untouched), null, 'oversize callback answer refuses')
equal(untouched, work(), 'callback budget refusal leaves Work unchanged')
equal(tryRoute(edge, id => id === 'a' ? a : b, 2, () => [obstacle]), old.routeEdge(edge, id => id === 'a' ? a : b, 2, () => [obstacle]), 'next request recovers independently')
// Native owned-buffer ABI: malformed operations cannot corrupt an existing grid.
const wasm = new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(WASM_BASE64, 'base64')), {}).exports as unknown as {
  memory: WebAssembly.Memory; bentoo_alloc(n: number): number; bentoo_dispatch(p: number, n: number): number; bentoo_result_len(): number; bentoo_free(p: number, n: number): void
}
function raw(request: unknown) {
  const bytes = new TextEncoder().encode(JSON.stringify(request)), ptr = wasm.bentoo_alloc(bytes.length)
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes)
  const result = wasm.bentoo_dispatch(ptr, bytes.length), len = wasm.bentoo_result_len()
  try { return JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, result, len))) } finally { wasm.bentoo_free(ptr, bytes.length); wasm.bentoo_free(result, len) }
}
const grid = raw({ op: 'draw.grid.create' }).grid
assert(raw({ op: 'draw.grid.set', grid, id: 'survivor', box: { x: 0, y: 0, w: 1, h: 1 } }).ok)
equal(raw({ op: 'draw.routing.route', edge: null }).ok, false, 'raw invalid route refuses')
equal(raw({ op: 'draw.routing.route', edge: { pts: Array(514).fill(0) } }).ok, false, 'raw route budget refuses')
equal(raw({ op: 'draw.grid.query', grid, box: { x: 0, y: 0, w: 1, h: 1 } }).ids, ['survivor'], 'invalid routing leaves other live app resources intact')
assert(raw({ op: 'draw.grid.dispose', grid }).ok)
// A host that cannot compile WASM must keep both entire algorithms usable.
const child = spawnSync(process.execPath, ['--input-type=module', '-e', `const a=await import('./draw/src/router.ts');const old=await import('./draw/src/router-compat.ts');globalThis.WebAssembly=undefined;const e=${JSON.stringify(edge)};const p=${JSON.stringify([a, b, obstacle])};const get=id=>p.find(s=>s.id===id);for(const n of [1,2])if(JSON.stringify(a.routeEdge(e,get,n,()=>p))!==JSON.stringify(old.routeEdge(e,get,n,()=>p)))process.exit(2);`], { cwd: new URL('..', import.meta.url), encoding: 'utf8' })
equal(child.status, 0, `unavailable WASM preserves both complete compatibility engines: ${child.stderr}`)
const rust = ['routing.rs', 'routing_search.rs'].map(f => readFileSync(new URL(`../runtime/apps/draw/src/${f}`, import.meta.url), 'utf8')).join('\n')
assert(!/SystemTime|Instant|\.sin\(|\.cos\(|mul_add/.test(rust), 'Rust core uses fixed polynomial, IEEE sqrt and count budgets')
console.log(`draw Rust routing: ${checks} checks passed; 4800 differential routes, both complete rules, exact callback tapes, geometry, budgets, raw ABI and unavailable-WASM recovery`)
