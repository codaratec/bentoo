// SPDX-License-Identifier: MIT
// Browser projections for the independent type Rust layout core. The retained
// implementation handles unavailable WASM and values JSON cannot represent.
import type { Block, PageSpec, TypeDoc } from './model.ts';
import { invokeRuntime } from './runtime.ts';
import * as compat from './layout-compat.ts';
import type { Atom, LineBox, Margins, Orientation, PageGeom, ParaLayout, ParaProps, SizeId, Unit } from './layout-compat.ts';
export type { Atom, LineBox, Margins, Orientation, PageGeom, ParaLayout, ParaProps, ParaFlags, PageFault, Align, SizeId, Unit } from './layout-compat.ts';
export { PX_PER_IN, PX_PER_MM, PX_PER_PT, PAPER, MIN_CONTENT, MIN_SHEET, MAX_SHEET, ALIGNS, DOC_DEFAULTS, faultText, propsOf, docLayout, cssAlign, cssLen } from './layout-compat.ts';

const layoutKeys = ['align', 'sb', 'sa', 'lh', 'ind'] as const;
const propKeys = [...layoutKeys, 'keepNext', 'keepTogether', 'breakBefore'] as const;
const pageKeys = ['width', 'height', 'marginX', 'marginTop', 'marginBottom', 'marginLeft', 'marginRight'] as const;
const pick = (value: object, keys: readonly string[]): Record<string, unknown> => {
  const out: Record<string, unknown> = {};
  for (const k of keys) out[k] = (value as Record<string, unknown>)[k];
  return out;
};
// JSON changes NaN/Infinity/-0, and cloning object-valued legacy paragraph
// properties would change their identity. Such inputs retain their old path.
export function layoutJsonSafe(value: unknown, depth = 0): boolean {
  if (depth > 16) return false;
  if (value === undefined || value === null) return true;
  if (typeof value === 'number') return Number.isFinite(value) && !Object.is(value, -0);
  if (typeof value === 'string' || typeof value === 'boolean') return true;
  if (Array.isArray(value)) return value.length <= 100_000 && value.every(v => layoutJsonSafe(v, depth + 1));
  return typeof value === 'object' && Object.values(value).every(v => layoutJsonSafe(v, depth + 1));
}
function call(action: string, input: Record<string, unknown>, family = 'geometry'): unknown {
  if (!layoutJsonSafe(input)) return undefined;
  try {
    const reply = invokeRuntime({ op: `type.layout.${family}`, action, ...input });
    return reply?.ok === true && 'value' in reply ? reply.value : undefined;
  } catch { return undefined; }
}
const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const record = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === 'object' && !Array.isArray(v);
const pageInput = (page: PageSpec) => ({ page: pick(page, pageKeys) });
function numberCall(action: string, value: number, unit: Unit, fallback: () => number): number {
  const result = call(action, { value, unit });
  return finite(result) ? result : fallback();
}
export const toUnit = (px: number, u: Unit): number => numberCall('toUnit', px, u, () => compat.toUnit(px, u));
export const fromUnit = (v: number, u: Unit): number => numberCall('fromUnit', v, u, () => compat.fromUnit(v, u));
export function unitFor(loc: string): Unit {
  const v = call('unitFor', { locale: loc });
  return v === 'in' || v === 'mm' ? v : compat.unitFor(loc);
}
export function formatLen(px: number, u: Unit): string {
  const v = call('formatLen', { value: px, unit: u });
  return finite(v) ? String(v) : compat.formatLen(px, u);
}
export function parseLen(text: string, u: Unit): number | null {
  const v = Number(String(text).replace(',', '.').trim());
  return Number.isFinite(v) ? fromUnit(v, u) : null;
}
export function matchSize(page: PageSpec): SizeId | undefined {
  const v = call('matchSize', pageInput(page));
  return v === null ? undefined : v === 'a4' || v === 'letter' || v === 'legal' ? v : compat.matchSize(page);
}
export function orientationOf(page: PageSpec): Orientation {
  const v = call('orientationOf', pageInput(page));
  return v === 'portrait' || v === 'landscape' ? v : compat.orientationOf(page);
}
export function withOrientation(page: PageSpec, o: Orientation): PageSpec {
  const v = call('withOrientation', { ...pageInput(page), orientation: o });
  return record(v) && finite(v.width) && finite(v.height) ? { ...page, width: v.width, height: v.height } : compat.withOrientation(page, o);
}
export function withSize(page: PageSpec, id: SizeId, o?: Orientation): PageSpec {
  const v = call('withSize', { ...pageInput(page), size: id, orientation: o });
  return record(v) && finite(v.width) && finite(v.height) ? { ...page, width: v.width, height: v.height } : compat.withSize(page, id, o);
}
export function margins(page: PageSpec): Margins {
  const v = call('margins', pageInput(page));
  return record(v) && ['top', 'right', 'bottom', 'left'].every(k => finite(v[k])) ? v as unknown as Margins : compat.margins(page);
}
export function withMargins(page: PageSpec, m: Margins): PageGeom {
  const v = call('withMargins', { ...pageInput(page), margins: m });
  if (!record(v) || !record(v.set) || !Array.isArray(v.remove) || !Object.values(v.set).every(finite)) return compat.withMargins(page, m);
  const out = { ...page, ...v.set } as PageGeom;
  for (const k of v.remove) {
    if (k === 'marginLeft') delete out.marginLeft;
    if (k === 'marginRight') delete out.marginRight;
  }
  return out;
}
export function contentBox(page: PageSpec): { width: number; height: number } {
  const v = call('contentBox', pageInput(page));
  return record(v) && finite(v.width) && finite(v.height) ? { width: v.width, height: v.height } : compat.contentBox(page);
}
export function validatePage(page: PageSpec): ReturnType<typeof compat.validatePage> {
  const v = call('validatePage', pageInput(page));
  if (record(v) && v.ok === true) return { ok: true };
  if (record(v) && v.ok === false && ['sheet-small', 'sheet-large', 'no-width', 'no-height'].includes(v.fault as string)) return v as ReturnType<typeof compat.validatePage>;
  return compat.validatePage(page);
}
const paragraphInput = (doc: TypeDoc, b?: Block) => ({ doc: pick(compat.docLayout(doc), layoutKeys), ...(b ? { props: pick(b, propKeys) } : {}) });
const primitiveProps = (input: Record<string, unknown>): boolean => Object.values(input).every(v => !v || typeof v !== 'object');
function para(action: string, input: Record<string, unknown>): unknown {
  if (Object.values(input).some(v => record(v) && !primitiveProps(v))) return undefined;
  return call(action, input, 'paragraph');
}
export function effective(doc: TypeDoc, b: Block): Required<ParaLayout> {
  const v = para('effective', paragraphInput(doc, b));
  return record(v) && layoutKeys.every(k => k in v) ? v as unknown as Required<ParaLayout> : compat.effective(doc, b);
}
export function docEffective(doc: TypeDoc): Required<ParaLayout> {
  const v = para('docEffective', paragraphInput(doc));
  return record(v) && layoutKeys.every(k => k in v) ? v as unknown as Required<ParaLayout> : compat.docEffective(doc);
}
export function writeProps(doc: TypeDoc, b: Block, patch: Partial<ParaProps>): void {
  const keys = propKeys.filter(k => k in patch);
  const v = para('writeProps', { ...paragraphInput(doc), keys, patch: pick(patch, keys) });
  if (!record(v) || !record(v.set) || !Array.isArray(v.remove) || !Object.keys(v.set).every(k => keys.includes(k as typeof keys[number])) || !v.remove.every(k => typeof k === 'string' && keys.includes(k as typeof keys[number]))) return compat.writeProps(doc, b, patch);
  const target = b as unknown as Record<string, unknown>;
  for (const k of v.remove) delete target[k];
  Object.assign(target, v.set);
}
export function docVars(doc: TypeDoc): Record<string, string> {
  const v = para('docVars', paragraphInput(doc));
  if (!record(v)) return compat.docVars(doc);
  return Object.fromEntries(Object.entries(v).map(([k, n]) => [k, k === '--lay-align' ? n : `${String(n)}${k === '--lay-lh' ? '' : 'px'}`])) as Record<string, string>;
}
export function pageVars(page: PageSpec): Record<string, string> {
  const v = call('pageVars', pageInput(page));
  if (!record(v) || !Object.values(v).every(finite)) return compat.pageVars(page);
  return Object.fromEntries(Object.entries(v).map(([k, n]) => [k, `${n}px`]));
}
export function blockStyle(b: Block): string {
  const v = para('blockStyle', { props: pick(b, propKeys) });
  if (!Array.isArray(v) || !v.every(a => Array.isArray(a) && a.length === 3 && typeof a[0] === 'string' && (typeof a[1] === 'string' || finite(a[1])) && (a[2] === '' || a[2] === 'px'))) return compat.blockStyle(b);
  return v.map(([key, value, unit]) => `${key}:${value}${unit}`).join(';');
}

