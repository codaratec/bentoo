#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Inspect the shipped compressed JS, not compilation/instantiation counters:
// an uncalled registry can still ship seven dormant app modules in every file.
// Build all eight single-file apps first. An optional repository path is useful
// when checking another worktree: node scripts/test-runtime-isolation.mjs [root]
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { brandedShellName } from './lib/app-artifacts.mjs'
import { unpack } from './lib/payload.mjs'
import { RUNTIME_APPS, embeddedRuntime } from './lib/runtime-artifacts.mjs'

if (process.argv.length > 3) throw new Error('usage: node scripts/test-runtime-isolation.mjs [repository-root]')
const root = process.argv[2] ? resolve(process.argv[2]) : resolve(dirname(fileURLToPath(import.meta.url)), '..')
// Explicit inputs let the affected-check planner discover all build providers.
// Compare with the canonical app set so this list cannot silently omit an app.
const shells = [
  'slides/dist-single/bentoo_slides.bento.html', 'spaces/dist-single/bentoo_spaces.bento.html',
  'dash/dist-single/bentoo_dash.bento.html', 'type/dist-single/bentoo_type.bento.html',
  'draw/dist-single/bentoo_draw.bento.html', 'form/dist-single/bentoo_form.bento.html',
  'talk/dist-single/bentoo_talk.bento.html', 'mail/dist-single/bentoo_mail.bento.html',
]
assert.deepEqual(shells, RUNTIME_APPS.map(app => `${app}/dist-single/${brandedShellName(app)}`))
const expected = new Map(RUNTIME_APPS.map(app => [app, embeddedRuntime(readFileSync(join(root, app, 'src/runtime-bytes.generated.ts'), 'utf8'))]))

function attribute(attributes, name) {
  return new RegExp(`\\b${name}\\s*=\\s*(["'])([^"']*)\\1`, 'i').exec(attributes)?.[2]
}

function runtimeOf(html, app) {
  const blocks = [...html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script\s*>/gi)]
    .filter(block => attribute(block[1], 'id') === 'bento-rt')
  assert.equal(blocks.length, 1, `${app}: expected one compressed #bento-rt; build the single-file shell first`)
  return unpack(attribute(blocks[0][1], 'type'), blocks[0][2]).toString('utf8')
}

function occurrences(text, value) {
  let count = 0, position = 0
  while ((position = text.indexOf(value, position)) !== -1) { count++; position += value.length }
  return count
}

function checkRuntime(js, app) {
  const own = expected.get(app)
  for (const [candidate, { constants }] of expected) {
    assert.equal(occurrences(js, constants.WASM_BASE64), candidate === app ? 1 : 0,
      `${app}: shipped JS must contain its own complete WASM exactly once and no dormant ${candidate} payload`)
  }
  // Exact current-payload checks alone could miss a dormant FOREIGN version
  // left over from an earlier build. Check all complete wasm base64 literals
  // too, including those never passed to WebAssembly.Module. The generated
  // payload is a literal; an encoding change must update this gate explicitly.
  const binaries = []
  for (const match of js.matchAll(/(["'`])(AGFzbQ[A-Za-z0-9+/]*={0,2})\1/g)) {
    const binary = Buffer.from(match[2], 'base64')
    if (!WebAssembly.validate(binary)) continue
    assert(binary.equals(own.binary), `${app}: shipped JS contains an unexpected or stale dormant WASM binary`)
    binaries.push(binary)
  }
  assert.equal(binaries.length, 1, `${app}: one complete WASM binary in the shipped JS`)
}

let mutations = 0
for (const app of RUNTIME_APPS) {
  const shell = join(root, shells[RUNTIME_APPS.indexOf(app)])
  const js = runtimeOf(readFileSync(shell, 'utf8'), app)
  checkRuntime(js, app)
  const own = expected.get(app).constants.WASM_BASE64
  const other = expected.get(RUNTIME_APPS.find(candidate => candidate !== app))
  const append = base64 => `${js}\n;const dormantAppRuntime=${JSON.stringify(base64)};`
  assert.throws(() => checkRuntime(js.replace(own, ''), app), /own complete WASM/, `${app}: missing own payload is rejected`)
  assert.throws(() => checkRuntime(append(own), app), /own complete WASM/, `${app}: duplicate own payload is rejected`)
  assert.throws(() => checkRuntime(append(other.constants.WASM_BASE64), app), /dormant/, `${app}: uninstantiated foreign payload is rejected`)
  // An empty custom section changes the bytes/hash but leaves a valid module.
  // It models a stale foreign artifact without relying on any fixed app hash.
  // Insert after the header: appending can leave the complete current base64
  // as a prefix when its byte length is divisible by three. That would hit
  // the exact-current guard above instead of exercising stale-module scanning.
  const staleForeign = Buffer.concat([other.binary.subarray(0, 8), Buffer.from([0, 1, 0]), other.binary.subarray(8)])
  assert(WebAssembly.validate(staleForeign))
  assert.throws(() => checkRuntime(append(staleForeign.toString('base64')), app), /unexpected or stale/, `${app}: stale foreign payload is rejected too`)
  mutations += 4
  console.log(`bentoo/${app}: shipped compressed JS carries only its own ${expected.get(app).binary.length} WASM bytes`)
}
console.log(`Runtime bundle isolation: all eight built shells and ${mutations} missing/duplicate/dormant/stale payload mutants passed`)
