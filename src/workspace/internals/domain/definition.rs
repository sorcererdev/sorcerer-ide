//! Definitions: the nodes of a file that a person calls by a name, such as a function or a section, and which of
//! them is around a byte.

use crate::kernel::hash::Hash;
use crate::kernel::node_id::NodeId;
use std::ops::Range;

use super::deletion::{Deletion, unit_that_goes};
use super::line_facts::{DefinitionKind, LineFacts, NameStands};
use super::open_file::SettledFile;
use super::unit::Unit;

/// A definition of a file. In version A of `src/platform/adapters/fixed_clock.rs` the byte 1,030, in `self.time`,
/// is in the `fn` called `now`, on lines 35 to 37.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub node: NodeId,
    /// `now`, `Clock for FixedClock`, `[package]` or `Goal`.
    pub name: String,
    /// What it is, in a word: `fn`, `impl`, `table` or `section`.
    pub word: String,
    /// The first and last lines, counted from 1, of what goes when it is deleted: its doc comment, its attributes
    /// and the comment after it are on them, and the blank lines beside it are not.
    pub lines: (usize, usize),
    /// The hash of the text of those lines, which tells whether they are still what they were: a comment that is put
    /// above it later goes with it and leaves its `node` the same. `None` when it shares a line with other code, so
    /// that it cannot be deleted.
    pub lines_hash: Option<Hash>,
}

impl Definition {
    /// The smallest definition around `byte`, which lies in the text of `file`, or `None` when there is none.
    ///
    /// The lines of a definition are all its own, so the attribute above a method and the indent before it are the
    /// method's. A blank line between two methods is the `impl`'s. One that shares a line with other code, as `fn b`
    /// in `mod a { fn b() {} }` does, has its bytes alone.
    pub fn around(file: &SettledFile, byte: usize, facts: &LineFacts) -> Option<Definition> {
        let line = file.text().line_column(byte).ok()?.line;
        from_the_smallest(file, facts)
            .find(|placed| placed.holds(line, byte))
            .map(|placed| placed.definition())
    }

    /// For each pair of `lines`, a first and a last line of the text of `file`, the smallest definition that both
    /// are lines of, or `None` when there is none.
    ///
    /// In version A lines 36 to 36 are in `fn now`, and lines 30 to 32 in the `impl` around `at`: `at` ends on line
    /// 31. One that shares a line with other code holds the lines whose bytes are all its own.
    pub fn holding(
        file: &SettledFile,
        lines: &[(usize, usize)],
        facts: &LineFacts,
    ) -> Vec<Option<Definition>> {
        let placed: Vec<Placed> = from_the_smallest(file, facts).collect();
        let smallest_holding = |lines: &(usize, usize)| {
            let smallest = placed.iter().find(|placed| placed.holds_lines(*lines));
            smallest.map(Placed::definition)
        };
        lines.iter().map(smallest_holding).collect()
    }
}

/// The definitions of `file`, each before the one it is in: a node comes before those inside it.
fn from_the_smallest<'a>(
    file: &'a SettledFile,
    facts: &'a LineFacts,
) -> impl Iterator<Item = Placed<'a>> {
    let nodes = (0..file.tree().nodes().len() as u32).rev();
    nodes.filter_map(|node| Placed::of(file, node, facts))
}

/// A node that is a definition, and where it stands.
struct Placed<'a> {
    file: &'a SettledFile,
    node: u32,
    word: &'static str,
    name: String,
    /// Its lines with all that goes with it, or `None` when it shares one of them.
    unit: Option<Unit>,
}

