// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
// Independent WordprocessingML specimens: hand-written package parts, never the
// production DOCX writer. Expected text is literal, not read back from the XML.
import { writeZip } from '../../kernel/src/convert/zip.ts'

export const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'
export const R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const PKG = 'http://schemas.openxmlformats.org/package/2006/relationships'
const CT = 'http://schemas.openxmlformats.org/package/2006/content-types'
const DOC = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml'
const enc = new TextEncoder()
const escape = (s) => String(s).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
export const PNG_BASE64 = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2ioAAAAASUVORK5CYII='
const png = Uint8Array.from(atob(PNG_BASE64), (c) => c.charCodeAt(0))

export const EXPECTED = {
  title: '合同 & résumé 😀', author: 'Fixture 作者', heading: '合同标题😀',
  rich: '前😀 Bold 斜体\tline\nsafe link end',
  bold: 'Bold', italic: '斜体', link: 'safe link', href: 'https://example.invalid/a?x=1&y=2',
  note: '注释😀\n第二行', cells: ['项目', '金额', '服务\n维护', '100.00'],
}
export const paragraph = (text, properties = '') => `<w:p>${properties ? `<w:pPr>${properties}</w:pPr>` : ''}<w:r><w:t xml:space="preserve">${escape(text)}</w:t></w:r></w:p>`
const item = (text, level) => paragraph(text, `<w:numPr><w:ilvl w:val="${level}"/><w:numId w:val="42"/></w:numPr>`)
const cell = (text) => `<w:tc><w:tcPr/>${text.map((t) => paragraph(t)).join('')}</w:tc>`

export function drawing({ external = false, id = external ? 'externalImage' : 'pixel', alt = '独立 PNG 😀' } = {}) {
  return `<w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">` +
    `<wp:extent cx="1905000" cy="952500"/><wp:docPr id="1" name="fixture" descr="${escape(alt)}"/>` +
    `<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">` +
    `<pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="fixture.png" descr="${escape(alt)}"/><pic:cNvPicPr/></pic:nvPicPr>` +
    `<pic:blipFill><a:blip r:${external ? 'link' : 'embed'}="${id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>` +
    `<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1905000" cy="952500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>` +
    `</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>`
}

export const BASE_BODY =
  paragraph(EXPECTED.heading, '<w:pStyle w:val="Heading2"/>') +
  `<w:p><w:r><w:t xml:space="preserve">前😀 </w:t></w:r>` +
  `<w:r><w:rPr><w:b/><w:color w:val="123ABC"/></w:rPr><w:t>Bold</w:t></w:r>` +
  `<w:r><w:t xml:space="preserve"> </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>斜体</w:t></w:r>` +
  `<w:r><w:tab/><w:t>line</w:t><w:br/></w:r>` +
  `<w:hyperlink r:id="safeLink"><w:r><w:t>safe link</w:t></w:r></w:hyperlink>` +
  `<w:r><w:t xml:space="preserve"> end</w:t><w:footnoteReference w:id="7"/></w:r></w:p>` +
  item('项目一', 0) + item('nested decimal', 1) +
  `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>` +
  `<w:tr><w:trPr><w:tblHeader/></w:trPr>${cell(['项目'])}${cell(['金额'])}</w:tr>` +
  `<w:tr>${cell(['服务', '维护'])}${cell(['100.00'])}</w:tr></w:tbl>` +
  `<w:p><w:r><w:t>before image</w:t></w:r>${drawing()}<w:r><w:t>after image</w:t></w:r></w:p>`

const STYLES = `<w:styles xmlns:w="${W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>` +
  `<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>` +
  `<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style></w:styles>`
const NUMBERING = `<w:numbering xmlns:w="${W}"><w:abstractNum w:abstractNumId="7">` +
  `<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/></w:lvl>` +
  `<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2."/></w:lvl>` +
  `</w:abstractNum><w:num w:numId="42"><w:abstractNumId w:val="7"/></w:num></w:numbering>`
