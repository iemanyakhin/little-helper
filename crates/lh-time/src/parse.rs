//! Rule parser for common Russian and English temporal phrases (spec: temporal, "Rules before
//! the model"; design §2). Hand-written: a tokenizer, pattern matchers that turn token runs into
//! atoms (a day word, a weekday, a clock time, an offset, …; longest match wins), and a combiner
//! that joins adjacent atoms into one [`TemporalExpr`]. Words that look temporal but are not
//! covered by any rule ("вечерком", "после релиза", "часа через два") mark an uncovered span:
//! those spans, and only those, go to the model.

use crate::expr::{
    Amounts, DateParts, DateSpec, Deadline, Freq, Kind, PartOfDay, Period, TemporalExpr, Wd, Which,
};
use crate::lex::{Tok, Token, lex};

/// One expression the rules produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Byte span in the input.
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub expr: TemporalExpr,
}

/// A temporal-looking span no rule covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    pub found: Vec<Found>,
    pub uncovered: Vec<Span>,
}

impl Parsed {
    /// Something temporal was found (by rules or as an uncovered span).
    pub fn has_temporal(&self) -> bool {
        !self.found.is_empty() || !self.uncovered.is_empty()
    }

    /// The span to send to the model when the rules do not cover the text: from the first to
    /// the last temporal word (found or uncovered), so the model sees the whole expression.
    pub fn model_span(&self, text: &str) -> Option<Span> {
        if self.uncovered.is_empty() {
            return None;
        }
        let starts = self
            .found
            .iter()
            .map(|f| f.start)
            .chain(self.uncovered.iter().map(|s| s.start));
        let ends = self
            .found
            .iter()
            .map(|f| f.end)
            .chain(self.uncovered.iter().map(|s| s.end));
        let (s, e) = (starts.min()?, ends.max()?);
        Some(Span {
            start: s,
            end: e,
            text: text[s..e].to_string(),
        })
    }

