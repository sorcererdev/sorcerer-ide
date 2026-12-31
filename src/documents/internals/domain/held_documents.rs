//! The documents, by name, behind the feature's own lock, and the line of what waits to be told of them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::kernel::hash::Version;
use crate::workspace::{Author, ChangeMade, FilePath};

use super::block::Block;

use super::cursors::{CursorOfAWindow, CursorsOfWindows, WindowNumber};
use super::document::Document;
use super::document_event::DocumentEvent;
use super::document_name::DocumentName;
use super::kept_document::KeptDocument;
use super::list_number::ListNumber;
use super::refusal::DocumentsRefusal;

/// Every document opened, by name, behind one lock.
///
/// The lock is held while a command or a query reads the workspace for a document, so a block is
/// never added between the check that it overlaps nothing and its place in the list. It is
/// always taken before the workspace's lock, never the other way round, so the two cannot wait
/// on each other.
///
/// What is to be told of the documents is put in line under the same lock, so the line has the order in
/// which things happened. `telling` is held while a part of the line is handed over
/// ([`HeldDocuments::tell`]). It is taken before the documents' lock, and never while that is held.
///
/// What an agent's call puts in line is passed on by nobody who called, so one thread waits for that
/// ([`HeldDocuments::wait_for_an_agents_change`]). What it waits for is in the line itself, so no wake comes too early
/// and none is missed.
#[derive(Debug, Default)]
pub struct HeldDocuments {
    held: Mutex<Held>,
    telling: Mutex<()>,
    /// Woken each time that a command put something in line, and when the waiting ends.
    line_changed: Condvar,
}

/// What is behind the documents' lock.
#[derive(Debug, Default)]
struct Held {
    documents: BTreeMap<DocumentName, Document>,
    /// What nobody was told of yet, oldest first.
    to_tell: Vec<DocumentEvent>,
    /// The windows that show a document, and what each told of its cursor.
    cursors: CursorsOfWindows,
    /// Whether nobody is to wait for the line any more.
    waiting_ended: bool,
}

/// What a command made of a document: the document to keep, what is told of that, and what the command
/// gives.
pub struct Changed<T> {
    pub document: Document,
    pub tells: Vec<DocumentEvent>,
    pub outcome: T,
}

/// Why a change to files was refused, and the document to keep. It is most often the document there
/// was, but a group that cannot be undone is remembered or forgotten as the undo is refused.
pub struct Refused {
    pub document: Box<Document>,
    pub refusal: DocumentsRefusal,
}

impl HeldDocuments {
    /// The documents of a core that has just started: one empty document, `main`, the one there is
    /// for now (spec 5.4). Any other name is `NoSuchDocument` until it is opened.
    pub fn starting_with_main() -> Self {
        let held = Self::default();
        held.open(&DocumentName::main());
        held
    }

    /// Makes `name` an empty document when there is none of that name. A document that is
    /// there keeps its blocks.
    pub fn open(&self, name: &DocumentName) {
        self.locked().documents.entry(name.clone()).or_default();
    }

    /// Every document as it is to be kept, in name order.
    pub fn to_be_kept(&self) -> Vec<KeptDocument> {
        let held = self.locked();
        let documents = held.documents.iter();
        documents
            .map(|(name, document)| KeptDocument::of(name, document))
            .collect()
    }

    /// Puts back the documents that an earlier core `kept`, each in place of the one of its name. Their
    /// blocks are lost until their nodes are looked for.
    pub fn put_back(&self, kept: Vec<KeptDocument>) {
        let restored = kept.into_iter().map(|it| (it.name.clone(), it.restored()));
        self.locked().documents.extend(restored);
    }

    /// Tells nobody of what waits to be told, and counts each document's list from 0 again. It is for the
    /// start of the core, before anybody could read a document: nobody has a number yet.
    pub fn tell_nobody(&self) {
        let mut held = self.locked();
        held.to_tell.clear();
        for document in held.documents.values_mut() {
            document.list = ListNumber::default();
        }
    }

    /// What `read` gives for the document `name`, the lock held while it runs. Refused as
    /// `NoSuchDocument` when no document of that name was opened.
    pub fn read<T>(
        &self,
        name: &DocumentName,
        read: impl FnOnce(&Document) -> Result<T, DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let held = self.locked();
        let document = held.documents.get(name);
        read(document.ok_or_else(|| no_such_document(name))?)
    }

    /// Puts the document that `change` makes of the document `name` in its place, and what it tells of
    /// that in line, the lock held while it runs. Gives the outcome. Nothing changes when `change` is
    /// refused, or when no document of that name was opened.
    pub fn change<T>(
        &self,
        name: &DocumentName,
        change: impl FnOnce(&Document) -> Result<Changed<T>, DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        self.change_beside_the_cursors(name, |document, _| change(document))
    }

