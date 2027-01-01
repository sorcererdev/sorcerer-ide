#![cfg(target_os = "macos")]
//! The themes that a person can choose from: by name in `window.toml`, and in the list that the view shows.

use sorcerer_ide_view::theme_list::Themes;

use crate::built_in_themes::{catppuccin, everforest, flatwhite, github, zenburn};
use crate::theme::Theme;

/// Every theme, in the order of the list. A window opens in the first one unless the person's settings name another.
pub fn every_theme() -> [Theme; 5] {
    [
        flatwhite::theme(),
        everforest::theme(),
        zenburn::theme(),
        catppuccin::theme(),
        github::theme(),
    ]
}

/// The theme called `name`, written as it is: `zenburn` is one, and `Zenburn` is none.
pub fn theme_named(name: &str) -> Option<Theme> {
    every_theme().into_iter().find(|theme| theme.name == name)
}

/// What a view is told of the themes, in a window that paints in `shown`.
pub(crate) fn themes_to_tell(shown: &Theme) -> Themes {
    Themes {
        names: every_theme().map(|theme| theme.name.to_string()).to_vec(),
        shown: shown.name.to_string(),
    }
}
