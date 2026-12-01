# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Hearth spike: can a small local model EXTRACT temporal expressions (concept §5.14)?

Usage:
  uv run spike.py extract    [--model M]          # 80 items -> TemporalExpr JSON
  uv run spike.py antipattern [--model M] [--calendar] [--think]  # 30 items -> final ISO date
  uv run spike.py tools      [--model M]          # 10 prompts, tool calling
  uv run spike.py report                          # print summary of results/*.json

Stdlib only. Ollama at http://localhost:11434.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import statistics
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from zoneinfo import ZoneInfo

HERE = Path(__file__).parent
RESULTS = HERE / "results"
OLLAMA = "http://localhost:11434"
TZ = ZoneInfo("Europe/Moscow")
NOW = dt.datetime(2026, 12, 1, 9, 48, tzinfo=TZ)
NOW_LINE = "Сейчас: 2026-12-01T09:48+03:00, вторник, Europe/Moscow; неделя с понедельника"
PREFS = {"morning": "09:00", "afternoon": "14:00", "evening": "19:00", "night": "23:00"}

WD = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
KINDS = ["absolute", "relative", "weekday", "part_of_day", "duration", "range",
         "recurrence", "vague_deadline", "none"]
UNITS = ["minute", "hour", "day", "week", "month", "year"]
HHMM = {"type": "string", "pattern": "^[0-2][0-9]:[0-5][0-9]$"}

# --- TemporalExpr schema (flat; only kind + raw_span required) ----------------
SCHEMA = {
    "type": "object",
    "properties": {
        "kind": {"type": "string", "enum": KINDS},
        "raw_span": {"type": "string"},
        "day": {"type": "integer", "minimum": 1, "maximum": 31},
        "month": {"type": "integer", "minimum": 1, "maximum": 12},
        "year": {"type": "integer"},
        "time": HHMM,
        "offset_n": {"type": "number"},
        "offset_unit": {"type": "string", "enum": UNITS},
        "weekday": {"type": "string", "enum": WD},
        "which": {"type": "string", "enum": ["this", "next", "nearest"]},
        "part_of_day": {"type": "string", "enum": ["morning", "afternoon", "evening", "night"]},
        "period": {"type": "string", "enum": ["weekend", "week", "month", "quarter", "year"]},
        "edge": {"type": "string", "enum": ["start", "end"]},
        "deadline": {"type": "boolean"},
        "duration_n": {"type": "number"},
        "duration_unit": {"type": "string", "enum": UNITS},
        "end_time": HHMM,
        "end_day": {"type": "integer", "minimum": 1, "maximum": 31},
        "end_month": {"type": "integer", "minimum": 1, "maximum": 12},
        "end_weekday": {"type": "string", "enum": WD},
        "freq": {"type": "string", "enum": ["daily", "weekly", "monthly", "yearly"]},
        "interval": {"type": "integer", "minimum": 1},
        "by_weekday": {"type": "array", "items": {"type": "string", "enum": WD}},
        "nth": {"type": "integer"},
        "by_monthday": {"type": "integer", "minimum": 1, "maximum": 31},
    },
    "required": ["kind", "raw_span"],
}

SCHEMA_V1_OPTIONAL = SCHEMA  # v1: model closed the object right after kind/raw_span (see README)

# v2: discriminated union. One object shape per kind; every field of that shape is
# REQUIRED but nullable, so constrained decoding forces the model to fill (or null) it.
VARIANT_FIELDS = {
    "absolute": ["day", "month", "year", "time", "deadline"],
    "relative": ["offset_n", "offset_unit", "time", "part_of_day", "deadline"],
    "weekday": ["weekday", "which", "time", "part_of_day", "deadline"],
    "part_of_day": ["part_of_day"],
    "duration": ["duration_n", "duration_unit"],
    "range": ["day", "month", "weekday", "which", "offset_n", "offset_unit", "time",
              "end_day", "end_month", "end_weekday", "end_time"],
    "recurrence": ["freq", "interval", "by_weekday", "nth", "by_monthday", "time"],
    "vague_deadline": ["period", "which", "edge", "deadline"],
    "none": [],
}


def _nullable(s):
    return {"anyOf": [s, {"type": "null"}]}


