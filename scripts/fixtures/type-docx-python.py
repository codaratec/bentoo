# SPDX-License-Identifier: MIT
# Copyright (c) 2026 The bentoo authors
# Optional regeneration only: tests read the committed independent DOCX bytes.
# Produced with python-docx, never with bentoo's own Word writer.
from pathlib import Path
from io import BytesIO
import base64
from docx import Document
from docx.shared import Inches, Pt, RGBColor
root = Path(__file__).resolve().parent
out = Document()
out.core_properties.title = 'python-docx independent source'
out.core_properties.author = 'Independent fixture'
section = out.sections[0]
section.page_width = Inches(8.5)
section.page_height = Inches(11)
section.left_margin = Inches(1)
section.right_margin = Inches(1.25)
out.add_heading('Python producer heading 😀', level=1)
p = out.add_paragraph('Unicode 前😀 ')
r = p.add_run('colored bold'); r.bold = True; r.italic = True; r.underline = True
r.font.name = 'Arial'; r.font.size = Pt(14); r.font.color.rgb = RGBColor(0x8B, 0x12, 0x34)
r = p.add_run(' struck'); r.font.strike = True
out.add_paragraph('Independent bullet', style='List Bullet')
t = out.add_table(rows=2, cols=2)
t.cell(0,0).text='A'; t.cell(0,1).text='B'; t.cell(1,0).text='C'; t.cell(1,1).text='D'
out.add_picture(BytesIO(base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2ioAAAAASUVORK5CYII=')),width=Inches(1))
out.save(root / 'type-docx-python.docx')
print(root / 'type-docx-python.docx')
