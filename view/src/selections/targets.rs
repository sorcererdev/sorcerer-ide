//! Where each target is, a selection whose head has gone there, and what lies on the way.

use crate::actions::action::Target;
use crate::keys::mapping::{Covers, Moves, Typed};
use crate::keys::settings_in_force::InForce;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection, WantedColumn};
use crate::selections::spots::{Class, Spot};
use crate::selections::text::DocumentText;
use crate::selections::whole_lines::{or_lines_left_blank, whole_lines, whole_lines_between};
use crate::selections::words::{
    before_character, end_of_the_run, next_word_end, next_word_start, next_word_start_or_line_end,
    previous_word_start, to_character,
};

/// What `up` and `down` go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steps {
    /// One row of the window, so that a line on three rows takes three steps.
    Rows,
    /// So many lines of the file as the count says.
    Lines,
}

impl Steps {
    /// Those of a move with `count` typed before it, where a selection covers what `covers` says. A count is one of
    /// lines, as the numbers that a person reads are, and so is a step where whole lines are selected.
    pub(crate) fn of_a_move(count: Option<usize>, covers: Covers) -> Steps {
        if count.is_some() || covers == Covers::WholeLines {
            Steps::Lines
        } else {
            Steps::Rows
        }
    }
}

/// What a motion goes over, and how far.
///
/// After `3` in a window of 20 rows, `count` is `Some(3)` and `half_window` is 10.
pub struct Ground<'a> {
    pub text: DocumentText<'a>,
    /// The count typed before the motion, if any.
    pub count: Option<usize>,
    /// What `up` and `down` go by.
    pub steps: Steps,
    /// The rows a half window moves, whatever the count.
    pub half_window: usize,
}

/// Where `target` is from the head of `from`. Most targets are gone to as many times over as the
/// count says, `line_end` is that of the line `count - 1` below, and `line` and `first_line` are
/// then line `count` of the block's file.
///
/// In version A of `fixed_clock.rs`, from byte 1028 on line 36, `line_start` is 1020, `line_end`
/// 1037 and `down` 1042, the end of the shorter line 37. With fewer lines or characters left than
/// the count, it is the last of them: `line_end` nine times over is 1045, on line 38.
///
/// `None` when there is nothing to go to: `up` on the first line or row, `left` at the start of a line,
/// or, on the last, `down` and also `line_end` with a count above 1, since both ask for a line
/// below it. With no count, or a count of 1, `last_line_of_the_count` and
/// `last_character_of_the_count` are `None` too: the head is there already.
pub fn position_of(target: &Target, from: &Selection, ground: &Ground) -> Option<Position> {
    let Ground {
        text,
        count,
        steps,
        half_window,
    } = ground;
    let times = count.unwrap_or(1);
    let head = from.head();
    let number = text.number_of_line_at(head)?;
    let line = text.line(number)?;
    let last = text.line_count() - 1;
    let row = text.row_at(head)?;
    let on_row = |reached| Some(from.column_wanted(text)?.on_row(&text.text_row(reached)?));
    let on_line = |reached| at_the_wanted_column(reached, from, text);
    let on_line_of_the_file = |wanted| on_line(text.line_of_the_file(head, wanted)?);
    match target {
        Target::Left => line.back(head.byte, times).map(|byte| line.at(byte)),
        Target::Right | Target::PastTheCharacter => {
            line.forward(head.byte, times).map(|byte| line.at(byte))
        }
        Target::LeftOrStay => Some(line.at(line.back(head.byte, times).unwrap_or(head.byte))),
        Target::RightOrStay => Some(line.at(line.forward(head.byte, times).unwrap_or(head.byte))),
        Target::LastCharacterOfTheCount => line
            .forward(head.byte, times.saturating_sub(1))
            .map(|byte| line.at(byte)),
        Target::LineStart => Some(line.at(line.edge())),
        Target::FirstNonBlank => Some(line.at(line.on_a_character(line.first_non_blank()))),
        Target::FirstNonBlankOrLineEnd => Some(line.at(line.first_non_blank())),
        Target::LineEnd | Target::LineEndOrLinesLeftBlank if number == last && times > 1 => None,
        Target::LineEnd | Target::LineEndOrLinesLeftBlank => {
            let below = number.saturating_add(times.saturating_sub(1));
            text.line(below.min(last)).map(|line| line.at(line.end()))
        }
        Target::Up if *steps == Steps::Rows => row_above(row, text).and_then(on_row),
        Target::Down if *steps == Steps::Rows => row_below(row, text).and_then(on_row),
        Target::Up if number == 0 => None,
        Target::Up => on_line(number.saturating_sub(times)),
        Target::Down if number == last => None,
        Target::Down => on_line(number.saturating_add(times).min(last)),
        Target::FirstLine => count.map_or_else(|| on_line(0), on_line_of_the_file),
        Target::Line => count.map_or_else(|| on_line(last), on_line_of_the_file),
        Target::LastLineOfTheCount if times == 1 || number == last => None,
        Target::LastLineOfTheCount => {
            on_line(number.saturating_add(times.saturating_sub(1)).min(last))
        }
        Target::HalfWindowUp => on_row(text.row_on_or_above(row.saturating_sub(*half_window))?),
        Target::HalfWindowDown => on_row(text.row_on_or_below(row.saturating_add(*half_window))?),
        Target::NextWordStart => next_word_start(head, times, text),
        Target::NextWordStartOrLineEnd | Target::NextWordStartOrLinesLeftBlank => {
            next_word_start_or_line_end(head, times, text)
        }
        Target::PreviousWordStart
        | Target::PreviousWordStartOrWholeLines
        | Target::PreviousWordStartOrLinesLeftBlank => previous_word_start(head, times, text),
        Target::NextWordEnd | Target::NextWordEndOrLinesLeftBlank => {
            next_word_end(head, times, text)
        }
        Target::NextWordEndOrStay => Some(next_word_end(head, times, text).unwrap_or(head)),
        Target::EndOfTheRunOrNextWordStart if is_on_a_blank(head, text)? => {
            Some(next_word_start_or_line_end(head, times, text).unwrap_or(head))
        }
        Target::EndOfTheRun | Target::EndOfTheRunOrNextWordStart => {
            end_of_the_run(head, times, text)
        }
        Target::ToCharacter(wanted) => to_character((*wanted)?, head, times, text),
        Target::BeforeCharacter(wanted) => before_character((*wanted)?, head, times, text),
        Target::NextMatch => text.matches().after(head, times),
        Target::PreviousMatch => text.matches().before(head, times),
        Target::NextToReview => {
            let below = text.places_to_review().into_iter();
            text.first_text_of(below.filter(|place| *place > number).take(times).last()?)
        }
        Target::PreviousToReview => {
            let above = text.places_to_review().into_iter().rev();
            text.first_text_of(above.filter(|place| *place < number).take(times).last()?)
        }
    }
}

