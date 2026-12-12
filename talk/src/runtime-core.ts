// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Returned indices map to original message objects: no file pool or capability
// crosses this bridge. Null means retain the existing TypeScript behavior.
import { invokeRuntime } from './runtime.ts'
import type { Message, Pin } from './model.ts'

type Reply = Record<string, unknown>
type ThreadMessage = Pick<Message, 'id' | 're'>
function invoke(op: string, data: Record<string, unknown>): Reply | null {
  const reply = invokeRuntime({ op, ...data }) as Reply | null
  return reply?.ok === true ? reply : null
}
const threadProjection = (messages: ThreadMessage[]) => messages.map(({ id, re }) => ({ id, re }))
const indices = (value: unknown, length: number): value is number[] => Array.isArray(value)
  && value.every((index) => Number.isInteger(index) && index >= 0 && index < length)

export function runtimeThreadRoots(messages: ThreadMessage[]): Map<string, string> | null {
  const roots = invoke('talk.threadRoots', { messages: threadProjection(messages) })?.roots
  if (!Array.isArray(roots) || !roots.every((entry) => Array.isArray(entry) && entry.length === 2 && entry.every((v) => typeof v === 'string'))) return null
  return new Map(roots as [string, string][])
}
export function runtimeThreadIndices(messages: ThreadMessage[], id: string): number[] | null {
  const result = invoke('talk.thread', { messages: threadProjection(messages), id })?.indices
  return indices(result, messages.length) ? result : null
}
export function runtimeThreadSummary(messages: Message[]): Map<string, { n: number; last: number }> | null {
  const summaries = invoke('talk.threadSummary', { messages: messages.map(({ id, re, at }) => ({ id, re, at })) })?.summaries
  if (!Array.isArray(summaries) || !summaries.every((entry) => Array.isArray(entry) && entry.length === 2
    && typeof entry[0] === 'string' && entry[1] && Number.isInteger(entry[1].n) && entry[1].n >= 0
    && Number.isInteger(entry[1].lastIndex) && entry[1].lastIndex >= 0 && entry[1].lastIndex < messages.length)) return null
  // Keep the original timestamp, including -0 which JSON serialization erases.
  return new Map(summaries.map(([root, entry]) => [root as string, { n: entry.n as number, last: messages[entry.lastIndex].at }]))
}
export function runtimeReactions(keys: string[], messageId: string): { emoji: string; by: string[] }[] | null {
  const result = invoke('talk.reactions', { keys, messageId })?.reactions
  if (!Array.isArray(result) || !result.every((entry) => entry && typeof entry.emoji === 'string'
    && Array.isArray(entry.by) && entry.by.every((id: unknown) => typeof id === 'string'))) return null
  return result as { emoji: string; by: string[] }[]
}
export function runtimePins(messages: Message[], pins: Record<string, Pin>): { message: Message; by: string; at: number }[] | null {
  const result = invoke('talk.pins', { messages: messages.map(({ id }) => ({ id })), pins })?.pins
  if (!Array.isArray(result) || !result.every((entry) => entry && Number.isInteger(entry.index)
    && entry.index >= 0 && entry.index < messages.length && typeof entry.by === 'string' && Number.isFinite(entry.at))) return null
  return result.map(({ index, by, at }) => {
    const original = pins[messages[index].id]?.at
    return { message: messages[index], by, at: typeof original === 'number' && Number.isFinite(original) ? original : at }
  })
}
export function runtimeUnread(messages: Message[], mark: string | undefined, self: string): { unread: number; mentions: number } | null {
  const reply = invoke('talk.unread', { messages: messages.map(({ id, by, mentions }) => ({ id, by, mentions })), mark, self })
  return reply && Number.isInteger(reply.unread) && Number.isInteger(reply.mentions)
    && (reply.unread as number) >= 0 && (reply.mentions as number) >= 0
    ? { unread: reply.unread as number, mentions: reply.mentions as number } : null
}
