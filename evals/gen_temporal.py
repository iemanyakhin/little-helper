#!/usr/bin/env python3
"""Generate evals/temporal-ru-en.jsonl (spec: temporal, "Evaluation set").

Each case is a phrase with its gold TemporalExpr, said at a fixed "now" in a zone. The
expected value is computed by an independent resolver: resolve.py of the public skill
`temporal-extract-compute` (little-helper-skills), so the Rust resolver is checked against
another implementation instead of against itself. The repository does not depend on it: the
generated file is committed; rerun this only to change the set.

Usage:
  python3 evals/gen_temporal.py --resolver ~/Projects/little-helper-skills/.agents/skills/temporal-extract-compute/scripts/resolve.py

Differences from the skill's defaults are passed as preferences to resolve.py:
night = 23:00 (spec: temporal, "Deterministic resolver").
"""

import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "temporal-ru-en.jsonl")

SPEC_PREFS = {"part_of_day": {"night": "23:00"}}

# Fixed moments: month and year ends, a leap year, DST switches, weekends.
MSK = "Europe/Moscow"
NOWS = {
    "tue": ("2026-12-01T09:48:00+03:00", MSK),  # Tuesday morning
    "yearend": ("2026-12-31T10:00:00+03:00", MSK),  # Thursday, last day of the year
    "monthend": ("2027-01-31T12:00:00+03:00", MSK),  # Sunday, month end
    "leap": ("2028-02-28T18:30:00+03:00", MSK),  # Monday evening before 29 Feb
    "fri": ("2026-12-04T17:15:00+03:00", MSK),  # Friday evening
    "sun": ("2026-12-06T11:00:00+03:00", MSK),  # Sunday
    "mon": ("2026-11-30T08:00:00+03:00", MSK),  # Monday early
    "wed": ("2027-06-16T13:20:00+03:00", MSK),  # Wednesday, mid-year
}
GENERAL = ["tue", "yearend", "monthend", "leap", "fri", "sun", "mon", "wed"]
DST = {
    "berlin_spring": ("2027-03-27T20:00:00+01:00", "Europe/Berlin"),
    "berlin_spring_noon": ("2026-03-28T12:00:00+01:00", "Europe/Berlin"),
    "berlin_fall": ("2027-10-30T21:00:00+02:00", "Europe/Berlin"),
    "ny_fall": ("2026-10-31T20:00:00-04:00", "America/New_York"),
    "ny_spring": ("2027-03-13T22:30:00-05:00", "America/New_York"),
}


def rel(days=None, weeks=None, months=None, years=None, hours=None, minutes=None, **kw):
    off = {k: v for k, v in dict(years=years, months=months, weeks=weeks, days=days,
                                 hours=hours, minutes=minutes).items() if v is not None}
    return dict(kind="relative", offset=off, **kw)


def wd(day, which=None, **kw):
    e = dict(kind="weekday", weekday=day, **kw)
    if which:
        e["which"] = which
    return e


def ab(date=None, **kw):
    e = dict(kind="absolute", **kw)
    if date is not None:
        e["date"] = date
    return e


def pod(p, **kw):
    return dict(kind="part_of_day", part_of_day=p, **kw)


def per(p):
    return dict(kind="range", period=p)


def dl(d, which=None, **kw):
    e = dict(kind="vague_deadline", deadline=d, **kw)
    if which:
        e["which"] = which
    return e


def rec(freq, **kw):
    return dict(kind="recurrence", freq=freq, **kw)


def dur(**kw):
    return dict(kind="duration", duration=kw)


WEEKDAYS5 = ["mon", "tue", "wed", "thu", "fri"]

