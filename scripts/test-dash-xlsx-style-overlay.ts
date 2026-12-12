#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// A modeled style edit must not reconstruct the rest of an imported Excel xf.
// Begin with an independent openpyxl workbook, not our generated writer.
import { readFileSync } from 'node:fs'
import { applyXlsxPackage, xlsxXmlTools as x } from '../dash/src/xlsx-package.ts'
import { readZip, writeZip } from '../dash/src/zip.ts'

const M = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
const P = 'xl/worksheets/sheet1.xml', S = 'xl/styles.xml'
const decode = new TextDecoder(), encode = new TextEncoder()
const input = new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
const independent = await readZip(input)
let checks = 0, failures = 0
function ok(value: unknown, message: string) {
  checks++; if (!value) failures++
  console.log(`  ${value ? 'ok  ' : 'FAIL'} ${message}`)
}
type Paint = { bold?: boolean; italic?: boolean; underline?: boolean; color?: string; bg?: string; border?: string; borderColor?: string; borderStyle?: string; align?: string; wrap?: boolean; format?: string }
const base: Paint = { bold: true, color: 'FF123ABC', bg: 'FFDBF2D0', format: '"USD "#,##0.0000' }
const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;')
function generated(p: Paint): string {
  const edge = (name: string) => `<${name}${p.border?.includes(name[0]) ? ` style="${p.borderStyle ?? 'thin'}">${p.borderColor ? `<color rgb="${p.borderColor}"/>` : ''}</${name}>` : '/>'}`
  return `<styleSheet xmlns="${M}">${p.format ? `<numFmts count="1"><numFmt numFmtId="164" formatCode="${esc(p.format)}"/></numFmts>` : ''}` +
    `<fonts count="1"><font>${p.bold ? '<b/>' : ''}${p.italic ? '<i/>' : ''}${p.underline ? '<u/>' : ''}${p.color ? `<color rgb="${p.color}"/>` : ''}<sz val="11"/><name val="Calibri"/></font></fonts>` +
    `<fills count="1"><fill><patternFill patternType="${p.bg ? 'solid' : 'none'}">${p.bg ? `<fgColor rgb="${p.bg}"/><bgColor indexed="64"/>` : ''}</patternFill></fill></fills>` +
    `<borders count="1"><border>${['left', 'right', 'top', 'bottom'].map(edge).join('')}<diagonal/></border></borders>` +
    '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>' +
    `<cellXfs count="1"><xf fontId="0" fillId="0" borderId="0" numFmtId="${p.format ? 164 : 0}" xfId="0">` +
    `${p.align || p.wrap ? `<alignment${p.align ? ` horizontal="${p.align}"` : ''}${p.wrap ? ' wrapText="1"' : ''}/>` : ''}</xf></cellXfs></styleSheet>`
}
async function edited(source: Uint8Array, before: Paint, after: Paint, ref = 'B2') {
  return applyXlsxPackage(source, { baselineStylesXml: generated(before), stylesXml: generated(after),
    sheets: [{ part: P, cells: [{ ref, xml: `<c r="${ref}" s="0"/>`, style: 'generated', beforeStyle: 0, styleOnly: true }] }] })
}
function items(text: string, name: string) { return x.child(x.xml(text), name)?.children ?? [] }
function style(text: string, worksheet: string, ref = 'B2') {
  const cell = x.child(x.xml(worksheet), 'sheetData')!.children.flatMap(r => r.children).find(c => x.attr(c, 'r') === ref)!
  const xf = items(text, 'cellXfs')[Number(x.attr(cell, 's') ?? 0)]
  return {
    xf, cell,
    font: items(text, 'fonts')[Number(x.attr(xf, 'fontId') ?? 0)],
    fill: items(text, 'fills')[Number(x.attr(xf, 'fillId') ?? 0)],
    border: items(text, 'borders')[Number(x.attr(xf, 'borderId') ?? 0)],
  }
}
const raw = (text: string, node: ReturnType<typeof x.xml> | undefined) => node ? x.raw(text, node) : ''
async function inspect(bytes: Uint8Array) {
  const parts = await readZip(bytes), text = decode.decode(parts.get(S)!), worksheet = decode.decode(parts.get(P)!)
  return { parts, text, worksheet, ...style(text, worksheet) }
}

