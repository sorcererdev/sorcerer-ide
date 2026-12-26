//! An edit of whole lines, and which bytes it is said to replace, so that every node around the
//! edit keeps its id (§5.3 and §5.4).

use std::ops::Range;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::kept::Kept;

use super::edited_place::{EditedPlace, PlannedEdit};
use super::line_facts::{LineFacts, NodeEnds};
use super::open_file::{OpenFile, SettledFile};

/// Whole lines taken out of a file, or put in: `bytes` go in the place of `range`, which starts and
/// ends at the start of a line or the end of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdit {
    pub range: Range<usize>,
    pub bytes: String,
    /// The node that names the place: the one the lines go in beside, or the one they are taken
    /// out with.
    pub node: u32,
}

impl LineEdit {
    /// The edit of `file`, with the text it gives.
    pub fn planned_in(&self, file: &SettledFile, facts: &LineFacts) -> PlannedEdit {
        let change = self.change_of(file, facts);
        let applied = Kept::of_change(file.text(), &change)
            .expect("a line and a node start and end on character boundaries inside the text");
        PlannedEdit {
            change,
            applied,
            place: EditedPlace {
                taken_out: self.range.clone(),
                put_in: self.range.start..self.range.start + self.bytes.len(),
                node: self.node,
            },
        }
    }

    /// The change to the file's text: one exact edit, so every node beside it is followed for
    /// certain.
    fn change_of(&self, file: &SettledFile, facts: &LineFacts) -> Change {
        let edit = match facts.node_ends {
            NodeEnds::AtTheirText => self.with_the_white_space_around(file),
            NodeEnds::MayTakeInALineEnd => self.clone(),
        };
        let edit = Edit::Exact {
            range: edit.range,
            text: edit.bytes,
        };
        Change { edits: vec![edit] }
    }

    /// The same edit, said to replace all white space between the text above and the text below.
    /// The file after it is the same, byte for byte.
    ///
    /// The kernel follows a node when none of its kept bytes were outside it. In
    /// `[a]\nx = 1\ny = 2\n` the table ends at the `2`. With `n = 0` put in at the start of the
    /// next line, the line end after the `2` would be kept, and be inside the table now though it
    /// was not before, so the table would be gone. Replaced along with the rest, it is not kept.
    fn with_the_white_space_around(&self, file: &SettledFile) -> LineEdit {
        let start = end_of_the_text_before(file, self.range.start);
        let end = start_of_the_text_after(file, self.range.end);
        let above = file.slice(start..self.range.start);
        let below = file.slice(self.range.end..end);
        LineEdit {
            range: start..end,
            bytes: format!("{above}{}{below}", self.bytes),
            node: self.node,
        }
    }
}

fn end_of_the_text_before(file: &OpenFile, offset: usize) -> usize {
    file.slice(0..offset).trim_ascii_end().len()
}

/// Where the text from `offset` on starts: at its first character that is not white space, or
/// before it where a node starts with white space, as an indented Markdown code block does. Nodes 0
/// and 1, the file and the grammar's root, may take in white space at both ends, and do not count.
fn start_of_the_text_after(file: &SettledFile, offset: usize) -> usize {
    let below = file.slice(offset..file.text().len());
    let first_character = file.text().len() - below.trim_ascii_start().len();
    let nodes = file.tree().nodes();
    let next_node = nodes
        .partition_point(|node| node.range.start < offset)
        .max(2);
    nodes.get(next_node).map_or(first_character, |node| {
        node.range.start.min(first_character)
    })
}
