//! Answer post-check (spec: temporal, "Answer post-check"): find "weekday + date" pairs in a
//! Russian or English text and correct the weekday when it does not match the date.
//!
//! Shapes (case-insensitive, optional commas/parentheses): `пятница, 3 декабря [2026]`,
//! `в пятницу 3.12`, `пт 03.12.2026`, `3 декабря (чт)`, `3 декабря, четверг`,
//! `Fri, 3 Dec 2026`, `Friday, December 3[, 2026]`, `Dec 3 (Thu)`, `Thu 2026-12-03`. A date
//! without a year takes the year that puts it closest to the reference date.

use jiff::civil::Date;

use crate::cal::wd_index;
use crate::lex::{Token, lex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    RuNom,
    RuAcc,
    RuGen,
    RuShort,
    EnFull,
    EnShort,
}

const RU_NOM: [&str; 7] = [
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
    "воскресенье",
];
const RU_ACC: [&str; 7] = [
    "понедельник",
    "вторник",
    "среду",
    "четверг",
    "пятницу",
    "субботу",
    "воскресенье",
];
const RU_GEN: [&str; 7] = [
    "понедельника",
    "вторника",
    "среды",
    "четверга",
    "пятницы",
    "субботы",
    "воскресенья",
];
const RU_SHORT: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"];
const EN_FULL: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
const EN_SHORT: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

fn weekday_form(w: &str) -> Option<(usize, Form)> {
    let tables: [(&[&str; 7], Form); 6] = [
        (&RU_NOM, Form::RuNom),
        (&RU_ACC, Form::RuAcc),
        (&RU_GEN, Form::RuGen),
        (&RU_SHORT, Form::RuShort),
        (&EN_FULL, Form::EnFull),
        (&EN_SHORT, Form::EnShort),
    ];
    for (t, f) in tables {
        if let Some(i) = t.iter().position(|x| *x == w) {
            return Some((i, f));
        }
    }
    match w {
        "tues" => Some((1, Form::EnShort)),
        "thur" | "thurs" => Some((3, Form::EnShort)),
        _ => None,
    }
}

fn form_word(i: usize, f: Form) -> &'static str {
    match f {
        Form::RuNom => RU_NOM[i],
        Form::RuAcc => RU_ACC[i],
        Form::RuGen => RU_GEN[i],
        Form::RuShort => RU_SHORT[i],
        Form::EnFull => EN_FULL[i],
        Form::EnShort => EN_SHORT[i],
    }
}

/// Month number for a month word (genitive, nominative, short; Russian and English).
pub fn month_of(w: &str) -> Option<i8> {
    const FORMS: [&[&str]; 12] = [
        &["января", "январь", "янв", "january", "jan"],
        &["февраля", "февраль", "фев", "февр", "february", "feb"],
        &["марта", "март", "мар", "march", "mar"],
        &["апреля", "апрель", "апр", "april", "apr"],
        &["мая", "май", "may"],
        &["июня", "июнь", "июн", "june", "jun"],
        &["июля", "июль", "июл", "july", "jul"],
        &["августа", "август", "авг", "august", "aug"],
        &[
            "сентября",
            "сентябрь",
            "сен",
            "сент",
            "september",
            "sept",
            "sep",
        ],
        &["октября", "октябрь", "окт", "october", "oct"],
        &["ноября", "ноябрь", "ноя", "нояб", "november", "nov"],
        &["декабря", "декабрь", "дек", "december", "dec"],
    ];
    FORMS
        .iter()
        .position(|f| f.contains(&w))
        .map(|i| i as i8 + 1)
}

/// One weekday/date pair found in a text.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// Byte span of the whole pair.
    pub start: usize,
    pub end: usize,
    pub date: Date,
    pub stated: usize,
    pub actual: usize,
    pub year_inferred: bool,
    wd_span: (usize, usize),
    form: Form,
}

impl Finding {
    pub fn ok(&self) -> bool {
        self.stated == self.actual
    }
}

/// A correction applied to a text.
#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    pub original: String,
    pub fixed: String,
}

struct DateHit {
    end: usize, // token index after the date
    y: Option<i32>,
    m: i8,
    d: i8,
}

fn day_suffix(t: &[Token], i: usize) -> usize {
    // "3-го", "3-е", "3го", "3rd": returns the index after the suffix
    if let (Some(p), Some(w)) = (t.get(i), t.get(i + 1))
        && p.punct() == Some('-')
        && p.start == t[i - 1].end
        && matches!(w.word(), Some("го" | "е" | "ое" | "й"))
    {
        return i + 2;
    }
    if let Some(w) = t.get(i)
        && w.start == t[i - 1].end
        && matches!(w.word(), Some("го" | "st" | "nd" | "rd" | "th"))
    {
        return i + 1;
    }
    i
}

