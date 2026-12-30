//! The edits of one action, which go to the core in one request, and where they leave the heads.

use std::collections::BTreeMap;
use std::ops::Range;

use sorcerer_ide::protocol::messages::{
    WireBlock, WireBlockChange, WireBlockEdit, WireEdit, WireMade,
};

use crate::actions::in_the_file::InTheFile;
use crate::actions::last_line::{LastLine, landing_on};
use crate::actions::lists_in_flight::{ListInFlight, landed};
use crate::actions::over_blocks::OverBlocks;
use crate::register::Register;
use crate::selections::following::{TextAtThePlace, byte_after, position_after};
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection, WantedColumn};
use crate::selections::text::DocumentText;
use crate::selections::through_the_list::{ThroughTheList, where_the_file_goes_on};

/// The most bytes that the edits of one action put in, 2 MiB. The core reads no request of over 16 MiB, and a
/// byte takes up to six in one, so that a paste of this length always fits.
pub(crate) const LONGEST_TEXT: usize = 2 * 1024 * 1024;

/// The edits of one action, and where each selection is left once they are made.
///
/// `(` typed after `time` in version A of `fixed_clock.rs` is one edit, `(` at 1037..1037, and one
/// landing, at 1037. The core's reply takes that landing to 1038.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedEdits {
    /// None of them overlaps or touches another. Empty when there is nothing to do.
    pub edits: Vec<WireBlockEdit>,
    /// One for each selection, in their order.
    pub landings: Vec<Landing>,
    /// What goes on the clipboard once the core has made the edits: for a `paste after`, what was selected.
    /// `None` leaves the clipboard alone, as for a delete, which has put its text there already.
    pub copied: Option<Register>,
}

/// Where a selection is after an edit, empty but for one that keeps an `anchor`: `at`, a place in the text before
/// it, followed through the reply with text at it going before it, then `back` bytes to the left, then `then`.
///
/// For text that takes the place of a stretch, `at` is where the stretch starts: the head is then
/// after the text. With 1 `back` it is on the last character of a text that ends in ASCII.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    pub at: Position,
    pub back: usize,
    pub then: OnItsLine,
    /// Given by `enter` at the end of `  a`, and by `backspace` after it, which leaves one blank of the two.
    pub indent: Indent,
    /// The other end of a selection that stays on its text, as after a shift of its lines. It is a place in the
    /// text before the edit, as `at` is. `None` leaves the selection empty.
    pub anchor: Option<Position>,
}

/// What a head does last, on the line it has come to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnItsLine {
    Stays,
    GoesToTheFirstNonBlank,
    /// To this column, or to the line's end where that is nearer.
    GoesToTheColumn(WantedColumn),
}

/// Whether an edit gives the line of its head the blanks before the head, for a person to type after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Given,
    NotGiven,
}

impl Indent {
    /// That of an edit that puts `count` blanks there: with none, nothing is given.
    pub(crate) fn of(count: usize) -> Indent {
        if count > 0 {
            Indent::Given
        } else {
            Indent::NotGiven
        }
    }
}

/// `text` in place of the bytes `bytes` of the text of block `block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub block: u64,
    pub bytes: Range<usize>,
    pub text: String,
    pub made_of: MadeOf,
}

/// What a stretch that is replaced is made of. Where characters go, the line they were on stays, though
/// it may have nothing on it. Where whole lines go, no line is left of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MadeOf {
    /// Characters that go, and the line stays for others that a person types next.
    Characters,
    /// Characters that go for good. Where they have the last line end of a block, their line goes too:
    /// the text goes on in the block below.
    DeletedCharacters,
    WholeLines,
    /// Any text, that a new line takes the place of: a line end and the indent after it.
    ANewLine,
    /// Any text, that typed or pasted text takes the place of. That is all there is to put in: it has what the
    /// block's last line needs already.
    TextPutIn,
    /// Any text up to the end of a block, where the line that is left goes on in the block below.
    GoesOnBelow,
}

