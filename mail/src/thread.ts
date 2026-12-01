// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//
// Conversations, built locally from Message-ID, References and In-Reply-To.
//
// Two messages are in one thread when a chain of references joins them, and
// for no other reason: never the subject (two people writing "Hello" are not
// talking to each other). A reference to a message the file does not hold
// still joins the two messages that name it, so a thread survives a missing
// middle.
//
// Where a message is filed does not matter: a reply kept in Sent sits in the
// thread of the message it answers. The exceptions are Trash and Spam. Mail in
// either is threaded only with mail in the same folder, so a deleted message
// never reappears inside a conversation, and junk can never attach itself to a
// real one by quoting its Message-ID.
//
// Pure: no DOM, so the rig runs it under node. Nothing here copies a message.

import type { Folder, StoredMessage } from './model.ts';
import { invokeRuntime } from './runtime.ts';

export interface ThreadMessage { msg: StoredMessage; folder: Folder }

export interface Thread {
  /** the id of the thread's oldest message; stable while that message stays */
  id: string;
  /** oldest first */
  items: ThreadMessage[];
  /** when the newest message is dated */
  latest: number;
}

export interface ThreadIndex {
  /** newest first */
  threads: Thread[];
  /** stored message id → its thread */
  of: Map<string, Thread>;
}

/** Mail in these folders is kept out of every other folder's conversations. */
export const isApart = (f: Folder): boolean => f.role === 'trash' || f.role === 'spam';

/** When a message is dated; one with no usable Date header sorts by when it was added. */
export const when = (m: StoredMessage): number => (m.sum.date > 0 ? m.sum.date : m.added || 0);

/** Rust decides reference membership and stable order. Keep the exact message
 * and folder objects, as the reader and selection maps depend on their identity.
 * Raw MIME, account credentials, bodies and attachments never cross the ABI. */
function runtimeThreads(folders: Folder[]): ThreadIndex | null {
  const projection = folders.map((folder) => ({
    id: folder.id, role: folder.role,
    messages: folder.messages.map((msg) => ({ id: msg.id, msgid: msg.sum.msgid, refs: msg.sum.refs, when: when(msg) })),
  }));
  // JS-only legacy values stay on the compatibility path rather than being
  // coerced by JSON.stringify (NaN/Infinity and malformed timestamp strings).
  if (projection.some((folder) => folder.messages.some((msg) => !Number.isFinite(msg.when)))) return null;
  const reply = invokeRuntime({ op: 'mail.threads', folders: projection });
  if (!reply?.ok) return null;
  const groups = reply.groups;
  const order = reply.order;
  if (!Array.isArray(groups) || !Array.isArray(order) || order.length !== groups.length) return null;
  const all = folders.flatMap((folder) => folder.messages.map((msg) => ({ msg, folder })));
  const seen = new Set<number>();
  for (const group of groups) {
    if (!Array.isArray(group) || !group.length) return null;
    for (const index of group) {
      if (!Number.isInteger(index) || index < 0 || index >= all.length || seen.has(index)) return null;
      seen.add(index);
    }
  }
  if (seen.size !== all.length || new Set(order).size !== groups.length
    || order.some((index) => !Number.isInteger(index) || index < 0 || index >= groups.length)) return null;
  const threads: Thread[] = groups.map((indices: number[]) => {
    const items = indices.map((index) => all[index]);
    return { id: items[0].msg.id, items, latest: when(items[items.length - 1].msg) };
  });
  const of = new Map<string, Thread>();
  // Build `of` BEFORE sorting threads, like the original algorithm: a damaged
  // file can repeat a stored id in isolated folders, and its last group wins.
  for (const thread of threads) for (const item of thread.items) of.set(item.msg.id, thread);
  return { threads: order.map((index: number) => threads[index]), of };
}

export function buildThreads(folders: Folder[]): ThreadIndex {
  const derived = runtimeThreads(folders);
  if (derived) return derived;
  // union-find over reference keys, path-halving, by index
  const index = new Map<string, number>();
  const parent: number[] = [];
  const node = (key: string): number => {
    let i = index.get(key);
    if (i === undefined) { i = parent.length; parent.push(i); index.set(key, i); }
    return i;
  };
  const find = (i: number): number => {
    while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i]; }
    return i;
  };
  const union = (a: number, b: number) => { a = find(a); b = find(b); if (a !== b) parent[b] = a; };

  const all: Array<{ item: ThreadMessage; n: number }> = [];
  for (const folder of folders) {
    // A separate key space per set-apart folder: its mail cannot join another's.
    const space = isApart(folder) ? `${folder.id}\u0000` : '';
    for (const msg of folder.messages) {
      // A message with no Message-ID is still one node, under its own stored id.
      const n = node(msg.sum.msgid ? `${space}i:${msg.sum.msgid}` : `${space}s:${msg.id}`);
      for (const ref of msg.sum.refs) if (ref) union(n, node(`${space}i:${ref}`));
      all.push({ item: { msg, folder }, n });
    }
  }

  const byRoot = new Map<number, ThreadMessage[]>();
  for (const { item, n } of all) {
    const r = find(n);
    const list = byRoot.get(r);
    if (list) list.push(item); else byRoot.set(r, [item]);
  }

  const threads: Thread[] = [];
  const of = new Map<string, Thread>();
  for (const items of byRoot.values()) {
    if (items.length > 1) items.sort((a, b) => when(a.msg) - when(b.msg));
    const thread: Thread = { id: items[0].msg.id, items, latest: when(items[items.length - 1].msg) };
    threads.push(thread);
    for (const it of items) of.set(it.msg.id, thread);
  }
  threads.sort((a, b) => b.latest - a.latest);
  return { threads, of };
}

/** The threads with at least one message in `folderId`, newest first. */
export function threadsIn(index: ThreadIndex, folderId: string): Thread[] {
  return index.threads.filter((t) => t.items.some((it) => it.folder.id === folderId));
}

/** The threads with at least one message carrying `labelId`. Trash and Spam are left out. */
export function threadsLabelled(index: ThreadIndex, labelId: string): Thread[] {
  return index.threads.filter((t) => t.items.some((it) => !isApart(it.folder) && it.msg.labels.includes(labelId)));
}

export const threadUnread = (t: Thread): boolean => t.items.some((it) => !it.msg.flags.seen && !it.msg.flags.draft);
export const threadStarred = (t: Thread): boolean => t.items.some((it) => !!it.msg.flags.star);
