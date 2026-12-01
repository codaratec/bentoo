// SPDX-License-Identifier: MIT
// Original layout implementation retained for unsupported/unavailable WASM.
import type { Block, PageSpec, TypeDoc } from "./model.ts";
import { t } from "./i18n.ts";

/** CSS defines the px as 1/96 inch. Everything below follows from that. */
export const PX_PER_IN = 96;
export const PX_PER_MM = PX_PER_IN / 25.4;
/** points, for vertical space — typography's own unit, 72 to the inch */
export const PX_PER_PT = PX_PER_IN / 72;

export type Unit = 'mm' | 'in';

/** px per unit. One table, so no conversion is written twice. */
const PER: Record<Unit, number> = { mm: PX_PER_MM, in: PX_PER_IN };

export const toUnit = (px: number, u: Unit): number => px / PER[u];
export const fromUnit = (v: number, u: Unit): number => v * PER[u];

/**
 * Which unit this reader thinks in.
 *
 * The US, Canada and the Philippines never adopted ISO 216 and their paper is
 * sold in inches; everywhere else is millimetres. A reader's preference, so it
 * follows the VIEWER's locale and never the document — the same rule the
 * language picker follows.
 */
export function unitFor(loc: string): Unit {
  const l = loc.toLowerCase();
  return /(^|-)(us|ca|ph)(-|$)/.test(l) ? 'in' : 'mm';
}

/** Round for display: inches want 2 decimals (0.25in is a real setting), mm 0. */
export function formatLen(px: number, u: Unit): string {
  const v = toUnit(px, u);
  return u === 'in' ? String(Math.round(v * 100) / 100) : String(Math.round(v));
}

/** Read a typed length back. Returns null for anything that is not a number. */
export function parseLen(text: string, u: Unit): number | null {
  const v = Number(String(text).replace(',', '.').trim());
  return Number.isFinite(v) ? fromUnit(v, u) : null;
}

export type SizeId = 'a4' | 'letter' | 'legal';
export type Orientation = 'portrait' | 'landscape';

/**
 * The paper sizes, PORTRAIT, in px at 96dpi. Whole px: see the header — the
 * rounding is a twentieth of a millimetre and it keeps the page an integer
 * number of device-independent pixels, which is what the editor lays out in.
 */
export const PAPER: Record<SizeId, { width: number; height: number }> = {
  a4: { width: Math.round(210 * PX_PER_MM), height: Math.round(297 * PX_PER_MM) },   // 794 × 1123
  letter: { width: 8.5 * PX_PER_IN, height: 11 * PX_PER_IN },                        // 816 × 1056
  legal: { width: 8.5 * PX_PER_IN, height: 14 * PX_PER_IN },                         // 816 × 1344
};

/** Which named size this page is, either way up. Undefined = a custom size. */
export function matchSize(page: PageSpec): SizeId | undefined {
  const w = page.width, h = page.height;
  for (const id of Object.keys(PAPER) as SizeId[]) {
    const p = PAPER[id];
    if ((near(w, p.width) && near(h, p.height)) || (near(w, p.height) && near(h, p.width))) return id;
  }
  return undefined;
}
const near = (a: number, b: number) => Math.abs(a - b) <= 1;

export const orientationOf = (page: PageSpec): Orientation =>
  page.width > page.height ? 'landscape' : 'portrait';

/**
 * Turn the page. Landscape is not a separate size: it is the same sheet with
 * width and height exchanged, which is why this swaps rather than looking
 * anything up — a custom 300×500 page turns too.
 */
export function withOrientation(page: PageSpec, o: Orientation): PageSpec {
  if (orientationOf(page) === o) return { ...page };
  return { ...page, width: page.height, height: page.width };
}

/** Apply a named size, keeping the page's current orientation. */
export function withSize(page: PageSpec, id: SizeId, o = orientationOf(page)): PageSpec {
  const p = PAPER[id];
  return withOrientation({ ...page, width: p.width, height: p.height }, o);
}

/** PageSpec plus the two optional margins core does not know about yet. */
export interface PageGeom extends PageSpec {
  marginLeft?: number;
  marginRight?: number;
}
export interface Margins { top: number; right: number; bottom: number; left: number }

/** The four margins. Left and right fall back to `marginX` when absent. */
export function margins(page: PageSpec): Margins {
  const g = page as PageGeom;
  return {
    top: page.marginTop,
    bottom: page.marginBottom,
    left: g.marginLeft ?? page.marginX,
    right: g.marginRight ?? page.marginX,
  };
}

