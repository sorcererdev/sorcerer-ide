//! The documents, by name, behind the feature's own lock.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::workspace::{ChangeMade, FilePath};

use super::document::Document;
use super::document_event::DocumentEvent;
use super::document_name::DocumentName;
use super::refusal::DocumentsRefusal;

/// Every document opened, by name, behind one lock.
///
/// The lock is held while a command or a query reads the workspace for a document, so a block is
/// never added between the check that it overlaps nothing and its place in the list. It is
/// always taken before the workspace's lock, never the other way round, so the two cannot wait
/// on each other.
#[derive(Debug, Default)]
pub struct HeldDocuments {
    held: Mutex<BTreeMap<DocumentName, Document>>,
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
        self.locked().entry(name.clone()).or_default();
    }

    /// What `read` gives for the document `name`, the lock held while it runs. Refused as
    /// `NoSuchDocument` when no document of that name was opened.
    pub fn read<T>(
        &self,
        name: &DocumentName,
        read: impl FnOnce(&Document) -> Result<T, DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let held = self.locked();
        read(held.get(name).ok_or_else(|| no_such_document(name))?)
    }

    /// Puts the document that `change` makes of the document `name` in its place, the lock held
    /// while it runs, and gives what else `change` gave. Nothing changes when `change` is
    /// refused, or when no document of that name was opened.
    pub fn change<T>(
        &self,
        name: &DocumentName,
        change: impl FnOnce(&Document) -> Result<(Document, T), DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let mut held = self.locked();
        let document = held.get_mut(name).ok_or_else(|| no_such_document(name))?;
        let (changed, outcome) = change(document)?;
        *document = changed;
        Ok(outcome)
    }

    /// Has `make` change files for the document `name`, which it does whole or refuses to do, and then
    /// puts the document that `follow` makes of that in its place, the lock held all the while.
    ///
    /// Once `make` gave `Ok` the files are changed, and then nothing may be refused, or the reply would
    /// not be true and the change would be in no group. So `follow` works from what `make` gave and from
    /// nothing else. It is a plain function and no closure, so it cannot reach the workspace, where the
    /// file may be gone by now, and its type has no refusal.
    pub fn change_with_files<Made, T>(
        &self,
        name: &DocumentName,
        make: impl FnOnce(&Document) -> Result<Made, Refused>,
        follow: fn(Made) -> (Document, T),
    ) -> Result<T, DocumentsRefusal> {
        let mut held = self.locked();
        let document = held.get_mut(name).ok_or_else(|| no_such_document(name))?;
        match make(document) {
            Ok(made) => {
                let (changed, outcome) = follow(made);
                *document = changed;
                Ok(outcome)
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
        for document in self.locked().values_mut() {
            *document = change(document);
        }
    }

    /// Forgets, in every document, the groups with an edit in `file`, made or undone.
    pub fn forget_edits_in(&self, file: &FilePath) {
        for document in self.locked().values_mut() {
            let kept = document.clone();
            *document = kept.with_groups(|groups| groups.without_edits_in(file));
        }
    }

    /// Takes the blocks of `file`, in every document, through `change`, which was announced, the
    /// lock held meanwhile. Gives what is to be told, by document in name order.
    pub fn follow(&self, file: &FilePath, change: &ChangeMade) -> Vec<DocumentEvent> {
        let mut held = self.locked();
        let documents = held
            .iter_mut()
            .filter(|(_, document)| document.has_a_block_of(file));
        documents
            .flat_map(|(name, document)| {
                let (followed, told) = document.follow(file, change);
                *document = followed;
                told.into_iter().map(|change| DocumentEvent::BlockChanged {
                    document: name.clone(),
                    change,
                })
            })
            .collect()
    }

    /// What is told when `file` is gone from the disk: each block of it, in every document, is lost.
    /// By document in name order, and in each by the document's order.
    pub fn losing(&self, file: &FilePath) -> Vec<DocumentEvent> {
        let held = self.locked();
        held.iter()
            .flat_map(|(name, document)| {
                let numbers = document.numbers_of_blocks_of(file);
                numbers.into_iter().map(|number| DocumentEvent::BlockLost {
                    document: name.clone(),
                    block: number.0,
                })
            })
            .collect()
    }

    /// The documents that have a block of `file`, in name order.
    pub fn with_a_block_of(&self, file: &FilePath) -> Vec<DocumentName> {
        self.locked()
            .iter()
            .filter(|(_, document)| document.has_a_block_of(file))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// A poisoned lock is taken over: a panic while holding it leaves the documents whole, as
    /// each change puts one whole document in place of another.
    fn locked(&self) -> MutexGuard<'_, BTreeMap<DocumentName, Document>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn no_such_document(name: &DocumentName) -> DocumentsRefusal {
    DocumentsRefusal::NoSuchDocument { name: name.clone() }
}
