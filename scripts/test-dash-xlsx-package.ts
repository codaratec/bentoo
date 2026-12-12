#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Independent Excel producer plus explicit adversarial OPC variants. This rig
// checks preservation and refusal, without reconstructing source objects from
// the application's projected spreadsheet model.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { captureXlsxPackage, applyXlsxPackage, XLSX_PACKAGE_LIMITS } from '../dash/src/xlsx-package.ts'
import { readZip, writeZip } from '../dash/src/zip.ts'

let checks = 0
function ok(value: unknown, label: string) { checks++; assert(value, label) }
const bytes = new Uint8Array(readFileSync(new URL('./fixtures/dash-excel-independent.xlsx', import.meta.url)))
const parts = await readZip(bytes), enc = new TextEncoder(), dec = new TextDecoder()
const text = (map: Map<string, Uint8Array>, name: string) => dec.decode(map.get(name)!)
const variant = async (edit: (map: Map<string, Uint8Array>) => void) => {
  const map = new Map(parts); edit(map)
  return writeZip([...map].map(([name, data]) => ({ name, data })))
}
const put = (map: Map<string, Uint8Array>, name: string, value: string) => map.set(name, enc.encode(value))
const sheet = 'xl/worksheets/sheet1.xml', workbook = 'xl/workbook.xml'
const cell = (xml: string, ref: string) => new RegExp(`<c\\b[^>]*\\br="${ref}"[^>]*(?:/>|>[\\s\\S]*?</c>)`).exec(xml)?.[0]
const valuePatch = [{ part: sheet, cells: [{ ref: 'B2', xml: '<c r="B2"><v>77</v></c>' }] }]
async function refused(run: () => Promise<unknown>, code: string | undefined, label: string) {
  let error: any
  try { await run() } catch (e) { error = e }
  ok(error && (code === undefined || error.code === code), label)
}

const source = await captureXlsxPackage(bytes)
ok(source.extension === 'xlsx' && !source.macroEnabled && source.sheets.length === 2, 'independent producer workbook graph is recognised')
const unchanged = await applyXlsxPackage(source.dataUrl)
ok(Buffer.from(unchanged.bytes).equals(Buffer.from(bytes)) && !unchanged.changedParts.length, 'no-op returns the entire original compressed archive byte-for-byte')
const edited = await applyXlsxPackage(source.dataUrl, { sheets: valuePatch })
const output = await readZip(edited.bytes)
ok(edited.changedParts.length === 2 && edited.changedParts.includes(sheet) && edited.changedParts.includes(workbook), 'a value edit changes only its worksheet and recalculation metadata')
ok(cell(text(output, sheet), 'B2')?.includes('<v>77</v>'), 'the intended original coordinate receives the edit')
ok(/\bs="1"/.test(cell(text(output, sheet), 'B2') ?? ''), 'value edits retain the original style id')
for (const [name, data] of parts) if (name !== sheet && name !== workbook) {
  ok(Buffer.from(output.get(name) ?? []).equals(Buffer.from(data)), `${name}: original object/style/relationship bytes are untouched`)
}
const freshStyles = '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></numFmts><fonts count="1"><font><name val="Calibri"/><sz val="11"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs></styleSheet>'
const styled = await readZip((await applyXlsxPackage(bytes, { stylesXml: freshStyles, sheets: [{ part: sheet, cells: [{ ref: 'Z9', xml: '<c r="Z9" s="1"><v>46000</v></c>', style: 'generated' }] }] })).bytes)
const styleText = text(styled, 'xl/styles.xml'), styledCell = cell(text(styled, sheet), 'Z9') ?? ''
const styleIndex = Number(/\bs="(\d+)"/.exec(styledCell)?.[1])
const xfs = [...(/<cellXfs\b[^>]*>([\s\S]*?)<\/cellXfs>/.exec(styleText)?.[1] ?? '').matchAll(/<xf\b[^>]*?(?:\/>|>[\s\S]*?<\/xf>)/g)]
ok(styleText.includes('numFmtId="165" formatCode="yyyy-mm-dd"') && xfs[styleIndex]?.[0].includes('numFmtId="165"'), 'new custom formats remap collisions instead of replacing the source number format')
ok(text(styled, sheet).includes('ref="A1:Z9"'), 'new cells grow the used range without shrinking original formatted content')
const noCustom = await variant(map => put(map, 'xl/styles.xml', text(map, 'xl/styles.xml').replace(/<numFmts\b[^>]*>[\s\S]*?<\/numFmts>/, '').replace(/numFmtId="164"/g, 'numFmtId="0"')))
const addedCustom = text(await readZip((await applyXlsxPackage(noCustom, { stylesXml: freshStyles, sheets: [{ part: sheet, cells: [{ ref: 'Z9', xml: '<c r="Z9" s="1"><v>46000</v></c>', style: 'generated' }] }] })).bytes), 'xl/styles.xml')
ok(addedCustom.indexOf('<numFmts') < addedCustom.indexOf('<fonts'), 'a new style collection uses the required OOXML ordering')

