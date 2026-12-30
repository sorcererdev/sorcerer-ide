//! A selection: where it began, where its cursor is, and what it covers.

use crate::actions::action::End;
use crate::keys::mapping::{Covers, Rests};
use crate::keys::settings_in_force::InForce;
use crate::selections::following::{TextAtThePlace, position_after};
use crate::selections::position::Position;
use crate::selections::row_of_text::RowOfText;
use crate::selections::text::DocumentText;
use crate::selections::through_the_list::ThroughTheList;
use crate::selections::whole_lines::whole_lines_between;
use sorcerer_ide::protocol::messages::WireBlockChange;

/// A stretch of text from an anchor, which stays, to a head, which moves and is where the cursor
/// is drawn. The head may be before the anchor. An empty selection has both in one place: it is a
/// cursor and nothing more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    anchor: Position,
    head: Position,
    /// `None` when it is the column the head is at.
    wanted: Option<WantedColumn>,
}

/// The column a head goes to on each line it comes to, or to the line's end where that is nearer.
/// So a cursor at column 16 comes back to it after a line of five characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WantedColumn {
    /// A column counted as the line is drawn.
    Drawn(usize),
    /// The end of the line, however long it is.
    LineEnd,
}

impl WantedColumn {
    /// The place on `row` that a head goes to which wants it: column 16 of a row of five characters is the end of that
    /// row, and so is the line's end, whether the line goes on or not.
    pub(crate) fn on_row(self, row: &RowOfText) -> Position {
        row.at(match self {
            WantedColumn::Drawn(column) => row.byte_at(column),
            WantedColumn::LineEnd => row.end(),
        })
    }

    /// The same on the line `number` of `text`: a column is one of the line's first row, and the line's end that of the
    /// whole line. `None` where there is no such line.
    pub(crate) fn on_line(self, number: usize, text: &DocumentText) -> Option<Position> {
        match self {
            WantedColumn::Drawn(_) => {
                let row = text.text_row(text.first_row_of(number)?)?;
                Some(self.on_row(&row))
            }
            WantedColumn::LineEnd => text.line(number).map(|line| line.at(line.end())),
        }
    }
}

/// The text a selection covers: from `start` up to `end`, `start` being the nearer to the
/// document's top. `whole_lines` says that it was made of lines and not of characters.
///
/// Line 36 of version A of `fixed_clock.rs` as a whole line is 1020 to 1038.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Covered {
    pub start: Position,
    pub end: Position,
    pub whole_lines: bool,
}

impl Covered {
    /// No text, at `position`: what a cursor and nothing more covers.
    pub(crate) fn nothing_at(position: Position) -> Covered {
        Covered {
            start: position,
            end: position,
            whole_lines: false,
        }
    }

    /// Whether it covers no text, as the inside of `()` does.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// What it covers in the block it starts in, as that is in the file: `b\n` where it goes from the last line of
    /// `a\nb\n` into the block below.
    pub(crate) fn in_its_first_block<'a>(&self, text: &DocumentText<'a>) -> &'a str {
        let pieces = text.pieces_between(self.start, self.end);
        let there = pieces
            .iter()
            .find(|piece| piece.at.block == self.start.block);
        there.map_or("", |piece| piece.text)
    }

    /// What is left of it once others have made `changes`, or `None` when they took all of it out or
    /// put something else in its place. Of 1033 to 1037 with 1030 to 1035 taken out it is 1030 to 1032.
    pub(crate) fn left_after(&self, changes: &[WireBlockChange]) -> Option<Covered> {
        let left = Covered {
            start: position_after(self.start, changes, TextAtThePlace::GoesBeforeIt),
            end: position_after(self.end, changes, TextAtThePlace::GoesAfterIt),
            ..*self
        };
        let is_over_blocks = left.start.block != left.end.block;
        (is_over_blocks || left.start.byte < left.end.byte).then_some(left)
    }

    /// It once the blocks are others, or `None` where its text is not known to be there still.
    pub(crate) fn carried(&self, through: &ThroughTheList) -> Option<Covered> {
        let (start, end) = through.stretch(self.start, self.end)?;
        Some(Covered {
            start,
            end,
            ..*self
        })
    }
}

