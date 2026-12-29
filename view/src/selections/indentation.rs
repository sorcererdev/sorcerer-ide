//! How deep a line begins: how wide one level is in a block, and the one rule for a new line, which every action
//! asks that makes one. All of it is said of the text as it is drawn.
//!
//! It goes by the line above and by brackets, and not by a syntax tree: at the moment a line is broken the code
//! does not parse. This is the one place that knows what a language has to do with it.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::iter::{repeat_n, successors};
use std::ops::{ControlFlow, Range};

use sorcerer_ide::protocol::messages::WireBlock;

use crate::color::language_of_file::{Language, language_of_file};
use crate::selections::hidden_indent::HiddenIndent;
use crate::selections::position::Position;
use crate::selections::text::{DocumentText, TAB_WIDTH, column_after};

/// The brackets that a line is indented by, each opening one with its closing one.
const BRACKETS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// One level of indentation. A block has one, found in its text when that arrives. What a person types or shifts in
/// the block does not change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Tab,
    /// So many blanks, at least 1.
    Blanks(usize),
}

impl Level {
    /// That of a block of `file` which has just come with this `text`, of which the blanks that all its lines share as
    /// indentation are `hidden`. Lines of only blanks do not count. It is a tab where the first that is indented
    /// starts with one, and otherwise the commonest step from a line to a deeper one next below it. A step of 1 does
    /// not count, and of two that are as common it is the usual one, or the smaller. Lines with 0, 4, 8, 0, 4 and
    /// 6 have a level of 4. Where no line is deeper than the one above it, it is a tab where a tab is `hidden`, and
    /// otherwise the usual level: 4 blanks for Rust and 2 for the rest.
    pub fn of(text: &str, hidden: &HiddenIndent, file: &str) -> Level {
        let language = language_of_file(file);
        let whole_lines = hidden.first_line().whole_lines_of(text);
        let lines: Vec<&str> = whole_lines
            .filter(|line| !line.trim_matches([' ', '\t', '\r']).is_empty())
            .map(|line| line.strip_prefix(hidden.as_str()).unwrap_or(line))
            .collect();
        let first_indented = lines.iter().find(|line| line.starts_with([' ', '\t']));
        let shows_it = first_indented.copied().unwrap_or(hidden.as_str());
        if shows_it.starts_with('\t') {
            return Level::Tab;
        }
        let usual = match language {
            Some(Language::Rust) => 4,
            _ => 2,
        };
        Level::Blanks(commonest_step_in(&lines, usual, language).unwrap_or(usual))
    }

    /// `indent` with so many `levels` more.
    pub(crate) fn deeper(self, indent: &str, levels: usize) -> String {
        match self {
            Level::Tab => "\t".repeat(levels) + indent,
            Level::Blanks(count) => indent.to_string() + &" ".repeat(count).repeat(levels),
        }
    }

    /// `indent` with one level less, or with nothing where it has no more than that. A tab in it goes whole.
    pub(crate) fn less(self, indent: &str) -> &str {
        match self {
            Level::Tab => indent.strip_prefix('\t').unwrap_or_else(|| {
                let blanks = indent.len() - indent.trim_start_matches(' ').len();
                &indent[blanks.min(TAB_WIDTH)..]
            }),
            Level::Blanks(count) => less_at_the_end(indent, count),
        }
    }

    /// What goes in at `column` to come to the next stop. Stops are a level apart, counted from the left edge: with
    /// a level of 4 it is two blanks at column 6.
    pub(crate) fn up_to_the_next_stop(self, column: usize) -> String {
        match self {
            Level::Tab => "\t".to_string(),
            Level::Blanks(count) => " ".repeat(count - column % count),
        }
    }

    /// What of `indent`, which is not empty, is before the last stop in it: with a level of 4, four of six blanks,
    /// and none of four. A tab is one step.
    pub(crate) fn up_to_the_stop_before(self, indent: &str) -> &str {
        let width = match self {
            Level::Tab => TAB_WIDTH,
            Level::Blanks(count) => count,
        };
        let past_the_stop = (width_of(indent) - 1) % width + 1;
        less_at_the_end(indent, past_the_stop)
    }
}