const extended = await variant(map => put(map, sheet, text(map, sheet).replace(/(<c\b[^>]*\br="B2")/, '$1 fixture="opaque"').replace(/(<c\b[^>]*\br="B2"[^>]*>[\s\S]*?)(<\/c>)/, '$1<extLst><ext uri="fixture"><keep:opaque xmlns:keep="urn:fixture">keep</keep:opaque></ext></extLst>$2')))
const cleared = await readZip((await applyXlsxPackage(extended, { sheets: [{ part: sheet, cells: [{ ref: 'B2', xml: null }] }] })).bytes)
const blank = cell(text(cleared, sheet), 'B2') ?? ''
ok(blank.includes('s="1"') && blank.includes('fixture="opaque"') && blank.includes('keep:opaque') && !/<(?:v|f|is)\b/.test(blank), 'clear contents retains style, opaque attributes and extensions')
const removed = await readZip((await applyXlsxPackage(extended, { sheets: [{ part: sheet, cells: [{ ref: 'B2', xml: null, remove: true }] }] })).bytes)
ok(!cell(text(removed, sheet), 'B2'), 'explicit physical removal is distinct from clearing contents')

const manual = await variant(map => put(map, workbook, text(map, workbook).replace(/<calcPr\b[^>]*\/>/, '<calcPr calcMode="manual" fullCalcOnLoad="1" iterate="1" iterateCount="42" iterateDelta="0.001" fullPrecision="0"/>')))
ok(Buffer.from((await applyXlsxPackage(manual)).bytes).equals(Buffer.from(manual)), 'a no-op keeps an intentionally manual workbook unchanged')
const auto = text(await readZip((await applyXlsxPackage(manual, { sheets: valuePatch })).bytes), workbook)
ok(auto.includes('calcMode="auto"') && auto.includes('forceFullCalc="1"') && auto.includes('fullCalcOnLoad="1"'), 'edited exports request automatic full recalculation, including a manual-mode source')
ok(auto.includes('iterateCount="42"') && auto.includes('iterateDelta="0.001"') && auto.includes('fullPrecision="0"'), 'other calculation options remain intact')

const chained = await variant(map => {
  put(map, 'xl/calcChain.xml', '<calcChain xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><c r="B6" i="1"/></calcChain>')
  put(map, 'xl/_rels/workbook.xml.rels', text(map, 'xl/_rels/workbook.xml.rels').replace('</Relationships>', '<Relationship Id="chain" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain" Target="calcChain.xml"/></Relationships>'))
  put(map, '[Content_Types].xml', text(map, '[Content_Types].xml').replace('</Types>', '<Override PartName="/xl/calcChain.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml"/></Types>'))
})
const chainedParts = await readZip(chained)
const chainedValue = await readZip((await applyXlsxPackage(chained, { sheets: valuePatch })).bytes)
ok(Buffer.from(chainedValue.get('xl/calcChain.xml') ?? []).equals(Buffer.from(chainedParts.get('xl/calcChain.xml')!)), 'ordinary value edits preserve the valid calculation chain byte-for-byte')
const formulaChanged = await readZip((await applyXlsxPackage(chained, { sheets: [{ part: sheet, cells: [{ ref: 'B6', xml: '<c r="B6"><f>SUM(B2:B4)</f><v>60</v></c>' }] }] })).bytes)
ok(!formulaChanged.has('xl/calcChain.xml') && !text(formulaChanged, 'xl/_rels/workbook.xml.rels').includes('/calcChain') && !text(formulaChanged, '[Content_Types].xml').includes('/xl/calcChain.xml'), 'formula edits remove the stale calculation chain and both of its bindings')
const cacheChanged = await readZip((await applyXlsxPackage(chained, { sheets: [{ part: sheet, cells: [{ ref: 'B6', xml: null, preserveFormula: true }] }] })).bytes)
ok(cacheChanged.has('xl/calcChain.xml') && cell(text(cacheChanged, sheet), 'B6')?.includes('STDEV.S(B2:B4)') && !/<v\b/.test(cell(text(cacheChanged, sheet), 'B6') ?? ''), 'cache-only clears retain original formula source and the valid dependency chain')

