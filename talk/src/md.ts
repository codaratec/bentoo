// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The live message-to-data parser runs in talk's independent WASM. DOM
// creation remains textContent-based, as in the preserved implementation.
import * as ref from './md-reference.ts'
import { textCall, messageTextInput, textNumber, textString, decodeTextTree } from './text-core.ts'
export type { Inline, Block } from './md-reference.ts'
import type { Inline, Block } from './md-reference.ts'
export function safeHref(raw: string): string | null {
  return textCall('safeHref', () => messageTextInput(raw), value => value === null ? null : textString(value), () => ref.safeHref(raw))
}
export function parseInline(source: string, depth = 0): Inline[] {
  return textCall('inline', () => ({ ...messageTextInput(source), depth: textNumber(depth) }), value => decodeTextTree(value) as Inline[], () => ref.parseInline(source, depth))
}
export function parse(source: string): Block[] {
  return textCall('parse', () => messageTextInput(source), value => decodeTextTree(value) as Block[], () => ref.parse(source))
}
export function plain(source: string, max = 140): string {
  return textCall('plain', () => ({ ...messageTextInput(source), max: textNumber(max) }), textString, () => ref.plain(source, max))
}
