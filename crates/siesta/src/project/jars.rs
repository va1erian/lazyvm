//! The jars on a project's class path. Every jar file is read once and
//! checked against its lock line before anything is compiled; the checked
//! bytes, not the file read again, are what the compiler and the merged
//! jar use (siesta-build.md section 4, "Every build checks every jar").

use std::path::PathBuf;

use super::graph::Node;
use super::lock;
use super::manifest::{Dep, DepKind};

/// A jar on a class path: where it is, and its bytes as checked or built.
pub struct DepJar {
    pub name: String,
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// What `node` lists: its `[deps]`, then its `[test-deps]` when asked.
pub fn listed(node: &Node, tests: bool) -> impl Iterator<Item = &Dep> {
    let t = if tests {
        &node.project.test_deps[..]
    } else {
        &[]
    };
    node.project.deps.iter().chain(t)
}

/// For every project of the plan, one item per listed dependency: the
/// checked jar of a jar file, `None` for a directory. Only the root (the
/// last project) lists its test dependencies, and only when `tests`.
pub fn check_all(nodes: &[Node], tests: bool) -> Result<Vec<Vec<Option<DepJar>>>, String> {
    let last = nodes.len().saturating_sub(1);
    nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            listed(n, tests && i == last)
                .map(|d| checked(n, d))
                .collect()
        })
        .collect()
}

fn checked(node: &Node, dep: &Dep) -> Result<Option<DepJar>, String> {
    let rel = match &dep.kind {
        DepKind::Dir(_) => return Ok(None),
        DepKind::Repo { .. } => return Err(repo_unsupported(&dep.name)),
        DepKind::Jar(rel) => rel,
    };
    let path = node.dir.join(rel);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    lock::check(&node.lock, &dep.name, rel, &bytes)
        .map_err(|e| format!("{}: {e}", node.dir.join(lock::FILE).display()))?;
    Ok(Some(DepJar {
        name: dep.name.clone(),
        path,
        bytes,
    }))
}

pub fn repo_unsupported(name: &str) -> String {
    format!(
        "`{name}` would come from a repository: repositories are not supported yet (S17-05); add a jar file or a directory instead"
    )
}

/// Project `i`'s class path, in the order it lists its dependencies: the
/// checked jars, and the jars built for its directory dependencies.
pub fn class_path<'a>(
    nodes: &[Node],
    i: usize,
    checked: &'a [Vec<Option<DepJar>>],
    built: &'a [Option<DepJar>],
    tests: bool,
) -> Result<Vec<&'a DepJar>, String> {
    let node = &nodes[i];
    listed(node, tests)
        .zip(&checked[i])
        .map(|(dep, jar)| match jar {
            Some(j) => Ok(j),
            None => node
                .dirs
                .get(&dep.name)
                .and_then(|&d| built.get(d))
                .and_then(Option::as_ref)
                .ok_or_else(|| format!("`{}` is not built", dep.name)),
        })
        .collect()
}
