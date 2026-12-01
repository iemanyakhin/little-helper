//! A small tokenizer for the rule parser and the post-check: words (lowercased, ё → е),
//! digit runs and single punctuation characters, with byte spans into the original text.

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Word(String),
    /// Value and the number of digits ("03" has 2).
    Num(u32, usize),
    Punct(char),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
    /// The original spelling (for case-sensitive checks such as "ET").
    pub raw: String,
}

impl Token {
    pub fn word(&self) -> Option<&str> {
        match &self.tok {
            Tok::Word(w) => Some(w),
            _ => None,
        }
    }

    pub fn num(&self) -> Option<u32> {
        match self.tok {
            Tok::Num(n, _) => Some(n),
            _ => None,
        }
    }

    pub fn digits(&self) -> usize {
        match self.tok {
            Tok::Num(_, d) => d,
            _ => 0,
        }
    }

    pub fn punct(&self) -> Option<char> {
        match self.tok {
            Tok::Punct(c) => Some(c),
            _ => None,
        }
    }

    pub fn is(&self, w: &str) -> bool {
        self.word() == Some(w)
    }
}

pub fn fold(c: char) -> char {
    match c {
        'ё' | 'Ё' => 'е',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

pub fn lex(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c.is_whitespace() {
            continue;
        }
        if c.is_alphabetic() {
            let mut w = String::new();
            w.push(fold(c));
            let mut end = i + c.len_utf8();
            while let Some(&(j, d)) = it.peek() {
                if d.is_alphabetic() || d == '\'' || d == '’' {
                    if d.is_alphabetic() {
                        w.push(fold(d));
                    }
                    end = j + d.len_utf8();
                    it.next();
                } else {
                    break;
                }
            }
            out.push(Token {
                tok: Tok::Word(w),
                start: i,
                end,
                raw: text[i..end].to_string(),
            });
        } else if c.is_ascii_digit() {
            let mut end = i + 1;
            while let Some(&(j, d)) = it.peek() {
                if d.is_ascii_digit() {
                    end = j + 1;
                    it.next();
                } else {
                    break;
                }
            }
            let s = &text[i..end];
            let n = s.parse::<u32>().unwrap_or(u32::MAX);
            out.push(Token {
                tok: Tok::Num(n, s.len()),
                start: i,
                end,
                raw: s.to_string(),
            });
        } else {
            let end = i + c.len_utf8();
            out.push(Token {
                tok: Tok::Punct(if c == '–' || c == '—' { '-' } else { c }),
                start: i,
                end,
                raw: text[i..end].to_string(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        let t = lex("Завтра в 15:30, 3-го Ёлки 10am");
        let kinds: Vec<String> = t
            .iter()
            .map(|t| match &t.tok {
                Tok::Word(w) => w.clone(),
                Tok::Num(n, _) => n.to_string(),
                Tok::Punct(c) => c.to_string(),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "завтра",
                "в",
                "15",
                ":",
                "30",
                ",",
                "3",
                "-",
                "го",
                "елки",
                "10",
                "am"
            ]
        );
        assert_eq!(t[10].end, t[11].start, "10am is adjacent");
    }
}
