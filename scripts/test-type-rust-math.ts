#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Actual type WASM against frozen parser/symbols/typesetter, including exact
// AST property presence, UTF16 errors/HTML and IEEE/ECMAScript CSS spelling.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { register } from 'node:module'
register('./lib/ts-resolve-hooks.mjs', import.meta.url)
const oldP = await import('../type/src/math/parse-compat.ts')
const oldL = await import('../type/src/math/layout-compat.ts')
const oldS = await import('../type/src/math/symbols-compat.ts')
const parse = await import('../type/src/math/parse.ts')
const layout = await import('../type/src/math/layout.ts')
const symbols = await import('../type/src/math/symbols.ts')
const bridge = await import('../type/src/math/runtime.ts')
const { invokeRuntime, runtimeInfo, DocumentRuntime } = await import('../type/src/runtime.ts')
import type { MathInvoke } from '../type/src/math/runtime.ts'
import { MATH_PRINT_CSS } from '../type/src/math/print-css.ts'
let checks = 0, calls = 0
const eq = (a: unknown, b: unknown, label: string) => { assert.deepStrictEqual(a, b, label); checks++ }
const ok = (v: unknown, label: string) => { assert.ok(v, label); checks++ }
const tracked: MathInvoke = req => { calls++; const reply = invokeRuntime(req); ok(reply?.ok, `real type WASM accepts ${req.op}`); return reply }
ok(runtimeInfo().backend === 'rust-wasm' && runtimeInfo().features.includes('math-parser'), 'math core is linked into type only')
eq(invokeRuntime({ op: 'spaces.query.stats' }), null, 'type does not dispatch another app')
eq(bridge.mathCall('tables', {}, tracked), { ...oldS }, 'all symbol tables, classes, spaces and Unicode alphabets match frozen data')
eq(symbols, oldS, 'public symbol exports retain exact values')
const mathCss = readFileSync(new URL('../type/src/styles.css', import.meta.url), 'utf8').split('/* ————— mathematics —————')[1].split('/* ————— the Math panel ————— */')[0]
const rules = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, '').replaceAll('.t-paper', '.t-body').replaceAll('var(--bad)', 'var(--bad, #c0392b)').replace(/\s+/g, ' ').trim()
eq(rules(MATH_PRINT_CSS), rules('/*' + mathCss), 'print constant math rules stay identical to the real editor CSS')

