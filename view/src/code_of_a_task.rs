//! The code that a task is given for: where it is while the instruction is typed, and what the prompt says of it.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireBlock, WireDefinition, WireEdit};

use crate::columns::cut_in_the_middle;
use crate::question::{file_name_text, lines_text};
use crate::selections::following::{TextAtThePlace, byte_after};
use crate::selections::through_the_list::ThroughTheList;

/// The most columns that the prompt has of the name of a definition, as the instruction stands behind it.
const MOST_OF_A_NAME: usize = 40;

/// The code of a task, in one block: a cursor or a selection, and the definition it is in, once the core has said which
/// that is.
///
/// It stays on its text while others change that. The code is gone once nothing is left of it but blanks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodeOfATask {
    pub(crate) block: u64,
    /// What is selected. It is empty for a cursor.
    pub(crate) bytes: Range<usize>,
    definition: InADefinition,
}

/// What an instruction for an agent is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AboutWhat {
    ThisCode(CodeOfATask),
    /// Its code went while the instruction was typed.
    CodeThatIsGone,
    /// The start page was shown when the prompt opened. It stays about no code when a block comes meanwhile.
    NoCode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum InADefinition {
    /// The core has said nothing yet of the text there is now.
    ToBeAsked,
    /// There is none that holds all of the code, or the core does not say.
    OfNone,
    Of(Definition),
}

/// A definition as the core named it. The name is for the text that the core was asked about, and for no other.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Definition {
    /// `fn now`.
    name: String,
    /// Its lines, as far as the block has them.
    bytes: Range<usize>,
    /// The text of these lines. `None` where the block does not have them all, so that nobody can see here whether the
    /// definition is still the same.
    text: Option<String>,
}

impl CodeOfATask {
    /// The code at `bytes` of `block`. Where only blanks are selected it is a cursor at the first of them.
    pub(crate) fn of(block: &WireBlock, bytes: Range<usize>) -> CodeOfATask {
        let start = bytes.start;
        CodeOfATask {
            block: block.number,
            bytes: with_text(bytes, &block.text).unwrap_or(start..start),
            definition: InADefinition::ToBeAsked,
        }
    }

    // --- Its definition ---

    /// Whether the core is to be asked which definition it is in.
    pub(crate) fn is_to_be_asked_about(&self) -> bool {
        self.definition == InADefinition::ToBeAsked
    }

    /// The same once the core has said which definition is at its first byte, if one is. One that does not hold all the
    /// selected lines is not named.
    pub(crate) fn in_the_definition(
        self,
        found: Option<&WireDefinition>,
        block: &WireBlock,
    ) -> CodeOfATask {
        let (first, last) = self.lines(block);
        let holds_it = |found: &&WireDefinition| found.lines.0 <= first && last <= found.lines.1;
        let definition = found.filter(holds_it);
        CodeOfATask {
            definition: definition.map_or(InADefinition::OfNone, |found| {
                InADefinition::Of(Definition::of(found, block))
            }),
            ..self
        }
    }

