//! Units: a node together with the attributes and comments above it that belong to it and the
//! comment after it on its line, and the whole lines they stand on (§5.2 and §5.3).

use std::iter;

use super::line_facts::{Indent, LineFacts};
use super::open_file::SettledFile;
use super::refusal::Refusal;

/// The lines a node stands on together with its lead, the nodes directly above it that belong to
/// it, and the comment after it on its last line. In version A of `tests/clock.rs` the third test
/// is node 188, on lines 38 to 42, and its lead is `#[test]` on line 37, so its unit is lines 37 to
/// 42 with no indent. In `a: u8, // why` the unit is that one line, and `bottom` the comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The node itself.
    pub node: u32,
    /// The line the lead starts on, or the node when it has none, counted from 1.
    pub first_line: usize,
    /// The last line of the unit: that of `bottom`.
    pub last_line: usize,
    /// The last node of the unit: the comment after the node, or the node itself.
    pub bottom: u32,
    /// The indent of new text beside the unit: the white space before the unit on its first line.
    /// Where the indent says what a line is part of, it is that of the node, as a comment of its
    /// lead may be indented otherwise.
    pub indent: String,
}

/// The node that the one at `position` stands for: the outermost of the nodes around it that cover
/// exactly the same bytes, or `position` itself when its parent covers more.
///
/// In an enum with the variant `A` and `/// One.` above it, the name `A` is an `identifier` that is
/// all of its `enum_variant`. The doc comment stands beside the variant, not the name, so only
/// the variant's unit has it. An edit beside either id must be the same edit, or a delete of the
/// name would leave `/// One.` to the variant below.
///
/// No node stands for a root: in the file `fn a() {}` with no line end the function is all of
/// `source_file`, and is still itself.
pub fn node_stood_for(file: &SettledFile, position: u32) -> u32 {
    let nodes = file.tree().nodes();
    let parent_of_the_same_bytes = |node: &u32| {
        nodes[*node as usize]
            .parent
            .filter(|parent| nodes[*parent as usize].range == nodes[*node as usize].range)
            .filter(|parent| !is_a_root(file, *parent))
    };
    iter::successors(Some(position), parent_of_the_same_bytes)
        .last()
        .unwrap_or(position)
}

/// The unit of the node at `position`, which must have its lines to itself.
///
/// - The file's root is refused as `NothingBesideTheRoot`: node 0, and the grammar's own root
///   below it, `source_file` in Rust, which covers the whole file as node 0 does.
/// - A unit with other code before it on its first line, or after it on its last, is refused as
///   `SharesALine` with the node around it. One separator after it is allowed, so the variant
///   `NodeGone` in the line `NodeGone,` has its line to itself.
/// - One comment may follow the node on its last line, after at most the separator, and then
///   belongs to the unit: `a: u8, // why` is one unit. A comment that runs on to the next line,
///   a second comment, a doc comment or an attribute (which apply to the next item) does not
///   count, so `let x = 1; /* b */ // c` is refused.
///
/// In version A of `tests/clock.rs`, node 59 is the constant on line 13 and its unit is lines 12
/// and 13, with the doc comment above. Node 61, the `u64` of line 13, is refused, naming 59.
pub fn unit_of(file: &SettledFile, position: u32, facts: &LineFacts) -> Result<Unit, Refusal> {
    let around = node_around(file, position)?;
    let shares_a_line = || Refusal::SharesALine {
        around: file.tree().id(around),
    };
    let top = top_of_the_lead(file, position, facts);
    let indent_of_the_lead = indent_of(file, top).ok_or_else(shares_a_line)?;
    let bottom = bottom_of(file, position, facts).ok_or_else(shares_a_line)?;
    Ok(Unit {
        node: position,
        first_line: file.lines(top).0,
        last_line: file.lines(bottom).1,
        bottom,
        indent: match facts.indent {
            Indent::Free => indent_of_the_lead,
            Indent::SaysWhatALineIsPartOf => {
                indent_of(file, position).unwrap_or(indent_of_the_lead)
            }
        },
    })
}

