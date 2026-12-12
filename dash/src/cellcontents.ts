// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import type { CellOverride } from './model.ts'

/** Content replacement removes both executable and preserved Excel formulas.
 * An older value override must also go; a new formula derives its own value.
 * Formatting and unknown metadata remain, and callers record the
 * result with setOverrides so undo restores the exact displaced source.
 */
export function replacementOverride(had: CellOverride | undefined, formula?: string): CellOverride | null {
  const { f: _f, xlsxF: _xlsxF, v: _v, ...rest } = had ?? {}
  const next: CellOverride = rest
  if (formula !== undefined) next.f = formula
  return Object.keys(next).length ? next : null
}
export const hasContentOverride = (had: CellOverride | undefined): boolean => !!had &&
  (had.f !== undefined || had.xlsxF !== undefined || Object.hasOwn(had, 'v'))