    // --- What is said of it ---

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
            InADefinition::Of(definition) if self.bytes.is_empty() => definition.name.clone(),
            InADefinition::Of(definition) => format!("{lines} of {}", definition.name),
            InADefinition::ToBeAsked | InADefinition::OfNone => {
                format!("{lines} of {}", file_name_text(&block.file))
            }
        }
    }

    // --- Where it is after a change ---

    /// The same after `edits` to its block, which has `text` now. `None` when it is gone.
    pub(crate) fn after(self, edits: &[WireEdit], text: &str) -> Option<CodeOfATask> {
        let bytes = followed(self.bytes, edits, text)?;
        let its_bytes = match self.definition.bytes() {
            Some(its_bytes) => Some(followed(its_bytes, edits, text)?),
            None => None,
        };
        Some(CodeOfATask {
            definition: self.definition.moved_to(its_bytes, text, &bytes),
            bytes,
            ..self
        })
    }

    /// The same once the blocks are others: `after` in the place of `before`. It goes along where its text is known to
    /// be, and otherwise stays in its block, whose text has changed. `None` when it is gone.
    pub(crate) fn carried(self, before: &[WireBlock], after: &[WireBlock]) -> Option<CodeOfATask> {
        let along = self.on_the_same_text(before, after);
        along.or_else(|| {
            let was = numbered(self.block, before)?;
            let is = numbered(self.block, after)?;
            let edit = edit_between(&was.text, &is.text);
            (was.file == is.file).then_some(())?;
            self.after(&[edit], &is.text)
        })
    }

    /// The same where the blocks `after` are those of another connection. Another core may give block 1 to other code, so
    /// it is gone but where all the text of its block is there, in the same file.
    pub(crate) fn carried_to_another_core(
        self,
        before: &[WireBlock],
        after: &[WireBlock],
    ) -> Option<CodeOfATask> {
        let was = numbered(self.block, before)?;
        let through = ThroughTheList::of(before, after);
        let (block, _) = through.in_one_block(self.block, &(0..was.text.len()))?;
        (numbered(block, after)?.file == was.file).then_some(())?;
        self.on_the_same_text(before, after)
    }

    /// `None` where its text is not known to be the same. In its own block that is asked of its definition too: a cursor
    /// has no text, and may be where the definition was taken out.
    fn on_the_same_text(&self, before: &[WireBlock], after: &[WireBlock]) -> Option<CodeOfATask> {
        let through = ThroughTheList::of(before, after);
        let (block, bytes) = through.in_one_block(self.block, &self.bytes)?;
        let its_bytes = self.definition.bytes();
        let was_named = its_bytes.is_some();
        let its_bytes = its_bytes
            .and_then(|bytes| through.in_one_block(self.block, &bytes))
            .and_then(|(its_block, bytes)| (its_block == block).then_some(bytes));
        let is_known = block != self.block || its_bytes.is_some() || !was_named;
        is_known.then_some(())?;
        let text = &numbered(block, after)?.text;
        Some(CodeOfATask {
            block,
            definition: self.definition.clone().moved_to(its_bytes, text, &bytes),
            bytes,
        })
    }
}

impl InADefinition {
    /// Where the definition was, if the core has named one.
    fn bytes(&self) -> Option<Range<usize>> {
        match self {
            InADefinition::Of(definition) => Some(definition.bytes.clone()),
            InADefinition::ToBeAsked | InADefinition::OfNone => None,
        }
    }

    /// The same after a change: the definition is at `bytes` of `text` now, if that is known, and the code of the task at
    /// `code`. It stays while it has the text that the core was asked about, with the code in it.
    fn moved_to(
        self,
        bytes: Option<Range<usize>>,
        text: &str,
        code: &Range<usize>,
    ) -> InADefinition {
        match (self, bytes) {
            (InADefinition::Of(definition), Some(bytes))
                if definition.is_still_at(&bytes, text, code) =>
            {
                InADefinition::Of(Definition {
                    bytes,
                    ..definition
                })
            }
            _ => InADefinition::ToBeAsked,
        }
    }
}

impl Definition {
    fn of(found: &WireDefinition, block: &WireBlock) -> Definition {
        let name = cut_in_the_middle(&found.name, MOST_OF_A_NAME);
        let bytes = bytes_of_the_lines(found.lines, block);
        let is_all_there = block.lines.0 <= found.lines.0 && found.lines.1 <= block.lines.1;
        let text = block.text.get(bytes.clone()).filter(|_| is_all_there);
        Definition {
            name: format!("{} {name}", found.word),
            text: text.map(str::to_string),
            bytes,
        }
    }

    fn is_still_at(&self, bytes: &Range<usize>, text: &str, code: &Range<usize>) -> bool {
        let holds_the_code = bytes.start <= code.start && code.end <= bytes.end;
        let is_before_its_end = code.start < bytes.end;
        let there = text.get(bytes.clone());
        holds_the_code && is_before_its_end && there.is_some() && there == self.text.as_deref()
    }
}

/// The block of this `number` among `blocks`.
fn numbered(number: u64, blocks: &[WireBlock]) -> Option<&WireBlock> {
    blocks.iter().find(|block| block.number == number)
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
