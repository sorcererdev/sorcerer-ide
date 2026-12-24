//! What a language's grammar says about the lines its nodes stand on: which nodes belong to the
//! node below them, and what may follow a node on its last line.

/// The facts of one language that decide which lines belong to a node. The parser port gives
/// them, since they are facts about a grammar; `unit_of` applies them.
///
/// In Rust an attribute and a comment lead the item below them, except a comment that starts
/// `//!` or `/*!`, which is about the file or block it is in; and a `,` may follow a node, as it
/// follows the variant in `NodeGone,`. The default is a language with no facts, such as plain
/// text: nothing leads and nothing separates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineFacts {
    /// The kinds of node that belong to the node on the line below them.
    pub leading_kinds: &'static [&'static str],
    /// Starts of comments that belong to what is around them, so they lead nothing.
    pub inner_comment_starts: &'static [&'static str],
    /// What may stand after a node on its last line, outside the node.
    pub separator: Option<char>,
}

impl LineFacts {
    /// Whether nodes of `kind` lead. In Rust `line_comment` does, and `function_item` does not.
    pub fn is_leading_kind(&self, kind: &str) -> bool {
        self.leading_kinds.contains(&kind)
    }

    /// Whether `text` is a comment about what is around it, as `//! The clock port.` is.
    pub fn is_inner_comment(&self, text: &str) -> bool {
        self.inner_comment_starts
            .iter()
            .any(|start| text.starts_with(start))
    }
}
