//! The projects a build needs, in the order to build them: each directory
//! dependency before the projects that use it, each directory once, and a
//! cycle refused before anything is compiled (siesta-build.md section 1,
//! "multi-module reactor").

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::lock::{self, Lock};
use super::manifest::{self, DepKind, Project};

/// One project of the build.
#[derive(Debug)]
pub struct Node {
    /// As reached from the root project: `""` for the root itself.
    pub dir: PathBuf,
    pub project: Project,
    pub lock: Lock,
    /// The plan index of each directory dependency, by dependency name.
    pub dirs: HashMap<String, usize>,
}

/// The root at `root` and every directory it depends on, dependencies
/// first and the root last. `with_tests` walks the root's `[test-deps]`
/// too; a dependency's own test dependencies are never needed.
pub fn plan(root: &Path, with_tests: bool) -> Result<Vec<Node>, String> {
    let mut walk = Walk {
        nodes: Vec::new(),
        index: HashMap::new(),
        stack: Vec::new(),
    };
    walk.visit(root, with_tests)?;
    Ok(walk.nodes)
}

/// Reads a project's `siesta.toml` and its `siesta.lock`, which may be
/// missing when it locks nothing yet.
pub fn load(dir: &Path) -> Result<(Project, Lock), String> {
    let path = dir.join(manifest::FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            format!(
                "{}: not found: not a project (`siestac new <dir>` starts one)",
                path.display()
            )
        }
        _ => format!("{}: {e}", path.display()),
    })?;
    let project = manifest::parse(&text).map_err(|e| e.at(&path))?;
    let lock_path = dir.join(lock::FILE);
    let lock = match std::fs::read_to_string(&lock_path) {
        Ok(text) => lock::parse(&text).map_err(|e| e.at(&lock_path))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Lock::default(),
        Err(e) => return Err(format!("{}: {e}", lock_path.display())),
    };
    Ok((project, lock))
}

struct Walk {
    nodes: Vec<Node>,
    /// Canonical directory to plan index, for projects already planned.
    index: HashMap<PathBuf, usize>,
    /// The chain being visited, canonical and by project name, to find
    /// and show cycles.
    stack: Vec<(PathBuf, String)>,
}

impl Walk {
    fn visit(&mut self, dir: &Path, with_tests: bool) -> Result<usize, String> {
        let shown = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        let key = shown
            .canonicalize()
            .map_err(|e| format!("{}: {e}", shown.display()))?;
        if let Some(&i) = self.index.get(&key) {
            return Ok(i);
        }
        if let Some(at) = self.stack.iter().position(|(k, _)| *k == key) {
            return Err(cycle(&self.stack[at..]));
        }
        let (project, lock) = load(dir)?;
        self.stack.push((key.clone(), project.name.clone()));
        let mut dirs = HashMap::new();
        let tests = if with_tests {
            &project.test_deps[..]
        } else {
            &[]
        };
        for d in project.deps.iter().chain(tests) {
            if let DepKind::Dir(rel) = &d.kind {
                let i = self.visit(&dir.join(rel), false)?;
                dirs.insert(d.name.clone(), i);
            }
        }
        self.stack.pop();
        self.nodes.push(Node {
            dir: dir.to_path_buf(),
            project,
            lock,
            dirs,
        });
        self.index.insert(key, self.nodes.len() - 1);
        Ok(self.nodes.len() - 1)
    }
}

/// The projects of a cycle by name, the first repeated at the end.
fn cycle(chain: &[(PathBuf, String)]) -> String {
    let mut names: Vec<&str> = chain.iter().map(|(_, n)| n.as_str()).collect();
    names.extend(names.first().copied());
    format!("dependency cycle: {}", names.join(" -> "))
}
