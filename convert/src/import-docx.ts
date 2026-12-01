// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Offline OOXML -> type data. Type imports are erased: this library never
// imports an application's UI or WASM payload into the converter.
import type { TypeDoc, Block, PageSpec } from '../../type/src/model.ts'
import type { Mark } from '../../type/src/inline.ts'
import { Report, type FidelityReport } from './report.ts'
import { kids, kid, descendants, attr, textOf, NS, type XElem } from './xml.ts'
import { openPackage, xml, relationships, resolvePart, W, DOCX_LIMITS, DocxError, type Relations } from './docx-read/package.ts'
export { DocxError, DOCX_LIMITS } from './docx-read/package.ts'
export interface DocxImportResult { doc: TypeDoc; report: FidelityReport; stats: { paragraphs: number; tables: number; images: number; footnotes: number } }
type Run = { b?: boolean; i?: boolean; u?: boolean; s?: boolean; family?: string; size?: number; color?: string | null }
type Props = { run: Run; para: Partial<Block>; style?: string; num?: string; level?: number; outline?: number }
const value = (el: XElem | undefined): string | undefined => el ? attr(el, 'val') : undefined
const num = (text: string | undefined): number | undefined => text !== undefined && /^-?\d+(?:\.\d+)?$/.test(text) ? Number(text) : undefined
const on = (el: XElem): boolean => !['0', 'false', 'off', 'none'].includes(value(el) ?? '')
const hex = (v: string | undefined): string | undefined => v && /^[\da-f]{6}$/i.test(v) ? '#' + v.toUpperCase() : undefined
const wp = 'http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing'
const relType = (rel: { type: string }, name: string): boolean => rel.type.endsWith('/' + name)
const family = (v: string | undefined): string | undefined => v && /^[A-Za-z0-9][A-Za-z0-9 ._-]{0,150}$/.test(v) ? v : undefined
const baseName = (v: string): string => v.replace(/^.*[\\/]/, '').replace(/\.docx$/i, '') || 'Imported document'
const dc = 'http://purl.org/dc/elements/1.1/'

