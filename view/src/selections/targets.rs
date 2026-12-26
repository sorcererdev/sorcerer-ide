//! Where each target is, and a selection whose head has gone there.

use crate::actions::action::Target;
use crate::keys::mapping::Moves;
use crate::keys::settings_in_force::InForce;
use crate::selections::position::Position;
use crate::selections::selection::{Selection, WantedColumn};
use crate::selections::text::DocumentText;

/// Whether the target can be looked for. The word and character targets are not built yet.
pub fn is_built(target: &Target) -> bool {
    match target {
        Target::Left
        | Target::Right
        | Target::Up
        | Target::Down
        | Target::LineStart
        | Target::FirstNonBlank
        | Target::LineEnd
        | Target::FirstLine
        | Target::Line
        | Target::HalfWindowDown
        | Target::HalfWindowUp => true,
        Target::NextWordStart
        | Target::PreviousWordStart
        | Target::NextWordEnd
        | Target::ToCharacter(_)
        | Target::BeforeCharacter(_) => false,
    }
}

/// Where `target` is from the head of `from`, gone to `times` times over. `half_window` is half
/// the rows of text the window shows.
///
/// In version A of `fixed_clock.rs`, from byte 1028 on line 36, `line_start` is 1020, `line_end`
/// 1037 and `down` 1042, the end of the shorter line 37. With fewer lines or characters left than
/// `times`, it is the last of them. `None` when there is nothing to go to: `up` on the first line,
/// or `left` at the start of a line.
pub fn position_of(
    target: &Target,
    from: &Selection,
    times: usize,
    text: &DocumentText,
    half_window: usize,
) -> Option<Position> {
    let byte = from.head().byte;
    let number = text.number_of_line_at(from.head())?;
    let line = text.line(number)?;
    let last = text.line_count() - 1;
    let row = text.row_of(number)?;
    let rows = half_window.saturating_mul(times);
    let on_line = |reached| at_the_wanted_column(reached, from, text);
    match target {
        Target::Left => line.back(byte, times).map(|byte| line.at(byte)),
        Target::Right => line.forward(byte, times).map(|byte| line.at(byte)),
        Target::LineStart => Some(line.at(line.start())),
        Target::FirstNonBlank => Some(line.at(line.first_non_blank())),
        Target::LineEnd => Some(line.at(line.end())),
        Target::Up if number == 0 => None,
        Target::Up => on_line(number.saturating_sub(times)),
        Target::Down if number == last => None,
        Target::Down => on_line(number.saturating_add(times).min(last)),
        Target::FirstLine => on_line(0),
        Target::Line => on_line(last),
        Target::HalfWindowUp => on_line(text.line_on_or_above(row.saturating_sub(rows))?),
        Target::HalfWindowDown => on_line(text.line_on_or_below(row.saturating_add(rows))?),
        Target::NextWordStart
        | Target::PreviousWordStart
        | Target::NextWordEnd
        | Target::ToCharacter(_)
        | Target::BeforeCharacter(_) => None,
    }
}

/// `from` with its head gone to `target`. The settings say whether the anchor stays or follows, and
/// where the head may rest. For a target that is not there the head stays where it is.
pub fn gone_to(
    target: &Target,
    from: &Selection,
    text: &DocumentText,
    half_window: usize,
    settings: &InForce,
) -> Selection {
    let reached = position_of(target, from, 1, text, half_window).map_or(*from, |position| {
        from.with_head(position, column_wanted_after(target, from, text))
    });
    let gone = match settings.moves {
        Moves::Collapses => reached.with_its_anchor_at_the_head(),
        Moves::KeepsTheAnchor => reached,
    }
    .rested(settings, text);
    // `right` on a line's last character goes nowhere when the head must rest on one, and then
    // the column wanted stays as it was.
    if *target == Target::Right && gone.head() == from.head() {
        gone.with_head(from.head(), from.column_wanted(text))
    } else {
        gone
    }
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

/// The position on line `number` at the column `from` wants, or at the line's end when the line is
/// shorter.
fn at_the_wanted_column(number: usize, from: &Selection, text: &DocumentText) -> Option<Position> {
    let line = text.line(number)?;
    let byte = match from.column_wanted(text)? {
        WantedColumn::Drawn(column) => line.byte_at(column),
        WantedColumn::LineEnd => line.end(),
    };
    Some(line.at(byte))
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
        | Target::HalfWindowDown
        | Target::HalfWindowUp => from.column_wanted(text),
        Target::LineEnd => Some(WantedColumn::LineEnd),
        Target::Left
        | Target::Right
        | Target::LineStart
        | Target::FirstNonBlank
        | Target::NextWordStart
        | Target::PreviousWordStart
        | Target::NextWordEnd
        | Target::ToCharacter(_)
        | Target::BeforeCharacter(_) => None,
    }
}
