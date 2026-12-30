//! What the panel asks of the core: the list, what becomes of a row, and the way from a row to its code.

use sorcerer_ide::protocol::messages::{
    Request, WireBlock, WireNode, WireNodeToAdd, WirePlace, WireReviewGroup, WireReviewRow,
    WireRowIs, WireRowSeen,
};

use crate::choosing::WHOLE_FILE;
use crate::out_of_date::is_up_to_date;
use crate::selections::position::Position;

/// One request about what is to review, and what its answer is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReviewStep {
    /// The list, to be shown.
    Read,
    /// These rows, as the person has read them, to be accepted or rejected.
    Decide {
        decision: Decision,
        rows: Vec<WireRowSeen>,
    },
    /// The list once more, for where a row is now: others may have changed the file since it was read.
    Find(SoughtRow),
    /// The nodes of the file, as no block shows the place.
    NodesOf(PlaceInAFile),
    /// The node that has the place, as the bottom block.
    Add { place: PlaceInAFile, node: WireNode },
}

/// What a person decides of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Accept,
    Reject,
}

/// The row that the person goes to the code of, by what stays the same while its lines move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SoughtRow {
    pub file: String,
    /// The numbers of its hunks. A renamed file has none.
    pub hunks: Vec<u64>,
}

/// The first line to review of a row, as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaceInAFile {
    file: String,
    line: usize,
    /// The lines of the definition that it is in. `None` where the row is of the file.
    definition: Option<(usize, usize)>,
}

impl ReviewStep {
    pub(crate) fn request(&self, document: &str) -> Request {
        let document = document.to_string();
        match self {
            ReviewStep::Read | ReviewStep::Find(_) => Request::ToReview,
            ReviewStep::Decide { decision, rows } => decision.request(document, rows.clone()),
            ReviewStep::NodesOf(place) => Request::NodesToAdd {
                document,
                file: place.file.clone(),
            },
            ReviewStep::Add { place, node } => Request::AddBlock {
                document,
                file: place.file.clone(),
                node: node.clone(),
                place: WirePlace::Bottom,
            },
        }
    }

    /// Whether it changes a text.
    pub(crate) fn changes_the_text(&self) -> bool {
        matches!(
            self,
            ReviewStep::Decide {
                decision: Decision::Reject,
                ..
            }
        )
    }
}

impl Decision {
    /// `accept` or `reject`.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Decision::Accept => "accept",
            Decision::Reject => "reject",
        }
    }

    fn request(self, document: String, rows: Vec<WireRowSeen>) -> Request {
        match self {
            Decision::Accept => Request::Accept { rows },
            Decision::Reject => Request::Reject { document, rows },
        }
    }
}

impl SoughtRow {
    /// Where the row is in the list `groups`, which was read just now. `None` where none of its hunks is to review any
    /// more.
    pub(crate) fn place_in(&self, groups: &[WireReviewGroup]) -> Option<PlaceInAFile> {
        let rows = groups.iter().flat_map(|group| &group.rows);
        let mut rows = rows.filter(|row| row.file == self.file);
        let of = |line, definition| PlaceInAFile {
            file: self.file.clone(),
            line,
            definition,
        };
        if self.hunks.is_empty() {
            return rows.any(|row| row.hunks.is_empty()).then(|| of(1, None));
        }
        rows.find_map(|row| {
            let mut hunks = row.hunks.iter();
            let first = hunks.find(|hunk| self.hunks.contains(&hunk.number))?;
            Some(of(first.first_line, lines_of_its_definition(row)))
        })
    }
}

/// The lines of the definition that a row is of.
fn lines_of_its_definition(row: &WireReviewRow) -> Option<(usize, usize)> {
    matches!(row.what, WireRowIs::Definition { .. }).then_some(row.lines)
}

impl PlaceInAFile {
    /// Where the place is in the first of `blocks` that shows it.
    pub(crate) fn in_one_of(&self, blocks: &[WireBlock]) -> Option<Position> {
        let shows_it = |block: &&WireBlock| {
            let (first, last) = block.lines;
            // Lines that were taken out at the end of a file stood below its last line.
            let has_the_line = block.kind == WHOLE_FILE || (first..=last).contains(&self.line);
            block.file == self.file && is_up_to_date(block) && has_the_line
        };
        blocks.iter().find(shows_it).map(|block| self.within(block))
    }

    /// Where the place is in `block`, which shows it: at the first character of the line that is not blank.
    pub(crate) fn within(&self, block: &WireBlock) -> Position {
        let above = self.line.saturating_sub(block.lines.0);
        let lines: Vec<&str> = block.text.split_inclusive('\n').collect();
        let above = above.min(lines.len().saturating_sub(1));
        let start: usize = lines[..above].iter().map(|line| line.len()).sum();
        let line = lines.get(above).copied().unwrap_or_default();
        let blanks = line.len() - line.trim_start_matches([' ', '\t']).len();
        Position {
            block: block.number,
            byte: start + blanks,
        }
    }

    /// Which of `nodes`, those of the file, is to be added for the place: the definition, or the file where it is in
    /// none. Where a block of the document is in the way of that, it is the smallest node with the line that can be
    /// added. With none of these it is what was wanted: the core says why it cannot be added.
    pub(crate) fn node_to_add(&self, nodes: &[WireNodeToAdd]) -> Option<WireNode> {
        let file = nodes.iter().find(|node| node.kind == WHOLE_FILE);
        let is_the_definition = |node: &&WireNodeToAdd| Some(node.lines) == self.definition;
        let wanted = nodes.iter().find(is_the_definition).or(file)?;
        let line = file.map_or(self.line, |file| self.line.min(file.lines.1));
        let can_be_added = |node: &&WireNodeToAdd| node.in_block.is_none();
        let has_the_line = |node: &&WireNodeToAdd| (node.lines.0..=node.lines.1).contains(&line);
        let smallest = || {
            let others = nodes.iter().filter(can_be_added).filter(has_the_line);
            others.min_by_key(|node| node.lines.1 - node.lines.0)
        };
        let node = Some(wanted).filter(can_be_added).or_else(smallest);
        Some(node.unwrap_or(wanted).node.clone())
    }
}
