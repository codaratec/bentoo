#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import type { Outgoing } from '../mail/src/mime-reference.ts'
const lost=process.argv.includes('--lost-reply'),unavailable=process.argv.includes('--unavailable')
let drop=false,dropped=0
if(lost){
  const Native=WebAssembly.Instance
  WebAssembly.Instance=new Proxy(Native,{construct(target,args){
    const instance=Reflect.construct(target,args)as WebAssembly.Instance
    const e=instance.exports as unknown as {memory:WebAssembly.Memory;bentoo_dispatch(p:number,n:number):number;bentoo_result_len():number;bentoo_free(p:number,n:number):void}
    return {exports:{...instance.exports,bentoo_dispatch(p:number,n:number){
      const q=JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer,p,n)))
      const result=e.bentoo_dispatch(p,n)
      const reply=JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer,result,e.bentoo_result_len())))
      if(drop&&q.op==='mail.mime.build'&&typeof reply.result==='string'){
        drop=false;dropped++;e.bentoo_free(result,e.bentoo_result_len());throw new Error('lost final real Rust MIME build reply')
      }
      return result
    }}}
  }})
}
const rust=await import('../mail/src/mime.ts'),reference=await import('../mail/src/mime-reference.ts')
const {runtimeInfo,DocumentRuntime,invokeRuntime}=await import('../mail/src/runtime.ts')
if(unavailable)Object.defineProperty(globalThis,'WebAssembly',{value:undefined,configurable:true})
const survivor=!unavailable?new DocumentRuntime({docId:'mime-preexisting',value:1}):null
survivor?.commit({docId:'mime-preexisting',value:2},true)
let checks=0;const eq=(a:unknown,b:unknown,label:string)=>{assert.deepEqual(a,b,label);checks++}
const utf8=(s:string)=>reference.bytesToBinary(new TextEncoder().encode(s))
function native<T>(fn:()=>T,label:string):T{const before=rust.mimeRuntimeStats();const result=fn();if(!unavailable){assert.equal(rust.mimeRuntimeStats().compatibilityCalls,before.compatibilityCalls,label+' must complete in Rust');assert(rust.mimeRuntimeStats().rustCalls>before.rustCalls,label+' actual native result')}return result}
const raw=[
  '', '\r\nhello\r\n', 'Subject: folded\r\n header\nFrom: "Doe, John" <A@EXAMPLE.ORG>\nTo: Group:a@x,b@y;\nDate: Fri, 1 Jan 21 00:00:00 +0000\n\ntext\n',
  'Subject: =?UTF-8?B?Y2Fmw6k=?= =?utf-8?Q?_done?=\n\nhello',
  'Content-Type: multipart/alternative; boundary=b\n\n--b\n\nplain\n--b\nContent-Type: text/html; charset=utf-8\n\n<p>HTML &amp; &#128512;</p>\n--b--',
  'Content-Type: multipart/related; boundary=b\n\n--b\nContent-Type: text/html\n\n<img src="cid:i">\n--b\nContent-Type: image/png; name="x.png"\nContent-ID: <i>\nContent-Transfer-Encoding: base64\n\nAAH+/w==\n--b--',
  "Content-Type: text/plain; charset=windows-1252\nContent-Transfer-Encoding: quoted-printable\n\ncaf=E9 =20\r\nsoft=\t\r\nline  \r\n",
  "Content-Type: multipart/mixed; boundary=outer\n\n--outer\nContent-Type: text/calendar; method=request\n\nBEGIN:VCALENDAR\nEND:VCALENDAR\n--outer\nContent-Type: application/octet-stream; name*=utf-8''%E4%B8%AD%E6%96%87\nContent-Disposition: attachment; filename*1*=name; filename*0*=utf-8''%F0%9F%98%80\nContent-Transfer-Encoding: base64\n\nSGk=IQ==\n--outer--",
  'Subject: \uD800 raw\nFrom: 😃 <ΟΣ@X>\n\nbody\uDFFF',
  'Content-Type: application/octet-stream; utf16=x; __proto__=no\nContent-Disposition: attachment\n\nbytes',
  utf8('From: naïve <İ@X>\nSubject: 中文 😀\n\nΓειά σας'),
]
for(const s of raw){eq(native(()=>rust.parseMessage(s),'parse fixture'),reference.parseMessage(s),'whole parsed fixture');eq(native(()=>rust.summarize(s),'summary fixture'),reference.summarize(s),'summary fixture');eq(rust.looksLikeMbox(s),reference.looksLikeMbox(s),'mbox detection');eq(rust.splitMbox(s),reference.splitMbox(s),'mbox splitting')}
for(const s of ['=?utf-8?Q?=F0=9F?= =?utf-8?Q?=98=80?=','=?iso-2022-jp?Q?=1B$B$3$s$K$A$O=1B(B?=','=?cp932?B?k/qWew==?=','=?x-unknown?Q?caf=E9?=','=?utf-8*en?q?lang?=','=?utf-8?Q?a b?=','=?utf-8?Q?unterminated','\uD800','ÖΣİ','\xFF\xFE'])eq(native(()=>rust.decodeWords(s),'word fixture'),reference.decodeWords(s),'words/charset/UTF16')
for(const s of ['Team: a@x.org, "B, Ms" <B@X>; ,c@x','R <@a,@b:user@c>','a@x (nested (a) comment)','"a \\"quoted\\" b" <a@x>','<broken@x','a@x; b@x', '=?utf-8?Q?J=C3=B6rg?= <J@X>', 'İ <ΟΣ@X>','\uD800 <a@x>'])eq(native(()=>rust.parseAddressList(s),'address fixture'),reference.parseAddressList(s),'addresses')
let seed=0x812af;const pick=(n:number)=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed%n}
const alphabet='abcXYZ0123\x80\xE9 <>@;:=?()[]\\"\r\n\t_%-/éİ😀\uD800'
const randomText=(n:number)=>Array.from({length:n},()=>alphabet[pick(alphabet.length)]).join('')
if(!lost){for(let i=0;i<900;i++){let s=raw[pick(raw.length)];for(let j=0;j<1+pick(6);j++){const at=pick(s.length+1);s=s.slice(0,at)+randomText(pick(9))+s.slice(Math.min(s.length,at+pick(5)))}eq(rust.parseMessage(s),reference.parseMessage(s),'mutated MIME '+i);eq(rust.summarize(s),reference.summarize(s),'mutated summary '+i);if(i<300){eq(rust.decodeWords(s),reference.decodeWords(s),'mutated words '+i);eq(rust.parseAddressList(s),reference.parseAddressList(s),'mutated addresses '+i)}}
for(let i=0;i<350;i++){const date=`${pick(35)} ${['Jan','Feb','Nov','bad'][pick(4)]} ${[0,1,49,50,99,100,999,1900,2000,2024,9999,10000][pick(12)]} ${pick(26)}:${pick(62)}:${pick(63)} ${['+0000','-0230','+24','+01:30','PDT','EST','unknown'][pick(7)]}`;eq(rust.parseMessage('Date: '+date+'\n\nx'),reference.parseMessage('Date: '+date+'\n\nx'),'RFC date '+date)}
for(const date of ['2026-01-01 12:30:00Z','2026-01-01T12:30:00+08:00','2026-02-30T00:00:00','0000-01-01T00:00:00Z','9999-12-31T23:59:59Z'])eq(native(()=>rust.parseMessage('Date: '+date+'\n\nx'),'ISO primitive'),reference.parseMessage('Date: '+date+'\n\nx'),'ISO date')
for(const date of ['1 Jan 0','1 Jan 49','1 Jan 50','1 Jan 99','1 Jan 0000','1 Jan 0099','1 Jan 049','1 Jan 999','1 Jan -1','1 Jan 10000','31 Feb 2026','31 Apr 2026','29 Feb 1900','29 Feb 2000','0 Jan 2026','32 Jan 2026','1 bad 2026','1 Jan 2026 23:59:60 +0000','1 Jan 2026 24:00:00 +0000','1 Jan 2026 00:60:00 +0000','1 Jan 2026 00:00:61 +0000','1 Jan 2026 10:20:30+01:30','1 Jan 2026 10:20:30-0100+0200','1 Jan 2026 00:00 +2460','1 Jan 2026 00:00 -99','1 Jan 2026 00:00 +999999','1 Jan 2026 00:00 EDT','1 Jan 2026 00:00 MDT','1 Jan 2026 00:00 PST','1 Jan 2026 00:00 +0100 (comment (nested))','1 Jan 2026 00:00 +0100 unknown'])eq(native(()=>rust.parseMessage('Date: '+date+'\n\nx'),'RFC date kernel edge'),reference.parseMessage('Date: '+date+'\n\nx'),'RFC boundary '+date)
for(let i=0;i<100;i++){const s=Array.from({length:pick(80)},()=>['From a now\n','\n','Subject: x\n','>From x\r\n','>>From y\n','body\n'][pick(6)]).join('');eq(rust.looksLikeMbox(s),reference.looksLikeMbox(s),'mbox mixed detect');eq(rust.splitMbox(s),reference.splitMbox(s),'mboxrd mixed split')}
for(const n of [0,1,255,256,32768,32769,100000]){const bytes=Uint8Array.from({length:n},(_,i)=>i%256);eq(native(()=>rust.bytesToBinary(bytes),'binary'),reference.bytesToBinary(bytes),'all binary bytes '+n);eq(n<100000?native(()=>rust.binaryToBytes(reference.bytesToBinary(bytes)+'\uD800'),'bytes'):rust.binaryToBytes(reference.bytesToBinary(bytes)+'\uD800'),reference.binaryToBytes(reference.bytesToBinary(bytes)+'\uD800'),'UTF16 byte truncation '+n)}}
// Fixed primitives make whole MIME source comparison exact, including boundary
// entropy consumption and header folding. Nothing is normalized for the assert.
const originalRandom=crypto.getRandomValues.bind(crypto),originalNow=Date.now
let entropy=1,entropyCalls=0,clockCalls=0
Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:(bytes:Uint8Array)=>{entropyCalls++;for(let i=0;i<bytes.length;i++){entropy=(Math.imul(entropy,1103515245)+12345)>>>0;bytes[i]=entropy>>>24}return bytes}})
Date.now=()=>{clockCalls++;return 1796000000123}
const builds:Outgoing[]=[
 {from:{name:'Alice',addr:'a@x'},to:[{name:'Bob',addr:'b@x'}],subject:'Hello',text:'From one\n.\ntrailing \n',date:0,messageId:'fixed@x'},
 {from:{name:'中文 😀',addr:'Ö@X'},to:[{name:'"quoted"',addr:'b@x'}],cc:[{name:'=?word',addr:'c@x'}],subject:'报告'.repeat(40),text:'中文😀\r\n'.repeat(25),date:-62167219200000,messageId:'fixed@x',references:['a@x','<b@x>'],inReplyTo:'reply@x',calendar:{method:'REQUEST\r\nBcc',text:'BEGIN:VCALENDAR\nEND:VCALENDAR'},attachments:[{filename:'../中文😀'.repeat(15)+'.bin',type:'IMAGE/PNG',bytes:Uint8Array.of(0,1,128,255)},{filename:'a"b.txt',type:'multipart/evil',bytes:new Uint8Array()}]},
 {from:{name:'A',addr:'a@中文.example'},to:[],subject:'one\r\nBcc: evil@x',text:'body',calendar:{method:'PUBLISH',text:'calendar'},attachments:[{filename:'a.txt',type:'text/plain',bytes:Uint8Array.of(0,255)}]},
 {from:{name:'\uD800',addr:'a@x'},to:[],subject:'\uDFFF',text:'😀\uD800',date:0,messageId:'fixed@x'},
]
if(!lost)for(let i=0;i<120;i++)builds.push({from:{name:randomText(pick(50)),addr:randomText(pick(20))+'@example.test'},to:Array.from({length:pick(4)},()=>({name:randomText(pick(30)),addr:randomText(pick(20))+'@x'})),cc:[{name:randomText(pick(15)),addr:'c@x'}],subject:randomText(pick(250)),text:randomText(pick(400)),date:[0,-62167219200000,-62198755200000,8640000000000000,-8640000000000000,1796000000123][pick(6)],messageId:i%2?'fixed@x':'',inReplyTo:randomText(pick(20)),references:[randomText(pick(20)),randomText(pick(20))],...(i%2?{calendar:{method:randomText(pick(30)),text:randomText(pick(100))}}:{}),...(i%3?{attachments:[{filename:randomText(pick(100)),type:['IMAGE/PNG','text/plain','multipart/mixed','evil/injected;name=bad'][pick(4)],bytes:Uint8Array.from({length:pick(220)},()=>pick(256))}]}:{})})
try{for(const m of builds){entropy=1;entropyCalls=0;clockCalls=0;drop=lost&&m===builds[2];const before=rust.mimeRuntimeStats();const actual=rust.buildMessage(m);const nativeEntropy=entropyCalls,nativeClock=clockCalls;entropy=1;entropyCalls=0;clockCalls=0;const expected=reference.buildMessage(m);eq(actual,expected,'exact built RFC source');eq(nativeEntropy,entropyCalls,'exact entropy call count');eq(nativeClock,clockCalls,'exact clock call count');eq(rust.parseMessage(actual),reference.parseMessage(expected),'built content fully parses');if(!drop&&!lost&&!unavailable)assert.equal(rust.mimeRuntimeStats().compatibilityCalls,before.compatibilityCalls,'ordinary writer remains Rust')}
}finally{Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:originalRandom});Date.now=originalNow}
if(lost)assert.equal(dropped,1,'lost real final build reply injected')
if(!unavailable){const live={docId:'mime-history',v:1},history=new DocumentRuntime(live);history.commit({...live,v:2},true);eq(invokeRuntime({op:'mail.mime.parse',text:{utf16:[65536]}}),null,'invalid payload explicitly refused');const before=rust.mimeRuntimeStats().compatibilityCalls;const large='Content-Type: multipart/mixed; boundary='+('b'.repeat(16385))+'\n\nbody';eq(rust.parseMessage(large),reference.parseMessage(large),'oversized boundary atomic compatibility');assert(rust.mimeRuntimeStats().compatibilityCalls>before);eq(history.undo({...live,v:2}),live,'same native instance history after refusal');eq(history.redo(live),{...live,v:2},'same native instance redo after refusal');history.dispose();native(()=>rust.parseMessage('Subject: recovery\n\nworks'),'recovered MIME');assert(runtimeInfo().features.includes('mime-engine'))}
if(!lost&&!unavailable){
  const live={docId:'mime-resource',v:1},history=new DocumentRuntime(live);history.commit({...live,v:2},true)
  const boundary='-'.repeat(16000),overlap='Content-Type: multipart/mixed; boundary='+boundary+'\n\nx'+'-'.repeat(100000)
  const refusal=invokeRuntime({op:'mail.mime.parse',text:overlap});eq(refusal,null,'overlapping long multipart delimiters are explicitly work-bounded')
  const manyHeaders='X:\n'.repeat(21000)+'\nbody'
  eq(invokeRuntime({op:'mail.mime.parse',text:manyHeaders}),null,'header count bounded before retaining millions of structures')
  const headerFallback=rust.mimeRuntimeStats().compatibilityCalls
  eq(rust.parseMessage(manyHeaders),reference.parseMessage(manyHeaders),'many-header input retains complete original support')
  assert(rust.mimeRuntimeStats().compatibilityCalls>headerFallback)
  const base={from:{name:'A',addr:'a@x'},to:[],subject:'x',text:'x',date:0,messageId:'fixed@x'}
  const long={...base,subject:'word '.repeat(50000)}
  eq(native(()=>rust.buildMessage(long),'linear long-header folding'),reference.buildMessage(long),'large header exact fold parity')
  Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:(b:Uint8Array)=>b.fill(0x62)})
  try{for(const m of [{...base,subject:'日本語'.repeat(120000)},{...base,attachments:Array.from({length:100},(_,i)=>({filename:'長いファイル名'.repeat(600)+i,type:'application/octet-stream',bytes:Uint8Array.of(1,2,3)}))}]){
    const before=rust.mimeRuntimeStats().compatibilityCalls;eq(rust.buildMessage(m),reference.buildMessage(m),'expanded writer atomically recovers before partial results');assert(rust.mimeRuntimeStats().compatibilityCalls>before)
  }
    const calls:number[][]=[],bytes=Uint8Array.of(1,2,3)
    Object.defineProperty(bytes,'subarray',{value:(a:number,b:number)=>{calls.push([a,b]);return Uint8Array.of(9)}})
    const m={...base,attachments:[{filename:'a.bin',type:'application/octet-stream',bytes}]}
    const actual=rust.buildMessage(m),nativeCalls=calls.splice(0),expected=reference.buildMessage(m)
    eq(actual,expected,'custom byte slicing retains original attachment bytes');eq(nativeCalls,calls,'custom subarray invoked only by whole original operation')
    let byteLengthReads=0;const ordinary=Uint8Array.of(1,2,3)
    Object.defineProperty(ordinary,'byteLength',{get(){byteLengthReads++;return 3}})
    eq(rust.bytesToBinary(ordinary),reference.bytesToBinary(ordinary),'byte projection does not read unrelated byteLength getter');eq(byteLengthReads,0,'no extra byteLength access')
  }finally{Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:originalRandom})}
  eq(history.undo({...live,v:2}),live,'native history survives multipart/writer refusal');eq(history.redo(live),{...live,v:2},'native redo survives multipart/writer refusal');history.dispose();native(()=>rust.parseMessage('Subject: bounded\n\nnormal'),'same native instance after resource cases')
  const originalParse=Date.parse
  try{Date.parse=()=>{throw new Error('failed browser ISO primitive')};const raw='Date: 2026-01-01T00:00:00Z\n\nbody';eq(rust.parseMessage(raw),reference.parseMessage(raw),'parser preserves never-throws primitive-failure contract');eq(rust.summarize(raw),reference.summarize(raw),'summary preserves parser primitive-failure contract')}
  finally{Date.parse=originalParse}
  native(()=>rust.parseMessage('Subject: host recovery\n\nnormal'),'native after primitive failure')
}
{
  const base={from:{name:'Author',addr:'a@x'},to:[],subject:'Visible',text:'body',date:0,messageId:'fixed@x'}
  const capture=(f:()=>unknown)=>{try{return{value:f()}}catch(e){return{error:(e as Error).name}}}
  for(const patch of [{from:null},{from:undefined},{to:[null]},{cc:[undefined]},{attachments:[null]},{attachments:Array(1)}]){
    const m={...base,...patch} as unknown as Outgoing
    eq(capture(()=>rust.buildMessage(m)),capture(()=>reference.buildMessage(m)),'malformed outgoing retains original exception')
  }
  Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:(a:Uint8Array)=>a.fill(7)})
  try{for(const part of ['subject','from.name','from.addr','calendar.text']){
    const m={...base,from:{...base.from},calendar:{method:'REQUEST',text:'BEGIN:VCALENDAR'}}
    const [container,key]=part.split('.')
    if(key)Object.defineProperty((m as unknown as Record<string,object>)[container],key,{value:'hidden value',enumerable:false})
    else Object.defineProperty(m,part,{value:'hidden value',enumerable:false})
    eq(rust.buildMessage(m),reference.buildMessage(m),'nonenumerable outgoing fields are read by original writer')
  }
    for(const patch of [{subject:{utf16:[65,66]}},{text:Uint8Array.of(65,66)},{from:{addr:5,name:true}},{calendar:{method:5,text:{utf16:[65]}}},{references:[5,null]},{attachments:[{filename:{utf16:[65]},type:5,bytes:Uint8Array.of(1)}]},{date:'2026-12-02T00:00:00Z'}]){
      const m={...base,...patch} as unknown as Outgoing
      eq(capture(()=>rust.buildMessage(m)),capture(()=>reference.buildMessage(m)),'only actual string fields may use text wire encoding')
    }
  }finally{Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:originalRandom})}
}
if(!lost&&!unavailable){for(const mode of ['--lost-reply','--unavailable']){const child=spawnSync(process.execPath,[fileURLToPath(import.meta.url),mode],{stdio:'inherit'});assert.equal(child.status,0,mode)}}
if(survivor){eq(survivor.undo({docId:'mime-preexisting',value:2}),{docId:'mime-preexisting',value:1},'pre-existing history survives all MIME calls and lost replies');eq(survivor.redo({docId:'mime-preexisting',value:1}),{docId:'mime-preexisting',value:2},'pre-existing redo survives all MIME calls and lost replies');survivor.dispose()}
console.log(`mail Rust MIME: ${checks} exact checks ${lost?'lost reply':unavailable?'unavailable':''}`,rust.mimeRuntimeStats())
