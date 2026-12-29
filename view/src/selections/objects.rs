//! The objects around a position: a line, a word, and the text in or around a pair.

use crate::actions::action::Object;
use crate::selections::pair_objects::{around_pair, inside_pair};
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::spots::{Class, Spot};
use crate::selections::targets::up_to_or_whole_lines;
use crate::selections::text::DocumentText;
use crate::selections::whole_lines::{or_lines_left_blank, whole_lines};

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
        Object::InsideWordOrWholeLines => inside_words_or_whole_lines(at, times, text),
        Object::AroundWord => around_words(at, times, text),
        Object::Inside(pair) => inside_pair(pair, at, times, text),
        Object::InsideBeforeLineEnd(pair) => {
            inside_pair(pair, at, times, text).map(|covered| before_its_line_end(covered, text))
        }
        Object::Around(pair) => around_pair(pair, at, times, text),
        Object::InsideWordOrLinesLeftBlank => {
            or_lines_left_blank(inside_words_or_whole_lines(at, times, text)?, text)
        }
        Object::AroundWordOrLinesLeftBlank => {
            or_lines_left_blank(around_words(at, times, text)?, text)
        }
        Object::AroundOrLinesLeftBlank(pair) => {
            or_lines_left_blank(around_pair(pair, at, times, text)?, text)
        }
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
    whole_lines(first, last, text)
}

/// The run `at` is in, and the `times - 1` runs after it. Blanks between words are runs, so in
/// `one two` three times from the `o` is all of it.
fn inside_words(at: Position, times: usize, text: &DocumentText) -> Option<Covered> {
    let first = Run::containing(Spot::of(at, text)?, text)?;
    let last = (1..times).try_fold(first, |run, _| run.next(text))?;
    Some(covered_by(first, last))
}

/// The runs of `inside_words` as an operator takes them. An empty line alone gives no text. Runs
/// that end with an empty line are whole lines when only blanks are before the first of them: in
/// `a` with two empty lines and `b` below it, twice from the `a` is the lines `a` and the empty one,
/// and from the `o` of `an o` it is `o` and its line end.
///
/// With a count, the run after an empty line begins one character further on, as in the reference
/// editor: three times from that `a` goes over both empty lines and takes the `b`.
fn inside_words_or_whole_lines(at: Position, times: usize, text: &DocumentText) -> Option<Covered> {
    let first = Run::containing(Spot::of(at, text)?, text)?;
    let end = if times > 1 {
        (2..times)
            .try_fold(first.next(text)?, |run, _| {
                run.next_but_one_character_after_an_empty_line(text)
            })?
            .place_after(text)
    } else if first.is_an_empty_line(text) {
        first.start()
    } else {
        first.place_after(text)
    };
    up_to_or_whole_lines(first.start(), end, text)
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
    (blanks.class == Class::Blank && blanks.from > line.edge()).then_some(blanks)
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
        if line.is_drawn_empty() {
            return Some(Run {
                block,
                line: line_number,
                from: line.edge(),
                to: text.past_the_line(line_number, &line).byte,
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

    /// The run after this one, but after an empty line the run after the first character of the
    /// line below, or after that line when it has no more than one.
    fn next_but_one_character_after_an_empty_line(self, text: &DocumentText) -> Option<Run> {
        if !self.is_an_empty_line(text) {
            return self.next(text);
        }
        let below = text.line(self.line + 1)?;
        let second_character = below
            .forward(below.edge(), 1)
            .filter(|byte| *byte < below.end());
        let spot = match second_character {
            Some(byte) => Spot::of(below.at(byte), text)?,
            None => Spot::at_the_start_of(self.line + 2, text)?,
        };
        Run::containing(spot, text)
    }

    fn is_an_empty_line(self, text: &DocumentText) -> bool {
        text.line(self.line)
            .is_some_and(|line| line.is_drawn_empty())
    }

    fn start(self) -> Position {
        Position {
            block: self.block,
            byte: self.from,
        }
    }

    /// The place after the run. After an empty line it is the start of the line below, or with no
    /// line below the empty line itself.
    fn place_after(self, text: &DocumentText) -> Position {
        if self.is_an_empty_line(text) {
            Spot::at_the_start_of(self.line + 1, text).map_or(self.start(), Spot::position)
        } else {
            Position {
                block: self.block,
                byte: self.to,
            }
        }
    }
}
