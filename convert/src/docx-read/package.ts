// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Bound the archive before decompressing, then use the shared CRC-checked ZIP
// reader. No relationships are fetched: the package is the only byte source.
import { readZip, type ZipParts } from '../../../kernel/src/convert/zip.ts'
import { parseXml, kids, attr, NS, type XElem } from '../xml.ts'

export class DocxError extends Error {
  code: string
  constructor(code: string, message: string) { super(message); this.name = 'DocxError'; this.code = code }
}
export const DOCX_LIMITS = { inputBytes: 24 * 1024 * 1024, totalBytes: 32 * 1024 * 1024, entryBytes: 8 * 1024 * 1024,
  xmlBytes: 4 * 1024 * 1024, entries: 2048, nodes: 100_000, depth: 96, blocks: 20_000, imageBytes: 4 * 1024 * 1024, imagesBytes: 12 * 1024 * 1024 } as const
export const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'
export const R = NS.r
export type Relation = { type: string; target: string; external: boolean }
export type Relations = Map<string, Relation>
const utf8 = new TextDecoder('utf-8', { fatal: true })
const fail = (message: string): never => { throw new DocxError('invalid-zip', message) }
function partName(raw: string): string | null {
  try {
    const name = decodeURIComponent(raw)
    return /[\\\x00-\x1f:?#]/.test(name) ? null : name
  } catch { return null }
}
export async function openPackage(bytes: Uint8Array): Promise<ZipParts> {
  if (bytes.length > DOCX_LIMITS.inputBytes) throw new DocxError('limit', 'The DOCX file exceeds the 24 MB input limit.')
  if (bytes[0] === 0xd0 && bytes[1] === 0xcf) throw new DocxError('encrypted', 'Encrypted Word files and older .doc files must be saved as an unencrypted .docx first.')
  if (bytes.length < 22) fail('This is not a complete DOCX ZIP file.')
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  let end = -1
  for (let p = bytes.length - 22; p >= Math.max(0, bytes.length - 65557); p--) if (v.getUint32(p, true) === 0x06054b50 && p + 22 + v.getUint16(p + 20, true) === bytes.length) { end = p; break }
  if (end < 0) fail('The DOCX ZIP directory is missing or damaged.')
  if (v.getUint16(end + 4, true) || v.getUint16(end + 6, true)) fail('Split ZIP archives are not supported.')
  const count = v.getUint16(end + 10, true), offset = v.getUint32(end + 16, true), size = v.getUint32(end + 12, true)
  if (count === 65535 || offset === 0xffffffff || count > DOCX_LIMITS.entries) throw new DocxError('limit', 'The DOCX archive has too many parts or uses ZIP64.')
  if (offset + size !== end || v.getUint16(end + 8, true) !== count) fail('The DOCX ZIP directory is inconsistent.')
  let p = offset, total = 0
  const names = new Set<string>()
  for (let i = 0; i < count; i++) {
    if (p + 46 > end || v.getUint32(p, true) !== 0x02014b50) fail('The DOCX ZIP directory is damaged.')
    const flags = v.getUint16(p + 8, true), method = v.getUint16(p + 10, true), compressed = v.getUint32(p + 20, true), unpacked = v.getUint32(p + 24, true)
    const n = v.getUint16(p + 28, true), extra = v.getUint16(p + 30, true), comment = v.getUint16(p + 32, true), local = v.getUint32(p + 42, true)
    if (flags & 0x41) throw new DocxError('encrypted', 'Password-encrypted DOCX archives cannot be imported. Save an unencrypted .docx first.')
    if (![0, 8].includes(method)) fail('This DOCX archive uses an unsupported compression method.')
    if (p + 46 + n + extra + comment > end || local + 30 > offset || local === 0xffffffff) fail('A DOCX ZIP entry is outside the package.')
    let rawName = ''
    try { rawName = utf8.decode(bytes.subarray(p + 46, p + 46 + n)) } catch { fail('A DOCX ZIP part name is invalid.') }
    const name = partName(rawName)
    if (!name || name.startsWith('/') || name.split('/').some(x => x === '.' || x === '..') || names.has(name)) fail('The DOCX archive contains an unsafe or duplicate part name.')
    names.add(name!)
    total += unpacked
    if (unpacked > DOCX_LIMITS.entryBytes || total > DOCX_LIMITS.totalBytes || (unpacked > 1024 * 1024 && unpacked > Math.max(compressed, 1) * 200)) throw new DocxError('limit', 'The DOCX unpacked size or compression ratio exceeds the import limit.')
    if (v.getUint32(local, true) !== 0x04034b50 || (v.getUint16(local + 6, true) & 0x41)) fail('A DOCX ZIP local header is invalid.')
    const at = local + 30 + v.getUint16(local + 26, true) + v.getUint16(local + 28, true)
    if (at + compressed > offset) fail('A DOCX ZIP entry overlaps its directory.')
    p += 46 + n + extra + comment
  }
  if (p !== end) fail('The DOCX ZIP entry count is inconsistent.')
  try { const raw = await readZip(bytes, { maxEntryBytes: DOCX_LIMITS.entryBytes }); return new Map([...raw].map(([name, data]) => [partName(name)!, data])) } catch (error) { throw new DocxError('invalid-zip', `The DOCX archive could not be read: ${(error as Error).message}`) }
}

export function xml(parts: ZipParts, path: string, required = false): XElem | undefined {
  const bytes = parts.get(path)
  if (!bytes) { if (required) throw new DocxError('not-docx', 'A required DOCX part is missing.'); return }
  if (bytes.length > DOCX_LIMITS.xmlBytes) throw new DocxError('limit', 'A DOCX XML part exceeds the 4 MB limit.')
  try {
    const encoding = bytes[0] === 0xff && bytes[1] === 0xfe ? 'utf-16le' : bytes[0] === 0xfe && bytes[1] === 0xff ? 'utf-16be' : 'utf-8'
    const text = new TextDecoder(encoding, { fatal: true }).decode(bytes)
    if (/<!\s*(?:DOCTYPE|ENTITY)/i.test(text)) throw new DocxError('invalid-xml', 'DOCX XML declarations of entities or document types are not allowed.')
    let depth = 0, nodes = 0
    const tags = /<(?:!--[\s\S]*?--|\?[\s\S]*?\?|!\[CDATA\[[\s\S]*?\]\]|(?:[^"'<>]|"[^"]*"|'[^']*')*)>/g
    for (const match of text.matchAll(tags)) {
      const tag = match[0]
      if (/^<(?:!|\?)/.test(tag)) continue
      if (tag.startsWith('</')) depth--
      else { nodes++; if (!tag.endsWith('/>')) depth++ }
      if (depth > DOCX_LIMITS.depth || nodes > DOCX_LIMITS.nodes) throw new DocxError('limit', 'The DOCX XML structure exceeds the nesting or element limit.')
    }
    const root = parseXml(text)
    const stack = [root]
    while (stack.length) { const node = stack.pop()!; node.ns = node.ns.replace('http://purl.oclc.org/ooxml/wordprocessingml/main', W).replace('http://purl.oclc.org/ooxml/drawingml/main', NS.a); stack.push(...kids(node)) }
    return root
  } catch (error) { if (error instanceof DocxError) throw error; throw new DocxError('invalid-xml', 'A DOCX XML part is malformed or uses an unsupported encoding.') }
}

export function resolvePart(base: string, target: string): string | null {
  const decoded = partName(target)
  if (!decoded || decoded.startsWith('//')) return null
  target = decoded
  const out = target.startsWith('/') ? [] : base.split('/').slice(0, -1)
  for (const part of target.split('/')) { if (!part || part === '.') continue; if (part === '..') { if (!out.length) return null; out.pop() } else out.push(part) }
  return out.join('/')
}
export function relationships(parts: ZipParts, base: string): Relations {
  const slash = base.lastIndexOf('/'), name = base.slice(slash + 1), dir = base.slice(0, slash + 1)
  const root = xml(parts, `${dir}_rels/${name}.rels`)
  const out: Relations = new Map()
  if (!root) return out
  if (root.ns !== NS.rel || root.local !== 'Relationships') throw new DocxError('not-docx', 'DOCX relationships are invalid.')
  for (const rel of kids(root, NS.rel, 'Relationship')) {
    const id = attr(rel, 'Id'), type = attr(rel, 'Type'), raw = attr(rel, 'Target'), external = attr(rel, 'TargetMode') === 'External'
    if (!id || !type || !raw || out.has(id)) throw new DocxError('not-docx', 'A DOCX relationship is missing data or duplicated.')
    const target = external ? raw : resolvePart(base, raw)
    if (!target) throw new DocxError('not-docx', 'A DOCX relationship points outside the package.')
    out.set(id, { type, target, external })
  }
  return out
}
