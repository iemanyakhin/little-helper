//! Text preparation for speech (change add-tts, design §2): Markdown → paragraphs a voice can
//! read. Code blocks, tables, images and HTML are skipped, links keep their text, bare URLs
//! become «ссылка», emphasis and list markers go, times, currencies and common Russian
//! abbreviations are spelled out, and a few English terms get a Russian pronunciation in
//! Russian text (ADR 0009, "Изменения в плане": `say` reads «15:00» as «15 часов 0 минут» and
//! README as «RADM»).

/// A paragraph longer than this is split at sentence ends, so the first sound comes quickly.
pub const MAX_PARAGRAPH: usize = 600;

/// Language of a paragraph, for picking the voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

/// One piece to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    pub text: String,
    pub lang: Lang,
}

/// Markdown → paragraphs to read, in order; empty when nothing is left to read.
pub fn prepare(markdown: &str) -> Vec<Paragraph> {
    let mut out = Vec::new();
    for block in blocks(markdown) {
        let lang = lang_of(&block);
        let text = normalize(&block, lang);
        if !text.chars().any(char::is_alphanumeric) {
            continue;
        }
        for text in split_long(&text, MAX_PARAGRAPH) {
            out.push(Paragraph { text, lang });
        }
    }
    out
}

/// Shortest first piece worth splitting off (a lone «Да.» would only add a pause).
const MIN_FIRST: usize = 24;

/// Split the first sentence off the first paragraph, so the first sound comes after one
/// sentence renders instead of a whole paragraph (first-audio latency; change
/// simplify-voice-ux). The rest renders while the first sentence plays.
pub fn split_first_sentence(mut paragraphs: Vec<Paragraph>) -> Vec<Paragraph> {
    let Some(first) = paragraphs.first() else {
        return paragraphs;
    };
    let parts = sentences(&first.text);
    if parts.len() < 2 || parts[0].len() < MIN_FIRST {
        return paragraphs;
    }
    let lang = first.lang;
    let head = parts[0].to_string();
    let tail = parts[1..].join(" ");
    paragraphs.splice(
        0..1,
        [
            Paragraph { text: head, lang },
            Paragraph { text: tail, lang },
        ],
    );
    paragraphs
}

/// Plain-text blocks of the Markdown (one per paragraph, heading or list), with code fences,
/// tables, HTML-only lines and horizontal rules dropped and line markup removed.
fn blocks(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut fence: Option<String> = None;
    let flush = |cur: &mut Vec<String>, out: &mut Vec<String>| {
        if !cur.is_empty() {
            out.push(cur.join(" "));
            cur.clear();
        }
    };
    for raw in md.lines() {
        let line = raw.trim();
        if let Some(f) = &fence {
            if line.starts_with(f.as_str()) {
                fence = None;
            }
            continue;
        }
        if line.starts_with("```") || line.starts_with("~~~") {
            flush(&mut cur, &mut out);
            fence = Some(line[..3].to_string());
            continue;
        }
        if line.is_empty() {
            flush(&mut cur, &mut out);
            continue;
        }
        // tables: any line starting with a pipe, and the `---|---` separator
        if line.starts_with('|') || is_table_separator(line) {
            flush(&mut cur, &mut out);
            continue;
        }
        if is_rule(line) {
            flush(&mut cur, &mut out);
            continue;
        }
        // headings are blocks of their own
        if let Some(h) = heading(line) {
            flush(&mut cur, &mut out);
            out.push(end_sentence(h));
            continue;
        }
        let line = line.trim_start_matches('>').trim();
        // list items: each its own sentence, kept in the paragraph of the list
        if let Some(item) = list_item(line) {
            cur.push(end_sentence(item));
            continue;
        }
        // indented code (4 spaces) inside no list: skipped
        if raw.starts_with("    ") && cur.is_empty() {
            continue;
        }
        cur.push(line.to_string());
    }
    flush(&mut cur, &mut out);
    out
}