const originalCopy = input.slice()
const simple = await inspect((await edited(input, base, { ...base, bold: false })).bytes)
ok(!x.child(simple.font, 'b') && x.attr(x.child(simple.font, 'sz')!, 'val') === '13', 'canceling bold retains the independent source font size 13')
ok(x.attr(x.child(simple.font, 'name')!, 'val') === 'Calibri' && x.attr(x.child(simple.font, 'color')!, 'rgb') === 'FF123ABC', 'canceling bold keeps the original font family and color')
ok(raw(simple.text, x.child(simple.xf, 'alignment')) === '<alignment horizontal="right" wrapText="1"/>', 'a font edit preserves source alignment and wrapping absent from the model baseline')
ok(Buffer.from(input).equals(Buffer.from(originalCopy)), 'style overlay never mutates the original ZIP input')
for (const [name, bytes] of independent) if (![P, S, 'xl/workbook.xml'].includes(name)) {
  ok(Buffer.from(simple.parts.get(name)!).equals(Buffer.from(bytes)), `font edit keeps untouched package part ${name} byte exact`)
}

// Opaque source properties are deliberately richer than the modeled projection.
// Their raw XML must remain, including foreign namespaces inside cloned styles.
const sourceStyles = decode.decode(independent.get(S)!)
let richStyles = sourceStyles.replace('<styleSheet ', '<styleSheet xmlns:probe="urn:bentoo:style-test" ')
richStyles = richStyles.replace('<font><name val="Calibri"/><b val="1"/>', '<font probe:font="keep"><name val="Calibri"/><charset val="134"/><b val="1"/>')
richStyles = richStyles.replace('<sz val="13"/></font>', '<sz val="13"/><scheme val="minor"/><extLst><ext uri="font"><probe:fontExt keep="1"/></ext></extLst></font>')
richStyles = richStyles.replace('<patternFill patternType="solid">', '<patternFill patternType="solid" probe:pattern="keep">').replace('<fgColor rgb="FFDBF2D0"/>', '<fgColor rgb="FFDBF2D0"/><bgColor indexed="22"/>')
richStyles = richStyles.replace('<border><left/><right/><top/><bottom/><diagonal/></border>', '<border diagonalUp="1" probe:border="keep"><left style="double" probe:left="keep"><color theme="3" tint="0.2"/></left><right style="thin"><color rgb="FF111111"/></right><top/><bottom/><diagonal style="medium"><color indexed="4"/></diagonal><vertical style="hair"/><extLst><ext uri="border"><probe:borderExt/></ext></extLst></border>')
richStyles = richStyles.replace('applyAlignment="1" pivotButton="0" quotePrefix="0"', 'applyAlignment="1" applyProtection="1" pivotButton="1" quotePrefix="1" probe:xf="keep"')
richStyles = richStyles.replace('<alignment horizontal="right" wrapText="1"/>', '<alignment horizontal="right" wrapText="1" vertical="top" textRotation="30" indent="2" shrinkToFit="1" probe:alignment="keep"/><protection locked="0" hidden="1"/><extLst><ext uri="xf"><probe:xfExt keep="1"/></ext></extLst>')
async function packageWith(styles: string, worksheet?: string) {
  const entries = new Map(independent); entries.set(S, encode.encode(styles))
  if (worksheet) entries.set(P, encode.encode(worksheet))
  return writeZip([...entries].map(([name, data]) => ({ name, data })))
}
const rich = await packageWith(richStyles)
const projected: Paint = { ...base, border: 'lr', borderColor: 'FF111111' }
const originalStyle = style(richStyles, decode.decode(independent.get(P)!))
const fontCase = await inspect((await edited(rich, projected, { ...projected, bold: false })).bytes)
ok(fontCase.text.includes('<probe:fontExt keep="1"/>') && raw(fontCase.text, fontCase.font).includes('probe:font="keep"'), 'cloned font keeps unknown root attributes and foreign extension element names')
ok(raw(fontCase.text, fontCase.fill) === raw(richStyles, originalStyle.fill) && raw(fontCase.text, fontCase.border) === raw(richStyles, originalStyle.border), 'bold-only edit leaves complete patterned-fill and heterogeneous-border records untouched')
ok(raw(fontCase.text, x.child(fontCase.xf, 'protection')) === '<protection locked="0" hidden="1"/>' && raw(fontCase.text, fontCase.xf).includes('<probe:xfExt keep="1"/>'), 'xf protection and foreign extension payload survive a font edit')
ok(x.attr(fontCase.xf, 'probe:xf') === 'keep' && x.attr(fontCase.xf, 'pivotButton') === '1' && x.attr(fontCase.xf, 'quotePrefix') === '1', 'unknown and unmodeled xf attributes survive a font edit')