impl PlannedEdits {
    /// The edits that do what `replaced` says, in the text of `blocks`, which is the view's copy. Each
    /// names the version and the last change that the copy has of its block.
    ///
    /// The core refuses edits that overlap, so those that overlap or touch are made one: `x` for
    /// 1..3 and `y` for 3..5 is `xy` for 1..5. The landings at both are then after `xy`. What takes
    /// nothing out and puts nothing in is left out.
    ///
    /// What is `replaced`, and how far a landing goes back, are meant in the `text` as it is drawn. They are
    /// turned into edits of the file here and nowhere else, with what the blocks hide: see [`InTheFile`].
    ///
    /// Every edit the view makes is planned here, so this is where a block keeps a last line to type on:
    /// see [`LastLine`]. A landing there is before the line end that the line gets.
    pub fn of(
        replaced: Vec<Replaced>,
        landings: Vec<Landing>,
        text: &DocumentText,
        blocks: &[WireBlock],
    ) -> PlannedEdits {
        let in_the_file: Vec<InTheFile> = OverBlocks::of_all(joined(replaced), blocks)
            .into_iter()
            .filter_map(|over| InTheFile::of(over, text, blocks))
            .collect();
        let landings: Vec<Landing> = landings
            .into_iter()
            .map(|landing| {
                let edit = in_the_file.iter().find(|edit| edit.has(&landing));
                edit.map_or(landing, |edit| edit.landing(landing))
            })
            .collect();
        let parts = in_the_file.into_iter().flat_map(|edit| edit.replaced);
        PlannedEdits::with_the_last_lines(joined(parts.collect()), landings, blocks)
    }

    /// The edits `apart` of the file, none of which overlaps or touches another, and with them what the last
    /// line of each of `blocks` needs.
    fn with_the_last_lines(
        apart: Vec<Replaced>,
        landings: Vec<Landing>,
        blocks: &[WireBlock],
    ) -> PlannedEdits {
        let last_lines = LastLine::of_each(blocks, &apart);
        let landings = landings
            .into_iter()
            .map(|landing| landing_on(&last_lines, landing))
            .collect();
        let with_the_last_lines = apart
            .into_iter()
            .chain(last_lines.into_iter().map(|last_line| last_line.replaced));
        let edits = joined(with_the_last_lines.collect())
            .into_iter()
            .filter_map(|replaced| replaced.edit_in(blocks))
            .collect();
        PlannedEdits {
            edits,
            landings,
            copied: None,
        }
    }

    /// Whether the core cannot be sent the edits: they put in more than [`LONGEST_TEXT`] together.
    pub(crate) fn are_too_long(&self) -> bool {
        let lengths = self.edits.iter().map(|edit| edit.text.len());
        lengths.sum::<usize>() > LONGEST_TEXT
    }

    /// The same edits, with `copied` to go on the clipboard once they are made.
    pub(crate) fn copying(self, copied: Option<Register>) -> PlannedEdits {
        PlannedEdits { copied, ..self }
    }

    /// The landings once the core has made the edits, in the change that `own` numbers for each block (see
    /// `DocumentCopy::own_changes`), `changes` being all that
    /// happened since the text they were measured in: each `at` is then a place in the text now. `lists` are
    /// those that were taken meanwhile (see [`landed`]).
    ///
    /// Text that others put exactly at a landing before the edit goes before it, as the core puts what
    /// is typed there after it. What they put there later goes after it.
    pub(crate) fn landings_after(
        &self,
        own: &BTreeMap<u64, u64>,
        changes: &[WireBlockChange],
        lists: &[ListInFlight],
    ) -> Vec<Landing> {
        let landings = self.landings.iter();
        landings
            .filter_map(|landing| {
                landing.with_each_end(|end| {
                    landed(end, own.get(&end.at.block).copied(), changes, lists)
                })
            })
            .collect()
    }

    /// The landings where a list is missing, so that `changes` are of blocks that nobody knows the places in: each
    /// is behind a text that a change of `made` put in, where that says it is. An `x` that went to byte 1 of the
    /// new block 2 has its landing at byte 2 there.
    ///
    /// The landings and the texts are paired by their order. That holds for the one edit of one selection, which is
    /// all there is yet; edits that the core joins or divides would need more.
    pub(crate) fn landings_behind_their_texts(
        &self,
        made: &[WireMade],
        changes: &[WireBlockChange],
    ) -> Vec<Landing> {
        let is_own =
            |change: &WireBlockChange| made.iter().any(|made| made.number == change.number);
        let ends = (0..changes.len())
            .filter(|index| is_own(&changes[*index]))
            .flat_map(|index| ends_of_the_texts(&changes[index], &changes[index + 1..]));
        let landings = self.landings.iter().zip(ends);
        landings
            .map(|(landing, at)| Landing {
                at,
                anchor: None,
                ..*landing
            })
            .collect()
    }
}

/// Where each text that `change` put in ends, once the changes `later` have been made too.
fn ends_of_the_texts(change: &WireBlockChange, later: &[WireBlockChange]) -> Vec<Position> {
    let end_of = |(index, edit): (usize, &WireEdit)| {
        let end = edit.range.0 + edit.text.len();
        let later_edits = &change.edits[index + 1..];
        let at = Position {
            block: change.block,
            byte: byte_after(end, later_edits, TextAtThePlace::GoesAfterIt),
        };
        position_after(at, later, TextAtThePlace::GoesAfterIt)
    };
    change.edits.iter().enumerate().map(end_of).collect()
}

