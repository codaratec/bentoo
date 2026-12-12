#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Real app WASM against the retained pre-migration JS, plus independent page
// and measurement-order fixtures. No DOM geometry is fabricated in production.
import assert from 'node:assert/strict';
import { register } from 'node:module';
register('./lib/ts-resolve-hooks.mjs', import.meta.url);
const old = await import('../type/src/layout-compat.ts');
const layout = await import('../type/src/layout-core.ts');
const { paginateCompat } = await import('../type/src/paginate-compat.ts');
const { planPagination } = await import('../type/src/paginate-runtime.ts');
const { invokeRuntime, runtimeInfo } = await import('../type/src/runtime.ts');
const { emptyDoc, LETTER } = await import('../type/src/model.ts');
import type { Block } from '../type/src/model.ts';
import type { PaginationInput } from '../type/src/paginate-compat.ts';
import type { LineBox } from '../type/src/layout-compat.ts';

let checks = 0;
function eq(actual: unknown, expected: unknown, label: string) { assert.deepStrictEqual(actual, expected, label); checks++; }
function ok(value: unknown, label: string) { assert.ok(value, label); checks++; }
const block = (id: string, extra: Record<string, unknown> = {}): Block => ({ id, kind: 'para', text: id, ...extra });
const stats = () => invokeRuntime({ op: 'type.paginate.stats' })!;
const zeroSessions = () => eq(stats().sessions, 0, 'all pagination handles disposed');
type Invoke = Parameters<typeof planPagination>[2];

// A deliberately non-additive oracle: numbering and whole-group wrapping alter
// heights, so a planner cannot substitute sum(measure([id])) for measure(ids).
const noteHeight = (ids: string[]) => ids.length ? 8 + Math.ceil(ids.reduce((n, id, i) => n + id.length * 7 + String(i + 1).length * 13, 0) / 85) * 17 + (ids.length >= 10 ? 19 : 0) : 0;
function compare(input: PaginationInput, label: string, measure = noteHeight) {
  const expectedTrace: string[][] = [], actualTrace: string[][] = [];
  const expected = paginateCompat(input, ids => { expectedTrace.push([...ids]); return measure(ids); });
  let requests = 0, failed = false;
  const actual = planPagination(input, ids => { actualTrace.push([...ids]); return measure(ids); }, request => {
    requests++;
    const reply = invokeRuntime(request);
    if (!reply) failed = true;
    return reply;
  });
  eq(actual, expected, `${label}: every page field`);
  eq(actualTrace, expectedTrace, `${label}: exact ordered note-measurement requests`);
  ok(requests >= 2 && !failed, `${label}: actual WASM completed without compatibility fallback`);
  zeroSessions();
  return actual;
}

ok(runtimeInfo().backend === 'rust-wasm', 'real independent type WASM active');
ok(runtimeInfo().features.includes('footnote-pagination'), 'pagination capability linked into type');
eq(invokeRuntime({ op: 'slides.view' }), null, 'type facade does not accept another app');
zeroSessions();
eq(compare({ body: [], boxes: [], marks: [], height: 848 }, 'empty'), [{ n: 1, start: 0, end: Infinity, notes: [], reserved: 0 }], 'blank document is one final page');

{
  const input = { body: [], boxes: [{ top: 0, bottom: 20 }, { top: 80, bottom: 100 }, { top: 120, bottom: 140 }], marks: [{ y: 5, id: 'a' }, { y: 85, id: 'b' }], height: 110 };
  const trace: string[][] = [];
  const result = planPagination(input, ids => { trace.push([...ids]); return ids.length * (ids.length === 2 ? 20 : 10); });
  eq(result, [{ n: 1, start: 0, end: 120, notes: ['a'], reserved: 10 }, { n: 2, start: 120, end: Infinity, notes: ['b'], reserved: 10 }], 'independent two-cycle fixture defers only the last uncarried note');
  eq(trace, [['a', 'b'], ['a'], ['a', 'b'], ['a'], ['b'], ['b']], 'deferral remeasures renumbered notes and keeps pre-deferral break');
  compare(input, 'two-cycle', ids => ids.length * (ids.length === 2 ? 20 : 10));
}

