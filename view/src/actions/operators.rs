//! Operators: what one takes from a selection, the edits that take it out, and what is then on the
//! clipboard.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::{Object, OperatorName, Target};
use crate::actions::edits::{Indent, Landing, MadeOf, OnItsLine, PlannedEdits, Replaced};
use crate::keys::mapping::Covers;
use crate::register::{Register, RegisterKind};
use crate::selections::indentation::Indentation;
use crate::selections::objects::range_of;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::selection_set::SelectionSet;
use crate::selections::targets::{Ground, covered_to, goes_to_a_line_start};
use crate::selections::text::{DocumentText, Piece};

/// The text an operator takes from one selection, and where the cursor is afterwards.
///
/// From byte 1034 of version A of `fixed_clock.rs`, the object `inside_word` is 1033 to 1037 with
/// the cursor at 1033. The object `line` is 1020 to 1038 with the cursor at 1034, where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub covered: Covered,
    /// Where the cursor is after a copy. When the text is taken out it is where that text was.
    pub cursor: Position,
    /// Where the cursor goes on the line it is then on, when whole lines are taken out.
    pub once_lines_are_gone: OnItsLine,
}

impl Taken {
    /// What lies from the head of `from` to `target`, as the target reaches. The cursor is left at
    /// the head or at the target, whichever is nearer to the document's top. `None` when the target
    /// is not there. One that is where the head is gives no text: `line_end` on an empty line.
    pub fn up_to(target: &Target, from: &Selection, ground: &Ground) -> Option<Taken> {
        let (reached, covered) = covered_to(target, from, ground)?;
        let (cursor, later) = ground.text.in_order(from.head(), reached);
        let once_lines_are_gone = if goes_to_a_line_start(target, cursor, later, &ground.text) {
            OnItsLine::GoesToTheFirstNonBlank
        } else {
            in_the_column_of(from, &ground.text)
        };
        Some(Taken {
            covered,
            cursor,
            once_lines_are_gone,
        })
    }

    /// The `object` at the head of `from`. The cursor is left at its start, or for `line` where it
    /// was. An empty object gives no text, and the cursor goes into it all the same: from the `f` of
    /// `f()` it is left on the `)`. Where a word becomes whole lines the cursor is left at the word's
    /// start, not the line's. `None` when there is no such object.
    pub fn over(
        object: &Object,
        from: &Selection,
        count: Option<usize>,
        text: &DocumentText,
    ) -> Option<Taken> {
        let (head, times) = (from.head(), count.unwrap_or(1));
        let covered = range_of(object, head, times, text)?;
        let is_a_word = matches!(
            object,
            Object::InsideWordOrWholeLines | Object::InsideWordOrLinesLeftBlank
        );
        let cursor = match object {
            Object::Line => head,
            _ if is_a_word => range_of(&Object::InsideWord, head, 1, text)?.start,
            _ => text.not_before_the_edge(covered.start),
        };
        let ends_at_a_line_start =
            is_a_word && range_of(&Object::InsideWordOrWholeLines, head, times, text)?.whole_lines;
        Some(Taken {
            covered,
            cursor,
            once_lines_are_gone: if ends_at_a_line_start {
                OnItsLine::GoesToTheFirstNonBlank
            } else {
                in_the_column_of(from, text)
            },
        })
    }

    /// What `selection` covers as `covers` says.
    pub(crate) fn selected(selection: &Selection, covers: Covers, text: &DocumentText) -> Taken {
        let nothing = Covered {
            start: selection.head(),
            end: selection.head(),
            whole_lines: false,
        };
        Taken {
            covered: selection.covered(covers, text).unwrap_or(nothing),
            cursor: selection.head(),
            once_lines_are_gone: in_the_column_of(selection, text),
        }
    }
}

/// To the column that the head of `selection` wants, where whole lines are gone.
fn in_the_column_of(selection: &Selection, text: &DocumentText) -> OnItsLine {
    selection
        .column_wanted(text)
        .map_or(OnItsLine::Stays, OnItsLine::GoesToTheColumn)
}

