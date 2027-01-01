//! What one agent changed and no person has reviewed: how much it is, and the code that shows it.

use crate::kernel::node_id::NodeId;
use crate::workspace::{Definition, FilePath};

use super::hunk::Hunk;
use super::row::{Row, RowIs};

/// What one agent changed that is still to review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedBy {
    /// How many definitions and files. It can be more than the rows that the panel has for it, as one row there is for two
    /// new functions side by side.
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

/// The lines of `hunk` of which each is to be looked for in the definitions, as pairs of a first and a last line: every new
/// line that is not blank. Two functions that an agent put side by side are one hunk, and no definition has all its lines.
///
/// A hunk with none of those has the one pair `place`, which is where it stands.
pub fn lines_to_look_for(hunk: &Hunk, place: (usize, usize)) -> Vec<(usize, usize)> {
    let numbered = (hunk.first_line..).zip(&hunk.new);
    let with_text = numbered.filter(|(_, line)| !line.trim().is_empty());
    let lines: Vec<(usize, usize)> = with_text.map(|(number, _)| (number, number)).collect();
    if lines.is_empty() { vec![place] } else { lines }
}

/// The definitions that a hunk is about, where `found` has the one around each of its lines: each once, and none that is in
/// another of them. With a whole new `impl` that is the `impl`, and with two new functions in an old one it is the two.
/// `None` stands for the lines in no definition.
pub fn outermost(found: Vec<Option<Definition>>) -> Vec<Option<Definition>> {
    let each_once = found.into_iter().fold(Vec::new(), |mut each, one| {
        if !each.contains(&one) {
            each.push(one);
        }
        each
    });
    let is_in_another = |one: &Option<Definition>| {
        let others = each_once.iter().flatten();
        one.as_ref()
            .is_some_and(|one| others.clone().any(|other| is_inside(one, other)))
    };
    let outermost = each_once.iter().filter(|one| !is_in_another(one));
    outermost.cloned().collect()
}

fn is_inside(one: &Definition, other: &Definition) -> bool {
    let ((first, last), (from, to)) = (one.lines, other.lines);
    one.lines != other.lines && from <= first && last <= to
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