    /// The same for a change that depends on where the cursors of the windows are. None of them is noted anew while it
    /// runs.
    pub fn change_beside_the_cursors<T>(
        &self,
        name: &DocumentName,
        change: impl FnOnce(&Document, &CursorsOfWindows) -> Result<Changed<T>, DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let mut held = self.locked();
        let Held {
            documents,
            to_tell,
            cursors,
            ..
        } = &mut *held;
        let document = documents
            .get_mut(name)
            .ok_or_else(|| no_such_document(name))?;
        let changed = change(document, cursors)?;
        *document = changed.document;
        put_in_line(document, changed.tells, to_tell);
        self.line_changed.notify_all();
        Ok(changed.outcome)
    }

    /// A window shows the document `name` from now on, and has not told where its cursor is. This gives its number.
    pub fn open_window(&self, name: &DocumentName) -> WindowNumber {
        self.locked().cursors.open(name.clone())
    }

    /// The cursor of `window` is at `cursor` in the document `name`, as [`CursorsOfWindows::note`] has it.
    pub fn note_cursor(
        &self,
        window: WindowNumber,
        name: &DocumentName,
        cursor: CursorOfAWindow,
    ) -> Result<(), DocumentsRefusal> {
        self.locked().cursors.note(window, name, cursor)
    }

    /// `window` is gone.
    pub fn close_window(&self, window: WindowNumber) {
        self.locked().cursors.close(window);
    }

    /// Has `make` change files for the document `name`, which it does whole or refuses to do, and then
    /// puts the document that `follow` makes of that in its place, and what that tells in line, the lock held all
    /// the while.
    ///
    /// Once `make` gave `Ok` the files are changed, and then nothing may be refused, or the reply would
    /// not be true and the change would be in no group. So `follow` works from what `make` gave and from
    /// nothing else. It is a plain function and no closure, so it cannot reach the workspace, where the
    /// file may be gone by now, and its type has no refusal.
    pub fn change_with_files<Made, T>(
        &self,
        name: &DocumentName,
        make: impl FnOnce(&Document) -> Result<Made, Refused>,
        follow: fn(Made) -> Changed<T>,
    ) -> Result<T, DocumentsRefusal> {
        let mut held = self.locked();
        let Held {
            documents, to_tell, ..
        } = &mut *held;
        let document = documents
            .get_mut(name)
            .ok_or_else(|| no_such_document(name))?;
        match make(document) {
            Ok(made) => {
                let followed = follow(made);
                *document = followed.document;
                put_in_line(document, followed.tells, to_tell);
                Ok(followed.outcome)
            }
            Err(refused) => {
                *document = *refused.document;
                Err(refused.refusal)
            }
        }
    }

    /// Puts what `change` makes of each document in its place, in name order, the lock held all the
    /// while.
    pub fn change_each(&self, change: impl Fn(&Document) -> Document) {
        for document in self.locked().documents.values_mut() {
            *document = change(document);
        }
    }

    /// Forgets, in every document, the groups with an edit in `file`, made or undone.
    pub fn forget_edits_in(&self, file: &FilePath) {
        for document in self.locked().documents.values_mut() {
            let kept = document.clone();
            *document = kept.with_groups(|groups| groups.without_edits_in(file));
        }
    }

    /// `from` was renamed to `to`: a document that is to save it with no block of it saves it under its new name.
    pub fn follow_a_rename(&self, from: &FilePath, to: &FilePath) {
        self.change_each(|document| document.clone().with_its_file_renamed(from, to));
    }

    /// Takes the blocks of `file`, in every document, through `change`, which was announced, and puts what
    /// is told of them in line.
    pub fn follow(&self, file: &FilePath, change: &ChangeMade) {
        self.change_each(|document| document.clone().with_its_file_changed(file, change));
        self.change_those_with(file, |name, document| {
            let (followed, changes) = document.follow(file, change);
            let told = changes
                .into_iter()
                .map(|change| DocumentEvent::BlockChanged {
                    document: name.clone(),
                    change,
                });
            Some((followed, told.collect()))
        });
    }

    /// `file` is gone: each block of it, in every document, is lost.
    pub fn lose(&self, file: &FilePath) {
        self.change_each(|document| document.clone().with_nothing_to_save_in(file));
        self.change_those_with(file, |name, document| {
            Some(document.with_its_file_gone(name, file))
        });
    }

    /// The bytes of `file` are not UTF-8 text any more: each block of it, in every document, is
    /// unreadable.
    pub fn cannot_read(&self, file: &FilePath) {
        self.change_those_with(file, |name, document| {
            Some(document.with_its_file_unreadable(name, file))
        });
    }

    /// Another file is at the path `file`, with a text that no change leads to: where the blocks of that
    /// path are is not known until their nodes are found. Nothing is told of that.
    pub fn forget_where_blocks_are_in(&self, file: &FilePath) {
        self.change_those_with(file, |_, document| {
            let document = document.clone();
            Some((
                document.with_blocks_of(file, Block::with_no_history),
                Vec::new(),
            ))
        });
    }

    /// Whether a document has a block of `file`.
    pub fn have_a_block_of(&self, file: &FilePath) -> bool {
        let held = self.locked();
        held.documents.values().any(|it| it.has_a_block_of(file))
    }

    /// Whether a document has a block of the whole of `file` that is nowhere.
    pub fn have_a_whole_file_nowhere(&self, file: &FilePath) -> bool {
        let held = self.locked();
        let mut documents = held.documents.values();
        documents.any(|it| it.has_a_whole_file_nowhere(file))
    }

