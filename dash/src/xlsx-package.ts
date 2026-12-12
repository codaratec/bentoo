// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Original OPC packages are opaque document assets, not a second spreadsheet
// model. Apply only edits proven against the importer's MODEL baseline: raw
// source XML can contain values/features the current importer cannot display.
import { readZip, writeZip, ZipError, type ZipEntry, type WriteOpts } from './zip.ts'

export const XLSX_PACKAGE_LIMITS = Object.freeze({ archiveBytes: 16 * 1024 * 1024, totalBytes: 64 * 1024 * 1024, partBytes: 32 * 1024 * 1024, entries: 4096, xmlChars: 16 * 1024 * 1024, edits: 200_000 })
const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
const STRICT = 'http://purl.oclc.org/ooxml/spreadsheetml/main'
const REL = 'http://schemas.openxmlformats.org/package/2006/relationships'
const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const CT = 'http://schemas.openxmlformats.org/package/2006/content-types'
const XLSX_MAIN = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml'
const XLSM_MAIN = 'application/vnd.ms-excel.sheet.macroEnabled.main+xml'
const XLSX_MIME = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'
const XLSM_MIME = 'application/vnd.ms-excel.sheet.macroEnabled.12'
const enc = new TextEncoder(), dec = new TextDecoder('utf-8', { fatal: true })

export class XlsxPackageError extends ZipError {
  readonly code: 'budget' | 'package' | 'mapping' | 'formula' | 'style'
  constructor(code: 'budget' | 'package' | 'mapping' | 'formula' | 'style', message: string) { super(message); this.name = 'XlsxPackageError'; this.code = code }
}
function refuse(message: string): never { throw new XlsxPackageError('package', message) }
function budget(message: string): never { throw new XlsxPackageError('budget', message) }
const fold = (s: string): string => s.replace(/[A-Z]/g, c => c.toLowerCase())
const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

export interface XlsxPackageSheet { part: string; relationshipId: string; sheetId: string; name: string; type: string }
export interface XlsxPackageInfo {
  workbookPart: string; macroEnabled: boolean; extension: 'xlsx' | 'xlsm'; mime: string; epoch1904: boolean
  sheets: XlsxPackageSheet[]
}
export interface XlsxPackageSource extends XlsxPackageInfo { dataUrl: string }
export interface XlsxPackageCellEdit {
  /** ORIGINAL worksheet A1 coordinate, after the integration maps stable ids. */
  ref: string
  /** A complete fresh writer <c>; null clears value/formula, retaining format. */
  xml: string | null
  /** Explicit structural deletion; ordinary Excel Delete retains metadata. */
  remove?: boolean
  /** Value/formula edits retain unsupported original style details by default. */
  style?: 'preserve' | 'generated'
  /** Style in the generated import MODEL baseline, before this edit. */
  beforeStyle?: number
  /** Recalculation-only edits retain original shared/array formula metadata. */
  preserveFormula?: boolean
  /** Formatting-only edit: retain the source value/formula payload verbatim. */
  styleOnly?: boolean
}
export interface XlsxPackagePatch {
  sheets?: Array<{ part: string; name?: string; cells?: XlsxPackageCellEdit[] }>
  sharedStringsXml?: string
  stylesXml?: string
  /** Generated import-model styles, used to prove individual style changes. */
  baselineStylesXml?: string
  /** Fresh generated worksheets, not replacements for existing source sheets. */
  newSheets?: Array<{ part: string; name: string; xml: string; state?: 'hidden' | 'veryHidden' }>
  removeSheets?: string[]
  /** Source/new worksheet parts in model order; unmodelled chartsheets follow. */
  sheetOrder?: string[]
  /** Explicit additions/replacements, e.g. authored drawing/media parts. */
  parts?: ZipEntry[]
  removeParts?: string[]
  contentTypes?: Array<{ part: string; contentType: string }>
}
export interface XlsxPackageOutput extends XlsxPackageInfo {
  bytes: Uint8Array; changedParts: string[]; signaturesInvalidated: boolean
}