const corpus = new Set<string>([
  '', 'a+b=c', 'x^2_i', "x'''", "x^a^b_i_j", '^', '_', '\\', '\\text{a b & < > "}', '\\text{unfinished', '\\text',
  '\\begin{missing}a', '\\begin{missing}a\\end{missing}', '\\begin{matrix}a&b\\\\c&d\\end{matrix}', '\\begin{matrix}a&b',
  '\\begin{array}{rl}x&=1\\\\y&=2\\end{array}', '\\begin{cases}x&x>0\\\\0&\\text{else}\\end{cases}',
  '\\left[\\frac{1}{\\sqrt[3]{x_i}}\\right]', '\\left. x\\right|', '\\left ?x', '\\right)', '\\frac{a',
  '\\displaystyle\\sum_{i=1}^{n}\\frac{x_i}{2}', '\\scriptstyle x_i^{a+b}', '\\mathbb{R} \\mathcal{AB} \\mathfrak{C}',
  '\\mathbf{\\mathit{x}y}', '\\mathbb{A\\mathrm{B}C}', '\\hat{\\frac ab}', '\\overline{x_1}+\\underline y', '\\unknown{x}',
  '😀', '\ud800', '\udfff', '\\text{😀\ud800\udfff}', '\\😀', '\\left😀x', '\\text{\u{f0000}}', '\u0000\u2028\ufeff',
  'x'.repeat(8001), '\\text{' + 'x'.repeat(8000), 'a'.repeat(7999) + '😀', '{'.repeat(35) + 'x' + '}'.repeat(35),
])
for (const file of ['maths-common.json', 'maths-540.json']) {
  const data = JSON.parse(readFileSync(new URL(`./fixtures/${file}`, import.meta.url), 'utf8'))
  for (const entry of data.mustRender ?? []) corpus.add(typeof entry === 'string' ? entry : entry.src)
}
let seed = 0x6a7
const rand = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 2 ** 32 }
const atoms = ['x', 'y', '1', '2', '+', '-', '=', '\\alpha', '\\infty', '\\sum', '\\int', '\\sin', '\\,', '\\unknown', '\\text{if x}', '😀', '\ud800']
function expression(depth: number): string {
  const a = atoms[Math.floor(rand() * atoms.length)]
  if (depth <= 0) return a
  switch (Math.floor(rand() * 10)) {
    case 0: return `\\frac{${expression(depth - 1)}}{${expression(depth - 1)}}`
    case 1: return `\\sqrt[${expression(depth - 1)}]{${expression(depth - 1)}}`
    case 2: return `${a}^{${expression(depth - 1)}}_{${expression(depth - 1)}}`
    case 3: return `\\left(${expression(depth - 1)}\\right)`
    case 4: return `\\begin{pmatrix}${expression(depth - 1)}&${a}\\\\1&2\\end{pmatrix}`
    case 5: return `\\mathbf{${expression(depth - 1)}}`
    case 6: return `\\overline{${expression(depth - 1)}}`
    case 7: return `\\hat{${expression(depth - 1)}}`
    default: return expression(depth - 1) + a + expression(depth - 1)
  }
}
for (let i = 0; i < 280; i++) corpus.add(expression(3))
for (const src of corpus) {
  const old = oldP.parseMath(src)
  const wire = bridge.sourceCall('parse', src, false, tracked) as { root: unknown; errors: unknown }
  const got = { root: bridge.decodeAst(wire.root), errors: bridge.decodeErrors(wire.errors) }
  eq(got, old, `exact AST/errors ${JSON.stringify(src.slice(0, 100))}`)
  eq(parse.parseMath(src), old, 'public parse path exact')
  eq(parse.lex(src), oldP.lex(src), 'lexer exact UTF16 tokens')
  for (const display of [false, true]) {
    const value = bridge.sourceCall('render', src, display, tracked) as { errors: unknown }
    const box = bridge.decodeBox(value)!
    eq({ html: box.html, h: box.h, d: box.d, errors: bridge.decodeErrors(value.errors) }, oldL.renderMath(src, { display }), `exact HTML/metrics ${JSON.stringify(src.slice(0, 80))}/${display}`)
    eq(layout.renderMath(src, { display }), oldL.renderMath(src, { display }), 'public combined parse/render path')
    eq(layout.layoutMath(old.root, { display }), oldL.layoutMath(old.root, { display }), 'public AST layout path')
  }
}
for (let from = 0; from < 65536; from += 7999) {
  const src = String.fromCharCode(...Array.from({ length: Math.min(7999, 65536 - from) }, (_, i) => from + i))
  eq(parse.lex(src), oldP.lex(src), 'every UTF16 code unit, including ECMAScript whitespace and unpaired surrogates')
}
for (const src of ['x+1', '\\frac ab', '\\sum_i^n', '\\sqrt[3]{x}', '\\begin{matrix}a&b\\\\c&d\\end{matrix}']) {
  const node = oldP.parseMath(src).root
  for (const style of ['D', 'T', 'S', 'SS'] as const) for (const variant of [undefined, 'bold', 'italic'] as const) {
    eq(layout.layout(node, { style, variant }), oldL.layout(node, { style, variant }), 'direct style/variant box output')
  }
}
for (const n of [-0, NaN, Infinity, -Infinity, -.00005, -.00005000000000000001, .00004999999999999999, .00005, 1e-300, 1e300, Number.MAX_VALUE]) eq(layout.num(n), oldL.num(n), 'numeric rounding edge')
const bytes = new ArrayBuffer(8), view = new DataView(bytes)
for (let i = 0; i < 2200; i++) {
  view.setUint32(0, Math.floor(rand() * 2 ** 32)); view.setUint32(4, Math.floor(rand() * 2 ** 32))
  const n = view.getFloat64(0)
  eq(layout.num(n), oldL.num(n), 'IEEE input produces exact ECMAScript CSS string')
}
for (const text of ['&<>"\'😀\ud800', '', '\u0000\uffff', 'x'.repeat(10000)]) eq(layout.esc(text), oldL.esc(text), 'escaped text remains lossless')
{
  let reads=0;
  const body=[] as unknown[];
  Object.defineProperty(body,'0',{enumerable:true,get(){reads++;return {k:'text',s:'x'}}});
  const root={k:'row',body} as any;
  const expected=oldL.layoutMath(root), baselineReads=reads;reads=0;
  eq(layout.layoutMath(root),expected,'accessor array retains original rendering');
  eq(reads,baselineReads,'array getters are not read during failed projection');
  let maps=0;const custom=[] as any;
  custom.map=()=>{maps++;throw new Error('must not call custom map')};
  eq(layout.layoutMath({k:'row',body:custom}),oldL.layoutMath({k:'row',body:custom}),'custom array map is ignored as in original iteration');
  eq(maps,0,'projection never calls custom array map');
  let styles=0;const st={get style(){styles++;return 'T' as const}};
  const text={k:'text',s:'x'} as const;
  const oldBox=oldL.layout(text,st);const oldReads=styles;styles=0;
  eq(layout.layout(text,st),oldBox,'style accessor preserves original path');eq(styles,oldReads,'style getter is not read by St spread');
  const projected=bridge.layoutCall(text,{style:'T',op:'type.math.num',value:999} as any,request=>{eq(request.op,'type.math.layout','St cannot override operation');ok(!('value'in request),'unrelated St metadata omitted');return invokeRuntime(request)});
  ok(bridge.decodeBox(projected,true),'known St fields retain normal actual WASM');
  const atom={k:'atom',ch:'x',cls:'ord',variant:'italic'} as any;
  for(const variant of [0,{},'constructor','toString']) {
    const st={style:'T',variant} as any;
    eq(bridge.layoutCall(atom,st),bridge.MATH_UNAVAILABLE,'nonstandard St variant is refused before Rust');
    eq(layout.layout(atom,st),oldL.layout(atom,st),'nonstandard St variant preserves old coercion/prototype behavior');
  }
  for(const alphabet of [0,{},'constructor','toString']) {
    const st={style:'T',alphabet} as any;
    eq(bridge.layoutCall(atom,st),bridge.MATH_UNAVAILABLE,'nonstandard St alphabet is refused before Rust');
    eq(layout.layout(atom,st),oldL.layout(atom,st),'nonstandard St alphabet preserves original behavior');
  }
}

