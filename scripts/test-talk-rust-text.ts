#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The actual embedded talk module, compared with the pre-migration engines.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import * as md from '../talk/src/md.ts'
import * as markdownReference from '../talk/src/md-reference.ts'
import * as textReference from '../talk/src/text-reference.ts'
import { textRuntimeStats } from '../talk/src/text-core.ts'
import { emptyDoc, GENERAL, post, addChannel, people, splitMentions, mentionIds, search, type TalkDoc, type Author } from '../talk/src/model.ts'
import { runtimeInfo, invokeRuntime, DocumentRuntime } from '../talk/src/runtime.ts'
import { WASM_BASE64 } from '../talk/src/runtime-bytes.generated.ts'

assert.equal(runtimeInfo().backend, 'rust-wasm')
assert(runtimeInfo().features.includes('message-text'))
assert(runtimeInfo().features.includes('message-search'))
let checks = 0
function equal<T>(actual: T, expected: T, label: string) { assert.deepStrictEqual(actual, expected, label); checks++ }
function native<T>(run: () => T, expected: T, label: string) {
  const before = textRuntimeStats(); equal(run(), expected, label)
  assert.equal(textRuntimeStats().compatibilityCalls, before.compatibilityCalls, `${label} must use real WASM: ${textRuntimeStats().reason}`)
  assert.equal(textRuntimeStats().rustCalls, before.rustCalls + 1, `${label} executes one native result`)
}
let seed = 0x3a11
const pick = (n: number) => { seed = (Math.imul(seed,1664525)+1013904223)>>>0; return seed % n }
const bits = ['', 'a','B',' ','  ','**','*','~~','_','`','\\','\\*','\\_','`x`','\n','\r','\r\n','\n\n','> ','- ','* ','```js','```\n','https://a/b_(c))','HTTP://a?q=x,','mailto:a@b','<script>','<img src=x>','@Ann','Å','ΟΣ','Σς','İ','ß','中','😀','\uD800','\uDC00','\u0345','Ⅲ','𐐀','\uFEFF','\u0085','\u2028','\u00a0']
const cases = ['**bold and *both***','snake_case __dunder__','Å_x_','😀_x_','𐐀_x_','x_Å_','_Å_中','_Å_😀','```x\n```a\n```\nafter','>\n> \n>\u2028a','- \u0085z','https://a/())))))','https://a/(b))!.','\uFEFFmailto:a@b\uFEFF','a\ud800b','😀😀😀']
for (let i = 0; i < 1800; i++) cases.push(Array.from({length:pick(22)},()=>bits[pick(bits.length)]).join(''))
for (const source of cases) {
  const depth = [0,0,0,1,2.5,6,7,Infinity,NaN][pick(9)]
  native(() => md.parseInline(source,depth), markdownReference.parseInline(source,depth), 'inline '+JSON.stringify(source))
  native(() => md.parse(source), markdownReference.parse(source), 'parse '+JSON.stringify(source))
  const max = [-Infinity,-5,-0,0,1,2,3.5,12,140,Infinity,NaN][pick(11)]
  native(() => md.plain(source,max), markdownReference.plain(source,max), 'preview '+JSON.stringify([source,max]))
  native(() => md.safeHref(source), markdownReference.safeHref(source), 'href '+JSON.stringify(source))
}
const names = ['Ann','Ann Lee','Ana','A','中','ΟΣ','Å','𐐀','😀','x_y','\ud800','@Ann','', 'Ⅲ']
for (let i=0;i<1200;i++) {
  const chosen=Array.from({length:pick(12)},()=>names[pick(names.length)])
  const source=Array.from({length:pick(15)},()=>['@'+names[pick(names.length)],bits[pick(bits.length)]][pick(2)]).join(' ')
  native(()=>splitMentions(source,chosen),textReference.splitMentions(source,chosen),'mentions '+JSON.stringify([source,chosen]))
  const picks=chosen.map((name,i)=>({by:i%3?String(i%4):'',name}))
  native(()=>mentionIds(source,picks),textReference.mentionIds(source,picks),'mention ids')
}
for(let round=0;round<180;round++) {
  const doc=emptyDoc('text differential'), authors:Author[]=[{by:'__proto__',name:'Ann'},{by:'b',name:'ΟΣ'},{by:'b',name:'Sigma'},{by:'中',name:'中'}]
  const other=addChannel(doc,'other')!
  for(let i=0;i<22;i++) {
    const who=authors[pick(authors.length)]
    const text=Array.from({length:3+pick(6)},()=>bits[pick(bits.length)]).join(' ')
    const message=post(doc,i%3?GENERAL:other.id,who,text,undefined,pick(8))
    if(message&&i%4===0)message.files=[{key:'key',name:'report 😀.pdf',mime:'application/pdf',size:1}]
  }
  const before=JSON.stringify(doc)
  Object.defineProperty(doc,'assets',{get(){throw Error('file pool must never cross the search bridge')},configurable:true})
  native(()=>[...people(doc)],[...textReference.people(doc)],'people')
  for(const query of ['', ' ','Ann','ΟΣ','σ','中','report','😀','a b','pdf 😀','\uD800','Σς']) {
    const limit=[-Infinity,-10,-1,0,1,2.5,200,Infinity,NaN][pick(9)]
    const expected=textReference.search(doc,query,limit)
    const old=textRuntimeStats();const got=search(doc,query,limit)
    assert.equal(textRuntimeStats().compatibilityCalls,old.compatibilityCalls,'ordinary searches execute in WASM')
    equal(got,expected,'search results')
    got.forEach((r,i)=>{assert.equal(r.channel,expected[i].channel);assert.equal(r.message,expected[i].message)})
  }
  delete doc.assets
  equal(JSON.stringify(doc),before,'text engines never mutate document')
}
// Explicit compatibility controls must preserve old behavior and leave the
// shared instance's history/allocator usable after rejection.
const original={docId:'talk-text-budget',value:1},history=new DocumentRuntime(original)
history.commit({...original,value:2},true)
const invalid=invokeRuntime({op:'talk.text.inline',source:'**x**',depth:-1})
equal(invalid,null,'host refuses negative recursive depth')
equal(invokeRuntime({op:'talk.text.parse',source:'x'.repeat(131073)}),null,'host refuses oversized text')
const {exports:abi}=new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(WASM_BASE64,'base64')))
const wasm=abi as unknown as {memory:WebAssembly.Memory;bentoo_alloc(n:number):number;bentoo_dispatch(p:number,n:number):number;bentoo_result_len():number;bentoo_free(p:number,n:number):void}
function raw(request:unknown){const bytes=new TextEncoder().encode(JSON.stringify(request));const pointer=wasm.bentoo_alloc(bytes.length);let output=0,length=0;try{new Uint8Array(wasm.memory.buffer,pointer,bytes.length).set(bytes);output=wasm.bentoo_dispatch(pointer,bytes.length);length=wasm.bentoo_result_len();return JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,output,length)))}finally{wasm.bentoo_free(pointer,bytes.length);if(length)wasm.bentoo_free(output,length)}}
equal(raw({op:'talk.text.inline',source:'**x**',depth:-1}).error.code,'talk_text_compat','raw ABI depth guard')
equal(raw({op:'talk.text.parse',source:'x'.repeat(131073)}).error.code,'talk_text_compat','raw ABI text guard')
equal(raw({op:'talk.text.inline',source:'x',depth:0,words:Array(65537).fill(128)}).error.code,'talk_text_compat','raw ABI primitive-table guard')
equal(raw({op:'talk.text.splitMentions',source:'x',names:Array(6).fill('x'.repeat(100000))}).error.code,'talk_text_compat','raw aggregate string budget')
equal(raw({op:'talk.text.parse',source:'`x` '.repeat(11000)}).error.code,'talk_text_compat','raw tree node budget')
equal(raw({op:'talk.text.plain',source:'**after refusal**',max:140}).value,'after refusal','raw allocator remains usable')
equal(history.undo({...original,value:2}),original,'history survives text budget refusal')
equal(history.redo(original),{...original,value:2},'history redo survives refusal');history.dispose()
const compatibility=textRuntimeStats().compatibilityCalls
equal(md.parseInline('**x**',-1),markdownReference.parseInline('**x**',-1),'negative parser depth compatibility')
assert.equal(textRuntimeStats().compatibilityCalls,compatibility+1)
const nonfinite=emptyDoc('legacy nonfinite'),bad=post(nonfinite,GENERAL,{by:'a',name:'A'},'hit',undefined,1)!
bad.at=NaN
equal(search(nonfinite,'hit'),textReference.search(nonfinite,'hit'),'nonfinite timestamp compatibility')
const code=`await import('./talk/src/runtime-bytes.generated.ts'); globalThis.WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(){throw Error('WASM disabled')}}); const md=await import('./talk/src/md.ts'); const text=await import('./talk/src/text-core.ts'); const model=await import('./talk/src/model.ts'); const d=model.emptyDoc(); model.post(d,model.GENERAL,{by:'a',name:'A'},'fallback needle'); if(md.plain('**bold**')!=='bold'||model.search(d,'needle').length!==1||text.textRuntimeStats().compatibilityCalls<2)process.exit(2);`
const unavailable=spawnSync(process.execPath,['--input-type=module','-e',code],{cwd:new URL('..',import.meta.url),encoding:'utf8'})
assert.equal(unavailable.status,0,unavailable.stderr)
native(()=>md.plain('**still working**'),'still working','native engine remains usable')
console.log(`talk Rust message text: ${checks} exact differential checks passed`,textRuntimeStats())
