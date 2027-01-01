//! The list from which a person chooses the color theme of the window. The view knows their names and no color.

use crate::choosing::shown_around;
use crate::frame::{Choice, ChoiceIs, Choices};
use crate::narrowed::narrowed;

/// The themes that the window has, as it told them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Themes {
    /// In the order of the list.
    pub names: Vec<String>,
    /// The name of the one that the window paints in.
    pub shown: String,
}

/// The list while it is open: the themes that what is typed leaves, and which of them is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThemeList {
    names: Vec<String>,
    /// The names that the line leaves, by their index, the best first.
    left: Vec<usize>,
    /// Which of those is chosen, by its place among them. 0 where none is left.
    chosen: usize,
}

impl ThemeList {
    /// The list as it opens: every theme, and the one that is shown is chosen.
    pub(crate) fn of(themes: &Themes) -> ThemeList {
        let mut names = themes.names.iter();
        ThemeList {
            chosen: names.position(|name| *name == themes.shown).unwrap_or(0),
            left: narrowed("", &themes.names),
            names: themes.names.clone(),
        }
    }

    /// The list with the themes that `typed` leaves, and the first of them chosen.
    pub(crate) fn narrowed_by(self, typed: &str) -> ThemeList {
        ThemeList {
            left: narrowed(typed, &self.names),
            chosen: 0,
            ..self
        }
    }

    /// The next one is chosen. At the last one that is the same.
    pub(crate) fn next(self) -> ThemeList {
        let last = self.left.len().saturating_sub(1);
        ThemeList {
            chosen: last.min(self.chosen + 1),
            ..self
        }
    }

    /// The one before is chosen. At the first one that is the same.
    pub(crate) fn previous(self) -> ThemeList {
        ThemeList {
            chosen: self.chosen.saturating_sub(1),
            ..self
        }
    }

    /// The name of the chosen theme. `None` where the line leaves none.
    pub(crate) fn chosen(&self) -> Option<&str> {
        let index = *self.left.get(self.chosen)?;
        Some(&self.names[index])
    }

    /// What the window shows of the list: the rows around the chosen one.
    pub(crate) fn choices(&self) -> Choices {
        let row = |place: usize| Choice {
            text: self.names[self.left[place]].clone(),
            is: ChoiceIs::for_a_row(place, Some(self.chosen)),
            marks: Vec::new(),
            stands_back: false,
            star: None,
        };
        Choices {
            label: "theme: ".to_string(),
            rows: shown_around(self.chosen, self.left.len())
                .map(row)
                .collect(),
        }
    }
}