# (category, text, gold expression, now keys or None = rotate over GENERAL)
PHRASES = [
    # --- relative days and offsets (RU)
    ("relative", "сегодня", rel(days=0), None),
    ("relative", "завтра", rel(days=1), None),
    ("relative", "послезавтра", rel(days=2), None),
    ("relative", "вчера", rel(days=-1), None),
    ("relative", "позавчера", rel(days=-2), None),
    ("relative", "через 3 дня", rel(days=3), None),
    ("relative", "через 10 дней", rel(days=10), None),
    ("relative", "через неделю", rel(weeks=1), None),
    ("relative", "через 2 недели", rel(weeks=2), None),
    ("relative", "через две недели", rel(weeks=2), None),
    ("relative", "через месяц", rel(months=1), None),
    ("relative", "через 3 месяца", rel(months=3), None),
    ("relative", "через полгода", rel(months=6), None),
    ("relative", "через год", rel(years=1), None),
    ("relative", "через 2 часа", rel(hours=2), None),
    ("relative", "через полчаса", rel(minutes=30), None),
    ("relative", "через 15 минут", rel(minutes=15), None),
    ("relative", "через час", rel(hours=1), None),
    ("relative", "через 2 часа 30 минут", rel(hours=2, minutes=30), None),
    ("relative", "3 дня назад", rel(days=-3), None),
    ("relative", "неделю назад", rel(weeks=-1), None),
    ("relative", "месяц назад", rel(months=-1), None),
    # --- colloquial Russian handled by rules
    ("colloquial", "через полторы недели", rel(weeks=1.5), None),
    ("colloquial", "через полтора месяца", rel(months=1.5), None),
    ("colloquial", "через пару дней", rel(days=2), None),
    ("colloquial", "через полтора часа", rel(hours=1.5), None),
    ("colloquial", "послезавтра в полдевятого", rel(days=2, time="08:30", hour12=True), None),
    ("colloquial", "послезавтра в полдевятого вечера", rel(days=2, time="08:30", part_of_day="evening"), None),
    ("colloquial", "завтра без четверти три", rel(days=1, time="02:45", hour12=True), None),
    ("colloquial", "завтра в четверть пятого дня", rel(days=1, time="04:15", part_of_day="afternoon"), None),
    ("colloquial", "без пяти шесть вечера", ab(time="05:55", part_of_day="evening"), None),
    ("colloquial", "в половине восьмого утра", ab(time="07:30", part_of_day="morning"), None),
    ("colloquial", "в эти выходные", per("this_weekend"), None),
    ("colloquial", "на выходных", per("this_weekend"), None),
    ("colloquial", "к концу квартала", dl("end_of_quarter"), None),
    ("colloquial", "каждый второй вторник месяца", rec("monthly", byday=["tue"], ordinal=2), None),
    # --- relative with a time of day
    ("time_of_day", "завтра в 9 утра", rel(days=1, time="09:00", part_of_day="morning"), None),
    ("time_of_day", "завтра утром", rel(days=1, part_of_day="morning"), None),
    ("time_of_day", "завтра вечером", rel(days=1, part_of_day="evening"), None),
    ("time_of_day", "сегодня вечером", rel(days=0, part_of_day="evening"), None),
    ("time_of_day", "завтра в 15:30", rel(days=1, time="15:30"), None),
    ("time_of_day", "завтра в полдень", rel(days=1, time="12:00"), None),
    ("time_of_day", "сегодня в полночь", rel(days=0, time="24:00"), None),
    ("time_of_day", "через неделю в 10:00", rel(weeks=1, time="10:00"), None),
    ("time_of_day", "завтра в 8", rel(days=1, time="08:00", hour12=True), None),
    ("time_of_day", "завтра в 11 вечера", rel(days=1, time="11:00", part_of_day="evening"), None),
    ("time_of_day", "завтра в 2 ночи", rel(days=1, time="02:00", part_of_day="night"), None),
    ("time_of_day", "послезавтра после обеда", rel(days=2, part_of_day="afternoon"), None),
    ("time_of_day", "завтра в обед", rel(days=1, part_of_day="noon"), None),
    # --- weekdays (RU)
    ("weekday", "в пятницу", wd("fri"), None),
    ("weekday", "в эту пятницу", wd("fri", "this"), None),
    ("weekday", "в следующую пятницу", wd("fri", "next"), None),
    ("weekday", "в прошлую пятницу", wd("fri", "last"), None),
    ("weekday", "в понедельник", wd("mon"), None),
    ("weekday", "в следующий понедельник", wd("mon", "next"), None),
    ("weekday", "в следующий четверг после обеда", wd("thu", "next", part_of_day="afternoon"), None),
    ("weekday", "во вторник", wd("tue"), None),
    ("weekday", "в среду в 10:00", wd("wed", time="10:00"), None),
    ("weekday", "в субботу утром", wd("sat", part_of_day="morning"), None),
    ("weekday", "в воскресенье вечером", wd("sun", part_of_day="evening"), None),
    ("weekday", "через неделю в четверг", wd("thu", week_offset=1), None),
    ("weekday", "в четверг на следующей неделе", wd("thu", week_offset=1), None),
    ("weekday", "в эту субботу в 11", wd("sat", "this", time="11:00", hour12=True), None),
    ("weekday", "к понедельнику", wd("mon"), None),
    ("weekday", "в ближайшую среду", wd("wed", "nearest"), None),
    # --- clock times
    ("clock", "в 15:30", ab(time="15:30"), None),
    ("clock", "в 8", ab(time="08:00", hour12=True), None),
    ("clock", "в 8 утра", ab(time="08:00", part_of_day="morning"), None),
    ("clock", "в 11 вечера", ab(time="11:00", part_of_day="evening"), None),
    ("clock", "в полдень", ab(time="12:00"), None),
    ("clock", "в полдевятого утра", ab(time="08:30", part_of_day="morning"), None),
    ("clock", "без четверти три", ab(time="02:45", hour12=True), None),
    ("clock", "в 2 часа дня", ab(time="02:00", part_of_day="afternoon"), None),
    ("clock", "в 9 часов вечера", ab(time="09:00", part_of_day="evening"), None),
    ("clock", "в 21:00", ab(time="21:00"), None),
    # --- parts of the day
    ("part_of_day", "утром", pod("morning"), None),
    ("part_of_day", "вечером", pod("evening"), None),
    ("part_of_day", "после обеда", pod("afternoon"), None),
    ("part_of_day", "ночью", pod("night"), None),
    ("part_of_day", "в обед", pod("noon"), None),
    # --- absolute dates
    ("absolute", "3 декабря", ab({"month": 12, "day": 3}), None),
    ("absolute", "15 января", ab({"month": 1, "day": 15}), None),
    ("absolute", "31-го", ab({"day": 31}), None),
    ("absolute", "15-го числа", ab({"day": 15}), None),
    ("absolute", "29 февраля", ab({"month": 2, "day": 29}), None),
    ("absolute", "1 марта 2027 года", ab({"year": 2027, "month": 3, "day": 1}), None),
    ("absolute", "29 февраля 2027", ab({"year": 2027, "month": 2, "day": 29}), None),
    ("absolute", "03.12", ab({"month": 12, "day": 3}), None),
    ("absolute", "25.12.2026", ab({"year": 2026, "month": 12, "day": 25}), None),
    ("absolute", "8 марта в 10:00", ab({"month": 3, "day": 8}, time="10:00"), None),
    ("absolute", "1 января в полночь", ab({"month": 1, "day": 1}, time="24:00"), None),
    ("absolute", "2027-01-15", ab("2027-01-15"), None),
    ("absolute", "31 декабря в 23:59", ab({"month": 12, "day": 31}, time="23:59"), None),
    ("absolute", "пятнадцатого декабря", ab({"month": 12, "day": 15}), None),
    # --- named periods
    ("period", "на этой неделе", per("this_week"), None),
    ("period", "на следующей неделе", per("next_week"), None),
    ("period", "в следующие выходные", per("next_weekend"), None),
    ("period", "в этом месяце", per("this_month"), None),
    ("period", "в следующем месяце", per("next_month"), None),
    ("period", "в этом квартале", per("this_quarter"), None),
    ("period", "в следующем году", per("next_year"), None),
    # --- deadlines
    ("deadline", "к концу дня", dl("end_of_day"), None),
    ("deadline", "к концу недели", dl("end_of_week"), None),
    ("deadline", "к концу следующей недели", dl("end_of_week", "next"), None),
    ("deadline", "к концу месяца", dl("end_of_month"), None),
    ("deadline", "до конца года", dl("end_of_year"), None),
    ("deadline", "в конце следующего месяца", dl("end_of_month", "next"), None),
    ("deadline", "к вечеру", dl("end_of_day"), None),
    # --- ranges and durations
    ("range", "завтра с 10 до 12", dict(kind="range", start=rel(days=1, time="10:00", hour12=True), end={"time": "12:00", "hour12": True}), None),
    ("range", "с 5 по 10 декабря", dict(kind="range", start=ab({"month": 12, "day": 5}), end=ab({"month": 12, "day": 10})), None),
    ("range", "в пятницу с 15:00 на 2 часа", dict(kind="range", start=wd("fri", time="15:00"), duration={"hours": 2}), None),
    ("range", "с 2 до 4 дня", dict(kind="range", start=ab(time="02:00", part_of_day="afternoon"), end={"time": "04:00", "part_of_day": "afternoon"}), None),
    ("duration", "полтора часа", dur(hours=1.5), None),
    ("duration", "на 2 недели", dur(weeks=2), None),
    ("duration", "3 дня", dur(days=3), None),
    # --- recurrences
    ("recurrence", "каждый день в 7:30", rec("daily", time="07:30"), None),
    ("recurrence", "по будням в 9 утра", rec("weekly", byday=WEEKDAYS5, time="09:00", part_of_day="morning"), None),
    ("recurrence", "каждый вторник", rec("weekly", byday=["tue"]), None),
    ("recurrence", "каждый второй вторник", rec("weekly", interval=2, byday=["tue"]), None),
    ("recurrence", "каждый второй вторник месяца в 10:00", rec("monthly", byday=["tue"], ordinal=2, time="10:00"), None),
    ("recurrence", "в последнюю пятницу месяца", rec("monthly", byday=["fri"], ordinal=-1), None),
    ("recurrence", "каждое 15-е число", rec("monthly", bymonthday=15), None),
    ("recurrence", "по понедельникам и средам", rec("weekly", byday=["mon", "wed"]), None),
    ("recurrence", "каждые 3 дня", rec("daily", interval=3), None),
    ("recurrence", "раз в две недели", rec("weekly", interval=2), None),
    ("recurrence", "каждое утро", rec("daily", part_of_day="morning"), None),
    ("recurrence", "ежемесячно", rec("monthly"), None),
    ("recurrence", "каждый понедельник в 10 утра", rec("weekly", byday=["mon"], time="10:00", part_of_day="morning"), None),
    # --- other zones
    ("zone", "в 15:00 по Берлину", ab(time="15:00", tz="Europe/Berlin"), None),
    ("zone", "в 10 утра по Нью-Йорку", ab(time="10:00", part_of_day="morning", tz="America/New_York"), None),
    ("zone", "3pm ET", ab(time="03:00", part_of_day="afternoon", tz="America/New_York"), None),
    # --- English
    ("english", "tomorrow", rel(days=1), None),
    ("english", "today at 5pm", rel(days=0, time="05:00", part_of_day="afternoon"), None),
    ("english", "tomorrow at 8am", rel(days=1, time="08:00", part_of_day="morning"), None),
    ("english", "in 3 days", rel(days=3), None),
    ("english", "in two weeks at 10am", rel(weeks=2, time="10:00", part_of_day="morning"), None),
    ("english", "in 3 hours", rel(hours=3), None),
    ("english", "a week ago", rel(weeks=-1), None),
    ("english", "next Tuesday", wd("tue", "next"), None),
    ("english", "next Friday", wd("fri", "next"), None),
    ("english", "this Monday", wd("mon", "this"), None),
    ("english", "on Friday", wd("fri"), None),
    ("english", "last Friday", wd("fri", "last"), None),
    ("english", "Friday 3pm for 2 hours", dict(kind="range", start=wd("fri", time="03:00", part_of_day="afternoon"), duration={"hours": 2}), None),
    ("english", "tomorrow morning", rel(days=1, part_of_day="morning"), None),
    ("english", "tonight", rel(days=0, part_of_day="evening"), None),
    ("english", "at 3", ab(time="03:00", hour12=True), None),
    ("english", "at noon", ab(time="12:00"), None),
    ("english", "December 25", ab({"month": 12, "day": 25}), None),
    ("english", "Dec 3, 2027", ab({"year": 2027, "month": 12, "day": 3}), None),
    ("english", "Feb 29, 2028 at noon", ab({"year": 2028, "month": 2, "day": 29}, time="12:00"), None),
    ("english", "this weekend", per("this_weekend"), None),
    ("english", "next week", per("next_week"), None),
    ("english", "next month", per("next_month"), None),
    ("english", "by the end of the week", dl("end_of_week"), None),
    ("english", "by the end of the month", dl("end_of_month"), None),
    ("english", "by the end of next quarter", dl("end_of_quarter", "next"), None),
    ("english", "by EOD", dl("end_of_day"), None),
    ("english", "every day at 7:30", rec("daily", time="07:30"), None),
    ("english", "every weekday at 9am", rec("weekly", byday=WEEKDAYS5, time="09:00", part_of_day="morning"), None),
    ("english", "every other Tuesday", rec("weekly", interval=2, byday=["tue"]), None),
    ("english", "every last Friday of the month", rec("monthly", byday=["fri"], ordinal=-1), None),
    ("english", "every month on the 15th", rec("monthly", bymonthday=15), None),
    ("english", "every 2 weeks", rec("weekly", interval=2), None),
    ("english", "2 weeks", dur(weeks=2), None),
    ("english", "half an hour", dur(hours=0.5), None),
    ("english", "the day after tomorrow", rel(days=2), None),
    ("english", "Wednesday at 10:30", wd("wed", time="10:30"), None),
    ("english", "next Monday morning", wd("mon", "next", part_of_day="morning"), None),
    # --- DST switches (wall clock vs elapsed time)
    ("dst", "завтра в 9 утра", rel(days=1, time="09:00", part_of_day="morning"), ["berlin_spring", "berlin_spring_noon", "berlin_fall", "ny_fall", "ny_spring"]),
    ("dst", "через 12 часов", rel(hours=12), ["berlin_spring", "berlin_fall", "ny_fall", "ny_spring"]),
    ("dst", "in 3 hours", rel(hours=3), ["berlin_spring", "ny_fall", "ny_spring"]),
    ("dst", "через сутки", rel(days=1), ["berlin_spring", "ny_fall"]),
    ("dst", "28 марта 2027 в 2:30", ab({"year": 2027, "month": 3, "day": 28}, time="02:30"), ["berlin_spring", "berlin_fall"]),
    ("dst", "31 октября 2027 в 2:30", ab({"year": 2027, "month": 10, "day": 31}, time="02:30"), ["berlin_spring", "berlin_fall"]),
    ("dst", "March 14, 2027 at 2:15 am", ab({"year": 2027, "month": 3, "day": 14}, time="02:15", part_of_day="morning"), ["ny_fall", "ny_spring"]),
    ("dst", "Nov 7, 2027 at 1:30 am", ab({"year": 2027, "month": 11, "day": 7}, time="01:30", part_of_day="morning"), ["ny_fall", "ny_spring"]),
    ("dst", "every day at 9am", rec("daily", time="09:00", part_of_day="morning"), ["ny_spring", "berlin_spring", "ny_fall"]),
    ("dst", "tomorrow at 8am", rel(days=1, time="08:00", part_of_day="morning"), ["ny_fall", "ny_spring", "berlin_fall"]),
]

