#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Independent parser regressions. The fixtures contain literal WordprocessingML,
// not output from our DOCX writer, and the real importDocx API reads ZIP bytes.
// DOCX_FIXTURE_SOURCE_ROOT may point at another worktree while importer and
// independent tests are being integrated; CI always uses this checkout.
import { pathToFileURL } from 'node:url'
import { resolve } from 'node:path'
import { makeDocxFixture, declaredSize, paragraph, drawing, EXPECTED, PNG_BASE64, W, R } from './fixtures/type-docx.mjs'
import { readZip, writeZip } from '../kernel/src/convert/zip.ts'
import type { TypeDoc, Block } from '../type/src/model.ts'

const source = process.env.DOCX_FIXTURE_SOURCE_ROOT
  ? pathToFileURL(resolve(process.env.DOCX_FIXTURE_SOURCE_ROOT) + '/').href : new URL('../', import.meta.url).href
const { importDocx } = await import(new URL('convert/src/import-docx.ts', source).href)
const { parseDoc } = await import(new URL('type/src/model.ts', source).href)
let checks = 0, failures = 0, network = 0
function ok(test: unknown, message: string) {
  checks++
  if (!test) failures++
  console.log(`  ${test ? 'ok  ' : 'FAIL'} ${message}`)
}
const enc = new TextEncoder()
const originalFetch = globalThis.fetch
globalThis.fetch = async () => { network++; throw new Error('DOCX parsing must not fetch') }
async function refuse(bytes: Uint8Array, codes: string[], label: string) {
  try { await importDocx(bytes); ok(false, `${label}: rejected`) }
  catch (error) {
    const actual = error as { code?: string; name?: string; message?: string }
    ok(codes.includes(actual.code ?? ''), `${label}: coded refusal (${actual.code ?? actual.name}: ${actual.message})`)
  }
}
function mark(block: Block | undefined, kind: string, text: string, href?: string) {
  return block?.marks?.find((m) => m.t === kind && block.text.slice(m.from, m.to) === text && (href === undefined || m.href === href))
}