fn year_at(t: &[Token], i0: usize) -> (Option<i32>, usize) {
    let i = if t.get(i0).and_then(Token::punct) == Some(',') {
        i0 + 1
    } else {
        i0
    };
    match t.get(i) {
        Some(n) if n.digits() == 4 && (1900..2100).contains(&n.num().unwrap_or(0)) => {
            let mut j = i + 1;
            if let Some(w) = t.get(j)
                && matches!(w.word(), Some("г" | "года" | "год"))
            {
                j += 1;
                if t.get(j).and_then(Token::punct) == Some('.') && w.word() == Some("г") {
                    j += 1;
                }
            }
            (Some(n.num().unwrap_or(0) as i32), j)
        }
        _ => (None, i0),
    }
}

fn month_word_at(t: &[Token], i: usize) -> Option<(i8, usize)> {
    let m = month_of(t.get(i)?.word()?)?;
    let mut j = i + 1;
    if t.get(j).and_then(Token::punct) == Some('.') && t[j].start == t[i].end {
        j += 1;
    }
    Some((m, j))
}

fn date_at(t: &[Token], i: usize) -> Option<DateHit> {
    let first = t.get(i)?;
    // 2026-12-03
    if first.digits() == 4
        && t.get(i + 1)?.punct() == Some('-')
        && t.get(i + 2).is_some_and(|x| x.digits() == 2)
        && t.get(i + 3).and_then(Token::punct) == Some('-')
        && t.get(i + 4).is_some_and(|x| x.digits() == 2)
    {
        return Some(DateHit {
            end: i + 5,
            y: Some(first.num()? as i32),
            m: t[i + 2].num()? as i8,
            d: t[i + 4].num()? as i8,
        });
    }
    if let Some(n) = first.num() {
        if first.digits() > 2 || n == 0 || n > 31 {
            return None;
        }
        // 03.12[.2026] / 3/12
        if let Some(sep) = t.get(i + 1).and_then(Token::punct)
            && (sep == '.' || sep == '/')
            && t[i + 1].start == first.end
            && let Some(m) = t
                .get(i + 2)
                .filter(|x| x.digits() <= 2 && x.start == t[i + 1].end)
        {
            let mut end = i + 3;
            let mut y = None;
            if t.get(i + 3).and_then(Token::punct) == Some(sep)
                && let Some(yt) = t.get(i + 4).filter(|x| matches!(x.digits(), 2 | 4))
            {
                let v = yt.num()? as i32;
                y = Some(if yt.digits() == 2 { 2000 + v } else { v });
                end = i + 5;
            }
            if t.get(end)
                .is_some_and(|x| x.num().is_some() && x.start == t[end - 1].end)
            {
                return None;
            }
            return Some(DateHit {
                end,
                y,
                m: m.num()? as i8,
                d: n as i8,
            });
        }
        // 3 декабря 2026 / 3rd of December
        let mut j = day_suffix(t, i + 1);
        if t.get(j).is_some_and(|x| x.is("of")) {
            j += 1;
        }
        let (m, j) = month_word_at(t, j)?;
        let (y, end) = year_at(t, j);
        return Some(DateHit {
            end,
            y,
            m,
            d: n as i8,
        });
    }
    // December 3, 2026
    let (m, j) = month_word_at(t, i)?;
    let dt = t.get(j)?;
    let n = dt.num()?;
    if dt.digits() > 2 || n == 0 || n > 31 {
        return None;
    }
    let j = day_suffix(t, j + 1);
    let (y, end) = year_at(t, j);
    Some(DateHit {
        end,
        y,
        m,
        d: n as i8,
    })
}

fn closest_year(m: i8, d: i8, r: Date) -> Option<Date> {
    let mut best: Option<Date> = None;
    for y in [r.year() - 1, r.year(), r.year() + 1] {
        if let Ok(c) = Date::new(y, m, d) {
            let dist = |x: Date| crate::cal::days_between(r, x).abs();
            if best.is_none_or(|b| dist(c) < dist(b)) {
                best = Some(c);
            }
        }
    }
    best
}

fn finding(
    t: &[Token],
    wd_tok: usize,
    span: (usize, usize),
    hit: &DateHit,
    reference: Date,
) -> Option<Finding> {
    let (stated, form) = weekday_form(t[wd_tok].word()?)?;
    let (date, inferred) = match hit.y {
        Some(y) => (Date::new(i16::try_from(y).ok()?, hit.m, hit.d).ok()?, false),
        None => (closest_year(hit.m, hit.d, reference)?, true),
    };
    Some(Finding {
        start: t[span.0].start,
        end: t[span.1 - 1].end,
        date,
        stated,
        actual: wd_index(date),
        year_inferred: inferred,
        wd_span: (t[wd_tok].start, t[wd_tok].end),
        form,
    })
}

