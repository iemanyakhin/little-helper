"""A0 spike scoring: WER/CER and date-phrase preservation for whisper-bench output.

Usage: uv run --with num2words python score.py phrases.tsv results/<run>.jsonl [...]
Prints a Markdown table row per run and writes <run>.scored.tsv next to each input.
"""

import csv
import json
import re
import sys
from pathlib import Path

from num2words import num2words

# Date phrases must keep these meanings (digits or words both count).
DATE_KEYS = {
    "p01": r"пятниц.*после обеда",
    "p02": r"завтра.*(десять|10)",
    "p05": r"понедельник.*(три часа|3 часа|15[:.]00|15 часов)",
    "p07": r"конц\w* недели",
    "p09": r"(двенадцат\w*|12).*декабр",
    "p11": r"(две|2) недел",
    "p13": r"послезавтра.*(девятнадцать тридцать|19[:.]30|19 30|семь тридцать)",
    "p15": r"вторник.*(девять|9)",
    "p17": r"(тридцат\w*|30).*апрел",
    "p19": r"утр\w* в сред",
}


def norm(s: str, numbers: bool) -> list[str]:
    s = s.lower().replace("ё", "е")
    if numbers:
        s = re.sub(r"(\d)[\s\u00a0](\d{3})\b", r"\1\2", s)
        s = re.sub(r"\d+", lambda m: " " + num2words(int(m.group()), lang="ru") + " ", s)
    s = re.sub(r"[^\w\s]", " ", s)
    return s.split()


def edit(a, b) -> int:
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        cur = [i]
        for j, y in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (x != y)))
        prev = cur
    return prev[-1]


def main():
    refs = {}
    with open(sys.argv[1], encoding="utf-8") as f:
        for row in csv.DictReader(f, delimiter="\t"):
            refs[row["id"]] = row["text"]
    print("| run | files | WER | WER (числа→слова) | CER | даты сохранены | первый результат, мс (медиана) | всего, мс (медиана) | RTF |")
    print("|---|---|---|---|---|---|---|---|---|")
    for path in sys.argv[2:]:
        rows = [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
        we = wn = we2 = wn2 = ce = cn = 0
        dates_ok = dates_n = 0
        firsts, totals, rtf = [], [], []
        out = []
        for r in rows:
            pid = r["file"].split("_")[0]
            ref, hyp = refs[pid], r["text"]
            a, b = norm(ref, False), norm(hyp, False)
            a2, b2 = norm(ref, True), norm(hyp, True)
            e1, e2 = edit(a, b), edit(a2, b2)
            ca, cb = " ".join(a2), " ".join(b2)
            e3 = edit(ca, cb)
            we += e1; wn += len(a); we2 += e2; wn2 += len(a2); ce += e3; cn += len(ca)
            date = ""
            if pid in DATE_KEYS:
                ok = re.search(DATE_KEYS[pid], " ".join(norm(hyp, False)) + " " + hyp.lower()) is not None
                dates_n += 1; dates_ok += ok; date = "ok" if ok else "LOST"
            firsts.append(r["first_ms"]); totals.append(r["total_ms"])
            rtf.append(r["total_ms"] / r["audio_ms"])
            out.append([r["file"], f"{e2 / max(len(a2), 1):.2f}", date, hyp])
        med = lambda xs: sorted(xs)[len(xs) // 2]
        name = Path(path).stem
        print(f"| {name} | {len(rows)} | {we / wn:.1%} | {we2 / wn2:.1%} | {ce / cn:.1%} | {dates_ok}/{dates_n} | {med(firsts)} | {med(totals)} | {sum(rtf) / len(rtf):.2f} |")
        with open(Path(path).with_suffix(".scored.tsv"), "w", encoding="utf-8") as f:
            f.write("file\twer\tdate\thypothesis\n")
            for o in out:
                f.write("\t".join(o) + "\n")


if __name__ == "__main__":
    main()
