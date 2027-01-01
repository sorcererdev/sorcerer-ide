//! The notes as blocks, over a core in memory.

use std::sync::Arc;

use sorcerer_ide::documents::commands::follow_changes::follow_changes as documents_follow;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::restore_documents::restore_documents;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::{Documents, TestStore};
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockTextEdit, DocumentName, DocumentsRefusal, InGroup, RoleKind,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::notes::NotesRefusal;
use sorcerer_ide::notes::commands::open_blocks::open_blocks;
use sorcerer_ide::notes::main::Notes;
use sorcerer_ide::review::commands::follow_changes::follow_changes as review_follows;
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::commands::changes_were_followed::changes_were_followed;
use sorcerer_ide::workspace::Author;
use sorcerer_ide::workspace::main::Workspace;

use super::document_core::Core;
use super::review_over::review_over;
use super::task_core::TaskCore;

/// The file that the notes of an older core are in.
pub const OLD_NOTES: &str = ".sorcerer-ide/notes.md";

pub struct BlocksCore {
    pub tasks: TaskCore,
    pub review: Arc<Review>,
    pub notes: Notes,
}

impl BlocksCore {
    /// A repository with version A, whose notes nobody opened.
    pub fn new() -> BlocksCore {
        BlocksCore::over(Core::with_at_and_now())
    }

    /// One with the old notes `text`.
    pub fn with_old_notes(text: &str) -> BlocksCore {
        let blocks = BlocksCore::new();
        blocks.tasks.core.disk.write(OLD_NOTES, text);
        blocks
    }

    /// One that keeps its documents in `store`, and has read what is there.
    pub fn with_the_store(store: &TestStore) -> BlocksCore {
        let core = BlocksCore::not_started(store);
        core.starts();
        core
    }

    /// The same before it has read the store.
    pub fn not_started(store: &TestStore) -> BlocksCore {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        let workspace = Arc::new(workspace);
        BlocksCore::over(Core {
            documents: Arc::new(Documents::in_memory_with(Arc::clone(&workspace), store)),
            workspace,
            disk,
            announced,
        })
    }

    pub fn starts(&self) {
        restore_documents(self.documents()).unwrap();
    }

    pub fn undoes(&self) -> Result<(), DocumentsRefusal> {
        undo(self.documents(), &notes_document(), Author::Person).map(|_| ())
    }

    /// Types `text` at the beginning of block `number`.
    pub fn types(&self, number: u64, text: &str) {
        self.try_to_type(number, text).unwrap();
    }

    /// The same where the core may refuse it.
    pub fn try_to_type(&self, number: u64, text: &str) -> Result<(), DocumentsRefusal> {
        let blocks = self.blocks();
        let block = blocks.iter().find(|it| it.number.0 == number).unwrap();
        let request = TypeInBlocksRequest {
            document: notes_document(),
            edits: vec![BlockTextEdit {
                block: block.number,
                version: HexStart::parse(&block.version.to_string()).unwrap(),
                last_change: block.last_change,
                finding: block.finding,
                range: 0..0,
                text: text.to_string(),
            }],
            group: InGroup::New,
            author: Author::Person,
        };
        type_in_blocks(self.documents(), &request).map(|_| ())
    }

    pub fn takes_out(&self, number: u64) {
        remove_block(self.documents(), &notes_document(), BlockNumber(number)).unwrap();
    }

    pub fn over(core: Core) -> BlocksCore {
        let tasks = TaskCore::over(core);
        let review = review_over(&tasks.core.workspace, &tasks.agents, &tasks.core.documents);
        let notes = Notes::over(
            Arc::clone(&tasks.core.workspace),
            Arc::clone(&tasks.core.documents),
            Arc::clone(&tasks.tasks),
            Arc::clone(&review),
        );
        BlocksCore {
            tasks,
            review,
            notes,
        }
    }

    pub fn opens(&self) {
        self.try_to_open().unwrap();
    }

    pub fn try_to_open(&self) -> Result<(), NotesRefusal> {
        let opened = open_blocks(&self.notes);
        self.follows();
        opened
    }

    /// The documents and the review follow all that was announced, and the tasks are told so, as in the core that serves.
    pub fn follows(&self) {
        let events = self.tasks.core.announced.take();
        documents_follow(self.documents(), &events);
        review_follows(&self.review, &events);
        let up_to = self.tasks.core.announced.taken_up_to();
        changes_were_followed(&self.tasks.tasks, up_to);
    }

    pub fn documents(&self) -> &Documents {
        &self.tasks.core.documents
    }

    pub fn blocks(&self) -> Vec<BlockNow> {
        document_text(self.documents(), &notes_document())
            .unwrap()
            .blocks
    }

    /// Each block as its kind, its depth and its text, such as `question 0 which clock?`.
    pub fn shows(&self) -> Vec<String> {
        self.blocks().iter().map(in_short).collect()
    }

    /// What is on the disk at `path` in the editor's own folder.
    pub fn on_disk(&self, path: &str) -> Option<String> {
        self.tasks.core.disk.read(&format!(".sorcerer-ide/{path}"))
    }
}

pub fn notes_document() -> DocumentName {
    DocumentName::new("notes").unwrap()
}

fn in_short(block: &BlockNow) -> String {
    let Some(role) = &block.role else {
        return format!("no role {}", block.text);
    };
    let kind = match role.kind {
        RoleKind::Note => "note",
        RoleKind::Question(_) => "question",
        RoleKind::Task(_) => "task",
        RoleKind::Answer => "answer",
        RoleKind::Code => "code",
    };
    format!("{kind} {} {}", role.depth, block.text)
}
