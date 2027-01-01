#![cfg(target_os = "macos")]
//! A person's settings of the window, from the text of `window.toml` in their folder for settings. There are two:
//! `movement = "none"` has everything in its place at once, and `theme = "zenburn"` opens the window in that theme.

use sorcerer_ide_view::own_file_fault::{fault_text, line_at};
use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::built_in_themes::flatwhite;
use crate::choosing_a_theme::{every_theme, theme_named};
use crate::theme::Theme;

/// The name of the file.
pub const WINDOW_FILE: &str = "window.toml";

/// What a person can set. Without a file the movement is smooth and the theme is flatwhite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub movement: Movement,
    /// The theme that the window opens in. A key can change it for as long as the window is open.
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            movement: Movement::default(),
            theme: flatwhite::theme(),
        }
    }
}

/// Whether the text and the cursor go to their places smoothly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Movement {
    #[default]
    Smooth,
    /// They are there at once.
    None,
}

/// The settings that `own`, the text of the person's file, has, and a notice when it has a fault. `own` is `None`
/// with no file, and an `Err` with a notice for one that cannot be read.
///
/// A file with a fault is set aside whole, as a mapping is: the settings are those without a file, and the notice is
/// such as `window.toml, line 2: there is no setting `speed`, only movement and theme`.
pub fn settings_at_start(own: Option<Result<String, String>>) -> (Settings, Option<String>) {
    let read = own.map_or(Ok(Settings::default()), |text| settings_of(&text?));
    match read {
        Ok(settings) => (settings, None),
        Err(notice) => (Settings::default(), Some(notice)),
    }
}

fn settings_of(text: &str) -> Result<Settings, String> {
    let fault_at = |byte, what: &str| fault_text(WINDOW_FILE, line_at(text, byte), what);
    let written = DeTable::parse(text).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        fault_at(start, error.message())
    })?;
    let mut settings = Settings::default();
    for (name, value) in written.get_ref() {
        let no_value = |what: String| fault_at(value.span().start, &what);
        match name.get_ref().as_ref() {
            "movement" => {
                settings.movement =
                    movement_named(value).ok_or_else(|| no_value(no_movement_text(value, text)))?;
            }
            "theme" => {
                let named = value.get_ref().as_str().and_then(theme_named);
                settings.theme = named.ok_or_else(|| no_value(no_theme_text(value, text)))?;
            }
            other => return Err(fault_at(name.span().start, &no_setting_text(other))),
        }
    }
    Ok(settings)
}

fn movement_named(value: &Spanned<DeValue>) -> Option<Movement> {
    match value.get_ref().as_str()? {
        "smooth" => Some(Movement::Smooth),
        "none" => Some(Movement::None),
        _ => None,
    }
}

fn no_setting_text(name: &str) -> String {
    format!("there is no setting `{name}`, only movement and theme")
}

fn no_movement_text(value: &Spanned<DeValue>, file: &str) -> String {
    let written = as_written(value, file);
    format!("movement is `{written}`, and can be smooth or none")
}

fn no_theme_text(value: &Spanned<DeValue>, file: &str) -> String {
    let written = as_written(value, file);
    let [others @ .., last] = every_theme().map(|theme| theme.name);
    let others = others.join(", ");
    format!("theme is `{written}`, and can be {others} or {last}")
}

/// What `value` is, as the file has it where it is no text: `3`.
fn as_written<'a>(value: &'a Spanned<DeValue>, file: &'a str) -> &'a str {
    value.get_ref().as_str().unwrap_or(&file[value.span()])
}