for (const change of [{ italic: true }, { underline: true }, { color: 'FFABCDEF' }, { bg: 'FF112233' }, { align: 'center' }, { format: '0.0%' }] as Paint[]) {
  const output = await inspect((await edited(rich, projected, { ...projected, ...change })).bytes)
  ok(x.attr(x.child(output.font, 'sz')!, 'val') === '13' && raw(output.text, output.xf).includes('<probe:xfExt keep="1"/>'), `${Object.keys(change)[0]} edit keeps size and opaque xf payload`)
  if (change.italic) ok(!!x.child(output.font, 'i'), 'italic is applied without rebuilding font name, charset or scheme')
  if (change.underline) ok(!!x.child(output.font, 'u'), 'underline is applied without replacing other font properties')
  if (change.color) ok(x.attr(x.child(output.font, 'color')!, 'rgb') === change.color, 'only the requested font color changes')
  if (change.bg) {
    const pattern = x.child(output.fill, 'patternFill')!
    ok(x.attr(x.child(pattern, 'fgColor')!, 'rgb') === change.bg && x.attr(x.child(pattern, 'bgColor')!, 'indexed') === '22' && x.attr(pattern, 'probe:pattern') === 'keep', 'fill foreground changes while its unmodeled background and attributes remain')
  }
  if (change.align) {
    const alignment = x.child(output.xf, 'alignment')!
    ok(x.attr(alignment, 'horizontal') === 'center' && x.attr(alignment, 'vertical') === 'top' && x.attr(alignment, 'textRotation') === '30' && x.attr(alignment, 'wrapText') === '1', 'horizontal alignment changes while rotation, vertical alignment and wrapping remain')
  }
  if (change.format) {
    const format = items(output.text, 'numFmts').find(n => x.attr(n, 'numFmtId') === x.attr(output.xf, 'numFmtId'))!
    ok(x.attr(format, 'formatCode') === '0.0%' && raw(output.text, output.font) === raw(richStyles, originalStyle.font), 'number format changes while the complete original font remains')
  }
}
const border = await inspect((await edited(rich, projected, { ...projected, borderColor: 'FFABCDEF' })).bytes)
ok(x.attr(x.child(border.border, 'left')!, 'style') === 'double' && x.attr(x.child(x.child(border.border, 'left')!, 'color')!, 'rgb') === 'FFABCDEF', 'border color change preserves original double edge width/style')
ok(raw(border.text, x.child(border.border, 'diagonal')) === raw(richStyles, x.child(originalStyle.border, 'diagonal')) && raw(border.text, border.border).includes('<probe:borderExt/>'), 'border color change retains diagonal/vertical edges and opaque extensions')
const borderStyle = await inspect((await edited(rich, projected, { ...projected, borderStyle: 'dashed' })).bytes)
ok(x.attr(x.child(borderStyle.border, 'left')!, 'style') === 'dashed' && x.attr(x.child(x.child(borderStyle.border, 'left')!, 'color')!, 'theme') === '3', 'changing border style keeps source theme color and tint')
const wrap = await inspect((await edited(rich, { ...projected, wrap: true }, { ...projected, wrap: false })).bytes)
ok(x.attr(x.child(wrap.xf, 'alignment')!, 'wrapText') === '0' && x.attr(x.child(wrap.xf, 'alignment')!, 'textRotation') === '30', 'turning off wrapping retains other source alignment attributes')