const renamed = await applyXlsxPackage(bytes, {
  sheets: [{ part: sheet, name: 'Details' }, { part: 'xl/worksheets/sheet2.xml', name: 'AfterRename' }],
  newSheets: [{ part: 'xl/worksheets/fresh.xml', name: 'Fresh', xml: '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><f>Details!A1</f><v>1</v></c></row></sheetData></worksheet>' }],
})
const renameParts = await readZip(renamed.bytes)
ok(text(renameParts, 'xl/worksheets/fresh.xml').includes('<f>Details!A1</f>'), 'fresh formulas already in final sheet names are not renamed a second time')
ok(text(renameParts, workbook).includes("'Details'!$B$2:$B$4"), 'original named references follow the original sheet exactly once')

for (const kind of ['array', 'dataTable']) {
  const grouped = await variant(map => put(map, sheet, text(map, sheet)
    .replace(/<c\b[^>]*\br="B6"[^>]*>[\s\S]*?<\/c>/, `<c r="B6"><f t="${kind}" ref="B6:B7">SUM(B2:B4)</f><v>60</v></c>`)
    .replace('</sheetData>', '<row r="7"><c r="B7"><v>60</v></c></row></sheetData>')))
  await refused(() => applyXlsxPackage(grouped, { sheets: [{ part: sheet, cells: [{ ref: 'B7', xml: '<c r="B7"><v>9</v></c>' }] }] }), 'formula', `${kind}: editing a member with no own formula cannot evade the group guard`)
  const formatted = await readZip((await applyXlsxPackage(grouped, { stylesXml: text(parts, 'xl/styles.xml'), sheets: [{ part: sheet, cells: [{ ref: 'B7', xml: '<c r="B7" s="1"><v>9</v></c>', style: 'generated', styleOnly: true }] }] })).bytes)
  ok(cell(text(formatted, sheet), 'B7')?.includes('<v>60</v>'), `${kind}: changing formatting does not overwrite the array member's cached value`)
}
await refused(() => applyXlsxPackage(bytes, { removeSheets: [sheet] }), 'mapping', 'deleting a referenced source sheet is refused instead of leaving broken named/chart references')
await refused(() => applyXlsxPackage(bytes, { removeSheets: source.sheets.map(s => s.part) }), 'mapping', 'an Excel workbook cannot lose every visible worksheet')

const binary = Uint8Array.from([0, 255, 208, 207, 17, 224, 170, 0, 10, 13, 60, 255])
const macro = await variant(map => {
  map.set('xl/vbaProject.bin', binary)
  map.set('customXml/opaque.bin', binary)
  put(map, '[Content_Types].xml', text(map, '[Content_Types].xml')
    .replace('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml', 'application/vnd.ms-excel.sheet.macroEnabled.main+xml')
    .replace('</Types>', '<Override PartName="/xl/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/><Override PartName="/customXml/opaque.bin" ContentType="application/octet-stream"/></Types>'))
  put(map, 'xl/_rels/workbook.xml.rels', text(map, 'xl/_rels/workbook.xml.rels').replace('</Relationships>', '<Relationship Id="macro" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>'))
})
const macroOutput = await applyXlsxPackage(macro, { sheets: valuePatch })
const macroParts = await readZip(macroOutput.bytes)
ok(macroOutput.extension === 'xlsm' && macroOutput.mime === 'application/vnd.ms-excel.sheet.macroEnabled.12', 'macro-enabled content keeps its correct XLSM extension and MIME')
ok(Buffer.from(macroParts.get('xl/vbaProject.bin')!).equals(Buffer.from(binary)), 'opaque macro project bytes are preserved without interpreting or executing them')
ok(Buffer.from(macroParts.get('customXml/opaque.bin')!).equals(Buffer.from(binary)), 'unknown binary source parts are preserved too')