/// The commonest step of at least 2 columns from one of `lines` to a deeper one next below it. Of two that are as
/// common it is the `usual` one, or else the smaller. `None` where no line is so much deeper.
fn commonest_step_in(lines: &[&str], usual: usize, language: Option<Language>) -> Option<usize> {
    let steps = lines.windows(2).filter_map(|pair| {
        let above = indent_counted_in(pair[0], pair[0].len(), language);
        let below = &pair[1][..pair[1].len() - pair[1].trim_start_matches([' ', '\t']).len()];
        width_of(below).checked_sub(width_of(&above))
    });
    // Nobody indents by 1: that is the ` *` of a comment.
    let counted = steps
        .filter(|step| *step > 1)
        .fold(BTreeMap::new(), |mut counted, step| {
            *counted.entry(step).or_insert(0_usize) += 1;
            counted
        });
    let rank = |(step, count): &(usize, usize)| (*count, *step == usual, Reverse(*step));
    let commonest = counted.into_iter().max_by_key(rank);
    commonest.map(|(step, _)| step)
}

/// `indent` less the tab at its end, or less at most `count` blanks there.
fn less_at_the_end(indent: &str, count: usize) -> &str {
    indent.strip_suffix('\t').unwrap_or_else(|| {
        let blanks = indent.len() - indent.trim_end_matches(' ').len();
        &indent[..indent.len() - blanks.min(count)]
    })
}

/// How many columns `indent` is drawn with.
fn width_of(indent: &str) -> usize {
    indent.chars().fold(0, column_after)
}

/// The lines of a block, for the indentation of others among them.
pub(crate) struct Indentation<'a> {
    text: &'a DocumentText<'a>,
    /// The numbers in the document of the block's lines.
    lines: Range<usize>,
    level: Level,
    language: Option<Language>,
}

/// A place between two lines, for a line that is to be there.
pub(crate) struct NewLine<'a> {
    /// The end of the text above it. `None` where it is the first line of its block.
    pub(crate) above: Option<Position>,
    /// The text that it begins with already, as `}` has when a line is broken before that.
    pub(crate) starts_with: &'a str,
    /// The number of the first line below it.
    pub(crate) below: usize,
}

