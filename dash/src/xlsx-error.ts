// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Libraries keep precise English diagnostics for callers and CLI debugging;
// product notices translate a small, stable set of actionable failure classes.
import { XlsxPackageError } from './xlsx-package.ts'
import { XlsxMetadataError } from './xlsx-metadata.ts'
import { XlsxDrawingError } from './xlsx-drawing.ts'
import { ZipBombError, ZipError } from './zip.ts'
import { t } from './i18n.ts'

export function xlsxErrorMessage(error: unknown): string {
  if (error instanceof ZipBombError || error instanceof XlsxPackageError && error.code === 'budget'
    || error instanceof XlsxDrawingError && error.code === 'budget') return t('The Excel file exceeds the local import or export budget.')
  if (error instanceof XlsxMetadataError) return t('These worksheet settings cannot be safely updated while preserving the original Excel workbook.')
  if (error instanceof XlsxDrawingError) return t('Excel pictures must be embedded PNG, JPEG or GIF images within the local size limit.')
  if (error instanceof XlsxPackageError && error.code !== 'package') return t('This edit cannot be safely written into the original Excel workbook.')
  if (error instanceof ZipError) return t('The original Excel package is damaged or uses an unsupported package structure.')
  return error instanceof Error ? error.message : String(error)
}
