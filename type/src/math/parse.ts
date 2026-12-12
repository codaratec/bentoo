// SPDX-License-Identifier: MIT
// Public parser API; normal formulas execute in the independent type WASM.
import * as original from './parse-compat.ts';
import { sourceCall, fromUnits, decodeAst, decodeErrors, type MathInvoke } from './runtime.ts';
export type { MathNode, ParseOut, Variant, StyleName } from './parse-compat.ts';
export { MAX_SOURCE, MAX_NODES, MAX_DEPTH } from './parse-compat.ts';
export function lex(src: string): ReturnType<typeof original.lex> {
  if (typeof src === 'string') {
    const value = sourceCall('lex', src);
    if (Array.isArray(value)) {
      try {
        if (!value.length || value.length > 8001 || value.at(-1)?.t !== 'eof') throw new Error('invalid math tokens');
        return value.map(t => {
          if (!t || !['cmd', 'ch', 'open', 'close', 'sup', 'sub', 'amp', 'nl', 'ws', 'eof'].includes(t.t)) throw new Error('invalid math token');
          return t.t === 'cmd' || t.t === 'ch' ? { t: t.t, v: fromUnits(t.v) } : { t: t.t };
        }) as ReturnType<typeof original.lex>;
      } catch { /* whole original operation */ }
    }
  }
  return original.lex(src);
}
export function parseMath(src: string, invoke?: MathInvoke): original.ParseOut {
  if (typeof src === 'string') {
    const value = sourceCall('parse', src, false, invoke);
    if (value && typeof value === 'object' && 'root' in value && 'errors' in value) {
      try { return { root: decodeAst(value.root), errors: decodeErrors(value.errors) }; } catch { /* whole original operation */ }
    }
  }
  return original.parseMath(src);
}
