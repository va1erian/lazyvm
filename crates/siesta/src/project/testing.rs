//! `siestac test [filter]`: each `test/*.sie` is a program compiled with
//! every `src` file except the main one, whose statements are the app and
//! not a library. It passes when it exits 0 and, where `<name>.out` is
//! beside it, prints exactly that (siesta-build.md section 3, "Tests").

use std::path::{Path, PathBuf};
use std::process::Output;

use super::build::{self, Plan, shown};
use super::jars::{self, DepJar};
use super::manifest::valid_name;
use crate::Source;
use crate::launch::{main_class, vm_command, write_classes};

/// Runs the tests whose file name contains `filter`; `Ok(false)` when one
/// failed. Reports each test on stdout as it goes.
pub fn run(filter: &str, lazyrt: &[PathBuf]) -> Result<bool, String> {
    let plan = build::prepare(Path::new(""), true)?;
    let root = plan.nodes.len() - 1;
    // Only the dependencies are built: tests take the app's sources directly.
    let built: Vec<Option<DepJar>> = build::build(&plan, root, lazyrt)?
        .into_iter()
        .map(|b| Some(b.jar))
        .collect();
    let deps = jars::class_path(&plan.nodes, root, &plan.checked, &built, true)?;
    let node = plan.root();
    let (lib, _) = build::sources(&node.dir, &node.project, false)?;
    let tests: Vec<String> = build::walk(&node.dir, "test")?
        .into_iter()
        .filter(|n| n.ends_with(".sie"))
        .filter(|n| n.strip_prefix("test/").is_some_and(|f| !f.contains('/')))
        .filter(|n| stem(n).contains(filter))
        .collect();
    // A test's name is a directory under `build/test`: `...sie` would be `..`.
    if let Some(bad) = tests.iter().find(|t| !valid_name(stem(t))) {
        return Err(format!(
            "{}: a test's name is letters, digits, `.`, `_` and `-`, and does not start with `.`",
            shown(&node.dir, bad)
        ));
    }
    if tests.is_empty() && !filter.is_empty() {
        return Err(format!("no test matches `{filter}`"));
    }
    let jars = checked_copies(&node.dir, &deps)?;
    let mut failed = 0;
    for t in &tests {
        match run_one(&plan, t, &lib, &deps, &jars, lazyrt) {
            Ok(()) => println!("ok   {}", stem(t)),
            Err(why) => {
                failed += 1;
                println!("FAIL {}: {why}", stem(t));
            }
        }
    }
    println!("{} passed, {failed} failed", tests.len() - failed);
    Ok(failed == 0)
}

fn stem(name: &str) -> &str {
    let file = name.rsplit('/').next().unwrap_or(name);
    file.strip_suffix(".sie").unwrap_or(file)
}

/// The dependencies' checked bytes, written under `build/test-deps`: the
/// VM is given these, never the original files, which may have changed
/// since they were checked against the lock.
fn checked_copies(dir: &Path, deps: &[&DepJar]) -> Result<Vec<PathBuf>, String> {
    let out = dir.join("build").join("test-deps");
    let _ = std::fs::remove_dir_all(&out);
    deps.iter()
        .enumerate()
        .map(|(i, d)| {
            let path = out.join(format!("{i}-{}.jar", d.name));
            std::fs::create_dir_all(&out)
                .and_then(|_| std::fs::write(&path, &d.bytes))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(path)
        })
        .collect()
}

fn run_one(
    plan: &Plan,
    test: &str,
    lib: &[Source],
    deps: &[&DepJar],
    jars: &[PathBuf],
    lazyrt: &[PathBuf],
) -> Result<(), String> {
    let node = plan.root();
    let name = shown(&node.dir, test);
    let text = std::fs::read_to_string(node.dir.join(test)).map_err(|e| format!("{name}: {e}"))?;
    let mut sources = vec![Source { name, text }];
    sources.extend(lib.iter().map(|s| Source {
        name: s.name.clone(),
        text: s.text.clone(),
    }));
    let classes = build::compile_with(&sources, lazyrt, deps)?;
    let out = node.dir.join("build").join("test").join(stem(test));
    // Classes of an earlier run of this test may no longer be generated.
    let _ = std::fs::remove_dir_all(&out);
    write_classes(&classes, &out)?;
    // The app's resources are on the class path as they are in its jar.
    let res = node.dir.join("res");
    let cp = std::env::join_paths(
        std::iter::once(&out)
            .chain(res.is_dir().then_some(&res))
            .chain(jars),
    )
    .map_err(|e| format!("bad class path: {e}"))?;
    let main = main_class(&sources[0].name, &classes);
    let mut cmd = vm_command(&node.project.vm, &cp, &main, &[]);
    let done = cmd
        .output()
        .map_err(|e| format!("cannot run {}: {e}", Path::new(cmd.get_program()).display()))?;
    let golden = node.dir.join(format!("test/{}.out", stem(test)));
    // Only a missing golden means "no output to compare": one that cannot
    // be read must not turn into a pass.
    let want = match std::fs::read(&golden) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", golden.display())),
    };
    judge(&done, want.as_deref())
}

/// Line endings are compared as `\n`: a checkout may turn `.out` files
/// into CRLF, and the VM may print either. Bytes are compared, not text,
/// so two different invalid sequences never look the same.
pub(super) fn judge(done: &Output, want: Option<&[u8]>) -> Result<(), String> {
    let got = lf(&done.stdout);
    let shown = String::from_utf8_lossy(&got);
    if !done.status.success() {
        let err = String::from_utf8_lossy(&done.stderr);
        return Err(format!("exited with {}\n{shown}{err}", done.status));
    }
    match want.map(lf) {
        Some(w) if w != got => Err(format!(
            "printed\n{shown}instead of\n{}",
            String::from_utf8_lossy(&w)
        )),
        _ => Ok(()),
    }
}

/// `bytes` with each CR LF as LF.
fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(b);
        }
    }
    out
}
