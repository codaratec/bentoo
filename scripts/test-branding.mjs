#!/usr/bin/env node
// Product presentation and the explicit legacy compatibility boundary.
// Run after npm ci --prefix slides. No file or signing key is modified.
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createRequire } from 'node:module'

const root = dirname(dirname(fileURLToPath(import.meta.url)))
const require = createRequire(join(root, 'slides/package.json'))
const ts = require('typescript')
const apps = ['slides', 'spaces', 'dash', 'type', 'draw', 'form', 'talk', 'mail']
const read = (file) => readFileSync(join(root, file), 'utf8')
const failures = []
let checks = 0
function check(condition, message) {
  checks++
  if (!condition) failures.push(message)
}

// These are concrete contracts, not an exemption for arbitrary old branding.
const legacy = [
  ['form/src/seal.ts', "const INFO = 'bento/form/seal/v1'", 'answer-encryption HKDF domain'],
  ['home/desktop/host/src/main.rs', '.register_uri_scheme_protocol("bento",', 'installed desktop URI scheme'],
  ['home/desktop/host/tauri.conf.json', '"identifier": "page.bento.home"', 'installed desktop bundle identity'],
  ['site-src/landing.html', 'bento-slides@bento', 'published plugin installation identifier'],
  ['site-src/landing.html', '"bento/slides"', 'JSON format example'],
]
for (const [file, value, reason] of legacy) check(read(file).includes(value), `${file}: retain ${reason}`)

