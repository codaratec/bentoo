// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The public logic API routes compatible business decisions to Rust and keeps
// the original implementation for old hosts or unsupported in-memory values.
import type { Answer, Answers, FormDoc, Item } from './model.ts'
import type { Lint, Problem, Score } from './contract.ts'
import * as compatibility from './logic-fallback.ts'
import { formCore, formDocumentCore, formItemCore } from './runtime-core.ts'

export { isRealDate, isTime, isEmail, isWebUrl, isPhone, hasOther } from './logic-fallback.ts'

export function scaleRange(item: Item): { min: number; max: number } {
  return formItemCore<{ min: number; max: number }>('scaleRange', item)?.value ?? compatibility.scaleRange(item)
}
export function ratingMax(item: Item): number {
  return formItemCore<number>('ratingMax', item)?.value ?? compatibility.ratingMax(item)
}
export function cleanAnswer(item: Item, value: unknown): Answer | undefined {
  const result = formItemCore<Answer | null>('cleanAnswer', item, value)
  if (!result) return compatibility.cleanAnswer(item, value)
  return result.value === null ? undefined : item.type === 'ranking' && Array.isArray(value) ? value as string[] : result.value
}
export function visibleIds(doc: FormDoc, answers: Answers): Set<string> {
  const result = formDocumentCore<string[]>('visibleIds', doc, answers)
  return result ? new Set(result.value) : compatibility.visibleIds(doc, answers)
}
export function cleanAnswers(doc: FormDoc, answers: Answers): Answers {
  const result = formDocumentCore<Answers>('cleanAnswers', doc, answers)
  if (!result) return compatibility.cleanAnswers(doc, answers)
  for (const page of doc.pages) for (const item of page.items) {
    if (item.type === 'ranking' && Array.isArray(result.value[item.id]) && Object.hasOwn(answers, item.id) && Array.isArray(answers[item.id])) result.value[item.id] = answers[item.id]
  }
  return result.value
}
export function otherText(item: Item, answers: unknown): string | undefined {
  const result = formCore<string | null>('otherText', { item, answers })
  return result ? result.value ?? undefined : compatibility.otherText(item, answers)
}
export function validate(doc: FormDoc, answers: Answers): Problem[] {
  // WHATWG URL parsing remains a browser API, rather than an approximate port.
  if (doc.pages.some((page) => page.items.some((item) => item.type === 'url'))) return compatibility.validate(doc, answers)
  return formDocumentCore<Problem[]>('validate', doc, answers)?.value ?? compatibility.validate(doc, answers)
}
export function score(doc: FormDoc, answers: Answers): Score | null {
  const result = formDocumentCore<Score | null>('score', doc, answers)
  return result ? result.value : compatibility.score(doc, answers)
}
export function lint(doc: FormDoc): Lint[] {
  return formDocumentCore<Lint[]>('lint', doc)?.value ?? compatibility.lint(doc)
}
