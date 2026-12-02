//! Minimal localization (spec: localization): the UI language and a message catalog.
//!
//! Texts a person reads (approval cards, clarify questions, module titles, error hints, bot
//! replies, CLI output) come from [`catalog::MESSAGES`] by key, in Russian or English.
//! Placeholders are `{name}` and are filled by [`tf`] (or the [`crate::tr!`] macro).
//! Machine-readable things (ids, error codes, JSON keys, log lines) are never localized.

mod catalog;

use std::fmt::Display;

use serde::{Deserialize, Serialize};

/// Language of user-facing texts. Russian is the default (`ui.language`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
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

    /// `ru` or `en` (case-insensitive, surrounding spaces ignored).
    pub fn parse(s: &str) -> Option<Lang> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }
}

/// The text of `key` in `lang`; the key itself when the catalog has no such key (a bug that
/// the catalog tests and the message tests catch, never a panic in the daemon).
pub fn t(lang: Lang, key: &str) -> &str {
    match catalog::MESSAGES.iter().find(|(k, _, _)| *k == key) {
        Some((_, ru, en)) => match lang {
            Lang::Ru => ru,
            Lang::En => en,
        },
        None => {
            debug_assert!(false, "no message `{key}` in the catalog");
            key
        }
    }
}

/// The text of `key` in `lang` with `{name}` placeholders replaced by `args`.
pub fn tf(lang: Lang, key: &str, args: &[(&str, &dyn Display)]) -> String {
    fill(t(lang, key), args)
}

/// Replace `{name}` in `template` by the matching argument (unknown names are kept as is).
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match args.iter().find(|(n, _)| *n == name) {
                    Some((_, v)) => out.push_str(&v.to_string()),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Russian noun form for a count: `one` (1, 21…), `few` (2–4, 22–24…), `many` (the rest).
pub fn ru_plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (m10, m100) = (n % 10, n % 100);
    if m10 == 1 && m100 != 11 {
        one
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        few
    } else {
        many
    }
}

/// `tr!(lang, "key")` or `tr!(lang, "key", name = value, …)`: a catalog text as a `String`.
#[macro_export]
macro_rules! tr {
    ($lang:expr, $key:expr $(,)?) => {
        $crate::i18n::t($lang, $key).to_string()
    };
    ($lang:expr, $key:expr, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::i18n::tf(
            $lang,
            $key,
            &[$((stringify!($name), &$val as &dyn ::std::fmt::Display)),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = s;
        while let Some(o) = rest.find('{') {
            let after = &rest[o + 1..];
            let Some(c) = after.find('}') else { break };
            out.insert(after[..c].to_string());
            rest = &after[c + 1..];
        }
        out
    }

    #[test]
    fn catalog_keys_are_unique_and_both_languages_are_filled() {
        let mut seen = BTreeSet::new();
        for (k, ru, en) in catalog::MESSAGES {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert!(
                !ru.trim().is_empty() && !en.trim().is_empty(),
                "empty text: {k}"
            );
            assert_eq!(
                placeholders(ru),
                placeholders(en),
                "placeholders differ between ru and en: {k}"
            );
        }
    }

    #[test]
    fn russian_texts_are_russian() {
        // every Russian text that has letters has Cyrillic ones (catches copy-paste of English)
        for (k, ru, _) in catalog::MESSAGES {
            let letters = fill(ru, &[]);
            let stripped: String = placeholders(ru)
                .iter()
                .fold(letters, |s, p| s.replace(&format!("{{{p}}}"), ""));
            if stripped.chars().any(char::is_alphabetic) && !k.ends_with(".raw") {
                assert_eq!(Lang::detect(&stripped), Lang::Ru, "{k}: {ru}");
            }
        }
    }

    #[test]
    fn fill_replaces_named_placeholders() {
        assert_eq!(
            fill("{a} и {b}, {a}; {c}", &[("a", &1), ("b", &"два")]),
            "1 и два, 1; {c}"
        );
        assert_eq!(fill("no braces", &[]), "no braces");
        assert_eq!(fill("open { only", &[]), "open { only");
    }

    #[test]
    fn language_parse_detect_and_serde() {
        assert_eq!(Lang::parse(" EN "), Some(Lang::En));
        assert_eq!(Lang::parse("ru"), Some(Lang::Ru));
        assert_eq!(Lang::parse("de"), None);
        assert_eq!(Lang::default(), Lang::Ru);
        assert_eq!(Lang::detect("купить"), Lang::Ru);
        assert_eq!(Lang::detect("buy"), Lang::En);
        assert_eq!(serde_json::to_string(&Lang::En).unwrap(), "\"en\"");
        assert_eq!(serde_json::from_str::<Lang>("\"ru\"").unwrap(), Lang::Ru);
    }

    #[test]
    fn russian_plural_forms() {
        let f = |n| ru_plural(n, "файл", "файла", "файлов");
        assert_eq!(
            [1, 2, 5, 11, 12, 21, 22, 25, 111, 101].map(f),
            [
                "файл",
                "файла",
                "файлов",
                "файлов",
                "файлов",
                "файл",
                "файла",
                "файлов",
                "файлов",
                "файл"
            ]
        );
    }

    #[test]
    fn tr_macro_formats() {
        assert_eq!(
            crate::tr!(Lang::En, "approval.inbox_add", text = "buy milk"),
            "Add to Inbox: buy milk"
        );
        assert_eq!(
            crate::tr!(Lang::Ru, "approval.inbox_add", text = "купить молоко"),
            "Добавить во «Входящие»: купить молоко"
        );
    }
}
