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

/** Opaque OPC signature graph, not a claim of a valid cryptographic signature. */
export async function signedPackage(bytes) {
  const parts = await readZip(bytes)
  parts.set('_xmlsignatures/origin.sigs', new Uint8Array())
  parts.set('_xmlsignatures/sig1.xml', enc.encode('<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><Object>opaque test signature</Object></Signature>'))
  parts.set('_xmlsignatures/_rels/origin.sigs.rels', enc.encode('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="s" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature" Target="sig1.xml"/></Relationships>'))
  parts.set('_rels/.rels', enc.encode(dec.decode(parts.get('_rels/.rels')).replace('</Relationships>', '<Relationship Id="signature" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin" Target="_xmlsignatures/origin.sigs"/></Relationships>')))
  parts.set('[Content_Types].xml', enc.encode(dec.decode(parts.get('[Content_Types].xml')).replace('</Types>', '<Override PartName="/_xmlsignatures/origin.sigs" ContentType="application/vnd.openxmlformats-package.digital-signature-origin"/><Override PartName="/_xmlsignatures/sig1.xml" ContentType="application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"/></Types>')))
  return writeZip([...parts].map(([name, data]) => ({ name, data })), { store: true })
}
