// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//
// Boundary rig: conversion operations stay outside app shells, except the
// explicitly requested, offline DOCX reader in type (2026-12-01).
//
// The maintainer's rule for #88 was "no app UI, nothing added to any shell".
// Two things keep that true after today:
//   1. No app or kernel source imports top-level convert/. Only the CLI, the
//      /import page and the rigs may; type may import its focused DOCX reader. (kernel/src/convert/zip.ts is kernel
//      machinery the engine borrows — that direction is allowed.)
//   2. The engine is DOM-free, so the CLI can run it in node and the page in a
//      browser from the same code. Checked on the minified bundle — comments
//      and strings like "window" (a DrawingML colour name) cannot false-alarm
//      there, and every reachable file is covered, not just the ones listed.

import { createRequire } from 'node:module'
import zlib from 'node:zlib'
// @ts-expect-error plain .mjs helper, no types
import { PAYLOAD_TYPE_RE, unpack } from '../lib/payload.mjs'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

let failures = 0
let checks = 0
function ok(cond: boolean, msg: string) {
  checks++
  if (!cond) { failures++; console.log(`  FAIL  ${msg}`) }
  else console.log(`  ok    ${msg}`)
}

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..')
const convertDir = path.join(root, 'convert') + path.sep

console.log('only type’s focused DOCX import binding reaches convert/')
function* walk(d: string): Generator<string> {
  if (!fs.existsSync(d)) return
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name.startsWith('dist')) continue
    const p = path.join(d, e.name)
    if (e.isDirectory()) yield* walk(p)
    else if (/\.(ts|tsx|js|mjs)$/.test(e.name)) yield p
  }
}
const SPEC = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)['"]([^'"]+)['"]/g
for (const zone of ['slides/src', 'dash/src', 'spaces/src', 'type/src', 'draw/src', 'form/src', 'mail/src', 'talk/src', 'kernel/src']) {
  const bad: string[] = []
  let files = 0
  for (const f of walk(path.join(root, zone))) {
    files++
    const source = fs.readFileSync(f, 'utf8')
    for (const m of source.matchAll(SPEC)) {
      if (!m[1].startsWith('.')) continue
      const target = path.resolve(path.dirname(f), m[1])
      if (!target.startsWith(convertDir)) continue
      const owner = path.relative(root, f).replaceAll(path.sep, '/')
      const relative = path.relative(root, target).replaceAll(path.sep, '/')
      const focused = owner === 'type/src/import-docx.ts' && (relative === 'convert/src/import-docx.ts'
        || (relative === 'convert/src/report.ts' && /import\s+type\s*\{\s*FidelityReport\s*\}\s*$/.test(source.slice(Math.max(0, m.index! - 100), m.index))))
      if (!focused) bad.push(`${owner} → ${m[1]}`)
    }
  }
  ok(files > 0 ? bad.length === 0 : true, `${zone}: ${files} files, no unapproved convert/ imports ${bad.length ? '(' + bad.join('; ') + ')' : ''}`)
}

