//! How a fault in a file that a person wrote, a mapping or the settings of the window, is told in the status row.

/// The notice of a fault in `file`: `keys.toml, line 7: no action named moov`.
///
/// It is one row of the window, so a line break or another control character that `text` quotes from the file is
/// written as an escape, such as `\n`.
pub fn fault_text(file: &str, line: usize, text: &str) -> String {
    let on_one_row: String = text.chars().map(shown_on_one_row).collect();
    format!("{file}, line {line}: {on_one_row}")
}

/// The line, counted from 1, that the byte `start` of `text` is on.
pub fn line_at(text: &str, start: usize) -> usize {
    let before = &text.as_bytes()[..start.min(text.len())];
    1 + before.iter().filter(|byte| **byte == b'\n').count()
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