{
  const boxes = Array.from({ length: 6000 }, (_, i) => ({ top: i * 16, bottom: (i + 1) * 16 }));
  const pages = compare({ body: [], boxes, marks: [], height: 800 }, '120-page document');
  eq(pages.length, 120, '120 pages produced without truncation');
  eq(pages[119], { n: 120, start: 95_200, end: Infinity, notes: [], reserved: 0 }, 'last long-document page has correct coordinates');
}
{
  const body = [block('title', { keepNext: true }), block('subtitle', { keepNext: true }), block('paragraph', { keepTogether: true }), block('image', { breakBefore: true })];
  const boxes: LineBox[] = [
    { top: -10, bottom: 10, id: 'title' }, { top: 10, bottom: 30, id: 'subtitle' },
    ...Array.from({ length: 12 }, (_, i) => ({ top: 30 + i * 20, bottom: 50 + i * 20, id: 'paragraph' })),
    { top: 270, bottom: 1270, id: 'image' }, { top: 1270, bottom: 1290 },
  ];
  compare({ body, boxes: [...boxes].reverse(), marks: [{ y: 50, id: 'note' }], height: 100 }, 'keep chains, forced breaks, oversized atomic image, unsorted DOM projection');
  const atoms = layout.atomize(body, boxes);
  eq(atoms, old.atomize(body, boxes), 'atom grouping matches original');
  ok(atoms[0].lines.every((line, i) => line === boxes[i]), 'atom lines preserve original JS object identity');
  for (const start of [-1, 0, 30, 90, 270, 1270]) for (const avail of [-1, 0, 20, 100, 5000]) eq(layout.breakY(atoms, start, avail), old.breakY(old.atomize(body, boxes), start, avail), 'oversized break escape matches old JS');
}
{
  const boxes = Array.from({ length: 2500 }, (_, i) => ({ top: i * 2, bottom: i * 2 + 2 }));
  const pages = compare({ body: [], boxes, marks: [], height: 2 }, '2000-page guard');
  eq(pages.length, 2000, 'page guard remains exactly 2000');
  eq(pages[1999].end, 4000, 'guard does not manufacture an infinite final boundary');
  let n = 0;
  const result = planPagination({ body: [], boxes: [{ top: 0, bottom: 10 }], marks: [{ y: 1, id: 'changing' }], height: 800 }, () => ++n);
  eq(n, 16, 'fixpoint has exactly 16 measurement iterations');
  eq(result[0].reserved, 16, 'iteration exhaustion retains last exact height');
  zeroSessions();
}

let seed = 0x5eeed;
const random = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 2 ** 32; };
for (let sample = 0; sample < 180; sample++) {
  const body: Block[] = [], boxes: LineBox[] = [], marks: { y: number; id: string }[] = [];
  let y = sample % 7 - 3;
  for (let b = 0; b < 55; b++) {
    const id = `block-${b % 52}`; // repeated ids deliberately use last body hints
    body.push(block(id, { keepNext: random() < .16, keepTogether: random() < .2, breakBefore: random() < .08 }));
    const count = 1 + Math.floor(random() * 5);
    for (let line = 0; line < count; line++) {
      const h = random() < .015 ? 900 : 8 + Math.floor(random() * 32);
      boxes.push({ top: y, bottom: y + h, ...(random() < .05 ? {} : { id }) });
      if (random() < .22) marks.push({ y: y + random(), id: `note-${Math.floor(random() * 40)}-中文` });
      y += h;
    }
  }
  if (sample % 3 === 0) boxes.reverse();
  compare({ body, boxes, marks, height: 80 + Math.floor(random() * 800) }, `seeded dense-footnote fixture ${sample}`);
}

