//! The `follow_changes` command of the documents feature: moves the blocks of every document
//! through the changes to their files, and gives what is to be told of them.

use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::main::Documents;
use crate::workspace::{ChangeMade, Event};

/// The `follow_changes` command: moves the blocks of every document through the changes among
/// `events`, which the workspace announced, and gives what is to be told of them, in the same order.
///
/// - A `FileChanged` takes each block of the file through the change and gives one `BlockChanged`
///   for it, even when nothing changed inside the block. A block that followed the change already
///   does not move again; what the change did to it is told once (see `Block::follow`). A block
///   measured in another version than the change starts from is left behind, with nothing told.
/// - A `FileSaved` gives one `FileSaved` for each document with a block of the file.
/// - A `FileDeleted`, whoever its author, gives one `BlockLost` for each block of the file, in each
///   document with one, in the document's order and also for a block that was left behind. When
///   another program puts a file at the path again, that is a `FileChanged` from the text that went,
///   and the lost block follows it as any other. The groups stay, as the edits are kept until then.
/// - A file made or renamed gives nothing. The numbers of a path's changes never begin
///   again, so a block has nothing to forget. The groups with an edit in the file are forgotten:
///   the workspace no longer keeps those edits under a new path, and an undo of them would only be
///   refused. A file made where one went is made with a change of all its text, so there an undo would be
///   refused too. That change comes next, as a `FileChanged`, and the lost block follows it.
/// - A `FileUnreadable` gives nothing: whoever reads the document next finds the block `unreadable`.
/// - A `FileSettled` gives nothing: it changes no text.
///
/// With `(` typed at byte 1,037 of version A, a block of the whole file is told `1037..1037 "("`,
/// and the block of `at`, which ends above, is told of the new version and no edits.
pub fn follow_changes(documents: &Documents, events: &[Event]) -> Vec<DocumentEvent> {
    events
        .iter()
        .flat_map(|event| follow(documents, event))
        .collect()
}

fn follow(documents: &Documents, event: &Event) -> Vec<DocumentEvent> {
    match event {
        Event::FileChanged {
            file,
            old,
            new,
            author,
            number,
            edits,
            text,
        } => {
            let change = ChangeMade {
                number: *number,
                old: *old,
                new: *new,
                edits: edits.clone(),
                text: text.clone(),
                author: *author,
            };
            documents.held.follow(file, &change)
        }
        Event::FileSaved {
            file,
            version,
            author,
        } => {
            let documents = documents.held.with_a_block_of(file).into_iter();
            let saved = documents.map(|document| DocumentEvent::FileSaved {
                document,
                file: file.clone(),
                version: *version,
                author: *author,
            });
            saved.collect()
        }
        Event::FileCreated { file, .. } => {
            documents.held.forget_edits_in(file);
            Vec::new()
        }
        Event::FileDeleted { file, .. } => documents.held.losing(file),
        Event::FileUnreadable { .. } => Vec::new(),
        Event::FileSettled { .. } => Vec::new(),
        Event::FileRenamed { from, to, .. } => {
            documents.held.forget_edits_in(from);
            documents.held.forget_edits_in(to);
            Vec::new()
        }
    }
}