/**
 * Write four margins back.
 *
 * Symmetric margins are stored as `marginX` ALONE — the field every existing
 * file and every older build already understands. `marginLeft`/`marginRight`
 * appear only when the two sides genuinely differ (a bound document), so the
 * common page never depends on a field the core has not shipped yet.
 */
export function withMargins(page: PageSpec, m: Margins): PageGeom {
  const out: PageGeom = { ...(page as PageGeom), marginTop: m.top, marginBottom: m.bottom };
  if (near(m.left, m.right)) {
    out.marginX = Math.round(m.left);
    delete out.marginLeft;
    delete out.marginRight;
  } else {
    out.marginX = Math.round(Math.min(m.left, m.right));   // the fallback stays sane
    out.marginLeft = Math.round(m.left);
    out.marginRight = Math.round(m.right);
  }
  return out;
}

/** What is left for text once the margins have had their share. */
export function contentBox(page: PageSpec): { width: number; height: number } {
  const m = margins(page);
  return { width: page.width - m.left - m.right, height: page.height - m.top - m.bottom };
}

/** A page must leave at least this much room for text, each way. One inch. */
export const MIN_CONTENT = PX_PER_IN;
/** and the sheet itself must be at least this big, each way */
export const MIN_SHEET = 2 * PX_PER_IN;
export const MAX_SHEET = 48 * PX_PER_IN;

export type PageFault = 'sheet-small' | 'sheet-large' | 'no-width' | 'no-height';

/**
 * Is this page usable?
 *
 * Margins that leave no content area are REJECTED here rather than allowed to
 * reach pagination, where `bodyHeight` would go negative and the break loop
 * would place a page every zero pixels until its 2000-iteration guard fired.
 * The fault is returned as a CODE, not a sentence: this function is called from
 * a node rig with no locale, and the sentence belongs to the dialog.
 */
export function validatePage(page: PageSpec): { ok: true } | { ok: false; fault: PageFault } {
  if (!(page.width >= MIN_SHEET) || !(page.height >= MIN_SHEET)) return { ok: false, fault: 'sheet-small' };
  if (page.width > MAX_SHEET || page.height > MAX_SHEET) return { ok: false, fault: 'sheet-large' };
  const c = contentBox(page);
  if (c.width < MIN_CONTENT) return { ok: false, fault: 'no-width' };
  if (c.height < MIN_CONTENT) return { ok: false, fault: 'no-height' };
  return { ok: true };
}

/** The fault, said out loud. t() at call time, never frozen into a const. */
export function faultText(f: PageFault): string {
  switch (f) {
    case 'sheet-small': return t('That sheet is smaller than 2 inches — pick a bigger page.');
    case 'sheet-large': return t('That sheet is larger than any printer takes.');
    case 'no-width': return t('Those side margins leave no room for text.');
    default: return t('Those top and bottom margins leave no room for text.');
  }
}

// ─────────────────────────────────────────────────── paragraph properties

export type Align = 'left' | 'center' | 'right' | 'justify';
export const ALIGNS: readonly Align[] = ['left', 'center', 'right', 'justify'];

/** The properties a paragraph may carry, and a document may default. */
export interface ParaLayout {
  align?: Align;
  /** space before, px */
  sb?: number;
  /** space after, px */
  sa?: number;
  /** line spacing, as a multiple of the font size */
  lh?: number;
  /** first-line indent, px */
  ind?: number;
}
/** …plus the three that are page-breaking, not typography. */
export interface ParaFlags {
  keepNext?: true;
  keepTogether?: true;
  breakBefore?: true;
}
export type ParaProps = ParaLayout & ParaFlags;

/**
 * What the document means when a paragraph says nothing.
 *
 * These are the STYLESHEET's own values, restated as numbers so the resolver
 * has something to compare against. Justify is the default and stays it: the
 * Knuth–Plass line breaker is what makes justified text worth having, and a
 * word processor that defaults to ragged-right throws that away.
 */
export const DOC_DEFAULTS: Required<ParaLayout> = {
  align: 'justify',
  sb: 0,
  sa: 10,
  lh: 1.62,
  ind: Math.round(1.4 * 17 * 10) / 10,     // the stylesheet's 1.4em at 17px
};

const LAYOUT_KEYS = ['align', 'sb', 'sa', 'lh', 'ind'] as const;
const FLAG_KEYS = ['keepNext', 'keepTogether', 'breakBefore'] as const;