    /// Rules alone produced every expression of the text.
    pub fn fully_covered(&self) -> bool {
        !self.found.is_empty() && self.uncovered.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Clock {
    h: i8,
    m: i8,
    hour12: bool,
    pod: Option<PartOfDay>,
    /// Written so that it cannot be a bare number ("15:30", "3pm", "в 8 утра", "полдевятого").
    explicit: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Atom {
    Day(i64),
    Wd(Wd, Which),
    Clock(Clock),
    Pod(PartOfDay, Option<i64>),
    Offset(Amounts),
    Date(DateParts),
    Period(Period),
    Deadline(Deadline, Which),
    Recur(Box<TemporalExpr>),
    Dur(Amounts),
    TimeRange(Clock, Clock),
    DateRange(DateParts, DateParts),
    Tz(&'static str),
}

#[derive(Debug, Clone)]
struct Hit {
    a: usize,
    b: usize,
    atom: Atom,
}

// ----------------------------------------------------------------------------- vocabulary

const GLUE: &[&str] = &[
    "в",
    "во",
    "на",
    "с",
    "at",
    "on",
    "the",
    "from",
    "около",
    "around",
    "about",
];

fn num_word(w: &str) -> Option<f64> {
    Some(match w {
        "один" | "одна" | "одно" | "одну" | "одного" | "одной" | "one" => {
            1.0
        }
        "два" | "две" | "двух" | "two" => 2.0,
        "три" | "трех" | "three" => 3.0,
        "четыре" | "четырех" | "four" => 4.0,
        "пять" | "пяти" | "five" => 5.0,
        "шесть" | "шести" | "six" => 6.0,
        "семь" | "семи" | "seven" => 7.0,
        "восемь" | "восьми" | "eight" => 8.0,
        "девять" | "девяти" | "nine" => 9.0,
        "десять" | "десяти" | "ten" => 10.0,
        "одиннадцать" | "одиннадцати" | "eleven" => 11.0,
        "двенадцать" | "двенадцати" | "twelve" => 12.0,
        "тринадцать" | "thirteen" => 13.0,
        "четырнадцать" | "fourteen" => 14.0,
        "пятнадцать" | "пятнадцати" | "fifteen" => 15.0,
        "шестнадцать" | "sixteen" => 16.0,
        "семнадцать" | "seventeen" => 17.0,
        "восемнадцать" | "eighteen" => 18.0,
        "девятнадцать" | "nineteen" => 19.0,
        "двадцать" | "двадцати" | "twenty" => 20.0,
        "тридцать" | "тридцати" | "thirty" => 30.0,
        "сорок" | "сорока" | "forty" => 40.0,
        "пятьдесят" | "пятидесяти" | "fifty" => 50.0,
        "полтора" | "полторы" | "полутора" => 1.5,
        "пару" | "пара" | "пары" => 2.0,
        _ => return None,
    })
}

/// Genitive ordinal hour words: "девятого" (часа) = 9 → "полдевятого" = 8:30.
fn hour_ordinal_gen(w: &str) -> Option<i8> {
    Some(match w {
        "первого" => 1,
        "второго" => 2,
        "третьего" => 3,
        "четвертого" => 4,
        "пятого" => 5,
        "шестого" => 6,
        "седьмого" => 7,
        "восьмого" => 8,
        "девятого" => 9,
        "десятого" => 10,
        "одиннадцатого" => 11,
        "двенадцатого" => 12,
        _ => return None,
    })
}

/// Genitive ordinal day words ("пятнадцатого декабря").
fn day_ordinal_gen(w: &str) -> Option<i32> {
    if let Some(h) = hour_ordinal_gen(w) {
        return Some(h as i32);
    }
    Some(match w {
        "тринадцатого" => 13,
        "четырнадцатого" => 14,
        "пятнадцатого" => 15,
        "шестнадцатого" => 16,
        "семнадцатого" => 17,
        "восемнадцатого" => 18,
        "девятнадцатого" => 19,
        "двадцатого" => 20,
        "тридцатого" => 30,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    Years,
    Months,
    Weeks,
    Days,
    Hours,
    Minutes,
}

fn unit(w: &str) -> Option<(Unit, bool)> {
    // (unit, singular form usable without a number: "через неделю")
    Some(match w {
        "минута" | "минуту" | "minute" => (Unit::Minutes, true),
        "минуты" | "минут" | "мин" | "minutes" | "min" | "mins" => {
            (Unit::Minutes, false)
        }
        "час" | "hour" => (Unit::Hours, true),
        "часа" | "часов" | "hours" | "hrs" => (Unit::Hours, false),
        "день" | "сутки" | "day" => (Unit::Days, true),
        "дня" | "дней" | "суток" | "days" => (Unit::Days, false),
        "неделю" | "неделя" | "week" => (Unit::Weeks, true),
        "недели" | "недель" | "weeks" => (Unit::Weeks, false),
        "месяц" | "month" => (Unit::Months, true),
        "месяца" | "месяцев" | "months" => (Unit::Months, false),
        "год" | "year" => (Unit::Years, true),
        "года" | "лет" | "years" => (Unit::Years, false),
        _ => return None,
    })
}

fn amounts_of(u: Unit, v: f64) -> Amounts {
    let mut a = Amounts::default();
    match u {
        Unit::Years => a.years = Some(v),
        Unit::Months => a.months = Some(v),
        Unit::Weeks => a.weeks = Some(v),
        Unit::Days => a.days = Some(v),
        Unit::Hours => a.hours = Some(v),
        Unit::Minutes => a.minutes = Some(v),
    }
    a
}

/// Weekday words: accusative/genitive/dative/nominative (the nominative of feminine days only
/// after a modifier), English full names.
fn weekday_word(w: &str) -> Option<(Wd, bool)> {
    // (weekday, needs a modifier)
    Some(match w {
        "понедельник" | "понедельника" | "понедельнику" | "monday" => {
            (Wd::Mon, false)
        }
        "вторник" | "вторника" | "вторнику" | "tuesday" => (Wd::Tue, false),
        "среду" | "среды" | "среде" | "wednesday" => (Wd::Wed, false),
        "среда" => (Wd::Wed, true),
        "четверг" | "четверга" | "четвергу" | "thursday" => (Wd::Thu, false),
        "пятницу" | "пятницы" | "пятнице" | "friday" => (Wd::Fri, false),
        "пятница" => (Wd::Fri, true),
        "субботу" | "субботы" | "субботе" | "saturday" => (Wd::Sat, false),
        "суббота" => (Wd::Sat, true),
        "воскресенье" | "воскресенья" | "воскресенью" | "sunday" => {
            (Wd::Sun, false)
        }
        _ => return None,
    })
}

/// Plural forms for recurrences: "по понедельникам", "mondays".
fn weekday_plural(w: &str) -> Option<Wd> {
    Some(match w {
        "понедельникам" | "mondays" => Wd::Mon,
        "вторникам" | "tuesdays" => Wd::Tue,
        "средам" | "wednesdays" => Wd::Wed,
        "четвергам" | "thursdays" => Wd::Thu,
        "пятницам" | "fridays" => Wd::Fri,
        "субботам" | "saturdays" => Wd::Sat,
        "воскресеньям" | "sundays" => Wd::Sun,
        _ => return None,
    })
}

fn which_word(w: &str) -> Option<Which> {
    Some(match w {
        "следующий" | "следующую" | "следующее" | "следующая" | "будущий" | "будущую" | "next" => {
            Which::Next
        }
        "этот" | "эту" | "это" | "эта" | "this" => Which::This,
        "прошлый" | "прошлую" | "прошлое" | "прошлая" | "прошедший" | "прошедшую" | "last" => {
            Which::Last
        }
        "ближайший" | "ближайшую" | "ближайшее" | "ближайшая" | "coming" => {
            Which::Nearest
        }
        _ => return None,
    })
}

fn ordinal_word(w: &str) -> Option<i64> {
    Some(match w {
        "первый" | "первую" | "первое" | "first" => 1,
        "второй" | "вторую" | "второе" | "second" => 2,
        "третий" | "третью" | "третье" | "third" => 3,
        "четвертый" | "четвертую" | "четвертое" | "fourth" => 4,
        "пятый" | "пятую" | "пятое" | "fifth" => 5,
        "последний" | "последнюю" | "последнее" | "last" => -1,
        _ => return None,
    })
}

fn month_word(w: &str) -> Option<i32> {
    crate::check::month_of(w).map(i32::from)
}

fn tz_city(w: &str) -> Option<&'static str> {
    Some(match w {
        "москве" | "московскому" => "Europe/Moscow",
        "берлину" | "берлинскому" => "Europe/Berlin",
        "лондону" | "лондонскому" => "Europe/London",
        "парижу" => "Europe/Paris",
        "токио" => "Asia/Tokyo",
        "киеву" => "Europe/Kyiv",
        "utc" | "гринвичу" => "UTC",
        _ => return None,
    })
}

// ----------------------------------------------------------------------------- matcher

type Matcher<'c> = for<'b> fn(&'b P<'c>, usize) -> Option<(usize, Atom)>;

struct P<'a> {
    t: &'a [Token],
}

impl<'a> P<'a> {
    fn w(&self, i: usize) -> Option<&'a str> {
        self.t.get(i).and_then(Token::word)
    }

    fn is(&self, i: usize, words: &[&str]) -> bool {
        self.w(i).is_some_and(|w| words.contains(&w))
    }

    fn punct(&self, i: usize) -> Option<char> {
        self.t.get(i).and_then(Token::punct)
    }

    /// Token `i` starts right where token `i - 1` ends.
    fn adj(&self, i: usize) -> bool {
        i > 0 && i < self.t.len() && self.t[i].start == self.t[i - 1].end
    }

    /// A number (digits, "1,5", number words incl. "двадцать пять", "полторы", "пару", "a").
    fn number(&self, i: usize) -> Option<(f64, usize)> {
        let tk = self.t.get(i)?;
        if let Tok::Num(n, d) = tk.tok {
            if d > 4 {
                return None;
            }
            if matches!(self.punct(i + 1), Some(',') | Some('.'))
                && self.adj(i + 1)
                && self.adj(i + 2)
                && let Some(f) = self.t.get(i + 2).filter(|x| x.digits() == 1)
            {
                return Some((n as f64 + f.num()? as f64 / 10.0, i + 3));
            }
            return Some((n as f64, i + 1));
        }
        let w = tk.word()?;
        if (w == "a" || w == "an") && self.is(i + 1, &["couple"]) {
            let j = if self.is(i + 2, &["of"]) {
                i + 3
            } else {
                i + 2
            };
            return Some((2.0, j));
        }
        if w == "a" || w == "an" {
            return Some((1.0, i + 1));
        }
        let v = num_word(w)?;
        if matches!(v as i64, 20 | 30 | 40 | 50)
            && let Some(u) = self.w(i + 1).and_then(num_word)
            && (1.0..10.0).contains(&u)
            && u.fract() == 0.0
        {
            return Some((v + u, i + 2));
        }
        Some((v, i + 1))
    }

    /// One or more amounts: "2 часа 30 минут", "час и 15 минут", "полтора месяца", "неделю".
    fn amount(&self, i: usize) -> Option<(Amounts, usize, bool)> {
        // (amounts, end, has an explicit number)
        let (mut a, mut j, explicit) = self.amount1(i)?;
        loop {
            let k = if self.is(j, &["и", "and"]) { j + 1 } else { j };
            match self.amount1(k) {
                Some((b, e, true)) => {
                    a.add(&b);
                    j = e;
                }
                _ => break,
            }
        }
        Some((a, j, explicit))
    }

    fn amount1(&self, i: usize) -> Option<(Amounts, usize, bool)> {
        let w = self.w(i);
        match w {
            Some("полчаса") => return Some((amounts_of(Unit::Minutes, 30.0), i + 1, true)),
            Some("полгода") => return Some((amounts_of(Unit::Months, 6.0), i + 1, true)),
            Some("полдня") => return Some((amounts_of(Unit::Hours, 12.0), i + 1, true)),
            Some("half") if self.is(i + 1, &["an", "a"]) => {
                if let Some((u, true)) = self.w(i + 2).and_then(unit) {
                    return Some((amounts_of(u, 0.5), i + 3, true));
                }
            }
            _ => {}
        }
        if let Some((u, true)) = w.and_then(unit) {
            return Some((amounts_of(u, 1.0), i + 1, false));
        }
        let (n, mut j) = self.number(i)?;
        if self.is(j, &["of"]) {
            j += 1;
        }
        let (u, _) = self.w(j).and_then(unit)?;
        // "an hour" is one hour, not an explicit count
        let explicit = !matches!(w, Some("a" | "an"));
        Some((amounts_of(u, n), j + 1, explicit))
    }

    fn day(&self, i: usize) -> Option<(usize, Atom)> {
        let w = self.w(i)?;
        let d = match w {
            "сегодня" | "today" => 0,
            "завтра" | "tomorrow" => 1,
            "послезавтра" => 2,
            "вчера" | "yesterday" => -1,
            "позавчера" => -2,
            "the" | "day" => {
                let j = if w == "the" { i + 1 } else { i };
                if !self.is(j, &["day"]) {
                    return None;
                }
                return match (self.w(j + 1), self.w(j + 2)) {
                    (Some("after"), Some("tomorrow")) => Some((j + 3, Atom::Day(2))),
                    (Some("before"), Some("yesterday")) => Some((j + 3, Atom::Day(-2))),
                    _ => None,
                };
            }
            _ => return None,
        };
        Some((i + 1, Atom::Day(d)))
    }

    fn weekday(&self, i: usize) -> Option<(usize, Atom)> {
        let mut j = i;
        let mut which = None;
        if self.is(j, &["this"]) && self.is(j + 1, &["coming"]) {
            which = Some(Which::Nearest);
            j += 2;
        } else if let Some(wh) = self.w(j).and_then(which_word) {
            which = Some(wh);
            j += 1;
        }
        let (wd, needs_mod) = self.w(j).and_then(weekday_word)?;
        if needs_mod && which.is_none() {
            return None;
        }
        Some((j + 1, Atom::Wd(wd, which.unwrap_or(Which::Nearest))))
    }

    fn pod_after(&self, i: usize) -> Option<(PartOfDay, usize)> {
        // suffix of a clock time: "утра", "дня", "вечера", "ночи", "am", "pm", "in the evening"
        let w = self.w(i)?;
        let p = match w {
            "утра" | "am" => PartOfDay::Morning,
            "дня" | "pm" => PartOfDay::Afternoon,
            "вечера" => PartOfDay::Evening,
            "ночи" => PartOfDay::Night,
            "a" | "p" if self.punct(i + 1) == Some('.') && self.is(i + 2, &["m"]) => {
                let end = if self.punct(i + 3) == Some('.') {
                    i + 4
                } else {
                    i + 3
                };
                let p = if w == "a" {
                    PartOfDay::Morning
                } else {
                    PartOfDay::Afternoon
                };
                return Some((p, end));
            }
            "in" if self.is(i + 1, &["the"]) => {
                let p = match self.w(i + 2)? {
                    "morning" => PartOfDay::Morning,
                    "afternoon" => PartOfDay::Afternoon,
                    "evening" => PartOfDay::Evening,
                    _ => return None,
                };
                return Some((p, i + 3));
            }
            "at" if self.is(i + 1, &["night"]) => return Some((PartOfDay::Night, i + 2)),
            _ => return None,
        };
        Some((p, i + 1))
    }

    /// The clock time itself, without the cue word before it.
    fn clock_core(&self, i: usize) -> Option<(Clock, usize)> {
        let tk = self.t.get(i)?;
        let mut c = Clock {
            h: 0,
            m: 0,
            hour12: false,
            pod: None,
            explicit: false,
        };
        let mut j;
        if let Tok::Num(h, d) = tk.tok {
            if d > 2 || h > 24 {
                return None;
            }
            c.h = h as i8;
            j = i + 1;
            if matches!(self.punct(j), Some(':') | Some('.'))
                && self.adj(j)
                && self.adj(j + 1)
                && let Some(m) = self.t.get(j + 1).filter(|x| x.digits() == 2)
            {
                let mv = m.num()?;
                let dot = self.punct(j) == Some('.');
                if mv > 59 || (dot && (1..=12).contains(&mv)) {
                    return None;
                }
                c.m = mv as i8;
                c.explicit = true;
                j += 2;
            } else {
                c.hour12 = (1..=12).contains(&h);
            }
        } else {
            let w = tk.word()?;
            j = i + 1;
            match w {
                "полдень" | "noon" => {
                    c.h = 12;
                    c.explicit = true;
                    return Some((c, j));
                }
                "полночь" | "midnight" => {
                    c.h = 24;
                    c.explicit = true;
                    return Some((c, j));
                }
                "половине" | "пол" => {
                    let k = if self.punct(j) == Some('-') { j + 1 } else { j };
                    let n = self.w(k).and_then(hour_ordinal_gen)?;
                    c.h = if n == 1 { 12 } else { n - 1 };
                    c.m = 30;
                    c.hour12 = true;
                    c.explicit = true;
                    j = k + 1;
                }
                "четверть" => {
                    let n = self.w(j).and_then(hour_ordinal_gen)?;
                    c.h = if n == 1 { 12 } else { n - 1 };
                    c.m = 15;
                    c.hour12 = true;
                    c.explicit = true;
                    j += 1;
                }
                "без" => {
                    let (mins, k) = match self.w(j)? {
                        "четверти" => (15, j + 1),
                        "пяти" => (5, j + 1),
                        "десяти" => (10, j + 1),
                        "двадцати" if self.is(j + 1, &["пяти"]) => (25, j + 2),
                        "двадцати" => (20, j + 1),
                        _ => return None,
                    };
                    let k = if self.is(k, &["минут"]) {
                        k + 1
                    } else {
                        k
                    };
                    let n = match self.t.get(k)?.tok {
                        Tok::Num(n, _) if (1..=12).contains(&n) => n as i8,
                        _ => {
                            let v = self.w(k).and_then(num_word)?;
                            if !(1.0..=12.0).contains(&v) || v.fract() != 0.0 {
                                return None;
                            }
                            v as i8
                        }
                    };
                    c.h = if n == 1 { 12 } else { n - 1 };
                    c.m = 60 - mins;
                    c.hour12 = true;
                    c.explicit = true;
                    j = k + 1;
                }
                _ if w.starts_with("пол") && hour_ordinal_gen(&w["пол".len()..]).is_some() => {
                    let n = hour_ordinal_gen(&w["пол".len()..])?;
                    c.h = if n == 1 { 12 } else { n - 1 };
                    c.m = 30;
                    c.hour12 = true;
                    c.explicit = true;
                }
                "час" => {
                    // "в час дня"
                    c.h = 1;
                    c.hour12 = true;
                }
                _ => {
                    let v = num_word(w)?;
                    if !(1.0..=12.0).contains(&v) || v.fract() != 0.0 || w == "пару" || w == "пара"
                    {
                        return None;
                    }
                    c.h = v as i8;
                    c.hour12 = true;
                }
            }
        }
        // "в 9 часов", "at 3 o'clock"
        let mut hours_word = false;
        if self.is(j, &["часов", "часа", "час", "ч", "oclock"]) && !(c.h == 1 && tk.is("час"))
        {
            j += 1;
            c.explicit = true;
            hours_word = true;
        }
        // "3pm", "10 am", "в 8 утра", "в 2 часа дня"
        if let Some((p, k)) = self.pod_after(j) {
            c.pod = Some(p);
            c.hour12 = false;
            // "3 дня" alone is three days; "в 3 дня" / "3 часа дня" is 15:00
            if !(self.is(j, &["дня"]) && !hours_word) {
                c.explicit = true;
            }
            j = k;
        }
        if tk.is("час") && c.pod.is_none() {
            return None;
        }
        if c.h == 24 && c.m != 0 {
            return None;
        }
        Some((c, j))
    }

    fn cue_before(&self, i: usize) -> bool {
        i > 0
            && self.is(
                i - 1,
                &[
                    "в",
                    "во",
                    "к",
                    "с",
                    "до",
                    "около",
                    "at",
                    "by",
                    "around",
                    "from",
                    "till",
                    "until",
                    "to",
                    "about",
                ],
            )
    }

    fn clock(&self, i: usize) -> Option<(usize, Atom)> {
        let (c, j) = self.clock_core(i)?;
        if !c.explicit && !self.cue_before(i) {
            return None;
        }
        Some((j, Atom::Clock(c)))
    }

    fn pod(&self, i: usize) -> Option<(usize, Atom)> {
        let w = self.w(i)?;
        let (p, end, day) = match w {
            "утром" | "поутру" => (PartOfDay::Morning, i + 1, None),
            "рано" if self.is(i + 1, &["утром"]) => (PartOfDay::Morning, i + 2, None),
            "поздно" if self.is(i + 1, &["вечером"]) => {
                (PartOfDay::Night, i + 2, None)
            }
            "с" if self.is(i + 1, &["утра"]) => (PartOfDay::Morning, i + 2, None),
            "днем" => (PartOfDay::Afternoon, i + 1, None),
            "в" if self.is(i + 1, &["обед"]) => (PartOfDay::Noon, i + 2, None),
            "после" if self.is(i + 1, &["обеда"]) => (PartOfDay::Afternoon, i + 2, None),
            "вечером" => (PartOfDay::Evening, i + 1, None),
            "ночью" => (PartOfDay::Night, i + 1, None),
            "tonight" => (PartOfDay::Evening, i + 1, Some(0)),
            "after" if self.is(i + 1, &["lunch"]) => (PartOfDay::Afternoon, i + 2, None),
            "lunchtime" => (PartOfDay::Noon, i + 1, None),
            "at" if self.is(i + 1, &["lunch", "lunchtime"]) => (PartOfDay::Noon, i + 2, None),
            "at" if self.is(i + 1, &["night"]) => (PartOfDay::Night, i + 2, None),
            "in" if self.is(i + 1, &["the"]) => {
                let p = match self.w(i + 2)? {
                    "morning" => PartOfDay::Morning,
                    "afternoon" => PartOfDay::Afternoon,
                    "evening" => PartOfDay::Evening,
                    _ => return None,
                };
                (p, i + 3, None)
            }
            "this" => {
                let p = match self.w(i + 1)? {
                    "morning" => PartOfDay::Morning,
                    "afternoon" => PartOfDay::Afternoon,
                    "evening" => PartOfDay::Evening,
                    _ => return None,
                };
                (p, i + 2, Some(0))
            }
            "morning" | "afternoon" | "evening" | "night" => {
                // bare English words only right after a day or a weekday ("tomorrow morning")
                let prev = i.checked_sub(1).and_then(|k| self.w(k))?;
                if !(matches!(prev, "today" | "tomorrow" | "yesterday")
                    || weekday_word(prev).is_some())
                {
                    return None;
                }
                let p = match w {
                    "morning" => PartOfDay::Morning,
                    "afternoon" => PartOfDay::Afternoon,
                    "evening" => PartOfDay::Evening,
                    _ => PartOfDay::Night,
                };
                (p, i + 1, None)
            }
            _ => return None,
        };
        Some((end, Atom::Pod(p, day)))
    }

    fn offset(&self, i: usize) -> Option<(usize, Atom)> {
        if self.is(i, &["через", "спустя", "in"]) {
            let (a, j, _) = self.amount(i + 1)?;
            return Some((j, Atom::Offset(a)));
        }
        let (a, j, _) = self.amount(i)?;
        if self.is(j, &["назад", "ago"]) {
            return Some((j + 1, Atom::Offset(a.scaled(-1.0))));
        }
        if self.is(j, &["тому"]) && self.is(j + 1, &["назад"]) {
            return Some((j + 2, Atom::Offset(a.scaled(-1.0))));
        }
        if self.is(j, &["from"]) && self.is(j + 1, &["now", "today"]) {
            return Some((j + 2, Atom::Offset(a)));
        }
        if self.is(j, &["later", "спустя"]) {
            return Some((j + 1, Atom::Offset(a)));
        }
        None
    }

    fn duration(&self, i: usize) -> Option<(usize, Atom)> {
        if self.is(i, &["на", "for"]) {
            let (a, j, _) = self.amount(i + 1)?;
            return Some((j, Atom::Dur(a)));
        }
        if i > 0 && self.is(i - 1, &["через", "спустя", "in"]) {
            return None;
        }
        let (a, j, explicit) = self.amount(i)?;
        if !explicit {
            return None;
        }
        Some((j, Atom::Dur(a)))
    }

    /// Day suffix of a number: "-го", "-е", "го", "st"/"nd"/"rd"/"th"; returns the next index
    /// and whether a suffix was there.
    fn day_suffix(&self, i: usize) -> (usize, bool) {
        if self.punct(i) == Some('-')
            && self.adj(i)
            && self.is(i + 1, &["го", "е", "ое", "ого"])
            && self.adj(i + 1)
        {
            return (i + 2, true);
        }
        if self.adj(i) && self.is(i, &["го", "st", "nd", "rd", "th"]) {
            return (i + 1, true);
        }
        (i, false)
    }

    fn year(&self, i: usize) -> (Option<i32>, usize) {
        let k = if self.punct(i) == Some(',') { i + 1 } else { i };
        match self.t.get(k) {
            Some(t) if t.digits() == 4 && (1900..2200).contains(&t.num().unwrap_or(0)) => {
                let mut j = k + 1;
                if self.is(j, &["года", "год"]) {
                    j += 1;
                } else if self.is(j, &["г"]) {
                    j += 1;
                    if self.punct(j) == Some('.') {
                        j += 1;
                    }
                }
                (Some(t.num().unwrap_or(0) as i32), j)
            }
            _ => (None, i),
        }
    }

    fn month_at(&self, i: usize) -> Option<(i32, usize)> {
        let m = self.w(i).and_then(month_word)?;
        // "may" alone is too common in English; require a day next to it (checked by callers)
        let j = if self.punct(i + 1) == Some('.') && self.adj(i + 1) {
            i + 2
        } else {
            i + 1
        };
        Some((m, j))
    }

    /// A date; `day_only` allows "15-го"/"15 числа"/"the 15th".
    fn date_core(&self, i: usize, loose_day: bool) -> Option<(DateParts, usize)> {
        let tk = self.t.get(i)?;
        // 2026-12-03
        if tk.digits() == 4
            && self.punct(i + 1) == Some('-')
            && self.t.get(i + 2).is_some_and(|x| x.digits() == 2)
            && self.punct(i + 3) == Some('-')
            && self.t.get(i + 4).is_some_and(|x| x.digits() == 2)
        {
            return Some((
                DateParts {
                    year: Some(tk.num()? as i32),
                    month: Some(self.t[i + 2].num()? as i32),
                    day: Some(self.t[i + 4].num()? as i32),
                },
                i + 5,
            ));
        }
        if let Tok::Num(n, d) = tk.tok {
            if d > 2 || n == 0 || n > 31 {
                return None;
            }
            // 03.12[.2026]
            if matches!(self.punct(i + 1), Some('.') | Some('/'))
                && self.adj(i + 1)
                && self.adj(i + 2)
                && let Some(m) = self.t.get(i + 2).filter(|x| x.digits() <= 2)
            {
                let mv = m.num()?;
                if !(1..=12).contains(&mv) {
                    return None;
                }
                let sep = self.punct(i + 1);
                let mut end = i + 3;
                let mut y = None;
                if self.punct(i + 3) == sep
                    && self.adj(i + 3)
                    && let Some(yt) = self.t.get(i + 4).filter(|x| matches!(x.digits(), 2 | 4))
                {
                    let v = yt.num()? as i32;
                    y = Some(if yt.digits() == 2 { 2000 + v } else { v });
                    end = i + 5;
                }
                return Some((
                    DateParts {
                        year: y,
                        month: Some(mv as i32),
                        day: Some(n as i32),
                    },
                    end,
                ));
            }
            let (mut j, suffix) = self.day_suffix(i + 1);
            if self.is(j, &["of"]) {
                j += 1;
            }
            if let Some((m, k)) = self.month_at(j) {
                let (y, end) = self.year(k);
                return Some((
                    DateParts {
                        year: y,
                        month: Some(m),
                        day: Some(n as i32),
                    },
                    end,
                ));
            }
            // "15-го (числа)", "15 числа", "the 15th"
            let day_only = DateParts {
                day: Some(n as i32),
                ..DateParts::default()
            };
            if self.is(j, &["числа"]) {
                return Some((day_only, j + 1));
            }
            if suffix && (loose_day || !self.is(j, &["of"])) {
                let english = self.is(j - 1, &["st", "nd", "rd", "th"]);
                if !english || (i > 0 && self.is(i - 1, &["the"])) {
                    return Some((day_only, j));
                }
            }
            if loose_day {
                return Some((day_only, i + 1));
            }
            return None;
        }
        let w = tk.word()?;
        // "пятнадцатого декабря", "двадцать пятого декабря"
        let (dv, j) = if let Some(v) = day_ordinal_gen(w) {
            (Some(v), i + 1)
        } else if matches!(w, "двадцать" | "тридцать")
            && let Some(u) = self.w(i + 1).and_then(hour_ordinal_gen)
        {
            (
                Some(if w == "двадцать" { 20 } else { 30 } + u as i32),
                i + 2,
            )
        } else {
            (None, i)
        };
        if let Some(dv) = dv {
            let (m, k) = self.month_at(j)?;
            let (y, end) = self.year(k);
            return Some((
                DateParts {
                    year: y,
                    month: Some(m),
                    day: Some(dv),
                },
                end,
            ));
        }
        // December 3[rd][, 2026]
        let (m, j) = self.month_at(i)?;
        let dt = self.t.get(j)?;
        let n = dt.num()?;
        if dt.digits() > 2 || n == 0 || n > 31 {
            return None;
        }
        let (j, _) = self.day_suffix(j + 1);
        let (y, end) = self.year(j);
        Some((
            DateParts {
                year: y,
                month: Some(m),
                day: Some(n as i32),
            },
            end,
        ))
    }

    fn date(&self, i: usize) -> Option<(usize, Atom)> {
        let (d, j) = self.date_core(i, false)?;
        Some((j, Atom::Date(d)))
    }

    fn period(&self, i: usize) -> Option<(usize, Atom)> {
        let w = self.w(i)?;
        let n = self.w(i + 1);
        let p = match (w, n) {
            ("этой" | "эту" | "текущей", Some("неделе")) => Period::ThisWeek,
            ("следующей" | "будущей", Some("неделе")) => Period::NextWeek,
            ("прошлой", Some("неделе")) => Period::LastWeek,
            ("эти" | "этих", Some("выходные" | "выходных")) => {
                Period::ThisWeekend
            }
            ("следующие" | "следующих" | "будущие" | "будущих", Some("выходные" | "выходных")) => {
                Period::NextWeekend
            }
            ("этом" | "текущем", Some("месяце")) => Period::ThisMonth,
            ("следующем" | "будущем", Some("месяце")) => Period::NextMonth,
            ("этом" | "текущем", Some("квартале")) => Period::ThisQuarter,
            ("следующем" | "будущем", Some("квартале")) => {
                Period::NextQuarter
            }
            ("этом" | "текущем", Some("году")) => Period::ThisYear,
            ("следующем" | "будущем", Some("году")) => Period::NextYear,
            ("this", Some("week")) => Period::ThisWeek,
            ("next", Some("week")) => Period::NextWeek,
            ("last", Some("week")) => Period::LastWeek,
            ("this", Some("weekend")) => Period::ThisWeekend,
            ("next", Some("weekend")) => Period::NextWeekend,
            ("this", Some("month")) => Period::ThisMonth,
            ("next", Some("month")) => Period::NextMonth,
            ("this", Some("quarter")) => Period::ThisQuarter,
            ("next", Some("quarter")) => Period::NextQuarter,
            ("this", Some("year")) => Period::ThisYear,
            ("next", Some("year")) => Period::NextYear,
            ("выходных" | "выходные", _) if i > 0 && self.is(i - 1, &["на", "в"]) =>
            {
                return Some((i + 1, Atom::Period(Period::ThisWeekend)));
            }
            ("the", Some("weekend")) if i > 0 && self.is(i - 1, &["on", "at", "over"]) => {
                return Some((i + 2, Atom::Period(Period::ThisWeekend)));
            }
            _ => return None,
        };
        Some((i + 2, Atom::Period(p)))
    }

    fn deadline_unit(&self, i: usize) -> Option<(Deadline, usize)> {
        let w = self.w(i)?;
        let d = match w {
            "дня" | "day" => Deadline::EndOfDay,
            "недели" | "week" => Deadline::EndOfWeek,
            "месяца" | "month" => Deadline::EndOfMonth,
            "квартала" | "quarter" => Deadline::EndOfQuarter,
            "года" | "year" => Deadline::EndOfYear,
            "рабочего" if self.is(i + 1, &["дня"]) => {
                return Some((Deadline::EndOfDay, i + 2));
            }
            "рабочей" if self.is(i + 1, &["недели"]) => {
                return Some((Deadline::EndOfWeek, i + 2));
            }
            _ => return None,
        };
        Some((d, i + 1))
    }

    fn deadline(&self, i: usize) -> Option<(usize, Atom)> {
        let w = self.w(i)?;
        // "к/до вечера" = end of the day
        if matches!(w, "к" | "до") && self.is(i + 1, &["вечеру", "вечера"]) {
            return Some((i + 2, Atom::Deadline(Deadline::EndOfDay, Which::This)));
        }
        if matches!(w, "eod" | "eow") {
            let d = if w == "eod" {
                Deadline::EndOfDay
            } else {
                Deadline::EndOfWeek
            };
            return Some((i + 1, Atom::Deadline(d, Which::This)));
        }
        if w == "by" && self.is(i + 1, &["eod", "eow"]) {
            let d = if self.is(i + 1, &["eod"]) {
                Deadline::EndOfDay
            } else {
                Deadline::EndOfWeek
            };
            return Some((i + 2, Atom::Deadline(d, Which::This)));
        }
        let mut j = match (w, self.w(i + 1)) {
            ("к", Some("концу")) | ("до", Some("конца")) | ("в", Some("конце")) => {
                i + 2
            }
            ("by", Some("the")) if self.is(i + 2, &["end"]) && self.is(i + 3, &["of"]) => i + 4,
            ("by", Some("end")) if self.is(i + 2, &["of"]) => i + 3,
            ("end", Some("of")) => i + 2,
            ("the", Some("end")) if self.is(i + 2, &["of"]) => i + 3,
            _ => return None,
        };
        let mut which = Which::This;
        if let Some(m) = self.w(j) {
            match m {
                "этой" | "этого" | "текущей" | "текущего" | "this" | "the" => {
                    j += 1
                }
                "следующей" | "следующего" | "next" => {
                    which = Which::Next;
                    j += 1;
                }
                _ => {}
            }
        }
        let (d, end) = self.deadline_unit(j)?;
        Some((end, Atom::Deadline(d, which)))
    }

    fn time_range(&self, i: usize) -> Option<(usize, Atom)> {
        let (from_words, to_words): (&[&str], &[&str]) = match self.w(i)? {
            "с" => (&["с"], &["до", "по"]),
            "from" => (&["from"], &["to", "till", "until"]),
            "между" => (&["между"], &["и"]),
            "between" => (&["between"], &["and"]),
            _ => return None,
        };
        let _ = from_words;
        let (mut a, j) = self.clock_core(i + 1)?;
        let k = if self.is(j, to_words) || (self.punct(j) == Some('-')) {
            j + 1
        } else {
            return None;
        };
        let (b, end) = self.clock_core(k)?;
        if a.pod.is_none() && b.pod.is_some() {
            a.pod = b.pod;
            a.hour12 = false;
        }
        Some((end, Atom::TimeRange(a, b)))
    }

    fn date_range(&self, i: usize) -> Option<(usize, Atom)> {
        let to_words: &[&str] = match self.w(i)? {
            "с" => &["по", "до"],
            "from" => &["to", "till", "until", "through"],
            _ => return None,
        };
        let (mut a, j) = self.date_core(i + 1, true)?;
        if !self.is(j, to_words) && self.punct(j) != Some('-') {
            return None;
        }
        // "from December 5 to 10": the end may be a bare day
        let (mut b, end) = self.date_core(j + 1, a.month.is_some())?;
        if a.month.is_none() && b.month.is_none() {
            return None;
        }
        if a.month.is_none() {
            a.month = b.month;
            a.year = a.year.or(b.year);
        }
        if b.month.is_none() {
            b.month = a.month;
            b.year = b.year.or(a.year);
        }
        Some((end, Atom::DateRange(a, b)))
    }

    fn tz(&self, i: usize) -> Option<(usize, Atom)> {
        let tk = self.t.get(i)?;
        let w = tk.word()?;
        if w == "по" {
            if self.is(i + 1, &["нью"])
                && self.punct(i + 2) == Some('-')
                && self.is(i + 3, &["йорку"])
            {
                return Some((i + 4, Atom::Tz("America/New_York")));
            }
            let z = self.w(i + 1).and_then(tz_city)?;
            let end = if self.is(i + 2, &["времени"]) {
                i + 3
            } else {
                i + 2
            };
            return Some((end, Atom::Tz(z)));
        }
        if w == "мск" {
            return Some((i + 1, Atom::Tz("Europe/Moscow")));
        }
        let upper = tk.raw.chars().all(|c| c.is_ascii_uppercase());
        let z = match w {
            "et" | "est" | "edt" if upper => "America/New_York",
            "pt" | "pst" | "pdt" if upper => "America/Los_Angeles",
            "cet" | "cest" if upper => "Europe/Berlin",
            "msk" if upper => "Europe/Moscow",
            "utc" | "gmt" if upper => "UTC",
            "berlin" | "moscow" | "london" | "tokyo" | "paris" if self.is(i + 1, &["time"]) => {
                let z = match w {
                    "berlin" => "Europe/Berlin",
                    "moscow" => "Europe/Moscow",
                    "london" => "Europe/London",
                    "tokyo" => "Asia/Tokyo",
                    _ => "Europe/Paris",
                };
                return Some((i + 2, Atom::Tz(z)));
            }
            _ => return None,
        };
        Some((i + 1, Atom::Tz(z)))
    }

    /// Weekday list "понедельник и среду", "mondays and thursdays".
    fn wd_list(&self, mut i: usize, plural: bool) -> Option<(Vec<Wd>, usize)> {
        let one = |k: usize| -> Option<Wd> {
            let w = self.w(k)?;
            if plural {
                weekday_plural(w)
            } else {
                weekday_word(w)
                    .map(|(d, _)| d)
                    .or((w == "среда").then_some(Wd::Wed))
            }
        };
        let mut out = vec![one(i)?];
        i += 1;
        loop {
            let mut k = i;
            if self.punct(k) == Some(',') {
                k += 1;
            }
            if self.is(k, &["и", "and"]) {
                k += 1;
            }
            if plural && self.is(k, &["по", "on"]) {
                k += 1;
            }
            if k == i {
                break;
            }
            match one(k) {
                Some(d) => {
                    out.push(d);
                    i = k + 1;
                }
                None => break,
            }
        }
        out.sort();
        out.dedup();
        Some((out, i))
    }

    fn ordinal_at(&self, i: usize) -> Option<(i64, usize)> {
        if let Some(v) = self.w(i).and_then(ordinal_word) {
            return Some((v, i + 1));
        }
        let n = self.t.get(i)?.num()?;
        if !(1..=5).contains(&n) {
            return None;
        }
        if self.punct(i + 1) == Some('-')
            && self.is(i + 2, &["й", "ю", "е", "го"])
            && self.adj(i + 1)
        {
            return Some((n as i64, i + 3));
        }
        if self.adj(i + 1) && self.is(i + 1, &["st", "nd", "rd", "th"]) {
            return Some((n as i64, i + 2));
        }
        None
    }

    /// "месяца", "каждого месяца", "of the month", "of every month".
    fn of_month(&self, i: usize) -> Option<usize> {
        if self.is(i, &["месяца"]) {
            return Some(i + 1);
        }
        if self.is(i, &["каждого"]) && self.is(i + 1, &["месяца"]) {
            return Some(i + 2);
        }
        if self.is(i, &["of"])
            && self.is(i + 1, &["the", "every", "each"])
            && self.is(i + 2, &["month"])
        {
            return Some(i + 3);
        }
        None
    }

    fn recur(&self, i: usize) -> Option<(usize, Atom)> {
        let w = self.w(i).unwrap_or("");
        let rec = |freq: Freq| TemporalExpr {
            freq: Some(freq),
            ..TemporalExpr::of(Kind::Recurrence)
        };
        let weekdays = || Some(vec![Wd::Mon, Wd::Tue, Wd::Wed, Wd::Thu, Wd::Fri]);
        let weekend = || Some(vec![Wd::Sat, Wd::Sun]);
        let simple = |f: Freq, end: usize| Some((end, Atom::Recur(Box::new(rec(f)))));
        match w {
            "ежедневно" | "daily" => return simple(Freq::Daily, i + 1),
            "еженедельно" | "weekly" => return simple(Freq::Weekly, i + 1),
            "ежемесячно" | "monthly" => return simple(Freq::Monthly, i + 1),
            "ежегодно" | "yearly" | "annually" => return simple(Freq::Yearly, i + 1),
            _ => {}
        }
        // "по будням", "в будни", "по рабочим дням", "по выходным", "по понедельникам"
        if matches!(w, "по" | "в" | "on") {
            let n = self.w(i + 1)?;
            let mut e = rec(Freq::Weekly);
            match n {
                "будням" | "будни" | "weekdays" => {
                    e.byday = weekdays();
                    return Some((i + 2, Atom::Recur(Box::new(e))));
                }
                "рабочим" if self.is(i + 2, &["дням"]) => {
                    e.byday = weekdays();
                    return Some((i + 3, Atom::Recur(Box::new(e))));
                }
                "выходным" | "weekends" => {
                    e.byday = weekend();
                    return Some((i + 2, Atom::Recur(Box::new(e))));
                }
                _ => {}
            }
            if w != "в" {
                let (days, end) = self.wd_list(i + 1, true)?;
                e.byday = Some(days);
                return Some((end, Atom::Recur(Box::new(e))));
            }
        }
        if let Some((days, end)) = self.wd_list(i, true) {
            // "mondays and thursdays" without a preposition: English only
            if w.is_ascii() {
                let mut e = rec(Freq::Weekly);
                e.byday = Some(days);
                return Some((end, Atom::Recur(Box::new(e))));
            }
        }
        // "раз в неделю", "раз в две недели"
        if w == "раз" && self.is(i + 1, &["в"]) {
            let (a, end, _) = self.amount(i + 2)?;
            return self.every_amount(&a, end);
        }
        // "N-го числа каждого месяца", "the 15th of every month"
        let j0 = if w == "the" { i + 1 } else { i };
        if let Some(n) = self.t.get(j0).and_then(Token::num)
            && (1..=31).contains(&n)
        {
            let (mut j, _) = self.day_suffix(j0 + 1);
            if self.is(j, &["числа"]) {
                j += 1;
            }
            let end = self.of_month(j)?;
            let mut e = rec(Freq::Monthly);
            e.bymonthday = Some(n as i64);
            return Some((end, Atom::Recur(Box::new(e))));
        }
        // ordinal weekday of the month: "в последнюю пятницу месяца", "the last friday of every month"
        if let Some((ord, j)) = self.ordinal_at(j0)
            && let Some((wd, _)) = self.w(j).and_then(weekday_word)
            && let Some(end) = self.of_month(j + 1)
        {
            let mut e = rec(Freq::Monthly);
            e.byday = Some(vec![wd]);
            e.ordinal = Some(ord);
            return Some((end, Atom::Recur(Box::new(e))));
        }
        let every = matches!(
            w,
            "каждый"
                | "каждую"
                | "каждое"
                | "каждые"
                | "каждая"
                | "каждого"
                | "every"
                | "each"
        );
        if !every {
            return None;
        }
        let j = i + 1;
        let n = self.w(j);
        // fixed phrases
        let mut e = rec(Freq::Daily);
        let fixed = match n {
            Some("день" | "сутки" | "day") => Some(j + 1),
            Some("утро" | "morning") => {
                e.part_of_day = Some(PartOfDay::Morning);
                Some(j + 1)
            }
            Some("вечер" | "evening") => {
                e.part_of_day = Some(PartOfDay::Evening);
                Some(j + 1)
            }
            Some("ночь" | "night") => {
                e.part_of_day = Some(PartOfDay::Night);
                Some(j + 1)
            }
            Some("будний" | "рабочий") if self.is(j + 1, &["день"]) => {
                e.freq = Some(Freq::Weekly);
                e.byday = weekdays();
                Some(j + 2)
            }
            Some("weekday") => {
                e.freq = Some(Freq::Weekly);
                e.byday = weekdays();
                Some(j + 1)
            }
            Some("выходные" | "weekend") => {
                e.freq = Some(Freq::Weekly);
                e.byday = weekend();
                Some(j + 1)
            }
            Some("неделю" | "week") => {
                e.freq = Some(Freq::Weekly);
                Some(j + 1)
            }
            Some("месяц" | "month") => {
                e.freq = Some(Freq::Monthly);
                // "every month on the 15th"
                if self.is(j + 1, &["on"])
                    && self.is(j + 2, &["the"])
                    && let Some(d) = self.t.get(j + 3).and_then(Token::num)
                    && (1..=31).contains(&d)
                {
                    let (end, _) = self.day_suffix(j + 4);
                    e.bymonthday = Some(d as i64);
                    return Some((end, Atom::Recur(Box::new(e))));
                }
                Some(j + 1)
            }
            Some("год" | "year") => {
                e.freq = Some(Freq::Yearly);
                Some(j + 1)
            }
            Some("other") if self.w(j + 1).and_then(unit).is_some() => {
                let (u, _) = self.w(j + 1).and_then(unit)?;
                return self.every_amount(&amounts_of(u, 2.0), j + 2);
            }
            _ => None,
        };
        if let Some(end) = fixed {
            return Some((end, Atom::Recur(Box::new(e))));
        }
        // "каждые 2 дня", "every 3 days", "каждые две недели"
        if let Some((a, end, true)) = self.amount(j) {
            return self.every_amount(&a, end);
        }
        // "каждое 15-е число", "каждого 15-го", "every 15th"
        if let Some(d) = self.t.get(j).and_then(Token::num)
            && (1..=31).contains(&d)
        {
            let (mut k, suffix) = self.day_suffix(j + 1);
            let had_word = self.is(k, &["число", "числа"]);
            if had_word {
                k += 1;
            }
            if suffix || had_word {
                let mut e = rec(Freq::Monthly);
                e.bymonthday = Some(d as i64);
                let end = self.of_month(k).unwrap_or(k);
                return Some((end, Atom::Recur(Box::new(e))));
            }
        }
        // "каждый [второй] вторник [и четверг] [месяца]", "every other tuesday"
        let (ord, k) = if self.is(j, &["other"]) {
            (Some(2), j + 1)
        } else if let Some((o, k)) = self.ordinal_at(j) {
            (Some(o), k)
        } else {
            (None, j)
        };
        let (days, end) = self.wd_list(k, false)?;
        let mut e = rec(Freq::Weekly);
        e.byday = Some(days.clone());
        match (ord, self.of_month(end)) {
            (Some(o), Some(end2)) if days.len() == 1 && !self.is(j, &["other"]) => {
                e.freq = Some(Freq::Monthly);
                e.ordinal = Some(o);
                Some((end2, Atom::Recur(Box::new(e))))
            }
            (Some(-1), None) if days.len() == 1 => {
                e.freq = Some(Freq::Monthly);
                e.ordinal = Some(-1);
                Some((end, Atom::Recur(Box::new(e))))
            }
            (Some(o), None) if o >= 2 => {
                e.interval = Some(o);
                Some((end, Atom::Recur(Box::new(e))))
            }
            (None, None) => Some((end, Atom::Recur(Box::new(e)))),
            _ => None,
        }
    }

    fn every_amount(&self, a: &Amounts, end: usize) -> Option<(usize, Atom)> {
        let (freq, n) = if let Some(v) = a.days {
            (Freq::Daily, v)
        } else if let Some(v) = a.weeks {
            (Freq::Weekly, v)
        } else if let Some(v) = a.months {
            (Freq::Monthly, v)
        } else {
            (Freq::Yearly, a.years?)
        };
        if n.fract() != 0.0 || n < 1.0 {
            return None;
        }
        let mut e = TemporalExpr {
            freq: Some(freq),
            ..TemporalExpr::of(Kind::Recurrence)
        };
        if n > 1.0 {
            e.interval = Some(n as i64);
        }
        Some((end, Atom::Recur(Box::new(e))))
    }

    /// The longest atom that starts at token `i`.
    fn atom_at(&self, i: usize) -> Option<Hit> {
        let matchers: [Matcher<'a>; 14] = [
            P::recur,
            P::deadline,
            P::date_range,
            P::time_range,
            P::period,
            P::date,
            P::day,
            P::weekday,
            P::offset,
            P::clock,
            P::pod,
            P::duration,
            P::tz,
            P::noon_word,
        ];
        let mut best: Option<Hit> = None;
        for m in matchers {
            if let Some((end, atom)) = m(self, i)
                && end > i
                && best.as_ref().is_none_or(|b| end > b.b)
            {
                best = Some(Hit { a: i, b: end, atom });
            }
        }
        best
    }

    /// "в полдень"/"at noon" are clock times with a cue; this catches "noon" after other words
    /// ("Feb 29, 2028 at noon" goes through `clock`, "tomorrow noon" through here).
    fn noon_word(&self, i: usize) -> Option<(usize, Atom)> {
        if self.is(i, &["полдень", "noon", "полночь", "midnight"]) {
            let (c, j) = self.clock_core(i)?;
            return Some((j, Atom::Clock(c)));
        }
        None
    }
}

// ----------------------------------------------------------------------------- combine

fn hm(c: &Clock) -> String {
    format!("{:02}:{:02}", c.h, c.m)
}

fn apply_time(e: &mut TemporalExpr, clock: Option<Clock>, pod: Option<PartOfDay>) {
    if let Some(c) = clock {
        e.time = Some(hm(&c));
        let p = c.pod.or(pod);
        e.part_of_day = p;
        if c.hour12 && p.is_none() {
            e.hour12 = Some(true);
        }
    } else if let Some(p) = pod {
        e.part_of_day = Some(p);
    }
}

#[derive(Default)]
struct Slots {
    day: Option<i64>,
    wd: Option<(Wd, Which)>,
    clock: Option<Clock>,
    pod: Option<PartOfDay>,
    offset: Option<Amounts>,
    date: Option<DateParts>,
    period: Option<Period>,
    deadline: Option<(Deadline, Which)>,
    recur: Option<TemporalExpr>,
    dur: Option<Amounts>,
    trange: Option<(Clock, Clock)>,
    drange: Option<(DateParts, DateParts)>,
    tz: Option<&'static str>,
}

fn set<T>(slot: &mut Option<T>, v: T) -> Option<()> {
    if slot.is_some() {
        return None;
    }
    *slot = Some(v);
    Some(())
}

fn date_spec(d: DateParts) -> DateSpec {
    DateSpec::Parts(d)
}

/// Join a group of adjacent atoms into one expression; `None` when they do not fit together.
fn build(atoms: &[Atom]) -> Option<TemporalExpr> {
    let mut s = Slots::default();
    for a in atoms {
        match a.clone() {
            Atom::Day(d) => set(&mut s.day, d)?,
            Atom::Wd(w, wh) => set(&mut s.wd, (w, wh))?,
            Atom::Clock(c) => set(&mut s.clock, c)?,
            Atom::Pod(p, day) => {
                set(&mut s.pod, p)?;
                if let Some(d) = day {
                    set(&mut s.day, d)?;
                }
            }
            Atom::Offset(o) => set(&mut s.offset, o)?,
            Atom::Date(d) => set(&mut s.date, d)?,
            Atom::Period(p) => set(&mut s.period, p)?,
            Atom::Deadline(d, w) => set(&mut s.deadline, (d, w))?,
            Atom::Recur(e) => set(&mut s.recur, *e)?,
            Atom::Dur(d) => set(&mut s.dur, d)?,
            Atom::TimeRange(a, b) => set(&mut s.trange, (a, b))?,
            Atom::DateRange(a, b) => set(&mut s.drange, (a, b))?,
            Atom::Tz(z) => set(&mut s.tz, z)?,
        }
    }
    let mut e = build_slots(&mut s)?;
    if let Some(z) = s.tz {
        e.tz = Some(z.to_string());
    }
    Some(e)
}

fn point_base(s: &Slots) -> Option<TemporalExpr> {
    let n = [
        s.day.is_some(),
        s.wd.is_some(),
        s.date.is_some(),
        s.offset.is_some(),
    ]
    .iter()
    .filter(|x| **x)
    .count();
    if n > 1 {
        // "через неделю в четверг": an offset in weeks picks the week of a weekday
        if let (Some((w, _)), Some(o), None, None) = (s.wd, s.offset, s.day, s.date)
            && o.weeks.is_some_and(|v| v.fract() == 0.0)
            && !o.clock_only()
            && o.days.is_none()
            && o.months.is_none()
            && o.years.is_none()
        {
            let mut e = TemporalExpr::of(Kind::Weekday);
            e.weekday = Some(w);
            e.week_offset = Some(o.weeks? as i64);
            return Some(e);
        }
        return None;
    }
    if let Some(d) = s.day {
        let mut e = TemporalExpr::of(Kind::Relative);
        e.offset = Some(Amounts {
            days: Some(d as f64),
            ..Amounts::default()
        });
        return Some(e);
    }
    if let Some((w, which)) = s.wd {
        let mut e = TemporalExpr::of(Kind::Weekday);
        e.weekday = Some(w);
        e.which = Some(which);
        if let Some(p) = s.period {
            e.which = None;
            e.week_offset = Some(match p {
                Period::ThisWeek => 0,
                Period::NextWeek => 1,
                Period::LastWeek => -1,
                _ => return None,
            });
        }
        return Some(e);
    }
    if let Some(d) = s.date {
        let mut e = TemporalExpr::of(Kind::Absolute);
        e.date = Some(date_spec(d));
        return Some(e);
    }
    if let Some(o) = s.offset {
        let mut e = TemporalExpr::of(Kind::Relative);
        e.offset = Some(o);
        return Some(e);
    }
    None
}

fn build_slots(s: &mut Slots) -> Option<TemporalExpr> {
    if let Some(mut e) = s.recur.take() {
        if s.day.is_some()
            || s.wd.is_some()
            || s.date.is_some()
            || s.offset.is_some()
            || s.period.is_some()
            || s.deadline.is_some()
            || s.dur.is_some()
            || s.trange.is_some()
            || s.drange.is_some()
        {
            return None;
        }
        let pod = e.part_of_day.or(s.pod);
        apply_time(&mut e, s.clock, pod);
        return Some(e);
    }
    if let Some((d, which)) = s.deadline {
        if s.day.is_some_and(|d| d != 0)
            || s.wd.is_some()
            || s.date.is_some()
            || s.offset.is_some()
            || s.period.is_some()
            || s.dur.is_some()
            || s.pod.is_some()
        {
            return None;
        }
        let mut e = TemporalExpr::of(Kind::VagueDeadline);
        e.deadline = Some(d);
        if which == Which::Next {
            e.which = Some(Which::Next);
        }
        if let Some(c) = s.clock {
            let mut t = TemporalExpr::default();
            apply_time(&mut t, Some(c), None);
            if t.hour12 == Some(true) {
                return None;
            }
            // a deadline takes a plain 24-hour time
            let h = match t.part_of_day {
                Some(PartOfDay::Afternoon | PartOfDay::Evening) if (1..12).contains(&c.h) => {
                    c.h + 12
                }
                _ => c.h,
            };
            e.time = Some(format!("{h:02}:{:02}", c.m));
        }
        return Some(e);
    }
    if let Some((a, b)) = s.drange {
        if s.day.is_some() || s.wd.is_some() || s.date.is_some() || s.offset.is_some() {
            return None;
        }
        let mut e = TemporalExpr::of(Kind::Range);
        let mut st = TemporalExpr::of(Kind::Absolute);
        st.date = Some(date_spec(a));
        let mut en = TemporalExpr::of(Kind::Absolute);
        en.date = Some(date_spec(b));
        e.start = Some(Box::new(st));
        e.end = Some(Box::new(en));
        return Some(e);
    }
    if let Some((a, b)) = s.trange {
        if s.clock.is_some() || s.dur.is_some() {
            return None;
        }
        let mut st = point_base(s).unwrap_or_else(|| TemporalExpr::of(Kind::Absolute));
        apply_time(&mut st, Some(a), s.pod);
        let mut en = TemporalExpr::default();
        apply_time(&mut en, Some(b), None);
        let mut e = TemporalExpr::of(Kind::Range);
        e.start = Some(Box::new(st));
        e.end = Some(Box::new(en));
        return Some(e);
    }
    if let Some(d) = s.dur {
        let base = point_base(s);
        if base.is_none() && s.clock.is_none() {
            if s.pod.is_some() || s.period.is_some() {
                return None;
            }
            let mut e = TemporalExpr::of(Kind::Duration);
            e.duration = Some(d);
            return Some(e);
        }
        let mut st = base.unwrap_or_else(|| TemporalExpr::of(Kind::Absolute));
        apply_time(&mut st, s.clock, s.pod);
        let mut e = TemporalExpr::of(Kind::Range);
        e.start = Some(Box::new(st));
        e.duration = Some(d);
        return Some(e);
    }
    if let Some(p) = s.period
        && s.wd.is_none()
    {
        if s.day.is_some()
            || s.date.is_some()
            || s.offset.is_some()
            || s.clock.is_some()
            || s.pod.is_some()
        {
            return None;
        }
        let mut e = TemporalExpr::of(Kind::Range);
        e.period = Some(p);
        return Some(e);
    }
    if let Some(mut e) = point_base(s) {
        if e.kind == Some(Kind::Relative)
            && e.offset.is_some_and(|o| o.clock_only())
            && (s.clock.is_some() || s.pod.is_some())
        {
            return None;
        }
        apply_time(&mut e, s.clock, s.pod);
        return Some(e);
    }
    if let Some(c) = s.clock {
        let mut e = TemporalExpr::of(Kind::Absolute);
        apply_time(&mut e, Some(c), s.pod);
        return Some(e);
    }
    if let Some(p) = s.pod {
        let mut e = TemporalExpr::of(Kind::PartOfDay);
        e.part_of_day = Some(p);
        return Some(e);
    }
    None
}

// ----------------------------------------------------------------------------- uncovered

const TRIGGERS: &[&str] = &[
    "через",
    "спустя",
    "назад",
    "ago",
    "каждый",
    "каждую",
    "каждое",
    "каждые",
    "every",
    "ежедневно",
    "сегодня",
    "завтра",
    "послезавтра",
    "вчера",
    "позавчера",
    "today",
    "tomorrow",
    "yesterday",
    "tonight",
    "утром",
    "вечером",
    "вечер",
    "утро",
    "thing",
    "business",
    "ночью",
    "днем",
    "полдень",
    "полночь",
    "выходные",
    "выходных",
    "выходным",
    "будни",
    "будням",
    "праздник",
    "праздники",
    "праздников",
    "праздниками",
    "днях",
    "начале",
    "середине",
    "конце",
    "ближе",
    "пораньше",
    "попозже",
    "fortnight",
    "midweek",
    "weekend",
    "eob",
    "cob",
    "noonish",
    "oclock",
    "tmrw",
    "tmr",
];

const TRIGGER_STEMS: &[&str] = &[
    "вечерк",
    "утречк",
    "часик",
    "денек",
    "деньк",
    "недельк",
    "минутк",
    "обеденн",
    "завтрашн",
    "сегодняшн",
];

const SPAN_GLUE: &[&str] = &[
    "в",
    "во",
    "на",
    "через",
    "к",
    "до",
    "после",
    "с",
    "по",
    "за",
    "около",
    "часов",
    "часа",
    "утра",
    "вечера",
    "дня",
    "ночи",
    "at",
    "on",
    "in",
    "the",
    "by",
    "around",
    "about",
    "a",
    "an",
    "of",
    "next",
    "this",
    "last",
    "every",
    "after",
    "before",
    "following",
    "first",
    "thing",
    "end",
    "business",
    "под",
    "перед",
    "from",
];

const ANCHORS: &[&str] = &["после", "до", "перед", "after", "before", "following"];

fn is_trigger(p: &P, i: usize) -> bool {
    let Some(tk) = p.t.get(i) else { return false };
    match &tk.tok {
        Tok::Word(w) => {
            if TRIGGERS.contains(&w.as_str())
                || TRIGGER_STEMS.iter().any(|s| w.starts_with(s))
                || weekday_word(w).is_some()
                || weekday_plural(w).is_some()
                || (month_word(w).is_some() && w != "may" && w != "mar")
            {
                return true;
            }
            // a unit right after a number ("2 часа") or right before "через" ("часа через два")
            if unit(w).is_some() {
                let before_num = i > 0
                    && (p.t[i - 1].num().is_some() || p.w(i - 1).and_then(num_word).is_some());
                let before_via = p.is(i + 1, &["через", "спустя"]);
                let anchored = p.is(i + 1, ANCHORS);
                return before_num || before_via || anchored;
            }
            false
        }
        // "15:30" not taken by any rule
        Tok::Num(_, _) => {
            p.punct(i + 1) == Some(':') && p.t.get(i + 2).is_some_and(|x| x.digits() == 2)
        }
        Tok::Punct(_) => false,
    }
}

fn extendable(p: &P, i: usize) -> bool {
    let Some(tk) = p.t.get(i) else { return false };
    match &tk.tok {
        Tok::Num(_, _) => true,
        Tok::Punct(c) => matches!(c, ':' | '-'),
        Tok::Word(w) => {
            SPAN_GLUE.contains(&w.as_str())
                || num_word(w).is_some()
                || unit(w).is_some()
                || is_trigger(p, i)
                || hour_ordinal_gen(w).is_some()
        }
    }
}

// ----------------------------------------------------------------------------- driver

/// Parse every temporal expression the rules know; the rest of the temporal-looking words
/// become uncovered spans.
pub fn parse_rules(text: &str) -> Parsed {
    let toks = lex(text);
    let p = P { t: &toks };
    // 1. atoms, longest match first
    let mut hits: Vec<Hit> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        match p.atom_at(i) {
            Some(h) => {
                i = h.b;
                hits.push(h);
            }
            None => i += 1,
        }
    }
    // 2. groups of atoms with only glue between them
    let glue = |k: usize| -> bool { p.is(k, GLUE) || p.punct(k) == Some(',') };
    let mut groups: Vec<Vec<Hit>> = Vec::new();
    for h in hits {
        if let Some(g) = groups.last_mut() {
            let prev_end = g.last().map(|x| x.b).unwrap_or(0);
            if (prev_end..h.a).all(glue) && !(prev_end..h.a).any(|k| p.punct(k) == Some(','))
                || (prev_end..h.a).all(glue) && matches!(h.atom, Atom::Clock(_) | Atom::Pod(..))
            {
                g.push(h);
                continue;
            }
        }
        groups.push(vec![h]);
    }
    // 3. uncovered regions: trigger words outside atoms, and groups anchored to an event
    let covered =
        |k: usize, groups: &[Vec<Hit>]| groups.iter().flatten().any(|h| (h.a..h.b).contains(&k));
    let mut regions: Vec<(usize, usize)> = Vec::new();
    for k in 0..toks.len() {
        if covered(k, &groups) || !is_trigger(&p, k) {
            continue;
        }
        let mut a = k;
        while a > 0 && extendable(&p, a - 1) {
            a -= 1;
        }
        let mut b = k + 1;
        while b < toks.len() && extendable(&p, b) {
            b += 1;
        }
        // an event after "после"/"after": take its name ("после релиза", "after the release")
        if (a..b).any(|x| p.is(x, ANCHORS)) && p.w(b).is_some() && !covered(b, &groups) {
            b += 1;
        }
        regions.push((a, b));
    }
    for g in &groups {
        let (ga, gb) = (g[0].a, g[g.len() - 1].b);
        if p.is(gb, ANCHORS)
            && let Some(next) = p.w(gb + 1)
            && !covered(gb + 1, &groups)
            && !GLUE.contains(&next)
        {
            let mut b = gb + 2;
            // one more word of the event name ("дня рождения", "the release")
            if p.w(b).is_some() && !covered(b, &groups) && !p.is(b, GLUE) {
                b += 1;
            }
            let a = if ga > 0 && p.is(ga - 1, &["за"]) {
                ga - 1
            } else {
                ga
            };
            regions.push((a, b));
        }
    }
    // merge regions with each other and with the groups they touch (glue between counts)
    regions.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in regions {
        if let Some(last) = merged.last_mut()
            && a <= last.1
        {
            last.1 = last.1.max(b);
            continue;
        }
        merged.push((a, b));
    }
    let mut keep: Vec<bool> = vec![true; groups.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for (gi, g) in groups.iter().enumerate() {
            if !keep[gi] {
                continue;
            }
            let (ga, gb) = (g[0].a, g[g.len() - 1].b);
            for r in merged.iter_mut() {
                let touch = |x: usize, y: usize| x <= y && (x..y).all(glue);
                if (ga < r.1 && r.0 < gb) || touch(gb, r.0) || touch(r.1, ga) {
                    r.0 = r.0.min(ga);
                    r.1 = r.1.max(gb);
                    keep[gi] = false;
                    changed = true;
                }
            }
        }
    }
    let span_text = |a: usize, b: usize| -> (usize, usize, String) {
        let s = toks[a].start;
        let e = toks[b - 1].end;
        (s, e, text[s..e].to_string())
    };
    let mut out = Parsed::default();
    for (gi, g) in groups.iter().enumerate() {
        if !keep[gi] {
            continue;
        }
        let atoms: Vec<Atom> = g.iter().map(|h| h.atom.clone()).collect();
        let (mut a, b) = (g[0].a, g[g.len() - 1].b);
        match build(&atoms) {
            Some(mut expr) => {
                // include a leading preposition in the span ("в следующий четверг")
                if a > 0 && p.is(a - 1, &["в", "во", "на", "к", "до", "at", "on", "by", "in"])
                {
                    a -= 1;
                }
                let (s, e, t) = span_text(a, b);
                expr.raw_span = Some(t.clone());
                out.found.push(Found {
                    start: s,
                    end: e,
                    text: t,
                    expr,
                });
            }
            None => merged.push((a, b)),
        }
    }
    merged.sort();
    for (a, b) in merged {
        let (s, e, t) = span_text(a, b);
        out.uncovered.push(Span {
            start: s,
            end: e,
            text: t,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(text: &str) -> serde_json::Value {
        let p = parse_rules(text);
        assert!(
            p.uncovered.is_empty(),
            "{text}: uncovered {:?}",
            p.uncovered
        );
        assert_eq!(p.found.len(), 1, "{text}: {:?}", p.found);
        let mut v = p.found[0].expr.to_json();
        v.as_object_mut().unwrap().remove("raw_span");
        v
    }

    #[test]
    fn weekday_with_part_of_day() {
        // spec scenario "Weekday with part of day"
        assert_eq!(
            one("в следующий четверг после обеда"),
            json!({"kind": "weekday", "weekday": "thu", "which": "next", "part_of_day": "afternoon"})
        );
        let p = parse_rules("напомни позвонить Олегу в следующий четверг после обеда");
        assert_eq!(p.found[0].text, "в следующий четверг после обеда");
    }

    #[test]
    fn no_model_for_simple_phrases() {
        // spec scenario "No model for simple phrases": the rules produce the expression
        assert_eq!(
            one("послезавтра в полдевятого вечера"),
            json!({"kind": "relative", "offset": {"days": 2.0}, "time": "08:30", "part_of_day": "evening"})
        );
    }

    #[test]
    fn common_forms() {
        let cases = [
            (
                "через полторы недели",
                json!({"kind": "relative", "offset": {"weeks": 1.5}}),
            ),
            (
                "без четверти три",
                json!({"kind": "absolute", "time": "02:45", "hour12": true}),
            ),
            ("в 15:30", json!({"kind": "absolute", "time": "15:30"})),
            (
                "к концу квартала",
                json!({"kind": "vague_deadline", "deadline": "end_of_quarter"}),
            ),
            (
                "в эти выходные",
                json!({"kind": "range", "period": "this_weekend"}),
            ),
            (
                "каждый второй вторник месяца в 10:00",
                json!({"kind": "recurrence", "freq": "monthly", "byday": ["tue"], "ordinal": 2, "time": "10:00"}),
            ),
            (
                "через неделю в четверг",
                json!({"kind": "weekday", "weekday": "thu", "week_offset": 1}),
            ),
            (
                "3 декабря в 2 часа дня",
                json!({"kind": "absolute", "date": {"month": 12, "day": 3}, "time": "02:00", "part_of_day": "afternoon"}),
            ),
            (
                "in two weeks at 10am",
                json!({"kind": "relative", "offset": {"weeks": 2.0}, "time": "10:00", "part_of_day": "morning"}),
            ),
            (
                "3 days ago",
                json!({"kind": "relative", "offset": {"days": -3.0}}),
            ),
        ];
        for (text, want) in cases {
            assert_eq!(one(text), want, "{text}");
        }
    }

    #[test]
    fn uncovered_spans() {
        let p = parse_rules("через неделю после релиза");
        assert!(p.found.is_empty(), "{p:?}");
        assert_eq!(p.uncovered[0].text, "через неделю после релиза");
        let p = parse_rules("давай в пятницу вечерком");
        assert!(p.found.is_empty(), "{p:?}");
        assert_eq!(p.uncovered[0].text, "в пятницу вечерком");
        let p = parse_rules("купи 3 яблока и хлеб");
        assert!(!p.has_temporal(), "{p:?}");
    }
}
