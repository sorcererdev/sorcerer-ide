//! What is one change: the edits that are undone together, and the indents that go out with it when
//! nobody types after them.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlockChange;

use crate::keys::mapping::Typed;
use crate::selections::following::{TextAtThePlace, position_after};
use crate::selections::position::Position;
use crate::selections::text::DocumentText;

/// The change that is open, if one is.
///
/// A change opens with its first edit. While characters go into the text it stays open, so all that is
/// typed from `i` to `escape` is one: with `n o w` typed, one undo takes the three letters back. It
/// closes when a row of actions ends and characters no longer go into the text, and also after a row
/// that moves a head and edits nothing, such as a click in the middle of typing.
///
/// So `i` and then `escape`, with nothing typed between, is no change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    open: Option<OpenChange>,
    /// Those that the change gave. There are none once it is closed. A `c c` on a line of blanks gives
    /// one with no edit, so there can be one before a change has opened.
    given_indents: Vec<GivenIndent>,
}

/// A change with an edit made that more may join.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenChange {
    /// The core's number for what is undone together.
    group: u64,
}

/// Blanks the editor put at the start of a line, while nobody has typed after them.
///
/// After `enter` at the end of `  a` they are the bytes 4 to 6, the two blanks of the line below. There
/// is at least one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GivenIndent {
    pub block: u64,
    pub bytes: Range<usize>,
}

/// What a row did, as far as a change needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowDone {
    /// Whether the core made an edit for it.
    pub edited: bool,
    /// Whether an action ran that is there to move a head, wherever that left it.
    pub moved_a_head: bool,
    /// Where a typed character went before the row, and where it goes after it.
    pub typed_before: Typed,
    pub typed_after: Typed,
}

impl Changes {
    /// The group the next edit names; `None` asks for a new one.
    pub(crate) fn group(&self) -> Option<u64> {
        self.open.as_ref().map(|change| change.group)
    }

    /// The core has made an edit in `group`. That is another group than the open change had when a key
    /// in another window closed that one: the change goes on in the new one.
    pub(crate) fn edited(self, group: u64) -> Changes {
        Changes {
            open: Some(OpenChange { group }),
            ..self
        }
    }

    /// `row` has ended. The change stays open where a person goes on typing.
    pub(crate) fn after_a_row(self, row: &RowDone) -> Changes {
        if row.closes_the_change() {
            self.closed()
        } else {
            self
        }
    }

    /// No change is open: the next edit begins one.
    pub(crate) fn closed(self) -> Changes {
        Changes::default()
    }

    /// The indents the change gave that nobody has typed after.
    pub(crate) fn given_indents(&self) -> &[GivenIndent] {
        &self.given_indents
    }

    pub(crate) fn with_given_indents(self, given_indents: Vec<GivenIndent>) -> Changes {
        Changes {
            given_indents,
            ..self
        }
    }

    /// The same once `changes` are made to the text, whoever made them: each given indent is where its
    /// blanks are then.
    pub(crate) fn followed(self, changes: &[WireBlockChange]) -> Changes {
        let followed = self
            .given_indents
            .iter()
            .filter_map(|indent| indent.followed(changes))
            .collect();
        self.with_given_indents(followed)
    }
}

impl RowDone {
    /// Whether the open change, if there is one, closes after the row.
    pub(crate) fn closes_the_change(&self) -> bool {
        self.typed_after != Typed::IntoTheText || self.is_a_move_while_typing()
    }

    fn is_a_move_while_typing(&self) -> bool {
        self.typed_before == Typed::IntoTheText && self.moved_a_head && !self.edited
    }
}

impl GivenIndent {
    /// The `count` bytes before `head`, given as the indent of its line in `text`. `None` when `count` is
    /// 0, and when those are not the blanks that the line starts with: the text is then another than the
    /// one it was given in.
    pub(crate) fn before(head: Position, count: usize, text: &DocumentText) -> Option<GivenIndent> {
        let line = text.line_at(head)?;
        let is_there = count > 0 && line.blanks_before(head.byte).len() == count;
        is_there.then(|| GivenIndent {
            block: head.block,
            bytes: line.start()..head.byte,
        })
    }

    pub(crate) fn start(&self) -> Position {
        Position {
            block: self.block,
            byte: self.bytes.start,
        }
    }

    pub(crate) fn end(&self) -> Position {
        Position {
            block: self.block,
            byte: self.bytes.end,
        }
    }

    /// The same once `changes` are made. Text put at either end of it goes outside. `None` when a change
    /// put something in it or took some of it out: it is then no longer what the editor gave.
    fn followed(&self, changes: &[WireBlockChange]) -> Option<GivenIndent> {
        let start = position_after(self.start(), changes, TextAtThePlace::GoesBeforeIt);
        let end = position_after(self.end(), changes, TextAtThePlace::GoesAfterIt);
        let is_whole = start.byte + self.bytes.len() == end.byte;
        is_whole.then_some(GivenIndent {
            block: self.block,
            bytes: start.byte..end.byte,
        })
    }

    /// Whether `position` is in it or at one of its ends.
    pub(crate) fn holds(&self, position: Position) -> bool {
        self.block == position.block && (self.bytes.start..=self.bytes.end).contains(&position.byte)
    }

    /// Whether one of `positions` is on its line in `text`.
    pub(crate) fn is_on_the_line_of_any(
        &self,
        positions: &[Position],
        text: &DocumentText,
    ) -> bool {
        text.number_of_line_at(self.start()).is_some_and(|line| {
            let mut lines = positions.iter().map(|at| text.number_of_line_at(*at));
            lines.any(|other| other == Some(line))
        })
    }

    /// Whether its line in `text` holds these blanks and nothing else.
    pub(crate) fn is_all_of_its_line(&self, text: &DocumentText) -> bool {
        text.line_at(self.start()).is_some_and(|line| {
            line.bytes() == self.bytes
                && line.blanks_before(self.bytes.end).len() == self.bytes.len()
        })
    }
}