// Compare all geometry/paragraph operations with the original JS, including
// unknown model data and absence semantics. Format strings use JS spelling.
for (let i = 0; i < 160; i++) {
  const page = { ...LETTER, width: 190 + random() * 5000, height: 190 + random() * 5000, marginX: random() * 400, marginTop: random() * 400, marginBottom: random() * 400, ...(i % 2 ? { marginLeft: random() * 300, marginRight: random() * 300 } : {}), extension: { unchanged: true } };
  eq(layout.orientationOf(page), old.orientationOf(page), 'orientation');
  eq(layout.matchSize(page), old.matchSize(page), 'named size');
  eq(layout.margins(page), old.margins(page), 'margin fallback');
  eq(layout.contentBox(page), old.contentBox(page), 'content geometry');
  eq(layout.validatePage(page), old.validatePage(page), 'validation fault precedence');
  eq(layout.pageVars(page), old.pageVars(page), 'page CSS geometry');
  for (const o of ['portrait', 'landscape'] as const) eq(layout.withOrientation(page, o), old.withOrientation(page, o), 'page rotation preserves unknown fields');
  for (const id of ['a4', 'letter', 'legal'] as const) eq(layout.withSize(page, id), old.withSize(page, id), 'named size preserves orientation');
  const m = { top: random() * 200, bottom: random() * 200, left: random() * 200 - .5, right: random() * 200 };
  eq(layout.withMargins(page, m), old.withMargins(page, m), 'minimal margin storage');
  const doc = emptyDoc();
  doc.layout = { align: i % 2 ? 'left' : 'center', sb: random() * 20, lh: .5 + random() * 3 };
  const b = block('b', { align: 'right', sb: i % 4 ? undefined : 5, ind: 1e-7, sa: -1, lh: .5 + random() * 3, opaque: { retained: true } });
  eq(layout.effective(doc, b), old.effective(doc, b), 'paragraph cascade');
  eq(layout.docEffective(doc), old.docEffective(doc), 'document cascade');
  eq(layout.blockStyle(b), old.blockStyle(b), 'paragraph CSS safety, order and small-number spelling');
  eq(layout.docVars(doc), old.docVars(doc), 'document CSS');
  const a = structuredClone(b), c = structuredClone(b), opaque = a.opaque;
  const patch = { sb: i % 2 ? undefined : doc.layout.sb, lh: 2, keepNext: i % 2 ? true as const : undefined };
  layout.writeProps(doc, a, patch); old.writeProps(doc, c, patch);
  eq(a, c, 'paragraph writes/deletions'); ok(a.opaque === opaque, 'paragraph mutation preserves unknown object identity');
  for (const unit of ['mm', 'in'] as const) {
    eq(layout.toUnit(page.width, unit), old.toUnit(page.width, unit), 'unit division');
    eq(layout.fromUnit(page.width, unit), old.fromUnit(page.width, unit), 'unit multiplication');
    eq(layout.formatLen(page.width, unit), old.formatLen(page.width, unit), 'display rounding');
  }
}
for (const n of [-0, NaN, Infinity, -Infinity, -.1, -.5, .49999999999999994, 1e-7, 1e21, Number.MAX_VALUE]) {
  for (const unit of ['mm', 'in'] as const) eq(layout.formatLen(n, unit), old.formatLen(n, unit), 'unrepresentable/rounding edge compatibility');
  const page = { ...LETTER, marginX: n };
  eq(layout.pageVars(page), old.pageVars(page), 'nonfinite page CSS retains old behavior');
  eq(layout.withMargins(page, { top: n, bottom: 2, left: -.1, right: -.2 }), old.withMargins(page, { top: n, bottom: 2, left: -.1, right: -.2 }), 'negative zero rounding preserved');
}
for (const loc of ['en-US', 'EN-ca', 'ph', 'en-Philippines', 'zh-CN', 'x-us-x', 'İ-US', '']) eq(layout.unitFor(loc), old.unitFor(loc), 'locale tokens');