/** A block, read as layout properties. Core has not typed these yet. */
export const propsOf = (b: Block): ParaProps => b as unknown as ParaProps;
/** The document's own defaults, over the built-in ones. */
export const docLayout = (doc: TypeDoc): ParaLayout =>
  ((doc as { layout?: ParaLayout }).layout ?? {});

/** What actually applies to this paragraph: block over document over built-in. */
export function effective(doc: TypeDoc, b: Block): Required<ParaLayout> {
  const d = docLayout(doc), p = propsOf(b);
  const out = { ...DOC_DEFAULTS };
  for (const k of LAYOUT_KEYS) {
    const v = (p[k] ?? d[k]) as never;
    if (v !== undefined) out[k] = v;
  }
  return out;
}

/** What the document says, where the block says nothing. */
export function docEffective(doc: TypeDoc): Required<ParaLayout> {
  const d = docLayout(doc);
  const out = { ...DOC_DEFAULTS };
  for (const k of LAYOUT_KEYS) {
    const v = d[k] as never;
    if (v !== undefined) out[k] = v;
  }
  return out;
}

/**
 * Write properties onto a block — the one place absent-means-default is
 * enforced.
 *
 * A value equal to the document default is DELETED rather than stored, so a
 * paragraph only carries what makes it different. `undefined` in the patch
 * means "back to the default" and deletes too. Mutates, because it is called
 * inside store.commit on the live document.
 */
export function writeProps(doc: TypeDoc, b: Block, patch: Partial<ParaProps>): void {
  const target = b as unknown as Record<string, unknown>;
  const def = docEffective(doc);
  for (const k of LAYOUT_KEYS) {
    if (!(k in patch)) continue;
    const v = patch[k];
    if (v === undefined || v === def[k]) delete target[k];
    else target[k] = v;
  }
  for (const k of FLAG_KEYS) {
    if (!(k in patch)) continue;
    if (patch[k]) target[k] = true; else delete target[k];
  }
}

/**
 * The document defaults, as custom properties for the paper element.
 *
 * Only what differs from the stylesheet is emitted, and `data-lay` is what
 * switches the appended rule block on — a document that never touched any of
 * this renders through the untouched original rules.
 */
export function docVars(doc: TypeDoc): Record<string, string> {
  const d = docLayout(doc);
  const out: Record<string, string> = {};
  if (d.align) out['--lay-align'] = d.align;
  if (d.lh !== undefined) out['--lay-lh'] = String(d.lh);
  if (d.sb !== undefined) out['--lay-sb'] = `${d.sb}px`;
  if (d.sa !== undefined) out['--lay-sa'] = `${d.sa}px`;
  if (d.ind !== undefined) out['--lay-ind'] = `${d.ind}px`;
  return out;
}

/** The page geometry, as the custom properties styles.css already reads. */
export function pageVars(page: PageSpec): Record<string, string> {
  const m = margins(page);
  return {
    '--page-w': `${page.width}px`,
    '--page-h': `${page.height}px`,
    '--mar-x': `${page.marginX}px`,
    '--mar-l': `${m.left}px`,
    '--mar-r': `${m.right}px`,
    '--mar-t': `${m.top}px`,
    '--mar-b': `${m.bottom}px`,
  };
}

/**
 * One paragraph's own overrides, as inline CSS.
 *
 * The BLOCK ALONE — no document, on purpose. What a paragraph does not say is
 * not its business, and baking the document default into every element is how
 * "change the document's alignment" stops working.
 *
 * `padding-top: 0` rides with `sb` because the stylesheet spaces consecutive
 * paragraphs with a `margin-top: -10px; padding-top: 10px` pair; overriding
 * only the margin would leave the padding behind and add 10px to whatever the
 * author asked for.
 */
/**
 * Values a style may carry into CSS — checked HERE, where they are written,
 * not only in parseDoc: a collaborator's synced op never passes parseDoc, and
 * a string like `0;background:url(…)` needs no `<` to inject a declaration
 * (into the editor, print and the preview saved in every file).
 */
export const cssAlign = (v: unknown): string | null =>
  v === 'left' || v === 'center' || v === 'right' || v === 'justify' ? v : null;
export const cssLen = (v: unknown, lo: number, hi: number): number | null =>
  typeof v === 'number' && Number.isFinite(v) && v >= lo && v <= hi ? v : null;

