#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Real offline editor: checkbox/search/condition/rank/multi-key ordering, with
// document identity/history and one own WASM preserved throughout.
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { WASM_BASE64 } from '../dash/src/runtime-bytes.generated.ts'
const { chromium }=await import(process.env.PLAYWRIGHT_MODULE||'playwright')
const browser=await chromium.launch({executablePath:process.env.CHROME_PATH,headless:true})
try{
  const context=await browser.newContext({viewport:{width:1440,height:1000},locale:'en-US'})
  await context.route(/^https?:/,route=>route.abort())
  await context.addInitScript(()=>{window.__filterModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__filterModules.push(args[0].byteLength);return Reflect.construct(target,args)}})})
  const page=await context.newPage(),errors=[]
  page.on('pageerror',error=>errors.push(error.message))
  await page.goto(new URL('../dash/dist-single/bentoo_dash.bento.html',import.meta.url).href)
  await page.waitForFunction(()=>!!window.bentoo?.filterRuntime&&!!document.querySelector('.dg-cell'))
  const id=await page.evaluate(()=>window.bentoo.doc.docId)
  const csv='Region,Amount,Stage\nNorth,9,Open\nSouth,10,Open\nNorth,10,Won\nNorth,100,Open\nEast,2,Lost\nSouth,100,Open\n,5,Open\nWest,,Open'
  await page.evaluate(text=>window.bentoo.importCsv(text,'Rust filter.csv'),csv)
  await page.waitForFunction(()=>window.bentoo.doc.sheets.some(sheet=>sheet.name==='Rust filter')&&document.querySelectorAll('.dg-row[data-rid]').length===8)
  const priorTitle=await page.locator('.dx-title').inputValue()
  await page.locator('.dx-title').fill('Rust filter proof');await page.locator('.dx-title').press('Tab')
  await page.waitForFunction(()=>window.bentoo.doc.title==='Rust filter proof')
  const initial=await page.evaluate(()=>{const sheet=window.bentoo.doc.sheets.find(sheet=>sheet.name==='Rust filter');return{json:JSON.stringify(window.bentoo.doc),sheetId:sheet.id,columns:Object.fromEntries(sheet.columns.map(column=>[column.name,column.id])),stats:window.bentoo.filterRuntime(),modules:window.__filterModules,backend:window.bentoo.runtime.backend}})
  assert.equal(initial.backend,'rust-wasm');assert.deepEqual(initial.modules,[Buffer.from(WASM_BASE64,'base64').length])
  const menu=async name=>{await page.locator(`.dg-filter[data-filter="${initial.columns[name]}"]`).click();await page.locator('.dfx-list').waitFor()}
  const close=async()=>{await page.keyboard.press('Escape');await page.locator('.dfx').waitFor({state:'hidden'})}
  const shown=()=>page.locator('.dfx-list .dfx-item span').allTextContents()
  await menu('Region')
  assert.deepEqual(await shown(),['East','North','South','West','(Blanks)'])
  await page.locator('.dfx-q').fill('nor');await page.waitForFunction(()=>document.querySelectorAll('.dfx-list .dfx-item').length===1);assert.deepEqual(await shown(),['North'])
  await page.locator('.dfx-q').fill('');await page.waitForFunction(()=>document.querySelectorAll('.dfx-list .dfx-item').length===5);await page.locator('.dfx-all input').uncheck()
  await page.locator('.dfx-list .dfx-item').filter({hasText:/^North$/}).locator('input').check()
  await page.waitForFunction(()=>document.querySelectorAll('.dg-row[data-rid]').length===3)
  await close();await menu('Amount');await page.locator('.dfx-op').selectOption('topN');await page.locator('.dfx-a').fill('2');await page.locator('.dfx button[data-a="apply"]').click()
  await page.waitForFunction(()=>document.querySelectorAll('.dg-row[data-rid]').length===2)
  await close();await menu('Region');assert.deepEqual(await shown(),['North','South'],'a list uses the other columns’ rank filter and ignores its own filter')
  await page.locator('.dfx button[data-a="clear"]').click()
  await page.waitForFunction(()=>document.querySelectorAll('.dg-row[data-rid]').length===8)
  await menu('Stage');await page.locator('.dfx button[data-a="asc"]').click();await close()
  await menu('Amount');await page.locator('.dfx button[data-a="desc"]').click();await close()
  const rows=await page.evaluate(columns=>[...document.querySelectorAll('.dg-row[data-rid]')].map(row=>['Region','Amount','Stage'].map(name=>row.querySelector(`.dg-cell[data-col="${columns[name]}"]`)?.textContent.trim()??'')),initial.columns)
  assert.deepEqual(rows,[['East','2','Lost'],['North','100','Open'],['South','100','Open'],['South','10','Open'],['North','9','Open'],['','5','Open'],['West','','Open'],['North','10','Won']])
  const after=await page.evaluate(()=>({json:JSON.stringify(window.bentoo.doc),id:window.bentoo.doc.docId,stats:window.bentoo.filterRuntime(),modules:window.__filterModules}))
  assert.equal(after.json,initial.json,'filtering and sorting never mutate the document')
  assert.equal(after.id,id);assert(after.stats.rustCalls>initial.stats.rustCalls+20);assert.equal(after.stats.compatibilityCalls,0);assert.deepEqual(after.modules,initial.modules)
  const directory=new URL('./.cache/filter-ui/',import.meta.url);await mkdir(directory,{recursive:true});await page.screenshot({path:fileURLToPath(new URL('grid.png',directory)),fullPage:true})
  // Store deliberately puts a one-press explanation barrier after a view
  // action. That existing guard must remain, without adding a data checkpoint.
  await page.locator('[data-act="undo"]').click();assert.equal(await page.evaluate(()=>JSON.stringify(window.bentoo.doc)),initial.json)
  await page.locator('[data-act="undo"]').click();await page.waitForFunction(title=>window.bentoo.doc.title===title,priorTitle)
  await page.locator('[data-act="redo"]').click();await page.waitForFunction(()=>window.bentoo.doc.title==='Rust filter proof')
  assert.equal(await page.evaluate(()=>window.bentoo.doc.docId),id)
  assert.deepEqual(errors,[])
  console.log('dash Rust filter browser: checkbox/search/rank/multi-key sort, unchanged document, existing view undo barrier, prior-edit undo/redo and one own WASM passed',after.stats)
}finally{await browser.close()}