// Every failure happens against the actual stateful module. A lost start or
// advance reply still cleans the client-owned handle before the next plan.
const failureInput = { body: [], boxes: [{ top: 0, bottom: 10 }, { top: 80, bottom: 100 }, { top: 120, bottom: 140 }], marks: [{ y: 1, id: 'a' }, { y: 85, id: 'b' }], height: 110 };
const baseline = paginateCompat(failureInput, noteHeight);
for (const failure of ['unavailable', 'start-lost', 'advance-lost', 'throw', 'bad-ids', 'bad-pages', 'bad-handle'] as const) {
  let calls = 0, injected = false;
  const invoke: Invoke = request => {
    if (failure === 'unavailable') return null;
    const reply = invokeRuntime(request);
    if (request.op.endsWith('.dispose')) return reply;
    calls++;
    if (!injected && ((failure === 'advance-lost' && request.op.endsWith('.advance')) || failure !== 'advance-lost')) {
      injected = true;
      if (failure === 'throw') throw new Error('injected engine failure');
      if (failure === 'bad-ids') return { ...reply!, status: 'measure', ids: [4] };
      if (failure === 'bad-pages') return { ...reply!, status: 'done', pages: [{ n: 1, start: 0, end: 0, notes: [], reserved: 0 }] };
      if (failure === 'bad-handle') return { ...reply!, handle: 4_000_000_000 };
      return null;
    }
    return reply;
  };
  eq(planPagination(failureInput, noteHeight, invoke), baseline, `${failure}: whole-plan fallback preserves exact output`);
  if (failure !== 'unavailable') ok(calls > 0 && injected, `${failure}: injected into a real WASM request`);
  zeroSessions();
  compare(failureInput, `${failure}: subsequent plan recovers`);
}
{
  let measured = 0;
  let lost = false;
  const result = planPagination(failureInput, ids => { measured++; return noteHeight(ids); }, request => {
    const reply = invokeRuntime(request);
    if (!lost && request.op.endsWith('.advance')) { lost = true; return null; }
    return reply;
  });
  let expectedMeasurements = 0;
  paginateCompat(failureInput, ids => { expectedMeasurements++; return noteHeight(ids); });
  eq(result, baseline, 'lost response replay result');
  eq(measured, expectedMeasurements, 'lost advance replays exact measured prefix without repeated DOM measurement');
  zeroSessions();
}
for (const invalid of [NaN, Infinity, -0]) {
  const input = { ...failureInput, height: invalid };
  let calls = 0;
  eq(planPagination(input, noteHeight, () => { calls++; return null; }), paginateCompat(input, noteHeight), 'unsafe scalar compatibility');
  eq(calls, 0, 'unsafe numeric projection never crosses JSON ABI');
}
{
  const input = { ...failureInput, marks: [{ y: 0, id: '\ud800' }] };
  eq(planPagination(input, noteHeight), paginateCompat(input, noteHeight), 'lone UTF-16 surrogate uses complete compatible pagination');
  zeroSessions();
  const tooMany = { height: 100, body: [], boxes: [], marks: Array.from({ length: 100_001 }, () => ({ y: 0, id: 'n' })) };
  let calls = 0;
  eq(planPagination(tooMany, () => 10, () => { calls++; return null; }), paginateCompat(tooMany, () => 10), 'oversized projection retains every note through fallback');
  eq(calls, 0, 'projection count is checked before allocating a Rust handle');
}
for (const handle of [0, -1, 2 ** 32, Number.MAX_SAFE_INTEGER]) eq(invokeRuntime({ op: 'type.paginate.start', handle, height: 100, body: [], boxes: [], marks: [] }), null, 'invalid handle rejected');
{
  const base = { height: 100, body: [], boxes: [], marks: [{ y: 0, id: 'a' }] };
  for (let handle = 10_000; handle < 10_064; handle++) eq(invokeRuntime({ op: 'type.paginate.start', handle, ...base })?.status, 'measure', 'bounded session allocated');
  eq(stats().sessions, 64, '64-session cap reached');
  eq(invokeRuntime({ op: 'type.paginate.start', handle: 10_064, ...base }), null, '65th session rejected without allocation');
  eq(invokeRuntime({ op: 'type.paginate.start', handle: 10_000, ...base }), null, 'duplicate handle does not replace original state');
  for (let handle = 10_000; handle < 10_064; handle++) invokeRuntime({ op: 'type.paginate.dispose', handle });
  zeroSessions();
}
{
  const base = { height: 100, body: [], boxes: [], marks: Array.from({ length: 2500 }, () => ({ y: 0, id: 'a' })) };
  for (let handle = 20_000; handle < 20_040; handle++) eq(invokeRuntime({ op: 'type.paginate.start', handle, ...base })?.status, 'measure', 'retained entry budget allocation');
  eq(stats().entries, 100_000, 'global retained entry cap is measured across sessions');
  eq(invokeRuntime({ op: 'type.paginate.start', handle: 20_040, ...base }), null, 'entry budget refuses session before retaining it');
  for (let handle = 20_000; handle < 20_040; handle++) invokeRuntime({ op: 'type.paginate.dispose', handle });
  zeroSessions();
  const large = { height: 100, body: [], boxes: [], marks: [{ y: 0, id: 'x'.repeat(150_000) }] };
  let accepted = 0;
  for (let handle = 30_000; handle < 30_064; handle++) {
    if (!invokeRuntime({ op: 'type.paginate.start', handle, ...large })) break;
    accepted++;
  }
  ok(accepted > 1 && accepted < 64, 'global byte budget refuses large-ID sessions before count cap');
  ok((stats().bytes as number) <= 32 * 1024 * 1024, 'global retained bytes remain bounded');
  eq(stats().sessions, accepted, 'refused byte-budget allocation leaves no partial session');
  for (let handle = 30_000; handle < 30_000 + accepted; handle++) invokeRuntime({ op: 'type.paginate.dispose', handle });
  zeroSessions();
}
console.log(`type Rust layout/pagination: ${checks}/${checks} checks passed (180 seeded exact-measurement fixtures, real WASM)`);
