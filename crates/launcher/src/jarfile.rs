//! `-jar`: the manifest's `Main-Class` and `Class-Path` (JAR File Specification), and
//! LazyVM's runner jars.
//!
//! A runner jar's manifest says `LazyVM-Run: argument`: when its first argument is a `.jar`
//! file it runs that jar, with the rest of the arguments; otherwise it runs its own
//! `Main-Class`, which tells the user what it is for. LazyOS opens a `.jar` file this way
//! (its `os.lazy.jarrun` package, docs/os.md): `init` starts the runner under the runner's
//! own label with the file as its first argument, so the opened jar gets the runner's grants
//! and nothing more, and a start-menu launch (no file) shows the runner's window. A runner
//! never runs another runner.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use classfile::jar::{Jar, manifest_attributes};

use crate::options::Arg;

/// What `-jar app.jar` runs: the main class and the application class path.
pub struct JarLaunch {
    pub main_class: String,
    /// The jar run (the runner's argument for a runner); its `Class-Path` is expanded by
    /// `vm::ClassPath`.
    pub classpath: Vec<PathBuf>,
    /// The program's arguments.
    pub args: Vec<Arg>,
}

/// The manifest attribute of a runner jar, and its one value.
const RUN: &str = "LazyVM-Run";
const RUN_ARGUMENT: &str = "argument";

/// Reads `jar`'s manifest; `args` are the arguments after it. Errors carry `java`'s
/// wording where it has one, ready to print.
pub fn resolve(jar: &Path, args: &[Arg]) -> Result<JarLaunch, String> {
    let attrs = read_attributes(jar)?;
    let Some(run) = get(&attrs, RUN) else {
        return launch(jar, &attrs, args.to_vec());
    };
    if !run.eq_ignore_ascii_case(RUN_ARGUMENT) {
        return Err(format!("{}: unknown {RUN}: {run}", jar.display()));
    }
    let target = args
        .first()
        .map(|a| PathBuf::from(platform::wtf::from_units(a)));
    let Some(target) = target.filter(|t| is_jar_name(t)) else {
        return launch(jar, &attrs, args.to_vec());
    };
    let attrs = read_attributes(&target)?;
    if get(&attrs, RUN).is_some() {
        return Err(format!(
            "{}: a runner jar cannot run another",
            target.display()
        ));
    }
    launch(&target, &attrs, without_attempt(&args[1..]))
}

/// The opened jar's arguments: LazyOS's `init` ends every argv it starts with `attempt=<n>`,
/// its restart count, which is the runner's and means nothing to the jar it runs.
fn without_attempt(args: &[Arg]) -> Vec<Arg> {
    let count = |a: &Arg| {
        let text = String::from_utf16_lossy(a);
        text.strip_prefix("attempt=")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    match args.split_last() {
        Some((last, rest)) if count(last) => rest.to_vec(),
        _ => args.to_vec(),
    }
}

/// The launch of an ordinary jar: its main class, itself as the class path.
fn launch(jar: &Path, attrs: &[(String, String)], args: Vec<Arg>) -> Result<JarLaunch, String> {
    let main_class = get(attrs, "Main-Class")
        .filter(|m| !m.is_empty())
        .ok_or_else(|| format!("no main manifest attribute, in {}", jar.display()))?
        .to_owned();
    // The jar's Class-Path is followed by the class path itself
    // (`vm::ClassPath::open`), as for any jar given with -cp.
    Ok(JarLaunch {
        main_class,
        classpath: vec![jar.to_path_buf()],
        args,
    })
}

/// Whether `path` ends in `.jar`, in any case: the only files a runner runs.
fn is_jar_name(path: &Path) -> bool {
    let ext: Option<OsString> = path.extension().map(|e| e.to_ascii_lowercase());
    ext.as_deref() == Some(std::ffi::OsStr::new("jar"))
}

fn read_attributes(jar: &Path) -> Result<Vec<(String, String)>, String> {
    let shown = jar.display();
    let corrupt = || format!("Error: Invalid or corrupt jarfile {shown}");
    let data =
        std::fs::read(jar).map_err(|_| format!("Error: Unable to access jarfile {shown}"))?;
    let archive = Jar::open(data).map_err(|_| corrupt())?;
    attributes(&archive).ok_or_else(corrupt)
}

/// The manifest's main attributes; an empty list without a manifest, `None`
/// when the manifest is unreadable or malformed.
fn attributes(jar: &Jar) -> Option<Vec<(String, String)>> {
    match jar.read("META-INF/MANIFEST.MF").ok()? {
        Some(m) => manifest_attributes(&String::from_utf8_lossy(&m)).ok(),
        None => Some(Vec::new()),
    }
}

fn get<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim())
}

#[cfg(test)]
mod tests;
