//! The `type_in_files` command of the documents feature: makes edits of whole files as one step of the history of a document.

use std::collections::{BTreeMap, BTreeSet};

use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::GroupNumber;
use crate::documents::internals::domain::held_documents::{Changed, Refused};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::commands::edit_text::{
    EditTextRequest, FileEdited, edit_text_unless_changed,
};
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{Author, FilePath, LastChanges, Refusal, TextEdit};

/// What the caller asks `type_in_files` to do: make `edits`, which are measured in the files and in no block, as one
/// step of the history of `document`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeInFilesRequest {
    pub document: DocumentName,
    pub edits: Vec<TextEdit>,
    /// The last change to each file that the caller has seen. A file that has had another since refuses the call.
    pub seen: LastChanges,
    pub author: Author,
}

/// What was typed in the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedInFiles {
    /// The group that it is. Nothing is added to it.
    pub group: GroupNumber,
    /// Every change that this call took the blocks of the files through, oldest first in each file: those of other
    /// authors that were not followed yet, and then its own.
    pub changes: Vec<BlockChange>,
    /// What became of each file.
    pub files: Vec<FileEdited>,
}

/// The `type_in_files` command: makes edits of files, whether or not the document has a block there, all or none.
///
/// It is how a rejected change of an agent is taken out: the lines from before are typed in place of the agent's, in
/// two files or in ten, and one undo takes all of that back.
///
/// - A file that has changed since the caller saw it is refused as `TextChanged`, and nothing is typed. The command
///   does not try again, as only the caller can say what is right for the text there is now.
/// - A text that takes the place of bytes in a shown block is in that block afterwards. Any other text is in no block.
/// - It is a group of its own (`Step::PutBack`), and it forgets the groups that were undone.
/// - A file with no block is saved with the document from now on, until it has nothing unsaved.
pub fn type_in_files(
    documents: &Documents,
    request: &TypeInFilesRequest,
) -> Result<TypedInFiles, DocumentsRefusal> {
    let make = |document: &Document| {
        made_in_the_files(documents, document, request).map_err(|refusal| Refused {
            document: Box::new(document.clone()),
            refusal: refusal.into(),
        })
    };
    documents
        .held
        .change_with_files(&request.document, make, typed)
}

/// The edits once they are made in the files, and in the document not yet.
struct Made {
    /// The document just before them.
    before: Followed,
    files: Vec<FileEdited>,
}

fn made_in_the_files(
    documents: &Documents,
    document: &Document,
    request: &TypeInFilesRequest,
) -> Result<Made, Refusal> {
    let (before, caught_up_to) = caught_up_with_the_files(documents, document, &request.edits)?;
    let edit = EditTextRequest {
        edits: request.edits.clone(),
        author: request.author,
    };
    let mut seen = caught_up_to;
    seen.extend(request.seen.clone());
    let edited = edit_text_unless_changed(&documents.workspace, &edit, &seen)?;
    Ok(Made {
        before,
        files: edited.files,
    })
}

/// The document with the blocks of each file of `edits` taken through the changes that wait, and the last change to
/// each of those files.
fn caught_up_with_the_files(
    documents: &Documents,
    document: &Document,
    edits: &[TextEdit],
) -> Result<(Followed, LastChanges), Refusal> {
    let files: BTreeSet<&FilePath> = edits.iter().map(|edit| &edit.file).collect();
    let start = (
        Followed::starting_with(document.clone()),
        LastChanges::new(),
    );
    files
        .into_iter()
        .try_fold(start, |(followed, mut last_changes), file| {
            let request = ChangesAfterRequest {
                file: file.clone(),
                after: document.last_change_followed(file),
            };
            let after = changes_after(&documents.workspace, &request)?;
            last_changes.insert(file.clone(), after.last_change);
            let followed = followed.through(&after.changes, &OwnChanges::none(file.clone()));
            Ok((followed, last_changes))
        })
}

/// The document with the edits typed in its files, and the reply.
fn typed(made: Made) -> Changed<TypedInFiles> {
    let followed = made.files.iter().fold(made.before, |followed, file| {
        followed.through(&file.since, &own_change(file))
    });
    let (groups, group) = followed.document.groups().clone().put_back(followed.typed);
    Changed {
        document: followed.document.with_groups(|_| groups),
        tells: Vec::new(),
        outcome: TypedInFiles {
            group,
            changes: followed.changes,
            files: made.files,
        },
    }
}

/// The change this call made to a file, whose texts belong to the blocks that hold their place.
fn own_change(edited: &FileEdited) -> OwnChanges {
    OwnChanges {
        file: edited.file.clone(),
        by_number: BTreeMap::from([(edited.number, WhoseText::WhereItIs)]),
    }
}
