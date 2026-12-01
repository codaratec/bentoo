#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Differential checks run the actual independent form WASM, never a mock.
import assert from 'node:assert/strict'
import * as rust from '../form/src/logic.ts'
import * as original from '../form/src/logic-fallback.ts'
import { formRuntimeStats } from '../form/src/runtime-core.ts'
import { runtimeInfo } from '../form/src/runtime.ts'
import { FORMAT, OTHER_ID, otherKey, type Answers, type FormDoc, type Item } from '../form/src/model.ts'

assert.equal(runtimeInfo().backend, 'rust-wasm')
assert.equal(runtimeInfo().app, 'form')
assert(runtimeInfo().features.includes('form-quiz'))
let checks = 0
const eq = (got: unknown, expected: unknown, label: string) => { assert.deepEqual(got, expected, label); checks++ }
function compare(doc: FormDoc, answers: Answers, label: string): void {
  eq([...rust.visibleIds(doc, answers)], [...original.visibleIds(doc, answers)], label + ': visibility')
  eq(rust.cleanAnswers(doc, answers), original.cleanAnswers(doc, answers), label + ': cleaning')
  eq(rust.validate(doc, answers), original.validate(doc, answers), label + ': validation')
  eq(rust.score(doc, answers), original.score(doc, answers), label + ': score')
  eq(rust.lint(doc), original.lint(doc), label + ': lint')
  for (const page of doc.pages) for (const item of page.items) {
    eq(rust.cleanAnswer(item, answers?.[item.id]), original.cleanAnswer(item, answers?.[item.id]), label + ': answer ' + item.id)
    eq(rust.otherText(item, answers), original.otherText(item, answers), label + ': Other ' + item.id)
    eq(rust.scaleRange(item), original.scaleRange(item), label + ': range ' + item.id)
    eq(rust.ratingMax(item), original.ratingMax(item), label + ': rating ' + item.id)
  }
}
const options = [{ id: 'a', label: '甲' }, { id: 'b', label: 'Beta' }, { id: 'c', label: '😀' }]
const rows = [{ id: 'r1', label: 'First' }, { id: 'r2', label: 'Second' }]
const form = (items: Item[]): FormDoc => ({ format: FORMAT, version: 1, docId: 'same-form', title: '条件 / quiz 🦀', quiz: { on: true }, pages: [{ id: 'p1', items }] })
const types: Item['type'][] = ['text', 'paragraph', 'number', 'scale', 'choice', 'multi', 'dropdown', 'yesno', 'consent', 'rating', 'ranking', 'matrix', 'time', 'email', 'phone', 'date', 'note', 'future-type']
const items: Item[] = types.map((type, n) => ({ id: 'q' + n, label: type, type, options, rows, other: type === 'choice' || type === 'multi', correct: ['a', 'YES', '42', 'ΟΣ', 'i̇'], points: n / 3 }))
const doc = form(items)
const words: unknown[] = [undefined, null, '', ' \uFEFF ', '中文 😀', ' ΟΣ ', 'İ', ' YES ', '42', ' 0x2a ', '0b101', '0o12', '1e2', 'no', 'yes', 'a', OTHER_ID, ['c', 'a', 'c', 'gone'], ['b', 'c', 'a'], { r1: 'a', r2: ['b', 'c', 'b'] }, 0, 2, 4, 42, 1.2345678901234567, '23:59', '2024-02-29', 'first.last@sub.example.org', '+44 (0)20 7946-0958']
let seed = 0x601d
const pick = (max: number) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed % max }
for (let n = 0; n < 140; n++) {
  const fixture = structuredClone(doc)
  const answers: Answers = {}
  for (const [index, item] of fixture.pages[0].items.entries()) {
    const value = words[pick(words.length)]
    if (value !== undefined) (answers as Record<string, unknown>)[item.id] = value
    if (n % 3 === 0 && index > 0) item.showIf = { all: [{ q: 'q' + pick(items.length + 2), op: ['answered', 'empty', 'is', 'isNot', 'has', 'lt', 'gt'][pick(7)] as 'is', v: pick(2) ? 'yes' : 42 }] }
    answers[otherKey(item.id)] = pick(2) ? ' 自由回答 😀 ' : ''
    if (item.type === 'matrix') item.multiple = n % 2 === 0
  }
  compare(fixture, answers, 'seed ' + n)
}

const unicode = form([
  { id: 'word', type: 'text', label: 'Greek', correct: ['ΟΣ'], maxLength: 2 },
  { id: 'shown', type: 'text', label: 'Condition', required: true, showIf: { all: [{ q: 'word', op: 'is', v: 'ος' }] } },
  { id: 'mail', type: 'email', label: 'Mail', correct: ['a@b.co'] },
  { id: 'after', type: 'note', label: 'After', showIf: { all: [{ q: 'mail', op: 'is', v: 'a@b.co' }] } },
])
compare(unicode, { word: ' ΟΣ ', mail: ' A@B.CO ' }, 'context-sensitive lowercase and trimmed clean values')
compare(unicode, { word: '😀😀' }, 'text length is UTF-16 units')
compare(form([{ id: 'n', type: 'number', label: 'Number', correct: ['0x2a', '4.2e1'], points: 2 }]), { n: ' 0x2a ' }, 'ECMAScript numeric syntax')
const ranking = ['b', 'a', 'c']
const rankingItem: Item = { id: 'rank', type: 'ranking', label: 'Rank', options }
assert.equal(rust.cleanAnswer(rankingItem, ranking), ranking, 'ranking keeps its original array identity')
assert.equal(rust.cleanAnswers(form([rankingItem]), { rank: ranking }).rank, ranking)
checks += 2

const beforeCompatibility = formRuntimeStats().compatibilityCalls
compare(doc, Object.create({ q0: 'inherited' }) as Answers, 'inherited answers stay compatibility')
compare(doc, { q2: NaN, q3: Infinity }, 'nonfinite values stay compatibility')
compare(doc, { q2: -0 }, 'negative zero stays compatibility')
compare(doc, { q0: String.fromCharCode(0xd800) }, 'legacy lone surrogate stays compatibility')
compare(form([{ id: '0', type: 'text', label: 'Index' }]), ['own array entry'] as unknown as Answers, 'legacy array answer map stays compatibility')
compare(form([
  { id: 'a', type: 'text', label: 'A', correct: ['yes'], points: Number.MAX_VALUE },
  { id: 'b', type: 'text', label: 'B', correct: ['yes'], points: Number.MAX_VALUE },
]), { a: 'yes', b: 'yes' }, 'in-memory score overflow stays compatibility')
const url = form([{ id: 'u', type: 'url', label: 'URL', required: true }])
compare(url, { u: 'https://example.org/a?b=c#d' }, 'WHATWG URL validation retained')
assert(formRuntimeStats().compatibilityCalls > beforeCompatibility)
assert(formRuntimeStats().rustCalls > 1000, 'the facade actually dispatched its business rules to form WASM')
console.log(`form Rust runtime: ${checks} differential checks, ${formRuntimeStats().rustCalls} real WASM calls passed`)
