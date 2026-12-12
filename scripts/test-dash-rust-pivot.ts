#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict'
import {registerHooks} from 'node:module'
registerHooks({resolve(specifier,ctx,next){if(specifier.endsWith('.css'))return {url:'data:text/javascript,export default {}',shortCircuit:true};return next(specifier,ctx)}})
const lost=process.argv.includes('--lost-reply')
let fault=false,dropped=0
if(lost){const Native=WebAssembly.Instance;WebAssembly.Instance=new Proxy(Native,{construct(target,args){const instance=Reflect.construct(target,args)as WebAssembly.Instance;const e=instance.exports as unknown as {memory:WebAssembly.Memory;bentoo_dispatch(p:number,n:number):number;bentoo_result_len():number;bentoo_free(p:number,n:number):void};return {exports:{...instance.exports,bentoo_dispatch(p:number,n:number){const req=JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer,p,n)));const out=e.bentoo_dispatch(p,n);if(fault&&req.op?.startsWith('dash.pivot.')){fault=false;dropped++;e.bentoo_free(out,e.bentoo_result_len());throw new Error('lost pivot reply after actual Rust execution')}return out}}}}})}
const native=await import('../dash/src/pivot.ts'),reference=await import('../dash/src/pivot-reference.ts')
const {DocumentRuntime,runtimeInfo,invokeRuntime}=await import('../dash/src/runtime.ts')
import type {TableSheet} from '../dash/src/model.ts'
import type {PivotSpec,PivotResult,PivotOpts} from '../dash/src/pivot.ts'
assert.equal(runtimeInfo().backend,'rust-wasm');assert(runtimeInfo().features.includes('pivot-engine'))
let checks=0
const eq=(got:unknown,want:unknown,label:string)=>{assert.deepEqual(got,want,label);checks++}
function sheet(values:Record<string,unknown[]>,dict=false):TableSheet{
  const entries=Object.entries(values),n=entries[0]?.[1].length??0
  return {id:'table',name:'Source',kind:'table',rids:[[1,n]],columns:entries.map(([id])=>({id,name:id,type:id==='v'?'number':'text'})),data:Object.fromEntries(entries.map(([id,v])=>[id,dict&&id!=='v'?{enc:'dict',dict:v.map(x=>String(x??'')),idx:v.map((_,i)=>i)}:{enc:'raw',v}]))}as TableSheet
}
function result(res:PivotResult){return {spec:res.spec,rowFields:res.rowFields,colFields:res.colFields,values:res.values,header:res.header,columns:res.columns,rows:res.rows,scanned:res.scanned,findings:res.findings,source:{sheetId:res.source.sheetId,rows:res.source.rows,rowPlanes:res.source.rowPlanes.map(p=>[...p.code]),colPlanes:res.source.colPlanes.map(p=>[...p.code])}}}
function compare(s:TableSheet,spec:PivotSpec,opts:PivotOpts={},normal=true){
  const before=native.pivotRuntimeStats().compatibilityCalls
  const got=native.runPivot(s,spec,opts),want=reference.runPivot(s,spec,opts)
  eq(result(got),result(want),'entire pivot result')
  assert.equal(got.spec,spec);for(let i=0;i<got.values.length;i++){assert.equal(got.values[i],want.values[i]);for(const c of got.columns.filter(c=>c.vi===i))assert.equal(c.value,got.values[i])}
  for(let ci=0;ci<got.columns.length;ci++){for(let cj=ci+1;cj<got.columns.length&&got.columns[cj].vi!==0;cj++){assert.equal(got.columns[ci].codes,got.columns[cj].codes);assert.equal(got.columns[ci].path,got.columns[cj].path)}}
  const gaps=got.rows.flatMap(r=>r.cells).filter(c=>!c.rows);for(const c of gaps){assert(Object.isFrozen(c));assert.equal(c,gaps[0])}
  if(normal)assert.equal(native.pivotRuntimeStats().compatibilityCalls,before,'normal complete engine uses actual Rust')
  for(const [ri,ci]of [[0,0],[got.rows.length-1,got.columns.length-1],[-1,0],[999,999]])for(const cap of [0,1,2.5,500,Infinity,NaN,-1])eq(native.drillDown(got,ri,ci,cap),reference.drillDown(want,ri,ci,cap),'drill uses same planes/cap semantics')
  eq(native.defaultPivot(s),reference.defaultPivot(s),'default config')
  const created=native.newPivotSheet('pivot','Report',spec);eq(created,reference.newPivotSheet('pivot','Report',spec),'new pivot');assert.equal(created.pivot,spec)
  return got
}
const aggs=native.AGG_FNS
const mixed=[null,undefined,'',' \t\uFEFF ',0,-0,1,-2,2.5,1000,'9','10','1,200','+0.50','50%','1e3','1 unit',true,false,NaN,Infinity,-Infinity,'North','north','ΟΣ','ος','İ','ß','😀','\uD800','2026-03-04','2026-03-04T09:00','2026-03-04 10:00','9:05','12:30']
for(const dict of [false,true])for(const fn of aggs)for(const blanks of [true,false])compare(sheet({a:mixed,b:mixed.map((_,i)=>['Q2','Q1',null][i%3]),v:mixed},dict),{from:'table',rows:['a'],cols:['b'],values:[{col:'v',fn}],blanks})
let seed=0x457ad;const rand=(n:number)=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed%n}
for(let run=0;run<120;run++){
  const n=rand(35),s=sheet({a:Array.from({length:n},()=>['North','north','South',null,'East'][rand(5)]),b:Array.from({length:n},()=>['Q2','Q1',null][rand(3)]),v:Array.from({length:n},()=>mixed[rand(mixed.length)])},run%2===0)
  const spec:PivotSpec={from:'table',rows:run%3?['a']:[],cols:run%4?['b']:[],values:aggs.filter(()=>rand(3)!==0).map(fn=>({col:'v',fn,custom:{kept:true}})),subtotals:!!rand(2),grandTotals:!!rand(2),blanks:!!rand(2)}
  if(run%5===0)spec.filters=[{col:'b',pred:{op:'isOneOf',values:['Q1',null]}},{col:'v',pred:{op:'topN',n:5}}]
  compare(s,spec,run%7===0?{rows:Array.from({length:n},(_,i)=>i).filter(i=>i%2===0)}:{})
}
compare(sheet({a:['A','B','A'],b:['x','y','z'],v:[1,2,3]}),{from:'table',rows:['a','b'],cols:['a','b'],values:aggs.map(fn=>({col:'v',fn}))},{computed:new Map([['v',[2,3,4]]])})
compare(sheet({a:[],v:[]}),{from:'table',rows:['missing'],cols:['a'],values:[{col:'missing',fn:'sum'},{col:'v',fn:'future' as 'sum'}],filters:[{col:'gone',pred:{op:'notBlank'}}]})
// Nonfinite arithmetic and signed zero are not JSON-null or +0.
compare(sheet({a:['x','x'],v:[Number.MAX_VALUE,Number.MAX_VALUE]}),{from:'table',rows:[],cols:[],values:aggs.map(fn=>({col:'v',fn}))})
compare(sheet({a:['x'],v:[-0]}),{from:'table',rows:[],cols:[],values:[{col:'v',fn:'min'},{col:'v',fn:'max'}]})
// Descriptor preflight must not evaluate getters then repeat their effects.
function accessorRun(engine:typeof native){const log:string[]=[],s=sheet({a:['N','S'],v:[1,2]});for(const id of ['a','v']){const a=(s.data[id] as {enc:'raw';v:unknown[]}).v;for(let i=0;i<2;i++){const val=a[i];Object.defineProperty(a,i,{enumerable:true,get(){log.push(`${id}:${i}`);return val}})}}return {res:result(engine.runPivot(s,{from:'table',rows:['a'],cols:[],values:aggs.map(fn=>({col:'v',fn}))})),log}}
eq(accessorRun(native),accessorRun(reference),'accessors retain exact original repeated bucket read order')
function objectRun(engine:typeof native){const log:string[]=[],value={toString(){log.push('string');return 'x'}},s=sheet({a:[value,value],v:[1,2]});const r=engine.runPivot(s,{from:'table',rows:['a'],cols:[],values:[{col:'v',fn:'sum'}]});assert.equal(r.rows[0].path[0],value);return {res:result(r),log}}
const left=objectRun(native),right=objectRun(reference);eq(left.log,right.log,'custom coercion exact order');eq(left.res.rows.map(r=>r.cells),right.res.rows.map(r=>r.cells),'custom values retain original identity')
function filterGetter(engine:typeof native){const log:number[]=[],s=sheet({a:['N','S'],v:[1,2],f:[1,0]});Object.defineProperty((s.data.f as {v:unknown[]}).v,0,{enumerable:true,get(){log.push(0);return 1}});const r=engine.runPivot(s,{from:'table',rows:['a'],cols:[],values:[{col:'v',fn:'sum'}],filters:[{col:'f',pred:{op:'greater',v:0}}]});return {res:result(r),log}}
eq(filterGetter(native),filterGetter(reference),'filter-only getter also preflighted')
for(const computed of [false,true]){
  const s=sheet({a:['old'],v:[1]}),opts:PivotOpts=computed?{computed:new Map([['a',['derived']]])}:{},spec:PivotSpec={from:'table',rows:['a'],cols:[],values:[{col:'v',fn:'sum'}]}
  const a=native.runPivot(s,spec,opts),b=reference.runPivot(s,spec,opts)
  s.data.a={enc:'raw',v:['replaced']};opts.computed?.set('a',['replacement'])
  eq(a.source.rowPlanes[0].orig(0),b.source.rowPlanes[0].orig(0),'retained plane captures original source/derived array, not a later replacement')
}
{
  const saved=native.AGG_FNS.slice();native.AGG_FNS.splice(0,native.AGG_FNS.length)
  try{compare(sheet({a:['x'],v:[3]}),{from:'table',rows:[],cols:[],values:[{col:'v',fn:'sum'}]})}finally{native.AGG_FNS.push(...saved)}
}
{
  const r=reference.runPivot(sheet({a:['x'],v:[3]}),{from:'table',rows:['a'],cols:[],values:[{col:'v',fn:'sum'}]});let calls=0
  Object.defineProperty(r.source.rowPlanes[0].code,Symbol.iterator,{value:function*(){calls++;yield 99}})
  eq(native.drillDown(r,0,0),reference.drillDown(r,0,0),'custom typed-array iterator is not executed by projection');assert.equal(calls,0)
}
{
  const s=sheet({a:[],v:[]});s.rids=[[1,20001]]
  compare(s,{from:'table',rows:[],cols:[],values:[]},{},false)
}
const live={docId:'pivot-history',n:1},history=new DocumentRuntime(live);history.commit({...live,n:2},true)
const s=sheet({a:['N','S'],v:[1,2]}),spec:PivotSpec={from:'table',rows:['a'],cols:[],values:[{col:'v',fn:'sum'}]}
if(lost){for(const op of ['run','drill','default','new']){fault=true;if(op==='run')compare(s,spec,{},false);else if(op==='drill')native.drillDown(reference.runPivot(s,spec),0,0);else if(op==='default')native.defaultPivot(s);else native.newPivotSheet('pv','PV',spec)}assert.equal(dropped,4)}
assert.equal(invokeRuntime({op:'dash.pivot.run',n:20001}),null)
assert.equal(invokeRuntime({op:'dash.pivot.run',n:0,columns:[{id:'a',name:'A'}],computed:[],spec:{rows:Array(17).fill('a'),cols:[],values:[]},data:{},rows:[],missingFilters:[]}),null)
eq(history.undo({...live,n:2}),live,'same module history after refusal/lost reply');eq(history.redo(live),{...live,n:2},'same module redo');history.dispose()
compare(s,spec)
console.log(`dash Rust pivot: ${checks} differential/identity/access-order/drill/history checks${lost?', four actual executed replies lost and recovered':''}`,native.pivotRuntimeStats())
