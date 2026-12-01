//! Calendar helpers and names shared by the resolver, the context line and the post-check.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Language of display strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Ru,
    En,
}

impl Lang {
    /// Russian when the text has Cyrillic letters, otherwise English.
    pub fn detect(text: &str) -> Lang {
        if text
            .chars()
            .any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
        {
            Lang::Ru
        } else {
            Lang::En
        }
    }
}

pub const WD_CODES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
pub const RRULE_DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
pub const RU_WD: [&str; 7] = [
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
    "воскресенье",
];
pub const EN_WD: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
pub const RU_WD_SHORT: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"];
pub const EN_WD_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const RU_MON_GEN: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];
pub const RU_MON_SHORT: [&str; 12] = [
    "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
];
pub const EN_MON: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub const EN_MON_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Monday = 0 … Sunday = 6.
pub fn wd_index(d: Date) -> usize {
    d.weekday().to_monday_zero_offset() as usize
}

/// Full weekday name.
pub fn wd_name(i: usize, lang: Lang) -> &'static str {
    match lang {
        Lang::Ru => RU_WD[i % 7],
        Lang::En => EN_WD[i % 7],
    }
}

pub fn add_days(d: Date, n: i64) -> Result<Date, String> {
    d.checked_add(n.days())
        .map_err(|e| format!("date out of range: {e}"))
}

/// Calendar month arithmetic; clamps to the last day (31 Jan + 1 month = 28/29 Feb).
pub fn add_months(d: Date, months: i64) -> Result<Date, String> {
    let total = d.year() as i64 * 12 + (d.month() as i64 - 1) + months;
    let year = total.div_euclid(12);
    let month = total.rem_euclid(12) + 1;
    if !(1..=9998).contains(&year) {
        return Err("date out of range".into());
    }
    let first = Date::new(year as i16, month as i8, 1).map_err(|e| e.to_string())?;
    let day = d.day().min(first.days_in_month());
    Date::new(year as i16, month as i8, day).map_err(|e| e.to_string())
}

pub fn last_of_month(year: i16, month: i8) -> Result<Date, String> {
    Ok(Date::new(year, month, 1)
        .map_err(|e| e.to_string())?
        .last_of_month())
}

pub fn days_between(a: Date, b: Date) -> i64 {
    // b - a in days
    a.until(b).map(|s| s.get_days() as i64).unwrap_or(0)
}

/// `пн, 3 дек 2026` / `Mon, 3 Dec 2026`.
pub fn display_date(d: Date, lang: Lang) -> String {
    let wd = wd_index(d);
    let m = d.month() as usize - 1;
    match lang {
        Lang::Ru => format!(
            "{}, {} {} {}",
            RU_WD_SHORT[wd],
            d.day(),
            RU_MON_SHORT[m],
            d.year()
        ),
        Lang::En => format!(
            "{}, {} {} {}",
            EN_WD_SHORT[wd],
            d.day(),
            EN_MON_SHORT[m],
            d.year()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_arithmetic_clamps() {
        let d = Date::new(2026, 1, 31).unwrap();
        assert_eq!(add_months(d, 1).unwrap(), Date::new(2026, 2, 28).unwrap());
        let d = Date::new(2028, 1, 31).unwrap();
        assert_eq!(add_months(d, 1).unwrap(), Date::new(2028, 2, 29).unwrap());
        let d = Date::new(2026, 12, 1).unwrap();
        assert_eq!(add_months(d, 1).unwrap(), Date::new(2027, 1, 1).unwrap());
        assert_eq!(add_months(d, -12).unwrap(), Date::new(2025, 12, 1).unwrap());
        assert_eq!(days_between(d, Date::new(2026, 12, 11).unwrap()), 10);
    }

    #[test]
    fn language_detection() {
        assert_eq!(Lang::detect("завтра"), Lang::Ru);
        assert_eq!(Lang::detect("tomorrow"), Lang::En);
    }
}
