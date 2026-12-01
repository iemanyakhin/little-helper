"""Generate test fixtures: sample.xlsx, sample.pptx, sample.docx in ../fixtures/.

uv run --with openpyxl --with python-pptx --with python-docx --with pillow gen/make_fixtures.py
"""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "fixtures"
OUT.mkdir(exist_ok=True)


def make_xlsx():
    from openpyxl import Workbook
    from openpyxl.chart import BarChart, Reference
    from openpyxl.formatting.rule import CellIsRule, ColorScaleRule
    from openpyxl.styles import Font, PatternFill

    wb = Workbook()
    ws = wb.active
    ws.title = "Sheet1"
    ws.append(["Месяц", "Выручка", "Расходы", "Прибыль"])
    for c in ws[1]:
        c.font = Font(bold=True)
    months = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн"]
    for i, m in enumerate(months, start=2):
        ws.append([m, 100 + i * 10, 60 + i * 5, f"=B{i}-C{i}"])
    ws["A9"] = "Итого"
    ws["B9"] = "=SUM(B2:B7)"
    ws["C9"] = "=SUM(C2:C7)"
    ws["D9"] = "=SUM(D2:D7)"
    ws["A10"] = "Проверка"  # B10 will get a formula via the Rust patcher
    ws.conditional_formatting.add(
        "D2:D7", CellIsRule(operator="greaterThan", formula=["50"],
                            fill=PatternFill(start_color="C6EFCE", end_color="C6EFCE", fill_type="solid")))
    ws.conditional_formatting.add(
        "B2:B7", ColorScaleRule(start_type="min", start_color="FFFFFF", end_type="max", end_color="63BE7B"))
    ch = BarChart()
    ch.title = "Выручка и расходы"
    ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=7), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=7))
    ws.add_chart(ch, "F2")

    ws2 = wb.create_sheet("Справочник")
    ws2.append(["Код", "Название", "Ставка"])
    for i in range(1, 51):
        ws2.append([f"K{i:03}", f"Позиция {i}", round(0.01 * i, 2)])
    ws2["E1"] = "Сумма ставок"
    ws2["E2"] = "=SUM(C2:C51)"
    ws2["F1"] = "Ссылка на Sheet1"
    ws2["F2"] = "=Sheet1!B3*2"
    wb.save(OUT / "sample.xlsx")


def make_pptx():
    from pptx import Presentation
    from pptx.dml.color import RGBColor
    from pptx.util import Inches, Pt

    prs = Presentation()
    s = prs.slides.add_slide(prs.slide_layouts[0])
    s.shapes.title.text = "Hearth: офисный спайк"
    s.placeholders[1].text = "Превью и правка документов"
    s.notes_slide.notes_text_frame.text = "Заметка к титульному слайду."

    for n in (2, 3, 4):
        s = prs.slides.add_slide(prs.slide_layouts[1])
        s.shapes.title.text = f"Слайд {n}"
        tf = s.placeholders[1].text_frame
        tf.text = f"Первый пункт слайда {n}"
        p = tf.add_paragraph()
        p.text = f"Второй пункт слайда {n}"
        p.level = 1
        s.notes_slide.notes_text_frame.text = f"Заметки докладчика для слайда {n}."
        if n == 3:
            tb = s.shapes.add_textbox(Inches(5.5), Inches(5.6), Inches(4), Inches(1))
            tb.name = "Итоги"
            para = tb.text_frame.paragraphs[0]
            r1 = para.add_run(); r1.text = "Итог: "
            r1.font.bold = True; r1.font.size = Pt(24); r1.font.color.rgb = RGBColor(0xC0, 0, 0)
            r2 = para.add_run(); r2.text = "рост 12%"
            r2.font.italic = True; r2.font.size = Pt(24); r2.font.color.rgb = RGBColor(0, 0x70, 0xC0)

    s = prs.slides.add_slide(prs.slide_layouts[5])
    s.shapes.title.text = "Таблица"
    rows, cols = 4, 3
    tbl = s.shapes.add_table(rows, cols, Inches(1), Inches(2), Inches(8), Inches(2)).table
    data = [["Квартал", "План", "Факт"], ["Q1", "100", "95"], ["Q2", "120", "130"], ["Q3", "140", "?"]]
    for r in range(rows):
        for c in range(cols):
            tbl.cell(r, c).text = data[r][c]
    s.notes_slide.notes_text_frame.text = "Таблица план/факт."
    prs.save(OUT / "sample.pptx")


def make_docx():
    from docx import Document
    from docx.shared import Inches
    from PIL import Image, ImageDraw

    img = OUT / "_img.png"
    im = Image.new("RGB", (400, 200), (240, 240, 255))
    d = ImageDraw.Draw(im)
    d.rectangle([20, 20, 380, 180], outline=(0, 0, 200), width=5)
    d.ellipse([150, 50, 250, 150], fill=(200, 60, 60))
    im.save(img)

    doc = Document()
    doc.add_heading("Отчёт Hearth", 0)
    doc.add_heading("1. Введение", 1)
    doc.add_paragraph("Это вводный абзац документа.")
    p = doc.add_paragraph("Второй абзац с ")
    p.add_run("жирным").bold = True
    p.add_run(" и ")
    p.add_run("курсивом").italic = True
    p.add_run(" текстом.")
    doc.add_heading("2. Данные", 1)
    doc.add_heading("2.1 Таблица", 2)
    doc.add_paragraph("Ниже таблица показателей.")
    t = doc.add_table(rows=3, cols=3)
    t.style = "Table Grid"
    for r, row in enumerate([["Показатель", "2025", "2026"], ["Выручка", "100", "120"], ["Расходы", "70", "75"]]):
        for c, v in enumerate(row):
            t.cell(r, c).text = v
    doc.add_heading("2.2 Рисунок", 2)
    doc.add_paragraph("Рисунок ниже.", style="Intense Quote")
    doc.add_picture(str(img), width=Inches(3))
    doc.add_heading("3. Выводы", 1)
    doc.add_paragraph("Первый вывод.", style="List Bullet")
    doc.add_paragraph("Второй вывод.", style="List Bullet")
    doc.save(OUT / "sample.docx")
    img.unlink()


if __name__ == "__main__":
    make_xlsx(); make_pptx(); make_docx()
    print("ok:", sorted(p.name for p in OUT.iterdir()))
