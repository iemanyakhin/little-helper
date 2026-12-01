//! Line-preserving edits of `settings.yaml` (spec: settings, "Hand edits preserved"; design §5).
//!
//! Only block-style mappings are edited in place: a key path is found by indentation, its value
//! line replaced (the value is written as one-line JSON, which is valid YAML), missing keys are
//! appended to the end of their parent block, and removed keys take their nested block (and
//! parents left empty) with them. Anything else (flow maps on the path, odd layouts) returns
//! `None`, and the caller rewrites the file from the data instead.

use serde_json::Value;

/// One physical line, split into indent and content.
#[derive(Debug, Clone)]
struct Line {
    text: String,
}

impl Line {
    fn indent(&self) -> usize {
        self.text.len() - self.text.trim_start_matches(' ').len()
    }

    /// Blank or comment-only.
    fn is_filler(&self) -> bool {
        let t = self.text.trim();
        t.is_empty() || t.starts_with('#')
    }

    /// `key` when the line is `key:` or `key: value` (plain or quoted key).
    fn key(&self) -> Option<String> {
        let t = self.text.trim_start();
        if t.starts_with('-') || t.starts_with('#') {
            return None;
        }
        let (k, rest) = if let Some(r) = t.strip_prefix('"') {
            let end = r.find('"')?;
            (r[..end].to_string(), &r[end + 1..])
        } else if let Some(r) = t.strip_prefix('\'') {
            let end = r.find('\'')?;
            (r[..end].to_string(), &r[end + 1..])
        } else {
            let end = t.find(':')?;
            (t[..end].trim_end().to_string(), &t[end..])
        };
        let rest = rest.trim_start();
        if !rest.starts_with(':') {
            return None;
        }
        let after = &rest[1..];
        if !(after.is_empty() || after.starts_with(' ') || after.starts_with('\t')) {
            return None;
        }
        Some(k)
    }

    /// Text after `key:` without a trailing comment (rough: `#` after a space).
    fn inline_value(&self) -> String {
        let t = self.text.trim_start();
        let after = match t.find(':') {
            Some(i) => &t[i + 1..],
            None => "",
        };
        let after = after.trim();
        if after.starts_with('#') {
            return String::new();
        }
        after.to_string()
    }
}

fn lines(text: &str) -> Vec<Line> {
    text.lines()
        .map(|l| Line {
            text: l.to_string(),
        })
        .collect()
}

fn join(ls: &[Line]) -> String {
    let mut s = ls
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s
}

/// End (exclusive) of the block of the key at `i`: following lines indented deeper, plus
/// filler lines between them (trailing filler is not part of the block).
fn block_end(ls: &[Line], i: usize) -> usize {
    let ind = ls[i].indent();
    let mut end = i + 1;
    let mut j = i + 1;
    while j < ls.len() {
        if ls[j].is_filler() {
            j += 1;
            continue;
        }
        if ls[j].indent() > ind {
            j += 1;
            end = j;
        } else {
            break;
        }
    }
    end
}

/// Index of `key` among the direct children of the range `[start, end)`, whose child indent
/// is the indent of its first content line.
fn find_child(ls: &[Line], start: usize, end: usize, key: &str) -> Result<Option<usize>, ()> {
    let Some(first) = (start..end).find(|&j| !ls[j].is_filler()) else {
        return Ok(None);
    };
    let ind = ls[first].indent();
    let mut j = first;
    while j < end {
        if ls[j].is_filler() {
            j += 1;
            continue;
        }
        if ls[j].indent() != ind {
            // a deeper line outside a key block, or a dedent: not a plain mapping
            return Err(());
        }
        let Some(k) = ls[j].key() else {
            return Err(());
        };
        if k == key {
            return Ok(Some(j));
        }
        j = block_end(ls, j);
    }
    Ok(None)
}

/// Child indent of the range, or `parent + 2` when empty.
fn child_indent(ls: &[Line], start: usize, end: usize, parent: Option<usize>) -> usize {
    (start..end)
        .find(|&j| !ls[j].is_filler())
        .map(|j| ls[j].indent())
        .unwrap_or_else(|| parent.map_or(0, |p| p + 2))
}

fn render(v: &Value) -> String {
    serde_json::to_string(v).expect("json")
}

