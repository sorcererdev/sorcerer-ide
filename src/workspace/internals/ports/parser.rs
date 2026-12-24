//! The parser port of the workspace feature: the nodes of a file's text, as spans, and whether
//! the parse was clean.

use std::ops::Range;

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;

/// What a parser found in a text: the (kind, byte range) of each node, in pre-order, as the
/// kernel's `Tree::build` takes them, and whether the whole text parsed without an error.
pub struct Parsed {
    pub spans: Vec<(String, Range<usize>)>,
    pub parse: Parse,
}

/// The parser port: the nodes of a file's text, as spans, and whether the parse was clean.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. Parsing touches nothing outside the process,
/// so `main.rs` fills it with the same adapter when the core runs and in tests.
pub trait Parser: Send + Sync {
    /// The spans of `text`, read as the language its path names: `src/a.rs` as Rust.
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed;
}
