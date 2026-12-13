//! `siesta.lock`: one line per jar, written by `siestac add` and checked
//! by every build (siesta-build.md section 4):
//!
//! ```text
//! <name> <version or -> <size> sha256:<64 hex digits> <url or path>
//! ```
//!
//! The url or path is the rest of the line, so a path may hold spaces.
//! Lines starting with `#` and blank lines are ignored.

use super::ParseError;
use super::manifest::valid_name;
use super::sha256::hex_digest;

pub const FILE: &str = "siesta.lock";
const HEADER: &str = "# Written by `siestac add`: the jars this project uses, pinned by SHA-256.\n";

#[derive(Clone, Debug, PartialEq)]
pub struct LockLine {
    pub name: String,
    /// `None` for a local jar, written `-`.
    pub version: Option<String>,
    pub size: u64,
    /// 64 lower-case hex digits.
    pub sha256: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lock {
    pub lines: Vec<LockLine>,
}

impl LockLine {
    /// The line for a jar's bytes.
    pub fn of(name: &str, version: Option<&str>, bytes: &[u8], source: &str) -> LockLine {
        LockLine {
            name: name.into(),
            version: version.map(Into::into),
            size: bytes.len() as u64,
            sha256: hex_digest(bytes),
            source: source.into(),
        }
    }
}

impl Lock {
    pub fn get(&self, name: &str) -> Option<&LockLine> {
        self.lines.iter().find(|l| l.name == name)
    }

    /// Adds `line`, replacing the one of the same name.
    pub fn set(&mut self, line: LockLine) {
        self.lines.retain(|l| l.name != line.name);
        self.lines.push(line);
    }

    /// The file's text: sorted by name, so `add` order does not show in diffs.
    pub fn render(&self) -> String {
        let mut lines: Vec<&LockLine> = self.lines.iter().collect();
        lines.sort_by(|a, b| a.name.cmp(&b.name));
        let mut out = String::from(HEADER);
        for l in lines {
            out.push_str(&format!(
                "{} {} {} sha256:{} {}\n",
                l.name,
                l.version.as_deref().unwrap_or("-"),
                l.size,
                l.sha256,
                l.source
            ));
        }
        out
    }
}

pub fn parse(text: &str) -> Result<Lock, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lock = Lock::default();
    let mut names = std::collections::HashSet::new();
    for (i, raw) in text.split('\n').enumerate() {
        let body = raw.strip_suffix('\r').unwrap_or(raw);
        if body.trim().is_empty() || body.starts_with('#') {
            continue;
        }
        let line = parse_line(body).map_err(|message| ParseError {
            line: i + 1,
            message,
        })?;
        if !names.insert(line.name.clone()) {
            return Err(ParseError {
                line: i + 1,
                message: format!("`{}` is locked twice", line.name),
            });
        }
        lock.lines.push(line);
    }
    Ok(lock)
}

fn parse_line(body: &str) -> Result<LockLine, String> {
    if body.chars().any(|c| c.is_control() && c != '\t') {
        return Err("control character in the line".into());
    }
    let mut words = body.splitn(5, ' ');
    let mut next = |what: &str| {
        words
            .next()
            .filter(|w| !w.is_empty())
            .ok_or_else(|| format!("expected {what}: <name> <version> <size> sha256:<hex> <path>"))
    };
    let name = next("a name")?;
    let version = next("a version")?;
    let size = next("a size")?;
    let digest = next("a digest")?;
    let source = next("a path or url")?;
    if !valid_name(name)
        && !name
            .split_once(':')
            .is_some_and(|(g, n)| valid_name(g) && valid_name(n))
    {
        return Err(format!("`{name}` is not a dependency name"));
    }
    if !size.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("size `{size}` is not a number"));
    }
    let size: u64 = size
        .parse()
        .map_err(|_| format!("size `{size}` is too large"))?;
    let hex = digest
        .strip_prefix("sha256:")
        .filter(|h| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or_else(|| format!("`{digest}` is not sha256: and 64 lower-case hex digits"))?;
    Ok(LockLine {
        name: name.into(),
        version: (version != "-").then(|| version.to_string()),
        size,
        sha256: hex.into(),
        source: source.into(),
    })
}

/// Refuses `bytes` as dependency `name` unless they are the jar its lock
/// line pins, so a jar whose bytes changed never reaches a class path.
pub fn check(lock: &Lock, name: &str, source: &str, bytes: &[u8]) -> Result<(), String> {
    let Some(want) = lock.get(name) else {
        return Err(format!(
            "`{name}` ({source}) has no line in {FILE}: run `siestac add {source}`"
        ));
    };
    if want.source != source {
        return Err(format!(
            "{FILE} locks `{name}` as {}, but siesta.toml names {source}: run `siestac add {source}`",
            want.source
        ));
    }
    let got = LockLine::of(name, None, bytes, source);
    if got.size != want.size || got.sha256 != want.sha256 {
        return Err(format!(
            "`{name}` ({source}) is not the jar {FILE} pins: it is sha256:{} ({} bytes), the lock says sha256:{} ({} bytes)",
            got.sha256, got.size, want.sha256, want.size
        ));
    }
    Ok(())
}
