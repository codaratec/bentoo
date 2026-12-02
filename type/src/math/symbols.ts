// SPDX-License-Identifier: MIT
// Public symbol data mirrors the tables used by the independent Rust parser.
import * as original from './symbols-compat.ts';
import { mathCall } from './runtime.ts';
export type { Cls, Sym } from './symbols-compat.ts';
const value = mathCall('tables', {});
const tables = value && typeof value === 'object' ? value as typeof original : original;
export const { GREEK_LOWER, GREEK_UPPER, BIG_OPS, INT_OPS, NAMED_OPS, SYMBOLS,
  ESCAPED, CHAR_CLASS, DELIMS, ACCENTS, SPACES, ALPHABETS } = tables;