SCHEMA = {"anyOf": [
    {"type": "object",
     "properties": {"kind": {"type": "string", "enum": [k]},
                    **{f: _nullable(SCHEMA_V1_OPTIONAL["properties"][f]) for f in fs},
                    "raw_span": {"type": "string"}},
     "required": ["kind", *fs, "raw_span"]}
    for k, fs in VARIANT_FIELDS.items()]}

EXTRACT_SYSTEM = """Ты извлекаешь ОДНО временное выражение из заметки пользователя (русский или английский) в JSON. НЕ вычисляй даты — только структура. Заполняй только нужные поля, остальные не пиши.

kind:
- absolute — явная дата и/или время на часах («15 декабря», «12.01.2027», «в 15:30», «в полдень»)
- relative — смещение от сейчас: сегодня/завтра/послезавтра/через N … (offset_n, offset_unit)
- weekday — день недели (weekday, which)
- part_of_day — только часть дня без указания дня («вечером»)
- duration — длительность, а не момент («на два часа», «займёт 3 дня»)
- range — интервал с началом и концом (+ end_time / end_day / end_month / end_weekday)
- recurrence — повторение (freq, interval, by_weekday, nth, by_monthday)
- vague_deadline — период: выходные, неделя, месяц, квартал, год (period, which, edge)
- none — времени нет

Поля:
raw_span — фрагмент текста с выражением ("" для none).
day, month, year — числа явной даты.
time — "HH:MM" 24ч: «в 7 вечера»→"19:00", «3pm»→"15:00", «полдевятого»→"08:30", «в полдень»/«noon»→"12:00".
offset_n + offset_unit (minute|hour|day|week|month|year): сегодня=0 day, завтра=1 day, послезавтра=2 day, «полторы недели»=1.5 week.
weekday: mon..sun; which: "this" («в эту», «this»), "next" («в следующий», «next»), "nearest" (просто «в пятницу»).
part_of_day: morning | afternoon («после обеда») | evening | night.
period: weekend|week|month|quarter|year; which: this|next; edge: "end" («к концу», «до конца»), "start" («в начале»).
deadline: true, если это срок («до …», «к …», «by …»).
duration_n + duration_unit — для duration.
freq: daily|weekly|monthly|yearly; interval (раз в 2 недели → 2); by_weekday — список дней; nth (второй → 2, последний → -1); by_monthday — число месяца.

Примеры:
«Встретиться в субботу после обеда» → {"kind":"weekday","weekday":"sat","which":"nearest","part_of_day":"afternoon","raw_span":"в субботу после обеда"}
«Через 3 недели обновить резюме» → {"kind":"relative","offset_n":3,"offset_unit":"week","raw_span":"Через 3 недели"}
«Каждую среду в 19:00 хор» → {"kind":"recurrence","freq":"weekly","by_weekday":["wed"],"time":"19:00","raw_span":"Каждую среду в 19:00"}
«Выставка с 1 по 3 марта» → {"kind":"range","day":1,"month":3,"end_day":3,"end_month":3,"raw_span":"с 1 по 3 марта"}
«К концу следующей недели собрать фидбек» → {"kind":"vague_deadline","period":"week","which":"next","edge":"end","deadline":true,"raw_span":"К концу следующей недели"}
«Купить батарейки» → {"kind":"none","raw_span":""}"""

ANTI_SYSTEM = """Ты планировщик. По заметке пользователя вычисли итоговую дату (и время, если оно указано или следует из части дня) события или срока.
Части дня: утро=09:00, после обеда=14:00, вечер=19:00. «Следующий четверг» = четверг следующей недели (неделя начинается с понедельника). «Через N часов/минут» — от текущего момента. «К концу X» — последний день периода X.
Ответь JSON: {"date":"YYYY-MM-DD","time":"HH:MM" или null}."""

ANTI_SCHEMA = {
    "type": "object",
    "properties": {
        "date": {"type": "string", "pattern": "^20[0-9]{2}-[0-1][0-9]-[0-3][0-9]$"},
        "time": {"anyOf": [HHMM, {"type": "null"}]},
    },
    "required": ["date", "time"],
}

