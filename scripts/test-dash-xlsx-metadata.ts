#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Independent source XML deliberately differs from the lossy generated import
// baseline. Assert only the user's new deltas reach it, not normalized defaults.
import assert from 'node:assert/strict'
import { overlayXlsxMetadata, XlsxMetadataError } from '../dash/src/xlsx-metadata.ts'
import { writeZip } from '../dash/src/zip.ts'

const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
const REL = 'http://schemas.openxmlformats.org/package/2006/relationships'
const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const enc = new TextEncoder(), dec = new TextDecoder(), part = 'xl/worksheets/sheet1.xml'
let checks = 0
function ok(value: unknown, label: string) { checks++; assert(value, label) }
async function pkg(sheet: string) {
  const contents: Record<string, string> = {
    '[Content_Types].xml': '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',
    '_rels/.rels': `<Relationships xmlns="${REL}"><Relationship Id="office" Type="${OFFICE}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    'xl/workbook.xml': `<workbook xmlns="${MAIN}" xmlns:r="${OFFICE}"><sheets><sheet name="Renamed" sheetId="1" r:id="sheet"/></sheets></workbook>`,
    'xl/_rels/workbook.xml.rels': `<Relationships xmlns="${REL}"><Relationship Id="sheet" Type="${OFFICE}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`,
    [part]: sheet,
  }
  return writeZip(Object.entries(contents).map(([name, data]) => ({ name, data: enc.encode(data) })))
}
const mapping = { id: 'model-sheet', sourcePart: part, baselinePart: part, currentPart: part, rowOffset: 4, sourceName: 'Original', currentName: 'Renamed' }
const baselineXml = (cols = '<cols><col min="1" max="3" width="10" customWidth="1"/></cols>', pane = '<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>') => `<worksheet xmlns="${MAIN}"><sheetViews><sheetView workbookViewId="0">${pane}</sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/>${cols}<sheetData/></worksheet>`
const opaqueCells = '<s:sheetData><s:row r="5"><s:c r="A5" s="4" cm="2"><s:v>999</s:v><s:extLst><s:ext uri="cell"><e:keep/></s:ext></s:extLst></s:c></s:row></s:sheetData>'
const sourceXml = `<s:worksheet xmlns:s="${MAIN}" xmlns:e="urn:opaque" e:keep="root"><s:sheetViews><s:sheetView workbookViewId="0" zoomScale="85" showGridLines="0" tabSelected="1"><s:pane xSplit="1" ySplit="4" topLeftCell="B5" activePane="bottomRight" state="frozen" e:keep="pane"/><s:selection pane="bottomRight" activeCell="D8" sqref="D8" e:keep="selection"/></s:sheetView></s:sheetViews><s:sheetFormatPr defaultRowHeight="15"/><s:cols e:keep="cols"><s:col min="1" max="3" width="11" style="4" hidden="1" outlineLevel="2"/><e:col min="2" max="2" width="99"/></s:cols>${opaqueCells}<s:extLst><s:ext uri="worksheet"><e:keep/></s:ext></s:extLst></s:worksheet>`
const source = await pkg(sourceXml), baseline = await pkg(baselineXml())
const generated = await pkg(baselineXml('<cols><col min="1" max="1" width="10"/><col min="2" max="2" width="20"/><col min="3" max="3" width="10"/></cols>', '<pane ySplit="3" topLeftCell="A4" activePane="bottomLeft" state="frozen"/>'))
const apply = (source: Uint8Array, baseline: Uint8Array, generated: Uint8Array, mappings = [mapping]) => overlayXlsxMetadata({ source, baseline, generated, mappings })
const patched = await apply(source, baseline, generated), output = dec.decode(patched.parts[0]?.data)
ok(patched.parts.length === 1 && patched.parts[0].name === part, 'only changed worksheet is returned')
ok(output.includes(opaqueCells), 'already-patched cell data and opaque cell extensions remain byte-for-byte')
ok(output.includes('e:keep="root"') && output.includes('<e:col min="2" max="2" width="99"/>') && output.includes('uri="worksheet"'), 'foreign namespace elements and source extensions survive')
for (const [col, width] of [[1, 11], [2, 20], [3, 11]]) {
  const definition = new RegExp(`<s:col min="${col}" max="${col}"[^>]*>`).exec(output)?.[0] ?? ''
  ok(definition.includes(`width="${width}"`) && definition.includes('style="4"') && definition.includes('hidden="1"') && definition.includes('outlineLevel="2"'), `column ${col} keeps source attributes; only changed width is overlaid`)
}
ok(output.includes('xSplit="1" ySplit="6" topLeftCell="B7" activePane="bottomRight"'), 'freeze changes map source row offset and retain an unchanged source X split')
ok(output.includes('zoomScale="85" showGridLines="0" tabSelected="1"') && output.includes('e:keep="pane"'), 'freeze changes preserve view and pane opaque attributes')
ok(output.includes('activeCell="D8" sqref="D8" e:keep="selection"'), 'freeze changes preserve selection anchor and extensions')
ok((await apply(source, baseline, baseline)).parts.length === 0, 'unchanged model never normalizes original metadata')
ok(Buffer.from(source).equals(Buffer.from(await pkg(sourceXml))), 'source archive is never mutated')

