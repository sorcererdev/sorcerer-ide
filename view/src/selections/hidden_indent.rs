//! The indentation that a block hides, so that it is drawn from the left edge.

/// The run of blanks that every line of a block starts with, lines of only blanks not counted. It is in the
/// file and is not drawn.
///
/// In `    fn now() {`, `        1`, an empty line and `    }` it is four blanks, and the lines are drawn as
/// `fn now() {`, `    1`, nothing and `}`. A block with a line at column 0 hides nothing.
///
/// It is found in the text once, when that arrives, and is the block's from then on: a line of the file is the
/// hidden blanks and the line as it is drawn. What a person types in the block does not change it. With the `fn`
/// taken out, the first line is drawn with the blank that was behind that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenIndent {
    blanks: String,
    first_line: FirstLine,
}

impl HiddenIndent {
    /// That of `text`, or `before` where every line is blank and the block had one: a `c c` on its only line
    /// leaves the block where it was. A block that was never seen with text has the blanks its blank lines
    /// share.
    pub fn of(text: &str, first_line: FirstLine, before: Option<&HiddenIndent>) -> HiddenIndent {
        let lines = || first_line.whole_lines_of(text).map(blanks_at_the_start);
        let with_text = lines()
            .filter(|(blanks, line)| blanks.len() < line.len())
            .map(|(blanks, _)| blanks);
        let blanks = shared(with_text)
            .or_else(|| before.map(HiddenIndent::as_str))
            .or_else(|| shared(lines().map(|(blanks, _)| blanks)))
            .unwrap_or_default();
        HiddenIndent {
            blanks: blanks.to_string(),
            first_line,
        }
    }

    /// The same for `text`, or `None` where a line with text does not start with it, so that it cannot go on being
    /// hidden.
    pub(crate) fn still_in(&self, text: &str, first_line: FirstLine) -> Option<HiddenIndent> {
        let mut lines = first_line.whole_lines_of(text).map(blanks_at_the_start);
        let is_in_every_line = lines
            .all(|(blanks, line)| blanks.len() == line.len() || blanks.starts_with(&self.blanks));
        is_in_every_line.then(|| HiddenIndent {
            blanks: self.blanks.clone(),
            first_line,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.blanks
    }

    pub(crate) fn first_line(&self) -> FirstLine {
        self.first_line
    }

    /// How many bytes of `line`, which starts at the byte `start` of the block, are hidden: all of this at the start
    /// of a line with text, and of a line of blanks as much as it has. Of four blanks, a line of two has two. A
    /// first line that is begun in the block above has none.
    pub(crate) fn length_in(&self, line: &str, start: usize) -> usize {
        if start == 0 && self.first_line == FirstLine::BegunAbove {
            return 0;
        }
        start_of_both(&self.blanks, line).len()
    }

    /// The lines of `drawn` as they are in the file: this before each that has something on it. A line with nothing
    /// on it stays empty. With four blanks hidden, `a\n\nb` is `    a\n\n    b`.
    pub(crate) fn before_the_lines_of(&self, drawn: &str) -> String {
        let lines = drawn.split_inclusive('\n');
        lines
            .flat_map(|line| {
                let is_empty = line.trim_end_matches(['\r', '\n']).is_empty();
                [if is_empty { "" } else { self.as_str() }, line]
            })
            .collect()
    }

    /// `text` as it is drawn, `text` beginning at the start of a line, the byte `start` of the block: each line
    /// without what is hidden of it.
    pub(crate) fn taken_from(&self, text: &str, start: usize) -> String {
        let mut start = start;
        let lines = text.split_inclusive('\n');
        lines
            .map(|line| {
                let hidden = self.length_in(line, start);
                start += line.len();
                &line[hidden..]
            })
            .collect()
    }
}

/// Whether the first line of a block is a whole one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FirstLine {
    #[default]
    Whole,
    /// It goes on with the last line of the block above, as after `    fn Z` there `) {` does. What blanks it
    /// starts with are inside that line, so none is hidden, and they say nothing of the indentation.
    BegunAbove,
}

impl FirstLine {
    /// The lines of `text` that have their start in it.
    pub(crate) fn whole_lines_of(self, text: &str) -> impl Iterator<Item = &str> {
        text.lines().skip(match self {
            FirstLine::Whole => 0,
            FirstLine::BegunAbove => 1,
        })
    }
}

/// The blanks that `line` starts with, and all of it. A `\r` at its end is no part of it.
fn blanks_at_the_start(line: &str) -> (&str, &str) {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let text = line.trim_start_matches([' ', '\t']);
    (&line[..line.len() - text.len()], line)
}

/// What all of `blanks` start with, or `None` where there are none.
fn shared<'a>(blanks: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    blanks.reduce(start_of_both)
}

/// The blanks that `one` and `other` both start with, `one` being blanks and nothing else.
fn start_of_both<'a>(one: &'a str, other: &str) -> &'a str {
    let same = one.bytes().zip(other.bytes());
    &one[..same.take_while(|(one, other)| one == other).count()]
}