ANTI_IDS = ["r01", "r02", "r03", "r05", "r06", "r07", "r09", "r10", "r11", "r13",
            "r14", "r15", "r16", "r17", "r18", "r19", "r20", "r21", "r22", "r23",
            "r25", "r26", "r28", "r50", "r51", "r52", "r56", "e01", "e03", "e06"]

RU_WD = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"]


def mini_calendar() -> str:
    start = NOW.date() - dt.timedelta(days=NOW.weekday())
    lines = []
    for w in range(3):
        days = [start + dt.timedelta(days=7 * w + i) for i in range(7)]
        lines.append(" ".join(f"{RU_WD[d.weekday()]} {d.isoformat()}" for d in days))
    return "Календарь (неделя 1 — текущая):\n" + "\n".join(lines)


# --- Ollama -------------------------------------------------------------------
def chat(model: str, messages, fmt=None, tools=None, think=False, timeout=300):
    body = {"model": model, "messages": messages, "stream": False, "think": think,
            "keep_alive": "15m", "options": {"temperature": 0, "seed": 1, "num_ctx": 2048}}
    if fmt is not None:
        body["format"] = fmt
    if tools is not None:
        body["tools"] = tools
    mem_guard()
    req = urllib.request.Request(f"{OLLAMA}/api/chat", data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout) as r:
        resp = json.loads(r.read())
    resp["_wall_s"] = time.perf_counter() - t0
    return resp


def mem_guard(min_free_pct: int = 15):
    """Abort before the Mac starts thrashing (8 GB machine hung once during this spike)."""
    out = subprocess.run(["memory_pressure", "-Q"], capture_output=True, text=True).stdout
    try:
        free = int(out.strip().rsplit(":", 1)[1].strip().rstrip("%"))
    except (IndexError, ValueError):
        return
    if free < min_free_pct:
        raise SystemExit(f"memory guard: only {free}% free, aborting")


def ollama_ps() -> str:
    return subprocess.run(["ollama", "ps"], capture_output=True, text=True).stdout


def perf(resp) -> dict:
    ev, ed = resp.get("eval_count", 0), resp.get("eval_duration", 1)
    return {"wall_s": round(resp["_wall_s"], 3), "eval_count": ev,
            "prompt_eval_count": resp.get("prompt_eval_count"),
            "prompt_eval_s": round(resp.get("prompt_eval_duration", 0) / 1e9, 3),
            "eval_s": round(ed / 1e9, 3),
            "tok_s": round(ev / (ed / 1e9), 1) if ed else None}


def pct(xs, p):
    xs = sorted(xs)
    k = (len(xs) - 1) * p / 100
    f, c = math.floor(k), math.ceil(k)
    return xs[f] if f == c else xs[f] + (xs[c] - xs[f]) * (k - f)


def latency_stats(perfs):
    w = [p["wall_s"] for p in perfs]
    t = [p["tok_s"] for p in perfs if p["tok_s"]]
    return {"n": len(w), "p50_s": round(pct(w, 50), 2), "p95_s": round(pct(w, 95), 2),
            "max_s": round(max(w), 2),
            "prompt_eval_s_median": round(statistics.median(p.get("prompt_eval_s", 0) for p in perfs), 2),
            "eval_s_median": round(statistics.median(p.get("eval_s", 0) for p in perfs), 2),
            "tok_s_median": round(statistics.median(t), 1),
            "out_tokens_median": statistics.median(p["eval_count"] for p in perfs)}


# --- normalisation & scoring ----------------------------------------------------
TO_MIN = {"minute": 1, "hour": 60}
TO_DAY = {"day": 1, "week": 7}
TO_MON = {"month": 1, "year": 12}


def canon_amount(n, unit):
    if n is None or unit is None:
        return None
    for table, tag in ((TO_MIN, "min"), (TO_DAY, "day"), (TO_MON, "mon")):
        if unit in table:
            return (round(float(n) * table[unit], 3), tag)
    return (n, unit)


