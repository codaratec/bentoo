#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Eight actual packaged editors, offline. Count module compilation so a suite
// registry cannot secretly instantiate every app's module in one document.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { embeddedRuntime } from './lib/runtime-artifacts.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const shells = [
  'slides/dist-single/bentoo_slides.bento.html', 'spaces/dist-single/bentoo_spaces.bento.html',
  'dash/dist-single/bentoo_dash.bento.html', 'type/dist-single/bentoo_type.bento.html',
  'draw/dist-single/bentoo_draw.bento.html', 'form/dist-single/bentoo_form.bento.html',
  'talk/dist-single/bentoo_talk.bento.html', 'mail/dist-single/bentoo_mail.bento.html',
]
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true })
try {
  for (const shell of shells) {
    const app = shell.split('/')[0]
    const { constants } = embeddedRuntime(readFileSync(join(root, app, 'src/runtime-bytes.generated.ts'), 'utf8'))
    const context = await browser.newContext({ locale: 'zh-CN', viewport: { width: 1440, height: 1000 } })
    const errors = [], modules = []
    await context.route(/^https?:/, route => {
      if (/\.wasm(?:[?#]|$)/.test(route.request().url())) modules.push(route.request().url())
      return route.abort()
    })
    await context.addInitScript(() => {
      window.__compiledBentooModules = 0
      window.__compiledBentooBytes = []
      WebAssembly.Module = new Proxy(WebAssembly.Module, {
        construct(target, args) {
          window.__compiledBentooModules++
          window.__compiledBentooBytes.push(args[0].byteLength)
          return Reflect.construct(target, args)
        },
      })
    })
    const page = await context.newPage()
    page.on('pageerror', error => errors.push(error.message))
    await page.goto(pathToFileURL(join(root, shell)).href)
    await page.waitForFunction(() => window.bentoo?.runtime)
    await page.waitForFunction(() => {
      const splash = document.getElementById('bento-splash')
      return !splash || splash.hidden || getComputedStyle(splash).display === 'none'
    })
    const state = await page.evaluate(() => ({
      runtime: window.bentoo.runtime,
      locale: window.bentoo.i18n?.locale(),
      modules: window.__compiledBentooModules,
      bytes: window.__compiledBentooBytes,
      alias: window.bentoo === window.bento,
    }))
    assert.equal(state.runtime.app, app)
    assert.equal(state.runtime.name, `bentoo/${app}/runtime`)
    assert.equal(state.runtime.wasmSha256, constants.WASM_SHA256, `${app} embeds its current app-specific module`)
    assert.equal(state.runtime.backend, 'rust-wasm')
    assert.equal(state.modules, 1, `${app} compiles exactly one module`)
    assert.deepEqual(state.bytes, [Buffer.from(constants.WASM_BASE64, 'base64').length])
    assert.equal(state.alias, true)
    if (state.locale !== undefined) assert.equal(state.locale, 'en', `${app} starts in English`)
    assert.deepEqual(modules, [], `${app} does not fetch WASM`)
    assert.deepEqual(errors, [], `${app} has no uncaught page errors`)
    console.log(`bentoo/${app}: offline startup, one own WASM (${state.bytes[0]} bytes), English and compatible API passed`)
    await context.close()
  }
} finally { await browser.close() }