impl<'a> Indentation<'a> {
    /// That of the block of `at`. `None` where this block is not among `blocks` or shows no text.
    pub(crate) fn around(
        at: Position,
        text: &'a DocumentText<'a>,
        blocks: &[WireBlock],
    ) -> Option<Indentation<'a>> {
        let block = blocks.iter().find(|block| block.number == at.block)?;
        Some(Indentation {
            text,
            lines: text.lines_of_the_block(at.block)?,
            level: text.level_in(at.block)?,
            language: language_of_file(&block.file),
        })
    }

    /// The place right above the line `number`, for an empty line, with `below` as the first line below it.
    pub(crate) fn place_above(&self, number: usize, below: usize) -> NewLine<'static> {
        let above = number
            .checked_sub(1)
            .filter(|above| self.lines.contains(above))
            .and_then(|above| self.text.line(above));
        NewLine {
            above: above.map(|line| line.at(line.end())),
            starts_with: "",
            below,
        }
    }

    /// The indentation of `new`: that of the nearest line above it with text, and one level more where that ends
    /// with an opening bracket, or in YAML with a colon. One that starts with a closing bracket has that of the line
    /// that opened it, or one level less than the line above where no line of the block did. With no
    /// text above it is that of the nearest line below, and with none there it is the left edge.
    ///
    /// Below `if a {` it is one level more than the `if`, and for a `}` there it is that of the `if`.
    pub(crate) fn of(&self, new: &NewLine) -> String {
        let closing = closing_bracket_before_all(new.starts_with);
        closing
            .and_then(|closing| self.of_the_line_that_opened(closing, new.above?))
            .or_else(|| self.after_the_line_above(new.above?, closing))
            .or_else(|| self.of_the_line_below(new.below))
            .unwrap_or_default()
    }

    /// The indentation of the line with the bracket that `closing`, typed behind `above`, closes. `None` where
    /// that is not in the block.
    pub(crate) fn of_the_line_that_opened(&self, closing: char, above: Position) -> Option<String> {
        let opening = opening_of(closing)?;
        let mut lines = self.lines_up_from(above);
        let opened = lines.try_fold(0_usize, |closed, line| {
            let code = code_in(&line.text, self.language);
            let mut marks = code[..line.end].chars().rev();
            let still_closed = marks.try_fold(closed, |closed, mark| match closed {
                0 if mark == opening => ControlFlow::Break(()),
                _ if mark == opening => ControlFlow::Continue(closed - 1),
                _ if mark == closing => ControlFlow::Continue(closed + 1),
                _ => ControlFlow::Continue(closed),
            });
            still_closed.map_break(|()| line.indent(self.language))
        });
        opened.break_value()
    }

    /// Whether `new` begins with a closing bracket and its opening one is the last thing above it, as in `{}`.
    pub(crate) fn is_between_brackets(&self, new: &NewLine) -> bool {
        let opening = closing_bracket_before_all(new.starts_with).and_then(opening_of);
        let above = new
            .above
            .and_then(|above| self.lines_up_from(above).next())
            .and_then(|line| line.last_of_its_code(self.language));
        opening.is_some() && opening == above
    }

    fn after_the_line_above(&self, above: Position, closing: Option<char>) -> Option<String> {
        let above = self.lines_up_from(above).find(WholeLine::has_text)?;
        let indent = above.indent(self.language);
        Some(if above.opens_a_level(self.language) {
            self.level.deeper(&indent, 1)
        } else if closing.is_some() {
            self.level.less(&indent).to_string()
        } else {
            indent
        })
    }

    fn of_the_line_below(&self, below: usize) -> Option<String> {
        let mut lines = self.lines.clone().filter(|number| *number >= below);
        let indent = lines.find_map(|number| self.indent_of(number))?;
        Some(indent.to_string())
    }

    /// The blanks that the line `number` is drawn with at its start. `None` for a line of only blanks, and for one that
    /// is begun in the block above: its blanks are inside that line.
    fn indent_of(&self, number: usize) -> Option<&'a str> {
        let line = self.text.line(number)?;
        let is_whole = !self.text.is_begun_above(number);
        (is_whole && line.has_text()).then(|| line.into_drawn_indent())
    }

    /// The line of `end` up to there, and then the lines of the block above it, the nearest first.
    fn lines_up_from(&self, end: Position) -> impl Iterator<Item = WholeLine> + '_ {
        let first = self.text.number_of_line_at(end);
        let first = first.and_then(|number| self.whole_line(number, Some(end.byte)));
        successors(first, |below| {
            let number = below.first.checked_sub(1)?;
            let is_in_the_block = self.lines.contains(&number);
            is_in_the_block.then(|| self.whole_line(number, None))?
        })
    }

    /// The line `number` with what other blocks have of it, up to the byte `end` of its block, or all of it.
    fn whole_line(&self, number: usize, end: Option<usize>) -> Option<WholeLine> {
        let is_begun_above = |number: &usize| self.text.is_begun_above(*number);
        let first = (0..=number).rev().find(|number| !is_begun_above(number))?;
        let goes_on = (number + 1..self.text.line_count()).take_while(is_begun_above);
        let drawn = |number: usize| Some(self.text.line(number)?.into_drawn_text());
        let before: String = (first..number).filter_map(drawn).collect();
        let behind: String = goes_on.filter_map(drawn).collect();
        let line = self.text.line(number)?;
        let up_to = end.map(|end| end.clamp(line.edge(), line.end()) - line.edge());
        let text = before.clone() + line.drawn_text() + &behind;
        Some(WholeLine {
            end: up_to.map_or(text.len(), |up_to| before.len() + up_to),
            text,
            first,
        })
    }
}

/// A line as it is drawn, also where two blocks have a part of it each.
struct WholeLine {
    text: String,
    /// Up to where it is above a place that is asked about.
    end: usize,
    /// The number of the line that it begins with.
    first: usize,
}

impl WholeLine {
    fn has_text(&self) -> bool {
        !self.text[..self.end].trim_matches([' ', '\t']).is_empty()
    }

    fn indent(&self, language: Option<Language>) -> String {
        indent_counted_in(&self.text, self.end, language)
    }

    /// The last character of its code that is no blank: the `{` of `if a { // why`.
    fn last_of_its_code(&self, language: Option<Language>) -> Option<char> {
        let code = code_in(&self.text, language);
        code[..self.end].trim_end().chars().next_back()
    }

    fn opens_a_level(&self, language: Option<Language>) -> bool {
        self.last_of_its_code(language).is_some_and(|last| {
            let is_a_key = last == ':' && language == Some(Language::Yaml);
            is_a_key || BRACKETS.iter().any(|(opening, _)| *opening == last)
        })
    }
}

