//! The text in or around a pair of marks: brackets, which nest and may span lines, and quotes,
//! which are looked for on the head's line.

use std::ops::ControlFlow;

use crate::actions::action::Pair;
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::spots::Spot;
use crate::selections::text::{DocumentText, Line};

/// The text between the marks of the pair `at` is in, or of the first pair after it, `times`
/// pairs out. In `f(a, [b])`, `at` the `b` inside `[` is `b`, and inside `(` is `a, [b]`. When the
/// opening bracket ends its line the text starts on the next line, and when the closing bracket
/// has only blanks before it, the text ends with the line above it. In quotes, `times` of 2 or
/// more takes the quotes too. An empty pair gives an empty range. `None` when there is no such
/// pair.
pub fn inside_pair(
    pair: &Pair,
    at: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Covered> {
    match Brackets::of(pair) {
        Some(brackets) => {
            let (open, close) = brackets.around(at, times, text)?;
            inside_brackets(open, close, text)
        }
        None => {
            let line = text.line_at(at)?;
            let (open, close) = quotes_around(&line, at.byte)?;
            let (start, end) = if times >= 2 {
                (open, close + 1)
            } else {
                (open + 1, close)
            };
            Some(covered_on(&line, start, end))
        }
    }
}

/// The pair `at` is in, or the first pair after it, with its marks, `times` pairs out. A quote also
/// takes the blanks after it, or the blanks before it when none follow. In `f(a, [b])`, `at` the
/// `b` around `[` is `[b]`. `None` when there is no such pair.
pub fn around_pair(
    pair: &Pair,
    at: Position,
    times: usize,
    text: &DocumentText,
) -> Option<Covered> {
    match Brackets::of(pair) {
        Some(brackets) => {
            let (open, close) = brackets.around(at, times, text)?;
            Some(Covered {
                start: open.position(),
                end: close.next(text)?.position(),
                whole_lines: false,
            })
        }
        None => {
            let line = text.line_at(at)?;
            let (open, close) = quotes_around(&line, at.byte)?;
            let (start, end) = with_blanks_on_one_side(&line, open, close + 1);
            Some(covered_on(&line, start, end))
        }
    }
}

/// The two marks of a kind of bracket. A mark after a backslash is no mark, as in `\)`.
#[derive(Clone, Copy)]
struct Brackets {
    open: char,
    close: char,
}

impl Brackets {
    /// The brackets of `pair`; `None` for quotes, which are not brackets.
    fn of(pair: &Pair) -> Option<Brackets> {
        let (open, close) = match pair {
            Pair::Round => ('(', ')'),
            Pair::Square => ('[', ']'),
            Pair::Curly => ('{', '}'),
            Pair::Quote => return None,
        };
        Some(Brackets { open, close })
    }

    /// The opening and the closing bracket of the pair `times` out from `at`. A bracket is in its
    /// own pair, which is the first. Where no pair is around `at`, it is the first opening
    /// bracket after it, with a closing one; and with `times`, each of the next pairs is the first
    /// that is inside the one before.
    fn around(self, at: Position, times: usize, text: &DocumentText) -> Option<(Spot, Spot)> {
        let from = Spot::of(at, text)?;
        let times = times.max(1);
        let around: Vec<Spot> = self.opening_around(from, text).take(times).collect();
        match around.first() {
            Some(_) => {
                let opening = *around.get(times - 1)?;
                Some((opening, self.closing_of(opening, text)?))
            }
            None => self.pairs_after(from, times, text),
        }
    }

    /// The opening brackets that `from` is inside or is on, the nearest first.
    fn opening_around<'a>(
        self,
        from: Spot,
        text: &'a DocumentText,
    ) -> impl Iterator<Item = Spot> + 'a {
        let block = from.position().block;
        std::iter::successors(Some(from), move |spot| spot.previous(text))
            .take_while(move |spot| spot.position().block == block)
            .scan(0usize, move |closed, spot| {
                Some(if self.is_close(spot, text) && spot != from {
                    *closed += 1;
                    None
                } else if self.is_open(spot, text) && *closed > 0 {
                    *closed -= 1;
                    None
                } else if self.is_open(spot, text) {
                    Some(spot)
                } else {
                    None
                })
            })
            .flatten()
    }

    /// The pair that is the first opening bracket after `from` with its closing one, and then
    /// `times - 1` more, each the first opening bracket inside the one before.
    fn pairs_after(self, from: Spot, times: usize, text: &DocumentText) -> Option<(Spot, Spot)> {
        let first = self.first_opening_after(from, text)?;
        let first_pair = (first, self.closing_of(first, text)?);
        (1..times).try_fold(first_pair, |(open, _), _| {
            let inner = self.first_opening_after(open, text)?;
            Some((inner, self.closing_of(inner, text)?))
        })
    }

    /// The first bracket of this kind after `from`, when it is an opening one. A closing one
    /// first means the next pair is not to be found.
    fn first_opening_after(self, from: Spot, text: &DocumentText) -> Option<Spot> {
        self.spots_after(from, text)
            .find(|spot| self.is_open(*spot, text) || self.is_close(*spot, text))
            .filter(|spot| self.is_open(*spot, text))
    }

    /// The closing bracket that goes with the opening one at `opening`, with the pairs between
    /// them counted.
    fn closing_of(self, opening: Spot, text: &DocumentText) -> Option<Spot> {
        self.spots_after(opening, text)
            .try_fold(1usize, |depth, spot| {
                if self.is_open(spot, text) {
                    ControlFlow::Continue(depth + 1)
                } else if self.is_close(spot, text) && depth == 1 {
                    ControlFlow::Break(spot)
                } else if self.is_close(spot, text) {
                    ControlFlow::Continue(depth - 1)
                } else {
                    ControlFlow::Continue(depth)
                }
            })
            .break_value()
    }

    /// The spots after `from` in its block.
    fn spots_after<'a>(
        self,
        from: Spot,
        text: &'a DocumentText,
    ) -> impl Iterator<Item = Spot> + 'a {
        let block = from.position().block;
        std::iter::successors(from.next(text), move |spot| spot.next(text))
            .take_while(move |spot| spot.position().block == block)
    }

    fn is_open(self, spot: Spot, text: &DocumentText) -> bool {
        spot.character(text) == Some(self.open) && !is_after_a_backslash(spot, text)
    }

    fn is_close(self, spot: Spot, text: &DocumentText) -> bool {
        spot.character(text) == Some(self.close) && !is_after_a_backslash(spot, text)
    }
}