export function blockHints(body: readonly Block[]): { id: string; keepNext: boolean; keepTogether: boolean; breakBefore: boolean }[] {
  return body.map(b => ({ id: b.id, keepNext: !!compat.propsOf(b).keepNext, keepTogether: !!compat.propsOf(b).keepTogether, breakBefore: !!compat.propsOf(b).breakBefore }));
}
export function atomize(body: readonly Block[], boxes: readonly LineBox[]): Atom[] {
  const input = { body: blockHints(body), boxes };
  if (layoutJsonSafe(input)) {
    const v = call('', input, 'atomize');
    if (Array.isArray(v) && v.every(a => record(a) && finite(a.top) && finite(a.bottom) && typeof a.forced === 'boolean' && Array.isArray(a.lines) && a.lines.every(i => Number.isInteger(i) && i >= 0 && i < boxes.length))) {
      return v.map(a => ({ top: a.top, bottom: a.bottom, forced: a.forced, lines: a.lines.map((i: number) => boxes[i]) }));
    }
  }
  return compat.atomize(body, boxes);
}
export function breakY(atoms: readonly Atom[], start: number, avail: number): number {
  const v = call('', { atoms, start, avail }, 'breakY');
  return v === null ? Infinity : finite(v) ? v : compat.breakY(atoms, start, avail);
}
