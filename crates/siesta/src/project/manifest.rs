//! `siesta.toml`: what a project is and what it depends on
//! (siesta-build.md section 2). Unknown keys and sections are errors, so a
//! misspelt `[dep]` is not silently a project with no dependencies.

use std::collections::HashSet;

use super::ParseError;
use super::toml::{self, Entry, Value};

pub const FILE: &str = "siesta.toml";
pub const DEFAULT_MAIN: &str = "src/main.sie";
/// The VMs `run` may start: a project file cannot name another program.
pub const VMS: [&str; 2] = ["lazyvm", "lazyvm-ui"];

#[derive(Clone, Debug)]
pub struct Project {
    pub name: String,
    pub version: String,
    /// Relative to the project, with `/` separators.
    pub main: String,
    /// Whether `main` was written: a missing default main makes a library,
    /// a missing named one is an error.
    pub main_given: bool,
    pub vm: String,
    pub repos: Vec<String>,
    pub deps: Vec<Dep>,
    pub test_deps: Vec<Dep>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dep {
    pub name: String,
    pub kind: DepKind,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DepKind {
    /// `"group:name" = "version"`: a repository jar (S17-05).
    Repo { version: String },
    /// A directory holding its own `siesta.toml`, relative to this project.
    Dir(String),
    /// A jar file, relative to this project.
    Jar(String),
}

pub fn parse(text: &str) -> Result<Project, ParseError> {
    let doc = toml::parse(text)?;
    let mut p = Project {
        name: String::new(),
        version: String::new(),
        main: DEFAULT_MAIN.into(),
        main_given: false,
        vm: VMS[0].into(),
        repos: Vec::new(),
        deps: Vec::new(),
        test_deps: Vec::new(),
    };
    for section in &doc.sections {
        let deps = match section.name.as_str() {
            "" => {
                root_keys(&mut p, &section.entries)?;
                continue;
            }
            "deps" => &mut p.deps,
            "test-deps" => &mut p.test_deps,
            other => return Err(at(section.line, format!("unknown section [{other}]"))),
        };
        for e in &section.entries {
            deps.push(dep(e)?);
        }
    }
    let names: HashSet<&str> = p.deps.iter().map(|d| d.name.as_str()).collect();
    if let Some(d) = p.test_deps.iter().find(|t| names.contains(t.name.as_str())) {
        return Err(at(d.line, format!("`{}` is in [deps] already", d.name)));
    }
    // A missing key has no line of its own: line 0 is printed as none.
    if p.name.is_empty() {
        return Err(at(0, "`name` is required".into()));
    }
    if p.version.is_empty() {
        return Err(at(0, "`version` is required".into()));
    }
    Ok(p)
}

fn root_keys(p: &mut Project, entries: &[Entry]) -> Result<(), ParseError> {
    for e in entries {
        match e.key.as_str() {
            "name" => p.name = checked(e, string(e)?, valid_name)?,
            "version" => p.version = checked(e, string(e)?, valid_version)?,
            "main" => {
                let main = checked(e, string(e)?, valid_path)?.replace('\\', "/");
                p.main = main.trim_start_matches("./").to_string();
                if !inside(&p.main) {
                    return Err(at(
                        e.line,
                        format!("`main` {main:?} is not a file of the project"),
                    ));
                }
                p.main_given = true;
            }
            "vm" => p.vm = checked(e, string(e)?, |v| VMS.contains(&v))?,
            "repos" => {
                let Value::List(items) = &e.value else {
                    return Err(at(e.line, "`repos` is a list of strings".into()));
                };
                if let Some(bad) = items.iter().find(|r| !r.starts_with("https://")) {
                    return Err(at(e.line, format!("repository {bad:?} is not https")));
                }
                p.repos = items.clone();
            }
            other => return Err(at(e.line, format!("unknown key `{other}`"))),
        }
    }
    Ok(())
}

fn dep(e: &Entry) -> Result<Dep, ParseError> {
    let value = string(e)?;
    let kind = if let Some((group, artifact)) = e.key.split_once(':') {
        if !valid_name(group) || !valid_name(artifact) {
            return Err(at(e.line, format!("`{}` is not group:name", e.key)));
        }
        DepKind::Repo {
            version: checked(e, value, valid_version)?,
        }
    } else if !valid_name(&e.key) {
        return Err(at(
            e.line,
            format!("`{}` is not a valid dependency name", e.key),
        ));
    } else if checked(e, value.clone(), valid_path)?
        .to_ascii_lowercase()
        .ends_with(".jar")
    {
        DepKind::Jar(value.replace('\\', "/"))
    } else {
        DepKind::Dir(value.replace('\\', "/"))
    };
    Ok(Dep {
        name: e.key.clone(),
        kind,
        line: e.line,
    })
}

fn string(e: &Entry) -> Result<String, ParseError> {
    match &e.value {
        Value::Str(s) => Ok(s.clone()),
        Value::List(_) => Err(at(e.line, format!("`{}` is a string, not a list", e.key))),
    }
}

fn checked(e: &Entry, v: String, ok: impl Fn(&str) -> bool) -> Result<String, ParseError> {
    if ok(&v) {
        Ok(v)
    } else {
        Err(at(e.line, format!("`{}` has a bad value {v:?}", e.key)))
    }
}

fn at(line: usize, message: String) -> ParseError {
    ParseError { line, message }
}

/// A project or dependency name: it becomes `build/<name>.jar` and a word
/// of a lock line, so letters, digits, `.`, `_` and `-` only, and never a
/// path such as `..`.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A version is one word of a lock line.
fn valid_version(s: &str) -> bool {
    !s.is_empty() && s != "-" && !s.chars().any(char::is_whitespace)
}

/// A path that stays in the project: relative, with no `..` step and no
/// drive, so `main` cannot name a file elsewhere.
fn inside(path: &str) -> bool {
    !path.starts_with('/') && !path.contains(':') && path.split('/').all(|step| step != "..")
}

/// A path: not empty, and no line break (the lock keeps it on one line).
fn valid_path(s: &str) -> bool {
    !s.trim().is_empty() && !s.contains(['\n', '\r'])
}
