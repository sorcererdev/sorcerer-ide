//! A definition as a list has it: enough to find it by its name or by a line in it and to name its node, and nothing
//! more.

use std::iter;

use crate::kernel::node_id::NodeId;

use super::definition::{children, in_one_line, name_of};
use super::deletion::unit_that_goes;
use super::line_facts::{DefinitionKind, LineFacts, NamesThoseInside};
use super::open_file::SettledFile;

/// A definition of a file, to find it by. `now` in version A of `src/platform/adapters/fixed_clock.rs` is the `fn`
/// called `now` inside `FixedClock`.
///
/// It is not a [`Definition`](super::definition::Definition), which also has the hash of its lines: a repository may
/// have 200,000 of these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedDefinition {
    pub node: NodeId,
    /// `now`, `Clock for FixedClock`, `[package]` or `Goal`.
    pub name: String,
    /// The name of the nearest definition around it: `FixedClock` for a method, with the arguments of the type left out,
    /// and `tests` for a test. `None` for one that stands in the file itself, and always in Markdown and TOML.
    pub inside: Option<String>,
    /// What it is, in a word: `fn`, `impl`, `table` or `section`.
    pub word: String,
    /// The first and last lines of its block, counted from 1: its doc comment and its attributes are on them. `now` has
    /// the lines 35 to 37.
    pub lines: (usize, usize),
}

impl ListedDefinition {
    /// The definitions of `file` that have their lines to themselves, in the order of the file. Each can be added to a
    /// document. `mod a { fn b() {} }` gives `a` alone.
    pub fn all_of(file: &SettledFile, facts: &LineFacts) -> Vec<ListedDefinition> {
        let nodes = 0..file.tree().nodes().len() as u32;
        nodes
            .filter_map(|node| ListedDefinition::of(file, node, facts))
            .collect()
    }

    fn of(file: &SettledFile, node: u32, facts: &LineFacts) -> Option<ListedDefinition> {
        let kind = facts.definition_kind(file.tree().kind(node))?;
        let name = name_of(file, node, kind)?;
        let unit = unit_that_goes(file, node, facts).ok()?;
        Some(ListedDefinition {
            node: file.tree().id(node),
            name,
            inside: name_around(file, node, facts),
            word: kind.word.to_string(),
            lines: (unit.first_line, unit.last_line),
        })
    }
}

/// The name that the nearest definition around `node` gives to what is inside it.
fn name_around(file: &SettledFile, node: u32, facts: &LineFacts) -> Option<String> {
    let parent = |node: &u32| file.tree().nodes()[*node as usize].parent;
    iter::successors(parent(&node), parent).find_map(|around| {
        let kind = facts.definition_kind(file.tree().kind(around))?;
        name_for_those_inside(file, around, kind, facts)
    })
}

/// What a definition of `kind` at `node` gives to those inside it: `tests` for `mod tests`, and `List` for
/// `impl<T> Iterator for List<T>`.
fn name_for_those_inside(
    file: &SettledFile,
    node: u32,
    kind: &DefinitionKind,
    facts: &LineFacts,
) -> Option<String> {
    match kind.names_those_inside {
        NamesThoseInside::NotAtAll => None,
        NamesThoseInside::ByItsName => name_of(file, node, kind),
        NamesThoseInside::ByTheTypeBefore(ends) => {
            let kind_of = |child: &u32| file.tree().kind(*child);
            children(file, node)
                .take_while(|child| !ends.contains(&kind_of(child)))
                .filter(|child| !facts.is_leading_kind(kind_of(child)))
                .last()
                .map(|named| without_its_arguments(&in_one_line(&file.node_text(named))))
        }
    }
}

/// `List` for `List<T>`. A type that begins with a bracket, as `<T as Iterator>::Item`, stays whole.
fn without_its_arguments(named: &str) -> String {
    match named.split_once('<') {
        Some((before, _)) if !before.is_empty() => before.to_string(),
        _ => named.to_string(),
    }
}