function keyOf(name: string, directory = false): string {
  // Some producers explicitly store empty ZIP folders. They are container
  // records, not OPC parts, and cannot be relationship/content-type targets.
  if (directory && name.endsWith('/')) return '\u0000directory:' + keyOf(name.slice(0, -1))
  if (!name || name.length > 1024 || name.startsWith('/') || name.endsWith('/') || /[\\?#\x00-\x20\x7f]/.test(name) || /^[A-Za-z]:/.test(name)) refuse('Unsafe OPC part name')
  let decoded: string
  try { decoded = decodeURIComponent(name) } catch { return refuse('Invalid percent encoding in OPC part name') }
  const segments = decoded.split('/')
  if (/[\\\x00-\x1f\x7f]/.test(decoded) || /%2f|%5c/i.test(name) || segments.some(s => !s || s === '.' || s === '..' || s.endsWith('.'))) refuse('Ambiguous OPC part name')
  // OPC part equivalence ignores ASCII case, including percent-encoded names.
  return fold(decoded)
}

interface RawEntry { name: string; size: number; central: Uint8Array; local: number; start: number; end: number; raw?: Uint8Array }
interface Directory { entries: RawEntry[]; comment: Uint8Array }
function directory(bytes: Uint8Array): Directory {
  if (bytes.length > XLSX_PACKAGE_LIMITS.archiveBytes) budget('Original Excel package exceeds the preservation archive budget')
  if (bytes.length < 22) refuse('Truncated ZIP package')
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const u16 = (at: number) => at >= 0 && at + 2 <= bytes.length ? v.getUint16(at, true) : refuse('Truncated ZIP record')
  const u32 = (at: number) => at >= 0 && at + 4 <= bytes.length ? v.getUint32(at, true) : refuse('Truncated ZIP record')
  let end = bytes.length - 22
  while (end >= Math.max(0, bytes.length - 22 - 65535) && (u32(end) !== 0x06054b50 || end + 22 + u16(end + 20) !== bytes.length)) end--
  if (end < Math.max(0, bytes.length - 22 - 65535)) refuse('ZIP end record is missing')
  const count = u16(end + 10), cd = u32(end + 16), length = u32(end + 12)
  if (u16(end + 4) || u16(end + 6) || u16(end + 8) !== count || count === 65535 || cd === 0xffffffff) refuse('Spanned or ZIP64 packages cannot be preserved within the browser budget')
  if (count > XLSX_PACKAGE_LIMITS.entries) budget('Excel package contains too many parts')
  if (cd + length !== end) refuse('ZIP central-directory bounds do not match')
  const entries: RawEntry[] = [], names = new Set<string>()
  let at = cd, total = 0
  for (let i = 0; i < count; i++) {
    if (u32(at) !== 0x02014b50) refuse('Invalid ZIP central directory')
    const flags = u16(at + 8), method = u16(at + 10), compressed = u32(at + 20), size = u32(at + 24)
    const nameLength = u16(at + 28), extra = u16(at + 30), comment = u16(at + 32), local = u32(at + 42)
    const next = at + 46 + nameLength + extra + comment
    if (next > end || compressed === 0xffffffff || size === 0xffffffff || local === 0xffffffff || u16(at + 34)) refuse('Unsupported ZIP entry')
    if (flags & 0x41 || (method !== 0 && method !== 8)) refuse('Encrypted or unsupported ZIP entry')
    let name: string
    try { name = dec.decode(bytes.subarray(at + 46, at + 46 + nameLength)) } catch { return refuse('ZIP names must be valid UTF-8') }
    const key = keyOf(name, size === 0)
    if (names.has(key)) refuse('Duplicate or case-equivalent OPC part name')
    names.add(key)
    total += size
    if (size > XLSX_PACKAGE_LIMITS.partBytes || total > XLSX_PACKAGE_LIMITS.totalBytes) budget('Excel package exceeds the expanded preservation budget')
    if (u32(local) !== 0x04034b50 || u16(local + 8) !== method || u16(local + 6) !== flags) refuse('ZIP local header disagrees with central directory')
    const start = local + 30 + u16(local + 26) + u16(local + 28)
    if (local >= cd || start + compressed > cd || dec.decode(bytes.subarray(local + 30, local + 30 + u16(local + 26))) !== name) refuse('ZIP local entry has invalid bounds or name')
    entries.push({ name, size, central: bytes.slice(at, next), local, start, end: start + compressed })
    at = next
  }
  if (at !== end) refuse('Unexpected data after ZIP central directory')
  const physical = [...entries].sort((a, b) => a.local - b.local)
  if (physical.length && physical[0].local !== 0) refuse('Self-extracting ZIP packages are not supported')
  for (let i = 0; i < physical.length; i++) {
    const entry = physical[i], stop = physical[i + 1]?.local ?? cd
    if (entry.end > stop || entry.start < entry.local + 30) refuse('Overlapping ZIP entries')
    entry.raw = bytes.subarray(entry.local, stop)
  }
  return { entries, comment: bytes.slice(end + 22) }
}

interface Attr { name: string; value: string; start: number; end: number }
interface Xml { name: string; local: string; prefix: string; start: number; open: number; close: number; end: number; self: boolean; attrs: Attr[]; children: Xml[] }
function unescape(s: string): string {
  if (/&(?!amp;|lt;|gt;|quot;|apos;|#x[\da-f]+;|#\d+;)/i.test(s)) refuse('Malformed XML entity')
  return s.replace(/&([^;]+);/g, (_all, entity: string) => {
    if (entity === 'amp') return '&'
    if (entity === 'lt') return '<'
    if (entity === 'gt') return '>'
    if (entity === 'quot') return '"'
    if (entity === 'apos') return "'"
    const match = /^#(?:x([\da-f]+)|(\d+))$/i.exec(entity)
    const n = match ? parseInt(match[1] ?? match[2], match[1] ? 16 : 10) : -1
    if (!(n === 9 || n === 10 || n === 13 || (n >= 32 && n <= 0x10ffff && !(n >= 0xd800 && n <= 0xdfff)))) return refuse('Unsupported XML entity')
    return String.fromCodePoint(n)
  })
}
function xml(text: string): Xml {
  if (text.length > XLSX_PACKAGE_LIMITS.xmlChars) budget('Excel XML part exceeds the preservation budget')
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/.test(text)) refuse('XML contains forbidden control characters')
  const stack: Xml[] = []
  let root: Xml | undefined, at = 0, nodes = 0
  while ((at = text.indexOf('<', at)) >= 0) {
    if (text.startsWith('<!--', at)) { const stop = text.indexOf('-->', at + 4); if (stop < 0) refuse('Unclosed XML comment'); at = stop + 3; continue }
    if (text.startsWith('<![CDATA[', at)) { const stop = text.indexOf(']]>', at + 9); if (stop < 0) refuse('Unclosed XML CDATA'); at = stop + 3; continue }
    if (text.startsWith('<?', at)) { const stop = text.indexOf('?>', at + 2); if (stop < 0) refuse('Unclosed XML processing instruction'); at = stop + 2; continue }
    if (text.startsWith('<!', at)) refuse('DTD/entity declarations are not accepted in Excel package metadata')
    let stop = at + 1, quote = ''
    for (; stop < text.length; stop++) {
      const c = text[stop]
      if (quote) { if (c === quote) quote = '' }
      else if (c === '"' || c === "'") quote = c
      else if (c === '>') break
    }
    if (stop === text.length) refuse('Unclosed XML tag')
    const tag = text.slice(at, stop + 1)
    if (tag.startsWith('</')) {
      const name = /^<\/([A-Za-z_][\w:.-]*)\s*>$/.exec(tag)?.[1], current = stack.pop()
      if (!current || current.name !== name) refuse('Unbalanced XML tags')
      current.close = at; current.end = stop + 1
    } else {
      const name = /^<([A-Za-z_][\w:.-]*)/.exec(tag)?.[1]
      if (!name) refuse('Invalid XML name')
      const attrs: Attr[] = []
      let pos = 1 + name.length
      while (pos < tag.length - 1) {
        while (/\s/.test(tag[pos] ?? '')) pos++
        if (tag[pos] === '/' || tag[pos] === '>') break
        const m = /^([A-Za-z_][\w:.-]*)\s*=\s*(["'])([\s\S]*?)\2/.exec(tag.slice(pos))
        if (!m || attrs.some(a => a.name === m[1])) refuse('Invalid or duplicate XML attribute')
        attrs.push({ name: m[1], value: unescape(m[3]), start: at + pos, end: at + pos + m[0].length })
        pos += m[0].length
      }
      const colon = name.indexOf(':'), self = /\/\s*>$/.test(tag)
      const node: Xml = { name, local: colon < 0 ? name : name.slice(colon + 1), prefix: colon < 0 ? '' : name.slice(0, colon + 1), start: at, open: stop + 1, close: self ? stop + 1 : -1, end: self ? stop + 1 : -1, self, attrs, children: [] }
      if (stack.length) stack[stack.length - 1].children.push(node)
      else if (root) refuse('Multiple XML document elements')
      else root = node
      if (!self) stack.push(node)
      if (++nodes > 500_000 || stack.length > 96) budget('Excel XML has excessive structure')
    }
    at = stop + 1
  }
  if (stack.length || !root) refuse('Incomplete XML document')
  return root
}
const attr = (node: Xml, name: string) => node.attrs.find(a => a.name === name)?.value
function namespaceOf(node: Xml, ...ancestors: Xml[]): string | undefined {
  const name = node.prefix ? `xmlns:${node.prefix.slice(0, -1)}` : 'xmlns'
  for (const scope of [node, ...ancestors]) { const value = attr(scope, name); if (value !== undefined) return value }
  return undefined
}
const child = (node: Xml, name: string) => node.children.find(n => n.local === name)
const raw = (text: string, node: Xml) => text.slice(node.start, node.end)
const inside = (text: string, node: Xml) => node.self ? '' : text.slice(node.open, node.close)
function replace(text: string, edits: Array<{ start: number; end: number; value: string }>): string {
  const chunks: string[] = []
  let at = 0
  for (const edit of edits.sort((a, b) => a.start - b.start || a.end - b.end)) {
    if (edit.start < at) refuse('Overlapping XML patch ranges')
    chunks.push(text.slice(at, edit.start), edit.value); at = edit.end
  }
  chunks.push(text.slice(at))
  return chunks.join('')
}
function opening(text: string, node: Xml, values: Record<string, string | null>, expand = false): string {
  const edits: Array<{ start: number; end: number; value: string }> = []
  let extra = ''
  for (const [name, value] of Object.entries(values)) {
    const old = node.attrs.find(a => a.name === name)
    if (old) edits.push({ start: old.start - node.start, end: old.end - node.start, value: value === null ? '' : `${name}="${esc(value)}"` })
    else if (value !== null) extra += ` ${name}="${esc(value)}"`
  }
  let out = replace(text.slice(node.start, node.open), edits)
  if (expand) out = out.replace(/\/\s*>$/, '>')
  return out.replace(/\/?\s*>$/, end => extra + end)
}
function append(text: string, node: Xml, content: string, attrs: Record<string, string | null> = {}): string {
  const result = opening(text, node, attrs, true) + inside(text, node) + content + `</${node.name}>`
  return replace(text, [{ start: node.start, end: node.end, value: result }])
}
function adopt(text: string, prefix: string): string {
  const root = xml(text), edits: Array<{ start: number; end: number; value: string }> = []
  const visit = (n: Xml) => {
    const name = prefix + n.local
    edits.push({ start: n.start + 1, end: n.start + 1 + n.name.length, value: name })
    if (!n.self) edits.push({ start: n.close + 2, end: n.close + 2 + n.name.length, value: name })
    n.children.forEach(visit)
  }
  visit(root)
  return replace(text, edits)
}

interface Relation { id: string; type: string; target: string; external: boolean; part?: string }
interface Opened extends XlsxPackageInfo { bytes: Uint8Array; directory: Directory; parts: Map<string, Uint8Array>; workbookRels: string; mainNamespace: string; stylesPart?: string; signed: boolean }
function relationshipsPart(part: string): string { const slash = part.lastIndexOf('/'); return `${part.slice(0, slash + 1)}_rels/${part.slice(slash + 1)}.rels` }
function ownerOfRelationships(part: string): string {
  if (fold(part) === '_rels/.rels') return ''
  const m = /^(.*\/)?_rels\/([^/]+)\.rels$/i.exec(part)
  if (!m) return refuse('Invalid OPC relationships part name')
  return (m[1] ?? '') + m[2]
}
function resolveTarget(base: string, target: string, names: Map<string, string>): string {
  if (!target || target.length > 4096 || /[\\?#\x00-\x20\x7f]/.test(target) || target.startsWith('//') || /^[A-Za-z][\w+.-]*:/.test(target)) refuse('Unsafe internal OPC relationship target')
  const out = target.startsWith('/') ? [] : base.slice(0, Math.max(0, base.lastIndexOf('/') + 1)).split('/').filter(Boolean)
  for (const piece of target.split('/')) {
    if (!piece || piece === '.') continue
    if (piece === '..') { if (!out.length) refuse('OPC relationship escapes package root'); out.pop() }
    else out.push(piece)
  }
  const found = names.get(keyOf(out.join('/')))
  if (!found) refuse('An internal OPC relationship refers to a missing part')
  return found
}
function readRelations(text: string, base: string, names: Map<string, string>): Relation[] {
  const root = xml(text)
  if (root.local !== 'Relationships' || attr(root, root.prefix ? `xmlns:${root.prefix.slice(0, -1)}` : 'xmlns') !== REL) refuse('Invalid OPC relationships document')
  const ids = new Set<string>()
  return root.children.filter(n => n.local === 'Relationship').map(n => {
    if (namespaceOf(n, root) !== REL) return refuse('Relationship element is not in the OPC relationships namespace')
    const id = attr(n, 'Id'), type = attr(n, 'Type'), target = attr(n, 'Target'), mode = attr(n, 'TargetMode')
    if (!id || !type || !target || ids.has(id) || (mode !== undefined && mode !== 'Internal' && mode !== 'External') || /[\x00-\x1f\x7f]/.test(target)) return refuse('Invalid OPC relationship')
    ids.add(id)
    const external = mode === 'External'
    return { id, type, target, external, ...(!external ? { part: resolveTarget(base, target, names) } : {}) }
  })
}
function decodeSource(source: Uint8Array | string): Uint8Array {
  // Also normalize Node's Buffer subclass: Buffer.slice() is a view, unlike
  // Uint8Array.slice(), and must never alias/mutate the original ZIP headers.
  if (source instanceof Uint8Array) return new Uint8Array(source)
  const comma = source.indexOf(','), header = source.slice(0, comma)
  if (comma < 0 || !/^data:application\/[\w.+-]+;base64$/i.test(header)) return refuse('Original Excel asset must be a base64 application data URL')
  const base64 = source.slice(comma + 1)
  if (base64.length > Math.ceil(XLSX_PACKAGE_LIMITS.archiveBytes / 3) * 4 || base64.length % 4 || !/^[A-Za-z0-9+/]*={0,2}$/.test(base64)) budget('Invalid or oversized original Excel asset')
  let binary: string
  try { binary = atob(base64) } catch { return refuse('Invalid original Excel base64 asset') }
  return Uint8Array.from(binary, c => c.charCodeAt(0))
}
function base64(bytes: Uint8Array): string {
  let binary = ''
  for (let at = 0; at < bytes.length; at += 0x8000) binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000))
  return btoa(binary)
}
async function open(source: Uint8Array | string): Promise<Opened> {
  const bytes = decodeSource(source), dir = directory(bytes)
  const parts = await readZip(bytes, { maxEntryBytes: XLSX_PACKAGE_LIMITS.partBytes })
  // Keep folder records even if a future ZIP facade omits their empty data.
  for (const entry of dir.entries) if (entry.name.endsWith('/') && !parts.has(entry.name)) parts.set(entry.name, new Uint8Array())
  const names = new Map([...parts.keys()].map(name => [keyOf(name, true), name]))
  const text = (name: string) => { const data = parts.get(name); if (!data) return refuse(`Missing Excel package part: ${name}`); try { return dec.decode(data) } catch { return refuse('Excel XML metadata must be UTF-8') } }
  const allRels = new Map<string, Relation[]>()
  for (const name of parts.keys()) if (fold(name).endsWith('.rels')) allRels.set(name, readRelations(text(name), ownerOfRelationships(name), names))
  const office = allRels.get(names.get(keyOf('_rels/.rels')) ?? '_rels/.rels')?.filter(r => !r.external && r.type.endsWith('/officeDocument'))
  if (!office || office.length !== 1) refuse('Excel package needs one internal officeDocument relationship')
  const workbookPart = office[0].part!, workbookRels = names.get(keyOf(relationshipsPart(workbookPart))) ?? relationshipsPart(workbookPart)
  const wb = xml(text(workbookPart)), rels = allRels.get(workbookRels) ?? []
  if (wb.local !== 'workbook') refuse('The original officeDocument is not an XML Excel workbook')
  const mainNamespace = attr(wb, wb.prefix ? `xmlns:${wb.prefix.slice(0, -1)}` : 'xmlns')
  if (mainNamespace !== MAIN && mainNamespace !== STRICT) refuse('Unsupported Excel workbook namespace')
  const types = xml(text('[Content_Types].xml'))
  if (types.local !== 'Types' || attr(types, types.prefix ? `xmlns:${types.prefix.slice(0, -1)}` : 'xmlns') !== CT) refuse('Invalid OPC content types')
  const overrides = new Map<string, string>(), defaults = new Set<string>()
  for (const n of types.children) {
    if (['Override', 'Default'].includes(n.local) && namespaceOf(n, types) !== CT) refuse('Content-type element has the wrong namespace')
    if (n.local === 'Override') {
      const name = attr(n, 'PartName'), type = attr(n, 'ContentType')
      if (!name?.startsWith('/') || !type || overrides.has(keyOf(name.slice(1))) || !names.has(keyOf(name.slice(1)))) refuse('Invalid or duplicate OPC content-type override')
      overrides.set(keyOf(name.slice(1)), type)
    } else if (n.local === 'Default') {
      const extension = attr(n, 'Extension'), type = attr(n, 'ContentType')
      if (!extension || !type || defaults.has(fold(extension))) refuse('Invalid or duplicate OPC default content type')
      defaults.add(fold(extension))
    }
  }
  if (!overrides.has(keyOf(workbookPart))) refuse('Excel workbook has no declared content type')
  const macroEnabled = /macroEnabled/i.test(overrides.get(keyOf(workbookPart))!) || rels.some(r => r.type.endsWith('/vbaProject')) || [...parts.keys()].some(n => /(^|\/)vbaProject\.bin$/i.test(n))
  const sheets = (child(wb, 'sheets')?.children ?? []).filter(n => n.local === 'sheet').map(n => {
    const relationshipId = n.attrs.find(a => a.name.endsWith(':id'))?.value ?? '', sheetId = attr(n, 'sheetId') ?? '', name = attr(n, 'name') ?? ''
    const relation = rels.find(r => r.id === relationshipId && !r.external)
    if (!relationshipId || !/^[1-9]\d*$/.test(sheetId) || Number(sheetId) > 0xffffffff || !name || !relation?.part) return refuse('Workbook sheet relationship is missing, ambiguous or external')
    return { relationshipId, sheetId, name, part: relation.part, type: relation.type.slice(relation.type.lastIndexOf('/') + 1) }
  })
  if (new Set(sheets.map(s => s.relationshipId)).size !== sheets.length || new Set(sheets.map(s => s.sheetId)).size !== sheets.length || new Set(sheets.map(s => s.name.toLowerCase())).size !== sheets.length) refuse('Duplicate workbook sheet identity')
  const pr = child(wb, 'workbookPr'), epoch = pr && attr(pr, 'date1904')
  return { bytes, directory: dir, parts, workbookPart, workbookRels, mainNamespace, macroEnabled, extension: macroEnabled ? 'xlsm' : 'xlsx', mime: macroEnabled ? XLSM_MIME : XLSX_MIME, epoch1904: epoch === '1' || epoch === 'true', sheets, stylesPart: rels.find(r => !r.external && r.type.endsWith('/styles'))?.part, signed: [...allRels.values()].some(list => list.some(r => r.type.includes('/digital-signature/'))) }
}
function info(source: Opened): XlsxPackageInfo {
  const { workbookPart, macroEnabled, extension, mime, epoch1904, sheets } = source
  return { workbookPart, macroEnabled, extension, mime, epoch1904, sheets }
}
export async function captureXlsxPackage(bytes: Uint8Array): Promise<XlsxPackageSource> {
  const source = await open(bytes)
  return { ...info(source), dataUrl: `data:${source.mime};base64,${base64(bytes)}` }
}
/** Validated, bounded part reads for sibling metadata/drawing adapters. The
 * returned buffers belong to this read; neither input nor stored asset changes. */
export async function readXlsxPackageParts(bytes: Uint8Array): Promise<Map<string, Uint8Array>> {
  return new Map((await open(bytes)).parts)
}

// Low-level package edits are completed below. Keeping all ZIP, XML and URI
// handling here prevents the importer/exporter from inventing another resolver.

const STYLE_ORDER = ['numFmts', 'fonts', 'fills', 'borders', 'cellStyleXfs', 'cellXfs', 'cellStyles', 'dxfs', 'tableStyles', 'colors', 'extLst']
function appendCollection(text: string, name: string, values: string[], source = false): string {
  if (!values.length) return text
  const root = xml(text), collection = child(root, name)
  const content = values.map(value => source ? value : adopt(value, collection?.prefix ?? root.prefix)).join('')
  if (collection) return append(text, collection, content, { count: String(collection.children.length + values.length) })
  const next = root.children.find(n => STYLE_ORDER.indexOf(n.local) > STYLE_ORDER.indexOf(name))
  if (root.self) return append(text, root, `<${root.prefix}${name} count="${values.length}">${content}</${root.prefix}${name}>`)
  const at = next?.start ?? root.close
  return replace(text, [{ start: at, end: at, value: `<${root.prefix}${name} count="${values.length}">${content}</${root.prefix}${name}>` }])
}
function setAttrs(text: string, values: Record<string, string | null>): string {
  const root = xml(text)
  return opening(text, root, values) + text.slice(root.open)
}
interface StyleMapping {
  ids: number[]
  resolve(source: number, before: number | undefined, after: number): number
  finish(): string
}
function mergeStyles(original: string, generated: string, baseline?: string): StyleMapping {
  const old = xml(original), fresh = xml(generated)
  if (old.local !== 'styleSheet' || fresh.local !== 'styleSheet') throw new XlsxPackageError('style', 'Expected Excel style sheets')
  const oldItems = (name: string) => child(old, name)?.children ?? []
  const freshItems = (name: string) => child(fresh, name)?.children ?? []
  const fmt = new Map<number, number>()
  let nextFmt = oldItems('numFmts').reduce((max, n) => Math.max(max, Number(attr(n, 'numFmtId'))), 163) + 1
  const custom = freshItems('numFmts').map(n => {
    const id = Number(attr(n, 'numFmtId'))
    if (!Number.isSafeInteger(id) || id < 164 || fmt.has(id)) throw new XlsxPackageError('style', 'Invalid generated number format')
    fmt.set(id, nextFmt++)
    return setAttrs(raw(generated, n), { numFmtId: String(fmt.get(id)) })
  })
  const mapIndex = (name: string, id: number) => {
    if (!Number.isSafeInteger(id) || id < 0 || id >= freshItems(name).length) throw new XlsxPackageError('style', `Invalid generated ${name} index`)
    return oldItems(name).length + id
  }
  const remapXf = (n: Xml, styleXf: boolean) => {
    const values: Record<string, string> = {}
    for (const [attribute, collection] of [['fontId', 'fonts'], ['fillId', 'fills'], ['borderId', 'borders']] as const) {
      if (attr(n, attribute) !== undefined) values[attribute] = String(mapIndex(collection, Number(attr(n, attribute))))
    }
    const number = attr(n, 'numFmtId')
    if (number !== undefined) {
      const id = Number(number)
      if (!Number.isSafeInteger(id) || id < 0 || (id >= 164 && !fmt.has(id))) throw new XlsxPackageError('style', 'Missing generated custom number format')
      values.numFmtId = String(fmt.get(id) ?? id)
    }
    if (!styleXf && attr(n, 'xfId') !== undefined) values.xfId = String(mapIndex('cellStyleXfs', Number(attr(n, 'xfId'))))
    return setAttrs(raw(generated, n), values)
  }
  let text = appendCollection(original, 'numFmts', custom)
  for (const name of ['fonts', 'fills', 'borders']) text = appendCollection(text, name, freshItems(name).map(n => raw(generated, n)))
  text = appendCollection(text, 'cellStyleXfs', freshItems('cellStyleXfs').map(n => remapXf(n, true)))
  text = appendCollection(text, 'cellXfs', freshItems('cellXfs').map(n => remapXf(n, false)))
  const ids = freshItems('cellXfs').map((_n, i) => oldItems('cellXfs').length + i)
  const before = baseline ? xml(baseline) : undefined
  if (before && before.local !== 'styleSheet') throw new XlsxPackageError('style', 'Expected generated baseline styles')
  const extras = new Map<string, string[]>(), cache = new Map<string, number>()
  const extraAt = new Map<string, Map<string, number>>()
  let addedChars = 0
  const add = (collection: string, value: string): number => {
    const seen = extraAt.get(collection) ?? new Map<string, number>()
    if (seen.has(value)) return seen.get(value)!
    addedChars += value.length
    if (text.length + addedChars > XLSX_PACKAGE_LIMITS.xmlChars) budget('Edited Excel styles exceed preservation budgets')
    const values = extras.get(collection) ?? []
    const id = oldItems(collection).length + freshItems(collection).length + values.length
    values.push(value); extras.set(collection, values); seen.set(value, id); extraAt.set(collection, seen)
    return id
  }
  const item = (root: Xml, collection: string, index: number): Xml => {
    const value = child(root, collection)?.children[index]
    if (!Number.isSafeInteger(index) || index < 0 || !value) throw new XlsxPackageError('style', 'A style component or baseline index is missing')
    return value
  }
  const component = (root: Xml, xf: Xml, collection: string, key: string) => item(root, collection, Number(attr(xf, key) ?? 0))
  return {
    ids,
    resolve(sourceIndex, beforeIndex, afterIndex) {
      if (ids[afterIndex] === undefined) throw new XlsxPackageError('style', 'Generated cell style does not exist')
      if (beforeIndex === undefined) return ids[afterIndex]
      if (!before || !baseline) throw new XlsxPackageError('style', 'Granular style edits need their generated import baseline')
      const key = `${sourceIndex}/${beforeIndex}/${afterIndex}`, cached = cache.get(key)
      if (cached !== undefined) return cached
      const sourceXf = item(old, 'cellXfs', sourceIndex), beforeXf = item(before, 'cellXfs', beforeIndex), afterXf = item(fresh, 'cellXfs', afterIndex)
      let xf = raw(original, sourceXf)
      for (const [collection, attribute] of [['fonts', 'fontId'], ['fills', 'fillId'], ['borders', 'borderId']] as const) {
        const sourceNode = component(old, sourceXf, collection, attribute)
        const beforeNode = component(before, beforeXf, collection, attribute), afterNode = component(fresh, afterXf, collection, attribute)
        const sourceValue = raw(original, sourceNode)
        const value = overlayStyleComponent(collection, sourceValue, raw(baseline, beforeNode), raw(generated, afterNode))
        if (value !== sourceValue) xf = setAttrs(xf, { [attribute]: String(add(collection, value)), [collection === 'fonts' ? 'applyFont' : collection === 'fills' ? 'applyFill' : 'applyBorder']: '1' })
      }
      const format = (root: Xml, node: Xml) => {
        const id = Number(attr(node, 'numFmtId') ?? 0)
        if (id < 164) return `builtin:${id}`
        const format = child(root, 'numFmts')?.children.find(n => Number(attr(n, 'numFmtId')) === id)
        if (!format) throw new XlsxPackageError('style', 'Generated custom number format is missing')
        return attr(format, 'formatCode') ?? ''
      }
      if (format(before, beforeXf) !== format(fresh, afterXf)) {
        const id = Number(attr(afterXf, 'numFmtId') ?? 0)
        xf = setAttrs(xf, { numFmtId: String(fmt.get(id) ?? id), applyNumberFormat: '1' })
      }
      const beforeAlign = child(beforeXf, 'alignment'), afterAlign = child(afterXf, 'alignment')
      const changes: Record<string, string | null> = {}
      const wrap = (node?: Xml) => !!node && ['1', 'true'].includes(attr(node, 'wrapText') ?? '')
      if (wrap(beforeAlign) !== wrap(afterAlign)) changes.wrapText = wrap(afterAlign) ? '1' : '0'
      if ((beforeAlign && attr(beforeAlign, 'horizontal')) !== (afterAlign && attr(afterAlign, 'horizontal'))) changes.horizontal = afterAlign && attr(afterAlign, 'horizontal') || 'general'
      if (Object.keys(changes).length) {
        const node = xml(xf), alignment = child(node, 'alignment')
        const value = alignment ? setAttrs(raw(xf, alignment), changes) : setAttrs(`<${node.prefix}alignment/>`, changes)
        xf = styleChild(xf, 'alignment', value, ['alignment', 'protection', 'extLst'], true)
        xf = setAttrs(xf, { applyAlignment: '1' })
      }
      const index = xf === raw(original, sourceXf) ? sourceIndex : add('cellXfs', xf)
      cache.set(key, index)
      return index
    },
    finish() {
      for (const collection of ['fonts', 'fills', 'borders', 'cellXfs']) text = appendCollection(text, collection, extras.get(collection) ?? [], true)
      extras.clear()
      return text
    },
  }
}

/** Patch known children without reserializing source attributes or extensions. */
function styleChild(text: string, name: string, value: string | null, order: string[], sourceValue = false): string {
  const root = xml(text), node = child(root, name)
  const content = value ? sourceValue ? value : adoptKnownStyle(value, root.prefix) : ''
  if (node) return replace(text, [{ start: node.start, end: node.end, value: content }])
  if (!content) return text
  const next = root.children.find(n => order.indexOf(n.local) > order.indexOf(name))
  if (root.self) return append(text, root, content)
  const at = next?.start ?? root.close
  return replace(text, [{ start: at, end: at, value: content }])
}
// Only generated snippets change prefix. Source component clones retain all
// original namespaces, including extension children in unrelated namespaces.
function adoptKnownStyle(text: string, prefix: string): string {
  const root = xml(text)
  return root.prefix === prefix ? text : adopt(text, prefix)
}
function overlayStyleComponent(collection: string, source: string, baseline: string, generated: string): string {
  const before = xml(baseline), after = xml(generated)
  let result = source
  const signature = (node?: Xml): string => node ? JSON.stringify([node.local, node.attrs.filter(a => !a.name.startsWith('xmlns')).map(a => [a.name, a.value]).sort(), node.children.map(n => signature(n))]) : ''
  const swap = (name: string, order: string[]) => {
    if (signature(child(before, name)) === signature(child(after, name))) return
    const next = child(after, name)
    result = styleChild(result, name, next ? raw(generated, next) : null, order)
  }
  if (collection === 'fonts') {
    const order = ['name', 'charset', 'family', 'b', 'i', 'strike', 'outline', 'shadow', 'condense', 'extend', 'color', 'sz', 'u', 'vertAlign', 'scheme', 'extLst']
    const on = (root: Xml, name: string) => { const node = child(root, name); return !!node && !['0', 'false', 'none'].includes(attr(node, 'val') ?? '') }
    for (const name of ['b', 'i', 'u']) if (on(before, name) !== on(after, name)) {
      const next = child(after, name)
      result = styleChild(result, name, on(after, name) && next ? raw(generated, next) : null, order)
    }
    swap('color', order)
  } else if (collection === 'fills') {
    const low = child(before, 'patternFill'), high = child(after, 'patternFill')
    if ((low && attr(low, 'patternType') || 'none') !== (high && attr(high, 'patternType') || 'none') || signature(low && child(low, 'fgColor')) !== signature(high && child(high, 'fgColor'))) {
      const sourceRoot = xml(result), pattern = child(sourceRoot, 'patternFill')
      let value = pattern ? raw(result, pattern) : `<${sourceRoot.prefix}patternFill/>`
      value = setAttrs(value, { patternType: high && attr(high, 'patternType') || 'none' })
      const foreground = high && child(high, 'fgColor')
      value = styleChild(value, 'fgColor', foreground ? raw(generated, foreground) : null, ['fgColor', 'bgColor', 'extLst'])
      result = styleChild(result, 'gradientFill', null, ['patternFill', 'gradientFill', 'extLst'])
      result = styleChild(result, 'patternFill', value, ['patternFill', 'gradientFill', 'extLst'], true)
    }
  } else {
    const order = ['start', 'end', 'left', 'right', 'top', 'bottom', 'diagonal', 'vertical', 'horizontal', 'extLst']
    for (const name of ['left', 'right', 'top', 'bottom']) {
      const low = child(before, name), high = child(after, name)
      const lowStyle = low && attr(low, 'style') || '', highStyle = high && attr(high, 'style') || ''
      const lowColor = low && child(low, 'color'), highColor = high && child(high, 'color')
      if (lowStyle === highStyle && signature(lowColor) === signature(highColor)) continue
      const sourceEdge = child(xml(result), name)
      let value = sourceEdge ? raw(result, sourceEdge) : `<${xml(result).prefix}${name}/>`
      if (lowStyle !== highStyle) value = setAttrs(value, { style: highStyle || null })
      if (signature(lowColor) !== signature(highColor)) value = styleChild(value, 'color', highColor ? raw(generated, highColor) : null, ['color', 'extLst'])
      result = styleChild(result, name, value, order, true)
    }
  }
  return result
}

function address(ref: string): { row: number; col: number } {
  const match = /^([A-Z]{1,3})([1-9]\d{0,6})$/.exec(ref)
  let col = 0
  if (!match) throw new XlsxPackageError('mapping', 'Cell patch needs an uppercase original A1 address')
  for (const c of match[1]) col = col * 26 + c.charCodeAt(0) - 64
  const row = Number(match[2])
  if (row > 1_048_576 || col > 16_384) throw new XlsxPackageError('mapping', 'Cell patch is outside Excel bounds')
  return { row, col }
}
function sharedItems(text?: string): string[] {
  if (!text) return []
  const root = xml(text)
  if (root.local !== 'sst') refuse('Expected generated shared strings')
  return root.children.filter(n => n.local === 'si').map(n => inside(text, n))
}
function preparedCell(edit: XlsxPackageCellEdit, original: string | undefined, prefix: string, shared: string[], styles?: StyleMapping, inheritedStyle = 0): string {
  if (edit.xml === null) {
    if (edit.remove || !original) return ''
    return preparedCell({ ...edit, xml: `<c r="${edit.ref}"/>` }, original, prefix, shared, styles, inheritedStyle)
  }
  const fresh = xml(edit.xml)
  if (fresh.local !== 'c') throw new XlsxPackageError('mapping', 'Cell patch must contain one c element')
  let cell = edit.xml
  if (attr(fresh, 't') === 's' && !edit.styleOnly) {
    const value = child(fresh, 'v'), index = value && Number(inside(cell, value).trim())
    if (index === undefined || !Number.isSafeInteger(index) || index < 0 || index >= shared.length) throw new XlsxPackageError('mapping', 'Generated shared-string index is missing')
    cell = setAttrs(cell, { t: 'inlineStr' })
    const node = xml(cell), oldValue = child(node, 'v')
    cell = replace(cell, [{ start: oldValue!.start, end: oldValue!.end, value: `<is>${shared[index]}</is>` }])
  }
  let next = xml(cell)
  const prior = original ? xml(original) : undefined
  const keepStyle = prior !== undefined && edit.style !== 'generated' && !edit.styleOnly
  const values: Record<string, string | null> = { r: edit.ref }
  if (!keepStyle) {
    const index = Number(attr(next, 's') ?? '0')
    if (styles) {
      if (!Number.isSafeInteger(index) || styles.ids[index] === undefined) throw new XlsxPackageError('style', 'Generated cell style does not exist')
      values.s = String(prior ? styles.resolve(Number(attr(prior, 's') ?? inheritedStyle), edit.beforeStyle, index) : styles.ids[index])
    } else if (index !== 0) throw new XlsxPackageError('style', 'Generated styles are required for this cell')
  }
  cell = setAttrs(cell, values)
  next = xml(cell)
  if (!prior) return adopt(cell, prefix)
  if (edit.styleOnly) return opening(original!, prior, { s: keepStyle ? attr(prior, 's') ?? null : attr(next, 's') ?? null }) + original!.slice(prior.open)
  // Keep all original attributes and unsupported children. Replacing only the
  // f/v/is payload also keeps cell metadata (cm/vm), extensions and rich data.
  const attributes: Record<string, string | null> = { r: edit.ref, t: attr(next, 't') ?? null }
  if (!keepStyle) attributes.s = attr(next, 's') ?? null
  const known = new Set(['f', 'v', 'is'])
  const payload = next.children.filter(n => known.has(n.local) && !(edit.preserveFormula && n.local === 'f')).map(n => adopt(raw(cell, n), prior.prefix)).join('')
  const removes = prior.children.filter(n => known.has(n.local) && !(edit.preserveFormula && n.local === 'f'))
  const body = inside(original!, prior)
  const replacements = removes.map((n, i) => ({ start: n.start - prior.open, end: n.end - prior.open, value: i === 0 ? payload : '' }))
  if (!removes.length && payload) {
    const f = edit.preserveFormula && child(prior, 'f')
    const at = f ? f.end - prior.open : 0
    replacements.push({ start: at, end: at, value: payload })
  }
  return opening(original!, prior, attributes, true) + replace(body, replacements) + `</${prior.name}>`
}
function patchWorksheet(text: string, edits: XlsxPackageCellEdit[], shared: string[], styles?: StyleMapping): string {
  if (edits.length > XLSX_PACKAGE_LIMITS.edits) budget('Too many original worksheet cell edits')
  const root = xml(text), data = child(root, 'sheetData')
  if (root.local !== 'worksheet' || !data) throw new XlsxPackageError('mapping', 'A mapped source part is not a worksheet')
  const pending = new Map<string, XlsxPackageCellEdit>()
  const byRow = new Map<number, XlsxPackageCellEdit[]>()
  for (const edit of edits) {
    if ((edit.remove && (edit.xml !== null || edit.preserveFormula || edit.styleOnly)) || (edit.styleOnly && edit.xml === null)) {
      throw new XlsxPackageError('mapping', 'Physical deletion, cache preservation and formatting-only flags conflict')
    }
    const point = address(edit.ref)
    if (pending.has(edit.ref)) throw new XlsxPackageError('mapping', 'Duplicate cell patch address')
    pending.set(edit.ref, edit)
    const list = byRow.get(point.row) ?? []; list.push(edit); byRow.set(point.row, list)
  }
  const allCells = data.children.flatMap(row => row.children.filter(c => c.local === 'c'))
  const sourceRefs = new Set<string>()
  const groups = allCells.flatMap(cell => {
    const f = child(cell, 'f'), type = f && attr(f, 't')
    if (!f || (type !== 'array' && type !== 'dataTable')) return []
    const refs = (attr(f, 'ref') ?? '').split(':')
    if (refs.length > 2 || !refs[0]) throw new XlsxPackageError('formula', 'Source formula group has no safe range')
    const low = address(refs[0]), high = address(refs[1] ?? refs[0])
    return [{ low, high }]
  })
  if (groups.length * edits.length > 2_000_000) budget('Formula-group edit validation exceeds the preservation budget')
  for (const group of groups) {
    const members = edits.filter(edit => { const p = address(edit.ref); return p.row >= group.low.row && p.row <= group.high.row && p.col >= group.low.col && p.col <= group.high.col })
    if (!members.some(edit => !edit.preserveFormula && !edit.styleOnly)) continue
    const area = (group.high.row - group.low.row + 1) * (group.high.col - group.low.col + 1)
    if (area !== members.length || members.some(edit => edit.preserveFormula || edit.styleOnly)) {
      throw new XlsxPackageError('formula', 'Editing an array/data-table member requires an explicit complete-group rewrite')
    }
  }
  for (const cell of allCells) {
    const ref = attr(cell, 'r')
    if (!ref || sourceRefs.has(ref)) throw new XlsxPackageError('mapping', 'Implicit or duplicate source cell identities require an explicit mapping')
    address(ref); sourceRefs.add(ref)
  }
  const masterShared = new Set<string>()
  for (const cell of allCells) {
    const f = child(cell, 'f')
    if (f && attr(f, 't') === 'shared' && inside(text, f).trim()) masterShared.add(attr(f, 'si') ?? '')
  }
  for (const cell of allCells) {
    const ref = attr(cell, 'r') ?? '', edit = pending.get(ref), f = child(cell, 'f')
    if (!edit || edit.preserveFormula || edit.styleOnly || !f) continue
    const type = attr(f, 't')
    if (type === 'shared' && masterShared.has(attr(f, 'si') ?? '') && inside(text, f).trim()
      && allCells.some(other => {
        const next = pending.get(attr(other, 'r') ?? '')
        return other !== cell && attr(child(other, 'f') ?? other, 'si') === attr(f, 'si') && (!next || next.preserveFormula || next.styleOnly)
      })) {
      throw new XlsxPackageError('formula', 'Editing an array/shared formula master requires an explicit complete-group rewrite')
    }
  }
  const replacements: Array<{ start: number; end: number; value: string }> = []
  const rowNumbers = new Set<number>()
  const columns = child(root, 'cols')?.children.filter(n => n.local === 'col' && attr(n, 'style') !== undefined) ?? []
  for (const row of data.children.filter(n => n.local === 'row')) {
    const rowNumber = Number(attr(row, 'r'))
    if (!Number.isSafeInteger(rowNumber) || rowNumber < 1 || rowNumbers.has(rowNumber)) throw new XlsxPackageError('mapping', 'Source worksheet row identity is ambiguous')
    rowNumbers.add(rowNumber)
    const cells = row.children.filter(n => n.local === 'c'), changes: Array<{ start: number; end: number; value: string }> = []
    let added = ''
    for (const cell of cells) {
      const ref = attr(cell, 'r') ?? '', edit = pending.get(ref)
      if (!edit) continue
      let inherited = 0
      if (attr(cell, 's') === undefined && edit.beforeStyle !== undefined && (edit.style === 'generated' || edit.styleOnly)) {
        const rowStyle = attr(row, 's')
        if (rowStyle !== undefined && !['0', 'false'].includes(attr(row, 'customFormat') ?? '1')) inherited = Number(rowStyle)
        else {
          const col = address(ref).col
          const matches = columns.filter(n => Number(attr(n, 'min')) <= col && Number(attr(n, 'max')) >= col)
          const values = new Set(matches.map(n => Number(attr(n, 'style'))))
          if (values.size > 1) throw new XlsxPackageError('style', 'Overlapping inherited column styles require an explicit mapping')
          inherited = values.values().next().value ?? 0
        }
      }
      changes.push({ start: cell.start - row.open, end: cell.end - row.open, value: preparedCell(edit, raw(text, cell), cell.prefix, shared, styles, inherited) })
      pending.delete(ref)
    }
    for (const edit of [...(byRow.get(rowNumber) ?? [])].sort((a, b) => address(a.ref).col - address(b.ref).col)) if (pending.has(edit.ref)) {
      const ref = edit.ref
      const content = preparedCell(edit, undefined, row.prefix, shared, styles)
      const next = cells.find(c => address(attr(c, 'r') ?? '').col > address(ref).col)
      if (content && next) changes.push({ start: next.start - row.open, end: next.start - row.open, value: content })
      else added += content
      pending.delete(ref)
    }
    if (changes.length || added) replacements.push({ start: row.start, end: row.end, value: opening(text, row, {}, true) + replace(inside(text, row), changes) + added + `</${row.name}>` })
  }
  const newRows = new Map<number, XlsxPackageCellEdit[]>()
  for (const edit of pending.values()) if (edit.xml !== null) { const n = address(edit.ref).row; const list = newRows.get(n) ?? []; list.push(edit); newRows.set(n, list) }
  for (const [row, cells] of [...newRows].sort(([a], [b]) => a - b)) {
    const content = cells.sort((a, b) => address(a.ref).col - address(b.ref).col).map(e => preparedCell(e, undefined, data.prefix, shared, styles)).join('')
    const next = data.children.find(n => n.local === 'row' && Number(attr(n, 'r')) > row)
    const at = next?.start ?? data.close
    replacements.push({ start: at, end: at, value: `<${data.prefix}row r="${row}">${content}</${data.prefix}row>` })
  }
  let changed: string
  if (data.self && newRows.size) {
    const body = replacements.map(e => e.value).join('')
    changed = replace(text, [{ start: data.start, end: data.end, value: opening(text, data, {}, true) + body + `</${data.name}>` }])
  } else changed = replace(text, replacements)
  if (!edits.some(e => e.xml !== null)) return changed
  // Do not shrink the source used range: it can include formatting and other
  // opaque content. Grow it when inserted cells extend beyond its old bounds.
  const result = xml(changed), dimension = child(result, 'dimension')
  let lowRow = 1_048_576, lowCol = 16_384, highRow = 1, highCol = 1
  const include = (ref: string) => { const p = address(ref); lowRow = Math.min(lowRow, p.row); lowCol = Math.min(lowCol, p.col); highRow = Math.max(highRow, p.row); highCol = Math.max(highCol, p.col) }
  if (dimension) for (const ref of (attr(dimension, 'ref') ?? '').split(':')) include(ref)
  else for (const cell of child(result, 'sheetData')?.children.flatMap(row => row.children.filter(c => c.local === 'c')) ?? []) include(attr(cell, 'r')!)
  edits.filter(e => e.xml !== null).forEach(e => include(e.ref))
  const letters = (col: number) => { let s = ''; for (; col > 0; col = Math.floor((col - 1) / 26)) s = String.fromCharCode(65 + (col - 1) % 26) + s; return s }
  const range = `${letters(lowCol)}${lowRow}:${letters(highCol)}${highRow}`
  if (dimension) return replace(changed, [{ start: dimension.start, end: dimension.open, value: opening(changed, dimension, { ref: range }) }])
  const at = result.children.find(n => n.local !== 'sheetPr')?.start ?? result.close
  return replace(changed, [{ start: at, end: at, value: `<${result.prefix}dimension ref="${range}"/>` }])
}

/** Attach an authored DrawingML relationship without replacing sheetData or
 * moving legacy comment drawings/tableParts ahead of the new drawing. */
export function insertWorksheetDrawing(text: string, relationshipId: string): string {
  if (!/^[A-Za-z_][\w.-]{0,255}$/.test(relationshipId)) throw new XlsxPackageError('mapping', 'Invalid authored drawing relationship id')
  const root = xml(text)
  if (root.local !== 'worksheet') throw new XlsxPackageError('mapping', 'Expected a worksheet for authored drawing')
  const old = child(root, 'drawing')
  if (old) {
    const name = old.attrs.find(a => a.name.endsWith(':id'))?.name
    if (!name) throw new XlsxPackageError('mapping', 'Existing drawing relationship is ambiguous')
    return replace(text, [{ start: old.start, end: old.open, value: opening(text, old, { [name]: relationshipId }) }])
  }
  const after = new Set(['legacyDrawing', 'legacyDrawingHF', 'picture', 'oleObjects', 'controls', 'webPublishItems', 'tableParts', 'extLst'])
  const at = root.children.find(n => after.has(n.local))?.start ?? root.close
  const namespace = attr(root, root.prefix ? `xmlns:${root.prefix.slice(0, -1)}` : 'xmlns')
  const relationshipNS = namespace === STRICT ? 'http://purl.oclc.org/ooxml/officeDocument/relationships' : OFFICE
  return replace(text, [{ start: at, end: at, value: `<${root.prefix}drawing xmlns:bentoor="${relationshipNS}" bentoor:id="${relationshipId}"/>` }])
}

/** Rebuild only the container directory. Unmodified LOCAL ZIP RECORDS,
 * compressed payloads, extra fields, descriptors, timestamps and comments are
 * copied byte-exact; offsets necessarily change in the central directory. */
async function rebuild(source: Opened, parts: Map<string, Uint8Array>, opts: WriteOpts): Promise<Uint8Array> {
  const old = new Map(source.directory.entries.map(e => [e.name, e]))
  const changed = [...parts].filter(([name, data]) => source.parts.get(name) !== data).map(([name, data]) => ({ name, data }))
  const updated = changed.length ? directory(await writeZip(changed, opts)) : { entries: [], comment: new Uint8Array() }
  const fresh = new Map(updated.entries.map(e => [e.name, e]))
  const locals: Uint8Array[] = [], central: Uint8Array[] = []
  let offset = 0, cdBytes = 0
  for (const name of parts.keys()) {
    const entry = fresh.get(name) ?? old.get(name)
    if (!entry?.raw) refuse('Missing ZIP source record')
    const header = new Uint8Array(entry.central)
    new DataView(header.buffer, header.byteOffset, header.byteLength).setUint32(42, offset, true)
    locals.push(entry.raw); central.push(header); offset += entry.raw.length; cdBytes += header.length
  }
  if (offset + cdBytes + 22 + source.directory.comment.length > XLSX_PACKAGE_LIMITS.archiveBytes) budget('Edited Excel archive exceeds the preservation budget')
  const end = new Uint8Array(22 + source.directory.comment.length), view = new DataView(end.buffer)
  view.setUint32(0, 0x06054b50, true); view.setUint16(8, parts.size, true); view.setUint16(10, parts.size, true)
  view.setUint32(12, cdBytes, true); view.setUint32(16, offset, true); view.setUint16(20, source.directory.comment.length, true)
  end.set(source.directory.comment, 22)
  const out = new Uint8Array(offset + cdBytes + end.length)
  let at = 0
  for (const chunk of [...locals, ...central, end]) { out.set(chunk, at); at += chunk.length }
  return out
}

export async function applyXlsxPackage(input: Uint8Array | string, patch: XlsxPackagePatch = {}, opts: WriteOpts = {}): Promise<XlsxPackageOutput> {
  const source = await open(input), parts = new Map(source.parts)
  const getText = (name: string) => { const data = parts.get(name); if (!data) return refuse(`Missing source part: ${name}`); return dec.decode(data) }
  const put = (name: string, value: string | Uint8Array) => {
    const data = typeof value === 'string' ? enc.encode(value) : value, old = parts.get(name)
    keyOf(name, data.length === 0)
    if (data.length > XLSX_PACKAGE_LIMITS.partBytes) budget('Edited Excel part exceeds the preservation budget')
    if (old && old.length === data.length && old.every((byte, i) => byte === data[i])) return
    parts.set(name, data)
  }
  const shared = sharedItems(patch.sharedStringsXml)
  const renames = new Map<string, string>()
  for (const sheet of patch.sheets ?? []) {
    const binding = source.sheets.find(s => s.part === sheet.part)
    if (sheet.name !== undefined && binding && sheet.name !== binding.name) renames.set(binding.name.toLowerCase(), sheet.name)
  }
  for (const part of patch.removeSheets ?? []) {
    const binding = source.sheets.find(s => s.part === part)
    if (binding) renames.set(binding.name.toLowerCase(), '')
  }
  // Rewrite ORIGINAL formulas once, before fresh/current-model cell XML and
  // new sheets are applied. Otherwise A→B/B→C would incorrectly rewrite a new
  // formula targeting the current B into C a second time.
  if (renames.size) for (const [part, data] of source.parts) {
    if (!part.endsWith('.xml') || patch.removeSheets?.includes(part) || patch.parts?.some(p => p.name === part)) continue
    let text: string
    try { text = dec.decode(data) } catch { continue }
    if (!/<(?:[A-Za-z_][\w.-]*:)?(?:worksheet|workbook|chartSpace|table)(?:\s|>)/.test(text.slice(0, 2048))) continue
    const sheetEdits = patch.sheets?.find(s => s.part === part)?.cells ?? []
    const skipCells = new Set(sheetEdits.filter(c => !c.preserveFormula && !c.styleOnly).map(c => c.ref))
    const removedScopes = new Set(source.sheets.map((s, i) => patch.removeSheets?.includes(s.part) ? i : -1).filter(i => i >= 0))
    put(part, renamePartReferences(text, renames, skipCells, removedScopes))
  }
  let invalidateChain = !!patch.removeSheets?.length
  const needsStyles = !!patch.newSheets?.length || (patch.sheets ?? []).some(s => {
    const root = xml(getText(s.part)), refs = new Set(child(root, 'sheetData')?.children.flatMap(row => row.children.map(c => attr(c, 'r'))) ?? [])
    return (s.cells ?? []).some(c => c.xml !== null && (c.style === 'generated' || c.styleOnly || !refs.has(c.ref)))
  })
  let styles: StyleMapping | undefined
  let stylesPart = source.stylesPart
  if (needsStyles && patch.stylesXml) {
    if (!stylesPart) {
      const dir = source.workbookPart.slice(0, source.workbookPart.lastIndexOf('/') + 1)
      let i = 0
      do { stylesPart = dir + `bentoo-styles${i ? `-${i}` : ''}.xml`; i++ } while ([...parts.keys()].some(n => keyOf(n, true) === keyOf(stylesPart!)))
    }
    const baseline = parts.has(stylesPart) ? getText(stylesPart) : `<styleSheet xmlns="${source.mainNamespace}"/>`
    styles = mergeStyles(baseline, patch.stylesXml, patch.baselineStylesXml)
  }
  let workbook = getText(source.workbookPart)
  for (const sheet of patch.sheets ?? []) {
    const binding = source.sheets.find(s => s.part === sheet.part && s.type === 'worksheet')
    if (!binding) throw new XlsxPackageError('mapping', 'A changed worksheet has no original relationship binding')
    if (sheet.cells?.length) {
      const text = getText(sheet.part), root = xml(text)
      const formulas = new Set(child(root, 'sheetData')?.children.flatMap(row => row.children.filter(c => child(c, 'f')).map(c => attr(c, 'r'))) ?? [])
      if (sheet.cells.some(c => !c.preserveFormula && !c.styleOnly && (formulas.has(c.ref) || (c.xml !== null && child(xml(c.xml), 'f'))))) invalidateChain = true
      put(sheet.part, patchWorksheet(text, sheet.cells, shared, styles))
    }
    if (sheet.name !== undefined && sheet.name !== binding.name) {
      if (!sheet.name || sheet.name.length > 31 || /[\[\]:*?/\\]/.test(sheet.name)) throw new XlsxPackageError('mapping', 'Invalid Excel worksheet name')
      const root = xml(workbook), sheets = child(root, 'sheets')!
      const node = sheets.children.find(n => n.attrs.some(a => a.name.endsWith(':id') && a.value === binding.relationshipId))!
      workbook = replace(workbook, [{ start: node.start, end: node.open, value: opening(workbook, node, { name: sheet.name }) }])
    }
  }
  let rels = parts.has(source.workbookRels) ? getText(source.workbookRels) : `<Relationships xmlns="${REL}"/>`
  const workbookParts = new Map(source.sheets.map(s => [s.relationshipId, s.part]))
  const relType = source.mainNamespace === STRICT ? 'http://purl.oclc.org/ooxml/officeDocument/relationships' : OFFICE
  const addRel = (type: string, target: string): string => {
    const root = xml(rels), used = new Set(root.children.map(n => attr(n, 'Id')))
    let n = 1; while (used.has(`bentoo${n}`)) n++
    const id = `bentoo${n}`
    rels = append(rels, root, `<${root.prefix}Relationship Id="${id}" Type="${type}" Target="/${esc(target)}"/>`)
    return id
  }
  if (stylesPart && !source.stylesPart) addRel(`${relType}/styles`, stylesPart)
  const newOverrides = [...(patch.contentTypes ?? [])]
  for (const sheet of patch.newSheets ?? []) {
    keyOf(sheet.part)
    if (parts.has(sheet.part) || !sheet.name || sheet.name.length > 31 || /[\[\]:*?/\\]/.test(sheet.name)) throw new XlsxPackageError('mapping', 'New worksheet path/name collides or is invalid')
    let text = sheet.xml, root = xml(text)
    if (root.local !== 'worksheet') throw new XlsxPackageError('mapping', 'Expected a generated worksheet')
    const cells = child(root, 'sheetData')?.children.flatMap(r => r.children.filter(c => c.local === 'c')) ?? []
    if (cells.some(c => child(c, 'f'))) invalidateChain = true
    const changes = cells.map(c => ({ ref: attr(c, 'r') ?? '', xml: raw(text, c), style: 'generated' as const }))
    text = patchWorksheet(text, changes, shared, styles)
    put(sheet.part, text)
    const rid = addRel(`${relType}/worksheet`, sheet.part)
    root = xml(workbook)
    const list = child(root, 'sheets')
    if (!list) throw new XlsxPackageError('mapping', 'Workbook sheets container is missing')
    const sheetId = list.children.reduce((max, n) => Math.max(max, Number(attr(n, 'sheetId')) || 0), 0) + 1
    if (sheetId > 0xffffffff || (sheet.state !== undefined && !['hidden', 'veryHidden'].includes(sheet.state))) throw new XlsxPackageError('mapping', 'Invalid new worksheet identity/state')
    workbook = append(workbook, list, `<${list.prefix}sheet name="${esc(sheet.name)}" sheetId="${sheetId}" xmlns:bentoor="${relType}" bentoor:id="${rid}"${sheet.state ? ` state="${sheet.state}"` : ''}/>`)
    workbookParts.set(rid, sheet.part)
    newOverrides.push({ part: sheet.part, contentType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml' })
  }
  if (stylesPart && !source.stylesPart) newOverrides.push({ part: stylesPart, contentType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml' })
  if (stylesPart && styles) put(stylesPart, styles.finish())
  for (const part of patch.parts ?? []) put(part.name, part.data)
  const workbookOverride = patch.parts?.find(part => part.name === source.workbookPart)
  const relationshipsOverride = patch.parts?.find(part => part.name === source.workbookRels)
  if (workbookOverride) {
    if (patch.newSheets?.length || patch.removeSheets?.length || patch.sheetOrder || patch.sheets?.some(s => s.name !== undefined)) {
      throw new XlsxPackageError('mapping', 'Explicit workbook XML and workbook identity edits must be applied in separate package overlays')
    }
    const replacement = dec.decode(workbookOverride.data)
    const beforeNames = child(xml(workbook), 'definedNames'), afterNames = child(xml(replacement), 'definedNames')
    if ((beforeNames ? raw(workbook, beforeNames) : '') !== (afterNames ? raw(replacement, afterNames) : '')) invalidateChain = true
    workbook = replacement
  }
  if (relationshipsOverride) {
    if (patch.newSheets?.length || patch.removeSheets?.length || stylesPart !== source.stylesPart) {
      throw new XlsxPackageError('mapping', 'Explicit workbook relationships conflict with workbook graph edits')
    }
    rels = dec.decode(relationshipsOverride.data)
  }
  for (const part of patch.removeSheets ?? []) {
    const binding = source.sheets.find(s => s.part === part)
    if (!binding) throw new XlsxPackageError('mapping', 'Deleted sheet has no source binding')
    const root = xml(workbook), list = child(root, 'sheets')!
    const node = list.children.find(n => n.attrs.some(a => a.name.endsWith(':id') && a.value === binding.relationshipId))
    if (node) workbook = replace(workbook, [{ start: node.start, end: node.end, value: '' }])
    const relationships = xml(rels), relation = relationships.children.find(n => attr(n, 'Id') === binding.relationshipId)
    if (relation) rels = replace(rels, [{ start: relation.start, end: relation.end, value: '' }])
    workbookParts.delete(binding.relationshipId)
    parts.delete(part); parts.delete(relationshipsPart(part))
  }
  if (patch.sheetOrder) {
    if (new Set(patch.sheetOrder).size !== patch.sheetOrder.length) throw new XlsxPackageError('mapping', 'Duplicate worksheet in export order')
    const root = xml(workbook), list = child(root, 'sheets')!
    const ordered: Xml[] = []
    for (const part of patch.sheetOrder) {
      const rid = [...workbookParts].find(([, value]) => value === part)?.[0]
      const node = list.children.find(n => n.attrs.some(a => a.name.endsWith(':id') && a.value === rid))
      if (!node) throw new XlsxPackageError('mapping', 'Export order refers to an unmapped worksheet')
      ordered.push(node)
    }
    ordered.push(...list.children.filter(n => n.local === 'sheet' && !ordered.includes(n)))
    const before = list.children.filter(n => n.local === 'sheet')
    if (ordered.some((n, i) => n !== before[i])) {
      const remainder = replace(inside(workbook, list), before.map(n => ({ start: n.start - list.open, end: n.end - list.open, value: '' })))
      workbook = replace(workbook, [{ start: list.open, end: list.close, value: ordered.map(n => raw(workbook, n)).join('') + remainder }])
    }
  }
  workbook = reindexWorkbook(workbook, source.sheets, workbookParts)
  const finalSheets = child(xml(workbook), 'sheets')?.children.filter(n => n.local === 'sheet') ?? []
  if (!finalSheets.length || !finalSheets.some(n => !['hidden', 'veryHidden'].includes(attr(n, 'state') ?? ''))) {
    throw new XlsxPackageError('mapping', 'Excel output needs at least one visible worksheet or chartsheet')
  }
  for (const name of patch.removeParts ?? []) { keyOf(name, parts.get(name)?.length === 0); if (source.sheets.some(s => s.part === name) || [source.workbookPart, source.workbookRels, '[Content_Types].xml', '_rels/.rels'].includes(name)) throw new XlsxPackageError('mapping', 'Removing a workbook identity part requires explicit workbook graph edits'); parts.delete(name) }
  if (invalidateChain) {
    const root = xml(rels), names = new Map([...parts.keys()].map(name => [keyOf(name, true), name]))
    const chain = root.children.filter(n => attr(n, 'Type')?.endsWith('/calcChain') && attr(n, 'TargetMode') !== 'External')
    for (const node of chain) parts.delete(resolveTarget(source.workbookPart, attr(node, 'Target')!, names))
    rels = replace(rels, chain.map(n => ({ start: n.start, end: n.end, value: '' })))
  }
  put(source.workbookPart, workbook); put(source.workbookRels, rels)
  let types = getText('[Content_Types].xml')
  const removedTypes = xml(types).children.filter(n => n.local === 'Override' && ![...parts.keys()].some(name => keyOf(name, true) === keyOf((attr(n, 'PartName') ?? '/').slice(1))))
  if (removedTypes.length) types = replace(types, removedTypes.map(n => ({ start: n.start, end: n.end, value: '' })))
  const macroEnabled = source.macroEnabled || [...parts.keys()].some(n => /(^|\/)vbaProject\.bin$/i.test(n))
    || xml(rels).children.some(n => attr(n, 'Type')?.endsWith('/vbaProject'))
  newOverrides.push({ part: source.workbookPart, contentType: macroEnabled ? XLSM_MAIN : XLSX_MAIN })
  for (const override of newOverrides) {
    keyOf(override.part)
    if (!parts.has(override.part) || !/^[\w!#$&^.+-]+\/[\w!#$&^.+-]+$/.test(override.contentType)) refuse('Invalid added OPC content type')
    const root = xml(types), old = root.children.find(n => n.local === 'Override' && keyOf((attr(n, 'PartName') ?? '/').slice(1)) === keyOf(override.part))
    if (old) {
      if (attr(old, 'ContentType') !== override.contentType) types = replace(types, [{ start: old.start, end: old.open, value: opening(types, old, { ContentType: override.contentType }) }])
    } else types = append(types, root, `<${root.prefix}Override PartName="/${esc(override.part)}" ContentType="${esc(override.contentType)}"/>`)
  }
  put('[Content_Types].xml', types)
  if ([...parts].some(([name, data]) => source.parts.get(name) !== data) || parts.size !== source.parts.size) {
    put(source.workbookPart, automaticCalculation(getText(source.workbookPart)))
  }
  const changedParts = [...new Set([...source.parts.keys(), ...parts.keys()])].filter(name => source.parts.get(name) !== parts.get(name))
  if (!changedParts.length) return { ...info(source), bytes: source.bytes.slice(), changedParts, signaturesInvalidated: false }
  let total = 0
  for (const data of parts.values()) total += data.length
  if (parts.size > XLSX_PACKAGE_LIMITS.entries || total > XLSX_PACKAGE_LIMITS.totalBytes) budget('Edited Excel package exceeds preservation budgets')
  const bytes = await rebuild(source, parts, opts)
  // Revalidate the completed graph, including caller-supplied drawing parts.
  const finished = await open(bytes)
  return { ...info(finished), bytes, changedParts, signaturesInvalidated: source.signed }
}

function automaticCalculation(text: string): string {
  const root = xml(text), calc = child(root, 'calcPr')
  const attributes = { calcMode: 'auto', fullCalcOnLoad: '1', forceFullCalc: '1', calcCompleted: '0' }
  if (calc) return replace(text, [{ start: calc.start, end: calc.open, value: opening(text, calc, attributes) }])
  const afterCalc = new Set(['oleSize', 'customWorkbookViews', 'pivotCaches', 'smartTagPr', 'smartTagTypes', 'webPublishing', 'fileRecoveryPr', 'webPublishObjects', 'extLst'])
  const at = root.children.find(n => afterCalc.has(n.local))?.start ?? root.close
  return replace(text, [{ start: at, end: at, value: `<${root.prefix}calcPr calcMode="auto" fullCalcOnLoad="1" forceFullCalc="1" calcCompleted="0"/>` }])
}

function renameFormula(text: string, names: Map<string, string>): string {
  let out = '', at = 0
  while (at < text.length) {
    if (text[at] === '"') {
      let end = at + 1
      while (end < text.length) { if (text[end++] === '"') { if (text[end] === '"') end++; else break } }
      out += text.slice(at, end); at = end; continue
    }
    const quoted = /^'((?:[^']|'')*)'!/.exec(text.slice(at))
    const plain = quoted ? undefined : /^[A-Za-z_\\\u0080-\uffff][A-Za-z0-9_.:\\\u0080-\uffff]*!/.exec(text.slice(at))
    const match = quoted ?? plain
    if (match) {
      const value = quoted ? quoted[1].replace(/''/g, "'") : match[0].slice(0, -1)
      const external = value.includes('[') || text[at - 1] === ']'
      if (!external && value.includes(':') && value.split(':').some(name => names.has(name.toLowerCase()))) throw new XlsxPackageError('mapping', 'Renaming a sheet used by a 3D reference needs an explicit reference rewrite')
      const renamed = external ? undefined : names.get(value.toLowerCase())
      if (renamed === '') throw new XlsxPackageError('mapping', 'A remaining formula/name/chart still refers to the deleted source sheet')
      out += renamed === undefined ? match[0] : `'${renamed.replace(/'/g, "''")}'!`
      at += match[0].length
    } else out += text[at++]
  }
  return out
}

function reindexWorkbook(text: string, source: XlsxPackageSheet[], parts: Map<string, string>): string {
  const root = xml(text), list = child(root, 'sheets')
  if (!list) throw new XlsxPackageError('mapping', 'Workbook sheets are missing')
  const final = list.children.filter(n => n.local === 'sheet').map(n => n.attrs.find(a => a.name.endsWith(':id'))?.value ?? '')
  const mapIndex = (old: number) => final.indexOf(source[old]?.relationshipId)
  const edits: Array<{ start: number; end: number; value: string }> = []
  for (const node of child(root, 'definedNames')?.children ?? []) {
    const local = attr(node, 'localSheetId')
    if (local === undefined) continue
    const old = Number(local)
    if (!Number.isSafeInteger(old) || old < 0 || old >= source.length) throw new XlsxPackageError('mapping', 'Local defined-name scope is ambiguous')
    const next = mapIndex(old)
    if (next < 0) edits.push({ start: node.start, end: node.end, value: '' })
    else if (next !== old) edits.push({ start: node.start, end: node.open, value: opening(text, node, { localSheetId: String(next) }) })
  }
  for (const node of child(root, 'bookViews')?.children ?? []) {
    const values: Record<string, string> = {}
    for (const name of ['activeTab', 'firstSheet']) {
      const value = attr(node, name)
      if (value === undefined) continue
      const old = Number(value), next = Math.max(0, mapIndex(old))
      if (next !== old) values[name] = String(next)
    }
    if (Object.keys(values).length) edits.push({ start: node.start, end: node.open, value: opening(text, node, values) })
  }
  // Relationship membership is checked separately; this assertion also catches
  // duplicate source/new identities before any output archive is allocated.
  if (new Set(final).size !== final.length || final.some(id => !parts.has(id))) throw new XlsxPackageError('mapping', 'Workbook relationship order is ambiguous')
  return replace(text, edits)
}

/** App-internal XML spans shared by preservation/metadata/drawing adapters.
 * This is deliberately not a window API and does not evaluate any XML. */
export const xlsxXmlTools = Object.freeze({ xml, attr, child, raw, inside, replace, opening, append, adopt, relationshipsPart, namespaceOf })
function renamePartReferences(text: string, names: Map<string, string>, skipCells = new Set<string>(), removedScopes = new Set<number>()): string {
  const root = xml(text), edits: Array<{ start: number; end: number; value: string }> = []
  const namespace = attr(root, root.prefix ? `xmlns:${root.prefix.slice(0, -1)}` : 'xmlns')
  const known = [MAIN, STRICT, 'http://schemas.openxmlformats.org/drawingml/2006/chart', 'http://purl.oclc.org/ooxml/drawingml/chart']
  if (namespace && !known.includes(namespace)) {
    if (root.local === 'chartSpace') throw new XlsxPackageError('mapping', 'Renaming references in this chart extension is not supported')
    return text
  }
  const formulaNodes = new Set(['f', 'definedName', 'formula', 'formula1', 'formula2', 'calculatedColumnFormula', 'totalsRowFormula'])
  const visit = (node: Xml) => {
    if (node.local === 'extLst' || (node.local === 'c' && skipCells.has(attr(node, 'r') ?? ''))
      || (node.local === 'definedName' && removedScopes.has(Number(attr(node, 'localSheetId'))))) return
    if (formulaNodes.has(node.local) && !node.children.length && !node.self) {
      const value = unescape(inside(text, node)), next = renameFormula(value, names)
      if (next !== value) edits.push({ start: node.open, end: node.close, value: esc(next) })
    } else node.children.forEach(visit)
  }
  visit(root)
  return replace(text, edits)
}