/// The place `at` after `changes`, of which the one numbered `own` made the view's own edit in its file. Text
/// that others put exactly at it later goes after it, and any other text there before it.
pub(crate) fn place_after(at: Position, own: Option<u64>, changes: &[WireBlockChange]) -> Position {
    changes.iter().fold(at, |at, change| {
        position_after(at, std::slice::from_ref(change), at_a_landing(change, own))
    })
}

/// On which side of a landing `change` puts its text.
fn at_a_landing(change: &WireBlockChange, own: Option<u64>) -> TextAtThePlace {
    if own.is_some_and(|own| change.number <= own) {
        TextAtThePlace::GoesBeforeIt
    } else {
        TextAtThePlace::GoesAfterIt
    }
}

/// Where the cursor goes after an undo or a redo that brought `changes`, those the view did not have, in
/// the text they leave: the topmost place that a person's edit of them starts at, `blocks` being those of the
/// document as it is now. `None` when no person changed any text of a block.
///
/// An undo takes `now` typed at 1033 out letter by letter, the `w` at 1035 first. The two letters before
/// it then go too, and the cursor is at 1033.
///
/// Every edit counts and not the first alone. That one may have been made in a line that a later one pushes down, or
/// in a block that was divided off below the others: the topmost place is the same whatever the order was.
pub(crate) fn landing_of_a_turn(
    changes: &[WireBlockChange],
    blocks: &[WireBlock],
) -> Option<Landing> {
    let starts = (0..changes.len())
        .filter(|index| changes[*index].author == "person")
        .flat_map(|index| starts_of_the_edits(&changes[index], &changes[index + 1..]));
    let in_the_document = |at: &Position| {
        let block = blocks.iter().position(|block| block.number == at.block);
        (block.unwrap_or(blocks.len()), at.byte)
    };
    let topmost = starts.min_by_key(in_the_document)?;
    Some(Landing::at(where_the_file_goes_on(topmost, blocks)))
}

/// Where each edit of `change` starts, once the changes `later` have been made too. Text that comes there after it
/// goes after the place.
fn starts_of_the_edits(change: &WireBlockChange, later: &[WireBlockChange]) -> Vec<Position> {
    let start_of = |(index, edit): (usize, &WireEdit)| {
        let later_edits = &change.edits[index + 1..];
        let at = Position {
            block: change.block,
            byte: byte_after(edit.range.0, later_edits, TextAtThePlace::GoesAfterIt),
        };
        position_after(at, later, TextAtThePlace::GoesAfterIt)
    };
    change.edits.iter().enumerate().map(start_of).collect()
}

impl Landing {
    /// A landing at `at` and nowhere else.
    pub fn at(at: Position) -> Landing {
        Landing {
            at,
            back: 0,
            then: OnItsLine::Stays,
            indent: Indent::NotGiven,
            anchor: None,
        }
    }

    /// One that leaves `selection` as it is, on the text it was on.
    pub(crate) fn on_the_text_of(selection: &Selection) -> Landing {
        Landing {
            anchor: Some(selection.anchor()),
            ..Landing::at(selection.head())
        }
    }

    /// The same with its place where `through` has it, now that the blocks are others. `None` where no block
    /// shows a text. It is one that has gone past the text of its edit, so it goes `back` first: a paste of
    /// three lines may be cut by a division, and the first of them is then in another block than the end.
    pub(crate) fn carried(self, through: &ThroughTheList) -> Option<Landing> {
        let at = through.place(self.back_from(self.at))?;
        Some(Landing {
            at,
            back: 0,
            ..self
        })
    }

    /// The same once the core has made its edit, with each end followed by itself, as `landed` has it: the two
    /// may be in blocks of different files. An anchor that is nowhere any more leaves the selection empty.
    fn with_each_end(self, landed: impl Fn(Landing) -> Option<Landing>) -> Option<Landing> {
        let anchor = self.anchor.and_then(|anchor| landed(Landing::at(anchor)));
        Some(Landing {
            anchor: anchor.map(|anchor| anchor.at),
            ..landed(self)?
        })
    }

    /// `at`, and from there as many bytes to the left as `back` says.
    fn back_from(&self, at: Position) -> Position {
        Position {
            byte: at.byte.saturating_sub(self.back),
            ..at
        }
    }

    /// As `carried`, for one whose edit is not in the text yet: there is nothing to go back over.
    pub(crate) fn carried_before_its_edit(self, through: &ThroughTheList) -> Option<Landing> {
        let at = through.place(self.at)?;
        Some(Landing { at, ..self })
    }