/// `from` with its head gone to `target` over `ground`. The settings say whether the anchor stays or
/// follows, and where the head may rest. For a target that is not there the head stays where it is,
/// but after `line_end` with too high a count it wants the line's end all the same: `up` then goes
/// to the end of the line above. Where a person types, `left` wants the column it is at: `i` and
/// then `escape` on an empty line leave nothing of a column wanted before.
pub fn gone_to(
    target: &Target,
    from: &Selection,
    ground: &Ground,
    settings: &InForce,
) -> Selection {
    let text = &ground.text;
    let reached = match position_of(target, from, ground) {
        Some(position) => from.with_head(position, column_wanted_after(target, from, text)),
        None if matches!(target, Target::LineEnd | Target::LineEndOrLinesLeftBlank) => {
            from.with_head(from.head(), Some(WantedColumn::LineEnd))
        }
        None if *target == Target::Left && settings.typed == Typed::IntoTheText => {
            from.with_head(from.head(), None)
        }
        None => *from,
    };
    let gone = left_as_set(reached, settings, text);
    // `right` on a line's last character goes nowhere when the head must rest on one, and then
    // the column wanted stays as it was.
    if *target == Target::Right && gone.head() == from.head() {
        gone.with_head(from.head(), from.column_wanted(text))
    } else {
        gone
    }
}

/// `reached`, a selection whose head has moved, as the settings leave it: its anchor stays or follows, and its
/// head is where it may rest.
pub(crate) fn left_as_set(
    reached: Selection,
    settings: &InForce,
    text: &DocumentText,
) -> Selection {
    match settings.moves {
        Moves::Collapses => reached.with_its_anchor_at_the_head(),
        Moves::KeepsTheAnchor => reached,
    }
    .rested(settings, text)
}

/// How many rows the window itself moves with `target`, down when positive: half a window for the
/// two half-window targets, and none for the others, which only bring the head into view.
pub fn rows_the_window_moves(target: &Target, half_window: usize) -> i32 {
    let rows = i32::try_from(half_window).unwrap_or(i32::MAX);
    match target {
        Target::HalfWindowDown => rows,
        Target::HalfWindowUp => -rows,
        _ => 0,
    }
}

