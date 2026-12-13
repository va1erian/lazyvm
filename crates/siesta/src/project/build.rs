//! `siestac build`: every project of the plan compiled, dependencies
//! first, each into `build/<name>.jar` holding its classes, its `res/`
//! files and the classes of everything it depends on (siesta-build.md
//! section 3).

use std::path::{Path, PathBuf};

use super::graph::{self, Node};
use super::jars::{self, DepJar};
use super::manifest::Project;
use super::merge::Entries;
use crate::Source;
use crate::classpath::ClassPath;
use crate::compile::{ClassOut, compile};
use crate::diag::report;
use crate::launch::main_class;

/// The projects of a build, read and with every jar checked, before
/// anything is compiled.
pub struct Plan {
    pub nodes: Vec<Node>,
    pub checked: Vec<Vec<Option<DepJar>>>,
}

impl Plan {
    pub fn root(&self) -> &Node {
        &self.nodes[self.nodes.len() - 1]
    }
}

/// Reads the project in `root` (`""` for the current directory) and what
/// it depends on, and checks every jar against its lock line.
pub fn prepare(root: &Path, tests: bool) -> Result<Plan, String> {
    let nodes = graph::plan(root, tests)?;
    let checked = jars::check_all(&nodes, tests)?;
    Ok(Plan { nodes, checked })
}

/// One built project: its jar, and its main class if it has a main file.
pub struct Built {
    pub jar: DepJar,
    pub main_class: Option<String>,
}

/// Builds the first `count` projects of the plan, in order; directory
/// dependencies always come before the projects that use them.
pub fn build(plan: &Plan, count: usize, lazyrt: &[PathBuf]) -> Result<Vec<Built>, String> {
    let mut built: Vec<Option<DepJar>> = Vec::new();
    let mut mains = Vec::new();
    for i in 0..count.min(plan.nodes.len()) {
        let b = build_one(plan, i, &built, lazyrt)?;
        built.push(Some(b.jar));
        mains.push(b.main_class);
    }
    Ok(built
        .into_iter()
        .flatten()
        .zip(mains)
        .map(|(jar, main_class)| Built { jar, main_class })
        .collect())
}

fn build_one(
    plan: &Plan,
    i: usize,
    built: &[Option<DepJar>],
    lazyrt: &[PathBuf],
) -> Result<Built, String> {
    let node = &plan.nodes[i];
    let (sources, has_main) = sources(&node.dir, &node.project, true)?;
    let deps = jars::class_path(&plan.nodes, i, &plan.checked, built, false)?;
    let classes = compile_with(&sources, lazyrt, &deps)?;
    let mut entries = Entries::default();
    let own = shown(&node.dir, "src");
    for c in &classes {
        entries.add(&format!("{}.class", c.name), c.bytes.clone(), &own)?;
    }
    for (name, data) in resources(&node.dir)? {
        entries.add(&name, data, &shown(&node.dir, "res"))?;
    }
    for d in &deps {
        entries.add_jar(&d.bytes, &d.path.display().to_string())?;
    }
    let main_class = has_main.then(|| main_class(&sources[0].name, &classes));
    let path = node
        .dir
        .join("build")
        .join(format!("{}.jar", node.project.name));
    let bytes = entries
        .jar(main_class.as_deref())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, &bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let name = node.project.name.clone();
    Ok(Built {
        jar: DepJar { name, path, bytes },
        main_class,
    })
}

/// Compiles `sources` against the class library, then `deps` in order.
pub fn compile_with(
    sources: &[Source],
    lazyrt: &[PathBuf],
    deps: &[&DepJar],
) -> Result<Vec<ClassOut>, String> {
    let mut cp = ClassPath::from_paths(lazyrt)?;
    for d in deps {
        cp.add_jar(d.bytes.clone())
            .map_err(|e| format!("{}: {e}", d.path.display()))?;
    }
    compile(sources, cp).map_err(|errors| report(&errors, sources))
}

/// The project's `src/**/*.sie`, its main file first when `with_main`
/// (the first file holds the program), left out otherwise, as for tests.
/// The flag says whether the main file is there: a project without the
/// default `src/main.sie` is a library.
pub fn sources(dir: &Path, p: &Project, with_main: bool) -> Result<(Vec<Source>, bool), String> {
    let has_main = dir.join(&p.main).is_file();
    if p.main_given && !has_main {
        return Err(format!(
            "{}: main file {} is missing",
            shown(dir, "siesta.toml"),
            p.main
        ));
    }
    // Compared as files, not as text: `main` may spell the file another
    // way (`src/Main.sie` where names ignore case), and it is compiled once.
    let main_file = dir.join(&p.main).canonicalize().ok();
    let is_main = |n: &String| main_file.is_some() && dir.join(n).canonicalize().ok() == main_file;
    let mut names: Vec<String> = walk(dir, "src")?
        .into_iter()
        .filter(|n| n.ends_with(".sie") && *n != p.main && !is_main(n))
        .collect();
    if with_main && has_main {
        names.insert(0, p.main.clone());
    }
    if with_main && names.is_empty() {
        return Err(format!("{}: no .sie files", shown(dir, "src")));
    }
    let sources = names
        .iter()
        .map(|n| {
            let name = shown(dir, n);
            std::fs::read_to_string(dir.join(n))
                .map(|text| Source {
                    name: name.clone(),
                    text,
                })
                .map_err(|e| format!("{name}: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((sources, with_main && has_main))
}

/// Every file under `res/`, named as its jar entry: its path below `res/`.
fn resources(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    walk(dir, "res")?
        .into_iter()
        .map(|n| {
            let data =
                std::fs::read(dir.join(&n)).map_err(|e| format!("{}: {e}", shown(dir, &n)))?;
            let entry = n.strip_prefix("res/").unwrap_or(&n).to_string();
            Ok((entry, data))
        })
        .collect()
}

/// The files below `dir/top`, as `top/...` with `/` separators, sorted.
/// Links are not followed, so a link to a parent cannot loop the walk.
pub fn walk(dir: &Path, top: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut pending = vec![top.to_string()];
    while let Some(rel) = pending.pop() {
        let path = dir.join(&rel);
        let list = match std::fs::read_dir(&path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && rel == top => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        for entry in list {
            let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(format!("{}: a file name is not UTF-8", path.display()));
            };
            let kind = entry
                .file_type()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let child = format!("{rel}/{name}");
            if kind.is_dir() {
                pending.push(child);
            } else if kind.is_file() {
                out.push(child);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `rel` inside the project at `dir`, as messages show it.
pub fn shown(dir: &Path, rel: &str) -> String {
    if dir.as_os_str().is_empty() {
        rel.to_string()
    } else {
        format!("{}/{rel}", dir.display())
    }
}
