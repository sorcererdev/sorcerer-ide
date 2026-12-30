//! The search in the document: the text that was looked for last, whether its matches are marked, and while a
//! search is typed where the person came from.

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
}

/// Whether the matches of the last text are marked, while no other is typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Marks {
    #[default]
    Hidden,
    Shown,
}

/// Where a person was when they began to type a search, for `escape` to go back to, whatever has become of the
/// text above since.
///
/// The first line in the window is held as a cursor on it, so that all that keeps the selections on their text
/// keeps it there too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CameFrom {
    pub(crate) selections: SelectionSet,
    pub(crate) first_line_seen: SelectionSet,
    /// How many rows that line was below the top row of the window: 1, or 3 with the end of a block at the top.
    pub(crate) rows_above_it: usize,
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
            marks: Marks::Shown,
            came_from: None,
        }
    }

    /// As it was before it was begun.
    pub(crate) fn given_up(self) -> Search {
        Search {
            came_from: None,
            ..self
        }
    }

    pub(crate) fn with_marks(self) -> Search {
        Search {
            marks: Marks::Shown,
            ..self
        }
    }

    pub(crate) fn without_marks(self) -> Search {
        Search {
            marks: Marks::Hidden,
            ..self
        }
    }

    pub(crate) fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// The text whose matches are marked, or `None` where they are hidden, or nothing was looked for yet.
    pub(crate) fn marked_text(&self) -> Option<&str> {
        self.text().filter(|_| self.marks == Marks::Shown)
    }

    pub(crate) fn came_from(&self) -> Option<&CameFrom> {
        self.came_from.as_ref()
    }

    /// The same with the places it holds where `moved` has them, now that the text or the blocks are others.
    pub(crate) fn with_its_places(&self, moved: impl Fn(&SelectionSet) -> SelectionSet) -> Search {
        let came_from = self.came_from.as_ref().map(|came_from| CameFrom {
            selections: moved(&came_from.selections),
            first_line_seen: moved(&came_from.first_line_seen),
            rows_above_it: came_from.rows_above_it,
        });
        Search {
            came_from,
            ..self.clone()
        }
    }
}