console.log('the engine is DOM-free')
const esbuild = createRequire(path.join(root, 'slides/package.json'))('esbuild')
// (a name after `/` is a path segment — the Word writer's "word/document.xml"
// part name — never the global)
const ts = createRequire(path.join(root, 'slides/package.json'))('typescript')
const DOM = new Set(['document', 'window', 'DOMParser', 'XMLSerializer', 'localStorage', 'sessionStorage', 'navigator', 'HTMLElement', 'Image', 'FileReader', 'createElement'])
function domGlobals(source: string): string[] {
  const ast = ts.createSourceFile('bundle.js', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS), hits = new Set<string>()
  const walk = (node: any): void => {
    if (ts.isIdentifier(node) && DOM.has(node.text)) {
      const parent = node.parent
      const property = (ts.isPropertyAccessExpression(parent) || ts.isPropertyAssignment(parent) || ts.isMethodDeclaration(parent)) && parent.name === node
      if (!property || (ts.isPropertyAccessExpression(parent) && ts.isIdentifier(parent.expression) && parent.expression.text === 'globalThis')) hits.add(node.text)
    }
    ts.forEachChild(node, walk)
  }
  walk(ast)
  return [...hits]
}
ok(domGlobals('const msg="Word document."; const names={window:1,document:2};').length === 0, 'DOM scan ignores strings and ordinary object keys')
ok(domGlobals('document.createElement("div"); globalThis.window.alert(1)').length === 2, 'DOM scan detects both direct and globalThis DOM access')
for (const entry of ['convert/src/pptx.ts', 'convert/src/pptx-write/index.ts', 'convert/src/docx-write/index.ts', 'convert/src/limits.ts', 'convert/src/import-docx.ts']) {
  let output = '', inputs: string[] = []
  try {
    const result = esbuild.buildSync({ entryPoints: [path.join(root, entry)], bundle: true, format: 'esm', minify: true, platform: 'neutral', write: false, metafile: true, logLevel: 'silent' })
    output = result.outputFiles[0].text
    inputs = Object.keys(result.metafile.inputs).map(f => path.relative(root, path.resolve(f)).replaceAll(path.sep, '/'))
  } catch { /* the non-vacuous output check below fails */ }
  const hits = domGlobals(output)
  ok(output.length > 1000 && hits.length === 0, `${entry} and all it reaches use no DOM global (${hits.join(', ') || 'none'})`)
  if (entry === 'convert/src/import-docx.ts') {
    const allowed = new Set(['convert/src/import-docx.ts', 'convert/src/docx-read/package.ts', 'convert/src/xml.ts', 'convert/src/report.ts', 'kernel/src/convert/zip.ts'])
    ok(inputs.includes(entry) && inputs.every(f => allowed.has(f)), `focused DOCX reader bundles only its five IO/data modules, no app, writer, PPTX, page or foreign WASM (${inputs.join(', ')})`)
  }
}

console.log('no app shell carries converter operations beyond the focused type reader')
{
  // The rule is about what SHIPS in a document. Source imports are checked
  // above; this checks the built shells themselves, for any app that has
  // been built. These strings exist only in the PowerPoint and Word writers
  // and the importer (package part names), never in an app.
  const shells: Record<string, string> = {
    slides: 'slides/dist-single/Bento_Slides.bento.html', dash: 'dash/dist-single/Bento_Dash.bento.html',
    spaces: 'spaces/dist-single/Bento_Spaces.bento.html', type: 'type/dist-single/Bento_Type.bento.html',
  }
  const inCI = !!process.env.CI || !!process.env.GITHUB_ACTIONS
  let seen = 0
  for (const [app, rel] of Object.entries(shells)) {
    const f = path.join(root, rel)
    if (!fs.existsSync(f)) continue
    seen++
    // the runtime ships deflated, so look inside the payloads, not the text
    const html = fs.readFileSync(f, 'utf8')
    // (base-86 since 1.1.1, base64 before; scripts/lib/b86.mjs is the codec)
    const blocks = [...html.matchAll(new RegExp(`<script[^>]*type="(${PAYLOAD_TYPE_RE})"[^>]*>([^<]*)<\\/script>`, 'g'))]
    const payloads = blocks.map((m) => unpack(m[1], m[2]).toString('utf8')).join('\n')
    // non-vacuous: the runtime really was found and inflated (an unreadable
    // payload once made this check pass by looking at nothing)
    ok(blocks.length > 0 && payloads.length > 100_000, `${app}: ${blocks.length} runtime payload(s) inflated, ${Math.round(payloads.length / 1024)} KB of code read`)
    const forbidden = ['presProps.xml', 'notesMaster', 'ppt/slides/', 'slideLayout', 'webSettings.xml', ...(app === 'type' ? [] : ['word/document.xml'])]
    const hits = forbidden.filter((w) => html.includes(w) || payloads.includes(w))
    ok(hits.length === 0, `${app}: the built shell carries no unrelated converter (${hits.join(', ') || 'none found'})`)
  }
  ok(seen > 0 || !inCI, `checked ${seen} built shell(s)${seen ? '' : ' (none built locally; CI builds slides first)'}`)
}

console.log(`\n${checks - failures}/${checks} checks passed`)
if (failures) process.exit(1)
