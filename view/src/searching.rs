//! The search in the document: the text that was looked for last, whether its matches are marked, and while a
//! search is typed where the person came from.

use crate::selections::position::Position;
use crate::selections::selection_set::SelectionSet;

/// The search. Which matches there are is no part of it: that follows from it and from the text of each block, and
/// is kept with the block's layout.
///
/// After `/time` and `enter` the text is `time` and its matches are marked. `escape` hides them, and `n` marks them
/// again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Search {
    /// What was accepted last. It is never empty.
    text: Option<String>,
    marks: Marks,
    came_from: Option<CameFrom>,
    /// A cursor on the line that a person moved the choice to in the list of lines, for the reason that the first
    /// row in the window is one. `None` while the choice was not moved, which is then the cursor's own line.
    chosen_line: Option<SelectionSet>,
}

/// Whether the matches of the last text are marked, while no other is typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Marks {
    #[default]
    Hidden,
    Shown,
    /// Since the last key, which went to a match: the status row says `3 of 17` until the next one.
    ShownWithTheNumber,
}

/// Where a person was when they began to type a search, for `escape` to go back to, whatever has become of the
/// text above since.
///
/// The first row in the window is held as a cursor at its start, so that all that keeps the selections on their text
/// keeps it there too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CameFrom {
    pub(crate) selections: SelectionSet,
    pub(crate) first_row_seen: SelectionSet,
    /// How many rows that one was below the top row of the window: 1, or 3 with the end of a block at the top.
    pub(crate) rows_above_it: usize,
    /// How far the window was scrolled, as [`Frame::scrolled`] counts it.
    ///
    /// [`Frame::scrolled`]: crate::frame::Frame::scrolled
    pub(crate) scrolled: i64,
    pub(crate) cursor: CursorWas,
}

/// Whether the cursor was in the window. Only one that was is kept there when the text around it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorWas {
    InTheWindow,
    OutOfSight,
}

impl Search {
    /// While a search is typed that was begun at `came_from`.
    pub(crate) fn begun(self, came_from: CameFrom) -> Search {
        Search {
            came_from: Some(came_from),
            ..self
        }
    }

    /// With `text` for what is looked for, and its matches marked. Nobody goes back any more.
    pub(crate) fn accepted(self, text: String) -> Search {
        Search {
            text: Some(text),
            ..self.given_up().with_marks()
        }
    }

    /// As it was before it was begun.
    pub(crate) fn given_up(self) -> Search {
        Search {
            came_from: None,
            chosen_line: None,
            ..self
        }
    }

    /// With the matches marked, and the number of the one with the cursor said.
    pub(crate) fn with_marks(self) -> Search {
        Search {
            marks: Marks::ShownWithTheNumber,
            ..self
        }
    }

    pub(crate) fn without_marks(self) -> Search {
        Search {
            marks: Marks::Hidden,
            ..self
        }
    }

    /// The same once another key is taken: the number of the match is said no more.
    pub(crate) fn without_the_number(self) -> Search {
        let marks = match self.marks {
            Marks::ShownWithTheNumber => Marks::Shown,
            marks => marks,
        };
        Search { marks, ..self }
    }

    /// Whether the status row says which match the cursor is in.
    pub(crate) fn says_the_number(&self) -> bool {
        self.marks == Marks::ShownWithTheNumber
    }

    pub(crate) fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// The text whose matches are marked, or `None` where they are hidden, or nothing was looked for yet.
    pub(crate) fn marked_text(&self) -> Option<&str> {
        self.text().filter(|_| self.marks != Marks::Hidden)
    }

    pub(crate) fn came_from(&self) -> Option<&CameFrom> {
        self.came_from.as_ref()
    }

    /// With the choice in the list of lines moved to the line of `place`.
    pub(crate) fn with_the_line_chosen(self, place: Position) -> Search {
        Search {
            chosen_line: Some(SelectionSet::empty_at(place)),
            ..self
        }
    }

    /// A place on the line that the choice was moved to, wherever that line is now.
    pub(crate) fn chosen_line(&self) -> Option<Position> {
        let place = self.chosen_line.as_ref()?.first()?;
        Some(place.head())
    }

    /// The same with the places it holds where `moved` has them, now that the text or the blocks are others.
    pub(crate) fn with_its_places(&self, moved: impl Fn(&SelectionSet) -> SelectionSet) -> Search {
        let came_from = self.came_from.as_ref().map(|came_from| CameFrom {
            selections: moved(&came_from.selections),
            first_row_seen: moved(&came_from.first_row_seen),
            ..came_from.clone()
        });
        Search {
            came_from,
            chosen_line: self.chosen_line.as_ref().map(moved),
            ..self.clone()
        }
    }
}
