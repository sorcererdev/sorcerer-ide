//! The objects around a position: a line, a word, and the text in or around a pair.

use crate::actions::action::Object;
use crate::selections::pair_objects::{around_pair, inside_pair};
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::spots::{Class, Spot};
use crate::selections::text::DocumentText;

/// What `object` covers at `at`, `times` over: `times` lines, words or enclosing pairs. In version
/// A of `fixed_clock.rs`, `inside_word` at byte 1034 covers 1033 to 1037 and `line` at 1030 covers
/// 1020 to 1038, as whole lines. `None` when there is no such object: no pair around `at`, or fewer
/// words than `times`, or more than one line from the last line.
pub fn range_of(
    object: &Object,
    at: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Covered> {
    match object {
        Object::Line => lines(at, times, text),
        Object::InsideWord => inside_words(at, times, text),
        Object::InsideWordBeforeLineEnd => {
            inside_words(at, times, text).map(|covered| before_its_line_end(covered, text))
        }
        Object::AroundWord => around_words(at, times, text),
        Object::Inside(pair) => inside_pair(pair, at, times, text),
        Object::InsideBeforeLineEnd(pair) => {
            inside_pair(pair, at, times, text).map(|covered| before_its_line_end(covered, text))
        }
        Object::Around(pair) => around_pair(pair, at, times, text),
    }
}

/// The line `at` is on and the `times - 1` below it, or as many as there are. `None` for more than
/// one from the last line, as `down` goes nowhere from there.
fn lines(at: Position, times: usize, text: &DocumentText) -> Option<Covered> {
    let first = text.number_of_line_at(at)?;
    let last_of_all = text.line_count().checked_sub(1)?;
    if times > 1 && first == last_of_all {
        return None;
    }
    let last = first
        .saturating_add(times.saturating_sub(1))
        .min(last_of_all);
    let (first_line, last_line) = (text.line(first)?, text.line(last)?);
    Some(Covered {
        start: first_line.at(first_line.start()),
        end: last_line.at(last_line.past_the_line_end()),
        whole_lines: true,
    })
}

/// The run `at` is in, and the `times - 1` runs after it. Blanks between words are runs, so in
/// `one two` three times from the `o` is all of it.
fn inside_words(at: Position, times: usize, text: &DocumentText) -> Option<Covered> {
    let first = Run::containing(Spot::of(at, text)?, text)?;
    let last = (1..times).try_fold(first, |run, _| run.next(text))?;
    Some(covered_by(first, last))
}

/// The word `at` is in with the blanks after it, or with the blanks before it when none follow;
/// from blanks, the blanks and the word after them. In `one two  three`, at byte 4 it is 4 to 9
/// and at byte 9 it is 7 to 14. `times` takes that many such pieces.
fn around_words(at: Position, times: usize, text: &DocumentText) -> Option<Covered> {
    let first = Run::containing(Spot::of(at, text)?, text)?;
    let first_piece_ends = piece_ending(first, text)?;
    let last = (1..times).try_fold(first_piece_ends, |last, _| {
        piece_ending(last.next(text)?, text)
    })?;
    let start = blanks_before(first, last, text).unwrap_or(first);
    Some(covered_by(start, last))
}

/// The last run of the piece that begins at `run`: a word and the blanks after it on its line, or
/// blanks and the word after them, which may be on a later line.
fn piece_ending(run: Run, text: &DocumentText) -> Option<Run> {
    if run.class == Class::Blank {
        std::iter::successors(run.next(text), |next| next.next(text))
            .find(|next| next.class != Class::Blank)
    } else {
        let blanks = run
            .next(text)
            .filter(|next| next.class == Class::Blank && next.line == run.line);
        Some(blanks.unwrap_or(run))
    }
}

/// The blanks just before a word, for a piece from `first` to `last` that has none after it, so
/// that the word has its blanks on one side. Not the indent: blanks that begin the line are left.
fn blanks_before(first: Run, last: Run, text: &DocumentText) -> Option<Run> {
    if first.class == Class::Blank || last.class == Class::Blank {
        return None;
    }
    let line = text.line(first.line)?;
    let before = line.back(first.from, 1)?;
    let blanks = Run::containing(Spot::of(line.at(before), text)?, text)?;
    (blanks.class == Class::Blank && blanks.from > line.start()).then_some(blanks)
}

/// What the runs from `first` to `last` cover.
fn covered_by(first: Run, last: Run) -> Covered {
    Covered {
        start: Position {
            block: first.block,
            byte: first.from,
        },
        end: Position {
            block: last.block,
            byte: last.to,
        },
        whole_lines: false,
    }
}

/// `covered` less a line end that is its last character. In `(a` with `)` on the line below it, the
/// inside of the pair is `a` and its line end, and this is `a`. Whole lines keep theirs.
fn before_its_line_end(covered: Covered, text: &DocumentText) -> Covered {
    if covered.whole_lines || covered.is_empty() {
        return covered;
    }
    let is_a_line_end = |at: &Position| {
        Spot::of(*at, text).is_some_and(|last_spot| last_spot.character(text).is_none())
    };
    let line_end = text.character_before(covered.end).filter(is_a_line_end);
    Covered {
        end: line_end.unwrap_or(covered.end),
        ..covered
    }
}

/// A stretch of one line whose characters are all of one class. An empty line is a run of no
/// characters, and a blank; it ends past its line end, so that it covers the line end.
#[derive(Clone, Copy)]
struct Run {
    block: u64,
    /// The line's number in the document.
    line: usize,
    /// The bytes of the run, in its block.
    from: usize,
    to: usize,
    class: Class,
}

impl Run {
    /// The run that has the character at `spot`, or the line's last character from its end.
    fn containing(spot: Spot, text: &DocumentText) -> Option<Run> {
        let line = text.line(spot.line_number())?;
        let (block, line_number) = (spot.position().block, spot.line_number());
        if line.bytes().is_empty() {
            return Some(Run {
                block,
                line: line_number,
                from: line.start(),
                to: line.past_the_line_end(),
                class: Class::Blank,
            });
        }
        let byte = line.on_a_character(spot.position().byte);
        let class = Class::of(line.character_at(byte)?);
        let in_the_run = |at: &usize| line.character_at(*at).map(Class::of) == Some(class);
        let first =
            std::iter::successors(Some(byte), |at| line.back(*at, 1).filter(in_the_run)).last()?;
        let last = std::iter::successors(Some(byte), |at| line.forward(*at, 1).filter(in_the_run))
            .last()?;
        Some(Run {
            block,
            line: line_number,
            from: first,
            to: line.forward(last, 1)?,
            class,
        })
    }

    /// The run after this one: on the same line, or else the first of the next line.
    fn next(self, text: &DocumentText) -> Option<Run> {
        let line = text.line(self.line)?;
        let spot = if self.to < line.end() {
            Spot::of(line.at(self.to), text)?
        } else {
            Spot::at_the_start_of(self.line + 1, text)?
        };
        Run::containing(spot, text)
    }
}
