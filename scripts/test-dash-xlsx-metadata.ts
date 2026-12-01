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
async function pkg(sheet: string, overrides: Record<string, string> = {}) {
  const contents: Record<string, string> = {
    '[Content_Types].xml': '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',
    '_rels/.rels': `<Relationships xmlns="${REL}"><Relationship Id="office" Type="${OFFICE}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    'xl/workbook.xml': `<workbook xmlns="${MAIN}" xmlns:r="${OFFICE}"><sheets><sheet name="Renamed" sheetId="1" r:id="sheet"/></sheets></workbook>`,
    'xl/_rels/workbook.xml.rels': `<Relationships xmlns="${REL}"><Relationship Id="sheet" Type="${OFFICE}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`,
    [part]: sheet,
  }
  Object.assign(contents, overrides)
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
await refused(async () => apply(await pkg(sourceXml.replace('</s:sheetView>', '<s:selection pane="bottomRight" activeCell="E9" sqref="E9"/></s:sheetView>')), baseline, generated), 'views', 'duplicate selection records for the same pane refuse')
await refused(async () => apply(await pkg(sourceXml.replace('</s:sheetViews>', '<s:sheetView workbookViewId="0"/></s:sheetViews>')), baseline, generated), 'views', 'duplicate original view identities refuse')
await refused(async () => apply(await pkg(sourceXml.replace('state="frozen"', 'state="split"')), baseline, generated), 'views', 'pixel split panes are not coerced to frozen rows')
const validated = (sheet: string, rules: string, prefix = '') => sheet.replace(`<${prefix}sheetData`, `<${prefix}sheetData`).replace(`</${prefix}worksheet>`, `<${prefix}dataValidations count="1"${prefix ? ' e:keep="validation-container"' : ''}>${rules}</${prefix}dataValidations></${prefix}worksheet>`)
const rule = (low: number, high = 9) => `<dataValidation type="decimal" operator="between" allowBlank="1" error="Keep this message" sqref="A2:A4"><formula1>${low}</formula1><formula2>${high}</formula2></dataValidation>`
const sourceRule = '<s:dataValidation type="whole" operator="between" allowBlank="0" error="Original opaque message" promptTitle="Source prompt" sqref="A5:A1048576" e:keep="validation"><s:formula1>1</s:formula1><s:formula2>9</s:formula2><s:extLst><e:keep/></s:extLst></s:dataValidation>'
const validationSource = await pkg(validated(sourceXml, sourceRule, 's:'))
const validationBase = await pkg(validated(baselineXml(), rule(1)))
const validationNext = await pkg(validated(baselineXml(), rule(5)))
const validationOutput = dec.decode((await apply(validationSource, validationBase, validationNext)).parts[0].data)
ok(validationOutput.includes('<s:formula1>5</s:formula1>') && validationOutput.includes('<s:formula2>9</s:formula2>'), 'only changed validation bound is updated')
ok(validationOutput.includes('type="whole"') && validationOutput.includes('allowBlank="0"') && validationOutput.includes('error="Original opaque message"'), 'validation defaults coerced by import are not false edits')
ok(validationOutput.includes('sqref="A5:A1048576"') && validationOutput.includes('promptTitle="Source prompt"') && validationOutput.includes('e:keep="validation"') && validationOutput.includes('<s:extLst><e:keep/></s:extLst>'), 'validation source range, prompts and opaque extensions survive')
ok(validationOutput.includes(opaqueCells), 'validation overlay retains already-patched cell XML')
const singleBoundSource = await pkg(validated(sourceXml, sourceRule.replace('operator="between"', 'operator="greaterThanOrEqual"').replace('<s:formula2>9</s:formula2>', ''), 's:'))
const singleBoundBase = await pkg(validated(baselineXml(), rule(1).replace('operator="between"', 'operator="greaterThanOrEqual"').replace('<formula2>9</formula2>', '')))
const secondBound = dec.decode((await apply(singleBoundSource, singleBoundBase, validationNext)).parts[0].data)
const changedRule = /<s:dataValidation [\s\S]*?<\/s:dataValidation>/.exec(secondBound)?.[0] ?? ''
ok(changedRule.includes('<s:formula2>9</s:formula2>') && changedRule.indexOf('<s:formula2>') < changedRule.indexOf('<s:extLst>'), 'adding a second bound retains schema order before original extension metadata')
const customRule = '<dataValidation type="custom" sqref="B2:B4"><formula1>A2&gt;0</formula1></dataValidation>'
const added = dec.decode((await apply(source, baseline, await pkg(validated(baselineXml(), customRule)))).parts[0].data)
ok(added.includes('sqref="B5:B7"') && added.includes('<s:formula1>A5&gt;0</s:formula1>'), 'new custom rule maps both scope and local formula into source coordinates')
await refused(async () => apply(await pkg(validated(sourceXml, sourceRule.replace('A5:A1048576', 'A5:B1048576'), 's:')), validationBase, validationNext), 'validation', 'editing one column refuses a source rule shared across modeled columns')
await refused(() => apply(validationSource, validationBase, baseline), 'validation', 'removal refuses opaque validation extensions')
const simpleSourceRule = sourceRule.replace(' e:keep="validation"', '').replace('<s:extLst><e:keep/></s:extLst>', '')
const removed = dec.decode((await apply(await pkg(validated(sourceXml, simpleSourceRule, 's:')), validationBase, baseline)).parts[0].data)
ok(!removed.includes('<s:dataValidation ') && removed.includes('count="0"'), 'removing a simple rule retains its container and updates count')
const dateRule = (n: number) => `<dataValidation type="date" sqref="A2:A4"><formula1>${n}</formula1></dataValidation>`
const dateSourceXml = sourceXml.replace('</s:worksheet>', '<s:dataValidations count="1"><s:dataValidation type="date" sqref="A5:A7"><s:formula1>43830</s:formula1></s:dataValidation></s:dataValidations></s:worksheet>')
const dateWb = `<workbook xmlns="${MAIN}" xmlns:r="${OFFICE}"><workbookPr date1904="1"/><sheets><sheet name="Renamed" sheetId="1" r:id="sheet"/></sheets></workbook>`
const dated = dec.decode((await apply(await pkg(dateSourceXml, { 'xl/workbook.xml': dateWb }), await pkg(validated(baselineXml(), dateRule(45292))), await pkg(validated(baselineXml(), dateRule(45658))))).parts[0].data)
ok(dated.includes('<s:formula1>44196</s:formula1>'), 'changed date-validation bounds adopt original 1904 epoch')

const wb = (names: string) => `<workbook xmlns="${MAIN}" xmlns:r="${OFFICE}"><sheets><sheet name="Renamed" sheetId="1" r:id="sheet"/></sheets>${names}<calcPr calcMode="auto"/></workbook>`
const sourceNames = '<definedNames fixture="opaque"><definedName name="Rate" hidden="1" customMenu="keep">0.2</definedName><definedName name="Area" comment="Original note">Renamed!$A$5:$A$7</definedName><definedName name="_xlnm.Print_Area" localSheetId="0">Renamed!$A$1:$D$50</definedName><definedName name="Unsupported">OFFSET(Renamed!A1,0,0,3,1)</definedName></definedNames>'
const baseNames = '<definedNames><definedName name="Rate">0.2</definedName><definedName name="Area">Original!$A$2:$A$4</definedName></definedNames>'
const nextNames = '<definedNames><definedName name="Rate">0.3</definedName><definedName name="Area">Renamed!$B$2:$B$4</definedName><definedName name="Greeting" comment="emoji 😀">&quot;hello 中文&quot;</definedName></definedNames>'
const namesSource = await pkg(sourceXml, { 'xl/workbook.xml': wb(sourceNames) }), namesBase = await pkg(baselineXml(), { 'xl/workbook.xml': wb(baseNames) }), namesNext = await pkg(baselineXml(), { 'xl/workbook.xml': wb(nextNames) })
const namesResult = await apply(namesSource, namesBase, namesNext), namesOutput = dec.decode(namesResult.parts.find(p => p.name === 'xl/workbook.xml')?.data)
ok(namesResult.parts.length === 1 && namesOutput.includes('<definedName name="Rate" hidden="1" customMenu="keep">0.3</definedName>'), 'constant name edits retain original hidden and opaque attributes')
ok(namesOutput.includes('<definedName name="Area" comment="Original note">Renamed!$B$5:$B$7</definedName>'), 'changed name references map row offsets once and preserve unchanged source comment')
ok(namesOutput.includes('<definedName name="_xlnm.Print_Area" localSheetId="0">Renamed!$A$1:$D$50</definedName>') && namesOutput.includes('OFFSET(Renamed!A1,0,0,3,1)'), 'scoped print names and unsupported formulas remain exact')
ok(namesOutput.includes('name="Greeting" comment="emoji 😀"') && namesOutput.includes('&quot;hello 中文&quot;'), 'new Unicode text constants and comments are escaped correctly')
const scopedSource = await pkg(sourceXml, { 'xl/workbook.xml': wb(sourceNames.replace('name="Rate" hidden=', 'name="Rate" localSheetId="0" hidden=')) })
await refused(() => apply(scopedSource, namesBase, namesNext), 'names', 'a modeled global edit cannot overwrite an original local name')
const collisionNext = await pkg(baselineXml(), { 'xl/workbook.xml': wb(baseNames.replace('</definedNames>', '<definedName name="Unsupported">3</definedName></definedNames>')) })
await refused(() => apply(namesSource, namesBase, collisionNext), 'names', 'a new model name cannot overwrite an unsupported original definition')
const withoutRate = await pkg(baselineXml(), { 'xl/workbook.xml': wb(baseNames.replace('<definedName name="Rate">0.2</definedName>', '')) })
const nameRemoved = dec.decode((await apply(namesSource, namesBase, withoutRate)).parts.find(p => p.name === 'xl/workbook.xml')?.data)
ok(!nameRemoved.includes('name="Rate"') && nameRemoved.includes('name="Unsupported"'), 'removing a known name preserves unrelated unknown names')
const tableXml = (last = 7) => `<table xmlns="${MAIN}" id="1" name="SourceTable" displayName="SourceTable" ref="A4:C${last}" headerRowCount="1" totalsRowCount="1"><tableColumns count="3"><tableColumn id="1" name="Name"/><tableColumn id="2" name="Amount" totalsRowFunction="sum"/><tableColumn id="3" name="Other"/></tableColumns></table>`
async function withTable(sheet: string, table = tableXml(), overrides: Record<string, string> = {}) {
  const prefix = sheet.startsWith('<s:') ? 's:' : ''
  const value = sheet.replace(`</${prefix}worksheet>`, `<${prefix}tableParts count="1"><${prefix}tablePart xmlns:r="${OFFICE}" r:id="table"/></${prefix}tableParts></${prefix}worksheet>`)
  return pkg(value, {
    'xl/worksheets/_rels/sheet1.xml.rels': `<Relationships xmlns="${REL}"><Relationship Id="table" Type="${OFFICE}/table" Target="../tables/source.xml"/></Relationships>`,
    'xl/tables/source.xml': table,
    ...overrides,
  })
}
const tableSource = await withTable(sourceXml), tableBase = await withTable(baselineXml())
ok((await apply(tableSource, tableBase, tableBase)).parts.length === 0, 'unchanged generated tables retain original table metadata')
await refused(async () => apply(tableSource, tableBase, await withTable(baselineXml(), tableXml(8))), 'table', 'unimplemented totals/table range changes refuse instead of silently keeping stale metadata')
const headed = (name: string) => baselineXml().replace('<sheetData/>', `<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>${name}</t></is></c></row></sheetData>`)
const headerResult = await apply(tableSource, await pkg(headed('Name')), await pkg(headed('Renamed header')))
ok(dec.decode(headerResult.parts.find(p => p.name === 'xl/tables/source.xml')?.data).includes('name="Renamed header"'), 'proven table header edits update original tableColumn names')
const a1Source = await withTable(sourceXml.replace('<s:v>999</s:v>', '<s:f>SUM(A5:A7)</s:f><s:v>999</s:v>'))
ok((await apply(a1Source, await pkg(headed('Name')), await pkg(headed('Renamed header')))).parts.some(p => p.name === 'xl/tables/source.xml'), 'A1-only formulas do not block a safe table-header rename')
const structuredSource = await withTable(sourceXml.replace('<s:v>999</s:v>', '<s:f>SUM(SourceTable[Name])</s:f><s:v>999</s:v>'))
await refused(async () => apply(structuredSource, await pkg(headed('Name')), await pkg(headed('Renamed header'))), 'table', 'structured-reference formulas prevent a header rename that would leave stale names')
for (const expression of ['[@Name]', 'SourceTable[[#Totals],[Name]]', 'SourceTable[&#78;ame]']) {
  const src = await withTable(sourceXml.replace('<s:v>999</s:v>', `<s:f>${expression}</s:f><s:v>999</s:v>`))
  await refused(async () => apply(src, await pkg(headed('Name')), await pkg(headed('Renamed header'))), 'table', `${expression}: scoped, nested and entity-encoded structured refs are detected`)
}
const namedStructuredSource = await withTable(sourceXml, tableXml(), { 'xl/workbook.xml': wb('<definedNames><definedName name="OriginalOpaqueName">SUM(SourceTable[Name])</definedName></definedNames>') })
await refused(async () => apply(namedStructuredSource, await pkg(headed('Name')), await pkg(headed('Renamed header'))), 'table', 'unsupported original defined-name formulas also protect structured column references')
const validatedStructuredSource = await withTable(validated(sourceXml, '<s:dataValidation type="custom" sqref="A5:A7"><s:formula1>SUM(SourceTable[Name])&gt;0</s:formula1></s:dataValidation>', 's:'))
await refused(async () => apply(validatedStructuredSource, await pkg(headed('Name')), await pkg(headed('Renamed header'))), 'table', 'original validation formulas also protect structured column references')
await refused(async () => apply(tableSource, await pkg(headed('Name')), await pkg(headed('Amount'))), 'table', 'table headings cannot become duplicate names')
const baseTable = tableXml().replace('A4:C7', 'A1:C4')
const totalBase = await withTable(baselineXml(), baseTable)
const totalNext = await withTable(baselineXml(), baseTable.replace('totalsRowFunction="sum"', 'totalsRowFunction="average"'))
const opaqueTable = tableXml().replace('displayName="SourceTable"', 'displayName="SourceTable" custom="keep" totalsRowShown="0"').replace('</table>', '<extLst><ext uri="opaque"><keep xmlns="urn:opaque"/></ext></extLst></table>')
const totalResult = await apply(await withTable(sourceXml, opaqueTable), totalBase, totalNext)
const totalOutput = dec.decode(totalResult.parts.find(p => p.name === 'xl/tables/source.xml')?.data)
ok(totalOutput.includes('totalsRowFunction="average"') && totalOutput.includes('ref="A4:C7"'), 'an existing table total changes its function with original coordinates retained')
ok(totalOutput.includes('custom="keep"') && totalOutput.includes('totalsRowShown="0"') && totalOutput.includes('<extLst><ext uri="opaque"><keep xmlns="urn:opaque"/></ext></extLst>'), 'table function edits preserve unrelated visibility, opaque attributes and extensions')
const disabled = await apply(tableSource, totalBase, baseline)
const disabledOutput = dec.decode(disabled.parts.find(p => p.name === 'xl/tables/source.xml')?.data)
ok(disabledOutput.includes('ref="A4:C6"') && disabledOutput.includes('totalsRowCount="0"') && !disabledOutput.includes('totalsRowFunction="sum"'), 'removing modeled totals keeps the original table while shrinking only its total row')
const noTotalTable = tableXml().replace('A4:C7', 'A4:C6').replace('totalsRowCount="1"', 'totalsRowCount="0"').replace(' totalsRowFunction="sum"', '')
const enabled = await apply(await withTable(sourceXml, noTotalTable), baseline, totalBase)
const enabledOutput = dec.decode(enabled.parts.find(p => p.name === 'xl/tables/source.xml')?.data)
ok(enabledOutput.includes('ref="A4:C7"') && enabledOutput.includes('totalsRowCount="1"') && enabledOutput.includes('totalsRowFunction="sum"'), 'adding totals to an original full-dataset table grows its original reference safely')
await refused(() => apply(source, baseline, totalBase), 'table', 'adding an unrelated new ListObject refuses until its relationship graph can be mapped')
const hiddenNext = await pkg(baselineXml('<cols><col min="1" max="1" width="10"/><col min="2" max="2" width="10" hidden="1"/><col min="3" max="3" width="10"/></cols>'))
const hiddenSource = await pkg(sourceXml.replace(' hidden="1"', ' hidden="0"'))
const hiddenOutput = dec.decode((await apply(hiddenSource, baseline, hiddenNext)).parts[0].data)
ok(/<s:col min="2" max="2"[^>]*hidden="1"/.test(hiddenOutput) && /<s:col min="1" max="1"[^>]*hidden="0"/.test(hiddenOutput), 'hidden-column delta splits original ranges without changing other column visibility')
const unhiddenOutput = dec.decode((await apply(source, hiddenNext, baseline)).parts[0].data)
ok(/<s:col min="2" max="2"[^>]*hidden="0"/.test(unhiddenOutput) && /<s:col min="1" max="1"[^>]*hidden="1"/.test(unhiddenOutput), 'unhide changes only the modeled column and keeps other original hidden states')
const hiddenOnly = await apply(noCols, await pkg(baselineXml('', '')), await pkg(baselineXml('<cols><col min="2" max="2" hidden="1"/></cols>', '')))
ok(dec.decode(hiddenOnly.parts[0].data).includes('<s:col min="2" max="2" hidden="1"/>'), 'width-less hidden-column changes add no invented width')
await refused(async () => apply(source, baseline, await pkg(baselineXml().replace('defaultRowHeight="15"', 'defaultRowHeight="20"'))), 'columns', 'unmapped default dimensions explicitly refuse')
const standardSelections = '<s:selection pane="topRight" activeCell="E2" sqref="E2"/><s:selection pane="bottomLeft" activeCell="A8" sqref="A8"/><s:selection pane="bottomRight" activeCell="D8" sqref="D8" e:keep="active-selection"/>'
const threePaneXml = sourceXml.replace(/<s:selection[^>]*\/>/, standardSelections), threePaneSource = await pkg(threePaneXml)
const threePaneOutput = dec.decode((await apply(threePaneSource, baseline, generated)).parts.find(p => p.name === part)?.data)
ok(threePaneOutput.includes(standardSelections), 'ordinary distinct per-pane selections retain exact activeCell, sqref and opaque attributes')
ok(threePaneOutput.includes('xSplit="1" ySplit="6"') && threePaneOutput.includes('activePane="bottomRight"'), 'ordinary three-selection Excel freeze layout accepts changed split positions')
const activeTopSource = await pkg(threePaneXml.replace('activePane="bottomRight"', 'activePane="topRight"'))
const activeTopOutput = dec.decode((await apply(activeTopSource, baseline, generated)).parts.find(p => p.name === part)?.data)
ok(activeTopOutput.includes('activePane="topRight"') && activeTopOutput.includes(standardSelections), 'changing frozen row positions retains the original active pane instead of rewriting every selection')
const onlyY = await pkg(baselineXml(undefined, '<pane ySplit="3" topLeftCell="A4" activePane="bottomLeft" state="frozen"/>'))
const bothAxesBase = await pkg(baselineXml(undefined, '<pane xSplit="1" ySplit="1" topLeftCell="B2" activePane="bottomRight" state="frozen"/>'))
const collapsed = dec.decode((await apply(threePaneSource, bothAxesBase, onlyY)).parts.find(p => p.name === part)?.data)
ok(collapsed.includes('<s:selection pane="bottomLeft" activeCell="D8" sqref="D8" e:keep="active-selection"/>') && !collapsed.includes('activeCell="A8"'), 'removing an axis keeps the previous active selection when two normal panes collapse')
ok(collapsed.includes('<s:selection pane="topLeft" activeCell="E2" sqref="E2"/>'), 'a removed horizontal pane keeps its independent selection on the remaining top pane')
const unfreezeThree = await pkg(threePaneXml.replace(' e:keep="pane"', ''))
const threeUnfrozen = dec.decode((await apply(unfreezeThree, bothAxesBase, unfreeze)).parts.find(p => p.name === part)?.data)
ok(threeUnfrozen.includes('<s:selection  activeCell="D8" sqref="D8" e:keep="active-selection"/>') && !threeUnfrozen.includes('activeCell="A8"') && !threeUnfrozen.includes('activeCell="E2"'), 'unfreezing normal panes retains the active cells and its opaque metadata as one selection')
const opaqueInactive = await pkg(threePaneXml.replace('activeCell="A8"', 'e:keep="inactive" activeCell="A8"'))
await refused(() => apply(opaqueInactive, bothAxesBase, onlyY), 'views', 'pane collapse refuses discarding opaque metadata from an inactive selection')
console.log(`${checks}/${checks} source-preserving Excel metadata checks passed`)