    /// The same once `changes` have happened, of which the one numbered `own` made its edit.
    pub(crate) fn followed(self, own: Option<u64>, changes: &[WireBlockChange]) -> Landing {
        Landing {
            at: place_after(self.at, own, changes),
            ..self
        }
    }

    /// The selection it leaves in `text`, the text after the edit, `at` and `anchor` being places in it.
    pub(crate) fn selection_in(&self, text: &DocumentText) -> Selection {
        let there = Position {
            byte: self.at.byte.saturating_sub(self.back),
            ..self.at
        };
        let head = text.line_at(there).map_or(there, |line| match self.then {
            OnItsLine::Stays => there,
            OnItsLine::GoesToTheFirstNonBlank => line.at(line.first_non_blank()),
            OnItsLine::GoesToTheColumn(wanted) => text
                .number_of_line_at(there)
                .and_then(|number| wanted.on_line(number, text))
                .unwrap_or(there),
        });
        let cursor = Selection::empty_at(head).not_past_its_line_end(text);
        self.anchor.map_or(cursor, |anchor| {
            Selection::empty_at(anchor).with_head(cursor.head(), None)
        })
    }
}

/// `replaced` in the order of their places, those that overlap or touch made one.
fn joined(mut replaced: Vec<Replaced>) -> Vec<Replaced> {
    replaced.retain(|one| !one.bytes.is_empty() || !one.text.is_empty());
    replaced.sort_by_key(|one| (one.block, one.bytes.start, one.bytes.end));
    replaced.into_iter().fold(Vec::new(), |mut apart, next| {
        match apart.last_mut() {
            Some(last) if last.reaches(&next) => last.take_in(next),
            _ => apart.push(next),
        }
        apart
    })
}

impl Replaced {
    /// Nothing in place of `count` bytes from `start` on, which takes them out: for 1033 and 4 it
    /// is nothing for 1033..1037.
    pub(crate) fn by_nothing(start: Position, count: usize) -> Replaced {
        Replaced {
            block: start.block,
            bytes: start.byte..start.byte + count,
            text: String::new(),
            made_of: MadeOf::Characters,
        }
    }

    /// `put_in` in place of what is `covered` in `text`: all of it goes in the first block, and nothing in place of
    /// what is covered in those below. With nothing to put in, a line stays to type on.
    pub(crate) fn by_text(put_in: String, covered: &Covered, text: &DocumentText) -> Vec<Replaced> {
        let first = Replaced {
            made_of: if put_in.is_empty() {
                MadeOf::Characters
            } else {
                MadeOf::TextPutIn
            },
            text: put_in,
            ..Replaced::by_nothing(covered.start, covered.in_its_first_block(text).len())
        };
        let pieces = text.pieces_between(covered.start, covered.end).into_iter();
        let below = pieces.filter(|piece| piece.at.block != covered.start.block);
        let taken_out = below.map(|piece| {
            if covered.whole_lines {
                Replaced::lines_by_nothing(piece.at, piece.text.len())
            } else {
                Replaced::by_nothing(piece.at, piece.text.len())
            }
        });
        std::iter::once(first).chain(taken_out).collect()
    }

    /// As `by_nothing`, for `count` bytes that are whole lines: no line is to be left where they were.
    pub(crate) fn lines_by_nothing(start: Position, count: usize) -> Replaced {
        Replaced {
            made_of: MadeOf::WholeLines,
            ..Replaced::by_nothing(start, count)
        }
    }

    /// Whether `next`, which starts no earlier, overlaps or touches this.
    fn reaches(&self, next: &Replaced) -> bool {
        self.block == next.block && next.bytes.start <= self.bytes.end
    }

    /// Makes this and `next` one. What is left at its end is as the one that ends last says. Where both
    /// end at one place, whole lines leave no line, whatever goes from inside them.
    fn take_in(&mut self, next: Replaced) {
        let ends_later = next.bytes.end > self.bytes.end;
        let ends_there_too = next.bytes.end == self.bytes.end;
        if ends_later || (ends_there_too && next.made_of == MadeOf::WholeLines) {
            self.made_of = next.made_of;
        }
        self.bytes.end = self.bytes.end.max(next.bytes.end);
        self.text.push_str(&next.text);
    }

    /// The edit as the core takes it, or `None` when its block is not among `blocks`.
    fn edit_in(self, blocks: &[WireBlock]) -> Option<WireBlockEdit> {
        let block = blocks.iter().find(|block| block.number == self.block)?;
        Some(WireBlockEdit {
            block: self.block,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            range: (self.bytes.start, self.bytes.end),
            text: self.text,
        })
    }
}