/// Whether the character at `spot` is escaped: an odd number of backslashes come right before it.
fn is_after_a_backslash(spot: Spot, text: &DocumentText) -> bool {
    let backslashes = std::iter::successors(spot.previous(text), |before| before.previous(text))
        .take_while(|before| before.character(text) == Some('\\'))
        .count();
    backslashes % 2 == 1
}

/// What is inside a pair of brackets: from the place after the opening one, or the next line's
/// start when it ends its line, to the closing one, or the start of its line when only blanks are
/// before it. `None` when the text cannot be read.
fn inside_brackets(open: Spot, close: Spot, text: &DocumentText) -> Option<Covered> {
    let after_open = open.next(text)?;
    let start = if after_open.character(text).is_none() {
        after_open.next(text)?
    } else {
        after_open
    };
    let closing_line = text.line(close.line_number())?;
    let end = if closing_line.first_non_blank() >= close.position().byte {
        closing_line.at(closing_line.start())
    } else {
        close.position()
    };
    Some(Covered {
        start: start.position(),
        end,
        whole_lines: false,
    })
}

/// The bytes of the opening and the closing quote of the string `byte` is in or on.
///
/// On a quote, the line is read from its start, a quote and the one after it making a string, and
/// the string that has the quote is the one. Away from a quote, a head is in the string that has
/// the nearest quote before it as its opening one, or, with none before it, the line's first
/// quote; the text between two strings is such a string. The closing quote is the next one that
/// no backslash comes before.
fn quotes_around(line: &Line, byte: usize) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = line.characters().collect();
    let on_a_quote = chars
        .iter()
        .any(|(at, character)| *at == byte && *character == '"');
    if on_a_quote {
        string_of_the_quote_at(&chars, 0, byte)
    } else {
        let open = quote_before(&chars, byte).or_else(|| next_quote(&chars, 0, false))?;
        Some((open, next_quote(&chars, open + 1, true)?))
    }
}

/// The string of the line that has the quote at `byte`, reading the strings from `from` on.
fn string_of_the_quote_at(
    chars: &[(usize, char)],
    from: usize,
    byte: usize,
) -> Option<(usize, usize)> {
    let open = next_quote(chars, from, false).filter(|open| *open <= byte)?;
    let close = next_quote(chars, open + 1, true)?;
    if close >= byte {
        Some((open, close))
    } else {
        string_of_the_quote_at(chars, close + 1, byte)
    }
}

/// The first quote at or after byte `from`. With `skipping_escaped`, a quote after a backslash is
/// not one.
fn next_quote(chars: &[(usize, char)], from: usize, skipping_escaped: bool) -> Option<usize> {
    chars
        .iter()
        .filter(|(at, _)| *at >= from)
        .scan(false, |after_backslash, (at, character)| {
            let escaped = *after_backslash;
            *after_backslash = skipping_escaped && !escaped && *character == '\\';
            Some((*at, *character, escaped))
        })
        .find(|(_, character, escaped)| *character == '"' && !escaped)
        .map(|(at, _, _)| at)
}

/// The nearest quote before byte `before` that no backslash comes before.
fn quote_before(chars: &[(usize, char)], before: usize) -> Option<usize> {
    let backslashes_before = |index: usize| {
        chars[..index]
            .iter()
            .rev()
            .take_while(|(_, character)| *character == '\\')
            .count()
    };
    chars
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, (at, _))| *at < before)
        .find(|(index, (_, character))| *character == '"' && backslashes_before(*index) % 2 == 0)
        .map(|(_, (at, _))| *at)
}

/// The span from `start` to `end` of the line, with the blanks after it, or the blanks before it
/// when none follow.
fn with_blanks_on_one_side(line: &Line, start: usize, end: usize) -> (usize, usize) {
    let is_blank = |character: char| matches!(character, ' ' | '\t');
    let blanks_after = line
        .characters()
        .filter(|(at, _)| *at >= end)
        .take_while(|(_, character)| is_blank(*character))
        .last()
        .map(|(at, character)| at + character.len_utf8());
    if let Some(after) = blanks_after {
        return (start, after);
    }
    let before: Vec<(usize, char)> = line.characters().filter(|(at, _)| *at < start).collect();
    let blanks_before = before
        .iter()
        .rev()
        .take_while(|(_, character)| is_blank(*character))
        .last()
        .map(|(at, _)| *at);
    (blanks_before.unwrap_or(start), end)
}

fn covered_on(line: &Line, start: usize, end: usize) -> Covered {
    Covered {
        start: line.at(start),
        end: line.at(end),
        whole_lines: false,
    }
}