impl Selection {
    /// The empty selection at `position`.
    pub fn empty_at(position: Position) -> Selection {
        Selection {
            anchor: position,
            head: position,
            wanted: None,
        }
    }

    /// The selection that covers exactly `covered` under the setting `covers`: its anchor at the
    /// start and its head at the end, or, where a selection covers its last character too, on the
    /// last character of the range. `None` for an empty range, which no selection covers: an empty
    /// selection `between` its ends covers nothing, but one that covers its ends covers the
    /// character at its head, and one that covers whole lines covers a line.
    ///
    /// For 1033 to 1037 of version A, `time`, it is a head at 1037 `between` its ends and at 1036
    /// `with_its_ends`. For 1033 to 1033 it is `None` under every setting.
    pub(crate) fn covering(
        covered: Covered,
        covers: Covers,
        text: &DocumentText,
    ) -> Option<Selection> {
        if covered.start == covered.end {
            return None;
        }
        let head = match covers {
            Covers::Between => covered.end,
            Covers::WithItsEnds | Covers::WholeLines => {
                text.character_before(covered.end).unwrap_or(covered.end)
            }
        };
        Some(Selection {
            anchor: text.not_before_the_edge(covered.start),
            head: text.not_before_the_edge(head),
            wanted: None,
        })
    }

    /// Where the selection began.
    pub fn anchor(&self) -> Position {
        self.anchor
    }

    /// Where the cursor is.
    pub fn head(&self) -> Position {
        self.head
    }

    /// Whether the anchor and the head are in one place.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Whether both ends of this one are where those of `other` are. The columns the two want may
    /// differ.
    pub(crate) fn is_at_the_place_of(&self, other: &Selection) -> bool {
        self.anchor() == other.anchor() && self.head() == other.head()
    }

    /// The column the head goes to when it changes lines.
    pub(crate) fn column_wanted(&self, text: &DocumentText) -> Option<WantedColumn> {
        self.wanted.or_else(|| {
            text.place_of(self.head)
                .map(|place| WantedColumn::Drawn(place.column))
        })
    }

    /// The same anchor with the head at `head`, which wants the column `wanted`, or the one it is
    /// at for `None`.
    pub(crate) fn with_head(self, head: Position, wanted: Option<WantedColumn>) -> Selection {
        Selection {
            head,
            wanted,
            ..self
        }
    }

    /// The same with its head wanting the column it is drawn at, but still the line's end where it wanted that.
    pub(crate) fn wanting_no_column_of_before(&self) -> Selection {
        let wanted = self
            .wanted
            .filter(|wanted| *wanted == WantedColumn::LineEnd);
        self.with_head(self.head, wanted)
    }

    /// The anchor brought to the head, which goes on wanting its column.
    pub(crate) fn with_its_anchor_at_the_head(self) -> Selection {
        Selection {
            anchor: self.head,
            ..self
        }
    }

    /// The empty selection at one end of this one. It wants the column it is at.
    pub(crate) fn collapsed_to(&self, end: End, text: &DocumentText) -> Selection {
        let (first, last) = text.in_order(self.anchor, self.head);
        Selection::empty_at(match end {
            End::Start => first,
            End::End => last,
            End::Head => self.head,
            End::FirstLine => self.on_its_first_line(text),
        })
    }

    /// The head when it is on a line above the anchor, and otherwise the start of the anchor's line:
    /// from 1028 to 1042 in version A it is 1020, and from 1042 up to 1028 it is 1028.
    fn on_its_first_line(&self, text: &DocumentText) -> Position {
        let head_is_above = text.number_of_line_at(self.head) < text.number_of_line_at(self.anchor);
        text.line_at(self.anchor)
            .filter(|_| !head_is_above)
            .map_or(self.head, |line| line.at(line.edge()))
    }

