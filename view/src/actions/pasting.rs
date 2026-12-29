//! The edits of `paste`: the register's text beside each cursor, or in place of what is selected.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::Place;
use crate::actions::edits::{Landing, MadeOf, OnItsLine, PlannedEdits, Replaced};
use crate::actions::last_line::line_end_of;
use crate::actions::operators::Taken;
use crate::keys::mapping::Covers;
use crate::register::{Register, RegisterKind};
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::text::DocumentText;
use crate::view::View;

/// The most bytes that one paste puts in, 2 MiB. The core reads no request of over 16 MiB, and a byte
/// takes up to six in one, so that a paste of this length always fits.
const LONGEST_PASTE: usize = 2 * 1024 * 1024;

/// What is pasted, and where: the text of `register`, `count` times, at each of the `selections`, which
/// cover text as `covers` says, in the `text` of `blocks`.
pub(crate) struct Pasting<'a> {
    register: &'a Register,
    count: usize,
    place: Place,
    selections: &'a [Selection],
    covers: Covers,
    text: DocumentText<'a>,
    blocks: &'a [WireBlock],
}

/// The text that one selection gets, and where the head is in it.
struct Pasted {
    text: String,
    /// How far into the text the head goes.
    head: usize,
    then: OnItsLine,
}

impl Pasting<'_> {
    /// At the selections of `view`, as they and its text are now.
    pub(crate) fn in_view<'a>(
        view: &'a View,
        register: &'a Register,
        count: usize,
        place: Place,
    ) -> Pasting<'a> {
        Pasting {
            register,
            count,
            place,
            selections: view.selections(),
            covers: view.settings_in_force().selection,
            text: view.text(),
            blocks: view.blocks(),
        }
    }

    /// What each selection covers, whose place the text takes: nothing for a cursor.
    pub(crate) fn covered(&self) -> Vec<Covered> {
        self.selections
            .iter()
            .map(|selection| self.covered_by(selection))
            .collect()
    }

    /// The edits, and the head on what is pasted. `None` when that is over 2 MiB.
    ///
    /// With the head on the `a` of `ab`, `x` pasted after it is `x` at 1, and the head goes to 1, the last
    /// character pasted. The line `x\n` pasted there is `x\n` below the line, and the head goes to the
    /// first character of the first line pasted that is no blank.
    pub(crate) fn planned(&self) -> Option<PlannedEdits> {
        let registers: Vec<Register> = self
            .selections
            .iter()
            .map(|selection| self.register_for(selection))
            .collect();
        self.are_short_enough(&registers).then(|| {
            let (replaced, landings): (Vec<Vec<Replaced>>, Vec<Landing>) = self
                .selections
                .iter()
                .zip(&registers)
                .filter_map(|(selection, register)| self.pasted_at(selection, register))
                .unzip();
            PlannedEdits::of(replaced.concat(), landings, &self.text, self.blocks)
        })
    }

    /// The register with the line ends of the line that it is pasted at, or of the line above in the block
    /// where that line has none. Where there is no line end at all it is as it was copied.
    fn register_for(&self, selection: &Selection) -> Register {
        let start = self.covered_by(selection).start;
        match self.text.line_end_known_at(start) {
            Some(line_end) => self.register.with_line_ends(line_end),
            None => self.register.clone(),
        }
    }

    /// Whether the `registers` to put in, one for each selection, each as often as the count says and
    /// with a line end more for each time, are at most [`LONGEST_PASTE`], with the blanks that are hidden where
    /// they go. The count can be any number.
    fn are_short_enough(&self, registers: &[Register]) -> bool {
        let mut each = self.selections.iter().zip(registers);
        let length = each.try_fold(0_usize, |above, (selection, register)| {
            let hidden = self.hidden_with(register, selection.head());
            (register.text.len() + "\r\n".len() + hidden)
                .checked_mul(self.count)?
                .checked_add(above)
        });
        length.is_some_and(|length| length <= LONGEST_PASTE)
    }

    /// How many hidden blanks go with the text of `register`, pasted once at `head`, at most: those of the
    /// block for each line, and for one more that a line end begins.
    fn hidden_with(&self, register: &Register, head: Position) -> usize {
        let hidden = self.text.hidden_in(head.block);
        let line_ends = register.text.matches('\n').count();
        hidden.map_or(0, |hidden| hidden.as_str().len() * (line_ends + 1))
    }

    fn pasted_at(
        &self,
        selection: &Selection,
        register: &Register,
    ) -> Option<(Vec<Replaced>, Landing)> {
        let is_a_cursor = selection.is_empty() && self.covers == Covers::Between;
        if is_a_cursor {
            self.beside(selection.head(), register)
        } else {
            Some(self.over(&self.covered_by(selection), register))
        }
    }

    fn covered_by(&self, selection: &Selection) -> Covered {
        Taken::selected(selection, self.covers, &self.text).covered
    }

    /// The text after or before the character at `head`, or below or above its line.
    fn beside(&self, head: Position, register: &Register) -> Option<(Vec<Replaced>, Landing)> {
        let line = self.text.line_at(head)?;
        let has_a_line_end = line.past_the_line_end() > line.end();
        let repeated = register.text.repeat(self.count);
        let (byte, pasted) = match (register.kind, self.place) {
            (RegisterKind::Characters, Place::Before) => (head.byte, Pasted::characters(repeated)),
            (RegisterKind::Characters, Place::After) => {
                let past_it = line.forward(head.byte, 1).unwrap_or(head.byte);
                (past_it, Pasted::characters(repeated))
            }
            (RegisterKind::Lines, Place::Before) => (line.start(), Pasted::lines(repeated)),
            (RegisterKind::Lines, Place::After) if has_a_line_end => {
                (line.past_the_line_end(), Pasted::lines(repeated))
            }
            (RegisterKind::Lines, Place::After) => {
                let line_end = self.line_end_at(head, register);
                let below_it = Pasted::lines(repeated).after_a_line_end(line_end);
                (line.end(), below_it.without_the_last_line_end())
            }
        };
        let (replaced, landing) = pasted.in_place_of(line.at(byte), 0);
        Some((vec![replaced], landing))
    }

    /// The text in place of what is `covered`, and nothing in place of what that has in the blocks below
    /// the first. Lines in place of characters get a line of their own, and so do characters in place of
    /// whole lines. A last line that had no line end has none after it.
    fn over(&self, covered: &Covered, register: &Register) -> (Vec<Replaced>, Landing) {
        let pieces = self.text.pieces_between(covered.start, covered.end);
        let (there, below): (Vec<_>, Vec<_>) = pieces
            .into_iter()
            .partition(|piece| piece.at.block == covered.start.block);
        let taken = there.first().map_or("", |piece| piece.text);
        let pasted = self.pasted_over(covered, register);
        let pasted = if covered.whole_lines && line_end_of(taken).is_none() {
            pasted.without_the_last_line_end()
        } else {
            pasted
        };
        let (replaced, landing) = pasted.in_place_of(covered.start, taken.len());
        let taken_out = below.iter().map(|piece| {
            if covered.whole_lines {
                Replaced::lines_by_nothing(piece.at, piece.text.len())
            } else {
                Replaced::by_nothing(piece.at, piece.text.len())
            }
        });
        (
            std::iter::once(replaced).chain(taken_out).collect(),
            landing,
        )
    }

    fn pasted_over(&self, covered: &Covered, register: &Register) -> Pasted {
        let line_end = self.line_end_at(covered.start, register);
        let repeated = register.text.repeat(self.count);
        match (covered.whole_lines, register.kind) {
            (false, RegisterKind::Characters) => Pasted::characters(repeated),
            (false, RegisterKind::Lines) => Pasted::lines(repeated).after_a_line_end(line_end),
            (true, RegisterKind::Characters) => {
                Pasted::lines(format!("{}{line_end}", register.text).repeat(self.count))
            }
            (true, RegisterKind::Lines) => Pasted::lines(repeated),
        }
    }

    /// The line end for a line made at `position`: one like those there, or else like the register's.
    fn line_end_at(&self, position: Position, register: &Register) -> &'static str {
        self.text
            .line_end_known_at(position)
            .or_else(|| line_end_of(&register.text))
            .unwrap_or("\n")
    }
}

