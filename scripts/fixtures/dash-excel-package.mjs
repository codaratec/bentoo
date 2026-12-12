// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Add opaque macro/custom parts to a real independently produced workbook.
// This tests retention and MIME routing, never VBA validity or execution.
import { readZip, writeZip } from '../../kernel/src/convert/zip.ts'
const enc = new TextEncoder(), dec = new TextDecoder()
export const VBA_BYTES = Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 7, 8, 9, 10])
export async function macroPackage(bytes) {
  const parts = await readZip(bytes)
  const types = dec.decode(parts.get('[Content_Types].xml'))
    .replace('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml', 'application/vnd.ms-excel.sheet.macroEnabled.main+xml')
    .replace('</Types>', '<Override PartName="/xl/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/></Types>')
  const rels = dec.decode(parts.get('xl/_rels/workbook.xml.rels'))
    .replace('</Relationships>', '<Relationship xmlns="http://schemas.openxmlformats.org/package/2006/relationships" Id="rFixtureVBA" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>')
  parts.set('[Content_Types].xml', enc.encode(types))
  parts.set('xl/_rels/workbook.xml.rels', enc.encode(rels))
  parts.set('xl/vbaProject.bin', VBA_BYTES)
  parts.set('customXml/opaque.xml', enc.encode('<fixture xmlns="urn:independent:opaque">keep &amp; 😀</fixture>'))
  return writeZip([...parts].map(([name, data]) => ({ name, data })), { store: true })
}
