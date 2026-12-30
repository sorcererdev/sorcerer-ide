//! The code that a task is given for: where it is while the instruction is typed, and what the prompt says of it.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireBlock, WireDefinition, WireEdit};

use crate::question::{cut_in_the_middle, file_name_text, lines_text};
use crate::selections::following::{TextAtThePlace, byte_after};
use crate::selections::position::Position;
use crate::selections::through_the_list::ThroughTheList;

/// The most characters that the prompt has of the name of a definition, as the instruction stands behind it.
const MOST_OF_A_NAME: usize = 40;

/// The code of a task, in one block: a cursor or a selection, and the definition it is in, once the core has said which
/// that is.
///
/// Both stay on their text while others change it. The code is gone once nothing is left of it but blanks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodeOfATask {
    pub(crate) block: u64,
    /// What is selected. It is empty for a cursor.
    pub(crate) bytes: Range<usize>,
    definition: Option<Definition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Definition {
    /// `fn now`.
    name: String,
    /// Its lines, as far as the block has them.
    bytes: Range<usize>,
}

impl CodeOfATask {
    /// The code at `bytes` of `block`. Where only blanks are selected it is a cursor at the first of them.
    pub(crate) fn of(block: &WireBlock, bytes: Range<usize>) -> CodeOfATask {
        let start = bytes.start;
        CodeOfATask {
            block: block.number,
            bytes: with_text(bytes, &block.text).unwrap_or(start..start),
            definition: None,
        }
    }

    /// The same once the core has said which definition is at its first byte. One that does not hold all the selected
    /// lines is not named.
    pub(crate) fn in_the_definition(
        self,
        found: &WireDefinition,
        block: &WireBlock,
    ) -> CodeOfATask {
        let (first, last) = self.lines(block);
        let holds_it = found.lines.0 <= first && last <= found.lines.1;
        let name = cut_in_the_middle(&found.name, MOST_OF_A_NAME);
        let definition = Definition {
            name: format!("{} {name}", found.word),
            bytes: bytes_of_the_lines(found.lines, block),
        };
        CodeOfATask {
            definition: holds_it.then_some(definition),
            ..self
        }
    }

    /// The first and the last line of its file that it is on.
    fn lines(&self, block: &WireBlock) -> (usize, usize) {
        let line_ends_up_to = |byte: usize| {
            let before = block.text.get(..byte).unwrap_or(&block.text);
            before.matches('\n').count()
        };
        let first = block.lines.0 + line_ends_up_to(self.bytes.start);
        let selected = block.text.get(self.bytes.clone()).unwrap_or_default();
        let more = selected.strip_suffix('\n').unwrap_or(selected);
        (first, first + more.matches('\n').count())
    }

    /// What the prompt says that the task is for, `block` being the one it is in: `fn now`, `lines 36-37 of fn now` for
    /// a selection in it, and `line 3 of fixed_clock.rs` where no definition is known.
    pub(crate) fn text(&self, block: &WireBlock) -> String {
        let lines = lines_text(self.lines(block));
        match &self.definition {
            Some(definition) if self.bytes.is_empty() => definition.name.clone(),
            Some(definition) => format!("{lines} of {}", definition.name),
            None => format!("{lines} of {}", file_name_text(&block.file)),
        }
    }

    /// The same after `edits` to its block, which has `text` now. `None` when it is gone.
    pub(crate) fn after(self, edits: &[WireEdit], text: &str) -> Option<CodeOfATask> {
        let definition = match self.definition {
            Some(definition) => Some(Definition {
                bytes: followed(definition.bytes, edits, text)?,
                ..definition
            }),
            None => None,
        };
        Some(CodeOfATask {
            bytes: followed(self.bytes, edits, text)?,
            definition,
            ..self
        })
    }

    /// The same once the blocks are others: `after` in the place of `before`. It goes along where its text is known to
    /// be, and otherwise stays in its block, whose text has changed. `None` when it is gone.
    pub(crate) fn carried(self, before: &[WireBlock], after: &[WireBlock]) -> Option<CodeOfATask> {
        let along = self.on_the_same_text(&ThroughTheList::of(before, after));
        along.or_else(|| {
            let of_it = |blocks: &[WireBlock]| -> Option<WireBlock> {
                let mut blocks = blocks.iter();
                blocks.find(|block| block.number == self.block).cloned()
            };
            let (was, is) = (of_it(before)?, of_it(after)?);
            let edit = edit_between(&was.text, &is.text);
            (was.file == is.file).then_some(())?;
            self.after(&[edit], &is.text)
        })
    }

    fn on_the_same_text(&self, through: &ThroughTheList) -> Option<CodeOfATask> {
        let at = |byte| Position {
            block: self.block,
            byte,
        };
        let stretch = |bytes: &Range<usize>| {
            let (start, end) = through.stretch(at(bytes.start), at(bytes.end))?;
            (start.block == end.block).then_some((start.block, start.byte..end.byte))
        };
        let (block, bytes) = stretch(&self.bytes)?;
        let definition = match &self.definition {
            Some(definition) => {
                let (its_block, bytes) = stretch(&definition.bytes)?;
                (its_block == block).then_some(())?;
                let name = definition.name.clone();
                Some(Definition { name, bytes })
            }
            None => None,
        };
        Some(CodeOfATask {
            block,
            bytes,
            definition,
        })
    }
}

/// Where `bytes` are after `edits`, in the `text` there is now: what is left of them, or else what has come in their
/// place. `None` when neither is more than blanks. An empty stretch is a cursor, which always has a place.
fn followed(bytes: Range<usize>, edits: &[WireEdit], text: &str) -> Option<Range<usize>> {
    let place = |byte, at_it| byte_after(byte, edits, at_it);
    let from = place(bytes.start, TextAtThePlace::GoesAfterIt);
    if bytes.is_empty() {
        return Some(from..from);
    }
    let left = place(bytes.start, TextAtThePlace::GoesBeforeIt)
        ..place(bytes.end, TextAtThePlace::GoesAfterIt);
    let in_its_place = from..place(bytes.end, TextAtThePlace::GoesBeforeIt);
    with_text(left, text).or_else(|| with_text(in_its_place, text))
}

/// `bytes` where `text` has more than blanks there.
fn with_text(bytes: Range<usize>, text: &str) -> Option<Range<usize>> {
    let there = text.get(bytes.clone())?;
    (!there.trim().is_empty()).then_some(bytes)
}

/// The bytes of `lines` of the file, as far as `block` has them.
fn bytes_of_the_lines((first, last): (usize, usize), block: &WireBlock) -> Range<usize> {
    let start_of = |line: usize| {
        let above = line.saturating_sub(block.lines.0);
        let lines = block.text.split_inclusive('\n').take(above);
        lines.map(str::len).sum::<usize>()
    };
    start_of(first)..start_of(last + 1)
}

/// The one edit that makes `is` of `was`: all between what both begin with and what both end with.
fn edit_between(was: &str, is: &str) -> WireEdit {
    let same = |(one, other): &(char, char)| one == other;
    let length = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs.take_while(same).map(|(one, _)| one.len_utf8()).sum()
    };
    let start = length(&mut was.chars().zip(is.chars()));
    let ends = was[start..].chars().rev().zip(is[start..].chars().rev());
    let end = length(&mut ends.into_iter());
    WireEdit {
        range: (start, was.len() - end),
        text: is[start..is.len() - end].to_string(),
    }
}
