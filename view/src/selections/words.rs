//! Moving by words, and to a character of the line.
//!
//! A word is a run of letters, digits and `_`, or a run of other characters that are not blank.
//! An empty line counts as a word for the motions to a word's start and back to it. The motions
//! cross line ends and the borders of blocks.

use std::ops::ControlFlow;

use crate::selections::position::Position;
use crate::selections::spots::{Class, Spot};
use crate::selections::text::DocumentText;

/// Where a step of a motion by words ended.
#[derive(Clone, Copy)]
enum Reached {
    /// At the place the step looks for.
    Found(Spot),
    /// At the first or the last place of the document, where the step ran out of text.
    Edge(Spot),
}

impl Reached {
    /// The step's end, and then what `next` makes of it. A step that ran out of text stays as it
    /// was.
    fn then(self, next: impl FnOnce(Spot) -> Reached) -> Reached {
        match self {
            Reached::Found(spot) => next(spot),
            edge @ Reached::Edge(_) => edge,
        }
    }
}

/// One step of a motion by words.
type Step = fn(Spot, &DocumentText) -> Reached;

/// The start of the word after `from`, `times` over. In `foo bar` once and `\n\nbaz`, from the `f`
/// it is the `b`, and from the `r` it is the empty line. At the end of the document, the end of
/// the last line, which a head that must rest on a character is pulled back from: in `foo bar`,
/// from the `b` it is the line's end, where the head may rest there, and from the `r` it is
/// nowhere. `None` when that is where `from` is.
pub fn next_word_start(from: Position, times: usize, text: &DocumentText) -> Option<Position> {
    moved_by_words(from, times, text, start_of_the_next_word)
}

/// The last character of the word `from` is in, or else of the word after it, `times` over. In
/// `foo bar`, from the `f` it is the second `o`, and from there the `r`. Empty lines are passed
/// over. At the end of the document, the end of the last line, as for `next_word_start`. `None`
/// when that is where `from` is.
pub fn next_word_end(from: Position, times: usize, text: &DocumentText) -> Option<Position> {
    moved_by_words(from, times, text, end_of_the_next_word)
}

/// The start of the word before `from`, `times` over; an empty line is a word. In `foo bar`, from
/// the `r` it is the `b`, and from there the `f`. `None` at the start of the document.
pub fn previous_word_start(from: Position, times: usize, text: &DocumentText) -> Option<Position> {
    moved_by_words(from, times, text, start_of_the_previous_word)
}