const gradientStyles = richStyles.replace(/<patternFill patternType="solid"[\s\S]*?<\/patternFill>/, '<gradientFill degree="45"><stop position="0"><color theme="1"/></stop><stop position="1"><color rgb="FFFF0000"/></stop></gradientFill>')
const gradientSource = await packageWith(gradientStyles)
const noBg = { ...projected, bg: undefined }
const untouchedGradient = await inspect((await edited(gradientSource, noBg, { ...noBg, bold: false })).bytes)
ok(raw(untouchedGradient.text, untouchedGradient.fill).includes('<gradientFill degree="45">'), 'bold-only edit preserves an unsupported original gradient')
const solid = await inspect((await edited(gradientSource, noBg, { ...noBg, bg: 'FF334455' })).bytes)
ok(!x.child(solid.fill, 'gradientFill') && !!x.child(solid.fill, 'patternFill'), 'explicit background change replaces the incompatible gradient with one solid pattern fill')
const themeSource = await packageWith(richStyles.replace('<color rgb="FF123ABC"/>', '<color theme="2" tint="0.25"/>'))
const noColor = { ...projected, color: undefined }
const themeFont = await inspect((await edited(themeSource, noColor, { ...noColor, bold: false })).bytes)
ok(raw(themeFont.text, themeFont.font).includes('<color theme="2" tint="0.25"/>'), 'bold-only edit preserves original theme color and tint')
const rgbFont = await inspect((await edited(themeSource, noColor, { ...noColor, color: 'FF112233' })).bytes)
ok(raw(rgbFont.text, x.child(rgbFont.font, 'color')) === '<color rgb="FF112233"/>', 'explicit RGB change removes conflicting theme and tint attributes')

for (const inherited of ['row', 'column']) {
  let worksheet = decode.decode(independent.get(P)!).replace('<c r="B2" s="1"', '<c r="B2"')
  worksheet = inherited === 'row' ? worksheet.replace('<row r="2">', '<row r="2" s="1" customFormat="1">')
    : worksheet.replace('</cols>', '<col min="2" max="2" style="1"/></cols>')
  const result = await inspect((await edited(await packageWith(richStyles, worksheet), projected, { ...projected, bold: false })).bytes)
  ok(!x.child(result.font, 'b') && x.attr(x.child(result.font, 'sz')!, 'val') === '13', `${inherited}-inherited source style keeps font size when the cell has no explicit s index`)
}
const prefixedStyles = richStyles.replace(/<(\/?)([A-Za-z_][\w.-]*)(?=[\s/>])/g, '<$1s:$2')
  .replace(`xmlns="${M}"`, `xmlns:s="${M}"`)
const prefixed = await inspect((await edited(await packageWith(prefixedStyles), projected, { ...projected, italic: true })).bytes)
ok(x.child(prefixed.font, 'i')?.name === 's:i' && raw(prefixed.text, prefixed.font).includes('<probe:fontExt keep="1"/>'), 'prefixed source styles retain their namespaces and foreign extension names')
const newCell = await inspect((await applyXlsxPackage(input, { baselineStylesXml: generated(base), stylesXml: generated({ ...base, bold: false }),
  sheets: [{ part: P, cells: [{ ref: 'Z9', xml: '<c r="Z9" s="0"><v>99</v></c>', style: 'generated', beforeStyle: 0 }] }],
  newSheets: [{ part: 'xl/worksheets/new-style.xml', name: 'Fresh', xml: `<worksheet xmlns="${M}"><sheetData><row r="1"><c r="A1" s="0"><v>8</v></c></row></sheetData></worksheet>` }],
})).bytes)
const added = style(newCell.text, newCell.worksheet, 'Z9')
const newSheet = style(newCell.text, decode.decode(newCell.parts.get('xl/worksheets/new-style.xml')!), 'A1')
ok(x.attr(x.child(added.font, 'sz')!, 'val') === '11' && !x.child(added.font, 'b'), 'a completely new cell uses its complete generated style, without inheriting an unrelated source font')
ok(x.attr(x.child(newSheet.font, 'sz')!, 'val') === '11' && !x.child(newSheet.font, 'b'), 'new worksheet cells retain complete generated-style mapping')
try {
  await applyXlsxPackage(input, { stylesXml: generated({ ...base, bold: false }), sheets: [{ part: P, cells: [{ ref: 'B2', xml: '<c r="B2" s="0"/>', style: 'generated', beforeStyle: 0 }] }] })
  ok(false, 'a missing style baseline refuses rather than guessing source changes')
} catch (error) { ok(error instanceof Error && error.message.includes('baseline'), 'a missing style baseline refuses rather than guessing source changes') }

console.log(`\ndash Excel style overlay: ${checks - failures}/${checks} passed`)
if (failures) process.exitCode = 1
