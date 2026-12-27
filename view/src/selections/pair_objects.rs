//! The text in or around a pair of marks: brackets, which nest and may span lines, and quotes,
//! which are looked for on the head's line.

use std::ops::ControlFlow;

use crate::actions::action::Pair;
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::spots::Spot;
use crate::selections::text::{DocumentText, Line};
use crate::selections::whole_lines::whole_lines;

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

/// The two marks of a kind of bracket.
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
        self.marks_up_to(from, text)
            .scan(0usize, move |closed, mark| {
                Some(if !mark.opens && mark.spot != from {
                    *closed += 1;
                    None
                } else if mark.opens && *closed > 0 {
                    *closed -= 1;
                    None
                } else if mark.opens {
                    Some(mark.spot)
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

    /// The first bracket after `spot`, when it is an opening one. A closing one first means the
    /// next pair is not to be found.
    fn first_opening_after(self, spot: Spot, text: &DocumentText) -> Option<Spot> {
        self.marks_after(spot, text)
            .next()
            .filter(|mark| mark.opens)
            .map(|mark| mark.spot)
    }

    /// The closing bracket that goes with the opening one at `opening`, with the pairs between
    /// them counted.
    fn closing_of(self, opening: Spot, text: &DocumentText) -> Option<Spot> {
        self.marks_after(opening, text)
            .try_fold(1usize, |depth, mark| match (mark.opens, depth) {
                (true, _) => ControlFlow::Continue(depth + 1),
                (false, 1) => ControlFlow::Break(mark.spot),
                (false, _) => ControlFlow::Continue(depth - 1),
            })
            .break_value()
    }

    /// The brackets of this kind from the start of the block up to `from`, the nearest first. Each
    /// line is read when it is reached, so a search that ends near the head reads only the lines
    /// it passes.
    fn marks_up_to<'a>(
        self,
        from: Spot,
        text: &'a DocumentText,
    ) -> impl Iterator<Item = Mark> + 'a {
        let block = from.position().block;
        (0..=from.line_number())
            .rev()
            .map_while(move |number| line_of_block(number, block, text))
            .flat_map(move |line| self.marks_on(&line, text).into_iter().rev())
            .skip_while(move |mark| place(mark.spot) > place(from))
    }

    /// The brackets of this kind after `spot` to the end of its block, in order, each line read
    /// when it is reached.
    fn marks_after<'a>(
        self,
        spot: Spot,
        text: &'a DocumentText,
    ) -> impl Iterator<Item = Mark> + 'a {
        let block = spot.position().block;
        (spot.line_number()..)
            .map_while(move |number| line_of_block(number, block, text))
            .flat_map(move |line| self.marks_on(&line, text))
            .skip_while(move |mark| place(mark.spot) <= place(spot))
    }

    /// The brackets of this kind on `line`, each with its byte and whether it opens, in order. A
    /// bracket is no mark when a backslash is before it, as in `\)`; when it stands alone between
    /// single quotes, as in `')'`; or when it is in a string, as in `f("1) foo")`. A line whose
    /// quotes do not come in pairs has no strings: the reference editor does not tell where they
    /// are either.
    fn marks_on(self, line: &Line, text: &DocumentText) -> Vec<Mark> {
        let characters = characters_with_escapes(line);
        let quotes_come_in_pairs = characters
            .iter()
            .filter(|(_, character, escaped)| *character == '"' && !escaped)
            .count()
            % 2
            == 0;
        let character_at = |index: Option<usize>| {
            index
                .and_then(|index| characters.get(index))
                .map(|(_, character, _)| *character)
        };
        characters
            .iter()
            .enumerate()
            .scan(false, |in_string, (index, (at, character, escaped))| {
                if *character == '"' && !escaped && quotes_come_in_pairs {
                    *in_string = !*in_string;
                    return Some(None);
                }
                let alone_in_single_quotes = character_at(index.checked_sub(1)) == Some('\'')
                    && character_at(Some(index + 1)) == Some('\'');
                let counts = !escaped && !*in_string && !alone_in_single_quotes;
                Some(
                    counts
                        .then(|| self.opens(*character))
                        .flatten()
                        .and_then(|opens| {
                            Some(Mark {
                                spot: Spot::of(line.at(*at), text)?,
                                opens,
                            })
                        }),
                )
            })
            .flatten()
            .collect()
    }

    /// Whether `character` opens (`Some(true)`) or closes (`Some(false)`) a pair of this kind;
    /// `None` when it is neither.
    fn opens(self, character: char) -> Option<bool> {
        if character == self.open {
            Some(true)
        } else if character == self.close {
            Some(false)
        } else {
            None
        }
    }
}

/// The characters of `line`, each with its byte and whether an odd number of backslashes come right
/// before it.
fn characters_with_escapes(line: &Line) -> Vec<(usize, char, bool)> {
    line.characters()
        .scan(false, |after_a_backslash, (at, character)| {
            let escaped = *after_a_backslash;
            *after_a_backslash = !escaped && character == '\\';
            Some((at, character, escaped))
        })
        .collect()
}

