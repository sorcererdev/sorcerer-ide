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
    /// The kinds of attribute that are about what is around them, so they lead nothing: in Rust
    /// `inner_attribute_item`, as `#![allow(dead_code)]` is.
    pub inner_attribute_kinds: &'static [&'static str],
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
    /// The kinds that open or close a block, which need that blank line on their outer side only.
    /// In Markdown a line put below the opening fence of a code block is code, and so would a blank
    /// line be.
    pub block_edge_kinds: &'static [&'static str],
    /// Whether a node can end with a line end.
    pub node_ends: NodeEnds,
    /// Whether the indent of a line says what it is part of.
    pub indent: Indent,
    /// The kinds of node that may hold nothing yet, and take their first content from an edit
    /// beside them, such as a `document` (a bare `---`) or a `block_sequence_item` (a bare `-`).
    /// Where the indent says what a line is part of, such a node is not a value.
    pub kinds_that_hold_nothing: &'static [&'static str],
    /// The kinds of node that are definitions, what a person calls by a name: in Rust a `function_item` and an
    /// `impl_item` among others, in TOML a table, in Markdown a section, and in JSON and YAML none.
    pub definition_kinds: &'static [DefinitionKind],
}

/// Where the nodes of a language end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeEnds {
    /// Every node but the roots ends at a character that is not white space.
    #[default]
    AtTheirText,
    /// Some node takes in the line end after it, as a `///` comment does in Rust.
    MayTakeInALineEnd,
}

/// What the indent of a line means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Indent {
    /// Nothing, or no more than looks.
    #[default]
    Free,
    /// What the line is part of: `- new` indented more than `- b` above it is more of
    /// the word `b`.
    SaysWhatALineIsPartOf,
}

/// A kind of node that is a definition. In Rust `struct_item` is one, a person calls it a `struct`, and its name is
/// the `type_identifier` in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefinitionKind {
    pub node: &'static str,
    /// What a person calls it.
    pub word: &'static str,
    pub name: NameStands,
    pub names_those_inside: NamesThoseInside,
}

/// Where the name of a definition stands in its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameStands {
    /// It is the first node of one of these kinds directly inside: the `identifier` of a function.
    InAChild(&'static [&'static str]),
    /// It is the text between two nodes directly inside, or from the word of the kind on when there is no first one:
    /// `Clock for Fixed<T>` of `impl<T> Clock for Fixed<T> where T: Copy {`.
    BetweenChildren {
        after: &'static str,
        before: &'static [&'static str],
    },
    /// It is the first line in its brackets, without a comment: `[package]`.
    InBrackets,
    /// It is the words of the first node inside, which is a heading of this kind. A node that starts with
    /// something else has no name.
    InAHeading(&'static str),
}

/// How a definition is named in the names of those inside it: the `FixedClock` of `FixedClock::now`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamesThoseInside {
    /// In no way: a section of Markdown is called by its own heading, whatever it is in.
    NotAtAll,
    /// By its name: `tests` for what is in `mod tests`.
    ByItsName,
    /// By the type that is the last node before the first of these kinds, without its arguments: `List` for what is in
    /// `impl<T> Iterator for List<T> {`.
    ByTheTypeBefore(&'static [&'static str]),
}

impl LineFacts {
    /// Whether nodes of `kind` lead. In Rust `line_comment` does, and `function_item` does not.
    pub fn is_leading_kind(&self, kind: &str) -> bool {
        self.leading_kinds.contains(&kind)
    }

    /// Whether nodes of `kind` are attributes of what is around them. In Rust `inner_attribute_item` is.
    pub fn is_inner_attribute_kind(&self, kind: &str) -> bool {
        self.inner_attribute_kinds.contains(&kind)
    }

    /// Whether nodes of `kind` may trail a node on its line. In Rust `line_comment` does.
    pub fn is_trailing_kind(&self, kind: &str) -> bool {
        self.trailing_kinds.contains(&kind)
    }

    /// What nodes of `kind` define, or `None` when they define nothing. In Rust a `use_declaration` does not.
    pub fn definition_kind(&self, kind: &str) -> Option<&'static DefinitionKind> {
        self.definition_kinds
            .iter()
            .find(|definition| definition.node == kind)
    }

    /// The fewest blank lines that may stand between a node of `kind` and new text beside it: 1 for
    /// a Markdown `paragraph`, and 0 for a `list_item` or anything in Rust. For a kind that opens or
    /// closes a block it is the gap on the outer side.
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