const oldBrand = /(?<![\w.:/@-])bento(?:\/(?:slides|spaces|dash|type|draw|form|talk|mail|home|vault|id)\b|\/\.|(?![\w.:/-]))/i
function presentation(text) {
  return text
    .replaceAll('The Bento authors', '')
    .replace(/https?:\/\/[^\s<>"']+/g, '')
    .replace(/(?:window\.)?bento\.(?:doc|loadDoc|serialize|validate|schema|compact)\b/g, '')
    .replace(/["']bento\/(?:slides|spaces|dash|type|draw|form|talk|mail|enc)["']/g, '')
    .replaceAll('bento-slides@bento', '')
}

let catalogCount = 0
let translationCount = 0
const translationKeys = new Set()
const technicalLiterals = new Map([
  // The schema is also a version-pinned published artifact; its descriptive
  // bytes belong to a future schema version rather than this display rename.
  ['slides/src/schema.ts', new Set([
    'bento/slides document',
    "The #bento-doc JSON of a Bento Slides file, generated from the app's validation tables. Guide: https://bento.page/agents.md",
  ])],
  ['dash/src/validate.ts', new Set([
    'There is no sheets array — a bento/dash document is a list of sheets, and without it there is nothing to open.',
  ])],
  // These are bytes parsed or fed into cryptography, never interface copy.
  ['form/src/collectorfile.ts', new Set(['ipt type="application/bento+json" id="bento'])],
  ['form/src/seal.ts', new Set(['bento/form/seal/v1'])],
])
function catalog(file) {
  const sf = ts.createSourceFile(file, read(file), ts.ScriptTarget.Latest, true)
  function visit(node) {
    // Keys retain the original English strings; only translation values display.
    if (ts.isPropertyAssignment(node) && ts.isStringLiteralLike(node.initializer)) {
      if (ts.isStringLiteralLike(node.name)) translationKeys.add(node.name.text)
      translationCount++
      check(!oldBrand.test(presentation(node.initializer.text)), `${file}: old display brand in ${node.name.getText(sf)}`)
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  catalogCount++
}
for (const app of apps) {
  const html = read(`${app}/index.html`)
  check(html.includes(`<title>bentoo/${app}</title>`), `${app}: new page title`)
  check(html.includes('type="application/bento+json" id="bento-doc"'), `${app}: unchanged document splice block`)
  const main = read(`${app}/src/main.ts`)
  check(main.includes(`appId: 'bento-${app}'`), `${app}: compatible release/signature identity`)
  check(main.includes(`https://bento.page/releases/${app}/manifest.json`), `${app}: existing update endpoint`)
  check(app === 'mail'
    ? read('mail/src/chrome.ts').includes("APP_NAME = 'bentoo/mail'")
    : main.includes(`appName: 'bentoo/${app}'`), `${app}: new configured display name`)
  check(new RegExp(`FORMAT\\s*=\\s*['"]bento/${app}['"]`).test(read(`${app}/src/model.ts`)), `${app}: compatible document format`)
  const packageText = read(`${app}/package.json`)
  check(packageText.includes(`Bento_${app[0].toUpperCase() + app.slice(1)}.bento.html`) || packageText.includes('../scripts/build-app.mjs'), `${app}: build output remains wired to the shared builder or existing filename`)
  if (app !== 'mail') {
    for (const file of readdirSync(join(root, app, 'src/i18n'))) {
      if (file.endsWith('.ts') && file !== 'packed.ts') catalog(`${app}/src/i18n/${file}`)
    }
  }
}
for (const file of readdirSync(join(root, 'slides/src/i18n/packs'))) {
  if (file.endsWith('.ts')) catalog(`slides/src/i18n/packs/${file}`)
}
function scanUI(dir) {
  for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
    const file = `${dir}/${entry.name}`
    if (entry.isDirectory()) {
      if (!['i18n', 'sync'].includes(entry.name)) scanUI(file)
      continue
    }
    if (!/\.ts$/.test(file) || /\/(model|store)\.ts$/.test(file)) continue
    const sf = ts.createSourceFile(file, read(file), ts.ScriptTarget.Latest, true)
    function visit(node) {
      if (ts.isStringLiteralLike(node)) {
        const text = node.text
        // Exact format tokens and JSON format examples describe the wire data.
        const format = /^bento\/[a-z]+$/.test(text) || /["']format["']\s*:/.test(text)
        let inTranslationKey = false
        for (let current = node; current.parent; current = current.parent) {
          const parent = current.parent
          if (ts.isCallExpression(parent) && parent.expression.getText(sf) === 't') {
            inTranslationKey = parent.arguments[0] === current
            break
          }
        }
        if (!format && !inTranslationKey && !translationKeys.has(text) && !technicalLiterals.get(file)?.has(text)) {
          check(!oldBrand.test(presentation(text)), `${file}: old brand in UI literal ${JSON.stringify(text.slice(0, 100))}`)
        }
      }
      ts.forEachChild(node, visit)
    }
    visit(sf)
  }
}
for (const app of apps) scanUI(`${app}/src`)
for (const locale of readdirSync(join(root, 'home/webext/_locales'))) {
  const file = `home/webext/_locales/${locale}/messages.json`
  const cat = JSON.parse(read(file))
  for (const [key, value] of Object.entries(cat)) {
    check(!oldBrand.test(presentation(value.message)), `${file}: old display brand in ${key}`)
  }
  if (cat.appName) check(cat.appName.message === 'bentoo/home', `${file}: extension display name`)
}
for (const file of readdirSync(join(root, 'site-src')).filter((f) => f.endsWith('.html'))) {
  const source = read(`site-src/${file}`)
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<(script|style|pre|code)\b[^>]*>[\s\S]*?<\/\1>/gi, '')
  const visible = presentation(source.replace(/<[^>]*>/g, ' '))
  check(!oldBrand.test(visible), `site-src/${file}: old visible brand outside compatibility examples`)
}
check(read('home/ios/Brand.swift').includes('string: "bentoo"'), 'iOS wordmark')
check(read('home/android/app/src/main/res/values/strings.xml').includes('<string name="app_name">bentoo/home</string>'), 'Android display name')
check(JSON.parse(read('home/desktop/host/tauri.conf.json')).productName === 'bentoo', 'desktop display name')
check(JSON.parse(read('home/web/manifest.webmanifest')).name === 'bentoo/home', 'web app display name')
assert.equal(failures.length, 0, failures.join('\n'))
console.log(`branding: ${checks} checks passed; ${catalogCount} catalogs, ${translationCount} translations; legacy format, endpoint, crypto and host identities preserved`)