/// How far an operator reaches that takes the text between a head and a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The characters before the later of the two.
    UpTo,
    /// Those and the character at the later of the two, but not a line end there.
    Through,
    /// The whole lines from one to the other.
    WholeLines,
    /// As `UpTo`, but where the later of the two is the start of a line below, only to the end of
    /// the line above it; and with no more than blanks before the earlier one, the whole lines. In
    /// `ab\ncd\n`, from the `c` back to the `b` is `b`, and back to the `a` is the line `ab`.
    UpToOrWholeLines,
    /// As `UpToOrWholeLines`, but also the whole lines where that is characters of more than one line,
    /// and no more than blanks are before them and after them on those lines.
    UpToOrLinesLeftBlank,
    /// As `Through`, but the whole lines where `UpToOrLinesLeftBlank` has them for that reason: in `ab`
    /// and `cd` below it, from the `a` to the `d` is both lines.
    ThroughOrLinesLeftBlank,
    /// With the head on a character of a word or on a mark as `Through`, and with it on a blank or on an
    /// empty line as `UpToOrWholeLines`.
    ThroughOrUpToAWord,
}

/// What an operator takes on the way to `target`: from byte 1028 of version A, `next_word_start`
/// is up to 1032 and `next_word_end` is through 1031, which are both `self`.
pub fn reach_of(target: &Target) -> Reach {
    match target {
        Target::NextWordEnd
        | Target::NextWordEndOrStay
        | Target::EndOfTheRun
        | Target::ToCharacter(_)
        | Target::BeforeCharacter(_)
        | Target::LastCharacterOfTheCount
        | Target::LineEnd => Reach::Through,
        Target::NextWordEndOrLinesLeftBlank | Target::LineEndOrLinesLeftBlank => {
            Reach::ThroughOrLinesLeftBlank
        }
        Target::EndOfTheRunOrNextWordStart => Reach::ThroughOrUpToAWord,
        Target::Up
        | Target::Down
        | Target::FirstLine
        | Target::Line
        | Target::LastLineOfTheCount
        | Target::HalfWindowDown
        | Target::HalfWindowUp => Reach::WholeLines,
        Target::NextWordStartOrLineEnd | Target::PreviousWordStartOrWholeLines => {
            Reach::UpToOrWholeLines
        }
        Target::NextWordStartOrLinesLeftBlank | Target::PreviousWordStartOrLinesLeftBlank => {
            Reach::UpToOrLinesLeftBlank
        }
        Target::Left
        | Target::Right
        | Target::LeftOrStay
        | Target::RightOrStay
        | Target::PastTheCharacter
        | Target::NextWordStart
        | Target::PreviousWordStart
        | Target::LineStart
        | Target::FirstNonBlank
        | Target::FirstNonBlankOrLineEnd
        | Target::NextMatch
        | Target::PreviousMatch
        | Target::NextToReview
        | Target::PreviousToReview => Reach::UpTo,
    }
}

/// Where `target` is, as [`position_of`] says, and the text between the head of `from` and there,
/// as far as the target reaches. From byte 1028 of version A, `down` is 1042, and lines 36 and 37.
pub fn covered_to(
    target: &Target,
    from: &Selection,
    ground: &Ground,
) -> Option<(Position, Covered)> {
    let text = &ground.text;
    let reached = position_of(target, from, ground)?;
    let (first, last) = text.in_order(from.head(), reached);
    let covered = match reach_of(target) {
        Reach::UpTo => characters(first, last),
        Reach::Through => through(first, last, text)?,
        Reach::WholeLines => whole_lines_between(first, last, text)?,
        Reach::UpToOrWholeLines => up_to_or_whole_lines(first, last, text)?,
        Reach::UpToOrLinesLeftBlank => {
            or_lines_left_blank(up_to_or_whole_lines(first, last, text)?, text)?
        }
        Reach::ThroughOrLinesLeftBlank => or_lines_left_blank(through(first, last, text)?, text)?,
        Reach::ThroughOrUpToAWord => through_or_up_to_a_word(from.head(), reached, text)?,
    };
    Some((reached, covered))
}