/// The indentation that `line`, up to its byte `end`, counts with for the lines below it: the blanks at its start,
/// and in YAML, where a key behind a dash begins a mapping, blanks up to that key. `  - with:` counts with four and
/// `  - a` with two.
fn indent_counted_in(line: &str, end: usize, language: Option<Language>) -> String {
    let text = line[..end].trim_start_matches([' ', '\t']);
    let blanks = end - text.len();
    let up_to_the_key = match language {
        Some(Language::Yaml) => length_before_a_key(&code_in(line, language)[blanks..end]),
        _ => None,
    };
    line[..blanks].to_string() + &" ".repeat(up_to_the_key.unwrap_or(0))
}

/// How many bytes `code` has before its first key, where that is behind a dash: 2 for `- a: b`, and 4 for `- - a:`.
fn length_before_a_key(code: &str) -> Option<usize> {
    let behind = code.strip_prefix("- ")?.trim_start_matches(' ');
    let length = code.len() - behind.len();
    let begins_with_a_key = !behind.starts_with(['{', '['])
        && (behind.contains(": ") || behind.trim_end().ends_with(':'));
    let further = length_before_a_key(behind).or(begins_with_a_key.then_some(0))?;
    Some(length + further)
}

fn opening_of(closing: char) -> Option<char> {
    let pair = BRACKETS.iter().find(|(_, close)| *close == closing);
    pair.map(|(opening, _)| *opening)
}

/// The closing bracket that `text` begins with, blanks before it not counted.
pub(crate) fn closing_bracket_before_all(text: &str) -> Option<char> {
    let first = text.trim_start_matches([' ', '\t']).chars().next()?;
    opening_of(first).map(|_| first)
}

/// `line` with blanks for its comment, and quotes for all of a string or a character between quotes: so a
/// bracket in one of these is none. It is as long as the line is.
///
/// `f("{"); // see (` is `f(""");         `. A string that does not end on the line is read as code.
fn code_in(line: &str, language: Option<Language>) -> String {
    let mut code = String::with_capacity(line.len());
    while let Some(next) = line[code.len()..].chars().next() {
        let (before, rest) = line.split_at(code.len());
        if begins_a_comment(rest, before, language) {
            code.extend(repeat_n(' ', rest.len()));
        } else if let Some(length) = length_between_quotes(rest) {
            code.extend(repeat_n('"', length));
        } else {
            code.push(next);
        }
    }
    code
}

/// Whether `rest`, which `before` is in front of on its line, is a comment.
fn begins_a_comment(rest: &str, before: &str, language: Option<Language>) -> bool {
    match language {
        Some(Language::Rust) => rest.starts_with("//"),
        Some(Language::Toml) => rest.starts_with('#'),
        // In `a#b` it is a character like any other.
        Some(Language::Yaml) => {
            rest.starts_with('#') && (before.is_empty() || before.ends_with([' ', '\t']))
        }
        Some(Language::Json | Language::Markdown) | None => false,
    }
}

/// How long the string or the character between quotes is that `rest` begins with, its quotes too: 3 for `"a" b` and
/// for `'{'`. `None` for a quote that is not closed, and for one of a lifetime, as in `&'a str`.
fn length_between_quotes(rest: &str) -> Option<usize> {
    let behind = |quote| rest.strip_prefix(quote);
    if let Some(text) = behind('"') {
        return Some(1 + end_of_a_string(text)?);
    }
    let mut character = behind('\'')?.char_indices();
    let (_, first) = character.next()?;
    let escaped = if first == '\\' {
        character.next()
    } else {
        None
    };
    let (closing, _) = match escaped {
        Some(_) => character.find(|(_, one)| *one == '\'')?,
        None => character.next().filter(|(_, one)| *one == '\'')?,
    };
    Some(1 + closing + 1)
}

/// Where a string ends that `text` is behind the first quote of, past its last one.
fn end_of_a_string(text: &str) -> Option<usize> {
    let mut is_escaped = false;
    text.char_indices().find_map(|(at, character)| {
        let ends = character == '"' && !is_escaped;
        is_escaped = character == '\\' && !is_escaped;
        ends.then_some(at + 1)
    })
}
