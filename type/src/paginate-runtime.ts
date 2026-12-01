// SPDX-License-Identifier: MIT
// Synchronous browser adapter for the resumable Rust planner. Note lists are
// measured exactly, including the second measurement after cycle deferral.
import { invokeRuntime } from './runtime.ts';
import { blockHints, layoutJsonSafe } from './layout-core.ts';
import { paginateCompat, type MeasureNotes, type PaginationInput } from './paginate-compat.ts';
import type { Page } from './paginate.ts';

type Invoke = (request: { op: string; [key: string]: unknown }) => { ok: boolean; [key: string]: unknown } | null;
const active = new Set<number>();
let sequence = 0;
function allocateHandle(): number {
  do { sequence = sequence >= 0xffff_ffff ? 1 : sequence + 1; } while (active.has(sequence));
  active.add(sequence);
  return sequence;
}
const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);
function pagesOf(value: unknown): Page[] | null {
  if (!Array.isArray(value) || value.length < 1 || value.length > 2000) return null;
  const pages: Page[] = [];
  for (const p of value) {
    if (!p || p.n !== pages.length + 1 || !finite(p.start) || (p.end !== null && !finite(p.end)) || !finite(p.reserved) || !Array.isArray(p.notes) || !p.notes.every((id: unknown) => typeof id === 'string')) return null;
    if (p.start !== (pages.length ? pages[pages.length - 1].end : 0) || (p.end !== null && p.end <= p.start + 0.5) || (p.end === null && pages.length !== value.length - 1)) return null;
    pages.push({ n: p.n, start: p.start, end: p.end === null ? Infinity : p.end, notes: p.notes, reserved: p.reserved });
  }
  return pages;
}

/** invoke is injectable only at this private adapter boundary for failure rigs. */
export function planPagination(input: PaginationInput, measureNotes: MeasureNotes, invoke: Invoke = invokeRuntime): Page[] {
  const measured: { ids: string[]; height: number }[] = [];
  let handle: number | undefined;
  try {
    if (input.body.length + input.boxes.length + input.marks.length > 100_000) throw new Error('pagination projection budget');
    const projection = { height: input.height, body: blockHints(input.body), boxes: input.boxes, marks: input.marks };
    if (!layoutJsonSafe(projection)) throw new Error('unsupported pagination projection');
    handle = allocateHandle();
    let reply = invoke({ op: 'type.paginate.start', handle, ...projection });
    for (let calls = 0; calls <= 34_000; calls++) {
      if (reply?.ok !== true || reply.handle !== handle) throw new Error('pagination runtime unavailable');
      if (reply.status === 'done') {
        const pages = pagesOf(reply.pages);
        if (!pages) throw new Error('invalid pagination pages');
        return pages;
      }
      if (reply.status !== 'measure' || !Array.isArray(reply.ids) || !reply.ids.length || !reply.ids.every(id => typeof id === 'string') || reply.ids.length > input.marks.length + 1) throw new Error('invalid pagination measurement');
      const ids = [...reply.ids] as string[];
      const height = measureNotes([...ids]);
      measured.push({ ids, height });
      if (!finite(height) || Object.is(height, -0)) throw new Error('unsupported note measurement');
      reply = invoke({ op: 'type.paginate.advance', handle, height });
    }
    throw new Error('pagination request guard');
  } catch {
    // Restart from the same geometry. Replay successful exact measurements so
    // a lost advance response cannot cause duplicate browser layout work.
    let at = 0;
    let replay = true;
    return paginateCompat(input, ids => {
      const prior = measured[at++];
      if (replay && prior && prior.ids.length === ids.length && prior.ids.every((id, i) => id === ids[i])) return prior.height;
      replay = false;
      return measureNotes(ids);
    });
  } finally {
    if (handle !== undefined) {
      try { invoke({ op: 'type.paginate.dispose', handle }); } catch { /* an unavailable instance retains no usable session */ }
      active.delete(handle);
    }
  }
}
