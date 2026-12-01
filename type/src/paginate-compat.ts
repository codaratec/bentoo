// SPDX-License-Identifier: MIT
// Original pagination over one immutable browser geometry projection. This is
// also the complete fallback: never combine a partial Rust plan with JS pages.
import { atomize, breakY } from './layout-compat.ts';
import type { Block } from './model.ts';
import type { Page } from './paginate.ts';
import type { LineBox } from './layout-compat.ts';

export interface PaginationInput {
  body: readonly Block[];
  boxes: readonly LineBox[];
  marks: readonly { y: number; id: string }[];
  height: number;
}
export type MeasureNotes = (ids: string[]) => number;

export function paginateCompat(input: PaginationInput, measureNotes: MeasureNotes): Page[] {
  const boxes = [...input.boxes].sort((a, b) => a.top - b.top);
  const units = atomize(input.body, boxes);
  const notesIn = (start: number, end: number) => input.marks.filter(m => m.y >= start - 0.5 && m.y < end - 0.5).map(m => m.id);
  const pages: Page[] = [];
  const H = input.height;
  let start = 0;
  let deferred: string[] = [];
  let guard = 0;
  while (guard++ < 2000) {
    const carried = deferred;
    deferred = [];
    let reserved = 0;
    let end = Infinity;
    let notes: string[] = carried;
    const seen = new Set<string>();
    for (let iter = 0; iter < 16; iter++) {
      const e = breakY(units, start, H - reserved);
      const ids = carried.concat(notesIn(start, e));
      const need = ids.length ? measureNotes(ids) : 0;
      if (Math.abs(need - reserved) < 0.5) { end = e; notes = ids; reserved = need; break; }
      const key = `${ids.length}:${Math.round(need)}`;
      if (seen.has(key)) {
        if (ids.length > carried.length) { notes = ids.slice(0, -1); deferred = ids.slice(-1); }
        else notes = ids;
        reserved = notes.length ? measureNotes(notes) : 0;
        end = e;
        break;
      }
      seen.add(key);
      reserved = need; end = e; notes = ids;
    }
    if (isFinite(end) && end <= start + 0.5) {
      const next = boxes.find(b => b.top > start + 0.5);
      end = next ? next.top : Infinity;
    }
    pages.push({ n: pages.length + 1, start, end, notes, reserved });
    if (!isFinite(end)) break;
    start = end;
  }
  return pages;
}
