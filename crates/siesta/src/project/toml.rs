//! The TOML subset `siesta.toml` is written in (siesta-build.md section 2):
//! comments, `[section]` headers, and `key = "string"` or
//! `key = ["a", "b"]` on one line, with bare or quoted keys. Everything it
//! accepts is real TOML (v1.0.0) meaning the same thing, so other TOML
//! readers agree with it; what it does not take is refused with the line.
//!
//! Strings are basic strings (`"..."`) with TOML's escapes. Literal strings,
//! multi-line strings and arrays, numbers, booleans, dates, inline tables
//! and dotted keys are refused, not ignored.

use std::collections::HashSet;

use super::ParseError;

/// A value: every value in the subset is a string or a list of strings.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    List(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub value: Value,
    /// 1-based, for messages.
    pub line: usize,
}

/// A table: the keys before the first header (`name` is empty) or under one.
#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    pub line: usize,
    pub entries: Vec<Entry>,
    /// The keys seen, so a long file is not checked line against line.
    keys: HashSet<String>,
}

/// A parsed file: the root table first, then each `[section]` in order.
#[derive(Debug)]
pub struct Doc {
    pub sections: Vec<Section>,
    /// The section names seen, the root's empty one included.
    names: HashSet<String>,
}

pub fn parse(text: &str) -> Result<Doc, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut doc = Doc {
        sections: vec![Section {
            name: String::new(),
            line: 0,
            entries: Vec::new(),
            keys: HashSet::new(),
        }],
        names: HashSet::from([String::new()]),
    };
    for (i, raw) in text.split('\n').enumerate() {
        let line = i + 1;
        let body = raw.strip_suffix('\r').unwrap_or(raw);
        parse_line(&mut doc, body, line).map_err(|message| ParseError { line, message })?;
    }
    Ok(doc)
}

fn parse_line(doc: &mut Doc, body: &str, line: usize) -> Result<(), String> {
    if let Some(c) = body.chars().find(|&c| is_control(c)) {
        return Err(format!("control character U+{:04X}", c as u32));
    }
    let mut cur = Cursor::new(body);
    cur.skip_ws();
    if cur.at_end_of_line() {
        return Ok(());
    }
    if cur.eat('[') {
        cur.skip_ws();
        let name = cur.key()?;
        cur.skip_ws();
        cur.expect(']', "`]` after the section name")?;
        cur.end_of_line()?;
        if !doc.names.insert(name.clone()) {
            return Err(format!("section [{name}] appears twice"));
        }
        doc.sections.push(Section {
            name,
            line,
            entries: Vec::new(),
            keys: HashSet::new(),
        });
        return Ok(());
    }
    let key = cur.key()?;
    cur.skip_ws();
    cur.expect('=', "`=` after the key")?;
    cur.skip_ws();
    let value = cur.value()?;
    cur.end_of_line()?;
    let section = doc.sections.last_mut().ok_or("no table")?;
    if !section.keys.insert(key.clone()) {
        return Err(format!("key `{key}` appears twice"));
    }
    section.entries.push(Entry { key, value, line });
    Ok(())
}

/// TOML refuses control characters other than tab anywhere in a line,
/// comments included; they must be escaped inside strings.
fn is_control(c: char) -> bool {
    (c < ' ' && c != '\t') || c == '\u{7f}'
}

fn is_bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

