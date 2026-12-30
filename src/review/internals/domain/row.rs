//! The rows of what is to review: hunks gathered by the definition that they are in, and what a person has seen of one.

use std::collections::{BTreeMap, BTreeSet};

use crate::kernel::hash::Hash;
use crate::workspace::{Definition, FilePath};

use super::agent::{AgentNow, AgentSeen};
use super::hunk::{Hunk, HunkNumber};

/// All that is to review, by the agents that made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToReview {
    /// By the agents: those of session 1 alone, those of sessions 1 and 2, and then those of session 2 alone.
    pub groups: Vec<Group>,
}

/// The rows whose hunks were made by the same agents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub by: Vec<AgentNow>,
    /// By file, and down each file.
    pub rows: Vec<Row>,
}

/// The hunks of one definition, or of what is in none. They are accepted and rejected together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub file: FilePath,
    pub what: RowIs,
    /// The first and the last line of the definition, or from the first hunk to the last, counted from 1.
    pub lines: (usize, usize),
    /// Down the file.
    pub hunks: Vec<Hunk>,
    /// Goes back with the answer of the person, to say what they have read.
    pub seen: Seen,
}

/// What the hunks of a row are in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowIs {
    /// The smallest definition that has them, such as the `fn` `now`.
    Definition { word: String, name: String },
    /// No definition, or a file that does not parse.
    RestOfFile,
}

/// The hash of the numbers and the lines of some hunks. It tells whether they are still what a person has read. Where in
/// the file they are is not in it, so a change above them changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen(pub Hash);

/// A row as a person has read it, whose hunks they accept or reject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowSeen {
    pub file: FilePath,
    pub hunks: BTreeSet<HunkNumber>,
    pub seen: Seen,
}

/// What became of the rows that a person has decided on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decided {
    pub done: Vec<RowSeen>,
    /// Those that are not what the person has read any more. Nothing was done to them.
    pub changed: Vec<RowSeen>,
}

impl Seen {
    pub fn of(hunks: &[Hunk]) -> Seen {
        let of_each: Vec<Hash> = hunks.iter().map(hash_of).collect();
        let parts: Vec<&[u8]> = of_each.iter().map(|hash| &hash.as_bytes()[..]).collect();
        Seen(Hash::of(&parts))
    }
}

/// How many new lines it has is in it too, so that none of them counts as an old one.
fn hash_of(hunk: &Hunk) -> Hash {
    let number = hunk.number.0.to_le_bytes();
    let count = (hunk.new.len() as u64).to_le_bytes();
    let lines = hunk.new.iter().chain(&hunk.old).map(String::as_bytes);
    let parts: Vec<&[u8]> = [&number[..], &count[..]].into_iter().chain(lines).collect();
    Hash::of(&parts)
}

impl Row {
    /// What a person who has read this row says to have read.
    pub fn as_seen(&self) -> RowSeen {
        RowSeen {
            file: self.file.clone(),
            hunks: self.hunks.iter().map(|hunk| hunk.number).collect(),
            seen: self.seen,
        }
    }

    fn of(file: &FilePath, definition: Option<&Definition>, hunks: Vec<Hunk>) -> Row {
        let (what, lines) = match definition {
            Some(definition) => (
                RowIs::Definition {
                    word: definition.word.clone(),
                    name: definition.name.clone(),
                },
                definition.lines,
            ),
            None => (RowIs::RestOfFile, from_first_to_last(&hunks)),
        };
        Row {
            file: file.clone(),
            what,
            lines,
            seen: Seen::of(&hunks),
            hunks,
        }
    }

    fn by(&self) -> BTreeSet<AgentSeen> {
        let hunks = self.hunks.iter();
        hunks.flat_map(|hunk| &hunk.by).copied().collect()
    }
}

impl RowSeen {
    /// Whether the hunks that it names are still in `hunks`, those of its file, as they were read.
    pub fn is_still_in(&self, hunks: &[Hunk]) -> bool {
        let named = hunks
            .iter()
            .filter(|hunk| self.hunks.contains(&hunk.number));
        let named: Vec<Hunk> = named.cloned().collect();
        !named.is_empty() && Seen::of(&named) == self.seen
    }
}

/// The rows of `file`, by their first lines, where each hunk goes with the definition around it.
pub fn rows_of(file: &FilePath, hunks: Vec<(Hunk, Option<Definition>)>) -> Vec<Row> {
    let in_each = hunks.into_iter().fold(Vec::new(), with_its_own);
    let mut rows: Vec<Row> = in_each
        .into_iter()
        .map(|(definition, hunks)| Row::of(file, definition.as_ref(), hunks))
        .collect();
    rows.sort_by_key(|row| row.lines);
    rows
}

type HunksOfOne = (Option<Definition>, Vec<Hunk>);

/// `gathered` with `hunk` among those of its definition.
fn with_its_own(
    mut gathered: Vec<HunksOfOne>,
    (hunk, definition): (Hunk, Option<Definition>),
) -> Vec<HunksOfOne> {
    match gathered.iter_mut().find(|(of, _)| *of == definition) {
        Some((_, hunks)) => hunks.push(hunk),
        None => gathered.push((definition, vec![hunk])),
    }
    gathered
}

impl ToReview {
    /// `rows` by the agents of their hunks. `named` says what is known of an agent.
    pub fn of(rows: Vec<Row>, named: impl Fn(&AgentSeen) -> Option<AgentNow>) -> ToReview {
        let mut by_agents: BTreeMap<BTreeSet<AgentSeen>, Vec<Row>> = BTreeMap::new();
        for row in rows {
            by_agents.entry(row.by()).or_default().push(row);
        }
        let groups = by_agents.into_iter().map(|(by, rows)| Group {
            by: by.iter().filter_map(&named).collect(),
            rows,
        });
        ToReview {
            groups: groups.collect(),
        }
    }
}

/// From the first line of the first hunk to the last line of the last. A hunk with no new lines counts as the line that
/// its old lines stood above.
fn from_first_to_last(hunks: &[Hunk]) -> (usize, usize) {
    let first = hunks.first().map_or(1, |hunk| hunk.first_line);
    let last = hunks.last().map_or(first, last_line);
    (first, last)
}

fn last_line(hunk: &Hunk) -> usize {
    hunk.first_line + hunk.new.len().saturating_sub(1)
}