for (const failure of ['missing', 'lost', 'throw', 'bad-parse', 'bad-html'] as const) {
  const invoke: MathInvoke = req => {
    if (failure === 'missing') return null
    const r = invokeRuntime(req)
    if (failure === 'throw') throw new Error('test failure after real execution')
    if (failure === 'bad-parse') return { ok: true, value: { root: null, errors: [] } }
    if (failure === 'bad-html') return { ok: true, value: { html: [65536], h: 0, d: 0, errors: [] } }
    return r ? null : r
  }
  const src = '\\frac{\\alpha_i}{\\sqrt{x}}'
  eq(parse.parseMath(src, invoke), oldP.parseMath(src), `${failure}: whole parse fallback`)
  eq(layout.renderMath(src, { display: true }, invoke), oldL.renderMath(src, { display: true }), `${failure}: whole render fallback`)
}
const excessive = '\\sqrt '.repeat(180) + 'x'
eq(bridge.sourceCall('render', excessive), bridge.MATH_UNAVAILABLE, 'native recursion budget rejects before stack overflow')
eq(layout.renderMath(excessive), oldL.renderMath(excessive), 'rejected request keeps original full rendering')
const alternating = 'x' + "'_a".repeat(2000)
eq(bridge.sourceCall('parse', alternating), bridge.MATH_UNAVAILABLE, 'iterative prime/subscript chain is bounded before creating a deeply nested AST')
eq(parse.parseMath('x'+"'_a".repeat(100)), oldP.parseMath('x'+"'_a".repeat(100)), 'script AST refusal preserves the entire original parser result')
ok(bridge.sourceCall('parse', 'x'+"'_a".repeat(10), false, tracked) !== bridge.MATH_UNAVAILABLE, 'ordinary mixed primes and subscripts still execute Rust')
const runtime = new DocumentRuntime({ docId: 'math-source', text: 'before' })
runtime.commit({ docId: 'math-source', text: 'after' }, true)
eq(runtime.undo({ docId: 'math-source', text: 'after' }), { docId: 'math-source', text: 'before' }, 'same module history remains usable after rejection')
runtime.dispose()
ok(runtimeInfo().backend === 'rust-wasm', 'refusal did not poison or replace the app WASM')
console.log(`type Rust math: ${checks}/${checks} checks passed; ${corpus.size} formulas, ${calls} proven WASM calls`)
