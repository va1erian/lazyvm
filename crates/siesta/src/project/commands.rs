//! `siestac new`, `build`, `run`, `add` and `deps` on the project in the
//! current directory (siesta-build.md section 3). `test` is `testing`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use classfile::jar::Jar;

use super::build::{self, Built};
use super::graph;
use super::jars::{listed, repo_unsupported};
use super::lock::{self, LockLine};
use super::manifest::{self, DepKind, Project};
use super::toml;
use crate::launch::{status, vm_command};

/// The current directory, as the plan names it.
fn here() -> &'static Path {
    Path::new("")
}

pub fn new(dir: &str) -> Result<ExitCode, String> {
    let d = Path::new(dir);
    let name = sanitize(d.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let files = [
        (
            manifest::FILE,
            format!("name = {}\nversion = \"0.1.0\"\n\n[deps]\n", toml::quote(&name)),
        ),
        (
            "src/main.sie",
            "// The app: this file's statements are its main method.\nSystem.out.println(greeting(\"Siesta\"));\n".into(),
        ),
        (
            "src/greeting.sie",
            "// Code the app and its tests share lives outside main.sie.\nString greeting(String who) {\n    return \"Hello, ${who}!\";\n}\n".into(),
        ),
        (
            "test/smoke.sie",
            "// A test passes when it exits 0 and prints what smoke.out holds.\nSystem.out.println(greeting(\"test\"));\n".into(),
        ),
        ("test/smoke.out", "Hello, test!\n".into()),
    ];
    // Checked first, so a refused `new` leaves no half-written project.
    if let Some((rel, _)) = files.iter().find(|(rel, _)| d.join(rel).exists()) {
        return Err(format!("{}: exists already", d.join(rel).display()));
    }
    for (rel, text) in &files {
        let path = d.join(rel);
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| {
                // Never over an existing file: `new` only starts projects.
                let mut f = std::fs::File::create_new(&path)?;
                std::io::Write::write_all(&mut f, text.as_bytes())
            })
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("created {} in {dir}", name);
    Ok(ExitCode::SUCCESS)
}

/// A project name from a directory name: what `valid_name` refuses becomes `-`.
fn sanitize(s: &str) -> String {
    let mut name: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    while name.starts_with('.') {
        name.remove(0);
    }
    if name.is_empty() { "app".into() } else { name }
}

/// Builds every project of the plan and returns the root's result.
fn build_root(lazyrt: &[PathBuf]) -> Result<Built, String> {
    let plan = build::prepare(here(), false)?;
    let mut built = build::build(&plan, plan.nodes.len(), lazyrt)?;
    built.pop().ok_or_else(|| "nothing was built".to_string())
}

pub fn build(lazyrt: &[PathBuf]) -> Result<ExitCode, String> {
    let b = build_root(lazyrt)?;
    println!(
        "wrote {} ({} bytes)",
        b.jar.path.display(),
        b.jar.bytes.len()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn run(args: &[String], lazyrt: &[PathBuf]) -> Result<ExitCode, String> {
    let b = build_root(lazyrt)?;
    let (project, _) = graph::load(here())?;
    let main = b
        .main_class
        .ok_or_else(|| format!("nothing to run: {} is missing", project.main))?;
    let cmd = vm_command(&project.vm, b.jar.path.as_os_str(), &main, args);
    Ok(status(cmd))
}

/// `add [--test] <file.jar | dir>`: a local dependency, its entry in
/// `siesta.toml` and, for a jar, its lock line.
pub fn add(arg: &str, test: bool) -> Result<ExitCode, String> {
    let (project, mut lock) = graph::load(here())?;
    let path = Path::new(arg);
    let rel = arg.replace('\\', "/");
    let kind = if arg.to_ascii_lowercase().ends_with(".jar") {
        DepKind::Jar(rel.clone())
    } else if path.is_dir() {
        DepKind::Dir(rel.clone())
    } else if arg.contains(':') {
        return Err(repo_unsupported(arg));
    } else {
        return Err(format!("{arg}: not a jar file or a project directory"));
    };
    let name = match &kind {
        DepKind::Jar(_) => {
            let bytes = std::fs::read(path).map_err(|e| format!("{arg}: {e}"))?;
            Jar::open(&bytes[..]).map_err(|e| format!("{arg}: {}", e.message))?;
            // A jar listed already keeps its name, even one written by hand.
            let name = listed_as(&project, &kind).unwrap_or_else(|| {
                sanitize(path.file_stem().and_then(|s| s.to_str()).unwrap_or(""))
            });
            let line = LockLine::of(&name, None, &bytes, &rel);
            lock.set(line);
            name
        }
        _ => {
            refuse_cycle(arg, path)?;
            graph::load(path)?.0.name
        }
    };
    // Read back before either file is written: a path the lock cannot hold
    // (a control character in a file name) must not leave a lock no command
    // can read.
    let locked = lock.render();
    lock::parse(&locked).map_err(|e| format!("{arg}: cannot be locked: {}", e.message))?;
    let section = if test { "test-deps" } else { "deps" };
    write_entry(&project, section, &name, &kind)?;
    if matches!(kind, DepKind::Jar(_)) {
        std::fs::write(lock::FILE, locked).map_err(|e| format!("{}: {e}", lock::FILE))?;
    }
    println!("{name} = {rel}");
    Ok(ExitCode::SUCCESS)
}

/// Refuses a directory that is this project, or depends on it: the entry
/// would be written and every later build would stop on the cycle.
fn refuse_cycle(arg: &str, dir: &Path) -> Result<(), String> {
    let me = Path::new(".")
        .canonicalize()
        .map_err(|e| format!("the current directory: {e}"))?;
    for node in graph::plan(dir, false)? {
        if node.dir.canonicalize().ok().as_ref() == Some(&me) {
            return Err(format!(
                "{arg}: is this project or depends on it; adding it would make a dependency cycle"
            ));
        }
    }
    Ok(())
}

/// The name `kind` is listed under in `[deps]` or `[test-deps]`, if any.
fn listed_as(p: &Project, kind: &DepKind) -> Option<String> {
    p.deps
        .iter()
        .chain(&p.test_deps)
        .find(|d| d.kind == *kind)
        .map(|d| d.name.clone())
}

/// Adds `name` to `section` of `siesta.toml` unless it is there with the
/// same value; adding a jar again is how its new bytes are locked.
fn write_entry(p: &Project, section: &str, name: &str, kind: &DepKind) -> Result<(), String> {
    let mut all = p
        .deps
        .iter()
        .map(|d| ("deps", d))
        .chain(p.test_deps.iter().map(|d| ("test-deps", d)));
    if let Some((s, d)) = all.find(|(_, d)| d.name == name) {
        if s == section && d.kind == *kind {
            return Ok(());
        }
        return Err(format!(
            "{}:{}: `{name}` is a dependency already",
            manifest::FILE,
            d.line
        ));
    }
    let value = match kind {
        DepKind::Jar(v) | DepKind::Dir(v) => v,
        DepKind::Repo { .. } => return Err(repo_unsupported(name)),
    };
    let text =
        std::fs::read_to_string(manifest::FILE).map_err(|e| format!("{}: {e}", manifest::FILE))?;
    let out =
        toml::insert(&text, section, name, value).map_err(|e| e.at(Path::new(manifest::FILE)))?;
    // The edited file must still read back as a project.
    manifest::parse(&out).map_err(|e| e.at(Path::new(manifest::FILE)))?;
    std::fs::write(manifest::FILE, out).map_err(|e| format!("{}: {e}", manifest::FILE))
}

/// `deps`: the class path, one line per jar, each checked against its lock
/// line; a directory dependency is shown as the project it is.
pub fn deps() -> Result<ExitCode, String> {
    let plan = build::prepare(here(), true)?;
    let root = plan.nodes.len() - 1;
    for (i, node) in plan.nodes.iter().enumerate() {
        let tests = i == root;
        let via = if i == root {
            String::new()
        } else {
            format!(" (via {})", node.project.name)
        };
        let n_deps = node.project.deps.len();
        for (k, (dep, jar)) in listed(node, tests).zip(&plan.checked[i]).enumerate() {
            let test = if k >= n_deps { " (test)" } else { "" };
            let line = match (jar, &dep.kind) {
                (Some(_), _) => node.lock.get(&dep.name).map_or(String::new(), |l| {
                    format!(
                        "{} {} {} sha256:{} {}",
                        l.name,
                        l.version.as_deref().unwrap_or("-"),
                        l.size,
                        l.sha256,
                        l.source
                    )
                }),
                (None, DepKind::Dir(rel)) => {
                    let version = node
                        .dirs
                        .get(&dep.name)
                        .map_or("-", |&d| plan.nodes[d].project.version.as_str());
                    format!("{} {version} directory {rel}", dep.name)
                }
                (None, _) => continue,
            };
            println!("{line}{test}{via}");
        }
    }
    Ok(ExitCode::SUCCESS)
}
