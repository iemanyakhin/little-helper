//! The "now" context of every model call and the mini calendar (spec: temporal, "Now
//! context"; concept §5.14 p. 1).

use jiff::ZonedDateTime;
use jiff::civil::Date;

use crate::cal::{self, Lang, add_days, wd_index};
use crate::prefs::Prefs;

/// `Сейчас: 2026-12-01T09:48+03:00, вторник, неделя 49, Europe/Moscow; неделя с понедельника;
/// рабочие часы 10:00–19:00.`
pub fn now_line(now: &ZonedDateTime, prefs: &Prefs, lang: Lang) -> String {
    let stamp = now.strftime("%Y-%m-%dT%H:%M%:z").to_string();
    let wd = wd_index(now.date());
    let week = now.date().iso_week_date().week();
    let tz = now.time_zone().iana_name().unwrap_or("UTC");
    let ws = prefs.week_start.index();
    let (wh0, wh1) = prefs.working_hours;
    match lang {
        Lang::Ru => {
            let start = match ws {
                6 => "с воскресенья",
                5 => "с субботы",
                _ => "с понедельника",
            };
            format!(
                "Сейчас: {stamp}, {}, неделя {week}, {tz}; неделя {start}; рабочие часы {wh0}–{wh1}.",
                cal::RU_WD[wd]
            )
        }
        Lang::En => format!(
            "Now: {stamp}, {}, week {week}, {tz}; weeks start on {}; working hours {wh0}–{wh1}.",
            cal::EN_WD[wd],
            cal::EN_WD[ws]
        ),
    }
}

/// Dates with weekdays from `start`, `days` long.
pub fn calendar(start: Date, days: usize) -> Vec<(Date, usize)> {
    (0..days as i64)
        .filter_map(|i| add_days(start, i).ok())
        .map(|d| (d, wd_index(d)))
        .collect()
}

/// The current and the next two weeks, one line per week, today marked.
pub fn calendar_block(now: &ZonedDateTime, prefs: &Prefs, lang: Lang) -> String {
    let today = now.date();
    let back = (wd_index(today) + 7 - prefs.week_start.index()) % 7;
    let start = add_days(today, -(back as i64)).unwrap_or(today);
    let days = calendar(start, 21);
    let mut out = String::from(match lang {
        Lang::Ru => "Календарь (дата — день недели):",
        Lang::En => "Calendar (date — weekday):",
    });
    for week in days.chunks(7) {
        out.push('\n');
        let items: Vec<String> = week
            .iter()
            .map(|(d, w)| {
                let name = match lang {
                    Lang::Ru => cal::RU_WD_SHORT[*w],
                    Lang::En => cal::EN_WD_SHORT[*w],
                };
                let mark = if *d == today {
                    match lang {
                        Lang::Ru => " (сегодня)",
                        Lang::En => " (today)",
                    }
                } else {
                    ""
                };
                format!("{name} {}{mark}", d.strftime("%Y-%m-%d"))
            })
            .collect();
        out.push_str(&items.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> ZonedDateTime {
        "2026-12-01T09:48:00+03:00[Europe/Moscow]".parse().unwrap()
    }

    #[test]
    fn context_present() {
        // spec scenario "Context present" (string level; the daemon test checks the prompt)
        let line = now_line(&now(), &Prefs::default(), Lang::Ru);
        for want in [
            "2026-12-01T09:48+03:00",
            "вторник",
            "неделя 49",
            "Europe/Moscow",
        ] {
            assert!(line.contains(want), "{line}");
        }
        let en = now_line(&now(), &Prefs::default(), Lang::En);
        assert!(en.contains("Tuesday") && en.contains("week 49"), "{en}");
    }

    #[test]
    fn three_week_calendar() {
        let b = calendar_block(&now(), &Prefs::default(), Lang::Ru);
        assert_eq!(b.lines().count(), 4, "{b}");
        assert!(b.contains("пн 2026-11-30"), "{b}");
        assert!(b.contains("вт 2026-12-01 (сегодня)"), "{b}");
        assert!(b.contains("вс 2026-12-20"), "{b}");
    }
}
