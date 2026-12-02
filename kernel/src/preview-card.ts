// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// A bounded title-only still for apps without a page renderer. The save kernel
// owns encryption vetoes, safe markup checks and the parser-time remover.
import type { KernelDoc } from './doc.ts'

export function buildPreviewCard(doc: KernelDoc, appName: string): HTMLElement {
  const card = document.createElement('div')
  Object.assign(card.style, {
    position: 'fixed', left: '0', top: '0', width: '100%', height: '100%',
    zIndex: '2147483000', boxSizing: 'border-box', padding: '8vw',
    background: '#F7F8FA', color: '#1E2A3A', fontFamily: 'system-ui,sans-serif',
    display: 'flex', flexDirection: 'column', justifyContent: 'center', overflow: 'hidden',
  })
  const name = document.createElement('div')
  name.style.fontSize = '24px'
  name.textContent = appName
  const title = document.createElement('h1')
  Object.assign(title.style, { fontSize: '48px', lineHeight: '1.2', overflowWrap: 'anywhere', margin: '24px 0 0' })
  title.textContent = doc.title.slice(0, 200)
  card.append(name, title)
  return card
}
