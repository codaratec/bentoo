// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import * as rust from '../mail/src/search.ts';
import * as reference from '../mail/src/search-reference.ts';
import { DocumentRuntime, runtimeInfo, invokeRuntime } from '../mail/src/runtime.ts';
import type { Folder, Label, StoredMessage } from '../mail/src/model.ts';
let checks=0;
function eq(a:unknown,b:unknown,label:string){checks++;assert.deepEqual(a,b,label);}
assert.equal(runtimeInfo().backend,'rust-wasm');assert(runtimeInfo().features.includes('mail-search'));
let seed=0x44c7;const rnd=(n:number)=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed%n;};
const pick=<T>(a:readonly T[])=>a[rnd(a.length)]!;
const tokens=['ana','ΣΟΣ','Σος','İSTANBUL','Straße','Kİ ſ','東京😀','\ud83d','\ude00','"two words"','-newsletter','-','--x','subject:"Board Pack"','has:cheese','has:ATTACHMENT','HAS:calendar','is:read','is:unread','in:anywhere','-in:trash','label:Travel','before:2026-02-31','after:0000-1-1','before:26-2-3','from:',':x','"unclosed phrase','\uFEFF','\u2003','\u0000','\n'];
const zones=['UTC','America/New_York','Europe/Berlin','Asia/Kathmandu','Pacific/Apia','Africa/Cairo','Australia/Lord_Howe','No/Such_Zone'];
const words=['Ana','Board Pack','newsletter','Two Words','ΣΟΣ İ','東京😀','\ud83d','Travel',''];
const labels:Label[]=[{id:'travel',name:'Travel',color:'#123456'},{id:'utf',name:'ΣΟΣ İ',color:'#123456'}];
const folder=(role:Folder['role']):Folder=>({id:role??'x',name:role==='archive'?'Travel':'Inbox',role,messages:[]});
function message(i:number):StoredMessage{return{id:`m${i}`,raw:'MIME MUST NOT CROSS JSON',sum:{subject:pick(words),fromName:pick(words),from:'Ana@example.test',to:[pick(words),'ben@example.test'],snippet:pick(words),att:rnd(3),cal:!!rnd(2),date:pick([0,-1,Date.UTC(2026,2,8)+rnd(1000000000),Date.UTC(2026,10,1)]),msgid:'',refs:[]},flags:{seen:!!rnd(2),star:!!rnd(2),draft:!!rnd(2)},labels:rnd(2)?['travel']:['utf'],added:0};}
for(let i=0;i<3000;i++){
 const source=Array.from({length:rnd(9)},()=>pick(tokens)).join(pick([' ','\t','\u3000','\u00A0']));
 const q=rust.parseQuery(source),r=reference.parseQuery(source);eq(q,r,source);eq(rust.isScoped(q),reference.isScoped(r),'scope');
 const m=message(i),f=folder(pick(['inbox','archive','trash','spam',undefined])),tz=pick(zones),body=pick(words);
 const logA:string[]=[],logB:string[]=[];
 const before=rust.searchRuntimeStats().compatibilityCalls;
 const actual=rust.matches(q,m,{folder:f,labels,tz,body:id=>{logA.push(id);return body;}});reference.searchHays.delete(m.sum);
 eq(actual,reference.matches(r,m,{folder:f,labels,tz,body:id=>{logB.push(id);return body;}}),'message '+source);
 eq(logA,logB,'lazy body callback order/multiplicity');
 eq(rust.searchRuntimeStats().compatibilityCalls,before,'ordinary match must run actual WASM');
}
for(const tz of zones)for(const d of [[2026,3,8],[2026,11,1],[2026,3,29],[2026,10,25],[2026,4,24],[2011,12,30],[0,1,1],[99,12,31],[2024,2,31],[1900,2,29]]as const)eq(rust.dayStart(...d,tz),reference.dayStart(...d,tz),'zone '+tz+JSON.stringify(d));
const chunks=['abc','İ','ΣΟΣ','😀','\ud83d','<p>Board</p>','<script>alert(1)</script>','<style>x</style>','<scripture>unclosed','&nbsp;','&amp;lt;','&amp;gt;','&LT;','\n\t\uFEFF','<','>','"a"'];
for(let i=0;i<1200;i++){const html=Array.from({length:rnd(40)},()=>pick(chunks)).join('');const text=i%3?'':Array.from({length:rnd(10)},()=>pick(chunks)).join('');const before=rust.searchRuntimeStats().compatibilityCalls;eq(rust.bodyText(text,html),reference.bodyText(text,html),'body '+JSON.stringify([text,html]));eq(rust.searchRuntimeStats().compatibilityCalls,before,'ordinary body normalization is Rust');}
for(const [text,html]of [['İ'.repeat(40001),''],[' '.repeat(40001)+'x','<p>ignored</p>'],['','a'.repeat(160001)],['','<p>'+('a&nb'+'sp;').repeat(20000)+'</p>']])eq(rust.bodyText(text!,html!),reference.bodyText(text!,html!),'UTF16 cap boundary');
const groups=Array.from({length:80},(_,i)=>Array.from({length:1+rnd(5)},(_,j)=>({msg:message(i*10+j),folder:folder(pick(['inbox','trash','archive']))})));
const bodyA:string[]=[],bodyB:string[]=[],q=rust.parseQuery('board -newsletter'),r=reference.parseQuery('board -newsletter');
const accepted=rust.matchingGroups(q,groups,{labels,tz:'UTC',body:id=>{bodyA.push(id);return 'board';}});for(const g of groups)for(const it of g)reference.searchHays.delete(it.msg.sum);
eq(accepted,groups.map(g=>g.some(it=>reference.matches(r,it.msg,{folder:it.folder,labels,tz:'UTC',body:id=>{bodyB.push(id);return 'board';}}))),'reader batch groups');eq(bodyA,bodyB,'reader batch callback order');
// Raw MIME is never even read, including unknown payload objects.
const protectedMessage=Object.defineProperty(message(99),'raw',{get(){throw Error('MIME must stay out of projection');}});
rust.matches(rust.parseQuery('is:read'),protectedMessage,{folder:folder('inbox'),labels,tz:'UTC'});
// Native and reference share only snapshot caches, preserving legacy mutation.
const cached=message(100);cached.sum.subject='first';rust.matches(rust.parseQuery('first'),cached,{folder:folder('inbox'),labels,tz:'UTC'});cached.sum.subject='changed';eq(rust.matches(rust.parseQuery('first'),cached,{folder:folder('inbox'),labels,tz:'UTC'}),true,'summary object hay remains a snapshot');
const oversized='x'.repeat(131073);eq(rust.parseQuery(oversized),reference.parseQuery(oversized),'oversized query atomic compatibility');
eq(rust.bodyText('x'.repeat(600000),''),reference.bodyText('x'.repeat(600000),''),'large source uses compatibility without sending whole message');
const journalMessage=message(300);journalMessage.sum.subject='ordinary';journalMessage.sum.fromName='';journalMessage.sum.snippet='';let bodyCalls=0;
eq(rust.matches(rust.parseQuery('needle'),journalMessage,{folder:folder('inbox'),labels,tz:'UTC',body:()=>{bodyCalls++;return 'needle'+'x'.repeat(1100000);}}),true,'oversized lazy body answer recovers atomically');eq(bodyCalls,1,'compatibility reuses already-read body without duplicating callback');
bodyCalls=0;const sentinel={reason:'body failure'};assert.throws(()=>rust.matches(rust.parseQuery('missing'),journalMessage,{folder:folder('inbox'),labels,tz:'UTC',body:()=>{bodyCalls++;throw sentinel;}}),error=>error===sentinel);eq(bodyCalls,1,'throwing body callback keeps identity and occurs once');
assert.throws(()=>rust.dayStart(Infinity,1,1,'UTC'),RangeError);
// Reject malformed search without breaking history in this same mail instance.
const state=new DocumentRuntime({docId:'live-mail',x:1});state.checkpoint({docId:'live-mail',x:1});state.commit({docId:'live-mail',x:2});
eq(invokeRuntime({op:'mail.search.match',query:{terms:[]},groups:Array.from({length:33},()=>[]),labels:[],host:[]}),null,'malformed raw search refuses');
eq(state.undo({docId:'live-mail',x:2})?.x,1,'search failure leaves document history alive');state.dispose();
const child=spawnSync(process.execPath,['--input-type=module','-e',`const s=await import('./mail/src/search.ts');const r=await import('./mail/src/search-reference.ts');globalThis.WebAssembly=undefined;for(const q of ['from:Ana','-in:trash "ΣΟΣ"','after:2026-2-31'])if(JSON.stringify(s.parseQuery(q))!==JSON.stringify(r.parseQuery(q)))process.exit(2);if(s.bodyText('','<script>x</script>A&nbsp;B')!==r.bodyText('','<script>x</script>A&nbsp;B'))process.exit(3);`],{cwd:new URL('..',import.meta.url),encoding:'utf8'});eq(child.status,0,'unavailable WASM '+child.stderr);
console.log(`mail Rust search: ${checks} checks passed; native query/match/scope/body/date, callback tapes, batch reader, UTF16, live history and unavailable-engine compatibility`);
