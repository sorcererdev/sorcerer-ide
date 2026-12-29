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
pub struct HiddenIndent(String);

impl HiddenIndent {
    /// That of `text`, or `before` where every line is blank and the block had one: a `c c` on its only line
    /// leaves the block where it was. A block that was never seen with text has the blanks its blank lines
    /// share.
    pub fn of(text: &str, before: Option<&HiddenIndent>) -> HiddenIndent {
        let lines = || text.lines().map(blanks_at_the_start);
        let with_text = lines()
            .filter(|(blanks, line)| blanks.len() < line.len())
            .map(|(blanks, _)| blanks);
        shared(with_text)
            .map(|blanks| HiddenIndent(blanks.to_string()))
            .or_else(|| before.cloned())
            .or_else(|| {
                let of_the_blank_lines = shared(lines().map(|(blanks, _)| blanks))?;
                Some(HiddenIndent(of_the_blank_lines.to_string()))
            })
            .unwrap_or_default()
    }

    /// Whether every line of `text` with text starts with it, so that it can go on being hidden.
    pub(crate) fn is_in_every_line_of(&self, text: &str) -> bool {
        let mut lines = text.lines().map(blanks_at_the_start);
        lines.all(|(blanks, line)| blanks.len() == line.len() || blanks.starts_with(&self.0))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// How many bytes of `line` are hidden: all of this at the start of a line with text, and of a line of
    /// blanks as much as it has. Of four blanks, a line of two has two.
    pub(crate) fn length_in(&self, line: &str) -> usize {
        start_of_both(&self.0, line).len()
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

    /// `text` as it is drawn, `text` beginning at the start of a line: each line without what is hidden of it.
    pub(crate) fn taken_from(&self, text: &str) -> String {
        let lines = text.split_inclusive('\n');
        lines.map(|line| &line[self.length_in(line)..]).collect()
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
