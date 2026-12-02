// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Host binding: plain bounded columns go to this app's pivot engine. Observable
// accessors, custom coercion and large streaming inputs keep the frozen path.
import * as reference from './pivot-reference.ts'
import type { PivotSpec, PivotOpts, PivotResult, PivotColumn, PivotRow, PivotCell, PivotHeaderCell, PivotSheet, Drill } from './pivot-reference.ts'
import type { TableSheet } from './model.ts'
import { readCell } from './store.ts'
import { buildOrder } from './filter.ts'
import { invokeRuntime, runtimeInfo } from './runtime.ts'
import { t } from './i18n.ts'

class Compatibility extends Error {}
const stats={rustCalls:0,compatibilityCalls:0,hostProjections:0,lastBackend:'rust-wasm' as 'rust-wasm'|'javascript',reason:''}
// The original engine snapshots its supported set at module initialisation;
// changing the exported display/options array must not change aggregation.
const KNOWN_AGG=new Set(['sum','avg','count','min','max','median','countDistinct'])
export const pivotRuntimeStats=()=>Object.freeze({...stats})
type Wire=null|boolean|number|string|{$pivot:string;[key:string]:unknown}
function wire(value:unknown):Wire {
  if(value===undefined)return {$pivot:'undefined'}
  if(value===null||typeof value==='boolean')return value
  if(typeof value==='number')return !Number.isFinite(value)||Object.is(value,-0)?{$pivot:'number',value:Object.is(value,-0)?'-0':String(value)}:value
  if(typeof value==='string'){
    let lone=false
    for(let i=0;i<value.length;i++){const c=value.charCodeAt(i);if(c>=0xD800&&c<=0xDBFF){const n=value.charCodeAt(++i);if(!(n>=0xDC00&&n<=0xDFFF)){lone=true;break}}else if(c>=0xDC00&&c<=0xDFFF){lone=true;break}}
    return lone?{$pivot:'utf16',units:Array.from({length:value.length},(_,i)=>value.charCodeAt(i))}:value
  }
  throw new Compatibility('nonprimitive pivot value')
}
function unwire(value:unknown):unknown {
  if(!value||typeof value!=='object')return value
  const v=value as Record<string,unknown>
  if(v.$pivot==='undefined')return undefined
  if(v.$pivot==='number')return v.value==='-0'?-0:Number(v.value)
  if(v.$pivot==='utf16'){let s='';const a=v.units as number[];for(let i=0;i<a.length;i+=4096)s+=String.fromCharCode(...a.slice(i,i+4096));return s}
  throw new Compatibility('unknown pivot value')
}
function plain(value:unknown):void{
  if(!value||typeof value!=='object'||![Object.prototype,null].includes(Object.getPrototypeOf(value))||Object.values(Object.getOwnPropertyDescriptors(value)).some(d=>d.get||d.set))throw new Compatibility('nonstandard pivot object or accessor')
}
function dense<T>(value:T[]):void {
  if(!Array.isArray(value)||value.length>40000||Object.getPrototypeOf(value)!==Array.prototype||Object.values(Object.getOwnPropertyDescriptors(value)).some(d=>d.get||d.set)||Reflect.ownKeys(value).length!==value.length+1||Object.keys(value).filter(k=>/^(0|[1-9]\d*)$/.test(k)).length!==value.length)throw new Compatibility('nonstandard or oversized pivot array/accessor')
}
function recover<T>(error:unknown,fallback:()=>T):T{
  if(!(error instanceof Compatibility))throw error
  stats.compatibilityCalls++;stats.lastBackend='javascript';stats.reason=error.message
  return fallback()
}
function request<T>(op:string,input:Record<string,unknown>):T{
  if(runtimeInfo().backend!=='rust-wasm')throw new Compatibility('pivot runtime unavailable')
  const pending:unknown[]=[input];let nodes=0,units=0
  while(pending.length){const v=pending.pop();if(typeof v==='string'){units+=v.length;if(units>4_000_000)throw new Compatibility('pivot text budget')}else if(v&&typeof v==='object'){if(++nodes>40000)throw new Compatibility('pivot structure budget');pending.push(...Object.values(v))}}
  const host:Record<string,unknown>=Object.create(null)
  for(let round=0;round<3;round++){
    const reply=invokeRuntime({op:`dash.pivot.${op}`,...input,host}) as {ok:boolean;result:T;requests?:Array<{id:string;kind:string;value:unknown}>}|null
    if(!reply?.ok)throw new Compatibility('pivot runtime or work budget')
    if(!reply.requests?.length){stats.rustCalls++;stats.lastBackend='rust-wasm';stats.reason='';return reply.result}
    let added=false
    for(const p of reply.requests){if(Object.hasOwn(host,p.id))continue;if(p.kind!=='lower')throw new Compatibility('unknown pivot primitive');host[p.id]=wire((unwire(p.value) as string).toLowerCase());stats.hostProjections++;added=true}
    if(!added)throw new Compatibility('unresolved pivot primitive')
  }
  throw new Compatibility('pivot projection budget')
}
function metadata(sheet:TableSheet):{n:number;columns:Array<{id:string;name:string;type:string}>}{
  plain(sheet);if(typeof sheet.id!=='string')throw new Compatibility('nonstring source identity');dense(sheet.rids);dense(sheet.columns);plain(sheet.data)
  let n=0
  for(const run of sheet.rids){dense(run);if(!Number.isSafeInteger(run[1])||run[1]<0)throw new Compatibility('nonstandard pivot row run');n+=run[1]}
  if(!Number.isSafeInteger(n))throw new Compatibility('pivot row budget')
  const columns=sheet.columns.map(c=>{plain(c);if(typeof c.id!=='string'||typeof c.name!=='string'||typeof c.type!=='string')throw new Compatibility('nonstandard column metadata');return {id:c.id,name:c.name,type:c.type}})
  return {n,columns}
}
function options(opts:PivotOpts):void{
  plain(opts)
  if(opts.rows){dense(opts.rows);if(opts.rows.some(r=>!Number.isSafeInteger(r)))throw new Compatibility('nonstandard selected rows')}
  if(opts.computed&&(Object.getPrototypeOf(opts.computed)!==Map.prototype||Reflect.ownKeys(opts.computed).length))throw new Compatibility('nonstandard computed map')
}
interface Group {codes:number[];labels:Array<number|null>;kind:'leaf'|'subtotal'|'grand'}
interface NativeResult {
  rowFields:string[];colFields:string[];values:number[];rowPlanes:number[][];colPlanes:number[][];rowGroups:Group[];colGroups:Group[];
  columns:Array<{group:number;vi:number;kind:'leaf'|'subtotal'|'grand'}>;cells:Array<Array<PivotCell|null>>;
  header:Array<Array<{column?:number;level?:number;value?:number;span:number;kind:'leaf'|'subtotal'|'grand';total:boolean}>>;
  scanned:number;findings:PivotResult['findings']
}
const EMPTY_CELL:PivotCell=Object.freeze({v:null,rows:0,present:0,numeric:0,skipped:0})
export function runPivot(sheet:TableSheet,spec:PivotSpec,opts:PivotOpts={}):PivotResult{
  try{
    const meta=metadata(sheet);options(opts);plain(spec);dense(spec.rows);dense(spec.cols);dense(spec.values)
    if(meta.n>20000||spec.rows.length+spec.cols.length>16||spec.values.length>32)throw new Compatibility('streaming pivot budget')
    if([...spec.rows,...spec.cols].some(v=>typeof v!=='string'))throw new Compatibility('nonstandard pivot fields')
    const values=spec.values.map(v=>{plain(v);if(typeof v.col!=='string'||typeof v.fn!=='string'||v.as!==undefined&&typeof v.as!=='string')throw new Compatibility('nonstandard value spec');return {col:v.col,fn:v.fn}})
    const computed=opts.computed?[...Map.prototype.keys.call(opts.computed)] as string[]:[]
    if(computed.some(c=>typeof c!=='string'))throw new Compatibility('nonstring computed column')
    const has=(id:string)=>meta.columns.some(c=>c.id===id)||computed.includes(id)
    // Validate every actually used vector before filters or coercions can execute.
    const data:Record<string,unknown>=Object.create(null),readers=new Map<string,(row:number)=>unknown>();let projected=0
    if(spec.filters){dense(spec.filters);for(const f of spec.filters){plain(f);if(f.pred){plain(f.pred);for(const v of Object.values(f.pred)){if(v instanceof Set){if(Object.getPrototypeOf(v)!==Set.prototype||Reflect.ownKeys(v).length)throw new Compatibility('nonstandard membership set');for(const item of v)wire(item)}else if(Array.isArray(v)){dense(v);v.forEach(wire)}else wire(v)}}}}
    const coreIds=new Set([...spec.rows,...spec.cols,...values.filter(v=>KNOWN_AGG.has(v.fn)).map(v=>v.col)])
    const ids=[...coreIds,...(spec.filters??[]).map(f=>f.col)]
    for(const id of new Set(ids.filter(has))){
      const d=sheet.data[id];const cv=opts.computed?.get(id)
      readers.set(id,cv?(row)=>cv[row]??null:(row)=>readCell(d,row))
      if(d){plain(d);if(d.enc==='pack'){if(coreIds.has(id))throw new Error(`column "${id}" is packed and cannot be pivoted — promote it to raw first`);if(!cv)continue}}
      if(cv){dense(cv);projected+=cv.length;if(projected>40000)throw new Compatibility('pivot cell budget');data[id]={enc:'raw',v:cv.map(wire)}}
      else if(d?.enc==='dict'){
        dense(d.dict);dense(d.idx);projected+=d.dict.length+d.idx.length;if(projected>40000)throw new Compatibility('pivot cell budget')
        if(d.idx.some(k=>k!==null&&(!Number.isSafeInteger(k)||k<0)))throw new Compatibility('nonstandard dictionary index')
        data[id]={enc:'dict',dict:d.dict.map(wire),idx:d.idx}
      }else if(d?.enc==='raw'){dense(d.v);projected+=d.v.length;if(projected>40000)throw new Compatibility('pivot cell budget');data[id]={enc:'raw',v:d.v.map(wire)}}
      else if(d)throw new Compatibility('unknown pivot column encoding')
    }
    const missingFilters:string[]=[]
    const filters=reference.liveFilters(spec.filters).filter(f=>{if(has(f.col))return true;missingFilters.push(f.col);return false})
    const rows=filters.length?buildOrder(meta.n,(id,row)=>{const cv=opts.computed?.get(id);return cv?cv[row]??null:readCell(sheet.data[id],row)},filters,[]):Array.from({length:meta.n},(_,i)=>i)
    const allowed=opts.rows?new Set(opts.rows):null;const admitted=allowed?rows.filter(r=>allowed.has(r)):rows
    const native=request<NativeResult>('run',{...meta,spec:{rows:spec.rows,cols:spec.cols,values,blanks:spec.blanks!==false,subtotals:spec.subtotals!==false,grandTotals:spec.grandTotals!==false},computed,data,rows:admitted,missingFilters})
    const retained=native.values.map(i=>spec.values[i])
    const orig=(id:string,row:number):unknown=>readers.get(id)?.(row)??null
    const groups=(list:Group[],fields:string[])=>list.map(g=>({codes:g.codes,path:g.labels.map((r,l)=>r===null?null:orig(fields[l],r)),kind:g.kind}))
    const cg=groups(native.colGroups,native.colFields),rg=groups(native.rowGroups,native.rowFields)
    const columns:PivotColumn[]=native.columns.map(c=>({...cg[c.group],value:retained[c.vi],vi:c.vi}))
    const out:PivotRow[]=rg.map((g,i)=>({...g,cells:native.cells[i].map(c=>c?{...c,v:unwire(c.v) as number|null}:EMPTY_CELL)}))
    const name=(id:string)=>sheet.columns.find(c=>c.id===id)?.name??id
    const header:PivotHeaderCell[][]=native.header.map(row=>row.map(c=>{
      let label:unknown
      if(c.value!==undefined)label=reference.valueName(retained[c.value],name)
      else {const g=cg[c.column!];label=c.total?(c.kind==='grand'?t('Grand total'):t('{name} total').replace('{name}',reference.label(g.path[g.path.length-1]))):g.path[c.level!]}
      return {label,span:c.span,kind:c.kind,total:c.total}
    }))
    const planes=(codes:number[][],fields:string[])=>codes.map((code,i)=>({code:Int32Array.from(code),orig:(row:number)=>orig(fields[i],row)}))
    return {spec,rowFields:native.rowFields,colFields:native.colFields,values:retained,header,columns,rows:out,scanned:native.scanned,findings:native.findings,source:{sheetId:sheet.id,rows:admitted,rowPlanes:planes(native.rowPlanes,native.rowFields),colPlanes:planes(native.colPlanes,native.colFields)}}
  }catch(error){return recover(error,()=>reference.runPivot(sheet,spec,opts))}
}
export function drillDown(res:PivotResult,rowIndex:number,colIndex:number,cap=500):Drill{
  try{
    plain(res);dense(res.rows);dense(res.columns);plain(res.source);dense(res.source.rows);plain(res.spec)
    if(!Number.isSafeInteger(rowIndex)||!Number.isSafeInteger(colIndex)||typeof cap!=='number')throw new Compatibility('nonstandard drill index')
    const row=res.rows[rowIndex],col=res.columns[colIndex]
    if(!row||!col)return request<Drill>('drill',{rows:[],rowPlanes:[],colPlanes:[],rowCodes:[],colCodes:[],cap:wire(cap),blanks:true})
    plain(row);plain(col);dense(row.codes);dense(col.codes)
    const planes=(list:PivotResult['source']['rowPlanes'])=>{dense(list);return list.map(p=>{
      plain(p);const code=p.code
      if(!code||typeof code!=='object'||Object.getPrototypeOf(code)!==Int32Array.prototype||Reflect.ownKeys(code).some(k=>typeof k!=='string'||!/^(0|[1-9]\d*)$/.test(k))||Object.values(Object.getOwnPropertyDescriptors(code)).some(d=>d.get||d.set)||code.length>20000)throw new Compatibility('nonstandard or oversized drill plane')
      return Array.from(code)
    })}
    if(res.source.rows.length>20000)throw new Compatibility('streaming drill budget')
    return request<Drill>('drill',{rows:res.source.rows,rowPlanes:planes(res.source.rowPlanes),colPlanes:planes(res.source.colPlanes),rowCodes:row.codes,colCodes:col.codes,cap:wire(cap),blanks:res.spec.blanks!==false})
  }catch(error){return recover(error,()=>reference.drillDown(res,rowIndex,colIndex,cap))}
}
export function defaultPivot(sheet:TableSheet):PivotSpec|null{
  try{
    const meta=metadata(sheet)
    const columns=meta.columns.map(c=>{let distinct=meta.n;if(['text','enum','bool'].includes(c.type)){const d=sheet.data[c.id];if(d){plain(d);if(d.enc==='dict'){dense(d.dict);distinct=d.dict.length}}}return {...c,distinct}})
    return request<PivotSpec|null>('default',{n:meta.n,columns,id:sheet.id})
  }catch(error){return recover(error,()=>reference.defaultPivot(sheet))}
}
export function newPivotSheet(id:string,name:string,spec:PivotSpec):PivotSheet{
  try{if(typeof id!=='string'||typeof name!=='string')throw new Compatibility('nonstring pivot sheet metadata');return {...request<{id:string;name:string;kind:'pivot'}>('new',{id,name}),pivot:spec}}
  catch(error){return recover(error,()=>reference.newPivotSheet(id,name,spec))}
}
