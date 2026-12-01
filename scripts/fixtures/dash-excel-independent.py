# SPDX-License-Identifier: MIT
# Copyright (c) 2026 The bentoo authors
# Optional regeneration only. CI reads the committed openpyxl-authored package;
# the application writer is never used to manufacture this import fixture.
from pathlib import Path
from io import BytesIO
from PIL import Image as PillowImage
from openpyxl import Workbook
from openpyxl.chart import BarChart, Reference
from openpyxl.comments import Comment
from openpyxl.drawing.image import Image
from openpyxl.formatting.rule import ColorScaleRule
from openpyxl.styles import PatternFill, Font, Alignment
from openpyxl.worksheet.table import Table, TableStyleInfo
from openpyxl.workbook.defined_name import DefinedName

book = Workbook()
sheet = book.active
sheet.title = 'Sales 中文'
for row in [('Region', 'Amount'), ('North', 10), ('South', 20), ('East', 30)]:
    sheet.append(row)
sheet['A6'] = 'Standard deviation'
sheet['B6'] = '=_xlfn.STDEV.S(B2:B4)'
sheet['B2'].number_format = '"USD "#,##0.0000'
sheet['B2'].fill = PatternFill('solid', fgColor='FFDBF2D0')
sheet['B2'].font = Font(name='Calibri', size=13, bold=True, color='FF123ABC')
sheet['B2'].alignment = Alignment(horizontal='right', wrap_text=True)
sheet['B3'].comment = Comment('Keep this original comment 中文.', 'Fixture author')
sheet['A2'].hyperlink = 'https://example.invalid/source'
sheet.freeze_panes = 'B2'
sheet.column_dimensions['A'].width = 22.5
sheet.row_dimensions[3].height = 28
table = Table(displayName='SalesData', ref='A1:B4')
table.tableStyleInfo = TableStyleInfo(name='TableStyleMedium9', showRowStripes=True)
sheet.add_table(table)
sheet.conditional_formatting.add('B2:B4', ColorScaleRule(start_type='min', start_color='FFF0F0', end_type='max', end_color='00AA00'))
chart = BarChart()
chart.title = 'Native sales chart'
chart.add_data(Reference(sheet, min_col=2, min_row=1, max_row=4), titles_from_data=True)
chart.set_categories(Reference(sheet, min_col=1, min_row=2, max_row=4))
sheet.add_chart(chart, 'D2')
image_bytes = BytesIO()
PillowImage.new('RGB', (8, 6), (32, 128, 196)).save(image_bytes, format='PNG')
image_bytes.seek(0)
sheet.add_image(Image(image_bytes), 'D20')
book.defined_names.add(DefinedName('SalesAmounts', attr_text="'Sales 中文'!$B$2:$B$4"))
details = book.create_sheet('Details')
details['A1'] = 'Preserved second worksheet'
details.merge_cells('A1:C1')
details['B3'] = 123.5
book.save(Path(__file__).with_suffix('.xlsx'))