try {
  const bytes = await makeDocxFixture()
  const archive = await readZip(bytes)
  ok(archive.has('word/document.xml') && archive.has('word/numbering.xml') && archive.has('word/media/pixel.png'), 'fixture is an actual independently authored DOCX ZIP with numbering and binary media')
  const result = await importDocx(bytes, { name: 'source.docx' })
  const doc = result.doc as TypeDoc
  ok(doc.format === 'bento/type' && doc.version === 1 && !!doc.docId && doc.body.every((b) => typeof b.id === 'string' && b.id) && new Set(doc.body.map((b) => b.id)).size === doc.body.length, 'real parser emits a valid type document with unique block identities')
  ok(doc.title === EXPECTED.title && doc.meta?.author === EXPECTED.author, 'core title and author decode entities and non-ASCII characters')
  ok(doc.page.width === 816 && doc.page.height === 1056 && (doc.page.marginLeft ?? doc.page.marginX) === 96 && (doc.page.marginRight ?? doc.page.marginX) === 120 && doc.page.marginTop === 72 && doc.page.marginBottom === 96, 'page size and asymmetric margins convert twips to CSS pixels')
  ok(doc.body.some((b) => b.kind === 'h2' && b.text === EXPECTED.heading), 'Word Heading2 becomes a semantic type heading')
  const rich = doc.body.find((b) => b.text === EXPECTED.rich)
  ok(!!rich, 'run boundaries, leading spaces, tabs and manual breaks preserve literal text')
  ok(mark(rich, 'b', EXPECTED.bold)?.from === 4 && mark(rich, 'i', EXPECTED.italic)?.from === 9, 'marks use UTF-16 offsets after Chinese and a surrogate-pair emoji')
  const colored = mark(rich, 'font', EXPECTED.bold) as { color?: string } | undefined
  ok(colored?.color?.toUpperCase() === '#123ABC', 'run text color survives as a font mark instead of disappearing')
  ok(!!mark(rich, 'link', EXPECTED.link, EXPECTED.href), 'safe external hyperlink retains its complete decoded target and correct text range')
  const ref = rich?.notes?.[0]
  ok(ref?.at === EXPECTED.rich.length && doc.footnotes[ref!.id] === EXPECTED.note, 'footnote anchors use the plain-text offset and multiline note text is carried')
  ok(Object.keys(doc.footnotes).length === 1 && !Object.values(doc.footnotes).some((t) => t.includes('ignored')), 'separator footnotes never become user notes')
  ok(doc.body.some((b) => b.kind === 'ul' && b.text === '项目一' && (b.level ?? 0) === 0) && doc.body.some((b) => b.kind === 'ol' && b.text === 'nested decimal' && b.level === 1), 'numId resolves through abstractNum and each level uses its own numbering kind')
  const cells = doc.body.filter((b) => b.kind === 'cell')
  ok(cells.map((b) => b.text).join('|') === EXPECTED.cells.join('|') && cells.every((b) => b.cell?.cols === 2 && b.cell.table === cells[0].cell?.table), 'simple tables become row-major cell blocks; multiple cell paragraphs remain one cell with line breaks')
  ok(cells[0]?.cell?.head && cells[1]?.cell?.head && !cells[2]?.cell?.head, 'table header row retains cell header semantics')
  const image = doc.body.find((b) => b.kind === 'image')?.image
  ok(image?.src === `data:image/png;base64,${PNG_BASE64}` && image.alt === '独立 PNG 😀', 'embedded image bytes and alternate text remain self-contained')
  ok(Math.abs((image?.w ?? 0) - 1 / 3) < 1e-6, 'embedded image EMU width becomes a fraction of the actual text measure')
  ok(doc.body.map((b) => b.text).join('\n').includes('before image') && doc.body.map((b) => b.text).join('\n').includes('after image'), 'text adjacent to an inline drawing is not lost')
  const parsed = parseDoc(JSON.stringify(doc))
  ok(parsed.ok && parsed.repaired.length === 0 && parsed.doc.docId === doc.docId, `app model accepts importer output without repair (${parsed.ok ? parsed.repaired.join('; ') : parsed.err})`)
  ok(result.stats.tables === 1 && result.stats.images === 1 && result.stats.footnotes === 1, 'import statistics describe actually imported supported structures')

  for (const options of [{ prefix: 'doc' }, { main: 'documents/custom-main.xml', prefix: 'doc' }]) {
    const alternate = await importDocx(await makeDocxFixture(options))
    ok(alternate.doc.body.some((b: Block) => b.text === EXPECTED.rich) && alternate.doc.body.some((b: Block) => b.kind === 'h2') && Object.keys(alternate.doc.footnotes).length === 1, `namespace prefixes and root officeDocument relationship are resolved (${JSON.stringify(options)})`)
  }

  const lossyBody = paragraph('visible original') +
    `<w:p><w:hyperlink r:id="unsafeLink"><w:r><w:t>unsafe label</w:t></w:r></w:hyperlink>${drawing({ external: true, alt: 'external picture' })}</w:p>` +
    `<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr>${paragraph('merged words')}</w:tc></w:tr></w:tbl>` +
    `<w:altChunk r:id="chunk"/>`
  const lossy = await importDocx(await makeDocxFixture({ body: lossyBody }))
  const text = lossy.doc.body.map((b: Block) => b.text).join('\n')
  ok(['visible original', 'unsafe label', 'merged words'].every((word) => text.includes(word)), 'unsupported-layout and unsafe-link specimens keep their original visible words')
  ok(!lossy.doc.body.some((b: Block) => b.marks?.some((m) => m.t === 'link' && /javascript:/i.test(m.href ?? ''))) && !lossy.doc.body.some((b: Block) => b.image?.src.startsWith('http')), 'unsafe hyperlinks and linked external images are not activated')
  ok(lossy.report.entries.some((e: { code: string }) => e.code === 'image-external-or-missing') && lossy.report.entries.some((e: { code: string }) => e.code === 'link-unsupported'), 'external image and unsafe-link omissions have coded fidelity findings')
  ok(lossy.report.entries.some((e: { code: string; verdict: string }) => /merge|table/.test(e.code) && e.verdict !== 'carried') && lossy.report.entries.some((e: { code: string }) => /alt.?chunk/i.test(e.code)), 'merged-cell approximation and alternate-content omission are explicitly reported')

  const blank = await importDocx(await makeDocxFixture({ body: '<w:p/>' }))
  ok(blank.doc.body.length === 1 && blank.doc.body[0].text === '', 'a legitimate blank Word document becomes one empty editable paragraph')
  await refuse(await makeDocxFixture({ body: '<w:altChunk r:id="chunk"/>' }), ['unsupported-only'], 'unsupported-only body')
  await refuse(new Uint8Array([1, 2, 3]), ['invalid-zip', 'not-docx'], 'non-ZIP bytes')
  await refuse(await writeZip([{ name: 'xl/workbook.xml', data: enc.encode('<workbook/>') }], { store: true }), ['not-docx'], 'other Office ZIP')
  await refuse(await makeDocxFixture({ documentXml: `<!DOCTYPE w:document [<!ENTITY x SYSTEM "https://network.invalid/xxe">]><w:document xmlns:w="${W}"><w:body>${paragraph('&x;')}</w:body></w:document>` }), ['invalid-xml'], 'DOCTYPE and external entity')
  await refuse(await makeDocxFixture({ documentXml: `<w:document xmlns:w="${W}"><w:body><w:p><w:r><w:t>&notDefined;</w:t></w:r></w:p></w:body></w:document>` }), ['invalid-xml'], 'unknown entity')
  await refuse(await makeDocxFixture({ documentXml: `<w:document xmlns:w="${W}"><w:body><w:p></w:body></w:document>` }), ['invalid-xml'], 'mismatched XML')
  await refuse(await makeDocxFixture({ body: '<w:sdt>'.repeat(110) + paragraph('nested') + '</w:sdt>'.repeat(110) }), ['limit'], 'deep XML is bounded before recursive parsing')
  await refuse(declaredSize(bytes, 9 * 1024 * 1024), ['limit'], 'declared per-entry size bomb')
  await refuse(await makeDocxFixture({ extra: [{ name: 'word/document.xml', data: enc.encode(`<w:document xmlns:w="${W}" xmlns:r="${R}"><w:body>${paragraph('duplicate part')}</w:body></w:document>`) }] }), ['invalid-zip', 'not-docx'], 'duplicate package part')
  const corrupt = bytes.slice()
  const index = new TextDecoder().decode(corrupt).indexOf('<w:document')
  if (index < 0) throw new Error('stored XML fixture has no corruption target')
  corrupt[index + 1] ^= 1
  await refuse(corrupt, ['invalid-zip'], 'CRC-corrupted ZIP data')
  ok(network === 0, 'every real import, including hostile external relationships, completed without fetching')
} finally {
  globalThis.fetch = originalFetch
}
console.log(`\nindependent DOCX fixtures: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