def normalize(e: dict) -> dict:
    """Semantic fields only; defaults made explicit so equivalent encodings compare equal."""
    e = {k: v for k, v in e.items() if v not in (None, "", [], False) and k != "raw_span"}
    if "offset_n" in e or "offset_unit" in e:
        e["offset"] = canon_amount(e.pop("offset_n", None), e.pop("offset_unit", None))
    if "duration_n" in e or "duration_unit" in e:
        e["duration"] = canon_amount(e.pop("duration_n", None), e.pop("duration_unit", None))
    if ("weekday" in e or "period" in e) and "which" not in e:
        e["which"] = "nearest" if "weekday" in e else "this"
    if e.get("period") and e.get("which") == "nearest":
        e["which"] = "this"
    if "freq" in e:
        e.setdefault("interval", 1)
    if "by_weekday" in e:
        e["by_weekday"] = sorted(set(e["by_weekday"]), key=WD.index)
    if e.get("kind") == "none":
        e = {"kind": "none"}
    return e


def field_diff(gold: dict, pred: dict) -> list[str]:
    g, p = normalize(gold), normalize(pred)
    return sorted(k for k in set(g) | set(p) if g.get(k) != p.get(k))


# --- reference resolver (stand-in for the Rust/jiff resolver) -------------------
def _next_weekday(d0: dt.date, wd: int, which: str) -> dt.date:
    monday = d0 - dt.timedelta(days=d0.weekday())
    if which == "this":
        return monday + dt.timedelta(days=wd)
    if which == "next":
        return monday + dt.timedelta(days=7 + wd)
    delta = (wd - d0.weekday()) % 7 or 7  # nearest strictly-future
    return d0 + dt.timedelta(days=delta)


def _add_months(d: dt.date, n: int) -> dt.date:
    m = d.month - 1 + n
    y, m = d.year + m // 12, m % 12 + 1
    import calendar
    return d.replace(year=y, month=m, day=min(d.day, calendar.monthrange(y, m)[1]))


def _explicit_date(day, month, year, today):
    month = month or today.month
    y = year or today.year
    d = dt.date(y, month, day)
    if year is None and d < today:
        d = dt.date(y + 1, month, day)
    return d


def _period(period, which, edge, today):
    import calendar
    nxt = which == "next"
    if period in ("week", "weekend"):
        mon = today - dt.timedelta(days=today.weekday()) + dt.timedelta(days=7 * nxt)
        if period == "weekend":
            return mon + dt.timedelta(days=6 if edge == "end" else 5)
        return mon + dt.timedelta(days=6 if edge == "end" else 0)
    if period == "month":
        first = _add_months(today.replace(day=1), int(nxt))
        return first.replace(day=calendar.monthrange(first.year, first.month)[1]) if edge == "end" else first
    if period == "quarter":
        q0 = (today.month - 1) // 3 * 3 + 1
        first = _add_months(today.replace(month=q0, day=1), 3 * nxt)
        last = _add_months(first, 2)
        return last.replace(day=calendar.monthrange(last.year, last.month)[1]) if edge == "end" else first
    if period == "year":
        y = today.year + nxt
        return dt.date(y, 12, 31) if edge == "end" else dt.date(y, 1, 1)
    raise ValueError(period)


def resolve(e: dict, now: dt.datetime = NOW):
    """Return a comparable canonical value. Point kinds -> (date, time|None)."""
    e = {k: v for k, v in e.items() if v not in (None, "", [])}
    kind = e.get("kind")
    today = now.date()
    if kind == "none":
        return ("none",)
    if kind == "duration":
        return ("duration", canon_amount(e.get("duration_n"), e.get("duration_unit")))
    if kind == "recurrence":
        n = normalize(e)
        return ("rrule", n.get("freq"), n.get("interval"), tuple(n.get("by_weekday", [])),
                n.get("nth"), n.get("by_monthday"), n.get("time"))
    tm = e.get("time") or PREFS.get(e.get("part_of_day"))
    if "offset_n" in e and e.get("offset_unit") in ("minute", "hour"):
        t = now + dt.timedelta(minutes=float(e["offset_n"]) * TO_MIN[e["offset_unit"]])
        start = (t.date(), t.strftime("%H:%M"))
    else:
        if "day" in e:
            d = _explicit_date(e["day"], e.get("month"), e.get("year"), today)
        elif "offset_n" in e:
            u, n = e.get("offset_unit"), float(e["offset_n"])
            if u in TO_DAY:
                d = (now + dt.timedelta(days=n * TO_DAY[u])).date()
            else:
                d = _add_months(today, int(round(n * TO_MON[u])))
        elif "weekday" in e:
            d = _next_weekday(today, WD.index(e["weekday"]), e.get("which", "nearest"))
        elif "period" in e:
            d = _period(e["period"], e.get("which", "this"), e.get("edge"), today)
        else:
            d = today
        start = (d, tm)
    if kind != "range":
        return ("point",) + start
    d0 = start[0]
    if "end_day" in e:
        d1 = _explicit_date(e["end_day"], e.get("end_month") or d0.month, None, d0)
    elif "end_weekday" in e:
        d1 = d0 + dt.timedelta(days=(WD.index(e["end_weekday"]) - d0.weekday()) % 7)
    else:
        d1 = d0
    return ("range",) + start + (d1, e.get("end_time"))


