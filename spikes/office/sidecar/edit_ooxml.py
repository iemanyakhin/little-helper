"""PPTX/DOCX typed edits via python-pptx / python-docx + per-entry zip comparison.

uv run --no-project --with python-pptx --with python-docx sidecar/edit_ooxml.py
"""
import hashlib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIX, OUT = ROOT / "fixtures", ROOT / "out" / "sidecar"
OUT.mkdir(parents=True, exist_ok=True)


def replace_text_keep_runs(paragraph, new_text):
    """Put new_text into the paragraph keeping the first run's rPr; drop the other runs.
    Variant for multi-run edits: map old->new per run (see replace_in_runs)."""
    runs = paragraph.runs
    if not runs:
        paragraph.add_run(new_text)  # inherits paragraph/style formatting
        return
    runs[0].text = new_text
    for r in runs[1:]:
        r._r.getparent().remove(r._r)


def replace_in_runs(paragraph, old, new):
    """Replace a substring that lives inside a single run: every run keeps its own formatting."""
    for r in paragraph.runs:
        if old in r.text:
            r.text = r.text.replace(old, new)
            return True
    return False


def zip_diff(a, b):
    za, zb = zipfile.ZipFile(a), zipfile.ZipFile(b)
    ia = {i.filename: i for i in za.infolist()}
    ib = {i.filename: i for i in zb.infolist()}
    same, changed = [], []
    for n, i in ia.items():
        if n not in ib:
            changed.append(f"REMOVED {n}")
        elif za.read(n) == zb.read(n):  # uncompressed content (python's zipfile recompresses everything)
            same.append(n)
        else:
            changed.append(f"CHANGED {n}")
    changed += [f"ADDED {n}" for n in ib if n not in ia]
    return same, changed


def edit_pptx():
    from pptx import Presentation
    src, dst = FIX / "sample.pptx", OUT / "edited.pptx"
    prs = Presentation(src)
    s3 = prs.slides[2]
    shape = next(sh for sh in s3.shapes if sh.name == "Итоги")
    p = shape.text_frame.paragraphs[0]
    before = [(r.text, r.font.bold, r.font.italic, r.font.size, str(r.font.color.rgb)) for r in p.runs]
    replace_in_runs(p, "рост 12%", "рост 17%")  # run 2 keeps italic/blue, run 1 untouched
    after = [(r.text, r.font.bold, r.font.italic, r.font.size, str(r.font.color.rgb)) for r in p.runs]
    # set_table_cell(slide=5, r=3, c=2)
    tshape = next(sh for sh in prs.slides[4].shapes if sh.has_table)
    cell = tshape.table.cell(3, 2)
    cell_before = cell.text
    replace_text_keep_runs(cell.text_frame.paragraphs[0], "150")
    prs.save(dst)
    same, changed = zip_diff(src, dst)
    print("PPTX slide3 'Итоги' runs before:", before)
    print("PPTX slide3 'Итоги' runs after: ", after)
    print(f"PPTX table cell (r3,c2): {cell_before!r} -> {cell.text!r}")
    print(f"PPTX zip: {len(same)} parts identical, changed: {changed}")


def edit_docx():
    from docx import Document
    src, dst = FIX / "sample.docx", OUT / "edited.docx"
    doc = Document(src)
    # replace_paragraph_text: §1 Введение, paragraph 2 (mixed bold/italic runs)
    p = doc.paragraphs[3]
    style_before, runs_before = p.style.name, [(r.text, r.bold, r.italic) for r in p.runs]
    replace_text_keep_runs(p, "Полностью новый текст второго абзаца.")
    # the 'Intense Quote' paragraph: style must survive
    q = next(x for x in doc.paragraphs if x.style.name == "Intense Quote")
    replace_text_keep_runs(q, "Рисунок 1 — схема.")
    doc.save(dst)
    d2 = Document(dst)
    p2 = d2.paragraphs[3]
    q2 = next(x for x in d2.paragraphs if x.text.startswith("Рисунок 1"))
    print(f"DOCX para[3] style {style_before!r} -> {p2.style.name!r}; runs {runs_before} -> {[(r.text, r.bold, r.italic) for r in p2.runs]}")
    print(f"DOCX quote style after edit: {q2.style.name!r}")
    same, changed = zip_diff(src, dst)
    print(f"DOCX zip: {len(same)} parts identical, changed: {changed}")


if __name__ == "__main__":
    edit_pptx()
    edit_docx()
