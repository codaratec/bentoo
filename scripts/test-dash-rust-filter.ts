#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import type { Get, Predicate, ColumnFilter, DistinctOpts } from '../dash/src/filter-reference.ts'

const lost=process.argv.includes('--lost-reply')
let fault:'filter'|'rank'|'sort'|'distinct'|null=null,dropped=0
if(lost){
  const Native=WebAssembly.Instance
  WebAssembly.Instance=new Proxy(Native,{construct(target,args){
    const instance=Reflect.construct(target,args)as WebAssembly.Instance
    const exports=instance.exports as unknown as {memory:WebAssembly.Memory;bentoo_dispatch(p:number,n:number):number;bentoo_result_len():number;bentoo_free(p:number,n:number):void}
    const api={...instance.exports,bentoo_dispatch(p:number,n:number){
      const req=JSON.parse(new TextDecoder().decode(new Uint8Array(exports.memory.buffer,p,n)))
      const result=exports.bentoo_dispatch(p,n)
      if((fault&&fault!=='distinct'&&req.op==='dash.filter.'+fault)||(fault==='distinct'&&req.op==='dash.filter.distinct'&&req.inputs?.some((v:object)=>Object.hasOwn(v,'display')))){
        fault=null;dropped++;exports.bentoo_free(result,exports.bentoo_result_len());throw new Error('injected lost response after real Rust execution')
      }
      return result
    }}
    return {exports:api}
  }})
}
const rust=await import('../dash/src/filter.ts')
const reference=await import('../dash/src/filter-reference.ts')
const {runtimeInfo,DocumentRuntime}=await import('../dash/src/runtime.ts')
assert.equal(runtimeInfo().backend,'rust-wasm');assert(runtimeInfo().features.includes('filter-engine'))
let checks=0
const eq=(a:unknown,b:unknown,label:string)=>{assert.deepEqual(a,b,label);checks++}
const over=(columns:Record<string,unknown[]>,log:unknown[]):Get=>(col,row)=>{log.push(['get',col,row]);return columns[col]?.[row]}
function orderCase(columns:Record<string,unknown[]>,rows:number,filters:ColumnFilter[],sorts:Array<{col:string;dir:'asc'|'desc'}>,normal=false){
  const a:unknown[]=[],b:unknown[]=[];const before=rust.filterRuntimeStats().compatibilityCalls
  eq(rust.buildOrder(rows,over(columns,a),filters,sorts),reference.buildOrder(rows,over(columns,b),filters,sorts),'order result')
  eq(a,b,'exact get column/row order')
  if(normal)assert.equal(rust.filterRuntimeStats().compatibilityCalls,before,'normal order executes in Rust')
}
function distinctCase(values:unknown[],cap:number,opts:DistinctOpts={},normal=false){
  const a:unknown[]=[],b:unknown[]=[];const before=rust.filterRuntimeStats().compatibilityCalls
  const options=(log:unknown[])=>({...opts,...(opts.display?{display:(v:unknown)=>{log.push(['display',v]);return opts.display!(v)}}:{})})
  const got=rust.distinctValues(over({A:values},a),'A',values.length,cap,options(a))
  const want=reference.distinctValues(over({A:values},b),'A',values.length,cap,options(b))
  eq(got,want,'distinct result');eq(a,b,'exact get/display interleaving')
  for(let i=0;i<got.values.length;i++)assert(Object.is(got.values[i],want.values[i]),'first original value identity')
  if(normal)assert.equal(rust.filterRuntimeStats().compatibilityCalls,before,'normal distinct executes in Rust')
}
if(lost){
  const live={docId:'filter-history',value:1},history=new DocumentRuntime(live)
  history.commit({...live,value:2},true)
  fault='filter'
  orderCase({A:[1,5,2,8],B:['b','a','c','a'],C:[10,40,20,30]},4,[{col:'A',pred:{op:'greater',v:1}},{col:'C',pred:{op:'topN',n:2}}],[{col:'B',dir:'asc'}])
  assert.equal(dropped,1)
  function mutatingOrder(engine:typeof rust){
    const log:unknown[]=[],plain={op:'greater',v:1}as Predicate,rank={op:'topN',n:2}as Predicate
    const filters:ColumnFilter[]=[{col:'A',pred:plain},{col:'C',pred:rank}]
    const get:Get=(col,row)=>{log.push(['get',col,row]);if(col==='C'&&row===0)(plain as {v:unknown}).v=999;if(col==='D'&&row===0)(rank as {n:number}).n=0;return ({A:[1,5,2,8],C:[10,40,20,30],D:['b','a','c','a']}as Record<string,unknown[]>)[col][row]}
    return {result:engine.buildOrder(4,get,filters,[{col:'D',dir:'asc'}]),log}
  }
  for(const mode of ['rank','sort']as const){fault=mode;eq(mutatingOrder(rust),mutatingOrder(reference),`lost ${mode} keeps already-completed stage results`)}
  function displayRun(engine:typeof rust){
    const log:unknown[]=[],opts:DistinctOpts={match:'shown'}
    opts.display=(v:unknown)=>{log.push(['display',v]);opts.display=undefined;return `shown ${v}`}
    return {result:engine.distinctValues(over({A:['a','b','c']},log),'A',3,2,opts),log}
  }
  fault='distinct';const actual=displayRun(rust);eq(actual,displayRun(reference),'lost acknowledged display result is not called twice')
  assert.equal(dropped,4)
  eq(history.undo({...live,value:2}),live,'history remains intact after both lost replies')
  eq(history.redo(live),{...live,value:2},'same WASM still owns redo')
  history.dispose();eq(rust.compare('9','10'),-1,'same instance still evaluates')
  console.log(`dash Rust filter lost reply: ${checks} checks, real WASM executed four dropped replies; callbacks/history recovered`)
}else{
  const values:unknown[]=[null,undefined,'',' \t\uFEFF ',0,-0,1,-2,2.5,1000,'9','10','1,200','+0.50','50%','1e3','1 unit',true,false,NaN,Infinity,-Infinity,'North','north','ΟΣ','ος','İ','ß','😀','\uD800','2026-03-04','2026-03-04T09:00','2026-03-04 10:00','9:05','12:30']
  const preds:Predicate[]=[{op:'isBlank'},{op:'notBlank'},{op:'equals',v:10},{op:'notEquals',v:null},{op:'contains',v:'o'},{op:'notContains',v:'ΟΣ'},{op:'startsWith',v:''},{op:'endsWith',v:'th'},{op:'greater',v:'10'},{op:'less',v:'M'},{op:'greaterOrEqual',v:'2026-03-04'},{op:'lessOrEqual',v:0},{op:'between',lo:100,hi:'10'},{op:'between',lo:null,hi:''},{op:'isOneOf',set:new Set([10,'north',null,'\uD800'])}]
  for(const a of values){eq(rust.isBlank(a),reference.isBlank(a),'blank');eq(rust.matchKey(a),reference.matchKey(a),'canonical membership key');for(const b of values)eq(rust.compare(a,b),reference.compare(a,b),'typed compare');for(const p of preds)eq(rust.passes(a,p),reference.passes(a,p),'predicate '+p.op)}
  for(const op of ['topN','bottomN']as const){eq(rust.needsWholeColumn({op,n:2}),true,'rank classification');assert.throws(()=>rust.passes(1,{op,n:2}),/ranks a whole column/)}
  let seed=0x601d;const pick=(n:number)=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed%n}
  for(let i=0;i<180;i++){
    const columns={A:Array.from({length:25},()=>values[pick(values.length)]),B:Array.from({length:25},()=>values[pick(values.length)])}
    const filters:ColumnFilter[]=[{col:'A',pred:preds[pick(preds.length)]}];if(i%2)filters.push({col:'B',pred:{op:i%3?'topN':'bottomN',n:pick(8)}})
    orderCase(columns,25,filters,[{col:'A',dir:i%2?'desc':'asc'},{col:'B',dir:'asc'}])
    distinctCase(columns.A,[0,1,3,100][pick(4)],i%3?{}:{match:['o','9','😀'][pick(3)],display:v=>`shown ${String(v)}`})
  }
  const safe={A:[1,'2',3,3,null,4],B:['b','a','a','c','d','a']}
  for(const p of preds)orderCase(safe,6,[{col:'A',pred:p}],[{col:'A',dir:'desc'},{col:'B',dir:'asc'}],true)
  orderCase(safe,6,[{col:'A',pred:{op:'topN',n:2}}],[{col:'B',dir:'asc'}],true)
  distinctCase([1,'1','2','North','north',null,undefined,'ΟΣ','ος'],100,{},true)
  distinctCase(['a','b','a','c'],10,{match:'shown',display:v=>`shown ${v}`},true)
  distinctCase([4300,5000,4300],10,{match:'4,300',display:v=>new Intl.NumberFormat('en-GB',{style:'currency',currency:'GBP'}).format(v as number)},true)
  function displayMutation(engine:typeof rust){const log:unknown[]=[],opts:DistinctOpts={match:'shown'};opts.display=(v:unknown)=>{log.push(['display',v]);opts.display=undefined;return `shown ${v}`};return{result:engine.distinctValues(over({A:['a','b','c']},log),'A',3,2,opts),log}}
  eq(displayMutation(rust),displayMutation(reference),'display callback can remove itself during a native row transition')
  // Native date ordering can safely override lexical T/space differences; a
  // legacy cyclic comparator is recovered instead of panicking Rust sort.
  orderCase({A:['2026-03-04T09:00','2026-03-04 10:00','North','2026-03-04']},4,[],[{col:'A',dir:'asc'}],true)
  for(const vals of [['2026-03-04T09:00','2026-03-04 10:00','2026-03-04#'],['2026-xx-04','2026-XX-04','2026-ab-04']])orderCase({A:vals},vals.length,[],[{col:'A',dir:'asc'}])
  const equalDates=['2026-03-04!','2026-03-04T09:00','2026-03-04 09:00']
  for(const dir of ['asc','desc']as const)orderCase({A:equalDates,B:[2,3,1]},3,[],[{col:'A',dir},{col:'B',dir:'asc'}])
  distinctCase(equalDates,100)
  eq(rust.buildOrder(3,(_col,row)=>equalDates[row],[],[{col:'A',dir:'asc'}]),[0,1,2],'equal temporal spellings do not reorder a legacy quotient cycle')
  const receiverOpts:DistinctOpts={match:'shown',display:function(value){assert.equal(this,receiverOpts);return 'shown '+String(value)}}
  // An unsupported object enters continuation before the original callback.
  const received=rust.distinctValues((_col,row)=>[{toString:()=> 'raw'}][row],'A',1,5,receiverOpts)
  eq(received.values.length,1,'display keeps its original opts receiver in recovery')
  const mediumLog:unknown[]=[],referenceLog:unknown[]=[];const medium=Array.from({length:400},(_,i)=>'value'+i)
  const nativeMedium=rust.distinctValues(over({A:medium},mediumLog),'A',medium.length,1000,{match:'shown',display:v=>{mediumLog.push(['display',v]);return 'shown '+v}})
  eq(nativeMedium,reference.distinctValues(over({A:medium},referenceLog),'A',medium.length,1000,{match:'shown',display:v=>{referenceLog.push(['display',v]);return 'shown '+v}}),'bounded callback bridge resumes exact remaining scan')
  eq(mediumLog,referenceLog,'callback bridge budget does not repeat or skip callbacks')
  // A later column read may mutate a predicate. Ordinary tests are evaluated
  // after preparation, whereas pre-keyed membership stays at preparation time.
  function mutableRun(engine:typeof rust){const log:unknown[]=[],set=new Set<unknown>(['x']);const p:Predicate={op:'greater',v:10};const filters:ColumnFilter[]=[{col:'A',pred:p},{col:'B',pred:{op:'isOneOf',set}},{col:'C',pred:{op:'notBlank'}}];const get:Get=(col,row)=>{log.push(['get',col,row]);if(col==='B')p.v=0;if(col==='C')set.clear();return col==='A'?row+1:'x'};return {result:engine.buildOrder(3,get,filters,[{col:'A',dir:'desc'}]),log}}
  eq(mutableRun(rust),mutableRun(reference),'mutable predicate and captured membership timing')
  function getterRun(engine:typeof rust){const log:unknown[]=[],p={op:'contains',get v(){log.push('criterion');return 'north'}}as Predicate;const object={toString(){log.push('value');return 'North'}};return{result:engine.buildOrder(3,over({A:[object,'south',object]},log),[{col:'A',pred:p}],[]),log}}
  eq(getterRun(rust),getterRun(reference),'predicate getter and object coercion order')
  const object={toString:()=> 'North'};distinctCase([1,object,object,null],10)
  distinctCase(['a','b','c'],2,{match:'north',display:()=>({toString:()=> 'north'})as unknown as string})
  const token={why:'stop'},calls:unknown[]=[]
  assert.throws(()=>rust.buildOrder(3,(col,row)=>{calls.push([col,row]);if(col==='B'&&row===1)throw token;return row},[{col:'A',pred:{op:'notBlank'}},{col:'B',pred:{op:'notBlank'}}],[]),e=>e===token)
  eq(calls,[['A',0],['A',1],['A',2],['B',0],['B',1]],'get exception is neither swallowed nor replayed')
  let reads=0;const largeGet:Get=(_col,row)=>{reads++;return row===0?null:row}
  rust.distinctValues(largeGet,'A',1000000,1);eq(reads,3,'large streaming list does not eagerly read unused rows')
  assert(rust.filterRuntimeStats().rustCalls>1000,'normal surface used actual embedded Rust')
  const child=spawnSync(process.execPath,[fileURLToPath(import.meta.url),'--lost-reply'],{stdio:'inherit'});assert.equal(child.status,0,'real WASM lost-reply regression')
  console.log(`dash Rust filter: ${checks} differential/access-order checks passed`,rust.filterRuntimeStats())
}