/// The node whose lead the node at `position` is part of, or `position` itself when it is part of
/// none. In version A of `tests/clock.rs`, node 185 is the `#[test]` on line 37 and leads the
/// third test, so the answer is 188; for node 188 it is 188. A comment with a blank line below
/// it, or with nothing but comments below it in its block, leads nothing.
///
/// This is not part of `unit_of`, whose unit of an attribute is the attribute alone: an insert
/// beside an attribute must not part it from its item, but an attribute can be taken on its own.
pub fn node_led_by(file: &SettledFile, position: u32, facts: &LineFacts) -> u32 {
    let next_below = |above: &u32| {
        sibling_below(file, *above).filter(|below| leads(file, *above, *below, facts))
    };
    iter::successors(Some(position), next_below)
        .last()
        .filter(|end| !facts.is_leading_kind(file.tree().kind(*end)))
        .unwrap_or(position)
}

/// For each node of `file`, by its position, whether it leads another: whether [`node_led_by`] gives
/// another node than itself.
///
/// It is worked out from the last node up, once for the whole file. Asked one node at a time, each
/// comment of a run of 6,000 would go through all those below it.
pub fn nodes_that_lead(file: &SettledFile, facts: &LineFacts) -> Vec<bool> {
    let is_of_a_leading_kind = |position: &u32| facts.is_leading_kind(file.tree().kind(*position));
    let count = file.tree().nodes().len();
    let mut leads_another = vec![false; count];
    for position in (0..count as u32).rev().filter(is_of_a_leading_kind) {
        let led =
            sibling_below(file, position).filter(|below| leads(file, position, *below, facts));
        leads_another[position as usize] =
            led.is_some_and(|below| !is_of_a_leading_kind(&below) || leads_another[below as usize]);
    }
    leads_another
}

/// The parent of the node at `position`, or the refusal of a root.
fn node_around(file: &SettledFile, position: u32) -> Result<u32, Refusal> {
    file.tree().nodes()[position as usize]
        .parent
        .filter(|_| !is_a_root(file, position))
        .ok_or(Refusal::NothingBesideTheRoot)
}

/// Whether the node at `position` is node 0 or the grammar's own root, whose parent is node 0.
pub fn is_a_root(file: &SettledFile, position: u32) -> bool {
    matches!(
        file.tree().nodes()[position as usize].parent,
        None | Some(0)
    )
}

/// The topmost node of the lead of the node at `position`, or `position` itself when it has no
/// lead. A node of a leading kind has none: a comment is not the lead of the comment below it.
fn top_of_the_lead(file: &SettledFile, position: u32, facts: &LineFacts) -> u32 {
    if facts.is_leading_kind(file.tree().kind(position)) {
        return position;
    }
    let next_of_the_lead = |below: &u32| {
        sibling_above(file, *below).filter(|above| leads(file, *above, *below, facts))
    };
    iter::successors(Some(position), next_of_the_lead)
        .last()
        .unwrap_or(position)
}

/// The nearest earlier node with the same parent. The node just before this one in pre-order is
/// that sibling, or lies inside it, or is the parent, when there is no earlier sibling.
fn sibling_above(file: &SettledFile, position: u32) -> Option<u32> {
    let nodes = file.tree().nodes();
    let parent = nodes[position as usize].parent;
    iter::successors(position.checked_sub(1), |node| nodes[*node as usize].parent)
        .find(|node| nodes[*node as usize].parent == parent)
}

/// The nearest later node with the same parent: the node just after the last one inside this one,
/// when the parent reaches that far.
fn sibling_below(file: &SettledFile, position: u32) -> Option<u32> {
    let nodes = file.tree().nodes();
    let node = &nodes[position as usize];
    let parent = &nodes[node.parent? as usize];
    (node.end < parent.end).then_some(node.end)
}

