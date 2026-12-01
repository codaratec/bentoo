#!/usr/bin/env node
// First-run language, saved choices, English fallback and explicit automatic mode.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = dirname(dirname(fileURLToPath(import.meta.url)))
const source = readFileSync(join(root, 'home/webext/src/i18n.js'), 'utf8')
const en = JSON.parse(readFileSync(join(root, 'home/webext/_locales/en/messages.json'), 'utf8'))
let saved = null
let brokenStore = false
let writes = []
let loads = []
const catalogs = new Map([['en', { ...en, testGreeting: { message: 'Hello $1' } }]])
globalThis.__bentooI18nTest = {
  GRANT: 'grant',
  get: async () => { if (brokenStore) throw new Error('unavailable'); return saved },
  put: async (_store, key, value) => { saved = value; writes.push([key, value]) },
}
globalThis.chrome = {
  runtime: { getURL: (path) => path },
  i18n: { getUILanguage: () => 'ar', getMessage: (key) => `browser:${key}` },
}
globalThis.fetch = async (url) => {
  const code = /_locales\/([^/]+)\//.exec(url)[1]
  loads.push(code)
  if (!catalogs.has(code)) catalogs.set(code, JSON.parse(readFileSync(join(root, `home/webext/_locales/${code}/messages.json`), 'utf8')))
  return { ok: true, json: async () => catalogs.get(code) }
}
let serial = 0
async function fresh(choice = null, unavailable = false) {
  saved = choice; brokenStore = unavailable; writes = []; loads = []
  const testable = source.replace("import { GRANT, get, put } from './db.js'", 'const { GRANT, get, put } = globalThis.__bentooI18nTest')
  assert.notEqual(testable, source, 'test uses the real runtime with only storage replaced')
  const api = await import(`data:text/javascript;base64,${Buffer.from(testable + `\n// instance ${serial++}`).toString('base64')}`)
  await api.initI18n()
  return api
}

let api = await fresh()
assert.equal(api.currentLocale(), 'en', 'Arabic browser does not choose the first-run language')
assert.equal(api.localeOverride(), 'en', 'the picker shows English initially')
assert.equal(api.t('setLangTitle'), en.setLangTitle.message)
assert.equal(api.t('testGreeting', 'Bento $2'), 'Hello Bento $2', 'user substitutions stay literal')
assert.deepEqual(loads, ['en'], 'first run loads only the English catalog')
const document = { documentElement: {} }
api.applyDirection(document)
assert.deepEqual(document.documentElement, { lang: 'en', dir: 'ltr' })

api = await fresh('de')
assert.equal(api.currentLocale(), 'de', 'saved choice takes precedence')
assert.equal(api.t('setLangTitle'), catalogs.get('de').setLangTitle.message)
assert.equal(api.t('testGreeting', 'Ada'), 'Hello Ada', 'missing German text uses English, not the Arabic browser')
await api.setLocale('ja')
assert.equal(saved, 'ja')
api = await fresh(saved)
assert.equal(api.currentLocale(), 'ja', 'a selection survives restart')

api = await fresh(null, true)
assert.equal(api.currentLocale(), 'en', 'unavailable preference storage keeps English')
assert.equal(api.t('setLangTitle'), en.setLangTitle.message)
api = await fresh('unknown-language')
assert.equal(api.currentLocale(), 'en', 'an invalid saved language keeps English')

await api.setLocale(null)
assert.deepEqual(writes, [['lang', 'auto']], 'following the browser is an explicit stored choice')
api = await fresh(saved)
assert.equal(api.currentLocale(), 'ar')
assert.equal(api.localeOverride(), null)
assert.equal(api.t('setLangTitle'), 'browser:setLangTitle')
api.applyDirection(document)
assert.equal(document.documentElement.dir, 'rtl')
assert.ok(api.LOCALES.includes('en') && api.LOCALES.includes('ar') && api.LOCALES.includes('ja'), 'existing multilingual choices remain available')
console.log('extension i18n runtime: English first run, saved languages, fallback, substitutions and explicit automatic mode passed')
