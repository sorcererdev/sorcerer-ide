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
    /// Where a node needs a blank line beside it, the kinds of node that need none; `None` where no
    /// node does, as in Rust. In Markdown a paragraph put directly below another joins it, so every
    /// block but an item of a list and a row of a table needs one.
    pub blank_line_beside_all_but: Option<&'static [&'static str]>,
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

    /// The fewest blank lines that may stand between a node of `kind` and new text beside it: 1 for
    /// a Markdown `paragraph`, and 0 for a `list_item` or anything in Rust.
    pub fn least_gap_beside(&self, kind: &str) -> usize {
        let needs_one = |needing_none: &[&str]| !needing_none.contains(&kind);
        usize::from(self.blank_line_beside_all_but.is_some_and(needs_one))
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