/// `text` with the value at `path` set to `value`; `None` when the layout is not editable.
pub fn set(text: &str, path: &[&str], value: &Value) -> Option<String> {
    let mut ls = lines(text);
    // drop a leading document marker only if nothing else is unusual
    if ls.iter().any(|l| {
        let t = l.text.trim();
        t == "---" || t == "..." || l.text.starts_with('\t')
    }) {
        return None;
    }
    let (mut start, mut end, mut parent) = (0usize, ls.len(), None::<usize>);
    for (depth, key) in path.iter().enumerate() {
        let last = depth + 1 == path.len();
        match find_child(&ls, start, end, key).ok()? {
            Some(i) => {
                if last {
                    let ind = ls[i].indent();
                    let bend = block_end(&ls, i);
                    let k = ls[i].text.trim_start();
                    let key_text = &k[..k.find(':')?];
                    let new = Line {
                        text: format!("{}{}: {}", " ".repeat(ind), key_text, render(value)),
                    };
                    ls.splice(i..bend, [new]);
                    return Some(join(&ls));
                }
                if !ls[i].inline_value().is_empty() {
                    return None; // flow map or scalar where a mapping is needed
                }
                parent = Some(ls[i].indent());
                start = i + 1;
                end = block_end(&ls, i);
            }
            None => {
                let ind = child_indent(&ls, start, end, parent);
                let mut new = Vec::new();
                for (n, k) in path[depth..].iter().enumerate() {
                    let pad = " ".repeat(ind + 2 * n);
                    if depth + n + 1 == path.len() {
                        new.push(Line {
                            text: format!("{pad}{k}: {}", render(value)),
                        });
                    } else {
                        new.push(Line {
                            text: format!("{pad}{k}:"),
                        });
                    }
                }
                // after the last content line of the range (comments after it stay below)
                let at = (start..end)
                    .rev()
                    .find(|&j| !ls[j].is_filler())
                    .map_or(start, |j| j + 1);
                ls.splice(at..at, new);
                return Some(join(&ls));
            }
        }
    }
    None
}

/// `text` without the key at `path` (and parents left empty); unchanged when absent.
pub fn remove(text: &str, path: &[&str]) -> Option<String> {
    let mut ls = lines(text);
    if ls.iter().any(|l| {
        let t = l.text.trim();
        t == "---" || t == "..." || l.text.starts_with('\t')
    }) {
        return None;
    }
    // indexes of the key line at each depth
    let mut found = Vec::new();
    let (mut start, mut end) = (0usize, ls.len());
    for (depth, key) in path.iter().enumerate() {
        match find_child(&ls, start, end, key).ok()? {
            Some(i) => {
                found.push(i);
                if depth + 1 < path.len() {
                    if !ls[i].inline_value().is_empty() {
                        return None;
                    }
                    start = i + 1;
                    end = block_end(&ls, i);
                }
            }
            None => return Some(join(&ls)),
        }
    }
    // remove the deepest key, then each parent whose block became empty
    for d in (0..found.len()).rev() {
        let i = found[d];
        let bend = block_end(&ls, i);
        let empty = (i + 1..bend).all(|j| ls[j].is_filler());
        if d + 1 == found.len() || empty {
            ls.drain(i..bend);
        } else {
            break;
        }
    }
    Some(join(&ls))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replace_nested_and_keep_comments() {
        let t =
            "# top\nagent:\n  max_steps: 3 # mine\nmodules:\n  productivity:\n    enabled: false\n";
        let out = set(t, &["modules", "productivity", "enabled"], &json!(true)).unwrap();
        assert_eq!(
            out,
            "# top\nagent:\n  max_steps: 3 # mine\nmodules:\n  productivity:\n    enabled: true\n"
        );
    }

    #[test]
    fn insert_missing_path() {
        let t = "# top\nagent:\n  max_steps: 3\n\n# end\n";
        let out = set(t, &["modules", "productivity", "enabled"], &json!(true)).unwrap();
        assert_eq!(
            out,
            "# top\nagent:\n  max_steps: 3\nmodules:\n  productivity:\n    enabled: true\n\n# end\n"
        );
        let out = set(t, &["agent", "max_turn_seconds"], &json!(5)).unwrap();
        assert_eq!(
            out,
            "# top\nagent:\n  max_steps: 3\n  max_turn_seconds: 5\n\n# end\n"
        );
        assert_eq!(
            set("", &["a", "b"], &json!("x")).unwrap(),
            "a:\n  b: \"x\"\n"
        );
    }

    #[test]
    fn replace_block_with_value_and_list() {
        let t = "nudges:\n  channels:\n    - app\n    - brief\n  tone: coach\n";
        let out = set(t, &["nudges", "channels"], &json!(["telegram"])).unwrap();
        assert_eq!(out, "nudges:\n  channels: [\"telegram\"]\n  tone: coach\n");
    }

    #[test]
    fn flow_map_is_not_edited() {
        assert!(
            set(
                "mcp: {allow_propose: true}\n",
                &["mcp", "allow_propose"],
                &json!(false)
            )
            .is_none()
        );
        assert!(set("---\na: 1\n", &["a"], &json!(2)).is_none());
    }

    #[test]
    fn remove_key_and_empty_parents() {
        let t = "# c\nnudges:\n  daily_limit: 5\nagent:\n  max_steps: 3\n";
        assert_eq!(
            remove(t, &["nudges", "daily_limit"]).unwrap(),
            "# c\nagent:\n  max_steps: 3\n"
        );
        let t = "nudges:\n  daily_limit: 5\n  tone: coach\n";
        assert_eq!(
            remove(t, &["nudges", "daily_limit"]).unwrap(),
            "nudges:\n  tone: coach\n"
        );
        assert_eq!(remove(t, &["agent", "x"]).unwrap(), t);
    }
}
