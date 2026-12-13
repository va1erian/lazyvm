//! Siesta projects: `siesta.toml`, `siesta.lock`, and the `siestac`
//! commands that build, run and test a project with no other tool
//! (docs/siesta-build.md, S17-01 and S17-02).

pub mod build;
pub mod cli;
pub mod commands;
pub mod graph;
pub mod jars;
pub mod lock;
pub mod manifest;
pub mod merge;
pub mod sha256;
pub mod testing;
pub mod toml;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;

/// A refused line of `siesta.toml` or `siesta.lock`. Line 0 means the
/// file as a whole, as for a missing required key.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl ParseError {
    /// The message with the file and line it is about.
    pub fn at(&self, file: &std::path::Path) -> String {
        if self.line == 0 {
            format!("{}: {}", file.display(), self.message)
        } else {
            format!("{}:{}: {}", file.display(), self.line, self.message)
        }
    }
}
