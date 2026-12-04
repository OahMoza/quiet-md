//! YAML front matter as ordered properties, so the interface can show and
//! edit them as fields instead of YAML text. The file stays the truth:
//! `markdown::front_matter` cuts the block off and writes it back byte for
//! byte, and nothing here rewrites a file — `set` returns the same front
//! matter with only the lines it was asked to change, so editing one scalar
//! leaves every other byte of the file alone.
//!
//! This is not a YAML parser. It reads the shapes a knowledge base writes —
//! top-level `key: value`, inline `[a, b]` lists, block sequences, `|` / `>`
//! blocks — keeps every value's text as written (inline `#` notes and their
//! alignment included), and flags what it cannot model (`malformed`) so the
//! interface shows the block raw and read-only instead of guessing.

/// One property's value, as the front matter wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// The text after `key:`, quotes and all, trimmed.
    Text(String),
    /// A one-line `[a, b]` list, items as written.
    Inline(Vec<String>),
    /// A block sequence of `- item` lines, items as written.
    List(Vec<String>),
    /// A `|` or `>` block: the indicator as written (`|`, `>`, `|-` …) and
    /// its lines with the block's own indent removed.
    Block { indicator: String, rows: Vec<String> },
}

/// One top-level property, and where it sits in the front matter text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub value: Value,
    /// Line indices into the front matter text: `start` is the `key:` line,
    /// `end` one past the last line of its value.
    pub start: usize,
    pub end: usize,
    /// What follows the value on the key line: the spacing and any `# note`.
    /// Kept so an edit leaves the author's words and alignment where they
    /// were.
    pub tail: String,
}

/// What `parse` read. `malformed` covers a tab used as indentation, a
/// top-level line that is neither `key: value` nor a continuation, and a
/// plain scalar continued on the next line: the interface shows the whole
/// block raw and does not offer to edit it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontMatter {
    pub props: Vec<Property>,
    pub malformed: bool,
}

/// The properties of a front matter text (what `markdown::front_matter`
/// returns first). Text with no `---` fences is empty, not malformed.
pub fn parse(front: &str) -> FrontMatter {
    if front.trim().is_empty() {
        return FrontMatter::default();
    }
    let lines: Vec<&str> = front.split_inclusive('\n').collect();
    let Some(close) = closing(&lines) else { return FrontMatter { props: Vec::new(), malformed: true } };
    let mut fm = FrontMatter::default();
    let mut i = 1;
    while i < close {
        let line = bare(lines[i]);
        if line.trim().is_empty() || line.starts_with('#') {
            i += 1;
            continue;
        }
        if line.starts_with([' ', '\t']) {
            // A continuation with nothing above it to continue.
            fm.malformed = true;
            i += 1;
            continue;
        }
        let Some((raw_key, rest)) = line.split_once(':') else {
            fm.malformed = true;
            i += 1;
            continue;
        };
        let key = raw_key.trim().to_string();
        if key.is_empty() {
            fm.malformed = true;
            i += 1;
            continue;
        }
        let (value, end, odd, tail) = value_at(&lines, i, close, rest);
        fm.malformed |= odd;
        fm.props.push(Property { key, value, start: i, end, tail });
        i = end;
    }
    fm
}

/// The same front matter with one property's lines replaced, every other
/// byte untouched. `None` when no property has that key: a missing key is a
/// decision for the caller, not a line this module invents.
pub fn set(front: &str, key: &str, value: &Value) -> Option<String> {
    let fm = parse(front);
    let prop = fm.props.iter().find(|p| p.key == key)?;
    if &prop.value == value {
        // Nothing to change: hand the text back as it was, spacing and all.
        return Some(front.to_string());
    }
    let lines: Vec<&str> = front.split_inclusive('\n').collect();
    let key_text = bare(lines[prop.start]).split_once(':').map_or(key, |(k, _)| k.trim_end());
    let out = render(key_text, &prop.tail, value, &child_indent(&lines, prop));
    splice(front, prop.start, prop.end, &out)
}

/// `set`, adding the property just before the closing fence when the front
/// matter has no such key yet: an entry can gain a `related_to` the moment a
/// relation is declared. `None` for text that is not front matter.
pub fn set_or_add(front: &str, key: &str, value: &Value) -> Option<String> {
    if let Some(out) = set(front, key, value) {
        return Some(out);
    }
    let lines: Vec<&str> = front.split_inclusive('\n').collect();
    let close = closing(&lines)?;
    let out = render(key, "", value, "  ");
    splice(front, close, close, &out)
}

/// `front` with `lines[start..end]` replaced by `out`.
fn splice(front: &str, start: usize, end: usize, out: &[String]) -> Option<String> {
    let lines: Vec<&str> = front.split_inclusive('\n').collect();
    if start > end || end > lines.len() {
        return None;
    }
    let eol = match ending(lines[start.min(lines.len().saturating_sub(1))]) { "" => "\n", e => e };
    let mut text = lines[..start].concat();
    text.push_str(&out.join(eol));
    if end > start {
        // The replaced span carries the ending of its own last line, so a file
        // that ended without one still does.
        text.push_str(ending(lines[end - 1]));
    } else {
        text.push_str(eol);
    }
    text.push_str(&lines[end..].concat());
    Some(text)
}

