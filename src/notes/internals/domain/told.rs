//! What an agent is told of the notes above its question, and what it said as it is put into them.

use crate::documents::{BlockListed, RoleKind};

/// The most of the notes above a question that its agent is told, in bytes.
const MOST_TOLD: usize = 8 * 1024;

/// What an agent is told of the blocks above its question. `above` gives the nearest first, and no more of them are read than
/// fit. They are told in the order in which a person reads them, each below what it is:
///
/// ```text
/// note:
/// the clock is read twice
///
/// question:
/// who reads it?
/// ```
///
/// Of the block that is only partly told the end is kept, from the beginning of a line.
pub fn notes_told(above: impl Iterator<Item = ToldBlock>) -> String {
    let mut left = MOST_TOLD;
    let mut nearest_first = Vec::new();
    for block in above.filter(|block| !block.text.trim().is_empty()) {
        let whole = block.text.trim_end();
        // The line of the kind, and the line ends around the text.
        let room = left.saturating_sub(block.kind.len() + 4);
        let text = last_lines(whole, room);
        if text.is_empty() {
            break;
        }
        let told = format!("{}:\n{text}\n", block.kind);
        left = left.saturating_sub(told.len() + 1);
        nearest_first.push(told);
        if text.len() < whole.len() {
            break;
        }
    }
    nearest_first.reverse();
    nearest_first.join("\n")
}

/// A block as it is told: what it is, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldBlock {
    pub kind: &'static str,
    pub text: String,
}

impl ToldBlock {
    /// Of code the agent is told the file alone, as it reads that itself. `text_of_it` reads the text of any other block.
    pub fn of(block: &BlockListed, text_of_it: impl FnOnce() -> String) -> ToldBlock {
        let kind = match block.role.as_ref().map(|role| &role.kind) {
            Some(RoleKind::Note) => "note",
            Some(RoleKind::Question(_)) => "question",
            Some(RoleKind::Task(_)) => "task",
            Some(RoleKind::Answer) => "answer",
            Some(RoleKind::Code) | None => "code, in this file",
        };
        let text = match block.role.as_ref().map(|role| &role.kind) {
            Some(RoleKind::Code) | None => block.file.as_str().to_string(),
            Some(_) => text_of_it(),
        };
        ToldBlock { kind, text }
    }
}

/// The last lines of `text` that are `most` bytes together, or fewer.
fn last_lines(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    // One byte sooner, as a line that begins right at the cut is whole. A cut inside a letter is moved on as any other is.
    let cut = text.len() - most - 1;
    let line_end = text.as_bytes()[cut..]
        .iter()
        .position(|byte| *byte == b'\n');
    line_end.map_or("", |end| &text[cut + end + 1..])
}

/// What was said or asked, as the text of a block: no control character but the tab, no blanks at the ends of its lines, no
/// blank lines around it, and a line end at the end. Words that are all blanks are an empty text.
pub fn text_of_a_block(words: &str) -> String {
    let lines: Vec<String> = words.trim().lines().map(without_control).collect();
    let text = lines.join("\n");
    match text.trim_matches('\n') {
        "" => String::new(),
        text => format!("{text}\n"),
    }
}

fn without_control(line: &str) -> String {
    let letters = line
        .chars()
        .filter(|letter| *letter == '\t' || !letter.is_control());
    letters.collect::<String>().trim_end().to_string()
}
