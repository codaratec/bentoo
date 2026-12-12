// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

// Browser adapter for our standalone SVG writer. No DOM screenshot, fonts or
// image resources are fetched: only the writer's geometry and text may enter
// the local blob image. Keep routing/layout/escaping in svg.ts.
import { safeColor } from './svg.ts'

const MAX_SIDE = 8192
const MAX_PIXELS = 16 * 1024 * 1024
const MAX_SVG_CHARS = 16 * 1024 * 1024
const SVG_NS = 'http://www.w3.org/2000/svg'
const TAGS = new Set(['svg', 'g', 'path', 'rect', 'circle', 'text', 'tspan', 'title', 'desc'])
const ATTRS = new Set([
  'xmlns', 'viewBox', 'width', 'height', 'role', 'x', 'y', 'rx', 'ry', 'cx', 'cy', 'r', 'd',
  'fill', 'stroke', 'stroke-width', 'stroke-linejoin', 'stroke-linecap', 'stroke-dasharray',
  'opacity', 'transform', 'font-family', 'font-size', 'font-weight', 'text-anchor', 'xml:space',
])

export class PngExportError extends Error {
  constructor(readonly reason: 'size' | 'render') {
    super(reason === 'size' ? 'Drawing exceeds PNG export limits.' : 'PNG rendering failed.')
  }
}

/** The writer's complete active-page/selection SVG, including its viewBox,
 * padding, background and transparency, at one pixel per document unit. */
export async function svgToPng(svg: string): Promise<Blob> {
  if (svg.length > MAX_SVG_CHARS) throw new PngExportError('size')
  const parsed = new DOMParser().parseFromString(svg, 'image/svg+xml')
  const root = parsed.documentElement
  if (parsed.doctype || parsed.querySelector('parsererror') || root.localName !== 'svg' || root.namespaceURI !== SVG_NS
    || [...parsed.childNodes].some(node => node.nodeType === Node.PROCESSING_INSTRUCTION_NODE)) throw new PngExportError('render')
  const width = Math.ceil(Number(root.getAttribute('width')))
  const height = Math.ceil(Number(root.getAttribute('height')))
  if (!Number.isSafeInteger(width) || !Number.isSafeInteger(height) || width < 1 || height < 1
    || width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_PIXELS) throw new PngExportError('size')
  const view = (root.getAttribute('viewBox') ?? '').trim().split(/[ ,]+/).map(Number)
  if (view.length !== 4 || !view.every(Number.isFinite) || !(view[2] > 0 && view[3] > 0)) throw new PngExportError('render')
  for (const node of [root, ...root.querySelectorAll('*')]) {
    if (node.namespaceURI !== SVG_NS || !TAGS.has(node.localName)) throw new PngExportError('render')
    for (const attr of node.attributes) {
      if (!ATTRS.has(attr.name) || ((attr.name === 'fill' || attr.name === 'stroke') && safeColor(attr.value, '') !== attr.value)) {
        throw new PngExportError('render')
      }
    }
  }
  // Expand only the right/bottom padding by the fractional pixel, keeping one
  // pixel per document unit. Resizing just width/height would letterbox an odd
  // aspect ratio and make an opaque page acquire transparent edge pixels.
  const background = [...root.children].find(node => node.localName === 'rect'
    && Number(node.getAttribute('x')) === view[0] && Number(node.getAttribute('y')) === view[1]
    && Number(node.getAttribute('width')) === view[2] && Number(node.getAttribute('height')) === view[3])
  background?.setAttribute('width', String(width))
  background?.setAttribute('height', String(height))
  root.setAttribute('viewBox', `${view[0]} ${view[1]} ${width} ${height}`)
  root.setAttribute('width', String(width))
  root.setAttribute('height', String(height))
  const image = new Image()
  const canvas = document.createElement('canvas')
  let url: string | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  try {
    url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(root)], { type: 'image/svg+xml' }))
    await new Promise<void>((resolve, reject) => {
      timer = setTimeout(() => reject(new PngExportError('render')), 15_000)
      image.onload = () => resolve()
      image.onerror = () => reject(new PngExportError('render'))
      image.src = url!
    })
    clearTimeout(timer)
    canvas.width = width
    canvas.height = height
    const ctx = canvas.getContext('2d')
    if (!ctx) throw new PngExportError('render')
    ctx.drawImage(image, 0, 0, width, height)
    return await new Promise<Blob>((resolve, reject) => {
      timer = setTimeout(() => reject(new PngExportError('render')), 15_000)
      canvas.toBlob(blob => blob?.type === 'image/png' ? resolve(blob) : reject(new PngExportError('render')), 'image/png')
    })
  } catch (error) {
    throw error instanceof PngExportError ? error : new PngExportError('render')
  } finally {
    clearTimeout(timer)
    image.onload = image.onerror = null
    image.removeAttribute('src')
    if (url) URL.revokeObjectURL(url)
    // Release the RGBA backing store promptly, including after a failed encode.
    canvas.width = canvas.height = 0
  }
}
