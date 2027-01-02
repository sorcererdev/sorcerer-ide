//! The `undo` command of the documents feature: takes the newest group of typed edits of a document
//! back. `redo` does the same the other way, and shares its steps.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::documents::commands::find_again::find_again;
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::blocks_turned::{BlocksTurned, Texts};
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::{Group, GroupNumber, Step, TypedChange, Way};
use crate::documents::internals::domain::held_documents::{Changed, Refused};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_a_file_read;
use crate::workspace::commands::take_back::{
    TakeBackRequest, TakenBack, TypedEdit, take_back_telling_since,
};
use crate::workspace::queries::changes_after::ChangesAfterRequest;
use crate::workspace::queries::text_and_changes::{TextAndChanges, text_and_changes};
use crate::workspace::{Author, ChangeMade, ChangeNumber, FilePath, LastChanges, Refusal};

/// What an undo or a redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub group: GroupNumber,
    /// Every change that this call took the blocks through, file by file and oldest first: those of
    /// other authors that were not followed yet, and then one for each that the group held. It names
    /// no version, so a caller that finds numbers missing before the first waits for what
    /// `follow_changes` tells. A block that is shown again has none here: it is told in full.
    pub changes: Vec<BlockChange>,
    /// The blocks that are shown again, in the order of the document, top first.
    pub shown: Vec<BlockNumber>,
    /// The blocks whose text the person does not see: those that were to be shown again and stayed away, as
    /// their text is not there on its own, and those that had a text which this call changed and no shown block has.
    pub stayed_away: Vec<BlockNumber>,
    /// The blocks that went as an agent's step was turned, in the order of the document, top first. It is empty for a
    /// person's step, as they saw then what they did.
    pub went: Vec<BlockNumber>,
    /// The files in which the turn of a text put back by `type_in_files` changed a text that no shown block has.
    /// Empty for any other group, as what is typed is always typed in a block.
    pub files_unseen: Vec<FilePath>,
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
/// 4. Show the blocks again that went when the group was made, each at its place in the list, but for one that
///    has nothing to show, or that shares a byte with a shown block that is not inside it: that one stays away. One
///    inside it goes for it.
/// 5. Move the group to those undone, holding the changes that undid it and the blocks that went for it.
/// 6. When blocks came or went, find the nodes of their files again and keep the documents.
///
/// A group that turns nothing is passed over, and the next one is turned: no undo is without an effect or a word. What a group
/// did in a text that is kept as it is now, such as a question that was sent, is no longer a part of it. One with nothing else
/// is forgotten, and the next one is turned.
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
    let turn = Turn {
        name: document.clone(),
        author,
        way,
    };
    let turned = documents.held.change_with_files(
        document,
        |document| taken_back(documents, document, turn),
        turned,
    )?;
    find_and_keep(documents, &turned.files_with_blocks_turned);
    Ok(turned.undone)
}

/// Finds the nodes of the blocks of `files` again, where blocks were shown or taken out, and keeps the documents.
/// Without such a file it does nothing.
pub(super) fn find_and_keep(documents: &Documents, files: &BTreeSet<FilePath>) {
    if files.is_empty() {
        return;
    }
    for file in files {
        find_again(documents, file);
    }
    keep_documents(documents);
}

/// What was asked for: whose newest group is turned, which way, and by whom.
struct Turn {
    name: DocumentName,
    author: Author,
    way: Way,
}

/// A group whose edits are taken back in the files, and in the document not yet.
struct Turning {
    turn: Turn,
    /// The document just before.
    before: Document,
    group: Arc<Group>,
    taken_back: TakenBack,
    /// Each file with a block that the group shows or takes out, as it was read after the edits were taken back.
    /// One that could not be read is not here, and its blocks stay away.
    read: BTreeMap<FilePath, TextAndChanges>,
    /// For a deleted definition, the shown blocks of its file that had a text just before. A redo takes out those of
    /// them that it leaves blank.
    had_text: Vec<BlockNumber>,
}

/// A group that was turned.
struct Turned {
    undone: Undone,
    files_with_blocks_turned: BTreeSet<FilePath>,
}

