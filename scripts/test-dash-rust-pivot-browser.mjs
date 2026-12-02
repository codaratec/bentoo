#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Trusted actions in the freshly built, offline single-file editor.
import assert from 'node:assert/strict'
import {mkdtemp,writeFile,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {pathToFileURL} from 'node:url'
import {WASM_BASE64} from '../dash/src/runtime-bytes.generated.ts'
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright')
const browser=await chromium.launch({executablePath:process.env.CHROME_PATH,headless:true}),directory=await mkdtemp(join(tmpdir(),'dash-rust-pivot-'))
try{
  const context=await browser.newContext({viewport:{width:1440,height:1000},locale:'en-US'}),errors=[],http=[]
  await context.route(/^https?:/,route=>{http.push(route.request().url());return route.abort()})
  await context.addInitScript(()=>{window.__pivotModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__pivotModules.push(args[0].byteLength);return Reflect.construct(target,args)}})})
  const page=await context.newPage();page.on('pageerror',e=>{errors.push(e.message);console.error(e)});page.setDefaultTimeout(10000)
  await page.goto(new URL('../dash/dist-single/bentoo_dash.bento.html',import.meta.url).href)
  await page.waitForFunction(()=>!!window.bentoo?.pivotRuntime&&!!document.querySelector('.dg-cell'))
  const id=await page.evaluate(()=>window.bentoo.doc.docId)
  await page.evaluate(()=>window.bentoo.importCsv('Region,Quarter,Amount,Owner,Stage\nNorth,Q1,1,A,Open\nSouth,Q2,2,B,Open\nNorth,Q1,3,A,Lost\nNorth,Q2,4,C,Open\nSouth,Q1,5,B,Lost\nEast,Q2,6,D,Open\nEast,Q1,7,D,Open\nSouth,Q2,8,A,Open','Rust pivot.csv'))
  await page.waitForFunction(()=>window.bentoo.doc.sheets.some(s=>s.name==='Rust pivot')&&document.querySelectorAll('.dg-row[data-rid]').length===8)
  const before=await page.evaluate(()=>({source:JSON.stringify(window.bentoo.doc.sheets.find(s=>s.name==='Rust pivot')),stats:window.bentoo.pivotRuntime()}))
  await page.locator('[data-act="pivot"]').click()
  await page.waitForFunction(()=>!document.querySelector('.dx-pivotview').hidden&&document.querySelector('.dxp-r.dxp-grand'))
  const spec=()=>page.evaluate(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot)
  const initial=await spec(),amount=initial.values[0].col
  const grand=()=>page.locator('.dxp-r.dxp-grand td').allTextContents()
  const waitGrand=expected=>page.waitForFunction(expected=>[...document.querySelectorAll('.dxp-r.dxp-grand td')].at(-1)?.textContent===expected,expected)
  assert.equal((await grand()).at(-1),'36')
  await page.locator('.dpf-well[data-area="values"] .dpf-agg').first().selectOption('avg')
  await page.waitForFunction(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot.values[0].fn==='avg')
  await waitGrand('4.50')
  assert.equal((await grand()).at(-1),'4.50')
  await page.locator('[data-act="undo"]').click()
  await page.waitForFunction(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot.values[0].fn==='sum')
  await waitGrand('36')
  assert.equal((await grand()).at(-1),'36')
  await page.locator('[data-act="redo"]').click()
  await page.waitForFunction(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot.values[0].fn==='avg')
  const owner=await page.evaluate(()=>window.bentoo.doc.sheets.find(s=>s.name==='Rust pivot').columns.find(c=>c.name==='Owner').id)
  await page.locator('.dpf-well[data-area="values"] .dpf-add').selectOption(owner)
  await page.locator('.dpf-well[data-area="values"] .dpf-agg').nth(1).selectOption('countDistinct')
  await page.waitForFunction(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot.values[1].fn==='countDistinct')
  await waitGrand('4')
  assert.equal((await grand()).at(-1),'4')
  const priorDrill=await page.evaluate(()=>JSON.stringify(window.bentoo.doc))
  const priorCalls=await page.evaluate(()=>window.bentoo.pivotRuntime().rustCalls)
  await page.locator('.dxp-r.dxp-grand td').last().click()
  await page.locator('.dxp-drawer:not([hidden])').waitFor()
  assert.equal(await page.locator('.dxp-drill tbody tr').count(),8)
  assert.equal(await page.evaluate(()=>JSON.stringify(window.bentoo.doc)),priorDrill,'drill is read-only')
  assert((await page.evaluate(()=>window.bentoo.pivotRuntime().rustCalls))>priorCalls,'actual drill dispatched to Rust')
  const after=await page.evaluate(()=>({source:JSON.stringify(window.bentoo.doc.sheets.find(s=>s.name==='Rust pivot')),stats:window.bentoo.pivotRuntime(),id:window.bentoo.doc.docId,modules:window.__pivotModules,backend:window.bentoo.runtime.backend}))
  assert.equal(after.source,before.source);assert.equal(after.id,id);assert.equal(after.backend,'rust-wasm')
  assert(after.stats.rustCalls>=before.stats.rustCalls+7);assert.equal(after.stats.compatibilityCalls,0)
  assert.deepEqual(after.modules,[Buffer.from(WASM_BASE64,'base64').length])
  const file=join(directory,'saved.bento.html');await writeFile(file,await page.evaluate(()=>window.bentoo.serialize()))
  const reopened=await context.newPage();reopened.on('pageerror',e=>errors.push(e.message));await reopened.goto(pathToFileURL(file).href)
  await reopened.waitForFunction(()=>window.bentoo?.doc&&document.querySelector('.dg-cell'))
  const pivotId=await reopened.evaluate(()=>window.bentoo.doc.sheets.find(s=>s.kind==='pivot').id)
  await reopened.locator(`.dx-tab[data-sheet="${pivotId}"]`).click()
  await reopened.waitForFunction(()=>!document.querySelector('.dx-pivotview').hidden&&document.querySelector('.dxp-r.dxp-grand'))
  assert.equal((await reopened.locator('.dxp-r.dxp-grand td').allTextContents()).at(-1),'4')
  const saved=await reopened.evaluate(()=>({spec:window.bentoo.doc.sheets.find(s=>s.kind==='pivot').pivot,id:window.bentoo.doc.docId,stats:window.bentoo.pivotRuntime(),modules:window.__pivotModules}))
  assert.equal(saved.id,id);assert.equal(saved.spec.values[0].col,amount);assert.equal(saved.spec.values[0].fn,'avg');assert.equal(saved.spec.values[1].fn,'countDistinct');assert(saved.stats.rustCalls>0);assert.equal(saved.stats.compatibilityCalls,0);assert.deepEqual(saved.modules,after.modules)
  assert.deepEqual(errors,[]);assert.deepEqual(http,[])
  console.log('dash Rust pivot browser: offline default/create, average+distinct fields, real drill, one-edit undo/redo, unchanged source/identity, save/reopen, one own WASM passed',after.stats)
}finally{await browser.close();await rm(directory,{recursive:true,force:true})}