# Preference variants: the same phrase resolves differently with a stored user rule.
PREF_CASES = [
    ("user_rules", "в следующий четверг после обеда", wd("thu", "next", part_of_day="afternoon"), {"next_weekday_rule": "next_week"}),
    ("user_rules", "в следующий четверг после обеда", wd("thu", "next", part_of_day="afternoon"), {"next_weekday_rule": "nearest"}),
    ("user_rules", "в следующую пятницу", wd("fri", "next"), {"next_weekday_rule": "next_week"}),
    ("user_rules", "next Friday", wd("fri", "next"), {"next_weekday_rule": "nearest"}),
    ("user_rules", "в следующие выходные", per("next_weekend"), {"next_weekday_rule": "next_week"}),
    ("user_rules", "завтра вечером", rel(days=1, part_of_day="evening"), {"part_of_day": {"evening": "20:00"}}),
    ("user_rules", "к концу недели", dl("end_of_week"), {"end_of_week_day": "sun"}),
    ("user_rules", "на этой неделе", per("this_week"), {"week_start": "sun"}),
]

# Phrases the rules do not cover: they need the model (rules: false). Gold expressions are
# what a correct extraction looks like; the model's answer is resolved by code.
MODEL_CASES = [
    ("model", "через неделю после релиза", rel(weeks=1, anchor="2026-12-10"), ["Релиз запланирован на 10 декабря 2026"]),
    ("model", "за 3 дня до дня рождения мамы", rel(days=-3, anchor="2026-12-20"), ["День рождения мамы — 20 декабря"]),
    ("model", "давай в пятницу вечерком", wd("fri", part_of_day="evening"), []),
    ("model", "завтра часиков в десять", rel(days=1, time="10:00", hour12=True), []),
    ("model", "часа через два", rel(hours=2), []),
    ("model", "денька через три", rel(days=3), []),
    ("model", "под вечер в субботу", wd("sat", part_of_day="evening"), []),
    ("model", "first thing tomorrow", rel(days=1, part_of_day="morning"), []),
    ("model", "end of business Friday", wd("fri", time="18:00"), []),
    ("model", "a fortnight from today", rel(weeks=2), []),
    ("model", "the day after the release", rel(days=1, anchor="2026-12-10"), ["The release is on December 10, 2026"]),
    ("model", "в обеденный перерыв в четверг", wd("thu", part_of_day="noon"), []),
]


