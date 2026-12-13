//! The entries of a project's jar: its classes, its `res/` files and the
//! classes of every dependency (siesta-build.md section 3, "The jar").
//! Entries are kept sorted by name and stored with no timestamps, so the
//! same inputs give the same bytes.

use std::collections::{BTreeMap, HashSet};

use classfile::jar::Jar;

const MANIFEST: &str = "META-INF/MANIFEST.MF";
const SERVICES: &str = "META-INF/services/";
/// Signatures cover their own jar's files only, so they are wrong once jars
/// are merged; `tools/bundle.py` drops the same names.
const SIGNATURE_SUFFIXES: [&str; 4] = [".SF", ".RSA", ".DSA", ".EC"];
/// The most bytes a merged jar may hold. Jar entries inflate, so without a
/// limit a small hostile jar would exhaust memory instead of being refused.
const MAX_BYTES: usize = 1 << 30;

#[derive(Default)]
pub struct Entries {
    /// Each entry's bytes, and where its first copy came from.
    files: BTreeMap<String, (Vec<u8>, String)>,
    bytes: usize,
}

impl Entries {
    /// Adds an entry from `origin` unless one of its name is there already:
    /// the first entry on the class path wins, as it would on a class path
    /// of jars. Two exceptions. Service files are joined, or `ServiceLoader`
    /// would see only the first jar's providers. And two different classes
    /// of one name are an error: keeping one would leave the other's callers
    /// to fail at run time (two projects with a `words.sie` both make `Words`).
    pub fn add(&mut self, name: &str, data: Vec<u8>, origin: &str) -> Result<(), String> {
        if skipped(name) {
            return Ok(());
        }
        match self.files.get_mut(name) {
            None => {
                self.bytes = self.bytes.saturating_add(data.len());
                self.files
                    .insert(name.to_string(), (data, origin.to_string()));
            }
            Some((have, _)) if name.starts_with(SERVICES) => {
                let before = have.len();
                join_lines(have, &data);
                self.bytes = self.bytes.saturating_add(have.len() - before);
            }
            Some((have, first)) if is_code(name) && *have != data => {
                return Err(format!(
                    "{name} is in both {first} and {origin}, and they differ: rename one of them"
                ));
            }
            Some(_) => {}
        }
        if self.bytes > MAX_BYTES {
            return Err(format!(
                "{origin}: the jar would hold more than {MAX_BYTES} bytes"
            ));
        }
        Ok(())
    }

    /// Adds every file entry of the jar `bytes`; `label` names it in errors.
    pub fn add_jar(&mut self, bytes: &[u8], label: &str) -> Result<(), String> {
        let jar = Jar::open(bytes).map_err(|e| format!("{label}: {}", e.message))?;
        for name in jar.names() {
            if name.ends_with('/') || skipped(name) {
                continue;
            }
            let data = jar
                .read(name)
                .map_err(|e| format!("{label}: {}", e.message))?
                .ok_or_else(|| format!("{label}: {name} vanished"))?;
            self.add(name, data, label)?;
        }
        Ok(())
    }

    /// The stored jar, with a manifest naming `main_class` when there is one.
    pub fn jar(&self, main_class: Option<&str>) -> Result<Vec<u8>, String> {
        let entries: Vec<(String, Vec<u8>)> = self
            .files
            .iter()
            .map(|(n, (d, _))| (n.clone(), d.clone()))
            .collect();
        classfile::jar::stored(&entries, main_class)
            .ok_or_else(|| "too many entries or bytes for a jar".to_string())
    }

    #[cfg(test)]
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(|(d, _)| d.as_slice())
    }
}

/// A class the program can name. `module-info.class` and the versioned
/// copies under `META-INF/` are in many jars and never clash in use.
fn is_code(name: &str) -> bool {
    name.ends_with(".class")
        && !name.starts_with("META-INF/")
        && !name.ends_with("module-info.class")
}

/// Appends the lines of `more` that `have` lacks, so a service file reached
/// twice (a diamond of dependencies) lists each provider once.
fn join_lines(have: &mut Vec<u8>, more: &[u8]) {
    let trimmed = |l: &[u8]| l.strip_suffix(b"\r").unwrap_or(l).to_vec();
    // A set, built once: looking through `have` for every line would take
    // hours on two service files of a few hundred thousand lines.
    let mut known: HashSet<Vec<u8>> = have.split(|&b| b == b'\n').map(trimmed).collect();
    for line in more.split(|&b| b == b'\n') {
        let line = &trimmed(line)[..];
        if line.is_empty() || !known.insert(line.to_vec()) {
            continue;
        }
        if !have.is_empty() && !have.ends_with(b"\n") {
            have.push(b'\n');
        }
        have.extend_from_slice(line);
        have.push(b'\n');
    }
}

/// Entries a merged jar never takes: every jar's own manifest (the build
/// writes one) and signature files, which sit directly in `META-INF/`. A
/// deeper name such as `META-INF/services/x.RSA` is an ordinary file.
fn skipped(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper == MANIFEST
        || upper.strip_prefix("META-INF/").is_some_and(|rest| {
            !rest.contains('/') && SIGNATURE_SUFFIXES.iter().any(|s| rest.ends_with(s))
        })
}
