//! Finding the class library and the VM, and starting the VM on compiled
//! classes: the one way `siestac run`, a project's `run` and its `test`
//! start a program.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

use crate::compile::ClassOut;
use crate::declare::file_class_name;

/// The class of the file named `first`, which holds the program's `main`,
/// dotted for a manifest or a command line.
pub fn main_class(first: &str, classes: &[ClassOut]) -> String {
    let stem = file_class_name(first);
    classes
        .iter()
        .find(|c| c.name == stem || c.name.ends_with(&format!("/{stem}")))
        .map_or(stem, |c| c.name.replace('/', "."))
}

/// `name` (a VM such as `lazyvm`) beside `siestac`, else as found on `PATH`.
pub fn sibling(name: &str) -> PathBuf {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(&exe)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(exe))
}

/// `lazyrt.jar` beside `siestac`, or the repository's `dist/lazyrt.jar` when
/// run from `target/`.
pub fn default_classpath() -> Vec<PathBuf> {
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    else {
        return Vec::new();
    };
    [
        dir.join("lazyrt.jar"),
        dir.join("../../dist/lazyrt.jar"),
        dir.join("../../../dist/lazyrt.jar"),
    ]
    .into_iter()
    .filter(|p| p.is_file())
    .take(1)
    .collect()
}

/// The VM `vm` set to run `main_class` from `classpath` with `args`. The
/// class library is the VM's own, so it is left off `classpath`.
pub fn vm_command(vm: &str, classpath: &OsStr, main_class: &str, args: &[String]) -> Command {
    let mut cmd = Command::new(sibling(vm));
    cmd.arg("-cp").arg(classpath).arg(main_class).args(args);
    cmd
}

/// Runs `cmd` with the terminal, and exits as it did.
pub fn status(mut cmd: Command) -> ExitCode {
    match cmd.status() {
        Ok(s) => exit_code(s),
        Err(e) => {
            eprintln!(
                "siestac: cannot run {}: {e}",
                Path::new(cmd.get_program()).display()
            );
            ExitCode::from(2)
        }
    }
}

fn exit_code(s: ExitStatus) -> ExitCode {
    ExitCode::from(s.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1))
}

/// Writes each class to `dir/<name>.class`.
pub fn write_classes(classes: &[ClassOut], dir: &Path) -> Result<(), String> {
    for c in classes {
        let path = dir.join(format!("{}.class", c.name));
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, &c.bytes))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
