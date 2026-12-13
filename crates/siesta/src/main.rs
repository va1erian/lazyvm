//! `siestac`: the Siesta compiler's command line (docs/siesta.md section 9).
//!
//! ```text
//! siestac [-cp path] [-d out] files...      compile to a directory
//! siestac [-cp path] -o app.jar files...     compile to a jar whose Main-Class is the first file's
//! siestac run [-cp path] file... [-- args]  compile to a temporary directory, then run lazyvm
//! siestac check [-cp path] files...         diagnostics only
//! siestac new | build | run | test | add | deps   a project (docs/siesta-build.md)
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use siesta::Source;
use siesta::classpath::ClassPath;
use siesta::compile::{ClassOut, compile};
use siesta::diag::report;
use siesta::launch::{default_classpath, main_class, status, vm_command, write_classes};

/// Nesting is bounded in the parser; this stack keeps the checker's walk
/// over the deepest allowed tree well inside it.
const STACK: usize = 64 << 20;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || run(args))
    {
        Ok(h) => h.join().unwrap_or(ExitCode::from(3)),
        Err(e) => {
            eprintln!("siestac: {e}");
            ExitCode::from(3)
        }
    }
}

struct Opts {
    mode: Mode,
    classpath: Vec<PathBuf>,
    out: Option<PathBuf>,
    jar: Option<PathBuf>,
    files: Vec<String>,
    program_args: Vec<String>,
}

#[derive(PartialEq)]
enum Mode {
    Build,
    Run,
    Check,
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: siestac [run | check] [-cp path] [-d dir | -o app.jar] files... [-- program arguments]\n       {}",
        siesta::project::cli::USAGE
    );
    ExitCode::from(2)
}

fn parse_opts(args: Vec<String>) -> Option<Opts> {
    let mut o = Opts {
        mode: Mode::Build,
        classpath: Vec::new(),
        out: None,
        jar: None,
        files: Vec::new(),
        program_args: Vec::new(),
    };
    let mut it = args.into_iter().peekable();
    match it.peek().map(String::as_str) {
        Some("run") => {
            o.mode = Mode::Run;
            it.next();
        }
        Some("check") => {
            o.mode = Mode::Check;
            it.next();
        }
        _ => {}
    }
    while let Some(a) = it.next() {
        match a.as_str() {
            "-cp" | "-classpath" => o.classpath.extend(std::env::split_paths(&it.next()?)),
            "-d" => o.out = Some(PathBuf::from(it.next()?)),
            "-o" => o.jar = Some(PathBuf::from(it.next()?)),
            "--" => {
                o.program_args = it.by_ref().collect();
            }
            f if f.starts_with('-') => return None,
            f => o.files.push(f.to_string()),
        }
    }
    let jar_conflict = o.jar.is_some() && (o.mode != Mode::Build || o.out.is_some());
    (!o.files.is_empty() && !jar_conflict).then_some(o)
}

fn run(args: Vec<String>) -> ExitCode {
    if siesta::project::cli::claims(&args) {
        return siesta::project::cli::main(args);
    }
    let Some(mut o) = parse_opts(args) else {
        return usage();
    };
    if o.classpath.is_empty() {
        o.classpath = default_classpath();
    }
    o.classpath = classfile::jar::with_installed_api(&o.classpath, &o.classpath);
    let mut sources = Vec::new();
    for path in &o.files {
        match std::fs::read_to_string(path) {
            Ok(text) => sources.push(Source {
                name: path.clone(),
                text,
            }),
            Err(e) => {
                eprintln!("{path}: {e}");
                return ExitCode::from(2);
            }
        }
    }
    let cp = match ClassPath::from_paths(&o.classpath) {
        Ok(cp) => cp,
        Err(e) => {
            eprintln!("siestac: {e}");
            return ExitCode::from(2);
        }
    };
    let classes = match compile(&sources, cp) {
        Ok(c) => c,
        Err(errors) => {
            eprintln!("{}", report(&errors, &sources));
            return ExitCode::from(1);
        }
    };
    match o.mode {
        Mode::Check => ExitCode::SUCCESS,
        Mode::Build => match &o.jar {
            Some(jar) => write_jar(&classes, &sources, jar),
            None => write_or_fail(&classes, o.out.as_deref().unwrap_or(Path::new("."))),
        },
        Mode::Run => run_program(&o, &classes, &sources),
    }
}

fn write_or_fail(classes: &[ClassOut], dir: &Path) -> ExitCode {
    match write_classes(classes, dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// A stored jar of the classes, runnable with `lazyvm -jar`.
fn write_jar(classes: &[ClassOut], sources: &[Source], path: &Path) -> ExitCode {
    let entries: Vec<(String, Vec<u8>)> = classes
        .iter()
        .map(|c| (format!("{}.class", c.name), c.bytes.clone()))
        .collect();
    let main = main_class(&sources[0].name, classes);
    let Some(bytes) = classfile::jar::stored(&entries, Some(&main)) else {
        eprintln!("{}: too many classes or bytes for a jar", path.display());
        return ExitCode::from(2);
    };
    match std::fs::write(path, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            ExitCode::from(2)
        }
    }
}

fn run_program(o: &Opts, classes: &[ClassOut], sources: &[Source]) -> ExitCode {
    let dir = std::env::temp_dir().join(format!("siesta-{}", std::process::id()));
    // A run killed earlier under the same process id may have left classes.
    let _ = std::fs::remove_dir_all(&dir);
    let code = write_or_fail(classes, &dir);
    if code != ExitCode::SUCCESS {
        return code;
    }
    let main_class = main_class(&sources[0].name, classes);
    let cp = match std::env::join_paths(
        std::iter::once(dir.clone()).chain(
            o.classpath
                .iter()
                .filter(|p| !p.ends_with("lazyrt.jar"))
                .cloned(),
        ),
    ) {
        Ok(cp) => cp,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            eprintln!("siestac: bad class path: {e}");
            return ExitCode::from(2);
        }
    };
    let code = status(vm_command("lazyvm", &cp, &main_class, &o.program_args));
    let _ = std::fs::remove_dir_all(&dir);
    code
}