/// All weekday/date pairs in `text`; `reference` picks the year of dates without one.
pub fn check_weekdays(text: &str, reference: Date) -> Vec<Finding> {
    let t = lex(text);
    let mut used: Vec<(usize, usize)> = Vec::new();
    let mut out = Vec::new();
    let free =
        |used: &[(usize, usize)], a: usize, b: usize| used.iter().all(|(s, e)| b <= *s || a >= *e);
    // weekday first
    for i in 0..t.len() {
        if t[i].word().and_then(weekday_form).is_none() {
            continue;
        }
        let mut j = i + 1;
        if t.get(j).and_then(Token::punct) == Some('.') && t[j].start == t[i].end {
            j += 1;
        }
        if t.get(j).and_then(Token::punct) == Some(',') {
            j += 1;
        }
        if t.get(j).is_some_and(|x| x.is("the")) {
            j += 1;
        }
        if let Some(hit) = date_at(&t, j)
            && free(&used, i, hit.end)
            && let Some(f) = finding(&t, i, (i, hit.end), &hit, reference)
        {
            used.push((i, hit.end));
            out.push(f);
        }
    }
    // date first
    for i in 0..t.len() {
        let Some(hit) = date_at(&t, i) else { continue };
        let mut j = hit.end;
        let paren = match t.get(j).and_then(Token::punct) {
            Some(',') => false,
            Some('(') => true,
            _ => continue,
        };
        j += 1;
        if t.get(j)
            .and_then(Token::word)
            .and_then(weekday_form)
            .is_none()
        {
            continue;
        }
        let mut end = j + 1;
        if t.get(end).and_then(Token::punct) == Some('.') && t[end].start == t[j].end {
            end += 1;
        }
        if paren && t.get(end).and_then(Token::punct) == Some(')') {
            end += 1;
        }
        if free(&used, i, end)
            && let Some(f) = finding(&t, j, (i, end), &hit, reference)
        {
            used.push((i, end));
            out.push(f);
        }
    }
    out.sort_by_key(|f| f.start);
    out
}

fn same_case(word: &str, like: &str) -> String {
    let mut chars = like.chars();
    let first_upper = chars.next().is_some_and(char::is_uppercase);
    let all_upper = like.chars().count() > 1 && like.chars().all(|c| !c.is_lowercase());
    if all_upper {
        word.to_uppercase()
    } else if first_upper {
        let mut c = word.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        }
    } else {
        word.to_string()
    }
}

/// Correct every mismatched weekday (the date wins). Returns the new text and the fixes.
pub fn fix_weekdays(text: &str, reference: Date) -> (String, Vec<Fix>) {
    let bad: Vec<Finding> = check_weekdays(text, reference)
        .into_iter()
        .filter(|f| !f.ok())
        .collect();
    if bad.is_empty() {
        return (text.to_string(), Vec::new());
    }
    let mut out = text.to_string();
    let mut fixes = Vec::new();
    for f in bad.iter().rev() {
        let (ws, we) = f.wd_span;
        let word = same_case(form_word(f.actual, f.form), &text[ws..we]);
        let original = text[f.start..f.end].to_string();
        let fixed = format!("{}{}{}", &text[f.start..ws], word, &text[we..f.end]);
        out.replace_range(ws..we, &word);
        fixes.push(Fix { original, fixed });
    }
    fixes.reverse();
    (out, fixes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn wrong_weekday_corrected() {
        // spec scenario "Wrong weekday corrected" (text level; the daemon test checks the journal)
        let (text, fixes) = fix_weekdays("Встреча: пятница, 3 декабря 2026.", d("2026-12-01"));
        assert_eq!(text, "Встреча: четверг, 3 декабря 2026.");
        assert_eq!(
            fixes,
            [Fix {
                original: "пятница, 3 декабря 2026".into(),
                fixed: "четверг, 3 декабря 2026".into()
            }]
        );
    }

    #[test]
    fn shapes() {
        let r = d("2026-12-01");
        let cases = [
            ("в пятницу 3.12", true),
            ("пт 03.12.2026", true),
            ("3 декабря (чт)", false),
            ("3 декабря, четверг", false),
            ("Fri, Dec 3", true),
            ("Thursday, December 3, 2026", false),
            ("Dec 3 (Thu)", false),
            ("Thu 2026-12-03", false),
            ("Friday the 3rd of December", true),
        ];
        for (text, wrong) in cases {
            let f = check_weekdays(text, r);
            assert_eq!(f.len(), 1, "{text}: {f:?}");
            assert_eq!(!f[0].ok(), wrong, "{text}");
            assert_eq!(f[0].date, d("2026-12-03"), "{text}");
        }
        let (t, _) = fix_weekdays("в Пятницу 3.12 и Fri, Dec 3", r);
        assert_eq!(t, "в Четверг 3.12 и Thu, Dec 3");
        assert!(check_weekdays("в 15:30 в пятницу", r).is_empty());
        assert!(check_weekdays("31 ноября, пятница", r).is_empty());
    }
}
