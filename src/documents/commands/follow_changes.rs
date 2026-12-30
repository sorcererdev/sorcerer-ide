//! The `follow_changes` command of the documents feature: moves the blocks of every document
//! through the changes to their files, and puts what is to be told of them in line.

use crate::documents::commands::find_again::find_again;
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::main::Documents;
use crate::workspace::{ChangeMade, Event};

/// The `follow_changes` command: moves the blocks of every document through the changes among
/// `events`, which the workspace announced, and finds their nodes again. What is to be told of them waits,
/// in the same order, for `tell`, which the caller calls next.
///
/// - A `FileChanged` takes each block of the file through the change and tells one `BlockChanged`
///   for it, even when nothing changed inside the block. A block that followed the change already
///   does not move again; what the change did to it is told once (see `Block::follow`). Of a lost
///   block nothing is told. Then the nodes of the file's blocks are found again.
/// - A `FileSettled` finds them again too: typed text has its nodes now. The event does not say that the
///   file parses, nor that it is still at that version, and the finding asks the workspace for both.
/// - Finding tells one `BlockLost` for each block whose node is not there any more, and one
///   `BlocksChanged` with those that are new, found again, elsewhere or labeled otherwise. When an edge
///   moved, or a block is new or went, it has every block of the file, with a new number. When finding
///   changes nothing, nothing is told (see `Document::told_of_the_finding`).
/// - A `FileSaved` tells one `FileSaved` for each document with a block of the file. Those that are away wait for
///   a save no more, whoever saved the file.
/// - A `FileDeleted`, whoever its author, tells one `BlockLost` for each block of the file that was not
///   lost, in the document's order. The groups stay, as the edits are kept until then.
/// - A `FileUnreadable` tells one `BlocksChanged` for each document with a block of the file, with those
///   blocks as `unreadable`.
/// - A `FileCreated` does nothing. Where a file went before, the change from its old text to the new one
///   comes next as a `FileChanged` and has the blocks looked for. The groups stay: the workspace
///   keeps the edits of the path from before the file went, and says itself which it can take back.
/// - A `FileRenamed` tells one `BlockLost` for each block of the old path that was not lost, and has the
///   blocks of the new path looked for in the file that is there now. The groups with an edit in either
///   are forgotten: the workspace does not keep those edits under a new path, and an undo of them would
///   only be refused.
///
/// With `(` typed at byte 1,037 of version A, a block of the whole file is told `1037..1037 "("`,
/// and the block of `at`, which ends above, is told of the new version and no edits.
pub fn follow_changes(documents: &Documents, events: &[Event]) {
    for event in events {
        follow(documents, event);
    }
    keep_documents(documents);
}

fn follow(documents: &Documents, event: &Event) {
    match event {
        Event::FileChanged {
            file,
            old,
            new,
            author,
            number,
            before,
            edits,
            text,
        } => {
            let change = ChangeMade {
                number: *number,
                old: *old,
                new: *new,
                before: before.clone(),
                edits: edits.clone(),
                text: text.clone(),
                author: *author,
            };
            documents.held.follow(file, &change);
            find_again(documents, file);
        }
        Event::FileSettled { file, .. } => find_again(documents, file),
        Event::FileSaved {
            file,
            version,
            author,
        } => documents.held.saved(file, *version, *author),
        Event::FileCreated { .. } => {}
        Event::FileDeleted { file, .. } => documents.held.lose(file),
        Event::FileUnreadable { file, .. } => documents.held.cannot_read(file),
        Event::FileRenamed { from, to, .. } => {
            documents.held.forget_edits_in(from);
            documents.held.forget_edits_in(to);
            documents.held.lose(from);
            documents.held.forget_where_blocks_are_in(to);
            find_again(documents, to);
        }
    }
}