/// As `next_word_start`, but the last of the `times` words does not go past the end of its line: in
/// `foo bar` and `\nbaz` below it, from the `b` it is the line's end, and twice from there it is
/// the empty line's. From a line's end it is the start of the line below. `None` at the end of the
/// document.
pub fn next_word_start_or_line_end(
    from: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Position> {
    let start = Spot::of(from, text)?;
    let last_word = stepped(start, times.saturating_sub(1), text, start_of_the_next_word);
    let end = start_of_the_next_word_or_line_end(last_word, text).unwrap_or(last_word);
    (end != start).then(|| end.position())
}

/// As `next_word_end`, but from the last character of the document it is the document's end, where
/// `next_word_end` goes nowhere.
pub fn next_word_end_or_document_end(
    from: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Position> {
    moved_by_words_or_to_the_end(from, times, text, end_of_the_next_word)
}

/// As `next_word_start`, but from the last character of the document it is the document's end,
/// where `next_word_start` goes nowhere.
pub fn next_word_start_or_document_end(
    from: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Position> {
    moved_by_words_or_to_the_end(from, times, text, start_of_the_next_word)
}

/// The place of the `times`-th `wanted` after `from` on its line. In version A, from byte 1020 the
/// first `t` is at 1033. `None` when the line has not so many.
pub fn to_character(
    wanted: char,
    from: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Position> {
    let line = text.line_at(from)?;
    let (byte, _) = line
        .characters()
        .skip_while(|(at, _)| *at <= from.byte)
        .filter(|(_, character)| *character == wanted)
        .nth(times.saturating_sub(1))?;
    Some(line.at(byte))
}

/// The place just before the `times`-th `wanted` after `from` on its line. In version A, from byte
/// 1020 it is 1032 for the first `t`, the place just before it. When `from` is already there, it
/// is `from`.
pub fn before_character(
    wanted: char,
    from: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Position> {
    let found = to_character(wanted, from, times, text)?;
    text.character_before(found)
}

/// `from` moved `times` over by `step`. `None` when it does not move. The place may be a line's
/// end: where the head may rest is for the mapping to say, as `Selection::rested` does. From the
/// last character of the document the head does not step onto its end, which is no move, as in
/// the reference editor. An empty last line is a place of its own, and the head does go there from
/// the empty line above it.
fn moved_by_words(
    from: Position,
    times: usize,
    text: &DocumentText,
    step: Step,
) -> Option<Position> {
    let start = Spot::of(from, text)?;
    let end = stepped(start, times, text, step);
    let steps_onto_the_documents_end =
        end.next(text).is_none() && start.next(text) == Some(end) && !end.is_on_an_empty_line(text);
    (end != start && !steps_onto_the_documents_end).then(|| end.position())
}

/// As `moved_by_words`, but the head also steps from the last character of the document onto its
/// end.
fn moved_by_words_or_to_the_end(
    from: Position,
    times: usize,
    text: &DocumentText,
    step: Step,
) -> Option<Position> {
    let start = Spot::of(from, text)?;
    let end = stepped(start, times, text, step);
    (end != start).then(|| end.position())
}

/// Where `times` steps from `start` end, or where they run out of text.
fn stepped(start: Spot, times: usize, text: &DocumentText, step: Step) -> Spot {
    let flow = (0..times).try_fold(start, |at, _| match step(at, text) {
        Reached::Found(next) => ControlFlow::Continue(next),
        Reached::Edge(edge) => ControlFlow::Break(edge),
    });
    let (ControlFlow::Continue(end) | ControlFlow::Break(end)) = flow;
    end
}

/// The start of the next word when that is on the line of `from`, and otherwise the line's end;
/// from a line's end, which is all an empty line has, the start of the line below.
fn start_of_the_next_word_or_line_end(from: Spot, text: &DocumentText) -> Option<Spot> {
    if from.character(text).is_none() {
        return from.next(text);
    }
    let next = stepped(from, 1, text, start_of_the_next_word);
    if next.line_number() == from.line_number() {
        return Some(next);
    }
    let line = text.line(from.line_number())?;
    Spot::of(line.at(line.end()), text)
}

fn start_of_the_next_word(from: Spot, text: &DocumentText) -> Reached {
    let class = from.class(text);
    let Some(next) = from.next(text) else {
        return Reached::Edge(from);
    };
    let past_the_word = if class == Class::Blank {
        Reached::Found(next)
    } else {
        first_spot_where(next, text, Spot::next, |spot| spot.class(text) != class)
    };
    past_the_word.then(|spot| {
        first_spot_where(spot, text, Spot::next, |spot| {
            spot.class(text) != Class::Blank || spot.is_on_an_empty_line(text)
        })
    })
}

fn end_of_the_next_word(from: Spot, text: &DocumentText) -> Reached {
    let class = from.class(text);
    let Some(next) = from.next(text) else {
        return Reached::Edge(from);
    };
    let past_the_word = if class != Class::Blank && next.class(text) == class {
        first_spot_where(next, text, Spot::next, |spot| spot.class(text) != class)
    } else {
        first_spot_where(next, text, Spot::next, |spot| {
            spot.class(text) != Class::Blank
        })
        .then(|spot| {
            let word_class = spot.class(text);
            first_spot_where(spot, text, Spot::next, |at| at.class(text) != word_class)
        })
    };
    past_the_word.then(|spot| {
        spot.previous(text)
            .map_or(Reached::Edge(spot), Reached::Found)
    })
}

fn start_of_the_previous_word(from: Spot, text: &DocumentText) -> Reached {
    let Some(before) = from.previous(text) else {
        return Reached::Edge(from);
    };
    first_spot_where(before, text, Spot::previous, |spot| {
        spot.class(text) != Class::Blank || spot.is_on_an_empty_line(text)
    })
    .then(|spot| match spot.class(text) {
        Class::Blank => Reached::Found(spot),
        class => start_of_the_run(spot, class, text),
    })
}

/// The first spot from `from`, going on by `direction`, that `wanted` says yes to. At the end of
/// the document, the last spot gone through.
fn first_spot_where(
    from: Spot,
    text: &DocumentText,
    direction: fn(Spot, &DocumentText) -> Option<Spot>,
    wanted: impl Fn(Spot) -> bool,
) -> Reached {
    let mut at = from;
    while !wanted(at) {
        match direction(at, text) {
            Some(next) => at = next,
            None => return Reached::Edge(at),
        }
    }
    Reached::Found(at)
}

/// The first spot of the run of `class` that `spot` is the last or any spot of, going back.
fn start_of_the_run(spot: Spot, class: Class, text: &DocumentText) -> Reached {
    let before_the_run = first_spot_where(spot, text, Spot::previous, |at| at.class(text) != class);
    match before_the_run {
        Reached::Found(before) => before
            .next(text)
            .map_or(Reached::Edge(before), Reached::Found),
        edge @ Reached::Edge(_) => edge,
    }
}
