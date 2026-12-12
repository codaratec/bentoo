#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Real packaged notes: live derived answers, trusted edits, undo and offline save.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const shell=process.env.SPACES_SHELL||new URL('../spaces/dist-single/bentoo_spaces.bento.html',import.meta.url).href
let checks=0
const eq=(a,b,s)=>{assert.deepStrictEqual(a,b,s);checks++}
const ok=(a,s)=>{assert.ok(a,s);checks++}
const browser=await chromium.launch({executablePath:process.env.CHROME_PATH,headless:true})
const errors=[],network=[]
function initialize({unavailable}){
  localStorage.setItem('bento-auto-check','off');localStorage.removeItem('bento-lang')
  window.__calcFiles=[]
  window.showSaveFilePicker=async()=>({name:'calc.bento.html',async createWritable(){return{async write(blob){window.__calcFiles.push(await blob.text())},async close(){}}}})
  window.__calcProbe={instances:0,requests:0,failed:[],lose:false,lost:false}
  if(unavailable){window.WebAssembly=undefined;return}
  const Original=WebAssembly.Instance
  WebAssembly.Instance=function(...args){
    const instance=Reflect.construct(Original,args),ex=instance.exports,decoder=new TextDecoder(),probe=window.__calcProbe
    probe.instances++
    return{exports:{...ex,bentoo_dispatch(ptr,len){
      const request=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,ptr,len)))
      const result=ex.bentoo_dispatch(ptr,len),size=ex.bentoo_result_len()
      if(request.op==='spaces.calc'){
        probe.requests++
        const reply=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,result,size)))
        if(!reply.ok)probe.failed.push(reply.error)
        if(probe.lose){probe.lose=false;probe.lost=true;ex.bentoo_free(result,size);throw new Error('test: lost calculator reply')}
      }
      return result
    }}}
  }
  Object.setPrototypeOf(WebAssembly.Instance,Original);WebAssembly.Instance.prototype=Original.prototype
}
const answer=(page,id)=>page.locator(`[data-block-id="${id}"] .sp-ans`).textContent()
async function open(context,url=shell){const p=await context.newPage();p.on('pageerror',e=>errors.push(e.message));p.on('dialog',d=>d.accept());await p.goto(url);await p.waitForFunction(()=>window.bento?.doc);return p}
try{
  for(const scenario of [{locale:'zh-CN',timezoneId:'Asia/Shanghai'},{locale:'en-US',timezoneId:'America/Los_Angeles'},{locale:'de-DE',timezoneId:'Europe/Berlin',unavailable:true}]){
    const context=await browser.newContext({...scenario,viewport:{width:1400,height:1000}})
    await context.route(/^https?:/,r=>{network.push(r.request().url());return r.abort()})
    await context.addInitScript(initialize,{unavailable:!!scenario.unavailable})
    const page=await open(context),identity=await page.evaluate(()=>window.bento.doc.docId)
    await page.evaluate(()=>{
      const d=JSON.parse(JSON.stringify(window.bento.doc))
      d.pages=[{id:'notes',title:'Rust calculator',blocks:[
        ['def','budget = 5000'],['percent','budget * 0.3 ='],['a','120'],['b','45'],['c','350'],['sum','sum above ='],['unit','2 km in m ='],['clock','9:30 + 45 min ='],['date','2026-03-08 + 1 week ='],['ghost','2 * 3']
      ].map(([id,html])=>({id,type:'p',html}))}];d.home='notes'
      window.bento.loadDoc(JSON.stringify(d));location.hash='#p/notes'
    })
    await page.waitForSelector('[data-block-id="percent"] .sp-ans')
    eq(await page.evaluate(()=>window.bento.i18n.locale()),'en','English app locale in foreign browser')
    eq(await answer(page,'percent'),'1,500','Rust variable/percent answer')
    eq(await answer(page,'sum'),'515','contiguous figures')
    eq(await answer(page,'unit'),'2,000 m','unit conversion')
    eq(await answer(page,'clock'),'10:15','clock math')
    eq(await answer(page,'date'),'2026-03-15','local-calendar date math')
    eq(await page.evaluate(()=>window.bento.calc('budget * 0.3','notes')),{value:1500,text:'1,500'},'public API uses same native page context')
    const def=page.locator('[data-edit="def"]')
    await def.fill('budget = 6000');await def.press('Tab')
    eq(await page.evaluate(()=>window.bento.calc('budget * 0.3','notes')),{value:1800,text:'1,800'},'trusted edit updates native context immediately')
    // The original editor redraws derived answers on a page paint. Enter/leave
    // its real reading view rather than inventing a new keystroke repaint rule.
    await page.getByRole('button',{name:'Reading view',exact:true}).click()
    eq(await answer(page,'percent'),'1,800','reading view derives downstream answers')
    await page.getByRole('button',{name:'Reading view',exact:true}).click()
    await page.evaluate(()=>window.bento.undo());eq(await answer(page,'percent'),'1,500','existing scoped undo restores definition')
    await page.evaluate(()=>window.bento.redo());eq(await answer(page,'percent'),'1,800','redo recalculates answer')
    const ghost=page.locator('[data-edit="ghost"]')
    await ghost.fill('2 * 4');await page.waitForSelector('.sp-preview')
    ok((await page.locator('.sp-preview').textContent()).includes('8'),'native ghost preview')
    await ghost.press('Tab');await page.waitForSelector('[data-block-id="ghost"] .sp-ans')
    eq(await answer(page,'ghost'),'8','Tab commits the expression')
    ok(await page.evaluate(()=>window.bento.doc.pages[0].blocks.find(b=>b.id==='ghost').html.includes('=')&&!window.bento.doc.pages[0].blocks.find(b=>b.id==='ghost').html.includes('8')),'document retains source, not derived result')
    if(!scenario.unavailable){
      const probe=await page.evaluate(()=>({...window.__calcProbe,stats:window.bento.calcRuntime()}))
      eq(probe.instances,1,'exactly one own application module');ok(probe.requests>50,'actual UI calls enter Rust');eq(probe.stats.compatibility,0,'ordinary UI has no compatibility calls');eq(probe.failed,[],'no native refusal')
      await page.evaluate(()=>{window.__calcProbe.lose=true})
      eq(await page.evaluate(()=>window.bento.calc('2^10')),{value:1024,text:'1,024'},'lost native reply recovers complete original expression')
      ok(await page.evaluate(()=>window.__calcProbe.lost),'real reply fault injected')
      eq(await page.evaluate(()=>window.bento.calc('2^11')),{value:2048,text:'2,048'},'same native instance remains usable')
    }else eq(await page.evaluate(()=>window.__calcProbe.instances),0,'unsupported browser preserves features')
    eq(await page.evaluate(()=>window.bento.doc.docId),identity,'identity never changes')
    await page.keyboard.press('Control+s');await page.waitForFunction(()=>window.__calcFiles.length>0)
    const html=await page.evaluate(()=>window.__calcFiles.at(-1)),cache=new URL('./.cache/',import.meta.url)
    mkdirSync(cache,{recursive:true});const file=fileURLToPath(new URL(`spaces-calc-${scenario.timezoneId.replaceAll('/','-')}.bento.html`,cache));writeFileSync(file,html)
    const reopened=await open(context,pathToFileURL(file).href)
    await reopened.waitForSelector('[data-block-id="percent"] .sp-ans');eq(await answer(reopened,'percent'),'1,800','single file save/reopen recalculates');eq(await reopened.evaluate(()=>window.bento.doc.docId),identity,'saved identity preserved')
    await context.close()
  }
  eq(errors,[],'no uncaught errors');eq(network,[],'no network/Node runtime');console.log(`spaces calculator browser: ${checks}/${checks} checks passed; trusted edits, preview, undo, save/reopen, own WASM and failure recovery`)
}finally{await browser.close()}