/// Takes the newest group back in the files, or the one before it when the newest is refused as
/// `ChangedSince` for the second time in a row. It goes on once at most: the group before was not
/// refused yet, so its own refusal is given. Once a group is taken back nothing can be refused.
fn taken_back(documents: &Documents, document: &Document, turn: Turn) -> Result<Turning, Refused> {
    let way = turn.way;
    let Some(newest) = document.groups().newest(way) else {
        return Err(Refused {
            document: Box::new(document.clone()),
            refusal: way.nothing_left(),
        });
    };
    let Some(group) = document.what_can_be_turned_of(newest) else {
        let before = document.clone();
        let without_it = before
            .clone()
            .with_groups(|groups| groups.without_the_newest(way));
        return turn_the_next(documents, before, &without_it, turn);
    };
    let request = TakeBackRequest {
        edits: group
            .changes
            .iter()
            .map(|change| typed_edit(change))
            .collect(),
        author: turn.author,
    };
    let had_text = blocks_with_a_text(documents, document, &group);
    let followed = last_changes_followed(document, &group);
    let turning = |turn, taken_back| Turning {
        turn,
        before: document.clone(),
        read: files_of_the_blocks_turned(documents, document, &group, way),
        group,
        taken_back,
        had_text,
    };
    match take_back_telling_since(&documents.workspace, &request, &followed) {
        Ok(taken_back) => go_on_over_nothing(documents, turning(turn, taken_back)),
        Err(refusal) if document.groups().refused_again(way, &refusal) => {
            let without_it = after_the_refusal(document, way, &refusal);
            self::taken_back(documents, &without_it, turn)
        }
        Err(refusal) => Err(Refused {
            document: Box::new(after_the_refusal(document, way, &refusal)),
            refusal: refusal.into(),
        }),
    }
}

/// `turning`, or the turn of the next group where that one turns nothing. With none left it is refused as ever, and the
/// group stays where it is: the blocks that it names may come back.
fn go_on_over_nothing(documents: &Documents, turning: Turning) -> Result<Turning, Refused> {
    if !turning.turns_nothing() {
        return Ok(turning);
    }
    let Turning { turn, before, .. } = turning;
    let way = turn.way;
    let without_it = before
        .clone()
        .with_groups(|groups| groups.passing_over_the_newest(way));
    turn_the_next(documents, before, &without_it, turn)
}

/// The turn of the newest group of `without_it`, which is `before` without its own newest one. With none left the groups stay
/// as they are in `before`.
fn turn_the_next(
    documents: &Documents,
    before: Document,
    without_it: &Document,
    turn: Turn,
) -> Result<Turning, Refused> {
    let way = turn.way;
    taken_back(documents, without_it, turn).map_err(|refused| {
        if refused.refusal == way.nothing_left() {
            let document = Box::new(before);
            Refused {
                document,
                ..refused
            }
        } else {
            refused
        }
    })
}

/// Each file of a block that `group` shows or takes out, as it is now, with the changes that `document` has not
/// followed. An agent may have changed the file since the group's edits were taken back.
fn files_of_the_blocks_turned(
    documents: &Documents,
    document: &Document,
    group: &Group,
    way: Way,
) -> BTreeMap<FilePath, TextAndChanges> {
    let mut files = document.files_that_turn(way, group);
    files.extend(files_of_a_deletion(group).cloned());
    let read = files.into_iter().filter_map(|file| {
        let request = ChangesAfterRequest {
            after: document.last_change_followed(&file),
            file: file.clone(),
        };
        let read = text_and_changes(&documents.workspace, &request).ok()?;
        Some((file, read))
    });
    read.collect()
}

/// The file that `group` deleted a definition from: a redo may leave any block of it blank.
fn files_of_a_deletion(group: &Group) -> impl Iterator<Item = &FilePath> {
    let changes = group.changes.iter();
    changes
        .filter(|_| group.step == Step::Deleted)
        .map(|change| &change.file)
}