struct Cursor<'a> {
    rest: std::str::Chars<'a>,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a str) -> Self {
        Cursor { rest: s.chars() }
    }

    fn peek(&self) -> Option<char> {
        self.rest.clone().next()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.rest.next();
            return true;
        }
        false
    }

    fn expect(&mut self, c: char, what: &str) -> Result<(), String> {
        if self.eat(c) {
            Ok(())
        } else {
            Err(format!("expected {what}"))
        }
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.rest.next();
        }
    }

    fn at_end_of_line(&self) -> bool {
        matches!(self.peek(), None | Some('#'))
    }

    /// Only whitespace and a comment may follow a value or a header.
    fn end_of_line(&mut self) -> Result<(), String> {
        self.skip_ws();
        if self.at_end_of_line() {
            Ok(())
        } else {
            Err("unexpected text after the value".into())
        }
    }

    fn key(&mut self) -> Result<String, String> {
        let key = if self.peek() == Some('"') {
            self.string()?
        } else {
            let mut k = String::new();
            while let Some(c) = self.peek().filter(|&c| is_bare(c)) {
                k.push(c);
                self.rest.next();
            }
            if k.is_empty() {
                return Err("expected a key".into());
            }
            k
        };
        if self.peek() == Some('.') {
            return Err("dotted keys are not supported; quote the key".into());
        }
        Ok(key)
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some('"') => Ok(Value::Str(self.string()?)),
            Some('[') => {
                self.rest.next();
                self.list().map(Value::List)
            }
            Some('\'') => Err("literal strings are not supported; use \"...\"".into()),
            _ => Err("expected a string in double quotes or a list of them".into()),
        }
    }

    /// The items of a one-line array, after its `[`; a trailing comma is allowed.
    fn list(&mut self) -> Result<Vec<String>, String> {
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.eat(']') {
                return Ok(items);
            }
            if self.peek().is_none() {
                return Err("a list must end on its line with `]`".into());
            }
            items.push(self.string()?);
            self.skip_ws();
            if !self.eat(',') {
                self.skip_ws();
                return self.expect(']', "`,` or `]` in the list").map(|_| items);
            }
        }
    }

    /// A basic string, from its opening quote (TOML 1.0, "String").
    fn string(&mut self) -> Result<String, String> {
        self.expect('"', "a string in double quotes")?;
        let mut s = String::new();
        loop {
            match self.rest.next() {
                None => return Err("unterminated string".into()),
                Some('"') => break,
                Some('\\') => s.push(self.escape()?),
                Some(c) => s.push(c),
            }
        }
        if s.is_empty() && self.peek() == Some('"') {
            return Err("multi-line strings are not supported".into());
        }
        Ok(s)
    }

    fn escape(&mut self) -> Result<char, String> {
        Ok(match self.rest.next() {
            Some('b') => '\u{8}',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('f') => '\u{c}',
            Some('r') => '\r',
            Some('"') => '"',
            Some('\\') => '\\',
            Some('u') => self.unicode(4)?,
            Some('U') => self.unicode(8)?,
            Some(c) => return Err(format!("unknown escape `\\{c}`")),
            None => return Err("unterminated string".into()),
        })
    }

    fn unicode(&mut self, digits: usize) -> Result<char, String> {
        let mut v: u32 = 0;
        for _ in 0..digits {
            let d = self
                .rest
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or("bad \\u escape: hex digits expected")?;
            // At most eight digits, so this cannot overflow a u32.
            v = v * 16 + d;
        }
        char::from_u32(v).ok_or_else(|| format!("\\u escape U+{v:X} is not a character"))
    }
}

/// `s` as a TOML basic string.
pub fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if is_control(c) => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `k` as a key: bare when TOML allows it, quoted otherwise.
pub fn key(k: &str) -> String {
    if !k.is_empty() && k.chars().all(is_bare) {
        k.to_string()
    } else {
        quote(k)
    }
}

/// `text` with `key = "value"` added at the end of `[section]`, which is
/// appended when the file has none. The rest of the file is kept as it is.
pub fn insert(text: &str, section: &str, k: &str, value: &str) -> Result<String, ParseError> {
    let doc = parse(text)?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let entry = format!("{} = {}", key(k), quote(value));
    let Some(s) = doc.sections.iter().find(|s| s.name == section) else {
        let mut out = text.to_string();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(newline);
        }
        out.push_str(&format!(
            "{newline}[{}]{newline}{entry}{newline}",
            key(section)
        ));
        return Ok(out);
    };
    let after = s.entries.last().map_or(s.line, |e| e.line);
    let mut lines: Vec<&str> = text.split('\n').collect();
    if after >= lines.len() {
        // The section's last line ends the file with no line break of its
        // own: give it one, so the new line does not inherit a half ending.
        return Ok(format!("{text}{newline}{entry}{newline}"));
    }
    let with_cr = format!("{entry}\r");
    let new_line = if newline == "\r\n" { &with_cr } else { &entry };
    lines.insert(after, new_line);
    Ok(lines.join("\n"))
}