/// One bracket of the kind sought: where it is and whether it opens.
#[derive(Clone, Copy)]
struct Mark {
    spot: Spot,
    opens: bool,
}

/// Line `number` of the document, when it is a line of `block`. A pair never goes over the edge of
/// a block.
fn line_of_block<'a>(number: usize, block: u64, text: &DocumentText<'a>) -> Option<Line<'a>> {
    text.line(number)
        .filter(|line| line.at(line.start()).block == block)
}

/// Where a spot is in the text, for putting spots in order: its line, then its byte.
fn place(spot: Spot) -> (usize, usize) {
    (spot.line_number(), spot.position().byte)
}

/// What is inside a pair of brackets: from the place after the opening one, or the next line's
/// start when it ends its line, to the closing one, or the start of its line when only blanks are
/// before it. With both it is whole lines, as a block of code is. `None` if it cannot be read.
fn inside_brackets(open: Spot, close: Spot, text: &DocumentText) -> Option<Covered> {
    let after_open = open.next(text)?;
    let opening_ends_its_line = after_open.character(text).is_none();
    let closing_line = text.line(close.line_number())?;
    let closing_begins_its_line = closing_line.first_non_blank() >= close.position().byte;
    if opening_ends_its_line && closing_begins_its_line {
        return lines_between(open, close, text);
    }
    let start = if opening_ends_its_line {
        after_open.next(text)?
    } else {
        after_open
    };
    let end = if closing_begins_its_line {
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

/// The lines between the line of `open` and the line of `close`, as whole lines. With none between
/// them, an empty range at the start of the closing line: in `{\n    x\n}` it is 2 to 8, and in `{\n}`
/// it is 2 to 2.
fn lines_between(open: Spot, close: Spot, text: &DocumentText) -> Option<Covered> {
    let first = open.line_number() + 1;
    match close
        .line_number()
        .checked_sub(1)
        .filter(|last| *last >= first)
    {
        Some(last) => whole_lines(first, last, text),
        None => {
            let closing_line = text.line(close.line_number())?;
            let start = closing_line.at(closing_line.start());
            Some(Covered {
                start,
                end: start,
                whole_lines: true,
            })
        }
    }
}

/// The bytes of the opening and the closing quote of the string `byte` is in or on.
///
/// On a quote, the line is read from its start, a quote and the one after it making a string, and
/// the string that has the quote is the one. Away from a quote, a head is in the string that has
/// the nearest quote before it as its opening one, or, with none before it, the line's first
/// quote; the text between two strings is such a string. The closing quote is the next one that
/// no backslash comes before. The line is read once, however many strings it has.
fn quotes_around(line: &Line, byte: usize) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = line.characters().collect();
    let on_a_quote = chars
        .iter()
        .any(|(at, character)| *at == byte && *character == '"');
    let (open, close) = if on_a_quote {
        strings_of(&chars)
            .find(|(_, close)| chars[*close].0 >= byte)
            .filter(|(open, _)| chars[*open].0 <= byte)?
    } else {
        let open = quote_before(&chars, byte).or_else(|| first_quote_from(&chars, 0))?;
        (open, closing_quote_from(&chars, open + 1)?)
    };
    Some((chars[open].0, chars[close].0))
}

/// The strings of a line, in order, as the indexes of their opening and closing quotes: the first
/// quote and the closing one after it, then the same again from the character after.
fn strings_of(chars: &[(usize, char)]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let string_from = move |from: usize| {
        let open = first_quote_from(chars, from)?;
        Some((open, closing_quote_from(chars, open + 1)?))
    };
    std::iter::successors(string_from(0), move |(_, close)| string_from(close + 1))
}

/// The index of the first quote at or after index `from`.
fn first_quote_from(chars: &[(usize, char)], from: usize) -> Option<usize> {
    let rest = chars.get(from..)?;
    rest.iter()
        .position(|(_, character)| *character == '"')
        .map(|found| from + found)
}

/// The index of the first quote at or after index `from` that no backslash comes before.
fn closing_quote_from(chars: &[(usize, char)], from: usize) -> Option<usize> {
    let rest = chars.get(from..)?;
    rest.iter()
        .scan(false, |after_a_backslash, (_, character)| {
            let escaped = *after_a_backslash;
            *after_a_backslash = !escaped && *character == '\\';
            Some((*character, escaped))
        })
        .position(|(character, escaped)| character == '"' && !escaped)
        .map(|found| from + found)
}

/// The index of the nearest quote before byte `before` that no backslash comes before.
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
        .map(|(index, _)| index)
}

/// The span from `start` to `end` of the line, with the blanks after it, or the blanks before it
/// when none follow. A blank here is a space or a tab, as for the line's first non-blank.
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
