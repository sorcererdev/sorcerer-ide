//! The `delete_definition` command of the documents feature: deletes a definition of a file as one step of a
//! document's history.

use std::collections::{BTreeMap, BTreeSet};

use crate::documents::commands::undo::find_and_keep;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::blocks_turned::Texts;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::{BlocksAway, GroupNumber, Way};
use crate::documents::internals::domain::held_documents::{Changed, Refused};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::kernel::hex_start::HexStart;
use crate::workspace::commands::edit_text::{
    EditTextRequest, FileEdited, edit_text_unless_changed,
};
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::deletion_of::{DeletionWorkedOut, deletion_of};
use crate::workspace::queries::text_and_changes::{TextAndChanges, text_and_changes};
use crate::workspace::{Author, FilePath, HeldNode, LastChange, LastChanges, Refusal};

/// What the caller asks `delete_definition` to do: take `node`, as `definition_in_block` gave it, out of `file`, as
/// one step of the history of `document`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteDefinitionRequest {
    pub document: DocumentName,
    pub file: FilePath,
    pub node: HeldNode,
    /// The hash of the text of the lines that are to go, as `Definition` has it.
    pub lines_hash: HexStart,
    pub author: Author,
}

/// What a deletion did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionDeleted {
    /// The group that it is. Nothing is added to it.
    pub group: GroupNumber,
    /// Every change that this call took the blocks of the file through, oldest first: those of other authors that
    /// were not followed yet, and then its own. A block that went is among them.
    pub changes: Vec<BlockChange>,
    /// The first and last lines that went, counted from 1, without the blank lines beside them.
    pub lines: (usize, usize),
}

/// The `delete_definition` command: takes a definition out of a file, with its doc comment, its attributes and the
/// comment after it, as `delete_node` does.
///
/// 1. Work out which lines go, with no lock held.
/// 2. Take them out as a typed edit, the only kind that can be undone, unless the file has changed since. Then
///    begin again: the node is still named by its id, and the text of the lines that go by its hash.
/// 3. Take out of the document every shown block that had a text and has none now. The block of the deleted `now`
///    goes, and that of the `impl` around it stays.
/// 4. Make it a group of its own, and forget the groups that were undone. An undo brings back the text, byte for
///    byte, and the blocks, and a redo deletes both again.
/// 5. When blocks went, find the nodes of the file again and keep the documents.
///
/// It is refused where `delete_node` refuses, and nothing is changed then. The definition may have changed while the
/// person was asked: that is `NodeChanged`, or `DefinitionChanged` when it is only the text that goes with it, such as
/// a doc comment that an agent has put above it. Nothing goes that the question did not name.
///
/// It ends: each time round somebody else has made one more change, or a look at the disk found one.
pub fn delete_definition(
    documents: &Documents,
    request: &DeleteDefinitionRequest,
) -> Result<DefinitionDeleted, DocumentsRefusal> {
    loop {
        let deletion = deletion_of(&documents.workspace, &request.file, &request.node)?;
        if !request.lines_hash.fits(&deletion.lines_hash) {
            return Err(DocumentsRefusal::DefinitionChanged);
        }
        match deleted_as_worked_out(documents, request, &deletion) {
            Err(refusal) if is_behind(documents, &deletion, &refusal) => {}
            deleted_or_refused => return deleted_or_refused,
        }
    }
}

/// The definition deleted by `deletion`, or `TextChanged` when the file has another text by now.
fn deleted_as_worked_out(
    documents: &Documents,
    request: &DeleteDefinitionRequest,
    deletion: &DeletionWorkedOut,
) -> Result<DefinitionDeleted, DocumentsRefusal> {
    let make = |document: &Document| {
        made_in_the_file(documents, document, request, deletion).map_err(|refusal| Refused {
            document: Box::new(document.clone()),
            refusal: refusal.into(),
        })
    };
    let held = &documents.held;
    let (deleted, files) = held.change_with_files(&request.document, make, deleted)?;
    find_and_keep(documents, &files);
    Ok(deleted)
}

/// Whether `refusal` came of a change to the file that `deletion` was not worked out after.
fn is_behind(
    documents: &Documents,
    deletion: &DeletionWorkedOut,
    refusal: &DocumentsRefusal,
) -> bool {
    let DocumentsRefusal::Workspace(Refusal::TextChanged { file }) = refusal else {
        return false;
    };
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: deletion.last_change,
    };
    let after = changes_after(&documents.workspace, &request);
    after.is_ok_and(|after| after.last_change != deletion.last_change)
}

/// A deletion once it is made in the file, and in the document not yet.
struct Made {
    document: DocumentName,
    /// The document just before it.
    before: Followed,
    /// The shown blocks of the file that had a text then.
    had_text: Vec<BlockNumber>,
    edited: FileEdited,
    /// The file as it was read after it. Nothing when it could not be read: then no block goes.
    read: Option<TextAndChanges>,
    lines: (usize, usize),
}

fn made_in_the_file(
    documents: &Documents,
    document: &Document,
    request: &DeleteDefinitionRequest,
    deletion: &DeletionWorkedOut,
) -> Result<Made, Refusal> {
    let file = &request.file;
    let read = |after: LastChange| {
        let request = ChangesAfterRequest {
            file: file.clone(),
            after,
        };
        text_and_changes(&documents.workspace, &request)
    };
    let now = read(document.last_change_followed(file))?;
    let before = Followed::starting_with(document.clone())
        .through(&now.changes, &OwnChanges::none(file.clone()));
    let edit = EditTextRequest {
        edits: vec![deletion.edit.clone()],
        author: request.author,
    };
    let seen = LastChanges::from([(file.clone(), deletion.last_change)]);
    let edited = edit_text_unless_changed(&documents.workspace, &edit, &seen)?;
    let edited = edited.files.into_iter().next();
    let edited = edited.expect("an edit of one file edits that file");
    Ok(Made {
        document: request.document.clone(),
        had_text: before.document.blocks_with_a_text(file, &now.text),
        read: read(LastChange::Numbered(edited.number)).ok(),
        before,
        edited,
        lines: deletion.lines,
    })
}

/// The document with the definition deleted in it, the reply, and the files with a block that went.
fn deleted(made: Made) -> Changed<(DefinitionDeleted, BTreeSet<FilePath>)> {
    let texts = made.texts();
    let (name, had_text, lines) = (made.document.clone(), made.had_text.clone(), made.lines);
    let followed = made.followed();
    let blocks = followed
        .document
        .without_those_left_blank(&had_text, &texts);
    let away = blocks.away_from_now_on(Way::Redo, &BlocksAway::default());
    let (tells, files) = (blocks.told(&name, &texts), blocks.files());
    let document = blocks.document;
    let (groups, group) = document.groups().clone().deleted(followed.typed, away);
    Changed {
        document: document.with_groups(|_| groups),
        tells,
        outcome: (
            DefinitionDeleted {
                group,
                changes: followed.changes,
                lines,
            },
            files,
        ),
    }
}

impl Made {
    /// The document with its blocks taken through the deletion, and through whatever another author did before the
    /// file was read again.
    fn followed(self) -> Followed {
        let file = self.edited.file;
        let own = OwnChanges {
            file: file.clone(),
            by_number: BTreeMap::from([(self.edited.number, WhoseText::NoBlocks)]),
        };
        let since = self.read.map(|read| read.changes).unwrap_or_default();
        self.before
            .through(&self.edited.since, &own)
            .through(&since, &OwnChanges::none(file))
    }

    fn texts(&self) -> Texts {
        let read = self.read.iter();
        read.map(|read| (self.edited.file.clone(), read.text.clone()))
            .collect()
    }
}
