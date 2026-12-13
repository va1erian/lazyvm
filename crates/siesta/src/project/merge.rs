//! The entries of a project's jar: its classes, its `res/` files and the
//! classes of every dependency (siesta-build.md section 3, "The jar").
//! Entries are kept sorted by name and stored with no timestamps, so the
//! same inputs give the same bytes.

use std::collections::BTreeMap;

use classfile::jar::Jar;

const MANIFEST: &str = "META-INF/MANIFEST.MF";
const SERVICES: &str = "META-INF/services/";
/// Signatures cover their own jar's files only, so they are wrong once jars
/// are merged; `tools/bundle.py` drops the same names.
const SIGNATURE_SUFFIXES: [&str; 4] = [".SF", ".RSA", ".DSA", ".EC"];

#[derive(Default)]
pub struct Entries {
    files: BTreeMap<String, Vec<u8>>,
}

impl Entries {
    /// Adds an entry unless one of its name is there already: the first
    /// entry on the class path wins, as it would on a class path of jars.
    /// Service files are the exception: they are joined, or `ServiceLoader`
    /// would see only the first jar's providers.
    pub fn add(&mut self, name: &str, data: Vec<u8>) {
        if skipped(name) {
            return;
        }
        match self.files.get_mut(name) {
            None => {
                self.files.insert(name.to_string(), data);
            }
            Some(have) if name.starts_with(SERVICES) => {
                if !have.is_empty() && !have.ends_with(b"\n") {
                    have.push(b'\n');
                }
                have.extend_from_slice(&data);
            }
            Some(_) => {}
        }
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
            self.add(name, data);
        }
        Ok(())
    }

    /// The stored jar, with a manifest naming `main_class` when there is one.
    pub fn jar(&self, main_class: Option<&str>) -> Result<Vec<u8>, String> {
        let entries: Vec<(String, Vec<u8>)> = self
            .files
            .iter()
            .map(|(n, d)| (n.clone(), d.clone()))
            .collect();
        classfile::jar::stored(&entries, main_class)
            .ok_or_else(|| "too many entries or bytes for a jar".to_string())
    }

    #[cfg(test)]
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(Vec::as_slice)
    }
}

/// Entries a merged jar never takes: every jar's own manifest (the build
/// writes one) and signature files.
fn skipped(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper == MANIFEST
        || (upper.starts_with("META-INF/") && SIGNATURE_SUFFIXES.iter().any(|s| upper.ends_with(s)))
}
