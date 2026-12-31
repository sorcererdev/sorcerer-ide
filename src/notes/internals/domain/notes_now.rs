//! The notes as they were read, and the edits that are measured in them.

use std::ops::Range;

use crate::kernel::hex_start::HexStart;
use crate::kernel::note_line::{NoteMark, NoteState};
use crate::workspace::{FilePath, FileText, TextEdit, TimeOfTheVersion};

use super::marked_line::{MarkedLine, marked_lines, notes_above};

/// The text of the notes at one moment. An edit that is measured in it is taken through what was typed since, and is
/// refused only when that touched the very bytes that it replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesNow {
    pub file: FilePath,
    pub read: FileText,
}

impl NotesNow {
    pub fn lines(&self) -> Vec<MarkedLine> {
        marked_lines(&self.read.text)
    }

    /// The notes above `line`, for its agent to read.
    pub fn above(&self, line: &MarkedLine) -> &str {
        notes_above(&self.read.text, line.mark_at.start)
    }

    /// Gives `line` the mark of `state`.
    pub fn with_the_state(&self, line: &MarkedLine, state: NoteState) -> TextEdit {
        let kind = line.mark.kind;
        let mark = NoteMark { kind, state };
        self.edit(line.mark_at.clone(), mark.text())
    }

    /// Writes `text` below `line` and all that belongs to it.
    pub fn below(&self, line: &MarkedLine, text: String) -> TextEdit {
        self.edit(line.end..line.end, text)
    }

    /// Opens each line that was given as `task`, but the line `but`. Such a line is of an earlier run of the core, and what
    /// becomes of the task of this run would else be written below it.
    pub fn older_ones_opened(&self, task: u64, but: Option<usize>) -> Vec<TextEdit> {
        let lines = self.lines().into_iter();
        let older = lines.filter(|line| line.mark.state == NoteState::Given(task));
        older
            .filter(|line| Some(line.number) != but)
            .map(|line| self.with_the_state(&line, NoteState::Open))
            .collect()
    }

    /// Writes `line` as the last one, with a line end before it and one behind it.
    ///
    /// So neither the cursor of a person nor an answer that is on its way to the end of the text comes to stand in it: `why`
    /// in empty notes is `\n- [?~1] why\n`, and what is typed at their first byte goes on the line above.
    pub fn at_the_end(&self, line: &str) -> TextEdit {
        let text = &self.read.text;
        let own_line = if text.ends_with('\n') { "" } else { "\n" };
        self.edit(text.len()..text.len(), format!("{own_line}{line}\n"))
    }

    fn edit(&self, range: Range<usize>, text: String) -> TextEdit {
        let version = self.read.version.to_string();
        TextEdit {
            file: self.file.clone(),
            version: HexStart::parse(&version).expect("a version is 32 hex digits"),
            time: TimeOfTheVersion::Holding(self.read.last_change),
            range,
            text,
        }
    }
}