export async function importDocx(bytes: Uint8Array, options: { name?: string } = {}): Promise<DocxImportResult> {
  const parts = await openPackage(bytes), report = new Report()
  const add = (code: string, where: string, detail: string, verdict: 'approximated' | 'dropped' = 'approximated'): void => report.add(verdict, code, where, detail)
  const roots = relationships(parts, '')
  const office = [...roots.values()].filter(x => relType(x, 'officeDocument'))
  if (office.length !== 1 || office[0].external) throw new DocxError('not-docx', 'This package does not contain one internal Word document.')
  const main = office[0].target, content = xml(parts, '[Content_Types].xml', true)!
  if (content.ns !== NS.ct || content.local !== 'Types') throw new DocxError('not-docx', 'The DOCX content-type part is invalid.')
  const mainType = kids(content).find(x => resolvePart('', attr(x, 'PartName') ?? '') === main)
  if (!mainType || attr(mainType, 'ContentType') !== 'application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml') throw new DocxError('not-docx', 'This is not a standard DOCX document. Macro-enabled files are not imported.')
  if ([...parts.keys()].some(x => /(?:vbaProject\.bin|\/activeX\/)/i.test(x))) throw new DocxError('not-docx', 'Macro and ActiveX packages are not imported.')
  const root = xml(parts, main, true)!, rels = relationships(parts, main)
  if (root.ns !== W || root.local !== 'document') throw new DocxError('not-docx', 'The main DOCX part is not a Word document.')
  const body = kid(root, W, 'body')
  if (!body) throw new DocxError('not-docx', 'The DOCX document body is missing.')
  const part = (name: string): XElem | undefined => { const r = [...rels.values()].find(x => relType(x, name)); return r && !r.external ? xml(parts, r.target) : undefined }
  const doc: TypeDoc = { format: 'bento/type', version: 1, docId: crypto.randomUUID(), title: baseName(options.name ?? 'Imported document'),
    page: { width: 816, height: 1056, marginX: 96, marginTop: 96, marginBottom: 96 }, body: [], footnotes: Object.create(null), revisions: [], signatures: {} }
  const core = [...roots.values()].find(x => relType(x, 'core-properties'))
  if (core && !core.external) { const props = xml(parts, core.target); if (props) { const title = kid(props, dc, 'title'); if (title && textOf(title)) doc.title = textOf(title); const author = kid(props, dc, 'creator'); if (author) doc.meta = { author: textOf(author) } } }
  const theme = part('theme'), fonts: Record<string, string | undefined> = Object.create(null), colors: Record<string, string | undefined> = Object.create(null)
  if (theme) {
    for (const [key, name] of [['major', 'majorFont'], ['minor', 'minorFont']]) { const el = descendants(theme, NS.a, name)[0]; const latin = el && kid(el, NS.a, 'latin'); fonts[key] = latin && attr(latin, 'typeface') }
    const scheme = descendants(theme, NS.a, 'clrScheme')[0]
    if (scheme) for (const el of kids(scheme)) { const child = kids(el)[0]; if (child) colors[el.local] = hex(attr(child, 'val') ?? attr(child, 'lastClr')) }
  }
  const runProps = (node: XElem | undefined, where: string): Run => {
    const out: Run = {}
    if (!node) return out
    for (const [tag, key] of [['b', 'b'], ['i', 'i'], ['u', 'u'], ['strike', 's'], ['dstrike', 's']] as const) { const el = kid(node, W, tag); if (el) out[key] = on(el) }
    const underline = kid(node, W, 'u'); if (underline && !['single', 'none', '0', 'false', 'off', ''].includes(value(underline) ?? '')) add('format-underline', where, 'Decorative underlines use a single underline.')
    const face = kid(node, W, 'rFonts')
    if (face) {
      const name = attr(face, 'ascii') ?? attr(face, 'hAnsi') ?? fonts[(attr(face, 'asciiTheme') ?? '').startsWith('major') ? 'major' : 'minor']
      const safe = family(name)
      if (safe) out.family = safe
      else if (name) add('format-font', where, 'A font name could not be represented safely and uses the document font.')
    }
    const size = num(value(kid(node, W, 'sz')))
    if (size !== undefined) { if (size / 1.5 >= 6 && size / 1.5 <= 96) out.size = size / 1.5; else add('format-size', where, 'A font size outside 6–96 px uses the document default.') }
    const color = kid(node, W, 'color')
    if (color) {
      const c = value(color), aliases: Record<string, string> = { dark1: 'dk1', dark2: 'dk2', light1: 'lt1', light2: 'lt2', hyperlink: 'hlink', followedHyperlink: 'folHlink' }
      const themeColor = attr(color, 'themeColor')
      out.color = hex(c) ?? (themeColor ? colors[aliases[themeColor] ?? themeColor] : undefined) ?? null
      if (attr(color, 'themeTint') || attr(color, 'themeShade')) add('format-color-shade', where, 'Theme color shading is approximated by the base color.')
    }
    for (const tag of ['highlight', 'vertAlign', 'smallCaps', 'caps', 'rtl', 'position', 'spacing']) if (kid(node, W, tag)) add('format-run', where, 'An unsupported character effect was omitted.')
    return out
  }
  const pProps = (node: XElem | undefined, where = 'document'): Omit<Props, 'run'> => {
    const out: Omit<Props, 'run'> = { para: {} }
    if (!node) return out
    const supported = new Set(['pStyle', 'numPr', 'jc', 'spacing', 'ind', 'keepNext', 'keepLines', 'pageBreakBefore', 'sectPr', 'outlineLvl'])
    for (const property of kids(node, W)) if (!supported.has(property.local)) add('format-paragraph', where, 'An unsupported paragraph property was omitted.')
    const align = value(kid(node, W, 'jc'))
    if (align && ['left', 'center', 'right', 'both', 'justify', 'start', 'end'].includes(align)) out.para.align = ({ both: 'justify', start: 'left', end: 'right' }[align] ?? align) as Block['align']
    const spacing = kid(node, W, 'spacing')
    if (spacing) {
      for (const [k, tag] of [['sb', 'before'], ['sa', 'after']] as const) { const n = num(attr(spacing, tag)); if (n !== undefined) out.para[k] = Math.max(0, Math.min(240, n / 15)) }
      const line = num(attr(spacing, 'line')); if (line !== undefined && (!attr(spacing, 'lineRule') || attr(spacing, 'lineRule') === 'auto')) out.para.lh = Math.max(.8, Math.min(4, line / 240))
    }
    const ind = kid(node, W, 'ind'); if (ind) { const n = num(attr(ind, 'firstLine')), hanging = num(attr(ind, 'hanging')); if (n !== undefined || hanging !== undefined) out.para.ind = Math.max(-200, Math.min(600, (n ?? -hanging!) / 15)) }
    for (const [key, tag] of [['keepNext', 'keepNext'], ['keepTogether', 'keepLines'], ['breakBefore', 'pageBreakBefore']] as const) { const el = kid(node, W, tag); if (el) out.para[key] = on(el) ? true : undefined }
    out.outline = num(value(kid(node, W, 'outlineLvl')))
    out.style = value(kid(node, W, 'pStyle'))
    const numbering = kid(node, W, 'numPr')
    if (numbering) { out.num = value(kid(numbering, W, 'numId')); out.level = num(value(kid(numbering, W, 'ilvl'))) }
    return out
  }
  const styleRoot = part('styles'), styles = new Map<string, XElem>(), defaults = styleRoot && kid(styleRoot, W, 'docDefaults')
  let defaultStyle: string | undefined
  if (styleRoot) for (const el of kids(styleRoot, W, 'style')) { const id = attr(el, 'styleId'); if (id) { styles.set(id, el); if (attr(el, 'type') === 'paragraph' && attr(el, 'default') === '1') defaultStyle = id } }
  const defaultRun = runProps(defaults && kid(kid(defaults, W, 'rPrDefault') ?? defaults, W, 'rPr'), 'document')
  const defaultPara = pProps(defaults && kid(kid(defaults, W, 'pPrDefault') ?? defaults, W, 'pPr'))
  const resolved = new Map<string, Props>()
  function style(id: string | undefined, seen = new Set<string>()): Props {
    if (!id || !styles.has(id)) return { run: {}, para: {} }
    if (resolved.has(id)) return resolved.get(id)!
    if (seen.has(id) || seen.size > 32) { add('format-style-cycle', 'document', 'A cyclic or excessively deep style inheritance was omitted.'); return { run: {}, para: {} } }
    seen.add(id)
    const el = styles.get(id)!, base = style(value(kid(el, W, 'basedOn')), seen), props = pProps(kid(el, W, 'pPr'))
    const result = { ...base, ...props, num: props.num ?? base.num, level: props.level ?? base.level, outline: props.outline ?? base.outline, style: id, para: { ...base.para, ...props.para }, run: { ...base.run, ...runProps(kid(el, W, 'rPr'), 'document') } }
    resolved.set(id, result); return result
  }
  const numbering = part('numbering'), abstract = new Map<string, XElem>(), nums = new Map<string, XElem>()
  if (numbering) { for (const el of kids(numbering, W, 'abstractNum')) abstract.set(attr(el, 'abstractNumId') ?? '', el); for (const el of kids(numbering, W, 'num')) nums.set(attr(el, 'numId') ?? '', el) }
  const sections = descendants(body, W, 'sectPr')
  if (sections.length > 1) add('page-sections', 'document', 'Multiple sections use the final section page geometry.')
  const section = sections.at(-1)
  if (section) {
    const size = kid(section, W, 'pgSz'), margins = kid(section, W, 'pgMar'), page: PageSpec = { ...doc.page }
    for (const [key, attrName] of [['width', 'w'], ['height', 'h']] as const) { const n = size && num(attr(size, attrName)); if (n !== undefined && n / 15 >= 200 && n / 15 <= 3000) page[key] = n / 15 }
    for (const [key, attrName] of [['marginLeft', 'left'], ['marginRight', 'right'], ['marginTop', 'top'], ['marginBottom', 'bottom']] as const) { const n = margins && num(attr(margins, attrName)); if (n !== undefined && n >= 0 && n / 15 < Math.min(page.width, page.height) / 2) page[key] = n / 15 }
    page.marginX = page.marginLeft ?? page.marginX
    doc.page = page
    if (kid(section, W, 'cols') && Number(attr(kid(section, W, 'cols')!, 'num') ?? 1) > 1) add('page-columns', 'document', 'Multiple columns are imported as one text column.')
  }
  for (const [name, code] of [['header', 'page-headers'], ['footer', 'page-footers'], ['comments', 'unsupported-comments'], ['endnotes', 'notes-endnotes']] as const) if ([...rels.values()].some(r => relType(r, name))) add(code, 'document', `${name} content is not imported.`, 'dropped')
  function noteText(node: XElem): string {
    if (node.ns === W) {
      if (node.local === 't') return textOf(node)
      if (node.local === 'tab') return '\t'
      if (node.local === 'br' || node.local === 'cr') return '\n'
      if (['del', 'instrText', 'rPr', 'pPr', 'drawing'].includes(node.local)) return ''
    }
    return kids(node).map(noteText).join('')
  }
  const notes = part('footnotes')
  if (notes) for (const note of kids(notes, W, 'footnote')) { const id = attr(note, 'id'); if (id && Number(id) > 0) { doc.footnotes['docx-note-' + id] = kids(note, W, 'p').map(noteText).join('\n'); if (['drawing', 'rPr', 'tbl', 'hyperlink'].some(tag => descendants(note, W, tag).length)) add('notes-rich-content', 'footnotes', 'Footnotes keep text; formatting, images and rich layout are omitted.') } }
  let serial = 0, tables = 0, images = 0, imageBytes = 0, characters = 0
  const make = (kind: Block['kind']): Block => ({ id: 'docx-' + ++serial, kind, text: '' })
  const push = (block: Block): void => { if (doc.body.length >= DOCX_LIMITS.blocks) throw new DocxError('limit', 'The DOCX document exceeds 20,000 imported blocks.'); doc.body.push(block) }
  function image(node: XElem, relations: Relations, where: string): Block | null {
    const blip = descendants(node, NS.a, 'blip')[0], id = blip && (attr(blip, 'embed') ?? attr(blip, 'link')), relation = id && relations.get(id)
    if (!relation || !relType(relation, 'image') || relation.external) { add('image-external-or-missing', where, 'A linked or missing image was omitted; external resources are never fetched.', 'dropped'); return null }
    const bytes = parts.get(relation.target)
    if (!bytes || bytes.length > DOCX_LIMITS.imageBytes) { add('image-budget', where, 'A missing image or image above 4 MB was omitted.', 'dropped'); return null }
    let mime: string | undefined
    if (bytes[0] === 137 && new TextDecoder().decode(bytes.subarray(1, 4)) === 'PNG') mime = 'png'
    else if (bytes[0] === 255 && bytes[1] === 216 && bytes[2] === 255) mime = 'jpeg'
    else if (new TextDecoder().decode(bytes.subarray(0, 6)).startsWith('GIF8')) mime = 'gif'
    else if (new TextDecoder().decode(bytes.subarray(0, 4)) === 'RIFF' && new TextDecoder().decode(bytes.subarray(8, 12)) === 'WEBP') mime = 'webp'
    if (!mime) { add('image-format', where, 'An unsupported image format (including vector/metafile formats) was omitted.', 'dropped'); return null }
    imageBytes += bytes.length
    if (imageBytes > DOCX_LIMITS.imagesBytes) throw new DocxError('limit', 'The DOCX embedded images exceed 12 MB.')
    let binary = ''; for (let p = 0; p < bytes.length; p += 8192) binary += String.fromCharCode(...bytes.subarray(p, p + 8192))
    const extent = descendants(node, wp, 'extent')[0], width = extent && num(attr(extent, 'cx')), measure = doc.page.width - (doc.page.marginLeft ?? doc.page.marginX) - (doc.page.marginRight ?? doc.page.marginX)
    const properties = descendants(node, wp, 'docPr')[0], alt = properties && (attr(properties, 'descr') ?? attr(properties, 'name'))
    const block = make('image'); block.image = { src: `data:image/${mime};base64,${btoa(binary)}`, ...(alt ? { alt } : {}), ...(width ? { w: Math.max(.05, Math.min(1, width / 9525 / Math.max(1, measure))) } : {}) }
    images++; add('image-layout', where, 'Embedded images are carried as separate in-flow image blocks.')
    return block
  }
  function paragraph(p: XElem, relations: Relations, where: string): Block[] {
    const own = pProps(kid(p, W, 'pPr'), where), inherited = style(own.style ?? defaultStyle), props = { ...defaultPara, ...inherited, ...own, num: own.num ?? inherited.num, level: own.level ?? inherited.level, para: { ...defaultPara.para, ...inherited.para, ...own.para } }
    const styleEl = styles.get(own.style ?? defaultStyle ?? ''), styleName = value(styleEl && kid(styleEl, W, 'name')) ?? own.style ?? '', level = own.outline ?? inherited.outline ?? num(value(styleEl && kid(kid(styleEl, W, 'pPr') ?? styleEl, W, 'outlineLvl')))
    let kind: Block['kind'] = /^heading\s*[1-3]$/i.test(styleName) ? ('h' + styleName.match(/[1-3]/)![0]) as Block['kind'] : level !== undefined && level < 3 ? ('h' + (level + 1)) as Block['kind'] : /quote/i.test(styleName) ? 'quote' : 'para'
    if (props.num && props.num !== '0') {
      const n = nums.get(props.num), abs = n && abstract.get(value(kid(n, W, 'abstractNumId')) ?? ''), lvl = abs && kids(abs, W, 'lvl').find(x => Number(attr(x, 'ilvl')) === (props.level ?? 0)), format = value(lvl && kid(lvl, W, 'numFmt'))
      kind = format === 'bullet' ? 'ul' : 'ol'
      if (!format || !['bullet', 'decimal'].includes(format) || (n && kids(n, W, 'lvlOverride').length) || Number(value(lvl && kid(lvl, W, 'start')) ?? 1) !== 1) add('list-numbering', where, 'List numbering, restart values or custom glyphs use the standard list format.')
    }
    const initial = (): Block => ({ ...make(kind), ...props.para, ...(kind === 'ul' || kind === 'ol' ? { level: Math.min(5, Math.max(0, props.level ?? 0)) } : {}) })
    let current = initial()
    const out: Block[] = [], inheritedRun = { ...defaultRun, ...style(defaultStyle).run, ...inherited.run }
    const append = (text: string, run: Run, href?: string): void => {
      const from = current.text.length; current.text += text; characters += text.length
      if (characters > 2_000_000) throw new DocxError('limit', 'The DOCX text exceeds two million characters.')
      const to = current.text.length
      if (from === to) return
      const marks: Mark[] = current.marks ??= []
      for (const key of ['b', 'i', 'u', 's'] as const) if (run[key]) marks.push({ t: key, from, to })
      if (run.family || run.size || run.color) marks.push({ t: 'font', from, to, ...(run.family ? { family: run.family } : {}), ...(run.size ? { size: run.size } : {}), ...(run.color ? { color: run.color } : {}) })
      if (href) marks.push({ t: 'link', from, to, href })
    }
    function walk(node: XElem, run: Run, href?: string): void {
      if (node.ns === W) {
        if (['pPr', 'rPr', 'bookmarkStart', 'bookmarkEnd', 'proofErr', 'commentRangeStart', 'commentRangeEnd', 'commentReference', 'lastRenderedPageBreak'].includes(node.local)) return
        if (node.local === 't') { append(textOf(node), run, href); return }
        if (node.local === 'tab') { append('\t', run, href); return }
        if (node.local === 'br' || node.local === 'cr') { if (attr(node, 'type') === 'page') { if (current.text || current.notes?.length) out.push(current); current = initial(); current.breakBefore = true } else append('\n', run, href); return }
        if (node.local === 'noBreakHyphen') { append('\u2011', run, href); return }
        if (node.local === 'softHyphen') { append('\u00ad', run, href); return }
        if (node.local === 'del' || node.local === 'moveFrom') { add('unsupported-tracked-deletions', where, 'Deleted tracked text was excluded; the import uses the current accepted text.', 'dropped'); return }
        if (node.local === 'ins' || node.local === 'moveTo') add('unsupported-tracked-changes', where, 'Tracked insertions become ordinary text.')
        if (node.local === 'r') { const rpr = kid(node, W, 'rPr'), rs = value(rpr && kid(rpr, W, 'rStyle')); run = { ...run, ...style(rs).run, ...runProps(rpr, where) } }
        if (node.local === 'hyperlink') {
          const id = attr(node, 'id'), rel = id && relations.get(id), target = rel && relType(rel, 'hyperlink') ? rel.target : undefined
          if (target && /^(https?:\/\/|mailto:)/i.test(target) && !/[\x00-\x20]/.test(target)) href = target
          else { href = undefined; add('link-unsupported', where, 'An unsafe, missing or internal bookmark link was retained as text without its destination.', 'dropped') }
        }
        if (node.local === 'footnoteReference') { const id = 'docx-note-' + (attr(node, 'id') ?? ''); if (Object.hasOwn(doc.footnotes, id)) (current.notes ??= []).push({ id, at: current.text.length }); else add('notes-missing', where, 'A missing footnote reference was omitted.', 'dropped'); return }
        if (node.local === 'drawing' || node.local === 'pict') { const img = image(node, relations, where); if (img) { if (current.text || current.notes?.length) out.push(current); out.push(img); current = initial() } return }
        if (['sdt', 'smartTag', 'customXml', 'fldSimple'].includes(node.local)) add('unsupported-' + node.local, where, 'Structured controls and fields become their current displayed text.')
        if (node.local === 'endnoteReference') { add('notes-endnote-reference', where, 'Endnote references are not imported.', 'dropped'); return }
        if (node.local === 'instrText' || node.local === 'fldChar') { add('unsupported-fields', where, 'Field instructions are omitted and displayed field results become text.'); return }
        if (['object', 'altChunk', 'sym'].includes(node.local)) { add('unsupported-' + node.local, where, 'An unsupported embedded object or generated content was omitted.', 'dropped'); return }
      } else if (node.ns !== NS.mc) { add('unsupported-' + node.local, where, 'An unsupported Word feature was omitted.', 'dropped'); return }
      if (node.ns === NS.mc && node.local === 'AlternateContent') { const choice = kids(node).find(x => x.local === 'Choice' && descendants(x, NS.a, 'blip').length > 0) ?? kids(node).find(x => x.local === 'Fallback') ?? kids(node).find(x => x.local === 'Choice'); if (choice) for (const child of kids(choice)) walk(child, run, href); return }
      for (const child of kids(node)) walk(child, run, href)
    }
    walk(p, inheritedRun)
    if (current.text || current.notes?.length || out.length === 0) out.push(current)
    return out
  }
  function table(node: XElem, where: string): void {
    tables++
    const rows = kids(node, W, 'tr'), grid = kid(node, W, 'tblGrid'), cols = Math.max(grid ? kids(grid, W, 'gridCol').length : 0, ...rows.map(r => kids(r, W, 'tc').reduce((n, c) => n + Math.max(1, Number(value(kid(kid(c, W, 'tcPr') ?? c, W, 'gridSpan'))) || 1), 0)))
    if (cols < 1 || cols > 20) throw new DocxError('limit', 'DOCX tables must contain 1–20 columns.')
    const tableId = 'docx-table-' + tables, after: Block[] = []
    for (const row of rows) {
      let count = 0
      for (const cell of kids(row, W, 'tc')) {
        const block = make('cell'); block.cell = { table: tableId, cols, ...(kid(kid(row, W, 'trPr') ?? row, W, 'tblHeader') ? { head: true } : {}) }
        const paras = descendants(cell, W, 'p')
        for (const p of paras) for (const b of paragraph(p, rels, where)) {
          if (b.image) { after.push(b); add('table-image-layout', where, 'Images in table cells are placed after the table.'); continue }
          if (block.text) block.text += '\n'
          const offset = block.text.length; block.text += b.text
          for (const m of b.marks ?? []) (block.marks ??= []).push({ ...m, from: m.from + offset, to: m.to + offset })
          for (const n of b.notes ?? []) (block.notes ??= []).push({ ...n, at: n.at + offset })
        }
        push(block); count++
        const pr = kid(cell, W, 'tcPr'), span = Math.max(1, Number(value(pr && kid(pr, W, 'gridSpan'))) || 1)
        if (span > 1 || (pr && kid(pr, W, 'vMerge'))) add('table-merged-cells', where, 'Merged cells become a rectangular grid with empty continuation cells.')
        if (descendants(cell, W, 'tbl').length) add('table-nested', where, 'Nested tables become text inside their containing cell.')
        for (let n = 1; n < span && count < cols; n++) { const empty = make('cell'); empty.cell = { table: tableId, cols }; push(empty); count++ }
      }
      while (count++ < cols) { const empty = make('cell'); empty.cell = { table: tableId, cols }; push(empty) }
    }
    for (const image of after) push(image)
  }
  let position = 0
  for (const node of kids(body)) {
    const where = 'paragraph ' + ++position
    if (node.ns === W && node.local === 'p') for (const block of paragraph(node, rels, where)) push(block)
    else if (node.ns === W && node.local === 'tbl') table(node, 'table ' + (tables + 1))
    else if (!(node.ns === W && node.local === 'sectPr')) add('unsupported-' + node.local, where, 'An unsupported document-level object was omitted.', 'dropped')
  }
  const findings = report.build()
  if (!doc.body.some(b => b.text || b.image || b.cell || b.notes?.length) && findings.counts.dropped) { const error = new DocxError('unsupported-only', 'This DOCX contains only unsupported content. The current document was not replaced.'); Object.assign(error, { report: findings }); throw error }
  if (!doc.body.length) push(make('para'))
  return { doc, report: findings, stats: { paragraphs: doc.body.filter(b => b.kind !== 'cell' && b.kind !== 'image').length, tables, images, footnotes: Object.keys(doc.footnotes).length } }
}
