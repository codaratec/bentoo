// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Real file chooser -> stored MIME summary -> opaque reader/attachment -> real
// composer/download/draft. Interception observes the shipping ABI only.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import * as reference from '../mail/src/mime-reference.ts'
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright')
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_PATH})
const binary=s=>Buffer.from(s,'utf8').toString('latin1')
const first=binary(['From: =?UTF-8?B?5Lit5paH?= <ANA@EXAMPLE.TEST>','To: reader@example.test','Subject: =?UTF-8?B?UnVzdCBNSU1FIOa1i+ivlQ==?=','Message-ID: <native-mime-one@example.test>','Date: Fri, 1 Jan 2021 09:00:00 +0000','Content-Type: multipart/mixed; boundary=outer','','--outer','Content-Type: multipart/alternative; boundary=inner','','--inner','Content-Type: text/plain; charset=utf-8','','Rust MIME 中文 body','--inner','Content-Type: text/html; charset=utf-8','','<p>Rust MIME 中文 body</p><script>window.MimeExecuted=true</script><img src="https://mime.invalid/never.png">','--inner--','--outer',"Content-Type: application/octet-stream; name*=utf-8''%E4%B8%AD%E6%96%87.bin",'Content-Disposition: attachment', 'Content-Transfer-Encoding: base64','','AAEC/w==','--outer--',''].join('\r\n'))
const second='From: a@example.test\nTo: reader@example.test\nSubject: mbox second\nMessage-ID: <native-mime-two@example.test>\n\n>From escaped\n'
const mbox='From one now\r\n'+first+'\r\nFrom two now\n'+second
const expected=reference.splitMbox(mbox)
try{
  const context=await browser.newContext({viewport:{width:1280,height:900}}),requests=[],errors=[]
  await context.route(/^https?:/,route=>{requests.push(route.request().url());return route.abort()})
  await context.routeWebSocket(/.*/,socket=>{requests.push(socket.url());socket.close()})
  const page=await context.newPage();page.on('pageerror',error=>errors.push(String(error)))
  await page.addInitScript(()=>{
    window.__mimeProof={modules:0,completed:{},refused:0}
    WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__mimeProof.modules++;return Reflect.construct(target,args)}})
    WebAssembly.Instance=new Proxy(WebAssembly.Instance,{construct(target,args){const instance=Reflect.construct(target,args),e={...instance.exports},dispatch=e.bentoo_dispatch
      if(dispatch)e.bentoo_dispatch=(p,n)=>{const decoder=new TextDecoder(),q=JSON.parse(decoder.decode(new Uint8Array(e.memory.buffer,p,n))),out=dispatch(p,n);if(q.op.startsWith('mail.mime.')){const r=JSON.parse(decoder.decode(new Uint8Array(e.memory.buffer,out,e.bentoo_result_len())));if(Object.hasOwn(r,'result'))window.__mimeProof.completed[q.op]=(window.__mimeProof.completed[q.op]||0)+1;if(!r.ok)window.__mimeProof.refused++}return out}
      return new Proxy(instance,{get(target,key){return key==='exports'?e:Reflect.get(target,key,target)}})
    }})
  })
  await page.goto(process.env.MAIL_SHELL||new URL('../mail/dist-single/bentoo_mail.bento.html',import.meta.url).href)
  await page.waitForFunction(()=>window.bentoo?.doc)
  const id=await page.evaluate(()=>{const doc=JSON.parse(bentoo.serialize());for(const f of doc.folders)f.messages=[];bentoo.loadDoc(JSON.stringify(doc));window.__mimeProof.completed={};return doc.docId})
  const chooser=page.waitForEvent('filechooser');await page.locator('.mv-import-btn').click();await(await chooser).setFiles({name:'native.eml',mimeType:'message/rfc822',buffer:Buffer.from(mbox,'latin1')})
  await page.waitForFunction(()=>bentoo.doc.folders.flatMap(f=>f.messages).length===2)
  const imported=await page.evaluate(()=>bentoo.doc.folders.flatMap(f=>f.messages).map(m=>({raw:m.raw,sum:m.sum})))
  assert.deepEqual(imported.map(m=>m.raw),expected,'real mbox importer retains exact unescaped binary source')
  assert.deepEqual(imported.map(m=>m.sum),expected.map(reference.summarize),'real import summaries match frozen parser')
  assert.equal(await page.evaluate(()=>bentoo.store.undo()),true);assert.equal(await page.evaluate(()=>bentoo.doc.folders.flatMap(f=>f.messages).length),0)
  assert.equal(await page.evaluate(()=>bentoo.store.redo()),true);assert.equal(await page.evaluate(()=>bentoo.doc.folders.flatMap(f=>f.messages).length),2)
  await page.locator('.mv-row').filter({hasText:'Rust MIME'}).click()
  await page.frameLocator('iframe.m-frame').getByText('Rust MIME 中文 body').waitFor()
  assert.equal(await page.locator('iframe.m-frame').getAttribute('sandbox'),'')
  assert.equal(await page.evaluate(()=>window.MimeExecuted),undefined)
  const attachment=page.waitForEvent('download');await page.locator('button.mv-att').filter({hasText:'中文.bin'}).click();const saved=await attachment
  assert.equal(saved.suggestedFilename(),'中文.bin');assert.deepEqual(readFileSync(await saved.path()),Buffer.from([0,1,2,255]))
  await page.locator('.mv-msg-side').getByRole('button',{name:'More',exact:true}).click()
  const source=page.waitForEvent('download');await page.getByRole('menuitem',{name:'Export .eml',exact:true}).click();const exported=await source
  assert.deepEqual(readFileSync(await exported.path()),Buffer.from(expected[0],'latin1'),'actual source download is byte exact')
  await page.getByRole('button',{name:'New message',exact:true}).click()
  if(await page.locator('.mv-fromdlg').count()){await page.getByLabel('Your name',{exact:true}).fill('Native Author');await page.getByLabel('Your address',{exact:true}).fill('author@example.test');await page.getByRole('button',{name:'Continue',exact:true}).click()}
  await page.locator('.mv-compose').waitFor();await page.locator('.mv-compose').getByLabel('To',{exact:true}).fill('中文 <to@example.test>');await page.locator('.mv-compose').getByLabel('Subject',{exact:true}).fill('MIME authored 中文');await page.getByLabel('Message',{exact:true}).fill('First line\n中文 😀\nFrom next')
  const outgoing=page.waitForEvent('download');await page.getByRole('button',{name:'Download .eml',exact:true}).click();const eml=readFileSync(await(await outgoing).path()).toString('latin1');const parsed=reference.parseMessage(eml)
  assert.equal(parsed.subject,'MIME authored 中文');assert.equal(parsed.text,'First line\n中文 😀\nFrom next');assert.deepEqual(parsed.to,[{name:'中文',addr:'to@example.test'}])
  await page.getByRole('button',{name:'Save draft',exact:true}).click();const draft=await page.evaluate(()=>bentoo.doc.folders.find(f=>f.role==='drafts').messages.at(-1))
  assert.equal(reference.parseMessage(draft.raw).subject,'MIME authored 中文');assert.deepEqual(draft.sum,reference.summarize(draft.raw))
  const snapshot=await page.evaluate(()=>bentoo.serialize());await page.evaluate(json=>bentoo.loadDoc(json),snapshot);assert.equal(await page.evaluate(()=>bentoo.doc.docId),id)
  const proof=await page.evaluate(()=>({...window.__mimeProof,runtime:bentoo.runtime,doc:bentoo.serialize()}))
  assert.equal(proof.modules,1);assert.equal(proof.runtime.app,'mail');assert(proof.runtime.features.includes('mime-engine'));assert.equal(proof.refused,0)
  for(const op of ['bytesToBinary','looksMbox','splitMbox','summarize','parse','addresses','build','binaryToBytes'])assert(proof.completed['mail.mime.'+op]>0,'live call path '+op)
  assert.deepEqual(requests,[]);assert.deepEqual(errors,[]);assert(!/__mimeProof/.test(proof.doc),'ephemeral bridge proof is not persisted')
  console.log('mail MIME browser: real chooser/mbox/Unicode summaries/opaque reader/binary attachment/source export/composer/draft/download/undo/redo/save-reopen; one own WASM and zero network',proof.completed)
  await context.close()
}finally{await browser.close()}
