//! An edit of the text as it is drawn, turned into the edits of the file that do the same.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::edits::{Landing, MadeOf, Replaced};
use crate::actions::last_line::line_end_of;
use crate::actions::over_blocks::{Beyond, OverBlocks};
use crate::selections::hidden_indent::{FirstLine, HiddenIndent};
use crate::selections::position::Position;
use crate::selections::text::DocumentText;

/// An edit of blocks that hide an indentation, and what it is in the file.
///
/// A line of the file is what is hidden and the line as it is drawn, and a line with nothing drawn on it is
/// empty in the file. So the lines that an edit touches are put together as they are drawn after it, and then
/// written as lines of the file. With four blanks hidden, `x` typed on an empty line is `    x`, and the `}` of
/// `    }` taken out takes the four blanks with it.
///
/// An edit from one block into its neighbor leaves one line of the two in the same way: from the name of `fn a`
/// up to that of `fn b` nothing stays of what is hidden before the second `fn`.
pub(crate) struct InTheFile<'a> {
    /// The edit in the file, a part for each block.
    pub(crate) replaced: Vec<Replaced>,
    /// The block and the bytes of it that the edit was asked for, where it begins.
    asked: (u64, Range<usize>),
    /// The last block, where the edit is over more than one and leaves some of that.
    goes_on_below: Option<u64>,
    drawn: Drawn<'a>,
    /// What is drawn behind that on the line it ends on.
    behind: &'a str,
    /// What is hidden of that line, where nothing is drawn on it before `behind`.
    hidden_behind: &'a str,
}

impl<'a> InTheFile<'a> {
    /// `over`, an edit of the `text` as it is drawn, in the file. `None` where one of its blocks is not there.
    pub(crate) fn of(
        over: OverBlocks,
        text: &DocumentText<'a>,
        blocks: &'a [WireBlock],
    ) -> Option<InTheFile<'a>> {
        let (first, last) = (over.edits.first()?, over.edits.last()?);
        let above = Ground::of(first.block, text, blocks)?;
        let below = Ground::of(last.block, text, blocks)?;
        let drawn = Drawn::after(&over.edits, above);
        let end = End::at(up_to(&over, &drawn, below), below, &drawn);
        let goes_on_below = over.edits.len() > 1 && end.byte < below.text.len();
        let edit = InTheFile {
            replaced: Vec::new(),
            asked: (first.block, first.bytes.clone()),
            goes_on_below: goes_on_below.then_some(last.block),
            drawn,
            behind: end.behind,
            hidden_behind: below.hidden.as_str(),
        };
        let replaced = edit.parts(over.edits, above, end.byte);
        Some(InTheFile { replaced, ..edit })
    }

    /// `edits`, one for each block, as they are in the file. `above` is the text of the first block, and in the last
    /// one they go up to `end`. The blanks that are hidden right before `behind` are put in the block of that.
    fn parts(&self, edits: Vec<Replaced>, above: Ground, end: usize) -> Vec<Replaced> {
        let last = edits.len() - 1;
        let mut texts = vec![String::new(); edits.len()];
        texts[0] = self.drawn.in_the_file();
        texts[last].push_str(self.hidden_at_the_end());
        let start = self.take_out_what_stays(&mut texts[0], above);
        let part = |(index, (edit, text)): (usize, (Replaced, String))| Replaced {
            block: edit.block,
            bytes: Range {
                start: if index == 0 { start } else { 0 },
                end: if index == last { end } else { edit.bytes.end },
            },
            text,
            made_of: if index < last && self.goes_on_below.is_some() {
                MadeOf::GoesOnBelow
            } else {
                edit.made_of
            },
        };
        let parts = edits.into_iter().zip(texts).enumerate();
        parts.map(part).collect()
    }

    /// Where the edit starts in its first block, of which `above` is the text. That is where it was asked for, and
    /// what is before that on its line goes out of `first_text`, as it is in the file already. Where those blanks
    /// are not to stay, it is the start of the line.
    fn take_out_what_stays(&self, first_text: &mut String, above: Ground) -> usize {
        let asked = self.asked.1.start;
        let line = DrawnLine::at(asked, above);
        let before_it = &above.text[line.start..asked];
        if first_text.starts_with(before_it) {
            first_text.drain(..before_it.len());
            asked
        } else {
            line.start
        }
    }

    /// What is hidden right before `behind`.
    fn hidden_at_the_end(&self) -> &'a str {
        if self.drawn.leaves_a_line_begun() || self.behind.is_empty() {
            ""
        } else {
            self.hidden_behind
        }
    }

    /// Whether `landing` is where this edit was asked for.
    pub(crate) fn has(&self, landing: &Landing) -> bool {
        let (block, bytes) = &self.asked;
        *block == landing.at.block && (bytes.start..=bytes.end).contains(&landing.at.byte)
    }

    /// `landing`, which goes back over drawn text, going back over that of the file: for `a\nb` with four
    /// blanks hidden, 2 back to the line end is 6 back. One on a line that is all in the block below is there.
    pub(crate) fn landing(&self, landing: Landing) -> Landing {
        let whole = self.drawn.text.len();
        let back_to = whole.saturating_sub(landing.back);
        let is_on_the_last_line = back_to == whole && !self.drawn.leaves_a_line_begun();
        match self.goes_on_below {
            Some(block) if is_on_the_last_line => Landing {
                at: Position { block, byte: 0 },
                ..landing
            },
            _ => Landing {
                back: self.length_behind(self.drawn.text.floor_char_boundary(back_to)),
                ..landing
            },
        }
    }

    /// How many bytes this puts in the first block behind `byte` of what is drawn. The start of a line with
    /// something on it is behind the blanks that are hidden there.
    fn length_behind(&self, byte: usize) -> usize {
        let hidden_at_the_end = match self.goes_on_below {
            Some(_) => "",
            None => self.hidden_at_the_end(),
        };
        let whole = self.drawn.in_the_file().len() + hidden_at_the_end.len();
        let (before, after) = self.drawn.divided_at(byte);
        let hidden_there = if after.is_empty() {
            hidden_at_the_end
        } else if before.leaves_a_line_begun() || after.starts_with(['\n', '\r']) {
            ""
        } else {
            self.drawn.hidden.as_str()
        };
        whole - before.in_the_file().len() - hidden_there.len()
    }
}

