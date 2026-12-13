//! The project forms of `siestac`'s command line. They take a word the
//! file forms never start with, or `run` with no files, so every older
//! command line means what it did.

use std::process::ExitCode;

use super::{commands, testing};
use crate::launch::default_classpath;

pub const USAGE: &str = "siestac new <dir> | build | run [-- args] | test [filter] | add [--test] <file.jar | dir> | deps";

/// Whether `args` is a project command rather than files to compile.
pub fn claims(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("new" | "build" | "test" | "add" | "deps") => true,
        Some("run") => args.get(1).is_none_or(|a| a == "--"),
        _ => false,
    }
}

pub fn main(args: Vec<String>) -> ExitCode {
    let lazyrt = default_classpath();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["new", dir] => commands::new(dir),
        ["build"] => commands::build(&lazyrt),
        ["run"] => commands::run(&[], &lazyrt),
        ["run", "--", rest @ ..] => {
            let rest: Vec<String> = rest.iter().map(|s| s.to_string()).collect();
            commands::run(&rest, &lazyrt)
        }
        ["test"] => test("", &lazyrt),
        ["test", filter] => test(filter, &lazyrt),
        ["add", "--test", what] => commands::add(what, true),
        ["add", what] => commands::add(what, false),
        ["deps"] => commands::deps(),
        _ => {
            eprintln!("usage: {USAGE}");
            return ExitCode::from(2);
        }
    };
    // Unprefixed: each message names its file, and compiler diagnostics
    // keep the `file:line:col:` form the file commands print.
    done.unwrap_or_else(|e| {
        eprintln!("{e}");
        ExitCode::from(1)
    })
}

fn test(filter: &str, lazyrt: &[std::path::PathBuf]) -> Result<ExitCode, String> {
    let passed = testing::run(filter, lazyrt)?;
    Ok(if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
