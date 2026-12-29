//! The whole lines a node stands on, in bytes and in line numbers: what the window needs to move
//! or show a node with its lead and the comment after it.

use std::ops::Range;

use crate::kernel::hash::Version;

use super::changes::LastChange;
use super::deletion::bytes_of_lines;
use super::node_mark::{MarkedNode, NodeMark};
use super::open_file::SettledFile;

/// The whole lines of a node, from the start of its first line to the end of its last, each line
/// end included.
///
/// In version A of `src/platform/adapters/fixed_clock.rs` (38 lines, 1,046 bytes), `now` is node
/// 106 on lines 35 to 37, bytes 990 to 1,043. Its whole lines are lines 35 to 37, bytes 986 to
/// 1,044: the indent before it and the line end after it are in. The file's own node is bytes 0
/// to 1,046 on lines 1 to 38.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholeLines {
    /// From the start of the first line to the end of the last, its line end included. In a file
    /// with no last line end it stops at the file's length.
    pub bytes: Range<usize>,
    /// The first and last lines, counted from 1, both included.
    pub lines: (usize, usize),
    /// The version the bytes are measured in.
    pub version: Version,
    /// The last change to the file's path that is in this measurement, or none yet when
    /// the file was never changed since the core started. A change with a higher number came later,
    /// and may have moved the lines.
    pub last_change: LastChange,
    /// What the node is found again by: its kind, its first line, its hash and its rank.
    pub mark: NodeMark,
    /// Whether the node is the whole file.
    pub whole_file: bool,
}

impl WholeLines {
    /// The lines of a node of `file`, with its lead and the comment after it.
    ///
    /// The third test of version A of `tests/clock.rs` is node 188 on lines 38 to 42, with
    /// `#[test]` on line 37: its whole lines are 37 to 42.
    pub fn of_node(file: &SettledFile, node: &MarkedNode) -> WholeLines {
        let lines = (node.unit.first_line, node.unit.last_line);
        WholeLines {
            bytes: bytes_of_lines(file, lines),
            lines,
            version: file.text().version(),
            last_change: file.changes.last_change(),
            mark: node.mark.clone(),
            whole_file: false,
        }
    }

    /// The whole of `file`, which is what its own node and the grammar's root below it stand on. An
    /// empty file is bytes 0 to 0 on line 1.
    pub fn of_the_file(file: &SettledFile) -> WholeLines {
        WholeLines {
            bytes: 0..file.text().len(),
            lines: (1, file.lines(0).1),
            version: file.text().version(),
            last_change: file.changes.last_change(),
            mark: NodeMark::of_the_file(file),
            whole_file: true,
        }
    }

    /// The stretch `bytes` of `file`, which holds the node of `mark` and may hold more, such as a
    /// blank line below it. Panics if it is not inside the text, on character boundaries.
    pub fn of_stretch(file: &SettledFile, bytes: Range<usize>, mark: NodeMark) -> WholeLines {
        WholeLines {
            lines: lines_of(file, &bytes),
            bytes,
            version: file.text().version(),
            last_change: file.changes.last_change(),
            mark,
            whole_file: false,
        }
    }
}

/// The first and last lines of `bytes`, counted from 1. A line end at the end of `bytes` starts no
/// line of its own, so bytes 986 to 1,044 of version A are lines 35 to 37. With no bytes it is the
/// one line the place is on.
fn lines_of(file: &SettledFile, bytes: &Range<usize>) -> (usize, usize) {
    let place = |offset: usize| {
        file.text()
            .line_column(offset)
            .expect("a stretch lies inside its file's text, on character boundaries")
    };
    let first = place(bytes.start).line;
    let end = place(bytes.end);
    let ends_with_a_line_end = end.column == 0 && end.line > first;
    (first, end.line - usize::from(ends_with_a_line_end))
}