/// The lines one property takes: its `key: value`, or the key and its items.
fn render(key_text: &str, tail: &str, value: &Value, indent: &str) -> Vec<String> {
    match value {
        Value::Text(t) => vec![match t.as_str() {
            "" => format!("{key_text}:{tail}"),
            _ => format!("{key_text}: {}{tail}", quote(t)),
        }],
        Value::Inline(items) => {
            let shown: Vec<String> = items.iter().map(|it| quote(it)).collect();
            vec![format!("{key_text}: [{}]{tail}", shown.join(", "))]
        }
        Value::List(items) => {
            let mut out = vec![format!("{key_text}:{tail}")];
            for it in items {
                out.push(format!("{indent}- {}", quote(it)));
            }
            out
        }
        Value::Block { indicator, rows } => {
            let mut out = vec![format!("{key_text}: {}{tail}", if indicator.is_empty() { "|" } else { indicator })];
            for row in rows {
                out.push(if row.is_empty() { String::new() } else { format!("{indent}{row}") });
            }
            out
        }
    }
}

/// The closing `---` fence, the last one so a `---` inside a value cannot end
/// the block early; the blank lines `markdown::front_matter` keeps after it
/// stay outside.
fn closing(lines: &[&str]) -> Option<usize> {
    if lines.first().map(|l| bare(l)) != Some("---") {
        return None;
    }
    lines.iter().enumerate().skip(1).filter(|(_, l)| bare(l) == "---").map(|(i, _)| i).next_back()
}

/// One line without its ending.
fn bare(line: &str) -> &str {
    let l = line.strip_suffix('\n').unwrap_or(line);
    l.strip_suffix('\r').unwrap_or(l)
}

/// A line's own ending: `\r\n`, `\n`, or nothing at the end of a file.
fn ending(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

/// The value text and, separately, everything after it on the line (spacing
/// and an inline `# note`), so writing the value back reproduces the line.
fn split_tail(rest: &str) -> (&str, &str) {
    let mut quote: Option<char> = None;
    let mut cut = None;
    for (i, c) in rest.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') if i == 0 || rest[..i].ends_with([' ', '\t']) => {
                cut = Some(i);
                break;
            }
            _ => {}
        }
    }
    let head = cut.map_or(rest, |i| &rest[..i]);
    let end = head.trim_end().len();
    (head.trim(), &rest[end..])
}

fn value_at(lines: &[&str], key_line: usize, close: usize, rest: &str) -> (Value, usize, bool, String) {
    let (text, tail) = split_tail(rest);
    let tail = tail.to_string();
    let mut end = key_line + 1;
    while end < close {
        let line = bare(lines[end]);
        if line.trim().is_empty() || line.starts_with([' ', '\t']) {
            end += 1;
        } else {
            break;
        }
    }
    while end > key_line + 1 && bare(lines[end - 1]).trim().is_empty() {
        end -= 1;
    }
    let body = &lines[key_line + 1..end];
    let mut odd = body.iter().any(|l| bare(l).starts_with('\t'));

    if text.starts_with(['|', '>']) {
        let indent = first_indent(body);
        let mut rows: Vec<String> = body
            .iter()
            .map(|l| bare(l).get(indent..).unwrap_or(bare(l)).to_string())
            .collect();
        while rows.last().is_some_and(|r| r.is_empty()) {
            rows.pop();
        }
        return (Value::Block { indicator: text.to_string(), rows }, end, odd, tail);
    }
    if text.starts_with('[') && text.ends_with(']') {
        let inner = &text[1..text.len() - 1];
        let items = inner.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        return (Value::Inline(items), end, odd, tail);
    }
    if !text.is_empty() {
        return (Value::Text(text.to_string()), end, odd, tail);
    }
    let mut items = Vec::new();
    for line in body {
        let t = bare(line).trim_start();
        if t.is_empty() {
            continue;
        }
        match t.strip_prefix('-') {
            Some(item) => items.push(item.trim().to_string()),
            None => {
                // A plain scalar continued on the next line: legal YAML, not
                // a shape this module edits, so say so instead of guessing.
                odd = true;
                return (Value::Text(t.to_string()), end, odd, tail);
            }
        }
    }
    // `key:` with nothing under it is an empty scalar: YAML reads it as null,
    // and an empty sequence would have been written `[]`.
    if items.is_empty() {
        return (Value::Text(String::new()), end, odd, tail);
    }
    (Value::List(items), end, odd, tail)
}

/// How far the first non-blank continuation line is indented, in bytes.
fn first_indent(body: &[&str]) -> usize {
    body.iter().map(|l| bare(l)).find(|l| !l.trim().is_empty()).map_or(0, |l| l.len() - l.trim_start().len())
}

/// The indent a new value uses: the one the file already had, else two spaces.
fn child_indent(lines: &[&str], prop: &Property) -> String {
    let body = &lines[prop.start + 1..prop.end];
    let indent = first_indent(body);
    if indent == 0 { "  ".to_string() } else { " ".repeat(indent) }
}

/// A value as YAML can read it back: what already parses is left alone, the
/// rest is quoted.
fn quote(v: &str) -> String {
    let quoted = (v.starts_with('"') && v.ends_with('"') && v.len() > 1) || (v.starts_with('\'') && v.ends_with('\'') && v.len() > 1);
    let risky = v.starts_with(['-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', ' '])
        || v.ends_with(' ')
        || v.contains(": ")
        || v.contains(" #")
        || matches!(v, "~" | "null" | "true" | "false");
    if quoted || !risky {
        return v.to_string();
    }
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}