const NOTES = `<w:footnotes xmlns:w="${W}"><w:footnote w:type="separator" w:id="-1">${paragraph('separator ignored')}</w:footnote>` +
  `<w:footnote w:type="continuationSeparator" w:id="0">${paragraph('continuation ignored')}</w:footnote>` +
  `<w:footnote w:id="7"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t>注释😀</w:t></w:r></w:p>${paragraph('第二行')}</w:footnote></w:footnotes>`

/** Main part may live anywhere in the package; the root relationship owns it.
 * Overrides can replace XML or bytes and add arbitrary unsupported parts. */
export async function makeDocxFixture({ body = BASE_BODY, main = 'word/document.xml', prefix = 'w', overrides = {}, extra = [], documentXml } = {}) {
  const dir = main.slice(0, main.lastIndexOf('/') + 1)
  const leaf = main.slice(main.lastIndexOf('/') + 1)
  const rels = `${dir}_rels/${leaf}.rels`
  let doc = documentXml ?? `<w:document xmlns:w="${W}" xmlns:r="${R}"><w:body>${body}` +
    `<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1080" w:right="1800" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`
  if (prefix !== 'w') doc = doc.replace(/xmlns:w=/g, `xmlns:${prefix}=`).replace(/\bw:/g, `${prefix}:`)
  const content = new Map([
    ['[Content_Types].xml', `<Types xmlns="${CT}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/${main}" ContentType="${DOC}"/>` +
      `<Override PartName="/${dir}styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/${dir}numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>` +
      `<Override PartName="/${dir}footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>`],
    ['_rels/.rels', `<Relationships xmlns="${PKG}"><Relationship Id="main" Type="${R}/officeDocument" Target="/${main}"/><Relationship Id="core" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>`],
    [main, doc],
    [rels, `<Relationships xmlns="${PKG}">` +
      `<Relationship Id="styles" Type="${R}/styles" Target="styles.xml"/><Relationship Id="numbers" Type="${R}/numbering" Target="numbering.xml"/><Relationship Id="notes" Type="${R}/footnotes" Target="footnotes.xml"/>` +
      `<Relationship Id="pixel" Type="${R}/image" Target="media/pixel.png"/>` +
      `<Relationship Id="safeLink" Type="${R}/hyperlink" Target="https://example.invalid/a?x=1&amp;y=2" TargetMode="External"/>` +
      `<Relationship Id="unsafeLink" Type="${R}/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>` +
      `<Relationship Id="externalImage" Type="${R}/image" Target="https://network.invalid/tracker.png" TargetMode="External"/>` +
      `<Relationship Id="chunk" Type="${R}/aFChunk" Target="https://network.invalid/chunk.html" TargetMode="External"/>` +
      `</Relationships>`],
    [`${dir}styles.xml`, STYLES], [`${dir}numbering.xml`, NUMBERING], [`${dir}footnotes.xml`, NOTES], [`${dir}media/pixel.png`, png],
    ['docProps/core.xml', `<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>合同 &amp; résumé 😀</dc:title><dc:creator>Fixture 作者</dc:creator></cp:coreProperties>`],
  ])
  for (const [name, value] of Object.entries(overrides)) {
    if (value === null) content.delete(name)
    else content.set(name, value)
  }
  return writeZip([...content].map(([name, value]) => ({ name, data: typeof value === 'string' ? enc.encode(value) : value })).concat(extra), { store: true })
}

/** A valid ZIP declaring a giant document part: no giant allocation needed. */
export function declaredSize(bytes, size) {
  const copy = bytes.slice()
  const view = new DataView(copy.buffer)
  for (let at = 0; at + 46 <= copy.length; at++) {
    if (view.getUint32(at, true) !== 0x02014b50) continue
    const length = view.getUint16(at + 28, true)
    if (new TextDecoder().decode(copy.subarray(at + 46, at + 46 + length)).endsWith('document.xml')) {
      view.setUint32(at + 24, size, true)
      return copy
    }
  }
  throw new Error('fixture has no document central directory entry')
}