/// Whether the node at `above` belongs to the one at `below`, the sibling after it: it is of a
/// leading kind, it ends on the line just above or on the same line, as a blank line ends the
/// lead, and nothing but leading nodes stands before it on its line.
///
/// Above `fn b() {}`, both nodes of the line `#[test] // slow` lead, and so does the `#[test]` of
/// `#[test] fn b() {}`. Were one left out, text put before `b` would take its attribute over.
///
/// A known limit: a blank line ends the lead even under an attribute. With `#[test]`, a blank line
/// and then `fn b() {}`, text put before `b` lands below the blank line, so `#[test]` applies to
/// the new text and `b` is no longer a test.
fn leads(file: &SettledFile, above: u32, below: u32, facts: &LineFacts) -> bool {
    let lines_down = file.lines(below).0 - file.lines(above).1;
    is_of_a_leading_kind(file, above, facts)
        && lines_down <= 1
        && only_leading_nodes_before(file, above, facts)
}

/// Whether the node at `position` is an attribute or comment that can lead: not one about what is
/// around it, as `//! The clock port.` is.
fn is_of_a_leading_kind(file: &SettledFile, position: u32, facts: &LineFacts) -> bool {
    facts.is_leading_kind(file.tree().kind(position))
        && !facts.is_inner_comment(&file.node_text(position))
}

/// Whether everything before the node at `position` on its first line, white space aside, is
/// siblings that can lead. It is so for `// slow` in `#[test] // slow`, and for neither comment of
/// `let a = 1; /* b */ // c`, which stand after code.
fn only_leading_nodes_before(file: &SettledFile, position: u32, facts: &LineFacts) -> bool {
    let leading_node_just_before = |node: &u32| {
        sibling_above(file, *node)
            .filter(|before| is_of_a_leading_kind(file, *before, facts))
            .filter(|before| only_white_space_between(file, *before, *node))
    };
    iter::successors(Some(position), leading_node_just_before)
        .any(|node| indent_of(file, node).is_some())
}

fn only_white_space_between(file: &SettledFile, before: u32, after: u32) -> bool {
    let nodes = file.tree().nodes();
    let between = nodes[before as usize].range.end..nodes[after as usize].range.start;
    file.slice(between).trim_ascii().is_empty()
}

/// The white space before the node at `position` on its first line, or `None` when there is
/// anything else before it.
fn indent_of(file: &SettledFile, position: u32) -> Option<String> {
    let line = file.line_range(file.lines(position).0);
    let start = file.tree().nodes()[position as usize].range.start;
    let before = file.slice(line.start..start);
    before.trim_ascii().is_empty().then_some(before)
}

/// The last node of the unit of the node at `position`: itself when nothing but white space and at
/// most one separator follows it on its last line, else the comment after it, or `None` when
/// something else follows.
fn bottom_of(file: &SettledFile, position: u32, facts: &LineFacts) -> Option<u32> {
    if ends_its_line(file, position, facts.separator) {
        return Some(position);
    }
    trailing_comment(file, position, facts)
}

/// The comment after the node at `position` on its last line, if it belongs to the node: the next
/// sibling is of a trailing kind and stands on that one line only, with at most a separator
/// between the two and only white space after it. Beside `a: u8, // why` it is `// why`.
fn trailing_comment(file: &SettledFile, position: u32, facts: &LineFacts) -> Option<u32> {
    let last_line = file.lines(position).1;
    let is_on_that_line_only = |comment: &u32| file.lines(*comment) == (last_line, last_line);
    let nodes = file.tree().nodes();
    let between = |comment: &u32| {
        file.slice(nodes[position as usize].range.end..nodes[*comment as usize].range.start)
    };
    sibling_below(file, position)
        .filter(|comment| facts.is_trailing_kind(file.tree().kind(*comment)))
        .filter(|comment| !facts.is_doc_comment(&file.node_text(*comment)))
        .filter(is_on_that_line_only)
        .filter(|comment| is_white_space_or_separator(&between(comment), facts.separator))
        .filter(|comment| ends_its_line(file, *comment, None))
}

/// Whether nothing follows the node at `position` on its last line but white space and at most
/// one `separator`.
fn ends_its_line(file: &SettledFile, position: u32, separator: Option<char>) -> bool {
    let line = file.line_range(file.lines(position).1);
    let end = file.tree().nodes()[position as usize].range.end;
    is_white_space_or_separator(&file.slice(end..line.end), separator)
}

fn is_white_space_or_separator(text: &str, separator: Option<char>) -> bool {
    let text = text.trim_ascii();
    text.is_empty() || separator.is_some_and(|separator| text == separator.to_string())
}
