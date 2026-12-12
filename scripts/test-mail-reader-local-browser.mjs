// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Count real requests at a loopback server, without DevTools interception of
// opaque-frame subresources. Nothing touches the internet or an actual mailbox.
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { summarize } from '../mail/src/mime.ts'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const requests = []
const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg==', 'base64')
const server = createServer((req, res) => { requests.push(req.url); res.writeHead(200, { 'Content-Type': 'image/png', 'Cache-Control': 'no-store' }); res.end(png) })
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
const origin = `http://127.0.0.1:${server.address().port}`
const raw = ['From: sender@example.test', 'To: reader@example.test', 'Subject: Image consent and keyboard', 'MIME-Version: 1.0', 'Content-Type: text/html; charset=utf-8', '',
  `<p>Reader fixture</p><img src="${origin}/one.png" width="80" height="80"><img src="${origin}/two.png" width="80" height="80"><img src="${origin}/tracker.png" width="1" height="1"><div style="background:url(${origin}/style.png)">blocked background</div><div style="height:2000px"></div>`].join('\r\n')
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } })
  const page = await context.newPage(), errors = []
  page.on('pageerror', e => errors.push(e.message))
  await page.goto(new URL('../mail/dist-single/bentoo_mail.bento.html', import.meta.url).href)
  await page.waitForFunction(() => window.bentoo?.doc)
  await page.evaluate(message => {
    const d = JSON.parse(window.bentoo.serialize())
    for (const folder of d.folders) folder.messages = []
    d.folders.find(f => f.role === 'inbox').messages.push(message)
    window.bentoo.loadDoc(JSON.stringify(d))
  }, { id: 'consent', raw, sum: summarize(raw), flags: {}, labels: [], added: 1 })
  await page.locator('.mv-row').click()
  await page.frameLocator('iframe.m-frame').getByText('Reader fixture').waitFor()
  await page.waitForTimeout(100)
  assert.deepEqual(requests, [], 'neither remote pictures, tracking pixels nor CSS fetch before consent')
  await page.locator('.mv-msg-side button').last().focus()
  let entered = false
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press('Tab')
    if (await page.evaluate(() => document.activeElement?.matches('iframe.m-frame'))) { entered = true; break }
  }
  assert(entered, 'Tab enters an opaque scriptless message')
  await page.keyboard.press('PageDown')
  await page.waitForTimeout(150)
  const frame = await (await page.$('iframe.m-frame')).contentFrame()
  assert(await frame.evaluate(() => document.scrollingElement.scrollTop > 100), 'Page Down scrolls the actual message')
  const load = page.getByRole('button', { name: 'Load for this message', exact: true })
  await load.scrollIntoViewIfNeeded()
  await page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
  await load.click()
  for (let i = 0; i < 100 && requests.length < 2; i++) await page.waitForTimeout(25)
  assert.deepEqual(requests.slice().sort(), ['/one.png', '/two.png'], 'the user gesture requests only the two permitted images')
  await page.locator('.mv-row').click()
  await page.locator('.mv-row').click()
  await page.waitForTimeout(100)
  assert.equal(requests.length, 2, 'reopening does not remember consent')
  assert.deepEqual(errors, [])
  await context.close()
  console.log('mail reader: actual loopback image consent, tracker/CSS isolation, opaque-frame keyboard scrolling and one-render consent passed')
} finally { await browser.close(); await new Promise(resolve => server.close(resolve)) }
