#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Actual HTTP integration over all eight builds, plus the launcher's catalogs.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { PREVIEW_APPS } from '../home/local-preview/apps.mjs'
import { CATALOGS } from '../home/local-preview/catalogs.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
// Explicit build inputs let the affected-check planner discover the providers.
const shells = [
  'type/dist-single/bentoo_type.bento.html', 'dash/dist-single/bentoo_dash.bento.html',
  'slides/dist-single/bentoo_slides.bento.html', 'spaces/dist-single/bentoo_spaces.bento.html',
  'draw/dist-single/bentoo_draw.bento.html', 'form/dist-single/bentoo_form.bento.html',
  'mail/dist-single/bentoo_mail.bento.html', 'talk/dist-single/bentoo_talk.bento.html',
]
for (const shell of shells) assert(existsSync(join(root, shell)), `build the app first: ${shell}`)
assert.equal(PREVIEW_APPS.length, shells.length)
for (const [locale, catalog] of Object.entries(CATALOGS)) {
  assert.deepEqual(Object.keys(catalog.strings).sort(), Object.keys(CATALOGS.en.strings).sort(), `${locale} catalog is complete`)
  for (const app of PREVIEW_APPS) for (const key of [app.title, app.description]) assert(Object.hasOwn(catalog.strings, key), `${locale}: ${key}`)
}

let server
let base = process.env.BENTOO_PREVIEW_URL
try {
  if (!base) {
    server = spawn(process.execPath, [join(root, 'scripts/preview-suite.mjs'), '--port', '0'], { cwd: root, stdio: ['ignore', 'pipe', 'pipe'] })
    base = await new Promise((resolveReady, reject) => {
      let output = '', errors = ''
      const timer = setTimeout(() => reject(new Error(`preview did not start: ${errors}`)), 15_000)
      server.stdout.on('data', (data) => {
        output += data
        const match = /http:\/\/127\.0\.0\.1:\d+\//.exec(output)
        if (match) { clearTimeout(timer); resolveReady(match[0]) }
      })
      server.stderr.on('data', (data) => { errors += data })
      server.once('error', (error) => { clearTimeout(timer); reject(error) })
      server.once('exit', (code) => { clearTimeout(timer); reject(new Error(`preview exited ${code}: ${errors}`)) })
    })
  }
  const get = (path, options) => fetch(new URL(path, base), options)
  const home = await get('/')
  assert.equal(home.status, 200)
  assert((await home.text()).includes('<html lang="en">'))
  const apps = await (await get('/api/apps')).json()
  assert.equal(apps.length, shells.length)
  for (const app of apps) {
    assert(app.available, app.id)
    const response = await get(app.url)
    assert.equal(response.status, 200, app.id)
    assert.match(response.headers.get('content-type'), /text\/html/)
    assert((await response.text()).includes('id="bento-doc"'), `${app.id}: serves its real document`)
    console.log(`${app.id}: real local app served successfully`)
  }
  for (const path of ['/README.md', '/.git/config', '/kernel/src/save.ts', '/does-not-exist']) assert.equal((await get(path)).status, 404, path)
  assert.equal((await get('/type/', { method: 'POST', body: 'test' })).status, 405)
  const head = await get('/type/', { method: 'HEAD' })
  assert.equal(head.status, 200)
  assert.equal(await head.text(), '')
  console.log('Suite preview: eight app routes, complete catalogs, English default and read-only route boundaries passed')
} finally { server?.kill() }