/// The shown blocks that have a text before `group`, a deletion, is turned.
fn blocks_with_a_text(
    documents: &Documents,
    document: &Document,
    group: &Group,
) -> Vec<BlockNumber> {
    let had_text = files_of_a_deletion(group).flat_map(|file| {
        let (followed, text) = with_a_file_read(documents, document.clone(), file);
        text.map_or(Vec::new(), |text| followed.blocks_with_a_text(file, &text))
    });
    had_text.collect()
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
fn turned(turning: Turning) -> Changed<Turned> {
    let Turn { name, way, .. } = &turning.turn;
    let followed = turning.followed();
    let texts = turning.texts();
    let group = &turning.group;
    let blocks = turning.blocks_turned(&followed, &texts);
    let away_now = blocks.away_from_now_on(*way, &group.away);
    let unseen = turning.changed_unseen(&followed, &blocks.shown);
    let stayed_away: BTreeSet<_> = blocks.stayed_away.iter().copied().chain(unseen).collect();
    let files_unseen = turning.files_changed_unseen(&followed, &blocks.shown);
    Changed {
        tells: blocks.told(name, &texts),
        outcome: Turned {
            files_with_blocks_turned: blocks.files(),
            undone: Undone {
                group: group.number,
                changes: followed.changes,
                shown: blocks.shown_top_first(),
                stayed_away: stayed_away.into_iter().collect(),
                went: gone_with_an_agent_s_step(group, &blocks),
                files_unseen: files_unseen.into_iter().collect(),
            },
        },
        document: blocks
            .document
            .with_groups(|groups| groups.turned(*way, followed.typed, away_now)),
    }
}

impl Turning {
    /// The document with its blocks taken through the changes that took the group back, and through
    /// those before them that they had not followed, file by file.
    fn followed(&self) -> Followed {
        let own = own_changes(&self.taken_back, &self.group);
        let start = Followed::starting_with(self.before.clone());
        let through_its_own = own.iter().fold(start, |followed, own| {
            followed.through(changes_to(&own.file, &self.taken_back), own)
        });
        self.read
            .iter()
            .fold(through_its_own, |followed, (file, read)| {
                followed.through(&read.changes, &OwnChanges::none(file.clone()))
            })
    }

    fn texts(&self) -> Texts {
        let read = self.read.iter();
        read.map(|(file, read)| (file.clone(), read.text.clone()))
            .collect()
    }

    fn blocks_turned(&self, followed: &Followed, texts: &Texts) -> BlocksTurned {
        let document = followed.document.clone();
        document.with_blocks_turned(self.turn.way, &self.group, &self.had_text, texts)
    }

    /// Whether it changes no text and no block, and none stays away that was to come: a person who pressed `u` would
    /// see nothing, and be told nothing. An agent brought `now`, and the person then opened the whole file in its place.
    fn turns_nothing(&self) -> bool {
        self.group.changes.is_empty()
            && self
                .blocks_turned(&self.followed(), &self.texts())
                .are_none()
    }

    /// The blocks whose text the turn changed where nobody sees it. A deleted definition has none: its question said
    /// what goes, whichever part of it was shown, and all of that comes back.
    fn changed_unseen(&self, followed: &Followed, shown: &[BlockNumber]) -> BTreeSet<BlockNumber> {
        match self.group.step {
            Step::Deleted => BTreeSet::new(),
            Step::Typed
            | Step::ShowedOffered
            | Step::TookOut
            | Step::PutBack
            | Step::Made
            | Step::Moved(_)
            | Step::ByAnAgent(_) => followed.changed_unseen(shown),
        }
    }

    /// The files whose text the turn changed where nobody sees it, for a text that was put back in files.
    fn files_changed_unseen(
        &self,
        followed: &Followed,
        shown: &[BlockNumber],
    ) -> BTreeSet<FilePath> {
        match self.group.step {
            Step::PutBack => followed.files_changed_unseen(shown),
            Step::Typed
            | Step::ShowedOffered
            | Step::TookOut
            | Step::Deleted
            | Step::Made
            | Step::Moved(_)
            | Step::ByAnAgent(_) => BTreeSet::new(),
        }
    }
}

/// What an undo takes back of what an agent brought, or a redo of what it took out: block 2 where it brought `now` below
/// `at`. Nothing for a step of a person.
fn gone_with_an_agent_s_step(group: &Group, blocks: &BlocksTurned) -> Vec<BlockNumber> {
    match group.step {
        Step::ByAnAgent(_) => blocks.gone_top_first(),
        Step::Typed
        | Step::ShowedOffered
        | Step::TookOut
        | Step::Deleted
        | Step::PutBack
        | Step::Made
        | Step::Moved(_) => Vec::new(),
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
        let whose = WhoseText::BackTo {
            held: of_the_group.held_before.clone(),
            typed_in: of_the_group.typed_in.clone(),
            step: group.step,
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
