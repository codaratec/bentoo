#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import assert from 'node:assert/strict'
import { runtimeInfo } from '../slides/src/runtime.ts'
import { brandText } from '../kernel/src/brand.ts'
import { configureApp, appConfig } from '../kernel/src/app.ts'
import { registerI18n, setLocale, t } from '../kernel/src/i18n.ts'

assert.equal(brandText('Bento / bento/slides / bento/.'), 'bentoo / bentoo/slides / bentoo/.')
assert.equal(brandText('https://bento.page/slides https://github.com/nyblnet/bento'), 'https://bento.page/slides https://github.com/nyblnet/bento')
assert.equal(brandText('#bento-doc window.bento .bento.html bento-doc application/bento+json bento/enc'), '#bento-doc window.bento .bento.html bento-doc application/bento+json bento/enc')
assert.equal(brandText('<a href="https://bento.page">Bento</a>'), '<a href="https://bento.page">bentoo</a>')
registerI18n({ choices: [{ code: 'en', label: 'English' }, { code: 'zz', label: 'Test' }], catalogs: { zz: { 'Welcome to Bento, {name}': 'Bento — {name}' } } })
setLocale('en')
assert.equal(t('Bento opens {title}', { title: 'Bento customer report' }), 'bentoo opens Bento customer report', 'branding never rewrites user titles')
setLocale('zz')
assert.equal(t('Welcome to Bento, {name}', { name: 'Bento' }), 'bentoo — Bento', 'legacy catalog keys still resolve, values rebrand before interpolation')

const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
try {
  const host: Record<string, unknown> = {}
  Object.defineProperty(globalThis, 'window', { value: host, configurable: true })
  configureApp({ runtimeInfo, appId: 'bento-slides', appName: 'bento/slides', manifestUrl: 'https://bento.page/releases/slides/manifest.json' })
  assert.equal(appConfig().appName, 'bentoo/slides')
  assert.equal(appConfig().appId, 'bento-slides', 'release identity remains compatible')
  host.bento = { locked: true }
  assert.equal(host.bentoo, host.bento, 'renamed API follows the password gate')
  host.bento = { doc: { title: 'Bento is user content' } }
  assert.equal(host.bentoo, host.bento, 'renamed API follows replacement at unlock')
  assert.equal((host.bentoo as { runtime: { backend: string } }).runtime.backend, 'rust-wasm')
  assert.equal((host.bento as { doc: { title: string } }).doc.title, 'Bento is user content')
  assert(!Object.keys(host.bento as object).includes('runtime'), 'runtime metadata does not enter copied document data')
} finally {
  if (previous) Object.defineProperty(globalThis, 'window', previous)
  else Reflect.deleteProperty(globalThis, 'window')
}
console.log('bentoo brand: translated copy, user data, links, legacy protocols and live API alias passed')
