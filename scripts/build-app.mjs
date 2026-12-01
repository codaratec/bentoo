#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// A shell-free build works on Windows as well as Unix. Keep the historical
// artifact for frozen release tooling and write a renamed downloadable twin.
import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { legacyShellName, brandedShellName } from './lib/app-artifacts.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const app = basename(process.cwd())
const apps = ['slides', 'spaces', 'dash', 'type', 'draw', 'form', 'talk', 'mail']
if (!apps.includes(app) || resolve(process.cwd()) !== join(root, app)) throw new Error('run this build from a bentoo app directory')
const appDir = join(root, app)
const single = process.argv.includes('--single') || process.argv.includes('--sealtest')
const sealed = process.argv.includes('--sealtest')
const outputName = sealed ? 'dist-sealtest' : single ? 'dist-single' : 'dist'
const output = resolve(appDir, outputName)
if (dirname(output) !== appDir) throw new Error('build output must stay inside the app directory')
function run(script, args = [], env = {}) {
  const result = spawnSync(process.execPath, [script, ...args], { cwd: appDir, stdio: 'inherit', env: { ...process.env, ...env } })
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
}
run(join(root, 'scripts/build-runtime.mjs'), ['--check', '--app', app])
if (sealed) rmSync(output, { recursive: true, force: true })
run(join(appDir, 'node_modules/typescript/bin/tsc'), ['-b'])
run(join(appDir, 'node_modules/vite/bin/vite.js'), ['build', '--outDir', outputName], {
  SINGLEFILE: single ? '1' : '',
  BENTO_TEST_SEAL: sealed ? '1' : '',
})
if (single) {
  const legacyName = legacyShellName(app)
  const legacy = join(output, legacyName)
  // renameSync replaces an existing file on supported Node platforms; Vite
  // normally emptied this directory, but an interrupted build may leave one.
  if (existsSync(legacy)) rmSync(legacy)
  renameSync(join(output, 'index.html'), legacy)
  const args = [legacy, '--generator', `bento-${app}`, '--title', `bentoo/${app}`]
  if (app === 'slides') args.push('--codec', 'lzma', '--encoding', 'b91')
  run(join(root, 'scripts/postbuild-compress.mjs'), args)
  // The suffix is a file association and bridge contract, not display copy.
  const renamed = join(output, brandedShellName(app))
  copyFileSync(legacy, renamed)
  if (sealed) writeFileSync(join(output, '.complete'), '')
  console.log(`bentoo/${app}: ${renamed}`)
}
