#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Real embedded app WASM versus the preserved evaluator, including its public
// parser/recalc boundary. Normal formulas may not silently use compatibility.
import assert from 'node:assert/strict'
import * as rust from '../dash/src/formula.ts'
import * as reference from '../dash/src/formula-reference.ts'
import { runtimeInfo, invokeRuntime, DocumentRuntime } from '../dash/src/runtime.ts'
import { WASM_BASE64 } from '../dash/src/runtime-bytes.generated.ts'
import type { Cell, Vec, EvalCtx, Shaped } from '../dash/src/formula.ts'
import type { TableSheet } from '../dash/src/model.ts'

assert.equal(runtimeInfo().backend, 'rust-wasm')
assert.equal(runtimeInfo().app, 'dash')
assert(runtimeInfo().features.includes('formula-engine'))
assert.deepEqual(rust.FUNCTIONS, reference.FUNCTIONS)
let checks = 0, failures = 0
const findings: unknown[] = []
function same(a: unknown, b: unknown): boolean {
  if (a instanceof reference.FormulaError || b instanceof reference.FormulaError) return a instanceof reference.FormulaError && b instanceof reference.FormulaError && a.code === b.code && a.why === b.why
  if (typeof a === 'number' && typeof b === 'number') return Object.is(a, b) || (a !== 0 && b !== 0 && Number.isFinite(a) && Number.isFinite(b) && Math.abs(a - b) <= 1e-12 * Math.max(1, Math.abs(a), Math.abs(b)))
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && Object.keys(a).join(',') === Object.keys(b).join(',') && Object.keys(a).every(k => same((a as unknown as Record<string, unknown>)[k], (b as unknown as Record<string, unknown>)[k]))
  if (a && b && typeof a === 'object' && typeof b === 'object') return Object.keys(a).join(',') === Object.keys(b).join(',') && Object.keys(a).every(k => same((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]))
  return Object.is(a, b)
}
function eq(got: unknown, expected: unknown, label: string) {
  checks++
  if (!same(got, expected)) { failures++; if (findings.length < 30) findings.push({ label, got, expected }) }
}
const now = '2026-11-07T02:30:00.000Z'
const ctx = (cols: Array<[string, Vec]> = [], n = 1): EvalCtx => ({ cols: new Map(cols), n, now })
function compare(source: string, context = ctx(), normal = true) {
  const before = rust.formulaRuntimeStats()
  const expected = reference.evaluate(source, context)
  const got = rust.evaluate(source, context)
  eq(got, expected, source)
  if (normal) assert.equal(rust.formulaRuntimeStats().compatibilityCalls, before.compatibilityCalls, `${source} must execute in real WASM: ${rust.formulaRuntimeStats().reason}`)
}
let seed = 0x601d
const pick = (n: number) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % n }
const values: Cell[] = [null, 0, -0, 1, -1, 2, 2.5, -2.5, 12, 99, -99, 0.49999999999999994, 3.14, true, false, '', 'abc', '1,234.50', '12%', '2026-03-04', '2024-02-29', '14:30', '2:30 p.m.', 'ß İ Σ ς K ſ', '😀x', ' a\t b\uFEFFc ', '(~?*)', NaN, Infinity, -Infinity, new rust.FormulaError('#REF!', 'source failure')]
const aggregate = new Set(['VAR','VARP','STDEVP','COUNTUNIQUE','MODE','SUM','AVERAGE','AVG','MIN','MAX','COUNT','COUNTA','COUNTBLANK','MEDIAN','STDEV','PRODUCT'])
const special = new Set(['SUMIF','COUNTIF','AVERAGEIF','SUMIFS','COUNTIFS','AVERAGEIFS','MINIFS','MAXIFS','XLOOKUP','XMATCH','VLOOKUP','HLOOKUP','INDEX','MATCH','LOOKUP','FILTER','UNIQUE','SORT','SUBTOTAL','TRANSPOSE','TODAY','NOW','NETWORKDAYS','WORKDAY'])
for (const name of rust.FUNCTIONS) {
  const canonical = rust.canonicalFunctionName(name)
  eq(canonical, reference.canonicalFunctionName(name), 'canonical ' + name)
  if (special.has(canonical)) continue
  for (let iteration = 0; iteration < 50; iteration++) {
    const args = Array.from({ length: pick(6) }, () => values[pick(values.length)])
    if (canonical === 'REPT') { args[0] = args[0] ?? 'x'; args[1] = pick(8) - 2 }
    if (canonical === 'TEXT') { args[0] = args[0] ?? 1234.5; args[1] = ['0.00','dd mmm yyyy','h:mm','"hello"'][pick(4)] }
    if (aggregate.has(canonical)) {
      compare(`${name}(Input)`, ctx([['Input', args]]), !(canonical === 'MEDIAN' && args.some(value => typeof value === 'number' && Number.isNaN(value))))
      continue
    }
    const refs = args.map((_, i) => 'Arg' + i)
    compare(`${name}(${refs.join(',')})`, ctx(refs.map((key, i) => [key, [args[i]]])), !(['PERCENTILE','QUARTILE','RANK','LARGE','SMALL'].includes(canonical) && args.some(value => typeof value === 'number' && Number.isNaN(value))))
  }
}
for (const source of ['SUM(1,"5",TRUE)','SUM(1,"abc")','SUM()','COUNT("abc",TRUE,1)','SUM(-0)','1.2.3','2^3^2','2^50%','-2^2','10%%','IFERROR(#DIV/0!,42)','_xlfn._xlws.SUM(1,2)','"A!B"&"😀"','[Σ value]+1','Missing+1','Jan!A1',"'Q3 pipeline'!Total",'#REF!','1+','SUM(','(1+2','1 2','1e3','"escaped""quote"']) compare(source, ctx([['Σ value', [1,2]]], 2))
for (const left of values) for (const op of ['+','-','*','/','^','&','=','<>','<','>','<=','>=']) {
  const right = values[pick(values.length)]
  compare(`Left${op}Right`, ctx([['Left',[left]],['Right',[right]]]))
}
for(const criterion of ['>0xF','=0b11','<0o12','>1 \nx','<\uFEFF12'])for(const fn of ['SUMIF','COUNTIF','AVERAGEIF'])compare(`${fn}(Values,${JSON.stringify(criterion)})`,ctx([['Values',[0,1,2,10,16,'3','20','10']]]))
for (const vector of [[1,2,3,4,5,6], ['a','B','a','b','a','B'], [true,false,true,false,true,false]] as Vec[]) {
  const grid = Object.assign(vector.slice(), { __cols: 2, __hidden: [false,true,false,false,true,false] })
  const contexts = ctx([['Grid',grid],['Mask',[true,false,true]],['Keys',[30,10,20]],['Labels',['thirty','ten','twenty']]], 3)
  for (const source of ['Grid','Grid*2','-Grid','IF(TRUE,Grid,0)','TRANSPOSE(Grid)','UNIQUE(Grid)','UNIQUE(Grid,TRUE)','SORT(Grid)','SORT(Grid,2,-1)','FILTER(Grid,Mask)','SUBTOTAL(109,Grid)','SUBTOTAL(103,Grid)','XLOOKUP(10,Keys,Labels)','XMATCH(20,Keys)','INDEX(Grid,2,2)','VLOOKUP(3,Grid,2)','HLOOKUP(1,Grid,2)','LOOKUP(20,Keys,Labels)','SUMIF(Grid,">1")','COUNTIFS(Grid,">1",Grid,"<5")']) compare(source, contexts)
}
const text = ctx([['Text',['😀x','ΟΣ','ß','İ','\uD800','\uDC00']]], 6)
for (const source of ['LEN(Text)','LEFT(Text,1)','RIGHT(Text,1)','MID(Text,2,1)','LOWER(Text)','UPPER(Text)','CONCAT(LEFT(Text,1),RIGHT(Text,1))','SEARCH("?",Text)','SEARCH("??",Text)','FIND("x",Text)']) compare(source, text)
compare('TEXTJOIN(LEFT(A,1),FALSE(),"x","y")',ctx([['A',['😀']]]))
for(const source of ['LEFT(A,1)+1','VALUE(LEFT(A,1))','DATEVALUE(LEFT(A,1))','YEAR(LEFT(A,1))'])compare(source,ctx([['A',['😀']]]),false)
for(const n of [Infinity,-Infinity,NaN,-0,0])for(const b of [-1,1,-0,0])compare('Base^Exponent',ctx([['Base',[b]],['Exponent',[n]]]))
for (let iteration = 0; iteration < 300; iteration++) {
  const a = values[pick(values.length)], b = values[pick(values.length)]
  compare(`IFERROR(ROUND(A*B,2),SUM(A,B))`, ctx([['A',[a]],['B',[b]]]))
}
const fragments = ['', ' ', 'A', '1', '1.2.3', '+', '-', '*', '/', '%', '(', ')', ',', '"x"', '"open', '[A]', '[open', '???', '#N/A', '😀', 'SUM', 'NOPE', '=']
for (let iteration = 0; iteration < 1000; iteration++) {
  const source = Array.from({ length: pick(8) }, () => fragments[pick(fragments.length)]).join(' ')
  eq(rust.dependencies(source), reference.dependencies(source), 'dependencies ' + source)
  eq(rust.syntaxProblem(source), reference.syntaxProblem(source), 'syntaxProblem ' + source)
  eq(rust.formulaSyntax(source), reference.formulaSyntax(source), 'formulaSyntax ' + source)
}
const sheet = {
  kind: 'table', id: 'table', name: 'Table', rids: [[1, 3]], columns: [
    { id:'net',name:'Net',type:'number',formula:'Gross-Discount' },
    { id:'a',name:'A',type:'number',formula:'B+1' },
    { id:'b',name:'B',type:'number',formula:'A+1' },
    { id:'gross',name:'Gross',type:'number',formula:'Price*Quantity' },
    { id:'price',name:'Price',type:'number' },{ id:'quantity',name:'Quantity',type:'number' },{ id:'discount',name:'Discount',type:'number' },
  ], data: { price:[2,3,4],quantity:[4,5,6],discount:[1,0,2] },
} as unknown as TableSheet
const before = JSON.stringify(sheet)
const actual = rust.recalc(sheet, now), expected = reference.recalc(sheet, now)
eq([...actual.values], [...expected.values], 'column recalculation values')
eq(actual.order, expected.order, 'column recalculation order')
eq(actual.cycles, expected.cycles, 'column cycle report')
assert.equal(JSON.stringify(sheet), before, 'recalculation never mutates its source')
// Exercise resource refusals through the exact live WASM instance that owns
// document history. A stack trap can otherwise poison its allocator/history.
const live = { docId: 'formula-history', value: 1 }
const history = new DocumentRuntime(live)
history.commit({ ...live, value: 2 }, true)
const deep = '1^'.repeat(32767) + '1'
for(const op of ['evaluate','dependencies','syntaxProblem','formulaSyntax']) {
  const reply = invokeRuntime({ op: `dash.formula.${op}`, source: deep, n: 1, cols: [] })
  assert.equal(reply, null, 'the host refuses an over-budget native request without trapping'); checks++
}
assert.equal(history.undo({ ...live, value: 2 })?.value, 1)
assert.equal(history.redo(live)?.value, 2)
assert.equal(history.profile.backend, 'rust-wasm')
history.dispose()
compare('2+3')
const repeated = ctx([['A',Array(4096).fill(1)]])
const used = rust.formulaRuntimeStats().compatibilityCalls
compare(`SUMPRODUCT(${Array(100).fill('A').join(',')})`,repeated,false)
assert.equal(rust.formulaRuntimeStats().compatibilityCalls,used+1,'cumulative vector copies refuse before mutation')
const graph = invokeRuntime({ op:'dash.formula.recalc', n:0, columns:Array.from({length:1001},(_,i)=>({id:`id${i}`,name:`name${i}`,formula:'1'})) })
assert.equal(graph,null,'an empty-row graph is still bounded')
checks++
// Observe refused replies directly too: invokeRuntime deliberately turns a
// native ok:false into null for application compatibility. This second test
// instance contains only the very same app WASM, with no external imports.
const abi = new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(WASM_BASE64,'base64')),{}).exports as unknown as {
  memory:WebAssembly.Memory;bentoo_alloc(n:number):number;bentoo_dispatch(p:number,n:number):number;bentoo_result_len():number;bentoo_free(p:number,n:number):void
}
function raw(request:Record<string,unknown>):Record<string,any>{
  const bytes=new TextEncoder().encode(JSON.stringify(request));const input=abi.bentoo_alloc(bytes.length);assert(input)
  new Uint8Array(abi.memory.buffer,input,bytes.length).set(bytes)
  let output=0,length=0
  try{output=abi.bentoo_dispatch(input,bytes.length);length=abi.bentoo_result_len();return JSON.parse(new TextDecoder().decode(new Uint8Array(abi.memory.buffer,output,length)))}
  finally{abi.bentoo_free(input,bytes.length);if(length)abi.bentoo_free(output,length)}
}
const handle=raw({op:'create',doc:live}).handle
assert.equal(raw({op:'commit',handle,doc:{...live,value:2},checkpoint:true}).ok,true)
for(const op of ['evaluate','dependencies','syntaxProblem','formulaSyntax'])assert.equal(raw({op:`dash.formula.${op}`,source:deep,n:1,cols:[]}).error?.code,'formula_compat')
const largeFormula=raw({op:'dash.formula.recalc',n:1,columns:[{id:'a',name:'A',formula:'1+'.repeat(40000)}]})
assert.equal(largeFormula.error?.code,'formula_compat')
const textRequest={op:'dash.formula.evaluate',source:'TEXT(1,"0")',n:2000,cols:[]}
const pending=raw(textRequest).requests[0]
const refusedText=raw({...textRequest,host:{[pending.id]:{$hostError:'x'.repeat(2048)}}})
assert(refusedText.requests?.some((request:{kind:string})=>request.kind==='compatibility'),'diagnostics obey the same cumulative output budget')
assert.equal(raw({op:'undo',handle}).doc.value,1)
assert.equal(raw({op:'redo',handle}).doc.value,2)
assert.equal(raw({op:'dash.formula.evaluate',source:'2+3',n:1,cols:[]}).result.values[0],5)
checks+=10
const sparse:Vec = new Array(3);sparse[1]=2
const sparseCalls=rust.formulaRuntimeStats().compatibilityCalls
assert.equal(rust.evaluate('Hole',ctx([['Hole',sparse]],3)),sparse)
assert.equal(0 in sparse,false);assert.equal(2 in sparse,false)
assert.equal(rust.formulaRuntimeStats().compatibilityCalls,sparseCalls+1)
checks++
compare('2+3')
assert(rust.formulaRuntimeStats().rustCalls > 5000)
console.dir({ checks, failures, findings, stats: rust.formulaRuntimeStats() }, { depth: 10 })
assert.equal(failures, 0, 'real WASM preserves original formula semantics')
console.log(`dash Rust formula: ${checks} differential checks passed`)

