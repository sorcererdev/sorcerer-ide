//! What one agent changed and no person has reviewed: how much it is, and the code that shows it.

use crate::kernel::node_id::NodeId;
use crate::workspace::FilePath;

use super::row::{Row, RowIs};

/// What one agent changed that is still to review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedBy {
    /// How many definitions and files: the rows of the panel in which it has a part.
    pub count: usize,
    /// The code to show for them, by file and down each file. What begins on the same line comes the longest first, so that
    /// an `impl` is before its first `fn`.
    pub code: Vec<CodeChanged>,
}

/// A piece of code that shows what was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeChanged {
    pub file: FilePath,
    /// The definition, or `None` for the whole file.
    pub node: Option<NodeId>,
}

impl ChangedBy {
    /// What `rows` say, which are all those of the agent.
    ///
    /// With `fn now` and `fn at` changed in a file, a new file, and another one deleted, 4 were changed, and the code of 3
    /// is shown: a file that is gone has none. Neither has a file that was only renamed.
    pub fn of(rows: &[Row]) -> ChangedBy {
        let mut shown: Vec<(&Row, CodeChanged)> = rows
            .iter()
            .filter_map(|row| Some((row, code_of(row, rows)?)))
            .collect();
        shown.sort_by(|(a, _), (b, _)| in_the_order_to_show(a).cmp(&in_the_order_to_show(b)));
        ChangedBy {
            count: rows.len(),
            code: shown.into_iter().map(|(_, code)| code).collect(),
        }
    }
}

/// By file, then by the first line, then the longest first.
fn in_the_order_to_show(row: &Row) -> (&FilePath, usize, std::cmp::Reverse<usize>) {
    let (first, last) = row.lines;
    (&row.file, first, std::cmp::Reverse(last))
}

/// A change in no definition, such as a new `use`, is shown by the whole file, but only where nothing else of `rows` shows
/// code of it: the whole file would stand in place of its definitions.
fn code_of(row: &Row, rows: &[Row]) -> Option<CodeChanged> {
    let shows_more = |other: &Row| other.file == row.file && other.node.is_some();
    let has_code = match row.what {
        RowIs::Definition { .. } | RowIs::NewFile => true,
        RowIs::RestOfFile => !rows.iter().any(shows_more),
        RowIs::DeletedFile | RowIs::Renamed { .. } => false,
    };
    has_code.then(|| CodeChanged {
        file: row.file.clone(),
        node: row.node,
    })
}