/// Up to where `over`, which leaves `drawn` before it, goes in its last block, of which `below` is the text.
///
/// Where the person's stretch goes on in a block that is no neighbor, the two lines do not meet in the file. So
/// the line that is left above keeps the line end it has. It is left where something is drawn on it, and where
/// a person is to type on it.
fn up_to(over: &OverBlocks, drawn: &Drawn, below: Ground) -> usize {
    let (first, last) = (&over.edits[0], &over.edits[over.edits.len() - 1]);
    let is_to_type_on = first.made_of == MadeOf::Characters && over.above == Beyond::Nothing;
    let leaves_a_line = drawn.leaves_a_line_begun() || is_to_type_on;
    if over.below == Beyond::TextThatIsApart && leaves_a_line {
        last.bytes.end - line_end_of(below.text).map_or(0, str::len)
    } else {
        last.bytes.end
    }
}

/// What is drawn after an edit from the start of its first line up to the end of its text.
struct Drawn<'a> {
    text: String,
    /// Whether the first line of that is a whole one, or is begun in the block above.
    first_line: FirstLine,
    /// What is hidden of its lines.
    hidden: &'a HiddenIndent,
}

impl<'a> Drawn<'a> {
    /// What `edits`, which are one stretch, leave of the text `above`, that of the first of them, and put in.
    fn after(edits: &[Replaced], above: Ground<'a>) -> Drawn<'a> {
        let asked = edits[0].bytes.start;
        let line = DrawnLine::at(asked, above);
        let before = &above.text[line.edge.min(asked)..asked];
        let put_in = edits.iter().map(|edit| edit.text.as_str());
        Drawn {
            text: std::iter::once(before).chain(put_in).collect(),
            first_line: line.is_whole,
            hidden: above.hidden,
        }
    }

    /// Whether something is on the line that what comes behind goes on with.
    fn leaves_a_line_begun(&self) -> bool {
        if self.text.is_empty() {
            self.first_line == FirstLine::BegunAbove
        } else {
            !self.text.ends_with('\n')
        }
    }

    fn in_the_file(&self) -> String {
        let after_the_first_line = self.text.find('\n').map_or(self.text.len(), |at| at + 1);
        let (as_it_is, whole_lines) = match self.first_line {
            FirstLine::Whole => ("", self.text.as_str()),
            FirstLine::BegunAbove => self.text.split_at(after_the_first_line),
        };
        as_it_is.to_string() + &self.hidden.before_the_lines_of(whole_lines)
    }

    /// The part of it up to `byte`, and the text of the rest.
    fn divided_at(&self, byte: usize) -> (Drawn<'a>, &str) {
        let (before, after) = self.text.split_at(byte);
        let before = Drawn {
            text: before.to_string(),
            ..*self
        };
        (before, after)
    }
}

/// Where an edit ends in the file.
struct End<'a> {
    byte: usize,
    /// What is drawn there on the line that goes on.
    behind: &'a str,
}

impl<'a> End<'a> {
    /// The end of an edit that was asked for up to `byte` of `ground`, and that leaves `drawn` before it. At the
    /// start of a whole line, where `drawn` leaves no line begun, that line is not touched. Otherwise what is drawn
    /// of it goes on behind `drawn`, and what is hidden of it goes.
    fn at(byte: usize, ground: Ground<'a>, drawn: &Drawn) -> End<'a> {
        let last = DrawnLine::at(byte, ground);
        let is_at_a_whole_line = byte == last.start && last.is_whole == FirstLine::Whole;
        if is_at_a_whole_line && !drawn.leaves_a_line_begun() {
            return End { byte, behind: "" };
        }
        let byte = byte.max(last.edge);
        End {
            byte,
            behind: &ground.text[byte..last.end.max(byte)],
        }
    }
}

/// The text of a block, and the indentation of it that is hidden.
#[derive(Clone, Copy)]
struct Ground<'a> {
    text: &'a str,
    hidden: &'a HiddenIndent,
}

impl<'a> Ground<'a> {
    fn of(number: u64, text: &DocumentText<'a>, blocks: &'a [WireBlock]) -> Option<Ground<'a>> {
        let block = blocks.iter().find(|block| block.number == number)?;
        Some(Ground {
            text: &block.text,
            hidden: text.hidden_in(number)?,
        })
    }
}

/// The bytes of one line of a block's text.
struct DrawnLine {
    start: usize,
    /// Where it is drawn from.
    edge: usize,
    /// Where its line end is.
    end: usize,
    is_whole: FirstLine,
}

impl DrawnLine {
    /// The line of `ground` that `byte` is on.
    fn at(byte: usize, ground: Ground) -> DrawnLine {
        let start = ground.text[..byte]
            .rfind('\n')
            .map_or(0, |line_end| line_end + 1);
        let line = ground.text[start..].split('\n').next().unwrap_or_default();
        let line = line.strip_suffix('\r').unwrap_or(line);
        DrawnLine {
            start,
            edge: start + ground.hidden.length_in(line, start),
            end: start + line.len(),
            is_whole: if start == 0 {
                ground.hidden.first_line()
            } else {
                FirstLine::Whole
            },
        }
    }
}
