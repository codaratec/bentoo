// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Catalogs are embedded; the viewer preference never changes document data.
import { registerI18n, setLocale as setKernelLocale, locale } from '../../kernel/src/i18n.ts'
import { PACKED, PACKED_LOCALES } from './i18n/packed.ts'
export type Catalog = Record<string, string>
const labels: Record<string, string> = { 'zh-Hans': '简体中文' }
registerI18n({ choices: [{ code: 'en', label: 'English' }, ...PACKED_LOCALES.map(code => ({ code, label: labels[code] || code }))], packed: { locales: PACKED_LOCALES, table: PACKED } })
export function setLocale(code: string): void {
  if (typeof window !== 'undefined' && !window.dispatchEvent(new Event('bentoo-mail-before-locale', { cancelable: true }))) return
  const before = locale()
  setKernelLocale(code)
  if (before !== locale() && typeof window !== 'undefined') window.dispatchEvent(new Event('bentoo-mail-locale'))
}
import { i18nApi as kernelApi } from '../../kernel/src/i18n.ts'
export const i18nApi = { ...kernelApi, setLocale }
export { t, locale, localeChoices } from '../../kernel/src/i18n.ts'
export type { LocaleChoice } from '../../kernel/src/i18n.ts'