def safe_resolve(e):
    try:
        return resolve(e)
    except Exception as ex:  # noqa: BLE001
        return ("error", repr(ex))


def load_dataset():
    return [json.loads(l) for l in (HERE / "dataset.jsonl").read_text().splitlines() if l.strip()]


def warmup(model):
    chat(model, [{"role": "user", "content": "ok"}], fmt={"type": "object", "properties": {"a": {"type": "string"}}})


# --- experiments ----------------------------------------------------------------
def run_extract(model: str):
    data = load_dataset()
    warmup(model)
    rows, perfs = [], []
    for it in data:
        msgs = [{"role": "system", "content": EXTRACT_SYSTEM},
                {"role": "user", "content": f"{NOW_LINE}\nТекст: «{it['text']}»"}]
        resp = chat(model, msgs, fmt=SCHEMA)
        raw = resp["message"]["content"]
        try:
            pred = json.loads(raw)
            valid = isinstance(pred, dict) and pred.get("kind") in KINDS
        except json.JSONDecodeError:
            pred, valid = {}, False
        gold = it["gold"]
        diff = field_diff(gold, pred) if valid else ["<invalid>"]
        rg, rp = safe_resolve(gold), safe_resolve(pred) if valid else ("invalid",)
        p = perf(resp)
        perfs.append(p)
        rows.append({"id": it["id"], "lang": it["lang"], "text": it["text"], "kind": gold["kind"],
                     "gold": gold, "pred": pred, "raw": raw, "valid": valid,
                     "kind_ok": pred.get("kind") == gold["kind"], "exact": not diff, "diff": diff,
                     "resolved_ok": rg == rp, "resolved_gold": str(rg), "resolved_pred": str(rp), **p})
        mark = "OK " if not diff else ("RES" if rg == rp else "ERR")
        print(f"{mark} {it['id']} {p['wall_s']:5.2f}s {it['text'][:45]:45} {diff}", flush=True)
    ps = ollama_ps()
    summary = summarize(rows, perfs)
    summary["ollama_ps"] = ps
    out = {"model": model, "now": NOW.isoformat(), "summary": summary, "rows": rows}
    path = RESULTS / f"extract_{model.replace(':', '_').replace('/', '_')}.json"
    path.write_text(json.dumps(out, ensure_ascii=False, indent=1, default=str))
    print(json.dumps(summary, ensure_ascii=False, indent=1))
    print("->", path)


def summarize(rows, perfs):
    def acc(rs, key):
        return round(sum(r[key] for r in rs) / len(rs), 3) if rs else None
    by_kind = {}
    for k in KINDS:
        rs = [r for r in rows if r["kind"] == k]
        if rs:
            by_kind[k] = {"n": len(rs), "exact": acc(rs, "exact"), "resolved": acc(rs, "resolved_ok"),
                          "kind": acc(rs, "kind_ok")}
    by_lang = {l: {"n": len(rs), "exact": acc(rs, "exact"), "resolved": acc(rs, "resolved_ok")}
               for l in ("ru", "en") for rs in [[r for r in rows if r["lang"] == l]]}
    fields = {}
    for r in rows:
        for f in r["diff"]:
            fields[f] = fields.get(f, 0) + 1
    return {"n": len(rows), "json_valid": acc(rows, "valid"), "kind_acc": acc(rows, "kind_ok"),
            "exact": acc(rows, "exact"), "resolved": acc(rows, "resolved_ok"),
            "by_kind": by_kind, "by_lang": by_lang, "field_errors": dict(sorted(fields.items(), key=lambda x: -x[1])),
            "latency": latency_stats(perfs)}


