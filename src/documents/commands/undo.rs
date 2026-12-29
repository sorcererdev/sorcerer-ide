//! The `undo` command of the documents feature: takes the newest group of typed edits of a document
//! back. `redo` does the same the other way, and shares its steps.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::{Group, GroupNumber, TypedChange, Way};
use crate::documents::internals::domain::held_documents::Refused;
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::commands::take_back::{
    TakeBackRequest, TakenBack, TypedEdit, take_back_telling_since,
};
use crate::workspace::{Author, ChangeMade, ChangeNumber, FilePath, LastChanges, Refusal};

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
/// 3. Take the blocks through the changes that made, and through those before them that they had not
///    followed. A text that comes back is in the block it was in, also where two blocks touch. When that
///    block went, or is not at the place any more, it is in the block above that ends there, or else in
///    the one that holds the place.
/// 4. Move the group to those undone, holding the changes that undid it.
///
/// With `(` and `)` typed into version A as group 1, it makes two changes and gives version A again.
///
/// Refused, it changes no text, and once the text is changed nothing is refused. A group with an edit
/// in the way of another author's change is refused as `Workspace(ChangedSince)` and stays the newest.
/// If nothing was typed since, the next undo tries it once more. If it is refused so again, that undo
/// forgets it and tries the group before it, once: a refusal of that one is given, and it stays in its
/// turn. A group that can never be undone is forgotten as it is refused, so the next undo goes on
/// (see `Groups::after_the_refusal`).
///
/// With groups 1 and 2 typed, and an agent's change in the way of 2, the first undo is refused, the
/// second takes group 1 back, and group 2 can no longer be undone.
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
    documents.held.change_with_files(
        document,
        |document| taken_back(documents, document, author, way),
        turned,
    )
}

/// A group whose edits are taken back in the files, and in the document not yet.
struct Turning {
    /// The document just before.
    before: Document,
    group: Arc<Group>,
    way: Way,
    taken_back: TakenBack,
}

/// Takes the newest group back in the files, or the one before it when the newest is refused as
/// `ChangedSince` for the second time in a row. It goes on once at most: the group before was not
/// refused yet, so its own refusal is given. Once a group is taken back nothing can be refused.
fn taken_back(
    documents: &Documents,
    document: &Document,
    author: Author,
    way: Way,
) -> Result<Turning, Refused> {
    let Some(newest) = document.groups().newest(way) else {
        return Err(Refused {
            document: Box::new(document.clone()),
            refusal: way.nothing_left(),
        });
    };
    let request = TakeBackRequest {
        edits: newest
            .changes
            .iter()
            .map(|change| typed_edit(change))
            .collect(),
        author,
    };
    let followed = last_changes_followed(document, newest);
    match take_back_telling_since(&documents.workspace, &request, &followed) {
        Ok(taken_back) => Ok(Turning {
            before: document.clone(),
            group: Arc::clone(newest),
            way,
            taken_back,
        }),
        Err(refusal) if document.groups().refused_again(way, &refusal) => {
            let without_it = after_the_refusal(document, way, &refusal);
            taken_back(documents, &without_it, author, way)
        }
        Err(refusal) => Err(Refused {
            document: Box::new(after_the_refusal(document, way, &refusal)),
            refusal: refusal.into(),
        }),
    }
}

fn typed_edit(change: &TypedChange) -> TypedEdit {
    TypedEdit {
        file: change.file.clone(),
        number: change.number,
    }
}

/// The last change that the blocks of each file of `group` have followed.
fn last_changes_followed(document: &Document, group: &Group) -> LastChanges {
    let files = group.changes.iter().map(|change| &change.file);
    files
        .map(|file| (file.clone(), document.last_change_followed(file)))
        .collect()
}

/// The document after its newest group was refused.
fn after_the_refusal(document: &Document, way: Way, refusal: &Refusal) -> Document {
    document
        .clone()
        .with_groups(|groups| groups.after_the_refusal(way, refusal))
}

/// The document with its newest group turned, and the reply.
fn turned(turning: Turning) -> (Document, Undone) {
    let (group, way) = (turning.group.number, turning.way);
    let followed = turning.followed();
    let document = followed
        .document
        .with_groups(|groups| groups.turned(way, followed.typed));
    let undone = Undone {
        group,
        changes: followed.changes,
    };
    (document, undone)
}

impl Turning {
    /// The document with its blocks taken through the changes that took the group back, and through
    /// those before them that they had not followed, file by file.
    fn followed(self) -> Followed {
        let own = own_changes(&self.taken_back, &self.group);
        let start = Followed::starting_with(self.before);
        own.iter().fold(start, |followed, own| {
            followed.through(changes_to(&own.file, &self.taken_back), own)
        })
    }
}

/// The changes that took `group` back, file by file. Each brings texts back to the blocks that had
/// them before the change it took back.
fn own_changes(taken_back: &TakenBack, group: &Group) -> Vec<OwnChanges> {
    let of_the_group: BTreeMap<(&FilePath, ChangeNumber), &TypedChange> = group
        .changes
        .iter()
        .map(|change| ((&change.file, change.number), &**change))
        .collect();
    let mut by_file: BTreeMap<&FilePath, BTreeMap<ChangeNumber, WhoseText>> = BTreeMap::new();
    for made in &taken_back.made {
        let typed = of_the_group[&(&made.taken_back.file, made.taken_back.number)];
        let whose = WhoseText::BackTo {
            held_before: typed.held_before.clone(),
            typed_in: typed.typed_in.clone(),
        };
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

/// The changes to `file` that the workspace gave with the group taken back, oldest first.
fn changes_to<'a>(
    file: &'a FilePath,
    taken_back: &'a TakenBack,
) -> impl Iterator<Item = &'a ChangeMade> {
    let changes = taken_back.changes.iter();
    changes
        .filter(move |(changed, _)| changed == file)
        .map(|(_, change)| change)
}
