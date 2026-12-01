#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Compare the actual independent spaces WASM with the original derived rules.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { buildIndex, buildIndexCompatibility, descendantsOf, descendantsOfCompatibility, effectiveParents, effectiveParentsCompatibility, type SpacesDoc, type Page, type Block } from '../spaces/src/model.ts'
import { runtimeInfo } from '../spaces/src/runtime.ts'
import { spacesIndexRuntimeStats } from '../spaces/src/runtime-index.ts'

assert.equal(runtimeInfo().app, 'spaces')
assert.equal(runtimeInfo().backend, 'rust-wasm')
assert(runtimeInfo().features.includes('spaces-index'))
assert(!runtimeInfo().features.includes('form-quiz'))
let checks = 0
const eq = (got: unknown, expected: unknown, label: string) => { assert.deepEqual(got, expected, label); checks++ }
function compare(doc: SpacesDoc, label: string): void {
  const index = buildIndex(doc), original = buildIndexCompatibility(doc)
  eq(index, original, label + ': all index maps')
  eq([...index.page.keys()], [...original.page.keys()], label + ': page insertion order')
  eq([...index.children.keys()], [...original.children.keys()], label + ': children insertion order')
  eq([...index.block.keys()], [...original.block.keys()], label + ': block insertion order')
  eq([...index.backlinks.keys()], [...original.backlinks.keys()], label + ': backlink insertion order')
  for (const [id, value] of index.page) { assert.equal(value, original.page.get(id)); checks++ }
  for (const [id, value] of index.block) { assert.equal(value.block, original.block.get(id)!.block); checks++ }
  for (const page of doc.pages) {
    eq([...effectiveParents(page)], [...effectiveParentsCompatibility(page)], label + ': parents ' + page.id)
    for (const block of page.blocks) eq([...descendantsOf(page, block.id)], [...descendantsOfCompatibility(page, block.id)], label + ': descendants ' + block.id)
  }
}
const docOf = (pages: unknown[]): SpacesDoc => ({ format: 'bento/spaces', version: 1, docId: 'fixed', title: 'Space 😀', pages } as SpacesDoc)
const block = (id: string, parent?: string, extra: Partial<Block> = {}): Block => ({ id, type: 'p', html: '', ...(parent === undefined ? {} : { parent }), ...extra })
const fixture = docOf([
  { id: 'root', title: 'Root', blocks: [
    block('child-first', 'later'), block('later', 'child-first'), block('self', 'self'), block('orphan', 'missing'),
    block('quoted', undefined, { html: '<a href="#p/子/块">one</a><a href="#p/子/块">twice</a><a href="#p/missing/section">dangling</a>' }),
    block('table', undefined, { type: 'table', rows: [['<a href="#p/子">child</a>'], ['text', '<a href="#p/slash/page">literal slash page</a>']] }),
    block('override', undefined, { type: 'table', html: '<a href="#p/root">HTML wins</a>', rows: [['<a href="#p/not-counted">ignored</a>']] }),
    block('embed', undefined, { type: 'embed', page: '子' }), block('page-ref', undefined, { type: 'pagelink', page: '' }),
    block('plain', undefined, { html: 'typing here' }),
  ] },
  { id: '子', title: 'Child', parent: 'root', blocks: [block('nested'), block('deep', 'nested')] },
  { id: 'slash/page', title: 'Slash', parent: 'missing', blocks: [] },
])
compare(fixture, 'references, table fallback, positional cycles')
compare(docOf([
  { id: '__proto__', parent: '__proto__', blocks: [block('same'), block('same', 'same')] },
  { id: 'constructor', parent: '__proto__', blocks: [block('prototype', undefined, { html: '<a href="#p/__proto__">reference</a>' })] },
  { id: '__proto__', parent: 'constructor', blocks: [block('same')] },
  { id: '', parent: '', blocks: [block('0')] },
]), 'duplicate ids, reserved names, empty ids and page cycles')

let seed = 0x90210
const pick = (max: number) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % max }
for (let round = 0; round < 110; round++) {
  const pages: Page[] = []
  const count = 1 + pick(8)
  for (let p = 0; p < count; p++) {
    const id = '页' + p
    const blocks: Block[] = []
    const n = 1 + pick(14)
    for (let b = 0; b < n; b++) {
      const targets = ['页' + pick(count), '页' + pick(count) + '/section', 'absent', 'slash/page']
      blocks.push(block('b-' + p + '-' + b, pick(3) ? 'b-' + p + '-' + pick(n) : undefined, {
        html: pick(2) ? '<a href="#p/' + targets[pick(targets.length)] + '">label 😀</a>' : 'plain 中文',
        ...(pick(5) === 0 ? { type: 'embed', page: targets[pick(targets.length)] } : {}),
      }))
    }
    pages.push({ id, title: id, ...(pick(2) ? { parent: '页' + pick(count + 2) } : {}), blocks })
  }
  compare(docOf(pages), 'seed ' + round)
}

// A rebuild must read new live objects even when the identity-only plan is
// reused. Neither a picture nor the words on a page belong in that plan.
const cached = docOf([{ id: 'p', title: 'Original', blocks: [block('a', undefined, { html: 'old text' })] }])
Object.defineProperty(cached, 'assets', { get() { throw new Error('assets must never enter the Rust projection') } })
buildIndex(cached)
const before = spacesIndexRuntimeStats().calls
cached.pages[0].blocks[0] = { ...cached.pages[0].blocks[0], html: 'a new keystroke with no new link' }
cached.pages[0] = { ...cached.pages[0], title: 'New title' }
const rebuilt = buildIndex(cached)
assert.equal(spacesIndexRuntimeStats().calls, before, 'ordinary typing uses the cached Rust plan')
assert.equal(rebuilt.page.get('p'), cached.pages[0])
assert.equal(rebuilt.block.get('a')!.block, cached.pages[0].blocks[0])
rebuilt.page.clear()
assert.equal(buildIndex(cached).page.get('p'), cached.pages[0], 'a caller cannot mutate the cached plan through a returned map')
checks += 4

const surrogate = String.fromCharCode(0xd800)
compare(docOf([{ id: surrogate, title: 'Legacy id', blocks: [block('child', undefined, { html: '<a href="#p/' + surrogate + '">old link</a>' })] }]), 'unsupported Unicode retains compatibility')
compare(docOf([{ id: 42, title: 'Legacy number id', blocks: [block('a')] }]), 'non-string legacy page id retains compatibility')
// Import first so Node can initialize its own TypeScript parser (also WASM);
// the app engine itself is lazy and has not instantiated before the first call.
const isolated = `const m = await import(${JSON.stringify(new URL('../spaces/src/model.ts', import.meta.url).href)}); globalThis.WebAssembly = undefined; const d={pages:[{id:'p',blocks:[{id:'a'},{id:'b',parent:'a'}]}]}; if(m.buildIndex(d).block.get('b').pageId!=='p'||[...m.descendantsOf(d.pages[0],'a')].join()!=='b') throw new Error('compatibility mismatch');`
execFileSync(process.execPath, ['--input-type=module', '-e', isolated], { stdio: 'pipe' })
assert(spacesIndexRuntimeStats().calls > 500, 'the actual app-specific WASM performed the derived work')
console.log(`spaces Rust runtime: ${checks} differential checks, ${spacesIndexRuntimeStats().calls} real WASM calls; cache and fallback passed`)