def load_resolver(path):
    spec = importlib.util.spec_from_file_location("skill_resolve", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def expect_of(out):
    if "error" in out:
        return {"error": True}
    if "ambiguous" in out:
        vals = []
        for c in out["ambiguous"]:
            if "value" in c:
                vals.append(c["value"])
            elif "start" in c:
                vals.append(c["start"])
            else:
                raise SystemExit("unsupported ambiguous candidate: %r" % (c,))
        return {"ambiguous": vals}
    kind = out.get("kind")
    if kind == "range":
        return {"start": out["start"], "end": out["end"]}
    if kind == "duration":
        return {"iso": out["iso"], "seconds": out["seconds"]}
    if kind == "recurrence":
        return {"rrule": out["rrule"], "value": out["value"]}
    e = {"value": out["value"]}
    if "user_value" in out:
        e["user_value"] = out["user_value"]
    return e


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--resolver", required=True, help="path to the skill's scripts/resolve.py")
    args = ap.parse_args()
    r = load_resolver(os.path.expanduser(args.resolver))

    cases = []
    seen = set()

    def add(cid, cat, text, expr, now_key, prefs=None, facts=None, rules=True):
        now, tz = {**NOWS, **DST}[now_key] if isinstance(now_key, str) else now_key
        merged = r.merge_prefs(SPEC_PREFS, prefs or {})
        out = r.resolve(expr, now, tz, merged, "ru")
        key = (text, now, tz, json.dumps(prefs, sort_keys=True))
        if key in seen:
            return
        seen.add(key)
        c = {"id": cid, "category": cat, "lang": "en" if text.isascii() else "ru", "text": text,
             "now": now, "tz": tz}
        if prefs:
            c["prefs"] = prefs
        if facts:
            c["facts"] = facts
        if not rules:
            c["rules"] = False
        c["expr"] = expr
        c["expect"] = expect_of(out)
        cases.append(c)

    # the skill's 74 examples, as they are (expected values recomputed with the spec's prefs)
    examples = os.path.join(os.path.dirname(os.path.dirname(os.path.expanduser(args.resolver))),
                            "assets", "examples.jsonl")
    with open(examples, encoding="utf-8") as fh:
        for line in fh:
            d = json.loads(line)
            expr = {k: v for k, v in d["expr"].items() if k != "raw_span"}
            prefs = d.get("prefs")
            if d["id"] == "dl-eow-sunday-pref":
                # the gold has a 23:59 the text does not say: make it the user's deadline time
                expr.pop("time")
                prefs = dict(prefs, deadline_time="23:59")
            add("skill-" + d["id"], "skill", d["text"], expr, (d["now"], d["tz"]), prefs=prefs)
    for n, (cat, text, expr, nows) in enumerate(PHRASES):
        keys = nows or [GENERAL[(n + k * 3) % len(GENERAL)] for k in range(3)]
        for k in keys:
            add("%s-%03d-%s" % (cat, n, k), cat, text, expr, k)
    for n, (cat, text, expr, prefs) in enumerate(PREF_CASES):
        for k in ["tue", "mon", "fri"]:
            add("%s-%03d-%s" % (cat, n, k), cat, text, expr, k, prefs=prefs)
    for n, (cat, text, expr, facts) in enumerate(MODEL_CASES):
        add("%s-%03d" % (cat, n), cat, text, expr, "tue", facts=facts, rules=False)

    with open(OUT, "w", encoding="utf-8") as fh:
        fh.write("# temporal-ru-en: generated by evals/gen_temporal.py; expected values from the skill's resolve.py\n")
        for c in cases:
            fh.write(json.dumps(c, ensure_ascii=False) + "\n")
    rules = sum(1 for c in cases if c.get("rules", True))
    print("%d cases (%d rule-covered, %d need the model) -> %s" % (len(cases), rules, len(cases) - rules, OUT))


if __name__ == "__main__":
    sys.exit(main())