def run_antipattern(model: str, calendar: bool, think: bool):
    data = {it["id"]: it for it in load_dataset()}
    warmup(model)
    rows, perfs = [], []
    ctx = NOW_LINE + ("\n" + mini_calendar() if calendar else "")
    for i in ANTI_IDS:
        it = data[i]
        exp = resolve(it["gold"])
        exp_date, exp_time = exp[1].isoformat(), exp[2]
        if it["gold"].get("offset_unit") in ("day", "week", "month") and not it["gold"].get("time") \
                and not it["gold"].get("part_of_day"):
            exp_time = None
        msgs = [{"role": "system", "content": ANTI_SYSTEM},
                {"role": "user", "content": f"{ctx}\nЗаметка: «{it['text']}»"}]
        resp = chat(model, msgs, fmt=ANTI_SCHEMA, think=think, timeout=600)
        try:
            pred = json.loads(resp["message"]["content"])
        except json.JSONDecodeError:
            pred = {}
        date_ok = pred.get("date") == exp_date
        time_ok = exp_time is None or pred.get("time") == exp_time
        p = perf(resp)
        perfs.append(p)
        rows.append({"id": i, "text": it["text"], "expected": {"date": exp_date, "time": exp_time},
                     "pred": pred, "date_ok": date_ok, "ok": date_ok and time_ok, **p})
        print(f"{'OK ' if date_ok and time_ok else 'ERR'} {i} {it['text'][:45]:45} exp={exp_date} {exp_time} got={pred}", flush=True)
    summary = {"n": len(rows), "date_acc": round(sum(r["date_ok"] for r in rows) / len(rows), 3),
               "datetime_acc": round(sum(r["ok"] for r in rows) / len(rows), 3),
               "calendar": calendar, "think": think, "latency": latency_stats(perfs)}
    tag = ("_cal" if calendar else "") + ("_think" if think else "")
    path = RESULTS / f"antipattern_{model.replace(':', '_').replace('/', '_')}{tag}.json"
    path.write_text(json.dumps({"model": model, "summary": summary, "rows": rows}, ensure_ascii=False, indent=1))
    print(json.dumps(summary, ensure_ascii=False, indent=1))
    print("->", path)


TOOLS = [
    {"type": "function", "function": {
        "name": "time.resolve",
        "description": "Resolve a natural-language date/time expression (RU/EN) to an absolute datetime. Use whenever a date must be computed.",
        "parameters": {"type": "object", "properties": {
            "text": {"type": "string", "description": "the temporal expression, e.g. 'в следующий четверг после обеда'"}},
            "required": ["text"]}}},
    {"type": "function", "function": {
        "name": "gtd.capture",
        "description": "Add an item to the GTD inbox.",
        "parameters": {"type": "object", "properties": {
            "title": {"type": "string", "description": "short action, without the date part"},
            "when": {"type": "string", "description": "temporal expression verbatim from the user, if any"}},
            "required": ["title"]}}},
]

TOOL_SYSTEM = (NOW_LINE + "\nТы личный ассистент. Даты никогда не вычисляй сам — только через time.resolve. "
               "Новые задачи и напоминания заноси через gtd.capture (поле when — временное выражение дословно). "
               "Если инструмент не нужен — просто ответь.")