impl Pasted {
    /// `text` as characters. The head goes on the last of them, or where they are on more than
    /// one line on the first.
    fn characters(text: String) -> Pasted {
        let last = text.char_indices().next_back().map_or(0, |(at, _)| at);
        Pasted {
            head: if text.contains('\n') { 0 } else { last },
            text,
            then: OnItsLine::Stays,
        }
    }

    /// `text` as whole lines. The head goes on the first of them.
    fn lines(text: String) -> Pasted {
        Pasted {
            text,
            head: 0,
            then: OnItsLine::GoesToTheFirstNonBlank,
        }
    }

    /// The same after `line_end`, which ends the line it is put on.
    fn after_a_line_end(self, line_end: &str) -> Pasted {
        Pasted {
            text: format!("{line_end}{}", self.text),
            head: line_end.len() + self.head,
            ..self
        }
    }

    /// The same less its last line end, for the end of a text that has none: `\na\n` is `\na`. That of an
    /// empty line stays, as it is all there is of that line.
    fn without_the_last_line_end(self) -> Pasted {
        let line_end = line_end_of(&self.text).unwrap_or_default();
        let up_to_it = &self.text[..self.text.len() - line_end.len()];
        if up_to_it.is_empty() || up_to_it.ends_with('\n') {
            return self;
        }
        Pasted {
            text: up_to_it.to_string(),
            ..self
        }
    }

    /// The edit that puts the text in place of `count` bytes from `start` on, and the head on it.
    fn in_place_of(self, start: Position, count: usize) -> (Replaced, Landing) {
        let landing = Landing {
            back: self.text.len() - self.head,
            then: self.then,
            ..Landing::at(start)
        };
        let replaced = Replaced {
            text: self.text,
            made_of: MadeOf::PastedOver,
            ..Replaced::by_nothing(start, count)
        };
        (replaced, landing)
    }
}