export function blockStyle(b: Block): string {
  const p = propsOf(b);
  const out: string[] = [];
  const align = cssAlign(p.align), lh = cssLen(p.lh, 0.5, 4);
  const sb = cssLen(p.sb, 0, 2000), sa = cssLen(p.sa, 0, 2000), ind = cssLen(p.ind, -2000, 2000);
  if (align) out.push(`text-align:${align}`);
  if (lh !== null) out.push(`line-height:${lh}`);
  if (sb !== null) out.push(`margin-top:${sb}px`, 'padding-top:0');
  if (sa !== null) out.push(`margin-bottom:${sa}px`);
  if (ind !== null) out.push(`text-indent:${ind}px`);
  return out.join(';');
}

// ──────────────────────────────────────────────── the page-breaking hints

/** A line box as pagination measures it, tagged with the block it belongs to. */
export interface LineBox { top: number; bottom: number; id?: string }

/**
 * A unit a page break may fall between. Ordinary text gives one atom per LINE,
 * which is exactly the freedom pagination has today; a keep hint fuses lines,
 * or whole blocks, into one.
 */
export interface Atom {
  top: number;
  bottom: number;
  /** the lines inside, so an oversized atom can still be broken */
  lines: LineBox[];
  /** the author put a page break before this atom */
  forced: boolean;
}

/**
 * Group measured line boxes into break atoms.
 *
 * Reads the BODY for hints and the BOXES for geometry, and nothing else — no
 * DOM, so the interesting cases are testable in node. Boxes with no block id
 * (a stray text node) are treated as ordinary lines, which is the behaviour
 * pagination has today.
 */
export function atomize(body: readonly Block[], boxes: readonly LineBox[]): Atom[] {
  const prop = new Map<string, ParaProps>();
  const order = new Map<string, number>();
  body.forEach((b, i) => { prop.set(b.id, propsOf(b)); order.set(b.id, i); });

  // consecutive boxes of one block are a run; a box with no id is its own run
  type Run = { id?: string; lines: LineBox[] };
  const runs: Run[] = [];
  for (const box of boxes) {
    const last = runs[runs.length - 1];
    if (last && box.id && last.id === box.id) last.lines.push(box);
    else runs.push({ id: box.id, lines: [box] });
  }

  const atoms: Atom[] = [];
  for (let i = 0; i < runs.length; i++) {
    const group: Run[] = [runs[i]];
    let forced = !!(runs[i].id && prop.get(runs[i].id!)?.breakBefore);
    // keepNext fuses this run with the next — repeatedly, so a stack of
    // headings holds together. A break the author asked for WINS over a keep:
    // fusing across it would silently discard the break.
    while (i + 1 < runs.length) {
      const here = runs[i].id ? prop.get(runs[i].id!) : undefined;
      const next = runs[i + 1].id ? prop.get(runs[i + 1].id!) : undefined;
      if (!here?.keepNext || next?.breakBefore) break;
      group.push(runs[++i]);
    }
    const atomic = group.length > 1 ||
      !!(group[0].id && prop.get(group[0].id!)?.keepTogether);
    const lines = group.flatMap(r => r.lines);
    if (!lines.length) continue;
    if (atomic) {
      atoms.push({
        top: Math.min(...lines.map(l => l.top)),
        bottom: Math.max(...lines.map(l => l.bottom)),
        lines, forced,
      });
    } else {
      for (const l of lines) {
        atoms.push({ top: l.top, bottom: l.bottom, lines: [l], forced });
        forced = false;                     // only the first line carries it
      }
    }
  }
  return atoms;
}

/**
 * Where the page ends: the paper-space y of the first atom that will not fit
 * in `avail` starting from `start`, or Infinity if everything left fits.
 *
 * With no hints anywhere this is line-for-line the loop paginate.ts runs today,
 * which is the point — the hints are an addition, not a new pagination.
 *
 * The escape hatch: an atom that is taller than the whole page can never be
 * honoured, so when the overflowing atom is the one the page STARTS with, the
 * break falls at a line inside it. Without that, a keep-together paragraph
 * longer than a page would return `start` as the break and pagination would
 * emit zero-height pages until its guard tripped.
 */
export function breakY(atoms: readonly Atom[], start: number, avail: number): number {
  for (const a of atoms) {
    if (a.top < start - 0.5) continue;
    if (a.forced && a.top > start + 0.5) return a.top;
    if (a.bottom - start > avail) {
      if (a.top > start + 0.5) return a.top;
      for (const l of a.lines) {
        if (l.bottom - start > avail && l.top > start + 0.5) return l.top;
      }
      return Infinity;                      // not even one line fits; take it
    }
  }
  return Infinity;
}