# expected: set of tool names that must be called; arg checks are substrings (case-insensitive)
TOOL_CASES = [
    ("Добавь задачу: позвонить Олегу в следующий четверг после обеда", {"gtd.capture"}, {"gtd.capture": {"title": "олег", "when": "четверг"}}),
    ("Какое число будет через полторы недели?", {"time.resolve"}, {"time.resolve": {"text": "полтор"}}),
    ("Запиши: купить молоко", {"gtd.capture"}, {"gtd.capture": {"title": "молок"}}),
    ("Какой день недели будет 15 января?", {"time.resolve"}, {"time.resolve": {"text": "15 январ"}}),
    ("Напомни послезавтра в полдевятого сходить в банк", {"gtd.capture"}, {"gtd.capture": {"title": "банк", "when": "послезавтра"}}),
    ("Привет! Как дела?", set(), {}),
    ("Add to my inbox: renew passport by the end of the quarter", {"gtd.capture"}, {"gtd.capture": {"title": "passport", "when": "quarter"}}),
    ("What date is next Friday?", {"time.resolve"}, {"time.resolve": {"text": "friday"}}),
    ("Объясни, что такое метод GTD, в двух предложениях", set(), {}),
    ("Когда наступят эти выходные? Назови даты.", {"time.resolve"}, {"time.resolve": {"text": "выходн"}}),
]


def run_tools(model: str):
    warmup(model)
    rows, perfs = [], []
    for text, exp_names, checks in TOOL_CASES:
        resp = chat(model, [{"role": "system", "content": TOOL_SYSTEM}, {"role": "user", "content": text}], tools=TOOLS)
        calls = [{"name": c["function"]["name"], "args": c["function"].get("arguments", {})}
                 for c in resp["message"].get("tool_calls") or []]
        names = {c["name"] for c in calls}
        args_ok = True
        for name, want in checks.items():
            got = next((c["args"] for c in calls if c["name"] == name), {})
            for k, sub in want.items():
                if sub.lower() not in str(got.get(k, "")).lower():
                    args_ok = False
        ok = names == exp_names and args_ok
        p = perf(resp)
        perfs.append(p)
        rows.append({"text": text, "expected": sorted(exp_names), "calls": calls,
                     "content": resp["message"].get("content", "")[:300], "names_ok": names == exp_names,
                     "args_ok": args_ok, "ok": ok, **p})
        print(f"{'OK ' if ok else 'ERR'} {text[:50]:50} -> {calls} {resp['message'].get('content','')[:80]!r}", flush=True)
    summary = {"n": len(rows), "acc": sum(r["ok"] for r in rows) / len(rows),
               "names_acc": sum(r["names_ok"] for r in rows) / len(rows), "latency": latency_stats(perfs)}
    path = RESULTS / f"tools_{model.replace(':', '_').replace('/', '_')}.json"
    path.write_text(json.dumps({"model": model, "summary": summary, "rows": rows}, ensure_ascii=False, indent=1))
    print(json.dumps(summary, ensure_ascii=False, indent=1))


def selftest():
    """Sanity-check the reference resolver against hand-computed values."""
    data = {it["id"]: it for it in load_dataset()}
    expect = {"r19": "2026-12-10", "r20": "2026-12-04", "r25": "2026-12-08", "r28": "2026-12-11",
              "r11": "2026-12-11", "r16": "2027-01-01", "r50": "2026-12-31", "r51": "2026-12-05",
              "r02": "2026-12-28", "r06": "2027-02-03", "r10": "2026-12-03", "r22": "2026-12-05",
              "r23": "2026-12-07", "r26": "2026-12-03", "r13": "2026-12-01"}
    bad = 0
    for i, d in expect.items():
        got = resolve(data[i]["gold"])
        if got[1].isoformat() != d:
            bad += 1
            print("MISMATCH", i, got, d)
    for it in data.values():
        r = resolve(it["gold"])
        assert r[0] != "error", it
        assert field_diff(it["gold"], it["gold"]) == []
    print("selftest", "ok" if not bad else f"{bad} bad")
    for i in ANTI_IDS:
        print(i, resolve(data[i]["gold"])[1:], data[i]["text"])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["extract", "antipattern", "tools", "selftest"])
    ap.add_argument("--model", default="qwen3.5:4b")
    ap.add_argument("--calendar", action="store_true")
    ap.add_argument("--think", action="store_true")
    a = ap.parse_args()
    RESULTS.mkdir(exist_ok=True)
    {"extract": lambda: run_extract(a.model), "antipattern": lambda: run_antipattern(a.model, a.calendar, a.think),
     "tools": lambda: run_tools(a.model), "selftest": selftest}[a.cmd]()


if __name__ == "__main__":
    sys.exit(main())
