//! What the panel asks of the core: the list, what becomes of a row, and the way from a row to its code.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{
    Request, WireBlock, WireHunk, WireNode, WireNodeToAdd, WirePlace, WireReviewGroup,
    WireReviewRow, WireRowIs, WireRowSeen,
};

use crate::choosing::WHOLE_FILE;
use crate::out_of_date::is_up_to_date;
use crate::selections::position::Position;
use crate::view::deciding_here::MarkHere;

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
    Find(WireReviewRow),
    /// The nodes of the file, as no block shows the place.
    NodesOf(PlaceInAFile),
    /// The node that has the place, as the bottom block.
    Add { place: PlaceInAFile, node: WireNode },
    /// The agent of this task, to be stopped.
    StopTask(u64),
    /// This task, which is over, to be kept no more.
    ForgetTask(u64),
    /// This line of the notes, to be given to an agent.
    GiveLine(LineToGive),
    /// The list, for the first change of this task.
    CodeOfTask(u64),
    /// The list, for the changes that are marked where the cursor is, to be accepted or rejected.
    DecideHere {
        decision: Decision,
        marks: Vec<MarkHere>,
    },
}

/// What a person decides of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Accept,
    Reject,
}

/// The first line to review of a row, as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaceInAFile {
    file: String,
    line: usize,
    /// The lines of the definition that it is in. `None` where the row is of the file.
    definition: Option<(usize, usize)>,
}

/// A line of the notes, and the text that the person saw it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LineToGive {
    block: u64,
    version: String,
    last_change: u64,
    finding: u64,
    range: (usize, usize),
}

impl ReviewStep {
    pub(crate) fn request(&self, document: &str) -> Request {
        let document = document.to_string();
        match self {
            ReviewStep::Read
            | ReviewStep::Find(_)
            | ReviewStep::CodeOfTask(_)
            | ReviewStep::DecideHere { .. } => Request::ToReview,
            ReviewStep::GiveLine(line) => line.request(document),
            ReviewStep::StopTask(task) => Request::StopTask { task: *task },
            ReviewStep::ForgetTask(task) => Request::ForgetTask { task: *task },
            ReviewStep::Decide { decision, rows } => decision.request(document, rows.clone()),
            ReviewStep::NodesOf(place) => Request::NodesToAdd {
                document,
                file: place.file.clone(),
            },
            ReviewStep::Add { place, node } => Request::AddBlock {
                document,
                file: place.file.clone(),
                node: Some(node.clone()),
                at: None,
                place: WirePlace::Bottom,
            },
        }
    }

    /// Whether it changes a text.
    pub(crate) fn changes_the_text(&self) -> bool {
        matches!(
            self,
            ReviewStep::GiveLine(_)
                | ReviewStep::Decide {
                    decision: Decision::Reject,
                    ..
                }
        )
    }
}

impl LineToGive {
    /// The line with these `bytes` of `block`.
    pub(crate) fn of(block: &WireBlock, bytes: Range<usize>) -> LineToGive {
        LineToGive {
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            range: (bytes.start, bytes.end),
        }
    }

    fn request(&self, document: String) -> Request {
        Request::GiveLine {
            document,
            block: self.block,
            version: self.version.clone(),
            last_change: self.last_change,
            finding: self.finding,
            range: self.range,
        }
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

/// Whether `one` and `other`, of two readings, are the same row: they share a hunk, or where neither has any they are the
/// same thing in the same file, as a renamed file is. Two functions `new` of one file have other hunks and are two rows.
pub(crate) fn are_the_same_row(one: &WireReviewRow, other: &WireReviewRow) -> bool {
    let share_a_hunk = || one.hunks.iter().any(|hunk| has_the_hunk(other, hunk));
    let have_none = || one.hunks.is_empty() && other.hunks.is_empty() && one.what == other.what;
    one.file == other.file && (share_a_hunk() || have_none())
}

fn has_the_hunk(row: &WireReviewRow, hunk: &WireHunk) -> bool {
    row.hunks
        .iter()
        .any(|its_own| its_own.number == hunk.number)
}

/// Where the first line to review of `sought` is in the list `groups`, which was read just now. `None` where the row is
/// not there any more.
pub(crate) fn place_of(sought: &WireReviewRow, groups: &[WireReviewGroup]) -> Option<PlaceInAFile> {
    let mut rows = groups.iter().flat_map(|group| &group.rows);
    let row = rows.find(|row| are_the_same_row(sought, row))?;
    let first = row.hunks.iter().find(|hunk| has_the_hunk(sought, hunk));
    Some(PlaceInAFile {
        file: row.file.clone(),
        line: first.map_or(1, |hunk| hunk.first_line),
        definition: lines_of_its_definition(row),
    })
}

/// The lines of the definition that a row is of.
fn lines_of_its_definition(row: &WireReviewRow) -> Option<(usize, usize)> {
    matches!(row.what, WireRowIs::Definition { .. }).then_some(row.lines)
}

impl PlaceInAFile {
    /// Where a task was given for these `lines` of `file`, as the file was then.
    pub(crate) fn where_a_task_was_given(file: &str, lines: (usize, usize)) -> PlaceInAFile {
        PlaceInAFile {
            file: file.to_string(),
            line: lines.0,
            definition: Some(lines),
        }
    }

    /// The first line of `block`.
    pub(crate) fn first_line_of(block: &WireBlock) -> PlaceInAFile {
        PlaceInAFile {
            file: block.file.clone(),
            line: block.lines.0,
            definition: None,
        }
    }

    pub(crate) fn file(&self) -> &str {
        &self.file
    }

    /// The line of the file, counted from 1.
    pub(crate) fn line(&self) -> usize {
        self.line
    }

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
