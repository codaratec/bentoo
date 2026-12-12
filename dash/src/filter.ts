// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Rust owns matching, ranking, distinct state and ordering. This binding owns
// the original synchronous get/display callback schedule and original values.
import * as reference from './filter-reference.ts'
import { continueDistinct, sortReference, type Pending, type SeenState } from './filter-recovery.ts'
import { invokeRuntime, runtimeInfo } from './runtime.ts'
import type { Predicate, ColumnFilter, Get, Distinct, DistinctOpts } from './filter-reference.ts'
export type { Predicate, ColumnFilter, Get, Distinct, DistinctOpts, Summary } from './filter-reference.ts'
export { summarize, summarizeFallback } from './filter-reference.ts'

type Wire = null | boolean | number | string | { $filter: string; [key: string]: unknown }
interface Reply { result?: unknown; needDisplay?: number; throw?: string; requests?: Array<{ id:string;kind:string;args:Record<string,unknown> }> }
const stats = { rustCalls:0, compatibilityCalls:0, hostProjections:0, lastBackend:'rust-wasm' as 'rust-wasm'|'javascript', reason:'' }
export const filterRuntimeStats = () => Object.freeze({ ...stats })
class Compatibility extends Error {}
function wire(value:unknown):Wire {
  if(value===undefined)return {$filter:'undefined'}
  if(value===null||typeof value==='boolean')return value
  if(typeof value==='number')return !Number.isFinite(value)||Object.is(value,-0)?{$filter:'number',value:Object.is(value,-0)?'-0':String(value)}:value
  if(typeof value==='string'){
    let lone=false
    for(let i=0;i<value.length;i++){const c=value.charCodeAt(i);if(c>=0xD800&&c<=0xDBFF){const next=value.charCodeAt(++i);if(!(next>=0xDC00&&next<=0xDFFF)){lone=true;break}}else if(c>=0xDC00&&c<=0xDFFF){lone=true;break}}
    return lone?{$filter:'utf16',units:Array.from({length:value.length},(_,i)=>value.charCodeAt(i))}:value
  }
  throw new Compatibility('nonprimitive filter value')
}
function unwire(value:unknown):unknown {
  if(!value||typeof value!=='object')return value
  const v=value as Record<string,unknown>
  if(v.$filter==='undefined')return undefined
  if(v.$filter==='number')return v.value==='-0'?-0:Number(v.value)
  if(v.$filter==='utf16'){let s='';const units=v.units as number[];for(let i=0;i<units.length;i+=4096)s+=String.fromCharCode(...units.slice(i,i+4096));return s}
  throw new Compatibility('unknown filter value')
}
function request(op:string,data:Record<string,unknown>):Reply {
  const pending:unknown[]=[data];let nodes=0,units=0
  while(pending.length){const value=pending.pop();if(typeof value==='string'){units+=value.length;if(units>4_000_000)throw new Compatibility('filter text projection budget')}else if(value&&typeof value==='object'){if(++nodes>40000)throw new Compatibility('filter structure projection budget');for(const child of Object.values(value))pending.push(child)}}
  const host:Record<string,unknown>=Object.create(null)
  for(let round=0;round<128;round++){
    const reply=invokeRuntime({op:`dash.filter.${op}`,...data,host}) as (Reply&{ok:boolean})|null
    if(!reply?.ok)throw new Compatibility('filter runtime, data, comparator or work budget')
    if(!reply.requests?.length){stats.rustCalls++;stats.lastBackend='rust-wasm';stats.reason='';return reply}
    let added=false
    for(const {id,kind,args}of reply.requests){if(Object.hasOwn(host,id))continue;stats.hostProjections++
      if(kind==='lower')host[id]=wire((unwire(args.value)as string).toLowerCase())
      else if(kind==='number')host[id]=wire(Number(unwire(args.value)))
      else throw new Compatibility('unknown filter host primitive')
      added=true
    }
    if(!added)throw new Compatibility('unresolved filter primitive')
  }
  throw new Compatibility('filter host projection budget')
}
function recover<T>(error:unknown,fallback:()=>T):T {
  if(!(error instanceof Compatibility))throw error
  stats.compatibilityCalls++;stats.lastBackend='javascript';stats.reason=error.message
  return fallback()
}
function plain(value:unknown):boolean{
  if(!value||typeof value!=='object'||![Object.prototype,null].includes(Object.getPrototypeOf(value)))return false
  return Object.values(Object.getOwnPropertyDescriptors(value)).every(descriptor=>!descriptor.get&&!descriptor.set)
}
function predicate(p:Predicate):Record<string,unknown>{
  if(!plain(p))throw new Compatibility('nonstandard predicate')
  const op=p.op;const out:Record<string,unknown>={op}
  if(['equals','notEquals','contains','notContains','startsWith','endsWith','greater','less','greaterOrEqual','lessOrEqual'].includes(op))out.v=wire((p as {v:unknown}).v)
  else if(op==='between'){out.lo=wire(p.lo);out.hi=wire(p.hi)}
  else if(op==='isOneOf'){
    if(Object.getPrototypeOf(p.set)!==Set.prototype||Reflect.ownKeys(p.set).length)throw new Compatibility('nonstandard membership set')
    if(p.set.size>20000)throw new Compatibility('streaming membership input budget')
    out.set=[...p.set].map(wire)
  }else if(op==='topN'||op==='bottomN')out.n=wire(p.n)
  else if(op!=='isBlank'&&op!=='notBlank')throw new Compatibility('unknown predicate')
  return out
}
function scalar<T>(kind:string,value:unknown,fallback:()=>T,extra:()=>Record<string,unknown>=()=>({})):T {
  try{const reply=request('scalar',{kind,a:wire(value),...extra()});if(reply.throw)throw new Error(reply.throw);return unwire(reply.result)as T}catch(error){return recover(error,fallback)}
}
export const isBlank=(value:unknown):boolean=>scalar('blank',value,()=>reference.isBlank(value))
export const matchKey=(value:unknown):string=>scalar('key',value,()=>reference.matchKey(value))
export const BLANK_KEY=matchKey(null)
export function compare(a:unknown,b:unknown):number{return scalar('compare',a,()=>reference.compare(a,b),()=>({b:wire(b)}))}
export function passes(value:unknown,pred:Predicate):boolean{return scalar('passes',value,()=>reference.passes(value,pred),()=>({pred:predicate(pred)}))}
export function needsWholeColumn(p:Predicate):p is {op:'topN';n:number}|{op:'bottomN';n:number}{
  try{if(!plain(p))throw new Compatibility('nonstandard predicate');return request('scalar',{kind:'whole',pred:{op:p.op}}).result as boolean}catch(error){return recover(error,()=>reference.needsWholeColumn(p))}
}
function sorted(keep:number[],sorts:Array<{vals:unknown[];sign:number}>):number[]{
  try{if(sorts.reduce((n,k)=>n+k.vals.length,0)>40000)throw new Compatibility('sort projection budget');return request('sort',{keep,keys:sorts.map(k=>({values:k.vals.map(wire),sign:k.sign}))}).result as number[]}catch(error){return recover(error,()=>sortReference(keep,sorts))}
}
export function buildOrder(rows:number,get:Get,filters:ColumnFilter[],sorts:Array<{col:string;dir:'asc'|'desc'}>):number[]{
  if(!(rows>0)){try{return request('filter',{rows:0,columns:[],tests:[]}).result as number[]}catch(error){return recover(error,()=>[])}}
  if(!Number.isSafeInteger(rows)||rows>20000||runtimeInfo().backend!=='rust-wasm')return recover(new Compatibility('streaming filter input budget'),()=>reference.buildOrder(rows,get,filters,sorts))
  const cache=new Map<string,unknown[]>(), ids=new Map<unknown[],string>()
  const column=(col:string):unknown[]=>{let values=cache.get(col);if(!values){values=new Array(rows);for(let row=0;row<rows;row++)values[row]=get(col,row);cache.set(col,values);ids.set(values,String(ids.size))}return values}
  const tests:Array<{values:unknown[];pred?:Predicate;keys?:Set<string>}>=[]
  for(const f of filters){if(needsWholeColumn(f.pred))continue;const values=column(f.col)
    if(f.pred.op==='isOneOf'){const set=new Set<string>();const source=f.pred.set;const large=Object.getPrototypeOf(source)===Set.prototype&&Reflect.ownKeys(source).length===0&&source.size>20000
      if(large){stats.compatibilityCalls++;stats.lastBackend='javascript';stats.reason='streaming membership preparation budget'}
      for(const value of source)set.add(large?reference.matchKey(value):matchKey(value));tests.push({values,keys:set})}
    else tests.push({values,pred:f.pred})
  }
  let keep:number[]
  try{
    if([...cache.values()].reduce((n,v)=>n+v.length,0)>40000)throw new Compatibility('filter projection budget')
    keep=request('filter',{rows,columns:[...cache.values()].map(values=>({id:ids.get(values),values:values.map(wire)})),tests:tests.map(t=>({col:ids.get(t.values),...(t.keys?{keys:[...t.keys].map(wire)}:{pred:predicate(t.pred!)})}))}).result as number[]
  }catch(error){keep=recover(error,()=>{const out:number[]=[];outer:for(let row=0;row<rows;row++){for(const t of tests)if(!(t.keys?t.keys.has(reference.matchKey(t.values[row])):reference.passes(t.values[row],t.pred!)))continue outer;out.push(row)}return out})}
  for(const f of filters){if(needsWholeColumn(f.pred)){
    // Argument order is intentional: reading this column can change f.pred.
    const values=column(f.col), pred=f.pred as {op:'topN'|'bottomN';n:number}
    try{keep=request('rank',{keep,values:values.map(wire),pred:predicate(pred)}).result as number[]}catch(error){keep=recover(error,()=>reference.rankFilterReference(keep,values,pred))}
  }}
  if(sorts.length){const order=sorts.map(s=>({vals:column(s.col),sign:s.dir==='desc'?-1:1}));keep=sorted(keep,order)}
  return keep
}
interface DistinctState {seen:Array<[Wire,number]>;memo:Wire[];blanks:boolean;truncated:boolean}
export function distinctValues(get:Get,col:string,rows:number,cap=1000,opts:DistinctOpts={}):Distinct{
  if(!Number.isSafeInteger(rows)||rows<0||rows>20000||!Number.isSafeInteger(cap)||cap<0||cap>20000||!plain(opts)||runtimeInfo().backend!=='rust-wasm')return recover(new Compatibility('streaming distinct input budget'),()=>reference.distinctValues(get,col,rows,cap,opts))
  const scan=opts.rows??null
  if(scan&&(!Array.isArray(scan)||Object.getPrototypeOf(scan)!==Array.prototype||Object.values(Object.getOwnPropertyDescriptors(scan)).some(d=>d.get||d.set)||Array.from(scan).some(i=>!Number.isSafeInteger(i))))return recover(new Compatibility('nonstandard distinct row vector'),()=>reference.distinctValues(get,col,rows,cap,opts))
  const n=scan?scan.length:rows
  const needle=opts.match?scalar<string>('textKey',opts.match,()=>reference.textKeyReference(opts.match)):''
  let state:DistinctState={seen:[],memo:[],blanks:false,truncated:false},at=0,steps=0
  const originals=new Map<number,unknown>()
  const fallback=(start:number,pending:Pending[],error:unknown):Distinct=>recover(error,()=>{
    const saved:SeenState={seen:new Map(state.seen.map(([key,slot])=>[unwire(key)as string,originals.get(slot)])),memo:new Set(state.memo.map(unwire)),blanks:state.blanks,truncated:state.truncated}
    return continueDistinct(get,col,rows,cap,opts,scan,n,needle,start,saved,pending)
  })
  while(at<n){
    // Before truncation, this many new values cannot end the original scan
    // earlier. A search is one row at a time because display is observable.
    if(state.truncated&&!state.blanks&&!needle&&n-at>256)return fallback(at,[],new Compatibility('streaming distinct blank-tail budget'))
    const limit=needle?1:Math.min(2048,Math.max(1,cap-state.seen.length+1))
    const pending:Pending[]=[];let end=at
    while(end<n&&pending.length<limit){const row=scan?scan[end]:end;if(row>=0&&row<rows){const value=get(col,row);const p:Pending={at:end,row,value};pending.push(p);originals.set(end,value);try{wire(value)}catch(error){return fallback(at,pending,error)}}end++}
    if(!pending.length){at=end;continue}
    try{
      let reply:Reply
      for(;;){
        if(++steps>256)throw new Compatibility('distinct callback bridge work budget')
        if(needle){const descriptor=Object.getOwnPropertyDescriptor(opts,'display');if(descriptor?.get||descriptor?.set)throw new Compatibility('dynamic display accessor')}
        reply=request('distinct',{state,cap,needle:wire(needle),inputs:pending.map(p=>({slot:p.at,value:wire(p.value),hasDisplay:p.displayDone||!!needle&&!!opts.display,...(p.displayDone?{display:wire(p.display)}:{})}))})
        if(reply.needDisplay===undefined)break
        const p=pending.find(p=>p.at===reply.needDisplay)!
        // This is the original callback, with its original value identity.
        p.display=opts.display!(p.value);p.displayDone=true
      }
      const out=reply.result as {state:DistinctState;consumed:number;done:boolean}
      state=out.state
      at=out.consumed===pending.length?end:pending[out.consumed]?.at??end
      if(out.done)break
    }catch(error){return fallback(at,pending,error)}
  }
  const selected=state.seen.map(([,slot])=>slot)
  // Sort only the first-seen originals, not a normalized/serialized copy.
  const values=selected.map(slot=>originals.get(slot))
  const order=sorted(values.map((_,i)=>i),[{vals:values,sign:1}])
  const result=order.map(i=>values[i]);if(state.blanks)result.push(null)
  return {values:result,truncated:state.truncated}
}
