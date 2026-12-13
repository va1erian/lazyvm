//! `siestac test [filter]`: each `test/*.sie` is a program compiled with
//! every `src` file except the main one, whose statements are the app and
//! not a library. It passes when it exits 0 and, where `<name>.out` is
//! beside it, prints exactly that (siesta-build.md section 3, "Tests").

use std::path::{Path, PathBuf};
use std::process::Output;

use super::build::{self, Plan, shown};
use super::jars::{self, DepJar};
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
    let mut failed = 0;
    for t in &tests {
        match run_one(&plan, t, &lib, &deps, lazyrt) {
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

fn run_one(
    plan: &Plan,
    test: &str,
    lib: &[Source],
    deps: &[&DepJar],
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
    let cp = std::env::join_paths(std::iter::once(&out).chain(deps.iter().map(|d| &d.path)))
        .map_err(|e| format!("bad class path: {e}"))?;
    let main = main_class(&sources[0].name, &classes);
    let mut cmd = vm_command(&node.project.vm, &cp, &main, &[]);
    let done = cmd
        .output()
        .map_err(|e| format!("cannot run {}: {e}", Path::new(cmd.get_program()).display()))?;
    let golden = node.dir.join(format!("test/{}.out", stem(test)));
    judge(&done, std::fs::read_to_string(&golden).ok().as_deref())
}

/// Line endings are compared as `\n`: a checkout may turn `.out` files
/// into CRLF, and the VM may print either.
fn judge(done: &Output, want: Option<&str>) -> Result<(), String> {
    let got = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
    let err = String::from_utf8_lossy(&done.stderr);
    if !done.status.success() {
        return Err(format!("exited with {}\n{got}{err}", done.status));
    }
    match want.map(|w| w.replace("\r\n", "\n")) {
        Some(w) if w != got => Err(format!("printed\n{got}instead of\n{w}")),
        _ => Ok(()),
    }
}
