//! The parser port of the workspace feature: the nodes of a file's text, as spans, and whether
//! the parse was clean, with what the language says of the lines its nodes stand on, and whether
//! two paths name one language.

use std::ops::Range;

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;

/// What a parser found in a text: the (kind, byte range) of each node, in pre-order, as the
/// kernel's `Tree::build` takes them, and whether the whole text parsed without an error.
pub struct Parsed {
    pub spans: Vec<(String, Range<usize>)>,
    pub parse: Parse,
}

/// The parser port: the nodes of a file's text, as spans, whether the parse was clean, the facts of
/// the language that decide which lines belong to a node, and whether two paths name one language.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. Parsing touches nothing outside the process,
/// so `main.rs` fills it with the same adapter when the core runs and in tests.
pub trait Parser: Send + Sync {
    /// The spans of `text`, read as the language its path names: `src/a.rs` as Rust.
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed;

    /// Which nodes belong to the node below them, and what may follow a node on its line, in the
    /// language the path names: in Rust, attributes and comments, and `,`.
    fn line_facts(&self, file: &FilePath) -> LineFacts;

    /// Whether the two paths name one language, so that a text has the same nodes under both:
    /// `ci.yml` and `ci.yaml` do, `a.md` and `a.yaml` do not. Paths that name none, such as
    /// `notes.txt` and `LICENSE`, count as one language.
    fn same_language(&self, one: &FilePath, other: &FilePath) -> bool;
}