fn is_table_separator(line: &str) -> bool {
    line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn is_rule(line: &str) -> bool {
    let c: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    c.len() >= 3 && (c.chars().all(|x| x == '-') || c.chars().all(|x| x == '*'))
}

fn heading(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches('#');
    (rest.len() < line.len() && line.len() - rest.len() <= 6 && rest.starts_with(' '))
        .then(|| rest.trim())
}

fn list_item(line: &str) -> Option<&str> {
    for m in ["- [ ] ", "- [x] ", "- ", "* ", "+ "] {
        if let Some(r) = line.strip_prefix(m) {
            return Some(r.trim());
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(r.trim());
        }
    }
    None
}

/// A sentence end, so the voice pauses between list items and after headings.
fn end_sentence(s: &str) -> String {
    let s = s.trim();
    match s.chars().last() {
        Some(c) if ".!?:;…".contains(c) => s.to_string(),
        Some(_) => format!("{s}."),
        None => String::new(),
    }
}

/// Inline markup of one block; spoken forms of times, money, abbreviations and English terms
/// in Russian text.
fn normalize(s: &str, lang: Lang) -> String {
    let s = links(s);
    let s = strip_html(&s);
    let s = urls(&s);
    let s = s.replace('`', "");
    let s = strip_emphasis(&s);
    let s = strip_symbols(&s);
    let s = if lang == Lang::Ru {
        pronounce(&abbreviations(&currencies(&times(&s))))
    } else {
        s
    };
    collapse_spaces(&s)
}

/// `![alt](url)` → nothing, `[text](url)` → text, `<https://…>` → «ссылка».
fn links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        let image = i > 0 && rest[..i].ends_with('!');
        out.push_str(&rest[..if image { i - 1 } else { i }]);
        let after = &rest[i + 1..];
        let parsed = after.find("](").and_then(|close| {
            let target = &after[close + 2..];
            target
                .find(')')
                .map(|end| (&after[..close], close + 2 + end + 1))
        });
        match parsed {
            Some((text, used)) if !text.contains('[') => {
                if !image {
                    out.push_str(text);
                }
                rest = &after[used..];
            }
            _ => {
                if image {
                    out.push('!');
                }
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Bare and `<…>` URLs → «ссылка».
fn urls(s: &str) -> String {
    let mut out = Vec::new();
    for w in s.split(' ') {
        let core = w.trim_matches(|c: char| "<>()\"'«»".contains(c));
        let is_url = core.starts_with("http://")
            || core.starts_with("https://")
            || core.starts_with("www.")
            || core.starts_with("mailto:");
        if is_url {
            // keep the punctuation that ended the sentence
            let tail: String = core
                .chars()
                .rev()
                .take_while(|c| ".,;:!?".contains(*c))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            out.push(format!("ссылка{tail}"));
        } else {
            out.push(w.to_string());
        }
    }
    out.join(" ")
}

fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let tag = after.find('>').filter(|&end| {
            let inner = &after[1..end];
            let name = inner.trim_start_matches('/');
            name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && !inner.contains("://")
                && (!inner.contains(' ') || inner.contains('='))
        });
        match tag {
            Some(end) => rest = &after[end + 1..],
            None => {
                out.push('<');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn strip_emphasis(s: &str) -> String {
    let s = s.replace("**", "").replace("__", "").replace("~~", "");
    // a lone `*` is emphasis; `_` inside words (snake_case) stays
    s.replace('*', "")
}

/// Emoji and pictographs (a voice reads their names), arrows as a pause.
fn strip_symbols(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '→' | '⇒' | '←' | '↔' => Some(' '),
            '\u{FE0F}' | '\u{200D}' => None,
            c if is_pictograph(c) => None,
            c => Some(c),
        })
        .collect()
}

fn is_pictograph(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF)
}

/// `15:00` → «15 ноль-ноль», `9:05` → «9 ноль 5», `9:30` → «9 30».
fn times(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let start_ok = i == 0 || !chars[i - 1].is_ascii_digit();
        if start_ok && let Some((h, m, used)) = time_at(&chars[i..]) {
            out.push_str(&h.to_string());
            out.push(' ');
            match m {
                0 => out.push_str("ноль-ноль"),
                1..=9 => {
                    out.push_str("ноль ");
                    out.push_str(&m.to_string());
                }
                _ => out.push_str(&m.to_string()),
            }
            i += used;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn time_at(c: &[char]) -> Option<(u32, u32, usize)> {
    let hl = c.iter().take(2).take_while(|x| x.is_ascii_digit()).count();
    if hl == 0 || c.get(hl) != Some(&':') {
        return None;
    }
    let m: String = c.get(hl + 1..hl + 3)?.iter().collect();
    if !m.chars().all(|x| x.is_ascii_digit()) {
        return None;
    }
    if c.get(hl + 3)
        .is_some_and(|x| x.is_ascii_digit() || *x == ':')
    {
        return None;
    }
    let h: u32 = c[..hl].iter().collect::<String>().parse().ok()?;
    let m: u32 = m.parse().ok()?;
    (h < 24 && m < 60).then_some((h, m, hl + 3))
}

/// Russian plural form for `n`: one, few, many.
fn plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (d, h) = (n % 10, n % 100);
    if d == 1 && h != 11 {
        one
    } else if (2..=4).contains(&d) && !(12..=14).contains(&h) {
        few
    } else {
        many
    }
}

/// `500 ₽`, `500₽`, `500 руб.` → «500 рублей»; `$5`, `5 $` → «5 долларов»; `€` → «евро».
fn currencies(s: &str) -> String {
    let words: Vec<&str> = s.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    let name = |sym: &str, n: u64| -> Option<String> {
        Some(
            match sym {
                "₽" | "руб." | "руб" | "р." => plural(n, "рубль", "рубля", "рублей"),
                "$" => plural(n, "доллар", "доллара", "долларов"),
                "€" => "евро",
                _ => return None,
            }
            .to_string(),
        )
    };
    let number = |w: &str| -> Option<(String, u64)> {
        let digits: String = w.chars().filter(|c| c.is_ascii_digit()).collect();
        let clean = w
            .chars()
            .all(|c| c.is_ascii_digit() || " ,.\u{a0}".contains(c));
        if digits.is_empty() || !clean || w.ends_with('.') || w.ends_with(',') {
            return None;
        }
        // 1 500,50 → the integer part decides the form; a fraction reads "рубля"
        let int: String = w
            .split([',', '.'])
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        let n = int.parse().ok()?;
        let n = if w.contains([',', '.']) { 2 } else { n };
        Some((w.to_string(), n))
    };
    while i < words.len() {
        let w = words[i];
        // `$5` / `€10`
        if let Some(rest) = w.strip_prefix('$').or_else(|| w.strip_prefix('€')) {
            let sym = &w[..w.len() - rest.len()];
            let trail_len = rest
                .chars()
                .rev()
                .take_while(|c| ".,;:!?".contains(*c))
                .count();
            let (num, trail) = rest.split_at(rest.len() - trail_len);
            if let Some((n, k)) = number(num) {
                out.push(format!("{n} {}{trail}", name(sym, k).unwrap_or_default()));
                i += 1;
                continue;
            }
        }
        // `500₽` / `500$`
        let trail_len = w
            .chars()
            .rev()
            .take_while(|c| ".,;:!?".contains(*c))
            .count();
        let (core, trail) = w.split_at(w.len() - trail_len);
        if let Some(sym) = ["₽", "$", "€"].iter().find(|s| core.ends_with(**s)) {
            let num = &core[..core.len() - sym.len()];
            if let Some((n, k)) = number(num) {
                out.push(format!("{n} {}{trail}", name(sym, k).unwrap_or_default()));
                i += 1;
                continue;
            }
        }
        // `500 ₽` / `500 руб.`
        if let (Some((n, k)), Some(next)) = (number(w), words.get(i + 1)) {
            let trail_len = next
                .chars()
                .rev()
                .take_while(|c| ",;:!?".contains(*c))
                .count();
            let (sym, trail) = next.split_at(next.len() - trail_len);
            if let Some(nm) = name(sym, k) {
                out.push(format!("{n} {nm}{trail}"));
                i += 2;
                continue;
            }
        }
        out.push(w.to_string());
        i += 1;
    }
    out.join(" ")
}

/// Common Russian abbreviations.
fn abbreviations(s: &str) -> String {
    const ABBR: &[(&str, &str)] = &[
        ("т. е.", "то есть"),
        ("т.е.", "то есть"),
        ("т. к.", "так как"),
        ("т.к.", "так как"),
        ("и т. д.", "и так далее"),
        ("и т.д.", "и так далее"),
        ("и т. п.", "и тому подобное"),
        ("и т.п.", "и тому подобное"),
        ("т. н.", "так называемый"),
        ("т.н.", "так называемый"),
        ("напр.", "например"),
        ("см.", "смотри"),
        ("См.", "Смотри"),
        ("стр.", "страница"),
        ("тыс.", "тысяч"),
        ("млн", "миллионов"),
        ("млрд", "миллиардов"),
    ];
    let mut s = s.to_string();
    for (a, full) in ABBR {
        s = replace_word(&s, a, full);
    }
    // `п. 3.2` → «пункт 3.2»
    s = s.replace(" п. ", " пункт ");
    if let Some(r) = s.strip_prefix("п. ") {
        s = format!("пункт {r}");
    }
    s
}

/// Replace `from` where it starts a word (not inside one, such as «стр.» in «костр.»).
fn replace_word(s: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(from) {
        let before = &rest[..i];
        let starts_word = before.chars().last().is_none_or(|c| !c.is_alphanumeric());
        out.push_str(before);
        if starts_word {
            out.push_str(to);
        } else {
            out.push_str(from);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// English terms a Russian voice gets wrong (ADR 0009: README → «RADM»).
const PRONOUNCE: &[(&str, &str)] = &[
    ("pull request", "пул реквест"),
    ("Pull request", "Пул реквест"),
    ("README", "ридми"),
    ("GitHub", "гитхаб"),
    ("Telegram", "телеграм"),
    ("ChatGPT", "чат джи пи ти"),
    ("Little Helper", "Литл Хелпер"),
    ("e-mail", "имейл"),
    ("email", "имейл"),
    ("Wi-Fi", "вай-фай"),
    ("macOS", "мак о эс"),
];

fn pronounce(s: &str) -> String {
    let mut s = s.to_string();
    for (from, to) in PRONOUNCE {
        s = s.replace(from, to);
    }
    s
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        // no space before punctuation left by removed markup
        if !out.is_empty() && !w.starts_with([',', '.', ';', ':', '!', '?', ')']) {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// Pieces of at most `max` bytes, cut after sentence ends (or spaces when a sentence is longer).
fn split_long(s: &str, max: usize) -> Vec<String> {
    if s.len() <= max {
        return vec![s.to_string()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for sentence in sentences(s) {
        if !cur.is_empty() && cur.len() + sentence.len() + 1 > max {
            out.push(std::mem::take(&mut cur));
        }
        if sentence.len() > max {
            for w in sentence.split(' ') {
                if !cur.is_empty() && cur.len() + w.len() + 1 > max {
                    out.push(std::mem::take(&mut cur));
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(w);
            }
            continue;
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(sentence);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn sentences(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = s.as_bytes();
    for (i, c) in s.char_indices() {
        if ".!?…".contains(c) {
            let end = i + c.len_utf8();
            if end >= b.len() || b[end] == b' ' {
                out.push(s[start..end].trim());
                start = end;
            }
        }
    }
    if start < s.len() && !s[start..].trim().is_empty() {
        out.push(s[start..].trim());
    }
    out
}

/// Russian when at least a third of the letters are Cyrillic (Russian text is full of English
/// terms).
pub fn lang_of(s: &str) -> Lang {
    let (mut cyr, mut lat) = (0, 0);
    for c in s.chars() {
        if ('\u{0400}'..='\u{04FF}').contains(&c) {
            cyr += 1;
        } else if c.is_ascii_alphabetic() {
            lat += 1;
        }
    }
    if cyr > 0 && cyr * 2 >= lat {
        Lang::Ru
    } else if lat > 0 {
        Lang::En
    } else {
        Lang::Ru
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(md: &str) -> Vec<String> {
        prepare(md).into_iter().map(|p| p.text).collect()
    }

    /// add-tts "Markdown stripped for speech".
    #[test]
    fn markdown_stripped_for_speech() {
        let md = "## План на **завтра**\n\nСначала *созвон* с [Олегом](https://t.me/oleg), потом `cargo test`.\n\n```rust\nfn main() {}\n```\n\n| Задача | Срок |\n|---|---|\n| Отчёт | пятница |\n\n- купить хлеб\n- позвонить маме 🙂\n\nПодробности: https://example.com/a?b=1.\n\n![схема](img.png)\n\n---\n\n> Цитата <b>важная</b>";
        assert_eq!(
            texts(md),
            [
                "План на завтра.",
                "Сначала созвон с Олегом, потом cargo test.",
                "купить хлеб. позвонить маме.",
                "Подробности: ссылка.",
                "Цитата важная",
            ]
        );
    }

    #[test]
    fn code_only_text_has_nothing_to_read() {
        assert!(prepare("```\nls -la\n```\n\n| a | b |\n|---|---|").is_empty());
        assert!(
            prepare("https://example.com")
                .iter()
                .all(|p| p.text == "ссылка")
        );
    }

    /// add-tts "Times, money and abbreviations spoken".
    #[test]
    fn times_money_and_abbreviations_spoken() {
        assert_eq!(
            texts("Встреча в 15:00, обед в 9:05 и звонок в 18:30."),
            ["Встреча в 15 ноль-ноль, обед в 9 ноль 5 и звонок в 18 30."]
        );
        assert_eq!(
            texts("Версия 1:2:3 и счёт 3:2."),
            ["Версия 1:2:3 и счёт 3:2."]
        );
        assert_eq!(
            texts("Билет стоит 500 ₽, кофе 21₽, такси 1 500 руб. и обед $12."),
            ["Билет стоит 500 рублей, кофе 21 рубль, такси 1 500 рублей и обед 12 долларов."]
        );
        assert_eq!(
            texts("См. п. 3.2, т.е. раздел про README и pull request."),
            ["Смотри пункт 3.2, то есть раздел про ридми и пул реквест."]
        );
        // English text is left as the voice reads it
        assert_eq!(
            texts("Open the README at 9:30."),
            ["Open the README at 9:30."]
        );
        assert_eq!(prepare("Open the README.")[0].lang, Lang::En);
    }

    #[test]
    fn long_paragraphs_split_at_sentences() {
        let s = "Это довольно длинное предложение для проверки. ".repeat(40);
        let p = prepare(&s);
        assert!(p.len() > 1);
        assert!(p.iter().all(|x| x.text.len() <= MAX_PARAGRAPH), "{p:?}");
        assert!(p.iter().all(|x| x.text.ends_with('.')));
    }

    #[test]
    fn plural_forms() {
        let f = |n| plural(n, "рубль", "рубля", "рублей");
        assert_eq!(
            [f(1), f(2), f(5), f(11), f(21), f(112), f(1_000)],
            [
                "рубль",
                "рубля",
                "рублей",
                "рублей",
                "рубль",
                "рублей",
                "рублей"
            ]
        );
    }

    /// simplify-voice-ux "The first sound comes after one sentence".
    #[test]
    fn first_sentence_is_split_off() {
        let p = split_first_sentence(prepare(
            "Сегодня у тебя три встречи и один дедлайн. Первая в десять. Вторая в двенадцать.\n\nПотом свободно.",
        ));
        let t: Vec<&str> = p.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(
            t,
            [
                "Сегодня у тебя три встречи и один дедлайн.",
                "Первая в десять. Вторая в двенадцать.",
                "Потом свободно."
            ]
        );
        // a short first sentence or a single one stays whole
        assert_eq!(
            split_first_sentence(prepare("Да. Конечно, сделаю.")).len(),
            1
        );
        assert_eq!(
            split_first_sentence(prepare("Одно длинное предложение без точки")).len(),
            1
        );
        assert!(split_first_sentence(vec![]).is_empty());
    }
}
