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