/// What an operator takes from all the selections together, and the selections a copy leaves.
pub struct TakenFromAll {
    /// One for each selection, in their order.
    pub taken: Vec<Taken>,
    pub selections: SelectionSet,
}

impl TakenFromAll {
    /// What `taken` gives for each of `selections`. Each that gives something is then empty, where
    /// that leaves the cursor, and each that gives nothing stays as it is. `None` when no selection
    /// gives anything.
    pub fn by(
        selections: &SelectionSet,
        text: &DocumentText,
        taken: impl Fn(&Selection) -> Option<Taken>,
    ) -> Option<TakenFromAll> {
        let of_each: Vec<(&Selection, Option<Taken>)> = selections
            .as_slice()
            .iter()
            .map(|selection| (selection, taken(selection)))
            .collect();
        let is_found = of_each.iter().any(|(_, taken)| taken.is_some());
        is_found.then(|| TakenFromAll {
            taken: of_each
                .iter()
                .map(|(selection, taken)| {
                    taken.unwrap_or_else(|| Taken::selected(selection, Covers::Between, text))
                })
                .collect(),
            selections: of_each
                .iter()
                .map(|(selection, taken)| after_a_copy(selection, *taken))
                .collect(),
        })
    }
}

/// The selection that a copy of `taken` leaves of `selection`.
fn after_a_copy(selection: &Selection, taken: Option<Taken>) -> Selection {
    let moves_it = |taken: &Taken| !taken.covered.is_empty() || taken.cursor != selection.head();
    taken
        .filter(moves_it)
        .map_or(*selection, |taken| Selection::empty_at(taken.cursor))
}

/// What `operator` does to each of `taken` in the `text` of `blocks`: the edits, and where they leave
/// the heads. A copy makes no edit. What a shift does is in `shifting.rs`, and it makes none here.
///
/// For `delete` of line 2 of `a\nb\nc` it is nothing for the bytes 2..4, and for line 3, which has no
/// line end of its own, nothing for 3..5. For `change` of line 2 it is nothing for 2..3.
pub fn edits_of(
    operator: OperatorName,
    taken: &[Taken],
    text: &DocumentText,
    blocks: &[WireBlock],
) -> PlannedEdits {
    let (replaced, landings): (Vec<Vec<Replaced>>, Vec<Landing>) = taken
        .iter()
        .map(|one| match (operator, one.covered.whole_lines) {
            (OperatorName::Copy | OperatorName::Shift(_), _) => {
                (Vec::new(), Landing::at(one.cursor))
            }
            (OperatorName::Delete, false) => {
                characters_taken_out(&one.covered, MadeOf::DeletedCharacters, text)
            }
            (OperatorName::Delete, true) => lines_taken_out(one, text),
            (OperatorName::Change, false) => {
                characters_taken_out(&one.covered, MadeOf::Characters, text)
            }
            (OperatorName::Change, true) => lines_changed(&one.covered, text, blocks),
        })
        .unzip();
    PlannedEdits::of(replaced.concat(), landings, text, blocks)
}

/// Nothing in place of the characters of `covered`, which are `made_of` one kind or the other, and the
/// head where they were.
fn characters_taken_out(
    covered: &Covered,
    made_of: MadeOf,
    text: &DocumentText,
) -> (Vec<Replaced>, Landing) {
    let pieces = text.pieces_between(covered.start, covered.end);
    let replaced = pieces.iter().map(|piece| Replaced {
        made_of,
        ..Replaced::by_nothing(piece.at, piece.text.len())
    });
    (replaced.collect(), Landing::at(covered.start))
}

/// Nothing in place of whole lines, and the head on the line that takes their place, or on the last
/// line left above them.
fn lines_taken_out(taken: &Taken, text: &DocumentText) -> (Vec<Replaced>, Landing) {
    let pieces = text.pieces_between(taken.covered.start, taken.covered.end);
    let replaced = pieces
        .iter()
        .map(|piece| Replaced::lines_by_nothing(piece.at, piece.text.len()));
    let landing = Landing {
        then: taken.once_lines_are_gone,
        ..Landing::at(taken.covered.start)
    };
    (replaced.collect(), landing)
}