    /// The selection with its head where `settings` let it rest: with `on_a_character`, pulled back
    /// from a line's end onto the last character. A selection that covers what is between its ends
    /// and is not empty is left alone, for its last character is before its head.
    ///
    /// On line 36 of version A an empty selection at 1037 goes to 1036, and one from 1033 to 1037
    /// that covers `time` stays.
    pub(crate) fn rested(self, settings: &InForce, text: &DocumentText) -> Selection {
        let is_free = settings.rests == Rests::Anywhere
            || (settings.selection == Covers::Between && !self.is_empty());
        let Some(line) = text.line_at(self.head).filter(|_| !is_free) else {
            return self;
        };
        let rested = Selection {
            head: line.at(line.on_a_character(self.head.byte)),
            ..self
        };
        if self.is_empty() {
            rested.with_its_anchor_at_the_head()
        } else {
            rested
        }
    }

    /// The selection on the text it was on, once somebody else has made `changes`, which left `text`.
    /// Text put exactly at one of its ends goes after that end. The head goes on wanting its column.
    ///
    /// When `at` of version A gets a name 5 bytes longer, a head on the `time` of line 36 goes from
    /// 1033 to 1038. A cursor on a last line that is taken out goes to the end of the line before.
    pub(crate) fn followed(&self, changes: &[WireBlockChange], text: &DocumentText) -> Selection {
        let after = |end| position_after(end, changes, TextAtThePlace::GoesAfterIt);
        let followed = Selection {
            anchor: after(self.anchor),
            head: after(self.head),
            ..*self
        };
        if followed.is_empty() {
            followed.not_past_its_line_end(text)
        } else {
            followed
        }
    }

    /// The selection once the blocks are others: each end where [`ThroughTheList::place`] has it. The head goes
    /// on wanting its column. Where the text around one end is shown no more the anchor is at the head, as nobody
    /// chose what is between the two then. `None` where no block shows a text.
    pub(crate) fn carried(&self, through: &ThroughTheList) -> Option<Selection> {
        let still_shows_both = through.still_shows(self.anchor) && through.still_shows(self.head);
        let carried = Selection {
            anchor: through.place(self.anchor)?,
            head: through.place(self.head)?,
            ..*self
        };
        Some(if still_shows_both {
            carried
        } else {
            carried.with_its_anchor_at_the_head()
        })
    }

    /// The empty selection where it is, or at its line's end when it is behind that: the byte after
    /// the last line end is on no line of its own.
    pub(crate) fn not_past_its_line_end(self, text: &DocumentText) -> Selection {
        let Some(line) = text.line_at(self.head) else {
            return self;
        };
        let head = line.at(self.head.byte.min(line.end()));
        Selection {
            head,
            anchor: head,
            ..self
        }
    }

    /// The selection in `text`, which has changed: each end where it was, or at the nearest place
    /// before it that there is. An anchor whose block is gone goes to the head. `None` when the
    /// head's block is gone or shows no text.
    pub(crate) fn kept_in(&self, text: &DocumentText) -> Option<Selection> {
        let head = text.nearest(self.head)?;
        Some(Selection {
            anchor: text.nearest(self.anchor).unwrap_or(head),
            head,
            wanted: self.wanted.filter(|_| head == self.head),
        })
    }

    /// What the selection covers. From 1028 to 1031 on line 36 of version A, that is 1028 to 1031
    /// `between` its ends, 1028 to 1032 `with_its_ends`, and 1020 to 1038 as `whole_lines`. With its
    /// ends it takes a line end too, where its later end is on one, but not that of the document's
    /// last line: from 1044 to 1045 it covers 1044 to 1045.
    pub(crate) fn covered(&self, covers: Covers, text: &DocumentText) -> Option<Covered> {
        let (first, last) = text.in_order(self.anchor, self.head);
        let (start, end) = match covers {
            Covers::WholeLines => return whole_lines_between(first, last, text),
            Covers::Between => (first, last),
            Covers::WithItsEnds => (first, text.past_the_character_at(last)?),
        };
        // An end in a block that shows no text is on no line, and the selection covers nothing.
        let both_are_on_a_line = text.line_at(first).is_some() && text.line_at(last).is_some();
        both_are_on_a_line.then_some(Covered {
            start,
            end,
            whole_lines: false,
        })
    }
}
