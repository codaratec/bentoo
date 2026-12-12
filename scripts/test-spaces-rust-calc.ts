#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Actual independent WASM against the unmodified notes calculator.
import assert from 'node:assert/strict'
import { register } from 'node:module'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
register('./lib/ts-resolve-hooks.mjs', import.meta.url)
const old = await import('../spaces/src/calc-compat.ts')
const calc = await import('../spaces/src/calc.ts')
const bridge = await import('../spaces/src/calc-runtime.ts')
const { invokeRuntime, runtimeInfo, DocumentRuntime } = await import('../spaces/src/runtime.ts')
import type { Val, CalcCtx } from '../spaces/src/calc.ts'
let checks = 0
const eq = (a: unknown, b: unknown, label: string) => { assert.deepStrictEqual(a, b, label); checks++ }
assert.equal(runtimeInfo().backend, 'rust-wasm')
assert.ok(runtimeInfo().features.includes('notes-calculator'))
const before = calc.calcRuntime()
const contexts: CalcCtx[] = [{}, { vars: new Map([['budget', { n: 5000 }], ['x', { n: -0 }], ['temp', { n: 23, u: 'c' }]]), above: [120, 45, 350], today: '2026-03-08' }, { vars: new Map([['nan', { n: NaN }], ['infinity', { n: Infinity }]]), above: [], today: '2011-12-30' }]
const fixtures = ['2+2', '340 + 15%', '0.1+0.2', '2^10', '-0', '0^0', '(-1)^0.5', '1 / 0%', '1 / (0^-1)', '20% of 340', '100% of (2 kg+300 g)', '9:30 + 45 min', '9:30 - 17:00', '24.1:59.5', '23:50 + 20 min', '-1:00', 'today + 1 week', '2026-03-08 + 12 h', '0000-01-01', '0099-01-01', '0100-01-01', '1900-02-29', '2000-02-29', '2026-13-01', '2011-12-30', 'sum above', 'total of', 'budget * 0.3', 'temp in f', 'nan + 3', 'infinity^-1', '1,250 + 1_250', '.5 * 3', '1,,2', '1_._2', '2^3^2', 'meet at 3', '', '1\n+2', '\u00851', '\ufeff2 + 2 =\u2028', '1'.repeat(201), '('.repeat(98)+'1'+')'.repeat(98), '-'.repeat(199)+'1']
const units = ['mm','centimetre','metres','kilometers','inch','feet','yards','mi','mg','gram','kg','tonnes','ounces','lbs','byte','KiB','MB','gb','tib','ms','secs','min','hrs','d','weeks','celsius','fahrenheit','kelvin','unknown']
for (const ctx of contexts) for (const s of fixtures) {
  eq(calc.evaluate(s, ctx), old.evaluate(s, ctx), `evaluate ${JSON.stringify(s)} TZ=${process.env.TZ}`)
  eq(calc.definition(s, ctx), old.definition(s, ctx), 'definition refuses expressions')
  eq(calc.asksForAnswer(s), old.asksForAnswer(s), 'trailing answer opt-in')
  for (const locale of ['en-GB', 'zh-CN', 'pt-BR', 'ar-EG']) eq(calc.answer(s+' =', ctx, locale), old.answer(s+' =', ctx, locale), `answer/Intl ${s}/${locale}`)
}
for (const u of units) for (const v of units) for (const operator of [' in ', ' + ', ' / ']) {
  const s = `2 ${u}${operator}${operator === ' in ' ? '' : '3 '}${v}`
  eq(calc.evaluate(s), old.evaluate(s), s)
}
let seed = 134322
const rand = () => { seed = (Math.imul(seed,1664525)+1013904223)>>>0; return seed/2**32 }
const atom = () => [String(Math.floor(rand()*200)-100), 'budget', 'sum above', '1.25 kg', '20%', '9:30', 'today', '(3+5)', '2^0.2'][Math.floor(rand()*9)]
for (let i = 0; i < 2000; i++) {
  const s = atom()+['+','-','*','/','^'][Math.floor(rand()*5)]+atom()
  const ctx = contexts[1]
  eq(calc.evaluate(s,ctx),old.evaluate(s,ctx),`generated raw Val ${s}`)
}
for (const n of [-0, 0, 1e-11, 1e-9, 0.1234567891234, 99.99999999999, 100, 1e20, 1e100, Infinity, -Infinity, NaN, -0.5, -1.5, -60.5, 8.64e15/86400000, 8.64e15/86400000+1]) {
  for (const extra of [{}, {u:'%'}, {u:'c'}, {u:'constructor'}, {u:undefined}, {date:true}, {clock:true}]) for (const locale of ['en-GB','de-DE','zh-CN']) {
    const v = {n,...extra} as Val
    eq(calc.format(v,locale),old.format(v,locale),`format ${String(n)}/${JSON.stringify(extra)}/${locale}`)
  }
}
for (const name of ['budget','a b','_','x_10',' a ','x'.repeat(31),'x'.repeat(32),'m','today','sum','constructor','__proto__']) for (const whitespace of [' ','\t','\n','\r\n','\u2028','\u00a0']) {
  const s = `${whitespace}${name} =${whitespace} 5\n`
  eq(calc.definition(s, contexts[1]),old.definition(s, contexts[1]),`definition lexical boundary ${JSON.stringify(s)}`)
}
const lines = ['budget = 5000','budget * 0.3 =','120','','45','350','sum above =','heading','7','2 kg','temp = 23 c','temp in f =','today + 1 week =','budget = 6000','budget * 0.3 =']
for (let count=0;count<lines.length;count++) {
  const ctx=calc.freshContext(), ref=old.freshContext(), vars=ctx.vars, above=ctx.above
  for(const s of lines.slice(0,count+1)){ calc.feed(ctx,s);old.feed(ref,s); eq(ctx,ref,'incremental context');eq(ctx.vars,vars,'map identity');eq(ctx.above,above,'run identity') }
  const records=lines.map((text,i)=>({id:String(i),text}))
  eq(calc.pageContext(records,String(count)),old.pageContext(records,String(count)),'Rust reading-order context')
}
const normal = calc.calcRuntime()
eq(normal.compatibility,before.compatibility,'ordinary numeric/unit/date/format/context cases all execute Rust')
assert.ok(normal.rust-before.rust>5000)
for (const phase of [0,1,2,3]) {
  let calls=0
  const invoke: import('../spaces/src/calc-runtime.ts').CalcInvoke = r => { const v=invokeRuntime(r);return calls++===phase ? null : v }
  eq(bridge.calcRequest('answer',{source:'2^10 =',locale:'en-GB'},invoke),bridge.CALC_UNAVAILABLE,'lost reply has explicit whole-operation recovery')
  eq(calc.answer('2^10 =',{},'en-GB'),'1,024','same instance after failed reply')
}
eq(bridge.calcRequest('evaluate',{source:'2+2',ctx:{above:Array(4097).fill(1)}}),bridge.CALC_UNAVAILABLE,'context budget before projection')
eq(bridge.calcRequest('page',{lines:Array.from({length:513},(_,i)=>({id:String(i),text:'3'}))}),bridge.CALC_UNAVAILABLE,'page budget')
eq(bridge.calcRequest('evaluate',{source:'3',ctx:{vars:new Map(Array.from({length:10},(_,i)=>[String(i),{n:1,u:'x'.repeat(65536)}]))}}),bridge.CALC_UNAVAILABLE,'cumulative context string budget before JSON allocation')
const getterCtx={get above(){throw new Error('projection must not call accessor')}}
eq(bridge.calcRequest('evaluate',{source:'2+2',ctx:getterCtx}),bridge.CALC_UNAVAILABLE,'accessors rejected without execution')
let inheritedReads=0
Object.defineProperty(Object.prototype,'above',{configurable:true,get(){inheritedReads++;return [5]}})
try {
  eq(bridge.calcRequest('evaluate',{source:'sum above',ctx:{}}),bridge.CALC_UNAVAILABLE,'inherited accessor rejected before projection')
  eq(inheritedReads,0,'preflight never reads inherited accessor')
  eq(calc.evaluate('sum above',{}),{n:5},'whole original operation handles inherited context')
  eq(inheritedReads,1,'compatibility reads inherited context once')
}finally{delete (Object.prototype as {above?:unknown}).above}
eq(calc.evaluate('sum above',{above:Array(2)}),old.evaluate('sum above',{above:Array(2)}),'sparse figure runs retain original reduce semantics')
for(const [key,value] of [['n',5],['u','kg'],['date',true],['clock',true]] as const){
  const v:Val={n:5};Object.defineProperty(v,key,{value,enumerable:false})
  const ctx={vars:new Map([['x',v]])}
  for(const s of ['x','x+1','-x'])eq(calc.evaluate(s,ctx),old.evaluate(s,ctx),'nonenumerable values preserve original object spread')
  eq(calc.format(v,'en-GB'),old.format(v,'en-GB'),'nonenumerable fields in direct formatting')
}
for(const s of ['x','2+2']){
  const capture=(f:()=>unknown)=>{try{return{value:f()}}catch(e){return{error:(e as Error).name}}}
  eq(capture(()=>calc.evaluate(s,null as never)),capture(()=>old.evaluate(s,null as never)),'explicit null context keeps old default-parameter semantics')
  eq(capture(()=>calc.definition('a='+s,null as never)),capture(()=>old.definition('a='+s,null as never)),'null definition context')
  eq(capture(()=>calc.answer(s+' =',null as never)),capture(()=>old.answer(s+' =',null as never)),'null answer context')
}
assert.throws(()=>calc.evaluate(undefined as never),TypeError);assert.throws(()=>old.evaluate(undefined as never),TypeError);checks++
assert.throws(()=>calc.feed(calc.freshContext(),undefined as never),TypeError);assert.throws(()=>old.feed(old.freshContext(),undefined as never),TypeError);checks++
eq(calc.asksForAnswer(undefined as never),old.asksForAnswer(undefined as never),'missing opt-in string keeps original coercion')
eq(calc.definition(undefined as never),old.definition(undefined as never),'missing definition keeps original coercion')
const pageReads:string[]=[]
const iterable={get length(){pageReads.push('length');return 0},*[Symbol.iterator](){pageReads.push('iter');yield{id:'a',text:'3'}}}
const pageActual=calc.pageContext(iterable as never,''),actualReads=pageReads.splice(0)
eq(pageActual,old.pageContext(iterable as never,''),'legacy iterable page context')
eq(actualReads,pageReads,'non-array page preflight never reads length')
for(const val of [{n:-0,u:''},{n:2,u:undefined,date:false,clock:false},{n:5,u:'unknown'}])for(const s of ['x','x+0','x*2','x^2']){
  const ctx={vars:new Map([['x',val]])};eq(calc.evaluate(s,ctx),old.evaluate(s,ctx),'optional flags, empty units and signed zero')
}
for(const s of ['3% in m','x in m','x+y']){
  const ctx={vars:new Map([['x',{n:1,u:'unknown'}],['y',{n:2,u:'unknown'}]])}
  assert.throws(()=>old.evaluate(s,ctx),TypeError);assert.throws(()=>calc.evaluate(s,ctx),TypeError);checks++
}
const saved={docId:'notes-identity',title:'safe',pages:[]};const doc=new DocumentRuntime(saved)
const edited=doc.replace({...saved,title:'edited'});eq(doc.undo(edited),saved,'refused calculations cannot poison history');eq(doc.redo(saved),edited,'redo on same native instance');doc.dispose()
console.log(`spaces notes calculator: ${checks} exact differential assertions; ${normal.rust-before.rust} Rust operations, 0 compatibility (TZ=${process.env.TZ??Intl.DateTimeFormat().resolvedOptions().timeZone})`)
if (!process.env.BENTOO_CALC_TZ_CHILD) for (const zone of ['UTC','America/Los_Angeles','Pacific/Apia','Europe/Berlin','Asia/Kathmandu']) {
  const child=spawnSync(process.execPath,[fileURLToPath(import.meta.url)],{stdio:'inherit',env:{...process.env,TZ:zone,BENTOO_CALC_TZ_CHILD:'1'}})
  assert.equal(child.status,0,`exact local-calendar calculator parity in ${zone}`)
}
