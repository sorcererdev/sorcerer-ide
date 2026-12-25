//! What a language's grammar says about the lines its nodes stand on: which nodes belong to the
//! node below them, and what may follow a node on its last line.

/// The facts of one language that decide which lines belong to a node. The parser port gives
/// them, since they are facts about a grammar; `unit_of` applies them.
///
/// In Rust an attribute and a comment lead the item below them, except a comment that starts
/// `//!` or `/*!`, which is about the file or block it is in; a comment after a node on its last
/// line belongs to it, unless it is a doc comment; and a `,` may follow a node, as it follows the
/// variant in `NodeGone,`.
/// The default is a language with no facts, such as plain text: nothing leads, trails or
/// separates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineFacts {
    /// The kinds of node that belong to the node on the line below them.
    pub leading_kinds: &'static [&'static str],
    /// Starts of comments that belong to what is around them, so they lead nothing.
    pub inner_comment_starts: &'static [&'static str],
    /// The kinds of comment that may stand after a node on its last line and belong to it: in
    /// Rust `line_comment` and `block_comment`, not an attribute, which applies to the next item.
    pub trailing_kinds: &'static [&'static str],
    /// Starts of doc comments, which apply to the next item as an attribute does, so they never
    /// trail: in Rust `///`, `/**`, `//!` and `/*!`.
    pub doc_comment_starts: &'static [&'static str],
    /// What may stand after a node on its last line, outside the node.
    pub separator: Option<char>,
}

impl LineFacts {
    /// Whether nodes of `kind` lead. In Rust `line_comment` does, and `function_item` does not.
    pub fn is_leading_kind(&self, kind: &str) -> bool {
        self.leading_kinds.contains(&kind)
    }

    /// Whether nodes of `kind` may trail a node on its line. In Rust `line_comment` does.
    pub fn is_trailing_kind(&self, kind: &str) -> bool {
        self.trailing_kinds.contains(&kind)
    }

    /// Whether `text` is a doc comment, as `/// about b` is.
    pub fn is_doc_comment(&self, text: &str) -> bool {
        self.doc_comment_starts
            .iter()
            .any(|start| text.starts_with(start))
    }

    /// Whether `text` is a comment about what is around it, as `//! The clock port.` is.
    pub fn is_inner_comment(&self, text: &str) -> bool {
        self.inner_comment_starts
            .iter()
            .any(|start| text.starts_with(start))
    }
}
