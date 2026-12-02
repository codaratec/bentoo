// SPDX-License-Identifier: MIT
// Browser API for the independent Rust math typesetter. No layout math lives here.
import * as original from './layout-compat.ts';
import type { MathNode } from './parse-compat.ts';
import { mathCall, sourceCall, layoutCall, decodeBox, decodeErrors, fromUnits, toUnits, displayOption, type MathInvoke } from './runtime.ts';
export type { Box, LayoutOpts, Rendered } from './layout-compat.ts';
export { ZW } from './layout-compat.ts';
export function esc(s: string): string {
  if (typeof s !== 'string') return original.esc(s);
  try { return fromUnits(mathCall('escape', { text: toUnits(s) })); } catch { return original.esc(s); }
}
export function num(v: number): string {
  if (typeof v !== 'number') return original.num(v);
  const value = mathCall('num', Number.isFinite(v) ? { value: v } : { special: String(v) });
  return typeof value === 'string' ? value : original.num(v);
}
export function layout(node: MathNode, st: Parameters<typeof original.layout>[1]): original.Box {
  const value = layoutCall(node, st), box = decodeBox(value, true);
  return box ? box as original.Box : original.layout(node, st);
}
export function layoutMath(root: MathNode, opts: original.LayoutOpts = {}): original.Box {
  const display = displayOption(opts);
  if (display === null) return original.layoutMath(root, opts);
  const box = decodeBox(layoutCall(root, { style: display ? 'D' : 'T' }), true);
  return box ? box as original.Box : original.layoutMath(root, opts);
}
export function renderMath(src: string, opts: original.LayoutOpts = {}, invoke?: MathInvoke): original.Rendered {
  const display = displayOption(opts);
  if (typeof src === 'string' && display !== null) {
    const value = sourceCall('render', src, display, invoke), box = decodeBox(value);
    if (box && box.html && value && typeof value === 'object' && 'errors' in value) {
      try { return { html: box.html, h: box.h, d: box.d, errors: decodeErrors(value.errors) }; } catch { /* whole original operation */ }
    }
  }
  return original.renderMath(src, opts);
}