/// What [`Reach::UpToOrWholeLines`] says of the text from `first` to `last`.
pub(crate) fn up_to_or_whole_lines(
    first: Position,
    last: Position,
    text: &DocumentText,
) -> Option<Covered> {
    let first_line = text.number_of_line_at(first)?;
    let last_line = text.number_of_line_at(last)?;
    let is_at_a_line_start = last.byte <= text.line(last_line)?.edge();
    if first_line == last_line || !is_at_a_line_start {
        return Some(characters(first, last));
    }
    if first.byte <= text.line(first_line)?.first_non_blank() {
        return whole_lines(first_line, last_line - 1, text);
    }
    let above = text.line(last_line - 1)?;
    Some(characters(first, above.at(above.end())))
}

/// Whether an operator that goes from `first` to `last` for `target` takes whole lines because `last`
/// is the start of the line below them.
pub(crate) fn goes_to_a_line_start(
    target: &Target,
    first: Position,
    last: Position,
    text: &DocumentText,
) -> bool {
    matches!(
        reach_of(target),
        Reach::UpToOrWholeLines | Reach::UpToOrLinesLeftBlank
    ) && up_to_or_whole_lines(first, last, text).is_some_and(|covered| covered.whole_lines)
}

/// The characters from `first` to `last` with the one at `last`, unless that is a line's end.
fn through(first: Position, last: Position, text: &DocumentText) -> Option<Covered> {
    let line = text.line_at(last)?;
    let past_the_last = line.forward(last.byte, 1).unwrap_or(last.byte);
    Some(characters(first, line.at(past_the_last)))
}

/// What [`Reach::ThroughOrUpToAWord`] says of the text from `head`, which goes to `reached`.
fn through_or_up_to_a_word(
    head: Position,
    reached: Position,
    text: &DocumentText,
) -> Option<Covered> {
    if is_on_a_blank(head, text)? {
        up_to_or_whole_lines(head, reached, text)
    } else {
        through(head, reached, text)
    }
}

/// Whether `position` is at a blank or at a line's end, which is all an empty line has.
fn is_on_a_blank(position: Position, text: &DocumentText) -> Option<bool> {
    Some(Spot::of(position, text)?.class(text) == Class::Blank)
}

fn characters(start: Position, end: Position) -> Covered {
    Covered {
        start,
        end,
        whole_lines: false,
    }
}

/// The nearest row above `row` that has text, over a header and a gap. `None` on the first of them.
fn row_above(row: usize, text: &DocumentText) -> Option<usize> {
    let above = text.row_on_or_above(row.checked_sub(1)?)?;
    (above < row).then_some(above)
}

/// The nearest row below `row` that has text, over a gap and a header. `None` on the last of them.
fn row_below(row: usize, text: &DocumentText) -> Option<usize> {
    let below = text.row_on_or_below(row + 1)?;
    (below > row).then_some(below)
}

/// The position on line `number` at the column `from` wants, or at the line's end when the line is
/// shorter.
fn at_the_wanted_column(number: usize, from: &Selection, text: &DocumentText) -> Option<Position> {
    from.column_wanted(text)?.on_line(number, text)
}

/// The column a head wants once it is at `target`: the one it wanted before when it changed lines,
/// the line's end after `line_end`, and otherwise the one it is at, which is `None`.
fn column_wanted_after(
    target: &Target,
    from: &Selection,
    text: &DocumentText,
) -> Option<WantedColumn> {
    match target {
        Target::Up
        | Target::Down
        | Target::FirstLine
        | Target::Line
        | Target::LastLineOfTheCount
        | Target::HalfWindowDown
        | Target::HalfWindowUp => from.column_wanted(text),
        Target::LineEnd | Target::LineEndOrLinesLeftBlank => Some(WantedColumn::LineEnd),
        Target::Left
        | Target::Right
        | Target::LeftOrStay
        | Target::RightOrStay
        | Target::PastTheCharacter
        | Target::LineStart
        | Target::FirstNonBlank
        | Target::FirstNonBlankOrLineEnd
        | Target::LastCharacterOfTheCount
        | Target::NextWordStart
        | Target::NextWordStartOrLineEnd
        | Target::NextWordStartOrLinesLeftBlank
        | Target::PreviousWordStart
        | Target::PreviousWordStartOrWholeLines
        | Target::PreviousWordStartOrLinesLeftBlank
        | Target::NextWordEnd
        | Target::NextWordEndOrStay
        | Target::NextWordEndOrLinesLeftBlank
        | Target::EndOfTheRun
        | Target::EndOfTheRunOrNextWordStart
        | Target::ToCharacter(_)
        | Target::BeforeCharacter(_)
        | Target::NextMatch
        | Target::PreviousMatch
        | Target::NextToReview
        | Target::PreviousToReview => None,
    }
}