/// Nothing in place of what is in the whole lines of `covered`, but for the first one's indent and the
/// last one's line end. One line is left, and the head is after its indent. Lines in the blocks below
/// the first go whole.
fn lines_changed(
    covered: &Covered,
    text: &DocumentText,
    blocks: &[WireBlock],
) -> (Vec<Replaced>, Landing) {
    let Some(first_line) = text.line_at(covered.start) else {
        return (Vec::new(), Landing::at(covered.start));
    };
    let own_indent = first_line.into_drawn_indent();
    let new_indent = indent_of_what_is_changed(covered, text, blocks);
    // Blanks that are right already are left there, so that no edit is asked for.
    let (start, put_in) = match new_indent {
        Some(new_indent) if new_indent != own_indent => (first_line.edge(), new_indent),
        _ => (first_line.first_non_blank(), String::new()),
    };
    let start = first_line.at(start);
    let pieces = text.pieces_between(covered.start, covered.end);
    let replaced = pieces.iter().map(|piece| {
        if piece.at.block == covered.start.block {
            let end = piece.at.byte + without_its_line_end(piece.text).len();
            Replaced {
                text: put_in.clone(),
                ..Replaced::by_nothing(start, end - start.byte)
            }
        } else {
            Replaced::lines_by_nothing(piece.at, piece.text.len())
        }
    });
    let landing = Landing {
        indent: Indent::of(start.byte - first_line.edge() + put_in.len()),
        ..Landing::at(start)
    };
    (replaced.collect(), landing)
}

/// The indentation of a new line in place of the lines of `covered`. `None` where the first of them has text: the
/// line that is left keeps its own then.
fn indent_of_what_is_changed(
    covered: &Covered,
    text: &DocumentText,
    blocks: &[WireBlock],
) -> Option<String> {
    let number = text.number_of_line_at(covered.start)?;
    if text.line(number)?.has_text() {
        return None;
    }
    let last = text.number_of_line_at(text.character_before(covered.end)?)?;
    let indentation = Indentation::around(covered.start, text, blocks)?;
    Some(indentation.of(&indentation.place_above(number, last.max(number) + 1)))
}

/// `text` less the line end it ends with, one byte or two.
fn without_its_line_end(text: &str) -> &str {
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text)
}

/// What goes on the clipboard once `covered` is copied or taken out, or `None` when that covers nothing. Each text
/// begins a line of its own below the one before, and whole lines end in a line end where the document
/// has none: line 2 of `a\nb` is `b\n`, and line 2 of `a\r\nb` is `b\r\n`, as the line above it. What a block
/// hides is not copied: the text is as it is drawn.
pub fn copied(covered: &[Covered], text: &DocumentText) -> Option<Register> {
    let pieces: Vec<Piece> = covered
        .iter()
        .flat_map(|covered| text.pieces_between(covered.start, covered.end))
        .collect();
    let (last, above) = pieces.split_last()?;
    let above: String = above
        .iter()
        .map(|piece| with_a_line_end(piece, text))
        .collect();
    let is_lines = covered.iter().any(|covered| covered.whole_lines);
    Some(if is_lines {
        Register {
            text: above + &with_a_line_end(last, text),
            kind: RegisterKind::Lines,
        }
    } else {
        Register {
            text: above + &text.drawn_text_of(last),
            kind: RegisterKind::Characters,
        }
    })
}

/// The text of `piece`, a stretch of `text`, as it is drawn, with a line end where it has none.
fn with_a_line_end(piece: &Piece, text: &DocumentText) -> String {
    let drawn = text.drawn_text_of(piece);
    if drawn.ends_with('\n') {
        return drawn;
    }
    let end = Position {
        byte: piece.at.byte + piece.text.len(),
        ..piece.at
    };
    format!("{drawn}{}", text.line_end_like_that_at(end))
}