// Optional real built-shell check, using trusted editing events. Build/test
// tooling may use Node; neither the deployed app nor its formulas require it.
if (process.argv.includes('--browser')) {
  const { chromium } = await import(process.env.PLAYWRIGHT_MODULE ?? 'playwright')
  const { mkdir, writeFile } = await import('node:fs/promises')
  const { fileURLToPath } = await import('node:url')
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
  try {
    const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, locale: 'en-US' })
    await context.route(/^https?:/, (route:any) => route.abort())
    await context.addInitScript(() => {
      const state = window as unknown as { __formulaModules:number[] }
      state.__formulaModules=[]
      WebAssembly.Module = new Proxy(WebAssembly.Module,{construct(target,args){state.__formulaModules.push(args[0].byteLength);return Reflect.construct(target,args)}})
    })
    const page = await context.newPage(), errors:string[]=[]
    page.on('pageerror',(error:Error)=>errors.push(error.message))
    await page.goto(new URL('../dash/dist-single/bentoo_dash.bento.html',import.meta.url).href)
    await page.waitForFunction(()=>!!(window as any).bentoo?.formulaRuntime&&!!document.querySelector('.dg-cell'))
    const initial=await page.evaluate(()=>({id:(window as any).bentoo.doc.docId,stats:(window as any).bentoo.formulaRuntime(),modules:(window as any).__formulaModules,runtime:(window as any).bentoo.runtime}))
    assert.equal(initial.runtime.backend,'rust-wasm');assert.deepEqual(initial.modules,[Buffer.from(WASM_BASE64,'base64').length])
    await page.locator('.dx-tab').filter({hasText:'Scratch'}).first().click()
    const cell=(row:number,col:number)=>page.locator(`.dg-row[data-row="${row}"] .dg-cell:not(.dg-gutter)`).nth(col)
    await cell(12,6).click()
    for(const text of ['10','$5','15%','=SUM(G13:G15)','=G13+G14','=COUNT(G13:G15)','=G13*G15']){await page.keyboard.type(text);await page.keyboard.press('Enter')}
    await page.waitForFunction(()=>document.querySelector('.dg-row[data-row="15"] .dg-cell[data-c="6"]')?.textContent?.trim()==='15.15'||[...document.querySelectorAll('.dg-row[data-row="15"] .dg-cell:not(.dg-gutter)')][6]?.textContent?.trim()==='15.15')
    assert.equal((await cell(15,6).textContent()).trim(),'15.15')
    assert.equal((await cell(16,6).textContent()).trim(),'15')
    assert.equal((await cell(17,6).textContent()).trim(),'3')
    assert.match((await cell(18,6).textContent()).trim(),/^1\.50?$/)
    const modifier=await page.evaluate(()=>/Mac/.test(navigator.platform))?'Meta':'Control'
    await page.keyboard.press(modifier+'+z')
    await page.waitForFunction(()=>!(window as any).bentoo.doc.sheets.find((sheet:any)=>sheet.name==='Scratch').cells.G19?.f)
    await page.keyboard.press(modifier+'+Shift+z')
    await page.waitForFunction(()=>(window as any).bentoo.doc.sheets.find((sheet:any)=>sheet.name==='Scratch').cells.G19?.f==='=G13*G15')
    const after=await page.evaluate(()=>(window as any).bentoo.formulaRuntime())
    assert(after.rustCalls>initial.stats.rustCalls+7,'trusted formula edits must increase actual WASM calls')
    assert.equal(after.compatibilityCalls,0,'ordinary UI formulas stay native')
    const directory=new URL('./.cache/formula-ui/',import.meta.url);await mkdir(directory,{recursive:true})
    const saved=new URL('saved.bento.html',directory)
    await writeFile(saved,await page.evaluate(()=>(window as any).bentoo.serialize()))
    await page.screenshot({path:fileURLToPath(new URL('grid.png',directory)),fullPage:true})
    const reopened=await context.newPage();reopened.on('pageerror',(error:Error)=>errors.push(error.message))
    await reopened.goto(saved.href);await reopened.waitForFunction(()=>!!(window as any).bentoo?.formulaRuntime&&!!document.querySelector('.dg-cell'))
    await reopened.locator('.dx-tab').filter({hasText:'Scratch'}).first().click()
    assert.equal((await reopened.locator('.dg-row[data-row="15"] .dg-cell:not(.dg-gutter)').nth(6).textContent()).trim(),'15.15')
    const loaded=await reopened.evaluate(()=>({id:(window as any).bentoo.doc.docId,stats:(window as any).bentoo.formulaRuntime(),modules:(window as any).__formulaModules}))
    assert.equal(loaded.id,initial.id);assert(loaded.stats.rustCalls>1);assert.equal(loaded.stats.compatibilityCalls,0);assert.deepEqual(loaded.modules,initial.modules)
    assert.deepEqual(errors,[])
    console.log('dash Rust formula browser: trusted currency/percent input, aggregate/arithmetic, undo/redo, own WASM, offline save/reopen passed',after)
  } finally { await browser.close() }
}
