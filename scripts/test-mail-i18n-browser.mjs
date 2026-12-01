// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict'
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
try {
  const context = await browser.newContext({ locale: 'zh-CN', viewport: { width: 1440, height: 1000 } })
  await context.route(/^https?:/, route => route.abort())
  await context.addInitScript(() => {
    const set = window.setInterval, clear = window.clearInterval
    window.__mailClocks = new Set()
    window.setInterval = (...args) => { const id = set(...args); window.__mailClocks.add(id); return id }
    window.clearInterval = id => { window.__mailClocks.delete(id); return clear(id) }
  })
  const page = await context.newPage(), errors = []
  page.on('pageerror', e => errors.push(e.message))
  await page.goto(new URL('../mail/dist-single/bentoo_mail.bento.html', import.meta.url).href)
  await page.waitForFunction(() => window.bentoo?.doc)
  await page.getByTitle('New message (c)', { exact: true }).waitFor()
  assert.equal(await page.evaluate(() => window.bentoo.i18n.locale()), 'en')
  assert.equal(await page.locator('.m-language').inputValue(), 'en')
  assert.equal(await page.locator('html').getAttribute('lang'), 'en')
  assert(await page.getByTitle('New message (c)', { exact: true }).isVisible())
  const originalTitle = await page.evaluate(() => window.bentoo.doc.title)
  // A user title and folder named like chrome must never be translated.
  const before = await page.evaluate(() => {
    window.bentoo.store.commit(doc => { doc.title = 'Save'; doc.folders.push({ id: 'custom', name: 'New message', messages: [] }) })
    const store = window.bentoo.store, on = store.on.bind(store)
    window.__mailSubscriptions = 0
    store.on = fn => {
      const off = on(fn); window.__mailSubscriptions++
      return () => { window.__mailSubscriptions--; off() }
    }
    return { doc: window.bentoo.serialize(), rev: store.rev, dirty: store.dirty }
  })
  await page.locator('.m-language').selectOption('zh-Hans')
  assert.equal(await page.locator('html').getAttribute('lang'), 'zh-Hans')
  assert(await page.getByTitle('写邮件 (c)', { exact: true }).isVisible())
  assert(await page.getByRole('button', { name: '日历', exact: true }).isVisible())
  assert.equal(await page.locator('.m-title').textContent(), 'Save')
  assert((await page.locator('.mv-side-item').allTextContents()).some(text => text === 'New message'))
  assert.deepEqual(await page.evaluate(() => ({ doc: window.bentoo.serialize(), rev: window.bentoo.store.rev, dirty: window.bentoo.store.dirty })), before)
  // No repeated keyboard handlers, subscriptions, interval clocks or overlays.
  for (let i = 0; i < 6; i++) {
    await page.locator('.m-language').selectOption(i % 2 ? 'zh-Hans' : 'en')
    assert.equal(await page.evaluate(() => window.__mailSubscriptions), 3)
    assert.equal(await page.evaluate(() => window.__mailClocks.size), 1)
    assert.equal(await page.locator('.m-bar').count(), 1)
    assert.equal(await page.locator('.m-toast').count(), 1)
    assert.equal(await page.locator('.m-alert').count(), 1)
  }
  assert.equal(await page.evaluate(() => window.bentoo.store.undo()), true)
  assert.equal(await page.evaluate(() => window.bentoo.doc.title), originalTitle, 'a language switch never consumes an undo step')
  assert.equal(await page.evaluate(() => window.bentoo.store.redo()), true)
  assert.equal(await page.evaluate(() => window.bentoo.doc.title), 'Save')
  await page.locator('.mv-row').first().click()
  const subject = await page.locator('.mv-subject').textContent()
  const seenRevision = await page.evaluate(() => window.bentoo.store.rev)
  await page.locator('.m-language').selectOption('en')
  assert.equal(await page.locator('.mv-subject').textContent(), subject, 'the open conversation remains open')
  assert.equal(await page.evaluate(() => window.bentoo.store.rev), seenRevision)
  // A pending search edit survives, even before its debounce fires.
  await page.locator('.mv-search-input').fill('from:ana')
  await page.locator('.m-language').selectOption('en')
  assert.equal(await page.locator('.mv-search-input').inputValue(), 'from:ana')
  await page.locator('.mv-search-input').fill('')
  await page.locator('.mv-search-input').press('Enter')
  await page.getByTitle('New message (c)', { exact: true }).click()
  // Switching with an unfinished modal is refused without destroying it.
  const modalBefore = await page.locator('.mv-overlay').innerText()
  await page.evaluate(() => window.bentoo.i18n.setLocale('zh-Hans'))
  assert.equal(await page.evaluate(() => window.bentoo.i18n.locale()), 'en')
  assert.equal(await page.locator('.mv-overlay').innerText(), modalBefore)
  await page.keyboard.press('Escape')
  // Language choice persists; document data remains independent of it.
  await page.locator('.m-language').selectOption('zh-Hans')
  await page.evaluate(() => window.bentoo.store.markSaved())
  await page.reload()
  await page.waitForFunction(() => window.bentoo?.doc)
  assert.equal(await page.locator('.m-language').inputValue(), 'zh-Hans')
  assert(await page.getByTitle('写邮件 (c)', { exact: true }).isVisible())
  await page.getByRole('button', { name: '日历', exact: true }).click()
  assert((await page.locator('.cal-root').innerText()).includes('日程'))
  assert.deepEqual(errors, [])
  await context.close()
  console.log('mail language: English default, embedded Chinese mail/calendar, live switching, document/undo preservation, pending search, modal protection and lifecycle cleanup passed')
} finally { await browser.close() }
