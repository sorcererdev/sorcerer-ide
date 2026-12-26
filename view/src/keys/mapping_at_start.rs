//! The mapping the view starts with: the person's own, or the built-in one.

use crate::keys::built_in::{built_in, default_mapping};
use crate::keys::mapping::Mapping;
use crate::keys::read_mapping::{MappingFault, read_mapping};

/// The mapping that `own`, the text of the person's file, gives, and a notice when it has a fault.
/// It may name a built-in mapping as its parent.
///
/// A file with a fault is set aside whole, so that no half of it is in force: the mapping is the
/// built-in one, and the notice is such as `keys.toml, line 7: no action named moov`. With no file
/// it is the built-in one too, and there is no notice.
pub fn mapping_at_start(own: Option<&str>) -> (Mapping, Option<String>) {
    let Some(text) = own else {
        return (default_mapping(), None);
    };
    match read_mapping(text, &built_in) {
        Ok(mapping) => (mapping, None),
        Err(fault) => (default_mapping(), Some(notice_text(&fault))),
    }
}

/// The notice is one row of the window, so a line break or another control character that the fault
/// quotes from the file is written as an escape, such as `\n`.
fn notice_text(fault: &MappingFault) -> String {
    let on_one_row: String = fault.text.chars().map(shown_on_one_row).collect();
    format!("keys.toml, line {}: {on_one_row}", fault.line)
}

fn shown_on_one_row(character: char) -> String {
    const LINE_SEPARATOR: char = '\u{2028}';
    const PARAGRAPH_SEPARATOR: char = '\u{2029}';
    if character.is_control() || matches!(character, LINE_SEPARATOR | PARAGRAPH_SEPARATOR) {
        character.escape_default().to_string()
    } else {
        character.to_string()
    }
}