const noCols = await pkg(sourceXml.replace(/<s:cols[\s\S]*?<\/s:cols>/, ''))
const inserted = dec.decode((await apply(noCols, baseline, generated)).parts[0].data)
ok(inserted.indexOf('<s:cols>') > inserted.indexOf('<s:sheetFormatPr') && inserted.indexOf('<s:cols>') < inserted.indexOf('<s:sheetData>'), 'new column metadata is inserted in schema order')
ok(inserted.includes('<s:col min="2" max="2" width="20" customWidth="1"/>'), 'only newly changed width is added to a source without columns')
const selfCols = await pkg(sourceXml.replace(/<s:cols[\s\S]*?<\/s:cols>/, '<s:cols e:keep="empty"/>'))
ok(dec.decode((await apply(selfCols, baseline, generated)).parts[0].data).includes('<s:cols e:keep="empty"><s:col'), 'self-closing original cols expands without losing attributes')
const noViews = await pkg(sourceXml.replace(/<s:sheetViews>[\s\S]*?<\/s:sheetViews>/, ''))
ok(dec.decode((await apply(noViews, baseline, generated)).parts[0].data).includes('ySplit="6"'), 'a source without views receives a correctly mapped frozen pane')
const unfreeze = await pkg(baselineXml(undefined, ''))
const plainPaneSource = await pkg(sourceXml.replace(' e:keep="pane"', ''))
const unfrozen = dec.decode((await apply(plainPaneSource, baseline, unfreeze)).parts[0].data)
ok(!unfrozen.includes('<s:pane') && /<s:selection\s+activeCell="D8"/.test(unfrozen) && !/<s:selection[^>]*\bpane=/.test(unfrozen), 'unfreeze removes pane reference while retaining original selection')

async function refused(run: () => Promise<unknown>, code: string, label: string) {
  let error: unknown
  try { await run() } catch (e) { error = e }
  ok(error instanceof XlsxMetadataError && error.code === code, label)
}
await refused(() => apply(source, baseline, generated, [mapping, mapping]), 'mapping', 'ambiguous duplicate worksheet mapping refuses')
await refused(() => apply(source, baseline, generated, [{ ...mapping, rowOffset: 0.5 }]), 'mapping', 'fractional row offset refuses')
await refused(() => apply(source, baseline, unfreeze), 'views', 'removing a pane refuses opaque pane metadata')
await refused(async () => apply(await pkg(sourceXml.replace('max="3" width="11"', 'max="3" width="11"').replace('<e:col', '<s:col min="2" max="2" width="9"/><e:col')), baseline, generated), 'columns', 'overlapping source column ranges refuse')
await refused(async () => apply(await pkg(sourceXml.replace('min="1" max="3" width="11"', 'min="1.5" max="3" width="11"')), baseline, generated), 'columns', 'fractional original column ranges refuse')
await refused(async () => apply(source, baseline, await pkg(baselineXml('<cols><col min="1" max="3" width="256"/></cols>'))), 'columns', 'out-of-bounds generated width refuses')
await refused(async () => apply(await pkg(sourceXml.replace('</s:sheetView>', '<s:selection pane="topLeft"/></s:sheetView>')), baseline, generated), 'views', 'ambiguous multi-selection pane changes refuse')
await refused(async () => apply(await pkg(sourceXml.replace('</s:sheetViews>', '<s:sheetView workbookViewId="0"/></s:sheetViews>')), baseline, generated), 'views', 'duplicate original view identities refuse')
await refused(async () => apply(await pkg(sourceXml.replace('state="frozen"', 'state="split"')), baseline, generated), 'views', 'pixel split panes are not coerced to frozen rows')
console.log(`${checks}/${checks} source-preserving Excel metadata checks passed`)
