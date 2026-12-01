// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import { PREVIEW_APPS } from './apps.mjs'
import { CATALOGS } from './catalogs.mjs'

const picker = document.querySelector('#language')
let locale = 'en'
try {
  const saved = localStorage.getItem('bento-lang')
  if (Object.hasOwn(CATALOGS, saved)) locale = saved
} catch { /* English remains available when storage is blocked. */ }
const t = (key) => CATALOGS[locale].strings[key] ?? key

for (const [code, catalog] of Object.entries(CATALOGS)) {
  const option = document.createElement('option')
  option.value = code
  option.textContent = catalog.label
  picker.append(option)
}

function render() {
  document.documentElement.lang = locale
  picker.value = locale
  picker.setAttribute('aria-label', t('Language'))
  document.title = `bentoo/. · ${t('All apps')}`
  document.querySelectorAll('[data-i18n]').forEach((node) => { node.textContent = t(node.dataset.i18n) })
  const grid = document.querySelector('#apps')
  grid.replaceChildren()
  for (const app of PREVIEW_APPS) {
    const link = document.createElement('a')
    link.className = `app-card ${app.color}`
    link.href = `/${app.id}/`
    link.target = '_blank'
    link.rel = 'noopener'
    link.dataset.app = app.id
    const icon = document.createElement('span')
    icon.className = 'app-icon'
    icon.setAttribute('aria-hidden', 'true')
    icon.textContent = app.glyph
    const name = document.createElement('span')
    name.className = 'app-product'
    name.textContent = `bentoo/${app.id}`
    const heading = document.createElement('h2')
    heading.textContent = t(app.title)
    const description = document.createElement('p')
    description.className = 'app-description'
    description.textContent = t(app.description)
    const footer = document.createElement('div')
    footer.className = 'app-footer'
    const status = document.createElement('span')
    status.className = `status ${app.status}`
    status.textContent = t(app.status === 'released' ? 'Released app' : 'In development')
    const action = document.createElement('span')
    action.className = 'open-app'
    action.textContent = t('Open app')
    footer.append(status, action)
    link.append(icon, name, heading, description, footer)
    grid.append(link)
  }
}

picker.addEventListener('change', () => {
  if (!Object.hasOwn(CATALOGS, picker.value)) return
  locale = picker.value
  try { localStorage.setItem('bento-lang', locale) } catch { /* Session-only language choice. */ }
  render()
})
render()
