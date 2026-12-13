//! Siesta: a small language with Java's syntax, compiled to version 52
//! class files for LazyVM ([`docs/siesta.md`]).
//!
//! [`docs/siesta.md`]: https://github.com/va1erian/lazyvm/blob/main/docs/siesta.md

pub mod ast;
pub mod classpath;
pub mod codegen;
pub mod compile;
pub mod declare;
pub mod diag;
pub mod launch;
pub mod lex;
pub mod parse;
pub mod project;
pub mod resolve;
pub mod script_locals;
pub mod sig;
pub mod signatures;
pub mod types;
pub mod world;

pub use diag::{Diag, Rendered, Source, Span};
