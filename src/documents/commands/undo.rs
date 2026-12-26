//! The `undo` command of the documents feature: takes the newest group of typed edits of a document
//! back. `redo` does the same the other way, and shares its steps.

use std::collections::BTreeMap;

use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::{Group, GroupNumber, TypedChange, Way};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::workspace::commands::take_back::{TakeBackRequest, TakenBack, TypedEdit, take_back};
use crate::workspace::{Author, ChangeNumber, FilePath, Refusal};

/// What an undo or a redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub group: GroupNumber,
    /// Every change that this call took the blocks through, file by file and oldest first: those of
    /// other authors that were not followed yet, and then one for each that the group held. It names
    /// no version, so a caller that finds numbers missing before the first waits for what
    /// `follow_changes` tells.
    pub changes: Vec<BlockChange>,
}

/// The `undo` command: takes the newest group of typed edits of a document back, whoever typed them,
/// in every file they are in.
///
/// 1. Find the newest group made. With none it is refused as `NothingToUndo`.
/// 2. Take all its edits back in one `take_back`, each where its bytes are now.
/// 3. Take the blocks through the changes that made. A text that comes back is in the block it was
///    in, also where two blocks touch.
/// 4. Move the group to those undone, holding the changes that undid it.
///
/// With `(` and `)` typed into version A as group 1, it makes two changes and gives version A again.
///
/// Refused, it changes no text. A group with an edit in the way of another author's change stays the
/// newest, and is refused as `Workspace(ChangedSince)` until that change is gone. One that can never be
/// undone is forgotten as it is refused, so the next undo goes on to the group before it (see
/// `Groups::after_the_refusal`).
pub fn undo(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
) -> Result<Undone, DocumentsRefusal> {
    turn_the_newest(documents, document, author, Way::Undo)
}

/// The steps of `undo`, and of `redo` the other way.
pub(super) fn turn_the_newest(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
    way: Way,
) -> Result<Undone, DocumentsRefusal> {
    documents.held.change_even_if_refused(document, |document| {
        let Some(newest) = document.groups().newest(way) else {
            return (document.clone(), Err(way.nothing_left()));
        };
        match taken_back(documents, document, newest, author) {
            Ok(followed) => turned(followed, newest.number, way),
            Err(refusal) => refused(document, way, refusal),
        }
    })
}

/// The document with its blocks taken through the changes that took `group` back.
fn taken_back(
    documents: &Documents,
    document: &Document,
    group: &Group,
    author: Author,
) -> Result<Followed, Refusal> {
    let request = TakeBackRequest {
        edits: group
            .changes
            .iter()
            .map(|change| typed_edit(change))
            .collect(),
        author,
    };
    let taken_back = take_back(&documents.workspace, &request)?;
    let start = Followed::starting_with(document.clone());
    own_changes(&taken_back, group)
        .iter()
        .try_fold(start, |followed, own| {
            caught_up(documents, followed, own).map(|caught_up| caught_up.followed)
        })
}

fn typed_edit(change: &TypedChange) -> TypedEdit {
    TypedEdit {
        file: change.file.clone(),
        number: change.number,
    }
}

/// The changes that took `group` back, file by file. Each brings texts back to the blocks that had
/// them before the change it took back.
fn own_changes(taken_back: &TakenBack, group: &Group) -> Vec<OwnChanges> {
    let held_before: BTreeMap<(&FilePath, ChangeNumber), &TypedChange> = group
        .changes
        .iter()
        .map(|change| ((&change.file, change.number), &**change))
        .collect();
    let mut by_file: BTreeMap<&FilePath, BTreeMap<ChangeNumber, WhoseText>> = BTreeMap::new();
    for made in &taken_back.made {
        let of_the_group = held_before[&(&made.taken_back.file, made.taken_back.number)];
        let whose = WhoseText::BackTo(of_the_group.held_before.clone());
        let of_the_file = by_file.entry(&made.by.file).or_default();
        of_the_file.insert(made.by.number, whose);
    }
    by_file
        .into_iter()
        .map(|(file, by_number)| OwnChanges {
            file: file.clone(),
            by_number,
        })
        .collect()
}

/// The document with its newest group turned, and the reply.
fn turned(
    followed: Followed,
    group: GroupNumber,
    way: Way,
) -> (Document, Result<Undone, DocumentsRefusal>) {
    let document = followed
        .document
        .with_groups(|groups| groups.turned(way, followed.typed));
    let undone = Undone {
        group,
        changes: followed.changes,
    };
    (document, Ok(undone))
}

/// The document after its newest group was refused, and the refusal.
fn refused(
    document: &Document,
    way: Way,
    refusal: Refusal,
) -> (Document, Result<Undone, DocumentsRefusal>) {
    let document = document
        .clone()
        .with_groups(|groups| groups.after_the_refusal(way, &refusal));
    (document, Err(refusal.into()))
}
