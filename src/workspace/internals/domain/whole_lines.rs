//! The whole lines a node stands on, in bytes and in line numbers: what the window needs to move
//! or show a node with its lead and the comment after it.

use std::ops::Range;

use crate::kernel::hash::Version;

use super::changes::ChangeNumber;
use super::deletion::bytes_of_lines;
use super::open_file::SettledFile;
use super::unit::Unit;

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
    /// The number of the last change to the file's path that is in this measurement, or `None` when
    /// the file was never changed since the core started. A change with a higher number came later,
    /// and may have moved the lines.
    pub last_change: Option<ChangeNumber>,
    /// The node's kind, such as `function_item`; `file` for the file's own node and the
    /// grammar's root.
    pub kind: String,
    /// The node's own first line, not its lead's: `fn now(&self) -> SystemTime {` for `now`.
    pub first_line: String,
    /// Whether the node is the whole file.
    pub whole_file: bool,
}

impl WholeLines {
    /// The lines of a unit (a node with its lead and the comment after it) of `file`.
    ///
    /// The third test of version A of `tests/clock.rs` is node 188 on lines 38 to 42, with
    /// `#[test]` on line 37: its whole lines are 37 to 42.
    pub fn of_unit(file: &SettledFile, unit: &Unit) -> WholeLines {
        let lines = (unit.first_line, unit.last_line);
        let own = file.node_line(unit.node);
        WholeLines {
            bytes: bytes_of_lines(file, lines),
            lines,
            version: file.text().version(),
            last_change: file.changes.last_number(),
            kind: own.kind,
            first_line: own.first_line,
            whole_file: false,
        }
    }

    /// The lines of a root, node 0 or the grammar's root below it: the whole of `file`. An empty
    /// file is bytes 0 to 0 on line 1.
    pub fn of_the_file(file: &SettledFile, root: u32) -> WholeLines {
        WholeLines {
            bytes: 0..file.text().len(),
            lines: (1, file.lines(0).1),
            version: file.text().version(),
            last_change: file.changes.last_number(),
            kind: "file".to_string(),
            first_line: file.node_line(root).first_line,
            whole_file: true,
        }
    }
}