    /// The files that the documents have blocks of.
    pub fn files(&self) -> BTreeSet<FilePath> {
        let held = self.locked();
        let files = held.documents.values().flat_map(Document::files);
        files.cloned().collect()
    }

    /// Puts what `change` makes of each document with a block of `file` in its place, and what is told of
    /// that in line, the lock held all the while. By document in name order. One that it gives `None` for
    /// stays as it is.
    pub fn change_those_with(
        &self,
        file: &FilePath,
        change: impl Fn(&DocumentName, &Document) -> Option<(Document, Vec<DocumentEvent>)>,
    ) {
        let mut held = self.locked();
        let Held {
            documents, to_tell, ..
        } = &mut *held;
        let with_a_block = documents
            .iter_mut()
            .filter(|(_, document)| document.has_a_block_of(file));
        for (name, document) in with_a_block {
            if let Some((changed, told)) = change(name, document) {
                *document = changed;
                put_in_line(document, told, to_tell);
            }
        }
    }

    /// `file` was saved at `version`, as `author` asked: puts that in line for each document with a block
    /// of the file, in name order.
    ///
    /// A document whose blocks of the file are all away is told too. A window remembers which version is on the
    /// disk, and marks by it a block that an undo shows again and that changes then.
    ///
    /// The away blocks of the file wait for a save no more, whoever saved it. One that is at another version by now
    /// goes on waiting: a person may have changed the file since, and `save_document` finds out.
    pub fn saved(&self, file: &FilePath, version: Version, author: Author) {
        self.change_those_with(file, |name, document| {
            let told = DocumentEvent::FileSaved {
                document: name.clone(),
                file: file.clone(),
                version,
                author,
            };
            Some((document.clone(), vec![told]))
        });
        self.change_each(|document| {
            document.after_a_save(|saved, followed_to| saved == file && followed_to == version)
        });
    }

    /// Hands `give` the whole line, which is empty from then on. The documents' lock is free again by the
    /// time `give` runs, and the next caller waits until it has ended, also in a panic.
    pub fn tell(&self, give: impl FnOnce(Vec<DocumentEvent>)) {
        let _one_at_a_time = self.telling.lock().unwrap_or_else(PoisonError::into_inner);
        let line = std::mem::take(&mut self.locked().to_tell);
        give(line);
    }

    /// Blocks until the line has a list that an agent's call changed. `None` once [`HeldDocuments::end_the_waiting`] was
    /// called.
    pub fn wait_for_an_agents_change(&self) -> Option<()> {
        let nothing_yet =
            |held: &mut Held| !held.waiting_ended && !held.to_tell.iter().any(is_by_an_agent);
        let held = self
            .line_changed
            .wait_while(self.locked(), nothing_yet)
            .unwrap_or_else(PoisonError::into_inner);
        (!held.waiting_ended).then_some(())
    }

    /// Has a [`HeldDocuments::wait_for_an_agents_change`] that blocks return, and each later one at once.
    pub fn end_the_waiting(&self) {
        self.locked().waiting_ended = true;
        self.line_changed.notify_all();
    }

    /// A poisoned lock is taken over: a panic while holding it leaves the documents whole, as
    /// each change puts one whole document in place of another.
    fn locked(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn no_such_document(name: &DocumentName) -> DocumentsRefusal {
    DocumentsRefusal::NoSuchDocument { name: name.clone() }
}

fn is_by_an_agent(event: &DocumentEvent) -> bool {
    matches!(event, DocumentEvent::BlocksChanged { by: Some(_), .. })
}

/// Puts what is `told` of `document` in line, and gives each event that tells of its list the next number.
/// This is the only place where a list is counted. The documents' lock is held, so a reading has the number
/// of the last one in line.
///
/// A list never brings a text ahead of the changes that led to it: those come right before it. So whoever watches
/// knows where each byte of a text went, and a cursor stays on its line.
fn put_in_line(
    document: &mut Document,
    told: Vec<DocumentEvent>,
    to_tell: &mut Vec<DocumentEvent>,
) {
    for event in told {
        to_tell.extend(changes_to_tell_before(&event, document));
        let (event, list) = event.numbered_after(document.list);
        document.list = list;
        to_tell.push(event);
    }
}

/// What `event`, a list, is told after: the changes that the blocks it has in full went through ahead of their
/// announcement, which nobody was told of yet. They count as told from then on. Nothing for any other event.
///
/// An agent renames `now` in change 1 and puts a line in it in change 2, before the first is followed. The finding
/// after change 1 has the new label and the text of both, so change 2 is told before its list too.
fn changes_to_tell_before(event: &DocumentEvent, document: &mut Document) -> Vec<DocumentEvent> {
    let DocumentEvent::BlocksChanged {
        document: name,
        blocks,
        ..
    } = event
    else {
        return Vec::new();
    };
    let changes = document.tell_the_changes_of(blocks).into_iter();
    let told = changes.map(|change| DocumentEvent::BlockChanged {
        document: name.clone(),
        change,
    });
    told.collect()
}
