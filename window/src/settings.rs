#![cfg(target_os = "macos")]
//! A person's settings of the window, from the text of `window.toml` in their folder for settings. There is one:
//! `movement = "none"` has everything in its place at once.

use sorcerer_ide_view::own_file_fault::{fault_text, line_at};
use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// The name of the file.
pub const WINDOW_FILE: &str = "window.toml";

/// Whether the text and the cursor go to their places smoothly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Movement {
    #[default]
    Smooth,
    /// They are there at once.
    None,
}

/// The movement that `own`, the text of the person's file, asks for, and a notice when it has a fault. `own` is `None`
/// with no file, and an `Err` with a notice for one that cannot be read.
///
/// A file with a fault is set aside whole, as a mapping is: the movement is smooth, and the notice is such as
/// `window.toml, line 2: there is no setting `speed`, only movement`.
pub fn movement_at_start(own: Option<Result<String, String>>) -> (Movement, Option<String>) {
    let read = own.map_or(Ok(Movement::default()), |text| movement_of(&text?));
    match read {
        Ok(movement) => (movement, None),
        Err(notice) => (Movement::default(), Some(notice)),
    }
}

fn movement_of(text: &str) -> Result<Movement, String> {
    let fault_at = |byte, what: &str| fault_text(WINDOW_FILE, line_at(text, byte), what);
    let settings = DeTable::parse(text).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        fault_at(start, error.message())
    })?;
    let mut movement = Movement::default();
    for (name, value) in settings.get_ref() {
        if name.get_ref() != "movement" {
            return Err(fault_at(
                name.span().start,
                &no_setting_text(name.get_ref()),
            ));
        }
        movement = movement_named(value)
            .ok_or_else(|| fault_at(value.span().start, &no_movement_text(value, text)))?;
    }
    Ok(movement)
}

fn movement_named(value: &Spanned<DeValue>) -> Option<Movement> {
    match value.get_ref().as_str()? {
        "smooth" => Some(Movement::Smooth),
        "none" => Some(Movement::None),
        _ => None,
    }
}

fn no_setting_text(name: &str) -> String {
    format!("there is no setting `{name}`, only movement")
}

/// What `value` is, as the file has it where it is no text: `3`.
fn no_movement_text(value: &Spanned<DeValue>, file: &str) -> String {
    let written = value.get_ref().as_str().unwrap_or(&file[value.span()]);
    format!("movement is `{written}`, and can be smooth or none")
}
