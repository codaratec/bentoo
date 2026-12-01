// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import type { CellOverride } from './model.ts'

/** Content replacement removes both executable and preserved Excel formulas.
 * A plain replacement lives in column data, so an older value override must
 * also go. Formatting and unknown metadata remain, and callers record the
 * result with setOverrides so undo restores the exact displaced source.
 */
export function replacementOverride(had: CellOverride | undefined, formula?: string): CellOverride | null {
  const { f: _f, xlsxF: _xlsxF, ...rest } = had ?? {}
  const next: CellOverride = rest
  if (formula !== undefined) next.f = formula
  else delete next.v
  return Object.keys(next).length ? next : null
}
export const hasContentOverride = (had: CellOverride | undefined): boolean => !!had &&
  (had.f !== undefined || had.xlsxF !== undefined || Object.hasOwn(had, 'v'))
