"""Locator units for PPTX (slide › shape, notes) and DOCX (heading path › paragraph N, tables).

uv run --no-project --with python-pptx --with python-docx sidecar/read_units.py fixtures/sample.pptx fixtures/sample.docx
(XLSX units: xlsx_patch/target/release/xlsx_patch read fixtures/sample.xlsx)
"""
import json
import re
import sys
from pathlib import Path


def pptx_units(path):
    from pptx import Presentation
    f = Path(path).name
    for i, s in enumerate(Presentation(path).slides, 1):
        title = s.shapes.title.text if s.shapes.title is not None else ""
        for sh in s.shapes:
            if sh.has_text_frame and sh.text_frame.text.strip():
                yield {"loc": f"{f} › слайд {i} › фигура «{sh.name}»", "slide_title": title, "text": sh.text_frame.text}
            if getattr(sh, "has_table", False) and sh.has_table:
                rows = [" | ".join(c.text for c in r.cells) for r in sh.table.rows]
                yield {"loc": f"{f} › слайд {i} › таблица «{sh.name}»", "slide_title": title, "text": "\n".join(rows)}
        if s.has_notes_slide and s.notes_slide.notes_text_frame.text.strip():
            yield {"loc": f"{f} › слайд {i} › заметки", "slide_title": title, "text": s.notes_slide.notes_text_frame.text}


def docx_units(path):
    """Walk body in order (paragraphs AND tables), keep a heading stack -> '§2 Данные › 2.1 Таблица'."""
    from docx import Document
    from docx.table import Table
    from docx.text.paragraph import Paragraph
    f = Path(path).name
    doc = Document(path)
    stack, n = [], 0  # stack of (level, text); n = paragraph counter within current section
    for el in doc.element.body.iterchildren():
        tag = el.tag.split("}")[1]
        if tag == "p":
            p = Paragraph(el, doc)
            m = re.match(r"Heading (\d)", p.style.name)
            lvl = int(m.group(1)) if m else (0 if p.style.name == "Title" else None)
            if lvl is not None:
                stack = [x for x in stack if x[0] < lvl] + [(lvl, p.text)]
                n = 0
                continue
            if p.text.strip():
                n += 1
                path_ = " › ".join(t for _, t in stack) or "(без раздела)"
                yield {"loc": f"{f} › {path_} › абзац {n}", "style": p.style.name, "text": p.text}
        elif tag == "tbl":
            t = Table(el, doc)
            rows = [" | ".join(c.text for c in r.cells) for r in t.rows]
            yield {"loc": f"{f} › {' › '.join(x for _, x in stack)} › таблица", "text": "\n".join(rows)}


if __name__ == "__main__":
    for p in sys.argv[1:]:
        gen = pptx_units(p) if p.endswith(".pptx") else docx_units(p)
        for u in gen:
            print(json.dumps(u, ensure_ascii=False))