impl<'a> Placed<'a> {
    /// The node at `node`, if it is of a kind that defines something and has a name.
    fn of(file: &'a SettledFile, node: u32, facts: &LineFacts) -> Option<Placed<'a>> {
        let kind = facts.definition_kind(file.tree().kind(node))?;
        Some(Placed {
            file,
            node,
            word: kind.word,
            name: name_of(file, node, kind)?,
            unit: unit_that_goes(file, node, facts).ok(),
        })
    }

    fn holds(&self, line: usize, byte: usize) -> bool {
        match &self.unit {
            Some(unit) => (unit.first_line..=unit.last_line).contains(&line),
            None => self.bytes().contains(&byte),
        }
    }

    fn holds_lines(&self, (first, last): (usize, usize)) -> bool {
        match &self.unit {
            Some(unit) => unit.first_line <= first && last <= unit.last_line,
            None => {
                let own = self.bytes();
                let starts = self.file.line_range(first).start;
                own.start <= starts && self.file.line_range(last).end <= own.end
            }
        }
    }

    fn bytes(&self) -> &Range<usize> {
        &self.file.tree().nodes()[self.node as usize].range
    }

    fn definition(&self) -> Definition {
        let file = self.file;
        let deletion = self.unit.as_ref().map(|unit| Deletion::of(file, unit));
        Definition {
            node: file.tree().id(self.node),
            name: self.name.clone(),
            word: self.word.to_string(),
            lines: deletion
                .as_ref()
                .map_or_else(|| file.lines(self.node), |deletion| deletion.lines),
            lines_hash: deletion.map(|deletion| deletion.lines_hash()),
        }
    }
}

/// The name of the definition at `node`, or `None` when it has none and so is no definition, as the text above the
/// first heading of a Markdown file.
pub(super) fn name_of(file: &SettledFile, node: u32, kind: &DefinitionKind) -> Option<String> {
    let first_of = |kinds: &[&str]| {
        children(file, node).find(|child| kinds.contains(&file.tree().kind(*child)))
    };
    match kind.name {
        NameStands::InAChild(kinds) => first_of(kinds).map(|child| file.node_text(child)),
        NameStands::BetweenChildren { after, before } => {
            let nodes = file.tree().nodes();
            let whole = &nodes[node as usize].range;
            let end = first_of(before).map_or(whole.end, |child| nodes[child as usize].range.start);
            let name = match first_of(&[after]) {
                Some(child) => file.slice(nodes[child as usize].range.end..end),
                None => after_the_word(kind.word, &file.slice(whole.start..end)),
            };
            Some(in_one_line(name.trim_end_matches(';')))
        }
        NameStands::InBrackets => Some(up_to_the_last_bracket(
            file,
            node,
            children(file, node).next()?,
        )),
        NameStands::InAHeading(heading) => children(file, node)
            .next()
            .filter(|child| file.tree().kind(*child) == heading)
            .map(|heading| without_its_marks(&file.node_text(heading))),
    }
}

/// The nodes directly inside the one at `node`, in order.
pub(super) fn children(file: &SettledFile, node: u32) -> impl Iterator<Item = u32> + '_ {
    let nodes = file.tree().nodes();
    let end = nodes[node as usize].end;
    let below_the_end = move |next: u32| (next < end).then_some(next);
    std::iter::successors(below_the_end(node + 1), move |child| {
        below_the_end(nodes[*child as usize].end)
    })
}

/// What follows `word` in `text`: ` Send for S ` in `unsafe impl Send for S `.
fn after_the_word(word: &str, text: &str) -> String {
    let after = text.split_once(word).map(|(_, after)| after);
    after.unwrap_or(text).to_string()
}

/// `text` with one space for each stretch of white space inside it, and none around it.
pub(super) fn in_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of the TOML table at `node` from its start through the brackets after its `key`: `[package]`.
fn up_to_the_last_bracket(file: &SettledFile, node: u32, key: u32) -> String {
    let nodes = file.tree().nodes();
    let (table, key) = (&nodes[node as usize].range, &nodes[key as usize].range);
    let after_the_key = file.slice(key.end..table.end);
    let is_a_bracket_or_blank = |character: char| matches!(character, ']' | ' ' | '\t');
    let rest = after_the_key.trim_start_matches(is_a_bracket_or_blank);
    let end = table.end - rest.len();
    file.slice(table.start..end).trim_end().to_string()
}

/// The words of a heading: `Goal` of `## Goal ##`.
fn without_its_marks(heading: &str) -> String {
    let words = heading.trim().trim_start_matches('#').trim();
    let without_the_last_marks = words.trim_end_matches('#');
    let marks_stand_alone =
        without_the_last_marks.is_empty() || without_the_last_marks.ends_with(char::is_whitespace);
    let words = if marks_stand_alone {
        without_the_last_marks
    } else {
        words
    };
    in_one_line(words)
}
