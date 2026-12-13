//! Runner jars: what they run, and everything they refuse.

use std::path::{Path, PathBuf};

use super::resolve;
use crate::options::Arg;

/// A scratch folder of its own for each test.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lazyvm-jarfile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display()));
    d
}

/// Writes a jar whose manifest has `lines` (each `Name: value`).
fn jar(path: &Path, lines: &[&str]) {
    let text = format!(
        "Manifest-Version: 1.0\r\n{}\r\n",
        lines.iter().map(|l| format!("{l}\r\n")).collect::<String>()
    );
    let entries = vec![("META-INF/MANIFEST.MF".to_string(), text.into_bytes())];
    let bytes = classfile::jar::stored(&entries, None).unwrap_or_else(|| panic!("jar"));
    std::fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

fn arg(s: impl AsRef<str>) -> Arg {
    s.as_ref().encode_utf16().collect()
}

fn err(r: Result<super::JarLaunch, String>) -> String {
    match r {
        Ok(j) => panic!("expected an error, got main class {}", j.main_class),
        Err(e) => e,
    }
}

#[test]
fn an_ordinary_jar_runs_its_main_class_with_its_arguments() {
    let d = dir("plain");
    let app = d.join("app.jar");
    jar(&app, &["Main-Class: demo.App"]);
    let j = resolve(&app, &[arg("x")]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(j.main_class, "demo.App");
    assert_eq!(j.classpath, vec![app]);
    assert_eq!(j.args, vec![arg("x")]);
}

#[test]
fn a_runner_runs_the_jar_its_first_argument_names() {
    let d = dir("runner");
    let (runner, app) = (d.join("run.jar"), d.join("App.JAR"));
    jar(&runner, &["LazyVM-Run: argument"]);
    jar(&app, &["Main-Class: demo.App"]);
    let j = resolve(&runner, &[arg(app.to_string_lossy()), arg("a"), arg("b")])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(j.main_class, "demo.App");
    assert_eq!(
        j.classpath,
        vec![app],
        "the opened jar is the class path, not the runner"
    );
    assert_eq!(j.args, vec![arg("a"), arg("b")]);
}

#[test]
fn a_runner_without_a_jar_runs_its_own_main_class() {
    let d = dir("own");
    let runner = d.join("run.jar");
    jar(&runner, &["LazyVM-Run: argument", "Main-Class: demo.Help"]);
    // A start-menu launch: LazyOS appends only `attempt=1`.
    for args in [
        vec![],
        vec![arg("attempt=1")],
        vec![arg("/home/user/notes.txt")],
    ] {
        let j = resolve(&runner, &args).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(j.main_class, "demo.Help");
        assert_eq!(j.classpath, vec![runner.clone()]);
        assert_eq!(j.args, args);
    }
}

#[test]
fn a_runner_refuses_what_it_cannot_run() {
    let d = dir("refuse");
    let runner = d.join("run.jar");
    jar(&runner, &["LazyVM-Run: argument"]);
    assert!(err(resolve(&runner, &[])).contains("no main manifest attribute"));
    let other = d.join("other.jar");
    jar(&other, &["LazyVM-Run: argument", "Main-Class: demo.App"]);
    assert!(err(resolve(&runner, &[arg(other.to_string_lossy())])).contains("cannot run another"));
    let missing = d.join("missing.jar");
    assert!(err(resolve(&runner, &[arg(missing.to_string_lossy())])).contains("Unable to access"));
    let odd = d.join("odd.jar");
    jar(&odd, &["LazyVM-Run: everything"]);
    assert!(err(resolve(&odd, &[arg(runner.to_string_lossy())])).contains("unknown LazyVM-Run"));
}

#[test]
fn an_opened_jar_does_not_get_inits_restart_count() {
    let d = dir("attempt");
    let (runner, app) = (d.join("run.jar"), d.join("app.jar"));
    jar(&runner, &["LazyVM-Run: argument"]);
    jar(&app, &["Main-Class: demo.App"]);
    let path = arg(app.to_string_lossy());
    let j = resolve(&runner, &[path.clone(), arg("attempt=2")]).unwrap_or_else(|e| panic!("{e}"));
    assert!(j.args.is_empty());
    // Only a last `attempt=<digits>` is init's: anything else is the program's.
    let kept = [arg("attempt=x"), arg("attempt=3"), arg("z")];
    let mut given = vec![path];
    given.extend(kept.iter().cloned());
    let j = resolve(&runner, &given).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(j.args, kept);
}
