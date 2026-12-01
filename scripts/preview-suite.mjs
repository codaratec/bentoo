#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Local-only, read-only preview: serve the launcher and a fixed list of built
// app files. Never expose the repository root, .git, source or user documents.
import { createServer } from 'node:http'
import { readFile, stat } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { PREVIEW_APPS } from '../home/local-preview/apps.mjs'
import { brandedShellName } from './lib/app-artifacts.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const flag = process.argv.indexOf('--port')
const port = Number(flag >= 0 ? process.argv[flag + 1] : 4174)
if (!Number.isInteger(port) || (port !== 0 && port < 1024) || port > 65535) throw new Error('choose a port from 1024 to 65535, or 0 for an available port')
const assets = new Map([
  ['/', ['home/local-preview/index.html', 'text/html; charset=utf-8']],
  ['/index.html', ['home/local-preview/index.html', 'text/html; charset=utf-8']],
  ['/preview.mjs', ['home/local-preview/preview.mjs', 'text/javascript; charset=utf-8']],
  ['/apps.mjs', ['home/local-preview/apps.mjs', 'text/javascript; charset=utf-8']],
  ['/catalogs.mjs', ['home/local-preview/catalogs.mjs', 'text/javascript; charset=utf-8']],
])
for (const app of PREVIEW_APPS) {
  const file = `${app.id}/dist-single/${brandedShellName(app.id)}`
  assets.set(`/${app.id}/`, [file, 'text/html; charset=utf-8'])
  assets.set(`/${app.id}/${brandedShellName(app.id)}`, [file, 'text/html; charset=utf-8'])
}

const server = createServer(async (request, response) => {
  response.setHeader('Cache-Control', 'no-store')
  response.setHeader('X-Content-Type-Options', 'nosniff')
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    response.writeHead(405, { Allow: 'GET, HEAD' }).end('Method not allowed')
    return
  }
  let pathname
  try { pathname = new URL(request.url, 'http://127.0.0.1').pathname } catch { response.writeHead(400).end('Bad request'); return }
  if (pathname === '/favicon.ico') { response.writeHead(204).end(); return }
  if (pathname === '/api/apps') {
    const apps = await Promise.all(PREVIEW_APPS.map(async (app) => {
      const exists = await stat(join(root, app.id, 'dist-single', brandedShellName(app.id))).then((file) => file.isFile(), () => false)
      return { id: app.id, url: `/${app.id}/`, available: exists }
    }))
    response.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' })
    response.end(request.method === 'HEAD' ? undefined : JSON.stringify(apps))
    return
  }
  const asset = assets.get(pathname)
  if (!asset) { response.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' }).end('Not found'); return }
  try {
    const bytes = await readFile(join(root, asset[0]))
    response.writeHead(200, { 'Content-Type': asset[1], 'Content-Length': bytes.length })
    response.end(request.method === 'HEAD' ? undefined : bytes)
  } catch {
    response.writeHead(503, { 'Content-Type': 'text/plain; charset=utf-8' })
    response.end('This app needs a local build. Run npm run build:single in its app directory, then refresh.')
  }
})
server.on('error', (error) => { console.error(error.message); process.exitCode = 1 })
server.listen(port, '127.0.0.1', () => {
  const actualPort = server.address().port
  console.log(`bentoo suite local preview: http://127.0.0.1:${actualPort}/`)
  for (const app of PREVIEW_APPS) console.log(`  bentoo/${app.id}: http://127.0.0.1:${actualPort}/${app.id}/`)
})