const prefixed = await variant(map => put(map, 'xl/_rels/workbook.xml.rels', text(map, 'xl/_rels/workbook.xml.rels')
  .replace('<Relationships xmlns=', '<pr:Relationships xmlns:pr=').replace('</Relationships>', '</pr:Relationships>').replace(/<Relationship /g, '<pr:Relationship ')))
ok((await captureXlsxPackage(prefixed)).sheets.length === 2, 'relationship prefixes work without a default namespace')
const wrongNamespace = await readZip(prefixed)
put(wrongNamespace, 'xl/_rels/workbook.xml.rels', text(wrongNamespace, 'xl/_rels/workbook.xml.rels').replace('<pr:Relationship ', '<Relationship '))
const wrongNamespaceBytes = await writeZip([...wrongNamespace].map(([name, data]) => ({ name, data })))
await refused(() => captureXlsxPackage(wrongNamespaceBytes), 'package', 'unqualified relationship children cannot masquerade as package relationships')
const signed = await variant(map => {
  put(map, '_xmlsignatures/sig1.xml', '<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><Object>opaque fixture, not a valid cryptographic signature</Object></Signature>')
  map.set('_xmlsignatures/origin.sigs', new Uint8Array())
  put(map, '_xmlsignatures/_rels/origin.sigs.rels', '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="sig1" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature" Target="sig1.xml"/></Relationships>')
  put(map, '_rels/.rels', text(map, '_rels/.rels').replace('</Relationships>', '<Relationship Id="sigOrigin" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin" Target="_xmlsignatures/origin.sigs"/></Relationships>'))
  put(map, '[Content_Types].xml', text(map, '[Content_Types].xml').replace('</Types>', '<Override PartName="/_xmlsignatures/origin.sigs" ContentType="application/vnd.openxmlformats-package.digital-signature-origin"/><Override PartName="/_xmlsignatures/sig1.xml" ContentType="application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"/></Types>'))
})
const signedNoop = await applyXlsxPackage(signed)
ok(!signedNoop.signaturesInvalidated && Buffer.from(signedNoop.bytes).equals(Buffer.from(signed)), 'no-op does not claim to invalidate an opaque signed package')
ok((await applyXlsxPackage(signed, { sheets: valuePatch })).signaturesInvalidated, 'edited signed packages report that their original signatures are invalidated')
const folders = await variant(map => { map.set('xl/', new Uint8Array()); map.set('xl/media/', new Uint8Array()) })
ok(Buffer.from((await applyXlsxPackage(folders)).bytes).equals(Buffer.from(folders)), 'valid zero-length ZIP folder records survive an exact no-op')
const folderEdit = await applyXlsxPackage(folders, { sheets: valuePatch })
const folderParts = await readZip(folderEdit.bytes)
ok(folderParts.has('xl/') && folderParts.has('xl/media/') && !folderEdit.changedParts.includes('xl/media/'), 'folder container records survive changed exports without becoming document parts')

const duplicate = await variant(map => map.set('XL/styles.xml', map.get('xl/styles.xml')!))
await refused(() => captureXlsxPackage(duplicate), 'package', 'case-equivalent duplicate OPC paths are refused')
const alias = await variant(map => map.set('xl/%73tyles.xml', map.get('xl/styles.xml')!))
await refused(() => captureXlsxPackage(alias), 'package', 'percent-encoded equivalent paths are refused')
await refused(() => captureXlsxPackage(new Uint8Array(XLSX_PACKAGE_LIMITS.archiveBytes + 1)), 'budget', 'oversized source archives are refused before inflation')
const corrupt = bytes.slice(); corrupt[100] ^= 1
await refused(() => captureXlsxPackage(corrupt), undefined, 'corrupted compressed data cannot be silently retained as a valid source')
console.log(`${checks}/${checks} original Excel package checks passed`)
