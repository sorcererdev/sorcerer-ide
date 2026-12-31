//! The person's notes over a core in memory, with the lines of them that are given to agents.

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::documents::queries::place_in_block::PlaceInBlockRequest;
use sorcerer_ide::documents::{BlockNow, DocumentName, Place};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::notes::NotesRefusal;
use sorcerer_ide::notes::commands::give_line::{GiveLineRequest, give_line};
use sorcerer_ide::notes::commands::write_ends::write_ends;
use sorcerer_ide::notes::main::Notes;
use sorcerer_ide::tasks::Task;
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide::workspace::queries::file_text::file_text;

use super::document_core::Core;
use super::task_core::{TaskCore, answers};

pub const NOTES: &str = ".sorcerer-ide/notes.md";

pub fn notes_over(core: &TaskCore) -> Notes {
    Notes::over(
        Arc::clone(&core.core.workspace),
        Arc::clone(&core.core.documents),
        Arc::clone(&core.tasks),
    )
}

/// Notes that are open, as block 1.
pub struct NotesCore {
    pub tasks: TaskCore,
    pub notes: Notes,
}

impl NotesCore {
    pub fn with(text: &str) -> NotesCore {
        let core = Core::over(NOTES, text);
        core.try_to_add(NOTES, None, Place::Bottom).unwrap();
        let tasks = TaskCore::over(core);
        NotesCore {
            notes: notes_over(&tasks),
            tasks,
        }
    }

    /// The text of the notes, whether it is saved or not.
    pub fn text(&self) -> String {
        let file = FilePath::new(NOTES).unwrap();
        let now = file_text(&self.tasks.core.workspace, &file).unwrap();
        now.text
    }

    /// The line that has `mark`, given as the window gives it.
    pub fn gives(&self, mark: &str) -> Task {
        self.try_to_give(mark).unwrap()
    }

    pub fn try_to_give(&self, mark: &str) -> Result<Task, NotesRefusal> {
        let block = self.tasks.core.block(1);
        self.try_to_give_in(&block, line_with(&block.text, mark))
    }

    /// The bytes `range` of `block`, which may be the notes as they were a moment ago.
    pub fn try_to_give_in(
        &self,
        block: &BlockNow,
        range: Range<usize>,
    ) -> Result<Task, NotesRefusal> {
        let place = PlaceInBlockRequest {
            document: DocumentName::main(),
            block: block.number,
            version: HexStart::parse(&block.version.to_string()).unwrap(),
            last_change: block.last_change,
            finding: block.finding,
            range,
        };
        let given = give_line(&self.notes, &GiveLineRequest { place });
        self.tasks.core.follow();
        given
    }

    /// The agent of `program` connects, answers with `words` and is gone. Then the notes are written, as after each piece
    /// of news of the tasks.
    pub fn is_answered(&self, program: usize, words: &str) {
        self.tasks.connects(program).unwrap();
        self.tasks.programs.prints(program, answers(words));
        self.ends(program);
    }

    pub fn ends(&self, program: usize) {
        self.tasks.programs.ends(program);
        self.writes_the_ends();
    }

    pub fn writes_the_ends(&self) {
        write_ends(&self.notes);
        self.tasks.core.follow();
    }

    /// The person types `text` in place of the first `old`.
    pub fn types(&self, old: &str, text: &str) {
        let at = self.text().find(old).unwrap();
        self.tasks.core.type_in(1, at..at + old.len(), text);
    }
}

/// The line of `text` that has `mark`, without its line end.
fn line_with(text: &str, mark: &str) -> Range<usize> {
    let at = text.find(mark).unwrap();
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let end = text[at..].find('\n').map_or(text.len(), |end| at + end);
    start..end
}
