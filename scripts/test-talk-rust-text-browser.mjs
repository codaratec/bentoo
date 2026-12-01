#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Real standalone UI. Count actual text dispatches and corrupt one complete
// native reply to prove whole-operation recovery without changing the file.
import assert from 'node:assert/strict'
import {mkdir,writeFile} from 'node:fs/promises'
import {fileURLToPath} from 'node:url'
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright')
const browser=await chromium.launch({executablePath:process.env.CHROME_PATH,headless:true})
let checks=0
const ok=(condition,message)=>{assert(condition,message);checks++}
try{
  const context=await browser.newContext({locale:'zh-CN',viewport:{width:1440,height:1000}})
  const network=[],errors=[]
  await context.route(/^https?:/,r=>{network.push(r.request().url());return r.abort()})
  await context.routeWebSocket(/.*/,ws=>{network.push(ws.url());ws.close()})
  await context.addInitScript(()=>{
    window.__textModules=[];window.__textOps=[];window.__textInputs=[];window.__failText=''
    WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(T,args){window.__textModules.push(args[0].byteLength);return Reflect.construct(T,args)}})
    WebAssembly.Instance=new Proxy(WebAssembly.Instance,{construct(T,args){
      const instance=Reflect.construct(T,args), original=instance.exports, wrapped={...original}
      wrapped.bentoo_dispatch=(pointer,length)=>{
        const request=JSON.parse(new TextDecoder().decode(new Uint8Array(original.memory.buffer,pointer,length)))
        const result=original.bentoo_dispatch(pointer,length)
        if(request.op?.startsWith('talk.text.')){
          window.__textOps.push(request.op);window.__textInputs.push(JSON.stringify(request))
          if(window.__failText===request.op){
            window.__failText='';const size=original.bentoo_result_len(), bytes=new Uint8Array(original.memory.buffer,result,size)
            const invalid=new TextEncoder().encode('{"ok":false}')
            if(size>=invalid.length){bytes.fill(32);bytes.set(invalid)}
          }
        }
        return result
      }
      return {exports:wrapped}
    }})
  })
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message))
  await page.goto(new URL('../talk/dist-single/bentoo_talk.bento.html',import.meta.url).href)
  await page.waitForFunction(()=>!!window.bentoo?.textRuntime)
  const initial=await page.evaluate(()=>({id:window.bentoo.doc.docId,locale:window.bentoo.i18n.locale(),runtime:window.bentoo.runtime,stats:window.bentoo.textRuntime(),modules:window.__textModules}))
  ok(initial.locale==='en','English is default even in a Chinese browser')
  ok(initial.runtime.backend==='rust-wasm'&&initial.runtime.features.includes('message-text'),'message parser is in the own Rust module')
  ok(initial.modules.length===1,'one own WASM module')
  ok(initial.stats.compatibilityCalls===0&&initial.stats.rustCalls>0,'starter messages already execute Rust')
  await page.evaluate(()=>{
    const d=JSON.parse(JSON.stringify(window.bentoo.doc));delete d.collab
    d.channels=[{id:'c-general',name:'general',messages:[
      {id:'ann-root',by:'author-ann',name:'Ann Lee',at:1,text:'reference root'},
      {id:'file-only',by:'author-ann',name:'Ann Lee',at:2,text:'',files:[{key:'ref',name:'report-needle.pdf',mime:'application/pdf',size:1}]},
    ]}]
    d.assets={secret:'POOL_BYTES_MUST_STAY_OUT_OF_TEXT_REQUESTS'}
    window.bentoo.loadDoc(d)
  })
  const displayDates=async()=>page.evaluate(()=>[document.querySelector('.tk-day')?.textContent,document.querySelector('#tkList time')?.textContent,document.querySelector('#tkList time')?.title])
  const expectedDates=async code=>page.evaluate(code=>{const d=new Date(1);return[d.toLocaleDateString(code,{weekday:'short',day:'numeric',month:'short',year:'numeric'}),d.toLocaleTimeString(code,{hour:'2-digit',minute:'2-digit'}),d.toLocaleString(code)]},code)
  assert.deepEqual(await displayDates(),await expectedDates('en'));checks++
  const beforeLocale=await page.evaluate(()=>JSON.stringify(window.bentoo.doc))
  await page.evaluate(()=>window.bentoo.i18n.setLocale('de'))
  assert.deepEqual(await displayDates(),await expectedDates('de'));checks++
  await page.evaluate(()=>window.bentoo.i18n.setLocale('x-pseudo'))
  assert.deepEqual(await displayDates(),await expectedDates('en'));checks++
  await page.evaluate(()=>window.bentoo.i18n.setLocale('en'))
  ok(await page.evaluate(()=>JSON.stringify(window.bentoo.doc))===beforeLocale,'date locale changes neither document nor identity')
  const text='native **bold** and *italic* ~~strike~~ `code` https://example.test/a_(b). <img src=x onerror=window.__pwned=1>'
  await page.fill('#tkInput',text);await page.press('#tkInput','Enter')
  await page.waitForSelector('.bkd-card input')
  await page.fill('.bkd-card input','WASM Author');await page.press('.bkd-card input','Enter')
  await page.waitForFunction(t=>window.bentoo.doc.channels[0].messages.at(-1)?.text===t,text)
  const posted=await page.evaluate(()=>window.bentoo.doc.channels[0].messages.at(-1).id)
  const row=page.locator(`#tkList .tk-msg[data-id="${posted}"]`)
  ok(await row.locator('strong').textContent()==='bold','native bold tree is rendered as a real strong node')
  ok(await row.locator('em').textContent()==='italic','native italic tree is rendered')
  ok(await row.locator('code').textContent()==='code','native inline code is rendered')
  ok(await row.locator('a').getAttribute('href')==='https://example.test/a_(b)','native URL punctuation and balanced parentheses survive')
  ok(await row.locator('img').count()===0&&await page.evaluate(()=>window.__pwned===undefined),'hostile message text stays text')
  await page.fill('#tkSearch','report-needle')
  await page.waitForSelector('.tk-hit')
  ok(await page.locator('.tk-hit').count()===1,'native search includes attachment file names')
  await page.fill('#tkSearch','native bold')
  ok(await page.locator('.tk-hit').count()===1,'native all-word search finds rendered message')
  const beforeFailure=await page.evaluate(()=>window.bentoo.textRuntime())
  await page.evaluate(()=>window.__failText='talk.text.search')
  await page.fill('#tkSearch','native')
  ok(await page.locator('.tk-hit').count()===1,'a lost native reply recovers the same complete search result')
  const failed=await page.evaluate(()=>window.bentoo.textRuntime())
  ok(failed.compatibilityCalls===beforeFailure.compatibilityCalls+1,'the fault really exercised compatibility')
  await page.fill('#tkSearch','native bold')
  const resumed=await page.evaluate(()=>window.bentoo.textRuntime())
  ok(resumed.rustCalls>failed.rustCalls&&resumed.lastBackend==='rust-wasm','next search resumes the Rust engine')
  await page.press('#tkSearch','Escape')
  await page.locator('#tkInput').pressSequentially('hey @Ann')
  await page.waitForSelector('#tkComposer .tk-mentions')
  await page.press('#tkInput','Tab');await page.locator('#tkInput').pressSequentially('look');await page.press('#tkInput','Enter')
  await page.waitForFunction(()=>window.bentoo.doc.channels[0].messages.at(-1)?.text==='hey @Ann Lee look')
  const mention=await page.evaluate(()=>{const m=window.bentoo.doc.channels[0].messages.at(-1);return{ids:m.mentions,runs:[...document.querySelectorAll(`#tkList .tk-msg[data-id="${m.id}"] .tk-at`)].map(n=>n.textContent)}})
  ok(JSON.stringify(mention.ids)==='["author-ann"]'&&mention.runs.join()==='@Ann Lee','trusted mention selection stores native matched ids and draws the exact name')
  await page.evaluate(id=>window.bentoo.edit(id,'edited **native**'),posted)
  await page.fill('#tkSearch','edited native')
  ok(await page.locator('.tk-hit').count()===1,'editing invalidates the searchable projection')
  const state=await page.evaluate(()=>({id:window.bentoo.doc.docId,ops:window.__textOps,inputs:window.__textInputs,stats:window.bentoo.textRuntime()}))
  for(const op of ['parse','plain','people','splitMentions','mentionIds','search'])ok(state.ops.includes('talk.text.'+op),`${op} uses actual owned-buffer dispatch in the UI`)
  ok(!state.inputs.some(s=>s.includes('POOL_BYTES_MUST_STAY_OUT')),'text RPC excludes the file pool')
  ok(state.id===initial.id,'editing preserves document identity')
  const directory=new URL('./.cache/talk-text-ui/',import.meta.url);await mkdir(directory,{recursive:true})
  const file=new URL('saved.bento.html',directory);await writeFile(file,await page.evaluate(()=>window.bentoo.serialize()))
  await page.press('#tkSearch','Escape');await page.screenshot({path:fileURLToPath(new URL('talk.png',directory)),fullPage:true})
  const reopened=await context.newPage();reopened.on('pageerror',e=>errors.push(e.message));await reopened.goto(file.href)
  await reopened.waitForFunction(()=>!!window.bentoo?.textRuntime)
  ok(await reopened.evaluate(id=>window.bentoo.doc.docId===id,initial.id),'saved file reopens with the same identity')
  await reopened.fill('#tkSearch','edited native')
  ok(await reopened.locator('.tk-hit').count()===1,'offline reopened file searches through Rust')
  ok(await reopened.evaluate(()=>window.__textModules.length===1&&window.bentoo.textRuntime().compatibilityCalls===0),'reopened ordinary messages need no fallback or extra module')
  ok(await reopened.evaluate(()=>window.bentoo.i18n.locale()==='en'),'English selection persists across reopening')
  ok(network.length===0&&errors.length===0,JSON.stringify({network,errors}))
  console.log(`talk Rust text browser: ${checks} checks passed; trusted formatting/mentions/search/edit/save/reopen and lost-reply recovery`)
}finally{await browser.close()}
